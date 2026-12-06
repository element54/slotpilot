//! Fuel: a simulated tank per lane that empties lap by lap and is refilled
//! while the car stands over its sensor.
//!
//! Amounts are percent of a full tank, the same for every car. A car
//! refuels by stopping over the start/finish sensor: the pass that brings
//! it there counts as usual, and once it has stood there for the delay the
//! tank fills by the rules until the car leaves the sensor.

use std::time::Duration;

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

/// The fuel rules of a race, from the race profile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FuelRules {
    /// Percent of a full tank used per lap; above 0.
    pub consumption_per_lap: f64,
    /// At or below this level (percent) the tank counts as low.
    pub low_level: f64,
    pub refuelling: Refuelling,
    /// How long a car must stand over the sensor before refuelling begins.
    pub delay: Duration,
    pub empty_tank: EmptyTank,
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
    /// tank included.
    pub laps_left: u32,
    /// The race profile's low level, in percent, for gauges that mark it.
    pub low_level: f64,
}

/// One lane's tank.
#[derive(Debug, Clone)]
pub struct Tank {
    rules: FuelRules,
    /// The level when no stop is under way, or when the current stop
    /// began (or was last resumed).
    level: f64,
    stop: Option<Stop>,
}

/// A car standing over the sensor.
#[derive(Debug, Clone, Copy)]
struct Stop {
    /// From when the stop is timed; `None` while the race is paused.
    since: Option<Timestamp>,
    /// Whether an amount or a full tank has already been given this stop.
    given: bool,
}

impl Tank {
    /// A full tank.
    pub fn full(rules: FuelRules) -> Self {
        Self {
            rules,
            level: FULL_TANK,
            stop: None,
        }
    }

    /// The level at `now`, including fuel taken in a stop under way.
    pub fn level(&self, now: Timestamp) -> f64 {
        let Some(Stop {
            since: Some(since),
            given,
        }) = self.stop
        else {
            return self.level;
        };
        let Some(flowing) = now.since(since + self.rules.delay) else {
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

    pub fn gauge(&self, now: Timestamp) -> FuelGauge {
        let level = self.level(now);
        let refuelling = match self.stop {
            Some(Stop {
                since: Some(since), ..
            }) => {
                now >= since + self.rules.delay
                    && level < FULL_TANK
                    && matches!(self.rules.refuelling, Refuelling::Rate { .. })
            }
            _ => false,
        };
        FuelGauge {
            level,
            refuelling,
            low: level > 0.0 && level <= self.rules.low_level,
            empty: level <= 0.0,
            // A hair below, so that 30.000000000000004 % at 10 % a lap
            // does not count as a fourth lap.
            laps_left: (level / self.rules.consumption_per_lap - 1e-9)
                .ceil()
                .max(0.0) as u32,
            low_level: self.rules.low_level,
        }
    }

    /// Uses the fuel of a completed lap. Returns whether the lap was
    /// driven with fuel: a lap that empties the tank still was, the laps
    /// after it are not. A stop under way ends without fuel, since the car
    /// must have left the sensor unnoticed to complete a lap.
    pub fn complete_lap(&mut self) -> bool {
        self.stop = None;
        let had_fuel = self.level > 0.0;
        self.level = (self.level - self.rules.consumption_per_lap).max(0.0);
        had_fuel
    }

    /// The car reached the sensor at `at`; a stop begins unless one is
    /// under way (e.g. a bouncing sensor).
    pub fn arrive(&mut self, at: Timestamp) {
        if self.stop.is_none() {
            self.stop = Some(Stop {
                since: Some(at),
                given: false,
            });
        }
    }

    /// The car left the sensor at `at`: it keeps what it has taken.
    pub fn leave(&mut self, at: Timestamp) {
        self.level = self.level(at);
        self.stop = None;
    }

    /// The race is paused at `at`: no fuel flows until [`Tank::resume`].
    pub fn pause(&mut self, at: Timestamp) {
        let level = self.level(at);
        if let Some(stop) = &mut self.stop {
            if let Some(since) = stop.since.take() {
                stop.given |= at >= since + self.rules.delay;
            }
            self.level = level;
        }
    }

    /// The race resumes at `at`; a car still on the sensor waits for the
    /// delay again.
    pub fn resume(&mut self, at: Timestamp) {
        if let Some(stop) = &mut self.stop {
            stop.since = Some(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn rules(refuelling: Refuelling) -> FuelRules {
        FuelRules {
            consumption_per_lap: 10.0,
            low_level: 20.0,
            refuelling,
            delay: Duration::from_secs(1),
            empty_tank: EmptyTank::LapsDoNotCount,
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
}
