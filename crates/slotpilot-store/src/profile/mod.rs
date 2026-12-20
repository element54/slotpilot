//! Track and race profiles: their JSON file format and its validation.
//!
//! A profile file holds one profile. Its identifier is the file name
//! without `.json`. Every file names its format and format version, so
//! later versions can still read it.
//!
//! The track profile is in [`track`], with its devices ([`devices`]), how
//! the service reaches them ([`controller`]), their start lights
//! ([`start_light`]), the lanes ([`lanes`]) and the pins ([`wiring`]). The
//! race profile is in [`race`], with a section per module: heats,
//! knock-outs and pursuit starts ([`race_format`]), start lights
//! ([`race_start`]), penalties, pit stops, driver changes, fuel, tires and
//! rain, and the driving style; [`mini_race`] is a race without a profile.
//! This module holds what both kinds of files share: the error, reading
//! and writing a file, and small checks of its values.

mod controller;
mod devices;
mod driver_changes;
mod driving_style;
mod fuel;
mod lanes;
mod mini_race;
mod penalties;
mod pit_stops;
mod race;
mod race_format;
mod race_start;
mod start_light;
#[cfg(test)]
mod test_support;
mod tires;
mod track;
mod wiring;

pub use controller::{
    CARRERA_CU_LANES, CARRERA_CU_TIMING_POINTS, ControllerChoice, ControllerKind, LED_BAUDS,
    MAX_INPUT, MAX_OUTPUT, OSRP_TCP_PORT, OsrpTarget, RPI_GPIO_PINS, SIMULATOR_LANES,
    SimulatorOptions, WLED_BAUDS,
};
pub use devices::{DeviceId, DeviceProfile, MAX_DEVICES, OnFailure};
pub use driver_changes::{
    ChangePlan, ChangeProcedure, ChangeRule, DriverChangeSettings, RuleBreach,
};
pub use driving_style::MAX_STYLE_FACTOR;
pub use lanes::{LaneProfile, LaneRefuel, MAX_TIMING_POINTS, SpeedTrap, TimingPoint};
pub use mini_race::{MiniLength, MiniRace};
pub use penalties::{NamedPenalty, PenaltySettings};
pub use pit_stops::{PitExcess, PitLimit, PitMinimum, PitStopSettings};
pub use race::{
    PracticeSettings, QualifyingSettings, QualifyingStyle, RACE_FORMAT, RACE_FORMAT_VERSION,
    RaceProfile,
};
pub use race_format::{GroupSeedingFile, LaneRotationFile, MeetingFormatFile};
pub use race_start::{FalseStart, StartLightSettings};
pub use start_light::{
    Corner, LED_BRIGHTNESS, LampOutput, LedLight, LedShape, MAX_AMBERS, MAX_LEDS, MAX_RED_LIGHTS,
    MAX_START_LIGHTS, StartLight,
};
pub use track::{
    DEFAULT_START_BUTTON_HOLD, Grid, MAX_SENSOR_BOUNCE, MAX_START_BUTTON_HOLD,
    MIN_START_BUTTON_HOLD, TRACK_FORMAT, TRACK_FORMAT_VERSION, TrackProfile,
};
pub use wiring::{
    ButtonAction, ButtonKind, ControllerKey, InputPin, KeyButton, Level, OutputPin, TrackButton,
    relay_power,
};

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub use slotpilot_core::{LightType, StartMode};

pub use slotpilot_core::MAX_LANES;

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

/// The fields every profile file starts with.
#[derive(Deserialize)]
struct Header {
    format: String,
    version: u32,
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

/// Seconds from 0 on, in whole milliseconds; `None` for anything else.
fn seconds_or_zero(seconds: f64) -> Option<Duration> {
    if seconds == 0.0 {
        Some(Duration::ZERO)
    } else {
        positive_seconds(seconds)
    }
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
