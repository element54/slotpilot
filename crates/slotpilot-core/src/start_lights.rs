//! Start lights as in Formula 1: five red lights come on one per second,
//! stay on for a random hold, and the start is when they all go out. A
//! green light then shows for a few seconds.

use std::time::Duration;

use crate::Timestamp;

/// How many red lights there are.
pub const RED_LIGHTS: u8 = 5;
/// How far apart the red lights come on.
pub const LIGHT_INTERVAL: Duration = Duration::from_secs(1);
/// The shortest and longest wait between the last red light and the start.
pub const HOLD_MIN: Duration = Duration::from_millis(200);
pub const HOLD_MAX: Duration = Duration::from_millis(3_000);
/// How long the green light shows after the start.
pub const GREEN_FOR: Duration = Duration::from_secs(3);

/// Which lights are on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lights {
    /// Red lights on, from 0 to [`RED_LIGHTS`].
    pub red: u8,
    pub green: bool,
}

/// One countdown of the start lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartLights {
    begun: Timestamp,
    hold: Duration,
}

impl StartLights {
    /// A countdown that begins at `begun`, the first red light coming on
    /// at once. `hold` is the wait after the last red light, kept between
    /// [`HOLD_MIN`] and [`HOLD_MAX`].
    pub fn new(begun: Timestamp, hold: Duration) -> Self {
        Self {
            begun,
            hold: hold.clamp(HOLD_MIN, HOLD_MAX),
        }
    }

    /// A countdown whose hold lies `fraction` (0 to 1) of the way from
    /// [`HOLD_MIN`] to [`HOLD_MAX`], e.g. from a random number.
    pub fn with_hold_fraction(begun: Timestamp, fraction: f64) -> Self {
        let fraction = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self::new(begun, HOLD_MIN + (HOLD_MAX - HOLD_MIN).mul_f64(fraction))
    }

    /// When the lights go out: the start.
    pub fn go_at(&self) -> Timestamp {
        self.begun + LIGHT_INTERVAL * u32::from(RED_LIGHTS - 1) + self.hold
    }

    /// Whether the start has come at `now`.
    pub fn is_go(&self, now: Timestamp) -> bool {
        now >= self.go_at()
    }

    /// The lights at `now`: none before the countdown, the red ones that
    /// are on during it, green for [`GREEN_FOR`] after the start.
    pub fn lights(&self, now: Timestamp) -> Lights {
        let Some(elapsed) = now.since(self.begun) else {
            return Lights::default();
        };
        if self.is_go(now) {
            let green = now
                .since(self.go_at())
                .is_some_and(|since| since < GREEN_FOR);
            return Lights { red: 0, green };
        }
        let on = elapsed.as_millis() / LIGHT_INTERVAL.as_millis() + 1;
        Lights {
            red: on.min(u128::from(RED_LIGHTS)) as u8,
            green: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn red(lights: &StartLights, millis: u64) -> u8 {
        lights.lights(at(millis)).red
    }

    #[test]
    fn the_red_lights_come_on_one_per_second() {
        let lights = StartLights::new(at(10_000), Duration::from_secs(1));
        assert_eq!(red(&lights, 9_999), 0);
        assert_eq!(red(&lights, 10_000), 1);
        assert_eq!(red(&lights, 10_999), 1);
        assert_eq!(red(&lights, 11_000), 2);
        assert_eq!(red(&lights, 12_000), 3);
        assert_eq!(red(&lights, 13_000), 4);
        assert_eq!(red(&lights, 14_000), 5);
    }

    #[test]
    fn all_five_stay_on_for_the_hold_then_go_out() {
        let lights = StartLights::new(at(0), Duration::from_millis(1_500));
        assert_eq!(lights.go_at(), at(5_500));
        assert_eq!(red(&lights, 5_499), 5);
        assert!(!lights.is_go(at(5_499)));
        assert!(lights.is_go(at(5_500)));
        assert_eq!(
            lights.lights(at(5_500)),
            Lights {
                red: 0,
                green: true
            }
        );
    }

    #[test]
    fn green_shows_for_a_few_seconds_after_the_start() {
        let lights = StartLights::new(at(0), Duration::from_secs(1));
        assert!(lights.lights(at(5_000 + 2_999)).green);
        assert_eq!(lights.lights(at(8_000)), Lights::default());
    }

    #[test]
    fn the_hold_stays_within_its_bounds() {
        let short = StartLights::new(at(0), Duration::ZERO);
        assert_eq!(short.go_at(), at(4_000) + HOLD_MIN);
        let long = StartLights::new(at(0), Duration::from_secs(60));
        assert_eq!(long.go_at(), at(4_000) + HOLD_MAX);
    }

    #[test]
    fn a_fraction_picks_the_hold_between_its_bounds() {
        let go = |fraction| StartLights::with_hold_fraction(at(0), fraction).go_at();
        assert_eq!(go(0.0), at(4_200));
        assert_eq!(go(1.0), at(7_000));
        assert_eq!(go(0.5), at(5_600));
        assert_eq!(go(-1.0), at(4_200));
        assert_eq!(go(f64::NAN), at(4_200));
    }
}
