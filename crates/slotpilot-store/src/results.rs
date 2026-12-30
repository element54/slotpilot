//! Results of finished runs: practice, qualifying, races, each heat of a
//! race in heats and its overall result.
//!
//! A result is a self-contained JSON document in its own versioned format
//! (`slotpilot.result`, described by `schemas/slotpilot.result.v1.schema.json`)
//! with every lap time, so it can be exported as is. The database keeps
//! the document and a few columns to list and group results. Results of one
//! run share a run id: the heats of a race in heats and its overall result
//! are one run, so throwing the run away removes them together.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::calendar::Day;
use crate::certificates::{CertificateTexts, parse_texts};
use crate::command_log::CommandGiver;
use crate::consistency::EntryConsistency;
use crate::csv::csv_row;
use crate::db::{Database, DbError};
use crate::lap_log::UsualLaps;
use crate::namesakes::with_year;
use crate::profile::DeviceId;
use crate::result_bounds::read_document;
use crate::result_corrections::ResultCorrection;
pub use crate::result_penalties::{
    PenaltySource, PenaltyTarget, ResultPenalty, ResultPenaltyError, ResultPenaltyKind,
    ResultPenaltyStatus,
};
use crate::result_track::ResultTrack;

pub const RESULT_FORMAT: &str = "slotpilot.result";
pub const RESULT_VERSION: u32 = 1;

/// A result's id, assigned by the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ResultId(pub i64);

/// What a result is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ResultKind {
    Practice,
    Qualifying,
    /// A race with one driver per lane.
    Race,
    /// One heat of a race in heats.
    Heat,
    /// The overall result of a race in heats.
    Meeting,
}

/// The part of a race in heats a heat belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ResultRound {
    Heats,
    Final,
    /// A heat of a duel of a tournament bracket.
    Bracket,
}

/// Which heat of a race in heats a result is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ResultHeat {
    /// Counting from 1, in driving order over all rounds.
    pub number: usize,
    pub round: ResultRound,
}

/// A profile by id and name, as it was when the run was driven.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ResultProfile {
    pub id: String,
    pub name: String,
}

/// How long the run was meant to last.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResultLength {
    Laps { laps: usize },
    Time { duration_s: f64 },
}

/// A driver as they were named when the run was driven.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ResultDriver {
    pub id: i64,
    pub name: String,
    pub short_name: String,
    /// The year of birth, only where another driver of the run has the
    /// same name: it tells them apart. Missing otherwise, for a driver
    /// without a birth date and in results saved before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false))]
    pub birth_year: Option<i32>,
}

impl ResultDriver {
    /// The name with the year of birth behind it, where the run needs it.
    pub fn shown_name(&self) -> String {
        with_year(&self.name, self.birth_year)
    }
}

/// A team as it was named when the run was driven.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultTeam {
    /// The saved team; missing for drivers put together for the run only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub name: String,
    pub short_name: String,
}

/// Race control handed a team's car to another driver.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultDriverChange {
    /// The race clock of the change.
    pub at_s: f64,
    /// The first lap the new driver completes, counting from 1, as driven
    /// (before corrections).
    pub lap: usize,
    /// The driver who took over, one of the entry's `drivers`.
    pub driver: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ResultCar {
    pub id: i64,
    pub name: String,
}

/// One row of a result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultEntry {
    /// Counting from 1.
    pub position: usize,
    /// The lane, counting from 1; `None` in the overall result of a race
    /// in heats.
    pub lane: Option<usize>,
    pub driver: Option<ResultDriver>,
    pub car: Option<ResultCar>,
    pub laps: usize,
    /// Races and heats: the race clock when the last counted lap was
    /// completed, penalties included; the overall result adds up the
    /// heats. `None` before the first lap, and in practice and qualifying.
    pub time_s: Option<f64>,
    pub best_lap_s: Option<f64>,
    /// The reaction time of the start: from the green to the driver's
    /// first pass at start/finish or a timing point. Only after a start
    /// through a start mode of the start lights, never after a resume;
    /// missing without one, in practice, in the overall result of a race
    /// in heats and in results saved before reaction times were kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reaction_s: Option<f64>,
    /// In a pursuit race, how long after the first green the driver got
    /// their own, in running time (pauses not counted): `time_s` counts
    /// from the first green, so it includes the gap, while the lap times
    /// do not. Missing in any other run and in results saved before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_gap_s: Option<f64>,
    /// In a race ending with the metre lap, how far the entry got on its
    /// last lap, in marks, as race control entered it; in a race in heats
    /// after the driver's last heat only, and in its overall result that
    /// one (added up over the heats in results of up to 0.3.0). On the same
    /// laps more come first. Missing in any other run, in the heats before
    /// a driver's last, if race control ended the run without them, and in
    /// results saved before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metre_lap: Option<u64>,
    /// Penalty time included in `time_s`.
    pub penalty_s: f64,
    /// Reached the end of the run, rather than being classified when race
    /// control ended it.
    pub finished: bool,
    /// The overall result of a race in heats: how many heats the driver
    /// drove; `None` otherwise.
    pub heats: Option<usize>,
    /// The overall result of a race in heats: the driver's place in the
    /// order the heats were planned from, counting from 1, which decides
    /// between drivers whose heats give the same. Missing otherwise and in
    /// results saved before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<usize>,
    /// Every counted lap, in order; empty in the overall result of a race
    /// in heats, whose heats have their own results.
    pub lap_times_s: Vec<f64>,
    /// The laps as timed, before race control corrected them, each with
    /// the race clock it was completed at (in qualifying the time since
    /// the driver's first pass); to correct them again after the run.
    /// Missing in practice and in the overall result of a race in heats.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timed_laps: Vec<ResultTimedLap>,
    /// The laps of `lap_times_s`, counting from 1, whose times say nothing
    /// about the driving, as timed ([`ResultTimedLap::off_pace`]) and
    /// corrected: they count, but are no best lap and part of no figure
    /// worked out from lap times. Missing if there are none and in results
    /// saved before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub laps_off_pace: Vec<usize>,
    /// In a qualifying of several runs (groups, or one after another), the
    /// runs the entry was to drive in, in order; in a practice whose drivers
    /// changed, the entry's stints, each from when they got a lane until
    /// another did. `lap_times_s` and `timed_laps` have the laps of all of
    /// them one after the other. `lane` is then that of the best lap (and
    /// without one that of the last stint in practice). Missing in any
    /// other run and in results saved before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<ResultRun>,
    /// In a result taken over from another race program: how many laps it
    /// counts beyond `lap_times_s`, whose times are not known; negative if
    /// it counts fewer than there are times.
    #[serde(default, skip_serializing_if = "is_none_untimed")]
    pub untimed_laps: i64,
    /// The best lap another race program named that is none of the laps with
    /// a time, kept only while a penalty or a correction made `best_lap_s`
    /// another one, to have it again once that is taken back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named_best_lap_s: Option<f64>,
    /// Laps taken off by penalties; `laps` is without them. In
    /// qualifying, the best laps struck: `best_lap_s` is the best of the
    /// rest.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub laps_deducted: usize,
    /// Disqualified: classified last.
    #[serde(default, skip_serializing_if = "is_false")]
    pub disqualified: bool,
    /// Sector times and top speeds of the laps that measured any, by lap
    /// as driven (before corrections). Missing without timing points and
    /// speed traps and in the overall result of a race in heats.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lap_timing: Vec<ResultLapTiming>,
    /// The scale of the car as the denominator of 1:n (the race profile's,
    /// else the car's), to scale speeds up; missing if unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    /// The pit stops, in order; missing when none and in the overall
    /// result of a race in heats.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pit_stops: Vec<ResultPitStop>,
    /// The team of the entry; `driver` is then the driver who started.
    /// Missing for a single driver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<ResultTeam>,
    /// Every driver of the team, in the order offered; missing for a
    /// single driver.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drivers: Vec<ResultDriver>,
    /// The team's driver changes, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub driver_changes: Vec<ResultDriverChange>,
    /// The driver of each of `lap_times_s` (the one at the controller when
    /// the lap was completed), by id; missing for a single driver.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lap_drivers: Vec<i64>,
    /// What the tires did, in a run with tire wear; missing without, and
    /// in the overall result of a race in heats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tires: Option<ResultTires>,
    /// In a knock-out race (or the knock-out final of a race in heats),
    /// when the entry was knocked out; missing for anyone not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knocked_out: Option<ResultKnockout>,
    /// In the overall result of a tournament bracket, the places the entry
    /// shares with others out in the same round (e.g. 5th to 8th);
    /// `position` still counts on one by one. Missing for a place of one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_place: Option<ResultSharedPlace>,
    /// What the fuel and tire gauges showed, in a run with fuel or tire
    /// wear (see [`RaceResult::gauges`]); missing without, in the overall
    /// result of a race in heats and in results saved before levels were
    /// kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levels: Option<ResultLevels>,
}

/// Places shared by the entries out in the same round of a tournament
/// bracket: from `from` to `to`, both included, counting from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct ResultSharedPlace {
    pub from: usize,
    pub to: usize,
}

/// The tournament bracket of a race in heats driven as one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultBracket {
    /// How many rounds it has, the final's included.
    pub rounds: usize,
    /// Every duel, round by round from the top of the bracket, the match
    /// for third place last.
    pub duels: Vec<ResultDuel>,
}

/// A duel of a tournament bracket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultDuel {
    /// Counting from 1; the last round is the final's.
    pub round: usize,
    /// The match for third place.
    #[serde(default, skip_serializing_if = "is_false")]
    pub third_place: bool,
    /// Both sides; the first began its first run on the first lane of
    /// the duel's pair.
    pub sides: Vec<ResultDuelSide>,
    /// The numbers of the heats of its two runs (see
    /// [`ResultHeat::number`]); missing for a duel won without a race or
    /// not planned.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heats: Vec<usize>,
    /// Which of `sides` won, counting from 0; missing while undecided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winner: Option<usize>,
}

/// Who was on one side of a duel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ResultDuelSide {
    /// A driver (or team), by the id of the entry's driver, with the
    /// figures of both runs.
    Entrant {
        driver: i64,
        /// The seed, counting from 1.
        seed: usize,
        /// Laps of both runs added up, but a run disqualified in.
        laps: usize,
        /// The race clocks of the last laps of both runs added up, but a
        /// run disqualified in; `None` without a lap.
        time_s: Option<f64>,
        #[serde(default, skip_serializing_if = "is_false")]
        disqualified: bool,
    },
    /// Nobody: a bye.
    Bye,
    /// Never known: the bracket ended before.
    Open,
}

/// When an entry was knocked out of a knock-out race.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct ResultKnockout {
    /// The laps the entry had then, without those taken off.
    pub lap: usize,
    /// The race clock then, in seconds.
    pub at_s: f64,
    /// The section that ended, counting from 1.
    pub section: usize,
}

/// What the tires of an entry did in a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultTires {
    /// The tire changes, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<ResultTireChange>,
    /// Penalty time for laps on worn tires or the wrong type, included in
    /// `penalty_s`.
    pub penalty_s: f64,
    /// Laps driven on worn tires, counted or not.
    pub worn_laps: usize,
    /// Laps driven on the wrong type for the weather.
    pub wrong_type_laps: usize,
}

/// A change of tires.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultTireChange {
    /// The laps the driver had completed.
    pub lap: usize,
    /// The race clock when it was done, in seconds.
    pub at_s: f64,
    /// The type put on.
    pub tires: TireKind,
}

/// A type of tires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TireKind {
    Slick,
    Rain,
}

/// A phase of rain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultRain {
    /// The race clock when it began and ended, in seconds; `to_s` is
    /// `None` if it rained until the end.
    pub from_s: f64,
    pub to_s: Option<f64>,
}

impl ResultEntry {
    /// The best lap that is none of the laps with a time, in seconds, as
    /// only results taken over from another race program name one: the best
    /// lap of a run measured here is always one of its laps. To be asked
    /// before a penalty or a correction changes the entry.
    pub(crate) fn best_beyond_laps(&self) -> Option<f64> {
        let timed = self.timed_laps.iter().map(|lap| lap.time_s);
        let mut laps = self.lap_times_s.iter().copied().chain(timed);
        self.named_best_lap_s
            .or_else(|| self.best_lap_s.filter(|&best| laps.all(|lap| best < lap)))
    }

    /// The laps that belong together, and are corrected and struck together:
    /// those of each run of a qualifying and each stint of a practice, else
    /// all of them.
    pub(crate) fn stints(&self) -> Vec<Stint> {
        if self.runs.is_empty() {
            return vec![Stint {
                run: None,
                lane: self.lane,
                laps: 0..self.lap_times_s.len(),
                timed: 0..self.timed_laps.len(),
            }];
        }
        let (mut laps, mut timed) = (0, 0);
        self.runs
            .iter()
            .map(|run| {
                let stint = Stint {
                    run: Some(run.run),
                    lane: Some(run.lane),
                    laps: laps..laps.saturating_add(run.laps).min(self.lap_times_s.len()),
                    timed: timed..(timed.saturating_add(run.timed_laps)).min(self.timed_laps.len()),
                };
                (laps, timed) = (stint.laps.end, stint.timed.end);
                stint
            })
            .collect()
    }

    /// The lane lap `index` (from 0) of `lap_times_s` was driven on.
    pub fn lane_of_lap(&self, index: usize) -> Option<usize> {
        let mut stints = self.stints().into_iter();
        stints
            .find(|stint| stint.laps.contains(&index))
            .map_or(self.lane, |stint| stint.lane)
    }

    /// The lane lap `lap` (from 1) as driven, before corrections, was
    /// driven on.
    pub fn lane_of_driven_lap(&self, lap: usize) -> Option<usize> {
        self.stint_of_driven_lap(lap)
            .map_or(self.lane, |stint| stint.lane)
    }

    /// The stint of lap `lap` (from 1) as driven, before corrections.
    fn stint_of_driven_lap(&self, lap: usize) -> Option<Stint> {
        let index = lap.checked_sub(1)?;
        // Practice, which is never corrected, keeps no laps as timed.
        let as_counted = self.timed_laps.is_empty();
        self.stints().into_iter().find(|stint| {
            let laps = if as_counted {
                &stint.laps
            } else {
                &stint.timed
            };
            laps.contains(&index)
        })
    }

    /// The car lap `index` (from 0) of `lap_times_s` was driven with.
    pub fn car_of_lap(&self, index: usize) -> Option<&ResultCar> {
        let stint = self.stints().into_iter().find(|s| s.laps.contains(&index));
        self.car_in(stint.and_then(|stint| stint.run))
    }

    /// The car lap `lap` (from 1) as driven, before corrections, was driven
    /// with.
    pub fn car_of_driven_lap(&self, lap: usize) -> Option<&ResultCar> {
        self.car_in(self.stint_of_driven_lap(lap).and_then(|stint| stint.run))
    }

    /// The car driven in run (or stint) `run`.
    pub(crate) fn car_in(&self, run: Option<usize>) -> Option<&ResultCar> {
        match self.runs.iter().find(|r| Some(r.run) == run) {
            Some(own) if own.without_car => None,
            own => own.and_then(|run| run.car.as_ref()).or(self.car.as_ref()),
        }
    }

    /// The entry in run `run` of a qualifying of several, alone: its laps
    /// and lane there; `None` if it did not take part.
    fn of_run(&self, run: usize) -> Option<ResultEntry> {
        let stint = self
            .stints()
            .into_iter()
            .find(|stint| stint.run == Some(run))?;
        // Laps counted on from the runs before.
        let (laps, timed) = (stint.laps, stint.timed);
        Some(ResultEntry {
            lane: stint.lane,
            laps: laps.len(),
            laps_off_pace: (self.laps_off_pace.iter())
                .filter_map(|lap| lap.checked_sub(laps.start))
                .filter(|&lap| 1 <= lap && lap <= laps.len())
                .collect(),
            lap_timing: (self.lap_timing.iter())
                .filter(|timing| timed.contains(&timing.lap.saturating_sub(1)))
                .map(|timing| ResultLapTiming {
                    lap: timing.lap - timed.start,
                    ..timing.clone()
                })
                .collect(),
            lap_times_s: self.lap_times_s[laps].to_vec(),
            timed_laps: self.timed_laps[timed].to_vec(),
            // Which run a stop was in, only the event log says.
            pit_stops: Vec::new(),
            best_lap_s: None,
            named_best_lap_s: None,
            runs: Vec::new(),
            ..self.clone()
        })
    }

    /// Whether the entry drove on lane `lane` in run `run` of a qualifying;
    /// `None` if it does not say.
    fn drove_in(&self, run: Option<usize>, lane: usize) -> Option<bool> {
        let run = run.filter(|_| !self.runs.is_empty())?;
        Some(self.runs.iter().any(|r| (r.run, r.lane) == (run, lane)))
    }

    /// Makes the best lap the best of what is left of each run once the
    /// `struck` best laps of it (by run, in order) are struck, and the lane
    /// that of its run.
    pub(crate) fn set_best_of_runs(&mut self, struck: &[usize]) {
        let best = self
            .stints()
            .into_iter()
            .zip(struck)
            .filter_map(|(stint, &struck)| {
                let mut laps = self.lap_times_s[stint.laps].to_vec();
                laps.sort_by(f64::total_cmp);
                laps.get(struck).map(|&lap| (lap, stint.lane))
            })
            // Of equal laps the one driven first.
            .min_by(|a, b| a.0.total_cmp(&b.0));
        self.best_lap_s = best.map(|(lap, _)| lap);
        self.lane = best
            .map(|(_, lane)| lane)
            .or_else(|| self.runs.first().map(|run| Some(run.lane)))
            .flatten();
    }

    /// Makes the best lap that of the laps with a time and of `named`
    /// ([`Self::best_beyond_laps`]) once the `struck` best of them are
    /// struck. `named` is kept beside it unless the best lap says it. No
    /// lap off pace is one.
    pub(crate) fn set_best_lap(&mut self, named: Option<f64>, struck: usize) {
        let mut laps: Vec<f64> = self
            .laps_at_pace()
            .map(|(_, time)| time)
            .chain(named)
            .collect();
        laps.sort_by(f64::total_cmp);
        self.best_lap_s = laps.get(struck).copied();
        self.named_best_lap_s = None;
        if self.best_beyond_laps() != named {
            self.named_best_lap_s = named;
        }
    }

    /// Whether the time of lap `index` (from 0) of `lap_times_s` says
    /// nothing ([`Self::laps_off_pace`]).
    pub fn is_off_pace(&self, index: usize) -> bool {
        self.laps_off_pace.contains(&(index + 1))
    }

    /// The laps of `lap_times_s` whose times say something, each with its
    /// index: what best laps, records and averages are of.
    pub fn laps_at_pace(&self) -> impl Iterator<Item = (usize, f64)> + '_ {
        (self.lap_times_s.iter().copied().enumerate())
            .filter(|&(index, _)| !self.is_off_pace(index))
    }

    /// The driver who completed lap `index` (from 0) of `lap_times_s`.
    pub fn lap_driver(&self, index: usize) -> Option<&ResultDriver> {
        match self.lap_drivers.get(index) {
            Some(id) => self.team_driver(*id),
            None => self.driver.as_ref(),
        }
    }

    /// The driver at the controller during lap `lap` (from 1) as driven,
    /// before corrections, as sector times and top speeds count them.
    pub fn driver_of_driven_lap(&self, lap: usize) -> Option<&ResultDriver> {
        match self
            .driver_changes
            .iter()
            .rev()
            .find(|change| change.lap <= lap)
        {
            Some(change) => self.team_driver(change.driver),
            None => self.driver.as_ref(),
        }
    }

    /// The driver at the controller at race clock `end_s`: the last change
    /// before it decides.
    pub fn driver_at(&self, end_s: f64) -> Option<i64> {
        self.driver_changes
            .iter()
            .rev()
            .find(|change| change.at_s < end_s)
            .map(|change| change.driver)
            .or(self.driver.as_ref().map(|driver| driver.id))
    }

    /// The team's name as shown: that of drivers put together for the run
    /// is their names, with the years of birth the run needs; `None`
    /// without a team.
    pub fn shown_team_name(&self) -> Option<String> {
        let team = self.team.as_ref()?;
        let joined = |name: fn(&ResultDriver) -> String| {
            self.drivers
                .iter()
                .map(name)
                .collect::<Vec<_>>()
                .join(" / ")
        };
        // A team of another installation may be unknown here and keep its
        // own name.
        if team.id.is_none() && joined(|driver| driver.name.clone()) == team.name {
            return Some(joined(ResultDriver::shown_name));
        }
        Some(team.name.clone())
    }

    fn team_driver(&self, id: i64) -> Option<&ResultDriver> {
        self.drivers
            .iter()
            .chain(self.driver.as_ref())
            .find(|driver| driver.id == id)
    }
}

/// A pit stop: a stop at the lane's refuel point long enough to count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultPitStop {
    /// The laps the driver had completed when it began.
    pub lap: usize,
    /// The race clock when the car arrived, in seconds.
    pub at_s: f64,
    /// How long it stood, in seconds.
    pub stood_s: f64,
}

/// What one lap measured besides its time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultLapTiming {
    /// The lap as driven, counting from 1.
    pub lap: usize,
    /// Sector times by sector (sector 1 first); `null` for a sector not
    /// timed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sectors_s: Vec<Option<f64>>,
    /// The model's own top speed in metres per second.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_speed_m_s: Option<f64>,
}

/// A lap as timed: how long it took and the race clock it ended at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultTimedLap {
    pub time_s: f64,
    pub end_s: f64,
    /// The lap counts, but its time says nothing about the driving: it was
    /// begun in the heat before, or completed rolling out after the time.
    /// Missing: false, as in results saved before.
    #[serde(default, skip_serializing_if = "is_false")]
    pub off_pace: bool,
}

/// The laps of an entry in one run of a qualifying of several, or in one
/// stint of a practice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct ResultRun {
    /// Which run (group), counting from 1 in driving order. In practice,
    /// which stint of all drivers: those of the lanes at the start first,
    /// then one for every change of a lane.
    pub run: usize,
    /// The lane driven on, counting from 1.
    pub lane: usize,
    /// How many of `lap_times_s` are of it.
    pub laps: usize,
    /// How many of `timed_laps` are of it; 0 in practice, which keeps none.
    pub timed_laps: usize,
    /// The car driven, where it is not the entry's: in practice, whose
    /// entries have the car of their best lap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub car: Option<ResultCar>,
    /// No car was named for it, though the entry has one: in practice, of a
    /// driver who got their car later.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub without_car: bool,
}

/// The laps of an entry that belong together, see [`ResultEntry::stints`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stint {
    /// Of a qualifying of several or a practice whose drivers changed,
    /// counting from 1.
    pub run: Option<usize>,
    pub lane: Option<usize>,
    /// Which of `lap_times_s`.
    pub laps: std::ops::Range<usize>,
    /// Which of `timed_laps`.
    pub timed: std::ops::Range<usize>,
}

fn is_none_untimed(laps: &i64) -> bool {
    *laps == 0
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_true(value: &bool) -> bool {
    *value
}

fn yes() -> bool {
    true
}

/// What a race event is about, as the analysis lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultEventKind {
    /// Race control paused the run.
    Pause,
    /// A chaos button paused the run.
    Chaos,
    /// A chaos switch was switched off again, of `lane` or of none.
    ChaosOff,
    /// The connection to the track controller broke, which paused the run.
    ConnectionLost,
    /// A car passed start/finish while the start lights were red.
    FalseStart,
    /// The clock of a time race ran out.
    TimeUp,
    PersonalBest,
    FastestLap,
    /// A lane's lap beat the fastest lap of every run saved before on the
    /// track profile.
    TrackRecord,
    /// A lane took the lead.
    LeadChange,
    /// A lane started the lap that can end its race.
    FinalLap,
    Finished,
    FuelLow,
    FuelEmpty,
    /// A car stood at its lane's refuel point and took fuel; `place` says
    /// where.
    Refuel,
    /// A car reached its lane's refuel point apart from start/finish: a
    /// refuel sensor or the entry of a refuel zone (`place`).
    RefuelEnter,
    /// A car left its lane's refuel point apart from start/finish.
    RefuelExit,
    /// A car passed start/finish; `pass` says whether and how it counted.
    Pass,
    /// A lane's start/finish sensor seems to bounce: more of its passes
    /// were rejected as too soon within a few laps than the track profile
    /// allows. Logged once per bout, for race control.
    SensorBounce,
    /// A car passed a timing point between start/finish and start/finish;
    /// `sector` says which.
    Sector,
    /// A sector of a lap was timed: `sector` says which, `time_s` how long
    /// it took.
    SectorTime,
    /// A car's speed was measured in its lane's speed trap: `speed_m_s`.
    Speed,
    /// A car set the highest speed of the run so far (`speed_m_s`).
    TopSpeed,
    /// A car made a pit stop: it stood `duration_s` at its lane's refuel
    /// point (`place`); `at_s` is when it arrived.
    PitStop,
    /// A team car went to another driver (`driver`), by race control or
    /// as planned.
    DriverChange,
    /// A driver of a team drove longer at a stretch than the race profile
    /// allows.
    StintTooLong,
    /// A team made fewer driver changes than the race profile asks for.
    TooFewChanges,
    /// A driver (`driver`) of a team drove less of its time than the race
    /// profile asks for.
    DrivingShareShort,
    /// The run, the heat or the qualifying run started.
    Start,
    /// Race control resumed the run after a pause.
    Resume,
    /// Race control ended the run (or the heat, the qualifying run) and
    /// its result stands.
    End,
    /// Race control threw a run away before this one began.
    Discarded,
    /// Race control restarted the run; this one began afresh.
    Restarted,
    /// Race control threw the heat away before it was driven again.
    HeatDiscarded,
    /// The start lights began to count down.
    Countdown,
    /// The start lights went out.
    LightsOut,
    /// The countdown of the start lights was called off.
    CountdownAborted,
    /// The track power was switched on.
    PowerOn,
    /// The track power was switched off.
    PowerOff,
    /// The connection to the track controller is back.
    ConnectionRestored,
    /// The connection to a device of the track broke and its connector
    /// tries to reach it again; the run goes on meanwhile.
    ConnectionInterrupted,
    /// A driver got a penalty; `penalty` says which.
    Penalty,
    /// Race control took a penalty back; `penalty` says which.
    PenaltyRevoked,
    /// A driver served a stop-and-go; `penalty` says which.
    StopAndGoServed,
    /// A stop-and-go was not served in time and became a time penalty.
    StopAndGoReplaced,
    /// Race control corrected a lane's laps; `correction` says how.
    Correction,
    /// Race control took a correction back; `correction` says which.
    CorrectionRevoked,
    /// The tires of a lane wore down to one of the race profile's reminder
    /// levels.
    TiresLow,
    /// The tires of a lane wore below the race profile's worn level.
    TiresWorn,
    /// A car got new tires (`tires`) at its lane's refuel point.
    TireChange,
    /// Rain or dry weather was announced to come in `duration_s`; `tires`
    /// says which: `rain` for rain.
    RainWarning,
    /// Rain began.
    RainStart,
    /// Rain ended.
    RainEnd,
    /// In a knock-out race the section ends soon, and the lane is last.
    KnockoutWarning,
    /// In a knock-out race the lane was knocked out.
    KnockedOut,
    /// In practice, race control put a driver (`driver`) on the lane: they
    /// drive on it from here on, with the stint `run`.
    PutOnLane,
    /// In practice, race control took the driver (`driver`) off the lane,
    /// and nobody has it from here on.
    TakenOffLane,
    /// The driver of the lane passed start/finish or a timing point for
    /// the first time after the green of a start through a start mode;
    /// `time_s` is the reaction time.
    Reaction,
    /// In a pursuit race the lane got its own green, after its start gap.
    LaneGreen,
}

/// What became of a pass at start/finish (or of an ignored one at a
/// timing point).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PassStatus {
    /// The first pass: timing starts, no lap yet.
    Started,
    /// A lap was counted.
    Lap,
    /// The lap was counted and was the lane's last.
    Finished,
    /// A lap was counted with a penalty, since it was driven on an empty
    /// tank, on worn tires or on the wrong tires for the weather.
    Penalty,
    /// Not counted: sooner than the minimum lap time after the last pass.
    TooSoon,
    /// Not counted: earlier than the last counted pass. A timing point
    /// earlier than the last pass, reported late by its device.
    OutOfOrder,
    /// Not counted: the run was paused.
    Paused,
    /// Not counted: the lane had finished already.
    AfterFinish,
    /// Not counted: the run was over.
    Over,
    /// Not counted: the lap was driven on an empty tank.
    EmptyTank,
    /// Not counted: nobody drives on the lane in this run or heat.
    NotInRun,
    /// Not counted: between two qualifying runs or heats.
    BetweenRuns,
    /// Not counted: the driver was disqualified.
    Disqualified,
    /// Not counted: the lap was driven on worn tires.
    WornTires,
    /// Not counted: the driver was knocked out of a knock-out race.
    KnockedOut,
    /// Not counted: in a pursuit race, before the lane's own green. The
    /// first such pass after the first green is a false start.
    BeforeGreen,
}

/// Where a car refuels: its lane's refuel point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefuelPlace {
    /// Over the start/finish sensor.
    StartFinish,
    /// Over a refuel sensor of its own.
    Sensor,
    /// In a refuel zone.
    Zone,
}

/// Something that happened during a run, for the analysis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultEvent {
    pub kind: ResultEventKind,
    /// The race clock when it happened: since the start of the run (of
    /// the heat, of the qualifying run); negative before the start, e.g.
    /// for the countdown of the start lights.
    pub at_s: f64,
    /// The lap it belongs to, counting from 1: a lane's event the lane's
    /// laps so far (the lap under way for its final lap and a false
    /// start), a pause and the end of the time the lap under way of the
    /// leader.
    pub lap: usize,
    /// The lane, counting from 1; `None` for an event of the whole race
    /// (a chaos button without a lane among them).
    pub lane: Option<usize>,
    /// Every lane of a chaos button or switch that several lanes share,
    /// counting from 1, in order; `lane` is the first of them. Missing for
    /// one of a single lane or of none, and for every other event.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<usize>,
    /// The lap time of a personal best or fastest lap.
    pub time_s: Option<f64>,
    /// How long a pause lasted or a car stood to refuel; `None` while it
    /// lasts.
    pub duration_s: Option<f64>,
    /// The position a lane finished in.
    pub position: Option<usize>,
    /// What became of a pass; only for a pass at start/finish, or at a
    /// timing point that was ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass: Option<PassStatus>,
    /// Where a car refuelled or reached and left its refuel point; only
    /// for those events.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<RefuelPlace>,
    /// The penalty (its id in the result's `penalties`) an event about a
    /// penalty is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub penalty: Option<usize>,
    /// The correction (its id in the result's `corrections`) an event
    /// about a correction is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correction: Option<usize>,
    /// The timing point (counting from 1, start/finish not among them) a
    /// car passed; only for a sector. For a sector time the sector timed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sector: Option<usize>,
    /// The model's own speed in metres per second; only for a speed and a
    /// top speed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_m_s: Option<f64>,
    /// The driver (by id) of a team an event is about: who took over at a
    /// driver change, who drove too little of the team's time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<i64>,
    /// The device of the track profile an event is about, e.g. one whose
    /// connection was lost or restored, or the one that reported a pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<ResultDevice>,
    /// Who gave the command the event is about; missing for an event no
    /// command made, and for one without a login (chaos).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<CommandGiver>,
    /// The tires put on at a tire change, and what comes at a rain
    /// warning (`rain` for rain, `slick` for dry weather); only for those.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tires: Option<TireKind>,
    /// The run it belongs to, counting from 1, in a qualifying of several,
    /// each with a race clock of its own; in a practice whose drivers
    /// changed, the stint an event on a lane belongs to, whose laps `lap`
    /// counts. Missing in any other run and in results saved before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<usize>,
}

impl ResultEvent {
    /// The lanes it is about, counting from 1: usually one or, for an
    /// event of the whole race, none.
    pub fn every_lane(&self) -> &[usize] {
        if self.lanes.is_empty() {
            self.lane.as_slice()
        } else {
            &self.lanes
        }
    }
}

impl ResultEventKind {
    /// Whether race control's commands make it, so the event names who
    /// gave the command; a chaos input, a lost connection or the race
    /// profile may make some of them too, which then name nobody.
    pub fn is_command(self) -> bool {
        matches!(
            self,
            Self::Start
                | Self::Pause
                | Self::Resume
                | Self::End
                | Self::Discarded
                | Self::Restarted
                | Self::HeatDiscarded
                | Self::Countdown
                | Self::CountdownAborted
                | Self::DriverChange
                | Self::PutOnLane
                | Self::TakenOffLane
                | Self::Penalty
                | Self::PenaltyRevoked
                | Self::Correction
                | Self::CorrectionRevoked
        )
    }
}

/// A device of the track profile, as a result's event names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultDevice {
    pub id: DeviceId,
    /// Its name in the track profile when the run was driven.
    pub name: String,
}

/// The result of one finished run, best first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RaceResult {
    pub format: String,
    pub version: u32,
    pub kind: ResultKind,
    /// For a heat of a race in heats.
    pub heat: Option<ResultHeat>,
    /// When the run began and ended, in UTC (host clock, for the record
    /// only; lap times come from the track controller).
    pub started_at: String,
    pub ended_at: String,
    pub track: ResultTrack,
    /// For a mini race, set up without a race profile, id and name are
    /// empty.
    pub race_profile: ResultProfile,
    /// A mini race: a race set up without a race profile.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mini: bool,
    /// `None` for open-ended practice and knock-out races.
    pub length: Option<ResultLength>,
    pub entries: Vec<ResultEntry>,
    /// Race events in the order they happened.
    pub events: Vec<ResultEvent>,
    /// Every penalty given in the run or afterwards, in order, also those
    /// taken back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub penalties: Vec<ResultPenalty>,
    /// Every correction of laps made in the run, in order, also those
    /// taken back; the entries show the laps corrected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corrections: Vec<ResultCorrection>,
    /// For a heat of a race in heats: the standings of its round right
    /// after it, the heats until it added up (as the overall result, without
    /// lanes and lap times). Missing for anything else.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standings_after: Vec<ResultEntry>,
    /// What placed the entries of a race, a heat or the overall result of
    /// a race in heats; written only for a consistency race.
    #[serde(default, skip_serializing_if = "ResultRanking::is_distance")]
    pub ranking: ResultRanking,
    /// The phases of rain, in order; missing without rain.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rain: Vec<ResultRain>,
    /// The overall result of a tournament bracket: its duels; missing for
    /// anything else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bracket: Option<ResultBracket>,
    /// What the race views showed of the race profile's fuel and tires,
    /// to replay their gauges with each entry's [`ResultEntry::levels`];
    /// missing without fuel and tire wear and in results saved before
    /// levels were kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauges: Option<ResultGauges>,
    /// A race or heat whose time ran out for the metre lap: the cars
    /// stopped wherever they were, so nobody crossed a finish, also where
    /// no metre lap was entered, as in a heat that was nobody's last. Of
    /// the overall result of a race in heats, that one of its heats ended
    /// so. Missing otherwise and in results saved before, which tell it by
    /// their metre laps ([`RaceResult::ended_by_metre_lap`]).
    #[serde(default, skip_serializing_if = "is_false")]
    pub metre_lap_end: bool,
    /// Of a race with metre laps ([`ResultEntry::metre_lap`]), how many
    /// marks a lap had in the track profile when it was driven, so that
    /// its metre laps look the same whatever the profile says later;
    /// missing if the profile did not say, in any other run and in results
    /// saved before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marks_per_lap: Option<u32>,
}

/// The race profile's fuel and tires as the race views showed them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultGauges {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuel: Option<ResultFuelGauge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tires: Option<ResultTireGauge>,
}

/// The fuel rules a tank gauge shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultFuelGauge {
    /// Percent of a full tank a lap uses normally.
    pub per_lap: f64,
    /// At or below this level (percent) the tank shows as low.
    pub low_level: f64,
    /// The levels (whole percent) drivers are reminded to refuel at.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reminders: Vec<u8>,
    /// Fuel used by driving style ([`ResultLapLevel::pace`]).
    #[serde(default, skip_serializing_if = "is_false")]
    pub by_style: bool,
}

/// The tire rules a tire gauge shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultTireGauge {
    /// Percent of new tires a lap wears normally.
    pub per_lap: f64,
    /// Below this level (percent) tires are worn.
    pub worn_level: f64,
    /// The levels (whole percent) drivers are reminded to change tires at.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reminders: Vec<u8>,
    /// How long a car stands at its refuel point for new tires, in seconds.
    pub change_s: f64,
    /// Tires worn by driving style ([`ResultLapLevel::pace`]).
    #[serde(default, skip_serializing_if = "is_false")]
    pub by_style: bool,
    /// Whether the tires wore; false for tires that only had a type (rain
    /// without tire wear), whose other fields then mean nothing. Missing:
    /// true, as in results saved before.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub wear: bool,
}

/// What the fuel and tire gauges of an entry showed during the run: the
/// levels at the start and after every lap, and the fuel taken in. Tire
/// changes are in [`ResultEntry::tires`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultLevels {
    pub start: ResultLevel,
    /// Every lap completed, counted or not, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub laps: Vec<ResultLapLevel>,
    /// The fuel taken in at the refuel point, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refuels: Vec<ResultRefuel>,
}

/// Fuel and tires in percent; each missing without.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultLevel {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuel: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tires: Option<f64>,
}

/// The levels a lap left.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultLapLevel {
    /// The race clock when it was completed, in seconds.
    pub at_s: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fuel: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tires: Option<f64>,
    /// By driving style, the factor on the normal amount the lap used, if
    /// the lap was judged by it; missing for the normal amount.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pace: Option<f64>,
}

/// Fuel taken in: from `from_s` to `to_s` on the race clock the tank rose
/// evenly from `from` to `to` percent (at once where both times are the
/// same).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultRefuel {
    pub from_s: f64,
    pub to_s: f64,
    pub from: f64,
    pub to: f64,
}

/// What placed the entries of a result.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ResultRanking {
    /// Most laps, then who completed them first; practice and qualifying
    /// by their own rules.
    #[default]
    Distance,
    /// A consistency race: the smallest spread of the lap times, every lap
    /// but the first of each run, with time penalties on top.
    Consistency,
    /// A knock-out race: whoever is still in first, then the knocked out,
    /// the last to go first ([`ResultEntry::knocked_out`]).
    Knockout,
    /// The overall result of a tournament bracket: by the round each entry
    /// went out in, sharing places ([`ResultEntry::shared_place`]), as
    /// [`RaceResult::bracket`] shows.
    Bracket,
}

impl ResultRanking {
    fn is_distance(&self) -> bool {
        *self == ResultRanking::Distance
    }
}

/// A saved result, as results are listed.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedResult {
    pub id: ResultId,
    /// The run the result belongs to.
    pub run: String,
    pub result: RaceResult,
    /// The texts on its certificates, if race control set them.
    pub certificate: Option<CertificateTexts>,
    /// Imported from another installation: it counts for no records, and
    /// its best laps go under a track of its own in the statistics.
    pub imported: bool,
    /// Brought by a data import from another race program: driven here,
    /// before.
    pub past: Option<Past>,
    /// The name race control gave its run, if any ([`crate::run_names`]).
    pub name: Option<String>,
}

/// Marks results of this track's own past, brought by a data import from
/// another race program, and keeps the day totals of imported laps apart by
/// drive, so taking an import back takes its share too.
pub(crate) const OWN_PAST: &str = "
ALTER TABLE results ADD COLUMN import INTEGER;
ALTER TABLE results ADD COLUMN records_from_ms INTEGER;

ALTER TABLE lap_day_totals RENAME TO lap_day_totals_before;
CREATE TABLE lap_day_totals (
    -- The day as the computer's time zone had it, `2026-12-24`.
    day TEXT NOT NULL,
    -- Empty, and lane 0, if unknown.
    track TEXT NOT NULL,
    lane INTEGER NOT NULL,
    kind TEXT NOT NULL,
    -- The drive of imported laps, 0 for all others.
    drive INTEGER NOT NULL DEFAULT 0,
    laps INTEGER NOT NULL,
    -- Those of them that counted.
    counted INTEGER NOT NULL,
    time_ms INTEGER NOT NULL,
    distance_mm INTEGER NOT NULL,
    -- Those of them whose lane length was not known.
    without_length INTEGER NOT NULL,
    PRIMARY KEY (day, track, lane, kind, drive)
) STRICT, WITHOUT ROWID;
INSERT INTO lap_day_totals (day, track, lane, kind, laps, counted, time_ms, distance_mm,
        without_length)
    SELECT day, track, lane, kind, laps, counted, time_ms, distance_mm, without_length
    FROM lap_day_totals_before;
DROP TABLE lap_day_totals_before;
";

/// What is special about a result of this track's own past.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Past {
    /// The import that brought it.
    pub import: i64,
    /// Its laps count for records if they took at least this long; `None`:
    /// it counts for none.
    pub records_from_ms: Option<u32>,
}

impl SavedResult {
    /// Whether its laps count for the records of its track, if they are
    /// long enough to be credible.
    pub fn counts_for_records(&self) -> bool {
        self.records_from_s().is_some()
    }

    /// The shortest lap of it that counts for the records of its track;
    /// `None` if none does: a result of another installation, or one of the
    /// past that is not to count, or practice of the past.
    pub(crate) fn records_from_s(&self) -> Option<f64> {
        match self.past {
            _ if self.imported => None,
            None => Some(0.0),
            Some(_) if self.result.kind == ResultKind::Practice => None,
            Some(past) => past.records_from_ms.map(|ms| f64::from(ms) / 1_000.0),
        }
    }

    /// Whether what laps usually take on its track decides which of its best
    /// laps the statistics believe ([`run_facts`](crate::run_facts)).
    pub fn needs_usual_laps(&self) -> bool {
        !self.imported
            && self.result.kind != ResultKind::Meeting
            && (self.past).is_some_and(|past| past.records_from_ms.is_none())
    }

    /// The shortest best lap of it that the statistics believe, in seconds:
    /// for a result of the past what its import says, else half of what
    /// laps `usual`ly take on its track; 0 if neither is known, for one
    /// measured here, whose lanes have a shortest lap time of their own, and
    /// for one of another installation.
    pub(crate) fn credible_from_s(&self, usual: &UsualLaps) -> f64 {
        let past = self.past.filter(|_| !self.imported);
        let from_ms = past.and_then(|past| {
            (past.records_from_ms).or_else(|| usual.shortest_ms(&self.result.track.id))
        });
        from_ms.map_or(0.0, |ms| f64::from(ms) / 1_000.0)
    }

    /// The best lap in seconds that `entry` names but none of its single
    /// laps is, among those that took `from` seconds or longer, and who
    /// drove it: `None` for a team of which nobody knows who did. Results
    /// taken over from another race program often name a best lap without
    /// the times of all laps; one measured here has every lap there is a
    /// time for, so only those count. There is none for a disqualified
    /// entry, one of which nobody knows who drove it, and in an overall
    /// result, whose heats have it.
    pub(crate) fn named_best<'a>(
        &self,
        entry: &'a ResultEntry,
        from: f64,
    ) -> Option<(f64, Option<&'a ResultDriver>)> {
        let taken_over = self.past.is_some() || entry.untimed_laps != 0;
        if !taken_over || entry.disqualified || self.result.kind == ResultKind::Meeting {
            return None;
        }
        let credible = |time: f64| time.is_finite() && time > 0.0 && time >= from;
        let best = entry.best_lap_s.filter(|&best| credible(best))?;
        if (entry.lap_times_s.iter()).any(|&time| credible(time) && time <= best) {
            return None;
        }
        let driver = match (&entry.driver, &entry.drivers[..], &entry.team) {
            (Some(driver), [], None) => Some(driver),
            (Some(driver), [only], _) if only.id == driver.id => Some(driver),
            (None, [only], _) => Some(only),
            (None, [], None) => return None,
            _ => None,
        };
        Some((best, driver))
    }
}

impl SavedResult {
    /// Whether it was saved here after others driven later: taken over from
    /// another race program or another installation.
    fn came_later(&self) -> bool {
        self.past.is_some() || self.imported
    }
}

/// Puts `results` in the order they were driven, oldest first: the order
/// they were saved in, unless some were driven before they came here.
pub(crate) fn in_driving_order(results: &mut [&SavedResult]) {
    if results.iter().any(|saved| saved.came_later()) {
        results
            .sort_by(|a, b| (a.result.started_at.cmp(&b.result.started_at)).then(a.id.cmp(&b.id)));
    } else {
        results.sort_by_key(|saved| saved.id);
    }
}

/// Counts every change to the saved results of any database opened by this
/// process, and every database opened (a restore opens another).
static RESULTS_STAMP: AtomicU64 = AtomicU64::new(0);

/// Notes that saved results may have changed.
pub(crate) fn results_touched() {
    RESULTS_STAMP.fetch_add(1, Ordering::Relaxed);
}

impl Database {
    /// A number that changes whenever the saved results may have changed
    /// (saved, replaced or deleted through this process, or another
    /// database opened), so what is worked out from them can be kept until
    /// it does.
    pub fn results_stamp(&self) -> u64 {
        RESULTS_STAMP.load(Ordering::Relaxed)
    }

    /// Saves `result` as part of `run`.
    pub fn save_result(&self, run: &str, result: &RaceResult) -> Result<ResultId, DbError> {
        let document = serde_json::to_string(result).expect("a result serializes");
        self.conn().execute(
            "INSERT INTO results (run, document) VALUES (?1, ?2)",
            params![run, document],
        )?;
        results_touched();
        Ok(ResultId(self.conn().last_insert_rowid()))
    }

    /// Saves `result`, imported from another installation, as a run of
    /// its own (`run`).
    pub fn save_imported_result(
        &self,
        run: &str,
        result: &RaceResult,
    ) -> Result<ResultId, DbError> {
        let document = serde_json::to_string(result).expect("a result serializes");
        self.conn().execute(
            "INSERT INTO results (run, document, imported) VALUES (?1, ?2, 1)",
            params![run, document],
        )?;
        results_touched();
        Ok(ResultId(self.conn().last_insert_rowid()))
    }

    /// Whether result `id` was imported from another installation.
    pub fn is_imported(&self, id: ResultId) -> bool {
        self.conn()
            .query_row(
                "SELECT imported FROM results WHERE id = ?1",
                [id.0],
                |row| row.get(0),
            )
            .unwrap_or(false)
    }

    pub fn result(&self, id: ResultId) -> Result<Option<SavedResult>, DbError> {
        let row = self
            .conn()
            .query_row(
                &format!("{SELECT_RESULTS} WHERE results.id = ?1"),
                [id.0],
                row_of,
            )
            .optional()?;
        Ok(row.and_then(saved))
    }

    /// All results, newest first. Documents that cannot be read are left
    /// out.
    pub fn results(&self) -> Result<Vec<SavedResult>, DbError> {
        Ok(self.unread_results()?.read())
    }

    /// Every saved result as stored, newest first, to be read with
    /// [`UnreadResults::read`] once the database is let go: reading the
    /// documents takes much longer than fetching them.
    pub fn unread_results(&self) -> Result<UnreadResults, DbError> {
        let mut statement = self
            .conn()
            .prepare(&format!("{SELECT_RESULTS} ORDER BY results.id DESC"))?;
        let rows = statement
            .query_map([], row_of)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(UnreadResults(rows))
    }

    /// The results of `run` in the order they were saved, e.g. the heats
    /// of a race in heats and its overall result. Documents that cannot
    /// be read are left out.
    pub fn run_results(&self, run: &str) -> Result<Vec<SavedResult>, DbError> {
        let mut statement = self.conn().prepare(&format!(
            "{SELECT_RESULTS} WHERE results.run = ?1 ORDER BY results.id"
        ))?;
        let rows = statement
            .query_map([run], row_of)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().filter_map(saved).collect())
    }

    /// Hands `each` the results of `run` as stored, in the order they were
    /// saved.
    pub(crate) fn unread_run<E: From<DbError>>(
        &self,
        run: &str,
        mut each: impl FnMut(UnreadResult) -> Result<(), E>,
    ) -> Result<(), E> {
        let failed = |error: rusqlite::Error| E::from(error.into());
        let sql = format!("{SELECT_RESULTS} WHERE results.run = ?1 ORDER BY results.id");
        let mut statement = self.conn().prepare(&sql).map_err(failed)?;
        let rows = statement.query_map([run], row_of).map_err(failed)?;
        for row in rows {
            each(UnreadResult(row.map_err(failed)?))?;
        }
        Ok(())
    }

    /// The run result `id` is of.
    pub(crate) fn run_of_result(&self, id: ResultId) -> Result<Option<String>, DbError> {
        let run = self
            .conn()
            .query_row("SELECT run FROM results WHERE id = ?1", [id.0], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(run)
    }

    /// Saves `result` as part of `run`, replacing the result of `run` of
    /// the same kind (and heat) if there is one, e.g. when a penalty
    /// changes a run that was over. Its laps come into the lap log later,
    /// unlike with [`save_run_result`](Self::save_run_result).
    pub fn save_or_replace_result(
        &self,
        run: &str,
        result: &RaceResult,
    ) -> Result<ResultId, DbError> {
        let existing = self
            .run_results(run)?
            .into_iter()
            .find(|saved| saved.result.kind == result.kind && saved.result.heat == result.heat);
        match existing {
            Some(saved) => {
                self.update_result(saved.id, result)?;
                Ok(saved.id)
            }
            None => self.save_result(run, result),
        }
    }

    /// Replaces the document of result `id`, e.g. after a penalty, and its
    /// laps in the lap log; `false` if there is no such result.
    pub fn update_result(&self, id: ResultId, result: &RaceResult) -> Result<bool, DbError> {
        self.atomically(|db| {
            let changed = db.replace_document(id, result)?;
            if changed {
                db.relog_result(id, result)?;
            }
            Ok(changed)
        })
    }

    /// Replaces the document of result `id` alone.
    pub(crate) fn replace_document(
        &self,
        id: ResultId,
        result: &RaceResult,
    ) -> Result<bool, DbError> {
        let document = serde_json::to_string(result).expect("a result serializes");
        let changed = self.conn().execute(
            "UPDATE results SET document = ?2 WHERE id = ?1",
            params![id.0, document],
        )? > 0;
        results_touched();
        Ok(changed)
    }

    /// Deletes one result; `false` if there is no such result.
    /// The name of its run goes with the last result of the run; its laps
    /// stay in the lap log as deleted.
    pub fn delete_result(&self, id: ResultId) -> Result<bool, DbError> {
        self.atomically(|db| {
            let run: Option<String> = db
                .conn()
                .query_row("SELECT run FROM results WHERE id = ?1", [id.0], |row| {
                    row.get(0)
                })
                .optional()?;
            let Some(run) = run else { return Ok(false) };
            db.keep_laps_of_deleted(id)?;
            db.conn()
                .execute("DELETE FROM results WHERE id = ?1", [id.0])?;
            db.forget_unused_run_name(&run)?;
            results_touched();
            Ok(true)
        })
    }
}

/// The columns of a [`Row`].
const SELECT_RESULTS: &str = "SELECT results.id, results.run, results.document,
    results.certificate, results.imported, results.import, results.records_from_ms,
    run_names.name
    FROM results LEFT JOIN run_names ON run_names.run = results.run";

/// A row of the results table, its document not read yet.
#[derive(Clone)]
struct Row {
    id: i64,
    run: String,
    document: String,
    certificate: Option<String>,
    imported: bool,
    past: Option<Past>,
    name: Option<String>,
}

fn row_of(row: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    let import: Option<i64> = row.get(5)?;
    let records_from_ms = row.get(6)?;
    Ok(Row {
        id: row.get(0)?,
        run: row.get(1)?,
        document: row.get(2)?,
        certificate: row.get(3)?,
        imported: row.get(4)?,
        past: import.map(|import| Past {
            import,
            records_from_ms,
        }),
        name: row.get(7)?,
    })
}

/// Saved results as stored, not read yet ([`Database::unread_results`]).
pub struct UnreadResults(Vec<Row>);

impl UnreadResults {
    /// The results, the one driven last first; documents that cannot be read are left
    /// out.
    pub fn read(self) -> Vec<SavedResult> {
        let mut results: Vec<SavedResult> = self.0.into_iter().filter_map(saved).collect();
        if results.iter().any(SavedResult::came_later) {
            // By when they were driven, not by when they came here: by the
            // end, so that the overall result of a race in heats, which
            // begins with the first one, stays above all of them.
            results
                .sort_by(|a, b| (b.result.ended_at.cmp(&a.result.ended_at)).then(b.id.cmp(&a.id)));
        }
        results
    }
}

/// A saved result as stored, its document apart so that a large one need
/// not stay in memory.
pub(crate) struct UnreadResult(Row);

impl UnreadResult {
    pub fn id(&self) -> ResultId {
        ResultId(self.0.id)
    }

    /// The document, which is given back to [`read`](Self::read).
    pub fn take_document(&mut self) -> String {
        std::mem::take(&mut self.0.document)
    }

    /// The result; `None` if its `document` cannot be read.
    pub fn read(&self, document: String) -> Option<SavedResult> {
        saved(Row {
            document,
            ..self.0.clone()
        })
    }
}

fn saved(row: Row) -> Option<SavedResult> {
    let result = read_document(&row.document).ok()?;
    Some(SavedResult {
        id: ResultId(row.id),
        run: row.run,
        result,
        certificate: parse_texts(row.certificate),
        imported: row.imported,
        past: row.past,
        name: row.name,
    })
}

/// A result as its file has it: the document and, after it, the name of
/// its run if it has one.
#[derive(Serialize)]
struct ResultFile<'a> {
    #[serde(flatten)]
    result: &'a RaceResult,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
}

impl RaceResult {
    /// The runs of a qualifying of several that were driven, from 1 in
    /// driving order; none in any other result, and in one saved before
    /// events said their run.
    pub fn runs_driven(&self) -> Vec<usize> {
        if self.kind != ResultKind::Qualifying {
            return Vec::new();
        }
        let mut runs: Vec<usize> = (self.events.iter())
            .filter(|event| event.kind == ResultEventKind::Start)
            .filter_map(|event| event.run)
            .collect();
        runs.sort_unstable();
        runs.dedup();
        runs
    }

    /// Run `run` (from 1) of a qualifying of several as a result of its
    /// own: who drove in it, on their lanes, placed by its laps alone, with
    /// its events, penalties and corrections. Who was disqualified in a run
    /// before still is.
    pub fn of_run(&self, run: usize) -> RaceResult {
        let mut result = self.clone();
        result.entries = (self.entries.iter())
            .filter_map(|entry| entry.of_run(run))
            .collect();
        result.events.retain(|event| event.run == Some(run));
        // One of these is kept for every run.
        result.events.shrink_to_fit();
        for event in &mut result.events {
            event.run = None;
        }
        for entry in &mut result.entries {
            entry.finished = result
                .events
                .iter()
                .any(|event| event.pass == Some(PassStatus::Finished) && event.lane == entry.lane);
        }
        result.penalties = (self.penalties.iter())
            .filter_map(|penalty| {
                let entry = (result.entries.iter()).find(|entry| entry.driver == penalty.driver)?;
                let earlier = penalty.run? < run
                    && matches!(penalty.penalty, ResultPenaltyKind::Disqualified {});
                if penalty.run != Some(run) && !earlier {
                    return None;
                }
                Some(ResultPenalty {
                    lane: entry.lane,
                    at_s: if earlier { Some(0.0) } else { penalty.at_s },
                    run: None,
                    ..penalty.clone()
                })
            })
            .collect();
        (result.corrections).retain(|correction| correction.run == Some(run));
        for correction in &mut result.corrections {
            correction.run = None;
        }
        // Each is brought in line with its penalties and moves on doing so.
        let lanes: Vec<_> = result.entries.iter().map(|entry| entry.lane).collect();
        for lane in lanes {
            if let Some(index) = result.entries.iter().position(|entry| entry.lane == lane) {
                result.classify(index);
            }
        }
        result
    }

    /// A practice whose drivers changed with an entry for each stint
    /// ([`ResultEntry::runs`]), in the order they began, and nothing else
    /// changed: who drove on which lane when, for a replay. `None` for any
    /// other result.
    pub fn by_stint(&self) -> Option<RaceResult> {
        let changed = self.entries.iter().any(|entry| !entry.runs.is_empty());
        if self.kind != ResultKind::Practice || !changed {
            return None;
        }
        let mut stints: Vec<(usize, ResultEntry)> = Vec::new();
        for entry in &self.entries {
            for run in &entry.runs {
                let Some(stint) = entry.of_run(run.run) else {
                    continue;
                };
                stints.push((
                    run.run,
                    ResultEntry {
                        car: entry.car_in(Some(run.run)).cloned(),
                        runs: vec![run.clone()],
                        ..stint
                    },
                ));
            }
        }
        stints.sort_by_key(|(run, _)| *run);
        Some(RaceResult {
            entries: stints.into_iter().map(|(_, entry)| entry).collect(),
            ..self.clone()
        })
    }

    /// The result as a JSON file, without the name of its run.
    pub fn to_json(&self) -> String {
        self.to_file_json(None)
    }

    /// The result as a JSON file, as it is exported, with `name`, the
    /// name of its run, if it has one.
    pub fn to_file_json(&self, name: Option<&str>) -> String {
        let file = ResultFile { result: self, name };
        let mut json = serde_json::to_string_pretty(&file).expect("a result serializes");
        json.push('\n');
        json
    }

    /// The result of a result file and the name of its run, if the file
    /// gives one (trimmed; empty counts as none). Files without a name, as
    /// older versions wrote them, read as before.
    pub fn from_file(
        file: &serde_json::Value,
    ) -> Result<(RaceResult, Option<String>), serde_json::Error> {
        let mut file = file.clone();
        let name = file
            .as_object_mut()
            .and_then(|fields| fields.remove("name"))
            .map(serde_json::from_value::<String>)
            .transpose()?;
        let result = serde_json::from_value(file)?;
        let name = name
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty());
        Ok((result, name))
    }

    /// The result as CSV for spreadsheets: a header row, then one row per
    /// entry, best first, with one column per lap. Times in seconds with a
    /// decimal point; empty cells for values not given.
    ///
    /// `consistency` is the consistency rating of each entry, as
    /// [`RaceResult::consistency`] works it out (left empty where none is
    /// given): its spread and the laps it left out, and in a consistency
    /// race the spread that placed the entry.
    pub fn to_csv(&self, consistency: &[EntryConsistency]) -> String {
        let laps = self
            .entries
            .iter()
            .map(|entry| entry.lap_times_s.len())
            .max()
            .unwrap_or(0);
        let mut header: Vec<String> = [
            "position",
            "lane",
            "driver",
            "short_name",
            "car",
            "laps",
            "time_s",
            "best_lap_s",
            "penalty_s",
            "finished",
            "heats",
            "laps_deducted",
            "disqualified",
            "pit_stops",
            "team",
            "drivers",
            "consistency_s",
            "consistency_left_out",
        ]
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
        let by_spread = self.ranking == ResultRanking::Consistency;
        if by_spread {
            header.push("race_spread_s".to_owned());
        }
        let with_tires = self.entries.iter().any(|entry| entry.tires.is_some());
        if with_tires {
            header.extend(
                [
                    "tire_changes",
                    "tire_penalty_s",
                    "worn_tire_laps",
                    "wrong_tire_laps",
                ]
                .map(str::to_owned),
            );
        }
        let knockout = self.ranking == ResultRanking::Knockout;
        if knockout {
            header.extend(["knocked_out_lap", "knocked_out_s"].map(str::to_owned));
        }
        let bracket = self.ranking == ResultRanking::Bracket;
        if bracket {
            header.extend(["place_from", "place_to"].map(str::to_owned));
        }
        let with_reactions = self.entries.iter().any(|entry| entry.reaction_s.is_some());
        if with_reactions {
            header.push("reaction_s".to_owned());
        }
        let pursuit = self.entries.iter().any(|entry| entry.start_gap_s.is_some());
        if pursuit {
            header.push("start_gap_s".to_owned());
        }
        let metre_laps = self.entries.iter().any(|entry| entry.metre_lap.is_some());
        if metre_laps {
            header.push("metre_lap".to_owned());
        }
        // Which of the lap columns are no measure of the driving.
        let off_pace = (self.entries.iter()).any(|entry| !entry.laps_off_pace.is_empty());
        if off_pace {
            header.push("laps_off_pace".to_owned());
        }
        header.extend(["track", "track_uuid"].map(str::to_owned));
        header.extend((1..=laps).map(|lap| format!("lap_{lap}")));
        let mut csv = csv_row(&header);
        for (index, entry) in self.entries.iter().enumerate() {
            let rating = consistency.get(index);
            let mut row = vec![
                entry.position.to_string(),
                optional(entry.lane),
                entry
                    .driver
                    .as_ref()
                    .map_or_else(String::new, ResultDriver::shown_name),
                entry
                    .driver
                    .as_ref()
                    .map_or_else(String::new, |d| d.short_name.clone()),
                entry
                    .car
                    .as_ref()
                    .map_or_else(String::new, |c| c.name.clone()),
                entry.laps.to_string(),
                optional(entry.time_s.map(seconds)),
                optional(entry.best_lap_s.map(seconds)),
                seconds(entry.penalty_s),
                entry.finished.to_string(),
                optional(entry.heats),
                entry.laps_deducted.to_string(),
                entry.disqualified.to_string(),
                entry.pit_stops.len().to_string(),
                entry.shown_team_name().unwrap_or_default(),
                entry
                    .drivers
                    .iter()
                    .map(ResultDriver::shown_name)
                    .collect::<Vec<_>>()
                    .join(" / "),
                optional(rating.and_then(|rating| rating.spread_s).map(seconds)),
                optional(rating.map(|rating| rating.left_out)),
            ];
            if by_spread {
                row.push(optional(
                    rating.and_then(|rating| rating.race_spread_s).map(seconds),
                ));
            }
            if with_tires {
                let tires = entry.tires.as_ref();
                row.extend([
                    optional(tires.map(|tires| tires.changes.len())),
                    optional(tires.map(|tires| seconds(tires.penalty_s))),
                    optional(tires.map(|tires| tires.worn_laps)),
                    optional(tires.map(|tires| tires.wrong_type_laps)),
                ]);
            }
            if knockout {
                row.extend([
                    optional(entry.knocked_out.map(|out| out.lap)),
                    optional(entry.knocked_out.map(|out| seconds(out.at_s))),
                ]);
            }
            if bracket {
                let (from, to) = entry
                    .shared_place
                    .map_or((entry.position, entry.position), |place| {
                        (place.from, place.to)
                    });
                row.extend([from.to_string(), to.to_string()]);
            }
            if with_reactions {
                row.push(optional(entry.reaction_s.map(seconds)));
            }
            if pursuit {
                row.push(optional(entry.start_gap_s.map(seconds)));
            }
            if metre_laps {
                row.push(optional(entry.metre_lap));
            }
            if off_pace {
                let laps = entry.laps_off_pace.iter().map(usize::to_string);
                row.push(laps.collect::<Vec<_>>().join(" "));
            }
            row.extend([self.track.name.clone(), optional(self.track.uuid)]);
            row.extend(entry.lap_times_s.iter().map(|&lap| seconds(lap)));
            row.resize(header.len(), String::new());
            csv.push_str(&csv_row(&row));
        }
        csv
    }
}

impl RaceResult {
    /// Whether the race or heat ended with the metre lap rather than at a
    /// finish to cross ([`Self::metre_lap_end`]); results saved before that
    /// was kept tell it by their metre laps.
    pub fn ended_by_metre_lap(&self) -> bool {
        self.metre_lap_end || self.entries.iter().any(|entry| entry.metre_lap.is_some())
    }

    /// The sector times and top speeds as CSV for spreadsheets: a header
    /// row, then one row per lap that measured any, entry by entry, with
    /// a column per sector (as many as the entry with the most). Times in
    /// seconds, speeds the model's own in metres per second and in km/h
    /// scaled up by the car's scale, if known; empty cells for values not
    /// measured.
    pub fn timing_csv(&self) -> String {
        let sectors = self
            .entries
            .iter()
            .flat_map(|entry| &entry.lap_timing)
            .map(|lap| lap.sectors_s.len())
            .max()
            .unwrap_or(0);
        let mut header: Vec<String> = ["position", "lane", "driver", "lap"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        header.extend((1..=sectors).map(|sector| format!("sector_{sector}_s")));
        header.extend([
            "top_speed_m_s".to_owned(),
            "top_speed_scaled_kmh".to_owned(),
        ]);
        let mut csv = csv_row(&header);
        for entry in &self.entries {
            for lap in &entry.lap_timing {
                let mut row = vec![
                    entry.position.to_string(),
                    optional(entry.lane),
                    entry
                        .driver
                        .as_ref()
                        .map_or_else(String::new, ResultDriver::shown_name),
                    lap.lap.to_string(),
                ];
                row.extend((0..sectors).map(|index| {
                    optional(lap.sectors_s.get(index).copied().flatten().map(seconds))
                }));
                row.push(optional(
                    lap.top_speed_m_s.map(|speed| format!("{speed:.3}")),
                ));
                row.push(optional(lap.top_speed_m_s.zip(entry.scale).map(
                    |(speed, scale)| format!("{:.0}", speed * 3.6 * f64::from(scale)),
                )));
                csv.push_str(&csv_row(&row));
            }
        }
        csv
    }

    /// The race events as CSV for spreadsheets: a header row, then one row
    /// per event in the order they are kept, with the driver of the lane
    /// and who gave the command (`by_token`: whether that is the name of an
    /// API token). A chaos input that several lanes share has them all in
    /// `lane` (`1, 2`), and their drivers in `driver`. `run` is the run of
    /// a qualifying of several.
    /// Times in seconds with a decimal point; empty cells for values not
    /// given.
    pub fn events_csv(&self) -> String {
        let header: Vec<String> = [
            "at_s",
            "kind",
            "lane",
            "driver",
            "lap",
            "pass",
            "time_s",
            "duration_s",
            "position",
            "place",
            "penalty",
            "sector",
            "speed_m_s",
            "by",
            "by_token",
            "tires",
            "run",
        ]
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
        let driver = |run: Option<usize>, lane: usize| {
            self.entries
                .iter()
                .find(|entry| {
                    entry
                        .drove_in(run, lane)
                        .unwrap_or(entry.lane == Some(lane))
                })
                .and_then(|entry| entry.driver.as_ref())
                .map_or_else(String::new, ResultDriver::shown_name)
        };
        let mut csv = csv_row(&header);
        for event in &self.events {
            let lanes = event.every_lane().iter();
            let numbers: Vec<String> = lanes.clone().map(usize::to_string).collect();
            let mut drivers: Vec<String> = lanes.map(|lane| driver(event.run, *lane)).collect();
            drivers.retain(|name| !name.is_empty());
            let row = [
                seconds(event.at_s),
                name_of(&event.kind),
                numbers.join(", "),
                drivers.join(" / "),
                event.lap.to_string(),
                event.pass.as_ref().map_or_else(String::new, name_of),
                optional(event.time_s.map(seconds)),
                optional(event.duration_s.map(seconds)),
                optional(event.position),
                event.place.as_ref().map_or_else(String::new, name_of),
                optional(event.penalty),
                optional(event.sector),
                optional(event.speed_m_s.map(seconds)),
                event
                    .by
                    .as_ref()
                    .map_or_else(String::new, |by| by.name.clone()),
                optional(event.by.as_ref().map(|by| by.token)),
                event.tires.as_ref().map_or_else(String::new, name_of),
                optional(event.run),
            ];
            csv.push_str(&csv_row(&row));
        }
        csv
    }
}

/// The name a unit variant is written with in JSON.
/// `csv` with a title row before it, a single field with `name`, the
/// name of the run, if it has one; as it was without.
pub fn titled_csv(name: Option<&str>, csv: String) -> String {
    match name {
        Some(name) => csv_row(&[name.to_owned()]) + &csv,
        None => csv,
    }
}

fn name_of(value: &impl Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        _ => String::new(),
    }
}

fn optional(value: Option<impl ToString>) -> String {
    value.map_or_else(String::new, |value| value.to_string())
}

/// Seconds with three decimals, as lap times are measured.
fn seconds(value: f64) -> String {
    format!("{value:.3}")
}

/// `time` in UTC as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn utc_timestamp(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let day = Day((secs / 86_400) as i64);
    let rest = secs % 86_400;
    format!(
        "{day}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::Duration;

    use super::*;
    use crate::lap_log::DriveState;

    pub(crate) fn sample() -> RaceResult {
        RaceResult {
            gauges: None,
            metre_lap_end: false,
            marks_per_lap: None,
            bracket: None,
            rain: Vec::new(),
            format: RESULT_FORMAT.to_owned(),
            version: RESULT_VERSION,
            kind: ResultKind::Race,
            heat: None,
            started_at: "2026-12-06T14:00:00Z".to_owned(),
            ended_at: "2026-12-06T14:05:00Z".to_owned(),
            track: ResultTrack::named("home", "Home"),
            race_profile: ResultProfile {
                id: "laps-10".to_owned(),
                name: "10 laps".to_owned(),
            },
            mini: false,
            length: Some(ResultLength::Laps { laps: 2 }),
            entries: vec![
                ResultEntry {
                    runs: Vec::new(),
                    reaction_s: None,
                    start_gap_s: None,
                    metre_lap: None,
                    levels: None,
                    shared_place: None,
                    knocked_out: None,
                    tires: None,
                    position: 1,
                    lane: Some(2),
                    driver: Some(ResultDriver {
                        id: 7,
                        name: "Anna, \"the fast\"".to_owned(),
                        short_name: "ANN".to_owned(),
                        birth_year: None,
                    }),
                    car: Some(ResultCar {
                        id: 3,
                        name: "GT3".to_owned(),
                    }),
                    laps: 2,
                    time_s: Some(8.1),
                    best_lap_s: Some(4.0),
                    penalty_s: 0.0,
                    finished: true,
                    heats: None,
                    seed: None,
                    lap_times_s: vec![4.1, 4.0],
                    timed_laps: Vec::new(),
                    laps_off_pace: Vec::new(),
                    lap_timing: Vec::new(),
                    scale: None,
                    pit_stops: Vec::new(),
                    disqualified: false,
                    named_best_lap_s: None,
                    untimed_laps: 0,
                    laps_deducted: 0,
                    team: None,
                    drivers: Vec::new(),
                    driver_changes: Vec::new(),
                    lap_drivers: Vec::new(),
                },
                ResultEntry {
                    runs: Vec::new(),
                    reaction_s: None,
                    start_gap_s: None,
                    metre_lap: None,
                    levels: None,
                    shared_place: None,
                    knocked_out: None,
                    tires: None,
                    position: 2,
                    lane: Some(1),
                    driver: None,
                    car: None,
                    laps: 1,
                    time_s: Some(9.5),
                    best_lap_s: Some(4.5),
                    penalty_s: 5.0,
                    finished: false,
                    heats: None,
                    seed: None,
                    lap_times_s: vec![4.5],
                    timed_laps: Vec::new(),
                    laps_off_pace: Vec::new(),
                    lap_timing: Vec::new(),
                    scale: None,
                    pit_stops: Vec::new(),
                    disqualified: false,
                    named_best_lap_s: None,
                    untimed_laps: 0,
                    laps_deducted: 0,
                    team: None,
                    drivers: Vec::new(),
                    driver_changes: Vec::new(),
                    lap_drivers: Vec::new(),
                },
            ],
            events: vec![
                ResultEvent {
                    run: None,
                    lanes: Vec::new(),
                    tires: None,
                    kind: ResultEventKind::Chaos,
                    at_s: 3.2,
                    lap: 1,
                    lane: Some(1),
                    time_s: None,
                    duration_s: Some(12.5),
                    position: None,
                    pass: None,
                    place: None,
                    penalty: None,
                    correction: None,
                    sector: None,
                    speed_m_s: None,
                    driver: None,
                    device: None,
                    by: None,
                },
                ResultEvent {
                    run: None,
                    lanes: Vec::new(),
                    tires: None,
                    kind: ResultEventKind::Countdown,
                    at_s: -6.25,
                    lap: 0,
                    lane: None,
                    time_s: None,
                    duration_s: None,
                    position: None,
                    pass: None,
                    place: None,
                    penalty: None,
                    correction: None,
                    sector: None,
                    speed_m_s: None,
                    driver: None,
                    device: None,
                    by: Some(CommandGiver {
                        name: "Overlay".to_owned(),
                        token: true,
                    }),
                },
                ResultEvent {
                    run: None,
                    lanes: Vec::new(),
                    tires: None,
                    kind: ResultEventKind::PersonalBest,
                    at_s: 8.1,
                    lap: 2,
                    lane: Some(2),
                    time_s: Some(4.0),
                    duration_s: None,
                    position: None,
                    pass: None,
                    place: None,
                    penalty: None,
                    correction: None,
                    sector: None,
                    speed_m_s: None,
                    driver: None,
                    device: None,
                    by: None,
                },
                ResultEvent {
                    run: None,
                    lanes: Vec::new(),
                    tires: None,
                    kind: ResultEventKind::Pass,
                    at_s: 8.1,
                    lap: 2,
                    lane: Some(2),
                    time_s: Some(4.0),
                    duration_s: None,
                    position: None,
                    pass: Some(PassStatus::Lap),
                    place: None,
                    penalty: None,
                    correction: None,
                    sector: None,
                    speed_m_s: None,
                    driver: None,
                    device: None,
                    by: None,
                },
                ResultEvent {
                    run: None,
                    lanes: Vec::new(),
                    tires: None,
                    kind: ResultEventKind::Pass,
                    at_s: 8.9,
                    lap: 1,
                    lane: Some(1),
                    time_s: None,
                    duration_s: None,
                    position: None,
                    pass: Some(PassStatus::TooSoon),
                    place: None,
                    penalty: None,
                    correction: None,
                    sector: None,
                    speed_m_s: None,
                    driver: None,
                    device: None,
                    by: None,
                },
            ],
            penalties: Vec::new(),
            corrections: Vec::new(),
            standings_after: Vec::new(),
            ranking: Default::default(),
        }
    }

    #[test]
    fn the_stamp_changes_with_every_change_of_the_results() {
        let db = Database::open_in_memory().unwrap();
        let mut seen = vec![db.results_stamp()];
        let mut changed = |stamp: u64| {
            assert!(!seen.contains(&stamp), "{stamp} seen before");
            seen.push(stamp);
        };
        let id = db.save_result("run-a", &sample()).unwrap();
        changed(db.results_stamp());
        db.update_result(id, &sample()).unwrap();
        changed(db.results_stamp());
        db.delete_result(id).unwrap();
        changed(db.results_stamp());
        db.save_result("run-b", &sample()).unwrap();
        db.forget_run("run-b", DriveState::Discarded, None)
            .unwrap()
            .laps
            .unwrap();
        changed(db.results_stamp());
        // Another database, as after a restore.
        let other = Database::open_in_memory().unwrap();
        changed(other.results_stamp());
    }

    #[test]
    fn saved_results_are_listed_newest_first() {
        let db = Database::open_in_memory().unwrap();
        let first = db.save_result("run-a", &sample()).unwrap();
        let mut practice = sample();
        practice.kind = ResultKind::Practice;
        let second = db.save_result("run-b", &practice).unwrap();
        let listed = db.results().unwrap();
        assert_eq!(
            listed.iter().map(|r| r.id).collect::<Vec<_>>(),
            [second, first]
        );
        assert_eq!(listed[0].run, "run-b");
        assert_eq!(listed[0].result, practice);
        assert_eq!(db.result(first).unwrap().unwrap().result, sample());
        assert_eq!(db.result(ResultId(99)).unwrap(), None);
    }

    #[test]
    fn a_result_of_another_installation_is_listed_by_when_it_was_driven() {
        let db = Database::open_in_memory().unwrap();
        let driven = |from: &str, to: &str| RaceResult {
            started_at: format!("2026-12-{from}:00Z"),
            ended_at: format!("2026-12-{to}:00Z"),
            ..sample()
        };
        // A race in heats: its overall result begins with the first heat.
        let heats = [("01T19:00", "01T19:05"), ("01T19:10", "01T19:15")];
        let [first, second] =
            heats.map(|(from, to)| db.save_result("a", &driven(from, to)).unwrap());
        let overall = driven("01T19:00", "01T19:15");
        let overall = db.save_result("a", &overall).unwrap();
        let after = driven("20T19:00", "20T19:05");
        let after = db.save_result("b", &after).unwrap();
        let between = driven("10T19:00", "10T19:05");
        let taken = db.save_imported_result("c", &between).unwrap();
        let listed: Vec<_> = db.results().unwrap().iter().map(|r| r.id).collect();
        assert_eq!(listed, [after, taken, overall, second, first]);
        // Records and statistics leave the overall result out.
        let results = db.results().unwrap();
        let mut ordered: Vec<_> = results.iter().filter(|r| r.id != overall).collect();
        in_driving_order(&mut ordered);
        let ids: Vec<_> = ordered.iter().map(|r| r.id).collect();
        assert_eq!(ids, [first, second, taken, after]);
    }

    #[test]
    fn saving_again_replaces_the_same_part_of_a_run() {
        let db = Database::open_in_memory().unwrap();
        let mut heat = sample();
        heat.kind = ResultKind::Heat;
        heat.heat = Some(ResultHeat {
            number: 1,
            round: ResultRound::Heats,
        });
        let first = db.save_or_replace_result("meeting", &heat).unwrap();
        let mut second_heat = heat.clone();
        second_heat.heat = Some(ResultHeat {
            number: 2,
            round: ResultRound::Heats,
        });
        let second = db.save_or_replace_result("meeting", &second_heat).unwrap();
        assert_ne!(first, second);
        heat.entries[0].penalty_s = 3.0;
        assert_eq!(db.save_or_replace_result("meeting", &heat).unwrap(), first);
        assert_eq!(db.result(first).unwrap().unwrap().result, heat);
        // The same kind in another run is another result.
        assert_ne!(db.save_or_replace_result("other", &heat).unwrap(), first);
        assert_eq!(db.results().unwrap().len(), 3);
        let run: Vec<_> = db
            .run_results("meeting")
            .unwrap()
            .into_iter()
            .map(|saved| saved.id)
            .collect();
        assert_eq!(run, [first, second]);
    }

    #[test]
    fn results_are_deleted_one_by_one_or_by_run() {
        let db = Database::open_in_memory().unwrap();
        let heat = db.save_result("meeting", &sample()).unwrap();
        db.save_result("meeting", &sample()).unwrap();
        let other = db.save_result("race", &sample()).unwrap();
        assert!(db.delete_result(heat).unwrap());
        assert!(!db.delete_result(heat).unwrap());
        db.forget_run("meeting", DriveState::Discarded, None)
            .unwrap()
            .laps
            .unwrap();
        assert!(db.run_results("meeting").unwrap().is_empty());
        let left: Vec<_> = db.results().unwrap().iter().map(|r| r.id).collect();
        assert_eq!(left, [other]);
    }

    #[test]
    fn a_result_survives_writing_and_reading_json() {
        let json = sample().to_json();
        let read: RaceResult = serde_json::from_str(&json).unwrap();
        assert_eq!(read, sample());
        assert!(json.contains("\"format\": \"slotpilot.result\""));
    }

    #[test]
    fn a_result_file_carries_the_name_of_its_run() {
        let json = sample().to_file_json(Some("Club race"));
        let file: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(file["name"], "Club race");
        assert_eq!(file["format"], "slotpilot.result");
        assert_eq!(
            RaceResult::from_file(&file).unwrap(),
            (sample(), Some("Club race".to_owned()))
        );
        // Without a name, as before.
        let json = sample().to_file_json(None);
        assert_eq!(json, sample().to_json());
        let file: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(file.get("name").is_none());
        assert_eq!(RaceResult::from_file(&file).unwrap(), (sample(), None));
    }

    #[test]
    fn a_blank_name_in_a_file_is_none_and_a_wrong_one_is_refused() {
        let mut file: serde_json::Value = serde_json::from_str(&sample().to_json()).unwrap();
        file["name"] = "  ".into();
        assert_eq!(RaceResult::from_file(&file).unwrap(), (sample(), None));
        file["name"] = 3.into();
        assert!(RaceResult::from_file(&file).is_err());
        file["name"] = "x".into();
        file["other"] = "y".into();
        assert!(RaceResult::from_file(&file).is_err());
    }

    #[test]
    fn a_named_csv_begins_with_a_title_row() {
        let csv = sample().to_csv(&[]);
        assert_eq!(titled_csv(None, csv.clone()), csv);
        let titled = titled_csv(Some("Club race, December"), csv.clone());
        assert_eq!(titled, format!("\"Club race, December\"\r\n{csv}"));
        // Made safe as every field.
        assert!(titled_csv(Some("=1+1"), csv).starts_with("'=1+1\r\n"));
    }

    #[test]
    fn a_result_without_events_is_refused() {
        let mut json: serde_json::Value = serde_json::from_str(&sample().to_json()).unwrap();
        json.as_object_mut().unwrap().remove("events");
        assert!(serde_json::from_value::<RaceResult>(json).is_err());
    }

    #[test]
    fn events_are_written_with_their_kind() {
        let json: serde_json::Value = serde_json::from_str(&sample().to_json()).unwrap();
        assert_eq!(
            json["events"][0],
            serde_json::json!({
                "kind": "chaos",
                "at_s": 3.2,
                "lap": 1,
                "lane": 1,
                "time_s": null,
                "duration_s": 12.5,
                "position": null
            })
        );
    }

    #[test]
    fn an_event_names_its_device_if_it_is_about_one() {
        let mut result = sample();
        result.events[0].device = Some(ResultDevice {
            id: DeviceId::new("relays").unwrap(),
            name: "Relay board".into(),
        });
        let json: serde_json::Value = serde_json::from_str(&result.to_json()).unwrap();
        assert_eq!(
            json["events"][0]["device"],
            serde_json::json!({"id": "relays", "name": "Relay board"})
        );
        // Others leave it out.
        assert!(json["events"][1].get("device").is_none());
        let read: RaceResult = serde_json::from_str(&result.to_json()).unwrap();
        assert_eq!(read, result);
    }

    #[test]
    fn a_pass_is_written_with_what_became_of_it() {
        let json: serde_json::Value = serde_json::from_str(&sample().to_json()).unwrap();
        assert_eq!(json["events"][4]["kind"], "pass");
        assert_eq!(json["events"][4]["pass"], "too_soon");
        // Other events have no `pass`.
        assert!(json["events"][1].get("pass").is_none());
        assert_eq!(json["events"][1]["at_s"], -6.25);
    }

    #[test]
    fn an_event_names_who_gave_its_command() {
        let json: serde_json::Value = serde_json::from_str(&sample().to_json()).unwrap();
        assert_eq!(
            json["events"][1]["by"],
            serde_json::json!({"name": "Overlay", "token": true})
        );
        // Events no command made, and those of older results, have no `by`.
        assert!(json["events"][4].get("by").is_none());
    }

    #[test]
    fn writes_the_events_as_csv_with_the_driver_of_each_lane() {
        let mut result = sample();
        result.events.push(ResultEvent {
            run: None,
            lanes: Vec::new(),
            tires: None,
            kind: ResultEventKind::Sector,
            at_s: 9.4,
            lap: 1,
            lane: Some(1),
            time_s: None,
            duration_s: None,
            position: None,
            pass: None,
            place: None,
            penalty: None,
            correction: None,
            sector: Some(2),
            speed_m_s: None,
            driver: None,
            device: None,
            by: None,
        });
        result.events.push(ResultEvent {
            kind: ResultEventKind::Speed,
            speed_m_s: Some(4.25),
            sector: None,
            ..result.events.last().unwrap().clone()
        });
        let csv = result.events_csv();
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert_eq!(
            lines[0],
            "at_s,kind,lane,driver,lap,pass,time_s,duration_s,position,place,penalty,sector,speed_m_s,by,by_token,tires,run"
        );
        assert_eq!(lines[1], "3.200,chaos,1,,1,,,12.500,,,,,,,,,");
        assert_eq!(lines[2], "-6.250,countdown,,,0,,,,,,,,,Overlay,true,,");
        assert_eq!(
            lines[3],
            "8.100,personal_best,2,\"Anna, \"\"the fast\"\"\",2,,4.000,,,,,,,,,,"
        );
        assert_eq!(
            lines[4],
            "8.100,pass,2,\"Anna, \"\"the fast\"\"\",2,lap,4.000,,,,,,,,,,"
        );
        assert_eq!(lines[5], "8.900,pass,1,,1,too_soon,,,,,,,,,,,");
        assert_eq!(lines[6], "9.400,sector,1,,1,,,,,,,2,,,,,");
        assert_eq!(lines[7], "9.400,speed,1,,1,,,,,,,,4.250,,,,");
        assert_eq!(lines[8], "");
    }

    #[test]
    fn a_refuelling_stop_is_written_with_where_it_happened() {
        let mut result = sample();
        result.events = vec![
            ResultEvent {
                run: None,
                lanes: Vec::new(),
                tires: None,
                kind: ResultEventKind::RefuelEnter,
                at_s: 20.0,
                lap: 4,
                lane: Some(1),
                time_s: None,
                duration_s: None,
                position: None,
                pass: None,
                place: Some(RefuelPlace::Zone),
                penalty: None,
                correction: None,
                sector: None,
                speed_m_s: None,
                driver: None,
                device: None,
                by: None,
            },
            ResultEvent {
                run: None,
                lanes: Vec::new(),
                tires: None,
                kind: ResultEventKind::Refuel,
                at_s: 20.0,
                lap: 4,
                lane: Some(1),
                time_s: None,
                duration_s: Some(3.5),
                position: None,
                pass: None,
                place: Some(RefuelPlace::Zone),
                penalty: None,
                correction: None,
                sector: None,
                speed_m_s: None,
                driver: None,
                device: None,
                by: None,
            },
        ];
        let json: serde_json::Value = serde_json::from_str(&result.to_json()).unwrap();
        assert_eq!(json["events"][0]["kind"], "refuel_enter");
        assert_eq!(json["events"][1]["place"], "zone");
        let read: RaceResult = serde_json::from_str(&result.to_json()).unwrap();
        assert_eq!(read, result);
        // Other events have no `place`.
        let json: serde_json::Value = serde_json::from_str(&sample().to_json()).unwrap();
        assert!(json["events"][0].get("place").is_none());
        let csv = result.events_csv();
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert_eq!(lines[2], "20.000,refuel,1,,4,,,3.500,,zone,,,,,,,");
    }

    #[test]
    fn a_chaos_button_of_several_lanes_is_written_with_them_all() {
        let mut result = sample();
        assert_eq!(result.events[0].kind, ResultEventKind::Chaos);
        // One of a single lane is written as it always was.
        let alone: serde_json::Value = serde_json::from_str(&result.to_json()).unwrap();
        assert!(alone["events"][0].get("lanes").is_none());
        assert_eq!(result.events[0].every_lane(), [1]);
        result.events[0].lanes = vec![1, 2];
        for (lane, name) in [(1, "Anna"), (2, "Ben")] {
            let entry = result.entries.iter_mut().find(|e| e.lane == Some(lane));
            entry.unwrap().driver = Some(ResultDriver {
                id: 7,
                name: name.to_owned(),
                short_name: "DRV".to_owned(),
                birth_year: None,
            });
        }
        let json: serde_json::Value = serde_json::from_str(&result.to_json()).unwrap();
        assert_eq!(json["events"][0]["lane"], 1);
        assert_eq!(json["events"][0]["lanes"], serde_json::json!([1, 2]));
        let read: RaceResult = serde_json::from_str(&result.to_json()).unwrap();
        assert_eq!(read, result);
        let csv = result.events_csv();
        let line = csv.split("\r\n").nth(1).unwrap();
        assert!(
            line.starts_with("3.200,chaos,\"1, 2\",Anna / Ben,1,"),
            "{line}"
        );
    }

    #[test]
    fn names_a_spreadsheet_would_run_are_made_text_in_every_csv() {
        let mut result = sample();
        for entry in &mut result.entries {
            if let Some(driver) = &mut entry.driver {
                driver.name = "@SUM(A1)".to_owned();
            }
        }
        for csv in [result.to_csv(&[]), result.events_csv(), result.timing_csv()] {
            assert!(!csv.contains(",@SUM"), "{csv}");
        }
        assert!(result.to_csv(&[]).contains(",'@SUM(A1),"));
    }

    #[test]
    fn writes_csv_with_one_column_per_lap() {
        let mut result = sample();
        result.entries[1].team = Some(ResultTeam {
            id: None,
            name: "Team".to_owned(),
            short_name: "TEA".to_owned(),
        });
        result.entries[1].drivers = vec![
            ResultDriver {
                id: 1,
                name: "Bea".to_owned(),
                short_name: "BEA".to_owned(),
                birth_year: None,
            },
            ResultDriver {
                id: 2,
                name: "Cleo".to_owned(),
                short_name: "CLE".to_owned(),
                birth_year: None,
            },
        ];
        let rating = EntryConsistency {
            spread_s: Some(0.0425),
            counted: 6,
            left_out: 2,
            race_spread_s: Some(1.25),
        };
        let csv = result.to_csv(&[rating]);
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert_eq!(
            lines[0],
            "position,lane,driver,short_name,car,laps,time_s,best_lap_s,penalty_s,finished,heats,laps_deducted,disqualified,pit_stops,team,drivers,consistency_s,consistency_left_out,track,track_uuid,lap_1,lap_2"
        );
        assert_eq!(
            lines[1],
            "1,2,\"Anna, \"\"the fast\"\"\",ANN,GT3,2,8.100,4.000,0.000,true,,0,false,0,,,0.043,2,Home,,4.100,4.000"
        );
        assert_eq!(
            lines[2],
            "2,1,,,,1,9.500,4.500,5.000,false,,0,false,0,Team,Bea / Cleo,,,Home,,4.500,"
        );
        assert_eq!(lines[3], "");
        result.ranking = ResultRanking::Consistency;
        let csv = result.to_csv(&[rating]);
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert!(lines[0].contains(",consistency_left_out,race_spread_s,track,track_uuid,lap_1,"));
        assert!(
            lines[1].ends_with(",0.043,2,1.250,Home,,4.100,4.000"),
            "{}",
            lines[1]
        );
    }

    #[test]
    fn a_tire_gauge_wears_unless_it_says_otherwise() {
        let older: ResultTireGauge =
            serde_json::from_str(r#"{"per_lap":2,"worn_level":20,"change_s":5}"#).unwrap();
        assert!(older.wear);
        assert!(!serde_json::to_string(&older).unwrap().contains("wear"));
        let typed = ResultTireGauge {
            wear: false,
            ..older
        };
        let json = serde_json::to_string(&typed).unwrap();
        assert!(json.contains(r#""wear":false"#));
        assert_eq!(
            serde_json::from_str::<ResultTireGauge>(&json).unwrap(),
            typed
        );
    }

    #[test]
    fn tires_and_rain_go_into_the_csv_and_the_file() {
        let mut result = sample();
        assert!(!result.to_csv(&[]).contains("tire_changes"));
        result.entries[0].tires = Some(ResultTires {
            changes: vec![ResultTireChange {
                lap: 3,
                at_s: 12.5,
                tires: TireKind::Rain,
            }],
            penalty_s: 1.2,
            worn_laps: 2,
            wrong_type_laps: 1,
        });
        result.rain = vec![ResultRain {
            from_s: 10.0,
            to_s: None,
        }];
        let csv = result.to_csv(&[]);
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert!(
            lines[0].contains(
                ",consistency_left_out,tire_changes,tire_penalty_s,worn_tire_laps,wrong_tire_laps,track,track_uuid,lap_1,"
            ),
            "{}",
            lines[0]
        );
        assert!(
            lines[1].contains(",,,1,1.200,2,1,Home,,4.100,"),
            "{}",
            lines[1]
        );
        assert!(lines[2].contains(",,,,,,,Home,,4.500,"), "{}", lines[2]);
        let json = result.to_json();
        let back: RaceResult = serde_json::from_str(&json).unwrap();
        assert_eq!(back, result);
        assert!(json.contains("\"tires\": \"rain\""));
    }

    #[test]
    fn reaction_times_go_into_the_csv_and_the_file() {
        let mut result = sample();
        assert!(!result.to_csv(&[]).contains("reaction_s"));
        let json: serde_json::Value = serde_json::from_str(&result.to_json()).unwrap();
        assert!(json["entries"][0].get("reaction_s").is_none());
        result.entries[0].reaction_s = Some(0.312);
        let csv = result.to_csv(&[]);
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert!(
            lines[0].contains(",consistency_left_out,reaction_s,track,track_uuid,lap_1,"),
            "{}",
            lines[0]
        );
        assert!(lines[1].contains(",,,0.312,Home,,4.100,"), "{}", lines[1]);
        assert!(lines[2].contains(",,,,Home,,4.500"), "{}", lines[2]);
        let json = result.to_json();
        assert!(json.contains("\"reaction_s\": 0.312"));
        let back: RaceResult = serde_json::from_str(&json).unwrap();
        assert_eq!(back, result);
    }

    #[test]
    fn start_gaps_go_into_the_csv_and_the_file() {
        let mut result = sample();
        assert!(!result.to_csv(&[]).contains("start_gap_s"));
        let json: serde_json::Value = serde_json::from_str(&result.to_json()).unwrap();
        assert!(json["entries"][0].get("start_gap_s").is_none());
        result.entries[0].start_gap_s = Some(0.0);
        result.entries[1].start_gap_s = Some(2.5);
        let csv = result.to_csv(&[]);
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert!(
            lines[0].contains(",consistency_left_out,start_gap_s,track,track_uuid,lap_1,"),
            "{}",
            lines[0]
        );
        assert!(lines[1].contains(",,,0.000,Home,,4.100,"), "{}", lines[1]);
        assert!(lines[2].contains(",,,2.500,Home,,4.500"), "{}", lines[2]);
        let json = result.to_json();
        assert!(json.contains("\"start_gap_s\": 2.5"));
        let back: RaceResult = serde_json::from_str(&json).unwrap();
        assert_eq!(back, result);
    }

    #[test]
    fn metre_laps_go_into_the_csv_and_the_file() {
        let mut result = sample();
        assert!(!result.to_csv(&[]).contains("metre_lap"));
        let json: serde_json::Value = serde_json::from_str(&result.to_json()).unwrap();
        assert!(json["entries"][0].get("metre_lap").is_none());
        assert!(json.get("marks_per_lap").is_none());
        result.entries[0].metre_lap = Some(47);
        result.entries[1].metre_lap = Some(0);
        result.marks_per_lap = Some(120);
        let csv = result.to_csv(&[]);
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert!(
            lines[0].contains(",consistency_left_out,metre_lap,track,track_uuid,lap_1,"),
            "{}",
            lines[0]
        );
        assert!(lines[1].contains(",,,47,Home,,4.100,"), "{}", lines[1]);
        assert!(lines[2].contains(",,,0,Home,,4.500"), "{}", lines[2]);
        let json = result.to_json();
        assert!(json.contains("\"metre_lap\": 47"));
        assert!(json.contains("\"marks_per_lap\": 120"));
        let back: RaceResult = serde_json::from_str(&json).unwrap();
        assert_eq!(back, result);
    }

    #[test]
    fn a_reaction_is_an_event_with_its_time() {
        let mut result = sample();
        result.events = vec![ResultEvent {
            run: None,
            lanes: Vec::new(),
            tires: None,
            kind: ResultEventKind::Reaction,
            at_s: 0.4,
            lap: 0,
            lane: Some(2),
            time_s: Some(0.4),
            duration_s: None,
            position: None,
            pass: None,
            place: None,
            penalty: None,
            correction: None,
            sector: None,
            speed_m_s: None,
            driver: None,
            device: None,
            by: None,
        }];
        let json: serde_json::Value = serde_json::from_str(&result.to_json()).unwrap();
        assert_eq!(json["events"][0]["kind"], "reaction");
        let csv = result.events_csv();
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert_eq!(
            lines[1],
            "0.400,reaction,2,\"Anna, \"\"the fast\"\"\",0,,0.400,,,,,,,,,,"
        );
    }

    #[test]
    fn shared_places_of_a_bracket_go_into_the_csv() {
        let mut result = sample();
        assert!(!result.to_csv(&[]).contains("place_from"));
        result.ranking = ResultRanking::Bracket;
        result.entries[1].shared_place = Some(ResultSharedPlace { from: 1, to: 2 });
        let csv = result.to_csv(&[]);
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert!(
            lines[0].contains(",consistency_left_out,place_from,place_to,track,track_uuid,lap_1,"),
            "{}",
            lines[0]
        );
        assert!(lines[1].contains(",,,1,1,Home,,4.100,"), "{}", lines[1]);
        assert!(lines[2].contains(",,,1,2,Home,,4.500"), "{}", lines[2]);
    }

    #[test]
    fn knockouts_go_into_the_csv_and_the_file() {
        let mut result = sample();
        assert!(!result.to_csv(&[]).contains("knocked_out"));
        result.ranking = ResultRanking::Knockout;
        result.entries[1].knocked_out = Some(ResultKnockout {
            lap: 1,
            at_s: 9.5,
            section: 1,
        });
        let csv = result.to_csv(&[]);
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert!(
            lines[0].contains(
                ",consistency_left_out,knocked_out_lap,knocked_out_s,track,track_uuid,lap_1,"
            ),
            "{}",
            lines[0]
        );
        assert!(lines[1].contains(",,,,,Home,,4.100,"), "{}", lines[1]);
        assert!(lines[2].contains(",,,1,9.500,Home,,4.500"), "{}", lines[2]);
        let json = result.to_json();
        let back: RaceResult = serde_json::from_str(&json).unwrap();
        assert_eq!(back, result);
        assert!(json.contains("\"ranking\": \"knockout\""));
    }

    #[test]
    fn formats_utc_timestamps() {
        assert_eq!(utc_timestamp(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        let time = UNIX_EPOCH + Duration::from_secs(1_796_551_249);
        assert_eq!(utc_timestamp(time), "2026-12-06T10:00:49Z");
        let leap = UNIX_EPOCH + Duration::from_secs(951_782_400);
        assert_eq!(utc_timestamp(leap), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn sector_times_and_top_speeds_export_as_csv_by_lap() {
        let mut result = sample();
        result.entries[0].scale = Some(32);
        result.entries[0].lap_timing = vec![
            ResultLapTiming {
                lap: 1,
                sectors_s: vec![Some(1.5), None],
                top_speed_m_s: Some(4.0),
            },
            ResultLapTiming {
                lap: 2,
                sectors_s: vec![Some(1.4), Some(2.25)],
                top_speed_m_s: None,
            },
        ];
        result.entries[1].lap_timing = vec![ResultLapTiming {
            lap: 1,
            sectors_s: vec![Some(2.0)],
            top_speed_m_s: Some(3.0),
        }];
        let csv = result.timing_csv();
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert_eq!(
            lines[..4],
            [
                "position,lane,driver,lap,sector_1_s,sector_2_s,top_speed_m_s,top_speed_scaled_kmh",
                "1,2,\"Anna, \"\"the fast\"\"\",1,1.500,,4.000,461",
                "1,2,\"Anna, \"\"the fast\"\"\",2,1.400,2.250,,",
                "2,1,,1,2.000,,3.000,",
            ]
        );
    }

    #[test]
    fn a_year_of_birth_goes_into_the_file_and_the_csv_only_where_given() {
        let mut result = sample();
        assert!(!result.to_json().contains("birth_year"));
        let driver = result.entries[0].driver.as_mut().unwrap();
        driver.name = "Jonas Keller".to_owned();
        driver.birth_year = Some(1987);
        assert!(result.to_csv(&[]).contains("Jonas Keller (1987)"));
        let json = result.to_json();
        assert!(json.contains("\"birth_year\": 1987"));
        let back: RaceResult = serde_json::from_str(&json).unwrap();
        assert_eq!(back, result);
    }

    #[test]
    fn a_team_put_together_shows_the_years_its_drivers_need() {
        let driver = |id, birth_year| ResultDriver {
            id,
            name: "Jonas Keller".to_owned(),
            short_name: "JKE".to_owned(),
            birth_year,
        };
        let mut entry = sample().entries.remove(0);
        entry.drivers = vec![driver(1, Some(1987)), driver(2, None)];
        entry.team = Some(ResultTeam {
            id: None,
            name: "Jonas Keller / Jonas Keller".to_owned(),
            short_name: "J/J".to_owned(),
        });
        assert_eq!(
            entry.shown_team_name().as_deref(),
            Some("Jonas Keller (1987) / Jonas Keller")
        );
        // A team of another installation keeps the name it had there.
        entry.team.as_mut().unwrap().name = "Red Racers".to_owned();
        assert_eq!(entry.shown_team_name().as_deref(), Some("Red Racers"));
        entry.team = None;
        assert_eq!(entry.shown_team_name(), None);
    }
}
