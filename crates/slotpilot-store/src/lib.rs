//! Storage in the data folder:
//!
//! - track and race profiles as JSON files in `tracks/` and `races/`
//!   ([`ProfileDir`]);
//! - the SQLite database `slotpilot.db` ([`Database`]) with users, their
//!   sessions and settings.
//!
//! Later: drivers, cars and results in the database, and JSON and CSV
//! export.

pub mod db;
pub mod profile;
pub mod profile_dir;
pub mod settings;
pub mod users;

pub use db::{Database, DbError};
pub use profile::{Grid, LaneProfile, ProfileError, RaceProfile, TrackProfile};
pub use profile_dir::{Problem, ProfileDir, Profiles};
pub use users::{Role, User, UserError};
