//! Circuit Connector that simulates a track without hardware.
//!
//! Passes are triggered by calling [`Simulator::pass`], e.g. from key
//! presses, and stamped with the simulator's own clock. A car stays on the
//! sensor (to refuel) until [`Simulator::leave`]; a refuel point of its
//! own is reached and left with [`Simulator::refuel_enter`] and
//! [`Simulator::refuel_exit`]; timing points between start/finish and
//! start/finish are passed with [`Simulator::sector`]. Chaos buttons are pressed with
//! [`Simulator::chaos`]; the track power that the race logic switches is
//! kept for [`Simulator::power`].

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slotpilot_cc::{Connection, Controller, ControllerInfo, Drive, Features, Lights, TrackEvent};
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

/// What kind of controller the simulator plays. `Default` is an analog
/// track with a relay per lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SimOptions {
    /// It stops and releases all cars at once, as a digital system does,
    /// instead of switching a relay per lane.
    pub halts: bool,
}

/// A simulated track controller. Cheap to clone; clones share the clock
/// and the connection.
#[derive(Clone)]
pub struct Simulator {
    lanes: usize,
    clock: Clock,
    events: Sender<TrackEvent>,
    state: Arc<Mutex<SimState>>,
}

/// What the service switched, and what the simulator plays.
#[derive(Default)]
struct SimState {
    options: SimOptions,
    power: Vec<bool>,
    drive: Option<Drive>,
    lights: Lights,
}

struct SimController {
    clock: Clock,
    state: Arc<Mutex<SimState>>,
}

fn lock(state: &Mutex<SimState>) -> std::sync::MutexGuard<'_, SimState> {
    state.lock().unwrap_or_else(|p| p.into_inner())
}

impl Controller for SimController {
    fn now(&self) -> Timestamp {
        Timestamp::from_duration((self.clock)())
    }

    fn set_power(&self, power: &[bool]) {
        lock(&self.state).power = power.to_vec();
    }

    fn set_drive(&self, drive: Drive) {
        lock(&self.state).drive = Some(drive);
    }

    fn set_lights(&self, lights: Lights) {
        lock(&self.state).lights = lights;
    }

    /// The simulator can do everything a track may have, so that all of
    /// it can be tried without hardware; it stops the cars by lane or all
    /// at once, as its options say.
    fn info(&self) -> ControllerInfo {
        let halts = lock(&self.state).options.halts;
        ControllerInfo {
            features: Features {
                lane_power: !halts,
                halts,
                start_lights: true,
                sectors: true,
                refuel_points: true,
                chaos: true,
            },
            ..ControllerInfo::default()
        }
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
        let state = Arc::new(Mutex::new(SimState::default()));
        let controller = Arc::new(SimController {
            clock: clock.clone(),
            state: state.clone(),
        });
        let simulator = Simulator {
            lanes,
            clock,
            events,
            state,
        };
        let connection = Connection {
            controller,
            events: receiver,
        };
        (simulator, connection)
    }

    /// Simulates a car passing start/finish on `lane` (counting from 0) now.
    pub fn pass(&self, lane: usize) -> Result<(), SimError> {
        self.send(lane, |lane, at| TrackEvent::Pass { lane, at })
    }

    /// Simulates a car passing timing point `sector` (counting from 1,
    /// start/finish not among them) on `lane` now.
    pub fn sector(&self, lane: usize, sector: usize) -> Result<(), SimError> {
        self.send(lane, |lane, at| TrackEvent::Sector { lane, sector, at })
    }

    /// Simulates the car on `lane` leaving the start/finish sensor now.
    pub fn leave(&self, lane: usize) -> Result<(), SimError> {
        self.send(lane, |lane, at| TrackEvent::Leave { lane, at })
    }

    /// Simulates the car on `lane` reaching its refuel point apart from
    /// start/finish now: it stands over its refuel sensor, or passed the
    /// entry of its refuel zone.
    pub fn refuel_enter(&self, lane: usize) -> Result<(), SimError> {
        self.send(lane, |lane, at| TrackEvent::RefuelEnter { lane, at })
    }

    /// Simulates the car on `lane` leaving its refuel point now.
    pub fn refuel_exit(&self, lane: usize) -> Result<(), SimError> {
        self.send(lane, |lane, at| TrackEvent::RefuelExit { lane, at })
    }

    /// Simulates a chaos button pressed now: the one of `lane`, or one
    /// without a lane (`None`).
    pub fn chaos(&self, lane: Option<usize>) -> Result<(), SimError> {
        match lane {
            Some(lane) => self.send(lane, |lane, at| TrackEvent::Chaos {
                lane: Some(lane),
                at,
            }),
            None => {
                let at = Timestamp::from_duration((self.clock)());
                self.events
                    .send(TrackEvent::Chaos { lane: None, at })
                    .map_err(|_| SimError::Disconnected)
            }
        }
    }

    /// Simulates a chaos switch switched on (`on`) or off now: the one of
    /// `lane`, or one without a lane (`None`).
    pub fn chaos_switch(&self, lane: Option<usize>, on: bool) -> Result<(), SimError> {
        match lane {
            Some(lane) => self.send(lane, |lane, at| TrackEvent::ChaosSwitch {
                lane: Some(lane),
                on,
                at,
            }),
            None => {
                let at = Timestamp::from_duration((self.clock)());
                self.events
                    .send(TrackEvent::ChaosSwitch { lane: None, on, at })
                    .map_err(|_| SimError::Disconnected)
            }
        }
    }

    /// The track power as last switched, by lane; empty before the first
    /// switch.
    pub fn power(&self) -> Vec<bool> {
        lock(&self.state).power.clone()
    }

    /// What the service last wanted of the cars; `None` until it says.
    pub fn drive(&self) -> Option<Drive> {
        lock(&self.state).drive
    }

    /// The start lights last shown; all off until the service shows any.
    pub fn lights(&self) -> Lights {
        lock(&self.state).lights
    }

    /// Plays another kind of controller from now on, e.g. as a track
    /// profile asks.
    pub fn configure(&self, options: SimOptions) {
        lock(&self.state).options = options;
    }

    fn send(
        &self,
        lane: usize,
        event: impl FnOnce(usize, Timestamp) -> TrackEvent,
    ) -> Result<(), SimError> {
        if lane >= self.lanes {
            return Err(SimError::UnknownLane);
        }
        let at = Timestamp::from_duration((self.clock)());
        self.events
            .send(event(lane, at))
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
    fn the_simulator_has_every_feature() {
        let (sim, connection) = Simulator::new(2);
        let features = connection.controller.info().features;
        assert!(features.lane_power && features.start_lights && features.sectors);
        assert!(features.refuel_points && features.chaos && !features.halts);
        sim.configure(SimOptions { halts: true });
        let features = connection.controller.info().features;
        assert!(features.halts && !features.lane_power);
    }

    #[test]
    fn the_simulator_keeps_what_the_cars_should_do() {
        let (sim, connection) = Simulator::new(2);
        assert_eq!(sim.drive(), None);
        connection.controller.set_drive(Drive::Halted);
        assert_eq!(sim.drive(), Some(Drive::Halted));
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
    fn sectors_are_reported_with_the_current_time() {
        let (clock, time) = manual_clock();
        let (sim, connection) = Simulator::with_clock(2, clock);
        *time.lock().unwrap() = Duration::from_millis(2_500);
        assert_eq!(sim.sector(1, 2), Ok(()));
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::Sector {
                lane: 1,
                sector: 2,
                at: Timestamp::from_millis(2_500)
            })
        );
        assert_eq!(sim.sector(2, 1), Err(SimError::UnknownLane));
    }

    #[test]
    fn chaos_buttons_are_reported_with_the_current_time() {
        let (clock, time) = manual_clock();
        let (sim, connection) = Simulator::with_clock(2, clock);
        *time.lock().unwrap() = Duration::from_millis(7_000);
        assert_eq!(sim.chaos(Some(1)), Ok(()));
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::Chaos {
                lane: Some(1),
                at: Timestamp::from_millis(7_000)
            })
        );
        assert_eq!(sim.chaos(None), Ok(()));
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::Chaos {
                lane: None,
                at: Timestamp::from_millis(7_000)
            })
        );
        assert_eq!(sim.chaos(Some(2)), Err(SimError::UnknownLane));
    }

    #[test]
    fn chaos_switches_are_reported_on_and_off() {
        let (clock, time) = manual_clock();
        let (sim, connection) = Simulator::with_clock(2, clock);
        *time.lock().unwrap() = Duration::from_millis(3_000);
        assert_eq!(sim.chaos_switch(Some(0), true), Ok(()));
        assert_eq!(sim.chaos_switch(None, false), Ok(()));
        let at = Timestamp::from_millis(3_000);
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::ChaosSwitch {
                lane: Some(0),
                on: true,
                at
            })
        );
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::ChaosSwitch {
                lane: None,
                on: false,
                at
            })
        );
        assert_eq!(sim.chaos_switch(Some(2), true), Err(SimError::UnknownLane));
    }

    #[test]
    fn the_switched_track_power_is_kept() {
        let (sim, connection) = Simulator::new(2);
        assert!(sim.power().is_empty());
        connection.controller.set_power(&[true, false]);
        assert_eq!(sim.power(), [true, false]);
    }

    #[test]
    fn the_shown_start_lights_are_kept() {
        let (sim, connection) = Simulator::new(2);
        assert_eq!(sim.lights(), Lights::default());
        let lights = Lights {
            red: 3,
            green: false,
            yellow: false,
        };
        connection.controller.set_lights(lights);
        assert_eq!(sim.lights(), lights);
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

    #[test]
    fn refuel_points_are_reached_and_left_with_the_current_time() {
        let (clock, time) = manual_clock();
        let (sim, connection) = Simulator::with_clock(2, clock);
        *time.lock().unwrap() = Duration::from_millis(3_000);
        assert_eq!(sim.refuel_enter(1), Ok(()));
        *time.lock().unwrap() = Duration::from_millis(6_500);
        assert_eq!(sim.refuel_exit(1), Ok(()));
        let events: Vec<TrackEvent> = connection.events.try_iter().collect();
        assert_eq!(
            events,
            [
                TrackEvent::RefuelEnter {
                    lane: 1,
                    at: Timestamp::from_millis(3_000)
                },
                TrackEvent::RefuelExit {
                    lane: 1,
                    at: Timestamp::from_millis(6_500)
                },
            ]
        );
        assert_eq!(sim.refuel_enter(2), Err(SimError::UnknownLane));
    }
}
