//! The packages in the data folder as listed, and the lists of themes,
//! layouts, certificate designs and plugins.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use slotpilot_core::LockExt;

use super::check::{CheckedPackage, FolderSource, check_package};
use super::error::{ExtensionError, Invalid, Reason, refused};
use super::files::{check_path, check_path_parts, is_mac_leftover};
use super::install::MAX_ARCHIVE_ENTRIES;
use super::lock::{holding_write_lock, write_lock};
use super::manifest::{Header, Kind, Manifest, PartHeader, manifest_value, part_id, split_part_id};
use super::{EXTENSIONS_FOLDER, MAX_PATH_DEPTH, STANDARD_THEME, STANDARD_THEME_NAME};
use crate::builtin_themes::{self, BuiltinTheme};
use crate::certificate_file::{CertificateFile, Page};
use crate::layout_file::LayoutFile;
use crate::plugin_file::PluginFile;
use crate::theme::ThemeFile;

/// A package in the data folder as listed: what its manifest says, its
/// parts, and its problem if it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// The name of its folder, which is its id if it has no problem.
    pub id: String,
    pub name: Option<String>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    /// The version of the extension interface it was made for.
    pub api: Option<u32>,
    /// All its files together.
    pub size_bytes: u64,
    /// Its parts, in the order of the manifest's lists: those of the
    /// checked manifest, or of one with a problem as far as it can be
    /// read.
    pub parts: Vec<PartHeader>,
    /// Why it is not loaded; `None` for a package that is.
    pub problem: Option<Invalid>,
    /// The checked package, if it has no problem.
    pub checked: Option<CheckedPackage>,
}

impl Package {
    /// The part with the id `part` within the package.
    pub fn part(&self, part: &str) -> Option<&PartHeader> {
        self.parts.iter().find(|header| header.id == part)
    }

    /// Its parts of the kind `kind`.
    pub fn parts_of(&self, kind: Kind) -> impl Iterator<Item = &PartHeader> {
        self.parts.iter().filter(move |part| part.kind == kind)
    }

    /// Whether it holds a plugin.
    pub fn has_plugins(&self) -> bool {
        self.parts_of(Kind::Plugin).next().is_some()
    }
}

/// A theme as the list of themes has it: the standard, one built into the
/// program or a theme of a package in the data folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeEntry {
    /// [`STANDARD_THEME`], a built-in theme's id (its package's) or
    /// `<package>/<part>` of a package in the data folder.
    pub id: String,
    /// The id of its package; the standard's is its own.
    pub package: String,
    /// Its id within the package.
    pub part: String,
    /// Its name in the manifest (its id within the package if it has none
    /// it can read), [`STANDARD_THEME_NAME`] for the standard.
    pub name: String,
    /// Its package's version.
    pub version: Option<String>,
    /// The standard or built into the program: can be neither changed nor
    /// deleted.
    pub builtin: bool,
    /// Why it is not loaded; `None` for a theme that is.
    pub problem: Option<Invalid>,
    /// The checked package; `None` for the standard and for a theme with a
    /// problem.
    pub checked: Option<CheckedPackage>,
}

impl ThemeEntry {
    /// The standard: no package, the base itself.
    fn standard() -> ThemeEntry {
        ThemeEntry {
            id: STANDARD_THEME.to_owned(),
            package: STANDARD_THEME.to_owned(),
            part: STANDARD_THEME.to_owned(),
            name: STANDARD_THEME_NAME.to_owned(),
            version: None,
            builtin: true,
            problem: None,
            checked: None,
        }
    }

    /// The theme `part` of the package in the data folder.
    fn of_part(package: &Package, part: &PartHeader) -> ThemeEntry {
        ThemeEntry {
            id: part_id(&package.id, &part.id),
            package: package.id.clone(),
            part: part.id.clone(),
            name: part.name.clone().unwrap_or_else(|| part.id.clone()),
            version: package.version.clone(),
            builtin: false,
            problem: package.problem.clone(),
            checked: package.checked.clone(),
        }
    }

    /// A theme built into the program: its package's one theme, under the
    /// package's id.
    fn of_builtin(theme: &BuiltinTheme) -> ThemeEntry {
        let checked = theme.checked.as_ref().ok();
        let part = checked.and_then(|checked| checked.manifest.themes.first());
        ThemeEntry {
            id: theme.id.clone(),
            package: theme.id.clone(),
            part: part.map_or_else(|| Kind::Theme.as_str().to_owned(), |part| part.id.clone()),
            name: part.map_or_else(|| theme.id.clone(), |part| part.name.clone()),
            version: checked.map(|c| c.manifest.version.clone()),
            builtin: true,
            problem: theme.checked.as_ref().err().cloned(),
            checked: checked.cloned(),
        }
    }

    /// What the theme sets; `None` for the standard and for a theme with a
    /// problem.
    pub fn theme(&self) -> Option<&ThemeFile> {
        let checked = self.checked.as_ref()?;
        Some(&checked.manifest.theme(&self.part)?.content)
    }
}

/// A part of a package in the data folder as the lists of layouts,
/// certificate designs and plugins have it, with its package's problem if
/// it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartEntry {
    /// `<package>/<part>`.
    pub id: String,
    /// The id of its package.
    pub package: String,
    /// Its id within the package.
    pub part: String,
    pub kind: Kind,
    /// Its name in the manifest (its id within the package if it has none
    /// it can read).
    pub name: String,
    /// Its package's version.
    pub version: Option<String>,
    /// Why it is not loaded; `None` for a part that is.
    pub problem: Option<Invalid>,
    /// The checked package; `None` for one with a problem.
    pub checked: Option<CheckedPackage>,
}

/// A layout as [`Extensions::layouts`] lists it.
pub type LayoutEntry = PartEntry;
/// A certificate design as [`Extensions::certificate_designs`] lists it.
pub type CertificateEntry = PartEntry;
/// A plugin as [`Extensions::plugins`] lists it.
pub type PluginEntry = PartEntry;

impl PartEntry {
    /// The part `part` of the package in the data folder.
    fn of_part(package: &Package, part: &PartHeader) -> PartEntry {
        PartEntry {
            id: part_id(&package.id, &part.id),
            package: package.id.clone(),
            part: part.id.clone(),
            kind: part.kind,
            name: part.name.clone().unwrap_or_else(|| part.id.clone()),
            version: package.version.clone(),
            problem: package.problem.clone(),
            checked: package.checked.clone(),
        }
    }

    /// The parts of the kind `kind` of `package`.
    fn all_of(package: &Package, kind: Kind) -> impl Iterator<Item = PartEntry> + '_ {
        package
            .parts_of(kind)
            .map(|part| PartEntry::of_part(package, part))
    }

    fn manifest(&self) -> Option<&Manifest> {
        Some(&self.checked.as_ref()?.manifest)
    }

    /// The checked layout; `None` for one with a problem or a part of
    /// another kind.
    pub fn layout(&self) -> Option<&LayoutFile> {
        Some(&self.manifest()?.layout(&self.part)?.content)
    }

    /// The checked certificate design; `None` for one with a problem or a
    /// part of another kind.
    pub fn design(&self) -> Option<&CertificateFile> {
        Some(&self.manifest()?.certificate(&self.part)?.content)
    }

    /// The design's page; `None` for a design with a problem.
    pub fn page(&self) -> Option<Page> {
        self.design().map(|design| design.page)
    }

    /// The checked plugin; `None` for one with a problem or a part of
    /// another kind.
    pub fn plugin(&self) -> Option<&PluginFile> {
        Some(&self.manifest()?.plugin(&self.part)?.content)
    }

    /// The checksum of its package's files; `None` for one with a problem.
    pub fn checksum(&self) -> Option<&str> {
        Some(&self.checked.as_ref()?.checksum)
    }
}

/// The extension packages in a data folder.
///
/// Checking a package reads all its files, so the result is kept with the
/// package's [`Stamp`] and used again while the stamp is the same: a
/// package copied in or changed by hand is still seen at the next look.
/// Copies of an `Extensions` share what was checked.
#[derive(Debug, Clone)]
pub struct Extensions {
    pub(super) folder: PathBuf,
    checked: Arc<Mutex<Checked>>,
}

/// What was checked of the packages, by folder.
#[derive(Debug, Default)]
struct Checked {
    packages: HashMap<String, (Stamp, Package)>,
    /// How often each package was written through the service: what was
    /// checked while it was written is not kept, whatever its stamp.
    writes: HashMap<String, u64>,
}

/// What a package's folder holds, read without opening a file: every
/// entry below it (links not followed) with its kind, size and the time
/// it was last changed, the folder's own time first. Any file added,
/// removed, renamed or written changes it (a file written again with the
/// same size within the same instant of the file system's clock aside).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp(Vec<(String, EntryKind, u64, Option<SystemTime>)>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    Folder,
    File,
    Other,
}

impl Stamp {
    /// The stamp of the package folder `root`; `None` if it is no folder,
    /// cannot be read, or holds more or deeper entries than a package may
    /// (such a package is checked every time, and has a problem).
    fn of(root: &Path) -> Option<Stamp> {
        let metadata = root.symlink_metadata().ok()?;
        if !metadata.is_dir() {
            return None;
        }
        let mut entries = vec![(
            String::new(),
            EntryKind::Folder,
            0,
            metadata.modified().ok(),
        )];
        Stamp::walk(root, "", 0, &mut entries)?;
        Some(Stamp(entries))
    }

    fn walk(
        folder: &Path,
        prefix: &str,
        depth: usize,
        out: &mut Vec<(String, EntryKind, u64, Option<SystemTime>)>,
    ) -> Option<()> {
        if depth > MAX_PATH_DEPTH {
            return None;
        }
        let mut entries = fs::read_dir(folder)
            .ok()?
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            if out.len() > MAX_ARCHIVE_ENTRIES {
                return None;
            }
            let path = format!("{prefix}{}", entry.file_name().to_string_lossy());
            // Not following a link. On Windows what the listing says of an
            // entry is a copy the file system updates later, so it may still
            // have the time of a write before the file's time was set again:
            // asked of the entry itself instead (without reading it).
            #[cfg(not(windows))]
            let metadata = entry.metadata().ok()?;
            #[cfg(windows)]
            let metadata = entry.path().symlink_metadata().ok()?;
            let kind = if metadata.is_dir() {
                EntryKind::Folder
            } else if metadata.is_file() {
                EntryKind::File
            } else {
                EntryKind::Other
            };
            out.push((path.clone(), kind, metadata.len(), metadata.modified().ok()));
            if kind == EntryKind::Folder {
                Stamp::walk(&entry.path(), &format!("{path}/"), depth + 1, out)?;
            }
        }
        Some(())
    }
}

/// Whether `name` may name a package's folder: a plain path part.
pub(super) fn is_folder_name(name: &str) -> bool {
    !name.contains('/') && check_path(name).is_ok()
}

/// Adds the regular files of `folder` (sorted, links and hidden ones
/// left out) to `out`, with their paths below the package.
pub(super) fn plain_files(
    folder: &Path,
    prefix: &str,
    out: &mut Vec<(String, PathBuf)>,
) -> io::Result<()> {
    let mut entries = fs::read_dir(folder)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let path = format!("{prefix}{name}");
        if is_mac_leftover(&path) || check_path_parts(&path, false).is_err() {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            plain_files(&entry.path(), &format!("{path}/"), out)?;
        } else if kind.is_file() {
            out.push((path, entry.path()));
        }
    }
    Ok(())
}

impl Extensions {
    /// The packages in `data_dir`'s `extensions/`, made when first needed.
    pub fn new(data_dir: &Path) -> Extensions {
        Extensions {
            folder: data_dir.join(EXTENSIONS_FOLDER),
            checked: Arc::default(),
        }
    }

    /// The `extensions/` folder.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Every package, sorted by id, with its problem if it has one.
    /// Hidden folders and plain files in `extensions/` are left out; a
    /// missing folder holds none.
    pub fn list(&self) -> io::Result<Vec<Package>> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut packages = Vec::new();
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() || kind.is_symlink() {
                packages.push(self.inspect(&name));
            }
        }
        packages.sort_by(|a, b| a.id.cmp(&b.id));
        // Forget the packages gone.
        self.checked
            .lock_or_recover()
            .packages
            .retain(|name, _| packages.iter().any(|package| package.id == *name));
        Ok(packages)
    }

    /// The themes to choose from: the standard first, then those built into
    /// the program and those of the packages in the data folder (with their
    /// problems), each sorted by id. A package whose manifest cannot be read
    /// and one under the id of a built-in theme have none (they are in
    /// [`list`](Self::list)).
    pub fn themes(&self) -> io::Result<Vec<ThemeEntry>> {
        let mut themes = vec![ThemeEntry::standard()];
        themes.extend(
            builtin_themes::builtin_themes()
                .iter()
                .map(ThemeEntry::of_builtin),
        );
        for package in self.list()? {
            if package.id == STANDARD_THEME || builtin_themes::is_builtin(&package.id) {
                continue;
            }
            themes.extend(
                package
                    .parts_of(Kind::Theme)
                    .map(|part| ThemeEntry::of_part(&package, part)),
            );
        }
        Ok(themes)
    }

    /// The theme `id` as [`themes`](Self::themes) lists it, with its
    /// problem: the standard, a built-in theme by its id, a theme of a
    /// package by `<package>/<part>`; `None` if there is no such theme.
    pub fn theme(&self, id: &str) -> io::Result<Option<ThemeEntry>> {
        if id == STANDARD_THEME {
            return Ok(Some(ThemeEntry::standard()));
        }
        if let Some(theme) = builtin_themes::builtin_theme(id) {
            return Ok(Some(ThemeEntry::of_builtin(theme)));
        }
        Ok(self
            .part_of(id, Kind::Theme)?
            .map(|(package, part)| ThemeEntry::of_part(&package, &part)))
    }

    /// The package of the part `id` (`<package>/<part>`) and the part, if
    /// the package is in the data folder and has a part of the kind `kind`
    /// with that id (also with a problem, as far as its manifest can be
    /// read).
    pub fn part_of(&self, id: &str, kind: Kind) -> io::Result<Option<(Package, PartHeader)>> {
        let Some((package, part)) = split_part_id(id) else {
            return Ok(None);
        };
        if builtin_themes::is_builtin(package) {
            return Ok(None);
        }
        let package = match self.get(package) {
            Ok(package) => package,
            Err(ExtensionError::Io(error)) => return Err(error),
            Err(_) => return Ok(None),
        };
        let part = package
            .part(part)
            .filter(|header| header.kind == kind)
            .cloned();
        Ok(part.map(|part| (package, part)))
    }

    /// The parts of the kind `kind` of every package in the data folder,
    /// with their packages' problems, sorted by id.
    fn parts(&self, kind: Kind) -> io::Result<Vec<PartEntry>> {
        let mut parts: Vec<PartEntry> = self
            .list()?
            .iter()
            .flat_map(|package| PartEntry::all_of(package, kind).collect::<Vec<_>>())
            .collect();
        parts.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(parts)
    }

    /// The part `id` of the kind `kind` as [`parts`](Self::parts) lists it.
    pub(super) fn part(&self, id: &str, kind: Kind) -> io::Result<Option<PartEntry>> {
        Ok(self
            .part_of(id, kind)?
            .map(|(package, part)| PartEntry::of_part(&package, &part)))
    }

    /// The layouts: those of the packages in the data folder, with their
    /// packages' problems, sorted by id. A package whose manifest cannot
    /// be read has none (it is in [`list`](Self::list)).
    pub fn layouts(&self) -> io::Result<Vec<LayoutEntry>> {
        self.parts(Kind::Layout)
    }

    /// The layout `id` (`<package>/<part>`) as [`layouts`](Self::layouts)
    /// lists it, with its problem; `None` if there is no such layout.
    pub fn layout(&self, id: &str) -> io::Result<Option<LayoutEntry>> {
        self.part(id, Kind::Layout)
    }

    /// The plugins: those of the packages in the data folder, with their
    /// packages' problems, sorted by id. A package whose manifest cannot
    /// be read has none (it is in [`list`](Self::list)).
    pub fn plugins(&self) -> io::Result<Vec<PluginEntry>> {
        self.parts(Kind::Plugin)
    }

    /// The plugin `id` (`<package>/<part>`) as [`plugins`](Self::plugins)
    /// lists it, with its problem; `None` if there is no such plugin.
    pub fn plugin(&self, id: &str) -> io::Result<Option<PluginEntry>> {
        self.part(id, Kind::Plugin)
    }

    /// The certificate designs: those of the packages in the data folder,
    /// with their packages' problems, sorted by id. A package whose
    /// manifest cannot be read has none (it is in [`list`](Self::list)).
    pub fn certificate_designs(&self) -> io::Result<Vec<CertificateEntry>> {
        self.parts(Kind::Certificate)
    }

    /// The certificate design `id` (`<package>/<part>`) as
    /// [`certificate_designs`](Self::certificate_designs) lists it, with
    /// its problem; `None` if there is no such design.
    pub fn certificate_design(&self, id: &str) -> io::Result<Option<CertificateEntry>> {
        self.part(id, Kind::Certificate)
    }

    /// Whether the theme `id` may be changed or deleted: not the standard
    /// and not one built into the program ([`ExtensionError::Builtin`]).
    pub fn check_changeable(id: &str) -> Result<(), ExtensionError> {
        if id == STANDARD_THEME || builtin_themes::is_builtin(id) {
            Err(ExtensionError::Builtin(id.to_owned()))
        } else {
            Ok(())
        }
    }

    /// The package `id` as [`list`](Self::list) has it.
    pub fn get(&self, id: &str) -> Result<Package, ExtensionError> {
        let path = self.package_folder(id)?;
        match path.symlink_metadata() {
            Ok(_) => Ok(self.inspect(id)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Err(ExtensionError::Unknown(id.to_owned()))
            }
            Err(error) => Err(error.into()),
        }
    }

    /// The package `id`, checked; one with a problem is
    /// [`ExtensionError::Invalid`] (or `KindUnsupported`). A theme built into
    /// the program comes from there.
    pub fn read(&self, id: &str) -> Result<CheckedPackage, ExtensionError> {
        if let Some(theme) = builtin_themes::builtin_theme(id) {
            return theme.checked.clone().map_err(ExtensionError::Invalid);
        }
        let path = self.package_folder(id)?;
        match path.symlink_metadata() {
            Ok(metadata) if metadata.is_dir() => {
                let package = self.inspect(id);
                match (package.checked, package.problem) {
                    (Some(checked), _) => Ok(checked),
                    (None, problem) => {
                        let invalid = problem.unwrap_or_else(|| {
                            Invalid::new(Reason::Unreadable, "the package cannot be read")
                        });
                        Err(refused(invalid))
                    }
                }
            }
            Ok(_) => Err(Invalid::new(Reason::UnsafePath, "the package's folder is a link").into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Err(ExtensionError::Unknown(id.to_owned()))
            }
            Err(error) => Err(error.into()),
        }
    }

    pub(super) fn package_folder(&self, id: &str) -> Result<PathBuf, ExtensionError> {
        if is_folder_name(id) {
            Ok(self.folder.join(id))
        } else {
            Err(ExtensionError::Unknown(id.to_owned()))
        }
    }

    /// The package in the folder `name` as listed (see [`look`](Self::look)).
    /// One with a problem is looked at again once a write under way is
    /// done, as the problem may be that of a package half written.
    pub(super) fn inspect(&self, name: &str) -> Package {
        let package = self.look(name);
        if package.problem.is_none() || holding_write_lock() {
            return package;
        }
        let _writing = write_lock();
        self.look(name)
    }

    /// The package in the folder `name`: as checked last if its [`Stamp`]
    /// is the same, else checked anew.
    fn look(&self, name: &str) -> Package {
        let writes = self.writes(name);
        let stamp = Stamp::of(&self.folder.join(name));
        if let Some(stamp) = &stamp
            && let Some((was, package)) = self.checked.lock_or_recover().packages.get(name)
            && was == stamp
        {
            return package.clone();
        }
        let package = self.inspect_anew(name);
        let mut checked = self.checked.lock_or_recover();
        // Written meanwhile: what was read may be half of it.
        if checked.writes.get(name).copied().unwrap_or(0) != writes {
            return package;
        }
        match stamp {
            Some(stamp) => {
                checked
                    .packages
                    .insert(name.to_owned(), (stamp, package.clone()));
            }
            None => {
                checked.packages.remove(name);
            }
        }
        package
    }

    fn writes(&self, name: &str) -> u64 {
        self.checked
            .lock_or_recover()
            .writes
            .get(name)
            .copied()
            .unwrap_or(0)
    }

    /// Forgets what was checked of the package `id`, written through the
    /// service: also what a reader checks while it is written.
    pub(super) fn forget(&self, id: &str) {
        let mut checked = self.checked.lock_or_recover();
        checked.packages.remove(id);
        *checked.writes.entry(id.to_owned()).or_default() += 1;
    }

    fn inspect_anew(&self, name: &str) -> Package {
        let path = self.folder.join(name);
        let mut package = Package {
            id: name.to_owned(),
            name: None,
            version: None,
            author: None,
            description: None,
            api: None,
            size_bytes: 0,
            parts: Vec::new(),
            problem: None,
            checked: None,
        };
        let is_dir = path.symlink_metadata().is_ok_and(|m| m.is_dir());
        if !is_dir {
            package.problem = Some(Invalid::new(
                Reason::UnsafePath,
                "the package's folder is a link",
            ));
            return package;
        }
        let mut files = Vec::new();
        if plain_files(&path, "", &mut files).is_ok() {
            package.size_bytes = files
                .iter()
                .filter_map(|(_, file)| file.metadata().ok())
                .map(|metadata| metadata.len())
                .sum();
        }
        let header = manifest_value(&path)
            .map(|value| Header::peek(&value))
            .unwrap_or_default();
        package.name = header.name;
        package.version = header.version;
        package.author = header.author;
        package.description = header.description;
        package.api = header.api;
        package.parts = header.parts;
        match check_package(&FolderSource::new(&path), Some(name), false) {
            Ok(checked) => {
                package.size_bytes = checked.size_bytes;
                package.parts = checked.manifest.parts();
                package.checked = Some(checked);
            }
            Err(problem) => package.problem = Some(problem),
        }
        package
    }
}
