//! The controller clock of a connection.
//!
//! The box stamps what it reports with a clock of its own, but cannot be
//! asked for the time. The clock here begins at
//! 0 with the connection and follows the host's time until the first stamp,
//! which is put at the time it arrived; every later one lies at its distance
//! from it on the box's clock, so lap times are the box's own. In between
//! the clock runs on with the host's time from the latest stamp. It never
//! goes back.
//!
//! A wrap of the box's clock goes on seamlessly. A stamp that cannot be on
//! the clock as it ran so far (it went back, as after a restart of the box,
//! or the stamp was garbled) is put at the time it arrived, and the clock
//! goes on from there.

use std::time::{Duration, Instant};

use slotpilot_cc_wiring::clock::ControllerClock;
use slotpilot_core::Timestamp;

/// One tick of the box's clock.
const TICK: Duration = Duration::from_millis(1);

/// How far a stamp may lie before the latest one and still be taken as it
/// is: two cars passing almost together may be reported either way round.
const OUT_OF_ORDER: Duration = Duration::from_secs(1);

/// How far a stamp may lie ahead of the clock.
const AHEAD: Duration = Duration::from_secs(2);

/// How far a stamp may lie behind the clock: longer than a report can take
/// to arrive before the connection counts as lost.
const BEHIND: Duration = Duration::from_secs(5);

/// The two bounds above grow by this part of the time without a stamp, in
/// which the box's clock and the host's run apart.
const DRIFT: u32 = 100;

/// What the box's clock did with a stamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jump {
    /// It ran on, or wrapped around.
    None,
    /// It is behind where it should be: the box may have restarted.
    Back,
    /// It is ahead of where it should be.
    Ahead,
}

/// The clock of one connection: see the module documentation.
#[derive(Debug)]
pub struct BoxClock {
    /// The box's clock past its wraparound, and its latest stamp; `None`
    /// before the first.
    ticks: Option<(ControllerClock, u32)>,
    /// A time on this clock is that of `ticks` plus this, in ms.
    offset: i64,
    /// The time of the latest stamp and when it arrived.
    anchor: (u64, Instant),
    /// The latest time told, in ms.
    told: u64,
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

impl BoxClock {
    /// A clock at 0 at host time `origin`.
    pub fn new(origin: Instant) -> BoxClock {
        BoxClock {
            ticks: None,
            offset: 0,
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

    /// The time of what the box stamped `raw`, which arrived at host time
    /// `arrived`, and what the box's clock did. [`BoxClock::now`] is never
    /// before it from then on.
    pub fn stamp(&mut self, raw: u32, arrived: Instant) -> (Timestamp, Jump) {
        let now = self.now(arrived).as_millis();
        let Some((ticks, latest)) = &mut self.ticks else {
            return (self.restart(raw, now, arrived), Jump::None);
        };
        let quiet = arrived.saturating_duration_since(self.anchor.1);
        let slack = |bound: Duration| millis(bound + quiet / DRIFT);
        // As signed, the wrapped difference is the nearest one.
        let moved = i64::from(raw.wrapping_sub(*latest) as i32);
        let at = ticks.timestamp(raw).as_millis() as i64 + self.offset;
        let at = u64::try_from(at).unwrap_or(0);
        let ahead = at > now.saturating_add(slack(AHEAD));
        let jump = if moved < -(millis(OUT_OF_ORDER) as i64)
            || at.saturating_add(slack(BEHIND)) < now
            // Far back is as near as far ahead once past half its range.
            || (ahead && raw < *latest)
        {
            Jump::Back
        } else if ahead {
            Jump::Ahead
        } else {
            Jump::None
        };
        if jump != Jump::None {
            return (self.restart(raw, now, arrived), jump);
        }
        if moved > 0 {
            ticks.observe(raw);
            *latest = raw;
        }
        if at >= self.anchor.0 {
            self.anchor = (at, arrived);
            self.told = self.told.max(at);
        }
        (Timestamp::from_millis(at), Jump::None)
    }

    /// Puts the stamp `raw` at `now`, the time it arrived.
    fn restart(&mut self, raw: u32, now: u64, arrived: Instant) -> Timestamp {
        let mut ticks = ControllerClock::new(TICK);
        ticks.observe(raw);
        self.ticks = Some((ticks, raw));
        self.offset = now as i64 - i64::from(raw);
        self.anchor = (now, arrived);
        Timestamp::from_millis(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// The clock of a connection made at the time returned.
    fn clock() -> (BoxClock, Instant) {
        let origin = Instant::now();
        (BoxClock::new(origin), origin)
    }

    #[test]
    fn before_any_stamp_it_is_the_hosts_time() {
        let (mut clock, origin) = clock();
        assert_eq!(clock.now(origin).as_millis(), 0);
        assert_eq!(clock.now(origin + ms(1_500)).as_millis(), 1_500);
        assert_eq!(clock.now(origin + ms(1_000)).as_millis(), 1_500);
    }

    #[test]
    fn stamps_keep_the_boxs_distances() {
        let (mut clock, origin) = clock();
        let (first, jump) = clock.stamp(900_000, origin + ms(2_000));
        assert_eq!((first.as_millis(), jump), (2_000, Jump::None));
        // Arriving late does not change the lap time.
        let (second, jump) = clock.stamp(905_321, origin + ms(7_400));
        assert_eq!((second.as_millis(), jump), (7_321, Jump::None));
        // Between stamps it runs on from the latest.
        assert_eq!(clock.now(origin + ms(7_500)).as_millis(), 7_421);
    }

    #[test]
    fn it_never_goes_back_and_is_never_behind_a_stamp() {
        let (mut clock, origin) = clock();
        clock.stamp(1_000, origin + ms(1_000));
        assert_eq!(clock.now(origin + ms(2_050)).as_millis(), 2_050);
        // This one took 50 ms longer than the first.
        clock.stamp(2_000, origin + ms(2_050));
        assert_eq!(clock.now(origin + ms(2_060)).as_millis(), 2_050);
        assert_eq!(clock.now(origin + ms(2_200)).as_millis(), 2_150);
        // This one was quicker than the first.
        clock.stamp(3_000, origin + ms(2_980));
        assert_eq!(clock.now(origin + ms(2_980)).as_millis(), 3_000);
    }

    #[test]
    fn a_stamp_slightly_before_the_latest_is_taken_as_it_is() {
        let (mut clock, origin) = clock();
        clock.stamp(50_000, origin + ms(1_000));
        let (earlier, jump) = clock.stamp(49_990, origin + ms(1_020));
        assert_eq!((earlier.as_millis(), jump), (990, Jump::None));
        let (later, _) = clock.stamp(51_000, origin + ms(2_000));
        assert_eq!(later.as_millis(), 2_000);
    }

    #[test]
    fn a_wrap_goes_on_seamlessly() {
        let (mut clock, origin) = clock();
        clock.stamp(u32::MAX - 999, origin + ms(1_000));
        let (after, jump) = clock.stamp(2_000, origin + ms(4_000));
        assert_eq!((after.as_millis(), jump), (4_000, Jump::None));
        // One from before the wrap that comes after it.
        let (before, jump) = clock.stamp(1_500, origin + ms(4_010));
        assert_eq!((before.as_millis(), jump), (3_500, Jump::None));
        let (next, jump) = clock.stamp(3_000, origin + ms(5_000));
        assert_eq!((next.as_millis(), jump), (5_000, Jump::None));
    }

    #[test]
    fn a_clock_gone_back_goes_on_from_its_arrival() {
        for latest in [600_000, 3_000_000_000] {
            let (mut clock, origin) = clock();
            clock.stamp(latest, origin + ms(1_000));
            let (restarted, jump) = clock.stamp(300, origin + ms(2_000));
            assert_eq!((restarted.as_millis(), jump), (2_000, Jump::Back));
            let (next, jump) = clock.stamp(5_300, origin + ms(7_100));
            assert_eq!((next.as_millis(), jump), (7_000, Jump::None));
        }
    }

    #[test]
    fn a_restart_shows_also_once_the_clock_is_past_the_latest_stamp() {
        let (mut clock, origin) = clock();
        clock.stamp(10_000, origin + ms(1_000));
        // A minute without a stamp, but only 5 s on the box's clock.
        let (pass, jump) = clock.stamp(15_000, origin + ms(61_000));
        assert_eq!((pass.as_millis(), jump), (61_000, Jump::Back));
    }

    #[test]
    fn a_garbled_stamp_is_put_at_its_arrival() {
        let (mut clock, origin) = clock();
        clock.stamp(10_000, origin + ms(1_000));
        let (garbled, jump) = clock.stamp(0x8000_2EE0, origin + ms(3_000));
        assert_eq!(garbled.as_millis(), 3_000);
        assert_ne!(jump, Jump::None);
        let (garbled, jump) = clock.stamp(0x8001_2EE0, origin + ms(4_000));
        assert_eq!((garbled.as_millis(), jump), (4_000, Jump::Ahead));
        let (next, _) = clock.stamp(14_000, origin + ms(5_000));
        assert_eq!(next.as_millis(), 5_000);
        let (next, jump) = clock.stamp(16_000, origin + ms(7_010));
        assert_eq!((next.as_millis(), jump), (7_000, Jump::None));
    }

    #[test]
    fn a_long_quiet_spell_lets_the_clocks_run_apart() {
        let (mut clock, origin) = clock();
        clock.stamp(0, origin);
        // Ten minutes, the box's clock 5 s fast.
        let (pass, jump) = clock.stamp(605_000, origin + ms(600_000));
        assert_eq!((pass.as_millis(), jump), (605_000, Jump::None));
    }
}
