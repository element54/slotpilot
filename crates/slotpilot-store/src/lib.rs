//! Storage: track and race profiles as JSON files; later SQLite for drivers,
//! cars, users and results, and JSON and CSV export.

pub mod profile;
pub mod profile_dir;

pub use profile::{Grid, LaneProfile, ProfileError, RaceProfile, TrackProfile};
pub use profile_dir::{Problem, ProfileDir, Profiles};
