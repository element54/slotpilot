//! Which controller a device is and how the service reaches it, with the
//! inputs and outputs each kind may have.

use super::{is_false, present};
use serde::{Deserialize, Serialize};
use slotpilot_core::LightType;
use slotpilot_core::device_id::normalize_uid;

/// What `normalize_uid` takes, as a track profile's error says it.
const UID_RULE: &str = "a uid is 2 to 16 hex digits, an even number of them";

/// Most lanes a track run by the simulator can have: as many as the
/// simulator offers, `slotpilot_cc_sim::SIMULATOR_LANES`, which this crate
/// cannot depend on (the server tests that they agree).
pub const SIMULATOR_LANES: usize = 8;

/// The highest input number a track profile may name; whether the
/// controller has it is checked when connecting. The highest pin OSRP
/// allows, `slotpilot_cc_osrp::message::MAX_PIN`, which this crate cannot
/// depend on (the server tests that they agree); the track schema is tested
/// against this one and `MAX_OUTPUT`.
pub const MAX_INPUT: u8 = 128;
/// The highest output number a track profile may name; whether the
/// controller has it is checked when connecting. The same as `MAX_INPUT`.
pub const MAX_OUTPUT: u8 = 128;
/// The Cockpit-XP Arduino Due has no input above 64.
const COCKPITXP_DUE_MAX_INPUT: u8 = 64;
/// The Cockpit-XP controllers have no output above 16.
const COCKPITXP_DUE_MAX_OUTPUT: u8 = 16;
/// No USB box has more than 16 inputs or 16 outputs; which of them a box
/// has is checked when connecting.
const COCKPITXP_USB_BOX_MAX_PINS: u8 = 16;
/// The pins of a Raspberry Pi's header a track profile may name, by GPIO
/// (BCM) number. The same as `slotpilot_cc_rpigpio::PINS`, which this crate
/// cannot depend on (the server tests that they agree).
pub const RPI_GPIO_PINS: std::ops::RangeInclusive<u8> = 2..=27;

/// How many lanes a Carrera Digital Control Unit reports: its cars 1 to 6
/// (7 is the ghost car, 8 the pace car). The same as
/// `slotpilot_cc_carrera_cu::LANES`, which this crate cannot depend on
/// (the server tests that they agree).
pub const CARRERA_CU_LANES: usize = 6;

/// How many timing points a lane on a Carrera Digital Control Unit may
/// have: the check lanes it reports as sensor groups 2 and 3, which end
/// sectors 1 and 2.
pub const CARRERA_CU_TIMING_POINTS: usize = 2;

/// The highest input and the highest output of a Bepfe-Impulselektronik.
/// The same as `slotpilot_cc_bepfe::MAX_PINS`, which this crate cannot
/// depend on (the server tests that they agree).
pub const BEPFE_MAX_PINS: u8 = 8;

/// The speeds an LED light's serial port may have, in baud, the first one
/// the usual.
pub const LED_BAUDS: [u32; 10] = [
    115_200, 230_400, 250_000, 460_800, 500_000, 576_000, 921_600, 1_000_000, 1_500_000, 2_000_000,
];

/// The speeds WLED can be switched to, as `slotpilot_cc_adalight::wled`
/// knows them, which this crate cannot depend on (the server tests that
/// they agree).
pub const WLED_BAUDS: [u32; 8] = [
    115_200, 230_400, 460_800, 500_000, 576_000, 921_600, 1_000_000, 1_500_000,
];

/// Which track controller the service connects to. It reads as a track
/// profile's `controller` (in the API, the connector test takes it so),
/// checked the same way.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "ControllerFile")]
pub enum ControllerChoice {
    /// No hardware: passes come from the keyboard; `options` say what kind
    /// of controller it plays.
    Simulator(SimulatorOptions),
    /// The Cockpit-XP controller (Arduino Due) on the serial port `port`, e.g.
    /// `/dev/ttyACM0` or `COM3`.
    CockpitXpDue { port: String },
    /// The Cockpit-XP USB box with box number `box_number`; without one, the only
    /// box plugged in.
    CockpitXpUsbBox { box_number: Option<u8> },
    /// A device that speaks OSRP on the serial port `port`.
    OsrpSerial { port: String },
    /// A device that speaks OSRP over TCP.
    OsrpTcp { target: OsrpTarget },
    /// A device that speaks OSRP over Bluetooth LE, found by its uid
    /// (upper-case hex) among the devices nearby. It must be paired with
    /// the computer in the operating system first.
    OsrpBle { uid: String },
    /// The GPIO pins of the Raspberry Pi the service runs on.
    RpiGpio,
    /// A start light of addressable LEDs on the serial port `port`, behind
    /// a controller that speaks the Adalight protocol. It has no inputs,
    /// no outputs and no clock.
    Adalight {
        port: String,
        /// One of [`LED_BAUDS`].
        baud: u32,
        /// It runs WLED and is switched to `baud` on connecting, which
        /// must then be one of [`WLED_BAUDS`].
        switch_wled: bool,
    },
    /// A Carrera Digital 124/132 Control Unit on its serial cable at the
    /// port `port`. Its lanes are its cars 1 to 6, without pins.
    CarreraCuSerial { port: String },
    /// A Carrera Digital 124/132 Control Unit over Bluetooth LE (Carrera
    /// AppConnect), at its Bluetooth `address` (or the system's id of it),
    /// else the first one found.
    CarreraCuBle { address: Option<String> },
    /// A Bepfe-Impulselektronik on the serial port `port`. Its inputs and
    /// outputs have no levels: they are read as `high`.
    Bepfe {
        port: String,
        relays: BepfeRelays,
        /// The start light plugged into it, if there is one.
        start_light: Option<BepfeLight>,
    },
}

/// The way a Bepfe-Impulselektronik switches its relays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BepfeRelays {
    #[default]
    Standard,
    /// The other way, for a box whose relays do not follow with the usual
    /// one.
    Classic,
}

impl BepfeRelays {
    fn is_standard(&self) -> bool {
        *self == BepfeRelays::Standard
    }
}

/// A start light plugged into a Bepfe-Impulselektronik. The service times
/// it like the start lights on a device's outputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BepfeLight {
    FiveReds,
    FourRedsGreen,
    RedGreen,
}

impl BepfeLight {
    /// Which start modes it shows.
    pub fn light_type(self) -> LightType {
        match self {
            BepfeLight::FiveReds | BepfeLight::FourRedsGreen => LightType::F1,
            BepfeLight::RedGreen => LightType::TrafficLight,
        }
    }

    /// How many red lights it has.
    pub fn reds(self) -> usize {
        match self {
            BepfeLight::FiveReds => 5,
            BepfeLight::FourRedsGreen => 4,
            BepfeLight::RedGreen => 1,
        }
    }

    pub fn has_green(self) -> bool {
        self != BepfeLight::FiveReds
    }
}

/// What kind of controller it is, named as a track profile's device names
/// it in its connection's `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ControllerKind {
    Simulator,
    /// The Cockpit-XP controller (Arduino Due) on a serial port.
    #[serde(rename = "cockpitxp_arduino_due")]
    CockpitXpDue,
    /// The Cockpit-XP USB box.
    #[serde(rename = "cockpitxp_usb_box")]
    CockpitXpUsbBox,
    /// A device that speaks OSRP on a serial port.
    OsrpSerial,
    /// A device that speaks OSRP over TCP.
    OsrpTcp,
    /// A device that speaks OSRP over Bluetooth LE.
    OsrpBle,
    /// The GPIO pins of the Raspberry Pi the service runs on.
    RpiGpio,
    /// An LED start light that speaks the Adalight protocol on a serial
    /// port.
    Adalight,
    /// A Carrera Digital Control Unit on its serial cable.
    CarreraCuSerial,
    /// A Carrera Digital Control Unit over Bluetooth LE.
    CarreraCuBle,
    /// A Bepfe-Impulselektronik on a serial port.
    Bepfe,
}

/// The port an OSRP device listens on unless configured otherwise
/// (section 3 of the OSRP specification). The only one in the service;
/// the track schema's `default` and the UI's `OSRP_TCP_PORT` are tested
/// against it.
pub const OSRP_TCP_PORT: u16 = 7350;

/// Where to reach an OSRP device on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OsrpTarget {
    /// At this host name or address and port.
    Address { host: String, port: u16 },
    /// The device with this uid (upper-case hex), found by mDNS wherever
    /// it is.
    Uid(String),
}

impl OsrpTarget {
    /// The target a track profile or a request names: a `host` (with
    /// `port`, by default [`OSRP_TCP_PORT`]) or a `uid`, not both.
    pub fn new(host: Option<&str>, port: Option<u16>, uid: Option<&str>) -> Result<Self, String> {
        match (host, uid) {
            (Some(host), None) => {
                let host = host.trim();
                if host.is_empty() || host.contains(char::is_whitespace) {
                    return Err("an OSRP device needs a host".into());
                }
                let port = port.unwrap_or(OSRP_TCP_PORT);
                if port == 0 {
                    return Err("the port must be 1 to 65535".into());
                }
                Ok(OsrpTarget::Address {
                    host: host.to_owned(),
                    port,
                })
            }
            (None, Some(uid)) => {
                if port.is_some() {
                    return Err("a device found by its uid needs no port".into());
                }
                normalize_uid(uid)
                    .map(OsrpTarget::Uid)
                    .ok_or_else(|| UID_RULE.into())
            }
            _ => Err("an OSRP device over TCP needs either a host or a uid".into()),
        }
    }

    /// The target `text` names, as [`Display`](std::fmt::Display) writes
    /// it: a uid, or `host:port` (an IPv6 address in brackets).
    pub fn parse(text: &str) -> Option<Self> {
        let Some((host, port)) = text.rsplit_once(':') else {
            return OsrpTarget::new(None, None, Some(text)).ok();
        };
        let port: u16 = port.parse().ok()?;
        let host = host
            .strip_prefix('[')
            .and_then(|host| host.strip_suffix(']'))
            .unwrap_or(host);
        if host.trim() != host {
            return None;
        }
        OsrpTarget::new(Some(host), Some(port), None).ok()
    }
}

impl std::fmt::Display for OsrpTarget {
    /// The uid, or `host:port` (an IPv6 address in brackets).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OsrpTarget::Uid(uid) => f.write_str(uid),
            OsrpTarget::Address { host, port } if host.contains(':') => {
                write!(f, "[{host}]:{port}")
            }
            OsrpTarget::Address { host, port } => write!(f, "{host}:{port}"),
        }
    }
}

impl Default for ControllerChoice {
    /// The simulator, as an analog track.
    fn default() -> Self {
        ControllerChoice::Simulator(SimulatorOptions::default())
    }
}

/// What kind of controller the simulator plays, to try without hardware
/// what a real one would do. `Default` is an analog track with a relay
/// per lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SimulatorOptions {
    /// It stops all cars at once, as a digital system does, instead of
    /// switching a relay per lane.
    pub halts: bool,
    /// It runs start lights of its own and reports them, as a digital
    /// system may, instead of the service timing them.
    pub own_start_lights: bool,
}

impl TryFrom<ControllerFile> for ControllerChoice {
    type Error = String;

    /// The controller a track profile's device names as its `connection`,
    /// checked as when the profile is read.
    fn try_from(file: ControllerFile) -> Result<Self, String> {
        Ok(match file {
            ControllerFile::Simulator {
                halts,
                own_start_lights,
            } => ControllerChoice::Simulator(SimulatorOptions {
                halts,
                own_start_lights,
            }),
            ControllerFile::CockpitXpDue { port } => {
                let port = port.trim();
                if port.is_empty() {
                    return Err("the Cockpit-XP Arduino Due needs a port".into());
                }
                ControllerChoice::CockpitXpDue {
                    port: port.to_owned(),
                }
            }
            ControllerFile::CockpitXpUsbBox { box_number } => {
                if box_number == Some(0) {
                    return Err("box numbers start at 1".into());
                }
                ControllerChoice::CockpitXpUsbBox { box_number }
            }
            ControllerFile::OsrpSerial { port } => {
                let port = port.trim();
                if port.is_empty() {
                    return Err("an OSRP device needs a port".into());
                }
                ControllerChoice::OsrpSerial {
                    port: port.to_owned(),
                }
            }
            ControllerFile::OsrpTcp { host, port, uid } => ControllerChoice::OsrpTcp {
                target: OsrpTarget::new(host.as_deref(), port, uid.as_deref())?,
            },
            ControllerFile::OsrpBle { uid } => ControllerChoice::OsrpBle {
                uid: normalize_uid(&uid).ok_or_else(|| UID_RULE.to_owned())?,
            },
            ControllerFile::RpiGpio {} => ControllerChoice::RpiGpio,
            ControllerFile::Adalight {
                port,
                baud,
                switch_wled,
            } => {
                let port = port.trim();
                if port.is_empty() {
                    return Err("an LED light needs a port".into());
                }
                let baud = baud.unwrap_or(LED_BAUDS[0]);
                if !LED_BAUDS.contains(&baud) {
                    return Err(format!("an LED light has no speed of {baud} baud"));
                }
                if switch_wled && !WLED_BAUDS.contains(&baud) {
                    return Err(format!("WLED cannot be switched to {baud} baud"));
                }
                ControllerChoice::Adalight {
                    port: port.to_owned(),
                    baud,
                    switch_wled,
                }
            }
            ControllerFile::CarreraCuSerial { port } => {
                let port = port.trim();
                if port.is_empty() {
                    return Err("a Control Unit on its cable needs a port".into());
                }
                ControllerChoice::CarreraCuSerial {
                    port: port.to_owned(),
                }
            }
            ControllerFile::CarreraCuBle { address } => {
                let address = address
                    .as_deref()
                    .map(str::trim)
                    .filter(|address| !address.is_empty());
                if address.is_some_and(|address| address.contains(char::is_whitespace)) {
                    return Err("a Bluetooth address has no spaces".into());
                }
                ControllerChoice::CarreraCuBle {
                    address: address.map(str::to_owned),
                }
            }
            ControllerFile::Bepfe {
                port,
                relays,
                start_light,
            } => {
                let port = port.trim();
                if port.is_empty() {
                    return Err("a Bepfe-Impulselektronik needs a port".into());
                }
                ControllerChoice::Bepfe {
                    port: port.to_owned(),
                    relays,
                    start_light,
                }
            }
        })
    }
}

impl ControllerChoice {
    /// What kind of controller it is.
    pub fn kind(&self) -> ControllerKind {
        match self {
            ControllerChoice::Simulator(_) => ControllerKind::Simulator,
            ControllerChoice::CockpitXpDue { .. } => ControllerKind::CockpitXpDue,
            ControllerChoice::CockpitXpUsbBox { .. } => ControllerKind::CockpitXpUsbBox,
            ControllerChoice::OsrpSerial { .. } => ControllerKind::OsrpSerial,
            ControllerChoice::OsrpTcp { .. } => ControllerKind::OsrpTcp,
            ControllerChoice::OsrpBle { .. } => ControllerKind::OsrpBle,
            ControllerChoice::RpiGpio => ControllerKind::RpiGpio,
            ControllerChoice::Adalight { .. } => ControllerKind::Adalight,
            ControllerChoice::CarreraCuSerial { .. } => ControllerKind::CarreraCuSerial,
            ControllerChoice::CarreraCuBle { .. } => ControllerKind::CarreraCuBle,
            ControllerChoice::Bepfe { .. } => ControllerKind::Bepfe,
        }
    }

    /// Whether it is a Carrera Digital Control Unit, whose lanes are its
    /// cars: they need no pins, and there are at most
    /// [`CARRERA_CU_LANES`]. It is always the main device.
    pub fn is_carrera_cu(&self) -> bool {
        matches!(
            self,
            ControllerChoice::CarreraCuSerial { .. } | ControllerChoice::CarreraCuBle { .. }
        )
    }

    /// Whether, as the main device, it needs every lane's timing inputs
    /// wired: real hardware other than a Control Unit.
    pub fn wires_lanes(&self) -> bool {
        self.is_hardware() && !self.is_carrera_cu()
    }

    /// Whether it is real hardware, which needs every lane wired.
    pub fn is_hardware(&self) -> bool {
        !matches!(self, ControllerChoice::Simulator(_))
    }

    /// Whether it has a clock of its own, which the main device of a track
    /// needs to time the race. Every kind but an LED light has one.
    pub fn has_clock(&self) -> bool {
        matches!(
            self,
            ControllerChoice::Simulator(_)
                | ControllerChoice::CockpitXpDue { .. }
                | ControllerChoice::CockpitXpUsbBox { .. }
                | ControllerChoice::OsrpSerial { .. }
                | ControllerChoice::OsrpTcp { .. }
                | ControllerChoice::OsrpBle { .. }
                | ControllerChoice::RpiGpio
                | ControllerChoice::CarreraCuSerial { .. }
                | ControllerChoice::CarreraCuBle { .. }
                | ControllerChoice::Bepfe { .. }
        )
    }

    /// Whether it is a Bepfe-Impulselektronik, which only reports that a
    /// car passes an input: none can be a refuel sensor or a button.
    pub fn is_bepfe(&self) -> bool {
        matches!(self, ControllerChoice::Bepfe { .. })
    }

    /// The start light its connection names, apart from the start lights
    /// listed for the device.
    pub fn own_start_light(&self) -> Option<BepfeLight> {
        match self {
            ControllerChoice::Bepfe { start_light, .. } => *start_light,
            _ => None,
        }
    }

    /// Whether it is an LED start light, which has one start light of LEDs
    /// and no pins.
    pub fn is_led_light(&self) -> bool {
        matches!(self, ControllerChoice::Adalight { .. })
    }

    /// The input numbers the controller may have; none for an LED light
    /// and a Control Unit.
    pub(super) fn inputs(&self) -> std::ops::RangeInclusive<u8> {
        match self {
            ControllerChoice::Adalight { .. }
            | ControllerChoice::CarreraCuSerial { .. }
            | ControllerChoice::CarreraCuBle { .. } => std::ops::RangeInclusive::new(1, 0),
            ControllerChoice::CockpitXpUsbBox { .. } => 1..=COCKPITXP_USB_BOX_MAX_PINS,
            ControllerChoice::CockpitXpDue { .. } => 1..=COCKPITXP_DUE_MAX_INPUT,
            ControllerChoice::RpiGpio => RPI_GPIO_PINS,
            ControllerChoice::Bepfe { .. } => 1..=BEPFE_MAX_PINS,
            _ => 1..=MAX_INPUT,
        }
    }

    /// The output numbers the controller may have; none for an LED light
    /// and a Control Unit.
    pub(super) fn outputs(&self) -> std::ops::RangeInclusive<u8> {
        match self {
            ControllerChoice::Adalight { .. }
            | ControllerChoice::CarreraCuSerial { .. }
            | ControllerChoice::CarreraCuBle { .. } => std::ops::RangeInclusive::new(1, 0),
            ControllerChoice::CockpitXpUsbBox { .. } => 1..=COCKPITXP_USB_BOX_MAX_PINS,
            ControllerChoice::CockpitXpDue { .. } => 1..=COCKPITXP_DUE_MAX_OUTPUT,
            ControllerChoice::RpiGpio => RPI_GPIO_PINS,
            ControllerChoice::Bepfe { .. } => 1..=BEPFE_MAX_PINS,
            _ => 1..=MAX_OUTPUT,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum ControllerFile {
    Simulator {
        /// Missing: it switches a relay per lane.
        #[serde(default, skip_serializing_if = "is_false")]
        halts: bool,
        /// Missing: the service times the start lights.
        #[serde(default, skip_serializing_if = "is_false")]
        own_start_lights: bool,
    },
    /// Called `legacy_arduino_due` up to 0.2.0; still read, never written.
    #[serde(rename = "cockpitxp_arduino_due", alias = "legacy_arduino_due")]
    CockpitXpDue {
        port: String,
    },
    /// Called `legacy_usb_box` up to 0.2.0; still read, never written.
    #[serde(rename = "cockpitxp_usb_box", alias = "legacy_usb_box")]
    CockpitXpUsbBox {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        box_number: Option<u8>,
    },
    OsrpSerial {
        port: String,
    },
    OsrpTcp {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        uid: Option<String>,
    },
    OsrpBle {
        uid: String,
    },
    RpiGpio {},
    Adalight {
        port: String,
        /// Missing: the first of [`LED_BAUDS`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        baud: Option<u32>,
        /// Missing: it stays at the speed it has.
        #[serde(default, skip_serializing_if = "is_false")]
        switch_wled: bool,
    },
    CarreraCuSerial {
        port: String,
    },
    CarreraCuBle {
        /// Missing: the first Control Unit found.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        address: Option<String>,
    },
    Bepfe {
        port: String,
        /// Missing: standard.
        #[serde(default, skip_serializing_if = "BepfeRelays::is_standard")]
        relays: BepfeRelays,
        /// Missing: it has none; never `null`.
        #[serde(
            default,
            deserialize_with = "present",
            skip_serializing_if = "Option::is_none"
        )]
        start_light: Option<BepfeLight>,
    },
}

impl Serialize for ControllerChoice {
    /// As a track profile's device names it in its `connection`, leaving
    /// out what is the default.
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ControllerFile::of(self).serialize(serializer)
    }
}

impl ControllerFile {
    /// The section to write for `choice`, leaving out what is the default.
    pub(super) fn of(choice: &ControllerChoice) -> ControllerFile {
        match choice {
            ControllerChoice::Simulator(options) => ControllerFile::Simulator {
                halts: options.halts,
                own_start_lights: options.own_start_lights,
            },
            ControllerChoice::CockpitXpDue { port } => {
                ControllerFile::CockpitXpDue { port: port.clone() }
            }
            ControllerChoice::CockpitXpUsbBox { box_number } => ControllerFile::CockpitXpUsbBox {
                box_number: *box_number,
            },
            ControllerChoice::OsrpSerial { port } => {
                ControllerFile::OsrpSerial { port: port.clone() }
            }
            ControllerChoice::OsrpTcp {
                target: OsrpTarget::Address { host, port },
            } => ControllerFile::OsrpTcp {
                host: Some(host.clone()),
                port: (*port != OSRP_TCP_PORT).then_some(*port),
                uid: None,
            },
            ControllerChoice::OsrpTcp {
                target: OsrpTarget::Uid(uid),
            } => ControllerFile::OsrpTcp {
                host: None,
                port: None,
                uid: Some(uid.clone()),
            },
            ControllerChoice::OsrpBle { uid } => ControllerFile::OsrpBle { uid: uid.clone() },
            ControllerChoice::RpiGpio => ControllerFile::RpiGpio {},
            ControllerChoice::Adalight {
                port,
                baud,
                switch_wled,
            } => ControllerFile::Adalight {
                port: port.clone(),
                baud: (*baud != LED_BAUDS[0]).then_some(*baud),
                switch_wled: *switch_wled,
            },
            ControllerChoice::CarreraCuSerial { port } => {
                ControllerFile::CarreraCuSerial { port: port.clone() }
            }
            ControllerChoice::CarreraCuBle { address } => ControllerFile::CarreraCuBle {
                address: address.clone(),
            },
            ControllerChoice::Bepfe {
                port,
                relays,
                start_light,
            } => ControllerFile::Bepfe {
                port: port.clone(),
                relays: *relays,
                start_light: *start_light,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::profile::TrackProfile;
    use crate::profile::test_support::{
        invalid, no_sensor_json, track, track_json, wired_track_json,
    };

    #[test]
    fn the_simulator_may_play_a_controller_that_halts_every_car() {
        let mut value = track_json();
        value["devices"][0]["connection"] =
            json!({"kind": "simulator", "halts": true, "own_start_lights": true});
        let profile = track(value).unwrap();
        assert_eq!(
            profile.main_device().connection,
            ControllerChoice::Simulator(SimulatorOptions {
                halts: true,
                own_start_lights: true
            })
        );
        let written = profile.to_json();
        assert!(written.contains("\"halts\": true"), "{written}");
        assert!(written.contains("\"own_start_lights\": true"), "{written}");
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
        // The default simulator is written without options.
        let plain = track(track_json()).unwrap();
        let written: Value = serde_json::from_str(&plain.to_json()).unwrap();
        assert_eq!(
            written["devices"][0]["connection"],
            json!({"kind": "simulator"})
        );
    }

    #[test]
    fn the_kind_of_a_controller_is_named_as_in_the_track_profile() {
        for controller in [
            json!({"kind": "simulator", "halts": true}),
            json!({"kind": "cockpitxp_arduino_due", "port": "COM3"}),
            json!({"kind": "cockpitxp_usb_box"}),
            json!({"kind": "osrp_serial", "port": "COM3"}),
            json!({"kind": "osrp_tcp", "uid": "AB"}),
            json!({"kind": "osrp_ble", "uid": "AB"}),
        ] {
            let mut file = wired_track_json();
            file["devices"][0]["connection"] = controller.clone();
            let kind = track(file).unwrap().main_device().connection.kind();
            assert_eq!(serde_json::to_value(kind).unwrap(), controller["kind"]);
        }
    }

    /// `track_json` on a Control Unit connected as `connection`: lanes
    /// without pins.
    fn control_unit_json(connection: Value) -> Value {
        let mut value = track_json();
        value["devices"][0]["connection"] = connection;
        value
    }

    #[test]
    fn a_control_unit_is_reached_on_its_cable_or_over_bluetooth() {
        let serial = track(control_unit_json(
            json!({"kind": "carrera_cu_serial", "port": " /dev/ttyUSB0 "}),
        ))
        .unwrap();
        assert_eq!(
            serial.main_device().connection,
            ControllerChoice::CarreraCuSerial {
                port: "/dev/ttyUSB0".into()
            }
        );
        let ble = track(control_unit_json(json!({"kind": "carrera_cu_ble"}))).unwrap();
        assert_eq!(
            ble.main_device().connection,
            ControllerChoice::CarreraCuBle { address: None }
        );
        let at = track(control_unit_json(
            json!({"kind": "carrera_cu_ble", "address": "C0:FF:EE:00:00:01"}),
        ))
        .unwrap();
        for profile in [serial, ble, at] {
            let connection = &profile.main_device().connection;
            assert!(connection.is_hardware() && connection.has_clock());
            assert!(connection.is_carrera_cu() && !connection.wires_lanes());
            let written = profile.to_json();
            assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
        }
        for kind in ["carrera_cu_serial", "carrera_cu_ble"] {
            let mut connection = json!({"kind": kind});
            if kind == "carrera_cu_serial" {
                connection["port"] = json!("COM3");
            }
            let profile = track(control_unit_json(connection)).unwrap();
            let kind_written = serde_json::to_value(profile.main_device().connection.kind());
            assert_eq!(kind_written.unwrap(), json!(kind));
        }
        assert!(invalid(track(control_unit_json(
            json!({"kind": "carrera_cu_serial", "port": " "})
        ))));
        assert!(invalid(track(control_unit_json(
            json!({"kind": "carrera_cu_ble", "address": "C0 FF"})
        ))));
    }

    #[test]
    fn a_control_unit_has_six_lanes_without_pins_and_is_the_main_device() {
        let connection = json!({"kind": "carrera_cu_serial", "port": "COM3"});
        let mut six = control_unit_json(connection.clone());
        six["lanes"] = (0..6)
            .map(|_| json!({"color": "#3b82f6", "min_lap_s": 1}))
            .collect();
        assert!(track(six.clone()).is_ok());
        let mut seven = six.clone();
        seven["lanes"]
            .as_array_mut()
            .unwrap()
            .push(json!({"color": "#3b82f6", "min_lap_s": 1}));
        assert!(invalid(track(seven)));
        // No pins on it.
        let mut wired = six.clone();
        wired["lanes"][0]["sensor"] = json!({"device": "main", "input": 1, "active": "low"});
        assert!(invalid(track(wired)));
        // Never beside another main device.
        let mut beside = wired_track_json();
        beside["devices"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "cu", "name": "CU", "connection": connection}));
        assert!(invalid(track(beside)));
    }

    #[test]
    fn a_controller_reads_on_its_own_as_in_a_track_profile() {
        let read = |value: Value| serde_json::from_value::<ControllerChoice>(value);
        assert_eq!(
            read(json!({"kind": "osrp_serial", "port": " COM3 "})).unwrap(),
            ControllerChoice::OsrpSerial {
                port: "COM3".into(),
            }
        );
        assert_eq!(
            read(json!({"kind": "simulator", "halts": true})).unwrap(),
            ControllerChoice::Simulator(SimulatorOptions {
                halts: true,
                own_start_lights: false
            })
        );
        for wrong in [
            json!({"kind": "cockpitxp_arduino_due", "port": " "}),
            json!({"kind": "cockpitxp_usb_box", "box_number": 0}),
            json!({"kind": "osrp_tcp", "host": "a", "uid": "AB"}),
            // A watchdog time of the OSRP before 0.1.0.
            json!({"kind": "osrp_ble", "uid": "AB", "watchdog_s": 1}),
            json!({"kind": "osrp_ble", "uid": "AB", "lanes": 2}),
            json!({"kind": "sim"}),
        ] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn finds_an_osrp_device_over_bluetooth_by_its_uid() {
        let with = |controller: Value| {
            let mut file = wired_track_json();
            file["devices"][0]["connection"] = controller;
            track(file)
        };
        let found = with(json!({"kind": "osrp_ble", "uid": " 7c1f0a93d2e4 "}));
        let found = found.unwrap();
        assert_eq!(
            found.main_device().connection,
            ControllerChoice::OsrpBle {
                uid: "7C1F0A93D2E4".into(),
            }
        );
        assert!(found.main_device().connection.is_hardware());
        assert_eq!(
            serde_json::from_str::<Value>(&found.to_json()).unwrap()["devices"][0]["connection"],
            json!({"kind": "osrp_ble", "uid": "7C1F0A93D2E4"})
        );
        for wrong in [
            json!({"kind": "osrp_ble"}),
            json!({"kind": "osrp_ble", "uid": ""}),
            json!({"kind": "osrp_ble", "uid": "not hex"}),
            json!({"kind": "osrp_ble", "uid": "AB", "host": "a"}),
        ] {
            assert!(with(wrong.clone()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn finds_an_osrp_device_on_the_network_by_address_or_uid() {
        let with = |controller: Value| {
            let mut file = wired_track_json();
            file["devices"][0]["connection"] = controller;
            track(file)
        };
        let osrp = |target| ControllerChoice::OsrpTcp { target };
        let written = |profile: &TrackProfile| {
            serde_json::from_str::<Value>(&profile.to_json()).unwrap()["devices"][0]["connection"]
                .clone()
        };

        // An address, on the usual port unless another is given.
        let at = with(json!({"kind": "osrp_tcp", "host": " 192.168.1.20 "})).unwrap();
        assert_eq!(
            at.main_device().connection,
            osrp(OsrpTarget::Address {
                host: "192.168.1.20".into(),
                port: OSRP_TCP_PORT
            })
        );
        assert_eq!(
            written(&at),
            json!({"kind": "osrp_tcp", "host": "192.168.1.20"})
        );
        let other = with(json!({"kind": "osrp_tcp", "host": "osc.local", "port": 9000})).unwrap();
        assert_eq!(
            written(&other),
            json!({"kind": "osrp_tcp", "host": "osc.local", "port": 9000})
        );

        // A uid, kept in upper case.
        let found = with(json!({"kind": "osrp_tcp", "uid": "7c1f0a93d2e4"})).unwrap();
        assert_eq!(
            found.main_device().connection,
            osrp(OsrpTarget::Uid("7C1F0A93D2E4".into()))
        );
        assert_eq!(
            written(&found),
            json!({"kind": "osrp_tcp", "uid": "7C1F0A93D2E4"})
        );

        for wrong in [
            json!({"kind": "osrp_tcp"}),
            json!({"kind": "osrp_tcp", "host": " "}),
            json!({"kind": "osrp_tcp", "host": "a b"}),
            json!({"kind": "osrp_tcp", "host": "a", "port": 0}),
            json!({"kind": "osrp_tcp", "host": "a", "uid": "AB"}),
            json!({"kind": "osrp_tcp", "uid": "AB", "port": 7350}),
            json!({"kind": "osrp_tcp", "uid": "not hex"}),
            json!({"kind": "osrp_tcp", "uid": ""}),
        ] {
            assert!(invalid(with(wrong.clone())), "{wrong}");
        }
    }

    #[test]
    fn a_network_target_is_written_and_read_as_text() {
        let address = |host: &str, port| OsrpTarget::Address {
            host: host.into(),
            port,
        };
        for (text, target) in [
            ("7C1F0A93D2E4", OsrpTarget::Uid("7C1F0A93D2E4".into())),
            ("osc.local:7350", address("osc.local", 7350)),
            ("[fe80::1]:9000", address("fe80::1", 9000)),
        ] {
            assert_eq!(target.to_string(), text);
            assert_eq!(OsrpTarget::parse(text), Some(target));
        }
        assert_eq!(
            OsrpTarget::parse("7c1f"),
            Some(OsrpTarget::Uid("7C1F".into()))
        );
        for wrong in [
            "",
            "not hex",
            "osc.local:0",
            "osc.local:x",
            ":7350",
            "a b:7350",
        ] {
            assert_eq!(OsrpTarget::parse(wrong), None, "{wrong}");
        }
    }

    /// A track on the Raspberry Pi's own pins.
    fn gpio_track_json() -> Value {
        let mut value = wired_track_json();
        value["devices"][0]["connection"] = json!({"kind": "rpi_gpio"});
        let mut pin = 4;
        let mut next = || {
            pin += 1;
            json!(pin)
        };
        for lane in 0..2 {
            value["lanes"][lane]["sensor"]["input"] = next();
            value["lanes"][lane]["power"]["output"] = next();
            value["buttons"][lane]["input"] = next();
        }
        value
    }

    #[test]
    fn reads_a_track_on_the_raspberry_pis_pins() {
        let value = gpio_track_json();
        let profile = track(value.clone()).unwrap();
        let connection = &profile.main_device().connection;
        assert_eq!(*connection, ControllerChoice::RpiGpio);
        assert_eq!(connection.kind(), ControllerKind::RpiGpio);
        assert!(connection.is_hardware() && connection.has_clock());
        let written: Value = serde_json::from_str(&profile.to_json()).unwrap();
        assert_eq!(
            written["devices"][0]["connection"],
            json!({"kind": "rpi_gpio"})
        );
        assert_eq!(
            TrackProfile::from_json("home", &profile.to_json()),
            Ok(profile)
        );

        // GPIO 2 to 27, each for one thing.
        for (pin, fits) in [(1, false), (2, true), (27, true), (28, false)] {
            let mut value = value.clone();
            value["lanes"][0]["sensor"]["input"] = json!(pin);
            assert_eq!(track(value).is_ok(), fits, "input {pin}");
            let mut value = gpio_track_json();
            value["lanes"][0]["power"]["output"] = json!(pin);
            assert_eq!(track(value).is_ok(), fits, "output {pin}");
        }
        let mut both = value.clone();
        both["lanes"][1]["power"]["output"] = both["lanes"][0]["sensor"]["input"].clone();
        assert!(track(both).is_err());

        // A Raspberry Pi has one header.
        let mut two = value.clone();
        let second = json!({"id": "more", "name": "More", "connection": {"kind": "rpi_gpio"}});
        two["devices"].as_array_mut().unwrap().push(second);
        assert!(track(two).is_err());

        let mut value = value;
        value["devices"][0]["connection"] = json!({"kind": "rpi_gpio", "port": "x"});
        assert!(track(value).is_err());
    }

    #[test]
    fn the_kinds_of_before_cockpit_xp_are_read_and_written_as_the_new_ones() {
        for (old, new) in [
            (
                json!({"kind": "legacy_arduino_due", "port": "COM3"}),
                json!({"kind": "cockpitxp_arduino_due", "port": "COM3"}),
            ),
            (
                json!({"kind": "legacy_usb_box"}),
                json!({"kind": "cockpitxp_usb_box"}),
            ),
            (
                json!({"kind": "legacy_usb_box", "box_number": 2}),
                json!({"kind": "cockpitxp_usb_box", "box_number": 2}),
            ),
        ] {
            let read = |connection: &Value| {
                let mut value = wired_track_json();
                value["devices"][0]["connection"] = connection.clone();
                track(value).unwrap()
            };
            assert_eq!(read(&old), read(&new));
            let written: Value = serde_json::from_str(&read(&old).to_json()).unwrap();
            assert_eq!(written["devices"][0]["connection"], new);
            // As the connector test takes it.
            assert_eq!(
                serde_json::from_value::<ControllerChoice>(old).unwrap(),
                serde_json::from_value::<ControllerChoice>(new.clone()).unwrap()
            );
            let kind = read(&new).main_device().connection.kind();
            assert_eq!(serde_json::to_value(kind).unwrap(), new["kind"]);
        }
    }

    #[test]
    fn reads_a_track_on_the_cockpitxp_usb_box() {
        let mut value = wired_track_json();
        value["devices"][0]["connection"] = json!({"kind": "cockpitxp_usb_box", "box_number": 2});
        let profile = track(value.clone()).unwrap();
        assert_eq!(
            profile.main_device().connection,
            ControllerChoice::CockpitXpUsbBox {
                box_number: Some(2)
            }
        );
        assert!(profile.main_device().connection.is_hardware());
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));

        // Without a number: the only box plugged in, written as it was.
        value["devices"][0]["connection"] = json!({"kind": "cockpitxp_usb_box"});
        let profile = track(value.clone()).unwrap();
        assert_eq!(
            profile.main_device().connection,
            ControllerChoice::CockpitXpUsbBox { box_number: None }
        );
        let written: Value = serde_json::from_str(&profile.to_json()).unwrap();
        assert_eq!(
            written["devices"][0]["connection"],
            json!({"kind": "cockpitxp_usb_box"})
        );
        for number in [json!(0), json!(256), json!(1.5)] {
            value["devices"][0]["connection"] =
                json!({"kind": "cockpitxp_usb_box", "box_number": number});
            assert!(track(value.clone()).is_err(), "box {number}");
        }

        // It needs a sensor on every lane, as the Arduino Due does.
        let mut no_sensor = no_sensor_json();
        no_sensor["devices"][0]["connection"] = json!({"kind": "cockpitxp_usb_box"});
        assert!(invalid(track(no_sensor)));

        // No box has more than 16 inputs or outputs.
        let mut wide = wired_track_json();
        wide["devices"][0]["connection"] = json!({"kind": "cockpitxp_usb_box"});
        wide["lanes"][0]["sensor"]["input"] = json!(16);
        wide["lanes"][0]["power"]["output"] = json!(16);
        assert!(track(wide.clone()).is_ok());
        let mut input_17 = wide.clone();
        input_17["lanes"][0]["sensor"]["input"] = json!(17);
        assert!(invalid(track(input_17.clone())));
        // The Arduino Due has more, up to 64.
        input_17["devices"][0]["connection"] =
            json!({"kind": "cockpitxp_arduino_due", "port": "COM3"});
        assert!(track(input_17.clone()).is_ok());
        // But no output above 16; an OSRP device may have up to 128.
        let mut output_17 = input_17;
        output_17["lanes"][0]["power"]["output"] = json!(17);
        assert!(invalid(track(output_17.clone())));
        output_17["devices"][0]["connection"] = json!({"kind": "osrp_serial", "port": " COM3 "});
        let osrp = track(output_17.clone()).unwrap();
        assert_eq!(
            osrp.main_device().connection,
            ControllerChoice::OsrpSerial {
                port: "COM3".into(),
            }
        );
        let written: Value = serde_json::from_str(&osrp.to_json()).unwrap();
        assert_eq!(
            written["devices"][0]["connection"],
            json!({"kind": "osrp_serial", "port": "COM3"})
        );
        output_17["lanes"][0]["power"]["output"] = json!(129);
        assert!(invalid(track(output_17.clone())));
        output_17["lanes"][0]["power"]["output"] = json!(128);
        output_17["lanes"][0]["sensor"]["input"] = json!(128);
        output_17["devices"][0]["connection"] =
            json!({"kind": "osrp_tcp", "host": "osrp-a1.local"});
        assert!(track(output_17.clone()).is_ok());
        output_17["lanes"][0]["sensor"]["input"] = json!(129);
        assert!(invalid(track(output_17.clone())));
        output_17["lanes"][0]["sensor"]["input"] = json!(17);
        output_17["lanes"][0]["power"]["output"] = json!(129);
        assert!(invalid(track(output_17)));
        let mut chaos_17 = wide;
        chaos_17["buttons"][0]["input"] = json!(17);
        assert!(invalid(track(chaos_17)));
    }

    /// `wired_track_json` with its sensors and relays on a
    /// Bepfe-Impulselektronik connected as `connection`.
    fn bepfe_json(connection: Value) -> Value {
        let mut value = wired_track_json();
        value["devices"][0]["connection"] = connection;
        value.as_object_mut().unwrap().remove("buttons");
        value
    }

    #[test]
    fn a_bepfe_box_has_a_port_its_relays_and_perhaps_a_start_light() {
        let plain = json!({"kind": "bepfe", "port": "/dev/ttyUSB0"});
        let mut spaced = plain.clone();
        spaced["port"] = json!(" /dev/ttyUSB0 ");
        spaced["relays"] = json!("standard");
        let profile = track(bepfe_json(spaced)).unwrap();
        let connection = &profile.main_device().connection;
        assert_eq!(
            *connection,
            ControllerChoice::Bepfe {
                port: "/dev/ttyUSB0".into(),
                relays: BepfeRelays::Standard,
                start_light: None,
            }
        );
        assert!(connection.is_hardware() && connection.has_clock() && connection.wires_lanes());
        assert_eq!(connection.own_start_light(), None);
        // What is the default is not written.
        let written: Value = serde_json::from_str(&profile.to_json()).unwrap();
        assert_eq!(written["devices"][0]["connection"], plain);

        for (name, light) in [
            ("five_reds", BepfeLight::FiveReds),
            ("four_reds_green", BepfeLight::FourRedsGreen),
            ("red_green", BepfeLight::RedGreen),
        ] {
            let full =
                json!({"kind": "bepfe", "port": "COM3", "relays": "classic", "start_light": name});
            let profile = track(bepfe_json(full.clone())).unwrap();
            let connection = &profile.main_device().connection;
            assert_eq!(connection.own_start_light(), Some(light));
            assert_eq!(serde_json::to_value(connection.kind()).unwrap(), "bepfe");
            let written: Value = serde_json::from_str(&profile.to_json()).unwrap();
            assert_eq!(written["devices"][0]["connection"], full);
        }
        for wrong in [
            json!({"kind": "bepfe"}),
            json!({"kind": "bepfe", "port": " "}),
            json!({"kind": "bepfe", "port": "COM3", "relays": "other"}),
            json!({"kind": "bepfe", "port": "COM3", "start_light": "drag_tree"}),
            json!({"kind": "bepfe", "port": "COM3", "start_light": null}),
            json!({"kind": "bepfe", "port": "COM3", "baud": 9600}),
        ] {
            assert!(track(bepfe_json(wrong.clone())).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_bepfe_box_needs_every_sensor_and_has_eight_inputs_and_outputs() {
        let connection = json!({"kind": "bepfe", "port": "COM3"});
        let mut unwired = no_sensor_json();
        unwired.as_object_mut().unwrap().remove("buttons");
        unwired["devices"][0]["connection"] = connection.clone();
        assert!(invalid(track(unwired)));
        for (field, number) in [("sensor", "input"), ("power", "output")] {
            let mut value = bepfe_json(connection.clone());
            value["lanes"][0][field][number] = json!(BEPFE_MAX_PINS);
            assert!(track(value.clone()).is_ok());
            value["lanes"][0][field][number] = json!(BEPFE_MAX_PINS + 1);
            assert!(invalid(track(value)));
        }
    }
}
