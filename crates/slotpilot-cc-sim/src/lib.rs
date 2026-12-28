//! Circuit Connector that simulates a track without hardware.
//!
//! Passes are triggered by calling [`Simulator::pass`], e.g. from key
//! presses, and stamped with the simulator's own clock. A car stays on the
//! sensor (to refuel) until [`Simulator::leave`]; a refuel point of its
//! own is reached and left with [`Simulator::refuel_enter`] and
//! [`Simulator::refuel_exit`]; timing points between start/finish and
//! start/finish are passed with [`Simulator::sector`] and speed traps
//! with [`Simulator::speed_trap`]. Chaos buttons are pressed with
//! [`Simulator::chaos`]; the track power that the race logic switches is
//! kept for [`Simulator::power`]. As its [`SimOptions`] say, it may play a
//! controller that halts every car at once or runs start lights of its
//! own, timed on its clock on a thread of its own.

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_cc::{
    ClockSample, Connection, Controller, ControllerInfo, Describe, Drive, Features, Lanes, Lights,
    TrackEvent,
};
use slotpilot_core::{LockExt, Timestamp};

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
    /// It runs start lights of its own: five reds one per second, a hold
    /// of 0.2 to 3 s, then out; a pass meanwhile is a false start.
    pub own_start_lights: bool,
}

/// How many lanes the service's simulator offers; fewer than a track may
/// have, which is enough to try things out and to test.
pub const SIMULATOR_LANES: usize = 8;
const _: () = assert!(SIMULATOR_LANES <= slotpilot_core::MAX_LANES);

/// The simulator before a track uses it. It has no pins, so there is
/// nothing to describe.
pub struct Unconnected;

impl Describe for Unconnected {}

/// How far apart the simulator's own red lights come on.
const LIGHT_INTERVAL: Duration = Duration::from_secs(1);
/// How often the thread of the simulator's own start lights looks at the
/// clock.
const LIGHTS_POLL: Duration = Duration::from_millis(2);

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
    /// Counts the countdowns of its own start lights begun or called
    /// off, so a thread notices it is no longer wanted.
    countdown: u64,
    /// Whether its own start lights count down right now.
    counting: bool,
}

struct SimController {
    clock: Clock,
    events: Sender<TrackEvent>,
    state: Arc<Mutex<SimState>>,
}

impl SimController {
    /// Runs a countdown of its own start lights on a thread, until the
    /// lights go out or countdown `generation` is called off.
    fn count_down(&self, generation: u64) {
        let clock = self.clock.clone();
        let events = self.events.clone();
        let state = self.state.clone();
        let begun = clock();
        // A hold between 0.2 and 3 s, from the clock as random enough.
        let hold = Duration::from_millis(200 + u64::from(begun.subsec_micros()) % 2_801);
        let go = begun + LIGHT_INTERVAL * 4 + hold;
        thread::spawn(move || {
            let mut red = 0;
            loop {
                if state.lock_or_recover().countdown != generation {
                    return;
                }
                let now = clock();
                let on = ((now.saturating_sub(begun)).as_millis() / LIGHT_INTERVAL.as_millis() + 1)
                    .min(5) as u8;
                while red < on {
                    red += 1;
                    let at = Timestamp::from_duration(begun + LIGHT_INTERVAL * u32::from(red - 1));
                    if events.send(TrackEvent::StartLights { red, at }).is_err() {
                        return;
                    }
                }
                if now >= go {
                    let mut state = state.lock_or_recover();
                    if state.countdown == generation {
                        state.counting = false;
                        let at = Timestamp::from_duration(go);
                        let _ = events.send(TrackEvent::LightsOut { at });
                    }
                    return;
                }
                thread::sleep(LIGHTS_POLL);
            }
        });
    }
}

impl Controller for SimController {
    fn now(&self) -> Timestamp {
        Timestamp::from_duration((self.clock)())
    }

    /// Its clock is read on the host, so every sample is exact: taken
    /// whenever asked, with the clock read between two host instants.
    fn clock_sample(&self) -> Option<ClockSample> {
        let sent = Instant::now();
        let device = self.now();
        Some(ClockSample {
            sent,
            device,
            received: Instant::now(),
        })
    }

    fn set_power(&self, power: &[bool]) {
        self.state.lock_or_recover().power = power.to_vec();
    }

    /// Keeps `drive`; with start lights of its own, a countdown begins
    /// them and anything else calls them off.
    fn set_drive(&self, drive: Drive) {
        let begin = {
            let mut state = self.state.lock_or_recover();
            state.drive = Some(drive);
            if !state.options.own_start_lights {
                return;
            }
            let begin = drive == Drive::Countdown && !state.counting;
            if begin || drive != Drive::Countdown && state.counting {
                state.countdown += 1;
                state.counting = begin;
            }
            begin.then_some(state.countdown)
        };
        if let Some(generation) = begin {
            self.count_down(generation);
        }
    }

    fn set_lights(&self, lights: Lights) {
        self.state.lock_or_recover().lights = lights;
    }

    /// The simulator can do everything a track may have, so that all of
    /// it can be tried without hardware; it stops the cars by lane or all
    /// at once, as its options say.
    fn info(&self) -> ControllerInfo {
        let SimOptions {
            halts,
            own_start_lights,
        } = self.state.lock_or_recover().options;
        ControllerInfo {
            features: Features {
                lane_power: !halts,
                halts,
                start_lights: !own_start_lights,
                own_start_lights,
                sectors: true,
                speed_trap: true,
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
            events: events.clone(),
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

    /// Simulates a car passing start/finish on `lane` (counting from 0) now;
    /// while its own start lights count down, also a false start.
    pub fn pass(&self, lane: usize) -> Result<(), SimError> {
        self.send(lane, |lane, at| TrackEvent::Pass { lane, at })?;
        if self.state.lock_or_recover().counting {
            self.send(lane, |lane, at| TrackEvent::FalseStart {
                lane: Some(lane),
                at,
            })?;
        }
        Ok(())
    }

    /// Simulates a car passing timing point `sector` (counting from 1,
    /// start/finish not among them) on `lane` now.
    pub fn sector(&self, lane: usize, sector: usize) -> Result<(), SimError> {
        self.send(lane, |lane, at| TrackEvent::Sector { lane, sector, at })
    }

    /// Simulates the car on `lane` passing through its speed trap, the
    /// second sensor now and the first `took` before.
    pub fn speed_trap(&self, lane: usize, took: Duration) -> Result<(), SimError> {
        if lane >= self.lanes {
            return Err(SimError::UnknownLane);
        }
        let now = (self.clock)();
        self.events
            .send(TrackEvent::SpeedTrap {
                lane,
                entered: Timestamp::from_duration(now.saturating_sub(took)),
                at: Timestamp::from_duration(now),
            })
            .map_err(|_| SimError::Disconnected)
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

    /// Simulates a chaos button pressed now: the one of `lanes`, a single
    /// lane or several that share it, or one without a lane (`None`).
    pub fn chaos(&self, lanes: impl Into<Lanes>) -> Result<(), SimError> {
        self.send_chaos(lanes.into(), |lanes, at| TrackEvent::Chaos { lanes, at })
    }

    /// Sends what `event` makes of a chaos input of `lanes` now.
    fn send_chaos(
        &self,
        lanes: Lanes,
        event: impl FnOnce(Lanes, Timestamp) -> TrackEvent,
    ) -> Result<(), SimError> {
        if let Some(lane) = lanes.iter().last() {
            return self.send(lane, |_, at| event(lanes, at));
        }
        let at = Timestamp::from_duration((self.clock)());
        self.events
            .send(event(lanes, at))
            .map_err(|_| SimError::Disconnected)
    }

    /// Simulates start button `button` (counting the simulator's start
    /// buttons from 0) held long enough, now.
    pub fn start_button(&self, button: usize) -> Result<(), SimError> {
        let at = Timestamp::from_duration((self.clock)());
        self.events
            .send(TrackEvent::StartButton { button, at })
            .map_err(|_| SimError::Disconnected)
    }

    /// Simulates a press of the ready button of `lane`, now.
    pub fn ready(&self, lane: usize) -> Result<(), SimError> {
        self.send(lane, |lane, at| TrackEvent::Ready { lane, at })
    }

    /// Simulates a chaos switch switched on (`on`) or off now: the one of
    /// `lanes`, or one without a lane (`None`), as [`Self::chaos`].
    pub fn chaos_switch(&self, lanes: impl Into<Lanes>, on: bool) -> Result<(), SimError> {
        self.send_chaos(lanes.into(), |lanes, at| TrackEvent::ChaosSwitch {
            lanes,
            on,
            at,
        })
    }

    /// The track power as last switched, by lane; empty before the first
    /// switch.
    pub fn power(&self) -> Vec<bool> {
        self.state.lock_or_recover().power.clone()
    }

    /// What the service last wanted of the cars; `None` until it says.
    pub fn drive(&self) -> Option<Drive> {
        self.state.lock_or_recover().drive
    }

    /// The start lights last shown; all off until the service shows any.
    pub fn lights(&self) -> Lights {
        self.state.lock_or_recover().lights
    }

    /// Plays another kind of controller from now on, e.g. as a track
    /// profile asks.
    pub fn configure(&self, options: SimOptions) {
        self.state.lock_or_recover().options = options;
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
    fn every_clock_sample_is_exact() {
        let (clock, time) = manual_clock();
        let (_sim, connection) = Simulator::with_clock(2, clock);
        *time.lock().unwrap() = Duration::from_millis(2_500);
        let before = Instant::now();
        let sample = connection.controller.clock_sample().unwrap();
        let after = Instant::now();
        assert_eq!(sample.device, Timestamp::from_millis(2_500));
        assert!(before <= sample.sent && sample.sent <= sample.received);
        assert!(sample.received <= after);
        assert!(connection.controller.clock_sample().is_some());
    }

    #[test]
    fn the_simulator_has_every_feature() {
        let (sim, connection) = Simulator::new(2);
        let features = connection.controller.info().features;
        assert!(features.lane_power && features.start_lights && features.sectors);
        assert!(features.refuel_points && features.chaos && !features.halts);
        sim.configure(SimOptions {
            halts: true,
            ..SimOptions::default()
        });
        let features = connection.controller.info().features;
        assert!(features.halts && !features.lane_power);
    }

    /// The next event, waiting for the thread of the start lights.
    fn next(connection: &Connection) -> TrackEvent {
        connection
            .events
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
    }

    #[test]
    fn the_simulator_may_run_start_lights_of_its_own() {
        let (clock, time) = manual_clock();
        let (sim, connection) = Simulator::with_clock(2, clock);
        sim.configure(SimOptions {
            own_start_lights: true,
            ..SimOptions::default()
        });
        let features = connection.controller.info().features;
        assert!(features.own_start_lights && !features.start_lights);
        *time.lock().unwrap() = Duration::from_millis(10_000);
        connection.controller.set_drive(Drive::Countdown);
        assert_eq!(
            next(&connection),
            TrackEvent::StartLights {
                red: 1,
                at: Timestamp::from_millis(10_000)
            }
        );
        // A pass now is a false start.
        sim.pass(1).unwrap();
        assert!(matches!(
            next(&connection),
            TrackEvent::Pass { lane: 1, .. }
        ));
        assert!(matches!(
            next(&connection),
            TrackEvent::FalseStart { lane: Some(1), .. }
        ));
        *time.lock().unwrap() = Duration::from_millis(20_000);
        for red in 2..=5 {
            assert!(
                matches!(next(&connection), TrackEvent::StartLights { red: r, .. } if r == red)
            );
        }
        let TrackEvent::LightsOut { at } = next(&connection) else {
            panic!("the lights did not go out");
        };
        let after = at.since(Timestamp::from_millis(14_000)).unwrap();
        assert!((200..=3_000).contains(&after.as_millis()), "{after:?}");
        sim.pass(0).unwrap();
        assert!(matches!(
            next(&connection),
            TrackEvent::Pass { lane: 0, .. }
        ));
        assert!(connection.events.try_recv().is_err());
    }

    #[test]
    fn halting_calls_the_simulators_own_start_lights_off() {
        let (clock, time) = manual_clock();
        let (sim, connection) = Simulator::with_clock(2, clock);
        sim.configure(SimOptions {
            own_start_lights: true,
            ..SimOptions::default()
        });
        connection.controller.set_drive(Drive::Countdown);
        assert!(matches!(
            next(&connection),
            TrackEvent::StartLights { red: 1, .. }
        ));
        connection.controller.set_drive(Drive::Halted);
        *time.lock().unwrap() = Duration::from_millis(20_000);
        thread::sleep(Duration::from_millis(50));
        assert!(connection.events.try_recv().is_err());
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
    fn a_speed_trap_reports_both_sensors() {
        let (clock, time) = manual_clock();
        let (sim, connection) = Simulator::with_clock(2, clock);
        *time.lock().unwrap() = Duration::from_millis(2_500);
        assert_eq!(sim.speed_trap(0, Duration::from_millis(40)), Ok(()));
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::SpeedTrap {
                lane: 0,
                entered: Timestamp::from_millis(2_460),
                at: Timestamp::from_millis(2_500)
            })
        );
        assert_eq!(
            sim.speed_trap(2, Duration::from_millis(40)),
            Err(SimError::UnknownLane)
        );
    }

    #[test]
    fn start_buttons_are_reported_with_the_current_time() {
        let (clock, time) = manual_clock();
        let (sim, connection) = Simulator::with_clock(2, clock);
        *time.lock().unwrap() = Duration::from_millis(4_000);
        assert_eq!(sim.start_button(1), Ok(()));
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::StartButton {
                button: 1,
                at: Timestamp::from_millis(4_000)
            })
        );
    }

    #[test]
    fn ready_buttons_are_reported_with_their_lane_and_the_current_time() {
        let (clock, time) = manual_clock();
        let (sim, connection) = Simulator::with_clock(2, clock);
        *time.lock().unwrap() = Duration::from_millis(3_000);
        assert_eq!(sim.ready(1), Ok(()));
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::Ready {
                lane: 1,
                at: Timestamp::from_millis(3_000)
            })
        );
        assert_eq!(sim.ready(2), Err(SimError::UnknownLane));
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
                lanes: 1.into(),
                at: Timestamp::from_millis(7_000)
            })
        );
        assert_eq!(sim.chaos(None), Ok(()));
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::Chaos {
                lanes: Lanes::NONE,
                at: Timestamp::from_millis(7_000)
            })
        );
        assert_eq!(sim.chaos([1, 0]), Ok(()));
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::Chaos {
                lanes: Lanes::from([0, 1]),
                at: Timestamp::from_millis(7_000)
            })
        );
        assert_eq!(sim.chaos(Some(2)), Err(SimError::UnknownLane));
        assert_eq!(sim.chaos(Some(99)), Err(SimError::UnknownLane));
        assert_eq!(sim.chaos([0, 2]), Err(SimError::UnknownLane));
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
                lanes: 0.into(),
                on: true,
                at
            })
        );
        assert_eq!(
            connection.events.try_recv(),
            Ok(TrackEvent::ChaosSwitch {
                lanes: Lanes::NONE,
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
        let lights = Lights::f1(3, false, false);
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
