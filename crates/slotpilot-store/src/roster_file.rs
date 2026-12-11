//! Drivers and cars as files, to move them to another SlotPilot. Each kind
//! has a format of its own: `slotpilot.drivers`, JSON with the photos
//! embedded, and `slotpilot.cars` (described by
//! `schemas/slotpilot.drivers.v1.schema.json` and
//! `schemas/slotpilot.cars.v1.schema.json`), plus a CSV each without
//! photos for spreadsheets. Ids are not part of them: they mean nothing
//! elsewhere.
//!
//! Importing matches drivers and cars by name, ignoring case and outer
//! spaces. A name that exists already is skipped, unless the importer asks
//! to replace it.

use std::collections::HashSet;
use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::cars::{CarDetails, CarInput};
use crate::db::{Database, DbError};
use crate::drivers::{DriverId, DriverInput};
use crate::photos::{ImageType, MAX_PHOTO_BYTES, Photos};
use crate::record::RecordError;

/// The `format` of a drivers file.
pub const DRIVERS_FORMAT: &str = "slotpilot.drivers";
/// The `format` of a cars file.
pub const CARS_FORMAT: &str = "slotpilot.cars";
/// The version of both formats that this SlotPilot writes and reads.
pub const ROSTER_VERSION: u32 = 1;

/// Drivers, as written to and read from a drivers file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriversFile {
    pub format: String,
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
    pub name: String,
    pub short_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoken_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<RosterPhoto>,
}

/// A photo embedded in a drivers file.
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
    /// The denominator of 1:n.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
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

    /// Checks the driver as if entered, and the photo.
    fn check(&self) -> Result<(), String> {
        self.input().checked().map_err(|error| error.to_string())?;
        if let Some(photo) = &self.photo {
            photo.bytes()?;
        }
        Ok(())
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

    /// Checks the car as if entered.
    fn check(&self) -> Result<(), String> {
        self.input()
            .checked()
            .map(drop)
            .map_err(|error| error.to_string())
    }
}

/// Reads a file of `format`: the format and version are checked first, so
/// a newer file is told apart from a broken one.
fn read_file<T: DeserializeOwned>(json: &str, format: &str) -> Result<T, RosterFileError> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|error| RosterFileError::Malformed(error.to_string()))?;
    if value.get("format").and_then(|f| f.as_str()) != Some(format) {
        return Err(RosterFileError::WrongFormat);
    }
    match value.get("version").and_then(|v| v.as_u64()) {
        Some(version) if version == u64::from(ROSTER_VERSION) => {}
        Some(version) => return Err(RosterFileError::UnsupportedVersion(version)),
        None => return Err(RosterFileError::Malformed("no version".to_owned())),
    }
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
    /// Reads a drivers file and checks every driver and photo.
    pub fn from_json(json: &str) -> Result<Self, RosterFileError> {
        let file: DriversFile = read_file(json, DRIVERS_FORMAT)?;
        check_entries(&file.drivers, RosterDriver::check)?;
        Ok(file)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("drivers serialize")
    }

    /// The drivers as CSV for spreadsheets, without photos: a header row,
    /// then one row per driver.
    pub fn to_csv(&self) -> String {
        let mut csv =
            crate::results::csv_row(&["name", "short_name", "spoken_name"].map(str::to_owned));
        for driver in &self.drivers {
            csv.push_str(&crate::results::csv_row(&[
                driver.name.clone(),
                driver.short_name.clone(),
                driver.spoken_name.clone().unwrap_or_default(),
            ]));
        }
        csv
    }
}

impl CarsFile {
    /// Reads a cars file and checks every car.
    pub fn from_json(json: &str) -> Result<Self, RosterFileError> {
        let file: CarsFile = read_file(json, CARS_FORMAT)?;
        check_entries(&file.cars, RosterCar::check)?;
        Ok(file)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("cars serialize")
    }

    /// The cars as CSV for spreadsheets: a header row, then one row per
    /// car.
    pub fn to_csv(&self) -> String {
        let text = |value: &Option<String>| value.clone().unwrap_or_default();
        let mut csv = crate::results::csv_row(
            &["name", "maker", "model", "scale", "class"].map(str::to_owned),
        );
        for car in &self.cars {
            csv.push_str(&crate::results::csv_row(&[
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
    /// Every driver with their photo, as a drivers file.
    pub fn export_drivers(
        &self,
        photos: &Photos,
        exported_at: &str,
    ) -> Result<DriversFile, RecordError> {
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
        Ok(DriversFile {
            format: DRIVERS_FORMAT.to_owned(),
            version: ROSTER_VERSION,
            exported_at: Some(exported_at.to_owned()),
            drivers,
        })
    }

    /// Every car, as a cars file.
    pub fn export_cars(&self, exported_at: &str) -> Result<CarsFile, RecordError> {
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
        Ok(CarsFile {
            format: CARS_FORMAT.to_owned(),
            version: ROSTER_VERSION,
            exported_at: Some(exported_at.to_owned()),
            cars,
        })
    }

    /// Adds the drivers of `file`, checked by [`DriversFile::from_json`].
    /// One whose name exists already is replaced if `replace` names it,
    /// else skipped. A replaced driver gets the photo of the file, or none.
    /// The database changes all at once or not at all; photos are written
    /// afterwards.
    pub fn import_drivers(
        &self,
        file: &DriversFile,
        replace: &Replace,
        photos: &Photos,
    ) -> Result<ImportCounts, ImportError> {
        let mut counts = ImportCounts::default();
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
                Some(known) if replace.contains(&driver.name) => {
                    self.update_driver(known.id, &input)?;
                    counts.replaced += 1;
                    known.id
                }
                Some(_) => {
                    counts.skipped += 1;
                    continue;
                }
                None => {
                    counts.created += 1;
                    self.create_driver(&input)?.id
                }
            };
            new_photos.push((id, photo));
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
        Ok(counts)
    }

    /// Adds the cars of `file`, checked by [`CarsFile::from_json`]. One
    /// whose name exists already is replaced if `replace` names it, else
    /// skipped. The database changes all at once or not at all.
    pub fn import_cars(
        &self,
        file: &CarsFile,
        replace: &Replace,
    ) -> Result<ImportCounts, ImportError> {
        let mut counts = ImportCounts::default();
        let tx = self.conn().unchecked_transaction()?;
        for car in &file.cars {
            let input = car.input();
            let existing = self
                .cars()?
                .into_iter()
                .filter(|known| same_name(&known.name, &car.name))
                .map(|known| known.id)
                .min();
            match existing {
                Some(id) if replace.contains(&car.name) => {
                    self.update_car(id, &input)?;
                    counts.replaced += 1;
                }
                Some(_) => counts.skipped += 1,
                None => {
                    self.create_car(&input)?;
                    counts.created += 1;
                }
            }
        }
        tx.commit()?;
        Ok(counts)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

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

    fn drivers_json(drivers: serde_json::Value) -> String {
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
        let (_folder, photos, db) = sample();
        let file = db.export_drivers(&photos, "2026-12-06T18:30:00Z").unwrap();
        assert_eq!(file.format, "slotpilot.drivers");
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
        assert_eq!(DriversFile::from_json(&file.to_json()).unwrap(), file);
    }

    #[test]
    fn a_cars_export_holds_every_car() {
        let (_folder, _photos, db) = sample();
        let file = db.export_cars("2026-12-06T18:30:00Z").unwrap();
        assert_eq!(file.format, "slotpilot.cars");
        assert_eq!(file.cars.len(), 1);
        assert_eq!(file.cars[0].maker.as_deref(), Some("Carrera"));
        assert_eq!(CarsFile::from_json(&file.to_json()).unwrap(), file);
    }

    #[test]
    fn drivers_and_cars_have_a_csv_each_without_photos() {
        let (_folder, photos, db) = sample();
        let drivers = db.export_drivers(&photos, "x").unwrap();
        assert_eq!(
            lines(drivers.to_csv()),
            [
                "name,short_name,spoken_name",
                "Anna Schmidt,SMI,Anna Schmitt",
                "Bert,BER,",
            ]
        );
        let cars = db.export_cars("x").unwrap();
        assert_eq!(
            lines(cars.to_csv()),
            ["name,maker,model,scale,class", "Porsche 911,Carrera,,,"]
        );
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
        let newer = r#"{"format": "slotpilot.drivers", "version": 2, "drivers": []}"#;
        assert_eq!(
            DriversFile::from_json(newer),
            Err(RosterFileError::UnsupportedVersion(2))
        );
        assert!(matches!(
            DriversFile::from_json("not json"),
            Err(RosterFileError::Malformed(_))
        ));
    }

    #[test]
    fn unknown_fields_are_refused() {
        let json = drivers_json(json!([{"name": "Anna", "short_name": "ANN", "nick": "x"}]));
        assert!(matches!(
            DriversFile::from_json(&json),
            Err(RosterFileError::Malformed(_))
        ));
        let json = json!({"format": "slotpilot.drivers", "version": 1, "drivers": [], "cars": []});
        assert!(matches!(
            DriversFile::from_json(&json.to_string()),
            Err(RosterFileError::Malformed(_))
        ));
    }

    #[test]
    fn drivers_and_cars_are_checked_as_when_entered() {
        let json = drivers_json(json!([{"name": "Anna", "short_name": "ANNA"}]));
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
        ] {
            let json = drivers_json(json!([{"name": "Anna", "short_name": "ANN", "photo": photo}]));
            assert!(
                matches!(
                    DriversFile::from_json(&json),
                    Err(RosterFileError::Entry(0, _))
                ),
                "{photo}"
            );
        }
    }

    #[test]
    fn photos_larger_than_allowed_are_refused() {
        let mut big = png();
        big.resize(MAX_PHOTO_BYTES + 1, 0);
        let json = drivers_json(json!([{"name": "Anna", "short_name": "ANN",
            "photo": {"type": "image/png", "data": BASE64.encode(&big)}}]));
        assert!(matches!(
            DriversFile::from_json(&json),
            Err(RosterFileError::Entry(0, _))
        ));
    }

    #[test]
    fn importing_into_an_empty_database_creates_everything_with_photos() {
        let (_folder, photos, db) = sample();
        let drivers = db.export_drivers(&photos, "x").unwrap();
        let cars = db.export_cars("x").unwrap();
        let target_folder = tempfile::tempdir().unwrap();
        let target_photos = Photos::new(target_folder.path());
        let target = Database::open_in_memory().unwrap();
        let counts = target
            .import_drivers(&drivers, &Replace::default(), &target_photos)
            .unwrap();
        assert_eq!(counts.created, 2);
        let counts = target.import_cars(&cars, &Replace::default()).unwrap();
        assert_eq!(counts.created, 1);
        let names: Vec<_> = target
            .drivers()
            .unwrap()
            .into_iter()
            .map(|d| d.name)
            .collect();
        assert_eq!(names, ["Anna Schmidt", "Bert"]);
        let cars: Vec<_> = target.cars().unwrap().into_iter().map(|c| c.name).collect();
        assert_eq!(cars, ["Porsche 911"]);
        let anna = &target.drivers().unwrap()[0];
        assert_eq!(target_photos.read(anna.id).unwrap().unwrap().bytes, png());
    }

    #[test]
    fn clashing_drivers_are_skipped_unless_replaced() {
        let (_folder, photos, db) = sample();
        let file = DriversFile::from_json(&drivers_json(json!([
            {"name": " anna schmidt ", "short_name": "ANS"},
            {"name": "BERT", "short_name": "BRT"},
            {"name": "Cleo", "short_name": "CLE"},
        ])))
        .unwrap();
        let counts = db
            .import_drivers(&file, &Replace::new(["Anna Schmidt"]), &photos)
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
    }

    #[test]
    fn clashing_cars_are_skipped_unless_replaced() {
        let (_folder, _photos, db) = sample();
        let file = CarsFile::from_json(&cars_json(json!([
            {"name": "porsche 911", "maker": "Other"},
            {"name": "BMW"},
        ])))
        .unwrap();
        let counts = db
            .import_cars(&file, &Replace::new(["Porsche 911"]))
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
        assert_eq!(porsche.details.maker.as_deref(), Some("Other"));
        let counts = db.import_cars(&file, &Replace::default()).unwrap();
        assert_eq!(counts.skipped, 2);
    }
}
