//! Track and race profiles: their JSON file format and its validation.
//!
//! A profile file holds one profile. Its identifier is the file name
//! without `.json`. Every file names its format and format version, so
//! later versions can still read it.

use std::collections::BTreeSet;
use std::fmt;
use std::time::Duration;

use crate::photos::Photo;
use crate::roster_file::RosterPhoto;
use crate::scale::{SCALES, valid_scale};
use serde::{Deserialize, Serialize};
use slotpilot_core::device_id::normalize_uid;
use slotpilot_core::{
    BounceRule, DrivingStyle, EmptyTank, FULL_TANK, FinishRule, FirstPass, FuelRules, GroupSeeding,
    KnockoutInterval, KnockoutRules, LaneRotation, LaneSettings, MeetingFormat, MeetingRules,
    NEW_TIRES, PauseRules, Penalty, PracticeEnd, PracticeRanking, PracticeRules, PursuitOrder,
    PursuitRules, QualifyingLength, QualifyingRules, RaceClockOnPause, RaceMode, RaceRules,
    RainRules, RandomRain, Ranking, RefuelPoint, Refuelling, RunningLapOnPause, StopAndGoRules,
    StyleReference, TireRules, TrackSettings, WornTires,
};

pub use slotpilot_core::{LightType, StartMode};

pub const TRACK_FORMAT: &str = "slotpilot.track";
/// What `normalize_uid` takes, as a track profile's error says it.
const UID_RULE: &str = "a uid is 2 to 16 hex digits, an even number of them";
/// The format version of track profiles: 2 since tracks have a list of
/// devices. Version 1 files are refused, not read.
pub const TRACK_FORMAT_VERSION: u32 = 2;
pub const RACE_FORMAT: &str = "slotpilot.race";
/// The format version of race profiles, apart from the track profiles'.
pub const RACE_FORMAT_VERSION: u32 = 1;
pub use slotpilot_core::MAX_LANES;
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
/// The Legacy Arduino Due has no input above 64.
const LEGACY_DUE_MAX_INPUT: u8 = 64;
/// The legacy controllers have no output above 16.
const LEGACY_DUE_MAX_OUTPUT: u8 = 16;
/// No USB box has more than 16 inputs or 16 outputs; which of them a box
/// has is checked when connecting.
const LEGACY_USB_BOX_MAX_PINS: u8 = 16;
/// The pins of a Raspberry Pi's header a track profile may name, by GPIO
/// (BCM) number. The same as `slotpilot_cc_rpigpio::PINS`, which this crate
/// cannot depend on (the server tests that they agree).
pub const RPI_GPIO_PINS: std::ops::RangeInclusive<u8> = 2..=27;

/// A track profile, checked and ready to use.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackProfile {
    pub id: String,
    pub name: String,
    pub grid: Grid,
    pub lanes: Vec<LaneProfile>,
    /// The devices the track is wired to, 1 to [`MAX_DEVICES`]; exactly
    /// one of them is the main device.
    pub devices: Vec<DeviceProfile>,
    /// Chaos buttons that belong to no lane, e.g. a marshal's.
    pub chaos_buttons: Vec<ChaosInput>,
    /// When a lane's start/finish sensor counts as bouncing, for race
    /// control's notice.
    pub sensor_bounce: BounceRule,
}

/// The most rejections and laps a track profile's `sensor_bounce` takes.
const MAX_SENSOR_BOUNCE: u32 = 100;

/// The most devices a track profile may have.
pub const MAX_DEVICES: usize = 16;

/// The most start lights all devices of a track profile have together.
pub const MAX_START_LIGHTS: usize = 16;

/// The most red lights a start light has: those of the countdown.
pub const MAX_RED_LIGHTS: usize = slotpilot_core::start_lights::RED_LIGHTS as usize;
/// The most ambers a drag tree has.
pub const MAX_AMBERS: usize = slotpilot_core::start_lights::DRAG_AMBERS as usize;

/// The most LEDs an LED start light has: a matrix of 32 × 32. At the
/// usual speed a picture of it then takes a quarter of a second.
pub const MAX_LEDS: u16 = 1024;

/// How bright an LED start light is unless it says otherwise, in percent:
/// half, as many LEDs at full brightness take more than a USB port gives.
pub const LED_BRIGHTNESS: u8 = 50;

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

/// What a device's id must look like, as errors say it.
const DEVICE_ID_RULE: &str = "a device id is 1 to 32 lower-case letters, digits, '-' or '_', \
                              starting with a letter or digit";

/// The id of a device of a track profile: 1 to [`DeviceId::MAX_LEN`]
/// lower-case ASCII letters, digits, `-` and `_`, starting with a letter
/// or digit. Pins name their device by it. It is kept inline, so that it
/// and the pins that carry it are `Copy`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DeviceId {
    len: u8,
    bytes: [u8; DeviceId::MAX_LEN],
}

impl DeviceId {
    /// The longest id, in characters.
    pub const MAX_LEN: usize = 32;

    /// `text` as a device id, if it is one.
    pub fn new(text: &str) -> Option<DeviceId> {
        let bytes = text.as_bytes();
        let first = |byte: &u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
        let other = |byte: &u8| first(byte) || *byte == b'-' || *byte == b'_';
        if bytes.len() > Self::MAX_LEN
            || !bytes.first().is_some_and(first)
            || !bytes.iter().all(other)
        {
            return None;
        }
        let mut id = DeviceId {
            len: bytes.len() as u8,
            bytes: [0; Self::MAX_LEN],
        };
        id.bytes[..bytes.len()].copy_from_slice(bytes);
        Some(id)
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).expect("only ASCII")
    }
}

impl TryFrom<String> for DeviceId {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        DeviceId::new(&text).ok_or_else(|| format!("\"{text}\": {DEVICE_ID_RULE}"))
    }
}

impl From<DeviceId> for String {
    fn from(id: DeviceId) -> String {
        id.as_str().to_owned()
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DeviceId({:?})", self.as_str())
    }
}

/// A string with the pattern of an id, described as the track profile's
/// schema describes it.
#[cfg(feature = "openapi")]
impl utoipa::PartialSchema for DeviceId {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        utoipa::openapi::schema::ObjectBuilder::new()
            .schema_type(utoipa::openapi::schema::Type::String)
            .pattern(Some("^[a-z0-9][a-z0-9_-]{0,31}$"))
            .description(Some(
                "The id of a device of a track profile: 1 to 32 characters, lower-case \
                 letters, digits, '-' and '_', starting with a letter or digit.",
            ))
            .into()
    }
}

#[cfg(feature = "openapi")]
impl utoipa::ToSchema for DeviceId {}

/// A device the track is wired to: how the service connects to it, and the
/// start lights on its outputs.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceProfile {
    /// Unique among the profile's devices; pins name the device by it.
    pub id: DeviceId,
    /// Shown in the UI; unique among the profile's devices, ignoring case.
    pub name: String,
    /// Whether it is the main device, whose clock times the race.
    pub main: bool,
    /// What a failure of the device during a race does; without effect on
    /// the main device, whose failure always pauses the race.
    pub on_failure: OnFailure,
    /// How the service connects to it.
    pub connection: ControllerChoice,
    /// The start lights on its outputs.
    pub start_lights: Vec<StartLight>,
}

impl DeviceProfile {
    /// A device that is not the main one, pauses the race when it fails,
    /// and has no start lights.
    pub fn new(id: DeviceId, name: impl Into<String>, connection: ControllerChoice) -> Self {
        DeviceProfile {
            id,
            name: name.into(),
            main: false,
            on_failure: OnFailure::default(),
            connection,
            start_lights: Vec::new(),
        }
    }
}

/// What a device's failure during a race does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum OnFailure {
    /// The race pauses.
    #[default]
    Pause,
    /// Race control is only warned.
    Warn,
}

impl OnFailure {
    fn is_pause(&self) -> bool {
        *self == OnFailure::Pause
    }
}

/// A start light, switched in step with the start lights on screen. Its
/// [`LightType`] decides which lamps it may have (checked by the parser): a
/// five-light start light up to [`MAX_RED_LIGHTS`] reds and a yellow, a
/// traffic light one red and a yellow, a drag tree one red and up to
/// [`MAX_AMBERS`] ambers but no yellow; each may have a green.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartLight {
    /// Lamps on the outputs of the device it belongs to, each optional
    /// (at least one is there). With fewer than five reds, red light `n`
    /// comes on with the `n`-th red of the countdown and all go out at the
    /// start.
    Outputs {
        light_type: LightType,
        /// Up to [`MAX_RED_LIGHTS`], in the order they come on.
        red: Vec<LampOutput>,
        /// On for a few seconds after the start.
        green: Option<LampOutput>,
        /// On during a pause.
        yellow: Option<LampOutput>,
        /// A drag tree's ambers, from the top.
        ambers: Vec<LampOutput>,
        /// Whether yellow flashes rather than staying on.
        yellow_blinks: bool,
    },
    /// LEDs behind an LED light controller ([`ControllerChoice::Adalight`]),
    /// which has exactly one such light and nothing else.
    Leds(LedLight),
}

/// A start light of addressable LEDs. A lamp is the cells that show it,
/// numbered from 1 as seen from the front: row by row from the top left (a
/// strip is one row from its start). A cell may belong to several lamps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedLight {
    /// Which lamps it may have, as for [`StartLight`].
    pub light_type: LightType,
    pub shape: LedShape,
    /// The cells of each red light, up to [`MAX_RED_LIGHTS`], in the order
    /// they come on.
    pub red: Vec<Vec<u16>>,
    pub green: Vec<u16>,
    pub yellow: Vec<u16>,
    /// The cells of a drag tree's ambers, from the top.
    pub ambers: Vec<Vec<u16>>,
    /// Whether yellow flashes rather than staying on.
    pub yellow_blinks: bool,
    /// In percent, 1 to 100.
    pub brightness: u8,
}

/// How the LEDs are laid out and wired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LedShape {
    /// LEDs in a line.
    Strip { leds: u16 },
    /// Rows of LEDs wired one after the other.
    Matrix {
        rows: u16,
        columns: u16,
        /// Where the first LED is, seen from the front; the rows follow
        /// each other from there.
        start: Corner,
        /// Every other row runs the other way, else all the same way.
        zigzag: bool,
    },
}

/// A corner of a matrix, seen from the front.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl LedShape {
    /// How many LEDs it has.
    pub fn count(self) -> usize {
        match self {
            LedShape::Strip { leds } => usize::from(leds),
            LedShape::Matrix { rows, columns, .. } => usize::from(rows) * usize::from(columns),
        }
    }

    /// The cell of every LED, counting from 1, in the order they are wired.
    pub fn wired_cells(self) -> Vec<u16> {
        match self {
            LedShape::Strip { leds } => (1..=leds).collect(),
            LedShape::Matrix {
                rows,
                columns,
                start,
                zigzag,
            } => {
                let up = matches!(start, Corner::BottomLeft | Corner::BottomRight);
                let left = matches!(start, Corner::TopRight | Corner::BottomRight);
                (0..rows)
                    .flat_map(|line| {
                        let row = if up { rows - 1 - line } else { line };
                        let leftwards = left != (zigzag && line % 2 == 1);
                        (0..columns).map(move |step| {
                            let column = if leftwards { columns - 1 - step } else { step };
                            row * columns + column + 1
                        })
                    })
                    .collect()
            }
        }
    }
}

impl LedLight {
    /// Checks its size, its lamps' cells and its brightness.
    fn check(&self) -> Result<(), String> {
        let count = self.shape.count();
        if count == 0 || count > usize::from(MAX_LEDS) {
            return Err(format!("has 1 to {MAX_LEDS} LEDs, not {count}"));
        }
        if !(1..=100).contains(&self.brightness) {
            return Err("brightness must be 1 to 100".into());
        }
        check_lamps(
            self.light_type,
            self.red.len(),
            !self.yellow.is_empty(),
            self.ambers.len(),
        )?;
        let lamps = || {
            self.red
                .iter()
                .chain([&self.green, &self.yellow])
                .chain(&self.ambers)
        };
        for lamp in lamps() {
            let mut seen = vec![false; count];
            for &cell in lamp {
                let Some(seen) = usize::from(cell)
                    .checked_sub(1)
                    .and_then(|index| seen.get_mut(index))
                else {
                    return Err(format!("has LEDs 1 to {count}, not {cell}"));
                };
                if std::mem::replace(seen, true) {
                    return Err(format!("names LED {cell} twice in one lamp"));
                }
            }
        }
        if lamps().all(Vec::is_empty) {
            return Err("needs at least one light".into());
        }
        Ok(())
    }
}

/// Checks that a start light of `light_type` may have `red` red lights,
/// a yellow one if `yellow`, and `ambers` ambers; the message says what it
/// has wrong, following "start light n".
fn check_lamps(
    light_type: LightType,
    red: usize,
    yellow: bool,
    ambers: usize,
) -> Result<(), String> {
    let name = match light_type {
        LightType::F1 => {
            if red > MAX_RED_LIGHTS {
                return Err(format!("has at most {MAX_RED_LIGHTS} red lights"));
            }
            None
        }
        LightType::TrafficLight => Some("a traffic light"),
        LightType::DragTree => Some("a drag tree"),
    };
    if let Some(name) = name
        && red > 1
    {
        return Err(format!("is {name}, which has at most 1 red light"));
    }
    if light_type != LightType::DragTree {
        if ambers > 0 {
            return Err("has ambers, which only a drag tree has".into());
        }
        return Ok(());
    }
    if ambers > MAX_AMBERS {
        return Err(format!(
            "is a drag tree, which has at most {MAX_AMBERS} ambers"
        ));
    }
    if yellow {
        return Err("is a drag tree, which has ambers instead of a yellow light".into());
    }
    Ok(())
}

impl StartLight {
    /// Its type, which decides the lamps it may have.
    pub fn light_type(&self) -> LightType {
        match self {
            StartLight::Outputs { light_type, .. } => *light_type,
            StartLight::Leds(light) => light.light_type,
        }
    }

    /// Whether yellow flashes rather than staying on.
    pub fn yellow_blinks(&self) -> bool {
        match self {
            StartLight::Outputs { yellow_blinks, .. } => *yellow_blinks,
            StartLight::Leds(light) => light.yellow_blinks,
        }
    }

    /// Its outputs, each with what it is for in messages.
    fn outputs(&self) -> Vec<(&'static str, LampOutput)> {
        match self {
            StartLight::Outputs {
                red,
                green,
                yellow,
                ambers,
                ..
            } => red
                .iter()
                .map(|lamp| ("red start light", *lamp))
                .chain(green.map(|lamp| ("green start light", lamp)))
                .chain(yellow.map(|lamp| ("yellow start light", lamp)))
                .chain(ambers.iter().map(|lamp| ("amber start light", *lamp)))
                .collect(),
            StartLight::Leds(_) => Vec::new(),
        }
    }
}

/// An output of the device a start light belongs to, and the level that
/// switches its lamp on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LampOutput {
    /// Counting from 1.
    pub output: u8,
    pub on: Level,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LaneProfile {
    /// `None` shows the lane by its number, in the UI language.
    pub name: Option<String>,
    /// `#rrggbb`.
    pub color: String,
    pub min_lap: Duration,
    /// The length of one lap on this lane in centimetres, if known; for
    /// speeds.
    pub length_cm: Option<u32>,
    /// The start/finish sensor. Needed with a controller other than the
    /// simulator.
    pub sensor: Option<InputPin>,
    /// The relay that switches the lane's track power, if wired.
    pub power: Option<OutputPin>,
    /// The driver's chaos button, if wired.
    pub chaos_button: Option<ChaosInput>,
    /// Where the car refuels.
    pub refuel: LaneRefuel,
    /// The timing points between start/finish and start/finish, in the
    /// direction of travel: entry `n - 1` is timing point `n`, which ends
    /// sector `n`.
    pub timing_points: Vec<TimingPoint>,
    /// How the lane's top speed is measured, if it is.
    pub speed_trap: Option<SpeedTrap>,
}

/// The most timing points a lane may have.
pub const MAX_TIMING_POINTS: usize = 8;

/// A timing point between start/finish and start/finish. Its sensor is
/// needed with a controller other than the simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TimingPoint {
    pub sensor: Option<InputPin>,
}

/// How a lane's top speed is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeedTrap {
    /// Two sensors of its own, `distance_cm` apart; the speed is the
    /// distance over the time from the first to the second. The inputs
    /// are needed with a controller other than the simulator.
    Sensors {
        entry: Option<InputPin>,
        exit: Option<InputPin>,
        distance_cm: u32,
    },
    /// Sector `sector` (counting from 1) of the lane, `length_cm` long; the
    /// speed is its length over the sector time.
    Sector { sector: usize, length_cm: u32 },
}

impl SpeedTrap {
    /// The inputs it names, each with what it is for in messages.
    fn inputs(self) -> Vec<(&'static str, Option<InputPin>)> {
        match self {
            SpeedTrap::Sensors { entry, exit, .. } => {
                vec![("speed trap entry", entry), ("speed trap exit", exit)]
            }
            SpeedTrap::Sector { .. } => Vec::new(),
        }
    }
}

/// Where the car of a lane refuels: its refuel point. The inputs are
/// needed with a controller other than the simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LaneRefuel {
    /// Standing over the start/finish sensor.
    #[default]
    StartFinish,
    /// Standing over a refuel sensor of its own; start/finish only counts
    /// laps.
    Sensor { sensor: Option<InputPin> },
    /// In a refuel zone, from passing its entry sensor until passing its
    /// exit sensor.
    Zone {
        entry: Option<InputPin>,
        exit: Option<InputPin>,
    },
    /// Nowhere: the lane does not refuel.
    Nowhere,
}

impl LaneRefuel {
    /// The refuel point as the race logic knows it.
    pub fn point(self) -> RefuelPoint {
        match self {
            LaneRefuel::StartFinish => RefuelPoint::StartFinish,
            LaneRefuel::Sensor { .. } | LaneRefuel::Zone { .. } => RefuelPoint::Apart,
            LaneRefuel::Nowhere => RefuelPoint::Nowhere,
        }
    }

    /// The inputs it names, each with what it is for in messages.
    fn inputs(self) -> Vec<(&'static str, Option<InputPin>)> {
        match self {
            LaneRefuel::StartFinish | LaneRefuel::Nowhere => Vec::new(),
            LaneRefuel::Sensor { sensor } => vec![("refuel sensor", sensor)],
            LaneRefuel::Zone { entry, exit } => {
                vec![("refuel zone entry", entry), ("refuel zone exit", exit)]
            }
        }
    }
}

/// Which track controller the service connects to. It reads as a track
/// profile's `controller` (in the API, the connector test takes it so),
/// checked the same way.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "ControllerFile")]
pub enum ControllerChoice {
    /// No hardware: passes come from the keyboard; `options` say what kind
    /// of controller it plays.
    Simulator(SimulatorOptions),
    /// The legacy controller (Arduino Due) on the serial port `port`, e.g.
    /// `/dev/ttyACM0` or `COM3`.
    LegacyDue { port: String },
    /// The legacy USB box with box number `box_number`; without one, the only
    /// box plugged in.
    LegacyUsbBox { box_number: Option<u8> },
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
}

/// What kind of controller it is, named as a track profile's device names
/// it in its connection's `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ControllerKind {
    Simulator,
    /// The legacy controller (Arduino Due) on a serial port.
    #[serde(rename = "legacy_arduino_due")]
    LegacyDue,
    /// The legacy USB box.
    LegacyUsbBox,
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
}

/// The port an OSRP device listens on unless configured otherwise
/// (section 3 of the OSRP specification). The only one in the service;
/// the track schema's `default` and the UI's `OSRP_TCP_PORT` are tested
/// against it.
pub const OSRP_TCP_PORT: u16 = 7350;

/// A track profile's `watchdog_s` of an OSRP device: from a version of
/// the protocol that had a watchdog, still taken (any number) and ignored,
/// so profiles written then still load; never written.
fn ignored_watchdog(seconds: Option<f64>) -> Result<(), String> {
    match seconds {
        Some(seconds) if !seconds.is_finite() => Err("watchdog_s must be a number".into()),
        _ => Ok(()),
    }
}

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
            ControllerFile::LegacyDue { port } => {
                let port = port.trim();
                if port.is_empty() {
                    return Err("the Legacy Arduino Due needs a port".into());
                }
                ControllerChoice::LegacyDue {
                    port: port.to_owned(),
                }
            }
            ControllerFile::LegacyUsbBox { box_number } => {
                if box_number == Some(0) {
                    return Err("box numbers start at 1".into());
                }
                ControllerChoice::LegacyUsbBox { box_number }
            }
            ControllerFile::OsrpSerial { port, watchdog_s } => {
                let port = port.trim();
                if port.is_empty() {
                    return Err("an OSRP device needs a port".into());
                }
                ignored_watchdog(watchdog_s)?;
                ControllerChoice::OsrpSerial {
                    port: port.to_owned(),
                }
            }
            ControllerFile::OsrpTcp {
                host,
                port,
                uid,
                watchdog_s,
            } => {
                ignored_watchdog(watchdog_s)?;
                ControllerChoice::OsrpTcp {
                    target: OsrpTarget::new(host.as_deref(), port, uid.as_deref())?,
                }
            }
            ControllerFile::OsrpBle { uid, watchdog_s } => {
                ignored_watchdog(watchdog_s)?;
                ControllerChoice::OsrpBle {
                    uid: normalize_uid(&uid).ok_or_else(|| UID_RULE.to_owned())?,
                }
            }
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
        })
    }
}

impl ControllerChoice {
    /// What kind of controller it is.
    pub fn kind(&self) -> ControllerKind {
        match self {
            ControllerChoice::Simulator(_) => ControllerKind::Simulator,
            ControllerChoice::LegacyDue { .. } => ControllerKind::LegacyDue,
            ControllerChoice::LegacyUsbBox { .. } => ControllerKind::LegacyUsbBox,
            ControllerChoice::OsrpSerial { .. } => ControllerKind::OsrpSerial,
            ControllerChoice::OsrpTcp { .. } => ControllerKind::OsrpTcp,
            ControllerChoice::OsrpBle { .. } => ControllerKind::OsrpBle,
            ControllerChoice::RpiGpio => ControllerKind::RpiGpio,
            ControllerChoice::Adalight { .. } => ControllerKind::Adalight,
        }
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
                | ControllerChoice::LegacyDue { .. }
                | ControllerChoice::LegacyUsbBox { .. }
                | ControllerChoice::OsrpSerial { .. }
                | ControllerChoice::OsrpTcp { .. }
                | ControllerChoice::OsrpBle { .. }
                | ControllerChoice::RpiGpio
        )
    }

    /// Whether it is an LED start light, which has one start light of LEDs
    /// and no pins.
    pub fn is_led_light(&self) -> bool {
        matches!(self, ControllerChoice::Adalight { .. })
    }

    /// The input numbers the controller may have; none for an LED light.
    fn inputs(&self) -> std::ops::RangeInclusive<u8> {
        match self {
            ControllerChoice::Adalight { .. } => std::ops::RangeInclusive::new(1, 0),
            ControllerChoice::LegacyUsbBox { .. } => 1..=LEGACY_USB_BOX_MAX_PINS,
            ControllerChoice::LegacyDue { .. } => 1..=LEGACY_DUE_MAX_INPUT,
            ControllerChoice::RpiGpio => RPI_GPIO_PINS,
            _ => 1..=MAX_INPUT,
        }
    }

    /// The output numbers the controller may have; none for an LED light.
    fn outputs(&self) -> std::ops::RangeInclusive<u8> {
        match self {
            ControllerChoice::Adalight { .. } => std::ops::RangeInclusive::new(1, 0),
            ControllerChoice::LegacyUsbBox { .. } => 1..=LEGACY_USB_BOX_MAX_PINS,
            ControllerChoice::LegacyDue { .. } => 1..=LEGACY_DUE_MAX_OUTPUT,
            ControllerChoice::RpiGpio => RPI_GPIO_PINS,
            _ => 1..=MAX_OUTPUT,
        }
    }
}

/// An electrical level on an input or output.
///
/// The file format's pin types (`Level`, [`InputPin`], [`OutputPin`]) are
/// kept apart from the runtime ones in `slotpilot-cc-wiring` on purpose:
/// these carry serde, those do not; the server maps one to the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Low,
    High,
}

/// An input of a device and the level at which it counts as active, e.g.
/// low for a sensor that pulls the input to ground while a car is over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputPin {
    /// The device the input is on.
    pub device: DeviceId,
    /// Counting from 1.
    pub input: u8,
    pub active: Level,
}

/// A chaos input: the device and its input, its active level and whether
/// it is a button or a switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChaosInput {
    /// The device the input is on.
    pub device: DeviceId,
    /// Counting from 1.
    pub input: u8,
    pub active: Level,
    /// Missing: a button.
    #[serde(default, skip_serializing_if = "ChaosKind::is_button")]
    pub kind: ChaosKind,
}

impl ChaosInput {
    /// A button on `input` of `device`.
    pub fn button(device: DeviceId, input: u8, active: Level) -> ChaosInput {
        ChaosInput {
            device,
            input,
            active,
            kind: ChaosKind::Button,
        }
    }

    pub fn pin(&self) -> InputPin {
        InputPin {
            device: self.device,
            input: self.input,
            active: self.active,
        }
    }
}

/// How a chaos input stops the race and lets it go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChaosKind {
    /// Pressing it pauses what runs; race control resumes.
    #[default]
    Button,
    /// Switching it on pauses what runs; switching it off again resumes,
    /// once no switch is on any more. Race control cannot start or resume
    /// while one is on.
    Switch,
}

impl ChaosKind {
    fn is_button(&self) -> bool {
        *self == ChaosKind::Button
    }
}

/// The track power each lane gets, with `relays` the relay of each lane
/// (`None` without) and `wanted` whether each lane should have power (by
/// lane; missing entries mean off). The one rule for relays that several
/// lanes share: such a relay is on while any of its lanes should have
/// power, and off only once none should. A lane without a relay gets what
/// it wants. Lanes of the same relay so always get the same, and a
/// connector just switches each relay as its lanes say.
pub fn relay_power(relays: &[Option<OutputPin>], wanted: &[bool]) -> Vec<bool> {
    let wants = |lane: usize| wanted.get(lane).copied().unwrap_or(false);
    (0..wanted.len())
        .map(|lane| match relays.get(lane).copied().flatten() {
            Some(relay) => relays.iter().enumerate().any(|(other, pin)| {
                pin.is_some_and(|pin| same_relay(&pin, &relay)) && wants(other)
            }),
            None => wants(lane),
        })
        .collect()
}

/// Whether `a` and `b` are the same output of the same device.
fn same_relay(a: &OutputPin, b: &OutputPin) -> bool {
    a.device == b.device && a.output == b.output
}

/// An output of a device and the level that switches its load on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputPin {
    /// The device the output is on.
    pub device: DeviceId,
    /// Counting from 1.
    pub output: u8,
    pub on: Level,
}

/// Where the cars stand at the start, relative to start/finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grid {
    /// Just before the line: the first pass only starts timing.
    BeforeLine,
    /// Just past the line: the first pass completes lap 1.
    PastLine,
}

/// A race profile, checked and ready to use. Besides the race, it says how
/// practice and qualifying run; they use the race's pause rules.
#[derive(Debug, Clone, PartialEq)]
pub struct RaceProfile {
    pub id: String,
    pub name: String,
    pub rules: RaceRules,
    pub practice: PracticeSettings,
    pub qualifying: QualifyingSettings,
    /// How a race with more drivers than lanes is driven in heats; `None`
    /// for one driver per lane.
    pub meeting: Option<MeetingFormat>,
    /// When start lights count down to the start; `None`: never, every
    /// start is at once.
    pub start_lights: Option<StartLightSettings>,
    /// Penalties race control picks from, and those given automatically.
    /// How a stop-and-go is served is in `rules.stop_and_go`.
    pub penalties: PenaltySettings,
    /// The scale every car of a race under this profile has, as the
    /// denominator of 1:n, for speeds scaled up; `None`: each car's own.
    pub scale: Option<u32>,
    /// Which stops count as pit stops, and how many a race (each heat of a
    /// race in heats) allows and asks for.
    pub pit_stops: PitStopSettings,
    /// How the drivers of a team take turns in a race.
    pub driver_changes: DriverChangeSettings,
    /// How long after a driver finished their lane loses its power while
    /// others still drive; `None`: it keeps it.
    pub lane_off_at_finish: Option<Duration>,
    /// Whether race control hears of a lane's start/finish sensor that
    /// bounces, as the track profile's `sensor_bounce` says; on by default.
    pub sensor_bounce_notice: bool,
    /// A pursuit start, where every lane gets its green at a time of its
    /// own from the qualifying; `None`: everyone starts together. Only a
    /// lap race of one run, ranked by distance and without knock-outs.
    pub pursuit: Option<PursuitRules>,
}

/// The longest [`PursuitRules::max_gap`] a race profile takes, in seconds.
const MAX_PURSUIT_GAP_S: f64 = 300.0;

/// The longest a lane may keep its power after its driver finished, in
/// seconds, with [`RaceProfile::lane_off_at_finish`].
const MAX_LANE_OFF_DELAY_S: f64 = 60.0;

/// How the drivers of a team take turns in a race; nothing planned by
/// default, race control changes them by hand while the car drives on, and
/// no rules.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DriverChangeSettings {
    /// When the service hands a team car to the next driver on its own.
    pub plan: Option<ChangePlan>,
    /// What happens on the track at a change.
    pub procedure: ChangeProcedure,
    /// The fewest changes a team must make.
    pub min_changes: Option<ChangeRule<u32>>,
    /// The longest a driver may drive at a stretch.
    pub max_stint: Option<ChangeRule<Duration>>,
    /// The least share of the team's driving time, in percent, each of its
    /// drivers must drive.
    pub min_share: Option<ChangeRule<u32>>,
}

/// What happens on the track at a driver change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChangeProcedure {
    /// The car drives on; the drivers hand the controller over.
    #[default]
    OnTrack,
    /// A planned change waits for the car's next pit stop.
    Pit,
    /// The team's lane gets no power for `off` after each change.
    PowerOff { off: Duration },
}

/// A rule of driver changes: its limit, and what breaking it brings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeRule<T> {
    pub limit: T,
    pub then: RuleBreach,
}

/// What breaking a rule of driver changes brings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleBreach {
    /// Announced and shown; race control decides.
    Warn,
    /// The penalty, given at once.
    Penalty(Penalty),
}

/// A planned driver change every `every` on the race clock after the last
/// change (or the start), to the next of the lane's drivers in their order,
/// announced `warn` before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangePlan {
    pub every: Duration,
    /// Zero: no warning.
    pub warn: Duration,
}

/// Pit stops: every stop at a lane's refuel point (start/finish for lanes
/// that refuel there or nowhere) that lasts at least `min_stand` counts,
/// in every run. Races (each heat) may limit them and ask for some.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PitStopSettings {
    pub min_stand: Duration,
    /// The most stops a driver may make, and what happens after.
    pub max: Option<PitLimit>,
    /// The stops a driver must make; each one missing at the finish or
    /// the end gives the penalty.
    pub min: Option<PitMinimum>,
}

impl Default for PitStopSettings {
    fn default() -> Self {
        Self {
            min_stand: Duration::from_secs(1),
            max: None,
            min: None,
        }
    }
}

/// At most `stops` pit stops; `then` for any stop after them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PitLimit {
    pub stops: u32,
    pub then: PitExcess,
}

/// What a pit stop beyond the limit brings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PitExcess {
    /// No more fuel once the limit is reached.
    NoRefuel,
    /// The penalty for each stop beyond it.
    Penalty(Penalty),
}

/// At least `stops` pit stops; `penalty` for each one missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PitMinimum {
    pub stops: u32,
    pub penalty: Penalty,
}

/// The penalties of a race profile. Default: no catalog and none given
/// automatically.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PenaltySettings {
    /// Named penalties race control picks from; it may also give any
    /// other.
    pub catalog: Vec<NamedPenalty>,
    /// Given to a driver whose car passes start/finish while the start
    /// lights are red.
    pub false_start: Option<Penalty>,
    /// Given to the driver whose lane's chaos button calls chaos.
    pub chaos: Option<Penalty>,
}

/// A penalty of the catalog, e.g. "Pushing: 5 s".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedPenalty {
    pub name: String,
    pub penalty: Penalty,
}

/// When the start lights count down, in which start mode, and what a
/// false start means. Each occasion has its own start mode, or `None` for
/// a start at once; a Le Mans start is only for races. The modes are timed
/// by [`slotpilot_core::start_lights::StartSequence`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartLightSettings {
    /// Before a race, and before every heat of a race in heats.
    pub race: Option<StartMode>,
    /// Before every qualifying run; never [`StartMode::LeMans`].
    pub qualifying: Option<StartMode>,
    /// Before a race or qualifying continues after a pause or chaos;
    /// never [`StartMode::LeMans`].
    pub resume: Option<StartMode>,
    /// Whether the lanes have track power while the lights count down, so
    /// that a driver can start too early; off, the power comes with the
    /// start.
    pub power: bool,
    pub false_start: FalseStart,
    /// How long after a pause began a pass makes no false start while the
    /// lights count down to resume, since the cars may still roll out.
    pub roll_out: Duration,
}

/// A race set up without a race profile, for a quick start: its length,
/// fuel and start lights. Everything else is as a race profile has it by
/// default: each driver finishes, the running lap continues through a
/// pause, the clock of a time race runs on, no penalties.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct MiniRace {
    pub length: MiniLength,
    /// Percent of a full tank used per lap; missing or `null`: no fuel.
    #[serde(default)]
    pub fuel_per_lap: Option<f64>,
    /// Five-light start lights before the start and before resuming.
    #[serde(default)]
    pub start_lights: bool,
}

/// How long a mini race lasts.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MiniLength {
    /// A lap race of `laps` laps.
    Laps { laps: usize },
    /// A time race of `duration_s` seconds.
    Time { duration_s: f64 },
}

impl Default for MiniRace {
    fn default() -> Self {
        Self {
            length: MiniLength::Laps { laps: 10 },
            fuel_per_lap: None,
            start_lights: true,
        }
    }
}

impl MiniRace {
    /// The race profile it stands for, with an empty id and name; refused
    /// as a race profile file with these values would be.
    pub fn profile(&self) -> Result<RaceProfile, ProfileError> {
        let mut file = serde_json::json!({
            "format": RACE_FORMAT,
            "version": RACE_FORMAT_VERSION,
            "name": "Mini",
            "mode": match self.length {
                MiniLength::Laps { laps } => serde_json::json!({"kind": "laps", "laps": laps}),
                MiniLength::Time { duration_s } => {
                    serde_json::json!({"kind": "time", "duration_s": duration_s})
                }
            },
            "finish": "each_driver",
            "pause": {"running_lap": "continue", "race_clock": "runs"},
        });
        if let Some(consumption) = self.fuel_per_lap {
            file["fuel"] = serde_json::json!({"consumption_per_lap": consumption});
        }
        if self.start_lights {
            file["start_lights"] = serde_json::json!({"qualifying": false});
        }
        let mut profile = RaceProfile::from_json("", &file.to_string())?;
        profile.name.clear();
        Ok(profile)
    }

    /// The settings of a profile made by [`MiniRace::profile`].
    pub fn of_profile(profile: &RaceProfile) -> Self {
        Self {
            length: match profile.rules.mode {
                RaceMode::Laps(laps) => MiniLength::Laps { laps },
                RaceMode::Time(duration) => MiniLength::Time {
                    duration_s: duration.as_secs_f64(),
                },
            },
            fuel_per_lap: profile
                .rules
                .fuel
                .as_ref()
                .map(|fuel| fuel.consumption_per_lap),
            start_lights: profile.start_lights.is_some(),
        }
    }
}

/// What happens when a car passes start/finish while the lights are red.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FalseStart {
    /// The countdown stops; race control starts it again.
    Abort,
    /// It is announced; the start goes ahead.
    Report,
}

/// How practice runs. Default: ranked by best lap, open-ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PracticeSettings {
    pub ranking: PracticeRanking,
    pub end: PracticeEnd,
}

impl Default for PracticeSettings {
    fn default() -> Self {
        Self {
            ranking: PracticeRanking::BestLap,
            end: PracticeEnd::Open,
        }
    }
}

/// How qualifying runs. Default: 2 minutes, everyone at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QualifyingSettings {
    pub length: QualifyingLength,
    pub style: QualifyingStyle,
}

impl Default for QualifyingSettings {
    fn default() -> Self {
        Self {
            length: QualifyingLength::Time(Duration::from_secs(120)),
            style: QualifyingStyle::Simultaneous,
        }
    }
}

/// Who drives when in qualifying; the participants come from the lanes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualifyingStyle {
    /// Everyone at once, each on their own lane.
    Simultaneous,
    /// One after another, all on `lane` (counting from 0).
    OneAtATime { lane: usize },
}

/// Why a profile file was not accepted. The messages are for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileError {
    /// Not valid JSON, or not the expected fields and types.
    Json(String),
    /// The file is not a profile of the expected kind.
    WrongFormat {
        expected: &'static str,
        found: String,
    },
    /// The file was written by a newer or unknown version.
    UnsupportedVersion(u32),
    /// A track profile of a format version that is no longer read: it has
    /// to be created anew.
    RetiredTrackVersion(u32),
    /// The content breaks a rule, e.g. no lanes.
    Invalid(String),
}

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProfileError::Json(message) => write!(f, "{message}"),
            ProfileError::WrongFormat { expected, found } => {
                write!(f, "format is \"{found}\", expected \"{expected}\"")
            }
            ProfileError::UnsupportedVersion(version) => {
                write!(f, "format version {version} is not supported")
            }
            ProfileError::RetiredTrackVersion(version) => write!(
                f,
                "track profiles of format version {version} are no longer read \
                 (format {TRACK_FORMAT_VERSION} has a list of devices); \
                 create the profile anew"
            ),
            ProfileError::Invalid(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for ProfileError {}

impl TrackProfile {
    /// Reads a track profile with the identifier `id` from JSON.
    pub fn from_json(id: &str, json: &str) -> Result<Self, ProfileError> {
        let file: TrackFile = match read(json, TRACK_FORMAT, TRACK_FORMAT_VERSION) {
            Err(ProfileError::UnsupportedVersion(1)) => {
                return Err(ProfileError::RetiredTrackVersion(1));
            }
            other => other?,
        };
        let name = required_name(&file.name)?;
        // Only exported files carry a logo; it is checked, not kept.
        if let Some(logo) = &file.logo {
            logo.bytes()
                .map_err(|why| invalid(format!("logo: {why}")))?;
        }
        if file.lanes.is_empty() || file.lanes.len() > MAX_LANES {
            return Err(ProfileError::Invalid(format!(
                "a track has 1 to {MAX_LANES} lanes, not {}",
                file.lanes.len()
            )));
        }
        let lanes = file
            .lanes
            .iter()
            .enumerate()
            .map(|(index, lane)| {
                let number = index + 1;
                Ok(LaneProfile {
                    name: lane
                        .name
                        .as_deref()
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned),
                    color: color(&lane.color)
                        .ok_or_else(|| invalid(format!("lane {number}: color is not #rrggbb")))?,
                    min_lap: positive_seconds(lane.min_lap_s).ok_or_else(|| {
                        invalid(format!("lane {number}: min_lap_s must be above 0"))
                    })?,
                    length_cm: match lane.length_cm {
                        Some(0) => {
                            return Err(invalid(format!(
                                "lane {number}: length_cm must be at least 1"
                            )));
                        }
                        length => length,
                    },
                    sensor: lane.sensor,
                    power: lane.power,
                    chaos_button: lane.chaos_button,
                    refuel: lane
                        .refuel
                        .map_or(LaneRefuel::StartFinish, RefuelPointFile::refuel),
                    timing_points: lane
                        .timing_points
                        .iter()
                        .map(|point| TimingPoint {
                            sensor: point.sensor,
                        })
                        .collect(),
                    speed_trap: lane.speed_trap.map(SpeedTrapFile::trap),
                })
                .and_then(|lane| check_timing(number, lane))
            })
            .collect::<Result<Vec<LaneProfile>, ProfileError>>()?;
        let devices = check_devices(file.devices)?;
        check_wiring(&lanes, &file.chaos_buttons, &devices)?;
        Ok(TrackProfile {
            id: id.to_owned(),
            name,
            grid: file.grid,
            lanes,
            devices,
            chaos_buttons: file.chaos_buttons,
            sensor_bounce: file
                .sensor_bounce
                .map(SensorBounceFile::rule)
                .transpose()?
                .unwrap_or_default(),
        })
    }

    /// The profile as a JSON file.
    pub fn to_json(&self) -> String {
        write(&self.file())
    }

    /// The profile as an exported file: its file with the logo embedded,
    /// if it has one. The profile files themselves never hold a logo; it
    /// is a file of its own beside them ([`crate::TrackLogos`]).
    pub fn to_export_json(&self, logo: Option<&Photo>) -> String {
        let mut file = self.file();
        file.logo = logo.map(|logo| RosterPhoto::new(logo.image_type, &logo.bytes));
        write(&file)
    }

    /// The logo embedded in an exported track profile file, checked to be
    /// an image of the type it names; `None` without one.
    pub fn exported_logo(json: &str) -> Result<Option<Vec<u8>>, ProfileError> {
        #[derive(Deserialize)]
        struct WithLogo {
            #[serde(default, deserialize_with = "present")]
            logo: Option<RosterPhoto>,
        }
        let file: WithLogo =
            serde_json::from_str(json).map_err(|error| ProfileError::Json(error.to_string()))?;
        file.logo
            .map(|logo| logo.bytes().map_err(|why| invalid(format!("logo: {why}"))))
            .transpose()
    }

    fn file(&self) -> TrackFile {
        TrackFile {
            format: TRACK_FORMAT.to_owned(),
            version: TRACK_FORMAT_VERSION,
            name: self.name.clone(),
            grid: self.grid,
            devices: self.devices.iter().map(DeviceFile::of).collect(),
            lanes: self
                .lanes
                .iter()
                .map(|lane| LaneFile {
                    name: lane.name.clone(),
                    color: lane.color.clone(),
                    min_lap_s: lane.min_lap.as_secs_f64(),
                    length_cm: lane.length_cm,
                    sensor: lane.sensor,
                    power: lane.power,
                    chaos_button: lane.chaos_button,
                    refuel: RefuelPointFile::of(lane.refuel),
                    timing_points: lane
                        .timing_points
                        .iter()
                        .map(|point| TimingPointFile {
                            sensor: point.sensor,
                        })
                        .collect(),
                    speed_trap: lane.speed_trap.map(SpeedTrapFile::of),
                })
                .collect(),
            chaos_buttons: self.chaos_buttons.clone(),
            sensor_bounce: (self.sensor_bounce != BounceRule::default()).then_some(
                SensorBounceFile {
                    rejections: self.sensor_bounce.rejections,
                    laps: self.sensor_bounce.laps,
                },
            ),
            logo: None,
        }
    }

    /// The main device, whose clock times the race.
    ///
    /// # Panics
    ///
    /// If the profile has none, which no profile read from a file does.
    pub fn main_device(&self) -> &DeviceProfile {
        self.devices
            .iter()
            .find(|device| device.main)
            .expect("a track profile has a main device")
    }

    /// The main device, to change it.
    ///
    /// # Panics
    ///
    /// If the profile has none, which no profile read from a file does.
    pub fn main_device_mut(&mut self) -> &mut DeviceProfile {
        self.devices
            .iter_mut()
            .find(|device| device.main)
            .expect("a track profile has a main device")
    }

    /// The relay of each lane, in lane order; `None` for a lane without.
    pub fn relays(&self) -> Vec<Option<OutputPin>> {
        self.lanes.iter().map(|lane| lane.power).collect()
    }

    /// The track power each lane gets when `wanted` says which lanes should
    /// have it (see [`relay_power`]).
    pub fn relay_power(&self, wanted: &[bool]) -> Vec<bool> {
        relay_power(&self.relays(), wanted)
    }

    /// The lanes whose power the relay of `lane` switches, `lane` among
    /// them, in lane order; only `lane` without a relay.
    pub fn relay_lanes(&self, lane: usize) -> Vec<usize> {
        let relays = self.relays();
        let Some(Some(relay)) = relays.get(lane) else {
            return vec![lane];
        };
        (0..relays.len())
            .filter(|&other| relays[other].is_some_and(|pin| same_relay(&pin, relay)))
            .collect()
    }

    /// Whether the relay of `lane` switches other lanes too.
    pub fn shares_relay(&self, lane: usize) -> bool {
        self.relay_lanes(lane).len() > 1
    }

    /// The device with the id `id`, if the profile has it.
    pub fn device(&self, id: DeviceId) -> Option<&DeviceProfile> {
        self.devices.iter().find(|device| device.id == id)
    }

    /// The devices that pins or start lights are on, each once, in the
    /// order of the profile's devices.
    pub fn devices_in_use(&self) -> Vec<DeviceId> {
        let mut used: Vec<DeviceId> = Vec::new();
        for lane in &self.lanes {
            let chaos = lane.chaos_button.map(|button| button.pin());
            let timing = lane.timing_points.iter().map(|point| point.sensor);
            let trap = lane.speed_trap.into_iter().flat_map(SpeedTrap::inputs);
            let inputs = [lane.sensor, chaos]
                .into_iter()
                .chain(lane.refuel.inputs().into_iter().map(|(_, pin)| pin))
                .chain(timing)
                .chain(trap.map(|(_, pin)| pin))
                .flatten()
                .map(|pin| pin.device);
            used.extend(inputs.chain(lane.power.map(|pin| pin.device)));
        }
        used.extend(self.chaos_buttons.iter().map(|button| button.device));
        self.devices
            .iter()
            .filter(|device| !device.start_lights.is_empty() || used.contains(&device.id))
            .map(|device| device.id)
            .collect()
    }

    /// The settings the race logic needs.
    pub fn settings(&self) -> TrackSettings {
        TrackSettings {
            first_pass: match self.grid {
                Grid::BeforeLine => FirstPass::StartsTiming,
                Grid::PastLine => FirstPass::CompletesLap,
            },
            lanes: self
                .lanes
                .iter()
                .map(|lane| LaneSettings {
                    min_lap: lane.min_lap,
                    refuel_point: lane.refuel.point(),
                })
                .collect(),
        }
    }
}

impl RaceProfile {
    /// Reads a race profile with the identifier `id` from JSON.
    pub fn from_json(id: &str, json: &str) -> Result<Self, ProfileError> {
        let file: RaceFile = read(json, RACE_FORMAT, RACE_FORMAT_VERSION)?;
        let name = required_name(&file.name)?;
        let mode = match file.mode {
            ModeFile::Laps { laps: 0 } => return Err(invalid("laps must be at least 1")),
            ModeFile::Laps { laps } => RaceMode::Laps(laps),
            ModeFile::Time { duration_s } => RaceMode::Time(
                positive_seconds(duration_s)
                    .ok_or_else(|| invalid("duration_s must be above 0"))?,
            ),
        };
        let practice = PracticeSettings {
            ranking: match file.practice.ranking {
                RankingFile::BestLap => PracticeRanking::BestLap,
                RankingFile::Laps => PracticeRanking::Laps,
            },
            end: match file.practice.time_limit_s {
                None => PracticeEnd::Open,
                Some(seconds) => PracticeEnd::TimeLimit(
                    positive_seconds(seconds)
                        .ok_or_else(|| invalid("practice: time_limit_s must be above 0"))?,
                ),
            },
        };
        let qualifying = QualifyingSettings {
            length: match file.qualifying.length {
                ModeFile::Laps { laps: 0 } => {
                    return Err(invalid("qualifying: laps must be at least 1"));
                }
                ModeFile::Laps { laps } => QualifyingLength::Laps(laps),
                ModeFile::Time { duration_s } => QualifyingLength::Time(
                    positive_seconds(duration_s)
                        .ok_or_else(|| invalid("qualifying: duration_s must be above 0"))?,
                ),
            },
            style: match (file.qualifying.format, file.qualifying.lane) {
                (StyleFile::Simultaneous, None) => QualifyingStyle::Simultaneous,
                (StyleFile::OneAtATime, Some(lane)) if (1..=MAX_LANES).contains(&lane) => {
                    QualifyingStyle::OneAtATime { lane: lane - 1 }
                }
                (StyleFile::OneAtATime, _) => {
                    return Err(invalid(format!(
                        "qualifying: one_at_a_time needs a lane from 1 to {MAX_LANES}"
                    )));
                }
                (StyleFile::Simultaneous, Some(_)) => {
                    return Err(invalid("qualifying: lane is only for one_at_a_time"));
                }
            },
        };
        let meeting = file.meeting.map(MeetingFormat::try_from).transpose()?;
        let fuel = file.fuel.map(fuel_rules).transpose()?;
        let tires = file.tires.map(tire_rules).transpose()?;
        let rain = file.rain.map(rain_rules).transpose()?;
        let (stop_and_go, penalties) = penalty_settings(file.penalties)?;
        let pit_stops = pit_stop_settings(file.pit_stops)?;
        let driving_style = file
            .driving_style
            .map(|style| driving_style(style, pit_stops.min_stand))
            .transpose()?
            .flatten();
        let driver_changes = driver_change_settings(file.driver_changes)?;
        if file.scale.is_some_and(|scale| !valid_scale(scale)) {
            return Err(invalid(format!(
                "scale must be from {} to {}",
                SCALES.start(),
                SCALES.end()
            )));
        }
        let lane_off_at_finish = file
            .lane_off_at_finish
            .map(|section| lane_off_delay(section.delay_s))
            .transpose()?;
        let ranking = match file.ranking {
            RaceRankingFile::Distance => Ranking::Distance,
            RaceRankingFile::Consistency => Ranking::Consistency,
        };
        if meeting == Some(MeetingFormat::Bracket) && ranking != Ranking::Distance {
            return Err(invalid(
                "meeting: a tournament bracket decides its duels by distance",
            ));
        }
        let knockout = file
            .knockout
            .map(|section| knockout_rules(section, meeting.as_ref(), ranking))
            .transpose()?;
        let pursuit = file
            .pursuit
            .map(|section| pursuit_rules(section, mode, meeting.as_ref(), ranking, knockout))
            .transpose()?;
        Ok(RaceProfile {
            pursuit,
            lane_off_at_finish,
            sensor_bounce_notice: file.sensor_bounce_notice,
            penalties,
            pit_stops,
            driver_changes,
            scale: file.scale,
            id: id.to_owned(),
            name,
            practice,
            qualifying,
            meeting,
            start_lights: file.start_lights.map(start_lights).transpose()?,
            rules: RaceRules {
                stop_and_go,
                knockout,
                ranking,
                mode,
                finish_rule: match file.finish {
                    FinishFile::EachDriver => FinishRule::EachDriver,
                    FinishFile::AfterLeader => FinishRule::AfterLeader,
                },
                pause: PauseRules {
                    running_lap: match file.pause.running_lap {
                        RunningLapFile::Continue => RunningLapOnPause::Continue,
                        RunningLapFile::Restart => RunningLapOnPause::Restart,
                    },
                    race_clock: match file.pause.race_clock {
                        RaceClockFile::Runs => RaceClockOnPause::Runs,
                        RaceClockFile::Stops => RaceClockOnPause::Stops,
                    },
                },
                fuel,
                tires,
                rain,
                driving_style,
            },
        })
    }

    /// The rules for practice under this profile.
    pub fn practice_rules(&self) -> PracticeRules {
        PracticeRules {
            driving_style: self.rules.driving_style.clone(),
            ranking: self.practice.ranking,
            end: self.practice.end,
            pause: self.rules.pause,
            fuel: self.rules.fuel.clone(),
            tires: self.rules.tires.clone(),
            rain: self.rules.rain.clone(),
        }
    }

    /// The rules for qualifying under this profile; who drives comes from
    /// [`QualifyingSettings::style`] and the lanes.
    pub fn qualifying_rules(&self) -> QualifyingRules {
        QualifyingRules {
            length: self.qualifying.length,
            pause: self.rules.pause,
        }
    }

    /// The rules of a race with more drivers than lanes, if the profile
    /// drives one in heats.
    pub fn meeting_rules(&self) -> Option<MeetingRules> {
        self.meeting.map(|format| MeetingRules {
            race: self.rules.clone(),
            format,
        })
    }

    /// The profile as a JSON file.
    pub fn to_json(&self) -> String {
        let rules = &self.rules;
        write(&RaceFile {
            format: RACE_FORMAT.to_owned(),
            version: RACE_FORMAT_VERSION,
            name: self.name.clone(),
            mode: match rules.mode {
                RaceMode::Laps(laps) => ModeFile::Laps { laps },
                RaceMode::Time(duration) => ModeFile::Time {
                    duration_s: duration.as_secs_f64(),
                },
            },
            finish: match rules.finish_rule {
                FinishRule::EachDriver => FinishFile::EachDriver,
                FinishRule::AfterLeader => FinishFile::AfterLeader,
            },
            pause: PauseFile {
                running_lap: match rules.pause.running_lap {
                    RunningLapOnPause::Continue => RunningLapFile::Continue,
                    RunningLapOnPause::Restart => RunningLapFile::Restart,
                },
                race_clock: match rules.pause.race_clock {
                    RaceClockOnPause::Runs => RaceClockFile::Runs,
                    RaceClockOnPause::Stops => RaceClockFile::Stops,
                },
            },
            practice: PracticeFile {
                ranking: match self.practice.ranking {
                    PracticeRanking::BestLap => RankingFile::BestLap,
                    PracticeRanking::Laps => RankingFile::Laps,
                },
                time_limit_s: match self.practice.end {
                    PracticeEnd::Open => None,
                    PracticeEnd::TimeLimit(limit) => Some(limit.as_secs_f64()),
                },
            },
            qualifying: QualifyingFile {
                length: match self.qualifying.length {
                    QualifyingLength::Laps(laps) => ModeFile::Laps { laps },
                    QualifyingLength::Time(duration) => ModeFile::Time {
                        duration_s: duration.as_secs_f64(),
                    },
                },
                format: match self.qualifying.style {
                    QualifyingStyle::Simultaneous => StyleFile::Simultaneous,
                    QualifyingStyle::OneAtATime { .. } => StyleFile::OneAtATime,
                },
                lane: match self.qualifying.style {
                    QualifyingStyle::Simultaneous => None,
                    QualifyingStyle::OneAtATime { lane } => Some(lane + 1),
                },
            },
            meeting: self.meeting.map(MeetingFormatFile::from),
            fuel: rules.fuel.clone().map(fuel_file),
            tires: rules.tires.clone().map(tires_file),
            rain: rules.rain.clone().map(rain_file),
            driving_style: rules.driving_style.clone().map(driving_style_file),
            start_lights: self.start_lights.map(|lights| StartLightsFile {
                race: OccasionFile::of(lights.race),
                qualifying: OccasionFile::of(lights.qualifying),
                resume: OccasionFile::of(lights.resume),
                power: lights.power,
                false_start: lights.false_start,
                roll_out_s: lights.roll_out.as_secs_f64(),
            }),
            penalties: penalties_file(rules.stop_and_go, &self.penalties),
            scale: self.scale,
            pit_stops: pit_stops_file(self.pit_stops),
            driver_changes: driver_changes_file(self.driver_changes),
            lane_off_at_finish: self.lane_off_at_finish.map(|delay| LaneOffFile {
                delay_s: delay.as_secs_f64(),
            }),
            sensor_bounce_notice: self.sensor_bounce_notice,
            ranking: match rules.ranking {
                Ranking::Distance => RaceRankingFile::Distance,
                Ranking::Consistency => RaceRankingFile::Consistency,
            },
            knockout: rules.knockout.map(knockout_file),
            pursuit: self.pursuit.map(|rules| PursuitFile {
                order: match rules.order {
                    PursuitOrder::Pursuit => PursuitOrderFile::Pursuit,
                    PursuitOrder::Handicap => PursuitOrderFile::Handicap,
                },
                max_gap_s: rules.max_gap.as_secs_f64(),
            }),
        })
    }
}

// --- The file layout -------------------------------------------------------

/// The fields every profile file starts with.
#[derive(Deserialize)]
struct Header {
    format: String,
    version: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrackFile {
    format: String,
    version: u32,
    name: String,
    grid: Grid,
    devices: Vec<DeviceFile>,
    lanes: Vec<LaneFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    chaos_buttons: Vec<ChaosInput>,
    /// Left out with the default rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sensor_bounce: Option<SensorBounceFile>,
    /// The logo, only in exported files; never `null`.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    logo: Option<RosterPhoto>,
}

/// When a lane's sensor counts as bouncing: more than `rejections` passes
/// rejected as too soon within `laps` laps.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SensorBounceFile {
    #[serde(default = "default_bounce_rejections")]
    rejections: u32,
    #[serde(default = "default_bounce_laps")]
    laps: u32,
}

fn default_bounce_rejections() -> u32 {
    BounceRule::default().rejections
}

fn default_bounce_laps() -> u32 {
    BounceRule::default().laps
}

impl SensorBounceFile {
    fn rule(self) -> Result<BounceRule, ProfileError> {
        if self.rejections > MAX_SENSOR_BOUNCE {
            return Err(invalid(format!(
                "sensor_bounce: rejections must be from 0 to {MAX_SENSOR_BOUNCE}"
            )));
        }
        if !(1..=MAX_SENSOR_BOUNCE).contains(&self.laps) {
            return Err(invalid(format!(
                "sensor_bounce: laps must be from 1 to {MAX_SENSOR_BOUNCE}"
            )));
        }
        Ok(BounceRule {
            rejections: self.rejections,
            laps: self.laps,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeviceFile {
    id: DeviceId,
    name: String,
    /// Missing: not the main device.
    #[serde(default, skip_serializing_if = "is_false")]
    main: bool,
    /// Missing: pause.
    #[serde(default, skip_serializing_if = "OnFailure::is_pause")]
    on_failure: OnFailure,
    connection: ControllerFile,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    start_lights: Vec<StartLightFile>,
}

impl DeviceFile {
    fn of(device: &DeviceProfile) -> DeviceFile {
        DeviceFile {
            id: device.id,
            name: device.name.clone(),
            main: device.main,
            on_failure: device.on_failure,
            connection: ControllerFile::of(&device.connection),
            start_lights: device.start_lights.iter().map(StartLightFile::of).collect(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum StartLightFile {
    Outputs {
        /// Missing: a five-light start light, so files from before the types
        /// are written as they were.
        #[serde(rename = "type", default, skip_serializing_if = "LightTypeFile::is_f1")]
        light_type: LightTypeFile,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        red: Vec<LampOutput>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        green: Option<LampOutput>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        yellow: Option<LampOutput>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ambers: Vec<LampOutput>,
        /// Missing: it blinks.
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        yellow_blinks: bool,
    },
    Leds {
        /// Missing: a five-light start light.
        #[serde(rename = "type", default, skip_serializing_if = "LightTypeFile::is_f1")]
        light_type: LightTypeFile,
        shape: LedShape,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        red: Vec<Vec<u16>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        green: Vec<u16>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        yellow: Vec<u16>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ambers: Vec<Vec<u16>>,
        /// Missing: it blinks.
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        yellow_blinks: bool,
        /// Missing: [`LED_BRIGHTNESS`].
        #[serde(default = "led_brightness")]
        brightness: u8,
    },
}

fn led_brightness() -> u8 {
    LED_BRIGHTNESS
}

/// [`LightType`] in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum LightTypeFile {
    #[default]
    F1,
    TrafficLight,
    DragTree,
}

impl LightTypeFile {
    fn is_f1(&self) -> bool {
        *self == LightTypeFile::F1
    }

    fn of(light_type: LightType) -> LightTypeFile {
        match light_type {
            LightType::F1 => LightTypeFile::F1,
            LightType::TrafficLight => LightTypeFile::TrafficLight,
            LightType::DragTree => LightTypeFile::DragTree,
        }
    }

    fn light_type(self) -> LightType {
        match self {
            LightTypeFile::F1 => LightType::F1,
            LightTypeFile::TrafficLight => LightType::TrafficLight,
            LightTypeFile::DragTree => LightType::DragTree,
        }
    }
}

impl StartLightFile {
    fn light(self) -> StartLight {
        match self {
            StartLightFile::Outputs {
                light_type,
                red,
                green,
                yellow,
                ambers,
                yellow_blinks,
            } => StartLight::Outputs {
                light_type: light_type.light_type(),
                red,
                green,
                yellow,
                ambers,
                yellow_blinks,
            },
            StartLightFile::Leds {
                light_type,
                shape,
                red,
                green,
                yellow,
                ambers,
                yellow_blinks,
                brightness,
            } => StartLight::Leds(LedLight {
                light_type: light_type.light_type(),
                shape,
                red,
                green,
                yellow,
                ambers,
                yellow_blinks,
                brightness,
            }),
        }
    }

    fn of(light: &StartLight) -> StartLightFile {
        match light {
            StartLight::Outputs {
                light_type,
                red,
                green,
                yellow,
                ambers,
                yellow_blinks,
            } => StartLightFile::Outputs {
                light_type: LightTypeFile::of(*light_type),
                red: red.clone(),
                green: *green,
                yellow: *yellow,
                ambers: ambers.clone(),
                yellow_blinks: *yellow_blinks,
            },
            StartLight::Leds(light) => StartLightFile::Leds {
                light_type: LightTypeFile::of(light.light_type),
                shape: light.shape,
                red: light.red.clone(),
                green: light.green.clone(),
                yellow: light.yellow.clone(),
                ambers: light.ambers.clone(),
                yellow_blinks: light.yellow_blinks,
                brightness: light.brightness,
            },
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ControllerFile {
    Simulator {
        /// Missing: it switches a relay per lane.
        #[serde(default, skip_serializing_if = "is_false")]
        halts: bool,
        /// Missing: the service times the start lights.
        #[serde(default, skip_serializing_if = "is_false")]
        own_start_lights: bool,
    },
    #[serde(rename = "legacy_arduino_due")]
    LegacyDue {
        port: String,
    },
    LegacyUsbBox {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        box_number: Option<u8>,
    },
    OsrpSerial {
        port: String,
        /// Taken and ignored (see [`ignored_watchdog`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        watchdog_s: Option<f64>,
    },
    OsrpTcp {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        uid: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        watchdog_s: Option<f64>,
    },
    OsrpBle {
        uid: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        watchdog_s: Option<f64>,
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
}

impl ControllerFile {
    /// The section to write for `choice`, leaving out what is the default.
    fn of(choice: &ControllerChoice) -> ControllerFile {
        match choice {
            ControllerChoice::Simulator(options) => ControllerFile::Simulator {
                halts: options.halts,
                own_start_lights: options.own_start_lights,
            },
            ControllerChoice::LegacyDue { port } => {
                ControllerFile::LegacyDue { port: port.clone() }
            }
            ControllerChoice::LegacyUsbBox { box_number } => ControllerFile::LegacyUsbBox {
                box_number: *box_number,
            },
            ControllerChoice::OsrpSerial { port } => ControllerFile::OsrpSerial {
                port: port.clone(),
                watchdog_s: None,
            },
            ControllerChoice::OsrpTcp {
                target: OsrpTarget::Address { host, port },
            } => ControllerFile::OsrpTcp {
                host: Some(host.clone()),
                port: (*port != OSRP_TCP_PORT).then_some(*port),
                uid: None,
                watchdog_s: None,
            },
            ControllerChoice::OsrpTcp {
                target: OsrpTarget::Uid(uid),
            } => ControllerFile::OsrpTcp {
                host: None,
                port: None,
                uid: Some(uid.clone()),
                watchdog_s: None,
            },
            ControllerChoice::OsrpBle { uid } => ControllerFile::OsrpBle {
                uid: uid.clone(),
                watchdog_s: None,
            },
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
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LaneFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    color: String,
    min_lap_s: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    length_cm: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sensor: Option<InputPin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    power: Option<OutputPin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chaos_button: Option<ChaosInput>,
    /// Missing: at start/finish.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refuel: Option<RefuelPointFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    timing_points: Vec<TimingPointFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    speed_trap: Option<SpeedTrapFile>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TimingPointFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sensor: Option<InputPin>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum SpeedTrapFile {
    Sensors {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entry: Option<InputPin>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit: Option<InputPin>,
        distance_cm: u32,
    },
    Sector {
        sector: usize,
        length_cm: u32,
    },
}

impl SpeedTrapFile {
    fn trap(self) -> SpeedTrap {
        match self {
            SpeedTrapFile::Sensors {
                entry,
                exit,
                distance_cm,
            } => SpeedTrap::Sensors {
                entry,
                exit,
                distance_cm,
            },
            SpeedTrapFile::Sector { sector, length_cm } => SpeedTrap::Sector { sector, length_cm },
        }
    }

    fn of(trap: SpeedTrap) -> SpeedTrapFile {
        match trap {
            SpeedTrap::Sensors {
                entry,
                exit,
                distance_cm,
            } => SpeedTrapFile::Sensors {
                entry,
                exit,
                distance_cm,
            },
            SpeedTrap::Sector { sector, length_cm } => SpeedTrapFile::Sector { sector, length_cm },
        }
    }
}

/// Checks a lane's timing points and speed trap apart from their inputs.
fn check_timing(number: usize, lane: LaneProfile) -> Result<LaneProfile, ProfileError> {
    if lane.timing_points.len() > MAX_TIMING_POINTS {
        return Err(invalid(format!(
            "lane {number}: at most {MAX_TIMING_POINTS} timing points"
        )));
    }
    match lane.speed_trap {
        Some(SpeedTrap::Sensors { distance_cm: 0, .. }) => Err(invalid(format!(
            "lane {number}: speed_trap: distance_cm must be at least 1"
        ))),
        Some(SpeedTrap::Sector { length_cm: 0, .. }) => Err(invalid(format!(
            "lane {number}: speed_trap: length_cm must be at least 1"
        ))),
        Some(SpeedTrap::Sector { sector, .. })
            if lane.timing_points.is_empty()
                || sector == 0
                || sector > lane.timing_points.len() + 1 =>
        {
            Err(invalid(format!(
                "lane {number}: speed_trap: sector must be one of the lane's sectors (1 to the number of timing points + 1), and the lane needs timing points"
            )))
        }
        _ => Ok(lane),
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum RefuelPointFile {
    StartFinish {},
    Sensor {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sensor: Option<InputPin>,
    },
    Zone {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entry: Option<InputPin>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit: Option<InputPin>,
    },
    None {},
}

impl RefuelPointFile {
    fn refuel(self) -> LaneRefuel {
        match self {
            RefuelPointFile::StartFinish {} => LaneRefuel::StartFinish,
            RefuelPointFile::Sensor { sensor } => LaneRefuel::Sensor { sensor },
            RefuelPointFile::Zone { entry, exit } => LaneRefuel::Zone { entry, exit },
            RefuelPointFile::None {} => LaneRefuel::Nowhere,
        }
    }

    /// The section to write; none for the default, start/finish.
    fn of(refuel: LaneRefuel) -> Option<RefuelPointFile> {
        match refuel {
            LaneRefuel::StartFinish => None,
            LaneRefuel::Sensor { sensor } => Some(RefuelPointFile::Sensor { sensor }),
            LaneRefuel::Zone { entry, exit } => Some(RefuelPointFile::Zone { entry, exit }),
            LaneRefuel::Nowhere => Some(RefuelPointFile::None {}),
        }
    }
}

/// Reads and checks the devices: their number, ids and names, exactly one
/// main device with a clock, at most one simulator, no two with the same
/// connection, and their start lights.
fn check_devices(files: Vec<DeviceFile>) -> Result<Vec<DeviceProfile>, ProfileError> {
    if files.is_empty() || files.len() > MAX_DEVICES {
        return Err(invalid(format!(
            "a track has 1 to {MAX_DEVICES} devices, not {}",
            files.len()
        )));
    }
    let mut devices: Vec<DeviceProfile> = Vec::with_capacity(files.len());
    for file in files {
        let id = file.id;
        let name = required_name(&file.name)
            .map_err(|_| invalid(format!("device \"{id}\": name must not be empty")))?;
        if devices.iter().any(|device| device.id == id) {
            return Err(invalid(format!("device id \"{id}\" is used twice")));
        }
        if devices
            .iter()
            .any(|device| device.name.to_lowercase() == name.to_lowercase())
        {
            return Err(invalid(format!("device name \"{name}\" is used twice")));
        }
        let connection = ControllerChoice::try_from(file.connection)
            .map_err(|message| invalid(format!("device \"{id}\": {message}")))?;
        let start_lights: Vec<StartLight> = file
            .start_lights
            .into_iter()
            .map(StartLightFile::light)
            .collect();
        if connection.is_led_light() && !matches!(start_lights[..], [StartLight::Leds(_)]) {
            return Err(invalid(format!(
                "device \"{id}\": an LED light has exactly one start light, of LEDs"
            )));
        }
        for (index, light) in start_lights.iter().enumerate() {
            let number = index + 1;
            let (light_type, red, yellow, ambers) = match light {
                StartLight::Outputs {
                    light_type,
                    red,
                    yellow,
                    ambers,
                    ..
                } => (*light_type, red, yellow, ambers),
                StartLight::Leds(_) if !connection.is_led_light() => {
                    return Err(invalid(format!(
                        "device \"{id}\": start light {number} is of LEDs, which only an LED \
                         light has"
                    )));
                }
                StartLight::Leds(light) => {
                    light.check().map_err(|message| {
                        invalid(format!("device \"{id}\": the start light {message}"))
                    })?;
                    continue;
                }
            };
            check_lamps(light_type, red.len(), yellow.is_some(), ambers.len()).map_err(
                |message| invalid(format!("device \"{id}\": start light {number} {message}")),
            )?;
            if light.outputs().is_empty() {
                return Err(invalid(format!(
                    "device \"{id}\": start light {number} needs at least one light"
                )));
            }
        }
        devices.push(DeviceProfile {
            id,
            name,
            main: file.main,
            on_failure: file.on_failure,
            connection,
            start_lights,
        });
    }
    let mains: Vec<&DeviceProfile> = devices.iter().filter(|device| device.main).collect();
    let [main] = mains[..] else {
        return Err(invalid(format!(
            "exactly one device is the main device, not {}",
            mains.len()
        )));
    };
    if !main.connection.has_clock() {
        return Err(invalid(format!(
            "device \"{}\" has no clock and cannot be the main device",
            main.id
        )));
    }
    let simulators = devices
        .iter()
        .filter(|device| !device.connection.is_hardware())
        .count();
    if simulators > 1 {
        return Err(invalid(format!(
            "a track has at most one simulator, not {simulators}"
        )));
    }
    for (index, device) in devices.iter().enumerate() {
        let shares = devices[..index]
            .iter()
            .find(|other| same_connection(&other.connection, &device.connection));
        if let Some(other) = shares {
            return Err(invalid(format!(
                "devices \"{}\" and \"{}\" have the same connection",
                other.id, device.id
            )));
        }
    }
    let lights: usize = devices.iter().map(|device| device.start_lights.len()).sum();
    if lights > MAX_START_LIGHTS {
        return Err(invalid(format!(
            "all devices together have at most {MAX_START_LIGHTS} start lights, not {lights}"
        )));
    }
    Ok(devices)
}

/// Whether two connections reach the same device, so that no two devices
/// of a track may have them: the same serial port (named as
/// [`same_serial_port`] compares), the same USB box number or two USB
/// boxes without one, the same OSRP uid (over TCP or Bluetooth LE) or the
/// same TCP host and port, or both the Raspberry Pi's own pins. Two
/// simulators are refused on their own.
fn same_connection(a: &ControllerChoice, b: &ControllerChoice) -> bool {
    use ControllerChoice::*;
    fn port(choice: &ControllerChoice) -> Option<&str> {
        match choice {
            LegacyDue { port } | OsrpSerial { port, .. } | Adalight { port, .. } => Some(port),
            _ => None,
        }
    }
    fn uid(choice: &ControllerChoice) -> Option<&str> {
        match choice {
            OsrpTcp {
                target: OsrpTarget::Uid(uid),
                ..
            }
            | OsrpBle { uid, .. } => Some(uid),
            _ => None,
        }
    }
    if let (Some(a), Some(b)) = (port(a), port(b)) {
        return same_serial_port(a, b);
    }
    if let (Some(a), Some(b)) = (uid(a), uid(b)) {
        return a.eq_ignore_ascii_case(b);
    }
    match (a, b) {
        (LegacyUsbBox { box_number: a }, LegacyUsbBox { box_number: b }) => a == b,
        (RpiGpio, RpiGpio) => true,
        (
            OsrpTcp {
                target: OsrpTarget::Address { host: a, port: p },
                ..
            },
            OsrpTcp {
                target: OsrpTarget::Address { host: b, port: q },
                ..
            },
        ) => p == q && a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

/// Whether two serial port names name the same port, as far as the names
/// tell: the same name, a COM port in any case and with or without `\\.\`
/// before it, or macOS's `/dev/tty.X` and `/dev/cu.X`. Links such as
/// `/dev/serial/by-id/…` are not resolved, as a profile is read without
/// touching the ports.
fn same_serial_port(a: &str, b: &str) -> bool {
    fn plain(name: &str) -> String {
        let name = name.trim();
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
    plain(a) == plain(b)
}

/// Checks that every input and output is on a device of the track, in that
/// device's range and used once, and that a main device other than the
/// simulator has a sensor on every lane and the inputs of every refuel
/// point, timing point and speed trap, and that only devices that pause
/// the race when they fail switch lane power.
fn check_wiring(
    lanes: &[LaneProfile],
    chaos_buttons: &[ChaosInput],
    devices: &[DeviceProfile],
) -> Result<(), ProfileError> {
    let main = devices
        .iter()
        .find(|device| device.main)
        .expect("checked before");
    let real = main.connection.is_hardware();
    if !real && lanes.len() > SIMULATOR_LANES {
        return Err(invalid(format!(
            "the simulator has at most {SIMULATOR_LANES} lanes, not {}",
            lanes.len()
        )));
    }
    let device = |id: DeviceId, what: &str| {
        devices
            .iter()
            .find(|device| device.id == id)
            .ok_or_else(|| invalid(format!("{what}: there is no device \"{id}\"")))
    };
    let mut inputs: Vec<(DeviceId, u8)> = Vec::new();
    let mut outputs: Vec<(DeviceId, u8)> = Vec::new();
    let mut use_input = |pin: InputPin, what: &str| {
        let range = device(pin.device, what)?.connection.inputs();
        if range.is_empty() {
            return Err(invalid(format!(
                "{what}: device \"{}\" has no inputs",
                pin.device
            )));
        }
        if !range.contains(&pin.input) {
            return Err(invalid(format!(
                "{what}: inputs of device \"{}\" are {} to {}",
                pin.device,
                range.start(),
                range.end()
            )));
        }
        if inputs.contains(&(pin.device, pin.input)) {
            return Err(invalid(format!(
                "input {} of device \"{}\" is used twice",
                pin.input, pin.device
            )));
        }
        inputs.push((pin.device, pin.input));
        Ok(())
    };
    let mut use_output = |id: DeviceId, output: u8, what: &str| {
        let range = device(id, what)?.connection.outputs();
        if range.is_empty() {
            return Err(invalid(format!("{what}: device \"{id}\" has no outputs")));
        }
        if !range.contains(&output) {
            return Err(invalid(format!(
                "{what}: outputs of device \"{id}\" are {} to {}",
                range.start(),
                range.end()
            )));
        }
        if outputs.contains(&(id, output)) {
            return Err(invalid(format!(
                "output {output} of device \"{id}\" is used twice"
            )));
        }
        outputs.push((id, output));
        Ok(())
    };
    for (index, lane) in lanes.iter().enumerate() {
        let number = index + 1;
        if lane.sensor.is_none() && real {
            return Err(invalid(format!(
                "lane {number}: needs a sensor, as the main device is not the simulator"
            )));
        }
        let chaos = lane.chaos_button.map(|button| button.pin());
        for pin in [lane.sensor, chaos].into_iter().flatten() {
            use_input(pin, &format!("lane {number}"))?;
        }
        let timing = lane
            .timing_points
            .iter()
            .map(|point| ("timing point sensor", point.sensor));
        let trap = lane.speed_trap.into_iter().flat_map(SpeedTrap::inputs);
        for (what, pin) in lane.refuel.inputs().into_iter().chain(timing).chain(trap) {
            match pin {
                Some(pin) => use_input(pin, &format!("lane {number}"))?,
                None if real => {
                    return Err(invalid(format!(
                        "lane {number}: needs the {what}, as the main device is not the simulator"
                    )));
                }
                None => {}
            }
        }
        if let Some(pin) = lane.power {
            use_output(pin.device, pin.output, &format!("lane {number}: power"))?;
        }
        // A device times both sensors of a pair on its own clock.
        let trap = match lane.speed_trap {
            Some(SpeedTrap::Sensors { entry, exit, .. }) => Some(("speed_trap", entry, exit)),
            _ => None,
        };
        let zone = match lane.refuel {
            LaneRefuel::Zone { entry, exit } => Some(("refuel", entry, exit)),
            _ => None,
        };
        for (what, entry, exit) in [trap, zone].into_iter().flatten() {
            if let (Some(entry), Some(exit)) = (entry, exit)
                && entry.device != exit.device
            {
                return Err(invalid(format!(
                    "lane {number}: {what}: entry and exit must be on one device"
                )));
            }
        }
    }
    for button in chaos_buttons {
        use_input(button.pin(), "chaos_buttons")?;
    }
    for device in devices {
        for light in &device.start_lights {
            for (what, lamp) in light.outputs() {
                use_output(device.id, lamp.output, what)?;
            }
        }
    }
    // Where input n and output n are the same pin, whatever the device
    // itself would say about it (an OSRP device is asked when connecting).
    for device in devices {
        let both = |(id, pin): &&(DeviceId, u8)| *id == device.id && inputs.contains(&(*id, *pin));
        if device.connection == ControllerChoice::RpiGpio
            && let Some((id, pin)) = outputs.iter().find(both)
        {
            return Err(invalid(format!(
                "pin {pin} of device \"{id}\" is used as an input and an output"
            )));
        }
    }
    for lane in lanes {
        let Some(power) = lane.power else { continue };
        let device = device(power.device, "power")?;
        if !device.main && device.on_failure != OnFailure::Pause {
            return Err(invalid(format!(
                "device \"{}\" switches lane power and must pause the race when it fails \
                 (on_failure: pause)",
                device.id
            )));
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RaceFile {
    format: String,
    version: u32,
    name: String,
    mode: ModeFile,
    finish: FinishFile,
    pause: PauseFile,
    #[serde(default)]
    practice: PracticeFile,
    #[serde(default)]
    qualifying: QualifyingFile,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    meeting: Option<MeetingFormatFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fuel: Option<FuelFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tires: Option<TiresFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rain: Option<RainFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    driving_style: Option<DrivingStyleFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start_lights: Option<StartLightsFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    penalties: Option<PenaltiesFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scale: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pit_stops: Option<PitStopsFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    driver_changes: Option<DriverChangesFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lane_off_at_finish: Option<LaneOffFile>,
    /// Written only when off.
    #[serde(default = "on", skip_serializing_if = "is_on")]
    sensor_bounce_notice: bool,
    /// Written only for a consistency race.
    #[serde(default, skip_serializing_if = "RaceRankingFile::is_distance")]
    ranking: RaceRankingFile,
    /// Left out for a race to its goal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    knockout: Option<KnockoutFile>,
    /// Left out while everyone starts together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pursuit: Option<PursuitFile>,
}

/// A pursuit start: who starts first and the largest gap.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PursuitFile {
    order: PursuitOrderFile,
    #[serde(default = "default_pursuit_max_gap_s")]
    max_gap_s: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PursuitOrderFile {
    Pursuit,
    Handicap,
}

fn default_pursuit_max_gap_s() -> f64 {
    30.0
}

/// The rules of a pursuit start from its section, checked against the rest
/// of the profile: only a lap race of one run, ranked by distance, without
/// knock-outs.
fn pursuit_rules(
    file: PursuitFile,
    mode: RaceMode,
    meeting: Option<&MeetingFormat>,
    ranking: Ranking,
    knockout: Option<KnockoutRules>,
) -> Result<PursuitRules, ProfileError> {
    let max_gap = positive_seconds(file.max_gap_s)
        .filter(|_| file.max_gap_s <= MAX_PURSUIT_GAP_S)
        .ok_or_else(|| {
            invalid(format!(
                "pursuit: max_gap_s must be above 0 and at most {MAX_PURSUIT_GAP_S}"
            ))
        })?;
    if !matches!(mode, RaceMode::Laps(_)) {
        return Err(invalid("pursuit: only a lap race starts in pursuit"));
    }
    if meeting.is_some() {
        return Err(invalid(
            "pursuit: a pursuit race is one run; it cannot be driven in heats",
        ));
    }
    if knockout.is_some() {
        return Err(invalid("pursuit: a knock-out race cannot start in pursuit"));
    }
    if ranking != Ranking::Distance {
        return Err(invalid(
            "pursuit: a consistency race cannot start in pursuit",
        ));
    }
    Ok(PursuitRules {
        order: match file.order {
            PursuitOrderFile::Pursuit => PursuitOrder::Pursuit,
            PursuitOrderFile::Handicap => PursuitOrder::Handicap,
        },
        max_gap,
    })
}

/// A knock-out race: how long each section lasts and when the driver in
/// danger is warned.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KnockoutFile {
    every: ModeFile,
    #[serde(default = "default_knockout_warn_laps")]
    warn_laps: usize,
    #[serde(default = "default_knockout_warn_s")]
    warn_s: f64,
}

fn default_knockout_warn_laps() -> usize {
    KnockoutRules::WARN_LAPS
}

fn default_knockout_warn_s() -> f64 {
    KnockoutRules::WARN_TIME.as_secs_f64()
}

/// The rules of a knock-out race from its section, checked against the
/// rest of the profile.
fn knockout_rules(
    file: KnockoutFile,
    meeting: Option<&MeetingFormat>,
    ranking: Ranking,
) -> Result<KnockoutRules, ProfileError> {
    let every = match file.every {
        ModeFile::Laps { laps: 0 } => {
            return Err(invalid("knockout: laps must be at least 1"));
        }
        ModeFile::Laps { laps } => KnockoutInterval::Laps(laps),
        ModeFile::Time { duration_s } => KnockoutInterval::Time(
            positive_seconds(duration_s)
                .ok_or_else(|| invalid("knockout: duration_s must be above 0"))?,
        ),
    };
    let warn_time = seconds_or_zero(file.warn_s)
        .ok_or_else(|| invalid("knockout: warn_s must not be below 0"))?;
    match meeting {
        None
        | Some(MeetingFormat::HeatsAndFinal {
            final_rotation: None,
            ..
        }) => {}
        Some(_) => {
            return Err(invalid(
                "knockout: only a race of one heat or a final of one heat knocks out",
            ));
        }
    }
    if ranking != Ranking::Distance {
        return Err(invalid("knockout: a knock-out race is placed by going out"));
    }
    Ok(KnockoutRules {
        every,
        warn_laps: file.warn_laps,
        warn_time,
    })
}

fn knockout_file(rules: KnockoutRules) -> KnockoutFile {
    KnockoutFile {
        every: match rules.every {
            KnockoutInterval::Laps(laps) => ModeFile::Laps { laps },
            KnockoutInterval::Time(duration) => ModeFile::Time {
                duration_s: duration.as_secs_f64(),
            },
        },
        warn_laps: rules.warn_laps,
        warn_s: rules.warn_time.as_secs_f64(),
    }
}

/// What places the drivers of a race.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RaceRankingFile {
    #[default]
    Distance,
    Consistency,
}

impl RaceRankingFile {
    fn is_distance(&self) -> bool {
        *self == RaceRankingFile::Distance
    }
}

fn on() -> bool {
    true
}

fn is_on(value: &bool) -> bool {
    *value
}

/// Switching a lane off once its driver finished; left out while the lanes
/// keep their power.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LaneOffFile {
    #[serde(default = "default_lane_off_delay_s")]
    delay_s: f64,
}

fn default_lane_off_delay_s() -> f64 {
    2.0
}

/// The delay of [`RaceProfile::lane_off_at_finish`], rounded to
/// milliseconds; 0 is at once.
fn lane_off_delay(seconds: f64) -> Result<Duration, ProfileError> {
    if !(0.0..=MAX_LANE_OFF_DELAY_S).contains(&seconds) {
        return Err(invalid(format!(
            "lane_off_at_finish: delay_s must be from 0 to {MAX_LANE_OFF_DELAY_S}"
        )));
    }
    Ok(Duration::from_millis((seconds * 1_000.0).round() as u64))
}

/// Driver changes of teams; left out while nothing is set.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DriverChangesFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plan: Option<ChangePlanFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    procedure: Option<ProcedureFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min_changes: Option<MinChangesFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_stint: Option<MaxStintFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min_share: Option<MinShareFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ProcedureFile {
    OnTrack {},
    Pit {},
    PowerOff { off_s: f64 },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MinChangesFile {
    changes: u32,
    then: BreachFile,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MaxStintFile {
    stint_s: f64,
    then: BreachFile,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MinShareFile {
    percent: u32,
    then: BreachFile,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum BreachFile {
    Warn {},
    Penalty { penalty: PenaltyFile },
}

fn breach(file: BreachFile, what: &str) -> Result<RuleBreach, ProfileError> {
    Ok(match file {
        BreachFile::Warn {} => RuleBreach::Warn,
        BreachFile::Penalty { penalty: file } => RuleBreach::Penalty(penalty(file, what)?),
    })
}

fn breach_file(then: RuleBreach) -> BreachFile {
    match then {
        RuleBreach::Warn => BreachFile::Warn {},
        RuleBreach::Penalty(penalty) => BreachFile::Penalty {
            penalty: penalty_file(penalty),
        },
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangePlanFile {
    every_s: f64,
    #[serde(default = "default_change_warning_s")]
    warn_s: f64,
}

fn default_change_warning_s() -> f64 {
    60.0
}

fn driver_change_settings(
    file: Option<DriverChangesFile>,
) -> Result<DriverChangeSettings, ProfileError> {
    let Some(file) = file else {
        return Ok(DriverChangeSettings::default());
    };
    let plan = file
        .plan
        .map(|plan| {
            let every = positive_seconds(plan.every_s)
                .ok_or_else(|| invalid("driver_changes: plan: every_s must be above 0"))?;
            let warn = if plan.warn_s == 0.0 {
                Duration::ZERO
            } else {
                positive_seconds(plan.warn_s)
                    .ok_or_else(|| invalid("driver_changes: plan: warn_s must not be below 0"))?
            };
            if warn >= every {
                return Err(invalid(
                    "driver_changes: plan: warn_s must be less than every_s",
                ));
            }
            Ok(ChangePlan { every, warn })
        })
        .transpose()?;
    let procedure = match file.procedure {
        None | Some(ProcedureFile::OnTrack {}) => ChangeProcedure::OnTrack,
        Some(ProcedureFile::Pit {}) => ChangeProcedure::Pit,
        Some(ProcedureFile::PowerOff { off_s }) => ChangeProcedure::PowerOff {
            off: positive_seconds(off_s)
                .ok_or_else(|| invalid("driver_changes: procedure: off_s must be above 0"))?,
        },
    };
    let min_changes = file
        .min_changes
        .map(|rule| {
            if rule.changes == 0 {
                return Err(invalid(
                    "driver_changes: min_changes: changes must be at least 1",
                ));
            }
            Ok(ChangeRule {
                limit: rule.changes,
                then: breach(rule.then, "driver_changes min_changes")?,
            })
        })
        .transpose()?;
    let max_stint = file
        .max_stint
        .map(|rule| {
            Ok(ChangeRule {
                limit: positive_seconds(rule.stint_s)
                    .ok_or_else(|| invalid("driver_changes: max_stint: stint_s must be above 0"))?,
                then: breach(rule.then, "driver_changes max_stint")?,
            })
        })
        .transpose()?;
    let min_share = file
        .min_share
        .map(|rule| {
            if !(1..=100).contains(&rule.percent) {
                return Err(invalid(
                    "driver_changes: min_share: percent must be from 1 to 100",
                ));
            }
            Ok(ChangeRule {
                limit: rule.percent,
                then: breach(rule.then, "driver_changes min_share")?,
            })
        })
        .transpose()?;
    Ok(DriverChangeSettings {
        plan,
        procedure,
        min_changes,
        max_stint,
        min_share,
    })
}

/// `None` when nothing is set, so the section is left out.
fn driver_changes_file(settings: DriverChangeSettings) -> Option<DriverChangesFile> {
    (settings != DriverChangeSettings::default()).then(|| DriverChangesFile {
        plan: settings.plan.map(|plan| ChangePlanFile {
            every_s: plan.every.as_secs_f64(),
            warn_s: plan.warn.as_secs_f64(),
        }),
        procedure: match settings.procedure {
            ChangeProcedure::OnTrack => None,
            ChangeProcedure::Pit => Some(ProcedureFile::Pit {}),
            ChangeProcedure::PowerOff { off } => Some(ProcedureFile::PowerOff {
                off_s: off.as_secs_f64(),
            }),
        },
        min_changes: settings.min_changes.map(|rule| MinChangesFile {
            changes: rule.limit,
            then: breach_file(rule.then),
        }),
        max_stint: settings.max_stint.map(|rule| MaxStintFile {
            stint_s: rule.limit.as_secs_f64(),
            then: breach_file(rule.then),
        }),
        min_share: settings.min_share.map(|rule| MinShareFile {
            percent: rule.limit,
            then: breach_file(rule.then),
        }),
    })
}

/// Pit stops: what counts, and the limits of a race; left out while all
/// is the default.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PitStopsFile {
    #[serde(default = "default_min_stand")]
    min_stand_s: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max: Option<PitLimitFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min: Option<PitMinimumFile>,
}

fn default_min_stand() -> f64 {
    PitStopSettings::default().min_stand.as_secs_f64()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PitLimitFile {
    stops: u32,
    then: PitExcessFile,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum PitExcessFile {
    NoRefuel {},
    Penalty { penalty: PenaltyFile },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PitMinimumFile {
    stops: u32,
    penalty: PenaltyFile,
}

fn pit_stop_settings(file: Option<PitStopsFile>) -> Result<PitStopSettings, ProfileError> {
    let Some(file) = file else {
        return Ok(PitStopSettings::default());
    };
    let min_stand = positive_seconds(file.min_stand_s)
        .ok_or_else(|| invalid("pit_stops: min_stand_s must be above 0"))?;
    let max = file
        .max
        .map(|max| {
            if max.stops == 0 {
                return Err(invalid("pit_stops: max: stops must be at least 1"));
            }
            let then = match max.then {
                PitExcessFile::NoRefuel {} => PitExcess::NoRefuel,
                PitExcessFile::Penalty { penalty: file } => {
                    PitExcess::Penalty(penalty(file, "pit_stops max")?)
                }
            };
            Ok(PitLimit {
                stops: max.stops,
                then,
            })
        })
        .transpose()?;
    let min = file
        .min
        .map(|min| {
            if min.stops == 0 {
                return Err(invalid("pit_stops: min: stops must be at least 1"));
            }
            Ok(PitMinimum {
                stops: min.stops,
                penalty: penalty(min.penalty, "pit_stops min")?,
            })
        })
        .transpose()?;
    if let (Some(max), Some(min)) = (max, min)
        && min.stops > max.stops
    {
        return Err(invalid("pit_stops: min: stops must not be more than max"));
    }
    Ok(PitStopSettings {
        min_stand,
        max,
        min,
    })
}

/// `None` when everything is the default, so the section is left out.
fn pit_stops_file(settings: PitStopSettings) -> Option<PitStopsFile> {
    (settings != PitStopSettings::default()).then(|| PitStopsFile {
        min_stand_s: settings.min_stand.as_secs_f64(),
        max: settings.max.map(|max| PitLimitFile {
            stops: max.stops,
            then: match max.then {
                PitExcess::NoRefuel => PitExcessFile::NoRefuel {},
                PitExcess::Penalty(penalty) => PitExcessFile::Penalty {
                    penalty: penalty_file(penalty),
                },
            },
        }),
        min: settings.min.map(|min| PitMinimumFile {
            stops: min.stops,
            penalty: penalty_file(min.penalty),
        }),
    })
}

/// Penalties: how a stop-and-go is served, the catalog, and those given
/// automatically (none unless set).
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PenaltiesFile {
    #[serde(default)]
    stop_and_go: StopAndGoFile,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    catalog: Vec<NamedPenaltyFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    false_start: Option<PenaltyFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chaos: Option<PenaltyFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StopAndGoFile {
    #[serde(default = "default_stand")]
    stand_s: f64,
    #[serde(default = "default_within_laps")]
    within_laps: usize,
    #[serde(default = "default_replacement")]
    replacement_s: f64,
}

impl Default for StopAndGoFile {
    fn default() -> Self {
        stop_and_go_file(StopAndGoRules::default())
    }
}

fn default_stand() -> f64 {
    StopAndGoRules::default().stand.as_secs_f64()
}

fn default_within_laps() -> usize {
    StopAndGoRules::default().within_laps
}

fn default_replacement() -> f64 {
    StopAndGoRules::default().replacement.as_secs_f64()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NamedPenaltyFile {
    name: String,
    penalty: PenaltyFile,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum PenaltyFile {
    Time { time_s: f64 },
    Laps { laps: usize },
    StopAndGo {},
    Disqualified {},
}

fn penalty(file: PenaltyFile, what: &str) -> Result<Penalty, ProfileError> {
    match file {
        PenaltyFile::Time { time_s } => positive_seconds(time_s)
            .map(Penalty::Time)
            .ok_or_else(|| invalid(format!("penalties: {what}: time_s must be above 0"))),
        PenaltyFile::Laps { laps: 0 } => Err(invalid(format!(
            "penalties: {what}: laps must be at least 1"
        ))),
        PenaltyFile::Laps { laps } => Ok(Penalty::Laps(laps)),
        PenaltyFile::StopAndGo {} => Ok(Penalty::StopAndGo),
        PenaltyFile::Disqualified {} => Ok(Penalty::Disqualified),
    }
}

fn penalty_file(penalty: Penalty) -> PenaltyFile {
    match penalty {
        Penalty::Time(time) => PenaltyFile::Time {
            time_s: time.as_secs_f64(),
        },
        Penalty::Laps(laps) => PenaltyFile::Laps { laps },
        Penalty::StopAndGo => PenaltyFile::StopAndGo {},
        Penalty::Disqualified => PenaltyFile::Disqualified {},
    }
}

fn penalty_settings(
    file: Option<PenaltiesFile>,
) -> Result<(StopAndGoRules, PenaltySettings), ProfileError> {
    let Some(file) = file else {
        return Ok((StopAndGoRules::default(), PenaltySettings::default()));
    };
    let stop_and_go = StopAndGoRules {
        stand: positive_seconds(file.stop_and_go.stand_s)
            .ok_or_else(|| invalid("penalties: stop_and_go: stand_s must be above 0"))?,
        within_laps: file.stop_and_go.within_laps,
        replacement: positive_seconds(file.stop_and_go.replacement_s)
            .ok_or_else(|| invalid("penalties: stop_and_go: replacement_s must be above 0"))?,
    };
    let catalog = file
        .catalog
        .into_iter()
        .map(|named| {
            let name = named.name.trim().to_owned();
            if name.is_empty() {
                return Err(invalid("penalties: catalog: every penalty needs a name"));
            }
            let penalty = penalty(named.penalty, &name)?;
            Ok(NamedPenalty { name, penalty })
        })
        .collect::<Result<_, _>>()?;
    Ok((
        stop_and_go,
        PenaltySettings {
            catalog,
            false_start: file
                .false_start
                .map(|file| penalty(file, "false_start"))
                .transpose()?,
            chaos: file.chaos.map(|file| penalty(file, "chaos")).transpose()?,
        },
    ))
}

fn stop_and_go_file(rules: StopAndGoRules) -> StopAndGoFile {
    StopAndGoFile {
        stand_s: rules.stand.as_secs_f64(),
        within_laps: rules.within_laps,
        replacement_s: rules.replacement.as_secs_f64(),
    }
}

/// `None` when everything is the default, so the section is left out.
fn penalties_file(
    stop_and_go: StopAndGoRules,
    settings: &PenaltySettings,
) -> Option<PenaltiesFile> {
    if stop_and_go == StopAndGoRules::default() && *settings == PenaltySettings::default() {
        return None;
    }
    Some(PenaltiesFile {
        stop_and_go: stop_and_go_file(stop_and_go),
        catalog: settings
            .catalog
            .iter()
            .map(|named| NamedPenaltyFile {
                name: named.name.clone(),
                penalty: penalty_file(named.penalty),
            })
            .collect(),
        false_start: settings.false_start.map(penalty_file),
        chaos: settings.chaos.map(penalty_file),
    })
}

/// Start lights; a section that is there switches them on for every occasion
/// unless it says otherwise, as five-light start lights unless it names
/// another start mode.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StartLightsFile {
    #[serde(default)]
    race: OccasionFile,
    #[serde(default)]
    qualifying: OccasionFile,
    #[serde(default)]
    resume: OccasionFile,
    #[serde(default = "yes")]
    power: bool,
    #[serde(default = "abort")]
    false_start: FalseStart,
    #[serde(default = "default_roll_out")]
    roll_out_s: f64,
}

fn default_roll_out() -> f64 {
    2.0
}

fn start_lights(file: StartLightsFile) -> Result<StartLightSettings, ProfileError> {
    let roll_out = if file.roll_out_s == 0.0 {
        Duration::ZERO
    } else {
        positive_seconds(file.roll_out_s)
            .ok_or_else(|| invalid("start_lights: roll_out_s must be 0 or more"))?
    };
    for (occasion, mode) in [("qualifying", file.qualifying), ("resume", file.resume)] {
        if mode.mode() == Some(StartMode::LeMans) {
            return Err(invalid(format!(
                "start_lights: {occasion} cannot be le_mans, a Le Mans start is only for races"
            )));
        }
    }
    Ok(StartLightSettings {
        race: file.race.mode(),
        qualifying: file.qualifying.mode(),
        resume: file.resume.mode(),
        power: file.power,
        false_start: file.false_start,
        roll_out,
    })
}

/// An occasion of [`StartLightsFile`]: `false` for no start lights, or a
/// start mode. `true` is the five-light start, as files said before there
/// were start modes, and so is a missing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(untagged)]
enum OccasionFile {
    On(bool),
    Mode(StartModeFile),
}

impl Default for OccasionFile {
    fn default() -> Self {
        OccasionFile::Mode(StartModeFile::F1)
    }
}

impl OccasionFile {
    fn of(mode: Option<StartMode>) -> OccasionFile {
        mode.map_or(OccasionFile::On(false), |mode| {
            OccasionFile::Mode(StartModeFile::of(mode))
        })
    }

    fn mode(self) -> Option<StartMode> {
        match self {
            OccasionFile::On(on) => on.then_some(StartMode::F1),
            OccasionFile::Mode(mode) => Some(mode.mode()),
        }
    }
}

/// Reads a boolean or a start mode's name, saying which names there are.
impl<'de> Deserialize<'de> for OccasionFile {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = OccasionFile;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                write!(
                    formatter,
                    "true, false or a start mode ({})",
                    START_MODES.join(", ")
                )
            }

            fn visit_bool<E: serde::de::Error>(self, on: bool) -> Result<OccasionFile, E> {
                Ok(OccasionFile::On(on))
            }

            fn visit_str<E: serde::de::Error>(self, name: &str) -> Result<OccasionFile, E> {
                StartModeFile::deserialize(serde::de::value::StrDeserializer::<E>::new(name))
                    .map(OccasionFile::Mode)
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// The names of the start modes in a file.
const START_MODES: [&str; 6] = [
    "f1",
    "traffic_light",
    "drag_sportsman",
    "drag_pro",
    "race_control",
    "le_mans",
];

/// [`StartMode`] in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StartModeFile {
    F1,
    TrafficLight,
    DragSportsman,
    DragPro,
    RaceControl,
    LeMans,
}

impl StartModeFile {
    fn of(mode: StartMode) -> StartModeFile {
        match mode {
            StartMode::F1 => StartModeFile::F1,
            StartMode::TrafficLight => StartModeFile::TrafficLight,
            StartMode::DragSportsman => StartModeFile::DragSportsman,
            StartMode::DragPro => StartModeFile::DragPro,
            StartMode::RaceControl => StartModeFile::RaceControl,
            StartMode::LeMans => StartModeFile::LeMans,
        }
    }

    fn mode(self) -> StartMode {
        match self {
            StartModeFile::F1 => StartMode::F1,
            StartModeFile::TrafficLight => StartMode::TrafficLight,
            StartModeFile::DragSportsman => StartMode::DragSportsman,
            StartModeFile::DragPro => StartMode::DragPro,
            StartModeFile::RaceControl => StartMode::RaceControl,
            StartModeFile::LeMans => StartMode::LeMans,
        }
    }
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn abort() -> FalseStart {
    FalseStart::Abort
}

/// Fuel for races and practice; amounts in percent of a full tank.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FuelFile {
    consumption_per_lap: f64,
    #[serde(default = "default_low_level")]
    low_level: f64,
    #[serde(default = "default_reminders")]
    reminders: Vec<u8>,
    #[serde(default = "default_refuel")]
    refuel: RefuelFile,
    #[serde(default = "default_refuel_delay")]
    delay_s: f64,
    #[serde(default = "default_empty_tank")]
    empty_tank: EmptyTankFile,
    /// Missing in files from before the setting; always written.
    #[serde(default = "default_carry_between_heats")]
    carry_between_heats: bool,
}

#[derive(Serialize, Deserialize)]
// Struct variants, so that unknown fields are refused for every mode.
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum RefuelFile {
    Rate { per_second: f64 },
    Amount { amount: f64 },
    Full {},
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum EmptyTankFile {
    LapsDoNotCount {},
    Penalty { penalty_s: f64 },
}

// What a file leaves out is as in the core's default rules.

fn default_low_level() -> f64 {
    FuelRules::default().low_level
}

fn default_reminders() -> Vec<u8> {
    FuelRules::default().reminders
}

fn default_refuel() -> RefuelFile {
    fuel_file(FuelRules::default()).refuel
}

fn default_refuel_delay() -> f64 {
    FuelRules::default().delay.as_secs_f64()
}

fn default_empty_tank() -> EmptyTankFile {
    fuel_file(FuelRules::default()).empty_tank
}

fn default_carry_between_heats() -> bool {
    FuelRules::default().carry_between_heats
}

/// Whether the reminder levels are whole percents from 1 to 99, none of
/// them twice.
fn valid_reminders(reminders: &[u8]) -> bool {
    let distinct: BTreeSet<_> = reminders.iter().collect();
    distinct.len() == reminders.len() && reminders.iter().all(|level| (1..100).contains(level))
}

/// A percentage above 0 and at most a full tank.
fn percent(value: f64) -> bool {
    value.is_finite() && value > 0.0 && value <= FULL_TANK
}

fn fuel_rules(file: FuelFile) -> Result<FuelRules, ProfileError> {
    if !percent(file.consumption_per_lap) {
        return Err(invalid(
            "fuel: consumption_per_lap must be above 0 and at most 100",
        ));
    }
    if !(file.low_level.is_finite() && (0.0..=FULL_TANK).contains(&file.low_level)) {
        return Err(invalid("fuel: low_level must be from 0 to 100"));
    }
    if !valid_reminders(&file.reminders) {
        return Err(invalid(
            "fuel: reminders must be different whole percents from 1 to 99",
        ));
    }
    let refuelling = match file.refuel {
        RefuelFile::Rate { per_second } if per_second.is_finite() && per_second > 0.0 => {
            Refuelling::Rate { per_second }
        }
        RefuelFile::Rate { .. } => return Err(invalid("fuel: per_second must be above 0")),
        RefuelFile::Amount { amount } if percent(amount) => Refuelling::Amount(amount),
        RefuelFile::Amount { .. } => {
            return Err(invalid("fuel: amount must be above 0 and at most 100"));
        }
        RefuelFile::Full {} => Refuelling::Full,
    };
    let delay = if file.delay_s == 0.0 {
        Duration::ZERO
    } else {
        positive_seconds(file.delay_s).ok_or_else(|| invalid("fuel: delay_s must be 0 or more"))?
    };
    let empty_tank = match file.empty_tank {
        EmptyTankFile::LapsDoNotCount {} => EmptyTank::LapsDoNotCount,
        EmptyTankFile::Penalty { penalty_s } => EmptyTank::Penalty(
            positive_seconds(penalty_s)
                .ok_or_else(|| invalid("fuel: penalty_s must be above 0"))?,
        ),
    };
    Ok(FuelRules {
        consumption_per_lap: file.consumption_per_lap,
        low_level: file.low_level,
        reminders: file.reminders,
        refuelling,
        delay,
        empty_tank,
        carry_between_heats: file.carry_between_heats,
    })
}

fn fuel_file(rules: FuelRules) -> FuelFile {
    FuelFile {
        consumption_per_lap: rules.consumption_per_lap,
        low_level: rules.low_level,
        reminders: rules.reminders,
        refuel: match rules.refuelling {
            Refuelling::Rate { per_second } => RefuelFile::Rate { per_second },
            Refuelling::Amount(amount) => RefuelFile::Amount { amount },
            Refuelling::Full => RefuelFile::Full {},
        },
        delay_s: rules.delay.as_secs_f64(),
        empty_tank: match rules.empty_tank {
            EmptyTank::LapsDoNotCount => EmptyTankFile::LapsDoNotCount {},
            EmptyTank::Penalty(penalty) => EmptyTankFile::Penalty {
                penalty_s: penalty.as_secs_f64(),
            },
        },
        carry_between_heats: rules.carry_between_heats,
    }
}

/// Tire wear for races and practice; levels in percent of new tires.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TiresFile {
    #[serde(default = "default_wear_per_lap")]
    wear_per_lap: f64,
    #[serde(default = "default_worn_level")]
    worn_level: f64,
    #[serde(default = "default_tire_reminders")]
    reminders: Vec<u8>,
    #[serde(default = "default_change_s")]
    change_s: f64,
    #[serde(default = "default_worn")]
    worn: WornFile,
    #[serde(default = "default_wrong_type_penalty_s")]
    wrong_type_penalty_s: f64,
    #[serde(default = "default_rain_tires_dry_factor")]
    rain_tires_dry_factor: f64,
    #[serde(default = "default_tires_carry")]
    carry_between_heats: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum WornFile {
    LapsDoNotCount {},
    Penalty { penalty_s: f64 },
    RisingPenalty { at_level_s: f64, at_zero_s: f64 },
}

fn default_wear_per_lap() -> f64 {
    TireRules::default().wear_per_lap
}

fn default_worn_level() -> f64 {
    TireRules::default().worn_level
}

fn default_tire_reminders() -> Vec<u8> {
    TireRules::default().reminders
}

fn default_change_s() -> f64 {
    TireRules::default().change_time.as_secs_f64()
}

fn default_worn() -> WornFile {
    tires_file(TireRules::default()).worn
}

fn default_wrong_type_penalty_s() -> f64 {
    TireRules::default().wrong_type_penalty.as_secs_f64()
}

fn default_rain_tires_dry_factor() -> f64 {
    TireRules::default().rain_tires_dry_factor
}

fn default_tires_carry() -> bool {
    TireRules::default().carry_between_heats
}

/// Seconds from 0 on, in whole milliseconds; `None` for anything else.
fn seconds_or_zero(seconds: f64) -> Option<Duration> {
    if seconds == 0.0 {
        Some(Duration::ZERO)
    } else {
        positive_seconds(seconds)
    }
}

fn tire_rules(file: TiresFile) -> Result<TireRules, ProfileError> {
    if !percent(file.wear_per_lap) {
        return Err(invalid(
            "tires: wear_per_lap must be above 0 and at most 100",
        ));
    }
    if !(file.worn_level.is_finite() && (0.0..=NEW_TIRES).contains(&file.worn_level)) {
        return Err(invalid("tires: worn_level must be from 0 to 100"));
    }
    if !valid_reminders(&file.reminders) {
        return Err(invalid(
            "tires: reminders must be different whole percents from 1 to 99",
        ));
    }
    let change_time = positive_seconds(file.change_s)
        .ok_or_else(|| invalid("tires: change_s must be above 0"))?;
    let worn = match file.worn {
        WornFile::LapsDoNotCount {} => WornTires::LapsDoNotCount,
        WornFile::Penalty { penalty_s } => WornTires::Penalty(
            positive_seconds(penalty_s)
                .ok_or_else(|| invalid("tires: penalty_s must be above 0"))?,
        ),
        WornFile::RisingPenalty {
            at_level_s,
            at_zero_s,
        } => WornTires::RisingPenalty {
            at_level: seconds_or_zero(at_level_s)
                .ok_or_else(|| invalid("tires: at_level_s must be 0 or more"))?,
            at_zero: seconds_or_zero(at_zero_s)
                .ok_or_else(|| invalid("tires: at_zero_s must be 0 or more"))?,
        },
    };
    let wrong_type_penalty = seconds_or_zero(file.wrong_type_penalty_s)
        .ok_or_else(|| invalid("tires: wrong_type_penalty_s must be 0 or more"))?;
    if !(file.rain_tires_dry_factor.is_finite()
        && (1.0..=10.0).contains(&file.rain_tires_dry_factor))
    {
        return Err(invalid("tires: rain_tires_dry_factor must be from 1 to 10"));
    }
    Ok(TireRules {
        wear_per_lap: file.wear_per_lap,
        worn_level: file.worn_level,
        reminders: file.reminders,
        change_time,
        worn,
        wrong_type_penalty,
        rain_tires_dry_factor: file.rain_tires_dry_factor,
        carry_between_heats: file.carry_between_heats,
    })
}

fn tires_file(rules: TireRules) -> TiresFile {
    TiresFile {
        wear_per_lap: rules.wear_per_lap,
        worn_level: rules.worn_level,
        reminders: rules.reminders,
        change_s: rules.change_time.as_secs_f64(),
        worn: match rules.worn {
            WornTires::LapsDoNotCount => WornFile::LapsDoNotCount {},
            WornTires::Penalty(penalty) => WornFile::Penalty {
                penalty_s: penalty.as_secs_f64(),
            },
            WornTires::RisingPenalty { at_level, at_zero } => WornFile::RisingPenalty {
                at_level_s: at_level.as_secs_f64(),
                at_zero_s: at_zero.as_secs_f64(),
            },
        },
        wrong_type_penalty_s: rules.wrong_type_penalty.as_secs_f64(),
        rain_tires_dry_factor: rules.rain_tires_dry_factor,
        carry_between_heats: rules.carry_between_heats,
    }
}

/// Fuel and tire wear by driving style; missing: the same every lap.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DrivingStyleFile {
    #[serde(default = "on")]
    fuel: bool,
    #[serde(default = "on")]
    tires: bool,
    #[serde(default)]
    reference: StyleReferenceFile,
    #[serde(default = "default_fast_factor")]
    fast_factor: f64,
    #[serde(default = "default_slow_factor")]
    slow_factor: f64,
    #[serde(default = "default_slow_percent")]
    slow_percent: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StyleReferenceFile {
    #[default]
    OwnBest,
    FastestOfAll,
}

fn default_fast_factor() -> f64 {
    DrivingStyle::default().fast_factor
}

fn default_slow_factor() -> f64 {
    DrivingStyle::default().slow_factor
}

fn default_slow_percent() -> f64 {
    DrivingStyle::default().slow_percent
}

/// The most a factor of the driving style may be.
const MAX_STYLE_FACTOR: f64 = 10.0;

/// The rules of a `driving_style` section, with `pit_stand` the least
/// stand of a pit stop; `None` when it applies to neither fuel nor tires.
fn driving_style(
    file: DrivingStyleFile,
    pit_stand: Duration,
) -> Result<Option<DrivingStyle>, ProfileError> {
    let factor = |value: f64| value.is_finite() && value > 0.0 && value <= MAX_STYLE_FACTOR;
    if !factor(file.fast_factor) || !factor(file.slow_factor) {
        return Err(invalid(
            "driving_style: fast_factor and slow_factor must be above 0 and at most 10",
        ));
    }
    if !percent(file.slow_percent) {
        return Err(invalid(
            "driving_style: slow_percent must be above 0 and at most 100",
        ));
    }
    Ok((file.fuel || file.tires).then_some(DrivingStyle {
        fuel: file.fuel,
        tires: file.tires,
        reference: match file.reference {
            StyleReferenceFile::OwnBest => StyleReference::OwnBest,
            StyleReferenceFile::FastestOfAll => StyleReference::FastestOfAll,
        },
        fast_factor: file.fast_factor,
        slow_factor: file.slow_factor,
        slow_percent: file.slow_percent,
        pit_stand,
    }))
}

fn driving_style_file(style: DrivingStyle) -> DrivingStyleFile {
    DrivingStyleFile {
        fuel: style.fuel,
        tires: style.tires,
        reference: match style.reference {
            StyleReference::OwnBest => StyleReferenceFile::OwnBest,
            StyleReference::FastestOfAll => StyleReferenceFile::FastestOfAll,
        },
        fast_factor: style.fast_factor,
        slow_factor: style.slow_factor,
        slow_percent: style.slow_percent,
    }
}

/// Rain for races and practice.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RainFile {
    /// Missing: the defaults; `null`: only when race control calls it.
    #[serde(default = "default_random_rain")]
    random: Option<RandomRainFile>,
    #[serde(default = "default_rain_warning_s")]
    warning_s: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RandomRainFile {
    #[serde(default = "default_rain_every_s")]
    every_s: f64,
    #[serde(default = "default_rain_chance")]
    chance: f64,
    #[serde(default = "default_rain_shortest_s")]
    shortest_s: f64,
    #[serde(default = "default_rain_longest_s")]
    longest_s: f64,
}

fn default_random_rain() -> Option<RandomRainFile> {
    Some(random_rain_file(RandomRain::default()))
}

fn default_rain_warning_s() -> f64 {
    RainRules::default().warning.as_secs_f64()
}

fn default_rain_every_s() -> f64 {
    RandomRain::default().every.as_secs_f64()
}

fn default_rain_chance() -> f64 {
    RandomRain::default().chance
}

fn default_rain_shortest_s() -> f64 {
    RandomRain::default().shortest.as_secs_f64()
}

fn default_rain_longest_s() -> f64 {
    RandomRain::default().longest.as_secs_f64()
}

fn random_rain_file(random: RandomRain) -> RandomRainFile {
    RandomRainFile {
        every_s: random.every.as_secs_f64(),
        chance: random.chance,
        shortest_s: random.shortest.as_secs_f64(),
        longest_s: random.longest.as_secs_f64(),
    }
}

fn rain_rules(file: RainFile) -> Result<RainRules, ProfileError> {
    let random = match file.random {
        None => None,
        Some(random) => {
            let every = positive_seconds(random.every_s)
                .ok_or_else(|| invalid("rain: every_s must be above 0"))?;
            if !(random.chance.is_finite() && (0.0..=100.0).contains(&random.chance)) {
                return Err(invalid("rain: chance must be from 0 to 100"));
            }
            let shortest = positive_seconds(random.shortest_s)
                .ok_or_else(|| invalid("rain: shortest_s must be above 0"))?;
            let longest = positive_seconds(random.longest_s)
                .ok_or_else(|| invalid("rain: longest_s must be above 0"))?;
            if longest < shortest {
                return Err(invalid("rain: longest_s must not be below shortest_s"));
            }
            Some(RandomRain {
                every,
                chance: random.chance,
                shortest,
                longest,
            })
        }
    };
    let warning = seconds_or_zero(file.warning_s)
        .ok_or_else(|| invalid("rain: warning_s must be 0 or more"))?;
    Ok(RainRules {
        random,
        warning,
        seed: 0,
    })
}

fn rain_file(rules: RainRules) -> RainFile {
    RainFile {
        random: rules.random.map(random_rain_file),
        warning_s: rules.warning.as_secs_f64(),
    }
}

/// How a race with more drivers than lanes is driven in heats, as a race
/// profile's `meeting` has it; the API sends it the same way.
// The core's `MeetingFormat` is made from it with `try_from`, which checks
// it, and turns back into it with `from`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = MeetingFormat))]
#[serde(tag = "format", rename_all = "snake_case", deny_unknown_fields)]
pub enum MeetingFormatFile {
    /// Every driver drives once on every lane; the result adds up all
    /// heats.
    Rotation { rotation: LaneRotationFile },
    /// Drivers drive heats in groups; the best of the heats drive a final,
    /// which decides their places.
    HeatsAndFinal {
        seeding: GroupSeedingFile,
        /// Without it, each group drives one heat.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        heat_rotation: Option<LaneRotationFile>,
        /// Without it, one finalist per lane.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        finalists: Option<usize>,
        /// Without it, the final is one heat.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "openapi", schema(nullable = false))]
        final_rotation: Option<LaneRotationFile>,
    },
    /// A tournament bracket: duels of two runs with the lanes swapped,
    /// whoever loses is out; the losers of the semi-finals drive for third
    /// place.
    Bracket,
}

/// How drivers change lanes from one heat to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = Rotation))]
#[serde(rename_all = "snake_case")]
pub enum LaneRotationFile {
    Sequential,
    Alternating,
}

/// How drivers are split into groups for heats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = Seeding))]
#[serde(rename_all = "snake_case")]
pub enum GroupSeedingFile {
    Consecutive,
    Spread,
}

impl From<LaneRotationFile> for LaneRotation {
    fn from(file: LaneRotationFile) -> Self {
        match file {
            LaneRotationFile::Sequential => LaneRotation::Sequential,
            LaneRotationFile::Alternating => LaneRotation::Alternating,
        }
    }
}

impl From<LaneRotation> for LaneRotationFile {
    fn from(rotation: LaneRotation) -> Self {
        match rotation {
            LaneRotation::Sequential => LaneRotationFile::Sequential,
            LaneRotation::Alternating => LaneRotationFile::Alternating,
        }
    }
}

impl From<GroupSeedingFile> for GroupSeeding {
    fn from(file: GroupSeedingFile) -> Self {
        match file {
            GroupSeedingFile::Consecutive => GroupSeeding::Consecutive,
            GroupSeedingFile::Spread => GroupSeeding::Spread,
        }
    }
}

impl From<GroupSeeding> for GroupSeedingFile {
    fn from(seeding: GroupSeeding) -> Self {
        match seeding {
            GroupSeeding::Consecutive => GroupSeedingFile::Consecutive,
            GroupSeeding::Spread => GroupSeedingFile::Spread,
        }
    }
}

impl TryFrom<MeetingFormatFile> for MeetingFormat {
    type Error = ProfileError;

    fn try_from(file: MeetingFormatFile) -> Result<Self, ProfileError> {
        Ok(match file {
            MeetingFormatFile::Rotation { rotation } => MeetingFormat::Rotation {
                rotation: rotation.into(),
            },
            MeetingFormatFile::HeatsAndFinal {
                seeding,
                heat_rotation,
                finalists,
                final_rotation,
            } => {
                if finalists.is_some_and(|count| !(1..=MAX_LANES).contains(&count)) {
                    return Err(invalid(format!(
                        "meeting: finalists must be from 1 to {MAX_LANES}"
                    )));
                }
                MeetingFormat::HeatsAndFinal {
                    seeding: seeding.into(),
                    heat_rotation: heat_rotation.map(Into::into),
                    finalists,
                    final_rotation: final_rotation.map(Into::into),
                }
            }
            MeetingFormatFile::Bracket => MeetingFormat::Bracket,
        })
    }
}

impl From<MeetingFormat> for MeetingFormatFile {
    fn from(format: MeetingFormat) -> Self {
        match format {
            MeetingFormat::Rotation { rotation } => MeetingFormatFile::Rotation {
                rotation: rotation.into(),
            },
            MeetingFormat::HeatsAndFinal {
                seeding,
                heat_rotation,
                finalists,
                final_rotation,
            } => MeetingFormatFile::HeatsAndFinal {
                seeding: seeding.into(),
                heat_rotation: heat_rotation.map(Into::into),
                finalists,
                final_rotation: final_rotation.map(Into::into),
            },
            MeetingFormat::Bracket => MeetingFormatFile::Bracket,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PracticeFile {
    #[serde(default = "best_lap")]
    ranking: RankingFile,
    /// Seconds; without it, practice is open-ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    time_limit_s: Option<f64>,
}

impl Default for PracticeFile {
    fn default() -> Self {
        Self {
            ranking: RankingFile::BestLap,
            time_limit_s: None,
        }
    }
}

fn best_lap() -> RankingFile {
    RankingFile::BestLap
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RankingFile {
    BestLap,
    Laps,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QualifyingFile {
    #[serde(default = "two_minutes")]
    length: ModeFile,
    #[serde(default = "simultaneous")]
    format: StyleFile,
    /// The lane of one-at-a-time qualifying, counting from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lane: Option<usize>,
}

impl Default for QualifyingFile {
    fn default() -> Self {
        Self {
            length: two_minutes(),
            format: StyleFile::Simultaneous,
            lane: None,
        }
    }
}

fn two_minutes() -> ModeFile {
    ModeFile::Time { duration_s: 120.0 }
}

fn simultaneous() -> StyleFile {
    StyleFile::Simultaneous
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StyleFile {
    Simultaneous,
    OneAtATime,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ModeFile {
    Laps { laps: usize },
    Time { duration_s: f64 },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FinishFile {
    EachDriver,
    AfterLeader,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PauseFile {
    running_lap: RunningLapFile,
    race_clock: RaceClockFile,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RunningLapFile {
    Continue,
    Restart,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RaceClockFile {
    Runs,
    Stops,
}

/// Checks format and version, then reads the whole file.
fn read<T: serde::de::DeserializeOwned>(
    json: &str,
    expected: &'static str,
    version: u32,
) -> Result<T, ProfileError> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|error| ProfileError::Json(error.to_string()))?;
    let header =
        Header::deserialize(&value).map_err(|error| ProfileError::Json(error.to_string()))?;
    if header.format != expected {
        return Err(ProfileError::WrongFormat {
            expected,
            found: header.format,
        });
    }
    if header.version != version {
        return Err(ProfileError::UnsupportedVersion(header.version));
    }
    T::deserialize(value).map_err(|error| ProfileError::Json(error.to_string()))
}

fn write(file: &impl Serialize) -> String {
    // Plain data with string keys: serializing cannot fail.
    let mut json = serde_json::to_string_pretty(file).expect("profile serializes");
    json.push('\n');
    json
}

/// An optional field that, if present, holds a value (not `null`).
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

fn invalid(message: impl Into<String>) -> ProfileError {
    ProfileError::Invalid(message.into())
}

fn required_name(name: &str) -> Result<String, ProfileError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(invalid("name must not be empty"));
    }
    Ok(name.to_owned())
}

/// `#rrggbb` in lower case, or `None` if `text` is no such colour.
fn color(text: &str) -> Option<String> {
    let hex = text.strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| text.to_lowercase())
}

/// Seconds as a duration, rounded to milliseconds; `None` unless above 0.
fn positive_seconds(seconds: f64) -> Option<Duration> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return None;
    }
    let millis = (seconds * 1_000.0).round();
    (millis >= 1.0 && millis < u64::MAX as f64).then(|| Duration::from_millis(millis as u64))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn a_shared_relay_is_on_while_any_of_its_lanes_should_have_power() {
        let pin = |device: &str, output: u8| {
            Some(OutputPin {
                device: DeviceId::new(device).unwrap(),
                output,
                on: Level::High,
            })
        };
        // Lanes 0 and 2 share output 1 of the main device; lane 1 has
        // output 1 of another device, lane 3 no relay.
        let relays = [pin("main", 1), pin("relays", 1), pin("main", 1), None];
        assert_eq!(
            relay_power(&relays, &[false, false, true, false]),
            [true, false, true, false]
        );
        assert_eq!(
            relay_power(&relays, &[true, true, false, true]),
            [true, true, true, true]
        );
        assert_eq!(relay_power(&relays, &[false; 4]), [false; 4]);
        // Missing entries mean off.
        assert_eq!(relay_power(&relays, &[false, true]), [false, true]);
    }

    fn track_json() -> Value {
        json!({
            "format": "slotpilot.track",
            "version": 2,
            "name": "Home track",
            "grid": "past_line",
            "devices": [
                {"id": "main", "name": "Main", "main": true, "connection": {"kind": "simulator"}},
            ],
            "lanes": [
                {"name": "Left", "color": "#3b82f6", "min_lap_s": 1.5},
                {"color": "#EF4444", "min_lap_s": 2},
            ],
        })
    }

    /// The id of the main device of `track_json`.
    fn main() -> DeviceId {
        DeviceId::new("main").unwrap()
    }

    fn race_json() -> Value {
        json!({
            "format": "slotpilot.race",
            "version": 1,
            "name": "Short lap race",
            "mode": {"kind": "laps", "laps": 10},
            "finish": "after_leader",
            "pause": {"running_lap": "restart", "race_clock": "stops"},
        })
    }

    fn track(value: Value) -> Result<TrackProfile, ProfileError> {
        TrackProfile::from_json("home", &value.to_string())
    }

    fn race(value: Value) -> Result<RaceProfile, ProfileError> {
        RaceProfile::from_json("short", &value.to_string())
    }

    fn invalid(result: Result<impl fmt::Debug, ProfileError>) -> bool {
        matches!(result, Err(ProfileError::Invalid(_)))
    }

    fn logo() -> Photo {
        Photo {
            image_type: crate::ImageType::Png,
            bytes: crate::photos::tests::png(),
        }
    }

    #[test]
    fn an_exported_track_profile_carries_its_logo_and_reads_back_without_it() {
        let profile = track(track_json()).unwrap();
        let exported = profile.to_export_json(Some(&logo()));
        let value: Value = serde_json::from_str(&exported).unwrap();
        assert_eq!(value["logo"]["type"], "image/png");
        assert!(value["logo"]["data"].is_string());
        assert_eq!(TrackProfile::from_json("home", &exported).unwrap(), profile);
        assert_eq!(
            TrackProfile::exported_logo(&exported).unwrap(),
            Some(logo().bytes)
        );
        assert!(!profile.to_json().contains("logo"));
        assert_eq!(profile.to_export_json(None), profile.to_json());
        assert_eq!(
            TrackProfile::exported_logo(&profile.to_json()).unwrap(),
            None
        );
    }

    #[test]
    fn a_logo_that_is_no_image_of_its_type_is_refused() {
        for logo in [
            json!({"type": "image/jpeg", "data": "iVBORw0KGgo="}),
            json!({"type": "image/png", "data": "not base64!"}),
            json!({"type": "image/gif", "data": ""}),
        ] {
            let mut value = track_json();
            value["logo"] = logo;
            assert!(invalid(track(value.clone())), "{value}");
            assert!(invalid(TrackProfile::exported_logo(&value.to_string())));
        }
    }

    #[test]
    fn reads_a_track_profile() {
        let profile = track(track_json()).unwrap();
        assert_eq!(profile.id, "home");
        assert_eq!(profile.name, "Home track");
        assert_eq!(profile.grid, Grid::PastLine);
        assert_eq!(
            profile.lanes,
            [
                LaneProfile {
                    name: Some("Left".into()),
                    color: "#3b82f6".into(),
                    min_lap: Duration::from_millis(1_500),
                    ..LaneProfile::default()
                },
                LaneProfile {
                    name: None,
                    color: "#ef4444".into(),
                    min_lap: Duration::from_secs(2),
                    ..LaneProfile::default()
                },
            ]
        );
        assert_eq!(
            profile.devices,
            [DeviceProfile {
                main: true,
                ..DeviceProfile::new(main(), "Main", ControllerChoice::default())
            }]
        );
    }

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

    /// `track_json` wired to the legacy controller: sensors on inputs 1
    /// and 2, power relays on outputs 1 and 2, chaos buttons on 3 and 4.
    fn wired_track_json() -> Value {
        let mut value = track_json();
        value["devices"][0]["connection"] =
            json!({"kind": "legacy_arduino_due", "port": "/dev/ttyACM0"});
        for lane in 0..2 {
            value["lanes"][lane]["sensor"] =
                json!({"device": "main", "input": lane + 1, "active": "low"});
            value["lanes"][lane]["power"] =
                json!({"device": "main", "output": lane + 1, "on": "high"});
            value["lanes"][lane]["chaos_button"] =
                json!({"device": "main", "input": lane + 3, "active": "low"});
        }
        value
    }

    #[test]
    fn the_kind_of_a_controller_is_named_as_in_the_track_profile() {
        for controller in [
            json!({"kind": "simulator", "halts": true}),
            json!({"kind": "legacy_arduino_due", "port": "COM3"}),
            json!({"kind": "legacy_usb_box"}),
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

    #[test]
    fn a_controller_reads_on_its_own_as_in_a_track_profile() {
        let read = |value: Value| serde_json::from_value::<ControllerChoice>(value);
        assert_eq!(
            read(json!({"kind": "osrp_serial", "port": " COM3 ", "watchdog_s": 3})).unwrap(),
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
            json!({"kind": "legacy_arduino_due", "port": " "}),
            json!({"kind": "legacy_usb_box", "box_number": 0}),
            json!({"kind": "osrp_tcp", "host": "a", "uid": "AB"}),
            json!({"kind": "osrp_ble", "uid": "AB", "watchdog_s": "1"}),
            json!({"kind": "osrp_ble", "uid": "AB", "lanes": 2}),
            json!({"kind": "sim"}),
        ] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_watchdog_time_of_older_profiles_is_taken_and_ignored() {
        let with = |controller: Value| {
            let mut file = wired_track_json();
            file["devices"][0]["connection"] = controller;
            track(file)
        };
        let written = |profile: &TrackProfile| {
            serde_json::from_str::<Value>(&profile.to_json()).unwrap()["devices"][0]["connection"]
                .clone()
        };
        for watchdog in [3.25, 0.5, 100.0] {
            let serial =
                with(json!({"kind": "osrp_serial", "port": "COM3", "watchdog_s": watchdog}))
                    .unwrap();
            assert_eq!(
                serial.main_device().connection,
                ControllerChoice::OsrpSerial {
                    port: "COM3".into(),
                }
            );
            assert_eq!(
                written(&serial),
                json!({"kind": "osrp_serial", "port": "COM3"})
            );
        }
        let tcp = with(json!({"kind": "osrp_tcp", "uid": "AB", "watchdog_s": 2})).unwrap();
        assert_eq!(written(&tcp), json!({"kind": "osrp_tcp", "uid": "AB"}));
    }

    #[test]
    fn finds_an_osrp_device_over_bluetooth_by_its_uid() {
        let with = |controller: Value| {
            let mut file = wired_track_json();
            file["devices"][0]["connection"] = controller;
            track(file)
        };
        let found = with(json!({"kind": "osrp_ble", "uid": " 7c1f0a93d2e4 ", "watchdog_s": 3}));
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

    #[test]
    fn reads_how_the_track_is_wired() {
        let profile = track(wired_track_json()).unwrap();
        assert_eq!(
            profile.main_device().connection,
            ControllerChoice::LegacyDue {
                port: "/dev/ttyACM0".into()
            }
        );
        let lane = &profile.lanes[1];
        assert_eq!(
            lane.sensor,
            Some(InputPin {
                device: main(),
                input: 2,
                active: Level::Low
            })
        );
        assert_eq!(
            lane.power,
            Some(OutputPin {
                device: main(),
                output: 2,
                on: Level::High
            })
        );
        assert_eq!(
            lane.chaos_button,
            Some(ChaosInput::button(main(), 4, Level::Low))
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn chaos_inputs_are_buttons_or_switches() {
        let mut value = wired_track_json();
        value["lanes"][0]["chaos_button"]["kind"] = json!("switch");
        value["chaos_buttons"] =
            json!([{"device": "main", "input": 7, "active": "low", "kind": "button"}]);
        let profile = track(value.clone()).unwrap();
        assert_eq!(
            profile.lanes[0].chaos_button.unwrap().kind,
            ChaosKind::Switch
        );
        assert_eq!(
            profile.lanes[1].chaos_button.unwrap().kind,
            ChaosKind::Button
        );
        assert_eq!(profile.chaos_buttons[0].kind, ChaosKind::Button);
        let written = profile.to_json();
        assert!(written.contains("\"switch\""));
        assert!(!written.contains("\"button\""), "a button is the default");
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
        value["lanes"][0]["chaos_button"]["kind"] = json!("lever");
        assert!(track(value).is_err());
    }

    #[test]
    fn reads_chaos_buttons_without_a_lane() {
        let mut value = wired_track_json();
        for lane in 0..2 {
            value["lanes"][lane]
                .as_object_mut()
                .unwrap()
                .remove("chaos_button");
        }
        assert_eq!(track(value.clone()).unwrap().chaos_buttons, []);
        value["chaos_buttons"] = json!([{"device": "main", "input": 5, "active": "low"}, {"device": "main", "input": 6, "active": "high"}]);
        let profile = track(value).unwrap();
        assert_eq!(
            profile.chaos_buttons,
            [
                ChaosInput::button(main(), 5, Level::Low),
                ChaosInput::button(main(), 6, Level::High)
            ]
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));

        // Their inputs are not shared with the lanes' either.
        let mut shared = wired_track_json();
        shared["chaos_buttons"] = json!([{"device": "main", "input": 1, "active": "low"}]);
        assert!(invalid(track(shared)));
        let mut out_of_range = wired_track_json();
        out_of_range["chaos_buttons"] = json!([{"device": "main", "input": 65, "active": "low"}]);
        assert!(invalid(track(out_of_range)));
    }

    #[test]
    fn rejects_wiring_that_cannot_work() {
        // An input or output used twice.
        let mut shared_input = wired_track_json();
        shared_input["lanes"][1]["chaos_button"]["input"] = json!(1);
        assert!(invalid(track(shared_input)));
        let mut shared_output = wired_track_json();
        shared_output["lanes"][1]["power"]["output"] = json!(1);
        assert!(invalid(track(shared_output)));

        // The legacy controller has no input above 64 and no output above 16.
        let mut value = wired_track_json();
        value["lanes"][0]["sensor"]["input"] = json!(65);
        assert!(invalid(track(value)));
        let mut value = wired_track_json();
        value["lanes"][0]["power"]["output"] = json!(17);
        assert!(invalid(track(value)));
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
        for lane in value["lanes"].as_array_mut().unwrap() {
            lane["sensor"]["input"] = next();
            lane["power"]["output"] = next();
            lane["chaos_button"]["input"] = next();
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
    fn reads_a_track_on_the_legacy_usb_box() {
        let mut value = wired_track_json();
        value["devices"][0]["connection"] = json!({"kind": "legacy_usb_box", "box_number": 2});
        let profile = track(value.clone()).unwrap();
        assert_eq!(
            profile.main_device().connection,
            ControllerChoice::LegacyUsbBox {
                box_number: Some(2)
            }
        );
        assert!(profile.main_device().connection.is_hardware());
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));

        // Without a number: the only box plugged in, written as it was.
        value["devices"][0]["connection"] = json!({"kind": "legacy_usb_box"});
        let profile = track(value.clone()).unwrap();
        assert_eq!(
            profile.main_device().connection,
            ControllerChoice::LegacyUsbBox { box_number: None }
        );
        let written: Value = serde_json::from_str(&profile.to_json()).unwrap();
        assert_eq!(
            written["devices"][0]["connection"],
            json!({"kind": "legacy_usb_box"})
        );
        for number in [json!(0), json!(256), json!(1.5)] {
            value["devices"][0]["connection"] =
                json!({"kind": "legacy_usb_box", "box_number": number});
            assert!(track(value.clone()).is_err(), "box {number}");
        }

        // It needs a sensor on every lane, as the Arduino Due does.
        let mut no_sensor = no_sensor_json();
        no_sensor["devices"][0]["connection"] = json!({"kind": "legacy_usb_box"});
        assert!(invalid(track(no_sensor)));

        // No box has more than 16 inputs or outputs.
        let mut wide = wired_track_json();
        wide["devices"][0]["connection"] = json!({"kind": "legacy_usb_box"});
        wide["lanes"][0]["sensor"]["input"] = json!(16);
        wide["lanes"][0]["power"]["output"] = json!(16);
        assert!(track(wide.clone()).is_ok());
        let mut input_17 = wide.clone();
        input_17["lanes"][0]["sensor"]["input"] = json!(17);
        assert!(invalid(track(input_17.clone())));
        // The Arduino Due has more, up to 64.
        input_17["devices"][0]["connection"] =
            json!({"kind": "legacy_arduino_due", "port": "COM3"});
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
        chaos_17["chaos_buttons"] = json!([{"device": "main", "input": 17, "active": "low"}]);
        assert!(invalid(track(chaos_17)));
    }

    fn lamp(output: u8) -> LampOutput {
        LampOutput {
            output,
            on: Level::High,
        }
    }

    /// `wired_track_json` with `lights` as the start lights of its device.
    fn with_lights(lights: Value) -> Result<TrackProfile, ProfileError> {
        let mut value = wired_track_json();
        value["devices"][0]["start_lights"] = lights;
        track(value)
    }

    #[test]
    fn reads_the_start_lights_on_a_devices_outputs() {
        let profile = with_lights(json!([{
            "kind": "outputs",
            "red": [
                {"output": 3, "on": "high"}, {"output": 4, "on": "high"},
                {"output": 5, "on": "high"}, {"output": 6, "on": "high"},
                {"output": 7, "on": "high"}
            ],
            "green": {"output": 8, "on": "high"},
            "yellow": {"output": 9, "on": "high"}
        }]))
        .unwrap();
        assert_eq!(
            profile.main_device().start_lights,
            [StartLight::Outputs {
                light_type: LightType::F1,
                red: vec![lamp(3), lamp(4), lamp(5), lamp(6), lamp(7)],
                green: Some(lamp(8)),
                yellow: Some(lamp(9)),
                ambers: vec![],
                yellow_blinks: true,
            }]
        );
        let written = profile.to_json();
        let file: Value = serde_json::from_str(&written).unwrap();
        // Blinking is the default and not written.
        let light = &file["devices"][0]["start_lights"][0];
        assert_eq!(light["kind"], "outputs");
        assert!(light.get("yellow_blinks").is_none());
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));

        // Without any: no lights on the device, and none written.
        let plain = track(wired_track_json()).unwrap();
        assert_eq!(plain.main_device().start_lights, []);
        assert!(!plain.to_json().contains("start_lights"));
    }

    #[test]
    fn start_lights_may_have_fewer_lamps_and_a_steady_yellow() {
        let profile = with_lights(json!([{
            "kind": "outputs",
            "red": [{"output": 3, "on": "low"}],
            "yellow": {"output": 4, "on": "high"},
            "yellow_blinks": false
        }]))
        .unwrap();
        assert_eq!(
            profile.main_device().start_lights,
            [StartLight::Outputs {
                light_type: LightType::F1,
                red: vec![LampOutput {
                    output: 3,
                    on: Level::Low
                }],
                green: None,
                yellow: Some(lamp(4)),
                ambers: vec![],
                yellow_blinks: false,
            }]
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn a_device_may_have_several_start_lights() {
        let profile = with_lights(json!([
            {"kind": "outputs", "green": {"output": 5, "on": "high"}},
            {"kind": "outputs", "green": {"output": 6, "on": "high"}},
        ]))
        .unwrap();
        assert_eq!(profile.main_device().start_lights.len(), 2);
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    /// `wired_track_json` with an LED light `light` as a second device,
    /// connected with `connection`.
    fn with_led_light(connection: Value, light: Value) -> Result<TrackProfile, ProfileError> {
        let mut value = wired_track_json();
        value["devices"].as_array_mut().unwrap().push(json!({
            "id": "leds", "name": "LEDs", "on_failure": "warn",
            "connection": connection, "start_lights": [light],
        }));
        track(value)
    }

    fn strip(leds: u32) -> Value {
        json!({"kind": "leds", "shape": {"kind": "strip", "leds": leds}, "green": [1]})
    }

    #[test]
    fn reads_an_led_light() {
        let profile = with_led_light(
            json!({"kind": "adalight", "port": " /dev/ttyUSB0 ", "baud": 921600,
                   "switch_wled": true}),
            json!({"kind": "leds",
                   "shape": {"kind": "matrix", "rows": 2, "columns": 5,
                             "start": "bottom_right", "zigzag": true},
                   "red": [[1, 6], [2, 7], [], [3]], "green": [1, 2, 10], "yellow": [1],
                   "yellow_blinks": false, "brightness": 30}),
        )
        .unwrap();
        let device = &profile.devices[1];
        assert_eq!(
            device.connection,
            ControllerChoice::Adalight {
                port: "/dev/ttyUSB0".into(),
                baud: 921_600,
                switch_wled: true,
            }
        );
        assert!(!device.connection.has_clock() && device.connection.is_hardware());
        assert_eq!(
            device.start_lights,
            [StartLight::Leds(LedLight {
                light_type: LightType::F1,
                shape: LedShape::Matrix {
                    rows: 2,
                    columns: 5,
                    start: Corner::BottomRight,
                    zigzag: true,
                },
                red: vec![vec![1, 6], vec![2, 7], vec![], vec![3]],
                green: vec![1, 2, 10],
                yellow: vec![1],
                ambers: vec![],
                yellow_blinks: false,
                brightness: 30,
            })]
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn an_led_light_has_usual_settings() {
        let profile =
            with_led_light(json!({"kind": "adalight", "port": "COM3"}), strip(10)).unwrap();
        let device = &profile.devices[1];
        assert_eq!(
            device.connection,
            ControllerChoice::Adalight {
                port: "COM3".into(),
                baud: 115_200,
                switch_wled: false,
            }
        );
        let StartLight::Leds(light) = &device.start_lights[0] else {
            panic!("{device:?}");
        };
        assert!(light.yellow_blinks);
        assert_eq!(light.brightness, LED_BRIGHTNESS);
        let written = profile.to_json();
        assert!(!written.contains("baud") && !written.contains("switch_wled"));
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn rejects_led_lights_that_cannot_work() {
        let port = || json!({"kind": "adalight", "port": "COM3"});
        assert!(with_led_light(port(), strip(u32::from(MAX_LEDS))).is_ok());
        for (connection, light) in [
            (port(), strip(0)),
            (port(), strip(u32::from(MAX_LEDS) + 1)),
            // Nothing to light, an LED that is not there, one twice.
            (
                port(),
                json!({"kind": "leds", "shape": {"kind": "strip", "leds": 5}, "red": [[]]}),
            ),
            (
                port(),
                json!({"kind": "leds", "shape": {"kind": "strip", "leds": 5}, "red": [[6]]}),
            ),
            (
                port(),
                json!({"kind": "leds", "shape": {"kind": "strip", "leds": 5}, "red": [[0]]}),
            ),
            (
                port(),
                json!({"kind": "leds", "shape": {"kind": "strip", "leds": 5}, "red": [[2, 2]]}),
            ),
            // Too many LEDs in a matrix whose sides are fine.
            (
                port(),
                json!({"kind": "leds", "green": [1],
                       "shape": {"kind": "matrix", "rows": 33, "columns": 32,
                                 "start": "top_left", "zigzag": false}}),
            ),
            // The other kind of light, and LEDs on a device with outputs.
            (
                port(),
                json!({"kind": "outputs", "green": {"output": 1, "on": "high"}}),
            ),
            (json!({"kind": "osrp_serial", "port": "COM3"}), strip(5)),
            (json!({"kind": "adalight", "port": " "}), strip(5)),
            (
                json!({"kind": "adalight", "port": "COM3", "baud": 12345}),
                strip(5),
            ),
            (
                json!({"kind": "adalight", "port": "COM3", "baud": 2000000, "switch_wled": true}),
                strip(5),
            ),
            // The port of the main device.
            (
                json!({"kind": "adalight", "port": "/dev/ttyACM0"}),
                strip(5),
            ),
        ] {
            assert!(
                invalid(with_led_light(connection.clone(), light.clone())),
                "{connection} {light}"
            );
        }
    }

    #[test]
    fn an_led_light_is_no_main_device_and_has_no_pins() {
        let led = json!({"id": "leds", "name": "LEDs",
                         "connection": {"kind": "adalight", "port": "COM3"},
                         "start_lights": [strip(5)]});
        let with = |change: &dyn Fn(&mut Value)| {
            let mut value = wired_track_json();
            value["devices"].as_array_mut().unwrap().push(led.clone());
            change(&mut value);
            track(value)
        };
        assert!(with(&|_| {}).is_ok());
        let message = |result: Result<TrackProfile, ProfileError>| result.unwrap_err().to_string();
        assert!(
            message(with(&|value| {
                value["devices"][0]["main"] = json!(false);
                value["devices"][1]["main"] = json!(true);
            }))
            .contains("has no clock")
        );
        assert!(
            message(with(&|value| {
                value["lanes"][0]["sensor"]["device"] = json!("leds");
            }))
            .contains("has no inputs")
        );
        assert!(
            message(with(&|value| {
                value["lanes"][0]["power"] = json!({"device": "leds", "output": 1, "on": "high"});
            }))
            .contains("has no outputs")
        );
        assert!(invalid(with(&|value| {
            value["devices"][1]["start_lights"] = json!([]);
        })));
        assert!(invalid(with(&|value| {
            value["devices"][1]["start_lights"] = json!([strip(5), strip(5)]);
        })));
    }

    #[test]
    fn cells_follow_the_wire_from_the_start_corner() {
        let matrix = |start, zigzag| {
            LedShape::Matrix {
                rows: 3,
                columns: 2,
                start,
                zigzag,
            }
            .wired_cells()
        };
        assert_eq!(LedShape::Strip { leds: 3 }.wired_cells(), [1, 2, 3]);
        assert_eq!(matrix(Corner::TopLeft, false), [1, 2, 3, 4, 5, 6]);
        assert_eq!(matrix(Corner::TopLeft, true), [1, 2, 4, 3, 5, 6]);
        assert_eq!(matrix(Corner::TopRight, false), [2, 1, 4, 3, 6, 5]);
        assert_eq!(matrix(Corner::TopRight, true), [2, 1, 3, 4, 6, 5]);
        assert_eq!(matrix(Corner::BottomLeft, true), [5, 6, 4, 3, 1, 2]);
        assert_eq!(matrix(Corner::BottomRight, false), [6, 5, 4, 3, 2, 1]);
    }

    #[test]
    fn rejects_start_lights_that_cannot_work() {
        let one = |light: Value| with_lights(json!([light]));
        // An output of a power relay or another lamp, also of another light.
        assert!(invalid(one(
            json!({"kind": "outputs", "green": {"output": 1, "on": "high"}})
        )));
        assert!(invalid(one(json!({
            "kind": "outputs",
            "green": {"output": 5, "on": "high"},
            "yellow": {"output": 5, "on": "high"}
        }))));
        assert!(invalid(with_lights(json!([
            {"kind": "outputs", "green": {"output": 5, "on": "high"}},
            {"kind": "outputs", "red": [{"output": 5, "on": "high"}]},
        ]))));
        // The legacy controller has no output above 16.
        assert!(invalid(one(
            json!({"kind": "outputs", "green": {"output": 17, "on": "high"}})
        )));
        // At least one lamp, at most five reds.
        assert!(invalid(one(json!({"kind": "outputs"}))));
        assert!(invalid(one(json!({"kind": "outputs", "red": []}))));
        let reds: Vec<Value> = (3..9)
            .map(|output| json!({"output": output, "on": "high"}))
            .collect();
        assert!(invalid(one(json!({"kind": "outputs", "red": reds}))));
        // Lamps are on the light's own device: they name none.
        assert!(
            one(json!({"kind": "outputs", "green": {"device": "main", "output": 5, "on": "high"}}))
                .is_err()
        );
        assert!(one(json!({"kind": "leds"})).is_err());
        assert!(one(json!({"green": {"output": 5, "on": "high"}})).is_err());
    }

    #[test]
    fn a_start_light_without_a_type_is_an_f1_light_and_written_without_one() {
        let profile = with_lights(json!([{
            "kind": "outputs",
            "red": [{"output": 3, "on": "high"}],
            "green": {"output": 4, "on": "high"},
            "yellow": {"output": 5, "on": "high"}
        }]))
        .unwrap();
        let [light] = &profile.main_device().start_lights[..] else {
            panic!("one light expected");
        };
        assert_eq!(light.light_type(), LightType::F1);
        let StartLight::Outputs { ambers, .. } = light else {
            panic!("{light:?}");
        };
        assert!(ambers.is_empty());
        let written: Value = serde_json::from_str(&profile.to_json()).unwrap();
        let light = &written["devices"][0]["start_lights"][0];
        assert!(light.get("type").is_none() && light.get("ambers").is_none());

        let leds = with_led_light(json!({"kind": "adalight", "port": "COM3"}), strip(10)).unwrap();
        let light = &leds.devices[1].start_lights[0];
        assert_eq!(light.light_type(), LightType::F1);
        let StartLight::Leds(led) = light else {
            panic!("{light:?}");
        };
        assert!(led.ambers.is_empty());
        let written: Value = serde_json::from_str(&leds.to_json()).unwrap();
        let light = &written["devices"][1]["start_lights"][0];
        assert!(light.get("type").is_none() && light.get("ambers").is_none());
    }

    #[test]
    fn reads_and_writes_the_type_of_a_start_light() {
        let profile = with_lights(json!([
            {"kind": "outputs", "type": "f1", "green": {"output": 3, "on": "high"}},
            {"kind": "outputs", "type": "traffic_light",
             "red": [{"output": 4, "on": "high"}],
             "yellow": {"output": 5, "on": "high"},
             "green": {"output": 6, "on": "high"}},
            {"kind": "outputs", "type": "drag_tree",
             "red": [{"output": 7, "on": "low"}],
             "ambers": [{"output": 8, "on": "high"}, {"output": 9, "on": "high"},
                        {"output": 10, "on": "high"}],
             "green": {"output": 11, "on": "high"},
             "yellow_blinks": false},
        ]))
        .unwrap();
        let lights = &profile.main_device().start_lights;
        assert_eq!(
            lights
                .iter()
                .map(StartLight::light_type)
                .collect::<Vec<_>>(),
            [LightType::F1, LightType::TrafficLight, LightType::DragTree]
        );
        assert_eq!(
            lights[2],
            StartLight::Outputs {
                light_type: LightType::DragTree,
                red: vec![LampOutput {
                    output: 7,
                    on: Level::Low
                }],
                green: Some(lamp(11)),
                yellow: None,
                ambers: vec![lamp(8), lamp(9), lamp(10)],
                yellow_blinks: false,
            }
        );
        let written = profile.to_json();
        let file: Value = serde_json::from_str(&written).unwrap();
        let types: Vec<&Value> = file["devices"][0]["start_lights"]
            .as_array()
            .unwrap()
            .iter()
            .map(|light| &light["type"])
            .collect();
        // Five-light start lights are the default and not written.
        assert_eq!(
            types,
            [&Value::Null, &json!("traffic_light"), &json!("drag_tree")]
        );
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));

        let leds = with_led_light(
            json!({"kind": "adalight", "port": "COM3"}),
            json!({"kind": "leds", "type": "drag_tree",
                   "shape": {"kind": "strip", "leds": 10},
                   "red": [[10]], "ambers": [[1, 2], [3, 4], []], "green": [8, 9]}),
        )
        .unwrap();
        assert_eq!(
            leds.devices[1].start_lights,
            [StartLight::Leds(LedLight {
                light_type: LightType::DragTree,
                shape: LedShape::Strip { leds: 10 },
                red: vec![vec![10]],
                green: vec![8, 9],
                yellow: vec![],
                ambers: vec![vec![1, 2], vec![3, 4], vec![]],
                yellow_blinks: true,
                brightness: LED_BRIGHTNESS,
            })]
        );
        let written = leds.to_json();
        let file: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(file["devices"][1]["start_lights"][0]["type"], "drag_tree");
        assert_eq!(TrackProfile::from_json("home", &written), Ok(leds));
        assert!(
            with_lights(json!([{"kind": "outputs", "type": "christmas_tree",
                                "green": {"output": 3, "on": "high"}}]))
            .is_err()
        );
    }

    #[test]
    fn each_type_of_start_light_has_its_own_lamps() {
        let out = |output: u8| json!({"output": output, "on": "high"});
        let reds = |count: u8| json!((3..3 + count).map(out).collect::<Vec<_>>());
        let ambers = |count: u8| json!((10..10 + count).map(out).collect::<Vec<_>>());
        let message = |light: Value| match with_lights(json!([light])) {
            Err(ProfileError::Invalid(message)) => message,
            other => panic!("{other:?}"),
        };
        for valid in [
            json!({"kind": "outputs", "red": reds(5), "yellow": out(9)}),
            json!({"kind": "outputs", "type": "traffic_light", "red": reds(1),
                   "yellow": out(9), "green": out(8)}),
            json!({"kind": "outputs", "type": "drag_tree", "red": reds(1),
                   "ambers": ambers(3), "green": out(8)}),
            // Fewer lamps, as with every type.
            json!({"kind": "outputs", "type": "drag_tree", "ambers": ambers(1)}),
            json!({"kind": "outputs", "type": "traffic_light", "green": out(8)}),
        ] {
            assert!(with_lights(json!([valid.clone()])).is_ok(), "{valid}");
        }
        for (light, expected) in [
            (
                json!({"kind": "outputs", "red": reds(6)}),
                "device \"main\": start light 1 has at most 5 red lights",
            ),
            (
                json!({"kind": "outputs", "red": reds(1), "ambers": ambers(1)}),
                "device \"main\": start light 1 has ambers, which only a drag tree has",
            ),
            (
                json!({"kind": "outputs", "type": "traffic_light", "red": reds(2)}),
                "device \"main\": start light 1 is a traffic light, which has at most 1 red light",
            ),
            (
                json!({"kind": "outputs", "type": "traffic_light", "red": reds(1),
                       "ambers": ambers(1)}),
                "device \"main\": start light 1 has ambers, which only a drag tree has",
            ),
            (
                json!({"kind": "outputs", "type": "drag_tree", "red": reds(2)}),
                "device \"main\": start light 1 is a drag tree, which has at most 1 red light",
            ),
            (
                json!({"kind": "outputs", "type": "drag_tree", "ambers": ambers(4)}),
                "device \"main\": start light 1 is a drag tree, which has at most 3 ambers",
            ),
            (
                json!({"kind": "outputs", "type": "drag_tree", "ambers": ambers(3),
                       "yellow": out(9)}),
                "device \"main\": start light 1 is a drag tree, which has ambers instead of a \
                 yellow light",
            ),
            (
                json!({"kind": "outputs", "type": "drag_tree", "ambers": []}),
                "device \"main\": start light 1 needs at least one light",
            ),
        ] {
            assert_eq!(message(light.clone()), expected, "{light}");
        }
    }

    #[test]
    fn each_type_of_led_light_has_its_own_lamps() {
        let port = || json!({"kind": "adalight", "port": "COM3"});
        let light = |fields: Value| {
            let mut light = json!({"kind": "leds", "shape": {"kind": "strip", "leds": 10}});
            light
                .as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            with_led_light(port(), light)
        };
        for valid in [
            json!({"red": [[1], [2], [3], [4], [5]], "yellow": [6]}),
            json!({"type": "traffic_light", "red": [[1]], "yellow": [2], "green": [3]}),
            json!({"type": "drag_tree", "red": [[1]], "ambers": [[2], [3], [4]],
                   "green": [5]}),
        ] {
            assert!(light(valid.clone()).is_ok(), "{valid}");
        }
        for (fields, expected) in [
            (
                json!({"red": [[1], [2], [3], [4], [5], [6]]}),
                "device \"leds\": the start light has at most 5 red lights",
            ),
            (
                json!({"green": [1], "ambers": [[2]]}),
                "device \"leds\": the start light has ambers, which only a drag tree has",
            ),
            (
                json!({"type": "traffic_light", "red": [[1], [2]]}),
                "device \"leds\": the start light is a traffic light, which has at most 1 red \
                 light",
            ),
            (
                json!({"type": "drag_tree", "red": [[1], []], "green": [3]}),
                "device \"leds\": the start light is a drag tree, which has at most 1 red light",
            ),
            (
                json!({"type": "drag_tree", "ambers": [[1], [2], [3], [4]]}),
                "device \"leds\": the start light is a drag tree, which has at most 3 ambers",
            ),
            (
                json!({"type": "drag_tree", "ambers": [[1]], "yellow": [2]}),
                "device \"leds\": the start light is a drag tree, which has ambers instead of a \
                 yellow light",
            ),
            // An amber's LEDs are checked as a red's.
            (
                json!({"type": "drag_tree", "ambers": [[11]]}),
                "device \"leds\": the start light has LEDs 1 to 10, not 11",
            ),
            (
                json!({"type": "drag_tree", "ambers": [[2, 2]]}),
                "device \"leds\": the start light names LED 2 twice in one lamp",
            ),
            (
                json!({"type": "drag_tree", "ambers": [[], []]}),
                "device \"leds\": the start light needs at least one light",
            ),
        ] {
            match light(fields.clone()) {
                Err(ProfileError::Invalid(message)) => assert_eq!(message, expected, "{fields}"),
                other => panic!("{fields}: {other:?}"),
            }
        }
    }

    #[test]
    fn ambers_count_in_the_outputs_used_twice() {
        let drag = |ambers: Value, green: Value| {
            with_lights(json!([{"kind": "outputs", "type": "drag_tree",
                                "ambers": ambers, "green": green}]))
        };
        let out = |output: u8| json!({"output": output, "on": "high"});
        assert!(drag(json!([out(5), out(6), out(7)]), out(8)).is_ok());
        for (ambers, green) in [
            // A lane's power relay, the light's green, another amber.
            (json!([out(1)]), out(8)),
            (json!([out(5)]), out(5)),
            (json!([out(5), out(5)]), out(8)),
        ] {
            match drag(ambers.clone(), green) {
                Err(ProfileError::Invalid(message)) => {
                    assert!(message.contains("is used twice"), "{ambers}: {message}");
                }
                other => panic!("{ambers}: {other:?}"),
            }
        }
        // Also against another light's lamp, and beyond the device's range.
        assert!(invalid(with_lights(json!([
            {"kind": "outputs", "green": out(5)},
            {"kind": "outputs", "type": "drag_tree", "ambers": [out(5)]},
        ]))));
        match drag(json!([out(17)]), out(8)) {
            Err(ProfileError::Invalid(message)) => {
                assert_eq!(
                    message,
                    "amber start light: outputs of device \"main\" are 1 to 16"
                );
            }
            other => panic!("{other:?}"),
        }
    }

    fn no_sensor_json() -> Value {
        let mut value = wired_track_json();
        value["lanes"][1].as_object_mut().unwrap().remove("sensor");
        value
    }

    #[test]
    fn track_profile_gives_race_settings() {
        let settings = track(track_json()).unwrap().settings();
        assert_eq!(settings.first_pass, FirstPass::CompletesLap);
        assert_eq!(
            settings.lanes,
            [
                LaneSettings::new(Duration::from_millis(1_500)),
                LaneSettings::new(Duration::from_secs(2)),
            ]
        );
        let mut before = track_json();
        before["grid"] = json!("before_line");
        assert_eq!(
            track(before).unwrap().settings().first_pass,
            FirstPass::StartsTiming
        );
    }

    #[test]
    fn rejects_files_that_are_not_track_profiles() {
        assert!(matches!(
            TrackProfile::from_json("x", "not json"),
            Err(ProfileError::Json(_))
        ));
        assert!(matches!(
            track(race_json()),
            Err(ProfileError::WrongFormat { .. })
        ));
        let mut newer = track_json();
        newer["version"] = json!(3);
        assert_eq!(track(newer), Err(ProfileError::UnsupportedVersion(3)));
    }

    #[test]
    fn refuses_track_profiles_of_format_version_1() {
        let old = json!({
            "format": "slotpilot.track",
            "version": 1,
            "name": "Old",
            "grid": "past_line",
            "lanes": [{"color": "#3b82f6", "min_lap_s": 1.5}],
            "controller": {"kind": "simulator"},
        });
        let refused = track(old);
        assert_eq!(refused, Err(ProfileError::RetiredTrackVersion(1)));
        assert_eq!(
            refused.unwrap_err().to_string(),
            "track profiles of format version 1 are no longer read (format 2 has a list of \
             devices); create the profile anew"
        );
    }

    /// `count` lanes, each with a sensor of its own, on `controller`.
    fn track_with_lanes(count: usize, controller: Value) -> Value {
        let mut value = track_json();
        value["lanes"] = (1..=count)
            .map(|input| {
                json!({"color": "#3b82f6", "min_lap_s": 1, "sensor": {"device": "main", "input": input, "active": "low"}})
            })
            .collect();
        value["devices"][0]["connection"] = controller;
        value
    }

    fn add_device(track: &mut Value, device: Value) {
        track["devices"].as_array_mut().unwrap().push(device);
    }

    /// `wired_track_json` with a second device, `relays`, an OSRP device
    /// on the network that is not the main one.
    fn two_devices_json() -> Value {
        let mut value = wired_track_json();
        add_device(
            &mut value,
            json!({"id": "relays", "name": "Relays",
                   "connection": {"kind": "osrp_tcp", "host": "relays.local"}}),
        );
        value
    }

    #[test]
    fn a_device_id_is_short_and_plain() {
        for good in ["a", "due", "relay-board_2", "0", &"x".repeat(32)] {
            let id = DeviceId::new(good).unwrap();
            assert_eq!(id.as_str(), good);
            assert_eq!(id.to_string(), good);
        }
        for bad in [
            "",
            "Due",
            "-due",
            "_due",
            "due board",
            "düe",
            &"x".repeat(33),
        ] {
            assert_eq!(DeviceId::new(bad), None, "{bad}");
        }
        assert_eq!(
            serde_json::to_value(DeviceId::new("due").unwrap()).unwrap(),
            json!("due")
        );
        assert!(serde_json::from_value::<DeviceId>(json!("Due")).is_err());
    }

    #[test]
    fn reads_and_writes_several_devices() {
        let mut value = two_devices_json();
        value["devices"][1]["on_failure"] = json!("warn");
        value["lanes"][0]["chaos_button"]["device"] = json!("relays");
        value["chaos_buttons"] = json!([{"device": "relays", "input": 1, "active": "low"}]);
        let profile = track(value).unwrap();
        let relays = DeviceId::new("relays").unwrap();
        assert_eq!(profile.devices.len(), 2);
        assert_eq!(profile.main_device().id, main());
        let second = profile.device(relays).unwrap();
        assert!(!second.main);
        assert_eq!(second.on_failure, OnFailure::Warn);
        assert_eq!(profile.lanes[0].chaos_button.unwrap().device, relays);
        assert_eq!(profile.chaos_buttons[0].device, relays);
        // The same number on another device is another pin.
        assert_eq!(profile.lanes[0].sensor.unwrap().input, 1);
        assert_eq!(profile.lanes[1].power.unwrap().output, 2);
        let written = profile.to_json();
        let file: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(file["devices"][1]["on_failure"], "warn");
        assert!(file["devices"][1].get("main").is_none());
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn tells_which_devices_pins_and_start_lights_are_on() {
        let relays = DeviceId::new("relays").unwrap();
        assert_eq!(track(track_json()).unwrap().devices_in_use(), []);
        assert_eq!(
            track(two_devices_json()).unwrap().devices_in_use(),
            [main()]
        );
        let pins = [
            ("lanes/1/power/device", json!("relays")),
            ("lanes/1/chaos_button/device", json!("relays")),
            (
                "lanes/1/timing_points",
                json!([{"sensor": {"device": "relays", "input": 9, "active": "low"}}]),
            ),
            (
                "lanes/1/refuel",
                json!({"kind": "sensor", "sensor": {"device": "relays", "input": 9, "active": "low"}}),
            ),
            (
                "lanes/1/speed_trap",
                json!({"kind": "sensors", "distance_cm": 5,
                       "entry": {"device": "relays", "input": 9, "active": "low"},
                       "exit": {"device": "relays", "input": 10, "active": "low"}}),
            ),
            (
                "chaos_buttons",
                json!([{"device": "relays", "input": 9, "active": "low"}]),
            ),
            (
                "devices/1/start_lights",
                json!([{"kind": "outputs", "green": {"output": 1, "on": "high"}}]),
            ),
        ];
        for (path, value) in pins {
            let mut file = two_devices_json();
            let mut target = &mut file;
            for part in path.split('/') {
                target = match part.parse::<usize>() {
                    Ok(index) => &mut target[index],
                    Err(_) => &mut target[part],
                };
            }
            *target = value;
            let profile = track(file).unwrap();
            assert_eq!(profile.devices_in_use(), [main(), relays], "{path}");
        }
    }

    #[test]
    fn a_device_pauses_the_race_on_failure_unless_it_says_otherwise() {
        let profile = track(two_devices_json()).unwrap();
        assert!(
            profile
                .devices
                .iter()
                .all(|device| device.on_failure == OnFailure::Pause)
        );
        assert!(!profile.to_json().contains("on_failure"));
        // The main device may say so too, without effect.
        let mut value = two_devices_json();
        value["devices"][0]["on_failure"] = json!("warn");
        assert_eq!(
            track(value.clone()).unwrap().main_device().on_failure,
            OnFailure::Warn
        );
        value["devices"][0]["on_failure"] = json!("stop");
        assert!(track(value).is_err());
    }

    #[test]
    fn a_track_has_1_to_max_devices_devices() {
        let mut none = track_json();
        none["devices"] = json!([]);
        assert_eq!(
            track(none),
            Err(ProfileError::Invalid(format!(
                "a track has 1 to {MAX_DEVICES} devices, not 0"
            )))
        );
        let mut most = track_json();
        for number in 1..MAX_DEVICES {
            add_device(
                &mut most,
                json!({"id": format!("d{number}"), "name": format!("D{number}"),
                       "connection": {"kind": "legacy_usb_box", "box_number": number}}),
            );
        }
        assert_eq!(track(most.clone()).unwrap().devices.len(), MAX_DEVICES);
        add_device(
            &mut most,
            json!({"id": "one-more", "name": "One more",
                   "connection": {"kind": "legacy_usb_box"}}),
        );
        assert!(invalid(track(most)));
        let mut missing = track_json();
        missing.as_object_mut().unwrap().remove("devices");
        assert!(track(missing).is_err());
    }

    #[test]
    fn device_ids_and_names_are_unique() {
        let with = |id: &str, name: &str| {
            let mut value = two_devices_json();
            value["devices"][1]["id"] = json!(id);
            value["devices"][1]["name"] = json!(name);
            track(value)
        };
        assert!(with("relays", "Relays").is_ok());
        assert_eq!(
            with("main", "Relays"),
            Err(ProfileError::Invalid(
                "device id \"main\" is used twice".into()
            ))
        );
        // Names ignore case and surrounding blanks.
        assert_eq!(
            with("relays", " mAIN "),
            Err(ProfileError::Invalid(
                "device name \"mAIN\" is used twice".into()
            ))
        );
        assert!(invalid(with("relays", "  ")));
        assert!(matches!(
            with("Relays", "Relays"),
            Err(ProfileError::Json(_))
        ));
        assert!(matches!(with("", "Relays"), Err(ProfileError::Json(_))));
        let mut no_name = two_devices_json();
        no_name["devices"][1]
            .as_object_mut()
            .unwrap()
            .remove("name");
        assert!(track(no_name).is_err());
        let mut no_connection = two_devices_json();
        no_connection["devices"][1]
            .as_object_mut()
            .unwrap()
            .remove("connection");
        assert!(track(no_connection).is_err());
        let mut unknown = two_devices_json();
        unknown["devices"][1]["port"] = json!("COM3");
        assert!(track(unknown).is_err());
    }

    #[test]
    fn exactly_one_device_is_the_main_device() {
        let mut two = two_devices_json();
        two["devices"][1]["main"] = json!(true);
        assert_eq!(
            track(two),
            Err(ProfileError::Invalid(
                "exactly one device is the main device, not 2".into()
            ))
        );
        let mut none = two_devices_json();
        none["devices"][0]["main"] = json!(false);
        assert_eq!(
            track(none),
            Err(ProfileError::Invalid(
                "exactly one device is the main device, not 0".into()
            ))
        );
        // Any device with a clock may be: every kind so far has one.
        let mut other = two_devices_json();
        other["devices"][0]["main"] = json!(false);
        other["devices"][1]["main"] = json!(true);
        assert_eq!(track(other).unwrap().main_device().id.as_str(), "relays");
        for controller in [
            json!({"kind": "simulator"}),
            json!({"kind": "legacy_arduino_due", "port": "COM3"}),
            json!({"kind": "legacy_usb_box"}),
            json!({"kind": "osrp_serial", "port": "COM3"}),
            json!({"kind": "osrp_tcp", "uid": "AB"}),
            json!({"kind": "osrp_ble", "uid": "AB"}),
        ] {
            let choice: ControllerChoice = serde_json::from_value(controller).unwrap();
            assert!(choice.has_clock(), "{choice:?}");
        }
    }

    #[test]
    fn a_track_has_at_most_one_simulator() {
        let mut value = track_json();
        add_device(
            &mut value,
            json!({"id": "sim2", "name": "Simulator 2", "connection": {"kind": "simulator"}}),
        );
        assert_eq!(
            track(value),
            Err(ProfileError::Invalid(
                "a track has at most one simulator, not 2".into()
            ))
        );
        // Beside real devices it may be the main device or not.
        let mut beside = two_devices_json();
        beside["devices"][1]["connection"] = json!({"kind": "simulator"});
        assert!(track(beside).is_ok());
    }

    #[test]
    fn only_a_device_that_pauses_the_race_switches_lane_power() {
        let mut warns = two_devices_json();
        warns["devices"][1]["on_failure"] = json!("warn");
        warns["lanes"][1]["power"]["device"] = json!("relays");
        assert_eq!(
            track(warns.clone()),
            Err(ProfileError::Invalid(
                "device \"relays\" switches lane power and must pause the race when it fails \
                 (on_failure: pause)"
                    .into()
            ))
        );
        let mut pauses = warns.clone();
        pauses["devices"][1]["on_failure"] = json!("pause");
        assert!(track(pauses).is_ok());
        // Without relays it may only warn.
        let mut chaos_only = two_devices_json();
        chaos_only["devices"][1]["on_failure"] = json!("warn");
        chaos_only["chaos_buttons"] = json!([{"device": "relays", "input": 1, "active": "low"}]);
        assert!(track(chaos_only).is_ok());
        // The main device's failure pauses the race whatever it says.
        let mut main_warns = wired_track_json();
        main_warns["devices"][0]["on_failure"] = json!("warn");
        assert!(track(main_warns).is_ok());
    }

    #[test]
    fn no_two_devices_share_a_connection() {
        let shared = |first: Value, second: Value| {
            let mut value = two_devices_json();
            value["devices"][0]["connection"] = first;
            value["devices"][1]["connection"] = second;
            track(value)
        };
        let refused = Err(ProfileError::Invalid(
            "devices \"main\" and \"relays\" have the same connection".into(),
        ));
        let due = |port: &str| json!({"kind": "legacy_arduino_due", "port": port});
        let osrp_serial = |port: &str| json!({"kind": "osrp_serial", "port": port});
        let usb_box = |number: Option<u8>| match number {
            Some(number) => json!({"kind": "legacy_usb_box", "box_number": number}),
            None => json!({"kind": "legacy_usb_box"}),
        };
        let tcp_host =
            |host: &str, port: u16| json!({"kind": "osrp_tcp", "host": host, "port": port});
        let tcp_uid = |uid: &str| json!({"kind": "osrp_tcp", "uid": uid});
        let ble = |uid: &str| json!({"kind": "osrp_ble", "uid": uid});
        for (first, second) in [
            (due("/dev/ttyACM0"), due("/dev/ttyACM0")),
            (due("/dev/ttyACM0"), osrp_serial("/dev/ttyACM0")),
            (due("COM3"), osrp_serial("com3")),
            (due(r"\\.\COM3"), osrp_serial("COM3")),
            (due("/dev/tty.usbmodem1"), osrp_serial("/dev/cu.usbmodem1")),
            (usb_box(Some(2)), usb_box(Some(2))),
            (usb_box(None), usb_box(None)),
            (
                tcp_host("relays.local", 7350),
                tcp_host("relays.local", 7350),
            ),
            (tcp_uid("A1B2"), tcp_uid("a1b2")),
            (tcp_uid("A1B2"), ble("A1B2")),
            (ble("A1B2"), ble("A1B2")),
        ] {
            assert_eq!(
                shared(first.clone(), second.clone()),
                refused,
                "{first} {second}"
            );
        }
        for (first, second) in [
            (due("/dev/ttyACM0"), due("/dev/ttyACM1")),
            (due("COM3"), osrp_serial("COM4")),
            (usb_box(Some(1)), usb_box(Some(2))),
            (usb_box(None), usb_box(Some(2))),
            (
                tcp_host("relays.local", 7350),
                tcp_host("relays.local", 7351),
            ),
            (tcp_host("a.local", 7350), tcp_host("b.local", 7350)),
            (tcp_uid("A1B2"), tcp_uid("A1B3")),
            (tcp_uid("A1B2"), ble("C3D4")),
            (due("/dev/ttyACM0"), tcp_uid("A1B2")),
        ] {
            assert!(
                shared(first.clone(), second.clone()).is_ok(),
                "{first} {second}"
            );
        }
    }

    #[test]
    fn every_pin_names_a_device_of_the_track() {
        for (path, pin) in [
            (
                "sensor",
                json!({"device": "nowhere", "input": 9, "active": "low"}),
            ),
            (
                "power",
                json!({"device": "nowhere", "output": 9, "on": "low"}),
            ),
            (
                "chaos_button",
                json!({"device": "nowhere", "input": 9, "active": "low"}),
            ),
        ] {
            let mut value = two_devices_json();
            value["lanes"][0][path] = pin;
            assert_eq!(
                track(value),
                Err(ProfileError::Invalid(format!(
                    "lane 1{}: there is no device \"nowhere\"",
                    if path == "power" { ": power" } else { "" }
                )))
            );
        }
        let mut chaos = two_devices_json();
        chaos["chaos_buttons"] = json!([{"device": "nowhere", "input": 9, "active": "low"}]);
        assert!(invalid(track(chaos)));
        let mut refuel = two_devices_json();
        refuel["lanes"][0]["refuel"] = json!({"kind": "sensor",
            "sensor": {"device": "nowhere", "input": 9, "active": "low"}});
        assert!(invalid(track(refuel)));
        // Every pin names one.
        let mut unnamed = two_devices_json();
        unnamed["lanes"][0]["sensor"] = json!({"input": 9, "active": "low"});
        assert!(matches!(track(unnamed), Err(ProfileError::Json(_))));
    }

    #[test]
    fn every_pin_lies_within_its_devices_range() {
        // The Arduino Due has no input above 64 and no output above 16;
        // the OSRP device beside it has up to 128 of each.
        let mut value = two_devices_json();
        value["lanes"][0]["sensor"] = json!({"device": "relays", "input": 128, "active": "low"});
        value["lanes"][0]["power"] = json!({"device": "relays", "output": 128, "on": "high"});
        assert!(track(value.clone()).is_ok());
        value["lanes"][0]["sensor"]["device"] = json!("main");
        assert_eq!(
            track(value.clone()),
            Err(ProfileError::Invalid(
                "lane 1: inputs of device \"main\" are 1 to 64".into()
            ))
        );
        value["lanes"][0]["sensor"]["input"] = json!(9);
        value["lanes"][0]["power"]["device"] = json!("main");
        assert_eq!(
            track(value),
            Err(ProfileError::Invalid(
                "lane 1: power: outputs of device \"main\" are 1 to 16".into()
            ))
        );
        // Lamps of a start light are in their own device's range.
        let mut lamps = two_devices_json();
        lamps["devices"][1]["start_lights"] =
            json!([{"kind": "outputs", "green": {"output": 100, "on": "high"}}]);
        assert!(track(lamps.clone()).is_ok());
        lamps["devices"][0]["start_lights"] = lamps["devices"][1]["start_lights"].clone();
        assert!(invalid(track(lamps)));
    }

    #[test]
    fn each_pin_of_a_device_is_used_once() {
        // The same number on two devices is fine.
        let mut value = two_devices_json();
        value["chaos_buttons"] = json!([{"device": "relays", "input": 1, "active": "low"}]);
        value["devices"][1]["start_lights"] =
            json!([{"kind": "outputs", "green": {"output": 1, "on": "high"}}]);
        assert!(track(value.clone()).is_ok());
        // Twice on one is not.
        value["chaos_buttons"][0]["device"] = json!("main");
        assert_eq!(
            track(value),
            Err(ProfileError::Invalid(
                "input 1 of device \"main\" is used twice".into()
            ))
        );
        let mut lamp = two_devices_json();
        lamp["lanes"][0]["power"]["device"] = json!("relays");
        lamp["devices"][1]["start_lights"] =
            json!([{"kind": "outputs", "green": {"output": 1, "on": "high"}}]);
        assert_eq!(
            track(lamp),
            Err(ProfileError::Invalid(
                "output 1 of device \"relays\" is used twice".into()
            ))
        );
    }

    #[test]
    fn a_speed_trap_and_a_refuel_zone_have_their_sensors_on_one_device() {
        let pin =
            |device: &str, input: u8| json!({"device": device, "input": input, "active": "low"});
        let mut value = two_devices_json();
        value["lanes"][0]["speed_trap"] = json!({"kind": "sensors", "entry": pin("relays", 5), "exit": pin("relays", 6), "distance_cm": 50});
        value["lanes"][1]["refuel"] =
            json!({"kind": "zone", "entry": pin("relays", 7), "exit": pin("relays", 8)});
        // Each pair on a device other than the main one is fine.
        assert!(track(value.clone()).is_ok());

        let mut trap = value.clone();
        trap["lanes"][0]["speed_trap"]["exit"] = pin("main", 20);
        assert_eq!(
            track(trap),
            Err(ProfileError::Invalid(
                "lane 1: speed_trap: entry and exit must be on one device".into()
            ))
        );
        let mut zone = value;
        zone["lanes"][1]["refuel"]["entry"] = pin("main", 20);
        assert_eq!(
            track(zone),
            Err(ProfileError::Invalid(
                "lane 2: refuel: entry and exit must be on one device".into()
            ))
        );
    }

    #[test]
    fn all_devices_together_have_at_most_max_start_lights_start_lights() {
        let light =
            |output: u8| json!({"kind": "outputs", "green": {"output": output, "on": "high"}});
        let mut value = two_devices_json();
        value["devices"][0]["start_lights"] = json!((3..=10).map(light).collect::<Vec<_>>());
        value["devices"][1]["start_lights"] = json!((1..=8).map(light).collect::<Vec<_>>());
        assert!(track(value.clone()).is_ok());
        value["devices"][1]["start_lights"] = json!((1..=9).map(light).collect::<Vec<_>>());
        assert_eq!(
            track(value),
            Err(ProfileError::Invalid(format!(
                "all devices together have at most {MAX_START_LIGHTS} start lights, not 17"
            )))
        );
    }

    #[test]
    fn the_main_device_decides_whether_sensors_are_needed() {
        // A real main device needs a sensor on every lane, wherever it is.
        let mut value = no_sensor_json();
        value["lanes"][1]["sensor"] = json!({"device": "relays", "input": 2, "active": "low"});
        add_device(
            &mut value,
            json!({"id": "relays", "name": "Relays", "connection": {"kind": "simulator"}}),
        );
        assert!(track(value.clone()).is_ok());
        value["lanes"][1].as_object_mut().unwrap().remove("sensor");
        assert_eq!(
            track(value.clone()),
            Err(ProfileError::Invalid(
                "lane 2: needs a sensor, as the main device is not the simulator".into()
            ))
        );
        // With the simulator as the main device none is, even beside a
        // real device.
        value["devices"][0]["main"] = json!(false);
        value["devices"][1]["main"] = json!(true);
        assert!(track(value).is_ok());
    }

    #[test]
    fn a_track_has_1_to_max_lanes_lanes() {
        let osrp = json!({"kind": "osrp_serial", "port": "COM3"});
        assert_eq!(MAX_LANES, 16);
        assert_eq!(
            track(track_with_lanes(MAX_LANES, osrp.clone()))
                .unwrap()
                .lanes
                .len(),
            MAX_LANES
        );
        assert_eq!(
            track(track_with_lanes(MAX_LANES + 1, osrp.clone())),
            Err(ProfileError::Invalid(format!(
                "a track has 1 to {MAX_LANES} lanes, not {}",
                MAX_LANES + 1
            )))
        );
        assert!(invalid(track(track_with_lanes(0, osrp))));
    }

    #[test]
    fn the_simulator_runs_only_as_many_lanes_as_it_has() {
        let simulator = json!({"kind": "simulator"});
        assert!(track(track_with_lanes(SIMULATOR_LANES, simulator.clone())).is_ok());
        let refused = Err(ProfileError::Invalid(format!(
            "the simulator has at most {SIMULATOR_LANES} lanes, not {}",
            SIMULATOR_LANES + 1
        )));
        assert_eq!(
            track(track_with_lanes(SIMULATOR_LANES + 1, simulator.clone())),
            refused
        );
        // Whatever the other devices are, as long as it is the main one.
        let mut with_relays = track_with_lanes(SIMULATOR_LANES + 1, simulator.clone());
        add_device(
            &mut with_relays,
            json!({"id": "relays", "name": "Relays",
                   "connection": {"kind": "osrp_tcp", "host": "relays.local"}}),
        );
        assert_eq!(track(with_relays.clone()), refused);
        // A real main device runs more, even with the simulator beside it.
        with_relays["devices"][0]["main"] = json!(false);
        with_relays["devices"][1]["main"] = json!(true);
        assert!(track(with_relays).is_ok());
    }

    #[test]
    fn reads_and_writes_a_lane_length_in_centimetres() {
        let mut value = track_json();
        value["lanes"][0]["length_cm"] = json!(1235);
        let profile = track(value).unwrap();
        assert_eq!(profile.lanes[0].length_cm, Some(1235));
        // Optional: a lane without one has none.
        assert_eq!(profile.lanes[1].length_cm, None);

        let written: Value = serde_json::from_str(&profile.to_json()).unwrap();
        assert_eq!(written["lanes"][0]["length_cm"], json!(1235));
        assert!(written["lanes"][1].get("length_cm").is_none());
    }

    #[test]
    fn reads_a_race_profile() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.id, "short");
        assert_eq!(profile.name, "Short lap race");
        assert_eq!(
            profile.rules,
            RaceRules {
                driving_style: None,
                tires: None,
                rain: None,
                stop_and_go: Default::default(),
                ranking: Default::default(),
                knockout: None,
                mode: RaceMode::Laps(10),
                finish_rule: FinishRule::AfterLeader,
                pause: PauseRules {
                    running_lap: RunningLapOnPause::Restart,
                    race_clock: RaceClockOnPause::Stops,
                },
                fuel: None,
            }
        );
    }

    #[test]
    fn reads_a_time_race_profile() {
        let mut value = race_json();
        value["mode"] = json!({"kind": "time", "duration_s": 300});
        value["finish"] = json!("each_driver");
        value["pause"] = json!({"running_lap": "continue", "race_clock": "runs"});
        let rules = race(value).unwrap().rules;
        assert_eq!(rules.mode, RaceMode::Time(Duration::from_secs(300)));
        assert_eq!(rules.finish_rule, FinishRule::EachDriver);
        assert_eq!(rules.pause.running_lap, RunningLapOnPause::Continue);
        assert_eq!(rules.pause.race_clock, RaceClockOnPause::Runs);
    }

    #[test]
    fn practice_and_qualifying_have_defaults() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.practice, PracticeSettings::default());
        assert_eq!(profile.practice.ranking, PracticeRanking::BestLap);
        assert_eq!(profile.practice.end, PracticeEnd::Open);
        assert_eq!(
            profile.qualifying.length,
            QualifyingLength::Time(Duration::from_secs(120))
        );
        assert_eq!(profile.qualifying.style, QualifyingStyle::Simultaneous);
    }

    #[test]
    fn reads_practice_and_qualifying_settings() {
        let mut value = race_json();
        value["practice"] = json!({"ranking": "laps", "time_limit_s": 600});
        value["qualifying"] = json!({
            "length": {"kind": "laps", "laps": 5},
            "format": "one_at_a_time",
            "lane": 2,
        });
        let profile = race(value).unwrap();
        assert_eq!(profile.practice.ranking, PracticeRanking::Laps);
        assert_eq!(
            profile.practice.end,
            PracticeEnd::TimeLimit(Duration::from_secs(600))
        );
        assert_eq!(profile.qualifying.length, QualifyingLength::Laps(5));
        // Lanes count from 1 in the file, from 0 in the program.
        assert_eq!(
            profile.qualifying.style,
            QualifyingStyle::OneAtATime { lane: 1 }
        );
        // The race's pause rules apply to practice and qualifying too.
        assert_eq!(profile.practice_rules().pause, profile.rules.pause);
        assert_eq!(profile.qualifying_rules().pause, profile.rules.pause);
        assert_eq!(profile.qualifying_rules().length, QualifyingLength::Laps(5));
    }

    #[test]
    fn a_race_without_a_meeting_has_one_driver_per_lane() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.meeting, None);
        assert_eq!(profile.meeting_rules(), None);
        let mut value = race_json();
        value["meeting"] = Value::Null;
        assert_eq!(race(value).unwrap().meeting, None);
    }

    #[test]
    fn reads_a_rotation_meeting() {
        let mut value = race_json();
        value["meeting"] = json!({"format": "rotation", "rotation": "alternating"});
        let profile = race(value).unwrap();
        let format = MeetingFormat::Rotation {
            rotation: LaneRotation::Alternating,
        };
        assert_eq!(profile.meeting, Some(format));
        assert_eq!(
            profile.meeting_rules(),
            Some(MeetingRules {
                race: profile.rules.clone(),
                format
            })
        );
    }

    #[test]
    fn reads_a_meeting_with_heats_and_a_final() {
        let mut value = race_json();
        value["meeting"] = json!({"format": "heats_and_final", "seeding": "spread"});
        assert_eq!(
            race(value.clone()).unwrap().meeting,
            Some(MeetingFormat::HeatsAndFinal {
                seeding: GroupSeeding::Spread,
                heat_rotation: None,
                finalists: None,
                final_rotation: None,
            })
        );
        value["meeting"] = json!({
            "format": "heats_and_final",
            "seeding": "consecutive",
            "heat_rotation": "sequential",
            "finalists": 3,
            "final_rotation": "alternating",
        });
        assert_eq!(
            race(value).unwrap().meeting,
            Some(MeetingFormat::HeatsAndFinal {
                seeding: GroupSeeding::Consecutive,
                heat_rotation: Some(LaneRotation::Sequential),
                finalists: Some(3),
                final_rotation: Some(LaneRotation::Alternating),
            })
        );
    }

    #[test]
    fn the_scale_is_optional_and_written_back() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.scale, None);
        assert!(!profile.to_json().contains("scale"));
        let mut value = race_json();
        value["scale"] = json!(32);
        let profile = race(value).unwrap();
        assert_eq!(profile.scale, Some(32));
        let written: Value = serde_json::from_str(&profile.to_json()).unwrap();
        assert_eq!(written["scale"], json!(32));
        for scale in [json!(0), json!(1001), json!(24.5), json!("1:32")] {
            let mut value = race_json();
            value["scale"] = scale.clone();
            assert!(race(value).is_err(), "{scale}");
        }
    }

    #[test]
    fn penalties_default_to_none_and_standard_stop_and_go() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.penalties, PenaltySettings::default());
        assert_eq!(profile.rules.stop_and_go, StopAndGoRules::default());
        assert!(!profile.to_json().contains("penalties"));
    }

    #[test]
    fn reads_every_penalty_setting() {
        let mut value = race_json();
        value["penalties"] = json!({
            "stop_and_go": {"stand_s": 3, "within_laps": 2, "replacement_s": 12.5},
            "catalog": [
                {"name": "Pushing", "penalty": {"kind": "time", "time_s": 5}},
                {"name": "Cutting", "penalty": {"kind": "laps", "laps": 1}},
                {"name": "Drive-through", "penalty": {"kind": "stop_and_go"}},
                {"name": "Black flag", "penalty": {"kind": "disqualified"}},
            ],
            "false_start": {"kind": "time", "time_s": 10},
            "chaos": {"kind": "stop_and_go"},
        });
        let profile = race(value).unwrap();
        assert_eq!(
            profile.rules.stop_and_go,
            StopAndGoRules {
                stand: Duration::from_secs(3),
                within_laps: 2,
                replacement: Duration::from_millis(12_500),
            }
        );
        let catalog: Vec<_> = profile
            .penalties
            .catalog
            .iter()
            .map(|named| (named.name.as_str(), named.penalty))
            .collect();
        assert_eq!(
            catalog,
            [
                ("Pushing", Penalty::Time(Duration::from_secs(5))),
                ("Cutting", Penalty::Laps(1)),
                ("Drive-through", Penalty::StopAndGo),
                ("Black flag", Penalty::Disqualified),
            ]
        );
        assert_eq!(
            profile.penalties.false_start,
            Some(Penalty::Time(Duration::from_secs(10)))
        );
        assert_eq!(profile.penalties.chaos, Some(Penalty::StopAndGo));
        let written = profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
    }

    #[test]
    fn pit_stops_count_from_a_second_by_default_without_limits() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.pit_stops, PitStopSettings::default());
        assert_eq!(profile.pit_stops.min_stand, Duration::from_secs(1));
        assert_eq!(profile.pit_stops.max, None);
        assert_eq!(profile.pit_stops.min, None);
        assert!(!profile.to_json().contains("pit_stops"));
    }

    #[test]
    fn reads_every_pit_stop_setting() {
        let mut value = race_json();
        value["pit_stops"] = json!({
            "min_stand_s": 2.5,
            "max": {"stops": 3, "then": {"kind": "no_refuel"}},
            "min": {"stops": 1, "penalty": {"kind": "time", "time_s": 10}},
        });
        let profile = race(value).unwrap();
        assert_eq!(
            profile.pit_stops,
            PitStopSettings {
                min_stand: Duration::from_millis(2_500),
                max: Some(PitLimit {
                    stops: 3,
                    then: PitExcess::NoRefuel,
                }),
                min: Some(PitMinimum {
                    stops: 1,
                    penalty: Penalty::Time(Duration::from_secs(10)),
                }),
            }
        );
        let written = profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        let mut value = race_json();
        value["pit_stops"] = json!({
            "max": {"stops": 2, "then": {"kind": "penalty", "penalty": {"kind": "stop_and_go"}}},
        });
        let profile = race(value).unwrap();
        assert_eq!(
            profile.pit_stops.max,
            Some(PitLimit {
                stops: 2,
                then: PitExcess::Penalty(Penalty::StopAndGo),
            })
        );
        assert_eq!(profile.pit_stops.min_stand, Duration::from_secs(1));
        let written = profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
    }

    #[test]
    fn the_least_pit_stops_are_not_more_than_the_most() {
        let mut value = race_json();
        value["pit_stops"] = json!({
            "max": {"stops": 1, "then": {"kind": "no_refuel"}},
            "min": {"stops": 2, "penalty": {"kind": "disqualified"}},
        });
        assert!(invalid(race(value)));
    }

    #[test]
    fn plans_no_driver_changes_by_default() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.driver_changes, DriverChangeSettings::default());
        assert!(!profile.to_json().contains("driver_changes"));
    }

    #[test]
    fn races_knock_nobody_out_by_default() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.rules.knockout, None);
        assert!(!profile.to_json().contains("knockout"));
    }

    #[test]
    fn reads_a_knockout_race() {
        for (section, rules) in [
            (
                json!({"every": {"kind": "laps", "laps": 5}}),
                KnockoutRules {
                    every: KnockoutInterval::Laps(5),
                    warn_laps: 1,
                    warn_time: Duration::from_secs(30),
                },
            ),
            (
                json!({"every": {"kind": "time", "duration_s": 120}, "warn_laps": 2, "warn_s": 0}),
                KnockoutRules {
                    every: KnockoutInterval::Time(Duration::from_secs(120)),
                    warn_laps: 2,
                    warn_time: Duration::ZERO,
                },
            ),
        ] {
            let mut value = race_json();
            value["knockout"] = section;
            let profile = race(value).unwrap();
            assert_eq!(profile.rules.knockout, Some(rules));
            let written = profile.to_json();
            assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        }
        for wrong in [
            json!({"every": {"kind": "laps", "laps": 0}}),
            json!({"every": {"kind": "time", "duration_s": 0}}),
            json!({"every": {"kind": "laps", "laps": 5}, "warn_s": -1}),
        ] {
            let mut value = race_json();
            value["knockout"] = wrong.clone();
            assert!(invalid(race(value)), "{wrong}");
        }
        let mut value = race_json();
        value["knockout"] = json!({});
        assert!(race(value).is_err());
    }

    #[test]
    fn a_knockout_race_in_heats_is_a_knockout_final_of_one_heat() {
        let knockout = json!({"every": {"kind": "laps", "laps": 5}});
        let mut value = race_json();
        value["knockout"] = knockout.clone();
        value["meeting"] = json!({"format": "heats_and_final", "seeding": "spread"});
        assert!(race(value).unwrap().rules.knockout.is_some());
        for meeting in [
            json!({"format": "rotation", "rotation": "sequential"}),
            json!({"format": "heats_and_final", "seeding": "spread", "final_rotation": "sequential"}),
        ] {
            let mut value = race_json();
            value["knockout"] = knockout.clone();
            value["meeting"] = meeting.clone();
            assert!(invalid(race(value)), "{meeting}");
        }
        let mut value = race_json();
        value["knockout"] = knockout;
        value["ranking"] = json!("consistency");
        assert!(invalid(race(value)));
    }

    #[test]
    fn races_start_together_by_default() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.pursuit, None);
        assert!(!profile.to_json().contains("pursuit"));
    }

    #[test]
    fn reads_a_pursuit_race() {
        for (section, rules) in [
            (
                json!({"order": "pursuit"}),
                PursuitRules {
                    order: PursuitOrder::Pursuit,
                    max_gap: Duration::from_secs(30),
                },
            ),
            (
                json!({"order": "handicap", "max_gap_s": 12.5}),
                PursuitRules {
                    order: PursuitOrder::Handicap,
                    max_gap: Duration::from_millis(12_500),
                },
            ),
            (
                json!({"order": "pursuit", "max_gap_s": 300}),
                PursuitRules {
                    order: PursuitOrder::Pursuit,
                    max_gap: Duration::from_secs(300),
                },
            ),
        ] {
            let mut value = race_json();
            value["pursuit"] = section;
            let profile = race(value).unwrap();
            assert_eq!(profile.pursuit, Some(rules));
            let written = profile.to_json();
            assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        }
        for wrong in [
            json!({"order": "pursuit", "max_gap_s": 0}),
            json!({"order": "pursuit", "max_gap_s": -1}),
            json!({"order": "pursuit", "max_gap_s": 300.1}),
        ] {
            let mut value = race_json();
            value["pursuit"] = wrong.clone();
            assert!(invalid(race(value)), "{wrong}");
        }
        for wrong in [json!({}), json!({"order": "fastest"})] {
            let mut value = race_json();
            value["pursuit"] = wrong.clone();
            assert!(race(value).is_err(), "{wrong}");
        }
    }

    #[test]
    fn only_a_lap_race_of_one_run_by_distance_starts_in_pursuit() {
        let pursuit = json!({"order": "pursuit"});
        let mut time = race_json();
        time["mode"] = json!({"kind": "time", "duration_s": 300});
        let mut knockout = race_json();
        knockout["knockout"] = json!({"every": {"kind": "laps", "laps": 5}});
        let mut consistency = race_json();
        consistency["ranking"] = json!("consistency");
        let mut wrong = vec![
            ("lap race", time),
            ("knock-out", knockout),
            ("consistency", consistency),
        ];
        for meeting in [
            json!({"format": "rotation", "rotation": "sequential"}),
            json!({"format": "heats_and_final", "seeding": "spread"}),
            json!({"format": "bracket"}),
        ] {
            let mut value = race_json();
            value["meeting"] = meeting;
            wrong.push(("heats", value));
        }
        for (reason, mut value) in wrong {
            assert!(race(value.clone()).is_ok(), "{value}");
            value["pursuit"] = pursuit.clone();
            match race(value.clone()) {
                Err(ProfileError::Invalid(message)) => {
                    assert!(message.starts_with("pursuit: "), "{message}");
                    assert!(message.contains(reason), "{message}");
                }
                other => panic!("{value}: {other:?}"),
            }
        }
    }

    #[test]
    fn a_tournament_bracket_is_raced_by_distance_without_knock_outs() {
        let mut value = race_json();
        value["meeting"] = json!({"format": "bracket"});
        let profile = race(value.clone()).unwrap();
        assert_eq!(profile.meeting, Some(MeetingFormat::Bracket));
        assert!(profile.to_json().contains(r#""format": "bracket""#));
        assert_eq!(
            RaceProfile::from_json("short", &profile.to_json()),
            Ok(profile)
        );
        let mut knockout = value.clone();
        knockout["knockout"] = json!({"every": {"kind": "laps", "laps": 5}});
        assert!(invalid(race(knockout)));
        let mut consistency = value;
        consistency["ranking"] = json!("consistency");
        assert!(invalid(race(consistency)));
    }

    #[test]
    fn lanes_keep_their_power_at_the_finish_by_default() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.lane_off_at_finish, None);
        assert!(!profile.to_json().contains("lane_off_at_finish"));
    }

    #[test]
    fn reads_when_a_lane_is_switched_off_at_the_finish() {
        for (section, delay) in [
            (json!({}), 2_000),
            (json!({"delay_s": 0}), 0),
            (json!({"delay_s": 3.5}), 3_500),
            (json!({"delay_s": 60}), 60_000),
        ] {
            let mut value = race_json();
            value["lane_off_at_finish"] = section;
            let profile = race(value).unwrap();
            assert_eq!(
                profile.lane_off_at_finish,
                Some(Duration::from_millis(delay))
            );
            let written = profile.to_json();
            assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        }
        for wrong in [-0.1, 60.1] {
            let mut value = race_json();
            value["lane_off_at_finish"] = json!({"delay_s": wrong});
            assert!(invalid(race(value)), "{wrong}");
        }
    }

    #[test]
    fn reads_a_driver_change_plan() {
        let mut value = race_json();
        value["driver_changes"] = json!({"plan": {"every_s": 600, "warn_s": 30}});
        let profile = race(value).unwrap();
        assert_eq!(
            profile.driver_changes.plan,
            Some(ChangePlan {
                every: Duration::from_secs(600),
                warn: Duration::from_secs(30),
            })
        );
        let written = profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        let mut value = race_json();
        value["driver_changes"] = json!({"plan": {"every_s": 300}});
        let plan = race(value).unwrap().driver_changes.plan.unwrap();
        assert_eq!(plan.warn, Duration::from_secs(60));
        let mut value = race_json();
        value["driver_changes"] = json!({"plan": {"every_s": 300, "warn_s": 0}});
        assert_eq!(
            race(value).unwrap().driver_changes.plan.unwrap().warn,
            Duration::ZERO
        );
    }

    #[test]
    fn reads_the_change_procedure_and_rules() {
        let mut value = race_json();
        value["driver_changes"] = json!({
            "procedure": {"kind": "power_off", "off_s": 5},
            "min_changes": {"changes": 2, "then": {"kind": "warn"}},
            "max_stint": {"stint_s": 1200, "then": {"kind": "penalty", "penalty": {"kind": "time", "time_s": 30}}},
            "min_share": {"percent": 25, "then": {"kind": "penalty", "penalty": {"kind": "laps", "laps": 2}}},
        });
        let profile = race(value).unwrap();
        assert_eq!(
            profile.driver_changes,
            DriverChangeSettings {
                plan: None,
                procedure: ChangeProcedure::PowerOff {
                    off: Duration::from_secs(5)
                },
                min_changes: Some(ChangeRule {
                    limit: 2,
                    then: RuleBreach::Warn,
                }),
                max_stint: Some(ChangeRule {
                    limit: Duration::from_secs(1200),
                    then: RuleBreach::Penalty(Penalty::Time(Duration::from_secs(30))),
                }),
                min_share: Some(ChangeRule {
                    limit: 25,
                    then: RuleBreach::Penalty(Penalty::Laps(2)),
                }),
            }
        );
        let written = profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        let mut value = race_json();
        value["driver_changes"] = json!({"procedure": {"kind": "pit"}});
        let profile = race(value).unwrap();
        assert_eq!(profile.driver_changes.procedure, ChangeProcedure::Pit);
        let written = profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        let mut value = race_json();
        value["driver_changes"] = json!({"procedure": {"kind": "on_track"}});
        assert_eq!(
            race(value).unwrap().driver_changes,
            DriverChangeSettings::default()
        );
    }

    #[test]
    fn a_change_is_warned_of_before_it_is_due() {
        let mut value = race_json();
        value["driver_changes"] = json!({"plan": {"every_s": 60, "warn_s": 60}});
        assert!(invalid(race(value)));
    }

    #[test]
    fn reads_fuel_with_defaults() {
        let mut value = race_json();
        value["fuel"] = json!({"consumption_per_lap": 4.5});
        assert_eq!(
            race(value).unwrap().rules.fuel,
            Some(FuelRules {
                consumption_per_lap: 4.5,
                low_level: 20.0,
                reminders: vec![20, 10, 5],
                refuelling: Refuelling::Rate { per_second: 15.0 },
                delay: Duration::from_secs(2),
                empty_tank: EmptyTank::LapsDoNotCount,
                carry_between_heats: true,
            })
        );
        assert_eq!(race(race_json()).unwrap().rules.fuel, None);
    }

    #[test]
    fn reads_every_fuel_setting() {
        let mut value = race_json();
        value["fuel"] = json!({
            "consumption_per_lap": 10,
            "low_level": 0,
            "reminders": [30, 7],
            "refuel": {"mode": "amount", "amount": 40},
            "delay_s": 0,
            "empty_tank": {"mode": "penalty", "penalty_s": 2.5},
            "carry_between_heats": false,
        });
        assert_eq!(
            race(value.clone()).unwrap().rules.fuel,
            Some(FuelRules {
                consumption_per_lap: 10.0,
                low_level: 0.0,
                reminders: vec![30, 7],
                refuelling: Refuelling::Amount(40.0),
                delay: Duration::ZERO,
                empty_tank: EmptyTank::Penalty(Duration::from_millis(2_500)),
                carry_between_heats: false,
            })
        );
        value["fuel"]["refuel"] = json!({"mode": "full"});
        assert_eq!(
            race(value).unwrap().rules.fuel.unwrap().refuelling,
            Refuelling::Full
        );
    }

    #[test]
    fn a_profile_says_whether_fuel_is_taken_to_the_next_heat() {
        let mut value = race_json();
        value["fuel"] = json!({"consumption_per_lap": 4.5});
        // A file from before the setting gets it switched on, and says so
        // once it is written again.
        let written: Value = serde_json::from_str(&race(value.clone()).unwrap().to_json()).unwrap();
        assert_eq!(written["fuel"]["carry_between_heats"], true);
        value["fuel"]["carry_between_heats"] = json!(false);
        let written: Value = serde_json::from_str(&race(value.clone()).unwrap().to_json()).unwrap();
        assert_eq!(written["fuel"]["carry_between_heats"], false);
        value["fuel"]["carry_between_heats"] = json!("no");
        assert!(race(value).is_err());
    }

    #[test]
    fn practice_uses_the_fuel_of_the_profile() {
        assert_eq!(race(race_json()).unwrap().practice_rules().fuel, None);
        let mut value = race_json();
        value["fuel"] = json!({"consumption_per_lap": 4.5});
        let profile = race(value).unwrap();
        assert_eq!(profile.practice_rules().fuel, profile.rules.fuel);
    }

    #[test]
    fn tires_and_rain_are_off_unless_the_profile_has_them() {
        let profile = race(race_json()).unwrap();
        assert_eq!(
            (profile.rules.tires.as_ref(), profile.rules.rain.as_ref()),
            (None, None)
        );
        assert!(!profile.to_json().contains("tires"));
        let mut value = race_json();
        value["tires"] = json!({});
        value["rain"] = json!({});
        let profile = race(value).unwrap();
        assert_eq!(profile.rules.tires, Some(TireRules::default()));
        assert_eq!(profile.rules.rain, Some(RainRules::default()));
        assert_eq!(profile.practice_rules().tires, profile.rules.tires);
        assert_eq!(profile.practice_rules().rain, profile.rules.rain);
    }

    #[test]
    fn tires_and_rain_survive_writing_and_reading() {
        for (tires, rain) in [
            (json!({}), json!({})),
            (
                json!({
                    "wear_per_lap": 3.5,
                    "worn_level": 15,
                    "reminders": [40, 25],
                    "change_s": 7.5,
                    "worn": {"mode": "penalty", "penalty_s": 0.5},
                    "wrong_type_penalty_s": 0,
                    "rain_tires_dry_factor": 2,
                    "carry_between_heats": false
                }),
                json!({"random": null, "warning_s": 0}),
            ),
            (
                json!({"worn": {"mode": "laps_do_not_count"}}),
                json!({"random": {"every_s": 60, "chance": 50, "shortest_s": 30, "longest_s": 30}}),
            ),
        ] {
            let mut value = race_json();
            value["tires"] = tires.clone();
            value["rain"] = rain.clone();
            let profile = race(value).unwrap();
            let again = RaceProfile::from_json("short", &profile.to_json()).unwrap();
            assert_eq!(again.rules, profile.rules, "{tires} {rain}");
        }
        let mut value = race_json();
        value["rain"] = json!({"random": null});
        assert_eq!(race(value).unwrap().rules.rain.unwrap().random, None);
    }

    #[test]
    fn driving_style_is_off_unless_the_profile_has_it() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.rules.driving_style, None);
        assert!(!profile.to_json().contains("driving_style"));
        let mut value = race_json();
        value["driving_style"] = json!({});
        let profile = race(value).unwrap();
        assert_eq!(profile.rules.driving_style, Some(DrivingStyle::default()));
        assert_eq!(
            profile.practice_rules().driving_style,
            profile.rules.driving_style
        );
        let mut value = race_json();
        value["driving_style"] = json!({"fuel": false, "tires": false});
        assert_eq!(race(value).unwrap().rules.driving_style, None);
    }

    #[test]
    fn driving_style_takes_the_least_stand_of_a_pit_stop() {
        let mut value = race_json();
        value["driving_style"] = json!({});
        value["pit_stops"] = json!({"min_stand_s": 2.5});
        let style = race(value).unwrap().rules.driving_style.unwrap();
        assert_eq!(style.pit_stand, Duration::from_millis(2_500));
    }

    #[test]
    fn driving_style_survives_writing_and_reading() {
        for style in [
            json!({}),
            json!({
                "fuel": false,
                "tires": true,
                "reference": "fastest_of_all",
                "fast_factor": 2,
                "slow_factor": 0.5,
                "slow_percent": 30
            }),
            json!({"tires": false, "reference": "own_best"}),
        ] {
            let mut value = race_json();
            value["driving_style"] = style.clone();
            let profile = race(value).unwrap();
            let again = RaceProfile::from_json("short", &profile.to_json()).unwrap();
            assert_eq!(again.rules, profile.rules, "{style}");
        }
    }

    #[test]
    fn driving_style_out_of_range_is_refused() {
        for style in [
            json!({"fast_factor": 0}),
            json!({"slow_factor": 11}),
            json!({"slow_percent": 0}),
            json!({"slow_percent": 101}),
            json!({"reference": "leader"}),
            json!({"pace": 1}),
        ] {
            let mut value = race_json();
            value["driving_style"] = style.clone();
            assert!(race(value).is_err(), "{style}");
        }
    }

    #[test]
    fn tires_and_rain_out_of_range_are_refused() {
        for (key, section) in [
            ("tires", json!({"wear_per_lap": 0})),
            ("tires", json!({"worn_level": 101})),
            ("tires", json!({"reminders": [0]})),
            ("tires", json!({"change_s": 0})),
            (
                "tires",
                json!({"worn": {"mode": "penalty", "penalty_s": 0}}),
            ),
            ("tires", json!({"wrong_type_penalty_s": -1})),
            ("tires", json!({"rain_tires_dry_factor": 0.5})),
            ("tires", json!({"grip": 1})),
            ("rain", json!({"random": {"every_s": 0}})),
            ("rain", json!({"random": {"chance": 120}})),
            (
                "rain",
                json!({"random": {"shortest_s": 60, "longest_s": 30}}),
            ),
            ("rain", json!({"warning_s": -5})),
        ] {
            let mut value = race_json();
            value[key] = section.clone();
            assert!(race(value).is_err(), "{key} {section}");
        }
    }

    #[test]
    fn fuel_survives_writing_and_reading() {
        for fuel in [
            json!({"consumption_per_lap": 3}),
            json!({
                "consumption_per_lap": 7.5,
                "low_level": 15,
                "reminders": [],
                "refuel": {"mode": "full"},
                "delay_s": 2,
                "empty_tank": {"mode": "penalty", "penalty_s": 3},
            }),
        ] {
            let mut value = race_json();
            value["fuel"] = fuel;
            let profile = race(value).unwrap();
            let written = profile.to_json();
            assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        }
    }

    #[test]
    fn reads_start_lights_with_defaults() {
        assert_eq!(race(race_json()).unwrap().start_lights, None);
        let mut value = race_json();
        value["start_lights"] = json!({});
        assert_eq!(
            race(value).unwrap().start_lights,
            Some(StartLightSettings {
                race: Some(StartMode::F1),
                qualifying: Some(StartMode::F1),
                resume: Some(StartMode::F1),
                power: true,
                false_start: FalseStart::Abort,
                roll_out: Duration::from_secs(2),
            })
        );
    }

    #[test]
    fn reads_every_start_light_setting() {
        let mut value = race_json();
        value["start_lights"] = json!({
            "race": true,
            "qualifying": false,
            "resume": false,
            "power": false,
            "false_start": "report",
            "roll_out_s": 0.5,
        });
        assert_eq!(
            race(value).unwrap().start_lights,
            Some(StartLightSettings {
                race: Some(StartMode::F1),
                qualifying: None,
                resume: None,
                power: false,
                false_start: FalseStart::Report,
                roll_out: Duration::from_millis(500),
            })
        );
    }

    #[test]
    fn reads_a_start_mode_for_each_occasion() {
        let occasions = |lights: Value| {
            let mut value = race_json();
            value["start_lights"] = lights;
            let lights = race(value).unwrap().start_lights.unwrap();
            (lights.race, lights.qualifying, lights.resume)
        };
        assert_eq!(
            occasions(json!({
                "race": "drag_pro",
                "qualifying": "traffic_light",
                "resume": "race_control",
            })),
            (
                Some(StartMode::DragPro),
                Some(StartMode::TrafficLight),
                Some(StartMode::RaceControl)
            )
        );
        assert_eq!(
            occasions(json!({"race": "le_mans", "qualifying": "drag_sportsman", "resume": false})),
            (
                Some(StartMode::LeMans),
                Some(StartMode::DragSportsman),
                None
            )
        );
        // Booleans as before: true is the five-light start.
        assert_eq!(
            occasions(json!({"race": false, "qualifying": "f1", "resume": true})),
            (None, Some(StartMode::F1), Some(StartMode::F1))
        );
        for (name, mode) in [
            ("f1", StartMode::F1),
            ("traffic_light", StartMode::TrafficLight),
            ("drag_sportsman", StartMode::DragSportsman),
            ("drag_pro", StartMode::DragPro),
            ("race_control", StartMode::RaceControl),
            ("le_mans", StartMode::LeMans),
        ] {
            assert_eq!(occasions(json!({"race": name})).0, Some(mode), "{name}");
        }
    }

    #[test]
    fn a_le_mans_start_is_only_for_races() {
        for occasion in ["qualifying", "resume"] {
            let mut value = race_json();
            value["start_lights"] = json!({occasion: "le_mans"});
            let Err(ProfileError::Invalid(message)) = race(value) else {
                panic!("{occasion}: a Le Mans start is refused");
            };
            assert!(
                message.contains(occasion) && message.contains("le_mans"),
                "{message}"
            );
        }
    }

    #[test]
    fn refuses_what_is_no_start_mode() {
        for wrong in [json!("f2"), json!("F1"), json!(1), json!(null), json!({})] {
            let mut value = race_json();
            value["start_lights"] = json!({"race": wrong});
            assert!(race(value).is_err(), "{wrong}");
        }
    }

    #[test]
    fn start_lights_are_written_as_start_modes_or_false() {
        let mut value = race_json();
        value["start_lights"] = json!({"race": true, "qualifying": false, "resume": "drag_pro"});
        let written: Value = serde_json::from_str(&race(value).unwrap().to_json()).unwrap();
        let lights = &written["start_lights"];
        assert_eq!(
            (&lights["race"], &lights["qualifying"], &lights["resume"]),
            (&json!("f1"), &json!(false), &json!("drag_pro"))
        );
    }

    #[test]
    fn start_lights_survive_writing_and_reading() {
        for lights in [
            json!({}),
            json!({"race": false, "qualifying": true, "resume": false, "false_start": "report"}),
            json!({"power": false, "roll_out_s": 0}),
            json!({"roll_out_s": 3.5}),
            json!({"race": "le_mans", "qualifying": "drag_sportsman", "resume": "traffic_light"}),
            json!({"race": "race_control", "qualifying": false, "resume": "drag_pro"}),
        ] {
            let mut value = race_json();
            value["start_lights"] = lights;
            let profile = race(value).unwrap();
            let written = profile.to_json();
            assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        }
    }

    #[test]
    fn meetings_survive_writing_and_reading() {
        for meeting in [
            json!({"format": "rotation", "rotation": "sequential"}),
            json!({"format": "heats_and_final", "seeding": "spread"}),
            json!({
                "format": "heats_and_final",
                "seeding": "consecutive",
                "heat_rotation": "alternating",
                "finalists": 2,
                "final_rotation": "sequential",
            }),
        ] {
            let mut value = race_json();
            value["meeting"] = meeting;
            let profile = race(value).unwrap();
            let written = profile.to_json();
            assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        }
    }

    #[test]
    fn every_meeting_format_goes_to_its_file_form_and_back() {
        let rotations = [
            None,
            Some(LaneRotation::Sequential),
            Some(LaneRotation::Alternating),
        ];
        let mut formats = vec![
            MeetingFormat::Bracket,
            MeetingFormat::Rotation {
                rotation: LaneRotation::Sequential,
            },
            MeetingFormat::Rotation {
                rotation: LaneRotation::Alternating,
            },
        ];
        for seeding in [GroupSeeding::Consecutive, GroupSeeding::Spread] {
            for heat_rotation in rotations {
                for finalists in [None, Some(1), Some(MAX_LANES)] {
                    for final_rotation in rotations {
                        formats.push(MeetingFormat::HeatsAndFinal {
                            seeding,
                            heat_rotation,
                            finalists,
                            final_rotation,
                        });
                    }
                }
            }
        }
        for format in formats {
            let file = MeetingFormatFile::from(format);
            assert_eq!(MeetingFormat::try_from(file), Ok(format));
            let text = serde_json::to_string(&file).unwrap();
            assert!(!text.contains("null"), "{text}");
            let read: MeetingFormatFile = serde_json::from_str(&text).unwrap();
            assert_eq!(read, file);
        }
    }

    #[test]
    fn a_meeting_file_with_finalists_out_of_range_is_refused() {
        for finalists in [0, MAX_LANES + 1] {
            let file = MeetingFormatFile::HeatsAndFinal {
                seeding: GroupSeedingFile::Spread,
                heat_rotation: None,
                finalists: Some(finalists),
                final_rotation: None,
            };
            assert!(MeetingFormat::try_from(file).is_err(), "{finalists}");
        }
    }

    #[test]
    fn profiles_survive_writing_and_reading() {
        let track_profile = track(track_json()).unwrap();
        let written = track_profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(track_profile));

        let race_profile = race(race_json()).unwrap();
        let written = race_profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(race_profile));

        let mut value = race_json();
        value["practice"] = json!({"ranking": "laps", "time_limit_s": 90});
        value["qualifying"] = json!({
            "length": {"kind": "time", "duration_s": 60},
            "format": "one_at_a_time",
            "lane": 3,
        });
        let race_profile = race(value).unwrap();
        let written = race_profile.to_json();
        assert_eq!(RaceProfile::from_json("short", &written), Ok(race_profile));
    }

    fn pin(input: u8) -> InputPin {
        InputPin {
            device: main(),
            input,
            active: Level::Low,
        }
    }

    #[test]
    fn a_lane_refuels_at_start_finish_unless_it_says_otherwise() {
        let profile = track(wired_track_json()).unwrap();
        assert_eq!(profile.lanes[0].refuel, LaneRefuel::StartFinish);
        assert!(!profile.to_json().contains("refuel"));
        let mut value = wired_track_json();
        value["lanes"][0]["refuel"] = json!({"kind": "start_finish"});
        assert_eq!(track(value), Ok(profile));
    }

    #[test]
    fn reads_where_each_lane_refuels() {
        let mut value = wired_track_json();
        value["lanes"][0]["refuel"] =
            json!({"kind": "sensor", "sensor": {"device": "main", "input": 9, "active": "low"}});
        value["lanes"][1]["refuel"] = json!({"kind": "zone",
            "entry": {"device": "main", "input": 10, "active": "low"}, "exit": {"device": "main", "input": 11, "active": "low"}});
        let profile = track(value).unwrap();
        assert_eq!(
            profile.lanes[0].refuel,
            LaneRefuel::Sensor {
                sensor: Some(pin(9))
            }
        );
        assert_eq!(
            profile.lanes[1].refuel,
            LaneRefuel::Zone {
                entry: Some(pin(10)),
                exit: Some(pin(11))
            }
        );
        let settings = profile.settings();
        assert_eq!(settings.lanes[0].refuel_point, RefuelPoint::Apart);
        assert_eq!(settings.lanes[1].refuel_point, RefuelPoint::Apart);
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));

        let mut nowhere = wired_track_json();
        nowhere["lanes"][1]["refuel"] = json!({"kind": "none"});
        let profile = track(nowhere).unwrap();
        assert_eq!(profile.lanes[1].refuel, LaneRefuel::Nowhere);
        assert_eq!(
            profile.settings().lanes[1].refuel_point,
            RefuelPoint::Nowhere
        );
        assert_eq!(
            profile.settings().lanes[0].refuel_point,
            RefuelPoint::StartFinish
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn rejects_refuel_points_that_cannot_work() {
        let with_refuel = |refuel: Value| {
            let mut value = wired_track_json();
            value["lanes"][0]["refuel"] = refuel;
            track(value)
        };
        // No input is used twice.
        assert!(invalid(with_refuel(
            json!({"kind": "sensor", "sensor": {"device": "main", "input": 1, "active": "low"}})
        )));
        assert!(invalid(with_refuel(json!({"kind": "zone",
            "entry": {"device": "main", "input": 10, "active": "low"}, "exit": {"device": "main", "input": 10, "active": "high"}}))));
        // The legacy controller has no input above 64.
        assert!(invalid(with_refuel(
            json!({"kind": "sensor", "sensor": {"device": "main", "input": 65, "active": "low"}})
        )));
        // The simulator does without inputs.
        let mut simulated = track_json();
        simulated["lanes"][0]["refuel"] = json!({"kind": "zone"});
        assert_eq!(
            track(simulated).unwrap().lanes[0].refuel,
            LaneRefuel::Zone {
                entry: None,
                exit: None
            }
        );
    }

    #[test]
    fn reads_timing_points_and_speed_traps() {
        let mut value = wired_track_json();
        value["lanes"][0]["timing_points"] = json!([
            {"sensor": {"device": "main", "input": 9, "active": "low"}},
            {"sensor": {"device": "main", "input": 10, "active": "high"}},
        ]);
        value["lanes"][0]["speed_trap"] = json!({"kind": "sensors",
            "entry": {"device": "main", "input": 11, "active": "low"}, "exit": {"device": "main", "input": 12, "active": "low"},
            "distance_cm": 50});
        value["lanes"][1]["timing_points"] =
            json!([{"sensor": {"device": "main", "input": 13, "active": "low"}}]);
        value["lanes"][1]["speed_trap"] = json!({"kind": "sector", "sector": 2, "length_cm": 420});
        let profile = track(value).unwrap();
        assert_eq!(
            profile.lanes[0].timing_points,
            vec![
                TimingPoint {
                    sensor: Some(pin(9))
                },
                TimingPoint {
                    sensor: Some(InputPin {
                        device: main(),
                        input: 10,
                        active: Level::High
                    })
                }
            ]
        );
        assert_eq!(
            profile.lanes[0].speed_trap,
            Some(SpeedTrap::Sensors {
                entry: Some(pin(11)),
                exit: Some(pin(12)),
                distance_cm: 50
            })
        );
        assert_eq!(
            profile.lanes[1].speed_trap,
            Some(SpeedTrap::Sector {
                sector: 2,
                length_cm: 420
            })
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
        // Without them nothing is written.
        assert!(
            !track(wired_track_json())
                .unwrap()
                .to_json()
                .contains("timing")
        );
    }

    #[test]
    fn rejects_timing_points_and_speed_traps_that_cannot_work() {
        let with = |points: Value, trap: Value| {
            let mut value = wired_track_json();
            value["lanes"][0]["timing_points"] = points;
            if !trap.is_null() {
                value["lanes"][0]["speed_trap"] = trap;
            }
            track(value)
        };
        let one = json!([{"sensor": {"device": "main", "input": 9, "active": "low"}}]);
        // No input is used twice.
        assert!(invalid(with(
            json!([{"sensor": {"device": "main", "input": 1, "active": "low"}}]),
            Value::Null
        )));
        assert!(invalid(with(
            one.clone(),
            json!({"kind": "sensors", "entry": {"device": "main", "input": 9, "active": "low"},
                "exit": {"device": "main", "input": 12, "active": "low"}, "distance_cm": 5})
        )));
        // The sector must exist, and a lane without timing points has none to measure.
        assert!(invalid(with(
            one.clone(),
            json!({"kind": "sector", "sector": 3, "length_cm": 100})
        )));
        assert!(invalid(with(
            json!([]),
            json!({"kind": "sector", "sector": 1, "length_cm": 100})
        )));
        assert!(
            with(
                one.clone(),
                json!({"kind": "sector", "sector": 2, "length_cm": 100})
            )
            .is_ok()
        );
        // The simulator does without inputs.
        let mut simulated = track_json();
        simulated["lanes"][0]["timing_points"] = json!([{}, {}]);
        simulated["lanes"][0]["speed_trap"] = json!({"kind": "sensors", "distance_cm": 30});
        let lane = &track(simulated).unwrap().lanes[0];
        assert_eq!(lane.timing_points, vec![TimingPoint::default(); 2]);
        assert_eq!(
            lane.speed_trap,
            Some(SpeedTrap::Sensors {
                entry: None,
                exit: None,
                distance_cm: 30
            })
        );
    }

    #[test]
    fn a_mini_race_is_a_profile_with_defaults_and_no_name() {
        let mini = MiniRace {
            length: MiniLength::Laps { laps: 7 },
            fuel_per_lap: None,
            start_lights: false,
        };
        let profile = mini.profile().unwrap();
        assert_eq!(profile.id, "");
        assert_eq!(profile.name, "");
        assert_eq!(profile.rules.mode, RaceMode::Laps(7));
        assert_eq!(profile.rules.finish_rule, FinishRule::EachDriver);
        assert!(profile.rules.fuel.is_none());
        assert!(profile.start_lights.is_none());
        assert!(profile.meeting.is_none());
        assert_eq!(profile.penalties, PenaltySettings::default());
        assert_eq!(MiniRace::of_profile(&profile), mini);
    }

    #[test]
    fn a_mini_race_may_have_fuel_and_start_lights_and_run_on_time() {
        let mini = MiniRace {
            length: MiniLength::Time { duration_s: 180.0 },
            fuel_per_lap: Some(4.5),
            start_lights: true,
        };
        let profile = mini.profile().unwrap();
        assert_eq!(profile.rules.mode, RaceMode::Time(Duration::from_secs(180)));
        assert_eq!(
            profile.rules.fuel.as_ref().unwrap().consumption_per_lap,
            4.5
        );
        // Five-light start lights before the start and before resuming.
        let lights = profile.start_lights.unwrap();
        assert_eq!(
            (lights.race, lights.qualifying, lights.resume),
            (Some(StartMode::F1), None, Some(StartMode::F1))
        );
        assert_eq!(MiniRace::of_profile(&profile), mini);
    }

    #[test]
    fn a_mini_race_is_refused_as_a_profile_would_be() {
        let refused = |length, fuel_per_lap| {
            MiniRace {
                length,
                fuel_per_lap,
                start_lights: false,
            }
            .profile()
            .is_err()
        };
        assert!(refused(MiniLength::Laps { laps: 0 }, None));
        assert!(refused(MiniLength::Time { duration_s: 0.0 }, None));
        assert!(refused(MiniLength::Laps { laps: 5 }, Some(0.0)));
        assert!(refused(MiniLength::Laps { laps: 5 }, Some(101.0)));
    }

    #[test]
    fn a_mini_race_reads_from_json() {
        let mini: MiniRace = serde_json::from_value(
            json!({"length": {"kind": "time", "duration_s": 60}, "fuel_per_lap": 5}),
        )
        .unwrap();
        assert_eq!(mini.length, MiniLength::Time { duration_s: 60.0 });
        assert_eq!(mini.fuel_per_lap, Some(5.0));
        assert!(!mini.start_lights);
    }

    #[test]
    fn a_track_watches_its_sensors_by_the_default_rule() {
        let profile = track(track_json()).unwrap();
        assert_eq!(profile.sensor_bounce, BounceRule::default());
        assert!(!profile.to_json().contains("sensor_bounce"));
    }

    #[test]
    fn reads_when_a_sensor_counts_as_bouncing() {
        for (section, rejections, laps) in [
            (json!({}), 2, 5),
            (json!({"rejections": 0, "laps": 1}), 0, 1),
            (json!({"rejections": 4}), 4, 5),
            (json!({"laps": 100, "rejections": 100}), 100, 100),
        ] {
            let mut value = track_json();
            value["sensor_bounce"] = section;
            let profile = track(value).unwrap();
            assert_eq!(profile.sensor_bounce, BounceRule { rejections, laps });
            let written = profile.to_json();
            assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
        }
        for wrong in [
            json!({"laps": 0}),
            json!({"laps": 101}),
            json!({"rejections": 101}),
            json!({"rejections": -1}),
            json!({"other": 1}),
        ] {
            let mut value = track_json();
            value["sensor_bounce"] = wrong.clone();
            assert!(track(value).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_race_profile_notices_bouncing_sensors_by_default() {
        let profile = race(race_json()).unwrap();
        assert!(profile.sensor_bounce_notice);
        assert!(!profile.to_json().contains("sensor_bounce_notice"));
        let mut value = race_json();
        value["sensor_bounce_notice"] = json!(false);
        let profile = race(value).unwrap();
        assert!(!profile.sensor_bounce_notice);
        let written = profile.to_json();
        assert!(
            written.contains("\"sensor_bounce_notice\": false"),
            "{written}"
        );
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
    }

    #[test]
    fn a_race_profile_ranks_by_distance_unless_it_is_a_consistency_race() {
        let profile = race(race_json()).unwrap();
        assert_eq!(profile.rules.ranking, Ranking::Distance);
        assert!(!profile.to_json().contains("\"ranking\": \"distance\""));
        let mut value = race_json();
        value["ranking"] = json!("consistency");
        let profile = race(value).unwrap();
        assert_eq!(profile.rules.ranking, Ranking::Consistency);
        assert_eq!(
            profile.meeting_rules().map(|rules| rules.race.ranking),
            profile.meeting.map(|_| Ranking::Consistency)
        );
        let written = profile.to_json();
        assert!(
            written.contains("\"ranking\": \"consistency\""),
            "{written}"
        );
        assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        let mut value = race_json();
        value["ranking"] = json!("distance");
        assert_eq!(race(value).unwrap().rules.ranking, Ranking::Distance);
        let mut value = race_json();
        value["ranking"] = json!("fastest");
        assert!(race(value).is_err());
        let mini = MiniRace::default();
        assert_eq!(mini.profile().unwrap().rules.ranking, Ranking::Distance);
    }

    #[test]
    fn a_mini_race_notices_bouncing_sensors() {
        let mini = MiniRace::default();
        assert!(mini.profile().unwrap().sensor_bounce_notice);
    }
}
