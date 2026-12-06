//! Circuit Connector that simulates a track without hardware.
//!
//! Passes are triggered by calling [`Simulator::pass`], e.g. from key
//! presses, and stamped with the simulator's own clock. A car stays on the
//! sensor (to refuel) until [`Simulator::leave`].

use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use slotpilot_cc::{Connection, Controller, TrackEvent};
use slotpilot_core::Timestamp;

/// The simulator's clock: time since the simulated controller started.
pub type Clock = Arc<dyn Fn() -> Duration + Send + Sync>;

/// Why a simulated pass was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimError {
    /// The simulated track has no such lane.
    UnknownLane,
    /// Nobody listens to the connection any more.
    Disconnected,
}

/// A simulated track controller. Cheap to clone; clones share the clock
/// and the connection.
#[derive(Clone)]
pub struct Simulator {
    lanes: usize,
    clock: Clock,
    events: Sender<TrackEvent>,
}

struct SimController {
    clock: Clock,
}

impl Controller for SimController {
    fn now(&self) -> Timestamp {
        Timestamp::from_duration((self.clock)())
    }
}

impl Simulator {
    /// A simulator with `lanes` lanes whose clock starts now.
    pub fn new(lanes: usize) -> (Simulator, Connection) {
        let origin = Instant::now();
        Self::with_clock(lanes, Arc::new(move || origin.elapsed()))
    }

    /// A simulator with `lanes` lanes reading time from `clock`.
    pub fn with_clock(lanes: usize, clock: Clock) -> (Simulator, Connection) {
        let (events, receiver) = mpsc::channel();
        let controller = Arc::new(SimController {
            clock: clock.clone(),
        });
        let simulator = Simulator {
            lanes,
            clock,
            events,
        };
        let connection = Connection {
            controller,
            events: receiver,
        };
        (simulator, connection)
    }

    /// Simulates a car passing start/finish on `lane` (counting from 0) now.
    pub fn pass(&self, lane: usize) -> Result<(), SimError> {
        if lane >= self.lanes {
            return Err(SimError::UnknownLane);
        }
        let at = Timestamp::from_duration((self.clock)());
        self.events
            .send(TrackEvent::Pass { lane, at })
            .map_err(|_| SimError::Disconnected)
    }

    /// Simulates the car on `lane` leaving the start/finish sensor now.
    pub fn leave(&self, lane: usize) -> Result<(), SimError> {
        if lane >= self.lanes {
            return Err(SimError::UnknownLane);
        }
        let at = Timestamp::from_duration((self.clock)());
        self.events
            .send(TrackEvent::Leave { lane, at })
            .map_err(|_| SimError::Disconnected)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// A clock the test sets by hand.
    fn manual_clock() -> (Clock, Arc<Mutex<Duration>>) {
        let time = Arc::new(Mutex::new(Duration::ZERO));
        let reader = time.clone();
        (Arc::new(move || *reader.lock().unwrap()), time)
    }

    #[test]
    fn controller_reads_the_simulator_clock() {
        let (clock, time) = manual_clock();
        let (_sim, connection) = Simulator::with_clock(2, clock);
        *time.lock().unwrap() = Duration::from_millis(1_500);
        assert_eq!(connection.controller.now(), Timestamp::from_millis(1_500));
    }

    #[test]
    fn pass_is_reported_with_the_current_time() {
        let (clock, time) = manual_clock();
        let (sim, connection) = Simulator::with_clock(2, clock);
        *time.lock().unwrap() = Duration::from_millis(4_321);
        assert_eq!(sim.pass(1), Ok(()));
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::Pass {
                lane: 1,
                at: Timestamp::from_millis(4_321)
            })
        );
    }

    #[test]
    fn leaving_the_sensor_is_reported_with_the_current_time() {
        let (clock, time) = manual_clock();
        let (sim, connection) = Simulator::with_clock(2, clock);
        *time.lock().unwrap() = Duration::from_millis(5_000);
        assert_eq!(sim.leave(0), Ok(()));
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::Leave {
                lane: 0,
                at: Timestamp::from_millis(5_000)
            })
        );
        assert_eq!(sim.leave(2), Err(SimError::UnknownLane));
    }

    #[test]
    fn pass_on_an_unknown_lane_is_refused() {
        let (sim, connection) = Simulator::new(2);
        assert_eq!(sim.pass(2), Err(SimError::UnknownLane));
        assert!(connection.events.try_recv().is_err());
    }

    #[test]
    fn pass_without_a_listener_reports_disconnected() {
        let (sim, connection) = Simulator::new(2);
        drop(connection);
        assert_eq!(sim.pass(0), Err(SimError::Disconnected));
    }

    #[test]
    fn real_clock_does_not_go_backwards() {
        let (_sim, connection) = Simulator::new(1);
        let first = connection.controller.now();
        let second = connection.controller.now();
        assert!(second >= first);
    }
}
