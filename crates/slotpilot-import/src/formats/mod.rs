//! The source formats: what each needs and delivers, which of them a source
//! fits, and reading one.

pub(crate) mod cxp;

use crate::error::ImportError;
use crate::model::Model;
use crate::source::Source;

/// Every format there is, in the order to offer them.
pub const FORMATS: &[Format] = &[cxp::SQLITE, cxp::PARADOX];

/// A source format, describing itself.
#[derive(Debug)]
pub struct Format {
    /// Stays the same for ever: imports are stored with it.
    pub id: &'static str,
    /// As shown; the same in every language.
    pub name: &'static str,
    /// Whether only older versions of the other program wrote it, so whoever
    /// has a newer one may have both.
    pub older_versions: bool,
    /// The folder of the other program its files are in.
    pub folder: &'static str,
    /// Any of them is enough; without the others something is missing.
    pub files: &'static [NeededFile],
    /// Whether a source can be looked at before importing it.
    pub preview: bool,
    pub delivers: &'static [DataKind],
    /// Whether the files in a folder are of this format, not only named so.
    recognises: fn(&Source, &str) -> bool,
    read: fn(&Source, &str) -> Result<Model, ImportError>,
}

/// A file a format reads. Names are compared without case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeededFile {
    pub name: &'static str,
    /// Another file that belongs to it and is needed with it.
    pub with: Option<&'static str>,
}

/// What can be chosen for an import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataKind {
    /// Drivers and teams.
    Names,
    Cars,
    Tracks,
    Templates,
    PointsTables,
    Races,
    /// Laps without a result, such as practice.
    Laps,
    Groups,
}

/// A format a source fits.
#[derive(Debug)]
pub struct Fit {
    pub format: &'static Format,
    /// Files of the format that are not there.
    pub missing: Vec<&'static str>,
}

pub fn format(id: &str) -> Option<&'static Format> {
    FORMATS.iter().find(|format| format.id == id)
}

/// The formats the files of `source` are of: none, one or several.
pub fn detect(source: &Source) -> Vec<Fit> {
    let fit = |format: &'static Format| {
        let mut folders = format.folders(source);
        folders.retain(|folder| (format.recognises)(source, folder));
        folders.first().map(|folder| Fit {
            format,
            missing: format.missing(source, folder),
        })
    };
    FORMATS.iter().filter_map(fit).collect()
}

/// Reads `source` with the format `id`.
pub fn read(id: &str, source: &Source) -> Result<Model, ImportError> {
    let format = format(id).ok_or(ImportError::UnknownFormat)?;
    match format.folders(source)[..] {
        [] => Err(ImportError::FilesMissing),
        [folder] => {
            let mut model = (format.read)(source, folder)?;
            for name in format.missing(source, folder) {
                model.warn(crate::WarningKind::FileMissing, Some(name), 1);
            }
            model
                .warnings
                .sort_by(|a, b| (a.what, &a.place).cmp(&(b.what, &b.place)));
            Ok(model)
        }
        _ => Err(ImportError::SeveralCopies),
    }
}

impl Format {
    /// The folders of `source` with files of this format, by their names.
    fn folders<'s>(&self, source: &'s Source) -> Vec<&'s str> {
        let has_one = |names: &[&str]| {
            self.files.iter().any(|file| {
                names
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(file.name))
            })
        };
        let folders = source.folders().into_iter();
        folders
            .filter(|(_, names)| has_one(names))
            .map(|(folder, _)| folder)
            .collect()
    }

    fn missing(&self, source: &Source, folder: &str) -> Vec<&'static str> {
        let there = |name: &str| source.path(folder, &name.to_lowercase()).is_some();
        self.files
            .iter()
            .flat_map(|file| [Some(file.name), file.with])
            .flatten()
            .filter(|name| !there(name))
            .collect()
    }
}

/// What SQLite may leave beside a database file.
pub(crate) const JOURNALS: [&str; 2] = ["-journal", "-wal"];

/// Whether a format reads a file of this name (in lower case) or has to
/// know that it is there.
pub(crate) fn asks_for(name: &str) -> bool {
    let name = JOURNALS
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(name);
    let is = |needed: &str| needed.eq_ignore_ascii_case(name);
    let mut files = FORMATS.iter().flat_map(|format| format.files);
    files.any(|file| is(file.name) || file.with.is_some_and(is))
}

/// Whether a file (in lower case) is a design of another program, which is
/// only counted.
pub(crate) fn is_skin(name: &str) -> bool {
    name.ends_with(cxp::SKIN)
}
