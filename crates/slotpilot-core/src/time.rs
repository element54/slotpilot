//! Points in time as reported by the track controller.

use std::ops::Add;
use std::time::Duration;

/// A point in time on the track controller's clock, measured from an
/// arbitrary origin (usually when the controller started).
///
/// Lap times are always computed from these controller timestamps, never
/// from the host or browser clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(Duration);

impl Timestamp {
    pub const fn from_millis(millis: u64) -> Self {
        Self(Duration::from_millis(millis))
    }

    /// The point `since_origin` after the controller clock's origin.
    pub const fn from_duration(since_origin: Duration) -> Self {
        Self(since_origin)
    }

    /// The time elapsed from `earlier` to `self`, or `None` if `earlier` is later.
    pub fn since(self, earlier: Timestamp) -> Option<Duration> {
        self.0.checked_sub(earlier.0)
    }

    /// The time since the controller clock's origin.
    pub const fn since_origin(self) -> Duration {
        self.0
    }

    /// Whole milliseconds since the controller clock's origin, `u64::MAX`
    /// at most.
    pub fn as_millis(self) -> u64 {
        saturating_millis(self.0)
    }
}

/// Whole milliseconds of `duration`, `u64::MAX` at most.
pub fn saturating_millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

impl Add<Duration> for Timestamp {
    type Output = Timestamp;

    fn add(self, rhs: Duration) -> Timestamp {
        Timestamp(self.0 + rhs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_duration_matches_from_millis() {
        assert_eq!(
            Timestamp::from_duration(Duration::from_millis(1_234)),
            Timestamp::from_millis(1_234)
        );
    }

    #[test]
    fn since_returns_elapsed_time() {
        let a = Timestamp::from_millis(1_000);
        let b = Timestamp::from_millis(4_250);
        assert_eq!(b.since(a), Some(Duration::from_millis(3_250)));
    }

    #[test]
    fn since_is_zero_for_equal_timestamps() {
        let a = Timestamp::from_millis(500);
        assert_eq!(a.since(a), Some(Duration::ZERO));
    }

    #[test]
    fn adding_a_duration_moves_the_timestamp_forward() {
        let a = Timestamp::from_millis(1_000);
        assert_eq!(a + Duration::from_secs(60), Timestamp::from_millis(61_000));
    }

    #[test]
    fn since_origin_is_the_whole_time_on_the_clock() {
        assert_eq!(
            Timestamp::from_millis(4_250).since_origin(),
            Duration::from_millis(4_250)
        );
    }

    #[test]
    fn as_millis_counts_whole_milliseconds_since_the_origin() {
        assert_eq!(Timestamp::from_millis(0).as_millis(), 0);
        let at = Timestamp::from_duration(Duration::from_micros(1_234_999));
        assert_eq!(at.as_millis(), 1_234);
    }

    #[test]
    fn as_millis_saturates_instead_of_wrapping() {
        let far = Timestamp::from_duration(Duration::MAX);
        assert_eq!(far.as_millis(), u64::MAX);
        assert_eq!(saturating_millis(Duration::MAX), u64::MAX);
        assert_eq!(saturating_millis(Duration::from_millis(7)), 7);
    }

    #[test]
    fn since_is_none_when_earlier_is_later() {
        let a = Timestamp::from_millis(1_000);
        let b = Timestamp::from_millis(999);
        assert_eq!(b.since(a), None);
    }
}
