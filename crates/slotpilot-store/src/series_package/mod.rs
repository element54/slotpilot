//! The package of a series: everything another installation needs to go on
//! with it, in one ZIP file, the `slotpilot.series-package` format
//! (`schemas/slotpilot.series-package.v1.schema.json`).
//!
//! | File | Content |
//! |---|---|
//! | `package.json` | [`SeriesPackage`]: the series, its race days, the drivers, cars and teams they name, what is said of each result, the tracks |
//! | `results/<uuid>.json` | a result, as [`document`] says |
//! | `race-profiles/<uuid>.json` | a race profile the plans name, as its file has it |
//! | `photos/<sha256>.<ext>` | the photo of a driver or the image of a car |
//! | `melodies/<sha256>.<ext>` | the melody of a driver or a team |
//! | `track-logos/<uuid>.<ext>` | the logo of a track |
//!
//! What holds for all of it:
//!
//! - **Everything is named by its UUID**, never by an id of a database or
//!   the file name of a profile, which mean something else elsewhere.
//! - **A UUID may name something the package does not have**: a driver or a
//!   race profile deleted where it was written. Whoever knows it goes on
//!   with it; `null` stands where nobody knows any more what it was.
//! - An [`Item`] has its content apart from what is said about it. The
//!   content is what [`content_hash`](crate::content_hash) is made of, so it
//!   holds only what a user changes; photos and melodies are in it by the
//!   hash of their bytes, which their names are.
//! - Photos and melodies are personal data, and so are the birth dates. No
//!   login, no name of whoever gave a command, no device and no pin is in it.
//!
//! The limits below are those of writing and of reading.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::certificates::CertificateTexts;
use crate::drivers::DriverName;
use crate::evening::{SectionKind, SectionStatus};
use crate::identity::Versions;
use crate::melodies::{AudioType, MAX_MELODY_BYTES};
use crate::photos::{ImageType, MAX_PHOTO_BYTES};
use crate::result_track::ResultLane;
use crate::series::{PointsScheme, SeriesKind, TieBreak};
use crate::uuids::Uuid;

mod answered;
pub mod answers;
mod apply;
mod check;
mod differences;
pub mod document;
mod here;
mod in_heats;
mod matching;
mod pending;
mod plan;
pub mod read;
mod write;

pub use here::sha256;
pub use matching::{ChoiceError, ChoiceFault};
pub(crate) use pending::PACKAGES_TAKEN_OVER;
pub use pending::finish_pending_files;
pub use plan::TakeOverError;
pub use write::{PackageError, PackageStamp, write_series_package};

/// The `format` of a package.
pub const PACKAGE_FORMAT: &str = "slotpilot.series-package";
/// The version of the format this SlotPilot writes and reads.
pub const PACKAGE_VERSION: u32 = 1;

/// The file that says what is in the package.
pub const PACKAGE_FILE: &str = "package.json";
/// The folders of the package.
pub const RESULTS_FOLDER: &str = "results";
pub const RACE_PROFILES_FOLDER: &str = "race-profiles";
pub const PACKAGE_PHOTOS_FOLDER: &str = "photos";
pub const PACKAGE_MELODIES_FOLDER: &str = "melodies";
pub const TRACK_LOGOS_FOLDER: &str = "track-logos";

/// The most race days of a package.
pub const MAX_PACKAGE_DAYS: usize = 1_000;
pub const MAX_PACKAGE_DRIVERS: usize = 5_000;
pub const MAX_PACKAGE_CARS: usize = 10_000;
pub const MAX_PACKAGE_TEAMS: usize = 2_000;
/// The most results: every practice, qualifying and heat is one.
pub const MAX_PACKAGE_RESULTS: usize = 20_000;
pub const MAX_PACKAGE_RACE_PROFILES: usize = 1_000;
pub const MAX_PACKAGE_TRACKS: usize = 1_000;
/// The most files of a package.
pub const MAX_PACKAGE_FILES: usize = 50_000;

/// The most bytes of `package.json`.
pub const MAX_PACKAGE_JSON_BYTES: u64 = 64 * 1024 * 1024;
/// The most bytes of one result.
pub const MAX_PACKAGE_RESULT_BYTES: u64 = 64 * 1024 * 1024;
/// The most bytes of one race profile.
pub const MAX_PACKAGE_RACE_PROFILE_BYTES: u64 = 1024 * 1024;
/// The most bytes of all files together, unpacked.
pub const MAX_PACKAGE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// The content of `package.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeriesPackage {
    /// Always [`PACKAGE_FORMAT`].
    pub format: String,
    /// [`PACKAGE_VERSION`] when written.
    pub version: u32,
    /// The SlotPilot version that wrote it.
    pub app_version: String,
    /// When it was written, in UTC by the clock there.
    pub created_at: String,
    pub series: Item<SeriesContent>,
    /// The race days in the order the series has them. Those without a date
    /// or of the same one come in the order they are made in, so whoever
    /// makes them here does so in this order.
    pub days: Vec<Item<DayContent>>,
    /// Whom the series, its days and their results name, by UUID.
    pub drivers: Vec<Item<DriverContent>>,
    /// The cars named, and those the drivers usually drive.
    pub cars: Vec<Item<CarContent>>,
    pub teams: Vec<Item<TeamContent>>,
    /// The results in the order they were saved, which that of the heats of
    /// a run is.
    pub results: Vec<Item<ResultContent>>,
    /// The tracks of the days and the results.
    pub tracks: Vec<PackageTrack>,
    /// The race profiles there are of those the plans and days name.
    pub race_profiles: Vec<PackageRaceProfile>,
}

/// Something with a UUID that several installations may have changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item<T> {
    /// Its own one where the package was written.
    #[serde(with = "crate::uuids::as_text")]
    pub uuid: Uuid,
    /// Those other installations know it by.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "crate::uuids::as_text"
    )]
    pub further_uuids: Vec<Uuid>,
    /// The versions it went through, never none.
    pub versions: Versions,
    /// When it was changed last, in UTC by the clock there; missing if not
    /// known. Only to offer one of two states, never to decide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_at: Option<String>,
    /// What it is; its hash tells whether it was changed.
    pub content: T,
}

/// The rules and the field of a series.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeriesContent {
    pub name: String,
    pub kind: SeriesKind,
    pub scheme: PointsScheme,
    pub drop_results: u32,
    pub tie_break: TieBreak,
    pub closed: bool,
    /// The regular drivers, whom its days begin with.
    pub entrants: Vec<PackageEntrant>,
    /// What its days drive.
    pub plan: Vec<PlanSection>,
}

/// Who enters: as [`EntrantInput`](crate::EntrantInput), by UUID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageEntrant {
    #[serde(with = "crate::uuids::as_text")]
    pub driver: Uuid,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::uuids::as_text"
    )]
    pub car: Option<Uuid>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::uuids::as_text"
    )]
    pub team: Option<Uuid>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "crate::uuids::as_text"
    )]
    pub co_drivers: Vec<Uuid>,
}

/// A section of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanSection {
    pub kind: SectionKind,
    /// `null`: nobody knows any more which it was.
    #[serde(with = "crate::uuids::as_text")]
    pub race_profile: Option<Uuid>,
}

/// A race day: a round of the series and its evening in one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DayContent {
    /// May be empty: then the series' order says its number.
    pub name: String,
    /// The day planned, `YYYY-MM-DD`; missing if nobody planned one, also
    /// once it was driven.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Missing: none yet, or not known any more.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::uuids::as_text"
    )]
    pub track: Option<Uuid>,
    /// Missing: those of the series; once it was driven, not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entrants: Option<Vec<PackageEntrant>>,
    /// Missing: that of the series; once it was driven, its sections say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Vec<PlanSection>>,
    /// It does not take place.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cancelled: bool,
    /// Missing: it did not begin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driven: Option<DrivenDay>,
    /// The result that counts as its race, by its UUID.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::uuids::as_text"
    )]
    pub race: Option<Uuid>,
    /// The result that says who had the pole, by its UUID.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::uuids::as_text"
    )]
    pub qualifying: Option<Uuid>,
}

/// How a race day went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrivenDay {
    /// In UTC.
    pub started_at: String,
    pub finished_at: String,
    pub sections: Vec<DrivenSection>,
    /// The runs the day gave the series by itself; missing if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counted: Option<CountedRuns>,
}

/// A section of a race day that began.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrivenSection {
    pub kind: SectionKind,
    /// `null`: nobody knows any more which it was.
    #[serde(with = "crate::uuids::as_text")]
    pub race_profile: Option<Uuid>,
    /// Its name when the day began.
    pub profile_name: String,
    pub status: SectionStatus,
    /// The run whose results count for it ([`ResultContent::run`]); missing
    /// unless done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
}

/// The final race of a day and the qualifying before it, as runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountedRuns {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub race: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qualifying: Option<String>,
}

/// A driver with everything kept of them.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriverContent {
    pub first_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    pub short_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoken_name: Option<String>,
    /// `YYYY-MM-DD`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birth_date: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guest: bool,
    /// The car they usually drive.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::uuids::as_text"
    )]
    pub preferred_car: Option<Uuid>,
    /// The name of its file in the package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<String>,
    /// The name of its file in the package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub melody: Option<String>,
}

impl DriverContent {
    /// The name on one line.
    fn name(&self) -> String {
        DriverName::new(&self.first_name, self.last_name.as_deref()).full()
    }
}

/// Without the birth date, so that no log ever holds it.
impl fmt::Debug for DriverContent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DriverContent")
            .field("first_name", &self.first_name)
            .field("last_name", &self.last_name)
            .field("short_name", &self.short_name)
            .finish_non_exhaustive()
    }
}

/// A car.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarContent {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The denominator of 1:n.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// The name of its file in the package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<String>,
}

/// A saved team.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamContent {
    pub name: String,
    pub short_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoken_name: Option<String>,
    /// Its drivers in the order they usually drive.
    #[serde(with = "crate::uuids::as_text")]
    pub members: Vec<Uuid>,
    /// The name of its file in the package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub melody: Option<String>,
}

/// What is said of a result beside its document, `results/<uuid>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultContent {
    /// The run it is of, a random text that is the same everywhere: the
    /// heats of a race have it in common, and the days name it.
    pub run: String,
    /// The name race control gave the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The texts on its certificates, if race control set them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate: Option<CertificateTexts>,
    /// Who the drivers of the document are: the first is number 1 there.
    /// `null`: nobody knows any more, only the document says their name.
    #[serde(with = "crate::uuids::as_text")]
    pub drivers: Vec<Option<Uuid>>,
    /// As `drivers`.
    #[serde(with = "crate::uuids::as_text")]
    pub cars: Vec<Option<Uuid>>,
    /// As `drivers`.
    #[serde(with = "crate::uuids::as_text")]
    pub teams: Vec<Option<Uuid>>,
    /// The SHA-256 of the document's bytes, in lower-case hex.
    pub sha256: String,
}

/// A track, wherever it is: for whoever has no profile of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageTrack {
    #[serde(with = "crate::uuids::as_text")]
    pub uuid: Uuid,
    pub name: String,
    /// When its own installation said so, by the clock there: of two states
    /// the later one holds. Missing: older than any other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<String>,
    /// Its lanes in order; empty if not known.
    pub lanes: Vec<ResultLane>,
    /// The name of its file in the package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
}

/// A race profile; its file is [`race_profile_file`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageRaceProfile {
    #[serde(with = "crate::uuids::as_text")]
    pub uuid: Uuid,
    pub name: String,
}

/// The file of the result with the UUID `uuid`.
pub fn result_file(uuid: Uuid) -> String {
    format!("{RESULTS_FOLDER}/{uuid}.json")
}

/// The file of the race profile with the UUID `uuid`.
pub fn race_profile_file(uuid: Uuid) -> String {
    format!("{RACE_PROFILES_FOLDER}/{uuid}.json")
}

/// The file of a photo whose bytes have the hash `sha256`.
pub fn photo_file(sha256: &str, image_type: ImageType) -> String {
    format!(
        "{PACKAGE_PHOTOS_FOLDER}/{sha256}.{}",
        image_type.extension()
    )
}

/// The file of a melody whose bytes have the hash `sha256`.
pub fn melody_file(sha256: &str, audio_type: AudioType) -> String {
    format!(
        "{PACKAGE_MELODIES_FOLDER}/{sha256}.{}",
        audio_type.extension()
    )
}

/// The file of the logo of the track with the UUID `uuid`.
pub fn track_logo_file(uuid: Uuid, image_type: ImageType) -> String {
    format!("{TRACK_LOGOS_FOLDER}/{uuid}.{}", image_type.extension())
}

/// The most bytes the file `name` of a package may have; `None` for a file
/// in no place the format has.
pub fn most_bytes(name: &str) -> Option<u64> {
    if name == PACKAGE_FILE {
        return Some(MAX_PACKAGE_JSON_BYTES);
    }
    let (folder, file) = name.split_once('/')?;
    if file.is_empty() || file.contains('/') {
        return None;
    }
    match folder {
        RESULTS_FOLDER => Some(MAX_PACKAGE_RESULT_BYTES),
        RACE_PROFILES_FOLDER => Some(MAX_PACKAGE_RACE_PROFILE_BYTES),
        PACKAGE_PHOTOS_FOLDER | TRACK_LOGOS_FOLDER => Some(MAX_PHOTO_BYTES as u64),
        PACKAGE_MELODIES_FOLDER => Some(MAX_MELODY_BYTES as u64),
        _ => None,
    }
}

impl SeriesPackage {
    /// Whether it has no more of anything than the format allows.
    pub fn counts_fit(&self) -> bool {
        self.days.len() <= MAX_PACKAGE_DAYS
            && self.drivers.len() <= MAX_PACKAGE_DRIVERS
            && self.cars.len() <= MAX_PACKAGE_CARS
            && self.teams.len() <= MAX_PACKAGE_TEAMS
            && self.results.len() <= MAX_PACKAGE_RESULTS
            && self.tracks.len() <= MAX_PACKAGE_TRACKS
            && self.race_profiles.len() <= MAX_PACKAGE_RACE_PROFILES
    }

    /// Whether the track `uuid` is one of the installation that wrote it.
    /// Only those are as of when it was written.
    fn has_track_of_writer(&self, uuid: Uuid) -> bool {
        let mut tracks = self.tracks.iter();
        tracks.any(|track| track.uuid == uuid && track.as_of.as_ref() == Some(&self.created_at))
    }

    /// `package.json`.
    pub fn to_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(self).expect("a package serializes");
        json.push('\n');
        json
    }
}

#[cfg(test)]
mod tests;
