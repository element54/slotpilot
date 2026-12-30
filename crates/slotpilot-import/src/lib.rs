//! Reads the data of other race programs into one neutral [`Model`].
//!
//! - A [`Source`] takes the files of the other program from a folder, single
//!   files or a ZIP archive, with [`Limits`], into a folder of its own.
//! - [`FORMATS`] lists the source formats. Each describes itself: its name,
//!   the files it needs and what it can deliver. [`detect`] says which of
//!   them a source fits.
//! - [`read`] reads a source with one format. What it cannot read or match
//!   for certain is in the model as a [`Warning`], never guessed.
//!
//! The crate knows nothing of the service, its database or its profiles. All
//! files are untrusted: broken or made-up ones give an [`ImportError`] or
//! warnings, never a panic or an endless loop.
//!
//! How to add a format: `docs/development/data-import.md`.

mod error;
mod formats;
mod key;
mod model;
mod paradox;
mod source;
mod sqlite;
mod suggest;
mod table;
mod text;
mod time;
mod xml;

#[cfg(any(test, feature = "fake"))]
mod test_support;

/// The files of a made-up club, for tests of crates that use this one.
#[cfg(feature = "fake")]
pub mod fake {
    use crate::formats::cxp::club::Club;

    /// In the first of the formats, which has everything but some laps.
    pub fn sqlite_files() -> Vec<(String, Vec<u8>)> {
        Club::full(1).sqlite_files()
    }

    /// The same club in the older format.
    pub fn paradox_files() -> Vec<(String, Vec<u8>)> {
        Club::full(5000).paradox_files()
    }
}

pub use error::ImportError;
pub use formats::{DataKind, FORMATS, Fit, Format, NeededFile, detect, format, read};
pub use key::Key;
pub use model::*;
pub use source::{Limits, Source, zip_file_count};
pub use suggest::{Hint, Role, Suggestion, is_placeholder};
pub use time::{LocalDate, LocalDateTime};
