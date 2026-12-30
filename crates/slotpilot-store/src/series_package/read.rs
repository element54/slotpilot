//! Reading the package of a series that somebody uploaded. Nothing in it is
//! trusted: it is taken only if all of it is as the format says, and nothing
//! of it is written anywhere before.

use std::collections::HashSet;
use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;
use slotpilot_import::ImportError;
use zip::ZipArchive;
use zip::result::ZipError;

use super::answers::{NamedItem, PackageContent, PackageSeries};
use super::check::{Files, check};
use super::document::numbers_fit;
use super::here::sha256;
use super::matching::Unknown;
use super::plan::find_days;
use super::{
    Item, MAX_PACKAGE_BYTES, MAX_PACKAGE_FILES, PACKAGE_FILE, PACKAGE_FORMAT,
    PACKAGE_MELODIES_FOLDER, PACKAGE_PHOTOS_FOLDER, PACKAGE_VERSION, PackageRaceProfile,
    RACE_PROFILES_FOLDER, RESULTS_FOLDER, ResultContent, SeriesPackage, most_bytes,
    race_profile_file, result_file,
};
use crate::db::{Database, DbError};
use crate::melodies::{AudioType, Melody, check_melody};
use crate::photo_image::prepare;
use crate::photos::{ImageType, Photo};
use crate::profile::RaceProfile;
use crate::result_bounds::foreign_result_fits;
use crate::results::{RaceResult, ResultKind};
use crate::series::RoundSlot;
use crate::uuids::{Uuid, parse_uuid};

/// Why a file is not taken as the package of a series.
#[derive(Debug)]
pub enum ReadPackageError {
    /// It breaks the format: `file` is the one in the package it is about,
    /// `what` in it, in English and without anybody's name.
    Invalid {
        fault: PackageFault,
        file: Option<String>,
        what: Option<&'static str>,
    },
    /// A newer SlotPilot wrote it.
    TooNew,
    /// More, or larger, than a package may have.
    TooLarge,
    Io(io::Error),
}

/// What breaks the format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageFault {
    /// No ZIP archive, or a damaged one.
    BadArchive,
    /// A ZIP archive, but not the package of a series.
    NotAPackage,
    /// The file does not have the content it should have, is missing or
    /// does not belong there.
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
            ReadPackageError::Invalid { fault, file, what } => {
                f.write_str(match fault {
                    PackageFault::BadArchive => "it is no ZIP archive, or a damaged one",
                    PackageFault::NotAPackage => "it is not the package of a series",
                    PackageFault::BadContent => "the package is damaged",
                })?;
                for more in [file.as_deref(), *what].into_iter().flatten() {
                    write!(f, ": {more}")?;
                }
                Ok(())
            }
            ReadPackageError::TooNew => f.write_str("a newer SlotPilot wrote the package"),
            ReadPackageError::TooLarge => f.write_str("the package is too large"),
            ReadPackageError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ReadPackageError {}

impl From<io::Error> for ReadPackageError {
    fn from(error: io::Error) -> Self {
        ReadPackageError::Io(error)
    }
}

impl From<ZipError> for ReadPackageError {
    fn from(error: ZipError) -> Self {
        match error {
            ZipError::Io(error) if !is_damage(&error) => ReadPackageError::Io(error),
            _ => bad_archive(None),
        }
    }
}

/// Whether `error` is about what was read, not about reading it.
fn is_damage(error: &io::Error) -> bool {
    use io::ErrorKind::{InvalidData, InvalidInput, Other, UnexpectedEof};
    matches!(
        error.kind(),
        InvalidData | InvalidInput | Other | UnexpectedEof
    )
}

fn bad_archive(file: Option<&str>) -> ReadPackageError {
    ReadPackageError::Invalid {
        fault: PackageFault::BadArchive,
        file: file.map(str::to_owned),
        what: None,
    }
}

fn no_package() -> ReadPackageError {
    ReadPackageError::Invalid {
        fault: PackageFault::NotAPackage,
        file: None,
        what: None,
    }
}

fn bad_content(file: &str, what: &'static str) -> ReadPackageError {
    ReadPackageError::Invalid {
        fault: PackageFault::BadContent,
        file: Some(file.to_owned()),
        what: Some(what),
    }
}

/// Whether a result file is one by its JSON Schema.
pub type ResultCheck<'a> = &'a dyn Fn(&Value) -> bool;

/// The package of a series in a file, checked.
#[derive(Debug)]
pub struct ReadPackage {
    file: PathBuf,
    pub(super) package: SeriesPackage,
    /// Of each result, in their order.
    pub(super) heads: Vec<ResultHead>,
}

/// What a result is of, kept so that it need not be read again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ResultHead {
    pub kind: ResultKind,
    pub heat: Option<usize>,
    pub started_at: String,
    pub race_profile: String,
    pub track: String,
    pub track_uuid: Option<Uuid>,
    /// What it counts as on a race day.
    pub slot: Option<RoundSlot>,
}

/// What every version of the format has.
#[derive(Deserialize)]
struct Head {
    format: String,
    version: u64,
}

/// The archive of a package.
struct Archive(ZipArchive<BufReader<File>>);

impl Archive {
    fn open(file: &Path) -> Result<Self, ReadPackageError> {
        let mut file = BufReader::new(File::open(file)?);
        // Before anything reads the list of its files into memory.
        let count = slotpilot_import::zip_file_count(&mut file, MAX_PACKAGE_FILES);
        let count = count.map_err(|error| match error {
            ImportError::TooLarge { .. } => ReadPackageError::TooLarge,
            ImportError::Io(error) if !is_damage(&error) => ReadPackageError::Io(error),
            _ => bad_archive(None),
        })?;
        let archive = ZipArchive::new(file)?;
        // Of two files with one name the list has one.
        if archive.len() != count {
            return Err(bad_archive(None));
        }
        Ok(Self(archive))
    }

    /// The names of its files. None is in a place the format does not have,
    /// a folder or a link, or says it is larger than it may be; what they
    /// say need not be true.
    fn names(&mut self) -> Result<HashSet<String>, ReadPackageError> {
        let mut names = HashSet::new();
        let mut bytes: u64 = 0;
        for index in 0..self.0.len() {
            let file = self.0.by_index_raw(index)?;
            let name = file.name().map_err(|_| bad_archive(None))?.into_owned();
            let most = most_bytes(&name)
                .filter(|_| file.is_file() && !file.is_symlink() && !file.encrypted())
                .ok_or_else(|| bad_content(&name, "it does not belong there"))?;
            bytes = bytes.saturating_add(file.size());
            if file.size() > most || bytes > MAX_PACKAGE_BYTES {
                return Err(ReadPackageError::TooLarge);
            }
            if !names.insert(name) {
                return Err(bad_archive(None));
            }
        }
        Ok(names)
    }

    /// The bytes of the file `name`, whatever size it says it has.
    fn bytes(&mut self, name: &str) -> Result<Vec<u8>, ReadPackageError> {
        let most = most_bytes(name).unwrap_or(0);
        let mut bytes = Vec::new();
        let file = self.0.by_name(name)?;
        let read = file.take(most + 1).read_to_end(&mut bytes);
        read.map_err(|error| match is_damage(&error) {
            true => bad_archive(Some(name)),
            false => ReadPackageError::Io(error),
        })?;
        if bytes.len() as u64 > most {
            return Err(ReadPackageError::TooLarge);
        }
        Ok(bytes)
    }
}

/// `package.json`, of this version and as it is to be.
fn package_in(json: &[u8]) -> Result<(SeriesPackage, Files), ReadPackageError> {
    let head: Head = serde_json::from_slice(json).map_err(|_| no_package())?;
    if head.format != PACKAGE_FORMAT {
        return Err(no_package());
    }
    if head.version > u64::from(PACKAGE_VERSION) {
        return Err(ReadPackageError::TooNew);
    }
    // What the error says may be anybody's name.
    let package: SeriesPackage = serde_json::from_slice(json)
        .ok()
        .filter(|package: &SeriesPackage| package.version == PACKAGE_VERSION)
        .ok_or_else(|| bad_content(PACKAGE_FILE, "it is not as the format says"))?;
    if !package.counts_fit() {
        return Err(ReadPackageError::TooLarge);
    }
    let files = check(&package).map_err(|what| bad_content(PACKAGE_FILE, what))?;
    Ok((package, files))
}

impl ReadPackage {
    /// Reads and checks the package in `file`, which has to stay as it is
    /// for as long as this is used.
    pub fn open(file: &Path, is_result: ResultCheck<'_>) -> Result<Self, ReadPackageError> {
        let mut archive = Archive::open(file)?;
        let has_package = archive.0.index_for_name(PACKAGE_FILE).is_some();
        if !has_package {
            return Err(no_package());
        }
        let (package, files) = package_in(&archive.bytes(PACKAGE_FILE)?)?;
        let mut names = archive.names()?;
        names.remove(PACKAGE_FILE);
        if let Some(name) = names.iter().find(|name| !files.contains_key(*name)) {
            return Err(bad_content(name, "nothing names it"));
        }
        if let Some(name) = files.keys().find(|name| !names.contains(*name)) {
            return Err(bad_content(name, "it is missing"));
        }

        let mut heads = Vec::with_capacity(package.results.len());
        for item in &package.results {
            let name = result_file(item.uuid);
            let result = result_in(&archive.bytes(&name)?, item, is_result);
            let result = result.map_err(|what| bad_content(&name, what))?;
            let head = ResultHead {
                kind: result.kind,
                slot: RoundSlot::of(&result),
                heat: result.heat.as_ref().map(|heat| heat.number),
                started_at: result.started_at,
                race_profile: result.race_profile.name,
                track: result.track.name,
                track_uuid: result.track.uuid,
            };
            heads.push(head);
        }
        let of_results = package.results.iter().zip(&heads);
        let slots: Vec<_> = of_results
            .filter_map(|(item, head)| Some((item.uuid, head.slot?)))
            .collect();
        let known: HashSet<Uuid> = package.results.iter().map(|item| item.uuid).collect();
        for day in &package.days {
            for (result, wanted) in [
                (day.content.race, RoundSlot::Race),
                (day.content.qualifying, RoundSlot::Qualifying),
            ] {
                let Some(result) = result else { continue };
                if known.contains(&result) && !slots.contains(&(result, wanted)) {
                    return Err(bad_content(PACKAGE_FILE, "the result of a race day"));
                }
            }
        }
        for profile in &package.race_profiles {
            let name = race_profile_file(profile.uuid);
            let read = race_profile_in(&archive.bytes(&name)?, profile);
            read.ok_or_else(|| bad_content(&name, "it is no race profile"))?;
        }
        for (name, hash) in &files {
            let folder = name.split('/').next().unwrap_or_default();
            if [RESULTS_FOLDER, RACE_PROFILES_FOLDER].contains(&folder) {
                continue;
            }
            let bytes = archive.bytes(name)?;
            if hash.as_ref().is_some_and(|hash| *hash != sha256(&bytes)) {
                return Err(bad_content(name, "its bytes are others"));
            }
            let extension = match folder {
                PACKAGE_MELODIES_FOLDER => check_melody(&bytes).ok().map(AudioType::extension),
                _ => {
                    prepare(&bytes).map_err(|_| bad_content(name, "it is no image"))?;
                    ImageType::detect(&bytes).map(ImageType::extension)
                }
            };
            let named = name.rsplit('.').next();
            if extension.is_none() || extension != named {
                return Err(bad_content(name, "it is of another type"));
            }
        }
        Ok(Self {
            file: file.to_owned(),
            package,
            heads,
        })
    }

    /// The photo in the file `name` of its folder.
    pub fn photo(&self, name: &str) -> Result<Option<Photo>, ReadPackageError> {
        let name = format!("{PACKAGE_PHOTOS_FOLDER}/{name}");
        self.files()?.image(&name)
    }

    /// The melody in the file `name` of its folder.
    pub fn melody(&self, name: &str) -> Result<Option<Melody>, ReadPackageError> {
        let name = format!("{PACKAGE_MELODIES_FOLDER}/{name}");
        self.files()?.sound(&name)
    }

    pub(super) fn files(&self) -> Result<PackageFiles, ReadPackageError> {
        Archive::open(&self.file).map(PackageFiles)
    }
}

/// The files of a package that was checked.
pub(super) struct PackageFiles(Archive);

impl PackageFiles {
    /// The image in the file `name`, as an upload of it is stored; `None`
    /// if there is no such file.
    pub fn image(&mut self, name: &str) -> Result<Option<Photo>, ReadPackageError> {
        let Some(bytes) = self.bytes(name)? else {
            return Ok(None);
        };
        let prepared = prepare(&bytes).map_err(|_| bad_content(name, "it is no image"))?;
        let (image_type, bytes) = prepared;
        let bytes = bytes.into_owned();
        Ok(Some(Photo { image_type, bytes }))
    }

    pub fn sound(&mut self, name: &str) -> Result<Option<Melody>, ReadPackageError> {
        let Some(bytes) = self.bytes(name)? else {
            return Ok(None);
        };
        let audio_type = check_melody(&bytes);
        let audio_type = audio_type.map_err(|_| bad_content(name, "it is no melody"))?;
        Ok(Some(Melody { audio_type, bytes }))
    }

    /// The document of `item`, one of the package's results.
    pub fn result(&mut self, item: &Item<ResultContent>) -> Result<RaceResult, ReadPackageError> {
        let name = result_file(item.uuid);
        let bytes = self.bytes(&name)?.unwrap_or_default();
        // The schema was checked when the package was opened.
        result_in(&bytes, item, &|_| true).map_err(|what| bad_content(&name, what))
    }

    /// One of the package's race profiles, without an id of its own yet.
    pub fn race_profile(
        &mut self,
        profile: &PackageRaceProfile,
    ) -> Result<RaceProfile, ReadPackageError> {
        let name = race_profile_file(profile.uuid);
        let bytes = self.bytes(&name)?.unwrap_or_default();
        race_profile_in(&bytes, profile).ok_or_else(|| bad_content(&name, "it is no race profile"))
    }

    fn bytes(&mut self, name: &str) -> Result<Option<Vec<u8>>, ReadPackageError> {
        if most_bytes(name).is_none() || self.0.0.index_for_name(name).is_none() {
            return Ok(None);
        }
        self.0.bytes(name).map(Some)
    }
}

/// The document of `item` in `bytes`, or what is wrong with it.
fn result_in(
    bytes: &[u8],
    item: &Item<ResultContent>,
    is_result: ResultCheck<'_>,
) -> Result<RaceResult, &'static str> {
    if sha256(bytes) != item.content.sha256 {
        return Err("its bytes are others");
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|_| "it is no JSON")?;
    if !is_result(&value) {
        return Err("it is not as the schema says");
    }
    let read = RaceResult::from_file(&value).map_err(|_| "it is no result")?;
    let (result, None) = read else {
        return Err("it has the name of its run");
    };
    let is_id = |id: &str| id.is_empty() || parse_uuid(id).is_some();
    let of_nobody =
        |event: &crate::results::ResultEvent| event.by.is_none() && event.device.is_none();
    if !foreign_result_fits(&result) {
        return Err("its numbers cannot be");
    }
    if !numbers_fit(&result, &item.content) {
        return Err("it names somebody it does not list");
    }
    if !is_id(&result.track.id)
        || !is_id(&result.race_profile.id)
        || !result.events.iter().all(of_nobody)
    {
        return Err("it names something of another installation");
    }
    Ok(result)
}

/// The race profile of a package in `bytes`, if it is the one named.
fn race_profile_in(bytes: &[u8], named: &PackageRaceProfile) -> Option<RaceProfile> {
    let json = std::str::from_utf8(bytes).ok()?;
    let profile = RaceProfile::from_json("package", json).ok()?;
    (profile.uuid == Some(named.uuid) && profile.name == named.name).then_some(profile)
}

impl Database {
    /// What `read` holds, and who of it is not known here.
    pub fn package_content(&self, read: &ReadPackage) -> Result<PackageContent, DbError> {
        let package = &read.package;
        let series = &package.series;
        let here = find_days(self, package, &self.all_evenings()?)?.series;
        let here = here.map(|id| self.series(id)).transpose()?.flatten();
        let unknown = Unknown::of(self, read)?;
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
            drivers: unknown.drivers,
            cars: unknown.cars,
            teams: unknown.teams,
        })
    }
}

#[cfg(test)]
pub(super) mod tests;
