//! The controller clock, extended past the wraparound of its 32-bit tick
//! counter.

use std::time::Duration;

use slotpilot_core::Timestamp;

/// Turns the controller's 32-bit tick counts into [`Timestamp`]s that keep
/// counting when the counter wraps (after about 49 days at 1 ms, or 25
/// hours at 46,875 ticks a second).
///
/// The latest poll time is the reference. An event time is read as the
/// tick count nearest to it, so events from shortly before the reference
/// and shortly after a wrap both come out right.
#[derive(Debug, Clone)]
pub struct ControllerClock {
    scale: Scale,
    reference: Option<(u32, i64)>,
}

/// How long a tick lasts.
#[derive(Debug, Clone, Copy)]
enum Scale {
    /// A tick of this many nanoseconds.
    Nanos(u64),
    /// This many ticks a second, for ticks that are no whole number of
    /// nanoseconds.
    PerSecond(u32),
}

impl ControllerClock {
    /// A clock whose counter advances once per `tick`.
    pub fn new(tick: Duration) -> ControllerClock {
        let nanos = u64::try_from(tick.as_nanos()).unwrap_or(u64::MAX);
        ControllerClock {
            scale: Scale::Nanos(nanos),
            reference: None,
        }
    }

    /// A clock whose counter advances `rate` times a second.
    pub fn per_second(rate: u32) -> ControllerClock {
        ControllerClock {
            scale: Scale::PerSecond(rate.max(1)),
            reference: None,
        }
    }

    /// Takes `raw`, the controller's current tick count, as the new
    /// reference and returns it as a timestamp.
    pub fn observe(&mut self, raw: u32) -> Timestamp {
        let ticks = self.extend(raw);
        self.reference = Some((raw, ticks));
        self.to_timestamp(ticks)
    }

    /// The timestamp of the tick count `raw` nearest to the reference.
    pub fn timestamp(&self, raw: u32) -> Timestamp {
        self.to_timestamp(self.extend(raw))
    }

    /// The latest observed time, if any.
    pub fn now(&self) -> Option<Timestamp> {
        self.reference.map(|(_, ticks)| self.to_timestamp(ticks))
    }

    fn extend(&self, raw: u32) -> i64 {
        match self.reference {
            None => i64::from(raw),
            Some((reference_raw, reference_ticks)) => {
                // Reinterpreting the wrapped difference as signed picks the
                // nearest tick count within ±2^31 ticks.
                let delta = raw.wrapping_sub(reference_raw) as i32;
                reference_ticks + i64::from(delta)
            }
        }
    }

    fn to_timestamp(&self, ticks: i64) -> Timestamp {
        let ticks = u64::try_from(ticks).unwrap_or(0);
        let nanos = match self.scale {
            Scale::Nanos(nanos) => nanos.saturating_mul(ticks),
            Scale::PerSecond(rate) => {
                let nanos = u128::from(ticks) * 1_000_000_000 / u128::from(rate);
                u64::try_from(nanos).unwrap_or(u64::MAX)
            }
        };
        Timestamp::from_duration(Duration::from_nanos(nanos))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms_clock() -> ControllerClock {
        ControllerClock::new(Duration::from_millis(1))
    }

    #[test]
    fn has_no_time_before_the_first_observation() {
        assert_eq!(ms_clock().now(), None);
    }

    #[test]
    fn observed_ticks_become_milliseconds() {
        let mut clock = ms_clock();
        assert_eq!(clock.observe(1_500), Timestamp::from_millis(1_500));
        assert_eq!(clock.now(), Some(Timestamp::from_millis(1_500)));
    }

    #[test]
    fn event_times_may_lie_before_the_reference() {
        let mut clock = ms_clock();
        clock.observe(10_000);
        assert_eq!(clock.timestamp(9_200), Timestamp::from_millis(9_200));
        assert_eq!(clock.now(), Some(Timestamp::from_millis(10_000)));
    }

    #[test]
    fn keeps_counting_across_the_wraparound() {
        let mut clock = ms_clock();
        clock.observe(u32::MAX - 99);
        assert_eq!(
            clock.observe(400),
            Timestamp::from_millis(u64::from(u32::MAX) + 401)
        );
    }

    #[test]
    fn events_from_before_the_wrap_stay_before_it() {
        let mut clock = ms_clock();
        clock.observe(u32::MAX - 99);
        clock.observe(50);
        assert_eq!(
            clock.timestamp(u32::MAX - 9),
            Timestamp::from_millis(u64::from(u32::MAX) - 9)
        );
        assert_eq!(
            clock.timestamp(20),
            Timestamp::from_millis(u64::from(u32::MAX) + 21)
        );
    }

    #[test]
    fn wraps_more_than_once() {
        let mut clock = ms_clock();
        let mut raw: u32 = 0;
        for _ in 0..8 {
            raw = raw.wrapping_add(1 << 30);
            clock.observe(raw);
        }
        assert_eq!(clock.now(), Some(Timestamp::from_millis(1 << 33)));
    }

    #[test]
    fn scales_by_the_tick_length() {
        let mut clock = ControllerClock::new(Duration::from_micros(500));
        assert_eq!(
            clock.observe(3),
            Timestamp::from_duration(Duration::from_micros(1_500))
        );
    }

    #[test]
    fn counts_ticks_that_are_no_whole_number_of_nanoseconds() {
        let mut clock = ControllerClock::per_second(46_875);
        assert_eq!(clock.observe(46_875), Timestamp::from_millis(1_000));
        assert_eq!(
            clock.timestamp(3),
            Timestamp::from_duration(Duration::from_nanos(64_000))
        );
        // After 24 hours the clock is still exact.
        let day = 46_875 * 86_400;
        clock.observe(day / 2);
        assert_eq!(clock.observe(day), Timestamp::from_millis(86_400_000));
    }

    #[test]
    fn never_goes_below_zero() {
        let mut clock = ms_clock();
        clock.observe(5);
        assert_eq!(clock.timestamp(1), Timestamp::from_millis(1));
        assert_eq!(clock.timestamp(u32::MAX), Timestamp::from_millis(0));
        assert_eq!(clock.timestamp(u32::MAX - 10), Timestamp::from_millis(0));
    }
}
