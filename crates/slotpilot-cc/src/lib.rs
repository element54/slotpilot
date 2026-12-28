//! Circuit Connector: the common interface between SlotPilot and a track
//! controller, the device that reads the lap sensors and switches the track
//! power.
//!
//! A connector is a driver for one kind of controller. It opens the device
//! and hands the service a [`Connection`]:
//!
//! - [`Connection::events`], a channel of [`TrackEvent`]s: what happens on
//!   the track (a car passes start/finish or a sector sensor, leaves the
//!   sensor, reaches or leaves its refuel point, a chaos button is
//!   pressed, a start button is held), each stamped with the time it
//!   happened;
//! - [`Connection::controller`], a [`Controller`]: the controller's clock,
//!   the track power, the start lights, what the controller is and can do,
//!   samples of its clock against the host's and, for testing the wiring,
//!   the levels of its inputs and outputs.
//!
//! The simulator (`slotpilot-cc-sim`) is the reference connector: it needs
//! no hardware and implements everything below in a few lines.
//!
//! # Several devices
//!
//! A track may be wired to several devices, e.g. a controller with the lap
//! sensors and a relay board for the track power. The service opens a
//! connection to each, each through its own connector and with that
//! device's wiring: every lane of the track (so lanes count alike on all
//! devices), with only the pins on that device, so a lane may have no
//! start/finish sensor there. A connector only ever sees its own device.
//! The track profile names one main device, whose clock is the race clock;
//! the times of the others' events are put on it through the host's clock,
//! matched from clock samples (see below), and count as of when they
//! arrive until then, or for good from a device that gives none.
//! [`Controller::set_power`], [`Controller::set_drive`] and
//! [`Controller::set_lights`] go to every device, and each switches what is
//! wired to it. A connector may be for outputs alone, such as the LED start
//! light in `slotpilot-cc-adalight`: it sends no events, and its device is
//! never the main one.
//!
//! # The controller clock
//!
//! Lap times are measured on the controller's clock, never on the clock of
//! the machine the service runs on: a USB or network link delays events by
//! varying amounts, but the controller stamps each one when it happens.
//!
//! - Every [`TrackEvent`] carries a [`Timestamp`]: the time since the
//!   controller's clock began, to the millisecond (finer resolution is
//!   kept but not needed).
//! - [`Controller::now`] tells the time on the same clock. The service
//!   stamps every race control command (start, pause, …) with it, so a
//!   race starts at a moment that compares correctly with the passes.
//! - The clock never goes backwards during one connection. It may start
//!   anywhere (usually 0) and may start again from 0 after a reconnect:
//!   the service shifts each new connection's clock onto the race clock,
//!   so a race goes on across a reconnect. A device whose own timer can
//!   be reset (by a command or a button) or wraps around is the
//!   connector's to smooth over, e.g. by adding an offset from then on.
//! - Events arrive in the order of their sequence, per connection. Their
//!   times may lie slightly before the event before: a device that stamps
//!   an input with its first edge and debounces some inputs longer than
//!   others (a chaos switch longer than a lane sensor) reports a press
//!   after a pass that came a little later.
//!
//! If the device reports its own time with each event but cannot be asked
//! for the time, `now` can be estimated as the last device time plus the
//! host time elapsed since it arrived (see the example in the crate's
//! README). Its precision only matters for commands; passes keep the
//! device's own stamps.
//!
//! Events of a device other than the main one are matched to the race
//! clock through the host's clock. For that a controller that can be
//! asked for its time gives [`ClockSample`]s with
//! [`Controller::clock_sample`]: the host time just before a request, the
//! device time in the answer (on the clock of the events) and the host
//! time just after it. A connector takes one whenever it asks the device
//! anyway (a poll, a ping), at least about once a second, keeps the
//! narrowest with a [`BestSample`] and hands it out when asked. One that
//! cannot be asked keeps the default, `None`.
//!
//! # Lanes, sensors and debouncing
//!
//! Lanes count from 0. A lane is a slot of the controller, whatever the
//! controller tells its cars apart by: on an analog track the lane a car
//! drives on, on a digital system the car's id, whichever lane it drives
//! on. The track profile says how many lanes there are; the service
//! ignores events of lanes it does not know (on a digital system e.g. a
//! pace car), so a connector may report them.
//!
//! A connector reports every pass it sees and leaves
//! debouncing to the race logic, which ignores passes faster than the
//! track profile's minimum lap time per lane. A connector should only drop
//! what is plainly not a pass, e.g. electrical glitches shorter than the
//! device can tell apart.
//!
//! Between a [`TrackEvent::Pass`] and the following [`TrackEvent::Leave`]
//! the car stands on the start/finish sensor, which is where it refuels
//! unless the track profile gives the lane a refuel point of its own.
//! Every pass must be followed by a leave; a connector that cannot tell
//! when the car moves on reports the leave at once.
//!
//! # Sectors
//!
//! A track may have timing points between start/finish and start/finish,
//! which split a lap into sectors. [`TrackEvent::Sector`] reports a car
//! passing one: `sector` counts the timing points from 1 in the direction
//! of travel, start/finish not among them, so a lap with two timing points
//! has three sectors and the pass at point 2 ends sector 2. Start/finish
//! stays [`TrackEvent::Pass`]. A connector reports every pass of a timing
//! point it sees, with no leave; one without timing points never sends
//! it.
//!
//! # Speed traps
//!
//! A lane may have a speed trap: two sensors a known distance apart. The
//! connector pairs the car passing the first (`entered`) and the second
//! and reports [`TrackEvent::SpeedTrap`] when it passes the second; the
//! service knows the distance from the track profile and works out the
//! speed. A connector reports a trap only when the car passed the first
//! sensor since it last passed the second, and never sends it without a
//! speed trap.
//!
//! # Refuel points
//!
//! A lane may refuel apart from start/finish, as its track profile says:
//! over a refuel sensor the car stands on, or in a refuel zone between an
//! entry and an exit sensor. The connector knows the wiring and reports
//! both alike: [`TrackEvent::RefuelEnter`] when the car reaches the refuel
//! point (the refuel sensor becomes active, or the car passes the zone's
//! entry) and [`TrackEvent::RefuelExit`] when it leaves (the refuel sensor
//! is free again, or the car passes the zone's exit). The race logic
//! ignores them on lanes that refuel elsewhere, and a repeated enter or
//! exit does no harm. Connectors without refuel sensors never send them.
//!
//! # Threading and blocking
//!
//! - [`Connection::events`] is a blocking [`std::sync::mpsc::Receiver`]. The
//!   service reads it on a thread of its own. The connector feeds it from
//!   wherever it reads the device, usually a thread it starts when the
//!   connection opens.
//! - [`Controller`] is `Send + Sync` and is called from other threads (web
//!   server, race clock) while events flow. Its methods must return
//!   quickly and never wait for the device to answer: `now` is called
//!   several times a second, `set_power` whenever the track power changes,
//!   `set_lights` whenever a start light comes on or goes out.
//!   A connector that has to talk to the device queues the request and
//!   lets its own thread send it.
//!
//! # Losing the connection and reconnecting
//!
//! When the device is unplugged or stops answering, the connector stops
//! its thread and drops the sending end of the channel, so
//! [`Connection::events`] ends (`recv` returns an error). That is the only
//! signal the service needs: it pauses a race that runs (for a device other
//! than the main one only if the track profile says so, else it logs the
//! loss), shows the device as lost in race control and tries to open it
//! again every few seconds, which gives a new [`Connection`]. A connector should
//! therefore:
//!
//! - make opening fail cleanly (an error, no panic) while the device is
//!   absent, and succeed once it is back;
//! - release the device when its `Connection` and `Controller` are dropped,
//!   so the next attempt can open it;
//! - not retry on its own behind the service's back, unless it bridges a
//!   short break as below.
//!
//! A connector whose device goes on by itself through a break (e.g. one
//! that keeps its outputs and buffers its events) may bridge it: it
//! reaches the device again for a limited time and goes on with the same
//! [`Connection`], which ends only if that fails. The race goes on
//! meanwhile. Such a connector says so with [`Controller::interruption`]
//! from the moment it notices the break until the device is caught up with
//! or the connection ends, so that race control is warned; an
//! [`InterruptionFlag`] keeps it.
//!
//! The service also drops a connection and opens another one when race
//! control chooses a track profile that connects the device otherwise; a
//! device with the same connection stays connected.
//!
//! # Track power
//!
//! [`Controller::set_power`] gets the wanted power of every lane, by lane:
//! on while cars may drive, off during the start lights countdown, a pause
//! and after the end. It is called whenever that changes and once for
//! each new connection, so a connector need not remember it across
//! reconnects. Lanes without a relay, and controllers without relays,
//! ignore it; that is the default.
//!
//! A device whose track power can be fed past its relays (a bridge switch)
//! says so with [`Controller::power_bypassed`] while it is, since switching
//! a relay off then stops no car.
//!
//! # Stopping all cars
//!
//! A controller without a relay per lane, such as a digital system, may
//! still stop every car at once. [`Controller::set_drive`] gets what the
//! race wants of the cars, as a [`Drive`]: free to drive, held for the
//! start lights' countdown, or halted (a pause, chaos, the end). It is
//! called whenever that changes and once for each new connection, next to
//! [`Controller::set_power`]; a controller implements whichever fits it
//! and says so in its [`Features`] (`lane_power`, `halts`). The default
//! ignores it.
//!
//! # Start lights
//!
//! [`Controller::set_lights`] gets the [`Lights`] to show: the [`Lamps`] lit
//! on each [`LightType`] of start light (a five-light start light, a traffic
//! light, a drag tree), e.g. how many of a five-light start light's five reds
//! are on during the countdown, green for a few seconds after the start,
//! yellow during a pause. The service does the timing and decides what each
//! type shows, including a flashing yellow, and calls it whenever a light
//! changes (up to a hundred times a second while lights change, so the start
//! shows within milliseconds) and once for each new connection. A connector
//! switches the outputs its wiring gives the lamps, each start light the
//! lamps of its type (a device may carry several start lights, those of one
//! type all showing the same); one without start lights ignores it, which is
//! the default.
//!
//! A controller may instead run start lights of its own, timed by
//! itself, and hold the cars until they go out (e.g. a digital system):
//! it says so with the feature `own_start_lights`. The service then does
//! not time the countdown. [`Controller::set_drive`] with
//! [`Drive::Countdown`] asks the controller to begin it; a later
//! [`Drive::Halted`] or [`Drive::Free`] before the lights went out calls
//! it off. The controller reports [`TrackEvent::StartLights`] as its red
//! lights come on, [`TrackEvent::LightsOut`] when they go out, which is
//! the start, on its own clock, and [`TrackEvent::FalseStart`] for a car
//! that moved too early (without a lane if it cannot tell which); the
//! service no longer judges passes during the countdown itself.
//!
//! # Keys and fuel of the controller itself
//!
//! A digital system's control unit has keys of its own and may keep the
//! cars' fuel itself. A connector reports a key pressed at the track as
//! [`TrackEvent::Key`] (not a press it made itself), and the fuel as the
//! controller keeps it: where its fuel mode switch stands
//! ([`TrackEvent::FuelMode`]), each car's fuel ([`TrackEvent::Fuel`]) and
//! whether it is in the pit lane, where it may refuel
//! ([`TrackEvent::PitLane`]). The service follows the start key and may
//! take the fuel and the pit lane for a run.
//!
//! # What the controller is and can do
//!
//! [`Controller::info`] tells the service the firmware and the number of
//! inputs and outputs, if the controller says, and its [`Features`]: what
//! it can switch and report with the wiring it has. Race control and the
//! race views show what depends on them (e.g. the track power, chaos
//! buttons) only if the controller has it; the page that tests the
//! wiring lists them. It is asked often and must answer from what the
//! connector already knows; the default knows nothing and has no
//! features. With several devices the track has a feature if any device
//! has it, except start lights of its own and timing, which only the main
//! device's count.
//!
//! # Describing a device before it is connected
//!
//! A [`Controller`] exists only once its device is connected with a
//! wiring. A connector that can ask its device for its inputs and outputs
//! without one also implements [`Describe`], for a value that says where
//! the device is. The track profile editor then reads the real pins of a
//! device while its wiring is still being filled in, or does not fit. It
//! changes nothing on the device and lets go of it again; the trait has
//! the rules.
//!
//! # Plugging a connector into the service
//!
//! A connector is a library crate depending on this one. To let a track
//! profile choose it, the service maps a device's `connection` in the
//! track profile to a connector and opens it (see `connector.rs` in
//! `slotpilot-server`); a new kind of controller is added there and in the
//! track profile format.

mod describe;
mod lanes;

use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slotpilot_core::Timestamp;
pub use slotpilot_core::start_lights::{Lamps, LightType};

pub use describe::{Describe, DescribeError, DescribeErrorKind};
pub use lanes::Lanes;

/// Something that happened on the track, as reported by the controller,
/// stamped with the time it happened on the controller's clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackEvent {
    /// A car reached start/finish on `lane` (counting from 0). Reported for
    /// every pass; the race logic debounces with the minimum lap time.
    Pass { lane: usize, at: Timestamp },
    /// The start/finish sensor of `lane` is free again. Between a pass and
    /// this, a car stands on the sensor, which is also where it refuels.
    /// A connector must report it after every pass, at once if it cannot
    /// tell how long the car stood there.
    Leave { lane: usize, at: Timestamp },
    /// A car passed timing point `sector` (counting from 1, start/finish
    /// not among them) on `lane`, which ends that sector of its lap.
    Sector {
        lane: usize,
        sector: usize,
        at: Timestamp,
    },
    /// The car of `lane` passed through its speed trap: it passed the
    /// trap's first sensor at `entered` and its second at `at`.
    SpeedTrap {
        lane: usize,
        entered: Timestamp,
        at: Timestamp,
    },
    /// The car of `lane` reached its refuel point apart from start/finish:
    /// its refuel sensor became active, or it passed the entry of its
    /// refuel zone. It stands there until [`TrackEvent::RefuelExit`].
    RefuelEnter { lane: usize, at: Timestamp },
    /// The car of `lane` left its refuel point: its refuel sensor is free
    /// again, or it passed the exit of its refuel zone.
    RefuelExit { lane: usize, at: Timestamp },
    /// A chaos button was pressed: a driver calls a stop, or someone
    /// without a lane (`lanes` empty), e.g. a marshal or race control.
    /// `lanes` are all the lanes the button belongs to, usually one. The
    /// service pauses what runs. Report one event per press, not one per
    /// lane nor per moment the button is held.
    Chaos { lanes: Lanes, at: Timestamp },
    /// The controller's own start lights (feature `own_start_lights`)
    /// show `red` red lights, counting from 1 as they come on.
    StartLights { red: u8, at: Timestamp },
    /// The controller's own start lights went out: the start.
    LightsOut { at: Timestamp },
    /// The controller's own start lights caught the car of `lane`
    /// moving before they went out; `None` if the controller does not
    /// say which car it was (a Control Unit).
    FalseStart { lane: Option<usize>, at: Timestamp },
    /// A chaos switch was switched on (`on`) or off again: the one of
    /// `lanes`, usually one, or one without a lane (empty). While one is
    /// on, the service pauses what runs and lets nothing start or resume;
    /// switching the last one off resumes if a switch made the pause.
    /// Report one event per change, not one per lane, and every switch
    /// that is on when the connection is made.
    ChaosSwitch {
        lanes: Lanes,
        on: bool,
        at: Timestamp,
    },
    /// A start button was held long enough to fire: `button` counts the
    /// start buttons wired to this device from 0, in the order of its
    /// wiring. The service starts or resumes as race control would, or
    /// tells why it cannot. Report one event per hold, after it was held
    /// for as long as the wiring asks (a short tap is none), and only
    /// once it has been released again for the next.
    StartButton { button: usize, at: Timestamp },
    /// A ready button of `lane` was pressed: its driver is ready to start,
    /// or, pressed again, not any more. The service toggles the lane's
    /// ready state while it asks for it (before a race or a heat), and
    /// ignores it otherwise. Report one event per press, once its contact
    /// has settled (a bounce is no second press), and the next only after
    /// a release.
    Ready { lane: usize, at: Timestamp },
    /// A key of the controller itself was pressed at the track, not a
    /// wired button: e.g. the start key of a digital system's control
    /// unit. It acts on the controller as well (a Control Unit's start
    /// key stops every car, or begins its start lights), so the service
    /// should follow it. Reported once per press the connector can tell
    /// from its own commands.
    Key { key: Key, at: Timestamp },
    /// The controller's fuel mode switch is at `mode` (a controller that
    /// keeps the cars' fuel itself, such as a digital system's control
    /// unit); `pit_lane` tells whether a pit lane that reports fuel and
    /// refuelling is connected (without one, every fuel level is 0).
    /// Reported when it changes and once when the connection is made.
    FuelMode {
        mode: FuelMode,
        pit_lane: bool,
        at: Timestamp,
    },
    /// The fuel of the car of `lane`, as the controller keeps it: 0
    /// (empty) to [`FUEL_FULL`]. Reported when it changes and for every
    /// lane when the connection is made.
    Fuel {
        lane: usize,
        level: u8,
        at: Timestamp,
    },
    /// The car of `lane` entered (`in_pit`) or left the controller's pit
    /// lane, where it may refuel. Reported when it changes and for every
    /// car in the pit lane when the connection is made.
    PitLane {
        lane: usize,
        in_pit: bool,
        at: Timestamp,
    },
}

/// A key of the controller itself ([`TrackEvent::Key`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// The start key: on a Control Unit it stops every car and lights
    /// all its red lights, or, while they are lit, begins its start
    /// lights.
    Start,
}

/// Where the fuel mode switch of a controller that keeps the cars' fuel
/// itself stands ([`TrackEvent::FuelMode`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuelMode {
    /// The cars use no fuel.
    Off,
    /// The cars use fuel.
    On,
    /// The cars use fuel and drive as heavy as their tank is full.
    Real,
}

/// The fuel level of a full tank in [`TrackEvent::Fuel`].
pub const FUEL_FULL: u8 = 15;

impl TrackEvent {
    /// When it happened, on the controller's clock.
    pub fn at(self) -> Timestamp {
        match self {
            TrackEvent::Pass { at, .. }
            | TrackEvent::Leave { at, .. }
            | TrackEvent::Sector { at, .. }
            | TrackEvent::SpeedTrap { at, .. }
            | TrackEvent::RefuelEnter { at, .. }
            | TrackEvent::RefuelExit { at, .. }
            | TrackEvent::Chaos { at, .. }
            | TrackEvent::ChaosSwitch { at, .. }
            | TrackEvent::StartButton { at, .. }
            | TrackEvent::Ready { at, .. }
            | TrackEvent::StartLights { at, .. }
            | TrackEvent::LightsOut { at }
            | TrackEvent::FalseStart { at, .. }
            | TrackEvent::Key { at, .. }
            | TrackEvent::FuelMode { at, .. }
            | TrackEvent::Fuel { at, .. }
            | TrackEvent::PitLane { at, .. } => at,
        }
    }

    /// The lane it concerns, the first of a chaos input's; `None` for a
    /// chaos input without a lane, a false start of a car not told, a
    /// start button, a key of the controller, the start lights and the
    /// fuel mode.
    pub fn lane(self) -> Option<usize> {
        match self {
            TrackEvent::Pass { lane, .. }
            | TrackEvent::Leave { lane, .. }
            | TrackEvent::Sector { lane, .. }
            | TrackEvent::SpeedTrap { lane, .. }
            | TrackEvent::RefuelEnter { lane, .. }
            | TrackEvent::RefuelExit { lane, .. }
            | TrackEvent::Fuel { lane, .. }
            | TrackEvent::PitLane { lane, .. }
            | TrackEvent::Ready { lane, .. } => Some(lane),
            TrackEvent::Chaos { lanes, .. } | TrackEvent::ChaosSwitch { lanes, .. } => {
                lanes.first()
            }
            TrackEvent::FalseStart { lane, .. } => lane,
            TrackEvent::StartLights { .. }
            | TrackEvent::LightsOut { .. }
            | TrackEvent::StartButton { .. }
            | TrackEvent::Key { .. }
            | TrackEvent::FuelMode { .. } => None,
        }
    }
}

/// Control over a track controller, shared by the threads of the service.
///
/// Every method must return quickly without waiting for the device; see
/// the crate documentation on threading.
pub trait Controller: Send + Sync {
    /// The current time on the controller's clock: the same clock as the
    /// timestamps of the [`TrackEvent`]s, never behind the last event
    /// sent, and never going backwards during one connection.
    fn now(&self) -> Timestamp;

    /// Switches the track power of every lane: `power[lane]` on or off.
    /// `power` has one entry per lane of the chosen track; it is sent
    /// whenever it changes and once for each new connection. Lanes without
    /// a relay, and controllers without relays, ignore it, which is what
    /// the default does. Lanes that share a relay get the same from the
    /// service, which decides how such a relay is switched.
    fn set_power(&self, power: &[bool]) {
        let _ = power;
    }

    /// Lets every car drive, holds them for the start lights or halts
    /// them, as `drive` says. Sent whenever it changes and once for each
    /// new connection. For controllers that stop all cars at once (e.g. a
    /// digital system) rather than switch relays per lane; the default
    /// ignores it.
    fn set_drive(&self, drive: Drive) {
        let _ = drive;
    }

    /// Shows `lights` on the start lights wired to the controller. Sent
    /// whenever a light changes and once for each new connection.
    /// Controllers without start lights ignore it, which is what the
    /// default does.
    fn set_lights(&self, lights: Lights) {
        let _ = lights;
    }

    /// The levels of the controller's inputs and outputs right now, for the
    /// page that tests the wiring; `None` (the default) for a controller
    /// without any to show, such as the simulator.
    fn io(&self) -> Option<Io> {
        None
    }

    /// What the controller is and what it can do with its wiring. Called
    /// often: answer from what is known already, never by asking the
    /// device. The default knows nothing and has no features.
    fn info(&self) -> ControllerInfo {
        ControllerInfo::default()
    }

    /// The narrowest [`ClockSample`] taken since the last call, to match
    /// the controller's clock to the host's; `None` if there is none, or
    /// the controller cannot be asked for its time (the default). Called a
    /// few times a second: hand out what the connector's thread kept, e.g.
    /// with [`BestSample::take`], never ask the device here.
    fn clock_sample(&self) -> Option<ClockSample> {
        None
    }

    /// The break the connector is bridging right now; `None` (the default)
    /// while the connection is up, and for a connector that ends the
    /// connection at a break. Asked several times a second.
    fn interruption(&self) -> Option<Interruption> {
        None
    }

    /// Whether the device says that the track is fed past its relays right
    /// now, so that [`Controller::set_power`] cannot stop the cars; `false`
    /// (the default) for a device that has no such bridge or cannot tell.
    /// Asked several times a second.
    fn power_bypassed(&self) -> bool {
        false
    }
}

/// A break of the connection that the connector is bridging: it tries to
/// reach the device again, and the connection ends only if it cannot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interruption {
    /// When the connector noticed it.
    pub since: Instant,
    /// Whether the device keeps what happens meanwhile, with its times,
    /// and hands it over once it is reached again.
    pub events_kept: bool,
}

/// Keeps the [`Interruption`] a connector is bridging, for
/// [`Controller::interruption`]: its thread calls [`begin`](Self::begin)
/// and [`end`](Self::end).
#[derive(Debug, Default)]
pub struct InterruptionFlag(Mutex<Option<Interruption>>);

impl InterruptionFlag {
    pub fn new() -> Self {
        Self::default()
    }

    /// A break was noticed now; one that goes on keeps its beginning.
    pub fn begin(&self, events_kept: bool) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(|| Interruption {
                since: Instant::now(),
                events_kept,
            });
    }

    /// The device is reached again and caught up with, or given up.
    pub fn end(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub fn get(&self) -> Option<Interruption> {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// One reading of the controller's clock against the host's: the host
/// sent a request at `sent`, the controller answered with its time
/// `device`, and the answer arrived at `received`. The controller read
/// its clock somewhere between the two, so the narrower the interval, the
/// better the sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockSample {
    /// Host time just before the request went out.
    pub sent: Instant,
    /// The controller's time in the answer, on the same clock as the
    /// events and [`Controller::now`] (already past any wrap of the
    /// device's timer).
    pub device: Timestamp,
    /// Host time just after the answer arrived.
    pub received: Instant,
}

impl ClockSample {
    /// How long the request and its answer took; zero if `received` is
    /// before `sent`.
    pub fn round_trip(&self) -> Duration {
        self.received.saturating_duration_since(self.sent)
    }
}

/// Keeps the narrowest [`ClockSample`] offered until it is taken: the
/// connector's thread offers every sample it takes, and
/// [`Controller::clock_sample`] hands out the best with
/// [`BestSample::take`]. Of two samples as narrow, the newer is kept.
#[derive(Debug, Default)]
pub struct BestSample(Mutex<Option<ClockSample>>);

impl BestSample {
    pub fn new() -> Self {
        Self::default()
    }

    /// Keeps `sample` if it is at least as narrow as the one kept.
    pub fn offer(&self, sample: ClockSample) {
        let mut best = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if best.is_none_or(|kept| sample.round_trip() <= kept.round_trip()) {
            *best = Some(sample);
        }
    }

    /// The narrowest sample offered since the last call, if any.
    pub fn take(&self) -> Option<ClockSample> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

/// What a controller is and can do. `Default` knows nothing and can do
/// nothing but report passes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ControllerInfo {
    /// The firmware version the controller reported, as it gives it.
    pub firmware: Option<String>,
    /// How many inputs and outputs the controller has, if it says.
    pub inputs: Option<usize>,
    pub outputs: Option<usize>,
    /// What it can do with its wiring; none of a device only described
    /// ([`Describe::describe`]).
    pub features: Features,
    /// The device's own unique id, if it has one (e.g. an OSRP device's
    /// uid), else what tells it apart where it is connected (a Cockpit-XP
    /// controller's `cockpitxp-due:<port>` or `cockpitxp-usb-box:<box number>`),
    /// so the service can tell devices apart.
    pub device_id: Option<String>,
    /// The pins the controller offers, by number, with the names it gives
    /// them, in ascending order; empty if it does not say. A Cockpit-XP
    /// controller numbers its inputs and its outputs from 1 each, so input
    /// `n` and output `n` are different lines; those of the USB box have
    /// no names (empty labels).
    pub pins: Vec<PinName>,
}

/// A pin a controller offers: the number a track profile uses, the name
/// people know it by (as printed on the board, e.g. `DI1`; empty if it has
/// none), and whether it can be an input or an output, and how it can be
/// pulled as an input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinName {
    pub number: u8,
    pub label: String,
    /// The name of output `number` where that is another line than input
    /// `number`, which `label` names then; `None` where one pin is both, or
    /// neither has a name.
    pub output_label: Option<String>,
    pub input: bool,
    pub output: bool,
    /// As an input, it can be pulled up or down.
    pub pull_up: bool,
    pub pull_down: bool,
}

/// What a controller can switch and report with the wiring it has.
/// `Default` is nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Features {
    /// It switches the track power of lanes with relays
    /// ([`Controller::set_power`]).
    pub lane_power: bool,
    /// It stops and releases every car at once
    /// ([`Controller::set_drive`]).
    pub halts: bool,
    /// It has start light lamps the service switches
    /// ([`Controller::set_lights`]).
    pub start_lights: bool,
    /// It runs start lights of its own, begun by
    /// [`Controller::set_drive`] with [`Drive::Countdown`], and reports
    /// them ([`TrackEvent::StartLights`], [`TrackEvent::LightsOut`],
    /// [`TrackEvent::FalseStart`]).
    pub own_start_lights: bool,
    /// It reports passes of timing points ([`TrackEvent::Sector`]).
    pub sectors: bool,
    /// It reports passes through speed traps ([`TrackEvent::SpeedTrap`]).
    pub speed_trap: bool,
    /// It reports refuel points apart from start/finish
    /// ([`TrackEvent::RefuelEnter`], [`TrackEvent::RefuelExit`]).
    pub refuel_points: bool,
    /// It has chaos buttons or switches ([`TrackEvent::Chaos`],
    /// [`TrackEvent::ChaosSwitch`]).
    pub chaos: bool,
}

/// What the race wants of the cars on the track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drive {
    /// The cars may drive: in setup, between runs and while a run runs.
    Free,
    /// The start lights count down: the cars wait for them to go out. A
    /// controller with start lights of its own begins them now.
    Countdown,
    /// The cars must stop: a pause, chaos, the end of a run.
    Halted,
}

/// The start lights to show: the lamps lit on each type of start light.
/// The service decides what each type shows for the start mode; a
/// connector switches every start light by the [`Lamps`] of its type.
/// `Default` is all off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lights {
    pub f1: Lamps,
    pub traffic_light: Lamps,
    pub drag_tree: Lamps,
}

impl Lights {
    /// Five-light start lights with the first `red` of their reds on (0 to
    /// 5), `green` and `yellow` as given; the other types dark. The yellow is
    /// lit or not right now: the service makes it flash by switching it.
    pub fn f1(red: u8, green: bool, yellow: bool) -> Self {
        Lights {
            f1: Lamps {
                red: ((1u16 << red.min(8)) - 1) as u8,
                yellow,
                ambers: 0,
                green,
            },
            ..Lights::default()
        }
    }

    /// The lamps a start light of `light_type` shows.
    pub fn of(&self, light_type: LightType) -> Lamps {
        match light_type {
            LightType::F1 => self.f1,
            LightType::TrafficLight => self.traffic_light,
            LightType::DragTree => self.drag_tree,
        }
    }
}

/// The levels of a controller's inputs and outputs: `true` is high.
/// Input or output `n`, as the track profile numbers them from 1, is entry
/// `n - 1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Io {
    pub inputs: Vec<bool>,
    pub outputs: Vec<bool>,
}

/// An open connection to a track controller, as a connector hands it to
/// the service.
pub struct Connection {
    /// The controller's clock and outputs; cloned to wherever the service
    /// needs them.
    pub controller: Arc<dyn Controller>,
    /// What happens on the track, in order. Ends when the controller is
    /// disconnected: the connector then drops the sending end.
    pub events: Receiver<TrackEvent>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f1_lights_light_their_first_reds_and_leave_the_other_types_dark() {
        let lights = Lights::f1(3, true, true);
        assert_eq!(
            lights.of(LightType::F1),
            Lamps {
                red: 0b111,
                yellow: true,
                ambers: 0,
                green: true,
            }
        );
        assert_eq!(lights.of(LightType::TrafficLight), Lamps::default());
        assert_eq!(lights.of(LightType::DragTree), Lamps::default());
        assert_eq!(Lights::f1(0, false, false), Lights::default());
        assert_eq!(Lights::f1(5, false, false).f1.red, 0b1_1111);
    }

    #[test]
    fn each_type_shows_its_own_lamps() {
        let lights = Lights {
            traffic_light: Lamps {
                red: 1,
                ..Lamps::default()
            },
            drag_tree: Lamps {
                ambers: 0b100,
                ..Lamps::default()
            },
            ..Lights::default()
        };
        assert_eq!(lights.of(LightType::F1), Lamps::default());
        assert_eq!(lights.of(LightType::TrafficLight).red, 1);
        assert_eq!(lights.of(LightType::DragTree).ambers, 0b100);
    }

    fn sample(sent: Instant, device_ms: u64, round_trip_ms: u64) -> ClockSample {
        ClockSample {
            sent,
            device: Timestamp::from_millis(device_ms),
            received: sent + Duration::from_millis(round_trip_ms),
        }
    }

    #[test]
    fn a_controller_gives_no_clock_samples_by_default() {
        struct Plain;
        impl Controller for Plain {
            fn now(&self) -> Timestamp {
                Timestamp::from_millis(0)
            }
        }
        assert_eq!(Plain.clock_sample(), None);
        assert_eq!(Plain.interruption(), None);
        assert!(!Plain.power_bypassed());
    }

    #[test]
    fn an_interruption_keeps_its_beginning_until_it_ends() {
        let flag = InterruptionFlag::new();
        assert_eq!(flag.get(), None);
        flag.begin(true);
        let first = flag.get().unwrap();
        assert!(first.events_kept);
        flag.begin(false);
        assert_eq!(flag.get(), Some(first));
        flag.end();
        assert_eq!(flag.get(), None);
    }

    #[test]
    fn a_sample_knows_its_round_trip() {
        let start = Instant::now();
        assert_eq!(sample(start, 5, 3).round_trip(), Duration::from_millis(3));
        let backwards = ClockSample {
            sent: start + Duration::from_millis(1),
            device: Timestamp::from_millis(5),
            received: start,
        };
        assert_eq!(backwards.round_trip(), Duration::ZERO);
    }

    #[test]
    fn the_best_sample_is_the_narrowest_since_the_last_take() {
        let best = BestSample::new();
        assert_eq!(best.take(), None);
        let start = Instant::now();
        let wide = sample(start, 10, 8);
        let narrow = sample(start + Duration::from_millis(20), 30, 2);
        let wider = sample(start + Duration::from_millis(40), 50, 4);
        best.offer(wide);
        best.offer(narrow);
        best.offer(wider);
        assert_eq!(best.take(), Some(narrow));
        assert_eq!(best.take(), None);
        best.offer(wider);
        assert_eq!(best.take(), Some(wider));
    }

    #[test]
    fn of_two_samples_as_narrow_the_best_is_the_newer() {
        let best = BestSample::default();
        let start = Instant::now();
        let older = sample(start, 10, 2);
        let newer = sample(start + Duration::from_millis(20), 30, 2);
        best.offer(older);
        best.offer(newer);
        assert_eq!(best.take(), Some(newer));
    }
}

/// The example in the README, compiled and run as a test.
#[doc = include_str!("../README.md")]
#[cfg(doctest)]
pub struct ReadmeDoctests;
