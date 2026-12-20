//! The controller clock of a Control Unit connection.
//!
//! The Control Unit stamps every pass with its timer, 32 bits of
//! milliseconds, but cannot be asked for the time: its status carries none.
//! So the clock here follows the passes. Until the first one it is the
//! host's time since the connection began; the first pass is put at the
//! time it arrived, and every later one at its distance from it on the
//! Control Unit's timer, so lap times are the Control Unit's own. Between
//! passes the clock runs on with the host's time from the last one, and
//! never goes back.
//!
//! The timer goes back to 0 when the host resets it (`=`), wraps after
//! about 49.7 days and starts again when the Control Unit restarts. A
//! reset the host sent puts 0 at the time it was sent; a wrap goes on
//! seamlessly; any other jump back starts again from the time the pass
//! arrived. A pass more than [`AHEAD`] ahead of the clock (e.g. one from
//! before a reset that came late) is put at the time it arrived.

use std::time::{Duration, Instant};

use slotpilot_core::Timestamp;

/// How far a pass may lie before the latest one on the timer and still be
/// taken as it is (two cars passing almost together) rather than as the
/// timer starting again.
pub const OUT_OF_ORDER_MS: u32 = 1_000;

/// How far a pass may lie ahead of the clock.
pub const AHEAD: Duration = Duration::from_secs(2);

/// What happened to the Control Unit's timer with a pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jump {
    /// It ran on.
    None,
    /// It wrapped around past 2³².
    Wrap,
    /// It started again from 0: a reset, the host's or another's, or a
    /// restart of the Control Unit.
    Reset,
}

/// The clock of one connection: see the module documentation.
#[derive(Debug)]
pub struct CuClock {
    origin: Instant,
    /// A pass's time on the clock is its timer value plus this, in ms.
    offset: Option<i64>,
    /// The latest timer value of a pass.
    last_raw: Option<u32>,
    /// When the host reset the timer, on the clock, until a pass shows it
    /// took effect.
    reset_at: Option<u64>,
    /// The time of the latest pass on the clock and when it arrived.
    anchor: (u64, Instant),
    /// The latest time the clock told.
    told: u64,
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

impl CuClock {
    /// A clock starting at 0 at `origin`.
    pub fn new(origin: Instant) -> CuClock {
        CuClock {
            origin,
            offset: None,
            last_raw: None,
            reset_at: None,
            anchor: (0, origin),
            told: 0,
        }
    }

    /// The time at host time `at`, never before one told earlier.
    pub fn now(&mut self, at: Instant) -> Timestamp {
        let (anchor, since) = self.anchor;
        let now = anchor.saturating_add(millis(at.saturating_duration_since(since)));
        self.told = self.told.max(now);
        Timestamp::from_millis(self.told)
    }

    /// The host sent a reset of the timer at host time `at`: the timer is
    /// 0 then.
    pub fn reset_sent(&mut self, at: Instant) {
        self.reset_at = Some(self.now(at).as_millis());
    }

    /// The time on the clock of a pass the Control Unit stamped `raw`,
    /// which arrived at host time `arrived`, and what its timer did.
    pub fn pass(&mut self, raw: u32, arrived: Instant) -> (Timestamp, Jump) {
        let now = self.now(arrived).as_millis();
        let ahead = millis(AHEAD);
        let mut jump = Jump::None;
        if let Some(reset) = self.reset_at
            && u64::from(raw) <= now.saturating_sub(reset) + ahead
        {
            // The first pass since the host's reset.
            self.reset_at = None;
            self.offset = Some(reset as i64);
            self.last_raw = None;
            jump = Jump::Reset;
        }
        let offset = match (self.offset, self.last_raw) {
            (None, _) => now as i64 - i64::from(raw),
            (Some(offset), Some(last)) if raw < last && last - raw > u32::MAX / 2 => {
                jump = Jump::Wrap;
                offset + (1i64 << 32)
            }
            (Some(_), Some(last))
                if raw < last && last - raw > OUT_OF_ORDER_MS && self.reset_at.is_none() =>
            {
                jump = Jump::Reset;
                now as i64 - i64::from(raw)
            }
            // Running on, a pass slightly before the latest, or one from
            // before the host's reset: on the timer as it was.
            (Some(offset), _) => offset,
        };
        let at = (i64::from(raw) + offset).max(0) as u64;
        if at > now + ahead {
            tracing::debug!("Control Unit: a pass at {raw} ms lies ahead of the clock");
            return (Timestamp::from_millis(now), Jump::None);
        }
        self.offset = Some(offset);
        self.last_raw = Some(match self.last_raw {
            Some(last) if jump == Jump::None => last.max(raw),
            _ => raw,
        });
        if at >= self.anchor.0 {
            self.anchor = (at, arrived);
            self.told = self.told.max(at);
        }
        (Timestamp::from_millis(at), jump)
    }

    /// When the clock began, on the host.
    pub fn origin(&self) -> Instant {
        self.origin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn before_any_pass_it_is_the_hosts_time() {
        let origin = Instant::now();
        let mut clock = CuClock::new(origin);
        assert_eq!(clock.now(origin + ms(1_500)).as_millis(), 1_500);
        // Never back.
        assert_eq!(clock.now(origin + ms(1_000)).as_millis(), 1_500);
    }

    #[test]
    fn passes_keep_the_control_units_distances() {
        let origin = Instant::now();
        let mut clock = CuClock::new(origin);
        let (first, jump) = clock.pass(100_000, origin + ms(2_000));
        assert_eq!((first.as_millis(), jump), (2_000, Jump::None));
        // Arriving late does not change the lap time.
        let (second, _) = clock.pass(105_321, origin + ms(7_400));
        assert_eq!(second.as_millis(), 7_321);
        // The clock runs on from the latest pass.
        assert_eq!(clock.now(origin + ms(7_500)).as_millis(), 7_421);
    }

    #[test]
    fn a_pass_slightly_before_the_latest_is_taken_as_it_is() {
        let origin = Instant::now();
        let mut clock = CuClock::new(origin);
        clock.pass(50_000, origin + ms(1_000));
        let (earlier, jump) = clock.pass(49_990, origin + ms(1_020));
        assert_eq!((earlier.as_millis(), jump), (990, Jump::None));
        let (later, _) = clock.pass(51_000, origin + ms(2_000));
        assert_eq!(later.as_millis(), 2_000);
    }

    #[test]
    fn a_reset_sent_puts_zero_at_the_time_it_was_sent() {
        let origin = Instant::now();
        let mut clock = CuClock::new(origin);
        clock.pass(500_000, origin + ms(1_000));
        clock.reset_sent(origin + ms(3_000));
        // One stamped before the reset, arriving after it.
        let (stale, jump) = clock.pass(501_500, origin + ms(3_010));
        assert_eq!((stale.as_millis(), jump), (2_500, Jump::None));
        let (fresh, jump) = clock.pass(4_000, origin + ms(7_050));
        assert_eq!((fresh.as_millis(), jump), (7_000, Jump::Reset));
        let (next, jump) = clock.pass(9_000, origin + ms(12_010));
        assert_eq!((next.as_millis(), jump), (12_000, Jump::None));
    }

    #[test]
    fn a_reset_before_any_pass_counts_from_when_it_was_sent() {
        let origin = Instant::now();
        let mut clock = CuClock::new(origin);
        clock.reset_sent(origin + ms(500));
        let (first, _) = clock.pass(1_000, origin + ms(1_600));
        assert_eq!(first.as_millis(), 1_500);
    }

    #[test]
    fn a_wrap_goes_on_seamlessly() {
        let origin = Instant::now();
        let mut clock = CuClock::new(origin);
        clock.pass(u32::MAX - 999, origin + ms(1_000));
        let (after, jump) = clock.pass(2_000, origin + ms(4_000));
        assert_eq!((after.as_millis(), jump), (4_000, Jump::Wrap));
    }

    #[test]
    fn a_jump_back_nobody_asked_for_starts_again_from_its_arrival() {
        let origin = Instant::now();
        let mut clock = CuClock::new(origin);
        clock.pass(600_000, origin + ms(1_000));
        let (restarted, jump) = clock.pass(300, origin + ms(9_000));
        assert_eq!((restarted.as_millis(), jump), (9_000, Jump::Reset));
        let (next, _) = clock.pass(5_300, origin + ms(14_100));
        assert_eq!(next.as_millis(), 14_000);
    }

    #[test]
    fn a_pass_far_ahead_is_put_at_its_arrival() {
        let origin = Instant::now();
        let mut clock = CuClock::new(origin);
        clock.pass(10_000, origin + ms(1_000));
        let (ahead, jump) = clock.pass(60_000, origin + ms(2_000));
        assert_eq!((ahead.as_millis(), jump), (2_000, Jump::None));
        // The timer is still taken as it was.
        let (next, jump) = clock.pass(12_500, origin + ms(3_600));
        assert_eq!((next.as_millis(), jump), (3_500, Jump::None));
    }
}
