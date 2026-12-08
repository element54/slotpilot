//! Drivers and cars as one file, to move them to another SlotPilot: the
//! `slotpilot.roster` format, JSON with the photos embedded (described by
//! `schemas/slotpilot.roster.v1.schema.json`), and a CSV without photos for
//! spreadsheets. Ids are not part of it: they mean nothing elsewhere.
//!
//! Importing matches drivers and cars by name, ignoring case and outer
//! spaces. A name that exists already is skipped, unless the importer asks
//! to replace it.

use std::collections::HashSet;
use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};

use crate::cars::{CarDetails, CarId, CarInput};
use crate::db::{Database, DbError};
use crate::drivers::{DriverId, DriverInput};
use crate::photos::{ImageType, MAX_PHOTO_BYTES, Photos};
use crate::record::RecordError;
use crate::scale::parse_scale;

/// The `format` of a roster file.
pub const ROSTER_FORMAT: &str = "slotpilot.roster";
/// The version of the roster format this SlotPilot writes and reads.
pub const ROSTER_VERSION: u32 = 1;

/// Drivers and cars, as written to and read from a roster file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RosterFile {
    pub format: String,
    pub version: u32,
    /// When the file was written, in UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exported_at: Option<String>,
    pub drivers: Vec<RosterDriver>,
    pub cars: Vec<RosterCar>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RosterDriver {
    pub name: String,
    pub short_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoken_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<RosterPhoto>,
}

/// A photo embedded in a roster file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RosterPhoto {
    /// The MIME type: `image/jpeg`, `image/png` or `image/webp`.
    #[serde(rename = "type")]
    pub mime: String,
    /// The image, Base64-encoded.
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RosterCar {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The denominator of 1:n. Files written before it became a number
    /// carry text such as `1:32`, read as [`parse_scale`] does; text it
    /// cannot read is no scale.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "scale_number_or_text"
    )]
    pub scale: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
}

/// A car's scale as a number, or as text in files of older versions.
fn scale_number_or_text<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Scale {
        Number(u32),
        Text(String),
    }
    Ok(match Option::<Scale>::deserialize(deserializer)? {
        None => None,
        Some(Scale::Number(scale)) => Some(scale),
        Some(Scale::Text(text)) => parse_scale(&text),
    })
}

/// Why a roster file was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RosterFileError {
    /// Not JSON, or JSON of another shape.
    Malformed(String),
    /// Not a roster file.
    WrongFormat,
    /// A version of the roster format this SlotPilot does not know.
    UnsupportedVersion(u64),
    /// A driver breaks a rule: their index in the file and why.
    Driver(usize, String),
    /// A car breaks a rule: its index in the file and why.
    Car(usize, String),
}

impl fmt::Display for RosterFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RosterFileError::Malformed(error) => write!(f, "not a roster file: {error}"),
            RosterFileError::WrongFormat => write!(f, "not a {ROSTER_FORMAT} file"),
            RosterFileError::UnsupportedVersion(version) => {
                write!(f, "roster format version {version} is not supported")
            }
            RosterFileError::Driver(index, why) => write!(f, "driver {}: {why}", index + 1),
            RosterFileError::Car(index, why) => write!(f, "car {}: {why}", index + 1),
        }
    }
}

impl std::error::Error for RosterFileError {}

/// Which clashing names to replace; any other clash is skipped. Names are
/// compared with [`same_name`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Replace {
    pub drivers: HashSet<String>,
    pub cars: HashSet<String>,
}

impl Replace {
    /// Replaces the drivers and cars with these names.
    pub fn new<'a>(
        drivers: impl IntoIterator<Item = &'a str>,
        cars: impl IntoIterator<Item = &'a str>,
    ) -> Self {
        Replace {
            drivers: drivers.into_iter().map(name_key).collect(),
            cars: cars.into_iter().map(name_key).collect(),
        }
    }
}

/// How an import went, per kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ImportCounts {
    pub created: usize,
    pub replaced: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    pub drivers: ImportCounts,
    pub cars: ImportCounts,
}

/// The key two names clash on: trimmed and lowercased.
fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Whether two names count as the same driver or car.
pub fn same_name(a: &str, b: &str) -> bool {
    name_key(a) == name_key(b)
}

impl RosterPhoto {
    fn new(image_type: ImageType, bytes: &[u8]) -> Self {
        RosterPhoto {
            mime: image_type.content_type().to_owned(),
            data: BASE64.encode(bytes),
        }
    }

    /// The image, if it is a JPEG, PNG or WebP of the type it claims and
    /// not larger than a photo may be.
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
            Some(image_type) if image_type.content_type() == self.mime => Ok(bytes),
            _ => Err("the photo is not a JPEG, PNG or WebP image of its type".to_owned()),
        }
    }
}

impl RosterDriver {
    fn input(&self) -> DriverInput {
        DriverInput {
            name: self.name.clone(),
            short_name: self.short_name.clone(),
            spoken_name: self.spoken_name.clone(),
        }
    }
}

impl RosterCar {
    fn input(&self) -> CarInput {
        CarInput {
            name: self.name.clone(),
            details: CarDetails {
                maker: self.maker.clone(),
                model: self.model.clone(),
                scale: self.scale,
                class: self.class.clone(),
            },
        }
    }
}

impl RosterFile {
    /// Reads a roster file and checks every driver, car and photo. The
    /// format and version are checked first, so a newer file is told apart
    /// from a broken one.
    pub fn from_json(json: &str) -> Result<Self, RosterFileError> {
        let value: serde_json::Value = serde_json::from_str(json)
            .map_err(|error| RosterFileError::Malformed(error.to_string()))?;
        if value.get("format").and_then(|f| f.as_str()) != Some(ROSTER_FORMAT) {
            return Err(RosterFileError::WrongFormat);
        }
        match value.get("version").and_then(|v| v.as_u64()) {
            Some(version) if version == u64::from(ROSTER_VERSION) => {}
            Some(version) => return Err(RosterFileError::UnsupportedVersion(version)),
            None => return Err(RosterFileError::Malformed("no version".to_owned())),
        }
        let file: RosterFile = serde_json::from_value(value)
            .map_err(|error| RosterFileError::Malformed(error.to_string()))?;
        for (index, driver) in file.drivers.iter().enumerate() {
            let invalid = |why: String| RosterFileError::Driver(index, why);
            driver
                .input()
                .checked()
                .map_err(|error| invalid(error.to_string()))?;
            if let Some(photo) = &driver.photo {
                photo.bytes().map_err(invalid)?;
            }
        }
        for (index, car) in file.cars.iter().enumerate() {
            car.input()
                .checked()
                .map_err(|error| RosterFileError::Car(index, error.to_string()))?;
        }
        Ok(file)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a roster serializes")
    }

    /// Drivers and cars as CSV for spreadsheets, without photos: a header
    /// row, then one row per driver and one per car, told apart by the
    /// first column (`driver` or `car`).
    pub fn to_csv(&self) -> String {
        let text = |value: &Option<String>| value.clone().unwrap_or_default();
        let mut csv = crate::results::csv_row(
            &[
                "type",
                "name",
                "short_name",
                "spoken_name",
                "maker",
                "model",
                "scale",
                "class",
            ]
            .map(str::to_owned),
        );
        for driver in &self.drivers {
            csv.push_str(&crate::results::csv_row(&[
                "driver".to_owned(),
                driver.name.clone(),
                driver.short_name.clone(),
                text(&driver.spoken_name),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ]));
        }
        for car in &self.cars {
            csv.push_str(&crate::results::csv_row(&[
                "car".to_owned(),
                car.name.clone(),
                String::new(),
                String::new(),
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
    /// A driver's photo is not a usable image.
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
    /// Every driver with their photo and every car, as a roster file.
    pub fn export_roster(
        &self,
        photos: &Photos,
        exported_at: &str,
    ) -> Result<RosterFile, RecordError> {
        let mut drivers = Vec::new();
        for driver in self.drivers()? {
            let photo = photos
                .read(driver.id)
                .map_err(RecordError::Io)?
                .map(|photo| RosterPhoto::new(photo.image_type, &photo.bytes));
            drivers.push(RosterDriver {
                name: driver.name,
                short_name: driver.short_name,
                spoken_name: driver.spoken_name,
                photo,
            });
        }
        let cars = self
            .cars()?
            .into_iter()
            .map(|car| RosterCar {
                name: car.name,
                maker: car.details.maker,
                model: car.details.model,
                scale: car.details.scale,
                class: car.details.class,
            })
            .collect();
        Ok(RosterFile {
            format: ROSTER_FORMAT.to_owned(),
            version: ROSTER_VERSION,
            exported_at: Some(exported_at.to_owned()),
            drivers,
            cars,
        })
    }

    /// Adds the drivers and cars of `file`, checked by
    /// [`RosterFile::from_json`]. One whose name exists already is replaced
    /// if `replace` names it, else skipped. A replaced driver gets the
    /// photo of the file, or none. The database changes all at once or not
    /// at all; photos are written afterwards.
    pub fn import_roster(
        &self,
        file: &RosterFile,
        replace: &Replace,
        photos: &Photos,
    ) -> Result<ImportReport, ImportError> {
        let mut report = ImportReport::default();
        let mut new_photos: Vec<(DriverId, Option<Vec<u8>>)> = Vec::new();
        let tx = self.conn().unchecked_transaction()?;
        for driver in &file.drivers {
            let input = driver.input();
            let photo = match &driver.photo {
                Some(photo) => Some(photo.bytes().map_err(ImportError::Photo)?),
                None => None,
            };
            let existing = self
                .drivers()?
                .into_iter()
                .filter(|known| same_name(&known.name, &driver.name))
                .min_by_key(|known| known.id);
            let id = match existing {
                Some(known) if replace.drivers.contains(&name_key(&driver.name)) => {
                    self.update_driver(known.id, &input)?;
                    report.drivers.replaced += 1;
                    known.id
                }
                Some(_) => {
                    report.drivers.skipped += 1;
                    continue;
                }
                None => {
                    report.drivers.created += 1;
                    self.create_driver(&input)?.id
                }
            };
            new_photos.push((id, photo));
        }
        for car in &file.cars {
            let input = car.input();
            let existing: Option<CarId> = self
                .cars()?
                .into_iter()
                .filter(|known| same_name(&known.name, &car.name))
                .map(|known| known.id)
                .min();
            match existing {
                Some(id) if replace.cars.contains(&name_key(&car.name)) => {
                    self.update_car(id, &input)?;
                    report.cars.replaced += 1;
                }
                Some(_) => report.cars.skipped += 1,
                None => {
                    self.create_car(&input)?;
                    report.cars.created += 1;
                }
            }
        }
        tx.commit()?;
        for (id, photo) in new_photos {
            let saved = match photo {
                Some(bytes) => photos.save(id, &bytes).map(drop),
                None => photos.remove(id).map_err(crate::PhotoError::Io),
            };
            if let Err(error) = saved {
                tracing::error!("cannot write the photo of driver {}: {error}", id.0);
            }
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photos::tests::png;

    fn driver(name: &str, short: &str) -> DriverInput {
        DriverInput {
            name: name.to_owned(),
            short_name: short.to_owned(),
            spoken_name: None,
        }
    }

    fn car(name: &str, maker: Option<&str>) -> CarInput {
        CarInput {
            name: name.to_owned(),
            details: CarDetails {
                maker: maker.map(str::to_owned),
                ..CarDetails::default()
            },
        }
    }

    fn sample() -> (tempfile::TempDir, Photos, Database) {
        let folder = tempfile::tempdir().unwrap();
        let photos = Photos::new(folder.path());
        let db = Database::open_in_memory().unwrap();
        let anna = db
            .create_driver(&DriverInput {
                spoken_name: Some("Anna Schmitt".to_owned()),
                ..driver("Anna Schmidt", "SMI")
            })
            .unwrap();
        db.create_driver(&driver("Bert", "BER")).unwrap();
        photos.save(anna.id, &png()).unwrap();
        db.create_car(&car("Porsche 911", Some("Carrera"))).unwrap();
        (folder, photos, db)
    }

    fn file_json(drivers: serde_json::Value, cars: serde_json::Value) -> String {
        serde_json::json!({
            "format": "slotpilot.roster",
            "version": 1,
            "drivers": drivers,
            "cars": cars,
        })
        .to_string()
    }

    #[test]
    fn an_export_holds_drivers_with_photos_and_cars() {
        let (_folder, photos, db) = sample();
        let file = db.export_roster(&photos, "2026-12-06T18:30:00Z").unwrap();
        assert_eq!(file.format, "slotpilot.roster");
        assert_eq!(file.version, 1);
        assert_eq!(file.exported_at.as_deref(), Some("2026-12-06T18:30:00Z"));
        assert_eq!(file.drivers.len(), 2);
        let anna = &file.drivers[0];
        assert_eq!(anna.name, "Anna Schmidt");
        assert_eq!(anna.spoken_name.as_deref(), Some("Anna Schmitt"));
        let photo = anna.photo.as_ref().unwrap();
        assert_eq!(photo.mime, "image/png");
        assert_eq!(photo.bytes().unwrap(), png());
        assert_eq!(file.drivers[1].photo, None);
        assert_eq!(file.cars[0].maker.as_deref(), Some("Carrera"));
    }

    #[test]
    fn an_export_reads_back_the_same() {
        let (_folder, photos, db) = sample();
        let file = db.export_roster(&photos, "2026-12-06T18:30:00Z").unwrap();
        assert_eq!(RosterFile::from_json(&file.to_json()).unwrap(), file);
    }

    #[test]
    fn the_csv_has_one_row_per_driver_and_car_without_photos() {
        let (_folder, photos, db) = sample();
        let csv = db.export_roster(&photos, "x").unwrap().to_csv();
        let lines: Vec<&str> = csv.trim_end().split("\r\n").collect();
        assert_eq!(
            lines,
            [
                "type,name,short_name,spoken_name,maker,model,scale,class",
                "driver,Anna Schmidt,SMI,Anna Schmitt,,,,",
                "driver,Bert,BER,,,,,",
                "car,Porsche 911,,,Carrera,,,",
            ]
        );
    }

    #[test]
    fn scales_are_numbers_and_text_from_older_files_is_read() {
        let json = file_json(
            serde_json::json!([]),
            serde_json::json!([
                {"name": "A", "scale": 32},
                {"name": "B", "scale": "1:24"},
                {"name": "C", "scale": "GT3"},
                {"name": "D", "scale": null},
                {"name": "E"},
            ]),
        );
        let file = RosterFile::from_json(&json).unwrap();
        let scales: Vec<_> = file.cars.iter().map(|car| car.scale).collect();
        assert_eq!(scales, [Some(32), Some(24), None, None, None]);
        assert!(file.to_json().contains(r#""scale": 32"#));
        assert!(file.to_csv().contains("car,A,,,,,32,\r\n"));
        let json = file_json(
            serde_json::json!([]),
            serde_json::json!([{"name": "A", "scale": 0}]),
        );
        assert!(matches!(
            RosterFile::from_json(&json),
            Err(RosterFileError::Car(0, _))
        ));
    }

    #[test]
    fn other_formats_and_versions_are_refused() {
        let other = r#"{"format": "slotpilot.track", "version": 1}"#;
        assert_eq!(
            RosterFile::from_json(other),
            Err(RosterFileError::WrongFormat)
        );
        let newer = r#"{"format": "slotpilot.roster", "version": 2, "drivers": [], "cars": []}"#;
        assert_eq!(
            RosterFile::from_json(newer),
            Err(RosterFileError::UnsupportedVersion(2))
        );
        assert!(matches!(
            RosterFile::from_json("not json"),
            Err(RosterFileError::Malformed(_))
        ));
    }

    #[test]
    fn unknown_fields_are_refused() {
        let json = file_json(
            serde_json::json!([{"name": "Anna", "short_name": "ANN", "nick": "x"}]),
            serde_json::json!([]),
        );
        assert!(matches!(
            RosterFile::from_json(&json),
            Err(RosterFileError::Malformed(_))
        ));
    }

    #[test]
    fn drivers_and_cars_are_checked_as_when_entered() {
        let json = file_json(
            serde_json::json!([{"name": "Anna", "short_name": "ANNA"}]),
            serde_json::json!([]),
        );
        assert!(matches!(
            RosterFile::from_json(&json),
            Err(RosterFileError::Driver(0, _))
        ));
        let json = file_json(serde_json::json!([]), serde_json::json!([{"name": " "}]));
        assert!(matches!(
            RosterFile::from_json(&json),
            Err(RosterFileError::Car(0, _))
        ));
    }

    #[test]
    fn photos_must_be_images_of_their_type() {
        for photo in [
            serde_json::json!({"type": "image/png", "data": "not base64!"}),
            serde_json::json!({"type": "image/jpeg", "data": BASE64.encode(png())}),
            serde_json::json!({"type": "image/png", "data": BASE64.encode(b"text")}),
        ] {
            let json = file_json(
                serde_json::json!([{"name": "Anna", "short_name": "ANN", "photo": photo}]),
                serde_json::json!([]),
            );
            assert!(
                matches!(
                    RosterFile::from_json(&json),
                    Err(RosterFileError::Driver(0, _))
                ),
                "{photo}"
            );
        }
    }

    #[test]
    fn photos_larger_than_allowed_are_refused() {
        let mut big = png();
        big.resize(MAX_PHOTO_BYTES + 1, 0);
        let json = file_json(
            serde_json::json!([{"name": "Anna", "short_name": "ANN",
                "photo": {"type": "image/png", "data": BASE64.encode(&big)}}]),
            serde_json::json!([]),
        );
        assert!(matches!(
            RosterFile::from_json(&json),
            Err(RosterFileError::Driver(0, _))
        ));
    }

    fn names(db: &Database) -> (Vec<String>, Vec<String>) {
        (
            db.drivers().unwrap().into_iter().map(|d| d.name).collect(),
            db.cars().unwrap().into_iter().map(|c| c.name).collect(),
        )
    }

    #[test]
    fn importing_into_an_empty_database_creates_everything_with_photos() {
        let (_folder, photos, db) = sample();
        let file = db.export_roster(&photos, "x").unwrap();
        let target_folder = tempfile::tempdir().unwrap();
        let target_photos = Photos::new(target_folder.path());
        let target = Database::open_in_memory().unwrap();
        let report = target
            .import_roster(&file, &Replace::default(), &target_photos)
            .unwrap();
        assert_eq!(report.drivers.created, 2);
        assert_eq!(report.cars.created, 1);
        let (drivers, cars) = names(&target);
        assert_eq!(drivers, ["Anna Schmidt", "Bert"]);
        assert_eq!(cars, ["Porsche 911"]);
        let anna = &target.drivers().unwrap()[0];
        assert_eq!(target_photos.read(anna.id).unwrap().unwrap().bytes, png());
    }

    #[test]
    fn clashing_names_are_skipped_unless_replaced() {
        let (_folder, photos, db) = sample();
        let json = file_json(
            serde_json::json!([
                {"name": " anna schmidt ", "short_name": "ANS"},
                {"name": "BERT", "short_name": "BRT"},
                {"name": "Cleo", "short_name": "CLE"},
            ]),
            serde_json::json!([{"name": "porsche 911", "maker": "Other"}, {"name": "BMW"}]),
        );
        let file = RosterFile::from_json(&json).unwrap();
        let replace = Replace::new(["Anna Schmidt"], ["Porsche 911"]);
        let report = db.import_roster(&file, &replace, &photos).unwrap();
        assert_eq!(
            report,
            ImportReport {
                drivers: ImportCounts {
                    created: 1,
                    replaced: 1,
                    skipped: 1
                },
                cars: ImportCounts {
                    created: 1,
                    replaced: 1,
                    skipped: 0
                },
            }
        );
        let drivers = db.drivers().unwrap();
        let anna = drivers.iter().find(|d| d.short_name == "ANS").unwrap();
        assert_eq!(anna.name, "anna schmidt", "replaced, keeping the id");
        assert_eq!(anna.spoken_name, None);
        assert!(
            photos.find(anna.id).unwrap().is_none(),
            "the file had no photo"
        );
        assert!(
            drivers.iter().any(|d| d.short_name == "BER"),
            "Bert is kept"
        );
        let cars = db.cars().unwrap();
        assert_eq!(cars.len(), 2);
        let porsche = cars
            .iter()
            .find(|c| same_name(&c.name, "Porsche 911"))
            .unwrap();
        assert_eq!(porsche.details.maker.as_deref(), Some("Other"));
    }
}
