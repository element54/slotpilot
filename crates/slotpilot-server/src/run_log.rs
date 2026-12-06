//! The race events of the run under way, kept for the analysis view and
//! saved with its results: pauses (by race control, a chaos button or a
//! lost connection) with how long they lasted, best laps, lead changes,
//! the end of the time, finishes, fuel warnings and refuelling stops, each
//! with the race clock and the lap it belongs to.
//!
//! The session feeds it from the same calls that make the announcements
//! and apply commands and track events, so replaying a journal after a
//! crash rebuilds it.

use std::time::Duration;

use slotpilot_core::Timestamp;
use slotpilot_store::{ResultEvent, ResultEventKind};

use crate::protocol::AnnouncementDto;

/// Where the run stands when something happens.
#[derive(Debug, Clone)]
pub struct Moment {
    pub at: Timestamp,
    /// The race clock of the run (of the heat, of the qualifying run).
    pub elapsed_ms: u64,
    /// The heat of a race in heats it belongs to, by index.
    pub heat: Option<usize>,
    /// Laps so far, by track lane counting from 0.
    pub laps: Vec<usize>,
    /// The tank of each track lane in percent; `None` without fuel.
    pub fuel: Vec<Option<u8>>,
}

impl Moment {
    fn laps_of(&self, lane: usize) -> usize {
        self.laps.get(lane).copied().unwrap_or(0)
    }

    /// The lap the leader is driving.
    fn lap_under_way(&self) -> usize {
        self.laps.iter().copied().max().unwrap_or(0) + 1
    }

    fn fuel_of(&self, lane: usize) -> Option<u8> {
        self.fuel.get(lane).copied().flatten()
    }
}

/// A car standing over the start/finish sensor since a pass.
#[derive(Debug, Clone)]
struct Stop {
    at: Timestamp,
    elapsed_ms: u64,
    fuel: u8,
}

#[derive(Debug, Clone)]
struct Entry {
    heat: Option<usize>,
    at: Timestamp,
    /// A pause not yet resumed.
    open: bool,
    event: ResultEvent,
}

#[derive(Debug, Clone, Default)]
pub struct RunLog {
    entries: Vec<Entry>,
    /// By track lane.
    stops: Vec<Option<Stop>>,
}

fn seconds(duration: Duration) -> f64 {
    duration.as_millis() as f64 / 1_000.0
}

fn millis_to_seconds(ms: u64) -> f64 {
    ms as f64 / 1_000.0
}

impl RunLog {
    /// Whether `event` is kept, so the session need not work out the
    /// moment for every lap.
    pub fn wants(event: &AnnouncementDto) -> bool {
        Self::kind_of(event).is_some()
    }

    fn kind_of(event: &AnnouncementDto) -> Option<ResultEventKind> {
        Some(match event {
            AnnouncementDto::ChaosCalled { .. } => ResultEventKind::Chaos,
            AnnouncementDto::ConnectionLost => ResultEventKind::ConnectionLost,
            AnnouncementDto::FalseStart { .. } => ResultEventKind::FalseStart,
            AnnouncementDto::TimeUp => ResultEventKind::TimeUp,
            AnnouncementDto::PersonalBest { .. } => ResultEventKind::PersonalBest,
            AnnouncementDto::FastestLap { .. } => ResultEventKind::FastestLap,
            AnnouncementDto::LeadChange { .. } => ResultEventKind::LeadChange,
            AnnouncementDto::FinalLap { .. } => ResultEventKind::FinalLap,
            AnnouncementDto::Finished { .. } => ResultEventKind::Finished,
            AnnouncementDto::FuelLow { .. } => ResultEventKind::FuelLow,
            AnnouncementDto::FuelEmpty { .. } => ResultEventKind::FuelEmpty,
            _ => return None,
        })
    }

    fn push(&mut self, moment: &Moment, open: bool, event: ResultEvent) {
        self.entries.push(Entry {
            heat: moment.heat,
            at: moment.at,
            open,
            event,
        });
    }

    fn event(kind: ResultEventKind, moment: &Moment, lap: usize) -> ResultEvent {
        ResultEvent {
            kind,
            at_s: millis_to_seconds(moment.elapsed_ms),
            lap,
            lane: None,
            time_s: None,
            duration_s: None,
            position: None,
        }
    }

    /// A race event was announced at `moment`.
    pub fn announced(&mut self, event: &AnnouncementDto, moment: &Moment) {
        let Some(kind) = Self::kind_of(event) else {
            return;
        };
        let lane_event = |lane: usize, lap: usize| ResultEvent {
            lane: Some(lane + 1),
            ..Self::event(kind, moment, lap)
        };
        let event = match *event {
            AnnouncementDto::ChaosCalled { lane } => {
                // The pause it made, if it made one, becomes the chaos.
                let lane = lane.map(|lane| lane + 1);
                if let Some(entry) = self.pause_just_made() {
                    entry.event.kind = kind;
                    entry.event.lane = lane;
                    return;
                }
                ResultEvent {
                    lane,
                    ..Self::event(kind, moment, moment.lap_under_way())
                }
            }
            AnnouncementDto::ConnectionLost => {
                if let Some(entry) = self.pause_just_made() {
                    entry.event.kind = kind;
                    return;
                }
                Self::event(kind, moment, moment.lap_under_way())
            }
            AnnouncementDto::TimeUp => Self::event(kind, moment, moment.lap_under_way()),
            AnnouncementDto::FalseStart { lane, .. } | AnnouncementDto::FinalLap { lane } => {
                lane_event(lane, moment.laps_of(lane) + 1)
            }
            AnnouncementDto::PersonalBest { lane, time_ms }
            | AnnouncementDto::FastestLap { lane, time_ms } => ResultEvent {
                time_s: Some(millis_to_seconds(time_ms)),
                ..lane_event(lane, moment.laps_of(lane))
            },
            AnnouncementDto::Finished { lane, position } => ResultEvent {
                position: Some(position),
                ..lane_event(lane, moment.laps_of(lane))
            },
            AnnouncementDto::LeadChange { lane }
            | AnnouncementDto::FuelLow { lane }
            | AnnouncementDto::FuelEmpty { lane } => lane_event(lane, moment.laps_of(lane)),
            _ => return,
        };
        self.push(moment, false, event);
    }

    /// The pause just made: the last entry, if it is a pause not yet
    /// resumed. A chaos button or a lost connection is announced right
    /// after the pause it makes.
    fn pause_just_made(&mut self) -> Option<&mut Entry> {
        self.entries.last_mut().filter(|entry| entry.open)
    }

    /// The run was paused at `moment`.
    pub fn paused(&mut self, moment: &Moment) {
        let event = Self::event(ResultEventKind::Pause, moment, moment.lap_under_way());
        self.push(moment, true, event);
    }

    /// The run was resumed at `moment`: the open pause gets its length.
    pub fn resumed(&mut self, moment: &Moment) {
        if let Some(entry) = self.entries.iter_mut().rev().find(|entry| entry.open) {
            entry.open = false;
            entry.event.duration_s = moment.at.since(entry.at).map(seconds);
        }
    }

    /// A car passed start/finish on track lane `lane` and stands over the
    /// sensor, where it may refuel.
    pub fn passed(&mut self, lane: usize, moment: &Moment) {
        if self.stops.len() <= lane {
            self.stops.resize(lane + 1, None);
        }
        self.stops[lane] = moment.fuel_of(lane).map(|fuel| Stop {
            at: moment.at,
            elapsed_ms: moment.elapsed_ms,
            fuel,
        });
    }

    /// The car on track lane `lane` left the sensor: a refuelling stop if
    /// its tank filled up meanwhile.
    pub fn left(&mut self, lane: usize, moment: &Moment) {
        let Some(stop) = self.stops.get_mut(lane).and_then(Option::take) else {
            return;
        };
        if moment.fuel_of(lane).is_none_or(|fuel| fuel <= stop.fuel) {
            return;
        }
        let event = ResultEvent {
            at_s: millis_to_seconds(stop.elapsed_ms),
            lane: Some(lane + 1),
            duration_s: moment.at.since(stop.at).map(seconds),
            ..Self::event(ResultEventKind::Refuel, moment, moment.laps_of(lane))
        };
        self.push(moment, false, event);
    }

    /// The events so far, in the order of the race clock: all of them, or
    /// those of heat `heat` of a race in heats.
    pub fn events(&self, heat: Option<usize>) -> Vec<ResultEvent> {
        let mut events: Vec<ResultEvent> = self
            .entries
            .iter()
            .filter(|entry| heat.is_none() || entry.heat == heat)
            .map(|entry| entry.event.clone())
            .collect();
        events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(at_ms: u64, laps: &[usize]) -> Moment {
        Moment {
            at: Timestamp::from_millis(at_ms + 500),
            elapsed_ms: at_ms,
            heat: None,
            laps: laps.to_vec(),
            fuel: Vec::new(),
        }
    }

    fn kinds(log: &RunLog) -> Vec<(ResultEventKind, usize, Option<usize>)> {
        log.events(None)
            .iter()
            .map(|e| (e.kind, e.lap, e.lane))
            .collect()
    }

    #[test]
    fn keeps_race_events_with_lane_and_lap_but_not_every_lap() {
        let mut log = RunLog::default();
        let at = moment(30_000, &[5, 4]);
        log.announced(
            &AnnouncementDto::LapCompleted {
                lane: 0,
                lap: 5,
                time_ms: 6_000,
            },
            &at,
        );
        assert!(!RunLog::wants(&AnnouncementDto::RaceStarted));
        log.announced(
            &AnnouncementDto::PersonalBest {
                lane: 0,
                time_ms: 5_874,
            },
            &at,
        );
        log.announced(&AnnouncementDto::FinalLap { lane: 1 }, &at);
        log.announced(&AnnouncementDto::TimeUp, &at);
        assert_eq!(
            kinds(&log),
            [
                (ResultEventKind::PersonalBest, 5, Some(1)),
                (ResultEventKind::FinalLap, 5, Some(2)),
                (ResultEventKind::TimeUp, 6, None),
            ]
        );
        let best = &log.events(None)[0];
        assert_eq!(best.at_s, 30.0);
        assert_eq!(best.time_s, Some(5.874));
    }

    #[test]
    fn a_pause_gets_its_length_and_becomes_chaos_if_a_button_made_it() {
        let mut log = RunLog::default();
        log.paused(&moment(10_000, &[1, 2]));
        log.resumed(&moment(14_000, &[1, 2]));
        log.paused(&moment(20_000, &[3, 3]));
        // A moment later on the controller clock.
        log.announced(
            &AnnouncementDto::ChaosCalled { lane: Some(1) },
            &moment(20_001, &[3, 3]),
        );
        assert_eq!(
            kinds(&log),
            [
                (ResultEventKind::Pause, 3, None),
                (ResultEventKind::Chaos, 4, Some(2)),
            ]
        );
        let events = log.events(None);
        assert_eq!(events[0].duration_s, Some(4.0));
        // Not resumed yet.
        assert_eq!(events[1].duration_s, None);
    }

    #[test]
    fn chaos_without_a_pause_is_kept_on_its_own() {
        let mut log = RunLog::default();
        log.announced(
            &AnnouncementDto::ChaosCalled { lane: None },
            &moment(0, &[0, 0]),
        );
        log.paused(&moment(5_000, &[1, 1]));
        log.announced(&AnnouncementDto::ConnectionLost, &moment(5_000, &[1, 1]));
        assert_eq!(
            kinds(&log),
            [
                (ResultEventKind::Chaos, 1, None),
                (ResultEventKind::ConnectionLost, 2, None),
            ]
        );
    }

    #[test]
    fn a_stop_that_filled_the_tank_is_a_refuelling_stop() {
        let mut log = RunLog::default();
        let with_fuel = |at_ms: u64, laps: usize, fuel: u8| Moment {
            fuel: vec![Some(fuel)],
            ..moment(at_ms, &[laps])
        };
        log.passed(0, &with_fuel(20_000, 4, 10));
        log.left(0, &with_fuel(21_800, 4, 30));
        // Through without stopping.
        log.passed(0, &with_fuel(26_000, 5, 25));
        log.left(0, &with_fuel(26_050, 5, 25));
        // Without fuel nothing is refuelled.
        log.passed(1, &moment(26_000, &[5, 5]));
        log.left(1, &moment(28_000, &[5, 5]));
        let events = log.events(None);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, ResultEventKind::Refuel);
        assert_eq!(events[0].lap, 4);
        assert_eq!(events[0].lane, Some(1));
        assert_eq!(events[0].at_s, 20.0);
        assert_eq!(events[0].duration_s, Some(1.8));
    }

    #[test]
    fn events_are_kept_per_heat() {
        let mut log = RunLog::default();
        let in_heat = |heat: usize, at_ms: u64| Moment {
            heat: Some(heat),
            ..moment(at_ms, &[1, 1])
        };
        log.announced(&AnnouncementDto::LeadChange { lane: 0 }, &in_heat(0, 9_000));
        log.announced(&AnnouncementDto::LeadChange { lane: 1 }, &in_heat(1, 3_000));
        assert_eq!(log.events(Some(1))[0].lane, Some(2));
        assert_eq!(log.events(Some(1)).len(), 1);
    }
}
