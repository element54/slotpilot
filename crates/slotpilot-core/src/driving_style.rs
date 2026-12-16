//! Consumption by driving style: fast laps use more fuel and wear the
//! tires more, slow laps less.
//!
//! The pace of a lap is its time against a reference, the best lap of the
//! driver or of everyone in the run so far. At the reference's pace or
//! faster a lap uses [`DrivingStyle::fast_factor`] times the race
//! profile's normal amount, from [`DrivingStyle::slow_percent`] slower on
//! [`DrivingStyle::slow_factor`] times, linear in between. Laps without a
//! reference, with a pit stop or a pause, and laps that do not count use
//! the normal amount.

use std::collections::VecDeque;
use std::time::Duration;

/// What the pace of a lap is measured against.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StyleReference {
    /// The driver's own best lap in the run so far.
    #[default]
    OwnBest,
    /// The fastest lap of all drivers in the run so far.
    FastestOfAll,
}

/// Consumption by driving style, from the race profile.
#[derive(Debug, Clone, PartialEq)]
pub struct DrivingStyle {
    /// Whether the fuel a lap uses depends on the pace.
    pub fuel: bool,
    /// Whether the wear of the tires depends on the pace.
    pub tires: bool,
    pub reference: StyleReference,
    /// The factor on the normal amount at the reference's pace or faster.
    pub fast_factor: f64,
    /// The factor on the normal amount from `slow_percent` slower than the
    /// reference on.
    pub slow_factor: f64,
    /// How much slower than the reference a lap earns `slow_factor`, in
    /// percent of the reference; above 0.
    pub slow_percent: f64,
    /// How long a car must stand at its pit (its refuel point, else
    /// start/finish) for its lap to be one with a pit stop: the race
    /// profile's least stand of a pit stop.
    pub pit_stand: Duration,
}

impl Default for DrivingStyle {
    fn default() -> Self {
        Self {
            fuel: true,
            tires: true,
            reference: StyleReference::OwnBest,
            fast_factor: 1.5,
            slow_factor: 0.7,
            slow_percent: 20.0,
            pit_stand: Duration::from_secs(1),
        }
    }
}

impl DrivingStyle {
    /// The factor on the normal amount for a lap of `lap` against
    /// `reference`.
    pub fn factor(&self, lap: Duration, reference: Duration) -> f64 {
        let reference = reference.as_secs_f64();
        if reference <= 0.0 {
            return self.fast_factor;
        }
        let slower = (lap.as_secs_f64() - reference) / reference * 100.0;
        let share = if self.slow_percent > 0.0 {
            (slower / self.slow_percent).clamp(0.0, 1.0)
        } else if slower > 0.0 {
            1.0
        } else {
            0.0
        };
        self.fast_factor + (self.slow_factor - self.fast_factor) * share
    }
}

/// How a lap is driven, for what it uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    /// The factor on the normal amount.
    pub factor: f64,
    /// Whether the lap counts for the estimate of the laps left: not one
    /// with a pit stop or a pause, nor one that does not count.
    pub judged: bool,
}

impl Pace {
    /// A lap that uses the normal amount and is not judged.
    pub const NORMAL: Pace = Pace {
        factor: 1.0,
        judged: false,
    };
}

/// How thirsty a lap was against the normal amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thirst {
    /// Less than the normal amount.
    Economical,
    Normal,
    /// More than the normal amount.
    Thirsty,
}

/// What the last lap used, in percent of a full tank (new tires).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LapUse {
    pub amount: f64,
    pub factor: f64,
}

impl LapUse {
    pub fn thirst(&self) -> Thirst {
        if self.factor < 1.0 - 1e-9 {
            Thirst::Economical
        } else if self.factor > 1.0 + 1e-9 {
            Thirst::Thirsty
        } else {
            Thirst::Normal
        }
    }
}

/// What a gauge shows of consumption by driving style, once a lap was
/// driven.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Consumption {
    pub last_lap: LapUse,
    /// About how many more laps it lasts at the average of the last judged
    /// laps (the normal amount before the first).
    pub laps_left: u32,
}

/// How many of the last judged laps the estimate of the laps left
/// averages.
pub const ESTIMATED_FROM_LAPS: usize = 3;

/// What the laps used so far, for the gauges: the last lap and the last
/// judged ones.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct UseLog {
    last: Option<LapUse>,
    judged: VecDeque<f64>,
}

impl UseLog {
    /// A lap used `amount` at `pace`.
    pub(crate) fn push(&mut self, amount: f64, pace: Pace) {
        self.last = Some(LapUse {
            amount,
            factor: pace.factor,
        });
        if pace.judged {
            if self.judged.len() == ESTIMATED_FROM_LAPS {
                self.judged.pop_front();
            }
            self.judged.push_back(amount);
        }
    }

    pub(crate) fn last(&self) -> Option<LapUse> {
        self.last
    }

    /// The average amount of the last judged laps; `None` before the
    /// first.
    pub(crate) fn average(&self) -> Option<f64> {
        (!self.judged.is_empty())
            .then(|| self.judged.iter().sum::<f64>() / self.judged.len() as f64)
    }

    /// The amount per lap the laps left are worked out with: the average
    /// of the last judged laps, else `normal`.
    pub(crate) fn per_lap(&self, normal: f64) -> f64 {
        self.average()
            .filter(|amount| *amount > 0.0)
            .unwrap_or(normal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn a_lap_at_the_reference_or_faster_uses_the_fast_factor() {
        let style = DrivingStyle::default();
        assert!(close(style.factor(ms(5_000), ms(5_000)), 1.5));
        assert!(close(style.factor(ms(4_000), ms(5_000)), 1.5));
    }

    #[test]
    fn a_lap_far_slower_uses_the_slow_factor() {
        let style = DrivingStyle::default();
        assert!(close(style.factor(ms(6_000), ms(5_000)), 0.7));
        assert!(close(style.factor(ms(9_000), ms(5_000)), 0.7));
    }

    #[test]
    fn in_between_the_factor_is_linear() {
        let style = DrivingStyle::default();
        // 10 % slower: half way from 1.5 to 0.7.
        assert!(close(style.factor(ms(5_500), ms(5_000)), 1.1));
        // 5 % slower: a quarter of the way.
        assert!(close(style.factor(ms(5_250), ms(5_000)), 1.3));
        let style = DrivingStyle {
            fast_factor: 2.0,
            slow_factor: 0.5,
            slow_percent: 50.0,
            ..DrivingStyle::default()
        };
        assert!(close(style.factor(ms(5_000), ms(4_000)), 2.0 - 1.5 * 0.5));
    }

    #[test]
    fn the_log_keeps_the_last_lap_and_averages_the_last_judged_ones() {
        let mut log = UseLog::default();
        assert_eq!(log.last(), None);
        assert_eq!(log.average(), None);
        let judged = |factor| Pace {
            factor,
            judged: true,
        };
        log.push(3.0, judged(1.5));
        assert_eq!(log.average(), Some(3.0));
        log.push(2.0, Pace::NORMAL);
        assert_eq!(
            log.last(),
            Some(LapUse {
                amount: 2.0,
                factor: 1.0
            })
        );
        assert_eq!(log.average(), Some(3.0));
        log.push(1.0, judged(0.5));
        log.push(2.0, judged(1.0));
        log.push(1.5, judged(0.75));
        // The last three judged laps.
        assert_eq!(log.average(), Some(1.5));
    }

    #[test]
    fn a_lap_tells_whether_it_was_thirsty() {
        let lap = |factor| LapUse {
            amount: 1.0,
            factor,
        };
        assert_eq!(lap(0.7).thirst(), Thirst::Economical);
        assert_eq!(lap(1.0).thirst(), Thirst::Normal);
        assert_eq!(lap(1.2).thirst(), Thirst::Thirsty);
    }
}
