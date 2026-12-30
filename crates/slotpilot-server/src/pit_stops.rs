//! Pit stops of the run under way.
//!
//! A pit stop is a stop at the lane's refuel point: over start/finish for
//! lanes that refuel there or nowhere, over the refuel sensor, or from the
//! entry to the exit of a refuel zone. It counts if the car stood there
//! for at least the race profile's minimum, fuel or not, so a served
//! stop-and-go counts too. Its length is how long the car stood.
//!
//! Stops are kept by whoever drove, as sector times are (see
//! [`crate::lap_timing::Driver`]); only stops that begin while the run is
//! under way count, and a pause ends the stand under way without a stop.
//! The session feeds it and a replay of the journal rebuilds it.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use slotpilot_core::Timestamp;

use crate::lap_timing::Driver;

/// A pit stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PitStop {
    /// The laps the driver had completed when it began.
    pub lap: usize,
    /// When the car arrived, and the race clock then.
    pub at: Timestamp,
    pub clock: Duration,
    /// How long it stood.
    pub stood: Duration,
}

/// A car standing at its pit since `at`, for `driver` after `lap` laps.
#[derive(Debug, Clone, Copy)]
struct Stand {
    at: Timestamp,
    clock: Duration,
    driver: Driver,
    lap: usize,
}

#[derive(Debug, Clone, Default)]
pub struct PitStops {
    /// By track lane.
    stands: Vec<Option<Stand>>,
    stops: BTreeMap<Driver, Vec<PitStop>>,
    /// Drivers whose missing mandatory stops have been dealt with.
    settled: BTreeSet<Driver>,
}

impl PitStops {
    /// The car on `lane` arrived at its pit at `at` (`clock` on the race
    /// clock), for `driver`, who has completed `lap` laps. An arrival
    /// while it stands there begins the stand again, as a pass over
    /// start/finish does.
    pub fn arrive(
        &mut self,
        lane: usize,
        at: Timestamp,
        clock: Duration,
        driver: Driver,
        lap: usize,
    ) {
        if self.stands.len() <= lane {
            self.stands.resize(lane + 1, None);
        }
        self.stands[lane] = Some(Stand {
            at,
            clock,
            driver,
            lap,
        });
    }

    /// The car on `lane` left its pit at `at`: a pit stop if it stood at
    /// least `min_stand`, kept and given back with whose it is.
    pub fn leave(
        &mut self,
        lane: usize,
        at: Timestamp,
        min_stand: Duration,
    ) -> Option<(Driver, PitStop)> {
        let stand = self.stands.get_mut(lane)?.take()?;
        let stood = at.since(stand.at)?;
        if stood < min_stand {
            return None;
        }
        let stop = PitStop {
            lap: stand.lap,
            at: stand.at,
            clock: stand.clock,
            stood,
        };
        self.stops.entry(stand.driver).or_default().push(stop);
        Some((stand.driver, stop))
    }

    /// Ends every stand under way without a stop, e.g. at a pause.
    pub fn interrupt(&mut self) {
        self.stands.iter_mut().for_each(|stand| *stand = None);
    }

    /// Ends the stand under way on `lane` without a stop: another drives
    /// there now.
    pub fn interrupt_lane(&mut self, lane: usize) {
        if let Some(stand) = self.stands.get_mut(lane) {
            *stand = None;
        }
    }

    /// Forgets everything of the drivers `gone`, who drive again.
    pub fn drop(&mut self, gone: impl Fn(Driver) -> bool) {
        self.stops.retain(|driver, _| !gone(*driver));
        self.settled.retain(|driver| !gone(*driver));
    }

    /// The pit stops of `driver`, in order.
    pub fn of(&self, driver: Driver) -> &[PitStop] {
        self.stops.get(&driver).map_or(&[], Vec::as_slice)
    }

    /// How many pit stops `driver` made.
    pub fn count(&self, driver: Driver) -> usize {
        self.of(driver).len()
    }

    /// Marks the missing mandatory stops of `driver` as dealt with; true
    /// the first time only.
    pub fn settle(&mut self, driver: Driver) -> bool {
        self.settled.insert(driver)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(ms: u64) -> Timestamp {
        Timestamp::from_millis(ms)
    }

    const SECOND: Duration = Duration::from_secs(1);
    const CLOCK: Duration = Duration::from_secs(4);

    #[test]
    fn a_long_enough_stand_is_a_pit_stop() {
        let mut pits = PitStops::default();
        pits.arrive(1, t(5_000), CLOCK, (None, 1), 3);
        let stop = PitStop {
            lap: 3,
            at: t(5_000),
            clock: CLOCK,
            stood: Duration::from_millis(2_500),
        };
        assert_eq!(pits.leave(1, t(7_500), SECOND), Some(((None, 1), stop)));
        assert_eq!(pits.of((None, 1)), [stop]);
        assert_eq!(pits.count((None, 1)), 1);
        assert_eq!(pits.count((None, 0)), 0);
        // Leaving again is no second stop.
        assert_eq!(pits.leave(1, t(8_000), SECOND), None);
    }

    #[test]
    fn driving_through_is_no_pit_stop() {
        let mut pits = PitStops::default();
        pits.arrive(0, t(5_000), CLOCK, (None, 0), 3);
        assert_eq!(pits.leave(0, t(5_030), SECOND), None);
        assert_eq!(pits.count((None, 0)), 0);
        assert_eq!(pits.leave(0, t(9_000), SECOND), None);
    }

    #[test]
    fn a_pause_ends_the_stand_without_a_stop() {
        let mut pits = PitStops::default();
        pits.arrive(0, t(5_000), CLOCK, (None, 0), 3);
        pits.interrupt();
        assert_eq!(pits.leave(0, t(9_000), SECOND), None);
    }

    #[test]
    fn a_heat_driven_again_forgets_its_stops() {
        let mut pits = PitStops::default();
        pits.arrive(0, t(5_000), CLOCK, (Some(0), 0), 3);
        pits.leave(0, t(7_000), SECOND);
        pits.arrive(0, t(5_000), CLOCK, (Some(1), 0), 3);
        pits.leave(0, t(7_000), SECOND);
        assert!(pits.settle((Some(0), 0)));
        assert!(!pits.settle((Some(0), 0)));
        pits.drop(|(heat, _)| heat == Some(0));
        assert_eq!(pits.count((Some(0), 0)), 0);
        assert_eq!(pits.count((Some(1), 0)), 1);
        assert!(pits.settle((Some(0), 0)));
    }
}
