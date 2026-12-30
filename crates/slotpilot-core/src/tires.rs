//! Tires: a simulated set of tires per lane that wears lap by lap and is
//! changed while the car stands at its lane's refuel point.
//!
//! Levels are percent of new tires, the same for every car. A car changes
//! tires by standing at its refuel point for the change time; refuelling
//! goes on meanwhile. The new tires suit the weather at that moment: rain
//! tires while it rains, slicks while it is dry. Tires that do not wear
//! are changed only when they are the wrong type. A lap driven on worn
//! tires (below the race profile's level) or on the wrong type for the
//! weather has consequences ([`TireLap`]).
//!
//! Like fuel, tires only make a race longer or cost penalties: SlotPilot
//! cannot slow an analog car down.

use std::time::Duration;

use crate::driving_style::{Consumption, Pace, UseLog};
use crate::time::Timestamp;

/// New tires, in percent.
pub const NEW_TIRES: f64 = 100.0;

/// Tires for a dry or a wet track.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TireType {
    #[default]
    Slick,
    Rain,
}

impl TireType {
    /// The type that suits the track: rain tires while it rains.
    pub fn for_weather(wet: bool) -> Self {
        if wet { TireType::Rain } else { TireType::Slick }
    }
}

/// What a lap driven on worn tires means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WornTires {
    /// The lap does not count.
    LapsDoNotCount,
    /// The lap counts, but this much is added to the driver's total time.
    Penalty(Duration),
    /// The lap counts with a penalty that grows the more the tires are
    /// worn: `at_level` at the worn level, `at_zero` at 0 %, linear in
    /// between.
    RisingPenalty {
        at_level: Duration,
        at_zero: Duration,
    },
}

/// The tire rules of races and practice, from the race profile.
///
/// Without wear ([`TireRules::without_wear`], for a race with rain but
/// without tire wear) tires only have a type: they stay new, are never
/// worn and remind no one. They are changed only while they are the wrong
/// type for the weather, which costs its penalty as with wear.
#[derive(Debug, Clone, PartialEq)]
pub struct TireRules {
    /// Whether tires wear; the fields about wear mean nothing without.
    pub wear: bool,
    /// Percent of new tires worn per lap; above 0.
    pub wear_per_lap: f64,
    /// Below this level (percent) tires are worn.
    pub worn_level: f64,
    /// The levels (whole percent) at which the driver is reminded to
    /// change tires, in any order; empty for no reminders.
    pub reminders: Vec<u8>,
    /// How long a car must stand at its refuel point to get new tires.
    pub change_time: Duration,
    pub worn: WornTires,
    /// Added for every lap on the wrong type for the weather.
    pub wrong_type_penalty: Duration,
    /// How many times faster rain tires wear on a dry track.
    pub rain_tires_dry_factor: f64,
    /// In a race in heats, whether drivers take their tires to their next
    /// heat (as slicks, worn as they were); else every heat starts on new
    /// slicks, as the final always does.
    pub carry_between_heats: bool,
    /// Without wear, whether a long enough stand also changes tires that
    /// suit the weather. Only for runs begun when it did; never from a
    /// race profile.
    pub change_fitting: bool,
}

impl Default for TireRules {
    fn default() -> Self {
        Self {
            wear: true,
            wear_per_lap: 2.0,
            worn_level: 20.0,
            reminders: vec![30, 20, 10],
            change_time: Duration::from_secs(5),
            worn: WornTires::RisingPenalty {
                at_level: Duration::from_millis(200),
                at_zero: Duration::from_secs(1),
            },
            wrong_type_penalty: Duration::from_secs(1),
            rain_tires_dry_factor: 3.0,
            carry_between_heats: true,
            change_fitting: false,
        }
    }
}

impl TireRules {
    /// Tires that only have a type, for rain without tire wear: changed
    /// in `change_time`, and `wrong_type_penalty` for every lap on the
    /// wrong type for the weather.
    pub fn without_wear(change_time: Duration, wrong_type_penalty: Duration) -> Self {
        Self {
            wear: false,
            reminders: Vec::new(),
            change_time,
            wrong_type_penalty,
            ..Self::default()
        }
    }

    /// Percent of new tires one lap wears off tires of `tire_type` on a
    /// track that is `wet` or not, at `pace` times the normal wear (1
    /// without driving style). The one place the wear of a lap is worked
    /// out, beside the fuel a lap uses
    /// ([`FuelRules::lap_consumption`](crate::fuel::FuelRules::lap_consumption)).
    pub fn lap_wear(&self, tire_type: TireType, wet: bool, pace: f64) -> f64 {
        if !self.wear {
            return 0.0;
        }
        let factor = match (tire_type, wet) {
            (TireType::Rain, false) => self.rain_tires_dry_factor,
            _ => 1.0,
        };
        self.wear_per_lap * factor * pace
    }

    /// About how many more laps tires at `level` are driven on before they
    /// are worn, at `per_lap` percent a lap.
    fn laps_until_worn(&self, level: f64, per_lap: f64) -> u32 {
        if self.is_worn(level) || per_lap <= 0.0 {
            return 0;
        }
        ((level - self.worn_level) / per_lap + 1e-9)
            .floor()
            .max(0.0) as u32
            + 1
    }

    /// Whether tires at `level` are worn.
    pub fn is_worn(&self, level: f64) -> bool {
        // A hair below, so that 100 % less 40 laps of 2 % is not worn at 20 %.
        self.wear && level < self.worn_level - 1e-9
    }

    /// The penalty of a lap driven on tires at `level`, if they are worn
    /// and the rules punish it with time.
    pub fn worn_penalty(&self, level: f64) -> Option<Duration> {
        if !self.is_worn(level) {
            return None;
        }
        match self.worn {
            WornTires::LapsDoNotCount => None,
            WornTires::Penalty(penalty) => Some(penalty),
            WornTires::RisingPenalty { at_level, at_zero } => {
                let share = if self.worn_level > 0.0 {
                    ((self.worn_level - level) / self.worn_level).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let from = at_level.as_secs_f64();
                let to = at_zero.as_secs_f64();
                let seconds = from + (to - from) * share;
                // Whole milliseconds, as every other penalty.
                Some(Duration::from_millis(
                    (seconds * 1000.0).round().max(0.0) as u64
                ))
            }
        }
    }
}

/// What tires show at a moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TireGauge {
    /// Percent of new tires, from 0 to 100.
    pub level: f64,
    pub tire_type: TireType,
    /// Below the race profile's worn level.
    pub worn: bool,
    /// The race profile's worn level, in percent, for gauges that mark it.
    pub worn_level: f64,
    /// How long the car has stood for a change at `now`, while it stands
    /// at its refuel point, needs one and the change is not done yet.
    pub changing: Option<Duration>,
    /// The race profile's change time.
    pub change_time: Duration,
    /// The lowest level of [`TireRules::reminders`] the tires have
    /// reached; `None` while they are above them all.
    pub reminder: Option<u8>,
    /// How often the tires were changed.
    pub changes: u32,
    /// By driving style, once a lap was driven: what the last lap wore and
    /// about how many more laps they are driven on before they are worn;
    /// `None` otherwise.
    pub consumption: Option<Consumption>,
    /// Whether a lap has worn them since the start.
    driven: bool,
}

/// A change of tires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TireChange {
    /// When the change was done: the change time after the car stopped, or
    /// after the need for it began while the car stood.
    pub at: Timestamp,
    /// The type put on.
    pub tire_type: TireType,
}

/// What became of a lap for the tires.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TireLap {
    /// The level the lap was driven on.
    pub level: f64,
    /// It was driven on worn tires.
    pub worn: bool,
    /// It was driven on the wrong type for the weather.
    pub wrong_type: bool,
}

/// What was last seen of a lane's tires, to tell when to remind its
/// driver.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TireWatch {
    reminder: Option<u8>,
    worn: bool,
    changes: u32,
}

/// What a driver is told about the tires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TireNotice {
    /// The tires wore down to this reminder level.
    Reminder(u8),
    /// The tires wore below the worn level.
    Worn,
}

impl TireWatch {
    /// What is new in `gauge` since the last call. Of several reminder
    /// levels passed at once only the lowest is told; wearing below the
    /// worn level is told as well. A change makes every level count again;
    /// tires low from the start on are told after the first lap.
    pub(crate) fn see(&mut self, gauge: &TireGauge) -> Vec<TireNotice> {
        let changed = gauge.changes != self.changes;
        let seen = std::mem::replace(
            self,
            Self {
                reminder: gauge.reminder.filter(|_| gauge.driven),
                worn: gauge.worn && gauge.driven,
                changes: gauge.changes,
            },
        );
        let (seen_reminder, seen_worn) = if changed {
            (None, false)
        } else {
            (seen.reminder, seen.worn)
        };
        let mut notices = Vec::new();
        if let Some(level) = self
            .reminder
            .filter(|level| seen_reminder.is_none_or(|before| *level < before))
        {
            notices.push(TireNotice::Reminder(level));
        }
        if self.worn && !seen_worn {
            notices.push(TireNotice::Worn);
        }
        notices
    }
}

/// One lane's tires.
#[derive(Debug, Clone)]
pub struct Tires {
    rules: TireRules,
    level: f64,
    tire_type: TireType,
    /// Whether the track is wet, and since when it is as it is; `None`
    /// since the start.
    wet: bool,
    turned_at: Option<Timestamp>,
    stop: Option<Stop>,
    driven: bool,
    changes: u32,
    /// What the laps wore, once a lap was driven by driving style.
    log: Option<UseLog>,
}

/// A car standing at its refuel point.
#[derive(Debug, Clone, Copy)]
struct Stop {
    /// From when the stand is timed; `None` while the race is paused.
    since: Option<Timestamp>,
    /// Whether the tires were changed in this stop already.
    changed: bool,
    /// Whether a lap was completed during the stop.
    lapped: bool,
}

impl Tires {
    /// New slicks.
    pub fn new(rules: TireRules) -> Self {
        Self::worn_to(rules, NEW_TIRES)
    }

    /// Slicks at `level` percent.
    pub fn worn_to(rules: TireRules, level: f64) -> Self {
        Self {
            rules,
            level: level.clamp(0.0, NEW_TIRES),
            tire_type: TireType::Slick,
            wet: false,
            turned_at: None,
            stop: None,
            driven: false,
            changes: 0,
            log: None,
        }
    }

    /// New tires of the type for the weather as it is at `at`: rain tires
    /// if the track is `wet`.
    pub fn fitted(rules: TireRules, wet: bool, at: Timestamp) -> Self {
        Self {
            tire_type: TireType::for_weather(wet),
            wet,
            turned_at: Some(at),
            ..Self::new(rules)
        }
    }

    /// The level, without a change under way.
    pub fn level(&self) -> f64 {
        self.level
    }

    /// Whether these tires wear.
    pub fn wears(&self) -> bool {
        self.rules.wear
    }

    /// The level, if the tires wear; `None` for tires that only have a
    /// type.
    pub fn wear_level(&self) -> Option<f64> {
        self.wears().then_some(self.level)
    }

    pub fn tire_type(&self) -> TireType {
        self.tire_type
    }

    /// Whether the tires are the wrong type for the weather.
    fn wrong_type(&self) -> bool {
        self.tire_type != TireType::for_weather(self.wet)
    }

    /// Since when the car stands for a change of tires; `None` while it
    /// does not stand or needs none, while the race is paused, and once the
    /// tires were changed in this stop. The one place that decides about
    /// the need. Tires that wear are always changed; others only while they
    /// are the wrong type, which they are at the earliest since the weather
    /// turned.
    fn change_since(&self) -> Option<Timestamp> {
        let stood = self.stop.filter(|stop| !stop.changed)?.since?;
        if self.rules.wear || self.rules.change_fitting {
            return Some(stood);
        }
        self.wrong_type()
            .then(|| self.turned_at.map_or(stood, |turned| turned.max(stood)))
    }

    pub fn gauge(&self, now: Timestamp) -> TireGauge {
        let changing = self
            .change_since()
            .filter(|since| now < *since + self.rules.change_time)
            .map(|since| now.since(since).unwrap_or_default());
        TireGauge {
            level: self.level,
            tire_type: self.tire_type,
            worn: self.rules.is_worn(self.level),
            worn_level: self.rules.worn_level,
            changing,
            change_time: self.rules.change_time,
            reminder: self
                .rules
                .reminders
                .iter()
                .copied()
                .filter(|reminder| self.rules.wear && self.level <= f64::from(*reminder))
                .min(),
            changes: self.changes,
            consumption: self.log.as_ref().and_then(|log| {
                let per_lap = log.per_lap(self.rules.wear_per_lap);
                log.last().map(|last_lap| Consumption {
                    last_lap,
                    laps_left: self.rules.laps_until_worn(self.level, per_lap),
                })
            }),
            driven: self.driven,
        }
    }

    /// Changes the tires if the car has stood long enough by `until` and
    /// needs it, to the type for the weather. Returns the change.
    pub fn settle(&mut self, until: Timestamp) -> Option<TireChange> {
        let due = self.change_since()? + self.rules.change_time;
        if due > until {
            return None;
        }
        if let Some(stop) = &mut self.stop {
            stop.changed = true;
        }
        self.level = NEW_TIRES;
        self.tire_type = TireType::for_weather(self.wet);
        self.changes += 1;
        Some(TireChange {
            at: due,
            tire_type: self.tire_type,
        })
    }

    /// Rain began (`wet`) or ended at `at`. Settle the tires up to then
    /// first: a change due by then is for the weather before.
    pub fn turn_weather(&mut self, wet: bool, at: Timestamp) {
        if self.wet != wet {
            self.wet = wet;
            self.turned_at = Some(at);
        }
    }

    /// Wears the tires by a lap completed in the weather as it is. A stop
    /// under way at start/finish ends (`during_stop` false); one apart
    /// from start/finish, e.g. in a refuel zone that spans it, goes on
    /// across one lap. `pace` by driving style, `None` without.
    pub fn complete_lap(&mut self, during_stop: bool, pace: Option<Pace>) -> TireLap {
        let lap = TireLap {
            level: self.level,
            worn: self.rules.is_worn(self.level),
            wrong_type: self.wrong_type(),
        };
        self.stop = match self.stop {
            Some(stop) if during_stop && !stop.lapped => Some(Stop {
                lapped: true,
                ..stop
            }),
            _ => None,
        };
        self.driven = true;
        let factor = pace.map_or(1.0, |pace| pace.factor);
        let worn = self.rules.lap_wear(self.tire_type, self.wet, factor);
        self.level = (self.level - worn).max(0.0);
        if let Some(pace) = pace.filter(|_| self.rules.wear) {
            self.log
                .get_or_insert_with(UseLog::default)
                .push(worn, pace);
        }
        lap
    }

    /// The car reached its refuel point at `at`; a stand begins unless one
    /// is under way.
    pub fn arrive(&mut self, at: Timestamp) {
        if self.stop.is_none() {
            self.stop = Some(Stop {
                since: Some(at),
                changed: false,
                lapped: false,
            });
        }
    }

    /// The car left its refuel point.
    pub fn leave(&mut self) {
        self.stop = None;
    }

    /// The race is paused: the stand under way stops counting.
    pub fn pause(&mut self) {
        if let Some(stop) = &mut self.stop {
            stop.since = None;
        }
    }

    /// The race resumes at `at`; a car still standing begins its stand
    /// anew.
    pub fn resume(&mut self, at: Timestamp) {
        if let Some(stop) = &mut self.stop {
            stop.since = Some(at);
        }
    }

    /// Rain tires become slicks, worn as they were, e.g. between heats.
    pub fn to_slicks(&mut self) {
        self.tire_type = TireType::Slick;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driving_style::Pace;

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn rules() -> TireRules {
        TireRules {
            wear: true,
            wear_per_lap: 10.0,
            worn_level: 20.0,
            reminders: vec![30, 20, 10],
            change_time: Duration::from_secs(5),
            worn: WornTires::LapsDoNotCount,
            wrong_type_penalty: Duration::from_secs(1),
            rain_tires_dry_factor: 3.0,
            carry_between_heats: true,
            change_fitting: false,
        }
    }

    #[test]
    fn new_tires_are_slicks_at_full_level() {
        let tires = Tires::new(rules());
        let gauge = tires.gauge(at(0));
        assert_eq!(gauge.level, 100.0);
        assert_eq!(gauge.tire_type, TireType::Slick);
        assert!(!gauge.worn);
        assert_eq!(gauge.changing, None);
    }

    #[test]
    fn each_lap_wears_the_tires() {
        let mut tires = Tires::new(rules());
        let lap = tires.complete_lap(false, None);
        assert_eq!(lap.level, 100.0);
        assert!(!lap.worn && !lap.wrong_type);
        tires.complete_lap(false, None);
        assert_eq!(tires.level(), 80.0);
    }

    #[test]
    fn tires_below_the_level_are_worn_the_lap_after() {
        let mut tires = Tires::worn_to(rules(), 20.0);
        // Driven on 20 %: not worn yet.
        assert!(!tires.complete_lap(false, None).worn);
        assert!(tires.gauge(at(0)).worn);
        let lap = tires.complete_lap(false, None);
        assert!(lap.worn);
        assert_eq!(lap.level, 10.0);
        tires.complete_lap(false, None);
        tires.complete_lap(false, None);
        assert_eq!(tires.level(), 0.0);
    }

    #[test]
    fn exactly_at_the_level_after_many_laps_is_not_worn() {
        let mut tires = Tires::new(TireRules {
            wear_per_lap: 2.0,
            ..rules()
        });
        for _ in 0..40 {
            tires.complete_lap(false, None);
        }
        assert!(!tires.gauge(at(0)).worn);
    }

    #[test]
    fn rain_tires_wear_faster_on_a_dry_track_and_slicks_count_as_wrong_in_the_rain() {
        let rules = rules();
        assert_eq!(rules.lap_wear(TireType::Slick, false, 1.0), 10.0);
        assert_eq!(rules.lap_wear(TireType::Slick, true, 1.0), 10.0);
        assert_eq!(rules.lap_wear(TireType::Rain, true, 1.0), 10.0);
        assert_eq!(rules.lap_wear(TireType::Rain, false, 1.0), 30.0);
        let mut tires = Tires::new(rules);
        tires.turn_weather(true, at(0));
        assert!(tires.complete_lap(false, None).wrong_type);
    }

    #[test]
    fn standing_the_change_time_changes_the_tires_to_suit_the_weather() {
        let mut tires = Tires::worn_to(rules(), 30.0);
        tires.turn_weather(true, at(9_000));
        tires.arrive(at(10_000));
        assert_eq!(tires.settle(at(14_999)), None);
        assert_eq!(
            tires.gauge(at(12_000)).changing,
            Some(Duration::from_secs(2))
        );
        let change = tires.settle(at(20_000)).unwrap();
        assert_eq!(change.at, at(15_000));
        assert_eq!(change.tire_type, TireType::Rain);
        assert_eq!(tires.level(), 100.0);
        assert_eq!(tires.gauge(at(20_000)).changing, None);
        assert_eq!(tires.gauge(at(20_000)).changes, 1);
        // Once per stop.
        tires.turn_weather(false, at(30_000));
        assert_eq!(tires.settle(at(40_000)), None);
        tires.leave();
        tires.arrive(at(50_000));
        let change = tires.settle(at(55_000)).unwrap();
        assert_eq!(change.tire_type, TireType::Slick);
    }

    #[test]
    fn a_short_stand_changes_nothing() {
        let mut tires = Tires::worn_to(rules(), 30.0);
        tires.arrive(at(0));
        tires.leave();
        assert_eq!(tires.settle(at(10_000)), None);
        assert_eq!(tires.level(), 30.0);
    }

    #[test]
    fn a_pause_begins_the_stand_anew() {
        let mut tires = Tires::worn_to(rules(), 30.0);
        tires.arrive(at(0));
        tires.pause();
        assert_eq!(tires.settle(at(9_000)), None);
        tires.resume(at(10_000));
        assert_eq!(tires.settle(at(14_000)), None);
        assert_eq!(tires.settle(at(15_000)).unwrap().at, at(15_000));
    }

    #[test]
    fn a_lap_ends_a_stand_at_start_finish_but_not_one_apart() {
        let mut tires = Tires::worn_to(rules(), 30.0);
        tires.arrive(at(0));
        tires.complete_lap(false, None);
        assert_eq!(tires.settle(at(9_000)), None);
        let mut tires = Tires::worn_to(rules(), 30.0);
        tires.arrive(at(0));
        tires.complete_lap(true, None);
        assert!(tires.settle(at(9_000)).is_some());
        // A second lap in the same stand: the exit went unnoticed.
        let mut tires = Tires::worn_to(rules(), 30.0);
        tires.arrive(at(0));
        tires.complete_lap(true, None);
        tires.complete_lap(true, None);
        assert_eq!(tires.settle(at(9_000)), None);
    }

    #[test]
    fn the_penalty_of_worn_tires_follows_the_rules() {
        let fixed = TireRules {
            worn: WornTires::Penalty(Duration::from_millis(700)),
            ..rules()
        };
        assert_eq!(fixed.worn_penalty(25.0), None);
        assert_eq!(fixed.worn_penalty(5.0), Some(Duration::from_millis(700)));
        let rising = TireRules {
            worn: WornTires::RisingPenalty {
                at_level: Duration::from_millis(200),
                at_zero: Duration::from_secs(1),
            },
            ..rules()
        };
        assert_eq!(rising.worn_penalty(20.0), None);
        assert_eq!(rising.worn_penalty(10.0), Some(Duration::from_millis(600)));
        assert_eq!(rising.worn_penalty(0.0), Some(Duration::from_secs(1)));
        assert_eq!(rising.worn_penalty(15.0), Some(Duration::from_millis(400)));
        assert_eq!(rules().worn_penalty(0.0), None);
    }

    #[test]
    fn rain_tires_become_slicks_worn_as_they_were() {
        let mut tires = Tires::worn_to(rules(), 50.0);
        tires.turn_weather(true, at(0));
        tires.arrive(at(0));
        tires.settle(at(5_000));
        tires.complete_lap(false, None);
        tires.to_slicks();
        assert_eq!(tires.tire_type(), TireType::Slick);
        assert_eq!(tires.level(), 90.0);
    }

    #[test]
    fn reminders_come_once_per_level_and_again_after_a_change() {
        let mut tires = Tires::new(rules());
        let mut watch = TireWatch::default();
        let mut lap = |tires: &mut Tires| {
            tires.complete_lap(false, None);
            watch.see(&tires.gauge(at(0)))
        };
        for _ in 0..6 {
            assert_eq!(lap(&mut tires), []);
        }
        assert_eq!(lap(&mut tires), [TireNotice::Reminder(30)]); // 30 %
        assert_eq!(lap(&mut tires), [TireNotice::Reminder(20)]); // 20 %
        assert_eq!(
            lap(&mut tires),
            [TireNotice::Reminder(10), TireNotice::Worn]
        ); // 10 %
        assert_eq!(lap(&mut tires), []); // 0 %
        tires.arrive(at(0));
        tires.settle(at(5_000));
        assert_eq!(watch.see(&tires.gauge(at(5_000))), []);
        for _ in 0..7 {
            tires.complete_lap(false, None);
        }
        assert_eq!(
            watch.see(&tires.gauge(at(5_000))),
            [TireNotice::Reminder(30)]
        );
    }

    #[test]
    fn tires_worn_from_the_start_are_told_after_the_first_lap() {
        let tires = Tires::worn_to(rules(), 15.0);
        let mut watch = TireWatch::default();
        assert_eq!(watch.see(&tires.gauge(at(0))), []);
        let mut tires = tires;
        tires.complete_lap(false, None);
        assert_eq!(
            watch.see(&tires.gauge(at(0))),
            [TireNotice::Reminder(10), TireNotice::Worn]
        );
    }

    #[test]
    fn tires_without_wear_keep_their_level_and_are_never_worn() {
        let rules = TireRules::without_wear(Duration::from_secs(4), Duration::from_secs(2));
        assert!(!rules.wear);
        assert_eq!(rules.change_time, Duration::from_secs(4));
        assert_eq!(rules.wrong_type_penalty, Duration::from_secs(2));
        assert_eq!(rules.lap_wear(TireType::Rain, false, 1.5), 0.0);
        assert_eq!(rules.worn_penalty(0.0), None);
        let mut tires = Tires::new(rules);
        let mut watch = TireWatch::default();
        let judged = Pace {
            factor: 2.0,
            judged: true,
        };
        for _ in 0..60 {
            let lap = tires.complete_lap(false, Some(judged));
            assert!(!lap.worn && !lap.wrong_type);
            assert_eq!(watch.see(&tires.gauge(at(0))), []);
        }
        let gauge = tires.gauge(at(0));
        assert_eq!(
            (gauge.level, gauge.worn, gauge.reminder),
            (100.0, false, None)
        );
        assert_eq!(gauge.consumption, None);
    }

    /// Tires without wear, changed in 5 s.
    fn typed() -> Tires {
        Tires::new(TireRules::without_wear(
            Duration::from_secs(5),
            Duration::from_secs(1),
        ))
    }

    /// The change at `millis` to tires of `tire_type`.
    fn changed(millis: u64, tire_type: TireType) -> Option<TireChange> {
        Some(TireChange {
            at: at(millis),
            tire_type,
        })
    }

    #[test]
    fn tires_without_wear_change_to_suit_the_weather_and_can_be_the_wrong_type() {
        let mut tires = typed();
        tires.turn_weather(true, at(5_000));
        assert!(tires.complete_lap(false, None).wrong_type);
        tires.arrive(at(10_000));
        assert_eq!(
            tires.gauge(at(12_000)).changing,
            Some(Duration::from_secs(2))
        );
        assert_eq!(tires.settle(at(15_000)), changed(15_000, TireType::Rain));
        assert_eq!(tires.gauge(at(15_000)).changing, None);
        tires.leave();
        assert!(!tires.complete_lap(false, None).wrong_type);
        tires.turn_weather(false, at(20_000));
        assert!(tires.complete_lap(false, None).wrong_type);
        assert_eq!(tires.level(), 100.0);
    }

    #[test]
    fn tires_without_wear_that_suit_the_weather_stay_on() {
        let mut tires = typed();
        tires.arrive(at(10_000));
        assert_eq!(tires.gauge(at(12_000)).changing, None);
        assert_eq!(tires.settle(at(60_000)), None);
        assert_eq!(tires.gauge(at(60_000)).changes, 0);
        tires.leave();
        // Rain tires in the rain likewise.
        tires.turn_weather(true, at(61_000));
        tires.arrive(at(70_000));
        assert!(tires.settle(at(75_000)).is_some());
        tires.leave();
        tires.arrive(at(80_000));
        assert_eq!(tires.gauge(at(82_000)).changing, None);
        assert_eq!(tires.settle(at(90_000)), None);
        assert_eq!(tires.gauge(at(90_000)).changes, 1);
    }

    #[test]
    fn without_wear_the_change_time_counts_from_when_the_weather_turned_in_the_stand() {
        let mut tires = typed();
        tires.arrive(at(10_000));
        assert_eq!(tires.settle(at(22_000)), None);
        tires.turn_weather(true, at(22_000));
        assert_eq!(
            tires.gauge(at(23_000)).changing,
            Some(Duration::from_secs(1))
        );
        assert_eq!(tires.settle(at(26_999)), None);
        assert_eq!(tires.settle(at(40_000)), changed(27_000, TireType::Rain));
        // Rain tires as the track dries, in a stand of their own.
        tires.leave();
        tires.arrive(at(50_000));
        assert_eq!(tires.settle(at(58_000)), None);
        tires.turn_weather(false, at(58_000));
        assert_eq!(tires.settle(at(70_000)), changed(63_000, TireType::Slick));
    }

    #[test]
    fn without_wear_rain_that_ends_before_the_change_is_done_needs_none() {
        let mut tires = typed();
        tires.turn_weather(true, at(5_000));
        tires.arrive(at(10_000));
        assert_eq!(tires.settle(at(13_000)), None);
        tires.turn_weather(false, at(13_000));
        assert_eq!(tires.gauge(at(14_000)).changing, None);
        assert_eq!(tires.settle(at(20_000)), None);
        // It begins again: the change time counts anew.
        tires.turn_weather(true, at(20_000));
        assert_eq!(tires.settle(at(30_000)), changed(25_000, TireType::Rain));
    }

    #[test]
    fn a_stand_told_late_needs_its_change_from_the_turn_of_the_weather() {
        let mut tires = typed();
        tires.turn_weather(true, at(10_020));
        // The car arrived before that, but its sensor told of it after.
        tires.arrive(at(10_000));
        assert_eq!(tires.settle(at(20_000)), changed(15_020, TireType::Rain));
    }

    #[test]
    fn without_wear_a_pause_begins_the_change_anew() {
        let mut tires = typed();
        tires.arrive(at(10_000));
        tires.turn_weather(true, at(12_000));
        tires.pause();
        assert_eq!(tires.gauge(at(13_000)).changing, None);
        assert_eq!(tires.settle(at(30_000)), None);
        tires.resume(at(30_000));
        assert_eq!(tires.settle(at(40_000)), changed(35_000, TireType::Rain));
        // Rain that ends in a pause counts from the resume too.
        tires.leave();
        tires.arrive(at(50_000));
        tires.pause();
        tires.turn_weather(false, at(55_000));
        tires.resume(at(60_000));
        assert_eq!(tires.settle(at(70_000)), changed(65_000, TireType::Slick));
    }

    #[test]
    fn with_wear_the_weather_turning_in_the_stand_leaves_its_change_time() {
        let mut tires = Tires::worn_to(rules(), 30.0);
        tires.arrive(at(10_000));
        assert_eq!(tires.settle(at(13_000)), None);
        tires.turn_weather(true, at(13_000));
        assert_eq!(
            tires.gauge(at(14_000)).changing,
            Some(Duration::from_secs(4))
        );
        assert_eq!(tires.settle(at(20_000)), changed(15_000, TireType::Rain));
    }

    #[test]
    fn runs_begun_when_every_stand_changed_the_tires_keep_to_that() {
        let mut tires = Tires::new(TireRules {
            change_fitting: true,
            ..typed().rules
        });
        tires.arrive(at(10_000));
        assert_eq!(
            tires.gauge(at(12_000)).changing,
            Some(Duration::from_secs(2))
        );
        assert_eq!(tires.settle(at(20_000)), changed(15_000, TireType::Slick));
        // Which was the stop's change, whatever the weather does then.
        tires.turn_weather(true, at(20_000));
        assert_eq!(tires.settle(at(40_000)), None);
    }

    #[test]
    fn wear_by_driving_style_is_the_normal_wear_times_the_factor() {
        let rules = rules();
        assert_eq!(rules.lap_wear(TireType::Slick, false, 1.5), 15.0);
        assert_eq!(rules.lap_wear(TireType::Rain, false, 0.5), 15.0);
    }

    #[test]
    fn the_gauge_shows_the_last_lap_and_estimates_the_laps_until_worn() {
        let mut tires = Tires::new(rules());
        assert_eq!(tires.gauge(at(0)).consumption, None);
        tires.complete_lap(false, None);
        assert_eq!(tires.gauge(at(0)).consumption, None);
        let judged = Pace {
            factor: 2.0,
            judged: true,
        };
        tires.complete_lap(false, Some(judged));
        tires.complete_lap(false, Some(Pace::NORMAL));
        let gauge = tires.gauge(at(0));
        assert_eq!(gauge.level, 60.0);
        let consumption = gauge.consumption.unwrap();
        assert_eq!(consumption.last_lap.amount, 10.0);
        // 60 % at 20 % a lap: laps on 60, 40 and 20 %, worn below 20 %.
        assert_eq!(consumption.laps_left, 3);
        let mut tires = Tires::worn_to(rules(), 15.0);
        tires.complete_lap(false, Some(judged));
        assert_eq!(tires.gauge(at(0)).consumption.unwrap().laps_left, 0);
    }
}
