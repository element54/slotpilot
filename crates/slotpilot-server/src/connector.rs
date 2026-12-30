//! The connections to the devices the chosen track profile names: the
//! simulator, the Cockpit-XP controller on a serial port, the Cockpit-XP USB box, an
//! OSRP device on a serial port, on the network or over Bluetooth LE, the
//! GPIO pins of the Raspberry Pi the service runs on, an LED start light on
//! a serial port, a Carrera Digital Control Unit, or a
//! Bepfe-Impulselektronik on a serial port.
//!
//! Each device has a [`Link`] of its own, kept in [`Links`], and a thread
//! ([`run`]) that opens its controller, hands its events to the service and
//! opens it again when the profile asks for another one or the connection
//! breaks. The link tells the thread what is wanted and keeps what state
//! the connection is in, for race control.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use slotpilot_cc::{Connection, Controller, Interruption, TrackEvent};
use slotpilot_cc_adalight as adalight;
use slotpilot_cc_bepfe as bepfe;
use slotpilot_cc_carrera_cu as carrera_cu;
use slotpilot_cc_cockpitxp::{due, usbbox};
use slotpilot_cc_osrp as osrp;
use slotpilot_cc_rpigpio as rpigpio;
use slotpilot_core::LockExt;
use slotpilot_core::start_lights::DRAG_AMBERS;
use slotpilot_store::{ControllerKind, OsrpTarget};

pub use crate::carrera_cu::CuBluetooth;
pub use crate::osrp_ble::OsrpBluetooth;
pub use crate::osrp_net::OsrpNetwork;
use slotpilot_cc_sim::{SimOptions, Simulator};
use slotpilot_cc_wiring::{
    ChaosButton, LaneConfig, LedLamps, LedLight, ReadyButton, RefuelInputs, SpeedTrapInputs,
    StartLightOutputs, Tap, WiringConfig,
};
use slotpilot_store::{
    BepfeLight, BepfeRelays, ButtonKind, ControllerChoice, DeviceProfile, InputPin, LaneRefuel,
    MAX_RED_LIGHTS, SpeedTrap, StartLight, TrackProfile,
};

use crate::controller_log::ControllerLog;
use crate::devices::{DeviceId, connection_of, match_devices};
use crate::protocol::{ControllerError, DeviceState};

/// How long to wait between attempts to open a controller that failed.
pub const RETRY: Duration = Duration::from_secs(3);
/// How short the pause between two such attempts may get, see [`pause_after`].
const SHORTEST_PAUSE: Duration = Duration::from_millis(500);
/// How long a break the connector bridges must last, from when it noticed
/// it, before race control is told.
const SHOW_BREAK_AFTER: Duration = Duration::from_millis(500);
/// How long race control is told of a break at least, so that one healed
/// right after does not flash up.
const SHOW_BREAK_FOR: Duration = Duration::from_secs(1);
/// How often the reader looks whether another controller is wanted.
const CHECK_EVERY: Duration = Duration::from_millis(50);

/// A wired controller and where to find it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Device {
    /// The Arduino Due controller on this serial port.
    CockpitXpDue(String),
    /// The USB box with this box number, or without one the only box
    /// plugged in.
    CockpitXpUsbBox(Option<u8>),
    /// An OSRP device on this serial port.
    Osrp(String),
    /// An OSRP device on the network.
    OsrpTcp(OsrpTarget),
    /// The OSRP device with this uid over Bluetooth LE.
    OsrpBle(String),
    /// The GPIO pins of the Raspberry Pi the service runs on.
    RpiGpio,
    /// An LED start light on this serial port.
    Adalight(String),
    /// A Carrera Digital Control Unit on its cable at this serial port.
    CarreraCu(String),
    /// A Carrera Digital Control Unit over Bluetooth LE at this address,
    /// else the first one found.
    CarreraCuBle(Option<String>),
    /// A Bepfe-Impulselektronik on the serial port `port`, with how its
    /// relays are switched and the start light plugged into it: changing
    /// one connects it anew.
    Bepfe {
        port: String,
        relays: BepfeRelays,
        start_light: Option<BepfeLight>,
    },
}

impl Device {
    /// What kind of controller it is.
    pub fn kind(&self) -> ControllerKind {
        match self {
            Device::CockpitXpDue(_) => ControllerKind::CockpitXpDue,
            Device::CockpitXpUsbBox(_) => ControllerKind::CockpitXpUsbBox,
            Device::Osrp(_) => ControllerKind::OsrpSerial,
            Device::OsrpTcp(_) => ControllerKind::OsrpTcp,
            Device::OsrpBle(_) => ControllerKind::OsrpBle,
            Device::RpiGpio => ControllerKind::RpiGpio,
            Device::Adalight(_) => ControllerKind::Adalight,
            Device::CarreraCu(_) => ControllerKind::CarreraCuSerial,
            Device::CarreraCuBle(_) => ControllerKind::CarreraCuBle,
            Device::Bepfe { .. } => ControllerKind::Bepfe,
        }
    }

    /// The serial port, for a device on one.
    pub fn port(&self) -> Option<&str> {
        match self {
            Device::CockpitXpDue(port)
            | Device::Osrp(port)
            | Device::Adalight(port)
            | Device::CarreraCu(port)
            | Device::Bepfe { port, .. } => Some(port),
            Device::CockpitXpUsbBox(_)
            | Device::OsrpTcp(_)
            | Device::OsrpBle(_)
            | Device::RpiGpio
            | Device::CarreraCuBle(_) => None,
        }
    }

    /// The box number asked for, for a USB box.
    pub fn box_number(&self) -> Option<u8> {
        match self {
            Device::CockpitXpUsbBox(number) => *number,
            _ => None,
        }
    }

    /// The network address asked for, `host:port` (an IPv6 address in
    /// brackets).
    pub fn address(&self) -> Option<String> {
        match self {
            Device::OsrpTcp(target @ OsrpTarget::Address { .. }) => Some(target.to_string()),
            _ => None,
        }
    }

    /// The uid of a device asked for by it.
    pub fn uid(&self) -> Option<&str> {
        match self {
            Device::OsrpTcp(OsrpTarget::Uid(uid)) | Device::OsrpBle(uid) => Some(uid),
            _ => None,
        }
    }
}

/// A serial port's name in the one spelling it is compared in: a COM port
/// in upper case without `\\.\` before it, macOS's `/dev/tty.X` as
/// `/dev/cu.X`, any other as it is (links are not resolved).
pub fn plain_port(name: &str) -> String {
    let name = name.strip_prefix(r"\\.\").unwrap_or(name);
    let is_com = name
        .get(..3)
        .is_some_and(|start| start.eq_ignore_ascii_case("COM"))
        && name.len() > 3
        && name[3..].chars().all(|c| c.is_ascii_digit());
    if is_com {
        return name.to_ascii_uppercase();
    }
    match name.strip_prefix("/dev/tty.") {
        Some(rest) => format!("/dev/cu.{rest}"),
        None => name.to_owned(),
    }
}

/// Whether two serial port names name the same port: the same name, a
/// COM port in any case and with or without `\\.\` before it (never
/// opened to tell), macOS's `/dev/tty.X` and `/dev/cu.X`, or the same
/// device once links such as `/dev/serial/by-id/…` are resolved.
pub fn same_port(a: &str, b: &str) -> bool {
    let (a, b) = (plain_port(a), plain_port(b));
    if a == b {
        return true;
    }
    if !a.starts_with('/') || !b.starts_with('/') {
        return false;
    }
    match (std::fs::canonicalize(&a), std::fs::canonicalize(&b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// The controller a track profile asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    /// The simulator, playing the controller `SimOptions` say.
    Simulator(SimOptions),
    /// A real device instead of the simulator: a Cockpit-XP controller or an
    /// OSRP device, wired as `config` says (boxed, as it is far larger
    /// than the others).
    Hardware {
        device: Device,
        config: Box<WiringConfig>,
    },
    /// The profile cannot be used with its controller, e.g. a lane without
    /// a sensor; the parser lets no such profile through.
    Unusable(ControllerKind, ControllerError, String),
}

impl Wanted {
    fn kind(&self) -> ControllerKind {
        match self {
            Wanted::Simulator(_) => ControllerKind::Simulator,
            Wanted::Hardware { device, .. } => device.kind(),
            Wanted::Unusable(kind, ..) => *kind,
        }
    }

    fn device(&self) -> Option<&Device> {
        match self {
            Wanted::Hardware { device, .. } => Some(device),
            _ => None,
        }
    }

    fn port(&self) -> Option<String> {
        self.device().and_then(Device::port).map(str::to_owned)
    }

    fn box_number(&self) -> Option<u8> {
        self.device().and_then(Device::box_number)
    }

    fn address(&self) -> Option<String> {
        self.device().and_then(Device::address)
    }

    fn uid(&self) -> Option<String> {
        self.device().and_then(Device::uid).map(str::to_owned)
    }
}

/// What a controller choice comes to: the simulator, or a wired controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attach {
    Simulator(SimOptions),
    Device(Device),
}

impl Attach {
    /// What `choice` comes to.
    pub fn of(choice: &ControllerChoice) -> Attach {
        let device = match choice {
            ControllerChoice::Simulator(options) => {
                return Attach::Simulator(SimOptions {
                    halts: options.halts,
                    own_start_lights: options.own_start_lights,
                });
            }
            ControllerChoice::CockpitXpDue { port } => Device::CockpitXpDue(port.clone()),
            ControllerChoice::CockpitXpUsbBox { box_number } => {
                Device::CockpitXpUsbBox(*box_number)
            }
            ControllerChoice::OsrpSerial { port } => Device::Osrp(port.clone()),
            ControllerChoice::OsrpTcp { target } => Device::OsrpTcp(target.clone()),
            ControllerChoice::OsrpBle { uid } => Device::OsrpBle(uid.clone()),
            ControllerChoice::RpiGpio => Device::RpiGpio,
            ControllerChoice::Adalight { port, .. } => Device::Adalight(port.clone()),
            ControllerChoice::CarreraCuSerial { port } => Device::CarreraCu(port.clone()),
            ControllerChoice::CarreraCuBle { address } => Device::CarreraCuBle(address.clone()),
            ControllerChoice::Bepfe {
                port,
                relays,
                start_light,
            } => Device::Bepfe {
                port: port.clone(),
                relays: *relays,
                start_light: *start_light,
            },
        };
        Attach::Device(device)
    }
}

/// What the main device of `track` comes to, as [`wanted_devices`] says.
#[cfg(test)]
pub fn wanted(track: &TrackProfile) -> Wanted {
    wanted_device(track, track.main_device())
}

/// Every device `track` asks for, in the profile's order, each with its
/// own wiring: every lane of the track (so lanes are counted alike on all
/// devices) with only the pins on that device, the chaos inputs on it and
/// its start lights. A device whose wiring cannot be used is
/// [`Wanted::Unusable`], naming why, rather than run without a part of it.
/// Timing inputs may be on any device: their times are put on the main
/// device's clock.
pub fn wanted_devices(track: &TrackProfile) -> Vec<(DeviceId, Wanted)> {
    track
        .devices
        .iter()
        .map(|device| (device.id, wanted_device(track, device)))
        .collect()
}

/// What `profile`, a device of `track`, comes to.
fn wanted_device(track: &TrackProfile, profile: &DeviceProfile) -> Wanted {
    let id = profile.id;
    let refuse = |detail: String| {
        Wanted::Unusable(profile.connection.kind(), ControllerError::Wiring, detail)
    };
    let device = match Attach::of(&profile.connection) {
        Attach::Simulator(options) => return Wanted::Simulator(options),
        Attach::Device(device) => device,
    };
    if profile.connection.is_led_light() {
        // It has no pins, so a change of the lanes leaves it connected.
        let mut config = WiringConfig::new(Vec::new());
        config.led_light = led_light(profile);
        return Wanted::Hardware {
            device,
            config: Box::new(config),
        };
    }
    // On real hardware every timing input must be wired, on whichever
    // device; a simulated track needs none.
    let real = track.main_device().connection.wires_lanes();
    let here = |pin: InputPin| (pin.device == id).then(|| pins::input(pin));
    let mut lanes = Vec::with_capacity(track.lanes.len());
    for (number, lane) in (1..).zip(&track.lanes) {
        if real && lane.sensor.is_none() {
            return refuse(format!("lane {number} has no sensor"));
        }
        let refuel = match lane.refuel {
            LaneRefuel::StartFinish | LaneRefuel::Nowhere => None,
            LaneRefuel::Sensor { sensor: Some(pin) } => here(pin).map(RefuelInputs::Sensor),
            LaneRefuel::Zone {
                entry: Some(entry),
                exit: Some(exit),
            } => here(entry)
                .zip(here(exit))
                .map(|(entry, exit)| RefuelInputs::Zone { entry, exit }),
            LaneRefuel::Sensor { .. } | LaneRefuel::Zone { .. } if real => {
                return refuse(format!("lane {number} has no inputs for its refuel point"));
            }
            LaneRefuel::Sensor { .. } | LaneRefuel::Zone { .. } => None,
        };
        // Every timing point keeps its place, `None` where it is not on
        // this device, so the sectors keep their numbers.
        let mut timing_points = Vec::with_capacity(lane.timing_points.len());
        for point in &lane.timing_points {
            match point.sensor {
                Some(pin) => timing_points.push(here(pin)),
                None if real => {
                    return refuse(format!("lane {number} has a timing point without a sensor"));
                }
                None => timing_points.push(None),
            }
        }
        let speed_trap = match lane.speed_trap {
            None | Some(SpeedTrap::Sector { .. }) => None,
            Some(SpeedTrap::Sensors {
                entry: Some(entry),
                exit: Some(exit),
                ..
            }) => here(entry)
                .zip(here(exit))
                .map(|(entry, exit)| SpeedTrapInputs { entry, exit }),
            Some(SpeedTrap::Sensors { .. }) if real => {
                return refuse(format!("lane {number} has no inputs for its speed trap"));
            }
            Some(SpeedTrap::Sensors { .. }) => None,
        };
        lanes.push(LaneConfig {
            sensor: lane.sensor.and_then(here),
            power: lane.power.filter(|pin| pin.device == id).map(pins::output),
            refuel,
            timing_points,
            speed_trap,
        });
    }
    let mut config = WiringConfig::new(lanes);
    config.chaos_buttons = track
        .chaos_buttons()
        .filter_map(|button| {
            here(button.pin()).map(|pin| ChaosButton {
                input: pin,
                lane: button.lane,
                switch: button.kind == ButtonKind::Switch,
            })
        })
        .collect();
    // Numbered by their place among this device's, as their events are.
    config.start_buttons = track
        .start_buttons()
        .filter_map(|button| here(button.pin()))
        .collect();
    config.start_hold = track.start_button_hold;
    config.ready_buttons = track
        .ready_buttons()
        .filter_map(|button| {
            let lane = button.lane?;
            here(button.pin()).map(|input| ReadyButton { input, lane })
        })
        .collect();
    config.start_lights = profile
        .start_lights
        .iter()
        .filter_map(|light| match light {
            StartLight::Outputs {
                light_type,
                red,
                green,
                yellow,
                ambers,
                ..
            } => Some(StartLightOutputs {
                light_type: *light_type,
                red: red.iter().copied().map(pins::lamp).collect(),
                yellow: yellow.map(pins::lamp),
                ambers: ambers.iter().copied().map(pins::lamp).collect(),
                green: green.map(pins::lamp),
            }),
            // Only an LED light has one.
            StartLight::Leds(_) => None,
        })
        .collect();
    // The track profile keeps pins in each device's range; what is left to
    // check is that no output is wired twice.
    if let Err(error) = config.validate(u8::MAX, u8::MAX) {
        return refuse(format!("device \"{id}\": {error}"));
    }
    Wanted::Hardware {
        device,
        config: Box::new(config),
    }
}

/// The LED start light of `profile`, its LEDs in the order they are wired;
/// `None` if it has none, which the parser refuses.
fn led_light(profile: &DeviceProfile) -> Option<LedLight> {
    let ControllerChoice::Adalight {
        baud, switch_wled, ..
    } = profile.connection
    else {
        return None;
    };
    let light = profile.start_lights.iter().find_map(|light| match light {
        StartLight::Leds(light) => Some(light),
        StartLight::Outputs { .. } => None,
    })?;
    let mut cells = vec![LedLamps::default(); light.shape.count()];
    let mut mark = |lamp: &[u16], set: &dyn Fn(&mut LedLamps)| {
        for &cell in lamp {
            if let Some(cell) = usize::from(cell)
                .checked_sub(1)
                .and_then(|index| cells.get_mut(index))
            {
                set(cell);
            }
        }
    };
    for (index, lamp) in light.red.iter().enumerate().take(MAX_RED_LIGHTS) {
        mark(lamp, &|cell| cell.red[index] = true);
    }
    mark(&light.green, &|cell| cell.green = true);
    mark(&light.yellow, &|cell| cell.yellow = true);
    for (index, lamp) in light.ambers.iter().enumerate().take(DRAG_AMBERS.into()) {
        mark(lamp, &|cell| cell.ambers[index] = true);
    }
    Some(LedLight {
        light_type: light.light_type,
        leds: light
            .shape
            .wired_cells()
            .into_iter()
            .map(|cell| cells[usize::from(cell) - 1])
            .collect(),
        brightness: light.brightness,
        baud,
        switch_wled,
    })
}

/// Turns the pins of a stored track profile into the wiring's runtime
/// pins. The two sets of types are kept apart on purpose: the store's
/// (`Level`, `InputPin`, `OutputPin`) are the file format, with serde; the
/// wiring's (`Level`, `Input`, `Output`) are what the connectors run on,
/// without serde. Neither crate depends on the other, so no `From` impl can
/// join them; these functions do it in one place.
mod pins {
    use slotpilot_cc_wiring::{Input, Level, Output};
    use slotpilot_store::{InputPin, LampOutput, OutputPin};

    pub(super) fn level(level: slotpilot_store::Level) -> Level {
        match level {
            slotpilot_store::Level::Low => Level::Low,
            slotpilot_store::Level::High => Level::High,
        }
    }

    pub(super) fn input(pin: InputPin) -> Input {
        Input {
            number: pin.input,
            active: level(pin.active),
        }
    }

    pub(super) fn output(pin: OutputPin) -> Output {
        Output {
            number: pin.output,
            on: level(pin.on),
        }
    }

    pub(super) fn lamp(lamp: LampOutput) -> Output {
        Output {
            number: lamp.output,
            on: level(lamp.on),
        }
    }
}

/// Why a controller is not connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub error: ControllerError,
    /// The system's own words, for finding the cause.
    pub detail: Option<String>,
}

/// Why a serial port could not be opened: `Access` when the system refused
/// it to the service (on Linux the user not in the port's group), else
/// `Port`.
pub(crate) fn port_failure(error: &serialport::Error) -> ControllerError {
    match error.kind() {
        serialport::ErrorKind::Io(std::io::ErrorKind::PermissionDenied) => ControllerError::Access,
        _ => ControllerError::Port,
    }
}

impl From<due::OpenError> for Failure {
    fn from(error: due::OpenError) -> Failure {
        use due::OpenError;
        let code = match &error {
            OpenError::Port(e) => port_failure(e),
            OpenError::Io(_) => ControllerError::Io,
            OpenError::NoAnswer => ControllerError::NoAnswer,
            OpenError::UnknownBoard(_) => ControllerError::UnknownBoard,
            OpenError::Config(_) => ControllerError::Wiring,
        };
        Failure {
            error: code,
            detail: Some(error.to_string()),
        }
    }
}

impl From<usbbox::OpenError> for Failure {
    fn from(error: usbbox::OpenError) -> Failure {
        use std::io::ErrorKind;
        use usbbox::OpenError;
        let code = match &error {
            OpenError::NotFound | OpenError::NoSuchBox(_) => ControllerError::NotFound,
            OpenError::SeveralBoxes(_) => ControllerError::SeveralBoxes,
            OpenError::Io(e) if e.kind() == ErrorKind::PermissionDenied => ControllerError::Access,
            OpenError::Io(e) if e.kind() == ErrorKind::TimedOut => ControllerError::NoAnswer,
            OpenError::Io(_) | OpenError::Answer(_) => ControllerError::Io,
            OpenError::UnknownKind(_) => ControllerError::UnknownBoard,
            OpenError::Config(_) => ControllerError::Wiring,
        };
        Failure {
            error: code,
            detail: Some(error.to_string()),
        }
    }
}

impl From<rpigpio::OpenError> for Failure {
    fn from(error: rpigpio::OpenError) -> Failure {
        use rpigpio::OpenError;
        let code = match &error {
            OpenError::NotAvailable | OpenError::NoChip => ControllerError::GpioMissing,
            OpenError::Access(_) => ControllerError::GpioAccess,
            OpenError::InUse { .. } => ControllerError::GpioInUse,
            OpenError::Twice(_) | OpenError::NoPullDown(_) | OpenError::Config(_) => {
                ControllerError::Wiring
            }
            OpenError::Io(_) => ControllerError::Io,
        };
        Failure {
            error: code,
            detail: Some(error.to_string()),
        }
    }
}

impl From<adalight::OpenError> for Failure {
    fn from(error: adalight::OpenError) -> Failure {
        use adalight::OpenError;
        let code = match &error {
            OpenError::Port(e) => port_failure(e),
            OpenError::Io(_) => ControllerError::Io,
            OpenError::NoLeds => ControllerError::Wiring,
        };
        Failure {
            error: code,
            detail: Some(error.to_string()),
        }
    }
}

impl From<bepfe::OpenError> for Failure {
    fn from(error: bepfe::OpenError) -> Failure {
        use bepfe::OpenError;
        let code = match &error {
            OpenError::Port(e) => port_failure(e),
            OpenError::Io(_) => ControllerError::Io,
            OpenError::NoAnswer => ControllerError::NoAnswer,
            OpenError::Config(_) | OpenError::Unsupported(_) => ControllerError::Wiring,
        };
        Failure {
            error: code,
            detail: Some(error.to_string()),
        }
    }
}

/// How the connector is to treat a Bepfe-Impulselektronik that a track
/// profile says to have `relays` and `start_light`.
pub(crate) fn bepfe_options(
    relays: BepfeRelays,
    start_light: Option<BepfeLight>,
) -> bepfe::Options {
    bepfe::Options {
        relays: match relays {
            BepfeRelays::Standard => bepfe::RelayVariant::Standard,
            BepfeRelays::Classic => bepfe::RelayVariant::Classic,
        },
        start_light: match start_light {
            None => bepfe::StartLight::None,
            Some(BepfeLight::FiveReds) => bepfe::StartLight::FiveReds,
            Some(BepfeLight::FourRedsGreen) => bepfe::StartLight::FourRedsGreen,
            Some(BepfeLight::RedGreen) => bepfe::StartLight::RedGreen,
        },
        timing: bepfe::Timing::default(),
    }
}

impl From<osrp::OpenError> for Failure {
    fn from(error: osrp::OpenError) -> Failure {
        use osrp::{BleError, OpenError};
        use std::io::ErrorKind;
        let code = match &error {
            OpenError::Port(e) => port_failure(e),
            OpenError::Connect(_) => ControllerError::Unreachable,
            OpenError::Ble(e) => match e {
                BleError::Unavailable(_) => ControllerError::BluetoothUnavailable,
                BleError::Subscribe(_) => ControllerError::NotPaired,
                BleError::NotFound { .. } | BleError::NotNow => ControllerError::NotInRange,
                BleError::Connect(_) => ControllerError::Unreachable,
            },
            OpenError::NotFound(_) => ControllerError::NotAnnounced,
            OpenError::WrongDevice { .. } => ControllerError::WrongDevice,
            OpenError::Io(e) if e.kind() == ErrorKind::PermissionDenied => ControllerError::Access,
            OpenError::Io(_) | OpenError::Refused(..) | OpenError::Malformed(_) => {
                ControllerError::Io
            }
            OpenError::NoAnswer => ControllerError::NoAnswer,
            OpenError::OldFirmware => ControllerError::OldFirmware,
            OpenError::Incompatible(_) => ControllerError::UnknownBoard,
            OpenError::Missing(_) | OpenError::Pin(..) => ControllerError::Wiring,
        };
        Failure {
            error: code,
            detail: Some(error.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    Connecting,
    Connected,
    Failed(Failure),
    /// A connector test, a firmware update or a restart of the device has
    /// the port.
    Suspended(Suspension),
}

/// What a link is suspended for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Suspension {
    Test,
    Update,
}

struct Inner {
    /// The track profile's id of the wanted device.
    device: DeviceId,
    wanted: Wanted,
    /// What was found on connecting that the profile may leave out.
    found: Found,
    /// Counts the changes of `wanted`, so the reader notices them.
    generation: u64,
    state: State,
    /// The break of the connection race control is told of.
    interruption: Option<Interruption>,
    /// The device says its relays cannot take the power from the track.
    power_bypassed: bool,
    stopped: bool,
    /// A connector test runs: no controller is opened meanwhile.
    suspended: bool,
    /// Whether the device is the track's main device, for which the
    /// simulator stands in while a connector test runs.
    main: bool,
    /// The OSRP device connected now, for its information and settings.
    /// Held weakly, so that it never keeps a device's connection alive
    /// once the connection thread and the race have let go of it; cleared
    /// too as soon as something else is wanted or a connector test runs.
    osrp: Option<Weak<osrp::OsrpController>>,
    /// The LED start light connected now, to test its lamps; held and
    /// cleared like `osrp`.
    leds: Option<Weak<adalight::AdalightController>>,
    /// The Control Unit connected now, for its state; held and cleared
    /// like `osrp`.
    cu: Option<Weak<carrera_cu::CuController>>,
}

/// How the connection to the wanted device stands, with where it is: as
/// the track profile names it, or as found once connected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkStatus {
    pub kind: ControllerKind,
    pub port: Option<String>,
    pub box_number: Option<u8>,
    pub address: Option<String>,
    pub uid: Option<String>,
    pub state: DeviceState,
    /// Why it is not connected, if it failed.
    pub error: Option<ControllerError>,
    /// The system's own words about the failure.
    pub detail: Option<String>,
    /// The break of the connection the connector is bridging, once it
    /// lasts; the device counts as connected meanwhile.
    pub interruption: Option<Interruption>,
    /// What an OSRP device held when connected, if not its configuration.
    pub found_config: Option<crate::protocol::FoundConfig>,
    /// A Carrera Control Unit's state, while connected.
    pub control_unit: Option<crate::protocol::ControlUnitDto>,
    /// The device says that the track has power past its relays, so that
    /// they cannot stop the cars.
    pub power_bypassed: bool,
}

/// What controller is wanted and how the connection to it stands; shared
/// between the service and the thread that keeps the connection.
#[derive(Clone)]
pub struct Link {
    inner: Arc<(Mutex<Inner>, Condvar)>,
    /// The device's id once more, for the controller log, under a lock of
    /// its own: it is read wherever something is logged.
    name: Arc<Mutex<DeviceId>>,
}

impl Default for Link {
    /// The simulator, which is always there, under the id it has while it
    /// stands in ([`crate::devices::stand_in`]).
    fn default() -> Link {
        Link {
            name: Arc::new(Mutex::new(crate::devices::stand_in())),
            inner: Arc::new((
                Mutex::new(Inner {
                    device: crate::devices::stand_in(),
                    wanted: Wanted::Simulator(SimOptions::default()),
                    found: Found::default(),
                    osrp: None,
                    leds: None,
                    cu: None,
                    generation: 0,
                    state: State::Connected,
                    interruption: None,
                    power_bypassed: false,
                    stopped: false,
                    suspended: false,
                    main: true,
                }),
                Condvar::new(),
            )),
        }
    }
}

impl Link {
    /// A link to device `device` of the track, the main device if `main`,
    /// connecting as `wanted` says once a thread keeps it.
    pub fn new(device: DeviceId, wanted: Wanted, main: bool) -> Link {
        Link {
            name: Arc::new(Mutex::new(device)),
            inner: Arc::new((
                Mutex::new(Inner {
                    device,
                    wanted,
                    found: Found::default(),
                    osrp: None,
                    leds: None,
                    cu: None,
                    generation: 0,
                    state: State::Connecting,
                    interruption: None,
                    power_bypassed: false,
                    stopped: false,
                    suspended: false,
                    main,
                }),
                Condvar::new(),
            )),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.0.lock_or_recover()
    }

    /// The id the track profile gives the device, always the one it has
    /// now.
    pub fn name(&self) -> Arc<Mutex<DeviceId>> {
        self.name.clone()
    }

    /// The id the track profile gives the device now, unless something
    /// else is wanted than at `generation`.
    fn device_at(&self, generation: u64) -> Option<DeviceId> {
        let inner = self.lock();
        (inner.generation == generation).then_some(inner.device)
    }

    /// Whether the device is the track's main device.
    pub fn is_main(&self) -> bool {
        self.lock().main
    }

    /// Makes the device the track's main device, or not.
    fn set_main(&self, main: bool) {
        self.lock().main = main;
    }

    /// Asks for another controller, device `device` of the track. If it
    /// is the one wanted already, it stays connected and only goes by
    /// `device` from now on (the session renames its device the same way
    /// when another track is chosen).
    pub fn want(&self, device: DeviceId, wanted: Wanted) {
        let mut inner = self.lock();
        inner.device = device;
        *self.name.lock_or_recover() = device;
        if inner.wanted == wanted {
            return;
        }
        inner.wanted = wanted;
        inner.generation += 1;
        inner.osrp = None;
        inner.leds = None;
        inner.cu = None;
        if !inner.suspended {
            inner.state = State::Connecting;
        }
        self.inner.1.notify_all();
    }

    /// Closes the controller while a connector test runs (`true`), so
    /// that the test may open its port, and opens it again after (`false`).
    pub fn suspend(&self, suspended: bool) {
        self.set_suspended(suspended.then_some(Suspension::Test));
    }

    /// Closes the controller as [`suspend`](Self::suspend) does, for a
    /// firmware update of the device, so that its state says so.
    pub fn suspend_for_update(&self) {
        self.set_suspended(Some(Suspension::Update));
    }

    fn set_suspended(&self, suspension: Option<Suspension>) {
        let suspended = suspension.is_some();
        let mut inner = self.lock();
        if inner.suspended == suspended {
            return;
        }
        inner.suspended = suspended;
        inner.generation += 1;
        inner.osrp = None;
        inner.leds = None;
        inner.cu = None;
        inner.state = suspension.map_or(State::Connecting, State::Suspended);
        self.inner.1.notify_all();
    }

    /// Whether the connection of this link may be `device`, so that a
    /// connector test of `device` must have it closed: the same serial
    /// port, the same USB box (or a box without a number on either side,
    /// which may be any), an OSRP device with the same uid or address, as
    /// the profile names it or as found on connecting, or the Raspberry
    /// Pi's own pins. Never for the
    /// simulator, which has no connection to share.
    fn may_be(&self, device: &Device) -> bool {
        let inner = self.lock();
        let Some(own) = inner.wanted.device() else {
            return false;
        };
        let connected = inner.state == State::Connected;
        let same_port = own
            .port()
            .zip(device.port())
            .is_some_and(|(a, b)| same_port(a, b));
        let same_box = matches!(
            (own, device),
            (Device::CockpitXpUsbBox(a), Device::CockpitXpUsbBox(b))
                if a.is_none() || b.is_none() || a == b
        );
        let uid = device.uid();
        let found_uid = connected
            .then(|| inner.osrp.as_ref().and_then(Weak::upgrade))
            .flatten()
            .map(|osrp| osrp.hello().uid.clone());
        let same_uid = uid.is_some_and(|uid| {
            own.uid()
                .into_iter()
                .chain(found_uid.as_deref())
                .any(|own| own.eq_ignore_ascii_case(uid))
        });
        let address = device.address();
        let found_address = connected.then(|| inner.found.address.clone()).flatten();
        let same_address = address.is_some_and(|address| {
            own.address()
                .into_iter()
                .chain(found_address)
                .any(|own| own.eq_ignore_ascii_case(&address))
        });
        let same_pins = (own, device) == (&Device::RpiGpio, &Device::RpiGpio);
        // One Control Unit over Bluetooth LE may be the one found first.
        let same_cu = matches!(
            (own, device),
            (Device::CarreraCuBle(a), Device::CarreraCuBle(b))
                if a.is_none() || b.is_none() || a.as_deref().zip(b.as_deref()).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
        );
        same_port || same_box || same_uid || same_address || same_pins || same_cu
    }

    /// The device the chosen track profile names, if it names one.
    pub fn wanted_device(&self) -> Option<Device> {
        self.lock().wanted.device().cloned()
    }

    /// Whether the wanted OSRP device runs a firmware of an older OSRP,
    /// to be updated over USB.
    pub fn old_firmware(&self) -> bool {
        let inner = self.lock();
        !inner.suspended
            && matches!(&inner.state, State::Failed(failure) if failure.error == ControllerError::OldFirmware)
    }

    /// Ends the thread that keeps the connection, which closes the
    /// controller (an OSRP device with `BYE`): the device is no
    /// longer wanted, the service shuts down, or a test is over.
    pub fn stop(&self) {
        let mut inner = self.lock();
        inner.stopped = true;
        inner.generation += 1;
        self.inner.1.notify_all();
    }

    /// Whether the wanted controller is connected, so a run can start.
    pub fn connected(&self) -> bool {
        self.lock().state == State::Connected
    }

    /// Whether the simulator is the controller, so it may be used.
    pub fn simulated(&self) -> bool {
        let inner = self.lock();
        matches!(inner.wanted, Wanted::Simulator(_)) && !inner.suspended
    }

    /// How the connection stands, for race control.
    pub fn status(&self) -> LinkStatus {
        let inner = self.lock();
        let (state, failure) = match &inner.state {
            State::Connecting => (DeviceState::Connecting, None),
            State::Connected => (DeviceState::Connected, None),
            State::Suspended(Suspension::Test) => (DeviceState::Testing, None),
            State::Suspended(Suspension::Update) => (DeviceState::Updating, None),
            State::Failed(failure) => (DeviceState::Failed, Some(failure.clone())),
        };
        let found = if inner.state == State::Connected {
            inner.found.clone()
        } else {
            Found::default()
        };
        LinkStatus {
            kind: inner.wanted.kind(),
            port: inner.wanted.port(),
            box_number: inner.wanted.box_number().or(found.box_number),
            address: inner.wanted.address().or(found.address),
            uid: inner.wanted.uid(),
            state,
            error: failure.as_ref().map(|failure| failure.error),
            detail: failure.and_then(|failure| failure.detail),
            interruption: inner
                .interruption
                .filter(|_| inner.state == State::Connected),
            found_config: found.found_config,
            control_unit: inner
                .cu
                .as_ref()
                .and_then(Weak::upgrade)
                .filter(|_| inner.state == State::Connected && !inner.suspended)
                .and_then(|cu| control_unit_dto(&cu.state())),
            power_bypassed: inner.power_bypassed && inner.state == State::Connected,
        }
    }

    /// Which device to connect now and what it is; `None` once stopped.
    /// A connector test suspends whatever is wanted.
    fn current(&self) -> Option<(DeviceId, Option<Wanted>, u64)> {
        let inner = self.lock();
        let wanted = (!inner.suspended).then(|| inner.wanted.clone());
        (!inner.stopped).then(|| (inner.device, wanted, inner.generation))
    }

    fn is_current(&self, generation: u64) -> bool {
        self.lock().generation == generation
    }

    /// Sets the state, unless something else is wanted meanwhile.
    fn set_state(&self, generation: u64, state: State) {
        self.set_state_found(generation, state, Found::default());
    }

    /// Sets the state with what was found on connecting.
    fn set_state_found(&self, generation: u64, state: State, found: Found) {
        let mut inner = self.lock();
        if inner.generation == generation {
            if state != State::Connected {
                inner.osrp = None;
                inner.leds = None;
                inner.cu = None;
            }
            inner.state = state;
            inner.interruption = None;
            inner.power_bypassed = false;
            inner.found = found;
        }
    }

    /// Notes the break of the connection race control is told of, or none;
    /// whether that changed.
    fn set_interruption(&self, generation: u64, interruption: Option<Interruption>) -> bool {
        let mut inner = self.lock();
        let changed = inner.generation == generation && inner.interruption != interruption;
        if changed {
            inner.interruption = interruption;
        }
        changed
    }

    /// Notes whether the device's relays cannot take the power from the
    /// track; whether that changed.
    fn set_power_bypassed(&self, generation: u64, bypassed: bool) -> bool {
        let mut inner = self.lock();
        let changed = inner.generation == generation && inner.power_bypassed != bypassed;
        if changed {
            inner.power_bypassed = bypassed;
        }
        changed
    }

    /// Keeps the Control Unit connected for `generation`.
    fn set_cu(&self, generation: u64, cu: Option<Arc<carrera_cu::CuController>>) {
        let mut inner = self.lock();
        if inner.generation == generation {
            inner.cu = cu.as_ref().map(Arc::downgrade);
        }
    }

    /// The Control Unit the chosen track profile names, while it is
    /// connected.
    pub fn control_unit(&self) -> Option<Arc<carrera_cu::CuController>> {
        let inner = self.lock();
        let connected = inner.state == State::Connected && !inner.suspended;
        connected
            .then(|| inner.cu.as_ref().and_then(Weak::upgrade))
            .flatten()
    }

    /// Keeps the LED start light connected for `generation`.
    fn set_leds(&self, generation: u64, leds: Option<Arc<adalight::AdalightController>>) {
        let mut inner = self.lock();
        if inner.generation == generation {
            inner.leds = leds.as_ref().map(Arc::downgrade);
        }
    }

    /// The LED start light the chosen track profile names, while it is
    /// connected.
    pub fn leds(&self) -> Option<Arc<adalight::AdalightController>> {
        let inner = self.lock();
        let connected = inner.state == State::Connected && !inner.suspended;
        connected
            .then(|| inner.leds.as_ref().and_then(Weak::upgrade))
            .flatten()
    }

    /// Keeps the OSRP device connected for `generation`.
    fn set_osrp(&self, generation: u64, osrp: Option<Arc<osrp::OsrpController>>) {
        let mut inner = self.lock();
        if inner.generation == generation {
            inner.osrp = osrp.as_ref().map(Arc::downgrade);
        }
    }

    /// The OSRP device the chosen track profile names, while it is
    /// connected.
    pub fn osrp(&self) -> Option<Arc<osrp::OsrpController>> {
        let inner = self.lock();
        let connected = inner.state == State::Connected && !inner.suspended;
        connected
            .then(|| inner.osrp.as_ref().and_then(Weak::upgrade))
            .flatten()
    }

    /// Stands in for a connected OSRP device, in tests of the pages that
    /// show it.
    #[cfg(test)]
    pub(crate) fn connect_osrp(&self, device: Device, osrp: Arc<osrp::OsrpController>) {
        let mut inner = self.lock();
        inner.wanted = Wanted::Hardware {
            device,
            config: Box::new(osrp.config().clone()),
        };
        inner.state = State::Connected;
        // The test keeps the device, as the race keeps its controller.
        inner.osrp = Some(Arc::downgrade(&osrp));
    }

    /// Stands in for an OSRP device with a firmware of an older OSRP, in
    /// tests of the pages that show it.
    #[cfg(test)]
    pub(crate) fn old_firmware_found(&self) {
        let mut inner = self.lock();
        inner.osrp = None;
        inner.state = State::Failed(Failure {
            error: ControllerError::OldFirmware,
            detail: None,
        });
    }

    /// Waits until something else is wanted, or at most `timeout`.
    fn wait_for_change(&self, generation: u64, timeout: Option<Duration>) {
        let inner = self.lock();
        let unchanged = |inner: &mut Inner| inner.generation == generation;
        // A poisoned lock only means another thread panicked; the waiting
        // is over either way.
        match timeout {
            Some(timeout) => drop(self.inner.1.wait_timeout_while(inner, timeout, unchanged)),
            None => drop(self.inner.1.wait_while(inner, unchanged)),
        }
    }
}

/// Starts the thread that keeps the connection of a link, to device `id`
/// of the track ([`run`]).
pub type Spawner = Arc<dyn Fn(&DeviceId, &Link) + Send + Sync>;

/// The links to the devices of the chosen track profile, one per device,
/// each kept by a thread of its own once [`Links::spawn_with`] says how to
/// start one. Before a track profile is wanted, the simulator stands in as
/// the main device.
#[derive(Clone, Default)]
pub struct Links {
    inner: Arc<Mutex<LinksInner>>,
}

struct LinksInner {
    /// Each device's id, connection and link, in the profile's order.
    links: Vec<(DeviceId, Option<Device>, Link)>,
    main: DeviceId,
    spawn: Option<Spawner>,
}

impl Default for LinksInner {
    fn default() -> LinksInner {
        let id = crate::devices::stand_in();
        LinksInner {
            links: vec![(id, None, Link::default())],
            main: id,
            spawn: None,
        }
    }
}

impl Links {
    /// Starts a thread with `spawn` for every link there is and every
    /// one made from now on.
    pub fn spawn_with(&self, spawn: impl Fn(&DeviceId, &Link) + Send + Sync + 'static) {
        let spawn: Spawner = Arc::new(spawn);
        let mut inner = self.inner.lock_or_recover();
        for (id, _, link) in &inner.links {
            spawn(id, link);
        }
        inner.spawn = Some(spawn);
    }

    /// Asks for the devices of `track`, matched with those wanted before
    /// as [`match_devices`] does: a device that stays keeps its link under
    /// its new id (connected anew only if it is wanted otherwise), a new
    /// device gets a link of its own, and the link of a device no longer
    /// wanted is stopped.
    pub fn want(&self, track: &TrackProfile) {
        self.want_devices(&track.devices, wanted_devices(track));
    }

    /// Asks for `devices`, each wanted as `wanted` says.
    fn want_devices(&self, devices: &[DeviceProfile], mut wanted: Vec<(DeviceId, Wanted)>) {
        let mut inner = self.inner.lock_or_recover();
        let old: Vec<(DeviceId, Option<Device>)> = inner
            .links
            .iter()
            .map(|(id, connection, _)| (*id, connection.clone()))
            .collect();
        let matching = match_devices(&old, inner.main, devices);
        let mut links = std::mem::take(&mut inner.links);
        links.retain(|(id, _, link)| {
            let gone = matching.gone.contains(id);
            if gone {
                tracing::info!("device {id} is no longer wanted");
                link.stop();
            }
            !gone
        });
        for device in devices {
            let Some(at) = wanted.iter().position(|(id, _)| *id == device.id) else {
                continue;
            };
            let (id, wanted) = wanted.swap_remove(at);
            let from = matching
                .kept
                .iter()
                .find(|(_, to)| *to == id)
                .and_then(|(from, _)| links.iter().position(|(old, ..)| old == from));
            let link = match from {
                Some(at) => {
                    let (.., link) = links.swap_remove(at);
                    link.set_main(device.main);
                    link.want(id, wanted);
                    link
                }
                None => {
                    let link = Link::new(id, wanted, device.main);
                    if let Some(spawn) = &inner.spawn {
                        spawn(&id, &link);
                    }
                    link
                }
            };
            inner.links.push((id, connection_of(device), link));
            if device.main {
                inner.main = id;
            }
        }
    }

    /// The link to the main device.
    pub fn main(&self) -> Link {
        let inner = self.inner.lock_or_recover();
        inner
            .links
            .iter()
            .find(|(id, ..)| *id == inner.main)
            .map(|(.., link)| link.clone())
            .expect("the main device has a link")
    }

    /// The link to device `id`, if it is wanted.
    pub fn get(&self, id: &DeviceId) -> Option<Link> {
        let inner = self.inner.lock_or_recover();
        inner
            .links
            .iter()
            .find(|(device, ..)| device == id)
            .map(|(.., link)| link.clone())
    }

    /// Every link with its device's id, in the track profile's order.
    pub fn all(&self) -> Vec<(DeviceId, Link)> {
        let inner = self.inner.lock_or_recover();
        inner
            .links
            .iter()
            .map(|(id, _, link)| (*id, link.clone()))
            .collect()
    }

    /// Suspends every link whose connection may be `device` ([`Link::suspend`]),
    /// for a connector test of it, and gives them back to be resumed once
    /// the test is over; the other devices stay connected. None for a
    /// device that is no link's.
    pub fn suspend_matching(&self, device: &Device) -> Vec<Link> {
        let links: Vec<Link> = self
            .all()
            .into_iter()
            .map(|(_, link)| link)
            .filter(|link| link.may_be(device))
            .collect();
        for link in &links {
            link.suspend(true);
        }
        links
    }

    /// Ends the threads of every link, which close their controllers,
    /// and starts no more: when the service shuts down, and at the end of
    /// a test.
    pub fn stop(&self) {
        let mut inner = self.inner.lock_or_recover();
        inner.spawn = None;
        for (.., link) in &inner.links {
            link.stop();
        }
    }
}

/// Where the connection threads send what they learn; the service's
/// [`crate::app::App`]. Each thread keeps one device of the track, named
/// by its id in the track profile.
pub trait Target: Send + Sync + 'static {
    /// The controller of `device` is connected; its events and time count
    /// from now on.
    fn attach(&self, device: &DeviceId, controller: Arc<dyn Controller>);
    /// `device` reported `event`, on its own clock.
    fn event(&self, device: &DeviceId, event: TrackEvent);
    /// The connection to `device` broke.
    fn lost(&self, device: &DeviceId);
    /// The connection to `device` broke and its connector is making it
    /// again (`interrupted`), or has: the race goes on.
    fn interrupted(&self, device: &DeviceId, interrupted: bool);
    /// `device`, not the main device, is not connected while a connector
    /// test has it (the simulator stands in for the main device instead).
    fn detach(&self, device: &DeviceId);
    /// The state of a connection changed.
    fn changed(&self);
}

/// What was found on connecting that the profile may leave out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Found {
    /// The box number of a USB box.
    box_number: Option<u8>,
    /// The network address of a device found by its uid.
    address: Option<String>,
    /// What an OSRP device held, if not its configuration.
    found_config: Option<crate::protocol::FoundConfig>,
}

/// What the OSRP device `osrp` held when it was greeted, if it was not the
/// configuration it was given.
fn found_config(osrp: &osrp::OsrpController) -> Option<crate::protocol::FoundConfig> {
    use crate::protocol::FoundConfig;
    osrp.found_cfg().map(|cfg| {
        if osrp::cfg::is_ours(&cfg) {
            FoundConfig::OtherWiring
        } else {
            FoundConfig::Foreign
        }
    })
}

/// A wired controller opened.
pub struct Opened {
    pub connection: Connection,
    /// The box number of a USB box.
    pub box_number: Option<u8>,
    /// The network address connected to.
    pub address: Option<String>,
    /// Why the connection ended, in the connector's words, once it has.
    pub ended: Box<dyn Fn() -> Option<String> + Send>,
    /// Ends the connection, also while the race still holds its
    /// controller, so that the device can be opened again.
    pub close: Box<dyn Fn() + Send>,
    /// An OSRP device, for its information and settings.
    pub osrp: Option<Arc<osrp::OsrpController>>,
    /// An LED start light, to test its lamps.
    pub leds: Option<Arc<adalight::AdalightController>>,
    /// A Carrera Control Unit, for its state and what only it can do.
    pub cu: Option<Arc<carrera_cu::CuController>>,
}

/// What a Control Unit's latest status says, for race control; `None`
/// before its first.
fn control_unit_dto(state: &carrera_cu::CuState) -> Option<crate::protocol::ControlUnitDto> {
    use crate::protocol::FuelModeDto;
    let status = state.status?;
    Some(crate::protocol::ControlUnitDto {
        firmware: state.version.0.clone(),
        lights: status.start,
        fuel_mode: if status.real() {
            FuelModeDto::Real
        } else if status.fuel_on() {
            FuelModeDto::On
        } else {
            FuelModeDto::Off
        },
        pit_lane: status.pit_lane(),
    })
}

impl From<adalight::Adalight> for Opened {
    fn from(light: adalight::Adalight) -> Opened {
        let controller = light.controller;
        let closed = controller.clone();
        Opened {
            connection: light.connection,
            box_number: None,
            address: None,
            leds: Some(controller.clone()),
            cu: None,
            ended: Box::new(move || controller.ended().map(|ended| ended.to_string())),
            close: Box::new(move || closed.close()),
            osrp: None,
        }
    }
}

impl From<due::CockpitXpDue> for Opened {
    fn from(cockpitxp: due::CockpitXpDue) -> Opened {
        let controller = cockpitxp.controller;
        let closed = controller.clone();
        Opened {
            connection: cockpitxp.connection,
            box_number: None,
            address: None,
            ended: Box::new(move || controller.ended().map(|ended| ended.to_string())),
            close: Box::new(move || closed.close()),
            osrp: None,
            leds: None,
            cu: None,
        }
    }
}

impl From<bepfe::Bepfe> for Opened {
    fn from(device: bepfe::Bepfe) -> Opened {
        let controller = device.controller;
        let closed = controller.clone();
        Opened {
            connection: device.connection,
            box_number: None,
            address: None,
            ended: Box::new(move || controller.ended().map(|ended| ended.to_string())),
            close: Box::new(move || closed.close()),
            osrp: None,
            leds: None,
            cu: None,
        }
    }
}

impl From<usbbox::CockpitXpUsbBox> for Opened {
    fn from(usb_box: usbbox::CockpitXpUsbBox) -> Opened {
        let controller = usb_box.controller;
        let closed = controller.clone();
        Opened {
            // A box whose firmware does not know its number is number 1.
            box_number: Some(controller.identity().box_number.unwrap_or(1)),
            address: None,
            connection: usb_box.connection,
            ended: Box::new(move || controller.ended().map(|ended| ended.to_string())),
            close: Box::new(move || closed.close()),
            osrp: None,
            leds: None,
            cu: None,
        }
    }
}

impl From<osrp::Osrp> for Opened {
    fn from(device: osrp::Osrp) -> Opened {
        let controller = device.controller;
        let closed = controller.clone();
        Opened {
            connection: device.connection,
            box_number: None,
            address: None,
            osrp: Some(controller.clone()),
            leds: None,
            cu: None,
            ended: Box::new(move || controller.ended().map(|ended| ended.to_string())),
            close: Box::new(move || closed.close()),
        }
    }
}

impl From<rpigpio::RpiGpio> for Opened {
    fn from(gpio: rpigpio::RpiGpio) -> Opened {
        let controller = gpio.controller;
        let closed = controller.clone();
        Opened {
            connection: gpio.connection,
            box_number: None,
            address: None,
            osrp: None,
            leds: None,
            cu: None,
            ended: Box::new(move || controller.ended().map(|ended| ended.to_string())),
            close: Box::new(move || closed.close()),
        }
    }
}

/// Opens a wired controller with its wiring.
pub type Opener = Box<dyn FnMut(&Device, WiringConfig) -> Result<Opened, Failure> + Send>;

/// Opens an OSRP device on the network, its bytes through `tap`. A break
/// ends the connection.
pub fn open_osrp_tcp<P: std::io::Read + std::io::Write + Send + 'static>(
    network: &OsrpNetwork,
    target: &OsrpTarget,
    config: WiringConfig,
    tap: impl FnOnce(std::net::TcpStream) -> P,
) -> Result<(osrp::Osrp, Option<String>), Failure> {
    let connected = network.connect(target)?;
    let address = connected.address();
    let uid = connected.uid.clone();
    let options = osrp::Options::default()
        .expecting(uid.as_deref())
        .over(osrp::Transport::Tcp);
    let device = osrp::start(tap(connected.stream), config, options)?;
    Ok((device, address))
}

/// As [`open_osrp_tcp`], but after a short break the device is reached
/// again and the connection goes on, so the race does not see it.
fn open_osrp_tcp_again<P: std::io::Read + std::io::Write + Send + 'static>(
    network: &OsrpNetwork,
    target: &OsrpTarget,
    config: WiringConfig,
    mut tap: impl FnMut(std::net::TcpStream) -> P + Send + 'static,
) -> Result<(osrp::Osrp, Option<String>), Failure> {
    let connected = network.connect(target)?;
    let (address, last) = (connected.address(), connected.peer());
    let uid = connected.uid.clone();
    let port = tap(connected.stream);
    let (network, target) = (network.clone(), target.clone());
    let reopen: osrp::Reopen<P> =
        Box::new(move |until| network.connect_again(&target, last, until).map(&mut tap));
    let options = osrp::Options::default()
        .expecting(uid.as_deref())
        .reopening(reopen)
        .over(osrp::Transport::Tcp);
    let device = osrp::start(port, config, options)?;
    Ok((device, address))
}

/// Opens the OSRP device with `uid` over Bluetooth LE, its stream through
/// `wrap`. A break ends the connection.
pub fn open_osrp_ble<P: std::io::Read + std::io::Write + Send + 'static>(
    bluetooth: &OsrpBluetooth,
    uid: &str,
    config: WiringConfig,
    wrap: impl FnOnce(osrp::BleStream) -> P,
) -> Result<osrp::Osrp, Failure> {
    let stream = bluetooth.connect(uid, osrp::Search::Everywhere)?;
    let options = osrp::Options::default()
        .expecting(Some(uid))
        .over(osrp::Transport::Ble);
    Ok(osrp::start(wrap(stream), config, options)?)
}

/// As [`open_osrp_ble`], but after a short break the device is reached
/// again where it was last, without a scan, and the connection goes on.
fn open_osrp_ble_again<P: std::io::Read + std::io::Write + Send + 'static>(
    bluetooth: &OsrpBluetooth,
    uid: &str,
    config: WiringConfig,
    mut wrap: impl FnMut(osrp::BleStream) -> P + Send + 'static,
) -> Result<osrp::Osrp, Failure> {
    let stream = wrap(bluetooth.connect(uid, osrp::Search::Everywhere)?);
    let (bluetooth, again) = (bluetooth.clone(), uid.to_owned());
    let reopen: osrp::Reopen<P> =
        Box::new(move |until| bluetooth.connect_again(&again, until).map(&mut wrap));
    let options = osrp::Options::default()
        .expecting(Some(uid))
        .reopening(reopen)
        .over(osrp::Transport::Ble);
    Ok(osrp::start(stream, config, options)?)
}

/// Opens an OSRP device on the serial port `path`, its port through
/// `wrap`; after a break the port is opened again and the connection goes
/// on.
fn open_osrp_serial<P: std::io::Read + std::io::Write + Send + 'static>(
    path: &str,
    config: WiringConfig,
    mut wrap: impl FnMut(osrp::SerialPort) -> P + Send + 'static,
) -> Result<osrp::Osrp, osrp::OpenError> {
    let port = wrap(osrp::open_port(path)?);
    let path = path.to_owned();
    let reopen: osrp::Reopen<P> = Box::new(move |_| osrp::open_port(&path).map(&mut wrap));
    let options = osrp::Options::default()
        .reopening(reopen)
        .over(osrp::Transport::Serial);
    osrp::start(port, config, options)
}

/// The opener for real hardware. Everything said with the controller is
/// written to `log` whenever that is on.
pub fn hardware_opener(
    log: ControllerLog,
    network: OsrpNetwork,
    bluetooth: OsrpBluetooth,
    cu_bluetooth: CuBluetooth,
) -> Opener {
    Box::new(move |device, config| {
        log.note(&format!("opening {device:?}"));
        let opened = match device {
            Device::CockpitXpDue(path) => due::open_port(path)
                .and_then(|port| {
                    due::start_at(
                        path,
                        Tap::new(port, log.sink()),
                        config,
                        due::Timing::default(),
                    )
                })
                .map(|cockpitxp| logged_cockpitxp_due(cockpitxp, &log))
                .map_err(Failure::from),
            Device::CockpitXpUsbBox(number) => {
                usbbox::open_with(*number, config, |transport| Tap::new(transport, log.sink()))
                    .map(|usb_box| logged_cockpitxp_usb_box(usb_box, &log))
                    .map_err(Failure::from)
            }
            Device::Osrp(port) => {
                let again = log.clone();
                open_osrp_serial(port, config, move |port| {
                    again.note("serial port opened");
                    Tap::new(port, crate::controller_log::redact_osrp_sets(again.sink()))
                })
                .map(|device| logged_osrp(device, &log))
                .map_err(Failure::from)
            }
            Device::Adalight(path) => open_logged_adalight(path, config, &log),
            Device::OsrpBle(uid) => {
                let again = log.clone();
                open_osrp_ble_again(&bluetooth, uid, config, move |s| {
                    again.note("Bluetooth LE link subscribed");
                    Tap::new(s, crate::controller_log::redact_osrp_sets(again.sink()))
                })
                .map(|device| logged_osrp(device, &log))
            }
            Device::OsrpTcp(target) => {
                let again = log.clone();
                open_osrp_tcp_again(&network, target, config, move |stream| {
                    Tap::new(
                        stream,
                        crate::controller_log::redact_osrp_sets(again.sink()),
                    )
                })
            }
            .map(|(device, address)| {
                if let Some(address) = &address {
                    log.note(&format!("at {address}"));
                }
                Opened {
                    address,
                    ..logged_osrp(device, &log)
                }
            }),
            Device::RpiGpio => rpigpio::open(config)
                .map(|gpio| logged_rpi_gpio(gpio, &log))
                .map_err(Failure::from),
            Device::CarreraCu(path) => carrera_cu::serial::open_port(path)
                .and_then(|port| {
                    carrera_cu::serial::start_at(
                        path,
                        Tap::new(port, log.sink()),
                        carrera_cu::Timing::default(),
                    )
                })
                .map_err(Failure::from)
                .map(|cu| logged_carrera_cu(cu, &log)),
            Device::CarreraCuBle(address) => cu_bluetooth
                .open(address.as_deref())
                .map(|cu| logged_carrera_cu(cu, &log)),
            Device::Bepfe {
                port: path,
                relays,
                start_light,
            } => bepfe::open_port(path)
                .and_then(|port| {
                    let port = Tap::new(port, log.sink());
                    bepfe::start_at(path, port, config, bepfe_options(*relays, *start_light))
                })
                .map(|device| logged_bepfe(device, &log))
                .map_err(Failure::from),
        };
        if let Err(failure) = &opened {
            let detail = failure.detail.as_deref().unwrap_or("");
            log.note(&format!("cannot connect: {:?} {detail}", failure.error));
        }
        opened
    })
}

/// A Bepfe-Impulselektronik whose events, and what else it says, go to
/// `log`.
fn logged_bepfe(device: bepfe::Bepfe, log: &ControllerLog) -> Opened {
    let info = device.controller.info();
    let count = |count: Option<usize>| count.map_or("unknown".to_owned(), |n| n.to_string());
    log.connected(&format!(
        "{} inputs, {} relays",
        count(info.inputs),
        count(info.outputs)
    ));
    let controller = device.controller.clone();
    log.watch(device.inputs, move || {
        controller.ended().map(|ended| ended.to_string())
    });
    log.watch_notices(device.notices);
    let connection = Connection {
        events: log.relay(device.connection.events),
        controller: log.controller(device.connection.controller),
    };
    Opened::from(bepfe::Bepfe {
        connection,
        controller: device.controller,
        inputs: std::sync::mpsc::channel().1,
        notices: std::sync::mpsc::channel().1,
    })
}

/// A Control Unit whose events go to `log`.
fn logged_carrera_cu(cu: carrera_cu::Cu, log: &ControllerLog) -> Opened {
    let info = cu.connection.controller.info();
    log.connected(&format!(
        "Control Unit, firmware {}",
        info.firmware.as_deref().unwrap_or("unknown")
    ));
    let connection = Connection {
        events: log.relay(cu.connection.events),
        controller: log.controller(cu.connection.controller),
    };
    Opened::from(carrera_cu::Cu {
        connection,
        controller: cu.controller,
    })
}

/// An Arduino Due controller whose events go to `log`.
fn logged_cockpitxp_due(cockpitxp: due::CockpitXpDue, log: &ControllerLog) -> Opened {
    let board = cockpitxp.controller.board();
    log.connected(&format!(
        "{} inputs, {} outputs, firmware {}",
        board.inputs(),
        board.outputs(),
        cockpitxp
            .controller
            .firmware()
            .map_or("unknown".to_owned(), |f| f.to_string())
    ));
    let controller = cockpitxp.controller.clone();
    log.watch(cockpitxp.inputs, move || {
        controller.ended().map(|ended| ended.to_string())
    });
    let connection = Connection {
        events: log.relay(cockpitxp.connection.events),
        controller: log.controller(cockpitxp.connection.controller),
    };
    Opened::from(due::CockpitXpDue {
        connection,
        controller: cockpitxp.controller,
        inputs: std::sync::mpsc::channel().1,
    })
}

/// Opens the LED start light on the serial port `path`, what is said with
/// it written to `log`, but no picture sent again unchanged.
fn open_logged_adalight(
    path: &str,
    config: WiringConfig,
    log: &ControllerLog,
) -> Result<Opened, Failure> {
    let light = config.led_light.ok_or(adalight::OpenError::NoLeds)?;
    let port = adalight::open_port(path, &light)?;
    let sink = log.sink_without_repeats();
    let light = adalight::start(Tap::new(port, sink), light, adalight::Timing::default())?;
    let firmware = light.controller.info().firmware;
    log.connected(firmware.as_deref().unwrap_or("no firmware named"));
    let controller = light.controller.clone();
    log.watch(light.inputs, move || {
        controller.ended().map(|ended| ended.to_string())
    });
    Ok(Opened::from(adalight::Adalight {
        connection: light.connection,
        controller: light.controller,
        inputs: std::sync::mpsc::channel().1,
    }))
}

/// An OSRP device whose events go to `log`.
fn logged_osrp(device: osrp::Osrp, log: &ControllerLog) -> Opened {
    let hello = device.controller.hello();
    log.connected(&format!(
        "{} {:?}, uid {}, firmware {}, OSRP {}.{}",
        hello.board, hello.name, hello.uid, hello.firmware, hello.proto.0, hello.proto.1
    ));
    let controller = device.controller.clone();
    log.watch(device.inputs, move || {
        controller.ended().map(|ended| ended.to_string())
    });
    let connection = Connection {
        events: log.relay(device.connection.events),
        controller: log.controller(device.connection.controller),
    };
    Opened::from(osrp::Osrp {
        connection,
        controller: device.controller,
        inputs: std::sync::mpsc::channel().1,
    })
}

/// A USB box whose events go to `log`.
fn logged_cockpitxp_usb_box(usb_box: usbbox::CockpitXpUsbBox, log: &ControllerLog) -> Opened {
    let identity = usb_box.controller.identity();
    log.connected(&format!(
        "box {}, {:?}, firmware {}",
        identity
            .box_number
            .map_or("without a number".to_owned(), |n| n.to_string()),
        identity.kind,
        identity.version
    ));
    let controller = usb_box.controller.clone();
    log.watch(usb_box.inputs, move || {
        controller.ended().map(|ended| ended.to_string())
    });
    let connection = Connection {
        events: log.relay(usb_box.connection.events),
        controller: log.controller(usb_box.connection.controller),
    };
    Opened::from(usbbox::CockpitXpUsbBox {
        connection,
        controller: usb_box.controller,
        inputs: std::sync::mpsc::channel().1,
    })
}

/// The Raspberry Pi's own pins, whose events go to `log`.
fn logged_rpi_gpio(gpio: rpigpio::RpiGpio, log: &ControllerLog) -> Opened {
    log.connected(&format!("{:?}", gpio.controller.setup()));
    let controller = gpio.controller.clone();
    log.watch(gpio.inputs, move || {
        controller.ended().map(|ended| ended.to_string())
    });
    let connection = Connection {
        events: log.relay(gpio.connection.events),
        controller: log.controller(gpio.connection.controller),
    };
    Opened::from(rpigpio::RpiGpio {
        connection,
        controller: gpio.controller,
        inputs: std::sync::mpsc::channel().1,
    })
}

/// The simulator's connection, shared by the threads of the links: a
/// track has at most one simulator, so one thread at a time reads its
/// events.
pub struct SimulatorConnection {
    controller: Arc<dyn Controller>,
    events: Mutex<Receiver<TrackEvent>>,
}

impl From<Connection> for SimulatorConnection {
    fn from(connection: Connection) -> SimulatorConnection {
        SimulatorConnection {
            controller: connection.controller,
            events: Mutex::new(connection.events),
        }
    }
}

/// Keeps the connection to the wanted controller, under the id the link
/// gives its device at the time (another track profile may rename a device
/// that stays connected), until `link` is stopped. `sim` and `simulator` are the
/// simulator and its connection, used whenever it is wanted; `retry` is
/// how long to wait after a failure.
pub fn run(
    link: &Link,
    target: &impl Target,
    sim: &Simulator,
    simulator: &SimulatorConnection,
    mut open: Opener,
    retry: Duration,
) {
    // A failure is logged once, not on every retry.
    let mut last_failure: Option<(Device, Failure)> = None;
    while let Some((id, wanted, generation)) = link.current() {
        let began = Instant::now();
        let mut id = id;
        let Some(wanted) = wanted else {
            // A connector test has the port: hand the session the
            // simulator for the main device (other devices are detached),
            // so that the controller it had closes.
            tracing::info!("controller {id} handed to the connector test");
            last_failure = None;
            if link.is_main() {
                target.attach(&id, simulator.controller.clone());
            } else {
                target.detach(&id);
            }
            target.changed();
            link.wait_for_change(generation, None);
            continue;
        };
        match wanted {
            Wanted::Simulator(options) => {
                tracing::info!("controller: simulator, {options:?}");
                sim.configure(options);
                last_failure = None;
                target.attach(&id, simulator.controller.clone());
                link.set_state(generation, State::Connected);
                target.changed();
                let events = simulator.events.lock_or_recover();
                read(&mut id, link, generation, &events, target, &mut |_| {});
            }
            Wanted::Unusable(kind, error, detail) => {
                tracing::warn!(
                    "the track profile cannot use its {kind:?} controller: {error:?}, {detail}"
                );
                last_failure = None;
                let failure = Failure {
                    error,
                    detail: Some(detail),
                };
                link.set_state(generation, State::Failed(failure));
                target.changed();
                link.wait_for_change(generation, None);
            }
            Wanted::Hardware { device, config } => match open(&device, *config) {
                Ok(Opened {
                    connection,
                    box_number,
                    address,
                    ended,
                    close,
                    osrp,
                    leds,
                    cu,
                }) if link.is_current(generation) => {
                    match (box_number, &address) {
                        (Some(number), _) => {
                            tracing::info!("controller connected: {device:?}, box {number}")
                        }
                        (None, Some(address)) => {
                            tracing::info!("controller connected: {device:?} at {address}")
                        }
                        (None, None) => tracing::info!("controller connected: {device:?}"),
                    }
                    last_failure = None;
                    // It may have been renamed while it was opened.
                    id = link.device_at(generation).unwrap_or(id);
                    target.attach(&id, connection.controller.clone());
                    let found = Found {
                        box_number,
                        address,
                        found_config: osrp.as_ref().and_then(|osrp| found_config(osrp)),
                    };
                    link.set_state_found(generation, State::Connected, found);
                    link.set_osrp(generation, osrp);
                    link.set_leds(generation, leds);
                    link.set_cu(generation, cu);
                    target.changed();
                    let attached = Instant::now();
                    let controller = connection.controller.clone();
                    let mut watch = BreakWatch::default();
                    let how = read(
                        &mut id,
                        link,
                        generation,
                        &connection.events,
                        target,
                        &mut |id| {
                            let told = watch.look(Instant::now(), controller.interruption());
                            let bypassed = controller.power_bypassed();
                            let interrupted = link.set_interruption(generation, watch.shown());
                            if link.set_power_bypassed(generation, bypassed) || interrupted {
                                target.changed();
                            }
                            if let Some(interrupted) = told {
                                target.interrupted(id, interrupted);
                            }
                        },
                    );
                    drop(controller);
                    // Another controller is wanted, or this one is gone. The
                    // race keeps it until it gets the next one, so it is
                    // closed by hand (an OSRP device with `BYE`, which waits
                    // for it): the next may be the same device.
                    close();
                    if how == Read::Lost {
                        let detail = ended();
                        tracing::warn!(
                            "controller connection lost: {device:?}: {}",
                            detail.as_deref().unwrap_or("no reason given")
                        );
                        let failure = Failure {
                            error: ControllerError::Lost,
                            detail,
                        };
                        let pause = pause_after(&device, retry, attached.elapsed());
                        last_failure = Some((device, failure.clone()));
                        link.set_state(generation, State::Failed(failure));
                        id = link.device_at(generation).unwrap_or(id);
                        target.lost(&id);
                        link.wait_for_change(generation, Some(pause));
                    }
                }
                // Something else is wanted meanwhile.
                Ok(opened) => (opened.close)(),
                Err(error) => {
                    let again = (device.clone(), error.clone());
                    if last_failure.as_ref() == Some(&again) {
                        tracing::debug!("controller still not connected: {device:?}");
                    } else {
                        let detail = error.detail.as_deref().unwrap_or("");
                        tracing::warn!(
                            "cannot connect the controller {device:?}: {:?} {detail}; trying again",
                            error.error
                        );
                        last_failure = Some(again);
                    }
                    // A failure stays shown while it is tried again.
                    link.set_state(generation, State::Failed(error));
                    target.changed();
                    let pause = pause_after(&device, retry, began.elapsed());
                    link.wait_for_change(generation, Some(pause));
                }
            },
        }
    }
}

/// How long to wait before the next attempt to open `device` after one
/// that took `took` (or a connection that lasted so long): `retry`, but for
/// a device reached over TCP counted from the attempt's beginning, since an
/// attempt at a device that is gone waits for seconds itself, and a network
/// that is back in the pause after it would go unnoticed. Others keep the
/// whole pause: a search over Bluetooth LE takes the radio from other
/// devices.
fn pause_after(device: &Device, retry: Duration, took: Duration) -> Duration {
    match device {
        Device::OsrpTcp(_) => retry.saturating_sub(took).max(SHORTEST_PAUSE.min(retry)),
        _ => retry,
    }
}

/// What race control is told of the breaks a connector bridges: a break
/// once it lasts [`SHOW_BREAK_AFTER`], then for [`SHOW_BREAK_FOR`] at least.
#[derive(Debug, Default)]
struct BreakWatch {
    /// The break told of last and since when it is shown.
    shown: Option<(Interruption, Instant)>,
    /// Whether the break shown is over.
    over: bool,
}

impl BreakWatch {
    /// Takes how the connection stands at `now`; `Some(true)` when a break
    /// is to be told of, `Some(false)` when it is over.
    fn look(&mut self, now: Instant, interruption: Option<Interruption>) -> Option<bool> {
        let lasting = interruption
            .filter(|broken| now.saturating_duration_since(broken.since) >= SHOW_BREAK_AFTER);
        let told = match (self.shown, lasting) {
            (None, Some(broken)) => {
                self.shown = Some((broken, now));
                Some(true)
            }
            (Some((_, since)), Some(broken)) if self.over => {
                self.shown = Some((broken, since));
                Some(true)
            }
            (Some((told, _)), None) if !self.over && interruption != Some(told) => {
                self.over = true;
                Some(false)
            }
            _ => None,
        };
        if told == Some(true) {
            self.over = false;
        }
        if self.over
            && let Some((_, since)) = self.shown
            && now.saturating_duration_since(since) >= SHOW_BREAK_FOR
        {
            self.shown = None;
            self.over = false;
        }
        told
    }

    /// The break to show, if any.
    fn shown(&self) -> Option<Interruption> {
        self.shown.map(|(broken, _)| broken)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Read {
    /// Another controller is wanted.
    Changed,
    /// The controller stopped answering.
    Lost,
}

/// Hands the events over until another controller is wanted or the
/// connection ends, each under the id the device has then, kept in
/// `device`; `meanwhile` is called with that id in between, every
/// [`CHECK_EVERY`] at least.
fn read(
    device: &mut DeviceId,
    link: &Link,
    generation: u64,
    events: &Receiver<TrackEvent>,
    target: &impl Target,
    meanwhile: &mut dyn FnMut(&DeviceId),
) -> Read {
    loop {
        if let Some(now) = link.device_at(generation) {
            *device = now;
        }
        meanwhile(device);
        match events.recv_timeout(CHECK_EVERY) {
            Ok(event) => {
                tracing::debug!("track event: {event:?}");
                if let Some(now) = link.device_at(generation) {
                    *device = now;
                }
                target.event(device, event);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Read::Lost,
        }
        if !link.is_current(generation) {
            return Read::Changed;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Instant;

    use slotpilot_cc_cockpitxp::due::fake::{FakeBoard, FakeState, IDLE};
    use slotpilot_cc_cockpitxp::due::{OpenError, Timing, start};
    use slotpilot_cc_cockpitxp::usbbox;
    use slotpilot_cc_cockpitxp::usbbox::fake::{FakeBox, FakeBoxState};
    use slotpilot_cc_wiring::{Input, Level, Output};
    use slotpilot_store::{
        DeviceProfile, Grid, InputPin, LampOutput, LaneProfile, MAX_INPUT, MAX_OUTPUT, OutputPin,
        SimulatorOptions, TrackButton,
    };

    use super::*;
    use slotpilot_core::LightType;

    const WAIT: Duration = Duration::from_secs(3);

    #[test]
    fn track_profiles_switch_wled_to_the_speeds_it_knows() {
        // The store cannot depend on the connector, so it keeps its own.
        for baud in slotpilot_store::LED_BAUDS {
            assert_eq!(
                adalight::wled::command(baud).is_some(),
                slotpilot_store::WLED_BAUDS.contains(&baud),
                "{baud}"
            );
        }
        assert_eq!(
            adalight::wled::SPEEDS.len(),
            slotpilot_store::WLED_BAUDS.len()
        );
        assert!(usize::from(slotpilot_store::MAX_LEDS) <= adalight::MAX_FRAME_LEDS);
    }

    /// A simulated track with an LED light of a matrix of 2 rows of 3 LEDs
    /// wired from the bottom right and back.
    pub(crate) fn led_track() -> TrackProfile {
        TrackProfile::from_json(
            "leds",
            r##"{
                "format": "slotpilot.track", "version": 2, "name": "LEDs",
                "grid": "past_line",
                "devices": [
                    {"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}},
                    {"id": "leds", "name": "LED bar", "on_failure": "warn",
                     "connection": {"kind": "adalight", "port": "COM7", "baud": 500000,
                                    "switch_wled": true},
                     "start_lights": [{
                        "kind": "leds", "brightness": 100,
                        "shape": {"kind": "matrix", "rows": 2, "columns": 3,
                                  "start": "bottom_right", "zigzag": true},
                        "red": [[1], [2]], "green": [4, 1], "yellow": [6]}]}
                ],
                "lanes": [{"color": "#3b82f6", "min_lap_s": 1},
                          {"color": "#ef4444", "min_lap_s": 1}]
            }"##,
        )
        .unwrap()
    }

    #[test]
    fn a_track_hands_its_led_light_over_in_the_order_it_is_wired() {
        let wanted = wanted_devices(&led_track());
        assert_eq!(wanted.len(), 2);
        let (device, config) = hardware(&wanted[1].1);
        assert_eq!(device, &Device::Adalight("COM7".into()));
        assert_eq!(device.port(), Some("COM7"));
        assert!(config.lanes.is_empty());
        let light = config.led_light.as_ref().unwrap();
        assert_eq!((light.baud, light.switch_wled), (500_000, true));
        assert_eq!(light.brightness, 100);
        // Wired: 6 5 4, then 1 2 3.
        let lamps = |led: usize| {
            let lamps = light.leds[led];
            let red: Vec<usize> = (0..5).filter(|&i| lamps.red[i]).map(|i| i + 1).collect();
            (red, lamps.green, lamps.yellow)
        };
        assert_eq!(light.leds.len(), 6);
        assert_eq!(lamps(0), (vec![], false, true));
        assert_eq!(lamps(1), (vec![], false, false));
        assert_eq!(lamps(2), (vec![], true, false));
        assert_eq!(lamps(3), (vec![1], true, false));
        assert_eq!(lamps(4), (vec![2], false, false));
        assert_eq!(lamps(5), (vec![], false, false));
    }

    #[test]
    fn an_led_drag_tree_hands_over_its_type_and_ambers() {
        let track = TrackProfile::from_json(
            "tree",
            r##"{
                "format": "slotpilot.track", "version": 2, "name": "Tree",
                "grid": "past_line",
                "devices": [
                    {"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}},
                    {"id": "leds", "name": "LED tree", "on_failure": "warn",
                     "connection": {"kind": "adalight", "port": "COM7"},
                     "start_lights": [{
                        "kind": "leds", "type": "drag_tree", "brightness": 100,
                        "shape": {"kind": "strip", "leds": 6},
                        "red": [[1]], "ambers": [[2], [3, 4], [5]], "green": [6]}]}
                ],
                "lanes": [{"color": "#3b82f6", "min_lap_s": 1}]
            }"##,
        )
        .unwrap();
        let wanted = wanted_devices(&track);
        let (_, config) = hardware(&wanted[1].1);
        let light = config.led_light.as_ref().unwrap();
        assert_eq!(light.light_type, LightType::DragTree);
        let ambers: Vec<_> = light.leds.iter().map(|lamps| lamps.ambers).collect();
        assert_eq!(
            ambers,
            [
                [false; 3],
                [true, false, false],
                [false, true, false],
                [false, true, false],
                [false, false, true],
                [false; 3],
            ]
        );
        assert!(light.leds[0].red[0] && light.leds[5].green);
        let led_track = wanted_devices(&led_track());
        let (_, config) = hardware(&led_track[1].1);
        assert_eq!(config.led_light.as_ref().unwrap().light_type, LightType::F1);
    }

    /// Opens LED lights on fake boards, handing each board's state to
    /// `boards`.
    pub(crate) fn fake_led_opener(
        boards: mpsc::Sender<Arc<Mutex<adalight::fake::FakeState>>>,
    ) -> Opener {
        use adalight::fake::{Board, FakePort};
        Box::new(move |device, config| {
            assert!(matches!(device, Device::Adalight(_)), "{device:?}");
            let light = config.led_light.ok_or(adalight::OpenError::NoLeds)?;
            let (port, state) = FakePort::new(Board::wled(115_200));
            let light = adalight::start(port, light, adalight::Timing::quick())?;
            let _ = boards.send(state);
            Ok(Opened::from(light))
        })
    }

    #[test]
    fn says_why_an_led_light_cannot_be_opened() {
        let mut open = hardware_opener(
            ControllerLog::default(),
            OsrpNetwork::default(),
            no_bluetooth(),
            CuBluetooth::default(),
        );
        let wanted = wanted_devices(&led_track());
        let (_, config) = hardware(&wanted[1].1);
        let missing = Device::Adalight("/dev/no-such-port".into());
        let failure = open(&missing, config.clone()).err().unwrap();
        assert_eq!(failure.error, ControllerError::Port);
        let failure = open(&missing, WiringConfig::new(vec![])).err().unwrap();
        assert_eq!(failure.error, ControllerError::Wiring);
    }

    #[test]
    fn track_profiles_name_the_pins_osrp_allows() {
        // The store cannot depend on the connector, so it keeps its own.
        assert_eq!(MAX_INPUT, osrp::message::MAX_PIN);
        assert_eq!(MAX_OUTPUT, osrp::message::MAX_PIN);
    }

    #[test]
    fn track_profiles_on_the_simulator_have_the_lanes_it_offers() {
        // The store cannot depend on the simulator, so it keeps its own.
        assert_eq!(
            slotpilot_store::SIMULATOR_LANES,
            slotpilot_cc_sim::SIMULATOR_LANES
        );
    }

    #[test]
    fn track_profiles_on_a_control_unit_have_its_lanes() {
        // The store cannot depend on the connector, so it keeps its own.
        assert_eq!(
            slotpilot_store::CARRERA_CU_LANES,
            usize::from(carrera_cu::LANES)
        );
    }

    /// A track of two lanes on a Control Unit connected as `connection`.
    fn control_unit_track(connection: &str) -> TrackProfile {
        let json = format!(
            r##"{{
                "format": "slotpilot.track", "version": 2, "name": "Control Unit",
                "grid": "past_line",
                "devices": [{{"id": "cu", "name": "Control Unit", "main": true,
                              "connection": {connection}}}],
                "lanes": [{{"color": "#3b82f6", "min_lap_s": 1}},
                          {{"color": "#ef4444", "min_lap_s": 1}}]
            }}"##
        );
        TrackProfile::from_json("cu", &json).unwrap()
    }

    #[test]
    fn a_control_unit_is_wanted_with_its_lanes_and_no_pins() {
        let track = control_unit_track(r#"{"kind": "carrera_cu_serial", "port": "COM9"}"#);
        let serial = wanted(&track);
        let (device, config) = hardware(&serial);
        assert_eq!(device, &Device::CarreraCu("COM9".into()));
        assert_eq!(device.kind(), ControllerKind::CarreraCuSerial);
        assert_eq!(device.port(), Some("COM9"));
        assert_eq!(config.lanes.len(), 2);
        assert!(config.lanes.iter().all(|lane| lane.sensor.is_none()));
        let track =
            control_unit_track(r#"{"kind": "carrera_cu_ble", "address": "C0:FF:EE:00:00:01"}"#);
        let ble = wanted(&track);
        let (device, _) = hardware(&ble);
        assert_eq!(
            device,
            &Device::CarreraCuBle(Some("C0:FF:EE:00:00:01".into()))
        );
        assert_eq!(device.kind(), ControllerKind::CarreraCuBle);
    }

    #[test]
    fn connects_a_control_unit_on_its_cable() {
        let fake = carrera_cu::fake::FakeCu::default();
        let opened = fake.clone();
        let opener: Opener = Box::new(move |device, _config| {
            let Device::CarreraCu(port) = device else {
                panic!("{device:?}");
            };
            carrera_cu::serial::start_at(port, opened.serial(), carrera_cu::Timing::default())
                .map(Opened::from)
                .map_err(Failure::from)
        });
        let harness = Harness::with(opener, mpsc::channel().1);
        harness.until(|report| matches!(report, Report::Changed));
        let track = control_unit_track(r#"{"kind": "carrera_cu_serial", "port": "COM9"}"#);
        harness.link.want(track.main_device().id, wanted(&track));
        harness.wait_for(Link::connected);
        assert_eq!(harness.link.status().kind, ControllerKind::CarreraCuSerial);
        fake.pass(2);
        assert!(matches!(
            harness.until(|report| matches!(report, Report::Event(TrackEvent::Pass { .. }))),
            Report::Event(TrackEvent::Pass { lane: 1, .. })
        ));
    }

    #[test]
    fn says_why_a_control_unit_cannot_be_opened() {
        let mut open = hardware_opener(
            ControllerLog::default(),
            OsrpNetwork::default(),
            no_bluetooth(),
            CuBluetooth::default(),
        );
        let missing = Device::CarreraCu("/dev/no-such-control-unit".into());
        let failure = open(&missing, WiringConfig::new(vec![])).err().unwrap();
        assert_eq!(failure.error, ControllerError::Port);
        let quiet = carrera_cu::fake::FakeCu::default();
        quiet.state().standby = true;
        let timing = carrera_cu::Timing {
            answer: Duration::from_millis(20),
            ..carrera_cu::Timing::default()
        };
        let failure = Failure::from(
            carrera_cu::serial::start_at("COM9", quiet.serial(), timing)
                .err()
                .unwrap(),
        );
        assert_eq!(failure.error, ControllerError::NoAnswer);
    }

    /// A Bepfe-Impulselektronik on `port`.
    fn bepfe_at(port: &str) -> Device {
        Device::Bepfe {
            port: port.into(),
            relays: BepfeRelays::Classic,
            start_light: None,
        }
    }

    /// A track of two lanes on a Bepfe-Impulselektronik at `COM9`.
    pub(crate) fn bepfe_track() -> TrackProfile {
        TrackProfile::from_json(
            "bepfe",
            r##"{
                "format": "slotpilot.track", "version": 2, "name": "Bepfe",
                "grid": "past_line",
                "devices": [{"id": "box", "name": "Box", "main": true,
                             "connection": {"kind": "bepfe", "port": "COM9", "relays": "classic",
                                            "start_light": "four_reds_green"}}],
                "lanes": [
                    {"color": "#3b82f6", "min_lap_s": 0.05,
                     "sensor": {"device": "box", "input": 1, "active": "low"},
                     "power": {"device": "box", "output": 1, "on": "low"}},
                    {"color": "#ef4444", "min_lap_s": 0.05,
                     "sensor": {"device": "box", "input": 2, "active": "high"},
                     "power": {"device": "box", "output": 2, "on": "high"}}
                ]
            }"##,
        )
        .unwrap()
    }

    pub(crate) type BepfeBox = Arc<Mutex<bepfe::fake::FakeState>>;

    /// Opens a fake Bepfe-Impulselektronik on any port, wired and switched
    /// as the track profile says, and sends its state on `boxes`.
    pub(crate) fn fake_bepfe_opener(boxes: mpsc::Sender<BepfeBox>) -> Opener {
        Box::new(move |device, config| {
            let Device::Bepfe {
                port,
                relays,
                start_light,
            } = device
            else {
                panic!("{device:?}");
            };
            let options = bepfe_options(*relays, *start_light);
            let (fake, state) = bepfe::fake::FakeBox::new();
            state.lock().unwrap().variant = options.relays;
            let opened = bepfe::start_at(port, fake, config, options)?;
            let _ = boxes.send(state);
            Ok(logged_bepfe(opened, &ControllerLog::default()))
        })
    }

    #[test]
    fn track_profiles_on_a_bepfe_box_have_its_pins_and_start_lights() {
        // The store cannot depend on the connector, so it keeps its own.
        assert_eq!(slotpilot_store::BEPFE_MAX_PINS, bepfe::MAX_PINS);
        assert_eq!(
            bepfe_options(BepfeRelays::default(), None),
            bepfe::Options::default()
        );
        for light in [
            BepfeLight::FiveReds,
            BepfeLight::FourRedsGreen,
            BepfeLight::RedGreen,
        ] {
            let of_the_box = bepfe_options(BepfeRelays::Classic, Some(light)).start_light;
            assert_eq!(of_the_box.light_type(), Some(light.light_type()));
            assert_eq!(usize::from(of_the_box.reds()), light.reds());
        }
    }

    #[test]
    fn a_bepfe_box_is_wanted_with_its_wiring_which_the_connector_takes() {
        let track = bepfe_track();
        let wanted = wanted(&track);
        let (device, config) = hardware(&wanted);
        assert_eq!(
            device,
            &Device::Bepfe {
                port: "COM9".into(),
                relays: BepfeRelays::Classic,
                start_light: Some(BepfeLight::FourRedsGreen),
            }
        );
        assert_eq!(device.kind(), ControllerKind::Bepfe);
        assert_eq!(device.port(), Some("COM9"));
        assert!(bepfe::host::wiring(config.clone()).is_ok());
        // The levels in the file have no meaning.
        for lane in &config.lanes {
            assert_eq!(lane.sensor.unwrap().active, Level::High);
            assert_eq!(lane.power.unwrap().on, Level::High);
        }
    }

    #[test]
    fn says_why_a_bepfe_box_cannot_be_opened() {
        let mut open = hardware_opener(
            ControllerLog::default(),
            OsrpNetwork::default(),
            no_bluetooth(),
            CuBluetooth::default(),
        );
        let config = WiringConfig::new(vec![]);
        let missing = bepfe_at("/dev/no-such-box");
        let failure = open(&missing, config.clone()).err().unwrap();
        assert_eq!(failure.error, ControllerError::Port);

        let mut options = bepfe_options(BepfeRelays::Standard, None);
        options.timing.answer = Duration::from_millis(20);
        let start = |inputs: u8, silent: bool, config: WiringConfig| {
            let (fake, state) = bepfe::fake::FakeBox::new();
            state.lock().unwrap().inputs = inputs;
            state.lock().unwrap().silent = silent;
            let failed = bepfe::start_at("COM9", fake, config, options).err();
            Failure::from(failed.unwrap()).error
        };
        assert_eq!(start(8, true, config.clone()), ControllerError::NoAnswer);
        let two_lanes = hardware(&wanted(&bepfe_track())).1.clone();
        assert_eq!(start(1, false, two_lanes), ControllerError::Wiring);
        let mut buttons = config;
        buttons.start_buttons = vec![Input {
            number: 1,
            active: Level::Low,
        }];
        assert_eq!(start(8, false, buttons), ControllerError::Wiring);
    }

    /// What the connection thread reported, in order.
    #[derive(Debug)]
    enum Report {
        Attached,
        Detached,
        Event(TrackEvent),
        Lost,
        Interrupted(bool),
        Changed,
    }

    /// Reports what the connection thread does, and keeps the controller
    /// attached last as the race does, until the next one comes.
    struct Recorder(
        Mutex<mpsc::Sender<Report>>,
        Mutex<Option<Arc<dyn Controller>>>,
    );

    impl Target for Recorder {
        fn attach(&self, _device: &DeviceId, controller: Arc<dyn Controller>) {
            *self.1.lock().unwrap() = Some(controller);
            let _ = self.0.lock().unwrap().send(Report::Attached);
        }
        fn event(&self, _device: &DeviceId, event: TrackEvent) {
            let _ = self.0.lock().unwrap().send(Report::Event(event));
        }
        fn lost(&self, _device: &DeviceId) {
            let _ = self.0.lock().unwrap().send(Report::Lost);
        }
        fn interrupted(&self, _device: &DeviceId, interrupted: bool) {
            let _ = self
                .0
                .lock()
                .unwrap()
                .send(Report::Interrupted(interrupted));
        }
        fn detach(&self, _device: &DeviceId) {
            *self.1.lock().unwrap() = None;
            let _ = self.0.lock().unwrap().send(Report::Detached);
        }
        fn changed(&self) {
            let _ = self.0.lock().unwrap().send(Report::Changed);
        }
    }

    /// The id of the main device of `cockpitxp_due_track`.
    fn due() -> slotpilot_store::DeviceId {
        slotpilot_store::DeviceId::new("due").unwrap()
    }

    fn pin(input: u8) -> InputPin {
        InputPin {
            device: due(),
            input,
            active: slotpilot_store::Level::Low,
        }
    }

    /// Two lanes on inputs 1 and 2, relays on outputs 3 and 4, chaos
    /// buttons on input 5 (lane 2) and 6 (no lane).
    fn cockpitxp_due_track(port: &str) -> TrackProfile {
        let lane = |sensor: u8, relay: u8| LaneProfile {
            color: "#ff0000".into(),
            min_lap: Duration::from_secs(1),
            sensor: Some(pin(sensor)),
            power: Some(OutputPin {
                device: due(),
                output: relay,
                on: slotpilot_store::Level::High,
            }),
            ..LaneProfile::default()
        };
        TrackProfile {
            id: "t".into(),
            uuid: None,
            name: "Track".into(),
            grid: Grid::BeforeLine,
            lanes: vec![lane(1, 3), lane(2, 4)],
            devices: vec![DeviceProfile {
                main: true,
                ..DeviceProfile::new(
                    due(),
                    "Due",
                    ControllerChoice::CockpitXpDue { port: port.into() },
                )
            }],
            buttons: vec![
                TrackButton {
                    kind: ButtonKind::Switch,
                    ..TrackButton::chaos(due(), 5, slotpilot_store::Level::Low, Some(1))
                },
                TrackButton::chaos(due(), 6, slotpilot_store::Level::Low, None),
            ],
            keys: Vec::new(),
            start_button_hold: slotpilot_store::DEFAULT_START_BUTTON_HOLD,
            sensor_bounce: Default::default(),
            marks_per_lap: None,
        }
    }

    #[test]
    fn a_track_hands_its_start_lights_to_the_controller() {
        let mut track = cockpitxp_due_track("/dev/ttyACM0");
        let Wanted::Hardware { config, .. } = wanted(&track) else {
            panic!("hardware expected");
        };
        assert_eq!(config.start_lights, vec![]);
        let out = |output| LampOutput {
            output,
            on: slotpilot_store::Level::Low,
        };
        track.main_device_mut().start_lights = vec![StartLight::Outputs {
            light_type: slotpilot_core::LightType::F1,
            red: vec![out(5), out(6)],
            green: Some(out(7)),
            yellow: None,
            ambers: Vec::new(),
            yellow_blinks: true,
        }];
        let Wanted::Hardware { config, .. } = wanted(&track) else {
            panic!("hardware expected");
        };
        let low = |number| Output {
            number,
            on: Level::Low,
        };
        assert_eq!(
            config.start_lights,
            vec![StartLightOutputs {
                red: vec![low(5), low(6)],
                green: Some(low(7)),
                ..StartLightOutputs::default()
            }]
        );
    }

    #[test]
    fn start_lights_keep_their_type_and_ambers() {
        let mut track = cockpitxp_due_track("/dev/ttyACM0");
        track.main_device_mut().start_lights = vec![
            StartLight::Outputs {
                light_type: LightType::TrafficLight,
                red: vec![lamp(5)],
                green: Some(lamp(7)),
                yellow: Some(lamp(6)),
                ambers: Vec::new(),
                yellow_blinks: true,
            },
            StartLight::Outputs {
                light_type: LightType::DragTree,
                red: vec![lamp(8)],
                green: Some(lamp(12)),
                yellow: None,
                ambers: vec![lamp(9), lamp(10), lamp(11)],
                yellow_blinks: true,
            },
        ];
        let Wanted::Hardware { config, .. } = wanted(&track) else {
            panic!("hardware expected");
        };
        let high = |number| Output {
            number,
            on: Level::High,
        };
        assert_eq!(
            config.start_lights,
            vec![
                StartLightOutputs {
                    light_type: LightType::TrafficLight,
                    red: vec![high(5)],
                    yellow: Some(high(6)),
                    ambers: Vec::new(),
                    green: Some(high(7)),
                },
                StartLightOutputs {
                    light_type: LightType::DragTree,
                    red: vec![high(8)],
                    yellow: None,
                    ambers: vec![high(9), high(10), high(11)],
                    green: Some(high(12)),
                },
            ]
        );
    }

    /// `cockpitxp_due_track` with a USB box `relays` that pauses the race
    /// when it fails and has nothing on it yet.
    fn with_relays() -> TrackProfile {
        let mut track = cockpitxp_due_track("/dev/ttyACM0");
        track.devices.push(DeviceProfile::new(
            relays(),
            "Relays",
            ControllerChoice::CockpitXpUsbBox {
                box_number: Some(2),
            },
        ));
        track
    }

    fn relays() -> slotpilot_store::DeviceId {
        slotpilot_store::DeviceId::new("relays").unwrap()
    }

    fn lamp(output: u8) -> LampOutput {
        LampOutput {
            output,
            on: slotpilot_store::Level::High,
        }
    }

    fn green_light(output: u8) -> StartLight {
        StartLight::Outputs {
            light_type: slotpilot_core::LightType::F1,
            red: Vec::new(),
            green: Some(lamp(output)),
            yellow: None,
            ambers: Vec::new(),
            yellow_blinks: true,
        }
    }

    fn hardware(wanted: &Wanted) -> (&Device, &WiringConfig) {
        match wanted {
            Wanted::Hardware { device, config, .. } => (device, config),
            other => panic!("hardware expected, not {other:?}"),
        }
    }

    #[test]
    fn every_device_gets_every_lane_with_only_its_own_pins() {
        let mut track = with_relays();
        track.lanes[0].power.as_mut().unwrap().device = relays();
        track.buttons[1].device = relays();
        track.devices[1].start_lights = vec![green_light(1), green_light(2)];
        let wanted = wanted_devices(&track);
        let ids: Vec<_> = wanted.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [due(), relays()]);

        let (device, due_config) = hardware(&wanted[0].1);
        assert_eq!(*device, Device::CockpitXpDue("/dev/ttyACM0".into()));
        assert_eq!(due_config.lanes.len(), 2);
        assert_eq!(due_config.lanes[0].sensor.unwrap().number, 1);
        assert_eq!(due_config.lanes[0].power, None);
        assert_eq!(due_config.lanes[1].power.unwrap().number, 4);
        let buttons: Vec<_> = due_config
            .chaos_buttons
            .iter()
            .map(|button| (button.input.number, button.lane))
            .collect();
        assert_eq!(buttons, [(5, Some(1))]);
        assert!(due_config.start_lights.is_empty());

        let (device, relay_config) = hardware(&wanted[1].1);
        assert_eq!(*device, Device::CockpitXpUsbBox(Some(2)));
        assert_eq!(relay_config.lanes.len(), 2);
        assert!(relay_config.lanes.iter().all(|lane| lane.sensor.is_none()));
        assert_eq!(relay_config.lanes[0].power.unwrap().number, 3);
        assert_eq!(relay_config.lanes[1].power, None);
        let buttons: Vec<_> = relay_config
            .chaos_buttons
            .iter()
            .map(|button| (button.input.number, button.lane))
            .collect();
        assert_eq!(buttons, [(6, None)]);
        assert_eq!(relay_config.start_lights.len(), 2);
    }

    #[test]
    fn every_device_gets_its_own_start_buttons_and_the_hold_time() {
        let mut track = with_relays();
        let pin = |device, input| TrackButton::start(device, input, slotpilot_store::Level::Low);
        // Among chaos buttons, which are no start buttons.
        track
            .buttons
            .splice(1..1, [pin(relays(), 7), pin(due(), 9), pin(relays(), 8)]);
        track.start_button_hold = Duration::from_millis(2_500);
        let wanted = wanted_devices(&track);
        let inputs = |config: &WiringConfig| -> Vec<u8> {
            config
                .start_buttons
                .iter()
                .map(|input| input.number)
                .collect()
        };
        let (_, due_config) = hardware(&wanted[0].1);
        assert_eq!(inputs(due_config), [9]);
        assert_eq!(due_config.start_hold, Duration::from_millis(2_500));
        // The chaos buttons of the list stay chaos buttons, with their lane.
        let chaos: Vec<_> = due_config
            .chaos_buttons
            .iter()
            .map(|button| (button.input.number, button.lane, button.switch))
            .collect();
        assert_eq!(chaos, [(5, Some(1), true), (6, None, false)]);
        let (_, relay_config) = hardware(&wanted[1].1);
        assert_eq!(inputs(relay_config), [7, 8]);
        assert_eq!(relay_config.start_buttons[0].active, Level::Low);
    }

    #[test]
    fn every_device_gets_its_own_ready_buttons_with_their_lane() {
        let mut track = with_relays();
        let ready = |device, input, lane| {
            TrackButton::ready(device, input, slotpilot_store::Level::Low, lane)
        };
        track.buttons.extend([
            ready(relays(), 7, 1),
            ready(due(), 9, 0),
            ready(relays(), 8, 0),
        ]);
        let wanted = wanted_devices(&track);
        let buttons = |config: &WiringConfig| -> Vec<(u8, usize)> {
            config
                .ready_buttons
                .iter()
                .map(|button| (button.input.number, button.lane))
                .collect()
        };
        let (_, due_config) = hardware(&wanted[0].1);
        assert_eq!(buttons(due_config), [(9, 0)]);
        assert!(due_config.start_buttons.is_empty());
        let (_, relay_config) = hardware(&wanted[1].1);
        assert_eq!(buttons(relay_config), [(7, 1), (8, 0)]);
        assert!(relay_config.start_buttons.is_empty());
    }

    #[test]
    fn a_device_without_pins_is_connected_all_the_same() {
        let wanted = wanted_devices(&with_relays());
        let (device, config) = hardware(&wanted[1].1);
        assert_eq!(*device, Device::CockpitXpUsbBox(Some(2)));
        assert_eq!(config.lanes.len(), 2);
        assert!(
            config
                .lanes
                .iter()
                .all(|lane| *lane == LaneConfig::default())
        );
        assert!(config.chaos_buttons.is_empty());
    }

    #[test]
    fn timing_inputs_are_wired_on_the_device_they_are_on() {
        let on_relays = |input| InputPin {
            device: relays(),
            ..pin(input)
        };
        let mut track = with_relays();
        track.lanes[1].sensor = Some(on_relays(2));
        track.lanes[0].refuel = LaneRefuel::Zone {
            entry: Some(on_relays(7)),
            exit: Some(on_relays(8)),
        };
        track.lanes[0].timing_points = vec![
            slotpilot_store::TimingPoint {
                sensor: Some(pin(9)),
            },
            slotpilot_store::TimingPoint {
                sensor: Some(on_relays(10)),
            },
        ];
        track.lanes[1].speed_trap = Some(SpeedTrap::Sensors {
            entry: Some(on_relays(11)),
            exit: Some(on_relays(12)),
            distance_cm: 40,
        });
        let wanted = wanted_devices(&track);
        let due_config = hardware(&wanted[0].1).1;
        let relay_config = hardware(&wanted[1].1).1;
        assert_eq!(due_config.lanes[1].sensor, None);
        assert_eq!(relay_config.lanes[1].sensor.unwrap().number, 2);
        assert_eq!(due_config.lanes[0].refuel, None);
        assert!(matches!(
            relay_config.lanes[0].refuel,
            Some(RefuelInputs::Zone { entry, exit }) if (entry.number, exit.number) == (7, 8)
        ));
        // Each timing point keeps its place on both devices.
        let numbers = |config: &WiringConfig| -> Vec<Option<u8>> {
            config.lanes[0]
                .timing_points
                .iter()
                .map(|point| point.map(|input| input.number))
                .collect()
        };
        assert_eq!(numbers(due_config), [Some(9), None]);
        assert_eq!(numbers(relay_config), [None, Some(10)]);
        assert_eq!(due_config.lanes[1].speed_trap, None);
        assert_eq!(
            relay_config.lanes[1]
                .speed_trap
                .map(|trap| (trap.entry.number, trap.exit.number)),
            Some((11, 12))
        );
    }

    #[test]
    fn a_lamp_on_an_output_used_already_is_refused() {
        let mut track = with_relays();
        track.lanes[0].power.as_mut().unwrap().device = relays();
        track.devices[1].start_lights = vec![green_light(3)];
        assert_eq!(
            wanted_devices(&track)[1].1,
            Wanted::Unusable(
                ControllerKind::CockpitXpUsbBox,
                ControllerError::Wiring,
                "device \"relays\": output 3 is wired to a lamp and another load".into()
            )
        );
    }

    #[test]
    fn a_track_asks_for_its_controller_and_wiring() {
        let mut track = cockpitxp_due_track("/dev/ttyACM0");
        let Wanted::Hardware { device, config, .. } = wanted(&track) else {
            panic!("hardware expected");
        };
        assert_eq!(device, Device::CockpitXpDue("/dev/ttyACM0".into()));
        assert_eq!(config.lanes.len(), 2);
        assert_eq!(config.lanes[1].sensor.unwrap().number, 2);
        assert_eq!(config.lanes[1].sensor.unwrap().active, Level::Low);
        assert_eq!(
            config.lanes[0].power,
            Some(Output {
                number: 3,
                on: Level::High
            })
        );
        let buttons: Vec<_> = config
            .chaos_buttons
            .iter()
            .map(|button| (button.input.number, button.lane, button.switch))
            .collect();
        assert_eq!(buttons, [(5, Some(1), true), (6, None, false)]);

        assert_eq!(config.lanes[0].refuel, None);

        track.lanes[0].refuel = LaneRefuel::Sensor {
            sensor: Some(pin(7)),
        };
        track.lanes[1].refuel = LaneRefuel::Zone {
            entry: Some(pin(8)),
            exit: Some(pin(9)),
        };
        let Wanted::Hardware { config, .. } = wanted(&track) else {
            panic!("hardware expected");
        };
        assert_eq!(
            config.lanes[0].refuel,
            Some(RefuelInputs::Sensor(Input {
                number: 7,
                active: Level::Low
            }))
        );
        assert!(matches!(
            config.lanes[1].refuel,
            Some(RefuelInputs::Zone { entry, exit }) if entry.number == 8 && exit.number == 9
        ));
        track.lanes[1].refuel = LaneRefuel::Nowhere;
        let Wanted::Hardware { config, .. } = wanted(&track) else {
            panic!("hardware expected");
        };
        assert_eq!(config.lanes[1].refuel, None);
        track.lanes[1].refuel = LaneRefuel::Zone {
            entry: Some(pin(8)),
            exit: None,
        };
        assert!(matches!(
            wanted(&track),
            Wanted::Unusable(ControllerKind::CockpitXpDue, ControllerError::Wiring, _)
        ));
        track.lanes[1].refuel = LaneRefuel::StartFinish;

        track.lanes[0].timing_points = vec![slotpilot_store::TimingPoint {
            sensor: Some(pin(10)),
        }];
        track.lanes[0].speed_trap = Some(SpeedTrap::Sensors {
            entry: Some(pin(11)),
            exit: Some(pin(12)),
            distance_cm: 40,
        });
        track.lanes[1].speed_trap = Some(SpeedTrap::Sector {
            sector: 1,
            length_cm: 100,
        });
        let Wanted::Hardware { config, .. } = wanted(&track) else {
            panic!("hardware expected");
        };
        assert_eq!(
            config.lanes[0].timing_points[0].map(|pin| pin.number),
            Some(10)
        );
        assert!(matches!(
            config.lanes[0].speed_trap,
            Some(SpeedTrapInputs { entry, exit }) if entry.number == 11 && exit.number == 12
        ));
        // A trap in a sector needs no inputs of its own.
        assert_eq!(config.lanes[1].speed_trap, None);
        track.lanes[0].timing_points[0].sensor = None;
        assert!(matches!(
            wanted(&track),
            Wanted::Unusable(ControllerKind::CockpitXpDue, ControllerError::Wiring, _)
        ));
        track.lanes[0].timing_points.clear();
        track.lanes[0].speed_trap = Some(SpeedTrap::Sensors {
            entry: None,
            exit: Some(pin(12)),
            distance_cm: 40,
        });
        assert!(matches!(
            wanted(&track),
            Wanted::Unusable(ControllerKind::CockpitXpDue, ControllerError::Wiring, _)
        ));
        track.lanes[0].speed_trap = None;
        track.lanes[1].speed_trap = None;

        track.lanes[0].sensor = None;
        assert!(matches!(
            wanted(&track),
            Wanted::Unusable(ControllerKind::CockpitXpDue, ControllerError::Wiring, _)
        ));
        track.main_device_mut().connection = ControllerChoice::CockpitXpUsbBox {
            box_number: Some(2),
        };
        assert!(matches!(
            wanted(&track),
            Wanted::Unusable(ControllerKind::CockpitXpUsbBox, ControllerError::Wiring, _)
        ));
        track.main_device_mut().connection = ControllerChoice::default();
        assert_eq!(wanted(&track), Wanted::Simulator(SimOptions::default()));
        track.main_device_mut().connection = ControllerChoice::Simulator(SimulatorOptions {
            halts: true,
            own_start_lights: true,
        });
        assert_eq!(
            wanted(&track),
            Wanted::Simulator(SimOptions {
                halts: true,
                own_start_lights: true
            })
        );
    }

    #[test]
    fn a_track_on_the_cockpitxp_usb_box_asks_for_the_box_by_its_number() {
        let mut track = cockpitxp_due_track("");
        track.main_device_mut().connection = ControllerChoice::CockpitXpUsbBox {
            box_number: Some(2),
        };
        let Wanted::Hardware { device, config, .. } = wanted(&track) else {
            panic!("hardware expected");
        };
        assert_eq!(device, Device::CockpitXpUsbBox(Some(2)));
        assert_eq!(config.lanes[1].sensor.unwrap().number, 2);
        // Without a number: whichever single box is plugged in.
        track.main_device_mut().connection = ControllerChoice::CockpitXpUsbBox { box_number: None };
        let Wanted::Hardware { device, .. } = wanted(&track) else {
            panic!("hardware expected");
        };
        assert_eq!(device, Device::CockpitXpUsbBox(None));
    }

    #[test]
    fn a_serial_port_the_service_may_not_open_is_an_access_failure() {
        use std::io::ErrorKind;
        let refused = || {
            serialport::Error::new(
                serialport::ErrorKind::Io(ErrorKind::PermissionDenied),
                "denied",
            )
        };
        let missing = || serialport::Error::new(serialport::ErrorKind::NoDevice, "gone");
        for (port, code) in [
            (refused(), ControllerError::Access),
            (missing(), ControllerError::Port),
        ] {
            assert_eq!(Failure::from(due::OpenError::Port(port)).error, code);
        }
        for (port, code) in [
            (refused(), ControllerError::Access),
            (missing(), ControllerError::Port),
        ] {
            assert_eq!(Failure::from(osrp::OpenError::Port(port)).error, code);
        }
        for (port, code) in [
            (refused(), ControllerError::Access),
            (missing(), ControllerError::Port),
        ] {
            assert_eq!(Failure::from(adalight::OpenError::Port(port)).error, code);
        }
    }

    #[test]
    fn says_why_a_cockpitxp_usb_box_cannot_be_opened() {
        use slotpilot_cc_cockpitxp::usbbox::OpenError as BoxError;
        use std::io::{Error, ErrorKind};
        for (error, code) in [
            (BoxError::NotFound, ControllerError::NotFound),
            (BoxError::NoSuchBox(2), ControllerError::NotFound),
            (BoxError::SeveralBoxes(2), ControllerError::SeveralBoxes),
            (
                BoxError::Io(Error::from(ErrorKind::PermissionDenied)),
                ControllerError::Access,
            ),
            (
                BoxError::Io(Error::from(ErrorKind::TimedOut)),
                ControllerError::NoAnswer,
            ),
            (
                BoxError::Io(Error::from(ErrorKind::BrokenPipe)),
                ControllerError::Io,
            ),
            (BoxError::UnknownKind(6), ControllerError::UnknownBoard),
        ] {
            let failure = Failure::from(error);
            assert_eq!(failure.error, code);
            assert!(failure.detail.is_some());
        }
    }

    /// Opens a fake Cockpit-XP controller for every port but `missing`, where
    /// nothing answers; each fake's state comes out of the channel. Fake
    /// USB boxes are only there with [`fake_cockpitxp_usb_box_opener`].
    pub(crate) fn fake_cockpitxp_due_opener() -> (Opener, mpsc::Receiver<Arc<Mutex<FakeState>>>) {
        let (sender, boards) = mpsc::channel();
        let opener: Opener = Box::new(move |device, config| {
            let Device::CockpitXpDue(port) = device else {
                return Err(usbbox::OpenError::NotFound.into());
            };
            if port == "missing" {
                return Err(OpenError::NoAnswer.into());
            }
            let (board, state) = FakeBoard::new();
            let _ = sender.send(state);
            start(board, config, timing())
                .map(Opened::from)
                .map_err(Failure::from)
        });
        (opener, boards)
    }

    /// Opens a fake Cockpit-XP controller on every port but `missing`, where
    /// nothing answers, each fake's port and state sent to `boards`; a port
    /// named `…-once` answers only the first time, as a board that stays
    /// lost. Their clocks follow the host's, so the service can match them.
    pub(crate) fn fake_cockpitxp_due_opener_to(
        boards: mpsc::Sender<(String, Arc<Mutex<FakeState>>)>,
    ) -> Opener {
        let mut opened = false;
        Box::new(move |device, config| {
            let Device::CockpitXpDue(port) = device else {
                return Err(usbbox::OpenError::NotFound.into());
            };
            if port == "missing" || (port.ends_with("-once") && opened) {
                return Err(OpenError::NoAnswer.into());
            }
            opened = true;
            let (board, state) = FakeBoard::new();
            state.lock().unwrap().real_time = Some(std::time::Instant::now());
            if port.contains("small") {
                // A board with fewer outputs.
                state.lock().unwrap().board = [0x0E, 0x0E];
            }
            if port.contains("ahead") {
                // Its clock began long before the others'.
                state.lock().unwrap().now += 500_000;
            }
            let _ = boards.send((port.clone(), state));
            start(board, config, timing())
                .map(Opened::from)
                .map_err(Failure::from)
        })
    }

    /// Opens a fake USB box with box number 1, asked for by its number or
    /// without one; there is no other box.
    pub(crate) fn fake_cockpitxp_usb_box_opener()
    -> (Opener, mpsc::Receiver<Arc<Mutex<FakeBoxState>>>) {
        let (sender, boxes) = mpsc::channel();
        let opener: Opener = Box::new(move |device, config| {
            let Device::CockpitXpUsbBox(None | Some(1)) = device else {
                return Err(usbbox::OpenError::NoSuchBox(2).into());
            };
            let (fake, state) = FakeBox::new();
            let _ = sender.send(state);
            let timing = usbbox::Timing {
                idle_poll: Duration::from_millis(1),
                max_missed: 3,
            };
            usbbox::start(fake, config, timing)
                .map(Opened::from)
                .map_err(Failure::from)
        });
        (opener, boxes)
    }

    /// Opens a fake OSRP device on any port but `"small"`, where the
    /// device lacks pin 6.
    fn fake_osrp_opener() -> (Opener, mpsc::Receiver<Arc<Mutex<osrp::fake::FakeState>>>) {
        let (sender, devices) = mpsc::channel();
        let opener: Opener = Box::new(move |device, config| {
            let Device::Osrp(port) = device else {
                return Err(usbbox::OpenError::NotFound.into());
            };
            let (fake, state) = osrp::fake::FakeDevice::new();
            if port == "small" {
                state.lock().unwrap().pins.retain(|(pin, ..)| *pin != 6);
            }
            let _ = sender.send(state);
            osrp::start(fake, config, osrp::Options::new(quick_osrp()))
                .map(Opened::from)
                .map_err(Failure::from)
        });
        (opener, devices)
    }

    /// OSRP timing for tests: answers and breaks noticed at once.
    pub(crate) fn quick_osrp() -> osrp::Timing {
        osrp::Timing {
            host: osrp::host::HostTiming {
                response: Duration::from_millis(150),
                silence: Duration::from_millis(400),
                ping_every: Duration::from_millis(30),
                chaos_retry: Duration::from_millis(100),
            },
            startup: Duration::from_millis(500),
            resume_within: Duration::from_secs(1),
            retry_every: Duration::from_millis(20),
        }
    }

    /// Bluetooth without a device.
    fn no_bluetooth() -> OsrpBluetooth {
        crate::osrp_ble::tests::fake(&Arc::new(osrp::fake::FakeAir::default()))
    }

    #[test]
    fn connects_an_osrp_device_over_bluetooth_by_its_uid() {
        let air = Arc::new(osrp::fake::FakeAir::default());
        let ble = air.add("dev-1", Some("OSRP Basement"), 23);
        let fake = ble.lock().unwrap().device.clone();
        let bluetooth = crate::osrp_ble::tests::fake(&air);
        let harness = Harness::with(
            hardware_opener(
                ControllerLog::default(),
                OsrpNetwork::default(),
                bluetooth,
                CuBluetooth::default(),
            ),
            mpsc::channel().1,
        );
        harness.until(|report| matches!(report, Report::Changed));
        let mut track = cockpitxp_due_track("");
        track.main_device_mut().connection = ControllerChoice::OsrpBle { uid: "F00D".into() };
        harness.link.want(track.main_device().id, wanted(&track));
        harness.wait_for(Link::connected);
        let status = harness.link.status();
        assert_eq!(status.kind, ControllerKind::OsrpBle);
        assert_eq!(status.uid.as_deref(), Some("F00D"));
        fake.lock().unwrap().set_input(1, Level::Low);
        assert!(matches!(
            harness.until(|report| matches!(report, Report::Event(TrackEvent::Pass { .. }))),
            Report::Event(TrackEvent::Pass { lane: 0, .. })
        ));

        // Out of range for a moment: the session goes on unnoticed.
        ble.lock().unwrap().in_range = false;
        fake.lock().unwrap().set_input(2, Level::Low);
        std::thread::sleep(Duration::from_millis(300));
        ble.lock().unwrap().in_range = true;
        loop {
            match harness.next() {
                Report::Event(TrackEvent::Pass { lane, .. }) => break assert_eq!(lane, 1),
                // On a slow machine the break may last long enough to show.
                Report::Event(_) | Report::Changed | Report::Interrupted(_) => {}
                other => panic!("{other:?} before the pass"),
            }
        }
        assert!(harness.link.connected());
    }

    #[test]
    fn a_device_not_paired_says_so() {
        let air = Arc::new(osrp::fake::FakeAir::default());
        air.add("dev-1", None, 23).lock().unwrap().bonded = false;
        let bluetooth = crate::osrp_ble::tests::fake(&air);
        let harness = Harness::with(
            hardware_opener(
                ControllerLog::default(),
                OsrpNetwork::default(),
                bluetooth,
                CuBluetooth::default(),
            ),
            mpsc::channel().1,
        );
        let mut track = cockpitxp_due_track("");
        track.main_device_mut().connection = ControllerChoice::OsrpBle { uid: "F00D".into() };
        harness.link.want(track.main_device().id, wanted(&track));
        harness.wait_for(|link| link.status().state == DeviceState::Failed);
        let status = harness.link.status();
        assert_eq!(status.error, Some(ControllerError::NotPaired));
        assert!(status.detail.unwrap().contains("pair"));

        // Nothing in range at all.
        let empty = Arc::new(osrp::fake::FakeAir::default());
        let harness = Harness::with(
            hardware_opener(
                ControllerLog::default(),
                OsrpNetwork::default(),
                crate::osrp_ble::tests::fake(&empty),
                CuBluetooth::default(),
            ),
            mpsc::channel().1,
        );
        harness.link.want(track.main_device().id, wanted(&track));
        harness.wait_for(|link| link.status().state == DeviceState::Failed);
        assert_eq!(
            harness.link.status().error,
            Some(ControllerError::NotInRange)
        );
    }

    #[test]
    fn connects_an_osrp_device_on_the_network() {
        let (address, fake) = osrp::fake::listening();
        let harness = Harness::with(
            hardware_opener(
                ControllerLog::default(),
                OsrpNetwork::default(),
                no_bluetooth(),
                CuBluetooth::default(),
            ),
            mpsc::channel().1,
        );
        harness.until(|report| matches!(report, Report::Changed));
        let mut track = cockpitxp_due_track("");
        track.main_device_mut().connection = ControllerChoice::OsrpTcp {
            target: OsrpTarget::Address {
                host: "127.0.0.1".into(),
                port: address.port(),
            },
        };
        harness.link.want(track.main_device().id, wanted(&track));
        harness.wait_for(Link::connected);
        let status = harness.link.status();
        assert_eq!(status.kind, ControllerKind::OsrpTcp);
        assert_eq!(status.address, Some(address.to_string()));
        assert_eq!((status.port, status.uid), (None, None));

        fake.lock().unwrap().set_input(1, Level::Low);
        assert!(matches!(
            harness.until(|report| matches!(report, Report::Event(TrackEvent::Pass { .. }))),
            Report::Event(TrackEvent::Pass { lane: 0, .. })
        ));

        // Nobody listens there any more.
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        track.main_device_mut().connection = ControllerChoice::OsrpTcp {
            target: OsrpTarget::Address {
                host: "127.0.0.1".into(),
                port,
            },
        };
        harness.link.want(track.main_device().id, wanted(&track));
        harness.wait_for(|link| link.status().state == DeviceState::Failed);
        let status = harness.link.status();
        assert_eq!(status.error, Some(ControllerError::Unreachable));
        assert_eq!(status.address, Some(format!("127.0.0.1:{port}")));
    }

    #[test]
    fn the_controller_log_names_the_device_as_the_chosen_track_does() {
        // The link is made for the simulator that stands in on starting.
        let link = Link::default();
        let folder = tempfile::tempdir().unwrap();
        let log = log_in(folder.path());
        let log = log.for_device(link.name());
        let track = cockpitxp_due_track("/nowhere");
        link.want(due(), wanted(&track));
        log.note("opening");
        // The same device under another id stays connected.
        link.want(relays(), wanted(&track));
        log.note("pass");
        let text = std::fs::read_to_string(log.path().unwrap()).unwrap();
        assert!(text.contains(&format!("\t[{}] opening", due())), "{text}");
        assert!(text.contains(&format!("\t[{}] pass", relays())), "{text}");
    }

    #[test]
    fn a_short_break_of_an_osrp_device_goes_unnoticed() {
        let (address, fake) = osrp::fake::listening();
        let harness = Harness::with(
            hardware_opener(
                ControllerLog::default(),
                OsrpNetwork::default(),
                no_bluetooth(),
                CuBluetooth::default(),
            ),
            mpsc::channel().1,
        );
        harness.until(|report| matches!(report, Report::Changed));
        let mut track = cockpitxp_due_track("");
        track.main_device_mut().connection = ControllerChoice::OsrpTcp {
            target: OsrpTarget::Address {
                host: "127.0.0.1".into(),
                port: address.port(),
            },
        };
        harness.link.want(track.main_device().id, wanted(&track));
        harness.until(|report| matches!(report, Report::Attached));
        harness.until(|report| matches!(report, Report::Changed));
        {
            let mut fake = fake.lock().unwrap();
            fake.cut();
            fake.set_input(2, Level::Low);
        }
        // The pass of the break comes, and nothing else happens first.
        loop {
            match harness.next() {
                Report::Event(TrackEvent::Pass { lane, .. }) => break assert_eq!(lane, 1),
                // On a slow machine the break may last long enough to show.
                Report::Event(_) | Report::Changed | Report::Interrupted(_) => {}
                other => panic!("{other:?} before the pass"),
            }
        }
        assert!(harness.link.connected());
        // Greeted again after the break, but configured once: the device
        // kept the configuration, and no BYE ended it.
        let fake = fake.lock().unwrap();
        assert!(fake.received_starting("HELLO").len() >= 2);
        assert_eq!(fake.received_starting("CFG END").len(), 1);
        assert!(fake.received_starting("BYE").is_empty());
    }

    #[test]
    fn a_device_asked_for_by_its_uid_shows_it() {
        let mut track = cockpitxp_due_track("");
        track.main_device_mut().connection = ControllerChoice::OsrpTcp {
            target: OsrpTarget::Uid("7C1F".into()),
        };
        let link = Link::default();
        link.want(track.main_device().id, wanted(&track));
        let status = link.status();
        assert_eq!(status.kind, ControllerKind::OsrpTcp);
        assert_eq!(status.uid.as_deref(), Some("7C1F"));
        assert_eq!(status.address, None);
    }

    #[test]
    fn connects_an_osrp_device_and_passes_its_events_on() {
        let (opener, devices) = fake_osrp_opener();
        let harness = Harness::with(opener, mpsc::channel().1);
        harness.until(|report| matches!(report, Report::Changed));
        let mut track = cockpitxp_due_track("");
        track.main_device_mut().connection = ControllerChoice::OsrpSerial {
            port: "/dev/ttyACM1".into(),
        };
        harness.link.want(track.main_device().id, wanted(&track));
        let fake = devices.recv_timeout(WAIT).unwrap();
        harness.wait_for(Link::connected);
        let status = harness.link.status();
        assert_eq!(status.kind, ControllerKind::OsrpSerial);
        assert_eq!(status.port.as_deref(), Some("/dev/ttyACM1"));
        assert_eq!(status.found_config, None);

        fake.lock().unwrap().set_input(2, Level::Low);
        assert!(matches!(
            harness.until(|report| matches!(report, Report::Event(TrackEvent::Pass { .. }))),
            Report::Event(TrackEvent::Pass { lane: 1, .. })
        ));

        // A device without a pin the wiring names does not fit.
        track.main_device_mut().connection = ControllerChoice::OsrpSerial {
            port: "small".into(),
        };
        harness.link.want(track.main_device().id, wanted(&track));
        harness.wait_for(|link| link.status().state == DeviceState::Failed);
        assert_eq!(harness.link.status().error, Some(ControllerError::Wiring));
    }

    /// A controller log that is on, in a file in `folder`.
    fn log_in(folder: &std::path::Path) -> ControllerLog {
        let log = ControllerLog::default();
        log.switch_on(folder, std::time::SystemTime::now()).unwrap();
        log
    }

    /// Reads the log until it holds `wanted`.
    fn log_with(log: &ControllerLog, wanted: &str) -> String {
        let deadline = Instant::now() + WAIT;
        loop {
            let text = std::fs::read_to_string(log.path().unwrap()).unwrap();
            if text.contains(wanted) {
                return text;
            }
            assert!(Instant::now() < deadline, "no {wanted:?} in {text}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_logged_controller_still_hands_on_its_events() {
        let folder = tempfile::tempdir().unwrap();
        let log = log_in(folder.path());
        let (board, state) = FakeBoard::new();
        let lane = LaneConfig::new(
            Input {
                number: 1,
                active: Level::Low,
            },
            None,
        );
        let cockpitxp = start(
            Tap::new(board, log.sink()),
            WiringConfig::new(vec![lane]),
            timing(),
        )
        .unwrap();
        let opened = logged_cockpitxp_due(cockpitxp, &log);
        log_with(&log, "connected: 32 inputs, 15 outputs, firmware 1.5");
        state.lock().unwrap().event(IDLE & !0b1);
        assert!(matches!(
            opened.connection.events.recv_timeout(WAIT),
            Ok(TrackEvent::Pass { lane: 0, .. })
        ));
        log_with(&log, "\tpass, lane 1\n");
        let sample = opened.connection.controller.clock_sample().unwrap();
        log_with(
            &log,
            &format!("\t{}\tclock sample, round trip ", sample.device.as_millis()),
        );
        state.lock().unwrap().unplugged = true;
        assert_eq!(
            opened.connection.events.recv_timeout(WAIT).err(),
            Some(RecvTimeoutError::Disconnected)
        );
        assert!((opened.ended)().is_some());
        log_with(&log, "connection ended: no answer");
    }

    #[test]
    fn a_logged_cockpitxp_usb_box_names_itself() {
        let folder = tempfile::tempdir().unwrap();
        let log = log_in(folder.path());
        let (fake, _state) = FakeBox::new();
        let timing = usbbox::Timing {
            idle_poll: Duration::from_millis(1),
            max_missed: 3,
        };
        let usb_box = usbbox::start(
            Tap::new(fake, log.sink()),
            WiringConfig::new(vec![]),
            timing,
        )
        .unwrap();
        let _opened = logged_cockpitxp_usb_box(usb_box, &log);
        let text = log_with(&log, "connected: box 1, ");
        assert!(text.contains("\t\t→ "), "{text}");
    }

    fn timing() -> Timing {
        Timing {
            response_timeout: Duration::from_millis(30),
            startup_timeout: Duration::from_millis(300),
            idle_poll: Duration::from_millis(1),
            output_refresh: Duration::from_millis(20),
            max_missed: 3,
        }
    }

    /// A connection thread whose Cockpit-XP controllers are fakes; each opened
    /// one's state comes out of the returned channel, and opening fails
    /// for a port named `missing`.
    struct Harness {
        link: Link,
        reports: mpsc::Receiver<Report>,
        boards: mpsc::Receiver<Arc<Mutex<FakeState>>>,
        sim: Simulator,
        thread: Option<thread::JoinHandle<()>>,
    }

    impl Harness {
        fn new() -> Harness {
            let (opener, boards) = fake_cockpitxp_due_opener();
            Harness::with(opener, boards)
        }

        fn with(opener: Opener, boards: mpsc::Receiver<Arc<Mutex<FakeState>>>) -> Harness {
            let link = Link::default();
            let (sender, reports) = mpsc::channel();
            let (sim, connection) = Simulator::new(8);
            let thread_link = link.clone();
            let thread_sim = sim.clone();
            let thread = thread::spawn(move || {
                let target = Recorder(Mutex::new(sender), Mutex::new(None));
                run(
                    &thread_link,
                    &target,
                    &thread_sim,
                    &SimulatorConnection::from(connection),
                    opener,
                    Duration::from_millis(50),
                );
            });
            Harness {
                link,
                reports,
                boards,
                sim,
                thread: Some(thread),
            }
        }

        fn next(&self) -> Report {
            self.reports.recv_timeout(WAIT).expect("a report in time")
        }

        /// Skips reports until one matches.
        fn until(&self, matches: impl Fn(&Report) -> bool) -> Report {
            loop {
                let report = self.next();
                if matches(&report) {
                    return report;
                }
            }
        }

        fn wait_for(&self, condition: impl Fn(&Link) -> bool) {
            let deadline = Instant::now() + WAIT;
            while !condition(&self.link) {
                assert!(Instant::now() < deadline, "condition not met in time");
                thread::sleep(Duration::from_millis(2));
            }
        }
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            self.link.stop();
            if let Some(thread) = self.thread.take() {
                thread.join().unwrap();
            }
        }
    }

    fn same_link(a: &Link, b: &Link) -> bool {
        Arc::ptr_eq(&a.inner, &b.inner)
    }

    #[test]
    fn links_go_on_with_the_main_device_as_a_single_link_did() {
        let links = Links::default();
        let spawned = Arc::new(Mutex::new(Vec::new()));
        let thread_spawned = spawned.clone();
        links.spawn_with(move |id, _link| thread_spawned.lock().unwrap().push(*id));
        // The simulator stands in until a track is wanted.
        assert_eq!(*spawned.lock().unwrap(), [crate::devices::stand_in()]);
        let stand_in = links.main();
        assert!(stand_in.simulated());

        let track = cockpitxp_due_track("/dev/ttyACM0");
        links.want(&track);
        let main = links.main();
        assert!(same_link(&main, &stand_in));
        let (id, wanted, generation) = main.current().unwrap();
        assert_eq!((id, wanted), (due(), Some(super::wanted(&track))));
        assert!(main.is_main());

        // The same device under another id stays connected.
        let mut renamed = track.clone();
        renamed.devices[0].id = slotpilot_store::DeviceId::new("main").unwrap();
        renamed.lanes.iter_mut().for_each(|lane| {
            lane.sensor.as_mut().unwrap().device = renamed.devices[0].id;
            lane.power.as_mut().unwrap().device = renamed.devices[0].id;
        });
        for button in &mut renamed.buttons {
            button.device = renamed.devices[0].id;
        }
        links.want(&renamed);
        assert!(same_link(&links.main(), &stand_in));
        let (id, _, unchanged) = main.current().unwrap();
        assert_eq!((id.as_str(), unchanged), ("main", generation));

        // Another device is connected anew on the same link.
        links.want(&cockpitxp_due_track("/dev/ttyACM1"));
        assert!(same_link(&links.main(), &stand_in));
        let (id, _, next) = main.current().unwrap();
        assert_eq!(id, due());
        assert_ne!(next, generation);
        // No thread was started but the first.
        assert_eq!(spawned.lock().unwrap().len(), 1);
        links.stop();
        assert_eq!(main.current(), None);
    }

    #[test]
    fn links_follow_the_devices_of_the_track() {
        let links = Links::default();
        let spawned = Arc::new(Mutex::new(Vec::new()));
        let thread_spawned = spawned.clone();
        links.spawn_with(move |id, _link| thread_spawned.lock().unwrap().push(*id));
        let mut track = with_relays();
        links.want(&track);
        assert_eq!(
            *spawned.lock().unwrap(),
            [crate::devices::stand_in(), relays()]
        );
        let relay_link = links.get(&relays()).unwrap();
        assert!(!relay_link.is_main());
        assert!(links.main().is_main());
        let (id, wanted, generation) = relay_link.current().unwrap();
        assert_eq!(id, relays());
        assert_eq!(
            hardware(&wanted.unwrap()).0,
            &Device::CockpitXpUsbBox(Some(2))
        );

        // Renamed, the box keeps its link and stays connected.
        let power = slotpilot_store::DeviceId::new("power").unwrap();
        track.devices[1].id = power;
        links.want(&track);
        assert!(links.get(&relays()).is_none());
        assert!(same_link(&links.get(&power).unwrap(), &relay_link));
        assert_eq!(relay_link.current().unwrap().2, generation);
        assert_eq!(spawned.lock().unwrap().len(), 2);

        // A track without it stops its link.
        links.want(&cockpitxp_due_track("/dev/ttyACM0"));
        assert_eq!(relay_link.current(), None);
        let ids: Vec<_> = links.all().into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, [due()]);
    }

    /// A track with a device on every kind of connection, the main one a
    /// Due on `/dev/ttyACM0`.
    pub(crate) const EVERY_CONNECTION_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Every connection",
        "grid": "past_line",
        "devices": [
            {"id": "due", "name": "Due", "main": true,
             "connection": {"kind": "cockpitxp_arduino_due", "port": "/dev/ttyACM0"}},
            {"id": "com", "name": "COM", "on_failure": "warn",
             "connection": {"kind": "cockpitxp_arduino_due", "port": "COM3"}},
            {"id": "box", "name": "Box", "on_failure": "warn",
             "connection": {"kind": "cockpitxp_usb_box", "box_number": 2}},
            {"id": "serial", "name": "Serial", "on_failure": "warn",
             "connection": {"kind": "osrp_serial", "port": "/dev/ttyACM1"}},
            {"id": "host", "name": "Host", "on_failure": "warn",
             "connection": {"kind": "osrp_tcp", "host": "10.0.0.5"}},
            {"id": "uid", "name": "Uid", "on_failure": "warn",
             "connection": {"kind": "osrp_tcp", "uid": "7C1F"}},
            {"id": "ble", "name": "Ble", "on_failure": "warn",
             "connection": {"kind": "osrp_ble", "uid": "BEEF"}},
            {"id": "gpio", "name": "Gpio", "on_failure": "warn",
             "connection": {"kind": "rpi_gpio"}},
            {"id": "bepfe", "name": "Bepfe", "on_failure": "warn",
             "connection": {"kind": "bepfe", "port": "COM7", "start_light": "red_green"}}
        ],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 1, "active": "low"},
             "power": {"device": "due", "output": 3, "on": "high"}}
        ]
    }"##;

    /// The ids of the links under a connector test.
    fn testing(links: &Links) -> Vec<String> {
        links
            .all()
            .into_iter()
            .filter(|(_, link)| link.status().state == DeviceState::Testing)
            .map(|(id, _)| id.as_str().to_owned())
            .collect()
    }

    #[test]
    fn a_connector_test_suspends_only_the_links_that_may_be_its_device() {
        let links = Links::default();
        links.want(&TrackProfile::from_json("every", EVERY_CONNECTION_TRACK).unwrap());
        let address = |host: &str| {
            Device::OsrpTcp(OsrpTarget::Address {
                host: host.into(),
                port: slotpilot_store::OSRP_TCP_PORT,
            })
        };
        let cases = [
            (Device::CockpitXpDue("/dev/ttyACM0".into()), vec!["due"]),
            (Device::CockpitXpDue("com3".into()), vec!["com"]),
            (Device::CockpitXpDue(r"\\.\COM3".into()), vec!["com"]),
            // A port is a port, whatever is tested on it.
            (Device::CockpitXpDue("/dev/ttyACM1".into()), vec!["serial"]),
            (Device::Osrp("/dev/ttyACM0".into()), vec!["due"]),
            (Device::CockpitXpDue("/dev/ttyACM9".into()), vec![]),
            (Device::Osrp("COM7".into()), vec!["bepfe"]),
            // Whatever its relays and its start light are said to be.
            (bepfe_at("com7"), vec!["bepfe"]),
            (bepfe_at("/dev/ttyACM0"), vec!["due"]),
            (Device::CockpitXpUsbBox(Some(2)), vec!["box"]),
            (Device::CockpitXpUsbBox(Some(3)), vec![]),
            // Without a number, any box may answer.
            (Device::CockpitXpUsbBox(None), vec!["box"]),
            (address("10.0.0.5"), vec!["host"]),
            (address("10.0.0.6"), vec![]),
            (Device::OsrpTcp(OsrpTarget::Uid("7C1F".into())), vec!["uid"]),
            // The same device, whichever way it is reached.
            (Device::OsrpBle("7c1f".into()), vec!["uid"]),
            (Device::RpiGpio, vec!["gpio"]),
            (Device::OsrpTcp(OsrpTarget::Uid("BEEF".into())), vec!["ble"]),
        ];
        for (device, expected) in cases {
            let suspended = links.suspend_matching(&device);
            assert_eq!(testing(&links), expected, "{device:?}");
            assert_eq!(suspended.len(), expected.len(), "{device:?}");
            for link in suspended {
                link.suspend(false);
            }
            assert!(testing(&links).is_empty(), "{device:?}");
        }

        // A device found by its uid is also the device at its address.
        let uid = links.get(&DeviceId::new("uid").unwrap()).unwrap();
        let (_, _, generation) = uid.current().unwrap();
        let found = Found {
            box_number: None,
            address: Some("10.0.0.9:7350".into()),
            found_config: None,
        };
        uid.set_state_found(generation, State::Connected, found);
        links.suspend_matching(&address("10.0.0.9"));
        assert_eq!(testing(&links), ["uid"]);
    }

    #[test]
    fn a_simulator_link_is_never_suspended_for_a_connector_test() {
        let links = Links::default();
        for device in [
            Device::CockpitXpDue("/dev/ttyACM0".into()),
            Device::CockpitXpUsbBox(None),
        ] {
            assert!(links.suspend_matching(&device).is_empty());
        }
        assert!(testing(&links).is_empty());
    }

    #[test]
    fn the_link_names_the_wanted_device_by_its_track_profile_id() {
        let link = Link::default();
        let (id, _, generation) = link.current().unwrap();
        assert_eq!(id, crate::devices::stand_in());
        // The same controller under another id stays connected.
        let sim = slotpilot_store::DeviceId::new("sim").unwrap();
        link.want(sim, Wanted::Simulator(SimOptions::default()));
        assert_eq!(
            link.current().unwrap(),
            (
                sim,
                Some(Wanted::Simulator(SimOptions::default())),
                generation
            )
        );
        assert!(link.connected());
        // Another one is connected anew, under its id.
        let track = cockpitxp_due_track("/dev/ttyACM0");
        link.want(due(), wanted(&track));
        let (id, _, next) = link.current().unwrap();
        assert_eq!((id, next), (due(), generation + 1));
        assert!(!link.connected());
    }

    #[test]
    fn starts_with_the_simulator_and_reads_its_events() {
        let harness = Harness::new();
        assert!(matches!(harness.next(), Report::Attached));
        assert!(matches!(harness.next(), Report::Changed));
        assert!(harness.link.connected());
        assert!(harness.link.simulated());
        harness.sim.pass(1).unwrap();
        assert!(matches!(
            harness.next(),
            Report::Event(TrackEvent::Pass { lane: 1, .. })
        ));
    }

    #[test]
    fn connects_the_cockpitxp_due_and_passes_its_events_on() {
        let harness = Harness::new();
        harness.until(|report| matches!(report, Report::Changed));
        harness
            .link
            .want(due(), wanted(&cockpitxp_due_track("/dev/ttyACM0")));
        assert_eq!(harness.link.status().state, DeviceState::Connecting);
        let board = harness.boards.recv_timeout(WAIT).unwrap();
        harness.until(|report| matches!(report, Report::Attached));
        harness.wait_for(Link::connected);
        let status = harness.link.status();
        assert_eq!(status.kind, ControllerKind::CockpitXpDue);
        assert_eq!(status.port.as_deref(), Some("/dev/ttyACM0"));
        assert!(!harness.link.simulated());

        {
            let mut board = board.lock().unwrap();
            board.event(IDLE & !0b10); // lane 2 passes
            board.event(IDLE & !0b10_0010); // the marshal's chaos button
        }
        assert!(matches!(
            harness.until(|report| matches!(report, Report::Event(TrackEvent::Pass { .. }))),
            Report::Event(TrackEvent::Pass { lane: 1, .. })
        ));
        assert!(matches!(
            harness.until(|report| matches!(report, Report::Event(TrackEvent::Chaos { .. }))),
            Report::Event(TrackEvent::Chaos { lanes, .. }) if lanes.is_empty()
        ));

        // The simulator again.
        harness.link.want(
            crate::devices::stand_in(),
            Wanted::Simulator(SimOptions::default()),
        );
        harness.until(|report| matches!(report, Report::Attached));
        harness.wait_for(Link::connected);
        assert!(harness.link.simulated());
    }

    #[test]
    fn connects_the_cockpitxp_usb_box_and_passes_its_events_on() {
        let (opener, boxes) = fake_cockpitxp_usb_box_opener();
        let harness = Harness::with(opener, mpsc::channel().1);
        harness.until(|report| matches!(report, Report::Changed));
        let mut track = cockpitxp_due_track("");
        track.main_device_mut().connection = ControllerChoice::CockpitXpUsbBox { box_number: None };
        harness.link.want(track.main_device().id, wanted(&track));
        // Without a number, the box's own shows once it is connected.
        assert_eq!(harness.link.status().box_number, None);
        let fake = boxes.recv_timeout(WAIT).unwrap();
        harness.wait_for(Link::connected);
        let status = harness.link.status();
        assert_eq!(status.kind, ControllerKind::CockpitXpUsbBox);
        assert_eq!(status.port, None);
        assert_eq!(status.box_number, Some(1));
        assert!(!harness.link.simulated());

        fake.lock().unwrap().event(usbbox::fake::IDLE & !0b10); // lane 2 passes
        assert!(matches!(
            harness.until(|report| matches!(report, Report::Event(TrackEvent::Pass { .. }))),
            Report::Event(TrackEvent::Pass { lane: 1, .. })
        ));

        // Another box number: none is plugged in.
        track.main_device_mut().connection = ControllerChoice::CockpitXpUsbBox {
            box_number: Some(2),
        };
        harness.link.want(track.main_device().id, wanted(&track));
        harness.wait_for(|link| link.status().state == DeviceState::Failed);
        let status = harness.link.status();
        assert_eq!(status.error, Some(ControllerError::NotFound));
        assert_eq!(status.box_number, Some(2));
    }

    /// `cockpitxp_due_track` on the Raspberry Pi's own pins, each ten higher.
    fn gpio_track() -> TrackProfile {
        let mut track = cockpitxp_due_track("");
        track.main_device_mut().connection = ControllerChoice::RpiGpio;
        for lane in &mut track.lanes {
            for pin in lane.sensor.iter_mut() {
                pin.input += 10;
            }
            for pin in lane.power.iter_mut() {
                pin.output += 20;
            }
        }
        for button in &mut track.buttons {
            button.input += 10;
        }
        track
    }

    #[test]
    fn connects_the_raspberry_pis_own_pins() {
        let pi = rpigpio::fake::FakePi::running();
        let header = pi.clone();
        let opener: Opener = Box::new(move |device, config| {
            assert_eq!(device, &Device::RpiGpio);
            rpigpio::start(&header, config)
                .map(Opened::from)
                .map_err(Failure::from)
        });
        let harness = Harness::with(opener, mpsc::channel().1);
        harness.until(|report| matches!(report, Report::Changed));
        let track = gpio_track();
        let sensor = track.lanes[0].sensor.unwrap();
        harness.link.want(track.main_device().id, wanted(&track));
        harness.wait_for(Link::connected);
        let status = harness.link.status();
        assert_eq!(status.kind, ControllerKind::RpiGpio);
        assert_eq!((status.port, status.uid), (None, None));
        pi.set(sensor.input, sensor.active == slotpilot_store::Level::High);
        assert!(matches!(
            harness.until(|report| matches!(report, Report::Event(TrackEvent::Pass { .. }))),
            Report::Event(TrackEvent::Pass { lane: 0, .. })
        ));
        harness.link.stop();
        let deadline = Instant::now() + WAIT;
        while !pi.is_free() {
            assert!(Instant::now() < deadline, "the pins stay taken");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn the_raspberry_pis_pins_say_why_they_cannot_be_used() {
        use rpigpio::OpenError;
        let in_use = OpenError::InUse {
            pin: 8,
            by: "spi0 CS0".into(),
        };
        for (error, code) in [
            (OpenError::NotAvailable, ControllerError::GpioMissing),
            (OpenError::NoChip, ControllerError::GpioMissing),
            (
                OpenError::Access("/dev/gpiochip0".into()),
                ControllerError::GpioAccess,
            ),
            (in_use, ControllerError::GpioInUse),
            (OpenError::Twice(4), ControllerError::Wiring),
        ] {
            let detail = error.to_string();
            let failure = Failure::from(error);
            assert_eq!(failure.error, code);
            assert_eq!(failure.detail, Some(detail));
        }
    }

    #[test]
    fn the_store_offers_the_pins_the_connector_has() {
        assert_eq!(slotpilot_store::RPI_GPIO_PINS, rpigpio::PINS);
    }

    #[test]
    fn a_usb_box_is_let_go_before_it_is_opened_again() {
        let (mut open, boxes) = fake_cockpitxp_usb_box_opener();
        let (sender, let_go) = mpsc::channel();
        // Everyone who had a controller keeps it, as the race and the
        // controller log do.
        let mut held: Vec<Arc<dyn Controller>> = Vec::new();
        let mut earlier: Option<Arc<Mutex<FakeBoxState>>> = None;
        let opener: Opener = Box::new(move |device, config| {
            if let Some(state) = &earlier {
                // Nobody polls the box any more.
                let polls = state.lock().unwrap().polls.len();
                thread::sleep(Duration::from_millis(30));
                let _ = sender.send(state.lock().unwrap().polls.len() == polls);
            }
            let opened = open(device, config)?;
            earlier = Some(boxes.recv_timeout(WAIT).unwrap());
            held.push(opened.connection.controller.clone());
            Ok(opened)
        });
        let harness = Harness::with(opener, mpsc::channel().1);
        let mut track = cockpitxp_due_track("");
        track.main_device_mut().connection = ControllerChoice::CockpitXpUsbBox { box_number: None };
        harness.link.want(track.main_device().id, wanted(&track));
        harness.wait_for(Link::connected);
        track.main_device_mut().connection = ControllerChoice::CockpitXpUsbBox {
            box_number: Some(1),
        };
        harness.link.want(track.main_device().id, wanted(&track));
        assert_eq!(let_go.recv_timeout(WAIT), Ok(true));
    }

    #[test]
    fn shows_why_a_controller_cannot_be_opened_and_tries_again() {
        let harness = Harness::new();
        harness.until(|report| matches!(report, Report::Changed));
        harness
            .link
            .want(due(), wanted(&cockpitxp_due_track("missing")));
        harness.until(|report| matches!(report, Report::Changed));
        let status = harness.link.status();
        assert_eq!(status.state, DeviceState::Failed);
        assert_eq!(status.error, Some(ControllerError::NoAnswer));
        assert!(status.detail.is_some());
        // Tried again, still failing, still shown.
        harness.until(|report| matches!(report, Report::Changed));
        assert_eq!(harness.link.status().state, DeviceState::Failed);
    }

    #[test]
    fn reports_a_lost_connection_and_reconnects() {
        let harness = Harness::new();
        harness.until(|report| matches!(report, Report::Changed));
        harness
            .link
            .want(due(), wanted(&cockpitxp_due_track("/dev/ttyACM0")));
        let board = harness.boards.recv_timeout(WAIT).unwrap();
        harness.wait_for(Link::connected);
        board.lock().unwrap().unplugged = true;
        harness.until(|report| matches!(report, Report::Lost));
        let status = harness.link.status();
        assert_eq!(status.state, DeviceState::Failed);
        assert_eq!(status.error, Some(ControllerError::Lost));
        // Why, in the connector's words.
        let detail = status.detail.expect("a reason");
        assert!(detail.contains("no answer"), "{detail}");
        // Plugged in again: a new board answers.
        harness.boards.recv_timeout(WAIT).unwrap();
        harness.wait_for(Link::connected);
    }

    #[test]
    fn a_connector_test_takes_the_port_until_it_is_over() {
        let harness = Harness::new();
        harness.until(|report| matches!(report, Report::Changed));
        harness
            .link
            .want(due(), wanted(&cockpitxp_due_track("/dev/ttyACM0")));
        let board = harness.boards.recv_timeout(WAIT).unwrap();
        harness.wait_for(Link::connected);

        harness.link.suspend(true);
        // The Cockpit-XP controller is handed back, so its port closes.
        harness.until(|report| matches!(report, Report::Attached));
        harness.wait_for(|link| link.status().state == DeviceState::Testing);
        assert!(!harness.link.connected());
        assert!(!harness.link.simulated());
        let deadline = Instant::now() + WAIT;
        while Arc::strong_count(&board) > 1 {
            assert!(Instant::now() < deadline, "the port is still open");
            thread::sleep(Duration::from_millis(2));
        }
        // Another track chosen meanwhile waits for the end of the test.
        harness.link.want(
            crate::devices::stand_in(),
            Wanted::Simulator(SimOptions::default()),
        );
        thread::sleep(Duration::from_millis(30));
        assert_eq!(harness.link.status().state, DeviceState::Testing);

        harness
            .link
            .want(due(), wanted(&cockpitxp_due_track("/dev/ttyACM0")));
        harness.link.suspend(false);
        harness.boards.recv_timeout(WAIT).unwrap();
        harness.wait_for(Link::connected);
    }

    #[test]
    fn a_profile_that_cannot_be_used_shows_why() {
        let harness = Harness::new();
        harness.until(|report| matches!(report, Report::Changed));
        let mut track = cockpitxp_due_track("/dev/ttyACM0");
        track.lanes[1].sensor = None;
        harness.link.want(track.main_device().id, wanted(&track));
        harness.until(|report| matches!(report, Report::Changed));
        let status = harness.link.status();
        assert_eq!(status.error, Some(ControllerError::Wiring));
        assert_eq!(status.detail.as_deref(), Some("lane 2 has no sensor"));
    }

    /// The fake OSRP device opened for an OSRP track, connected.
    fn osrp_connected(
        harness: &Harness,
        devices: &mpsc::Receiver<Arc<Mutex<osrp::fake::FakeState>>>,
    ) -> Arc<Mutex<osrp::fake::FakeState>> {
        harness.until(|report| matches!(report, Report::Changed));
        let mut track = cockpitxp_due_track("");
        track.main_device_mut().connection = ControllerChoice::OsrpSerial {
            port: "/dev/ttyACM1".into(),
        };
        harness.link.want(track.main_device().id, wanted(&track));
        let fake = devices.recv_timeout(WAIT).unwrap();
        harness.wait_for(Link::connected);
        assert!(harness.link.osrp().is_some());
        fake
    }

    /// Waits until the device's session has ended with `BYE` and nothing
    /// more is sent to it.
    fn session_ended(fake: &Arc<Mutex<osrp::fake::FakeState>>) {
        let deadline = Instant::now() + WAIT;
        while fake.lock().unwrap().received_starting("BYE").is_empty() {
            assert!(Instant::now() < deadline, "no BYE");
            thread::sleep(Duration::from_millis(5));
        }
        let before = fake.lock().unwrap().received.len();
        thread::sleep(Duration::from_millis(300));
        assert_eq!(fake.lock().unwrap().received.len(), before, "still talking");
    }

    #[test]
    fn a_break_is_told_of_once_it_lasts_and_then_long_enough_to_read() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let broken = |ms| {
            Some(Interruption {
                since: at(ms),
                events_kept: true,
            })
        };
        // Healed within half a second: nothing.
        let mut watch = BreakWatch::default();
        assert_eq!(watch.look(at(0), None), None);
        assert_eq!(watch.look(at(100), broken(50)), None);
        assert_eq!(watch.look(at(500), None), None);
        assert_eq!(watch.shown(), None);
        // One that lasts is told of once, its end at once, and it stays
        // shown for a second.
        assert_eq!(watch.look(at(1_100), broken(1_000)), None);
        assert_eq!(watch.look(at(1_500), broken(1_000)), Some(true));
        assert_eq!(watch.look(at(1_550), broken(1_000)), None);
        assert_eq!(watch.shown(), broken(1_000));
        assert_eq!(watch.look(at(1_600), None), Some(false));
        assert_eq!(watch.look(at(2_400), None), None);
        assert_eq!(watch.shown(), broken(1_000));
        assert_eq!(watch.look(at(2_500), None), None);
        assert_eq!(watch.shown(), None);
        // Broken again while it is still shown: told of again, no gap.
        assert_eq!(watch.look(at(4_000), broken(3_000)), Some(true));
        assert_eq!(watch.look(at(4_050), None), Some(false));
        assert_eq!(watch.look(at(4_650), broken(4_100)), Some(true));
        assert_eq!(watch.look(at(9_000), broken(4_100)), None);
        assert_eq!(watch.shown(), broken(4_100));
        // Over after long enough: gone at once.
        assert_eq!(watch.look(at(9_050), None), Some(false));
        assert_eq!(watch.shown(), None);
    }

    #[test]
    fn a_device_over_tcp_is_tried_again_soon_after_a_long_attempt() {
        let secs = Duration::from_secs;
        let tcp = Device::OsrpTcp(OsrpTarget::Uid("F00D".into()));
        assert_eq!(pause_after(&tcp, RETRY, Duration::ZERO), RETRY);
        assert_eq!(pause_after(&tcp, RETRY, secs(1)), secs(2));
        assert_eq!(pause_after(&tcp, RETRY, secs(3)), SHORTEST_PAUSE);
        let short = Duration::from_millis(50);
        assert_eq!(pause_after(&tcp, short, secs(3)), short);
        let ble = Device::OsrpBle("F00D".into());
        assert_eq!(pause_after(&ble, RETRY, secs(6)), RETRY);
    }

    /// Opens the one fake OSRP device; reached again after a break only
    /// while `reachable` says so.
    pub(crate) fn broken_osrp_opener(
        fake: Arc<Mutex<osrp::fake::FakeState>>,
        reachable: Arc<std::sync::atomic::AtomicBool>,
        resume_within: Duration,
    ) -> Opener {
        use std::sync::atomic::Ordering;
        Box::new(move |_device, config| {
            let connect = |fake: &Arc<Mutex<osrp::fake::FakeState>>,
                           reachable: &std::sync::atomic::AtomicBool| {
                if !reachable.load(Ordering::Relaxed) {
                    return Err(osrp::OpenError::NoAnswer);
                }
                osrp::fake::FakeDevice::connect(fake).map_err(osrp::OpenError::Connect)
            };
            let stream = connect(&fake, &reachable)?;
            let again = (fake.clone(), reachable.clone());
            let timing = osrp::Timing {
                resume_within,
                ..quick_osrp()
            };
            let options = osrp::Options::new(timing)
                .reopening(Box::new(move |_| connect(&again.0, &again.1)));
            osrp::start(stream, config, options)
                .map(Opened::from)
                .map_err(Failure::from)
        })
    }

    #[test]
    fn a_break_that_lasts_is_reported_and_over_once_the_device_is_back() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (_, fake) = osrp::fake::FakeDevice::new();
        let reachable = Arc::new(AtomicBool::new(true));
        let opener = broken_osrp_opener(fake.clone(), reachable.clone(), Duration::from_secs(60));
        let harness = Harness::with(opener, mpsc::channel().1);
        harness
            .link
            .want(due(), wanted(&osrp_track("/dev/ttyACM1")));
        harness.wait_for(Link::connected);
        assert_eq!(harness.link.status().interruption, None);

        // Silent, then out of reach: noticed, told of, still connected.
        reachable.store(false, Ordering::Relaxed);
        fake.lock().unwrap().cut();
        harness.until(|report| matches!(report, Report::Interrupted(true)));
        let status = harness.link.status();
        assert_eq!(status.state, DeviceState::Connected);
        assert!(status.interruption.unwrap().events_kept);
        fake.lock().unwrap().set_input(1, Level::Low);

        reachable.store(true, Ordering::Relaxed);
        // The pass handed over comes, nothing was lost, and it is over.
        let (mut passed, mut over) = (false, false);
        while !passed || !over {
            match harness.next() {
                Report::Event(TrackEvent::Pass { lane, .. }) => {
                    assert_eq!(lane, 0);
                    passed = true;
                }
                Report::Interrupted(interrupted) => {
                    assert!(!interrupted);
                    over = true;
                }
                Report::Event(_) | Report::Changed => {}
                other => panic!("{other:?} in the break"),
            }
        }
        harness.wait_for(|link| link.status().interruption.is_none());
        assert!(harness.link.connected());
    }

    #[test]
    fn a_break_that_is_not_healed_ends_as_a_lost_connection() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (_, fake) = osrp::fake::FakeDevice::new();
        let reachable = Arc::new(AtomicBool::new(true));
        let opener = broken_osrp_opener(
            fake.clone(),
            reachable.clone(),
            Duration::from_millis(1_500),
        );
        let harness = Harness::with(opener, mpsc::channel().1);
        harness
            .link
            .want(due(), wanted(&osrp_track("/dev/ttyACM1")));
        harness.wait_for(Link::connected);
        reachable.store(false, Ordering::Relaxed);
        fake.lock().unwrap().cut();
        harness.until(|report| matches!(report, Report::Interrupted(true)));
        harness.until(|report| matches!(report, Report::Lost | Report::Interrupted(false)));
        let status = harness.link.status();
        assert_eq!(status.state, DeviceState::Failed);
        assert_eq!(status.interruption, None);
    }

    #[test]
    fn a_device_handed_over_during_a_break_is_not_interrupted() {
        use std::sync::atomic::{AtomicBool, Ordering};
        for update in [false, true] {
            let (_, fake) = osrp::fake::FakeDevice::new();
            let reachable = Arc::new(AtomicBool::new(true));
            let opener =
                broken_osrp_opener(fake.clone(), reachable.clone(), Duration::from_secs(60));
            let harness = Harness::with(opener, mpsc::channel().1);
            harness
                .link
                .want(due(), wanted(&osrp_track("/dev/ttyACM1")));
            harness.wait_for(Link::connected);
            // Handed over with nothing amiss: no break is told of.
            let hand_over = || match update {
                true => harness.link.suspend_for_update(),
                false => harness.link.suspend(true),
            };
            hand_over();
            assert_eq!(harness.link.status().interruption, None);
            thread::sleep(SHOW_BREAK_AFTER + Duration::from_millis(200));
            assert_eq!(harness.link.status().interruption, None);
            while let Ok(report) = harness.reports.try_recv() {
                assert!(!matches!(report, Report::Interrupted(_)), "{report:?}");
            }
            // And one shown is gone with it.
            harness.link.suspend(false);
            harness.wait_for(Link::connected);
            reachable.store(false, Ordering::Relaxed);
            fake.lock().unwrap().cut();
            harness.wait_for(|link| link.status().interruption.is_some());
            hand_over();
            assert_eq!(harness.link.status().interruption, None);
        }
    }

    #[test]
    fn an_osrp_device_no_longer_wanted_is_let_go() {
        let (opener, devices) = fake_osrp_opener();
        let harness = Harness::with(opener, mpsc::channel().1);
        let fake = osrp_connected(&harness, &devices);
        harness.link.want(
            crate::devices::stand_in(),
            Wanted::Simulator(SimOptions::default()),
        );
        harness.wait_for(|link| link.simulated() && link.connected());
        assert!(harness.link.osrp().is_none());
        session_ended(&fake);
        // Its configuration ended, its outputs off.
        assert_eq!(fake.lock().unwrap().cfg, None);
    }

    #[test]
    fn an_osrp_device_is_let_go_while_a_connector_test_runs() {
        let (opener, devices) = fake_osrp_opener();
        let harness = Harness::with(opener, mpsc::channel().1);
        let fake = osrp_connected(&harness, &devices);
        harness.link.suspend(true);
        assert!(harness.link.osrp().is_none());
        session_ended(&fake);
    }

    /// Opens one fake OSRP device, the same each time, over a connection of
    /// its own beside any still open, as TCP and Bluetooth LE do.
    fn same_osrp_device_opener(fake: Arc<Mutex<osrp::fake::FakeState>>) -> Opener {
        Box::new(move |_device, config| {
            let stream =
                osrp::fake::FakeDevice::connect(&fake).map_err(osrp::OpenError::Connect)?;
            let again = fake.clone();
            let reopen: osrp::Reopen<osrp::fake::FakeDevice> = Box::new(move |_| {
                osrp::fake::FakeDevice::connect(&again).map_err(osrp::OpenError::Connect)
            });
            let options = osrp::Options::new(quick_osrp()).reopening(reopen);
            osrp::start(stream, config, options)
                .map(Opened::from)
                .map_err(Failure::from)
        })
    }

    fn osrp_track(port: &str) -> TrackProfile {
        let mut track = cockpitxp_due_track("");
        track.main_device_mut().connection = ControllerChoice::OsrpSerial { port: port.into() };
        track
    }

    #[test]
    fn after_a_restart_the_service_takes_the_device_back_without_configuring_it_again() {
        let (_, fake) = osrp::fake::FakeDevice::new();
        // The service had the device configured and stopped without BYE
        // (a crash).
        {
            let stream = osrp::fake::FakeDevice::connect(&fake).unwrap();
            let Wanted::Hardware { config, .. } = wanted(&osrp_track("/dev/ttyACM1")) else {
                panic!("an OSRP track");
            };
            let device = osrp::start(stream, *config, osrp::Options::new(quick_osrp())).unwrap();
            fake.lock().unwrap().cut();
            drop(device);
        }
        let harness = Harness::with(same_osrp_device_opener(fake.clone()), mpsc::channel().1);
        harness.until(|report| matches!(report, Report::Changed));
        harness
            .link
            .want(due(), wanted(&osrp_track("/dev/ttyACM1")));
        harness.wait_for(Link::connected);
        // Its configuration is still in force: not sent again, and no
        // warning of a configuration found.
        assert_eq!(fake.lock().unwrap().received_starting("CFG END").len(), 1);
        assert_eq!(harness.link.status().found_config, None);
    }

    #[test]
    fn a_configuration_found_on_the_device_is_replaced_and_reported() {
        for (cfg, found) in [
            ("club2", crate::protocol::FoundConfig::Foreign),
            (
                "sp-0123456789abcdef",
                crate::protocol::FoundConfig::OtherWiring,
            ),
        ] {
            let (_, fake) = osrp::fake::FakeDevice::new();
            fake.lock().unwrap().cfg = Some(cfg.into());
            let harness = Harness::with(same_osrp_device_opener(fake.clone()), mpsc::channel().1);
            harness.until(|report| matches!(report, Report::Changed));
            harness
                .link
                .want(due(), wanted(&osrp_track("/dev/ttyACM1")));
            harness.wait_for(Link::connected);
            assert_eq!(harness.link.status().found_config, Some(found), "{cfg}");
            let now = fake.lock().unwrap().cfg.clone().unwrap();
            assert!(now.starts_with("sp-") && now != cfg, "{now}");
        }
    }

    #[test]
    fn a_device_with_an_older_firmware_is_never_configured_and_tried_again() {
        let (_, fake) = osrp::fake::FakeDevice::new();
        fake.lock().unwrap().old_firmware = true;
        let harness = Harness::with(same_osrp_device_opener(fake.clone()), mpsc::channel().1);
        harness.until(|report| matches!(report, Report::Changed));
        harness
            .link
            .want(due(), wanted(&osrp_track("/dev/ttyACM1")));
        harness.wait_for(Link::old_firmware);
        assert_eq!(
            harness.link.status().error,
            Some(ControllerError::OldFirmware)
        );
        assert!(fake.lock().unwrap().received_starting("CFG").is_empty());
        // Updated over USB: the next try connects.
        fake.lock().unwrap().old_firmware = false;
        harness.wait_for(Link::connected);
    }

    #[test]
    fn a_changed_track_profile_configures_its_device_anew_while_the_race_keeps_the_old_one() {
        let (_, fake) = osrp::fake::FakeDevice::new();
        let harness = Harness::with(same_osrp_device_opener(fake.clone()), mpsc::channel().1);
        harness.until(|report| matches!(report, Report::Changed));
        let mut track = osrp_track("/dev/ttyACM1");
        harness.link.want(track.main_device().id, wanted(&track));
        harness.until(|report| matches!(report, Report::Attached));
        harness.wait_for(Link::connected);
        // The wiring is edited, while the race still holds the old
        // controller.
        track.lanes[0].sensor.as_mut().unwrap().input = 7;
        harness.link.want(track.main_device().id, wanted(&track));
        // Connected again in time with the new wiring.
        harness.wait_for(Link::connected);
        let until = Instant::now() + WAIT;
        while fake.lock().unwrap().received_starting("CFG END").len() < 2 {
            assert!(Instant::now() < until, "not configured again");
            thread::sleep(Duration::from_millis(5));
        }
        assert!(harness.link.osrp().is_some());
        assert_eq!(
            fake.lock().unwrap().received_starting("BYE").len(),
            1,
            "the old configuration ended"
        );
    }
}
