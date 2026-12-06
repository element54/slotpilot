//! Storage in the data folder:
//!
//! - track and race profiles as JSON files in `tracks/` and `races/`
//!   ([`ProfileDir`]), described by the JSON Schemas in `schemas/` at the
//!   top of the repository;
//! - the SQLite database `slotpilot.db` ([`Database`]) with users and their
//!   sessions, settings, drivers, cars and which of them are on which lane;
//! - presets of race views in the database ([`Preset`]);
//! - driver photos as files in `photos/` ([`Photos`]);
//! - results of finished runs in the database, exported as JSON and CSV
//!   ([`RaceResult`]);
//! - the journal of the run under way, to rebuild it after a crash
//!   ([`Database::append_journal`]).

pub mod cars;
pub mod db;
pub mod drivers;
pub mod journal;
pub mod lanes;
pub mod photo_image;
pub mod photos;
pub mod presets;
pub mod profile;
pub mod profile_dir;
pub mod record;
pub mod results;
pub mod settings;
pub mod users;

pub use cars::{Car, CarDetails, CarId, CarInput};
pub use db::{Database, DbError};
pub use drivers::{Driver, DriverId, DriverInput, suggest_short_name};
pub use lanes::LaneAssignment;
pub use photo_image::MAX_PHOTO_EDGE;
pub use photos::{ImageType, MAX_PHOTO_BYTES, Photo, PhotoError, PhotoFile, Photos};
pub use presets::{MAX_PRESET_NAME_CHARS, MAX_PRESET_SETTINGS_BYTES, Preset, PresetInput};
pub use profile::{
    ControllerChoice, FalseStart, Grid, InputPin, LaneProfile, Level, MAX_INPUT, MAX_OUTPUT,
    OutputPin, PracticeSettings, ProfileError, QualifyingSettings, QualifyingStyle, RaceProfile,
    StartLightSettings, TrackProfile,
};
pub use profile_dir::{Problem, ProfileDir, ProfileKind, Profiles, SaveError, is_safe_id};
pub use record::{Invalid, RecordError};
pub use results::{
    RESULT_FORMAT, RESULT_VERSION, RaceResult, ResultCar, ResultDriver, ResultEntry, ResultHeat,
    ResultId, ResultKind, ResultLength, ResultProfile, ResultRound, SavedResult, utc_timestamp,
};
pub use users::{Role, User, UserError};
