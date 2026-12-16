//! Fuel: a simulated tank per lane that empties lap by lap and is refilled
//! while the car stands over its sensor.
//!
//! Amounts are percent of a full tank, the same for every car. A car
//! refuels by stopping at its lane's refuel point: over the start/finish
//! sensor (the pass that brings it there counts as usual), over a refuel
//! sensor of its own or in a refuel zone. Once it has stood there for the
//! delay the tank fills by the rules until the car leaves.

use std::time::Duration;

use crate::driving_style::{Consumption, Pace, UseLog};
use crate::time::Timestamp;

/// A full tank, in percent.
pub const FULL_TANK: f64 = 100.0;

/// How a stop over the sensor fills the tank, once the delay has passed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Refuelling {
    /// Fills by this many percent per second for as long as the car stands.
    Rate { per_second: f64 },
    /// Adds this many percent once per stop.
    Amount(f64),
    /// Fills the tank completely.
    Full,
}

/// What a lap driven on an empty tank means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyTank {
    /// The lap does not count.
    LapsDoNotCount,
    /// The lap counts, but this much is added to the driver's total time.
    Penalty(Duration),
}

/// The fuel rules of races and practice, from the race profile.
#[derive(Debug, Clone, PartialEq)]
pub struct FuelRules {
    /// Percent of a full tank used per lap; above 0.
    pub consumption_per_lap: f64,
    /// At or below this level (percent) the tank counts as low.
    pub low_level: f64,
    /// The levels (whole percent) at which the driver is reminded to
    /// refuel, in any order; empty for no reminders.
    pub reminders: Vec<u8>,
    pub refuelling: Refuelling,
    /// How long a car must stand over the sensor before refuelling begins.
    pub delay: Duration,
    pub empty_tank: EmptyTank,
    /// In a race in heats, whether drivers take what is left in their tank
    /// to their next heat; else every heat starts with full tanks, as the
    /// final always does.
    pub carry_between_heats: bool,
}

impl FuelRules {
    /// Percent of a full tank one lap uses at `factor` times the normal
    /// amount (1 without driving style). The one place the fuel of a lap is
    /// worked out, beside the wear of the tires
    /// ([`TireRules::lap_wear`](crate::tires::TireRules::lap_wear)).
    pub fn lap_consumption(&self, factor: f64) -> f64 {
        self.consumption_per_lap * factor
    }
}

impl Default for FuelRules {
    fn default() -> Self {
        Self {
            consumption_per_lap: 2.5,
            low_level: 20.0,
            reminders: vec![20, 10, 5],
            refuelling: Refuelling::Rate { per_second: 15.0 },
            delay: Duration::from_secs(2),
            empty_tank: EmptyTank::LapsDoNotCount,
            carry_between_heats: true,
        }
    }
}

/// What a tank shows at a moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FuelGauge {
    /// Percent of a full tank, from 0 to 100.
    pub level: f64,
    /// Fuel is flowing into the tank right now.
    pub refuelling: bool,
    /// At or below the low level, but not empty.
    pub low: bool,
    pub empty: bool,
    /// How many more laps count with this fuel, the lap that empties the
    /// tank included; by driving style an estimate from the last laps.
    pub laps_left: u32,
    /// By driving style, once a lap was driven: what the last lap used and
    /// the estimate of the laps left; `None` otherwise.
    pub consumption: Option<Consumption>,
    /// The race profile's low level, in percent, for gauges that mark it.
    pub low_level: f64,
    /// The lowest level of [`FuelRules::reminders`] the tank has reached;
    /// `None` while it is above them all.
    pub reminder: Option<u8>,
    /// Whether a lap has used fuel (or would have) since the start.
    driven: bool,
    /// The laps that ended on an empty tank so far.
    pub(crate) empty_laps: EmptyLaps,
}

/// Counts the laps that ended on an empty tank, whether they count for the
/// driver or not. Kept by the tank rather than by whoever looks at it, so
/// that it does not depend on when somebody looks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct EmptyLaps {
    /// Laps that emptied the tank: how often it ran empty.
    emptied: u32,
    /// Laps driven on a tank that was empty already.
    driven: u32,
}

/// What was last seen of a lane's tank, to tell when to remind its driver.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FuelWatch {
    reminder: Option<u8>,
    empty_laps: EmptyLaps,
}

/// What a driver is told about the tank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FuelNotice {
    /// The tank dropped to this reminder level.
    Reminder(u8),
    /// A lap ended on an empty tank; `again` unless it was the lap that
    /// emptied it.
    Empty { again: bool },
}

impl FuelWatch {
    /// What is new in `gauge` since the last call. Of several reminder
    /// levels passed at once only the lowest is told, and none once the
    /// tank is empty; refuelling above a level makes it count again. An
    /// empty tank is told at the lap that empties it and at every further
    /// lap until the car has refuelled. A tank low from the start on is
    /// told after the first lap.
    pub(crate) fn see(&mut self, gauge: &FuelGauge) -> Option<FuelNotice> {
        let seen = std::mem::replace(
            self,
            Self {
                reminder: gauge.reminder.filter(|_| gauge.driven),
                empty_laps: gauge.empty_laps,
            },
        );
        if gauge.empty {
            return (gauge.empty_laps != seen.empty_laps).then_some(FuelNotice::Empty {
                again: gauge.empty_laps.emptied == seen.empty_laps.emptied,
            });
        }
        self.reminder
            .filter(|level| seen.reminder.is_none_or(|before| *level < before))
            .map(FuelNotice::Reminder)
    }
}

/// Fuel taken in at the refuel point, as saved results keep it to replay
/// the gauge: from `from` to `to` the level rose evenly from `from_level`
/// to `to_level` (all at once where both times are the same: an amount or
/// a full tank given at once).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inflow {
    pub from: Timestamp,
    pub to: Timestamp,
    pub from_level: f64,
    pub to_level: f64,
}

/// One lane's tank.
#[derive(Debug, Clone)]
pub struct Tank {
    rules: FuelRules,
    /// The level when no stop is under way, or when the current stop
    /// began (or was last resumed).
    level: f64,
    stop: Option<Stop>,
    /// Whether a lap was completed.
    driven: bool,
    empty_laps: EmptyLaps,
    /// What the laps used, once a lap was driven by driving style.
    log: Option<UseLog>,
    /// The fuel taken in so far, in order.
    inflows: Vec<Inflow>,
}

/// A car standing at its refuel point.
#[derive(Debug, Clone, Copy)]
struct Stop {
    /// From when the stop is timed; `None` while the race is paused.
    since: Option<Timestamp>,
    /// Whether the delay has been served since `since`, so fuel flows
    /// from `since` on.
    waited: bool,
    /// Whether an amount or a full tank has already been given this stop.
    given: bool,
    /// Whether a lap was completed during the stop.
    lapped: bool,
}

impl Stop {
    fn new(at: Timestamp) -> Self {
        Self {
            since: Some(at),
            waited: false,
            given: false,
            lapped: false,
        }
    }
}

impl Tank {
    /// A full tank.
    pub fn full(rules: FuelRules) -> Self {
        Self::filled_to(rules, FULL_TANK)
    }

    /// A tank with `level` percent in it.
    pub fn filled_to(rules: FuelRules, level: f64) -> Self {
        Self {
            rules,
            level: level.clamp(0.0, FULL_TANK),
            stop: None,
            driven: false,
            empty_laps: EmptyLaps::default(),
            log: None,
            inflows: Vec::new(),
        }
    }

    /// The fuel taken in so far, in order: each piece ends where a stop
    /// ended, was paused or went on across a lap.
    pub fn inflows(&self) -> &[Inflow] {
        &self.inflows
    }

    /// Notes the fuel taken in the stop under way up to `at`, before the
    /// level is taken over as it is then.
    fn note_inflow(&mut self, at: Timestamp) {
        let Some(from) = self.flows_from().filter(|from| at >= *from) else {
            return;
        };
        let to_level = self.level(at);
        if to_level <= self.level {
            return;
        }
        let to = match self.rules.refuelling {
            Refuelling::Rate { per_second } if per_second > 0.0 => {
                let full_after = Duration::from_secs_f64((to_level - self.level) / per_second);
                (from + full_after).min(at)
            }
            _ => from,
        };
        self.inflows.push(Inflow {
            from,
            to,
            from_level: self.level,
            to_level,
        });
    }

    /// The level at `now`, including fuel taken in a stop under way.
    pub fn level(&self, now: Timestamp) -> f64 {
        let Some(flows_from) = self.flows_from() else {
            return self.level;
        };
        let given = self.stop.is_some_and(|stop| stop.given);
        let Some(flowing) = now.since(flows_from) else {
            return self.level;
        };
        let level = match self.rules.refuelling {
            Refuelling::Rate { per_second } => self.level + per_second * flowing.as_secs_f64(),
            Refuelling::Amount(_) | Refuelling::Full if given => self.level,
            Refuelling::Amount(amount) => self.level + amount,
            Refuelling::Full => FULL_TANK,
        };
        level.min(FULL_TANK)
    }

    /// From when fuel flows in the stop under way, unless the race is
    /// paused.
    fn flows_from(&self) -> Option<Timestamp> {
        let stop = self.stop?;
        let since = stop.since?;
        Some(if stop.waited {
            since
        } else {
            since + self.rules.delay
        })
    }

    pub fn gauge(&self, now: Timestamp) -> FuelGauge {
        let level = self.level(now);
        let refuelling = self.flows_from().is_some_and(|from| {
            now >= from
                && level < FULL_TANK
                && matches!(self.rules.refuelling, Refuelling::Rate { .. })
        });
        let per_lap = self
            .log
            .as_ref()
            .map_or(self.rules.consumption_per_lap, |log| {
                log.per_lap(self.rules.consumption_per_lap)
            });
        // A hair below, so that 30.000000000000004 % at 10 % a lap does not
        // count as a fourth lap.
        let laps_left = (level / per_lap - 1e-9).ceil().max(0.0) as u32;
        FuelGauge {
            level,
            refuelling,
            low: level > 0.0 && level <= self.rules.low_level,
            empty: level <= 0.0,
            laps_left,
            consumption: self
                .log
                .as_ref()
                .and_then(UseLog::last)
                .map(|last_lap| Consumption {
                    last_lap,
                    laps_left,
                }),
            low_level: self.rules.low_level,
            reminder: self
                .rules
                .reminders
                .iter()
                .copied()
                .filter(|reminder| level <= f64::from(*reminder))
                .min(),
            driven: self.driven,
            empty_laps: self.empty_laps,
        }
    }

    /// Uses the fuel of a lap completed with `level` left in the tank, at
    /// `pace` by driving style (`None` without). Returns whether there was
    /// any.
    fn use_lap(&mut self, level: f64, pace: Option<Pace>) -> bool {
        let had_fuel = level > 0.0;
        self.driven = true;
        let factor = pace.map_or(1.0, |pace| pace.factor);
        let used = self.rules.lap_consumption(factor);
        self.level = (level - used).max(0.0);
        if let Some(pace) = pace {
            self.log
                .get_or_insert_with(UseLog::default)
                .push(used, pace);
        }
        if !had_fuel {
            self.empty_laps.driven += 1;
        } else if self.level <= 0.0 {
            self.empty_laps.emptied += 1;
        }
        had_fuel
    }

    /// Uses the fuel of a completed lap. Returns whether the lap was
    /// driven with fuel: a lap that empties the tank still was, the laps
    /// after it are not. A stop under way ends without fuel, since the car
    /// must have left the sensor unnoticed to complete a lap.
    pub fn complete_lap(&mut self) -> bool {
        self.complete_paced_lap(None)
    }

    /// [`Tank::complete_lap`] at `pace` by driving style (`None` without).
    pub fn complete_paced_lap(&mut self, pace: Option<Pace>) -> bool {
        self.stop = None;
        self.use_lap(self.level, pace)
    }

    /// The level a lap completed at `at` is driven on, as
    /// [`Tank::complete_lap_during_stop`] (`during_stop`) or
    /// [`Tank::complete_lap`] would take it.
    pub(crate) fn lap_level(&self, at: Timestamp, during_stop: bool) -> f64 {
        match self.stop {
            Some(stop) if during_stop && !stop.lapped => self.level(at),
            _ => self.level,
        }
    }

    /// Uses the fuel of a lap completed at `at` while the car may still
    /// be at a refuel point away from start/finish, e.g. a refuel zone
    /// that spans it. Returns whether the lap was driven with fuel, as
    /// [`Tank::complete_lap`] does. A stop under way goes on with the fuel
    /// taken so far; one that already went on across a lap ends without
    /// more fuel, since the car must have left unnoticed. `pace` as for
    /// [`Tank::complete_paced_lap`].
    pub fn complete_lap_during_stop(&mut self, at: Timestamp, pace: Option<Pace>) -> bool {
        let Some(stop) = self.stop.filter(|stop| !stop.lapped) else {
            return self.complete_paced_lap(pace);
        };
        let level = self.level(at);
        let flowing = self.flows_from().is_some_and(|from| at >= from);
        self.note_inflow(at);
        self.stop = Some(Stop {
            since: if flowing { Some(at) } else { stop.since },
            waited: stop.waited || flowing,
            given: stop.given || flowing,
            lapped: true,
        });
        self.use_lap(level, pace)
    }

    /// The car reached its refuel point at `at`; a stop begins unless one
    /// is under way (e.g. a bouncing sensor).
    pub fn arrive(&mut self, at: Timestamp) {
        if self.stop.is_none() {
            self.stop = Some(Stop::new(at));
        }
    }

    /// The car left its refuel point at `at`: it keeps what it has taken.
    pub fn leave(&mut self, at: Timestamp) {
        self.note_inflow(at);
        self.level = self.level(at);
        self.stop = None;
    }

    /// The race is paused at `at`: no fuel flows until [`Tank::resume`].
    pub fn pause(&mut self, at: Timestamp) {
        let level = self.level(at);
        let flowing = self.flows_from().is_some_and(|from| at >= from);
        self.note_inflow(at);
        if let Some(stop) = &mut self.stop {
            stop.since = None;
            stop.given |= flowing;
            self.level = level;
        }
    }

    /// The race resumes at `at`; a car still on the sensor waits for the
    /// delay again.
    pub fn resume(&mut self, at: Timestamp) {
        if let Some(stop) = &mut self.stop {
            stop.since = Some(at);
            stop.waited = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driving_style::Pace;

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn rules(refuelling: Refuelling) -> FuelRules {
        FuelRules {
            consumption_per_lap: 10.0,
            low_level: 20.0,
            reminders: vec![20, 10, 5],
            refuelling,
            delay: Duration::from_secs(1),
            empty_tank: EmptyTank::LapsDoNotCount,
            carry_between_heats: true,
        }
    }

    const RATE: Refuelling = Refuelling::Rate { per_second: 5.0 };

    fn tank_at(level_laps: usize, refuelling: Refuelling) -> Tank {
        let mut tank = Tank::full(rules(refuelling));
        for _ in 0..level_laps {
            tank.complete_lap();
        }
        tank
    }

    #[test]
    fn a_new_tank_is_full() {
        let tank = Tank::full(rules(RATE));
        assert_eq!(tank.level(at(0)), 100.0);
        let gauge = tank.gauge(at(0));
        assert!(!gauge.low && !gauge.empty && !gauge.refuelling);
    }

    #[test]
    fn the_gauge_tells_its_low_level() {
        let tank = Tank::full(rules(RATE));
        assert_eq!(tank.gauge(at(0)).low_level, tank.rules.low_level);
    }

    #[test]
    fn the_gauge_counts_the_laps_the_fuel_lasts() {
        assert_eq!(Tank::full(rules(RATE)).gauge(at(0)).laps_left, 10);
        let mut tank = tank_at(8, Refuelling::Amount(4.0));
        assert_eq!(tank.gauge(at(0)).laps_left, 2);
        // 24 %: two laps of 10 %, and the lap that empties the tank still counts.
        tank.arrive(at(0));
        assert_eq!(tank.gauge(at(1_000)).laps_left, 3);
        let mut tank = tank_at(10, RATE);
        assert_eq!(tank.gauge(at(0)).laps_left, 0);
        tank.complete_lap();
        assert_eq!(tank.gauge(at(0)).laps_left, 0);
        // 100 % less ten laps of 9.3 % leaves 7 % (up to rounding): one lap.
        let mut tank = Tank::full(FuelRules {
            consumption_per_lap: 9.3,
            ..rules(RATE)
        });
        for _ in 0..10 {
            tank.complete_lap();
        }
        assert_eq!(tank.gauge(at(0)).laps_left, 1);
        let mut tank = Tank::full(FuelRules {
            consumption_per_lap: 0.1,
            ..rules(RATE)
        });
        for _ in 0..700 {
            tank.complete_lap();
        }
        assert_eq!(tank.gauge(at(0)).laps_left, 300);
    }

    #[test]
    fn each_lap_uses_fuel() {
        let mut tank = Tank::full(rules(RATE));
        assert!(tank.complete_lap());
        assert!(tank.complete_lap());
        assert_eq!(tank.level(at(0)), 80.0);
    }

    #[test]
    fn the_lap_that_empties_the_tank_counts_the_next_does_not() {
        let mut tank = tank_at(9, RATE);
        assert!(tank.complete_lap());
        assert_eq!(tank.level(at(0)), 0.0);
        assert!(!tank.complete_lap());
        assert_eq!(tank.level(at(0)), 0.0);
    }

    #[test]
    fn the_gauge_shows_low_and_empty() {
        let mut tank = tank_at(7, RATE);
        assert!(!tank.gauge(at(0)).low);
        tank.complete_lap();
        assert!(tank.gauge(at(0)).low);
        tank.complete_lap();
        tank.complete_lap();
        let gauge = tank.gauge(at(0));
        assert!(gauge.empty && !gauge.low);
    }

    #[test]
    fn the_fuel_taken_in_is_kept_piece_by_piece() {
        // 50 %, 5 % a second after a delay of 1 s.
        let mut tank = tank_at(5, RATE);
        tank.arrive(at(10_000));
        tank.pause(at(13_000));
        tank.resume(at(20_000));
        tank.leave(at(22_500));
        assert_eq!(
            tank.inflows(),
            [
                Inflow {
                    from: at(11_000),
                    to: at(13_000),
                    from_level: 50.0,
                    to_level: 60.0
                },
                Inflow {
                    from: at(21_000),
                    to: at(22_500),
                    from_level: 60.0,
                    to_level: 67.5
                },
            ]
        );
        // Full before the car left: the piece ends when it was full.
        let mut tank = tank_at(1, RATE);
        tank.arrive(at(0));
        tank.leave(at(10_000));
        assert_eq!(tank.inflows()[0].to, at(3_000));
        assert_eq!(tank.inflows()[0].to_level, 100.0);
        // Too short a stand, or a lap that ends the stop: nothing taken.
        let mut tank = tank_at(5, RATE);
        tank.arrive(at(0));
        tank.leave(at(900));
        tank.arrive(at(2_000));
        tank.complete_lap();
        assert!(tank.inflows().is_empty());
        // An amount comes at once.
        let mut tank = tank_at(5, Refuelling::Amount(20.0));
        tank.arrive(at(0));
        tank.leave(at(5_000));
        assert_eq!(
            tank.inflows(),
            [Inflow {
                from: at(1_000),
                to: at(1_000),
                from_level: 50.0,
                to_level: 70.0
            }]
        );
        // A refuel zone across start/finish: the lap splits the piece.
        let mut tank = tank_at(5, RATE);
        tank.arrive(at(0));
        tank.complete_lap_during_stop(at(2_000), None);
        tank.leave(at(4_000));
        let pieces: Vec<_> = tank
            .inflows()
            .iter()
            .map(|inflow| (inflow.from, inflow.to, inflow.from_level, inflow.to_level))
            .collect();
        assert_eq!(
            pieces,
            [
                (at(1_000), at(2_000), 50.0, 55.0),
                (at(2_000), at(4_000), 45.0, 55.0)
            ]
        );
    }

    #[test]
    fn standing_on_the_sensor_fills_at_the_rate_after_the_delay() {
        let mut tank = tank_at(5, RATE);
        tank.arrive(at(10_000));
        assert_eq!(tank.level(at(10_900)), 50.0);
        assert!(!tank.gauge(at(10_900)).refuelling);
        assert_eq!(tank.level(at(13_000)), 60.0);
        assert!(tank.gauge(at(13_000)).refuelling);
        tank.leave(at(14_000));
        assert_eq!(tank.level(at(20_000)), 65.0);
        assert!(!tank.gauge(at(20_000)).refuelling);
    }

    #[test]
    fn a_tank_never_fills_beyond_full() {
        let mut tank = tank_at(1, RATE);
        tank.arrive(at(0));
        assert_eq!(tank.level(at(60_000)), 100.0);
        assert!(!tank.gauge(at(60_000)).refuelling);
    }

    #[test]
    fn passing_without_stopping_takes_no_fuel() {
        let mut tank = tank_at(5, RATE);
        tank.arrive(at(0));
        tank.leave(at(30));
        assert_eq!(tank.level(at(5_000)), 50.0);
    }

    #[test]
    fn a_fixed_amount_is_given_once_per_stop() {
        let mut tank = tank_at(8, Refuelling::Amount(30.0));
        tank.arrive(at(0));
        assert_eq!(tank.level(at(999)), 20.0);
        assert_eq!(tank.level(at(1_000)), 50.0);
        assert_eq!(tank.level(at(9_000)), 50.0);
        tank.leave(at(9_000));
        tank.arrive(at(20_000));
        assert_eq!(tank.level(at(21_000)), 80.0);
    }

    #[test]
    fn full_refuelling_fills_the_tank_after_the_delay() {
        let mut tank = tank_at(9, Refuelling::Full);
        tank.arrive(at(0));
        assert_eq!(tank.level(at(500)), 10.0);
        assert_eq!(tank.level(at(1_000)), 100.0);
    }

    #[test]
    fn a_second_arrival_during_a_stop_does_not_restart_it() {
        let mut tank = tank_at(5, RATE);
        tank.arrive(at(0));
        tank.arrive(at(900)); // bouncing sensor
        assert_eq!(tank.level(at(2_000)), 55.0);
    }

    #[test]
    fn a_lap_during_a_stop_ends_it_without_fuel() {
        let mut tank = tank_at(5, RATE);
        tank.arrive(at(0));
        tank.complete_lap();
        assert_eq!(tank.level(at(10_000)), 40.0);
    }

    #[test]
    fn no_fuel_flows_during_a_pause_and_the_delay_starts_again_after() {
        let mut tank = tank_at(5, RATE);
        tank.arrive(at(0));
        tank.pause(at(2_000)); // 1 s of filling: 55
        assert_eq!(tank.level(at(10_000)), 55.0);
        tank.resume(at(10_000));
        assert_eq!(tank.level(at(10_500)), 55.0);
        assert_eq!(tank.level(at(12_000)), 60.0);
    }

    #[test]
    fn an_amount_given_before_a_pause_is_not_given_again() {
        let mut tank = tank_at(8, Refuelling::Amount(30.0));
        tank.arrive(at(0));
        tank.pause(at(2_000));
        tank.resume(at(5_000));
        assert_eq!(tank.level(at(9_000)), 50.0);
    }

    #[test]
    fn leaving_during_a_pause_keeps_the_level() {
        let mut tank = tank_at(5, RATE);
        tank.arrive(at(0));
        tank.pause(at(2_000));
        tank.leave(at(3_000));
        tank.resume(at(4_000));
        assert_eq!(tank.level(at(9_000)), 55.0);
    }

    #[test]
    fn a_lap_through_a_refuel_zone_keeps_the_stop_and_its_fuel() {
        let mut tank = tank_at(5, RATE);
        tank.arrive(at(0));
        // Start/finish lies in the zone: 1 s of filling (55 %), then the lap.
        assert!(tank.complete_lap_during_stop(at(2_000), None));
        assert_eq!(tank.level(at(2_000)), 45.0);
        assert!(tank.gauge(at(2_000)).refuelling);
        // The delay is not served again.
        assert_eq!(tank.level(at(4_000)), 55.0);
        tank.leave(at(5_000));
        assert_eq!(tank.level(at(9_000)), 60.0);
    }

    #[test]
    fn a_lap_through_a_refuel_zone_before_the_delay_keeps_waiting() {
        let mut tank = tank_at(8, Refuelling::Amount(30.0));
        tank.arrive(at(0));
        tank.complete_lap_during_stop(at(500), None);
        assert_eq!(tank.level(at(900)), 10.0);
        assert_eq!(tank.level(at(1_000)), 40.0);
    }

    #[test]
    fn an_amount_given_before_a_lap_through_a_refuel_zone_is_not_given_again() {
        let mut tank = tank_at(8, Refuelling::Amount(30.0));
        tank.arrive(at(0));
        tank.complete_lap_during_stop(at(2_000), None);
        assert_eq!(tank.level(at(5_000)), 40.0);
        let mut tank = tank_at(1, Refuelling::Full);
        tank.arrive(at(0));
        tank.complete_lap_during_stop(at(2_000), None);
        assert_eq!(tank.level(at(5_000)), 90.0);
    }

    #[test]
    fn a_second_lap_during_a_stop_away_from_start_finish_ends_it() {
        let mut tank = tank_at(5, RATE);
        tank.arrive(at(0));
        tank.complete_lap_during_stop(at(2_000), None); // 55 - 10
        tank.complete_lap_during_stop(at(6_000), None); // the exit went unnoticed
        assert_eq!(tank.level(at(6_000)), 35.0);
        assert!(!tank.gauge(at(9_000)).refuelling);
        assert_eq!(tank.level(at(9_000)), 35.0);
    }

    #[test]
    fn a_lap_during_a_stop_away_from_start_finish_tells_whether_it_had_fuel() {
        let mut tank = tank_at(10, RATE);
        tank.arrive(at(0));
        assert!(!tank.complete_lap_during_stop(at(500), None));
        assert_eq!(tank.level(at(500)), 0.0);
    }

    #[test]
    fn reminders_come_once_per_level_and_again_after_refuelling() {
        let mut tank = Tank::full(FuelRules {
            consumption_per_lap: 5.0,
            reminders: vec![5, 20, 10],
            refuelling: Refuelling::Amount(6.0),
            delay: Duration::ZERO,
            ..FuelRules::default()
        });
        let mut watch = FuelWatch::default();
        let mut lap = |tank: &mut Tank| {
            tank.complete_lap();
            watch.see(&tank.gauge(at(0)))
        };
        // 95 down to 25 %.
        for _ in 0..15 {
            assert_eq!(lap(&mut tank), None);
        }
        assert_eq!(lap(&mut tank), Some(FuelNotice::Reminder(20)));
        assert_eq!(lap(&mut tank), None); // 15 %
        assert_eq!(lap(&mut tank), Some(FuelNotice::Reminder(10)));
        assert_eq!(lap(&mut tank), Some(FuelNotice::Reminder(5)));
        tank.arrive(at(0));
        tank.leave(at(1_000)); // 11 %, above 10 again
        assert_eq!(watch.see(&tank.gauge(at(1_000))), None);
        tank.complete_lap(); // 6 %
        assert_eq!(
            watch.see(&tank.gauge(at(1_000))),
            Some(FuelNotice::Reminder(10))
        );
        tank.complete_lap(); // 1 %
        tank.complete_lap(); // empty
        assert_eq!(
            watch.see(&tank.gauge(at(1_000))),
            Some(FuelNotice::Empty { again: false })
        );
        assert_eq!(watch.see(&tank.gauge(at(1_000))), None);
    }

    #[test]
    fn an_empty_tank_is_told_at_every_lap_until_refuelled() {
        const FIRST: Option<FuelNotice> = Some(FuelNotice::Empty { again: false });
        const AGAIN: Option<FuelNotice> = Some(FuelNotice::Empty { again: true });
        let mut tank = tank_at(9, RATE);
        let mut watch = FuelWatch::default();
        watch.see(&tank.gauge(at(0)));
        tank.complete_lap();
        assert_eq!(watch.see(&tank.gauge(at(0))), FIRST);
        for _ in 0..2 {
            tank.complete_lap();
            assert_eq!(watch.see(&tank.gauge(at(0))), AGAIN);
            assert_eq!(watch.see(&tank.gauge(at(0))), None);
        }
        // Standing at the refuel point says nothing, nor does filling.
        tank.arrive(at(10_000));
        for millis in [10_000, 10_900, 12_000] {
            assert_eq!(watch.see(&tank.gauge(at(millis))), None);
        }
        tank.leave(at(12_000)); // 5 %
        assert_eq!(watch.see(&tank.gauge(at(12_000))), None);
        tank.complete_lap();
        assert_eq!(watch.see(&tank.gauge(at(12_000))), FIRST);
        tank.complete_lap();
        assert_eq!(watch.see(&tank.gauge(at(12_000))), AGAIN);
    }

    #[test]
    fn a_tank_emptied_anew_is_told_as_such_even_if_nobody_saw_it_fill() {
        let mut tank = tank_at(10, RATE);
        let mut watch = FuelWatch::default();
        watch.see(&tank.gauge(at(0)));
        // Filled to 5 % in a refuel zone that spans start/finish.
        tank.arrive(at(10_000));
        assert!(tank.complete_lap_during_stop(at(12_000), None));
        assert_eq!(
            watch.see(&tank.gauge(at(12_000))),
            Some(FuelNotice::Empty { again: false })
        );
    }

    #[test]
    fn several_levels_at_once_make_one_reminder() {
        let mut tank = Tank::full(FuelRules {
            consumption_per_lap: 92.0,
            ..FuelRules::default()
        });
        let mut watch = FuelWatch::default();
        tank.complete_lap();
        assert_eq!(
            watch.see(&tank.gauge(at(0))),
            Some(FuelNotice::Reminder(10))
        );
    }

    #[test]
    fn without_reminder_levels_only_an_empty_tank_is_told() {
        let mut tank = Tank::full(FuelRules {
            consumption_per_lap: 90.0,
            reminders: Vec::new(),
            ..FuelRules::default()
        });
        let mut watch = FuelWatch::default();
        tank.complete_lap();
        assert!(tank.gauge(at(0)).low);
        assert_eq!(watch.see(&tank.gauge(at(0))), None);
        tank.complete_lap();
        assert_eq!(
            watch.see(&tank.gauge(at(0))),
            Some(FuelNotice::Empty { again: false })
        );
    }

    fn judged(factor: f64) -> Pace {
        Pace {
            factor,
            judged: true,
        }
    }

    #[test]
    fn a_lap_by_driving_style_uses_the_normal_amount_times_its_factor() {
        let mut tank = Tank::full(rules(RATE));
        assert!(tank.complete_paced_lap(Some(judged(1.5))));
        assert_eq!(tank.level(at(0)), 85.0);
        assert!(tank.complete_paced_lap(Some(judged(0.5))));
        assert_eq!(tank.level(at(0)), 80.0);
    }

    #[test]
    fn without_driving_style_the_gauge_shows_no_consumption() {
        let mut tank = Tank::full(rules(RATE));
        assert_eq!(tank.gauge(at(0)).consumption, None);
        tank.complete_lap();
        assert_eq!(tank.gauge(at(0)).consumption, None);
        assert_eq!(tank.gauge(at(0)).laps_left, 9);
    }

    #[test]
    fn the_gauge_shows_the_last_lap_and_estimates_the_laps_from_the_judged_ones() {
        let mut tank = Tank::full(rules(RATE));
        tank.complete_paced_lap(Some(judged(1.0)));
        tank.complete_paced_lap(Some(judged(2.0)));
        // A pit stop lap: the normal amount, not part of the estimate.
        tank.complete_paced_lap(Some(Pace::NORMAL));
        let gauge = tank.gauge(at(0));
        assert_eq!(gauge.level, 60.0);
        let consumption = gauge.consumption.unwrap();
        assert_eq!(consumption.last_lap.amount, 10.0);
        assert_eq!(consumption.last_lap.factor, 1.0);
        // 60 % at 15 % a lap.
        assert_eq!(consumption.laps_left, 4);
        assert_eq!(gauge.laps_left, 4);
    }

    #[test]
    fn a_stop_across_start_finish_keeps_the_pace_of_its_lap() {
        let mut tank = tank_at(5, RATE);
        tank.arrive(at(0));
        assert!(tank.complete_lap_during_stop(at(500), Some(judged(0.5))));
        assert_eq!(tank.level(at(500)), 45.0);
        assert_eq!(
            tank.gauge(at(500)).consumption.unwrap().last_lap.amount,
            5.0
        );
    }
}
