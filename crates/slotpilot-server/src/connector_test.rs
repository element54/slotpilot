//! Testing a connector by hand: an administrator chooses a connector and
//! its settings, connects, and follows a log of what it reports:
//! input changes and, if wanted, the raw bytes on the wire. A controller's
//! outputs can be set directly; an OSRP device's pins are set up as the
//! administrator chooses (at first each as what it can be), and the
//! connection is opened again for each change. The simulator's passes and
//! chaos buttons can be pressed.
//!
//! A test of a hardware controller takes the device: the service's own
//! connections that may be to it are suspended
//! ([`Links::suspend_matching`]: the same port, USB box, uid or address)
//! until the test ends, while the other devices of the track stay
//! connected; a simulator test takes none. The OSRP devices page lets go
//! of the device too ([`FoundDevices::take_for_test`]).
//! A test nobody looks at any more ends by itself.
//!
//! Reading the pins of a device ([`ConnectorTest::read_pins`]) takes it in
//! the same way, only for as long as the device is asked.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use slotpilot_cc::{Connection, Controller, ControllerInfo, TrackEvent};
use slotpilot_cc_bepfe::{Bepfe, BepfeController, Notice};
use slotpilot_cc_carrera_cu::CuController;
use slotpilot_cc_cockpitxp::{
    due::{CockpitXpDue, CockpitXpDueController},
    usbbox::{CockpitXpUsbBox, CockpitXpUsbBoxController},
};
use slotpilot_cc_osrp::{Osrp, OsrpController};
use slotpilot_cc_rpigpio::{RpiGpio, RpiGpioController};
use slotpilot_cc_sim::{SIMULATOR_LANES, SimOptions, Simulator};
use slotpilot_cc_wiring::{InputEvent, Inputs, PinMode, PinSetup, Pull, Traffic, WiringConfig};
use slotpilot_core::{CondvarExt, LockExt};

use slotpilot_core::time::saturating_millis;
use slotpilot_store::{ControllerChoice, ControllerKind, SimulatorOptions};

use crate::app::{IoDto, PinNameDto};
use crate::bytes::spaced_hex;
use crate::connector::{Attach, Device, Failure, Link, Links, OsrpBluetooth, OsrpNetwork};
use crate::describe::{Describer, ReadError, readable_kinds};
use crate::devices::DeviceId;
use crate::openapi::TrackControllerFormat;
use crate::osrp_devices::{FoundDevices, TakeError};
use crate::protocol::ControllerError;

/// The most log entries kept; older ones are dropped.
pub const LOG_LIMIT: usize = 5_000;
/// The most entries one status answer carries.
const PAGE_LIMIT: usize = 1_000;
/// The most different messages a connection's log shows of those a
/// Bepfe-Impulselektronik sends and SlotPilot does not know, and of the
/// commands it refuses.
const MESSAGE_LIMIT: usize = 200;
/// How often the test looks for news from the connector.
const POLL: Duration = Duration::from_millis(5);
/// How long to wait before trying a device again that may still be held.
const HELD_PAUSE: Duration = Duration::from_millis(100);

/// How long to wait at most for a hardware controller to close its port.
const CLOSE_WAIT: Duration = Duration::from_secs(2);
/// How long to wait at most for a test to be over: its port closed and
/// the service's connections given back.
const FINISH_WAIT: Duration = Duration::from_secs(5);

/// The most lanes a simulator test may have: as many as the simulator
/// offers.
pub const MAX_SIM_LANES: usize = SIMULATOR_LANES;

/// What to test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestSpec {
    /// A simulator of its own with `lanes`, playing what `options` say.
    Simulator { lanes: usize, options: SimOptions },
    /// A real device instead of the simulator: a Cockpit-XP controller or an
    /// OSRP device.
    Hardware { device: Device },
}

impl TestSpec {
    fn kind(&self) -> ControllerKind {
        match self {
            TestSpec::Simulator { .. } => ControllerKind::Simulator,
            TestSpec::Hardware { device, .. } => device.kind(),
        }
    }

    /// The connection as a track profile's device names it; `None` for an
    /// LED light, which has no test.
    fn connection(&self) -> Option<ControllerChoice> {
        let device = match self {
            TestSpec::Simulator { options, .. } => {
                return Some(ControllerChoice::Simulator(SimulatorOptions {
                    halts: options.halts,
                    own_start_lights: options.own_start_lights,
                }));
            }
            TestSpec::Hardware { device } => device.clone(),
        };
        Some(match device {
            Device::CockpitXpDue(port) => ControllerChoice::CockpitXpDue { port },
            Device::CockpitXpUsbBox(box_number) => ControllerChoice::CockpitXpUsbBox { box_number },
            Device::Osrp(port) => ControllerChoice::OsrpSerial { port },
            Device::OsrpTcp(target) => ControllerChoice::OsrpTcp { target },
            Device::OsrpBle(uid) => ControllerChoice::OsrpBle { uid },
            Device::RpiGpio => ControllerChoice::RpiGpio,
            Device::Adalight(_) => return None,
            Device::CarreraCu(port) => ControllerChoice::CarreraCuSerial { port },
            Device::CarreraCuBle(address) => ControllerChoice::CarreraCuBle { address },
            Device::Bepfe {
                port,
                relays,
                start_light,
            } => ControllerChoice::Bepfe {
                port,
                relays,
                start_light,
            },
        })
    }

    /// The serial port (or a network device's address or uid) or the box
    /// number of a wired controller.
    fn place(&self) -> (Option<String>, Option<u8>) {
        match self {
            TestSpec::Hardware {
                device: Device::OsrpTcp(target),
                ..
            } => (Some(crate::osrp_net::describe(target)), None),
            TestSpec::Hardware {
                device: Device::OsrpBle(uid),
                ..
            } => (Some(format!("uid {uid}")), None),
            TestSpec::Hardware {
                device:
                    Device::CockpitXpDue(port)
                    | Device::Osrp(port)
                    | Device::Adalight(port)
                    | Device::CarreraCu(port)
                    | Device::Bepfe { port, .. },
                ..
            } => (Some(port.clone()), None),
            TestSpec::Hardware {
                device: Device::CarreraCuBle(address),
                ..
            } => (address.clone(), None),
            TestSpec::Hardware {
                device: Device::CockpitXpUsbBox(number),
                ..
            } => (None, *number),
            TestSpec::Hardware {
                device: Device::RpiGpio,
                ..
            } => (None, None),
            TestSpec::Simulator { .. } => (None, None),
        }
    }

    /// The wiring a test of a controller asks for: no lanes, its pins set
    /// up as `pins` says.
    fn config(&self, pins: &PinSetup) -> Option<WiringConfig> {
        let TestSpec::Hardware { .. } = self else {
            return None;
        };
        let mut config = WiringConfig::new(Vec::new());
        config.pin_setup = pins.clone();
        Some(config)
    }
}

/// Whether `device` says where it is: a port or a uid that is not blank,
/// a box number that exists.
fn names_a_place(device: &Device) -> bool {
    match device {
        Device::CockpitXpDue(port) | Device::Osrp(port) | Device::Bepfe { port, .. } => {
            !port.trim().is_empty()
        }
        Device::OsrpTcp(_)
        | Device::Adalight(_)
        | Device::CarreraCu(_)
        | Device::CarreraCuBle(_)
        | Device::RpiGpio => true,
        Device::OsrpBle(uid) => !uid.trim().is_empty(),
        Device::CockpitXpUsbBox(number) => *number != Some(0),
    }
}

/// Whether opening a device failed as it does while the service's own
/// connection still holds it, so that trying again may help.
fn may_be_held(error: ControllerError) -> bool {
    matches!(
        error,
        ControllerError::Port | ControllerError::Io | ControllerError::GpioInUse
    )
}

/// Why a test cannot be started or used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestError {
    /// A test runs already.
    Running,
    /// No test runs.
    NotRunning,
    /// The connector cannot do this, e.g. set outputs on the simulator.
    Unsupported,
    /// The settings make no sense, e.g. no lanes.
    Invalid,
    /// A firmware update runs, which a test would cut off.
    UpdateRunning,
    /// The OSRP devices page is still doing something with a device.
    DeviceBusy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TestState {
    /// No test has run yet.
    Idle,
    Connecting,
    Connected,
    /// The connector could not be opened.
    Failed,
    /// The connection broke.
    Lost,
    Stopped,
}

impl TestState {
    fn active(self) -> bool {
        matches!(self, TestState::Connecting | TestState::Connected)
    }
}

/// An input at a level: `high` or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct PinLevel {
    pub input: u8,
    pub high: bool,
}

/// What the log says; times `at_ms` are on the controller clock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogItem {
    /// `box_number` is the one asked for, if any.
    Connecting {
        controller: ControllerKind,
        #[schema(required = true)]
        port: Option<String>,
        #[schema(required = true)]
        box_number: Option<u8>,
    },
    /// `box_number` is the USB box's own.
    Connected {
        inputs: usize,
        outputs: usize,
        #[schema(required = true)]
        box_number: Option<u8>,
    },
    Failed {
        error: ControllerError,
        #[schema(required = true)]
        detail: Option<String>,
    },
    /// `detail` says why, in the connector's words.
    Lost {
        #[schema(required = true)]
        detail: Option<String>,
    },
    /// Ended by the administrator, or `idle` because nobody looked.
    Stopped {
        idle: bool,
    },
    /// A car of `lane` (counting from 0) reached the sensor of the
    /// simulator.
    Pass {
        lane: usize,
        at_ms: u64,
    },
    /// It left the sensor again.
    Leave {
        lane: usize,
        at_ms: u64,
    },
    /// The chaos button of `lane` (counting from 0) pressed on the
    /// simulator.
    Chaos {
        lane: usize,
        at_ms: u64,
    },
    Inputs {
        changed: Vec<PinLevel>,
        at_ms: u64,
    },
    /// The controller's buffer overflowed.
    EventsLost {
        count: u8,
    },
    Sent {
        hex: String,
    },
    Received {
        hex: String,
    },
    /// Outputs set directly, or handed back (`None`).
    Outputs {
        #[schema(required = true)]
        outputs: Option<Vec<bool>>,
    },
    /// The pins were set up anew; the connection opens again.
    PinsChanged,
    /// A Control Unit's car of `lane` (counting from 0) passed timing
    /// point `sector` (counting from 1): a check lane.
    Sector {
        lane: usize,
        sector: usize,
        at_ms: u64,
    },
    /// The controller's start key was pressed at the track.
    Key {
        at_ms: u64,
    },
    /// The controller's own start lights count down with `red` reds on.
    StartLights {
        red: u8,
        at_ms: u64,
    },
    /// The controller's own start lights went out.
    LightsOut {
        at_ms: u64,
    },
    /// The controller's own start lights caught a car moving early.
    FalseStart {
        at_ms: u64,
    },
    /// Where the controller's fuel mode switch stands, and whether a pit
    /// lane adapter is connected.
    FuelMode {
        mode: crate::protocol::FuelModeDto,
        pit_lane: bool,
    },
    /// The fuel of the car of `lane`, 0 to 15.
    Fuel {
        lane: usize,
        level: u8,
    },
    /// The car of `lane` entered or left the pit lane.
    PitLane {
        lane: usize,
        in_pit: bool,
    },
    /// The controller sent a message SlotPilot does not know: `text` is all
    /// of it, with bytes that are no plain text escaped as in `\\x1b`. The
    /// same one is logged once per connection.
    UnknownMessage {
        text: String,
    },
    /// The controller refused a command, one of `sent`, the last ones sent
    /// to it (escaped likewise, and logged once per connection).
    Refused {
        sent: String,
    },
    /// Many different unknown messages and refused commands came: no more
    /// of them are logged on this connection.
    MessagesDropped,
    /// What the controller says of its own chaos button changed; the
    /// service does not evaluate it.
    BoxChaos {
        from: u8,
        to: u8,
    },
    /// The controller's bridge was switched on, so that the track has power
    /// whatever its relays do, or off.
    Bridge {
        on: bool,
    },
}

/// What a pin is set up as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = TestPinMode)]
pub enum PinModeDto {
    /// Not set up.
    Off,
    Input,
    Output,
}

/// The pull resistor of an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = TestPinPull)]
pub enum PullDto {
    None,
    Up,
    Down,
}

/// A pin of the device under test: what it can be and what it is set up
/// as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct TestPin {
    pub number: u8,
    pub label: String,
    /// It can be an input, or an output.
    pub input: bool,
    pub output: bool,
    /// As an input, it can be pulled up, or down.
    pub pull_up: bool,
    pub pull_down: bool,
    pub mode: PinModeDto,
    /// `none` unless it is an input.
    pub pull: PullDto,
}

/// How a pin is to be set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = TestPinChoice)]
pub struct PinChoice {
    pub number: u8,
    pub mode: PinModeDto,
    /// For an input; `none` if left out.
    #[serde(default = "no_pull")]
    pub pull: PullDto,
}

fn no_pull() -> PullDto {
    PullDto::None
}

impl From<PullDto> for Pull {
    fn from(pull: PullDto) -> Pull {
        match pull {
            PullDto::None => Pull::None,
            PullDto::Up => Pull::Up,
            PullDto::Down => Pull::Down,
        }
    }
}

impl From<Pull> for PullDto {
    fn from(pull: Pull) -> PullDto {
        match pull {
            Pull::None => PullDto::None,
            Pull::Up => PullDto::Up,
            Pull::Down => PullDto::Down,
        }
    }
}

impl PinChoice {
    /// The pin's mode, if `pin` can be set up so.
    fn mode_for(self, pin: &slotpilot_cc::PinName) -> Option<PinMode> {
        match (self.mode, self.pull) {
            (PinModeDto::Off, _) => Some(PinMode::Off),
            (PinModeDto::Output, _) => pin.output.then_some(PinMode::Output),
            (PinModeDto::Input, pull) => {
                let pulled = match pull {
                    PullDto::None => true,
                    PullDto::Up => pin.pull_up,
                    PullDto::Down => pin.pull_down,
                };
                (pin.input && pulled).then_some(PinMode::Input(pull.into()))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct LogEntry {
    /// Counts all entries of all tests.
    pub seq: u64,
    /// Host time since the test started, for reading the log only.
    pub since_start_ms: u64,
    #[serde(flatten)]
    pub item: LogItem,
}

/// How a test stands, with the log entries asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct TestStatus {
    /// The track profile's device under test, as the start named it.
    #[schema(required = true)]
    pub device: Option<DeviceId>,
    #[schema(required = true)]
    pub kind: Option<ControllerKind>,
    /// The connection the test was started with, as a track profile's
    /// device names it: what is the default there is missing. `null`
    /// before the first test.
    #[schema(required = true, value_type = Option<TrackControllerFormat>)]
    pub connection: Option<ControllerChoice>,
    /// The serial port, or where a device on the network is.
    #[schema(required = true)]
    pub port: Option<String>,
    #[schema(required = true)]
    pub box_number: Option<u8>,
    pub state: TestState,
    /// The simulator's lanes; 0 for a controller.
    pub lanes: usize,
    #[schema(required = true)]
    pub io: Option<IoDto>,
    /// The pins the controller names, once connected; empty if it names
    /// none.
    pub pins: Vec<PinNameDto>,
    /// Every pin of a device whose pins the test sets up (an OSRP device
    /// or the Raspberry Pi's own pins), once connected; empty for the Cockpit-XP controllers, whose pins are what
    /// they are, and the simulator.
    pub pin_setup: Vec<TestPin>,
    /// Whether the outputs are set directly.
    pub direct_outputs: bool,
    #[schema(required = true)]
    pub clock_ms: Option<u64>,
    /// Whether raw bytes are logged.
    pub raw: bool,
    pub entries: Vec<LogEntry>,
    /// The `seq` to ask for next.
    pub next: u64,
}

/// A hardware controller with the controls a test needs.
#[derive(Clone)]
pub enum Hardware {
    CockpitXpDue(Arc<CockpitXpDueController>),
    CockpitXpUsbBox(Arc<CockpitXpUsbBoxController>),
    Osrp(Arc<OsrpController>),
    RpiGpio(Arc<RpiGpioController>),
    /// A Carrera Control Unit: no pins, its events and bytes logged.
    ControlUnit(Arc<CuController>),
    /// A Bepfe-Impulselektronik: an input is active for a moment at each
    /// pass.
    Bepfe(Arc<BepfeController>),
}

impl Hardware {
    fn input_count(&self) -> u8 {
        match self {
            Hardware::CockpitXpDue(due) => due.board().inputs(),
            Hardware::CockpitXpUsbBox(usb_box) => usb_box.identity().kind.inputs(),
            Hardware::Osrp(device) => pin_count(device.info().inputs),
            Hardware::RpiGpio(gpio) => pin_count(gpio.info().inputs),
            Hardware::Bepfe(device) => bepfe_count(device.info().inputs),
            Hardware::ControlUnit(_) => 0,
        }
    }

    /// Whether it has an input of this number: up to its inputs, unless it
    /// leaves some out.
    fn has_input(&self, number: u8) -> bool {
        match self {
            Hardware::CockpitXpDue(due) => due.board().has_input(number),
            _ => (1..=self.input_count()).contains(&number),
        }
    }

    fn output_count(&self) -> u8 {
        match self {
            Hardware::CockpitXpDue(due) => due.board().outputs(),
            Hardware::CockpitXpUsbBox(usb_box) => usb_box.identity().kind.outputs(),
            // As its `io` gives them: up to the highest output pin.
            Hardware::Osrp(device) => pin_count(device.info().outputs),
            Hardware::RpiGpio(gpio) => pin_count(gpio.info().outputs),
            Hardware::Bepfe(device) => bepfe_count(device.info().outputs),
            Hardware::ControlUnit(_) => 0,
        }
    }

    fn inputs(&self) -> Inputs {
        match self {
            Hardware::CockpitXpDue(due) => Inputs::from(due.inputs()),
            Hardware::CockpitXpUsbBox(usb_box) => Inputs::from(usb_box.inputs()),
            Hardware::Osrp(device) => device.inputs(),
            Hardware::RpiGpio(gpio) => gpio.inputs(),
            Hardware::ControlUnit(_) | Hardware::Bepfe(_) => 0,
        }
    }

    /// Why the connection ended, once it has.
    fn ended(&self) -> Option<String> {
        match self {
            Hardware::CockpitXpDue(due) => due.ended(),
            Hardware::CockpitXpUsbBox(usb_box) => usb_box.ended(),
            Hardware::Osrp(device) => device.ended(),
            Hardware::RpiGpio(gpio) => gpio.ended(),
            Hardware::ControlUnit(cu) => cu.ended(),
            Hardware::Bepfe(device) => device.ended(),
        }
        .map(|ended| ended.to_string())
    }

    /// Sets every output directly (`outputs[n - 1]` for output `n`, high)
    /// or hands them back (`None`). Where the test sets up the pins, only
    /// those that are outputs can be set; switching another one on is
    /// `Unsupported`.
    fn set_outputs(&self, outputs: Option<&[bool]>) -> Result<(), TestError> {
        let mask = || {
            outputs.map(|outputs| {
                outputs
                    .iter()
                    .enumerate()
                    .filter(|(_, high)| **high)
                    .fold(0u16, |mask, (bit, _)| mask | 1 << bit)
            })
        };
        match self {
            Hardware::CockpitXpDue(due) => due.set_outputs(mask()),
            Hardware::CockpitXpUsbBox(usb_box) => usb_box.set_outputs(mask()),
            Hardware::Bepfe(device) => device.set_outputs(mask()),
            Hardware::Osrp(device) => {
                let levels = outputs.map(|outputs| pin_levels(device.setup(), outputs));
                device.set_outputs(levels.transpose()?);
            }
            Hardware::RpiGpio(gpio) => {
                let levels = outputs.map(|outputs| pin_levels(gpio.setup(), outputs));
                let levels = levels.transpose()?;
                gpio.set_outputs(levels.map(|levels| levels.into_iter().collect()));
            }
            Hardware::ControlUnit(_) if outputs.is_some() => return Err(TestError::Unsupported),
            Hardware::ControlUnit(_) => {}
        }
        Ok(())
    }

    /// What each pin is set up as; `None` for the Cockpit-XP controllers and
    /// the Bepfe-Impulselektronik, whose pins are what they are.
    fn setup(&self) -> Option<&BTreeMap<u8, PinMode>> {
        match self {
            Hardware::CockpitXpDue(_)
            | Hardware::CockpitXpUsbBox(_)
            | Hardware::ControlUnit(_)
            | Hardware::Bepfe(_) => None,
            Hardware::Osrp(device) => Some(device.setup()),
            Hardware::RpiGpio(gpio) => Some(gpio.setup()),
        }
    }

    /// Each pin with what it can be and is set up as; empty for the Cockpit-XP
    /// controllers.
    fn pin_setup(&self) -> Vec<TestPin> {
        let Some(setup) = self.setup() else {
            return Vec::new();
        };
        self.controller()
            .info()
            .pins
            .into_iter()
            .map(|pin| {
                let (mode, pull) = match setup.get(&pin.number) {
                    Some(PinMode::Input(pull)) => (PinModeDto::Input, (*pull).into()),
                    Some(PinMode::Output) => (PinModeDto::Output, PullDto::None),
                    Some(PinMode::Off) | None => (PinModeDto::Off, PullDto::None),
                };
                TestPin {
                    number: pin.number,
                    label: pin.label,
                    input: pin.input,
                    output: pin.output,
                    pull_up: pin.pull_up,
                    pull_down: pin.pull_down,
                    mode,
                    pull,
                }
            })
            .collect()
    }

    /// The box number of a USB box; 1 if its firmware does not know it.
    fn box_number(&self) -> Option<u8> {
        match self {
            Hardware::CockpitXpDue(_)
            | Hardware::Osrp(_)
            | Hardware::RpiGpio(_)
            | Hardware::ControlUnit(_)
            | Hardware::Bepfe(_) => None,
            Hardware::CockpitXpUsbBox(usb_box) => Some(usb_box.identity().box_number.unwrap_or(1)),
        }
    }

    fn controller(&self) -> Arc<dyn Controller> {
        match self {
            Hardware::CockpitXpDue(due) => due.clone(),
            Hardware::CockpitXpUsbBox(usb_box) => usb_box.clone(),
            Hardware::Osrp(device) => device.clone(),
            Hardware::RpiGpio(gpio) => gpio.clone(),
            Hardware::ControlUnit(cu) => cu.clone(),
            Hardware::Bepfe(device) => device.clone(),
        }
    }
}

/// The level of every pin `setup` makes an output, as `outputs` says
/// (`outputs[n - 1]` for pin `n`); `Unsupported` if another one is to be
/// high.
fn pin_levels(
    setup: &BTreeMap<u8, PinMode>,
    outputs: &[bool],
) -> Result<Vec<(u8, bool)>, TestError> {
    let high = |pin: u8| outputs.get(usize::from(pin) - 1) == Some(&true);
    let levels: Vec<(u8, bool)> = setup
        .iter()
        .filter(|(_, mode)| **mode == PinMode::Output)
        .map(|(&pin, _)| (pin, high(pin)))
        .collect();
    let set = levels.iter().filter(|(_, high)| *high).count();
    if set < outputs.iter().filter(|high| **high).count() {
        return Err(TestError::Unsupported);
    }
    Ok(levels)
}

/// A pin count as the controller info gives it, at most 128.
fn pin_count(count: Option<usize>) -> u8 {
    count.map_or(0, |count| u8::try_from(count.min(128)).unwrap_or(128))
}

/// A pin count of a Bepfe-Impulselektronik; one that does not say has the
/// most there are, as its connector takes it.
fn bepfe_count(count: Option<usize>) -> u8 {
    count.map_or(slotpilot_cc_bepfe::MAX_PINS, |count| pin_count(Some(count)))
}

impl From<Osrp> for Opened {
    fn from(device: Osrp) -> Opened {
        Opened {
            connection: device.connection,
            hardware: Hardware::Osrp(device.controller),
            inputs: device.inputs,
            notices: None,
        }
    }
}

/// A hardware controller opened for a test.
pub struct Opened {
    pub connection: Connection,
    pub hardware: Hardware,
    /// Everything else the controller reports.
    pub inputs: Receiver<InputEvent>,
    /// What a Bepfe-Impulselektronik says besides.
    pub notices: Option<Receiver<Notice>>,
}

/// Turns what a Bepfe-Impulselektronik says besides into log entries, for
/// a user to send in: each different message once, [`MESSAGE_LIMIT`] at
/// most.
#[derive(Default)]
struct Messages {
    seen: HashSet<Notice>,
}

impl Messages {
    fn item(&mut self, notice: Notice) -> Option<LogItem> {
        let escaped = |bytes: &[u8]| bytes.escape_ascii().to_string();
        let item = match &notice {
            Notice::Bridged(on) => return Some(LogItem::Bridge { on: *on }),
            Notice::Chaos { from, to } => {
                return Some(LogItem::BoxChaos {
                    from: *from,
                    to: *to,
                });
            }
            Notice::Unknown(text) => LogItem::UnknownMessage {
                text: escaped(text),
            },
            Notice::Refused(sent) => LogItem::Refused {
                sent: escaped(sent),
            },
        };
        if self.seen.len() > MESSAGE_LIMIT || !self.seen.insert(notice) {
            return None;
        }
        Some(if self.seen.len() > MESSAGE_LIMIT {
            LogItem::MessagesDropped
        } else {
            item
        })
    }
}

impl From<RpiGpio> for Opened {
    fn from(gpio: RpiGpio) -> Opened {
        Opened {
            connection: gpio.connection,
            hardware: Hardware::RpiGpio(gpio.controller),
            inputs: gpio.inputs,
            notices: None,
        }
    }
}

impl From<CockpitXpDue> for Opened {
    fn from(cockpitxp: CockpitXpDue) -> Opened {
        Opened {
            connection: cockpitxp.connection,
            hardware: Hardware::CockpitXpDue(cockpitxp.controller),
            inputs: cockpitxp.inputs,
            notices: None,
        }
    }
}

impl From<slotpilot_cc_carrera_cu::Cu> for Opened {
    /// A Control Unit reports no inputs of its own: its track events are
    /// logged instead.
    fn from(cu: slotpilot_cc_carrera_cu::Cu) -> Opened {
        Opened {
            connection: cu.connection,
            hardware: Hardware::ControlUnit(cu.controller),
            inputs: std::sync::mpsc::channel().1,
            notices: None,
        }
    }
}

impl From<Bepfe> for Opened {
    fn from(device: Bepfe) -> Opened {
        Opened {
            connection: device.connection,
            hardware: Hardware::Bepfe(device.controller),
            inputs: device.inputs,
            notices: Some(device.notices),
        }
    }
}

impl From<CockpitXpUsbBox> for Opened {
    fn from(usb_box: CockpitXpUsbBox) -> Opened {
        Opened {
            connection: usb_box.connection,
            hardware: Hardware::CockpitXpUsbBox(usb_box.controller),
            inputs: usb_box.inputs,
            notices: None,
        }
    }
}

/// Opens a hardware controller with a sink for every byte.
pub type TestOpener = Arc<
    dyn Fn(&Device, WiringConfig, Box<dyn FnMut(Traffic) + Send>) -> Result<Opened, Failure>
        + Send
        + Sync,
>;

/// The opener for real hardware.
pub fn hardware_test_opener(
    network: OsrpNetwork,
    bluetooth: OsrpBluetooth,
    cu_bluetooth: crate::carrera_cu::CuBluetooth,
) -> TestOpener {
    use slotpilot_cc_cockpitxp::{due, usbbox};
    use slotpilot_cc_wiring::Tap;
    Arc::new(move |device, config, sink| match device {
        Device::OsrpBle(uid) => {
            crate::connector::open_osrp_ble(&bluetooth, uid, config, |stream| {
                Tap::new(stream, crate::controller_log::redact_osrp_sets(sink))
            })
            .map(Opened::from)
        }
        Device::OsrpTcp(target) => {
            crate::connector::open_osrp_tcp(&network, target, config, |stream| {
                Tap::new(stream, crate::controller_log::redact_osrp_sets(sink))
            })
            .map(|(device, _)| Opened::from(device))
        }
        Device::CockpitXpDue(path) => due::open_port(path)
            .and_then(|port| {
                due::start_at(path, Tap::new(port, sink), config, due::Timing::default())
            })
            .map(Opened::from)
            .map_err(Failure::from),
        Device::CockpitXpUsbBox(number) => {
            usbbox::open_with(*number, config, |transport| Tap::new(transport, sink))
                .map(Opened::from)
                .map_err(Failure::from)
        }
        Device::Osrp(port) => slotpilot_cc_osrp::open_port(port)
            .and_then(|port| {
                slotpilot_cc_osrp::start(
                    Tap::new(port, crate::controller_log::redact_osrp_sets(sink)),
                    config,
                    slotpilot_cc_osrp::Options::default()
                        .over(slotpilot_cc_osrp::Transport::Serial),
                )
            })
            .map(Opened::from)
            .map_err(Failure::from),
        // Nothing goes over a wire here, so there are no bytes to log.
        Device::RpiGpio => slotpilot_cc_rpigpio::open(config)
            .map(Opened::from)
            .map_err(Failure::from),
        Device::CarreraCu(path) => slotpilot_cc_carrera_cu::serial::open_port(path)
            .and_then(|port| {
                slotpilot_cc_carrera_cu::serial::start_at(
                    path,
                    Tap::new(port, sink),
                    slotpilot_cc_carrera_cu::Timing::default(),
                )
            })
            .map(Opened::from)
            .map_err(Failure::from),
        // The radio's frames are not tapped: Bluetooth LE carries them
        // whole, and its link is shared with the race.
        Device::CarreraCuBle(address) => cu_bluetooth.open(address.as_deref()).map(Opened::from),
        Device::Bepfe {
            port: path,
            relays,
            start_light,
        } => slotpilot_cc_bepfe::open_port(path)
            .and_then(|port| {
                let options = crate::connector::bepfe_options(*relays, *start_light);
                slotpilot_cc_bepfe::start_at(path, Tap::new(port, sink), config, options)
            })
            .map(Opened::from)
            .map_err(Failure::from),
        // `start` refuses it.
        Device::Adalight(_) => Err(Failure {
            error: crate::protocol::ControllerError::Wiring,
            detail: None,
        }),
    })
}

/// How long things may take.
#[derive(Debug, Clone, Copy)]
pub struct TestTiming {
    /// A test whose status nobody asked for this long ends by itself.
    pub idle_stop: Duration,
    /// How long to keep trying a device that is still busy, e.g. while
    /// the service's own connection closes.
    pub port_retry: Duration,
}

impl Default for TestTiming {
    fn default() -> Self {
        TestTiming {
            idle_stop: Duration::from_secs(30),
            port_retry: Duration::from_secs(3),
        }
    }
}

struct Inner {
    spec: Option<TestSpec>,
    /// The track profile's device under test, if the page named one.
    device: Option<DeviceId>,
    state: TestState,
    log: VecDeque<LogEntry>,
    next_seq: u64,
    started: Instant,
    last_seen: Instant,
    stop: bool,
    hardware: Option<Hardware>,
    direct_outputs: bool,
    /// How an OSRP device's pins are set up.
    pin_setup: PinSetup,
    /// The pins were chosen anew: the connection opens again.
    reconfigure: bool,
    sim: Option<Simulator>,
    sim_controller: Option<Arc<dyn Controller>>,
    /// The thread of the last test still runs: it may still close the
    /// port and give the service's connections back after its state
    /// says it ended.
    running: bool,
}

impl Inner {
    fn push(&mut self, item: LogItem) {
        let since_start_ms = saturating_millis(self.started.elapsed());
        self.log.push_back(LogEntry {
            seq: self.next_seq,
            since_start_ms,
            item,
        });
        self.next_seq += 1;
        while self.log.len() > LOG_LIMIT {
            self.log.pop_front();
        }
    }
}

/// The connector test of the service: at most one at a time.
#[derive(Clone)]
pub struct ConnectorTest {
    inner: Arc<Mutex<Inner>>,
    /// Told when the thread of a test is over.
    finished: Arc<Condvar>,
    raw: Arc<AtomicBool>,
    links: Links,
    opener: TestOpener,
    timing: TestTiming,
    connected: Option<Seen>,
    /// Asks a device for its pins without a test; without one, no pins
    /// are read.
    describer: Option<Describer>,
    /// The OSRP devices page's connection, which may hold the device.
    page: Option<FoundDevices>,
}

/// Holds the connector test, so that no other begins, and the device it
/// took from the rest of the service. Dropped, it gives both back.
struct Claim {
    test: ConnectorTest,
    /// The OSRP devices page left the device to the test.
    from_page: bool,
    /// The service's own connections that may be to the device.
    suspended: Vec<Link>,
}

impl Claim {
    /// Has the OSRP devices page let go of `device`; refused if it cannot
    /// now.
    fn take_from_page(&mut self, device: &Device) -> Result<(), TestError> {
        if let Some(page) = &self.test.page {
            page.take_for_test(device)
                .map_err(|refused| match refused {
                    TakeError::Updating => TestError::UpdateRunning,
                    TakeError::Working => TestError::DeviceBusy,
                })?;
            self.from_page = true;
        }
        Ok(())
    }

    /// Suspends the service's own connections that may be to `device`.
    fn suspend_links(&mut self, device: &Device) {
        self.suspended = self.test.links.suspend_matching(device);
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        for link in &self.suspended {
            link.suspend(false);
        }
        if let Some(page) = &self.test.page
            && self.from_page
        {
            page.test_over();
        }
        self.test.lock().running = false;
        self.test.finished.notify_all();
    }
}

/// Told what a controller is once a test connected it, or its pins were
/// read, e.g. to keep the names of its pins.
pub type Seen = Arc<dyn Fn(&Device, &ControllerInfo) + Send + Sync>;

impl ConnectorTest {
    pub fn new(links: Links, opener: TestOpener, timing: TestTiming) -> ConnectorTest {
        let now = Instant::now();
        ConnectorTest {
            inner: Arc::new(Mutex::new(Inner {
                spec: None,
                device: None,
                state: TestState::Idle,
                log: VecDeque::new(),
                next_seq: 0,
                started: now,
                last_seen: now,
                stop: false,
                hardware: None,
                direct_outputs: false,
                pin_setup: PinSetup::Every,
                reconfigure: false,
                sim: None,
                sim_controller: None,
                running: false,
            })),
            finished: Arc::new(Condvar::new()),
            raw: Arc::new(AtomicBool::new(false)),
            links,
            opener,
            timing,
            connected: None,
            describer: None,
            page: None,
        }
    }

    /// Has the OSRP devices page's connections (`page`) make way for the
    /// device under test.
    pub fn beside(mut self, page: FoundDevices) -> ConnectorTest {
        self.page = Some(page);
        self
    }

    /// Reads the pins of devices with `describer`.
    pub fn describing(mut self, describer: Describer) -> ConnectorTest {
        self.describer = Some(describer);
        self
    }

    /// Tells `seen` what each controller a test connects, or whose pins
    /// are read, is.
    pub fn on_connected(mut self, seen: Seen) -> ConnectorTest {
        self.connected = Some(seen);
        self
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock_or_recover()
    }

    /// Starts a test of `spec`, logging raw bytes if `raw`; `device` is the
    /// track profile's device it is, if any, only to be shown.
    pub fn start(
        &self,
        spec: TestSpec,
        raw: bool,
        device: Option<DeviceId>,
    ) -> Result<(), TestError> {
        // An LED light's test is the lamps on the track test page.
        if let TestSpec::Hardware {
            device: Device::Adalight(_),
            ..
        } = &spec
        {
            return Err(TestError::Unsupported);
        }
        let valid = match &spec {
            TestSpec::Simulator { lanes, .. } => (1..=MAX_SIM_LANES).contains(lanes),
            TestSpec::Hardware { device } => names_a_place(device),
        };
        if !valid {
            return Err(TestError::Invalid);
        }
        let mut claim = self.claim()?;
        if let TestSpec::Hardware { device } = &spec {
            claim.take_from_page(device)?;
        }
        {
            let mut inner = self.lock();
            let now = Instant::now();
            inner.spec = Some(spec.clone());
            inner.device = device;
            inner.state = TestState::Connecting;
            inner.log.clear();
            inner.started = now;
            inner.last_seen = now;
            inner.stop = false;
            inner.direct_outputs = false;
            inner.pin_setup = PinSetup::Every;
            inner.reconfigure = false;
            let (port, box_number) = spec.place();
            inner.push(LogItem::Connecting {
                controller: spec.kind(),
                port,
                box_number,
            });
        }
        self.raw.store(raw, Ordering::Relaxed);
        // The simulator is there at once, so that its buttons work as
        // soon as the test has started.
        let events = match spec {
            TestSpec::Simulator { lanes, options } => {
                let (sim, connection) = Simulator::new(lanes);
                sim.configure(options);
                let mut inner = self.lock();
                inner.sim = Some(sim);
                inner.sim_controller = Some(connection.controller.clone());
                inner.state = TestState::Connected;
                inner.push(LogItem::Connected {
                    inputs: 0,
                    outputs: 0,
                    box_number: None,
                });
                Some(connection)
            }
            TestSpec::Hardware { .. } => None,
        };
        let test = self.clone();
        thread::Builder::new()
            .name("connector-test".into())
            .spawn(move || {
                match events {
                    Some(connection) => test.run_simulator(&connection),
                    None => test.run_hardware(&spec, &mut claim),
                }
                drop(claim);
            })
            .expect("the connector test thread starts");
        Ok(())
    }

    /// Holds the connector test for one test or one reading of pins;
    /// refused while a test runs.
    fn claim(&self) -> Result<Claim, TestError> {
        let mut inner = self.lock();
        if inner.state.active() {
            return Err(TestError::Running);
        }
        // The last test has ended but may still be giving its device back.
        inner = self.until_finished(inner);
        if inner.running {
            return Err(TestError::Running);
        }
        inner.running = true;
        drop(inner);
        Ok(Claim {
            test: self.clone(),
            from_page: false,
            suspended: Vec::new(),
        })
    }

    /// The kinds of device whose pins [`read_pins`](Self::read_pins) can
    /// read.
    pub fn readable_kinds(&self) -> Vec<ControllerKind> {
        self.describer
            .as_ref()
            .map(readable_kinds)
            .unwrap_or_default()
    }

    /// Asks the device `attach` leads to which inputs and outputs it has,
    /// without connecting it to a track. Like a test it takes the device
    /// from the service's own connections and the OSRP devices page, gives
    /// it back before it returns, and is refused while a test runs; the
    /// last test's log stays. Blocks until the device has answered or is
    /// given up.
    pub fn read_pins(&self, attach: &Attach) -> Result<ControllerInfo, ReadError> {
        let Attach::Device(device) = attach else {
            return Err(TestError::Unsupported.into());
        };
        let unconnected = self.describer.as_ref().map(|describer| describer(attach));
        let Some(unconnected) = unconnected.filter(|device| device.can_describe()) else {
            return Err(TestError::Unsupported.into());
        };
        if !names_a_place(device) {
            return Err(TestError::Invalid.into());
        }
        let mut claim = self.claim()?;
        claim.take_from_page(device)?;
        claim.suspend_links(device);
        let deadline = Instant::now() + self.timing.port_retry;
        let info = loop {
            match unconnected.describe().map_err(ReadError::from) {
                Ok(info) => break info,
                Err(ReadError::Failed(failure))
                    if may_be_held(failure.error) && Instant::now() < deadline =>
                {
                    thread::sleep(HELD_PAUSE);
                }
                Err(error) => return Err(error),
            }
        };
        if let Some(seen) = &self.connected {
            seen(device, &info);
        }
        Ok(info)
    }

    /// Ends the test under way and waits until it is over: its port
    /// closed and the service's connections given back, so that another
    /// test may start at once.
    pub fn stop(&self) -> Result<(), TestError> {
        let mut inner = self.lock();
        if !inner.state.active() {
            return Err(TestError::NotRunning);
        }
        inner.stop = true;
        drop(self.until_finished(inner));
        Ok(())
    }

    /// Waits until the thread of the last test is over, at most
    /// [`FINISH_WAIT`].
    fn until_finished<'a>(&self, mut inner: MutexGuard<'a, Inner>) -> MutexGuard<'a, Inner> {
        let deadline = Instant::now() + FINISH_WAIT;
        while inner.running {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            inner = self.finished.wait_timeout_or_recover(inner, left).0;
        }
        inner
    }

    /// Whether raw bytes are logged from now on.
    pub fn set_raw(&self, raw: bool) {
        self.raw.store(raw, Ordering::Relaxed);
    }

    /// Sets every output of the hardware controller directly (`None`: hands
    /// them back), e.g. to find out where a relay is wired.
    pub fn set_outputs(&self, outputs: Option<Vec<bool>>) -> Result<(), TestError> {
        let mut inner = self.lock();
        let Some(hardware) = inner.hardware.clone() else {
            return Err(if inner.state.active() {
                TestError::Unsupported
            } else {
                TestError::NotRunning
            });
        };
        let count = usize::from(hardware.output_count());
        if count == 0 || outputs.as_ref().is_some_and(|o| o.len() != count) {
            return Err(TestError::Unsupported);
        }
        hardware.set_outputs(outputs.as_deref())?;
        inner.direct_outputs = outputs.is_some();
        inner.push(LogItem::Outputs { outputs });
        Ok(())
    }

    /// Sets up the pins of the device under test as chosen (a pin not
    /// given is off) and opens the connection again with them. `Invalid`
    /// for a pin the device lacks or one it cannot set up so; `Unsupported`
    /// for a controller whose pins are what they are.
    pub fn set_pins(&self, choices: &[PinChoice]) -> Result<(), TestError> {
        let mut inner = self.lock();
        let Some(device) = (inner.hardware.as_ref()).filter(|device| device.setup().is_some())
        else {
            return Err(if inner.state.active() {
                TestError::Unsupported
            } else {
                TestError::NotRunning
            });
        };
        let pins = device.controller().info().pins;
        let mut chosen = BTreeMap::new();
        for choice in choices {
            let pin = pins
                .iter()
                .find(|pin| pin.number == choice.number)
                .ok_or(TestError::Invalid)?;
            let mode = choice.mode_for(pin).ok_or(TestError::Invalid)?;
            if chosen.insert(choice.number, mode).is_some() {
                return Err(TestError::Invalid);
            }
        }
        chosen.retain(|_, mode| *mode != PinMode::Off);
        inner.pin_setup = PinSetup::Chosen(chosen);
        inner.reconfigure = true;
        inner.push(LogItem::PinsChanged);
        Ok(())
    }

    /// Presses something on the simulator under test: a pass, a car
    /// leaving the sensor, or a chaos button.
    pub fn simulate(&self, action: SimAction, lane: usize) -> Result<(), TestError> {
        let inner = self.lock();
        let Some(sim) = &inner.sim else {
            return Err(if inner.state.active() {
                TestError::Unsupported
            } else {
                TestError::NotRunning
            });
        };
        let result = match action {
            SimAction::Pass => sim.pass(lane),
            SimAction::Leave => sim.leave(lane),
            SimAction::Chaos => sim.chaos(Some(lane)),
        };
        result.map_err(|_| TestError::Invalid)
    }

    /// How the test stands, with the log entries from `after` on.
    pub fn status(&self, after: u64) -> TestStatus {
        let mut inner = self.lock();
        inner.last_seen = Instant::now();
        let entries: Vec<_> = inner
            .log
            .iter()
            .filter(|entry| entry.seq >= after)
            .take(PAGE_LIMIT)
            .cloned()
            .collect();
        let next = entries
            .last()
            .map_or(after.min(inner.next_seq), |entry| entry.seq + 1);
        let (kind, (port, box_number), lanes) = match &inner.spec {
            None => (None, (None, None), 0),
            Some(spec @ TestSpec::Simulator { lanes, .. }) => {
                (Some(spec.kind()), spec.place(), *lanes)
            }
            Some(spec @ TestSpec::Hardware { .. }) => (Some(spec.kind()), spec.place(), 0),
        };
        let controller: Option<Arc<dyn Controller>> = match &inner.hardware {
            Some(hardware) => Some(hardware.controller()),
            None => inner.sim_controller.clone(),
        };
        let connected = inner.state == TestState::Connected;
        // Without a number asked for, the box's own once connected.
        let found_box = inner
            .hardware
            .as_ref()
            .filter(|_| connected)
            .and_then(Hardware::box_number);
        TestStatus {
            device: inner.device,
            kind,
            connection: inner.spec.as_ref().and_then(TestSpec::connection),
            port,
            box_number: box_number.or(found_box),
            state: inner.state,
            lanes,
            io: controller
                .as_ref()
                .filter(|_| connected)
                .and_then(|controller| controller.io())
                .map(|io| IoDto {
                    inputs: io.inputs,
                    outputs: io.outputs,
                }),
            pins: controller
                .as_ref()
                .filter(|_| connected)
                .map(|controller| {
                    controller
                        .info()
                        .pins
                        .into_iter()
                        .map(PinNameDto::from)
                        .collect()
                })
                .unwrap_or_default(),
            pin_setup: inner
                .hardware
                .as_ref()
                .filter(|_| connected)
                .map(Hardware::pin_setup)
                .unwrap_or_default(),
            direct_outputs: inner.direct_outputs,
            clock_ms: controller
                .filter(|_| connected)
                .map(|controller| controller.now().as_millis()),
            raw: self.raw.load(Ordering::Relaxed),
            entries,
            next,
        }
    }

    fn log(&self, item: LogItem) {
        self.lock().push(item);
    }

    /// Whether the test should end, and why: stopped by the administrator
    /// (`Some(false)`) or nobody looked (`Some(true)`).
    fn should_stop(&self) -> Option<bool> {
        let inner = self.lock();
        if inner.stop {
            Some(false)
        } else if inner.last_seen.elapsed() > self.timing.idle_stop {
            Some(true)
        } else {
            None
        }
    }

    fn end(&self, state: TestState, item: LogItem) {
        let mut inner = self.lock();
        inner.state = state;
        inner.hardware = None;
        inner.sim = None;
        inner.sim_controller = None;
        inner.direct_outputs = false;
        inner.push(item);
    }

    fn run_simulator(&self, connection: &Connection) {
        loop {
            if let Some(idle) = self.should_stop() {
                self.end(TestState::Stopped, LogItem::Stopped { idle });
                return;
            }
            while let Ok(event) = connection.events.try_recv() {
                if let Some(item) = track_item(event) {
                    self.log(item);
                }
            }
            thread::sleep(POLL);
        }
    }

    /// Tests a hardware controller, with the service's own connections
    /// that may be to it suspended meanwhile. An OSRP device allows one
    /// session at a time, so its links are suspended as a Cockpit-XP
    /// controller's port is.
    fn run_hardware(&self, spec: &TestSpec, claim: &mut Claim) {
        let TestSpec::Hardware { device } = spec else {
            return;
        };
        claim.suspend_links(device);
        loop {
            let pins = self.lock().pin_setup.clone();
            let Some(config) = spec.config(&pins) else {
                break;
            };
            if !self.hardware_on(device, config) {
                break;
            }
            let (port, box_number) = spec.place();
            self.lock().push(LogItem::Connecting {
                controller: spec.kind(),
                port,
                box_number,
            });
        }
    }

    /// Tests the controller until the test ends (`false`) or its pins are
    /// chosen anew (`true`: open it again).
    fn hardware_on(&self, device: &Device, config: WiringConfig) -> bool {
        let deadline = Instant::now() + self.timing.port_retry;
        let opened = loop {
            let test = self.clone();
            let sink = Box::new(move |traffic: Traffic| {
                if !test.raw.load(Ordering::Relaxed) {
                    return;
                }
                let mut inner = test.lock();
                // Not after the end, while the port closes.
                if inner.state.active() {
                    inner.push(match traffic {
                        Traffic::Sent(bytes) => LogItem::Sent {
                            hex: spaced_hex(&bytes),
                        },
                        Traffic::Received(bytes) => LogItem::Received {
                            hex: spaced_hex(&bytes),
                        },
                    });
                }
            });
            match (self.opener)(device, config.clone(), sink) {
                Ok(opened) => break opened,
                // The service's own connection may still hold the device.
                Err(failure)
                    if may_be_held(failure.error)
                        && Instant::now() < deadline
                        && self.should_stop().is_none() =>
                {
                    thread::sleep(HELD_PAUSE);
                }
                Err(failure) => {
                    self.end(
                        TestState::Failed,
                        LogItem::Failed {
                            error: failure.error,
                            detail: failure.detail,
                        },
                    );
                    return false;
                }
            }
        };
        let mut inputs = opened.hardware.inputs();
        if let Some(seen) = &self.connected {
            seen(device, &opened.hardware.controller().info());
        }
        if let (Hardware::Osrp(osrp), Some(page)) = (&opened.hardware, &self.page) {
            page.tested_uid(&osrp.hello().uid);
        }
        {
            let mut inner = self.lock();
            inner.hardware = Some(opened.hardware.clone());
            inner.state = TestState::Connected;
            inner.push(LogItem::Connected {
                inputs: usize::from(opened.hardware.input_count()),
                outputs: usize::from(opened.hardware.output_count()),
                box_number: opened.hardware.box_number(),
            });
        }
        let Opened {
            connection: Connection { controller, events },
            hardware,
            inputs: extra,
            notices,
        } = opened;
        let mut messages = Messages::default();
        let ended = loop {
            if let Some(idle) = self.should_stop() {
                break Some((TestState::Stopped, LogItem::Stopped { idle }));
            }
            if self.lock().reconfigure {
                break None;
            }
            let mut lost = false;
            loop {
                match events.try_recv() {
                    // The test wires no lanes, chaos or start buttons, so
                    // only a controller that times its lanes itself (a
                    // Control Unit) has track events to log.
                    Ok(event) => {
                        if let Some(item) = controller_item(event) {
                            self.log(item);
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        lost = true;
                        break;
                    }
                }
            }
            while let Ok(event) = extra.try_recv() {
                if let Some(item) =
                    hardware_item(event, &mut inputs, |number| hardware.has_input(number))
                {
                    self.log(item);
                }
            }
            while let Some(notice) = notices.as_ref().and_then(|all| all.try_recv().ok()) {
                if let Some(item) = messages.item(notice) {
                    self.log(item);
                }
            }
            if lost {
                let detail = hardware.ended();
                break Some((TestState::Lost, LogItem::Lost { detail }));
            }
            thread::sleep(POLL);
        };
        let again = match ended {
            Some((state, item)) => {
                self.end(state, item);
                false
            }
            None => {
                let mut inner = self.lock();
                inner.reconfigure = false;
                inner.hardware = None;
                inner.direct_outputs = false;
                inner.state = TestState::Connecting;
                true
            }
        };
        // Without a controller handle left, the connection closes the
        // port and then its event stream; only then may the service open
        // the port again.
        drop((controller, hardware));
        let deadline = Instant::now() + CLOSE_WAIT;
        while Instant::now() < deadline {
            match events.recv_timeout(POLL) {
                Err(RecvTimeoutError::Disconnected) => break,
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            }
        }
        again
    }
}

/// What can be pressed on the simulator under test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SimAction {
    Pass,
    Leave,
    Chaos,
}

/// The log entry for a track event of a controller under test that times
/// its lanes itself (a Control Unit): passes (a leave comes with each, so
/// it is left out), timing points, its start key, start lights and fuel.
fn controller_item(event: TrackEvent) -> Option<LogItem> {
    Some(match event {
        TrackEvent::Pass { lane, at } => LogItem::Pass {
            lane,
            at_ms: at.as_millis(),
        },
        TrackEvent::Sector { lane, sector, at } => LogItem::Sector {
            lane,
            sector,
            at_ms: at.as_millis(),
        },
        TrackEvent::Key { at, .. } => LogItem::Key {
            at_ms: at.as_millis(),
        },
        TrackEvent::StartLights { red, at } => LogItem::StartLights {
            red,
            at_ms: at.as_millis(),
        },
        TrackEvent::LightsOut { at } => LogItem::LightsOut {
            at_ms: at.as_millis(),
        },
        TrackEvent::FalseStart { at, .. } => LogItem::FalseStart {
            at_ms: at.as_millis(),
        },
        TrackEvent::FuelMode { mode, pit_lane, .. } => LogItem::FuelMode {
            mode: mode.into(),
            pit_lane,
        },
        TrackEvent::Fuel { lane, level, .. } => LogItem::Fuel { lane, level },
        TrackEvent::PitLane { lane, in_pit, .. } => LogItem::PitLane { lane, in_pit },
        TrackEvent::Leave { .. }
        | TrackEvent::Chaos { .. }
        | TrackEvent::ChaosSwitch { .. }
        | TrackEvent::StartButton { .. }
        | TrackEvent::Ready { .. }
        | TrackEvent::SpeedTrap { .. }
        | TrackEvent::RefuelEnter { .. }
        | TrackEvent::RefuelExit { .. } => return None,
    })
}

/// The log entry for a track event of the simulator under test; none for
/// refuel points, timing points, speed traps, start lights of its own,
/// chaos without a lane, start and ready buttons, which the test does not
/// simulate.
fn track_item(event: TrackEvent) -> Option<LogItem> {
    Some(match event {
        TrackEvent::Pass { lane, at } => LogItem::Pass {
            lane,
            at_ms: at.as_millis(),
        },
        TrackEvent::Leave { lane, at } => LogItem::Leave {
            lane,
            at_ms: at.as_millis(),
        },
        TrackEvent::Chaos { lanes, at } => LogItem::Chaos {
            lane: lanes.first()?,
            at_ms: at.as_millis(),
        },
        TrackEvent::Sector { .. }
        | TrackEvent::SpeedTrap { .. }
        | TrackEvent::StartLights { .. }
        | TrackEvent::LightsOut { .. }
        | TrackEvent::FalseStart { .. }
        | TrackEvent::RefuelEnter { .. }
        | TrackEvent::RefuelExit { .. }
        | TrackEvent::ChaosSwitch { .. }
        | TrackEvent::StartButton { .. }
        | TrackEvent::Ready { .. }
        | TrackEvent::Key { .. }
        | TrackEvent::FuelMode { .. }
        | TrackEvent::Fuel { .. }
        | TrackEvent::PitLane { .. } => return None,
    })
}

/// The log entry for an event of a hardware controller's extra stream;
/// `inputs` is the input state before, kept up to date.
fn hardware_item(
    event: InputEvent,
    inputs: &mut Inputs,
    has_input: impl Fn(u8) -> bool,
) -> Option<LogItem> {
    match event {
        InputEvent::InputsChanged { inputs: now, at } => {
            let changed = (0..Inputs::BITS as u8)
                .filter(|bit| (*inputs ^ now) >> bit & 1 == 1 && has_input(bit + 1))
                .map(|bit| PinLevel {
                    input: bit + 1,
                    high: now >> bit & 1 == 1,
                })
                .collect();
            *inputs = now;
            Some(LogItem::Inputs {
                changed,
                at_ms: at.as_millis(),
            })
        }
        InputEvent::EventsLost { count } => Some(LogItem::EventsLost { count }),
        // The test wires no lanes, chaos, start or ready buttons, so none
        // of these come.
        InputEvent::Pass { .. }
        | InputEvent::ChaosPressed { .. }
        | InputEvent::StartPressed { .. }
        | InputEvent::ReadyPressed { .. }
        | InputEvent::ChaosReleased { .. }
        | InputEvent::SensorFree { .. }
        | InputEvent::TimingPoint { .. }
        | InputEvent::SpeedTrap { .. }
        | InputEvent::RefuelEnter { .. }
        | InputEvent::RefuelExit { .. } => None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use slotpilot_cc_cockpitxp::due::fake::{FakeBoard, FakeState, IDLE};
    use slotpilot_cc_cockpitxp::due::{OpenError, Timing, start};
    use slotpilot_cc_cockpitxp::usbbox::fake::{FakeBox, FakeBoxState};
    use slotpilot_cc_wiring::Tap;
    use slotpilot_core::Timestamp;

    use super::*;
    use crate::protocol::DeviceState;

    const WAIT: Duration = Duration::from_secs(3);

    fn timing() -> Timing {
        Timing {
            response_timeout: Duration::from_millis(30),
            startup_timeout: Duration::from_millis(300),
            idle_poll: Duration::from_millis(1),
            output_refresh: Duration::from_millis(20),
            max_missed: 3,
        }
    }

    /// The main device on `/dev/ttyACM0`, an OSRP device on `/dev/ttyACM1`,
    /// the USB box number 1 and a further device on a port no test takes.
    const FIXTURE_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Fixture",
        "grid": "past_line",
        "devices": [
            {"id": "due", "name": "Due", "main": true,
             "connection": {"kind": "cockpitxp_arduino_due", "port": "/dev/ttyACM0"}},
            {"id": "serial", "name": "Serial", "on_failure": "warn",
             "connection": {"kind": "osrp_serial", "port": "/dev/ttyACM1"}},
            {"id": "box", "name": "Box", "on_failure": "warn",
             "connection": {"kind": "cockpitxp_usb_box", "box_number": 1}},
            {"id": "other", "name": "Other", "on_failure": "warn",
             "connection": {"kind": "cockpitxp_arduino_due", "port": "/dev/ttyACM5"}}
        ],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 1, "active": "low"}}
        ]
    }"##;

    /// The ids of the devices whose links a test holds.
    fn testing(links: &Links) -> Vec<String> {
        links
            .all()
            .into_iter()
            .filter(|(_, link)| link.status().state == DeviceState::Testing)
            .map(|(id, _)| id.as_str().to_owned())
            .collect()
    }

    /// Opens a fake Arduino Due on any port.
    pub(crate) fn fake_cockpitxp_due_test_opener() -> TestOpener {
        Arc::new(|device, config, sink| match device {
            Device::CockpitXpDue(_) => {
                let (board, _state) = FakeBoard::new();
                start(Tap::new(board, sink), config, timing())
                    .map(Opened::from)
                    .map_err(Failure::from)
            }
            other => panic!("a fake Due only, not {other:?}"),
        })
    }

    /// A test on fake boards; each opened board's state comes out of the
    /// channel; `missing` never answers, `busy` is busy twice.
    fn fixture(
        idle_stop: Duration,
    ) -> (
        ConnectorTest,
        Links,
        std::sync::mpsc::Receiver<Arc<Mutex<FakeState>>>,
    ) {
        let (test, links, boards, _boxes, _devices) = fixture_with_cockpitxp_usb_boxes(idle_stop);
        (test, links, boards)
    }

    /// As [`fixture`], with a fake USB box with box number 1 and a fake
    /// OSRP device on any port; each opened box's and device's state comes
    /// out of the last two channels.
    #[allow(clippy::type_complexity)]
    fn fixture_with_cockpitxp_usb_boxes(
        idle_stop: Duration,
    ) -> (
        ConnectorTest,
        Links,
        std::sync::mpsc::Receiver<Arc<Mutex<FakeState>>>,
        std::sync::mpsc::Receiver<Arc<Mutex<FakeBoxState>>>,
        std::sync::mpsc::Receiver<Arc<Mutex<slotpilot_cc_osrp::fake::FakeState>>>,
    ) {
        let (osrp_sender, devices) = std::sync::mpsc::channel();
        let osrp_sender = Mutex::new(osrp_sender);
        let (sender, boards) = std::sync::mpsc::channel();
        let sender = Mutex::new(sender);
        let (box_sender, boxes) = std::sync::mpsc::channel();
        let box_sender = Mutex::new(box_sender);
        let busy = Arc::new(Mutex::new(2));
        let opener: TestOpener = Arc::new(move |device, config, sink| {
            let port = match device {
                Device::CockpitXpDue(port) => port,
                Device::CockpitXpUsbBox(None | Some(1)) => {
                    let (fake, state) = FakeBox::new();
                    let _ = box_sender.lock().unwrap().send(state);
                    let timing = slotpilot_cc_cockpitxp::usbbox::Timing {
                        idle_poll: Duration::from_millis(1),
                        max_missed: 3,
                    };
                    return slotpilot_cc_cockpitxp::usbbox::start(
                        Tap::new(fake, sink),
                        config,
                        timing,
                    )
                    .map(Opened::from)
                    .map_err(Failure::from);
                }
                Device::CockpitXpUsbBox(number) => {
                    let number = number.unwrap_or_default();
                    return Err(slotpilot_cc_cockpitxp::usbbox::OpenError::NoSuchBox(number).into());
                }
                Device::RpiGpio => {
                    let pi = slotpilot_cc_rpigpio::fake::FakePi::running();
                    return slotpilot_cc_rpigpio::start(&pi, config)
                        .map(Opened::from)
                        .map_err(Failure::from);
                }
                Device::Adalight(_) => unreachable!("an LED light has no test"),
                Device::Bepfe { .. } => unreachable!("a Bepfe-Impulselektronik has its own test"),
                Device::CarreraCu(_) | Device::CarreraCuBle(_) => {
                    unreachable!("a Control Unit has its own test")
                }
                Device::Osrp(_) | Device::OsrpTcp(_) | Device::OsrpBle(_) => {
                    let (fake, state) = slotpilot_cc_osrp::fake::FakeDevice::new();
                    // Two relays, which can only be outputs, beside pins
                    // that can be both.
                    state.lock().unwrap().pins.extend([
                        (9, "R1".into(), "out".into()),
                        (10, "R2".into(), "out".into()),
                    ]);
                    let _ = osrp_sender.lock().unwrap().send(state);
                    return slotpilot_cc_osrp::start(
                        Tap::new(fake, sink),
                        config,
                        slotpilot_cc_osrp::Options::default(),
                    )
                    .map(Opened::from)
                    .map_err(Failure::from);
                }
            };
            if port == "missing" {
                return Err(OpenError::NoAnswer.into());
            }
            if port == "busy" {
                let mut busy = busy.lock().unwrap();
                if *busy > 0 {
                    *busy -= 1;
                    return Err(OpenError::Port(serialport::Error::new(
                        serialport::ErrorKind::NoDevice,
                        "busy",
                    ))
                    .into());
                }
            }
            let (board, state) = FakeBoard::new();
            let _ = sender.lock().unwrap().send(state);
            start(Tap::new(board, sink), config, timing())
                .map(Opened::from)
                .map_err(Failure::from)
        });
        let links = Links::default();
        links.want(&slotpilot_store::TrackProfile::from_json("test", FIXTURE_TRACK).unwrap());
        let test = ConnectorTest::new(
            links.clone(),
            opener,
            TestTiming {
                idle_stop,
                port_retry: Duration::from_secs(1),
            },
        );
        (test, links, boards, boxes, devices)
    }

    #[test]
    fn an_osrp_device_is_tested_by_its_port() {
        let (test, links, _boards, _boxes, devices) = fixture_with_cockpitxp_usb_boxes(WAIT);
        let (seen_sender, seen) = std::sync::mpsc::channel();
        let seen_sender = Mutex::new(seen_sender);
        let test = test.on_connected(Arc::new(move |device: &Device, info: &ControllerInfo| {
            let seen = (device.port().map(str::to_owned), info.device_id.clone());
            let _ = seen_sender.lock().unwrap().send(seen);
        }));
        let spec = TestSpec::Hardware {
            device: Device::Osrp("/dev/ttyACM1".into()),
        };
        test.start(spec, true, None).unwrap();
        let fake = devices.recv_timeout(WAIT).unwrap();
        let status = wait_for(&test, |s| s.state == TestState::Connected);
        assert_eq!(testing(&links), ["serial"]);
        assert_eq!(status.kind, Some(ControllerKind::OsrpSerial));
        assert_eq!(status.port.as_deref(), Some("/dev/ttyACM1"));
        let io = status.io.as_ref().unwrap();
        assert_eq!((io.inputs.len(), io.outputs.len()), (8, 10));
        // The device names its pins; the service keeps them.
        assert_eq!(status.pins.len(), 10);
        assert_eq!(status.pins[0].label, "P1");
        assert_eq!(
            seen.recv_timeout(WAIT).unwrap(),
            (Some("/dev/ttyACM1".into()), Some("F00D".into()))
        );
        fake.lock()
            .unwrap()
            .set_input(2, slotpilot_cc_wiring::Level::Low);
        wait_for(&test, |s| {
            has(s, |item| {
                matches!(item, LogItem::Inputs { changed, .. }
                        if changed.contains(&PinLevel { input: 2, high: false }))
            })
        });
        // Every pin as what it can be: inputs pulled up, the relays outputs.
        let status = test.status(0);
        assert_eq!(status.pin_setup.len(), 10);
        let first = &status.pin_setup[0];
        assert_eq!((first.mode, first.pull), (PinModeDto::Input, PullDto::Up));
        assert!(first.input && first.output && first.pull_up && first.pull_down);
        assert_eq!(status.pin_setup[8].mode, PinModeDto::Output);
        // Only outputs are switched.
        let mut outputs = vec![false; 10];
        outputs[0] = true;
        assert_eq!(test.set_outputs(Some(outputs)), Err(TestError::Unsupported));
        assert_eq!(
            test.set_outputs(Some(vec![true])),
            Err(TestError::Unsupported)
        );
        let mut outputs = vec![false; 10];
        outputs[9] = true;
        test.set_outputs(Some(outputs)).unwrap();
        let status = wait_for(&test, |s| s.io.as_ref().is_some_and(|io| io.outputs[9]));
        assert!(status.direct_outputs);
        assert_eq!(
            fake.lock().unwrap().outputs.get(&10),
            Some(&slotpilot_cc_wiring::Level::High)
        );
        test.set_outputs(None).unwrap();
        wait_for(&test, |s| s.io.as_ref().is_some_and(|io| !io.outputs[9]));

        // Pins chosen anew: what the device cannot do is refused.
        let choose = |number, mode, pull| PinChoice { number, mode, pull };
        let refused = [
            vec![choose(11, PinModeDto::Output, PullDto::None)],
            vec![choose(9, PinModeDto::Input, PullDto::None)],
            vec![
                choose(1, PinModeDto::Output, PullDto::None),
                choose(1, PinModeDto::Off, PullDto::None),
            ],
        ];
        for choices in refused {
            assert_eq!(test.set_pins(&choices), Err(TestError::Invalid));
        }
        // Else the connection opens again with them.
        test.set_pins(&[
            choose(1, PinModeDto::Output, PullDto::None),
            choose(2, PinModeDto::Input, PullDto::Down),
            choose(10, PinModeDto::Output, PullDto::None),
        ])
        .unwrap();
        let fake = devices.recv_timeout(WAIT).unwrap();
        let status = wait_for(&test, |s| {
            s.state == TestState::Connected
                && s.pin_setup
                    .first()
                    .is_some_and(|pin| pin.mode == PinModeDto::Output)
        });
        assert!(has(&status, |item| *item == LogItem::PinsChanged));
        let second = &status.pin_setup[1];
        assert_eq!(
            (second.mode, second.pull),
            (PinModeDto::Input, PullDto::Down)
        );
        assert_eq!(status.pin_setup[2].mode, PinModeDto::Off);
        assert_eq!(status.pin_setup[8].mode, PinModeDto::Off);
        let mut outputs = vec![false; 10];
        outputs[0] = true;
        test.set_outputs(Some(outputs)).unwrap();
        wait_for(&test, |s| s.io.as_ref().is_some_and(|io| io.outputs[0]));
        assert_eq!(
            fake.lock().unwrap().outputs.get(&1),
            Some(&slotpilot_cc_wiring::Level::High)
        );
        test.stop().unwrap();
        wait_for(&test, |s| s.state == TestState::Stopped);
    }

    fn simulator(lanes: usize) -> TestSpec {
        TestSpec::Simulator {
            lanes,
            options: SimOptions::default(),
        }
    }

    fn cockpitxp_due(port: &str) -> TestSpec {
        TestSpec::Hardware {
            device: Device::CockpitXpDue(port.into()),
        }
    }

    /// Waits until the status meets `condition`, reading the whole log.
    pub(super) fn wait_for(
        test: &ConnectorTest,
        condition: impl Fn(&TestStatus) -> bool,
    ) -> TestStatus {
        let deadline = Instant::now() + WAIT;
        loop {
            let status = test.status(0);
            if condition(&status) {
                return status;
            }
            assert!(Instant::now() < deadline, "not reached: {status:?}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn has(status: &TestStatus, matches: impl Fn(&LogItem) -> bool) -> bool {
        status.entries.iter().any(|entry| matches(&entry.item))
    }

    #[test]
    fn a_lost_connection_is_logged_with_its_reason() {
        let (test, _link, boards) = fixture(WAIT);
        test.start(cockpitxp_due("/dev/ttyACM0"), false, None)
            .unwrap();
        let board = boards.recv_timeout(WAIT).unwrap();
        wait_for(&test, |s| s.state == TestState::Connected);
        board.lock().unwrap().unplugged = true;
        let status = wait_for(&test, |s| s.state == TestState::Lost);
        assert!(has(&status, |item| matches!(
            item,
            LogItem::Lost { detail: Some(detail) } if detail.contains("no answer")
        )));
    }

    #[test]
    fn a_cockpitxp_due_without_outputs_logs_its_last_input_and_none_it_lacks() {
        let (board, state) = FakeBoard::new();
        state.lock().unwrap().board = [0x0E, 0x0E];
        let opened = Opened::from(start(board, WiringConfig::new(Vec::new()), timing()).unwrap());
        assert_eq!(opened.hardware.input_count(), 47);
        let event = InputEvent::InputsChanged {
            // Inputs 27 and 48.
            inputs: Inputs::from(IDLE & !(1 << 26) & !(1 << 47)),
            at: Timestamp::from_millis(5),
        };
        let has_input = |number| opened.hardware.has_input(number);
        assert_eq!(
            hardware_item(event, &mut Inputs::from(IDLE), has_input),
            Some(LogItem::Inputs {
                changed: vec![PinLevel {
                    input: 48,
                    high: false
                }],
                at_ms: 5,
            })
        );
    }

    #[test]
    fn a_cockpitxp_due_test_logs_events_and_input_changes() {
        let (test, links, boards) = fixture(WAIT);
        test.start(cockpitxp_due("/dev/ttyACM0"), false, None)
            .unwrap();
        assert_eq!(
            test.start(cockpitxp_due("x"), false, None),
            Err(TestError::Running)
        );
        let board = boards.recv_timeout(WAIT).unwrap();
        let status = wait_for(&test, |s| s.state == TestState::Connected);
        assert_eq!(testing(&links), ["due"]);
        assert_eq!(status.kind, Some(ControllerKind::CockpitXpDue));
        assert_eq!(status.lanes, 0);
        let io = status.io.unwrap();
        assert_eq!((io.inputs.len(), io.outputs.len()), (32, 15));
        assert!(status.clock_ms.is_some());
        assert_eq!(
            status.entries[..2]
                .iter()
                .map(|e| &e.item)
                .collect::<Vec<_>>(),
            [
                &LogItem::Connecting {
                    controller: ControllerKind::CockpitXpDue,
                    port: Some("/dev/ttyACM0".into()),
                    box_number: None,
                },
                &LogItem::Connected {
                    inputs: 32,
                    outputs: 15,
                    box_number: None
                }
            ]
        );

        {
            let mut board = board.lock().unwrap();
            board.event(IDLE & !0b10); // input 2
            board.event(IDLE);
            board.event(IDLE & !0b1000_0000); // input 8
        }
        let status = wait_for(&test, |s| {
            has(s, |item| {
                matches!(item, LogItem::Inputs { changed, .. }
                        if changed.contains(&PinLevel { input: 8, high: false }))
            })
        });
        // Only the changes of the inputs: no roles, no passes.
        assert!(!has(&status, |item| matches!(item, LogItem::Pass { .. })));
        assert!(has(&status, |item| matches!(
            item,
            LogItem::Inputs { changed, .. }
                if changed == &[PinLevel { input: 2, high: false }]
        )));
        // No raw bytes unless asked for.
        assert!(!has(&status, |item| matches!(item, LogItem::Sent { .. })));

        test.stop().unwrap();
        let status = wait_for(&test, |s| s.state == TestState::Stopped);
        assert!(has(&status, |item| *item == LogItem::Stopped { idle: false }));
        assert_eq!(test.stop(), Err(TestError::NotRunning));
        // The service connects again only once the port is closed.
        let deadline = Instant::now() + WAIT;
        while !testing(&links).is_empty() {
            assert!(Instant::now() < deadline, "the link stays suspended");
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(Arc::strong_count(&board), 1, "the port is still open");
        // Nothing is logged after the end.
        let last = test.status(0).entries.last().unwrap().item.clone();
        assert_eq!(last, LogItem::Stopped { idle: false });
    }

    #[test]
    fn the_raspberry_pis_pins_are_set_up_and_tested() {
        let pi = slotpilot_cc_rpigpio::fake::FakePi::running();
        // A pin another program has is left to it.
        pi.take(18, "pwm");
        let header = pi.clone();
        let opener: TestOpener = Arc::new(move |_, config, _| {
            slotpilot_cc_rpigpio::start(&header, config)
                .map(Opened::from)
                .map_err(Failure::from)
        });
        let test = ConnectorTest::new(
            Links::default(),
            opener,
            TestTiming {
                idle_stop: WAIT,
                port_retry: Duration::ZERO,
            },
        );
        let spec = TestSpec::Hardware {
            device: Device::RpiGpio,
        };
        test.start(spec, false, None).unwrap();
        let status = wait_for(&test, |s| s.state == TestState::Connected);
        assert_eq!(status.kind, Some(ControllerKind::RpiGpio));
        assert_eq!((status.port, status.box_number), (None, None));
        let mode = |status: &TestStatus, number| {
            let pins = &status.pin_setup;
            pins.iter().find(|pin| pin.number == number).unwrap().mode
        };
        let status = test.status(0);
        assert_eq!(status.pin_setup.len(), 26);
        assert_eq!(mode(&status, 4), PinModeDto::Input);
        // Not those in use, nor those that may have another job.
        assert_eq!(mode(&status, 18), PinModeDto::Off);
        assert_eq!(mode(&status, 14), PinModeDto::Off);

        pi.set(4, false);
        wait_for(&test, |s| {
            has(s, |item| {
                matches!(item, LogItem::Inputs { changed, .. }
                        if changed == &[PinLevel { input: 4, high: false }])
            })
        });

        let choose = |number, mode, pull| PinChoice { number, mode, pull };
        let no_pull_down = choose(2, PinModeDto::Input, PullDto::Down);
        assert_eq!(test.set_pins(&[no_pull_down]), Err(TestError::Invalid));
        test.set_pins(&[choose(22, PinModeDto::Output, PullDto::None)])
            .unwrap();
        let status = wait_for(&test, |s| {
            s.state == TestState::Connected && mode(s, 22) == PinModeDto::Output
        });
        let count = status.io.unwrap().outputs.len();
        let only = |pin: usize| (1..=count).map(|n| n == pin).collect::<Vec<_>>();
        assert_eq!(test.set_outputs(Some(only(4))), Err(TestError::Unsupported));
        test.set_outputs(Some(only(22))).unwrap();
        assert_eq!(pi.output(22), Some(true));
        test.stop().unwrap();
        assert_eq!(pi.output(22), Some(false), "off after the test");

        // A pin in use is named.
        let spec = TestSpec::Hardware {
            device: Device::RpiGpio,
        };
        test.start(spec, false, None).unwrap();
        wait_for(&test, |s| s.state == TestState::Connected);
        test.set_pins(&[choose(18, PinModeDto::Output, PullDto::None)])
            .unwrap();
        let status = wait_for(&test, |s| s.state == TestState::Failed);
        assert!(has(&status, |item| matches!(
            item,
            LogItem::Failed { error: ControllerError::GpioInUse, detail: Some(detail) }
                if detail.contains("GPIO 18") && detail.contains("pwm")
        )));
    }

    #[test]
    fn a_cockpitxp_usb_box_is_tested_as_the_cockpitxp_due_is() {
        let (test, links, _boards, boxes, _devices) = fixture_with_cockpitxp_usb_boxes(WAIT);
        let spec = |number| TestSpec::Hardware {
            device: Device::CockpitXpUsbBox(number),
        };
        assert_eq!(
            test.start(spec(Some(0)), false, None),
            Err(TestError::Invalid)
        );
        test.start(spec(Some(1)), true, None).unwrap();
        let fake = boxes.recv_timeout(WAIT).unwrap();
        let status = wait_for(&test, |s| s.state == TestState::Connected);
        assert_eq!(testing(&links), ["box"]);
        assert_eq!(status.kind, Some(ControllerKind::CockpitXpUsbBox));
        assert_eq!((status.port.as_deref(), status.box_number), (None, Some(1)));
        let io = status.io.as_ref().unwrap();
        assert_eq!((io.inputs.len(), io.outputs.len()), (8, 8));
        assert!(has(&status, |item| *item
            == LogItem::Connecting {
                controller: ControllerKind::CockpitXpUsbBox,
                port: None,
                box_number: Some(1)
            }));
        assert!(has(&status, |item| *item
            == LogItem::Connected {
                inputs: 8,
                outputs: 8,
                box_number: Some(1)
            }));
        // The version request and its answer.
        assert!(has(&status, |item| *item == LogItem::Sent { hex: "00".into() }));

        fake.lock()
            .unwrap()
            .event(slotpilot_cc_cockpitxp::usbbox::fake::IDLE & !0b10);
        wait_for(&test, |s| {
            has(s, |item| {
                matches!(item, LogItem::Inputs { changed, .. }
                        if changed.contains(&PinLevel { input: 2, high: false }))
            })
        });
        // Its pins are what they are.
        assert!(test.status(0).pin_setup.is_empty());
        assert_eq!(test.set_pins(&[]), Err(TestError::Unsupported));
        let mut outputs = vec![false; 8];
        outputs[2] = true;
        test.set_outputs(Some(outputs)).unwrap();
        let deadline = Instant::now() + WAIT;
        while fake.lock().unwrap().outputs.last() != Some(&0b100) {
            assert!(Instant::now() < deadline, "outputs not sent");
            thread::sleep(Duration::from_millis(2));
        }
        test.stop().unwrap();
        wait_for(&test, |s| s.state == TestState::Stopped);

        // Without a number: the only box, whose number shows once
        // connected.
        test.start(spec(None), false, None).unwrap();
        boxes.recv_timeout(WAIT).unwrap();
        let status = wait_for(&test, |s| s.state == TestState::Connected);
        assert_eq!(status.box_number, Some(1));
        assert!(has(&status, |item| *item
            == LogItem::Connecting {
                controller: ControllerKind::CockpitXpUsbBox,
                port: None,
                box_number: None
            }));
        test.stop().unwrap();
        wait_for(&test, |s| s.state == TestState::Stopped);

        // Another box number: none is plugged in.
        test.start(spec(Some(2)), false, None).unwrap();
        let status = wait_for(&test, |s| s.state == TestState::Failed);
        assert!(has(&status, |item| matches!(
            item,
            LogItem::Failed {
                error: ControllerError::NotFound,
                ..
            }
        )));
    }

    #[test]
    fn a_control_unit_is_tested_with_its_bytes_and_events() {
        use slotpilot_cc_carrera_cu::{self as cu, fake::FakeCu};
        let fake = FakeCu::default();
        let opened = fake.clone();
        let opener: TestOpener = Arc::new(move |device, _config, sink| {
            let Device::CarreraCu(port) = device else {
                panic!("{device:?}");
            };
            cu::serial::start_at(port, Tap::new(opened.serial(), sink), cu::Timing::default())
                .map(Opened::from)
                .map_err(Failure::from)
        });
        let test = ConnectorTest::new(Links::default(), opener, TestTiming::default());
        let spec = TestSpec::Hardware {
            device: Device::CarreraCu("COM9".into()),
        };
        test.start(spec, true, None).unwrap();
        let status = wait_for(&test, |s| s.state == TestState::Connected);
        assert_eq!(status.kind, Some(ControllerKind::CarreraCuSerial));
        assert_eq!(status.port.as_deref(), Some("COM9"));
        assert!(status.pin_setup.is_empty());
        // The version asked, as the Control Unit's cable carries it.
        assert!(has(&status, |item| matches!(
            item,
            LogItem::Sent { hex } if hex.starts_with("22 30")
        )));
        assert!(has(&status, |item| matches!(
            item,
            LogItem::Received { .. }
        )));
        fake.set_mode(1 | 4);
        wait_for(&test, |s| {
            has(s, |item| {
                *item
                    == LogItem::FuelMode {
                        mode: crate::protocol::FuelModeDto::On,
                        pit_lane: true,
                    }
            })
        });
        // A pass counts only while the cars drive.
        fake.pass(2);
        fake.press_start_key();
        wait_for(&test, |s| {
            has(s, |item| matches!(item, LogItem::Key { .. }))
                && has(s, |item| matches!(item, LogItem::Pass { lane: 1, .. }))
        });
        assert_eq!(
            test.set_outputs(Some(vec![true])),
            Err(TestError::Unsupported)
        );
        test.stop().unwrap();
    }

    #[test]
    fn raw_bytes_are_logged_on_request() {
        let (test, _link, _boards) = fixture(WAIT);
        test.start(cockpitxp_due("/dev/ttyACM0"), true, None)
            .unwrap();
        let status = wait_for(&test, |s| s.state == TestState::Connected);
        assert!(status.raw);
        assert!(has(&status, |item| *item == LogItem::Sent { hex: "49".into() }));
        assert!(has(&status, |item| *item
            == LogItem::Received {
                hex: "49 0f 0f".into()
            }));
        test.set_raw(false);
        assert!(!test.status(0).raw);
        test.stop().unwrap();
    }

    #[test]
    fn outputs_are_set_directly_and_handed_back() {
        let (test, _link, boards) = fixture(WAIT);
        assert_eq!(test.set_outputs(None), Err(TestError::NotRunning));
        test.start(cockpitxp_due("/dev/ttyACM0"), false, None)
            .unwrap();
        let board = boards.recv_timeout(WAIT).unwrap();
        wait_for(&test, |s| s.state == TestState::Connected);
        let mut outputs = vec![false; 15];
        outputs[8] = true;
        assert_eq!(
            test.set_outputs(Some(vec![true])),
            Err(TestError::Unsupported)
        );
        test.set_outputs(Some(outputs.clone())).unwrap();
        let deadline = Instant::now() + WAIT;
        while board.lock().unwrap().outputs.last() != Some(&0x100) {
            assert!(Instant::now() < deadline, "outputs not sent");
            thread::sleep(Duration::from_millis(2));
        }
        let status = wait_for(&test, |s| s.io.as_ref().is_some_and(|io| io.outputs[8]));
        assert!(status.direct_outputs);
        assert!(has(&status, |item| *item
            == LogItem::Outputs {
                outputs: Some(outputs.clone())
            }));
        test.set_outputs(None).unwrap();
        assert!(!test.status(0).direct_outputs);
        test.stop().unwrap();
    }

    #[test]
    fn a_port_that_does_not_answer_fails_and_frees_the_link() {
        let (test, links, _boards) = fixture(WAIT);
        test.start(cockpitxp_due("missing"), false, None).unwrap();
        let status = wait_for(&test, |s| s.state == TestState::Failed);
        assert!(has(&status, |item| matches!(
            item,
            LogItem::Failed {
                error: ControllerError::NoAnswer,
                ..
            }
        )));
        let deadline = Instant::now() + WAIT;
        while !testing(&links).is_empty() {
            assert!(Instant::now() < deadline, "the link stays suspended");
            thread::sleep(Duration::from_millis(2));
        }
        // Another test may start.
        assert_eq!(test.start(simulator(2), false, None), Ok(()));
        test.stop().unwrap();
    }

    #[test]
    fn a_device_of_no_link_leaves_every_link_connected() {
        let (test, links, _boards) = fixture(WAIT);
        test.start(cockpitxp_due("/dev/ttyACM9"), false, None)
            .unwrap();
        wait_for(&test, |s| s.state == TestState::Connected);
        assert!(testing(&links).is_empty());
        test.stop().unwrap();
    }

    #[test]
    fn a_test_is_over_once_stopping_it_returns() {
        let (test, links, boards) = fixture(WAIT);
        test.start(cockpitxp_due("/dev/ttyACM0"), false, None)
            .unwrap();
        let board = boards.recv_timeout(WAIT).unwrap();
        wait_for(&test, |s| s.state == TestState::Connected);
        test.stop().unwrap();
        // The port is closed and the service's connection given back, so
        // another test may start at once.
        assert_eq!(test.status(0).state, TestState::Stopped);
        assert!(testing(&links).is_empty());
        assert_eq!(Arc::strong_count(&board), 1, "the port is still open");
        test.start(cockpitxp_due("/dev/ttyACM0"), false, None)
            .unwrap();
        wait_for(&test, |s| s.state == TestState::Connected);
        assert_eq!(testing(&links), ["due"]);
        test.stop().unwrap();
        assert!(testing(&links).is_empty());
    }

    #[test]
    fn a_busy_port_is_tried_again() {
        let (test, _link, _boards) = fixture(WAIT);
        test.start(cockpitxp_due("busy"), false, None).unwrap();
        wait_for(&test, |s| s.state == TestState::Connected);
        test.stop().unwrap();
    }

    #[test]
    fn the_simulator_is_tested_with_buttons() {
        let (test, links, _boards) = fixture(WAIT);
        assert_eq!(
            test.start(simulator(0), false, None),
            Err(TestError::Invalid)
        );
        test.start(simulator(2), false, None).unwrap();
        let status = wait_for(&test, |s| s.state == TestState::Connected);
        // The simulator needs no port: the service keeps its connection.
        assert!(testing(&links).is_empty());
        assert_eq!(status.io, None);
        assert_eq!(test.set_outputs(None), Err(TestError::Unsupported));
        test.simulate(SimAction::Pass, 1).unwrap();
        test.simulate(SimAction::Chaos, 0).unwrap();
        assert_eq!(test.simulate(SimAction::Pass, 5), Err(TestError::Invalid));
        let status = wait_for(&test, |s| {
            has(s, |item| matches!(item, LogItem::Chaos { lane: 0, .. }))
        });
        assert!(has(&status, |item| matches!(
            item,
            LogItem::Pass { lane: 1, .. }
        )));
        test.stop().unwrap();
    }

    #[test]
    fn a_test_nobody_looks_at_ends_by_itself() {
        let (test, links, _boards) = fixture(Duration::from_millis(100));
        test.start(cockpitxp_due("/dev/ttyACM0"), false, None)
            .unwrap();
        thread::sleep(Duration::from_millis(400));
        let status = test.status(0);
        assert_eq!(status.state, TestState::Stopped);
        assert!(has(&status, |item| *item == LogItem::Stopped { idle: true }));
        assert!(testing(&links).is_empty());
    }

    #[test]
    fn the_log_is_read_in_parts() {
        let (test, _link, _boards) = fixture(WAIT);
        test.start(simulator(1), false, None).unwrap();
        let first = wait_for(&test, |s| s.state == TestState::Connected);
        assert_eq!(first.entries.len(), 2);
        assert_eq!(first.next, first.entries[1].seq + 1);
        test.simulate(SimAction::Pass, 0).unwrap();
        let deadline = Instant::now() + WAIT;
        let later = loop {
            let later = test.status(first.next);
            if !later.entries.is_empty() {
                break later;
            }
            assert!(Instant::now() < deadline, "no new entry");
            thread::sleep(Duration::from_millis(2));
        };
        assert!(matches!(
            later.entries[0].item,
            LogItem::Pass { lane: 0, .. }
        ));
        assert_eq!(test.status(later.next).entries, []);
        test.stop().unwrap();
    }

    type BepfeBox = Arc<Mutex<slotpilot_cc_bepfe::fake::FakeState>>;

    /// A connector test on fake Bepfe-Impulselektroniks, whose states come
    /// out of the channel, each prepared by `prepare`.
    fn bepfe_fixture(
        prepare: impl Fn(&mut slotpilot_cc_bepfe::fake::FakeState) + Send + Sync + 'static,
    ) -> (ConnectorTest, Links, std::sync::mpsc::Receiver<BepfeBox>) {
        let (sender, boxes) = std::sync::mpsc::channel();
        let sender = Mutex::new(sender);
        let opener: TestOpener = Arc::new(move |device, config, sink| {
            let Device::Bepfe {
                port,
                relays,
                start_light,
            } = device
            else {
                panic!("{device:?}");
            };
            let (fake, state) = slotpilot_cc_bepfe::fake::FakeBox::new();
            prepare(&mut state.lock().unwrap());
            let options = crate::connector::bepfe_options(*relays, *start_light);
            let opened = slotpilot_cc_bepfe::start_at(port, Tap::new(fake, sink), config, options)?;
            let _ = sender.lock().unwrap().send(state);
            Ok(Opened::from(opened))
        });
        let links = Links::default();
        links.want(&crate::connector::tests::bepfe_track());
        let test = ConnectorTest::new(links.clone(), opener, TestTiming::default());
        (test, links, boxes)
    }

    fn bepfe_spec(relays: slotpilot_store::BepfeRelays) -> TestSpec {
        TestSpec::Hardware {
            device: Device::Bepfe {
                port: "COM9".into(),
                relays,
                start_light: Some(slotpilot_store::BepfeLight::RedGreen),
            },
        }
    }

    #[test]
    fn a_bepfe_box_shows_passes_and_switches_single_relays() {
        use slotpilot_cc_bepfe::RelayVariant;
        use slotpilot_store::BepfeRelays;
        for (relays, variant) in [
            (BepfeRelays::Standard, RelayVariant::Standard),
            (BepfeRelays::Classic, RelayVariant::Classic),
        ] {
            let (test, links, boxes) = bepfe_fixture(move |state| {
                state.variant = variant;
                state.inputs = 4;
                state.relays = 6;
            });
            test.start(bepfe_spec(relays), true, None).unwrap();
            let state = boxes.recv_timeout(WAIT).unwrap();
            let status = wait_for(&test, |s| s.state == TestState::Connected);
            assert_eq!(testing(&links), ["box"]);
            assert_eq!(status.kind, Some(ControllerKind::Bepfe));
            assert_eq!(status.port.as_deref(), Some("COM9"));
            let io = status.io.as_ref().unwrap();
            assert_eq!((io.inputs.len(), io.outputs.len()), (4, 6));
            assert!(status.pin_setup.is_empty());

            state.lock().unwrap().pass(3);
            for high in [true, false] {
                wait_for(&test, |s| {
                    has(s, |item| {
                        matches!(item, LogItem::Inputs { changed, .. }
                                 if *changed == [PinLevel { input: 3, high }])
                    })
                });
            }
            let mut outputs = vec![false; 6];
            outputs[4] = true;
            test.set_outputs(Some(outputs)).unwrap();
            wait_for(&test, |_| state.lock().unwrap().relays_on == 0b01_0000);
            test.set_outputs(None).unwrap();
            wait_for(&test, |_| state.lock().unwrap().relays_on == 0);
            assert_eq!(
                test.set_outputs(Some(vec![true; 8])),
                Err(TestError::Unsupported)
            );
            test.stop().unwrap();
            assert!(testing(&links).is_empty());
        }
    }

    #[test]
    fn what_a_bepfe_box_says_besides_is_logged_to_be_sent_in() {
        // It takes its relays the other way.
        let (test, _links, boxes) = bepfe_fixture(|state| {
            state.variant = slotpilot_cc_bepfe::RelayVariant::Classic;
            state.bridge = 1;
        });
        test.start(
            bepfe_spec(slotpilot_store::BepfeRelays::Standard),
            false,
            None,
        )
        .unwrap();
        let state = boxes.recv_timeout(WAIT).unwrap();
        wait_for(&test, |s| {
            has(s, |item| *item == LogItem::Bridge { on: true })
        });
        let mut outputs = vec![false; 8];
        outputs[4] = true;
        test.set_outputs(Some(outputs)).unwrap();
        wait_for(&test, |s| {
            has(
                s,
                |item| matches!(item, LogItem::Refused { sent } if !sent.is_empty()),
            )
        });
        for _ in 0..2 {
            state.lock().unwrap().say("HELLO=\x1b7;");
        }
        state.lock().unwrap().chaos = 1;
        wait_for(&test, |s| {
            has(s, |item| *item == LogItem::BoxChaos { from: 0, to: 1 })
        });
        let hello = LogItem::UnknownMessage {
            text: "HELLO=\\x1b7".into(),
        };
        let told = test.status(0);
        let count = told.entries.iter().filter(|entry| entry.item == hello);
        assert_eq!(count.count(), 1, "{:?}", told.entries);
        test.stop().unwrap();
    }

    #[test]
    fn a_noisy_bepfe_box_does_not_fill_the_log() {
        let mut messages = Messages::default();
        let noise = |n: usize| Notice::Unknown(format!("noise {n}").into_bytes());
        for n in 0..MESSAGE_LIMIT {
            assert!(matches!(
                messages.item(noise(n)),
                Some(LogItem::UnknownMessage { .. })
            ));
        }
        assert_eq!(
            messages.item(noise(MESSAGE_LIMIT)),
            Some(LogItem::MessagesDropped)
        );
        assert_eq!(messages.item(noise(MESSAGE_LIMIT + 1)), None);
        assert_eq!(messages.item(noise(0)), None);
        // What stands on the box still shows.
        assert_eq!(
            messages.item(Notice::Bridged(false)),
            Some(LogItem::Bridge { on: false })
        );
    }

    #[test]
    fn a_bepfe_box_needs_a_port_to_be_tested() {
        let (test, _links, _boxes) = bepfe_fixture(|_| {});
        let spec = TestSpec::Hardware {
            device: Device::Bepfe {
                port: " ".into(),
                relays: slotpilot_store::BepfeRelays::Standard,
                start_light: None,
            },
        };
        assert_eq!(test.start(spec, false, None), Err(TestError::Invalid));
    }

    /// Asks the fake board behind `board` on any port of an Arduino Due,
    /// after calling `opening`, which may refuse to open it; every other
    /// device as the real connectors do.
    fn describing_due(
        board: &Arc<Mutex<FakeState>>,
        opening: impl Fn() -> Result<(), OpenError> + Send + Sync + 'static,
    ) -> Describer {
        let board = board.clone();
        let opening = Arc::new(opening);
        let hardware = crate::describe::hardware_describer(
            crate::controller_log::ControllerLog::default(),
            OsrpNetwork::default(),
            crate::osrp_ble::tests::fake(&Arc::default()),
        );
        Arc::new(move |attach| match attach {
            Attach::Device(Device::CockpitXpDue(path)) => {
                let (board, opening) = (board.clone(), opening.clone());
                let open = move || {
                    opening()?;
                    Ok(FakeBoard(board.clone()))
                };
                let due = slotpilot_cc_cockpitxp::due::Unconnected::new(path, open);
                Box::new(due.timed(timing()))
            }
            other => hardware(other),
        })
    }

    fn due_at(port: &str) -> Attach {
        Attach::Device(Device::CockpitXpDue(port.into()))
    }

    #[test]
    fn reading_pins_takes_the_device_only_while_it_is_asked() {
        let (test, links, _boards) = fixture(WAIT);
        let (_, board) = FakeBoard::new();
        // A Due without outputs, whatever the profile wires.
        board.lock().unwrap().board = [0x0E, 0x0E];
        let seen_testing = Arc::new(Mutex::new(Vec::new()));
        let (watched, noted) = (links.clone(), seen_testing.clone());
        let describer = describing_due(&board, move || {
            noted.lock().unwrap().extend(testing(&watched));
            Ok(())
        });
        let remembered = Arc::new(Mutex::new(Vec::new()));
        let seen = remembered.clone();
        let test = test
            .describing(describer)
            .on_connected(Arc::new(move |device, info| {
                seen.lock().unwrap().push((device.clone(), info.clone()));
            }));
        let info = test.read_pins(&due_at("/dev/ttyACM0")).unwrap();
        assert_eq!((info.inputs, info.outputs), (Some(47), Some(0)));
        assert_eq!(*seen_testing.lock().unwrap(), ["due"]);
        assert!(testing(&links).is_empty());
        assert_eq!(
            *remembered.lock().unwrap(),
            [(Device::CockpitXpDue("/dev/ttyACM0".into()), info)]
        );
        assert!(board.lock().unwrap().outputs.is_empty());
        // No test was run, so none is shown.
        let status = test.status(0);
        assert_eq!(status.state, TestState::Idle);
        assert!(status.entries.is_empty());
        // A device of no link leaves every link connected.
        test.read_pins(&due_at("/dev/ttyACM9")).unwrap();
        assert_eq!(seen_testing.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_device_that_does_not_say_its_pins_is_given_back_too() {
        let (test, links, _boards) = fixture(WAIT);
        let (_, board) = FakeBoard::new();
        board.lock().unwrap().unplugged = true;
        let test = test.describing(describing_due(&board, || Ok(())));
        for _ in 0..2 {
            assert!(matches!(
                test.read_pins(&due_at("/dev/ttyACM0")),
                Err(ReadError::Failed(Failure {
                    error: ControllerError::NoAnswer,
                    ..
                }))
            ));
            assert!(testing(&links).is_empty());
        }
        assert_eq!(test.start(simulator(2), false, None), Ok(()));
        test.stop().unwrap();
    }

    #[test]
    fn a_connector_that_panics_gives_the_device_back() {
        let (test, links, _boards) = fixture(WAIT);
        let (_, board) = FakeBoard::new();
        let test = test.describing(describing_due(&board, || panic!("a broken connector")));
        let reading = test.clone();
        let reading = thread::spawn(move || reading.read_pins(&due_at("/dev/ttyACM0")));
        assert!(reading.join().is_err());
        assert!(testing(&links).is_empty());
        assert_eq!(test.start(simulator(2), false, None), Ok(()));
        test.stop().unwrap();
    }

    #[test]
    fn pins_are_read_once_the_port_is_free() {
        let (test, _links, _boards) = fixture(WAIT);
        let (_, board) = FakeBoard::new();
        let busy = std::sync::atomic::AtomicUsize::new(2);
        let still_held = move || {
            let left = busy.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
            match left {
                Ok(_) => Err(OpenError::Port(serialport::Error::new(
                    serialport::ErrorKind::NoDevice,
                    "busy",
                ))),
                Err(_) => Ok(()),
            }
        };
        let test = test.describing(describing_due(&board, still_held));
        assert!(test.read_pins(&due_at("/dev/ttyACM0")).is_ok());
    }

    #[test]
    fn a_test_and_reading_pins_wait_for_each_other() {
        let (test, _links, _boards) = fixture(WAIT);
        let (_, board) = FakeBoard::new();
        let (opened, opening) = std::sync::mpsc::channel();
        let opened = Mutex::new(opened);
        let test = test.describing(describing_due(&board, move || {
            let _ = opened.lock().unwrap().send(());
            thread::sleep(Duration::from_millis(100));
            Ok(())
        }));
        test.start(simulator(2), false, None).unwrap();
        assert_eq!(
            test.read_pins(&due_at("/dev/ttyACM0")),
            Err(ReadError::Refused(TestError::Running))
        );
        test.stop().unwrap();
        let reading = test.clone();
        let reading = thread::spawn(move || reading.read_pins(&due_at("/dev/ttyACM0")));
        opening.recv_timeout(WAIT).unwrap();
        // It starts once the pins are read.
        test.start(simulator(2), false, None).unwrap();
        assert_eq!(Arc::strong_count(&board), 2, "the port is still open");
        assert!(reading.join().unwrap().is_ok());
        test.stop().unwrap();
    }

    #[test]
    fn devices_without_pins_to_read_and_nowhere_to_be_are_refused() {
        let (test, links, _boards) = fixture(WAIT);
        let (_, board) = FakeBoard::new();
        let refused = |test: &ConnectorTest, attach| match test.read_pins(&attach) {
            Err(ReadError::Refused(refused)) => refused,
            other => panic!("not refused: {other:?}"),
        };
        // Without a describer nothing can be asked.
        assert!(test.readable_kinds().is_empty());
        assert_eq!(
            refused(&test, due_at("/dev/ttyACM0")),
            TestError::Unsupported
        );
        let test = test.describing(describing_due(&board, || Ok(())));
        assert!(
            test.readable_kinds()
                .contains(&ControllerKind::CockpitXpDue)
        );
        for attach in [
            Attach::Simulator(SimOptions::default()),
            Attach::Device(Device::RpiGpio),
            Attach::Device(Device::Adalight("/dev/ttyACM0".into())),
        ] {
            assert_eq!(refused(&test, attach), TestError::Unsupported);
        }
        assert_eq!(refused(&test, due_at(" ")), TestError::Invalid);
        assert_eq!(
            refused(&test, Attach::Device(Device::CockpitXpUsbBox(Some(0)))),
            TestError::Invalid
        );
        assert!(testing(&links).is_empty());
    }
}

/// The test beside the OSRP devices page, whose connection may hold the
/// device.
#[cfg(test)]
mod page_tests {
    use slotpilot_cc_osrp::fake::{FakeDevice, FakeState};
    use slotpilot_cc_wiring::Tap;

    use super::tests::wait_for;
    use super::*;
    use crate::osrp_devices::tests::{FakeReach, fake_device};
    use crate::osrp_devices::{DeviceTarget, ManageError};

    const WAIT: Duration = Duration::from_secs(10);

    /// The connector test of the OSRP device on the port `name`, which
    /// takes one connection at a time as a real port does, and the OSRP
    /// devices page beside it, whose connections never idle here.
    fn beside_the_page(name: &str) -> (ConnectorTest, FoundDevices, Arc<Mutex<FakeState>>) {
        let reach = FakeReach::default();
        let fake = fake_device("5BA2");
        reach.ports.lock().unwrap().extend([
            (name.into(), fake.clone()),
            ("COM9".into(), fake_device("7C1F")),
        ]);
        let found = FoundDevices::idling(Arc::new(reach), Duration::from_secs(3600));
        let port = fake.clone();
        // Held by nobody: this function's caller, the page's port and the
        // opener know the device.
        let free = 3;
        let opener: TestOpener = Arc::new(move |_, config, sink| {
            if Arc::strong_count(&port) > free {
                let busy = serialport::Error::new(serialport::ErrorKind::NoDevice, "busy");
                return Err(slotpilot_cc_osrp::OpenError::Port(busy).into());
            }
            slotpilot_cc_osrp::start(
                Tap::new(FakeDevice::connect(&port).unwrap(), sink),
                config,
                slotpilot_cc_osrp::Options::default(),
            )
            .map(Opened::from)
            .map_err(Failure::from)
        });
        let timing = TestTiming {
            idle_stop: WAIT,
            port_retry: Duration::from_millis(500),
        };
        let test = ConnectorTest::new(Links::default(), opener, timing).beside(found.clone());
        (test, found, fake)
    }

    fn osrp_on(port: &str) -> TestSpec {
        TestSpec::Hardware {
            device: Device::Osrp(port.into()),
        }
    }

    #[test]
    fn a_test_takes_the_device_from_the_devices_page_until_it_ends() {
        let (test, found, fake) = beside_the_page("COM7");
        let page = DeviceTarget::Serial("COM7".into());
        drop(found.open(&page).unwrap());
        test.start(osrp_on("com7"), false, None).unwrap();
        let status = wait_for(&test, |s| s.state != TestState::Connecting);
        assert_eq!(status.state, TestState::Connected, "{:?}", status.entries);
        assert_eq!(fake.lock().unwrap().received_starting("BYE").len(), 1);
        // A page still open does not take it back, but manages others.
        assert!(matches!(found.open(&page), Err(ManageError::InTest)));
        let by_uid = DeviceTarget::Ble("5BA2".into());
        assert!(matches!(found.open(&by_uid), Err(ManageError::InTest)));
        assert!(found.open(&DeviceTarget::Serial("COM9".into())).is_ok());
        assert_eq!(test.status(0).state, TestState::Connected);
        test.stop().unwrap();
        assert!(found.open(&page).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_test_takes_the_port_the_page_knows_by_another_name() {
        let folder = tempfile::tempdir().unwrap();
        let port = folder.path().join("ttyACM0");
        let by_id = folder.path().join("usb-Espressif-if00");
        std::fs::write(&port, "").unwrap();
        std::os::unix::fs::symlink(&port, &by_id).unwrap();
        let (test, found, _fake) = beside_the_page(by_id.to_str().unwrap());
        let page = DeviceTarget::Serial(by_id.to_str().unwrap().into());
        drop(found.open(&page).unwrap());
        test.start(osrp_on(port.to_str().unwrap()), false, None)
            .unwrap();
        let status = wait_for(&test, |s| s.state != TestState::Connecting);
        assert_eq!(status.state, TestState::Connected, "{:?}", status.entries);
        assert!(matches!(found.open(&page), Err(ManageError::InTest)));
    }

    #[test]
    fn a_test_never_cuts_off_an_update_or_what_the_page_is_doing() {
        let (test, found, fake) = beside_the_page("COM7");
        let page = DeviceTarget::Serial("COM7".into());
        let working = found.open(&page).unwrap();
        assert_eq!(
            test.start(osrp_on("COM7"), false, None),
            Err(TestError::DeviceBusy)
        );
        assert!(working.controller.ended().is_none());
        drop(working);
        let updating = Arc::new(AtomicBool::new(true));
        let busy = updating.clone();
        found.set_rules(
            Arc::new(|| true),
            Arc::new(move || busy.load(Ordering::SeqCst)),
            Arc::new(|_, _| false),
        );
        assert_eq!(
            test.start(osrp_on("COM7"), false, None),
            Err(TestError::UpdateRunning)
        );
        // Refused, so nothing is taken from the page.
        assert!(found.open(&page).is_ok());
        assert!(fake.lock().unwrap().received_starting("BYE").is_empty());
        updating.store(false, Ordering::SeqCst);
        test.start(osrp_on("COM7"), false, None).unwrap();
        wait_for(&test, |s| s.state == TestState::Connected);
    }

    #[test]
    fn reading_pins_takes_the_device_from_the_devices_page() {
        let (test, found, fake) = beside_the_page("COM7");
        let port = fake.clone();
        let test = test.describing(Arc::new(move |_| {
            let port = port.clone();
            Box::new(slotpilot_cc_osrp::Unconnected::new(move || {
                let stream = FakeDevice::connect(&port).unwrap();
                Ok((stream, slotpilot_cc_osrp::Options::default()))
            }))
        }));
        let page = DeviceTarget::Serial("COM7".into());
        let attach = Attach::Device(Device::Osrp("com7".into()));
        let working = found.open(&page).unwrap();
        assert_eq!(
            test.read_pins(&attach),
            Err(ReadError::Refused(TestError::DeviceBusy))
        );
        assert!(working.controller.ended().is_none());
        drop(working);
        let info = test.read_pins(&attach).unwrap();
        assert_eq!(info.device_id.as_deref(), Some("5BA2"));
        assert!(fake.lock().unwrap().received_starting("CFG").is_empty());
        // It can be managed again at once.
        assert!(found.open(&page).is_ok());
    }
}
