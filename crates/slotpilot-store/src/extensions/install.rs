//! Importing, exporting and deleting packages, the hidden folders that
//! takes, and unpacking an archive.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use super::approvals::{ApprovalOnReplace, Withdrawn, plugin_rights};
use super::builtin::{TEMPLATE_ID, export_builtin, export_id, export_standard};
use super::check::{FolderSource, check_package};
use super::error::{ExtensionError, Invalid, Reason, refused};
use super::files::{
    FileKind, check_path, check_path_parts, check_unique, file_kind_in, forbidden_file,
    is_mac_leftover, path_error,
};
use super::listing::{Extensions, Package, is_folder_name, plain_files};
use super::lock::{holding_write_lock, write_lock};
use super::manifest::{Manifest, manifest_value};
use super::{
    MANIFEST_FILE, MAX_ARCHIVE_BYTES, MAX_FILES, MAX_MANIFEST_BYTES, MAX_UNPACKED_BYTES,
    STANDARD_THEME,
};
use crate::atomic_file;
use crate::backup::{STALE_AFTER, remove_left_behind};
use crate::builtin_themes;
use crate::db::{Database, DbError};
use crate::melodies::AudioType;
use crate::photos::ImageType;
use crate::zip_paths::safe_path;

pub(super) const INCOMING_PREFIX: &str = ".incoming-";
const OLD_PREFIX: &str = ".old-";
const DELETED_PREFIX: &str = ".deleted-";
/// The file `.replacing-<id>` marks a replace of the package `id` under
/// way; it holds the name of the folder its old package waits in.
const REPLACING_PREFIX: &str = ".replacing-";

/// More entries than this in an archive are refused before any is read,
/// whatever they are: [`MAX_FILES`] files, with room for folders and the
/// leftovers of macOS.
pub(super) const MAX_ARCHIVE_ENTRIES: usize = 4 * MAX_FILES;

/// A package uploaded ([`Extensions::upload`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uploaded {
    pub package: Package,
    /// What became of its plugins' approval, for a package replaced whose
    /// plugins were approved; `None` for any other.
    pub approval: Option<ApprovalOnReplace>,
}

/// The files of a package as a ZIP archive under the folder `folder`: in
/// the order given, with no times of their own, fonts and raster images
/// stored as they are, everything else compressed.
pub(super) fn zip_files<'a>(
    folder: &str,
    files: impl IntoIterator<Item = (String, Box<dyn Read + 'a>)>,
) -> io::Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, mut content) in files {
        let packed = matches!(
            file_kind_in(true, &name),
            Some(
                FileKind::Font(_)
                    | FileKind::Image(ImageType::Png | ImageType::Jpeg | ImageType::Webp)
                    | FileKind::Sound(AudioType::Mp3 | AudioType::Ogg)
            )
        );
        let options = SimpleFileOptions::default()
            .compression_method(if packed {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            })
            .last_modified_time(DateTime::default())
            .unix_permissions(0o644);
        zip.start_file(format!("{folder}/{name}"), options)
            .map_err(zip_to_io)?;
        io::copy(&mut content, &mut zip)?;
    }
    Ok(zip.finish().map_err(zip_to_io)?.into_inner())
}

/// What [`Extensions::remove_left_behind`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct LeftBehind {
    /// The hidden folders removed.
    pub removed: Vec<String>,
    /// The packages put back that a crash cut off while it replaced them.
    pub restored: Vec<String>,
}

/// A fresh name for a hidden folder in `folder`, starting with `prefix`.
fn hidden_name(folder: &Path, prefix: &str) -> io::Result<PathBuf> {
    let made = tempfile::Builder::new().prefix(prefix).tempdir_in(folder)?;
    let path = made.path().to_path_buf();
    made.close()?;
    Ok(path)
}

impl Extensions {
    /// Imports the package in the ZIP archive `archive`, which may hold it
    /// in one folder at its top. A package with the same id is replaced if
    /// `replace`, else [`ExtensionError::Exists`]. Nothing changes unless
    /// the package keeps every rule; SVG images are stored with only their
    /// harmless parts. A package replaced keeps what `db` keeps of it
    /// (whether its parts are on, and its plugins' approval unless they ask
    /// for more: [`upload`](Self::upload)), but is no longer one of the
    /// editors' own: its parts came from outside.
    pub fn import(
        &self,
        db: &Database,
        archive: &[u8],
        replace: bool,
    ) -> Result<Package, ExtensionError> {
        Ok(self.upload(db, archive, replace)?.package)
    }

    /// Imports a package as [`import`](Self::import) does, telling what
    /// became of its plugins' approval. A package replaced whose plugins
    /// were approved keeps the approval if no plugin is new (by its id)
    /// and none asks for more rights than approved (a higher role, an HTTP
    /// target not approved): a change of its code only. Else the approval
    /// is taken back ([`ApprovalOnReplace::Withdrawn`]), and its plugins do
    /// not run until an administrator approves them again. An approval
    /// kept by an older version, which names no plugins, counts for the
    /// package as it was before the upload, and is kept so from then on.
    pub fn upload(
        &self,
        db: &Database,
        archive: &[u8],
        replace: bool,
    ) -> Result<Uploaded, ExtensionError> {
        self.import_with(db, archive, replace, atomic_file::rename)
    }

    pub(super) fn import_with(
        &self,
        db: &Database,
        archive: &[u8],
        replace: bool,
        rename: impl Fn(&Path, &Path) -> io::Result<()>,
    ) -> Result<Uploaded, ExtensionError> {
        if archive.len() as u64 > MAX_ARCHIVE_BYTES {
            return Err(ExtensionError::TooLarge);
        }
        let _writing = write_lock();
        let not_a_zip = |error: zip::result::ZipError| {
            Invalid::new(Reason::NotAZip, format!("not a ZIP archive: {error}"))
        };
        let mut zip = ZipArchive::new(Cursor::new(archive)).map_err(not_a_zip)?;
        if zip.len() > MAX_ARCHIVE_ENTRIES {
            return Err(Invalid::new(
                Reason::TooManyEntries,
                format!("more than {MAX_FILES} files"),
            )
            .into());
        }
        let entries = archive_entries(&mut zip)?;
        let manifest_index = entries
            .iter()
            .find(|entry| entry.path == MANIFEST_FILE)
            .map(|entry| entry.index)
            .ok_or_else(|| {
                Invalid::new(
                    Reason::NoManifest,
                    format!("the package has no {MANIFEST_FILE} at its top"),
                )
            })?;
        // The manifest first: a package of a kind not supported is told
        // so, whatever files it holds.
        let text = unpack(&mut zip, manifest_index, MANIFEST_FILE, MAX_MANIFEST_BYTES)?;
        let text = String::from_utf8(text).map_err(|_| {
            Invalid::new(
                Reason::BadManifest,
                format!("{MANIFEST_FILE} is no UTF-8 text"),
            )
        })?;
        let manifest = Manifest::from_json(&text).map_err(refused)?;
        let asked = serde_json::from_str::<Value>(&text)
            .map(|value| plugin_rights(&value))
            .unwrap_or_default();
        let mut total = 0u64;
        for entry in &entries {
            let kind = file_kind_in(manifest.has_plugins(), &entry.path)
                .ok_or_else(|| forbidden_file(&entry.path, manifest.has_plugins()))?;
            if entry.size > kind.max_bytes() {
                return Err(path_error(
                    Reason::FileTooLarge,
                    &entry.path,
                    &format!("is larger than {} bytes", kind.max_bytes()),
                )
                .into());
            }
            total = total.saturating_add(entry.size);
        }
        if total > MAX_UNPACKED_BYTES {
            return Err(too_much_unpacked().into());
        }

        fs::create_dir_all(&self.folder)?;
        let staging = tempfile::Builder::new()
            .prefix(INCOMING_PREFIX)
            .tempdir_in(&self.folder)?;
        let mut left = MAX_UNPACKED_BYTES;
        for entry in &entries {
            let kind = file_kind_in(manifest.has_plugins(), &entry.path).expect("checked above");
            let limit = kind.max_bytes().min(left);
            let mut bytes = unpack(&mut zip, entry.index, &entry.path, limit).map_err(|error| {
                if error.reason == Reason::FileTooLarge && limit < kind.max_bytes() {
                    too_much_unpacked()
                } else {
                    error
                }
            })?;
            left -= bytes.len() as u64;
            if kind == FileKind::Image(ImageType::Svg) {
                bytes = crate::svg::sanitize(&bytes).map_err(|error| {
                    path_error(Reason::TypeMismatch, &entry.path, &error.to_string())
                })?;
            }
            let target = staging.path().join(&entry.path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            atomic_file::write_synced(&target, &bytes)?;
        }
        atomic_file::sync_tree(staging.path())?;
        let checked = check_package(&FolderSource::new(staging.path()), None, false)?;
        let id = checked.manifest.id.clone();
        let target = self.folder.join(&id);
        let there = target.symlink_metadata().is_ok();
        if there && !replace {
            return Err(ExtensionError::Exists(id));
        }
        // What was approved of the package there, before it goes.
        let approved = if there && db.package_state(&id)?.approved {
            Some(match db.approved_plugins(&id)? {
                Some(approved) => approved,
                None => manifest_value(&target)
                    .map(|value| plugin_rights(&value))
                    .unwrap_or_default(),
            })
        } else {
            None
        };
        let staged = staging.keep();
        self.forget(&id);
        let put = self.put_in(&staged, &target, &id, there, &rename);
        self.forget(&id);
        let old = match put {
            Ok(old) => old,
            Err(error) => {
                remove_folder(&staged);
                return Err(error.into());
            }
        };
        let approval = db.atomically(|db| -> Result<_, DbError> {
            db.set_package_own(&id, false)?;
            let Some(approved) = approved else {
                // A package that was not there may come back as another
                // with the same id: what was approved of the one before
                // does not hold for it.
                if !there && db.package_state(&id)?.approved {
                    db.set_plugins_approved(&id, None)?;
                }
                return Ok(None);
            };
            Ok(Some(match Withdrawn::between(&id, &approved, &asked) {
                None => {
                    db.set_plugins_approved(&id, Some(&approved))?;
                    ApprovalOnReplace::Kept
                }
                Some(withdrawn) => {
                    db.set_plugins_approved(&id, None)?;
                    ApprovalOnReplace::Withdrawn(withdrawn)
                }
            }))
        });
        match approval {
            Ok(approval) => {
                // The new package's name is on the disk before the old
                // one goes.
                atomic_file::sync_folder(&self.folder);
                if let Some(old) = old {
                    remove_folder(&old);
                    self.replaced(&id);
                }
                Ok(Uploaded {
                    package: self.inspect(&id),
                    approval,
                })
            }
            Err(error) => {
                self.forget(&id);
                self.take_out(&target, &id, old.as_deref(), &rename);
                self.forget(&id);
                Err(error.into())
            }
        }
    }

    /// Moves `staged` to `target`; a package there is moved aside first,
    /// or moved back if moving in fails. Answers where the package there
    /// waits, to be removed once the upload is done. While it waits, a
    /// marker ([`REPLACING_PREFIX`]) names it, so that the start puts it
    /// back if a crash leaves no package in its place.
    fn put_in(
        &self,
        staged: &Path,
        target: &Path,
        id: &str,
        there: bool,
        rename: &impl Fn(&Path, &Path) -> io::Result<()>,
    ) -> io::Result<Option<PathBuf>> {
        if !there {
            return rename(staged, target).map(|()| None);
        }
        let old = hidden_name(&self.folder, &format!("{OLD_PREFIX}{id}-"))?;
        let marker = self.folder.join(format!("{REPLACING_PREFIX}{id}"));
        atomic_file::write_atomic(&marker, file_name(&old).as_bytes())?;
        if let Err(error) = rename(target, &old) {
            self.replaced(id);
            return Err(error);
        }
        if let Err(error) = rename(staged, target) {
            match rename(&old, target) {
                Ok(()) => self.replaced(id),
                // The marker stays: the start puts it back.
                Err(back) => tracing::error!(
                    "cannot put the extension {id} back from {}: {back}",
                    old.display()
                ),
            }
            return Err(error);
        }
        Ok(Some(old))
    }

    /// The replace of the package `id` is over, whether or not its old
    /// folder could be removed: the start puts nothing back for it.
    fn replaced(&self, id: &str) {
        let marker = self.folder.join(format!("{REPLACING_PREFIX}{id}"));
        if let Err(error) = fs::remove_file(&marker)
            && error.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!("cannot remove {}: {error}", marker.display());
        }
    }

    /// Takes the package just moved in to `target` out again, when what
    /// the database keeps of it cannot follow: the package that was there
    /// (`old`, moved aside) goes back.
    fn take_out(
        &self,
        target: &Path,
        id: &str,
        old: Option<&Path>,
        rename: &impl Fn(&Path, &Path) -> io::Result<()>,
    ) {
        let out = hidden_name(&self.folder, &format!("{DELETED_PREFIX}{id}-"))
            .and_then(|out| rename(target, &out).map(|()| out));
        let out = match out {
            Ok(out) => out,
            Err(error) => {
                tracing::error!("cannot take the extension {id} out again: {error}");
                self.replaced(id);
                return;
            }
        };
        if let Some(old) = old {
            match rename(old, target) {
                Ok(()) => self.replaced(id),
                // The marker stays: the start puts it back.
                Err(error) => tracing::error!(
                    "cannot put the extension {id} back from {}: {error}",
                    old.display()
                ),
            }
        }
        remove_folder(&out);
    }

    /// The package `id` as a ZIP archive: its files in one folder named
    /// after it, in the order of their paths, with no times of their own, so
    /// the same package always gives the same archive. Works for packages
    /// with a problem too; links and hidden files are left out.
    ///
    /// A theme built into the program comes from there, under its id
    /// without [`BUILTIN_PREFIX`](super::BUILTIN_PREFIX) (in its manifest
    /// and as the folder), so that it imports as a theme of the user's own. The standard gives a
    /// template with every value of the base a theme can set, as `my-theme`.
    pub fn export(&self, id: &str) -> Result<Vec<u8>, ExtensionError> {
        if let Some(theme) = builtin_themes::builtin_theme(id) {
            return Ok(export_builtin(theme)?);
        }
        if id == STANDARD_THEME {
            return Ok(export_standard()?);
        }
        let path = self.package_folder(id)?;
        if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(ExtensionError::Unknown(id.to_owned()));
        }
        let mut files = Vec::new();
        plain_files(&path, "", &mut files)?;
        let mut opened = Vec::new();
        for (name, file) in files {
            opened.push((name, Box::new(File::open(file)?) as Box<dyn Read>));
        }
        Ok(zip_files(id, opened)?)
    }

    /// The id the package `id` is exported under ([`export`](Self::export)):
    /// its own, without [`BUILTIN_PREFIX`](super::BUILTIN_PREFIX) for a
    /// built-in theme, `my-theme` for the standard.
    pub fn export_name(id: &str) -> String {
        if id == STANDARD_THEME {
            TEMPLATE_ID.to_owned()
        } else if builtin_themes::is_builtin(id) {
            export_id(id)
        } else {
            id.to_owned()
        }
    }

    /// Deletes the package `id` with all its parts, with or without a
    /// problem: moved aside at once, then removed. What `db` keeps of it
    /// and of its parts ([`crate::extension_state`]) goes with it, in one
    /// step: if the package cannot be moved aside, the rows stay. Besides
    /// removing a part ([`remove_part`](Self::remove_part)), this is the
    /// only way a row is removed.
    /// The standard and themes built into the program are refused
    /// ([`ExtensionError::Builtin`]).
    pub fn delete(&self, id: &str, db: &Database) -> Result<(), ExtensionError> {
        Extensions::check_changeable(id)?;
        let _writing = write_lock();
        self.delete_held(id, db)
    }

    /// Deletes the package `id` as [`delete`](Self::delete) does, under
    /// the write lock the caller holds.
    pub(super) fn delete_held(&self, id: &str, db: &Database) -> Result<(), ExtensionError> {
        debug_assert!(holding_write_lock());
        let path = self.package_folder(id)?;
        let metadata = match path.symlink_metadata() {
            Ok(metadata) if metadata.is_dir() || metadata.is_symlink() => metadata,
            Ok(_) => return Err(ExtensionError::Unknown(id.to_owned())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(ExtensionError::Unknown(id.to_owned()));
            }
            Err(error) => return Err(error.into()),
        };
        let aside = db.atomically(|db| -> Result<Option<PathBuf>, ExtensionError> {
            db.forget_extension_state(id)?;
            self.forget(id);
            if metadata.is_symlink() {
                fs::remove_file(&path)?;
                return Ok(None);
            }
            let aside = hidden_name(&self.folder, &format!("{DELETED_PREFIX}{id}-"))?;
            let moved = atomic_file::rename(&path, &aside);
            self.forget(id);
            moved?;
            Ok(Some(aside))
        })?;
        if let Some(aside) = aside {
            remove_folder(&aside);
        }
        Ok(())
    }

    /// At the start: removes the hidden folders an import, a replace or a
    /// delete cut off by a crash left behind, once [`STALE_AFTER`] old.
    /// A package that a crash cut off while it was replaced, so that only
    /// its old folder is left, is put back first, as the marker of the
    /// replace names it; an old folder without one is never put back (its
    /// replace was over, and the package may have been deleted since).
    pub fn remove_left_behind(&self) -> LeftBehind {
        self.remove_left_behind_with(STALE_AFTER)
    }

    pub(super) fn remove_left_behind_with(&self, stale_after: Duration) -> LeftBehind {
        let _writing = write_lock();
        let mut left = LeftBehind::default();
        if let Ok(entries) = fs::read_dir(&self.folder) {
            let mut names: Vec<String> = entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with(REPLACING_PREFIX))
                .collect();
            names.sort();
            for name in names {
                let id = &name[REPLACING_PREFIX.len()..];
                if !is_folder_name(id) {
                    continue;
                }
                let marker = self.folder.join(&name);
                let old = fs::read_to_string(&marker).unwrap_or_default();
                let target = self.folder.join(id);
                if is_old_folder_of(&old, id)
                    && target.symlink_metadata().is_err()
                    && fs::rename(self.folder.join(&old), &target).is_ok()
                {
                    left.restored.push(id.to_owned());
                }
                self.replaced(id);
            }
        }
        left.removed = remove_left_behind(
            &self.folder,
            stale_after,
            |name| {
                [INCOMING_PREFIX, OLD_PREFIX, DELETED_PREFIX]
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
            },
            |_| false,
        );
        left
    }
}

/// Whether `name` is a folder a replace of the package `id` moved its old
/// package to: `.old-<id>-<random>`, with no `-` in the random part.
fn is_old_folder_of(name: &str, id: &str) -> bool {
    name.strip_prefix(OLD_PREFIX)
        .and_then(|rest| rest.rsplit_once('-'))
        .is_some_and(|(of, random)| {
            of == id && !random.is_empty() && random.chars().all(|c| c.is_ascii_alphanumeric())
        })
}

/// The last part of `path`, as text.
fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn too_much_unpacked() -> Invalid {
    Invalid::new(
        Reason::UnpackedTooLarge,
        format!(
            "unpacks to more than {} MiB",
            MAX_UNPACKED_BYTES / 1024 / 1024
        ),
    )
}

fn zip_to_io(error: zip::result::ZipError) -> io::Error {
    match error {
        zip::result::ZipError::Io(error) => error,
        error => io::Error::other(error),
    }
}

/// Removes a hidden folder, saying so in the log if it cannot.
fn remove_folder(path: &Path) {
    if let Err(error) = fs::remove_dir_all(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!("cannot remove {}: {error}", path.display());
    }
}

/// A file of an archive to import.
struct ArchiveEntry {
    index: usize,
    /// Its path in the package, a folder at the top of the archive taken
    /// off.
    path: String,
    /// The size the archive claims.
    size: u64,
}

/// The files of an archive, checked by the path rules, without the
/// leftovers of macOS and a folder at the top that holds all of them.
fn archive_entries<R: Read + Seek>(zip: &mut ZipArchive<R>) -> Result<Vec<ArchiveEntry>, Invalid> {
    let mut entries = Vec::new();
    for index in 0..zip.len() {
        let entry = zip.by_index(index).map_err(|error| {
            Invalid::new(Reason::NotAZip, format!("a broken ZIP archive: {error}"))
        })?;
        let name = entry
            .name()
            .map_err(|_| Invalid::new(Reason::BadPath, "an entry's name is unreadable"))?
            .into_owned();
        let trimmed = name.strip_suffix('/').unwrap_or(&name);
        if is_mac_leftover(trimmed) {
            continue;
        }
        check_path_parts(trimmed, false)?;
        if safe_path(entry.enclosed_name().as_deref(), entry.is_symlink()).is_none() {
            return Err(path_error(
                Reason::UnsafePath,
                trimmed,
                "is a link or leaves its folder",
            ));
        }
        if entry.is_dir() {
            continue;
        }
        if entries.len() >= MAX_FILES {
            return Err(Invalid::new(
                Reason::TooManyEntries,
                format!("more than {MAX_FILES} files"),
            ));
        }
        entries.push(ArchiveEntry {
            index,
            path: trimmed.to_owned(),
            size: entry.size(),
        });
    }
    // A zipped folder: all files in one folder at the top.
    let top = entries
        .first()
        .and_then(|entry| entry.path.split_once('/'))
        .map(|(top, _)| format!("{top}/"));
    if let Some(top) = top
        && entries.iter().all(|entry| entry.path.starts_with(&top))
    {
        for entry in &mut entries {
            entry.path = entry.path[top.len()..].to_owned();
        }
    }
    for entry in &entries {
        check_path(&entry.path)?;
    }
    check_unique(entries.iter().map(|entry| entry.path.as_str()))?;
    Ok(entries)
}

/// The content of entry `index`, at most `limit` bytes, counted as they
/// come out whatever the archive claims.
fn unpack<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    index: usize,
    path: &str,
    limit: u64,
) -> Result<Vec<u8>, Invalid> {
    let broken = |error: &dyn fmt::Display| {
        path_error(Reason::NotAZip, path, &format!("is broken: {error}"))
    };
    let entry = zip.by_index(index).map_err(|error| broken(&error))?;
    let mut bytes = Vec::new();
    entry
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| broken(&error))?;
    if bytes.len() as u64 > limit {
        return Err(path_error(
            Reason::FileTooLarge,
            path,
            &format!("is larger than {limit} bytes"),
        ));
    }
    Ok(bytes)
}
