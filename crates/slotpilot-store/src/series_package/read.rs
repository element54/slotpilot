//! Reading the package of a series that somebody uploaded. Nothing in it is
//! trusted: it is taken only if all of it is as the format says.

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use zip::ZipArchive;
use zip::result::ZipError;

use super::answers::{NamedItem, PackageContent, PackageSeries};
use super::{
    PACKAGE_FILE, PACKAGE_FORMAT, PACKAGE_MELODIES_FOLDER, PACKAGE_PHOTOS_FOLDER, PACKAGE_VERSION,
    SeriesPackage, most_bytes,
};
use crate::db::{Database, DbError};
use crate::melodies::{AudioType, Melody};
use crate::photos::{ImageType, Photo};
use crate::series::SeriesId;

/// Why a file is not taken as the package of a series.
#[derive(Debug)]
pub enum ReadPackageError {
    /// It breaks the format; `file` is the one in the package it is about.
    Invalid {
        fault: PackageFault,
        file: Option<String>,
    },
    /// A newer SlotPilot wrote it.
    TooNew,
    /// More, or larger, than a package may have.
    TooLarge,
    Io(io::Error),
    Db(DbError),
}

/// What breaks the format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageFault {
    /// No ZIP archive, or a damaged one.
    BadArchive,
    /// A ZIP archive, but not the package of a series.
    NotAPackage,
    /// The file does not have the content it should have.
    BadContent,
}

impl PackageFault {
    /// For programs.
    pub fn as_str(self) -> &'static str {
        match self {
            PackageFault::BadArchive => "bad_archive",
            PackageFault::NotAPackage => "not_a_package",
            PackageFault::BadContent => "bad_content",
        }
    }
}

impl fmt::Display for ReadPackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadPackageError::Invalid { fault, file } => {
                let text = match fault {
                    PackageFault::BadArchive => "it is no ZIP archive, or a damaged one",
                    PackageFault::NotAPackage => "it is not the package of a series",
                    PackageFault::BadContent => "the package is damaged",
                };
                f.write_str(text)?;
                match file {
                    Some(file) => write!(f, ": {file}"),
                    None => Ok(()),
                }
            }
            ReadPackageError::TooNew => f.write_str("a newer SlotPilot wrote the package"),
            ReadPackageError::TooLarge => f.write_str("the package is too large"),
            ReadPackageError::Io(error) => write!(f, "{error}"),
            ReadPackageError::Db(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ReadPackageError {}

impl From<DbError> for ReadPackageError {
    fn from(error: DbError) -> Self {
        ReadPackageError::Db(error)
    }
}

impl From<ZipError> for ReadPackageError {
    fn from(_: ZipError) -> Self {
        invalid(PackageFault::BadArchive, None)
    }
}

fn invalid(fault: PackageFault, file: Option<&str>) -> ReadPackageError {
    ReadPackageError::Invalid {
        fault,
        file: file.map(str::to_owned),
    }
}

/// The package of a series in a file, checked.
#[derive(Debug)]
pub struct ReadPackage {
    file: PathBuf,
    package: SeriesPackage,
}

/// What every version of the format has.
#[derive(Deserialize)]
struct Head {
    format: String,
    version: u64,
}

impl ReadPackage {
    /// Reads the package in `file`, which has to stay for as long as this is
    /// used.
    pub fn open(file: &Path) -> Result<Self, ReadPackageError> {
        let mut archive = ZipArchive::new(File::open(file).map_err(ReadPackageError::Io)?)?;
        let no_package = || invalid(PackageFault::NotAPackage, None);
        let mut json = Vec::new();
        archive
            .by_name(PACKAGE_FILE)
            .map_err(|_| no_package())?
            .take(most_bytes(PACKAGE_FILE).unwrap_or(0))
            .read_to_end(&mut json)
            .map_err(|_| invalid(PackageFault::BadArchive, Some(PACKAGE_FILE)))?;
        let head: Head = serde_json::from_slice(&json).map_err(|_| no_package())?;
        if head.format != PACKAGE_FORMAT {
            return Err(no_package());
        }
        if head.version > u64::from(PACKAGE_VERSION) {
            return Err(ReadPackageError::TooNew);
        }
        let package = serde_json::from_slice(&json)
            .map_err(|_| invalid(PackageFault::BadContent, Some(PACKAGE_FILE)))?;
        Ok(Self {
            file: file.to_owned(),
            package,
        })
    }

    /// The photo in the file `name` of its folder.
    pub fn photo(&self, name: &str) -> io::Result<Option<Photo>> {
        let image_type = ImageType::ALL.into_iter().find(|image_type| {
            name.strip_suffix(image_type.extension())
                .is_some_and(|name| name.ends_with('.'))
        });
        let bytes = self.bytes(&format!("{PACKAGE_PHOTOS_FOLDER}/{name}"))?;
        Ok(image_type
            .zip(bytes)
            .map(|(image_type, bytes)| Photo { image_type, bytes }))
    }

    /// The melody in the file `name` of its folder.
    pub fn melody(&self, name: &str) -> io::Result<Option<Melody>> {
        let audio_type = AudioType::ALL.into_iter().find(|audio_type| {
            name.strip_suffix(audio_type.extension())
                .is_some_and(|name| name.ends_with('.'))
        });
        let bytes = self.bytes(&format!("{PACKAGE_MELODIES_FOLDER}/{name}"))?;
        Ok(audio_type
            .zip(bytes)
            .map(|(audio_type, bytes)| Melody { audio_type, bytes }))
    }

    /// The file `name` of the package; `None` if it has none.
    fn bytes(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        let mut archive = ZipArchive::new(File::open(&self.file)?)?;
        let Ok(file) = archive.by_name(name) else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        file.take(most_bytes(name).unwrap_or(0))
            .read_to_end(&mut bytes)?;
        Ok(Some(bytes))
    }
}

impl Database {
    /// What `read` holds, and who of it is not known here.
    pub fn package_content(&self, read: &ReadPackage) -> Result<PackageContent, DbError> {
        let package = &read.package;
        let series = &package.series;
        let here = self.item_of_uuid::<SeriesId>(series.uuid)?;
        let here = here.map(|id| self.series(id)).transpose()?.flatten();
        Ok(PackageContent {
            app_version: package.app_version.clone(),
            created_at: package.created_at.clone(),
            series: PackageSeries {
                uuid: series.uuid,
                name: series.content.name.clone(),
                kind: series.content.kind,
                here: here.map(|series| NamedItem {
                    id: series.id,
                    name: series.name,
                }),
            },
            days: package.days.len(),
            driven_days: (package.days.iter())
                .filter(|day| day.content.driven.is_some())
                .count(),
            results: package.results.len(),
            drivers: Vec::new(),
            cars: Vec::new(),
            teams: Vec::new(),
        })
    }
}
