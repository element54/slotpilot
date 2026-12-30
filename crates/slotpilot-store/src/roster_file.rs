//! Drivers and cars as files, to move them to another SlotPilot. Each kind
//! has a format of its own: `slotpilot.drivers` and `slotpilot.cars`, JSON
//! with the photos (a car's image) embedded, a driver's winner melody too
//! (described by `schemas/slotpilot.drivers.v4.schema.json` and
//! `schemas/slotpilot.cars.v1.schema.json`), plus a CSV each without
//! photos for spreadsheets. Ids are not part of them: they mean nothing
//! elsewhere. Drivers files of versions 1 and 2, which only versions
//! before 0.1.0 wrote, are refused as too old
//! ([`RosterFileError::TooOld`]).
//!
//! Version 4 of the drivers file has the birth dates and says who is a guest; version 3, which
//! 0.1.0 and 0.2.0 wrote, still reads.
//!
//! Importing matches drivers (by "First Last") and cars by name, ignoring
//! case and extra spaces. A name that exists already is skipped, unless the
//! importer asks to replace it. For drivers the birth date counts too: two
//! different ones make two drivers, and where one is missing the importer
//! has to say who it is ([`Match::Open`]).

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::ops::RangeInclusive;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::birth_date::BirthDate;
use crate::cars::CarInput;
use crate::db::{Database, DbError};
use crate::drivers::{Driver, DriverId, DriverInput};
use crate::melodies::{AudioType, MAX_MELODY_BYTES, Melodies, check_melody};
use crate::photos::{CarPhotos, ImageType, MAX_PHOTO_BYTES, PhotoOwner, Photos};
use crate::record::RecordError;

/// The `format` of a drivers file.
pub const DRIVERS_FORMAT: &str = "slotpilot.drivers";
/// The `format` of a cars file.
pub const CARS_FORMAT: &str = "slotpilot.cars";
/// The version of drivers files that this SlotPilot writes.
pub const DRIVERS_VERSION: u32 = 4;
/// The oldest version of drivers files that this SlotPilot reads, that of
/// 0.1.0 and 0.2.0: without birth dates and guests.
pub const OLDEST_DRIVERS_VERSION: u32 = 3;
/// The version of cars files that this SlotPilot writes and reads.
pub const CARS_VERSION: u32 = 1;

/// Drivers, as written to and read from a drivers file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriversFile {
    pub format: String,
    /// From [`OLDEST_DRIVERS_VERSION`] to [`DRIVERS_VERSION`].
    pub version: u32,
    /// When the file was written, in UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exported_at: Option<String>,
    pub drivers: Vec<RosterDriver>,
}

/// Cars, as written to and read from a cars file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarsFile {
    pub format: String,
    pub version: u32,
    /// When the file was written, in UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exported_at: Option<String>,
    pub cars: Vec<RosterCar>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RosterDriver {
    pub first_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    pub short_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoken_name: Option<String>,
    /// As `YYYY-MM-DD`; since version 4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birth_date: Option<String>,
    /// Whether the driver is a guest, always written; since version 4. Not
    /// given: a new driver is none, one replaced stays what they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<RosterPhoto>,
    /// The winner melody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub melody: Option<RosterMelody>,
}

/// A car in a cars file: its fields as entered, and its image.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RosterCar {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<RosterPhoto>,
}

/// A photo embedded in a drivers or cars file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RosterPhoto {
    /// The MIME type: `image/jpeg`, `image/png`, `image/webp` or
    /// `image/svg+xml`.
    #[serde(rename = "type")]
    pub mime: String,
    /// The image, Base64-encoded.
    pub data: String,
}

/// A driver's winner melody embedded in a drivers file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RosterMelody {
    /// The MIME type: `audio/mpeg`, `audio/ogg` or `audio/wav`.
    #[serde(rename = "type")]
    pub mime: String,
    /// The sound file, Base64-encoded.
    pub data: String,
}

impl RosterMelody {
    pub(crate) fn new(audio_type: AudioType, bytes: &[u8]) -> Self {
        RosterMelody {
            mime: audio_type.content_type().to_owned(),
            data: BASE64.encode(bytes),
        }
    }

    /// The sound file, if it is an MP3, Ogg or WAV file of the type it
    /// claims and not larger than a melody may be.
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        if self.data.len() / 4 * 3 > MAX_MELODY_BYTES + 3 {
            return Err("the melody is too large".to_owned());
        }
        let bytes = BASE64
            .decode(self.data.as_bytes())
            .map_err(|_| "the melody is not Base64".to_owned())?;
        match check_melody(&bytes) {
            Ok(audio_type) if audio_type.content_type() == self.mime => Ok(bytes),
            Err(crate::MelodyError::TooLarge) => Err("the melody is too large".to_owned()),
            _ => Err("the melody is not an MP3, Ogg or WAV file of its type".to_owned()),
        }
    }
}

/// Why a drivers or cars file was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RosterFileError {
    /// Not JSON, or JSON of another shape.
    Malformed(String),
    /// Not a file of the kind expected.
    WrongFormat,
    /// A version of the format this SlotPilot does not know.
    UnsupportedVersion(u64),
    /// A version of the format only versions before 0.1.0 wrote.
    TooOld(u64),
    /// A driver or car breaks a rule: its index in the file and why.
    Entry(usize, String),
}

impl fmt::Display for RosterFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RosterFileError::Malformed(error) => write!(f, "not a usable file: {error}"),
            RosterFileError::WrongFormat => write!(f, "not a file of drivers or cars as expected"),
            RosterFileError::UnsupportedVersion(version) => {
                write!(f, "format version {version} is not supported")
            }
            RosterFileError::TooOld(version) => write!(
                f,
                "format version {version} is from before SlotPilot 0.1.0 and no longer \
                 read: import it into SlotPilot 0.2.0 and export it again"
            ),
            RosterFileError::Entry(index, why) => write!(f, "entry {}: {why}", index + 1),
        }
    }
}

impl std::error::Error for RosterFileError {}

/// Which clashing names to replace; any other clash is skipped. Names are
/// compared with [`same_name`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replace(HashSet<String>);

impl Replace {
    /// Replaces the drivers or cars with these names.
    pub fn new<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        Replace(names.into_iter().map(name_key).collect())
    }

    fn contains(&self, name: &str) -> bool {
        self.0.contains(&name_key(name))
    }
}

/// Who a driver of a drivers file is here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Match {
    /// Nobody here: the name is new, or everyone of the name has another
    /// birth date.
    New,
    /// The driver here of the same name and the same birth date, or both
    /// without one and nobody else of the name.
    Same(DriverId),
    /// Maybe one of these drivers here, of the same name: a birth date is
    /// missing on one side, or several fit. Race control says who it is.
    Open(Vec<DriverId>),
}

impl Match {
    /// Whether the driver may be driver `id` here.
    fn may_be(&self, id: DriverId) -> bool {
        match self {
            Match::New => false,
            Match::Same(same) => *same == id,
            Match::Open(ids) => ids.contains(&id),
        }
    }
}

/// What the importer does with a driver of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverChoice {
    /// Leaves them out.
    Skip,
    /// Makes a new driver of them.
    Create,
    /// They are this driver here, who gets the file's fields.
    Replace(DriverId),
}

/// The birth date of a driver of a file, if it gives one.
fn birth_date_of(driver: &RosterDriver) -> Option<BirthDate> {
    BirthDate::stored(driver.birth_date.as_deref()?.trim())
}

/// Who each of `drivers`, those of a file, is among those `known` here.
fn match_drivers(drivers: &[RosterDriver], known: &[Driver]) -> Vec<Match> {
    let matches: Vec<Match> = drivers
        .iter()
        .map(|driver| {
            let date = birth_date_of(driver);
            let name = driver.input().name().full();
            let candidates: Vec<&Driver> = known
                .iter()
                .filter(|here| same_name(&here.name.full(), &name))
                .filter(|here| match (&here.birth_date, &date) {
                    (Some(here), Some(date)) => here == date,
                    _ => true,
                })
                .collect();
            let dated: Vec<&Driver> = candidates
                .iter()
                .copied()
                .filter(|here| date.is_some() && here.birth_date == date)
                .collect();
            let fitting = if dated.is_empty() { candidates } else { dated };
            match fitting.as_slice() {
                [] => Match::New,
                [here] if here.birth_date == date => Match::Same(here.id),
                several => Match::Open(several.iter().map(|here| here.id).collect()),
            }
        })
        .collect();
    // Two drivers of the file cannot both be the same one here.
    let same = |id: DriverId| {
        matches
            .iter()
            .filter(|found| **found == Match::Same(id))
            .count()
    };
    matches
        .iter()
        .map(|found| match found {
            Match::Same(id) if same(*id) > 1 => Match::Open(vec![*id]),
            found => found.clone(),
        })
        .collect()
}

/// How an import went.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ImportCounts {
    pub created: usize,
    pub replaced: usize,
    pub skipped: usize,
}

/// The key two names clash on: lowercased, without extra spaces.
pub(crate) fn name_key(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// Whether two names count as the same driver or car.
pub fn same_name(a: &str, b: &str) -> bool {
    name_key(a) == name_key(b)
}

impl RosterPhoto {
    pub(crate) fn new(image_type: ImageType, bytes: &[u8]) -> Self {
        RosterPhoto {
            mime: image_type.content_type().to_owned(),
            data: BASE64.encode(bytes),
        }
    }

    /// The image, if it is a JPEG, PNG, WebP or SVG of the type it claims
    /// (an SVG one that can be made safe) and not larger than a photo may
    /// be.
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        // Base64 is 4 characters per 3 bytes: refuse before decoding.
        if self.data.len() / 4 * 3 > MAX_PHOTO_BYTES + 3 {
            return Err("the photo is too large".to_owned());
        }
        let bytes = BASE64
            .decode(self.data.as_bytes())
            .map_err(|_| "the photo is not Base64".to_owned())?;
        if bytes.len() > MAX_PHOTO_BYTES {
            return Err("the photo is too large".to_owned());
        }
        match ImageType::detect(&bytes) {
            Some(ImageType::Svg) if self.mime == ImageType::Svg.content_type() => {
                crate::svg::sanitize(&bytes).map_err(|error| error.to_string())?;
                Ok(bytes)
            }
            Some(image_type) if image_type.content_type() == self.mime => Ok(bytes),
            _ => Err("the photo is not a JPEG, PNG, WebP or SVG image of its type".to_owned()),
        }
    }
}

impl RosterDriver {
    fn input(&self) -> DriverInput {
        DriverInput {
            first_name: self.first_name.clone(),
            last_name: self.last_name.clone(),
            short_name: self.short_name.clone(),
            spoken_name: self.spoken_name.clone(),
            birth_date: self.birth_date.clone().map(Some),
            guest: self.guest,
        }
    }

    /// Checks the driver as if entered, the photo and the melody.
    fn check(&self) -> Result<(), String> {
        self.input().checked().map_err(|error| error.to_string())?;
        if let Some(photo) = &self.photo {
            photo.bytes()?;
        }
        if let Some(melody) = &self.melody {
            melody.bytes()?;
        }
        Ok(())
    }
}

impl RosterCar {
    pub fn input(&self) -> CarInput {
        CarInput {
            name: self.name.clone(),
            maker: self.maker.clone(),
            model: self.model.clone(),
            scale: self.scale,
            class: self.class.clone(),
        }
    }

    /// Checks the car as if entered, and its image.
    fn check(&self) -> Result<(), String> {
        self.input().checked().map_err(|error| error.to_string())?;
        if let Some(photo) = &self.photo {
            photo.bytes()?;
        }
        Ok(())
    }
}

/// Reads a file of `format` of one of the `versions`: the format is
/// checked first, then the version, so a newer or a too old file is told
/// apart from a broken one. Versions from 1 below them are
/// [`RosterFileError::TooOld`].
fn read_version(
    json: &str,
    format: &str,
    versions: RangeInclusive<u32>,
) -> Result<serde_json::Value, RosterFileError> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|error| RosterFileError::Malformed(error.to_string()))?;
    if value.get("format").and_then(|f| f.as_str()) != Some(format) {
        return Err(RosterFileError::WrongFormat);
    }
    let read = value
        .get("version")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| RosterFileError::Malformed("no version".to_owned()))?;
    match read {
        _ if (u64::from(*versions.start())..=u64::from(*versions.end())).contains(&read) => {
            Ok(value)
        }
        1.. if read < u64::from(*versions.start()) => Err(RosterFileError::TooOld(read)),
        _ => Err(RosterFileError::UnsupportedVersion(read)),
    }
}

/// The file `value` holds.
fn parse<T: DeserializeOwned>(value: serde_json::Value) -> Result<T, RosterFileError> {
    serde_json::from_value(value).map_err(|error| RosterFileError::Malformed(error.to_string()))
}

/// Checks every entry with `check`.
fn check_entries<T>(
    entries: &[T],
    check: impl Fn(&T) -> Result<(), String>,
) -> Result<(), RosterFileError> {
    for (index, entry) in entries.iter().enumerate() {
        check(entry).map_err(|why| RosterFileError::Entry(index, why))?;
    }
    Ok(())
}

impl DriversFile {
    /// Reads a drivers file and checks every driver, photo and melody.
    pub fn from_json(json: &str) -> Result<Self, RosterFileError> {
        let versions = OLDEST_DRIVERS_VERSION..=DRIVERS_VERSION;
        let file: DriversFile = parse(read_version(json, DRIVERS_FORMAT, versions)?)?;
        let of_version_4 = |d: &RosterDriver| d.birth_date.is_some() || d.guest.is_some();
        if file.version < 4 && file.drivers.iter().any(of_version_4) {
            return Err(RosterFileError::Malformed(
                "a birth date or a guest before version 4".to_owned(),
            ));
        }
        check_entries(&file.drivers, RosterDriver::check)?;
        Ok(file)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("drivers serialize")
    }

    /// The drivers as CSV for spreadsheets, without photos: a header row,
    /// then one row per driver.
    pub fn to_csv(&self) -> String {
        let mut csv = crate::csv::csv_row(
            &[
                "first_name",
                "last_name",
                "short_name",
                "spoken_name",
                "birth_date",
                "guest",
            ]
            .map(str::to_owned),
        );
        for driver in &self.drivers {
            csv.push_str(&crate::csv::csv_row(&[
                driver.first_name.clone(),
                driver.last_name.clone().unwrap_or_default(),
                driver.short_name.clone(),
                driver.spoken_name.clone().unwrap_or_default(),
                driver.birth_date.clone().unwrap_or_default(),
                driver.guest.unwrap_or(false).to_string(),
            ]));
        }
        csv
    }
}

impl CarsFile {
    /// Reads a cars file and checks every car and image.
    pub fn from_json(json: &str) -> Result<Self, RosterFileError> {
        let file: CarsFile = parse(read_version(
            json,
            CARS_FORMAT,
            CARS_VERSION..=CARS_VERSION,
        )?)?;
        check_entries(&file.cars, RosterCar::check)?;
        Ok(file)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("cars serialize")
    }

    /// The cars as CSV for spreadsheets, without images: a header row,
    /// then one row per car.
    pub fn to_csv(&self) -> String {
        let text = |value: &Option<String>| value.clone().unwrap_or_default();
        let mut csv =
            crate::csv::csv_row(&["name", "maker", "model", "scale", "class"].map(str::to_owned));
        for car in &self.cars {
            csv.push_str(&crate::csv::csv_row(&[
                car.name.clone(),
                text(&car.maker),
                text(&car.model),
                car.scale.map(|scale| scale.to_string()).unwrap_or_default(),
                text(&car.class),
            ]));
        }
        csv
    }
}

/// Why an import failed. Nothing in the database changed then.
#[derive(Debug)]
pub enum ImportError {
    Record(RecordError),
    /// A driver's photo or melody, or a car's image, is not usable.
    Photo(String),
    /// A choice names no driver of the file, or a driver here the file's
    /// driver cannot be.
    Choice(usize),
    /// Two drivers of the file were to replace the same one here.
    ReplacedTwice(DriverId),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::Record(error) => write!(f, "{error}"),
            ImportError::Photo(why) => write!(f, "{why}"),
            ImportError::Choice(index) => {
                write!(
                    f,
                    "the choice for driver {} of the file does not fit",
                    index + 1
                )
            }
            ImportError::ReplacedTwice(id) => {
                write!(f, "driver {} is to be replaced twice", id.0)
            }
        }
    }
}

impl std::error::Error for ImportError {}

impl From<RecordError> for ImportError {
    fn from(error: RecordError) -> Self {
        ImportError::Record(error)
    }
}

impl From<DbError> for ImportError {
    fn from(error: DbError) -> Self {
        ImportError::Record(RecordError::Db(error))
    }
}

impl From<rusqlite::Error> for ImportError {
    fn from(error: rusqlite::Error) -> Self {
        ImportError::Record(error.into())
    }
}

impl Database {
    /// Every driver with their photo and melody, as a drivers file.
    pub fn export_drivers(
        &self,
        photos: &Photos,
        melodies: &Melodies,
        exported_at: &str,
    ) -> Result<DriversFile, RecordError> {
        let mut drivers = Vec::new();
        for driver in self.drivers()? {
            let photo = photos
                .read(driver.id)
                .map_err(RecordError::Io)?
                .map(|photo| RosterPhoto::new(photo.image_type, &photo.bytes));
            let melody = melodies
                .read(driver.id)
                .map_err(RecordError::Io)?
                .map(|melody| RosterMelody::new(melody.audio_type, &melody.bytes));
            drivers.push(RosterDriver {
                first_name: driver.name.first,
                last_name: driver.name.last,
                short_name: driver.short_name,
                spoken_name: driver.spoken_name,
                birth_date: driver.birth_date.map(|date| date.as_str().to_owned()),
                guest: Some(driver.guest),
                photo,
                melody,
            });
        }
        Ok(DriversFile {
            format: DRIVERS_FORMAT.to_owned(),
            version: DRIVERS_VERSION,
            exported_at: Some(exported_at.to_owned()),
            drivers,
        })
    }

    /// Every car with its image, as a cars file.
    pub fn export_cars(
        &self,
        photos: &CarPhotos,
        exported_at: &str,
    ) -> Result<CarsFile, RecordError> {
        let mut cars = Vec::new();
        for car in self.cars()? {
            let photo = photos
                .read(car.id)
                .map_err(RecordError::Io)?
                .map(|photo| RosterPhoto::new(photo.image_type, &photo.bytes));
            cars.push(RosterCar {
                name: car.name,
                maker: car.maker,
                model: car.model,
                scale: car.scale,
                class: car.class,
                photo,
            });
        }
        Ok(CarsFile {
            format: CARS_FORMAT.to_owned(),
            version: CARS_VERSION,
            exported_at: Some(exported_at.to_owned()),
            cars,
        })
    }

    /// Who each driver of `file` is here, in the order of the file, as
    /// [`Database::import_drivers`] takes them.
    pub fn match_drivers(&self, file: &DriversFile) -> Result<Vec<Match>, DbError> {
        Ok(match_drivers(&file.drivers, &self.drivers()?))
    }

    /// Adds the drivers of `file`, checked by [`DriversFile::from_json`].
    /// What becomes of each: as `choices` say, by the index in the file;
    /// without a choice one who is here already ([`Match::Same`]) is
    /// replaced if `replace` names them, else skipped, and one who may be
    /// here ([`Match::Open`]) is skipped, never guessed. A replaced driver
    /// gets the photo and the melody of the file, or none, but keeps a
    /// birth date the file does not give, and stays a guest or a regular
    /// driver if the file does not say. The database changes all at once
    /// or not at all; photos and melodies are written afterwards.
    pub fn import_drivers(
        &self,
        file: &DriversFile,
        replace: &Replace,
        choices: &HashMap<usize, DriverChoice>,
        photos: &Photos,
        melodies: &Melodies,
    ) -> Result<ImportCounts, ImportError> {
        if let Some(&index) = choices.keys().find(|&&index| index >= file.drivers.len()) {
            return Err(ImportError::Choice(index));
        }
        let mut counts = ImportCounts::default();
        let mut new_photos: Vec<(DriverId, Option<Vec<u8>>)> = Vec::new();
        let mut new_melodies: Vec<(DriverId, Option<Vec<u8>>)> = Vec::new();
        self.atomically(|db| -> Result<(), ImportError> {
            let known = db.drivers()?;
            let matches = match_drivers(&file.drivers, &known);
            let mut replaced = HashSet::new();
            for (index, (driver, found)) in file.drivers.iter().zip(&matches).enumerate() {
                let mut input = driver.input();
                let photo = match &driver.photo {
                    Some(photo) => Some(photo.bytes().map_err(ImportError::Photo)?),
                    None => None,
                };
                let melody = match &driver.melody {
                    Some(melody) => Some(melody.bytes().map_err(ImportError::Photo)?),
                    None => None,
                };
                let choice = match (choices.get(&index), found) {
                    (Some(&choice), _) => choice,
                    (None, Match::New) => DriverChoice::Create,
                    (None, Match::Same(id)) if replace.contains(&input.name().full()) => {
                        DriverChoice::Replace(*id)
                    }
                    (None, _) => DriverChoice::Skip,
                };
                let id = match choice {
                    DriverChoice::Skip => {
                        counts.skipped += 1;
                        continue;
                    }
                    DriverChoice::Create => {
                        counts.created += 1;
                        db.create_driver(&input)?.id
                    }
                    DriverChoice::Replace(id) => {
                        if !(known.iter().any(|here| here.id == id) && found.may_be(id)) {
                            return Err(ImportError::Choice(index));
                        }
                        if !replaced.insert(id) {
                            return Err(ImportError::ReplacedTwice(id));
                        }
                        if birth_date_of(driver).is_none() {
                            // Theirs stays.
                            input.birth_date = None;
                        }
                        db.update_driver(id, &input)?;
                        // Their photo and melody may be others too.
                        db.mark_changed(id)?;
                        counts.replaced += 1;
                        id
                    }
                };
                new_photos.push((id, photo));
                new_melodies.push((id, melody));
            }
            Ok(())
        })?;
        write_photos(photos, new_photos, "driver");
        write_melodies(melodies, new_melodies);
        Ok(counts)
    }

    /// Adds the cars of `file`, checked by [`CarsFile::from_json`]. One
    /// whose name exists already is replaced if `replace` names it, else
    /// skipped. A replaced car gets the image of the file, or none. The
    /// database changes all at once or not at all; images are written
    /// afterwards.
    pub fn import_cars(
        &self,
        file: &CarsFile,
        replace: &Replace,
        photos: &CarPhotos,
    ) -> Result<ImportCounts, ImportError> {
        let mut counts = ImportCounts::default();
        let mut new_photos = Vec::new();
        self.atomically(|db| -> Result<(), ImportError> {
            for car in &file.cars {
                let input = car.input();
                let photo = match &car.photo {
                    Some(photo) => Some(photo.bytes().map_err(ImportError::Photo)?),
                    None => None,
                };
                let existing = db
                    .cars()?
                    .into_iter()
                    .filter(|known| same_name(&known.name, &car.name))
                    .map(|known| known.id)
                    .min();
                let id = match existing {
                    Some(id) if replace.contains(&car.name) => {
                        db.update_car(id, &input)?;
                        // Its image may be another too.
                        db.mark_changed(id)?;
                        counts.replaced += 1;
                        id
                    }
                    Some(_) => {
                        counts.skipped += 1;
                        continue;
                    }
                    None => {
                        counts.created += 1;
                        db.create_car(&input)?.id
                    }
                };
                new_photos.push((id, photo));
            }
            Ok(())
        })?;
        write_photos(photos, new_photos, "car");
        Ok(counts)
    }
}

/// Writes the photos of an import (`None`: removes one); a photo that
/// cannot be written is logged, since the records are in already.
fn write_photos<Id: PhotoOwner>(
    photos: &Photos<Id>,
    new_photos: Vec<(Id, Option<Vec<u8>>)>,
    owner: &str,
) {
    for (id, photo) in new_photos {
        let key = id.photo_key();
        let saved = match photo {
            Some(bytes) => photos.save(id, &bytes).map(drop),
            None => photos.remove(id).map_err(crate::PhotoError::Io),
        };
        if let Err(error) = saved {
            tracing::error!("cannot write the photo of {owner} {key}: {error}");
        }
    }
}

/// Writes the melodies of an import (`None`: removes one); one that cannot
/// be written is logged, since the drivers are in already.
fn write_melodies(melodies: &Melodies, new_melodies: Vec<(DriverId, Option<Vec<u8>>)>) {
    for (id, melody) in new_melodies {
        let saved = match melody {
            Some(bytes) => melodies.save(id, &bytes).map(drop),
            None => melodies.remove(id).map_err(crate::MelodyError::Io),
        };
        if let Err(error) = saved {
            tracing::error!("cannot write the melody of driver {}: {error}", id.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::melodies::tests::{MP3, OGG, WAV};
    use crate::photos::tests::png;

    fn driver(name: &str, short: &str) -> DriverInput {
        DriverInput::named(name, short)
    }

    fn car(name: &str, maker: Option<&str>) -> CarInput {
        CarInput {
            name: name.to_owned(),
            maker: maker.map(str::to_owned),
            ..CarInput::default()
        }
    }

    fn sample() -> (tempfile::TempDir, Photos, Melodies, Database) {
        let folder = tempfile::tempdir().unwrap();
        let photos = Photos::new(folder.path());
        let melodies = Melodies::new(folder.path());
        let db = Database::open_in_memory().unwrap();
        let anna = db
            .create_driver(&DriverInput {
                spoken_name: Some("Anna Schmitt".to_owned()),
                birth_date: Some(Some("1987-05-03".to_owned())),
                ..driver("Anna Schmidt", "SMI")
            })
            .unwrap();
        db.create_driver(&DriverInput {
            guest: Some(true),
            ..driver("Bert", "BER")
        })
        .unwrap();
        photos.save(anna.id, &png()).unwrap();
        melodies.save(anna.id, MP3).unwrap();
        let porsche = db.create_car(&car("Porsche 911", Some("Carrera"))).unwrap();
        photos.cars().save(porsche.id, &png()).unwrap();
        (folder, photos, melodies, db)
    }

    fn drivers_json(drivers: serde_json::Value) -> String {
        json!({"format": "slotpilot.drivers", "version": 4, "drivers": drivers}).to_string()
    }

    fn cars_json(cars: serde_json::Value) -> String {
        json!({"format": "slotpilot.cars", "version": 1, "cars": cars}).to_string()
    }

    fn lines(csv: String) -> Vec<String> {
        csv.trim_end().split("\r\n").map(str::to_owned).collect()
    }

    #[test]
    fn a_drivers_export_holds_every_driver_with_their_photo() {
        let (_folder, photos, melodies, db) = sample();
        let file = db
            .export_drivers(&photos, &melodies, "2026-12-06T18:30:00Z")
            .unwrap();
        assert_eq!(file.format, "slotpilot.drivers");
        assert_eq!(file.version, 4);
        assert_eq!(file.exported_at.as_deref(), Some("2026-12-06T18:30:00Z"));
        assert_eq!(file.drivers.len(), 2);
        let anna = &file.drivers[0];
        assert_eq!(anna.first_name, "Anna");
        assert_eq!(anna.last_name.as_deref(), Some("Schmidt"));
        assert_eq!(anna.spoken_name.as_deref(), Some("Anna Schmitt"));
        let photo = anna.photo.as_ref().unwrap();
        assert_eq!(photo.mime, "image/png");
        assert_eq!(photo.bytes().unwrap(), png());
        assert_eq!(file.drivers[1].photo, None);
        let melody = anna.melody.as_ref().unwrap();
        assert_eq!(melody.mime, "audio/mpeg");
        assert_eq!(melody.bytes().unwrap(), MP3);
        assert_eq!(file.drivers[1].melody, None);
        assert_eq!(DriversFile::from_json(&file.to_json()).unwrap(), file);
    }

    #[test]
    fn a_cars_export_holds_every_car_with_its_image() {
        let (_folder, photos, _, db) = sample();
        let file = db
            .export_cars(&photos.cars(), "2026-12-06T18:30:00Z")
            .unwrap();
        assert_eq!(file.format, "slotpilot.cars");
        assert_eq!(file.cars.len(), 1);
        assert_eq!(file.cars[0].maker.as_deref(), Some("Carrera"));
        let image = file.cars[0].photo.as_ref().unwrap();
        assert_eq!(image.mime, "image/png");
        assert_eq!(image.bytes().unwrap(), png());
        assert_eq!(CarsFile::from_json(&file.to_json()).unwrap(), file);
    }

    #[test]
    fn drivers_and_cars_have_a_csv_each_without_photos() {
        let (_folder, photos, melodies, db) = sample();
        let drivers = db.export_drivers(&photos, &melodies, "x").unwrap();
        assert_eq!(
            lines(drivers.to_csv()),
            [
                "first_name,last_name,short_name,spoken_name,birth_date,guest",
                "Anna,Schmidt,SMI,Anna Schmitt,1987-05-03,false",
                "Bert,,BER,,,true",
            ]
        );
        let cars = db.export_cars(&photos.cars(), "x").unwrap();
        assert_eq!(
            lines(cars.to_csv()),
            ["name,maker,model,scale,class", "Porsche 911,Carrera,,,"]
        );
    }

    #[test]
    fn names_a_spreadsheet_would_run_are_made_text_in_the_csv() {
        let (_folder, photos, melodies, db) = sample();
        db.create_driver(&DriverInput::named("=1+1", "ONE"))
            .unwrap();
        let drivers = db.export_drivers(&photos, &melodies, "x").unwrap();
        assert!(lines(drivers.to_csv()).contains(&"'=1+1,,ONE,,,false".to_owned()));
    }

    #[test]
    fn scales_are_numbers() {
        let file = CarsFile::from_json(&cars_json(json!([
            {"name": "A", "scale": 32},
            {"name": "D", "scale": null},
            {"name": "E"},
        ])))
        .unwrap();
        let scales: Vec<_> = file.cars.iter().map(|car| car.scale).collect();
        assert_eq!(scales, [Some(32), None, None]);
        assert!(file.to_json().contains(r#""scale": 32"#));
        assert!(file.to_csv().contains("A,,,32,\r\n"));
        assert!(matches!(
            CarsFile::from_json(&cars_json(json!([{"name": "A", "scale": "1:32"}]))),
            Err(RosterFileError::Malformed(_))
        ));
        assert!(matches!(
            CarsFile::from_json(&cars_json(json!([{"name": "A", "scale": 0}]))),
            Err(RosterFileError::Entry(0, _))
        ));
    }

    #[test]
    fn other_formats_and_versions_are_refused() {
        let other = r#"{"format": "slotpilot.track", "version": 1}"#;
        assert_eq!(
            DriversFile::from_json(other),
            Err(RosterFileError::WrongFormat)
        );
        assert_eq!(
            CarsFile::from_json(&drivers_json(json!([]))),
            Err(RosterFileError::WrongFormat)
        );
        assert_eq!(
            DriversFile::from_json(&cars_json(json!([]))),
            Err(RosterFileError::WrongFormat)
        );
        let roster = r#"{"format": "slotpilot.roster", "version": 1, "drivers": [], "cars": []}"#;
        assert_eq!(
            DriversFile::from_json(roster),
            Err(RosterFileError::WrongFormat)
        );
        let newer = r#"{"format": "slotpilot.drivers", "version": 5, "drivers": []}"#;
        assert_eq!(
            DriversFile::from_json(newer),
            Err(RosterFileError::UnsupportedVersion(5))
        );
        for version in [0, 5] {
            let cars = json!({"format": "slotpilot.cars", "version": version, "cars": []});
            assert_eq!(
                CarsFile::from_json(&cars.to_string()),
                Err(RosterFileError::UnsupportedVersion(version))
            );
        }
        assert!(matches!(
            DriversFile::from_json("not json"),
            Err(RosterFileError::Malformed(_))
        ));
    }

    #[test]
    fn unknown_fields_are_refused() {
        let json = drivers_json(json!([{"first_name": "Anna", "short_name": "ANN", "nick": "x"}]));
        assert!(matches!(
            DriversFile::from_json(&json),
            Err(RosterFileError::Malformed(_))
        ));
        let json =
            drivers_json(json!([{"first_name": "Anna", "name": "Anna", "short_name": "ANN"}]));
        assert!(matches!(
            DriversFile::from_json(&json),
            Err(RosterFileError::Malformed(_))
        ));
        let json = json!({"format": "slotpilot.drivers", "version": 3, "drivers": [], "cars": []});
        assert!(matches!(
            DriversFile::from_json(&json.to_string()),
            Err(RosterFileError::Malformed(_))
        ));
    }

    #[test]
    fn drivers_and_cars_are_checked_as_when_entered() {
        let json = drivers_json(json!([{"first_name": "Anna", "short_name": "ANNA"}]));
        assert!(matches!(
            DriversFile::from_json(&json),
            Err(RosterFileError::Entry(0, _))
        ));
        assert!(matches!(
            CarsFile::from_json(&cars_json(json!([{"name": "GT3"}, {"name": " "}]))),
            Err(RosterFileError::Entry(1, _))
        ));
    }

    #[test]
    fn photos_must_be_images_of_their_type() {
        for photo in [
            json!({"type": "image/png", "data": "not base64!"}),
            json!({"type": "image/jpeg", "data": BASE64.encode(png())}),
            json!({"type": "image/png", "data": BASE64.encode(b"text")}),
            json!({"type": "image/png", "data": BASE64.encode(SVG)}),
            json!({"type": "image/svg+xml", "data": BASE64.encode(b"<svg>")}),
        ] {
            let json = cars_json(json!([{"name": "GT3", "photo": photo}]));
            assert!(
                matches!(
                    CarsFile::from_json(&json),
                    Err(RosterFileError::Entry(0, _))
                ),
                "{photo}"
            );
            let json =
                drivers_json(json!([{"first_name": "Anna", "short_name": "ANN", "photo": photo}]));
            assert!(
                matches!(
                    DriversFile::from_json(&json),
                    Err(RosterFileError::Entry(0, _))
                ),
                "{photo}"
            );
        }
    }

    const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="1"/></svg>"#;

    #[test]
    fn svg_photos_are_taken_and_made_safe() {
        let json = drivers_json(json!([{"first_name": "Anna", "short_name": "ANN",
            "photo": {"type": "image/svg+xml", "data": BASE64.encode(SVG)}}]));
        let file = DriversFile::from_json(&json).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let photos = Photos::new(folder.path());
        let melodies = Melodies::new(folder.path());
        let db = Database::open_in_memory().unwrap();
        db.import_drivers(
            &file,
            &Replace::default(),
            &HashMap::new(),
            &photos,
            &melodies,
        )
        .unwrap();
        let anna = db.drivers().unwrap()[0].id;
        let photo = photos.read(anna).unwrap().unwrap();
        assert_eq!(photo.image_type, ImageType::Svg);
        let written = db.export_drivers(&photos, &melodies, "x").unwrap();
        assert_eq!(
            written.drivers[0].photo.as_ref().unwrap().mime,
            "image/svg+xml"
        );
    }

    #[test]
    fn photos_larger_than_allowed_are_refused() {
        let mut big = png();
        big.resize(MAX_PHOTO_BYTES + 1, 0);
        let json = drivers_json(json!([{"first_name": "Anna", "short_name": "ANN",
            "photo": {"type": "image/png", "data": BASE64.encode(&big)}}]));
        assert!(matches!(
            DriversFile::from_json(&json),
            Err(RosterFileError::Entry(0, _))
        ));
    }

    #[test]
    fn importing_into_an_empty_database_creates_everything_with_photos() {
        let (_folder, photos, melodies, db) = sample();
        let drivers = db.export_drivers(&photos, &melodies, "x").unwrap();
        let cars = db.export_cars(&photos.cars(), "x").unwrap();
        let target_folder = tempfile::tempdir().unwrap();
        let target_photos = Photos::new(target_folder.path());
        let target_melodies = Melodies::new(target_folder.path());
        let target = Database::open_in_memory().unwrap();
        let counts = target
            .import_drivers(
                &drivers,
                &Replace::default(),
                &HashMap::new(),
                &target_photos,
                &target_melodies,
            )
            .unwrap();
        assert_eq!(counts.created, 2);
        let counts = target
            .import_cars(&cars, &Replace::default(), &target_photos.cars())
            .unwrap();
        assert_eq!(counts.created, 1);
        let names: Vec<_> = target
            .drivers()
            .unwrap()
            .into_iter()
            .map(|d| d.name.full())
            .collect();
        assert_eq!(names, ["Anna Schmidt", "Bert"]);
        let cars: Vec<_> = target.cars().unwrap().into_iter().map(|c| c.name).collect();
        assert_eq!(cars, ["Porsche 911"]);
        let anna = &target.drivers().unwrap()[0];
        assert_eq!(target_photos.read(anna.id).unwrap().unwrap().bytes, png());
        assert_eq!(target_melodies.read(anna.id).unwrap().unwrap().bytes, MP3);
        let porsche = target.cars().unwrap()[0].id;
        assert_eq!(
            target_photos.cars().read(porsche).unwrap().unwrap().bytes,
            png()
        );
    }

    #[test]
    fn clashing_drivers_are_skipped_unless_replaced() {
        let (_folder, photos, melodies, db) = sample();
        let file = DriversFile::from_json(&drivers_json(json!([
            {"first_name": " anna", "last_name": " schmidt ", "short_name": "ANS",
             "birth_date": "1987-05-03"},
            {"first_name": "BERT", "short_name": "BRT"},
            {"first_name": "Cleo", "short_name": "CLE"},
        ])))
        .unwrap();
        let counts = db
            .import_drivers(
                &file,
                &Replace::new(["Anna Schmidt"]),
                &HashMap::new(),
                &photos,
                &melodies,
            )
            .unwrap();
        assert_eq!(
            counts,
            ImportCounts {
                created: 1,
                replaced: 1,
                skipped: 1
            }
        );
        let drivers = db.drivers().unwrap();
        let anna = drivers.iter().find(|d| d.short_name == "ANS").unwrap();
        assert_eq!(anna.name.full(), "anna schmidt", "replaced, keeping the id");
        assert_eq!(anna.spoken_name, None);
        assert!(
            photos.find(anna.id).unwrap().is_none(),
            "the file had no photo"
        );
        assert!(
            drivers.iter().any(|d| d.short_name == "BER"),
            "Bert is kept"
        );
    }

    #[test]
    fn clashing_cars_are_skipped_unless_replaced() {
        let (_folder, photos, _, db) = sample();
        let photos = photos.cars();
        let file = CarsFile::from_json(&cars_json(json!([
            {"name": "porsche 911", "maker": "Other"},
            {"name": "BMW"},
        ])))
        .unwrap();
        let counts = db
            .import_cars(&file, &Replace::new(["Porsche 911"]), &photos)
            .unwrap();
        assert_eq!(
            counts,
            ImportCounts {
                created: 1,
                replaced: 1,
                skipped: 0
            }
        );
        let cars = db.cars().unwrap();
        assert_eq!(cars.len(), 2);
        let porsche = cars
            .iter()
            .find(|c| same_name(&c.name, "Porsche 911"))
            .unwrap();
        assert_eq!(porsche.maker.as_deref(), Some("Other"));
        assert!(
            photos.find(porsche.id).unwrap().is_none(),
            "the file had no image"
        );
        let counts = db.import_cars(&file, &Replace::default(), &photos).unwrap();
        assert_eq!(counts.skipped, 2);
    }

    #[test]
    fn drivers_files_from_before_0_1_0_are_too_old() {
        for (version, drivers) in [
            (1, json!([{"name": "Anna Schmidt", "short_name": "ANS"}])),
            (2, json!([{"first_name": "Anna", "short_name": "ANS"}])),
        ] {
            let json =
                json!({"format": "slotpilot.drivers", "version": version, "drivers": drivers});
            let error = DriversFile::from_json(&json.to_string()).unwrap_err();
            assert_eq!(error, RosterFileError::TooOld(version));
            assert!(error.to_string().contains("0.2.0"), "{error}");
        }
    }

    fn with_melody(melody: serde_json::Value) -> serde_json::Value {
        json!([{"first_name": "Anna", "last_name": "Schmidt", "short_name": "ANS",
                "birth_date": "1987-05-03", "melody": melody}])
    }

    #[test]
    fn melodies_must_be_sound_files_of_their_type() {
        for (mime, bytes) in [("audio/mpeg", MP3), ("audio/ogg", OGG), ("audio/wav", WAV)] {
            let json = drivers_json(with_melody(
                json!({"type": mime, "data": BASE64.encode(bytes)}),
            ));
            let file = DriversFile::from_json(&json).unwrap();
            assert_eq!(
                file.drivers[0].melody.as_ref().unwrap().bytes().unwrap(),
                bytes
            );
        }
        let mut big = MP3.to_vec();
        big.resize(MAX_MELODY_BYTES + 1, 0);
        for melody in [
            json!({"type": "audio/mpeg", "data": "not base64!"}),
            json!({"type": "audio/ogg", "data": BASE64.encode(MP3)}),
            json!({"type": "audio/mpeg", "data": BASE64.encode(png())}),
            json!({"type": "audio/flac", "data": BASE64.encode(b"fLaC")}),
            json!({"type": "audio/mpeg", "data": BASE64.encode(&big)}),
        ] {
            let json = drivers_json(with_melody(melody.clone()));
            assert!(
                matches!(
                    DriversFile::from_json(&json),
                    Err(RosterFileError::Entry(0, _))
                ),
                "{melody}"
            );
        }
    }

    #[test]
    fn a_replaced_driver_gets_the_files_melody() {
        let (_folder, photos, melodies, db) = sample();
        let anna = db.drivers().unwrap()[0].id;
        let replace = Replace::new(["Anna Schmidt"]);
        assert_eq!(melodies.read(anna).unwrap().unwrap().bytes, MP3);
        let ogg = DriversFile::from_json(&drivers_json(with_melody(
            json!({"type": "audio/ogg", "data": BASE64.encode(OGG)}),
        )))
        .unwrap();
        db.import_drivers(&ogg, &replace, &HashMap::new(), &photos, &melodies)
            .unwrap();
        assert_eq!(melodies.read(anna).unwrap().unwrap().bytes, OGG);
        let none = DriversFile::from_json(&drivers_json(json!([
            {"first_name": "Anna", "last_name": "Schmidt", "short_name": "ANS",
             "birth_date": "1987-05-03"},
        ])))
        .unwrap();
        db.import_drivers(&none, &replace, &HashMap::new(), &photos, &melodies)
            .unwrap();
        assert_eq!(melodies.find(anna).unwrap(), None);
    }

    #[test]
    fn a_first_name_of_two_words_stays_one_when_moved() {
        let (_folder, photos, melodies, db) = sample();
        db.create_driver(&DriverInput {
            first_name: "Anna Lena".to_owned(),
            ..driver("", "ANL")
        })
        .unwrap();
        let file = db.export_drivers(&photos, &melodies, "x").unwrap();
        let read = DriversFile::from_json(&file.to_json()).unwrap();
        let lena = read.drivers.iter().find(|d| d.short_name == "ANL").unwrap();
        assert_eq!(lena.first_name, "Anna Lena");
        assert_eq!(lena.last_name, None);
    }

    /// A database with these drivers, each with a birth date or none, and
    /// the folders of their photos and melodies.
    fn known(drivers: &[(&str, &str, Option<&str>)]) -> (tempfile::TempDir, Database) {
        let db = Database::open_in_memory().unwrap();
        for (name, short, date) in drivers {
            db.create_driver(&DriverInput {
                birth_date: Some(date.map(str::to_owned)),
                ..driver(name, short)
            })
            .unwrap();
        }
        (tempfile::tempdir().unwrap(), db)
    }

    /// A file with a driver "Jonas Keller" per birth date.
    fn kellers(dates: &[Option<&str>]) -> DriversFile {
        let drivers: Vec<_> = dates
            .iter()
            .map(|date| {
                json!({"first_name": "jonas ", "last_name": "KELLER", "short_name": "NEW",
                       "birth_date": date})
            })
            .collect();
        DriversFile::from_json(&drivers_json(json!(drivers))).unwrap()
    }

    const A: Option<&str> = Some("1987-05-03");
    const B: Option<&str> = Some("2001-11-30");

    #[test]
    fn name_and_birth_date_say_who_a_driver_of_the_file_is() {
        let (new, same, open) = (Match::New, Match::Same, Match::Open);
        for (here, file, expected) in [
            (vec![], vec![A], vec![new.clone()]),
            (vec![A], vec![A], vec![same(DriverId(1))]),
            (vec![A], vec![B], vec![new.clone()]),
            (vec![None], vec![None], vec![same(DriverId(1))]),
            // Missing on one side.
            (vec![A], vec![None], vec![open(vec![DriverId(1)])]),
            (vec![None], vec![A], vec![open(vec![DriverId(1)])]),
            (
                vec![A, None],
                vec![None],
                vec![open(vec![DriverId(1), DriverId(2)])],
            ),
            (vec![A, None], vec![B], vec![open(vec![DriverId(2)])]),
            // The same date goes before a missing one.
            (vec![None, A], vec![A], vec![same(DriverId(2))]),
            // Several fit.
            (
                vec![None, None],
                vec![None],
                vec![open(vec![DriverId(1), DriverId(2)])],
            ),
            (
                vec![A, A],
                vec![A],
                vec![open(vec![DriverId(1), DriverId(2)])],
            ),
            (
                vec![A, B],
                vec![B, A],
                vec![same(DriverId(2)), same(DriverId(1))],
            ),
            // Two of the file cannot be the same one here.
            (
                vec![None],
                vec![None, None],
                vec![open(vec![DriverId(1)]), open(vec![DriverId(1)])],
            ),
        ] {
            let here: Vec<_> = here
                .into_iter()
                .map(|d| ("Jonas Keller", "JKE", d))
                .collect();
            let (_folder, db) = known(&here);
            assert_eq!(
                db.match_drivers(&kellers(&file)).unwrap(),
                expected,
                "{here:?} {file:?}"
            );
        }
    }

    #[test]
    fn an_import_never_guesses_who_a_driver_is() {
        let (folder, db) = known(&[("Jonas Keller", "JKE", A)]);
        let (photos, melodies) = (Photos::new(folder.path()), Melodies::new(folder.path()));
        let import = |file: &DriversFile, choices: &[(usize, DriverChoice)]| {
            let choices = choices.iter().copied().collect();
            db.import_drivers(
                file,
                &Replace::new(["Jonas Keller"]),
                &choices,
                &photos,
                &melodies,
            )
        };
        let shown = || -> Vec<(String, Option<String>)> {
            db.drivers()
                .unwrap()
                .into_iter()
                .map(|d| {
                    (
                        d.short_name,
                        d.birth_date.map(|date| date.as_str().to_owned()),
                    )
                })
                .collect()
        };
        let one = |short: &str, date: Option<&str>| (short.to_owned(), date.map(str::to_owned));
        // Not said who it is: skipped, though the name is to be replaced.
        let gap = kellers(&[None]);
        assert_eq!(import(&gap, &[]).unwrap().skipped, 1);
        assert_eq!(shown(), [one("JKE", A)]);
        // The same driver: the date here stays.
        let same = DriverChoice::Replace(DriverId(1));
        assert_eq!(import(&gap, &[(0, same)]).unwrap().replaced, 1);
        assert_eq!(shown(), [one("NEW", A)]);
        // Another one.
        assert_eq!(
            import(&gap, &[(0, DriverChoice::Create)]).unwrap().created,
            1
        );
        assert_eq!(shown(), [one("NEW", A), one("NEW", None)]);
        // Two different dates are two drivers, without asking.
        assert_eq!(
            import(&kellers(&[A, B]), &[(0, DriverChoice::Skip)])
                .unwrap()
                .skipped,
            2
        );
    }

    #[test]
    fn a_choice_that_does_not_fit_changes_nothing() {
        let (folder, db) = known(&[("Jonas Keller", "JKE", A), ("Anna Berg", "ABE", None)]);
        let (photos, melodies) = (Photos::new(folder.path()), Melodies::new(folder.path()));
        let refused = |file: &DriversFile, choices: &[(usize, DriverChoice)]| {
            let choices = choices.iter().copied().collect();
            db.import_drivers(file, &Replace::default(), &choices, &photos, &melodies)
                .unwrap_err()
        };
        let replace = |id| DriverChoice::Replace(DriverId(id));
        let two = kellers(&[None, None]);
        assert!(matches!(
            refused(&two, &[(1, replace(2))]),
            ImportError::Choice(1)
        ));
        assert!(matches!(
            refused(&two, &[(0, replace(9))]),
            ImportError::Choice(0)
        ));
        assert!(matches!(
            refused(&two, &[(2, DriverChoice::Skip)]),
            ImportError::Choice(2)
        ));
        assert!(matches!(
            refused(&kellers(&[B]), &[(0, replace(1))]),
            ImportError::Choice(0)
        ));
        assert!(matches!(
            refused(&two, &[(0, replace(1)), (1, replace(1))]),
            ImportError::ReplacedTwice(DriverId(1))
        ));
        let shorts: Vec<_> = db
            .drivers()
            .unwrap()
            .into_iter()
            .map(|d| d.short_name)
            .collect();
        assert_eq!(shorts, ["ABE", "JKE"]);
    }

    #[test]
    fn files_of_0_1_0_and_0_2_0_still_import_and_leave_birth_dates() {
        let (folder, db) = known(&[("Jonas Keller", "JKE", A)]);
        let (photos, melodies) = (Photos::new(folder.path()), Melodies::new(folder.path()));
        let version_3 = |driver: serde_json::Value| {
            json!({"format": "slotpilot.drivers", "version": 3, "drivers": [driver]}).to_string()
        };
        let jonas = json!({"first_name": "Jonas", "last_name": "Keller", "short_name": "JON"});
        let file = DriversFile::from_json(&version_3(jonas)).unwrap();
        let choice = HashMap::from([(0, DriverChoice::Replace(DriverId(1)))]);
        db.import_drivers(&file, &Replace::default(), &choice, &photos, &melodies)
            .unwrap();
        let jonas = db.drivers().unwrap().remove(0);
        assert_eq!(jonas.short_name, "JON");
        assert_eq!(jonas.birth_date.unwrap().as_str(), "1987-05-03");
        let dated = json!({"first_name": "Jonas", "short_name": "JON", "birth_date": "1987-05-03"});
        assert!(matches!(
            DriversFile::from_json(&version_3(dated)),
            Err(RosterFileError::Malformed(_))
        ));
    }

    #[test]
    fn a_file_makes_guests_only_where_it_says_so() {
        let (folder, db) = known(&[("Jonas Keller", "JKE", A), ("Pia Lang", "PIA", None)]);
        let (photos, melodies) = (Photos::new(folder.path()), Melodies::new(folder.path()));
        let pia = DriverInput {
            guest: Some(true),
            ..driver("Pia Lang", "PIA")
        };
        db.update_driver(DriverId(2), &pia).unwrap();
        let import = |guest: serde_json::Value| {
            let file = DriversFile::from_json(&drivers_json(json!([
                {"first_name": "Jonas", "last_name": "Keller", "short_name": "JKE",
                 "birth_date": "1987-05-03", "guest": guest},
                {"first_name": "Pia", "last_name": "Lang", "short_name": "PIA", "guest": guest},
            ])))
            .unwrap();
            let all = Replace::new(["Jonas Keller", "Pia Lang"]);
            db.import_drivers(&file, &all, &HashMap::new(), &photos, &melodies)
                .unwrap();
            [1, 2].map(|id| db.driver(DriverId(id)).unwrap().unwrap().guest)
        };
        assert_eq!(import(serde_json::Value::Null), [false, true]);
        assert_eq!(import(json!(true)), [true, true]);
        assert_eq!(import(json!(false)), [false, false]);
    }
}
