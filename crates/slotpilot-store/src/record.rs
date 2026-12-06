//! Errors and text rules shared by drivers, cars, lane assignments and
//! view presets.

use std::fmt;
use std::io;

use crate::cars::CarId;
use crate::db::DbError;
use crate::drivers::DriverId;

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
    /// The tank capacity must be a number above 0.
    TankCapacity,
    /// The consumption per lap must be a number above 0.
    ConsumptionPerLap,
    /// Lanes are numbered from 0 to 7.
    Lane(usize),
    UnknownDriver(DriverId),
    UnknownCar(CarId),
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
            Invalid::TankCapacity => write!(f, "the tank capacity must be above 0"),
            Invalid::ConsumptionPerLap => write!(f, "the consumption per lap must be above 0"),
            Invalid::Lane(lane) => write!(f, "there is no lane {lane}"),
            Invalid::UnknownDriver(id) => write!(f, "there is no driver {}", id.0),
            Invalid::UnknownCar(id) => write!(f, "there is no car {}", id.0),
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
