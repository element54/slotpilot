//! Drivers taking turns on the lanes while a practice is driven: race
//! control changes the field as in setup, and every lane that gets another
//! driver, or another car, begins a new stint
//! ([`slotpilot_core::Practice::take_over`]).
//!
//! The lap under way counts for nobody, and whoever has the lane from then
//! on starts their first lap with their first pass, with a full tank and
//! new tires. Who comes back goes on with their laps: the result has one
//! entry each. A lane nobody has keeps timing, for nobody.

use super::*;
use crate::protocol::{DriverRef, PracticeStandingDto};

/// Whether `a` and `b` are the same drivers with the same car.
fn same_seat(a: &LaneEntry, b: &LaneEntry) -> bool {
    let ids = |entry: &LaneEntry| {
        (
            entry.driver.as_ref().map(|driver| driver.id),
            entry.car.as_ref().map(|car| car.id),
            entry.team.as_ref().map(|team| team.id),
            entry.drivers.iter().map(|d| d.id).collect::<Vec<_>>(),
        )
    };
    ids(a) == ids(b)
}

/// Whether what `a` and `b` drive goes together: the same driver, or the
/// same team. Nobody is themselves only on the same lane.
fn same_entrant(a: &LaneEntry, b: &LaneEntry) -> bool {
    let crew = |entry: &LaneEntry| {
        let mut ids: Vec<i64> = entry.drivers.iter().map(|driver| driver.id).collect();
        ids.sort_unstable();
        ids
    };
    match (&a.team, &b.team) {
        (Some(a), Some(b)) if a.id.is_some() || b.id.is_some() => a.id == b.id,
        // Put together for the run: a team by who is in it.
        (Some(_), Some(_)) => crew(a) == crew(b),
        (None, None) => {
            let id = |entry: &LaneEntry| entry.driver.as_ref().map(|driver| driver.id);
            id(a) == id(b)
        }
        _ => false,
    }
}

impl Session {
    /// Whether race control may change who drives now: in setup, and while
    /// a practice is driven or paused, until its time is up.
    pub fn field_open(&self) -> bool {
        self.in_setup() || self.practice_open(self.now())
    }

    fn practice_open(&self, now: Timestamp) -> bool {
        match &self.heat {
            Some(Heat::Practice { practice, .. }) => !practice.closed_to_changes(now),
            _ => false,
        }
    }

    /// Applies `change`, by which `by` changes who drives: in the log of
    /// commands as far as it changes the lanes of a run under way.
    pub fn field_given_by(
        &mut self,
        by: Option<CommandGiver>,
        change: impl FnOnce(&mut Self) -> Result<(), SessionError>,
    ) -> Result<(), SessionError> {
        self.acting_as(by, change)
    }

    /// Makes `change` to the field while a practice is driven: the lanes
    /// that have another driver or car by it are handed over.
    pub(super) fn change_practice_field(
        &mut self,
        change: impl FnOnce(&mut Field) -> Result<(), SessionError>,
    ) -> Result<(), SessionError> {
        let now = self.now();
        if !self.practice_open(now) {
            return Err(SessionError::NotAllowed);
        }
        let mut field = self.field.clone();
        field.while_driven(change)?;
        if field == self.field {
            return Ok(());
        }
        let (before, after) = (self.field.lane_entries(), field.lane_entries());
        let changed: Vec<usize> = (0..after.len())
            .filter(|&lane| !same_seat(&before[lane], &after[lane]))
            .collect();
        self.field = field;
        self.show_field();
        self.journal(JournalEntry::PracticeLanes {
            lanes: self.lane_entries.clone(),
            entrants: self.field.entrants().cloned().collect(),
            places: self.field.places(),
            changed: changed.clone(),
            at_ms: now.as_millis(),
            by: self.giver(),
        });
        self.hand_over_lanes(&changed, now);
        Ok(())
    }

    /// The lanes `changed` have who `lane_entries` says from `at` on.
    pub(super) fn hand_over_lanes(&mut self, changed: &[usize], at: Timestamp) {
        // The lap under way when they left is of who left.
        let before = self.moment(at);
        let mut left = Vec::new();
        for &lane in changed {
            let entry = self.lane_entries.get(lane).cloned().unwrap_or_default();
            let (Some(Heat::Practice { practice, .. }), Some(run)) =
                (&mut self.heat, &mut self.run)
            else {
                return;
            };
            let known = (run.stints.iter()).position(|stint| {
                same_entrant(&stint.entry, &entry) && (entry.driver.is_some() || stint.lane == lane)
            });
            if practice.take_over(lane, known, at).is_none() {
                continue;
            }
            run.stints.push(PracticeStint {
                lane,
                entry: entry.clone(),
                from: practice.elapsed(at),
            });
            let was = run
                .lanes
                .get_mut(lane)
                .map(|on| std::mem::replace(on, entry));
            left.push((lane, was.unwrap_or_default()));
            if let Some(record) = run.record.as_mut().filter(|r| r.lane == Some(lane)) {
                // Another's now.
                record.lane = None;
            }
            self.timing.interrupt_lane(lane);
            self.pits.interrupt_lane(lane);
            self.log.handed_over(lane);
            self.control_unit.laps_count_anew(lane);
        }
        let after = self.moment(at);
        for (lane, was) in left {
            let is = self.team_entry(lane).unwrap_or_default();
            let (kind, action, about, moment) = if is.driver.is_some() {
                let action = CommandAction::PutOnLane;
                (ResultEventKind::PutOnLane, action, is, &after)
            } else if was.driver.is_some() {
                let action = CommandAction::TakeOffLane;
                (ResultEventKind::TakenOffLane, action, was, &before)
            } else {
                // Only the car of nobody.
                continue;
            };
            let driver = about.driver.as_ref().map(|driver| driver.id);
            self.log.note_driver(kind, lane, driver, moment);
            self.log_lane_command(action, lane, about);
        }
        self.observe(at);
    }

    /// Keeps `action`, race control's command about `lane` and who `entry`
    /// has, for the log of commands; not in a replay.
    fn log_lane_command(&mut self, action: CommandAction, lane: usize, entry: LaneEntry) {
        if self.replay.is_some() || self.acting.is_none() {
            return;
        }
        let concern = Concern {
            lane: Some(lane + 1),
            driver: (entry.driver.filter(|_| entry.team.is_none())).map(|driver| driver.name),
            team: entry.team.map(|team| team.name),
            ..Concern::default()
        };
        let run = self.command_run(action);
        let command = command_log::command(action, self.giver(), run, concern);
        self.commands.push(command);
    }

    /// Who is first in the practice under way if they have no lane now, so
    /// that the end cannot name them by lane; `None` before anyone has laps.
    pub(super) fn first_without_lane(&self) -> Option<DriverRef> {
        let first = self.practice_standings().into_iter().find(|s| s.laps > 0)?;
        first.driver.filter(|_| first.on_lane.is_none())
    }

    /// Where everyone who drove in a practice stands, also those without a
    /// lane now; empty until a lane changed its driver, as until then the
    /// standings of the lanes say it all. A lane nobody had is in it if
    /// laps were driven there.
    pub(super) fn practice_standings(&self) -> Vec<PracticeStandingDto> {
        let (Some(Heat::Practice { practice, .. }), Some(run)) = (&self.heat, &self.run) else {
            return Vec::new();
        };
        if !practice.changed() {
            return Vec::new();
        }
        let standings = practice.everyone().into_iter().filter_map(|standing| {
            let last = *practice.stints_of(standing.driver).last()?;
            let entry = self.crews.applied(last, &run.stints.get(last)?.entry);
            if entry.driver.is_none() && standing.laps == 0 {
                return None;
            }
            let best_on = standing.best_stint;
            Some(PracticeStandingDto {
                driver: entry.driver,
                car: entry.car,
                team: entry.team,
                on_lane: standing.on_lane.then_some(standing.lane),
                laps: standing.laps,
                last_lap_ms: standing.last_lap.map(saturating_millis),
                best_lap_ms: standing.best_lap.map(saturating_millis),
                lane: (best_on.and_then(|stint| practice.lane_of(stint))).unwrap_or(standing.lane),
                finished: standing.finished,
            })
        });
        standings.collect()
    }
}
