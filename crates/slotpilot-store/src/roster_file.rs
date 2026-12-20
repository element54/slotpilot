//! Drivers and cars as files, to move them to another SlotPilot. Each kind
//! has a format of its own: `slotpilot.drivers` and `slotpilot.cars`, JSON
//! with the photos (a car's image) embedded, a driver's winner melody too
//! (described by `schemas/slotpilot.drivers.v3.schema.json` and
//! `schemas/slotpilot.cars.v1.schema.json`), plus a CSV each without
//! photos for spreadsheets. Ids are not part of them: they mean nothing
//! elsewhere. Drivers files of version 2
//! (`schemas/slotpilot.drivers.v2.schema.json`), without melodies, and of
//! version 1 (`schemas/slotpilot.drivers.v1.schema.json`), with one name
//! per driver, are still read, the name split as [`DriverName::split`]
//! does.
//!
//! Importing matches drivers (by "First Last") and cars by name, ignoring
//! case and extra spaces. A name that exists already is skipped, unless the importer asks
//! to replace it.

use std::collections::HashSet;
use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::cars::CarInput;
use crate::db::{Database, DbError};
use crate::drivers::{DriverId, DriverInput, DriverName};
use crate::melodies::{AudioType, MAX_MELODY_BYTES, Melodies, check_melody};
use crate::photos::{CarPhotos, ImageType, MAX_PHOTO_BYTES, PhotoOwner, Photos};
use crate::record::RecordError;

/// The `format` of a drivers file.
pub const DRIVERS_FORMAT: &str = "slotpilot.drivers";
/// The `format` of a cars file.
pub const CARS_FORMAT: &str = "slotpilot.cars";
/// The version of drivers files that this SlotPilot writes; it also reads
/// versions 1 and 2.
pub const DRIVERS_VERSION: u32 = 3;
/// The first version of drivers files with winner melodies.
const MELODIES_SINCE: u32 = 3;
/// The version of cars files that this SlotPilot writes and reads.
pub const CARS_VERSION: u32 = 1;

/// Drivers, as written to and read from a drivers file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriversFile {
    pub format: String,
    /// [`DRIVERS_VERSION`] when written; as read for a file read, so an
    /// older one is known not to speak of melodies.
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<RosterPhoto>,
    /// The winner melody, since version 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub melody: Option<RosterMelody>,
}

/// A drivers file of version 1: one name per driver.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DriversFileV1 {
    format: String,
    version: u32,
    #[serde(default)]
    exported_at: Option<String>,
    drivers: Vec<RosterDriverV1>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RosterDriverV1 {
    name: String,
    short_name: String,
    #[serde(default)]
    spoken_name: Option<String>,
    #[serde(default)]
    photo: Option<RosterPhoto>,
}

impl From<DriversFileV1> for DriversFile {
    fn from(file: DriversFileV1) -> Self {
        DriversFile {
            format: file.format,
            version: file.version,
            exported_at: file.exported_at,
            drivers: file.drivers.into_iter().map(RosterDriver::from).collect(),
        }
    }
}

impl From<RosterDriverV1> for RosterDriver {
    fn from(driver: RosterDriverV1) -> Self {
        let name = DriverName::split(&driver.name);
        RosterDriver {
            first_name: name.first,
            last_name: name.last,
            short_name: driver.short_name,
            spoken_name: driver.spoken_name,
            photo: driver.photo,
            melody: None,
        }
    }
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

/// How an import went.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ImportCounts {
    pub created: usize,
    pub replaced: usize,
    pub skipped: usize,
}

/// The key two names clash on: lowercased, without extra spaces.
fn name_key(name: &str) -> String {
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

/// Reads a file of `format` and its version: the format is checked first
/// and the version has to be one up to `newest`, so a newer file is told
/// apart from a broken one.
fn read_version(
    json: &str,
    format: &str,
    newest: u32,
) -> Result<(u32, serde_json::Value), RosterFileError> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|error| RosterFileError::Malformed(error.to_string()))?;
    if value.get("format").and_then(|f| f.as_str()) != Some(format) {
        return Err(RosterFileError::WrongFormat);
    }
    let version = value
        .get("version")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| RosterFileError::Malformed("no version".to_owned()))?;
    match u32::try_from(version) {
        Ok(known) if (1..=newest).contains(&known) => Ok((known, value)),
        _ => Err(RosterFileError::UnsupportedVersion(version)),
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
    /// One of version 1 has its names split; one before version 3 may not
    /// hold melodies.
    pub fn from_json(json: &str) -> Result<Self, RosterFileError> {
        let file = match read_version(json, DRIVERS_FORMAT, DRIVERS_VERSION)? {
            (1, value) => parse::<DriversFileV1>(value)?.into(),
            (_, value) => parse::<DriversFile>(value)?,
        };
        if file.version < MELODIES_SINCE && file.drivers.iter().any(|d| d.melody.is_some()) {
            return Err(RosterFileError::Malformed(format!(
                "unknown field `melody` in a file of version {}",
                file.version
            )));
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
            &["first_name", "last_name", "short_name", "spoken_name"].map(str::to_owned),
        );
        for driver in &self.drivers {
            csv.push_str(&crate::csv::csv_row(&[
                driver.first_name.clone(),
                driver.last_name.clone().unwrap_or_default(),
                driver.short_name.clone(),
                driver.spoken_name.clone().unwrap_or_default(),
            ]));
        }
        csv
    }
}

impl CarsFile {
    /// Reads a cars file and checks every car and image.
    pub fn from_json(json: &str) -> Result<Self, RosterFileError> {
        let (_, value) = read_version(json, CARS_FORMAT, CARS_VERSION)?;
        let file: CarsFile = parse(value)?;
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
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::Record(error) => write!(f, "{error}"),
            ImportError::Photo(why) => write!(f, "{why}"),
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

    /// Adds the drivers of `file`, checked by [`DriversFile::from_json`].
    /// One whose name exists already is replaced if `replace` names it,
    /// else skipped. A replaced driver gets the photo of the file, or none,
    /// and so the melody, unless the file is of a version before melodies,
    /// which leaves the melody as it is. The database changes all at once
    /// or not at all; photos and melodies are written afterwards.
    pub fn import_drivers(
        &self,
        file: &DriversFile,
        replace: &Replace,
        photos: &Photos,
        melodies: &Melodies,
    ) -> Result<ImportCounts, ImportError> {
        let mut counts = ImportCounts::default();
        let mut new_photos: Vec<(DriverId, Option<Vec<u8>>)> = Vec::new();
        let mut new_melodies: Vec<(DriverId, Option<Vec<u8>>)> = Vec::new();
        self.atomically(|db| -> Result<(), ImportError> {
            for driver in &file.drivers {
                let input = driver.input();
                let name = input.name().full();
                let photo = match &driver.photo {
                    Some(photo) => Some(photo.bytes().map_err(ImportError::Photo)?),
                    None => None,
                };
                let melody = match &driver.melody {
                    Some(melody) => Some(melody.bytes().map_err(ImportError::Photo)?),
                    None => None,
                };
                let existing = db
                    .drivers()?
                    .into_iter()
                    .filter(|known| same_name(&known.name.full(), &name))
                    .min_by_key(|known| known.id);
                let id = match existing {
                    Some(known) if replace.contains(&name) => {
                        db.update_driver(known.id, &input)?;
                        counts.replaced += 1;
                        known.id
                    }
                    Some(_) => {
                        counts.skipped += 1;
                        continue;
                    }
                    None => {
                        counts.created += 1;
                        db.create_driver(&input)?.id
                    }
                };
                new_photos.push((id, photo));
                if file.version >= MELODIES_SINCE {
                    new_melodies.push((id, melody));
                }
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
                ..driver("Anna Schmidt", "SMI")
            })
            .unwrap();
        db.create_driver(&driver("Bert", "BER")).unwrap();
        photos.save(anna.id, &png()).unwrap();
        melodies.save(anna.id, MP3).unwrap();
        let porsche = db.create_car(&car("Porsche 911", Some("Carrera"))).unwrap();
        photos.cars().save(porsche.id, &png()).unwrap();
        (folder, photos, melodies, db)
    }

    fn drivers_json(drivers: serde_json::Value) -> String {
        json!({"format": "slotpilot.drivers", "version": 3, "drivers": drivers}).to_string()
    }

    /// A file as versions before melodies wrote it.
    fn v2_drivers_json(drivers: serde_json::Value) -> String {
        json!({"format": "slotpilot.drivers", "version": 2, "drivers": drivers}).to_string()
    }

    /// A file as versions before the first and last names wrote it.
    fn old_drivers_json(drivers: serde_json::Value) -> String {
        json!({"format": "slotpilot.drivers", "version": 1, "drivers": drivers}).to_string()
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
        assert_eq!(file.version, 3);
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
                "first_name,last_name,short_name,spoken_name",
                "Anna,Schmidt,SMI,Anna Schmitt",
                "Bert,,BER,",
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
        assert!(lines(drivers.to_csv()).contains(&"'=1+1,,ONE,".to_owned()));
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
        let newer = r#"{"format": "slotpilot.drivers", "version": 4, "drivers": []}"#;
        assert_eq!(
            DriversFile::from_json(newer),
            Err(RosterFileError::UnsupportedVersion(4))
        );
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
        for json in [
            drivers_json(json!([{"first_name": "Anna", "name": "Anna", "short_name": "ANN"}])),
            old_drivers_json(json!([{"name": "Anna", "last_name": "Berg", "short_name": "ANN"}])),
            old_drivers_json(json!([{"name": "Anna", "short_name": "ANN", "nick": "x"}])),
        ] {
            assert!(
                matches!(
                    DriversFile::from_json(&json),
                    Err(RosterFileError::Malformed(_))
                ),
                "{json}"
            );
        }
        let json = json!({"format": "slotpilot.drivers", "version": 2, "drivers": [], "cars": []});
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
        db.import_drivers(&file, &Replace::default(), &photos, &melodies)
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
            {"first_name": " anna", "last_name": " schmidt ", "short_name": "ANS"},
            {"first_name": "BERT", "short_name": "BRT"},
            {"first_name": "Cleo", "short_name": "CLE"},
        ])))
        .unwrap();
        let counts = db
            .import_drivers(&file, &Replace::new(["Anna Schmidt"]), &photos, &melodies)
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
    fn a_file_of_version_1_is_still_read_and_its_names_split() {
        let (_folder, photos, melodies, db) = sample();
        let file = DriversFile::from_json(&old_drivers_json(json!([
            {"name": " anna  SCHMIDT ", "short_name": "ANS", "spoken_name": "Anna",
             "photo": {"type": "image/png", "data": BASE64.encode(png())}},
            {"name": "Jan van der Berg", "short_name": "JVB", "spoken_name": null, "photo": null},
            {"name": "Cleo", "short_name": "CLE"},
        ])))
        .unwrap();
        assert_eq!(file.version, 1);
        let names: Vec<_> = file
            .drivers
            .iter()
            .map(|d| (d.first_name.as_str(), d.last_name.as_deref()))
            .collect();
        assert_eq!(
            names,
            [
                ("anna", Some("SCHMIDT")),
                ("Jan van der", Some("Berg")),
                ("Cleo", None),
            ]
        );
        // The name to replace as the old file writes it.
        let counts = db
            .import_drivers(
                &file,
                &Replace::new([" anna  SCHMIDT "]),
                &photos,
                &melodies,
            )
            .unwrap();
        assert_eq!((counts.created, counts.replaced, counts.skipped), (2, 1, 0));
        let drivers = db.drivers().unwrap();
        let anna = drivers.iter().find(|d| d.short_name == "ANS").unwrap();
        assert_eq!(anna.spoken_name.as_deref(), Some("Anna"));
        assert_eq!(photos.read(anna.id).unwrap().unwrap().bytes, png());
    }

    fn with_melody(melody: serde_json::Value) -> serde_json::Value {
        json!([{"first_name": "Anna", "last_name": "Schmidt", "short_name": "ANS",
                "melody": melody}])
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
    fn a_file_of_version_2_is_still_read_but_holds_no_melodies() {
        let json = v2_drivers_json(json!([{"first_name": "Anna", "short_name": "ANS"}]));
        let file = DriversFile::from_json(&json).unwrap();
        assert_eq!(file.version, 2);
        let json = v2_drivers_json(with_melody(
            json!({"type": "audio/mpeg", "data": BASE64.encode(MP3)}),
        ));
        assert!(matches!(
            DriversFile::from_json(&json),
            Err(RosterFileError::Malformed(_))
        ));
    }

    #[test]
    fn a_replaced_driver_gets_the_files_melody_unless_the_file_is_older() {
        let (_folder, photos, melodies, db) = sample();
        let anna = db.drivers().unwrap()[0].id;
        let replace = Replace::new(["Anna Schmidt"]);
        let old = DriversFile::from_json(&v2_drivers_json(json!([
            {"first_name": "Anna", "last_name": "Schmidt", "short_name": "ANS"},
        ])))
        .unwrap();
        db.import_drivers(&old, &replace, &photos, &melodies)
            .unwrap();
        assert_eq!(
            melodies.read(anna).unwrap().unwrap().bytes,
            MP3,
            "a file of version 2 says nothing about melodies"
        );
        let ogg = DriversFile::from_json(&drivers_json(with_melody(
            json!({"type": "audio/ogg", "data": BASE64.encode(OGG)}),
        )))
        .unwrap();
        db.import_drivers(&ogg, &replace, &photos, &melodies)
            .unwrap();
        assert_eq!(melodies.read(anna).unwrap().unwrap().bytes, OGG);
        let none = DriversFile::from_json(&drivers_json(json!([
            {"first_name": "Anna", "last_name": "Schmidt", "short_name": "ANS"},
        ])))
        .unwrap();
        db.import_drivers(&none, &replace, &photos, &melodies)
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
}
