//! Errors and text rules shared by drivers, teams, cars, lane assignments and
//! view presets.

use std::fmt;
use std::io;

use crate::cars::CarId;
use crate::db::DbError;
use crate::drivers::DriverId;
use crate::teams::TeamId;

/// Why a record was not saved or changed.
#[derive(Debug)]
pub enum RecordError {
    /// The input breaks a rule; the UI shows this to the user.
    Invalid(Invalid),
    /// No record with this id.
    NotFound,
    Db(DbError),
    /// A file next to the database, such as a driver photo, could not be
    /// changed.
    Io(io::Error),
}

/// A rule the input breaks. One variant per message, so the UI can
/// translate it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    /// The name is empty or only whitespace.
    EmptyName,
    /// The name is longer than allowed.
    NameTooLong,
    /// The settings of a view preset are too large.
    PresetSettings,
    /// A short name is exactly 3 characters, without whitespace.
    ShortName,
    /// A birth date is a real date from 1900 until today.
    BirthDate,
    /// A car's scale is the denominator of 1:n, see [`crate::SCALES`].
    Scale,
    /// Lanes are numbered from 0 to 7.
    Lane(usize),
    UnknownDriver(DriverId),
    UnknownCar(CarId),
    UnknownTeam(TeamId),
    /// A driver is listed twice in a team or on a lane.
    DriverTwice(DriverId),
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RecordError::Invalid(invalid) => write!(f, "{invalid}"),
            RecordError::NotFound => write!(f, "not found"),
            RecordError::Db(error) => write!(f, "{error}"),
            RecordError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RecordError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RecordError::Invalid(invalid) => Some(invalid),
            RecordError::NotFound => None,
            RecordError::Db(error) => Some(error),
            RecordError::Io(error) => Some(error),
        }
    }
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Invalid::EmptyName => write!(f, "the name must not be empty"),
            Invalid::NameTooLong => write!(f, "the name is too long"),
            Invalid::PresetSettings => write!(f, "the preset settings are too large"),
            Invalid::ShortName => {
                write!(f, "the short name must be 3 characters without spaces")
            }
            Invalid::BirthDate => write!(
                f,
                "the birth date must be a real date, not before {} and not in the future",
                crate::MIN_BIRTH_YEAR
            ),
            Invalid::Scale => write!(
                f,
                "the scale must be from 1:{} to 1:{}",
                crate::SCALES.start(),
                crate::SCALES.end()
            ),
            Invalid::Lane(lane) => write!(f, "there is no lane {lane}"),
            Invalid::UnknownDriver(id) => write!(f, "there is no driver {}", id.0),
            Invalid::UnknownCar(id) => write!(f, "there is no car {}", id.0),
            Invalid::UnknownTeam(id) => write!(f, "there is no team {}", id.0),
            Invalid::DriverTwice(id) => write!(f, "driver {} is listed twice", id.0),
        }
    }
}

impl std::error::Error for Invalid {}

impl From<Invalid> for RecordError {
    fn from(invalid: Invalid) -> Self {
        RecordError::Invalid(invalid)
    }
}

impl From<DbError> for RecordError {
    fn from(error: DbError) -> Self {
        RecordError::Db(error)
    }
}

impl From<rusqlite::Error> for RecordError {
    fn from(error: rusqlite::Error) -> Self {
        RecordError::Db(DbError::Sqlite(error))
    }
}

/// `text` trimmed, or `None` if nothing is left.
pub(crate) fn trimmed(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// A required name, trimmed.
pub(crate) fn required_name(name: &str) -> Result<String, Invalid> {
    trimmed(name).ok_or(Invalid::EmptyName)
}

/// An optional text, trimmed; empty counts as not given.
pub(crate) fn optional_text(text: Option<&str>) -> Option<String> {
    text.and_then(trimmed)
}

/// The length of a driver's or a team's short name, in characters.
pub const SHORT_NAME_CHARS: usize = 3;

/// The short name trimmed and uppercased, if it is valid.
pub(crate) fn short_name(text: &str) -> Result<String, Invalid> {
    let short = text.trim().to_uppercase();
    let valid = short.chars().count() == SHORT_NAME_CHARS
        && !short.chars().any(|c| c.is_whitespace() || c.is_control());
    if valid {
        Ok(short)
    } else {
        Err(Invalid::ShortName)
    }
}
