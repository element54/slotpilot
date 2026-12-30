//! A backup of the whole data folder in one ZIP file, and restoring one.
//!
//! A backup holds `manifest.json` ([`Manifest`]), a consistent copy of the
//! database (`slotpilot.db`, written with `VACUUM INTO` while the service
//! runs), the track and race profiles (`tracks/`, `races/`), the driver
//! photos (`photos/`), the winner melodies (`melodies/`), the extension
//! packages (`extensions/`) and the speech voices (`voices/`). Caches, such
//! as the speech cache, earlier backups (`backups/`) and hidden files and
//! folders are left out, among them the folders the service works in under
//! `extensions/` (`.incoming-…`, `.old-…`, `.deleted-…`). The built-in
//! themes come with the program and are not in the data folder. A backup
//! may leave out the voices ([`Content`]); its manifest then says so, and
//! restoring it keeps the voices there are.
//!
//! Folders added to backups later (`melodies/`, `extensions/`) kept the
//! format version: an older backup without one restores, and the folder is
//! then removed; an older SlotPilot refuses a newer backup that has one as
//! an unexpected entry.
//!
//! Restoring happens in two steps. [`stage_restore`] unpacks an archive
//! into a hidden folder in the data folder and checks it (manifest, format
//! version, the database is whole (`PRAGMA quick_check`), opens and is
//! brought up to date, at least one
//! usable track and race profile) without touching anything else.
//! [`StagedRestore::apply`] then swaps everything in by renaming, which is
//! quick and undone if it fails half-way. Whoever holds the database open
//! must close it before `apply` and open it again afterwards.
//!
//! A crash may cut either step off. While `apply` swaps, a marker in the
//! data folder ([`APPLYING_FILE`]) names the folders and what is swapped;
//! [`recover_restore`], called at the start before the database is
//! opened, completes such a restore (everything it needs was checked
//! before the first swap) and removes the hidden folders of restores and
//! backups that a crash left behind.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::db::{self, Database, DbError};
use crate::extensions::EXTENSIONS_FOLDER;
use crate::melodies::MELODIES_FOLDER;
use crate::photos::PHOTOS_FOLDER;
use crate::profile_dir::{ProfileDir, RACES, TRACKS};
use crate::zip_paths::safe_path;

/// The `format` of a backup's manifest.
pub const BACKUP_FORMAT: &str = "slotpilot.backup";
/// The version of the backup format this SlotPilot writes and reads.
pub const BACKUP_VERSION: u32 = 1;
/// The manifest's file name in the archive.
pub const MANIFEST_FILE: &str = "manifest.json";
/// The folder of the speech voices in the data folder.
pub const VOICES_FOLDER: &str = "voices";
/// The folder in the data folder where the service keeps backups it makes
/// by itself, e.g. before a restore. Never part of a backup.
pub const BACKUPS_FOLDER: &str = "backups";

/// The folders of the data folder that a backup holds, completely.
const FOLDERS: [&str; 6] = [
    TRACKS,
    RACES,
    PHOTOS_FOLDER,
    MELODIES_FOLDER,
    EXTENSIONS_FOLDER,
    VOICES_FOLDER,
];

/// The marker of a restore being applied: [`Applying`], in the data folder.
pub const APPLYING_FILE: &str = ".restoring.json";

/// How the hidden folders of restores and backups begin; so does a backup
/// written into [`BACKUPS_FOLDER`] until it has its name.
const RESTORE_PREFIX: &str = ".restore-";
const OLD_PREFIX: &str = ".restore-old-";
pub const BACKUP_PREFIX: &str = ".backup-";

/// How old a hidden folder of a restore or backup must be to go at the
/// start: one that new may still be in use, by a service still ending.
pub const STALE_AFTER: Duration = Duration::from_secs(10 * 60);

/// Files the database may leave next to itself. A restore moves them out
/// of the way with the old database, so they never meet the new one.
const DB_SIDE_FILES: [&str; 3] = ["-journal", "-wal", "-shm"];

/// What a backup says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Always [`BACKUP_FORMAT`].
    pub format: String,
    /// The backup format's version, [`BACKUP_VERSION`] when written.
    pub version: u32,
    /// The SlotPilot version that wrote the backup.
    pub app_version: String,
    /// When the backup was made, in UTC, e.g. `2026-12-06T18:30:00Z`.
    pub created_at: String,
    /// Whether the backup holds the speech voices; written only when it
    /// does not, so backups with voices stay as before.
    #[serde(default = "holds_voices", skip_serializing_if = "is_true")]
    pub voices: bool,
}

fn holds_voices() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// What a backup holds besides the database, the profiles and the photos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Content {
    /// The speech voices, which may be large.
    pub voices: bool,
}

impl Default for Content {
    fn default() -> Self {
        Content { voices: true }
    }
}

/// How much an archive to restore may hold: a guard against archives that
/// unpack to far more than they look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The most entries (files and folders).
    pub max_entries: usize,
    /// The most bytes of all files together, unpacked.
    pub max_total_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_entries: 20_000,
            // Voices are some 60 MB each; this leaves room for many.
            max_total_bytes: 4 * 1024 * 1024 * 1024,
        }
    }
}

/// Why a backup could not be made or restored.
#[derive(Debug)]
pub enum BackupError {
    /// The file is not a ZIP archive, or a broken one.
    NotAZip(String),
    /// The archive has no readable `manifest.json`.
    NoManifest,
    /// The manifest names another format: not a SlotPilot backup.
    WrongFormat(String),
    /// A backup format version this SlotPilot does not know.
    UnsupportedVersion(u32),
    /// The archive unpacks to more than [`Limits`] allows.
    TooLarge,
    /// An entry whose path leaves the data folder, is absolute or a link.
    UnsafePath(String),
    /// An entry that does not belong in a backup.
    UnexpectedEntry(String),
    /// The archive has no database.
    NoDatabase,
    /// The database cannot be opened or brought up to date, e.g. because a
    /// newer SlotPilot wrote it.
    Database(DbError),
    /// No usable track or no usable race profile.
    NoProfiles,
    Io(io::Error),
}

impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BackupError::NotAZip(error) => write!(f, "not a ZIP archive: {error}"),
            BackupError::NoManifest => write!(f, "the archive has no {MANIFEST_FILE}"),
            BackupError::WrongFormat(format) => {
                write!(f, "not a SlotPilot backup (format {format:?})")
            }
            BackupError::UnsupportedVersion(version) => {
                write!(f, "backup format version {version} is not supported")
            }
            BackupError::TooLarge => write!(f, "the archive unpacks to more than allowed"),
            BackupError::UnsafePath(name) => write!(f, "unsafe path in the archive: {name}"),
            BackupError::UnexpectedEntry(name) => {
                write!(f, "unexpected entry in the archive: {name}")
            }
            BackupError::NoDatabase => write!(f, "the archive has no database"),
            BackupError::Database(error) => write!(f, "the database in the archive: {error}"),
            BackupError::NoProfiles => write!(
                f,
                "the archive has no usable track profile or no usable race profile"
            ),
            BackupError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for BackupError {}

impl From<io::Error> for BackupError {
    fn from(error: io::Error) -> Self {
        BackupError::Io(error)
    }
}

impl From<zip::result::ZipError> for BackupError {
    fn from(error: zip::result::ZipError) -> Self {
        match error {
            zip::result::ZipError::Io(error) => BackupError::Io(error),
            error => BackupError::NotAZip(error.to_string()),
        }
    }
}

impl Database {
    /// Writes a consistent copy of the database to `path`, which must not
    /// exist yet, while the database stays open.
    pub fn copy_to(&self, path: &Path) -> Result<(), DbError> {
        let path = path
            .to_str()
            .ok_or_else(|| DbError::Sqlite(rusqlite::Error::InvalidPath(path.to_path_buf())))?;
        self.conn().execute("VACUUM INTO ?1", [path])?;
        Ok(())
    }
}

/// Writes a backup of the data folder `data_dir`, whose database is open as
/// `db`, to `out`. `created_at` goes into the manifest.
pub fn write_backup<W: Write + Seek>(
    data_dir: &Path,
    db: &Database,
    app_version: &str,
    created_at: &str,
    out: W,
) -> Result<W, BackupError> {
    let copy = DatabaseCopy::take(data_dir, db)?;
    write_backup_of(
        data_dir,
        &copy,
        Content::default(),
        app_version,
        created_at,
        out,
    )
}

/// A consistent copy of the database, taken for a backup, so the database
/// itself is free again while the rest is packed. Removed when dropped.
#[derive(Debug)]
pub struct DatabaseCopy {
    scratch: TempDir,
}

impl DatabaseCopy {
    /// Copies the database `db` of the data folder `data_dir` into a hidden
    /// folder there.
    pub fn take(data_dir: &Path, db: &Database) -> Result<Self, BackupError> {
        let scratch = tempfile::Builder::new()
            .prefix(".backup-")
            .tempdir_in(data_dir)?;
        db.copy_to(&scratch.path().join(db::FILE_NAME))
            .map_err(BackupError::Database)?;
        Ok(DatabaseCopy { scratch })
    }

    fn path(&self) -> PathBuf {
        self.scratch.path().join(db::FILE_NAME)
    }
}

/// Writes a backup of the data folder `data_dir` with the database `copy`
/// and what `content` asks for to `out`.
pub fn write_backup_of<W: Write + Seek>(
    data_dir: &Path,
    copy: &DatabaseCopy,
    content: Content,
    app_version: &str,
    created_at: &str,
    out: W,
) -> Result<W, BackupError> {
    let mut zip = ZipWriter::new(out);
    let manifest = Manifest {
        format: BACKUP_FORMAT.to_owned(),
        version: BACKUP_VERSION,
        app_version: app_version.to_owned(),
        created_at: created_at.to_owned(),
        voices: content.voices,
    };
    zip.start_file(MANIFEST_FILE, options(MANIFEST_FILE, 0))?;
    zip.write_all(
        serde_json::to_string_pretty(&manifest)
            .expect("the manifest serializes")
            .as_bytes(),
    )?;
    add_file(&mut zip, &copy.path(), db::FILE_NAME)?;
    for folder in FOLDERS {
        if folder == VOICES_FOLDER && !content.voices {
            continue;
        }
        add_folder(&mut zip, &data_dir.join(folder), folder)?;
    }
    Ok(zip.finish()?)
}

/// How a file is packed: images and voice models hardly shrink, so they
/// are stored as they are, which is much quicker on a Raspberry Pi.
pub(crate) fn options(name: &str, size: u64) -> SimpleFileOptions {
    let packed = [".jpg", ".png", ".webp", ".onnx"];
    let method = if packed.iter().any(|ext| name.ends_with(ext)) {
        CompressionMethod::Stored
    } else {
        CompressionMethod::Deflated
    };
    SimpleFileOptions::default()
        .compression_method(method)
        .large_file(size >= u64::from(u32::MAX))
}

fn add_file<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    path: &Path,
    name: &str,
) -> Result<(), BackupError> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    zip.start_file(name, options(name, size))?;
    io::copy(&mut file, zip)?;
    Ok(())
}

/// Adds the files in `folder` and its subfolders as `<name>/…`. Hidden
/// files and folders (half-written files are, and so are the folders the
/// service works in under `extensions/`) and links to folders are left out.
fn add_folder<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    folder: &Path,
    name: &str,
) -> Result<(), BackupError> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let mut entries = entries.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let Some(file_name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if file_name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let entry_name = format!("{name}/{file_name}");
        let kind = entry.file_type()?;
        if kind.is_dir() {
            add_folder(zip, &path, &entry_name)?;
        } else if path.is_file() {
            add_file(zip, &path, &entry_name)?;
        }
    }
    Ok(())
}

/// An archive unpacked and checked, ready to replace the data folder's
/// contents. Dropping it without [`apply`](Self::apply) removes it.
#[derive(Debug)]
pub struct StagedRestore {
    dir: TempDir,
    pub manifest: Manifest,
}

/// Unpacks the backup `archive` into a hidden folder in `data_dir` and
/// checks it, changing nothing else. The database is brought up to date,
/// its journal cleared (a run under way when the backup was made is not
/// offered to continue), and the firmware update kept in it forgotten (it
/// is not taken up again).
pub fn stage_restore<R: Read + Seek>(
    data_dir: &Path,
    archive: R,
    limits: &Limits,
) -> Result<StagedRestore, BackupError> {
    let mut zip = ZipArchive::new(archive)?;
    if zip.len() > limits.max_entries {
        return Err(BackupError::TooLarge);
    }
    let manifest = read_manifest(&mut zip)?;
    fs::create_dir_all(data_dir)?;
    let dir = tempfile::Builder::new()
        .prefix(".restore-")
        .tempdir_in(data_dir)?;
    let mut left = limits.max_total_bytes;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let shown = entry
            .name()
            .map_or_else(|_| "?".to_owned(), |n| n.into_owned());
        let path = safe_path(entry.enclosed_name().as_deref(), entry.is_symlink())
            .ok_or_else(|| BackupError::UnsafePath(shown.clone()))?;
        check_place(&path, entry.is_dir(), &shown)?;
        let target = dir.path().join(&path);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if entry.size() > left {
            return Err(BackupError::TooLarge);
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = File::create(&target)?;
        // The size in the archive may lie: count what really comes out.
        let written = io::copy(&mut (&mut entry).take(left + 1), &mut file)?;
        if written > left {
            return Err(BackupError::TooLarge);
        }
        // On the disk before the restore removes what it replaces.
        file.sync_all()?;
        left -= written;
    }
    crate::atomic_file::sync_tree(dir.path())?;

    let db_path = dir.path().join(db::FILE_NAME);
    if !db_path.is_file() {
        return Err(BackupError::NoDatabase);
    }
    // A database damaged past its first page still opens: checked first.
    db::quick_check(&db_path).map_err(BackupError::Database)?;
    let mut db = Database::open(&db_path).map_err(BackupError::Database)?;
    db.clear_journal().map_err(BackupError::Database)?;
    db.forget_firmware_update().map_err(BackupError::Database)?;
    drop(db);
    fs::remove_file(dir.path().join(MANIFEST_FILE))?;
    let profiles = ProfileDir::new(dir.path()).load();
    if profiles.tracks.is_empty() || profiles.races.is_empty() {
        return Err(BackupError::NoProfiles);
    }
    Ok(StagedRestore { dir, manifest })
}

fn read_manifest<R: Read + Seek>(zip: &mut ZipArchive<R>) -> Result<Manifest, BackupError> {
    let mut text = String::new();
    {
        let entry = match zip.by_name(MANIFEST_FILE) {
            Ok(entry) => entry,
            Err(zip::result::ZipError::FileNotFound) => return Err(BackupError::NoManifest),
            Err(error) => return Err(error.into()),
        };
        entry
            .take(64 * 1024)
            .read_to_string(&mut text)
            .map_err(|_| BackupError::NoManifest)?;
    }
    // Check the format before the rest, so a newer backup is told apart
    // from a broken one.
    #[derive(Deserialize)]
    struct Header {
        format: String,
        version: u32,
    }
    let header: Header = serde_json::from_str(&text).map_err(|_| BackupError::NoManifest)?;
    if header.format != BACKUP_FORMAT {
        return Err(BackupError::WrongFormat(header.format));
    }
    if header.version != BACKUP_VERSION {
        return Err(BackupError::UnsupportedVersion(header.version));
    }
    serde_json::from_str(&text).map_err(|_| BackupError::NoManifest)
}

/// Checks that an entry belongs in a backup: the manifest or the database
/// at the top, anything else in one of the backed-up folders.
fn check_place(path: &Path, is_dir: bool, shown: &str) -> Result<(), BackupError> {
    let mut components = path.components();
    let first = components
        .next()
        .and_then(|component| component.as_os_str().to_str())
        .unwrap_or_default();
    let nested = components.next().is_some();
    let allowed = if FOLDERS.contains(&first) {
        nested || is_dir
    } else {
        (first == MANIFEST_FILE || first == db::FILE_NAME) && !nested && !is_dir
    };
    if allowed {
        Ok(())
    } else {
        Err(BackupError::UnexpectedEntry(shown.to_owned()))
    }
}

impl StagedRestore {
    /// Replaces the database, the profiles, the photos, the melodies, the
    /// extensions and the voices in `data_dir` with those of the backup;
    /// what the backup lacks is removed, but the voices stay if the backup
    /// left them out.
    /// Everything is moved in by renaming; if one step fails, the steps
    /// before it are undone. The database must not be open.
    pub fn apply(self, data_dir: &Path) -> Result<(), BackupError> {
        self.apply_then(data_dir, || Ok(()))
    }

    /// Like [`apply`](Self::apply), and then `open` (the database, say)
    /// while what was replaced is still kept: if it fails, every step is
    /// undone as if one had failed, so the data from before is back.
    pub fn apply_then<T>(
        self,
        data_dir: &Path,
        open: impl FnOnce() -> Result<T, BackupError>,
    ) -> Result<T, BackupError> {
        self.apply_with(data_dir, |from, to| fs::rename(from, to), open)
    }

    fn apply_with<T>(
        self,
        data_dir: &Path,
        mut rename: impl FnMut(&Path, &Path) -> io::Result<()>,
        open: impl FnOnce() -> Result<T, BackupError>,
    ) -> Result<T, BackupError> {
        // Removed by hand from here on: after a crash they are what the
        // next start needs.
        let staged = self.dir.keep();
        let old = match tempfile::Builder::new()
            .prefix(OLD_PREFIX)
            .tempdir_in(data_dir)
        {
            Ok(old) => old.keep(),
            Err(error) => {
                remove_folder(&staged);
                return Err(error.into());
            }
        };
        let mut names: Vec<String> = vec![db::FILE_NAME.to_owned()];
        let voices = self.manifest.voices;
        names.extend(
            FOLDERS
                .iter()
                .filter(|folder| voices || **folder != VOICES_FOLDER)
                .map(|folder| (*folder).to_owned()),
        );
        names.extend(
            DB_SIDE_FILES
                .iter()
                .map(|suffix| format!("{}{suffix}", db::FILE_NAME)),
        );
        let applying = Applying {
            staged: file_name(&staged),
            old: file_name(&old),
            staged_has: names
                .iter()
                .filter(|name| staged.join(name).symlink_metadata().is_ok())
                .cloned()
                .collect(),
            names: names.clone(),
        };
        let marker = data_dir.join(APPLYING_FILE);
        let json = serde_json::to_vec_pretty(&applying).expect("the marker serializes");
        if let Err(error) = crate::write_atomic(&marker, &json) {
            remove_folder(&old);
            remove_folder(&staged);
            return Err(error.into());
        }
        let mut done: Vec<Step> = Vec::new();
        let result = names.iter().try_for_each(|name| {
            let live = data_dir.join(name);
            if live.symlink_metadata().is_ok() {
                rename(&live, &old.join(name))?;
                done.push(Step::MovedOut(name.clone()));
            }
            let waiting = staged.join(name);
            if waiting.exists() {
                rename(&waiting, &live)?;
                done.push(Step::MovedIn(name.clone()));
            }
            Ok::<_, io::Error>(())
        });
        let result = result.map_err(BackupError::from).and_then(|()| open());
        let opened = match result {
            Ok(opened) => opened,
            Err(error) => {
                let mut undone_all = true;
                for step in done.iter().rev() {
                    let undone = match step {
                        Step::MovedIn(name) => fs::rename(data_dir.join(name), staged.join(name)),
                        Step::MovedOut(name) => fs::rename(old.join(name), data_dir.join(name)),
                    };
                    if let Err(undo) = undone {
                        undone_all = false;
                        tracing::error!("cannot undo a step of the restore ({step:?}): {undo}");
                    }
                }
                // Else the marker stays, and the next start completes it.
                if undone_all && fs::remove_file(&marker).is_ok() {
                    remove_folder(&old);
                    remove_folder(&staged);
                }
                return Err(error);
            }
        };
        // The names moved in are on the disk before the marker and the
        // old files go.
        crate::atomic_file::sync_folder(data_dir);
        // Done: from here the next start has nothing to complete.
        fs::remove_file(&marker)?;
        remove_folder(&old);
        remove_folder(&staged);
        Ok(opened)
    }
}

/// What a restore being applied swaps, written before the first swap.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Applying {
    /// The folder in the data folder with the checked backup.
    staged: String,
    /// The folder in the data folder that takes what is replaced.
    old: String,
    /// What is swapped, in order.
    names: Vec<String>,
    /// Those of `names` the backup has.
    staged_has: Vec<String>,
}

impl Applying {
    /// Whether the marker names only what a restore swaps, and its own
    /// folders in the data folder.
    fn is_sound(&self) -> bool {
        let swapped = |name: &String| {
            name == db::FILE_NAME
                || FOLDERS.contains(&name.as_str())
                || DB_SIDE_FILES
                    .iter()
                    .any(|suffix| *name == format!("{}{suffix}", db::FILE_NAME))
        };
        let own =
            |folder: &str| folder.starts_with(RESTORE_PREFIX) && !folder.contains(['/', '\\']);
        own(&self.staged)
            && own(&self.old)
            && self.names.iter().all(swapped)
            && self.staged_has.iter().all(|name| self.names.contains(name))
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Removes a folder of a restore, saying so in the log if it cannot.
fn remove_folder(path: &Path) {
    if let Err(error) = fs::remove_dir_all(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!("cannot remove {}: {error}", path.display());
    }
}

/// What [`recover_restore`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Recovered {
    /// A restore cut off by a crash was completed.
    pub completed: bool,
    /// The hidden folders removed.
    pub removed: Vec<String>,
}

/// At the start, before the database is opened and while no backup or
/// restore can run: completes a restore that a crash cut off while it was
/// applied, and removes the hidden folders of restores and backups left
/// behind ([`STALE_AFTER`]). Fails only if a restore cut off cannot be
/// completed: the data folder may then hold a mix of old and new.
pub fn recover_restore(data_dir: &Path) -> io::Result<Recovered> {
    recover_restore_with(data_dir, STALE_AFTER)
}

fn recover_restore_with(data_dir: &Path, stale_after: Duration) -> io::Result<Recovered> {
    let mut recovered = Recovered::default();
    let marker = data_dir.join(APPLYING_FILE);
    let mut own = Vec::new();
    match fs::read(&marker) {
        Ok(bytes) => {
            let applying: Applying = serde_json::from_slice(&bytes)
                .ok()
                .filter(Applying::is_sound)
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("{} cannot be read", marker.display()),
                    )
                })?;
            complete(data_dir, &applying)?;
            fs::remove_file(&marker)?;
            recovered.completed = true;
            own = vec![applying.staged, applying.old];
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    recovered.removed = remove_left_behind(
        data_dir,
        stale_after,
        |name| name.starts_with(RESTORE_PREFIX) || name.starts_with(BACKUP_PREFIX),
        |name| own.iter().any(|own| own == name),
    );
    Ok(recovered)
}

/// Removes the folders in `dir` that `left_behind` names and that are at
/// least `stale_after` old (younger ones may still be in use), or that
/// `now` names whatever their age; returns their names, sorted. What
/// cannot be removed only takes room: said in the log, not fatal.
pub(crate) fn remove_left_behind(
    dir: &Path,
    stale_after: Duration,
    left_behind: impl Fn(&str) -> bool,
    now: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut removed = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                tracing::warn!("cannot look into {}: {error}", dir.display());
            }
            return removed;
        }
    };
    let time = SystemTime::now();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !left_behind(&name) {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_dir() {
            continue;
        }
        let stale = metadata
            .modified()
            .ok()
            .and_then(|modified| time.duration_since(modified).ok())
            .is_some_and(|age| age >= stale_after);
        if stale || now(&name) {
            match fs::remove_dir_all(entry.path()) {
                Ok(()) => removed.push(name),
                Err(error) => tracing::warn!("cannot remove {}: {error}", entry.path().display()),
            }
        }
    }
    removed.sort();
    removed
}

/// Does the swaps of `applying` that a crash left undone, in order. Each
/// name was moved out to the old folder, if it was there, and then the
/// backup's moved in, if it had one; one the backup had that is no longer
/// in its folder was moved in already.
fn complete(data_dir: &Path, applying: &Applying) -> io::Result<()> {
    let staged = data_dir.join(&applying.staged);
    let old = data_dir.join(&applying.old);
    fs::create_dir_all(&old)?;
    for name in &applying.names {
        let has = applying.staged_has.contains(name);
        let waiting = staged.join(name);
        if has && waiting.symlink_metadata().is_err() {
            continue;
        }
        let live = data_dir.join(name);
        if live.symlink_metadata().is_ok() {
            fs::rename(&live, old.join(name))?;
        }
        if has {
            fs::rename(&waiting, &live)?;
        }
    }
    Ok(())
}

#[derive(Debug)]
enum Step {
    MovedOut(String),
    MovedIn(String),
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::drivers::DriverInput;

    fn input(name: &str, short: &str) -> DriverInput {
        DriverInput::named(name, short)
    }

    /// A data folder with default profiles, a database with one driver, a
    /// photo, a melody, an extension, a voice and a speech cache.
    fn data_folder(driver: &str) -> (TempDir, Database) {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        ProfileDir::new(dir).create_defaults().unwrap();
        let db = Database::open(&dir.join(db::FILE_NAME)).unwrap();
        db.create_driver(&input(driver, "ABC")).unwrap();
        fs::create_dir_all(dir.join("photos")).unwrap();
        fs::write(dir.join("photos/1.png"), crate::photos::tests::png()).unwrap();
        fs::write(
            dir.join("tracks/standard.logo.png"),
            crate::photos::tests::png(),
        )
        .unwrap();
        fs::create_dir_all(dir.join("photos/cars")).unwrap();
        fs::write(dir.join("photos/cars/1.svg"), b"<svg/>").unwrap();
        fs::create_dir_all(dir.join("melodies/teams")).unwrap();
        fs::write(dir.join("melodies/1.mp3"), crate::melodies::tests::MP3).unwrap();
        fs::write(
            dir.join("melodies/teams/1.ogg"),
            crate::melodies::tests::OGG,
        )
        .unwrap();
        fs::create_dir_all(dir.join("extensions/blue/images")).unwrap();
        fs::write(dir.join("extensions/blue/extension.json"), b"{}").unwrap();
        fs::write(
            dir.join("extensions/blue/images/back.png"),
            crate::photos::tests::png(),
        )
        .unwrap();
        fs::create_dir_all(dir.join("voices/de")).unwrap();
        fs::write(dir.join("voices/de/thorsten.onnx"), b"model").unwrap();
        fs::write(dir.join("voices/de/thorsten.onnx.json"), b"{}").unwrap();
        fs::create_dir_all(dir.join("speech-cache")).unwrap();
        fs::write(dir.join("speech-cache/x.wav"), b"wav").unwrap();
        (folder, db)
    }

    fn backup_of(dir: &Path, db: &Database) -> Vec<u8> {
        write_backup(
            dir,
            db,
            "1.2.3",
            "2026-12-06T18:30:00Z",
            Cursor::new(Vec::new()),
        )
        .unwrap()
        .into_inner()
    }

    fn names(zip: &[u8]) -> Vec<String> {
        let archive = ZipArchive::new(Cursor::new(zip)).unwrap();
        let mut names: Vec<String> = archive
            .file_names()
            .map(|n| n.unwrap().into_owned())
            .collect();
        names.sort();
        names
    }

    /// An archive with the given entries, written as they are.
    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn manifest_json(format: &str, version: u32) -> Vec<u8> {
        format!(
            r#"{{"format": "{format}", "version": {version}, "app_version": "1.0.0", "created_at": "2026-01-01T00:00:00Z"}}"#
        )
        .into_bytes()
    }

    fn stage(dir: &Path, zip: &[u8]) -> Result<StagedRestore, BackupError> {
        stage_restore(dir, Cursor::new(zip), &Limits::default())
    }

    #[test]
    fn a_backup_holds_the_manifest_database_profiles_photos_and_voices() {
        let (folder, db) = data_folder("Anna");
        let zip = backup_of(folder.path(), &db);
        let names = names(&zip);
        assert!(names.contains(&"manifest.json".to_owned()), "{names:?}");
        assert!(names.contains(&"slotpilot.db".to_owned()));
        assert!(
            names
                .iter()
                .any(|n| n.starts_with("tracks/") && n.ends_with(".json"))
        );
        assert!(
            names
                .iter()
                .any(|n| n.starts_with("races/") && n.ends_with(".json"))
        );
        assert!(names.contains(&"photos/1.png".to_owned()));
        assert!(names.contains(&"photos/cars/1.svg".to_owned()));
        assert!(names.contains(&"tracks/standard.logo.png".to_owned()));
        assert!(names.contains(&"melodies/1.mp3".to_owned()));
        assert!(names.contains(&"melodies/teams/1.ogg".to_owned()));
        assert!(names.contains(&"extensions/blue/extension.json".to_owned()));
        assert!(names.contains(&"extensions/blue/images/back.png".to_owned()));
        assert!(names.contains(&"voices/de/thorsten.onnx".to_owned()));
        assert!(names.contains(&"voices/de/thorsten.onnx.json".to_owned()));
        assert!(!names.iter().any(|n| n.starts_with("speech-cache")));
    }

    #[test]
    fn the_manifest_names_format_version_app_and_time() {
        let (folder, db) = data_folder("Anna");
        let zip = backup_of(folder.path(), &db);
        let manifest = read_manifest(&mut ZipArchive::new(Cursor::new(zip)).unwrap()).unwrap();
        assert_eq!(
            manifest,
            Manifest {
                format: "slotpilot.backup".to_owned(),
                version: 1,
                app_version: "1.2.3".to_owned(),
                created_at: "2026-12-06T18:30:00Z".to_owned(),
                voices: true,
            }
        );
    }

    fn backup_without_voices(dir: &Path, db: &Database) -> Vec<u8> {
        let copy = DatabaseCopy::take(dir, db).unwrap();
        write_backup_of(
            dir,
            &copy,
            Content { voices: false },
            "1.2.3",
            "2026-12-06T18:30:00Z",
            Cursor::new(Vec::new()),
        )
        .unwrap()
        .into_inner()
    }

    #[test]
    fn a_backup_without_voices_leaves_them_out_and_says_so() {
        let (folder, db) = data_folder("Anna");
        let zip = backup_without_voices(folder.path(), &db);
        let names = names(&zip);
        assert!(!names.iter().any(|n| n.starts_with("voices")), "{names:?}");
        assert!(names.contains(&"photos/1.png".to_owned()));
        let manifest = read_manifest(&mut ZipArchive::new(Cursor::new(zip)).unwrap()).unwrap();
        assert!(!manifest.voices);
    }

    #[test]
    fn restoring_a_backup_without_voices_keeps_the_voices_there() {
        let (source, db) = data_folder("Anna");
        let zip = backup_without_voices(source.path(), &db);
        let (target, target_db) = data_folder("Bert");
        drop(target_db);
        fs::write(target.path().join("voices/de/own.onnx"), b"own").unwrap();
        stage(target.path(), &zip)
            .unwrap()
            .apply(target.path())
            .unwrap();
        assert_eq!(
            fs::read(target.path().join("voices/de/own.onnx")).unwrap(),
            b"own"
        );
        let db = Database::open(&target.path().join(db::FILE_NAME)).unwrap();
        let drivers: Vec<_> = db
            .drivers()
            .unwrap()
            .into_iter()
            .map(|d| d.name.full())
            .collect();
        assert_eq!(drivers, ["Anna"]);
    }

    #[test]
    fn a_backup_of_before_the_choice_of_voices_holds_them() {
        let text = manifest_json(BACKUP_FORMAT, 1);
        let zip = zip_of(&[("manifest.json", &text)]);
        let manifest = read_manifest(&mut ZipArchive::new(Cursor::new(zip)).unwrap()).unwrap();
        assert!(manifest.voices);
    }

    #[test]
    fn half_written_files_and_earlier_backups_are_left_out() {
        let (folder, db) = data_folder("Anna");
        fs::write(folder.path().join("photos/.photo-x"), b"half").unwrap();
        fs::create_dir_all(folder.path().join(BACKUPS_FOLDER)).unwrap();
        fs::write(folder.path().join("backups/old.zip"), b"zip").unwrap();
        let names = names(&backup_of(folder.path(), &db));
        assert!(
            !names
                .iter()
                .any(|n| n.contains(".photo-") || n.starts_with("backups"))
        );
    }

    #[test]
    fn the_working_folders_of_the_extensions_are_left_out() {
        let (folder, db) = data_folder("Anna");
        for working in [".incoming-x", ".old-blue-x", ".deleted-red-x"] {
            let dir = folder.path().join(EXTENSIONS_FOLDER).join(working);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("extension.json"), b"{}").unwrap();
        }
        let names = names(&backup_of(folder.path(), &db));
        assert!(names.contains(&"extensions/blue/extension.json".to_owned()));
        assert!(
            !names.iter().any(|n| n.starts_with("extensions/.")),
            "{names:?}"
        );
    }

    #[test]
    fn the_logs_and_the_choices_of_the_tray_stay_on_their_machine() {
        let (source, db) = data_folder("Anna");
        let (target, target_db) = data_folder("Bert");
        for folder in [source.path(), target.path()] {
            fs::create_dir_all(folder.join("tray")).unwrap();
            fs::create_dir_all(folder.join("logs")).unwrap();
        }
        fs::write(source.path().join("tray/settings.json"), b"theirs").unwrap();
        fs::write(source.path().join("logs/slotpilot.log"), b"theirs").unwrap();
        fs::write(target.path().join("tray/settings.json"), b"own").unwrap();
        let zip = backup_of(source.path(), &db);
        let names = names(&zip);
        assert!(
            !names
                .iter()
                .any(|n| n.starts_with("tray") || n.starts_with("logs")),
            "{names:?}"
        );
        drop(target_db);
        let staged = stage(target.path(), &zip).unwrap();
        staged.apply(target.path()).unwrap();
        let kept = fs::read(target.path().join("tray/settings.json")).unwrap();
        assert_eq!(kept, b"own");
    }

    #[test]
    fn a_backup_restores_into_another_data_folder() {
        let (source, db) = data_folder("Anna");
        let zip = backup_of(source.path(), &db);
        let (target, target_db) = data_folder("Bert");
        drop(target_db);
        fs::remove_file(target.path().join("tracks/standard.logo.png")).unwrap();
        fs::remove_dir_all(target.path().join("melodies")).unwrap();
        fs::create_dir_all(target.path().join("extensions/red")).unwrap();
        fs::write(target.path().join("extensions/red/extension.json"), b"{}").unwrap();
        fs::write(
            target.path().join("photos/9.png"),
            crate::photos::tests::png(),
        )
        .unwrap();

        let staged = stage(target.path(), &zip).unwrap();
        assert_eq!(staged.manifest.app_version, "1.2.3");
        staged.apply(target.path()).unwrap();

        let db = Database::open(&target.path().join(db::FILE_NAME)).unwrap();
        let drivers: Vec<_> = db
            .drivers()
            .unwrap()
            .into_iter()
            .map(|d| d.name.full())
            .collect();
        assert_eq!(drivers, ["Anna"]);
        assert!(target.path().join("photos/1.png").is_file());
        assert!(target.path().join("photos/cars/1.svg").is_file());
        assert!(target.path().join("tracks/standard.logo.png").is_file());
        assert!(target.path().join("melodies/1.mp3").is_file());
        assert!(target.path().join("melodies/teams/1.ogg").is_file());
        assert!(
            target
                .path()
                .join("extensions/blue/extension.json")
                .is_file()
        );
        assert!(
            target
                .path()
                .join("extensions/blue/images/back.png")
                .is_file()
        );
        assert!(
            !target.path().join("photos/9.png").exists(),
            "replaced completely"
        );
        assert!(
            !target.path().join("extensions/red").exists(),
            "replaced completely"
        );
        assert!(target.path().join("voices/de/thorsten.onnx").is_file());
        let left: Vec<_> = fs::read_dir(target.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with('.'))
            .collect();
        assert!(left.is_empty(), "no staging folders left: {left:?}");
    }

    #[test]
    fn api_tokens_are_those_of_the_backup_after_a_restore() {
        let (source, mut db) = data_folder("Anna");
        fn token<'a>(name: &'a str, hash: &'a str) -> crate::NewApiToken<'a> {
            crate::NewApiToken {
                name,
                role: crate::Role::RaceControl,
                secret_hash: hash,
                created_at: 100,
                created_by: "Anna",
                expires_at: None,
            }
        }
        db.create_api_token(&token("Board", "kept")).unwrap();
        let zip = backup_of(source.path(), &db);
        let (target, mut target_db) = data_folder("Bert");
        target_db
            .create_api_token(&token("Later", "made-after"))
            .unwrap();
        drop(target_db);
        stage(target.path(), &zip)
            .unwrap()
            .apply(target.path())
            .unwrap();
        let db = Database::open(&target.path().join(db::FILE_NAME)).unwrap();
        assert!(db.api_token_by_hash("kept", 100).unwrap().is_some());
        assert_eq!(db.api_token_by_hash("made-after", 100).unwrap(), None);
    }

    #[test]
    fn whether_each_package_is_on_comes_back_with_the_backup() {
        let (source, db) = data_folder("Anna");
        let layout = |dir: &Path, id: &str| {
            let manifest = format!(
                r#"{{"format": "slotpilot.extension", "api": 1, "id": "{id}",
                    "name": "Club TV", "version": "1.0.0", "layouts": [{{"id": "tv",
                    "name": "Club TV", "variants": {{"wide":
                    {{"columns": 1, "rows": 1, "blocks": []}}}}}}]}}"#
            );
            fs::create_dir_all(dir.join("extensions").join(id)).unwrap();
            fs::write(
                dir.join("extensions").join(id).join("extension.json"),
                manifest,
            )
            .unwrap();
        };
        layout(source.path(), "club-tv");
        layout(source.path(), "kept-on");
        let extensions = crate::Extensions::new(source.path());
        extensions.set_enabled(&db, "club-tv/tv", false).unwrap();
        let zip = backup_of(source.path(), &db);
        // Switched on again after the backup, and another one off.
        extensions.set_enabled(&db, "club-tv/tv", true).unwrap();
        extensions.set_enabled(&db, "kept-on/tv", false).unwrap();
        drop(db);
        stage(source.path(), &zip)
            .unwrap()
            .apply(source.path())
            .unwrap();
        let db = Database::open(&source.path().join(db::FILE_NAME)).unwrap();
        let states = db.extension_states().unwrap();
        assert!(!states.is_enabled("club-tv/tv", crate::ExtensionKind::Layout));
        assert!(states.is_enabled("kept-on/tv", crate::ExtensionKind::Layout));
        assert_eq!(states.len(), 1);
        assert_eq!(
            crate::Extensions::new(source.path())
                .layouts()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn what_the_backup_lacks_is_removed() {
        let (source, db) = data_folder("Anna");
        fs::remove_dir_all(source.path().join("voices")).unwrap();
        // As a backup made before there were melodies.
        fs::remove_dir_all(source.path().join("melodies")).unwrap();
        // As a backup made before there were extensions.
        fs::remove_dir_all(source.path().join("extensions")).unwrap();
        let zip = backup_of(source.path(), &db);
        let (target, target_db) = data_folder("Bert");
        drop(target_db);
        stage(target.path(), &zip)
            .unwrap()
            .apply(target.path())
            .unwrap();
        assert!(!target.path().join("voices").exists());
        assert!(!target.path().join("melodies").exists());
        assert!(!target.path().join("extensions").exists());
    }

    #[test]
    fn the_logo_for_printouts_is_backed_up_and_an_older_backup_removes_it() {
        use crate::photos::{Photos, PrintLogo};

        let (source, db) = data_folder("Anna");
        let logo = Photos::print_logo(source.path());
        logo.save(PrintLogo, &crate::photos::tests::png()).unwrap();
        let zip = backup_of(source.path(), &db);
        assert!(names(&zip).contains(&"photos/print-logo.png".to_owned()));
        // As a backup made before there was a logo for printouts.
        logo.remove(PrintLogo).unwrap();
        let older = backup_of(source.path(), &db);
        assert!(!names(&older).iter().any(|n| n.contains("print-logo")));

        let (target, target_db) = data_folder("Bert");
        drop(target_db);
        let restored = Photos::print_logo(target.path());
        stage(target.path(), &zip)
            .unwrap()
            .apply(target.path())
            .unwrap();
        assert_eq!(
            restored.read(PrintLogo).unwrap().unwrap().bytes,
            crate::photos::tests::png()
        );
        stage(target.path(), &older)
            .unwrap()
            .apply(target.path())
            .unwrap();
        assert_eq!(restored.find(PrintLogo).unwrap(), None);
        assert!(target.path().join("photos/1.png").is_file());
    }

    #[test]
    fn a_stale_database_journal_does_not_meet_the_restored_database() {
        let (source, db) = data_folder("Anna");
        let zip = backup_of(source.path(), &db);
        let (target, target_db) = data_folder("Bert");
        drop(target_db);
        fs::write(target.path().join("slotpilot.db-journal"), b"stale").unwrap();
        stage(target.path(), &zip)
            .unwrap()
            .apply(target.path())
            .unwrap();
        assert!(!target.path().join("slotpilot.db-journal").exists());
    }

    #[test]
    fn the_journal_of_a_run_under_way_is_not_restored() {
        let (source, db) = data_folder("Anna");
        db.append_journal("{}").unwrap();
        let zip = backup_of(source.path(), &db);
        let target = tempfile::tempdir().unwrap();
        stage(target.path(), &zip)
            .unwrap()
            .apply(target.path())
            .unwrap();
        let db = Database::open(&target.path().join(db::FILE_NAME)).unwrap();
        assert!(db.journal().unwrap().is_empty());
    }

    #[test]
    fn a_firmware_update_kept_in_the_backup_is_not_restored() {
        let (source, mut db) = data_folder("Anna");
        db.set_firmware_update(r#"{"phase":"trial"}"#).unwrap();
        let zip = backup_of(source.path(), &db);
        let target = tempfile::tempdir().unwrap();
        stage(target.path(), &zip)
            .unwrap()
            .apply(target.path())
            .unwrap();
        let db = Database::open(&target.path().join(db::FILE_NAME)).unwrap();
        assert_eq!(db.firmware_update().unwrap(), None);
    }

    #[test]
    fn staging_changes_nothing_and_leaves_nothing_behind_when_dropped() {
        let (source, db) = data_folder("Anna");
        let zip = backup_of(source.path(), &db);
        let (target, target_db) = data_folder("Bert");
        drop(stage(target.path(), &zip).unwrap());
        let drivers: Vec<_> = target_db
            .drivers()
            .unwrap()
            .into_iter()
            .map(|d| d.name.full())
            .collect();
        assert_eq!(drivers, ["Bert"]);
        let hidden = fs::read_dir(target.path())
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with('.')
            })
            .count();
        assert_eq!(hidden, 0);
    }

    #[test]
    fn something_else_than_a_zip_is_refused() {
        let target = tempfile::tempdir().unwrap();
        assert!(matches!(
            stage(target.path(), b"not a zip"),
            Err(BackupError::NotAZip(_))
        ));
    }

    #[test]
    fn an_archive_without_a_manifest_is_refused() {
        let target = tempfile::tempdir().unwrap();
        let zip = zip_of(&[("slotpilot.db", b"")]);
        assert!(matches!(
            stage(target.path(), &zip),
            Err(BackupError::NoManifest)
        ));
    }

    #[test]
    fn another_format_or_a_newer_version_is_refused() {
        let target = tempfile::tempdir().unwrap();
        let zip = zip_of(&[("manifest.json", &manifest_json("other", 1))]);
        assert!(matches!(
            stage(target.path(), &zip),
            Err(BackupError::WrongFormat(format)) if format == "other"
        ));
        let zip = zip_of(&[("manifest.json", &manifest_json(BACKUP_FORMAT, 2))]);
        assert!(matches!(
            stage(target.path(), &zip),
            Err(BackupError::UnsupportedVersion(2))
        ));
    }

    #[test]
    fn paths_that_leave_the_folder_are_refused() {
        let target = tempfile::tempdir().unwrap();
        let manifest = manifest_json(BACKUP_FORMAT, 1);
        for name in [
            "../evil",
            "photos/../../evil",
            "/etc/evil",
            "photos/../../../x",
        ] {
            let zip = zip_of(&[("manifest.json", &manifest), (name, b"x")]);
            assert!(
                matches!(
                    stage(target.path(), &zip),
                    // The ZIP writer may drop a leading slash.
                    Err(BackupError::UnsafePath(_) | BackupError::UnexpectedEntry(_))
                ),
                "{name}"
            );
        }
        assert!(!target.path().parent().unwrap().join("evil").exists());
    }

    #[test]
    fn links_in_the_archive_are_refused() {
        let target = tempfile::tempdir().unwrap();
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("manifest.json", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&manifest_json(BACKUP_FORMAT, 1)).unwrap();
        zip.add_symlink("photos/1.png", "/etc/passwd", SimpleFileOptions::default())
            .unwrap();
        let zip = zip.finish().unwrap().into_inner();
        assert!(matches!(
            stage(target.path(), &zip),
            Err(BackupError::UnsafePath(_))
        ));
    }

    #[test]
    fn entries_that_do_not_belong_in_a_backup_are_refused() {
        let target = tempfile::tempdir().unwrap();
        let manifest = manifest_json(BACKUP_FORMAT, 1);
        for name in [
            "notes.txt",
            "speech-cache/x.wav",
            "photos",
            "slotpilot.db/x",
        ] {
            let zip = zip_of(&[("manifest.json", &manifest), (name, b"x")]);
            assert!(
                matches!(
                    stage(target.path(), &zip),
                    Err(BackupError::UnexpectedEntry(_))
                ),
                "{name}"
            );
        }
    }

    #[test]
    fn the_backed_up_folders_are_accepted_in_an_archive() {
        for folder in [
            "tracks",
            "races",
            "photos",
            "melodies",
            "extensions",
            "voices",
        ] {
            let file = format!("{folder}/x/y.json");
            assert!(
                check_place(Path::new(&file), false, &file).is_ok(),
                "{file}"
            );
            assert!(
                check_place(Path::new(folder), true, folder).is_ok(),
                "{folder}"
            );
            assert!(
                matches!(
                    check_place(Path::new(folder), false, folder),
                    Err(BackupError::UnexpectedEntry(_))
                ),
                "{folder} as a file"
            );
        }
    }

    #[test]
    fn a_backup_with_extensions_keeps_the_format_version() {
        // An older SlotPilot refuses the new folder as an unexpected entry
        // rather than as a newer version; an older backup still restores.
        assert_eq!(BACKUP_VERSION, 1);
        let (source, db) = data_folder("Anna");
        let zip = backup_of(source.path(), &db);
        let target = tempfile::tempdir().unwrap();
        let staged = stage(target.path(), &zip).unwrap();
        assert_eq!(staged.manifest.version, 1);
    }

    #[test]
    fn archives_that_unpack_to_too_much_are_refused() {
        let (source, db) = data_folder("Anna");
        let zip = backup_of(source.path(), &db);
        let target = tempfile::tempdir().unwrap();
        let small = Limits {
            max_entries: 1_000,
            max_total_bytes: 1_000,
        };
        assert!(matches!(
            stage_restore(target.path(), Cursor::new(&zip), &small),
            Err(BackupError::TooLarge)
        ));
        let few = Limits {
            max_entries: 3,
            max_total_bytes: u64::MAX,
        };
        assert!(matches!(
            stage_restore(target.path(), Cursor::new(&zip), &few),
            Err(BackupError::TooLarge)
        ));
    }

    #[test]
    fn an_archive_without_a_database_is_refused() {
        let target = tempfile::tempdir().unwrap();
        let zip = zip_of(&[("manifest.json", &manifest_json(BACKUP_FORMAT, 1))]);
        assert!(matches!(
            stage(target.path(), &zip),
            Err(BackupError::NoDatabase)
        ));
    }

    #[test]
    fn a_broken_or_newer_database_is_refused() {
        let target = tempfile::tempdir().unwrap();
        let manifest = manifest_json(BACKUP_FORMAT, 1);
        let zip = zip_of(&[
            ("manifest.json", &manifest),
            ("slotpilot.db", b"garbage, not sqlite"),
        ]);
        assert!(matches!(
            stage(target.path(), &zip),
            Err(BackupError::Database(_))
        ));

        let newer = tempfile::tempdir().unwrap();
        let path = newer.path().join("x.db");
        rusqlite::Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 999)
            .unwrap();
        let zip = zip_of(&[
            ("manifest.json", &manifest),
            ("slotpilot.db", &fs::read(&path).unwrap()),
        ]);
        assert!(matches!(
            stage(target.path(), &zip),
            Err(BackupError::Database(DbError::TooNew { .. }))
        ));
    }

    #[test]
    fn a_damaged_database_is_refused_even_if_it_opens() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("x.db");
        let db = Database::open(&path).unwrap();
        for n in 0..2_000 {
            db.create_driver(&input(&format!("Driver {n:04} with a longer name"), "DRV"))
                .unwrap();
        }
        drop(db);
        let mut bytes = fs::read(&path).unwrap();
        assert!(bytes.len() > 8 * 4096, "{}", bytes.len());
        // A page in the middle is broken, the first one is whole.
        let middle = bytes.len() / 4096 / 2 * 4096;
        bytes[middle..middle + 4096].fill(0x5a);
        fs::write(&path, &bytes).unwrap();
        assert!(Database::open(&path).is_ok(), "opens all the same");
        let manifest = manifest_json(BACKUP_FORMAT, 1);
        let zip = zip_of(&[("manifest.json", &manifest), ("slotpilot.db", &bytes)]);
        let target = tempfile::tempdir().unwrap();
        assert!(matches!(
            stage(target.path(), &zip),
            Err(BackupError::Database(DbError::Sqlite(_)))
        ));
        assert_eq!(hidden_in(target.path()), Vec::<String>::new());
    }

    #[test]
    fn a_backup_of_a_version_before_0_1_0_is_too_old() {
        let old = tempfile::tempdir().unwrap();
        let path = old.path().join("old.db");
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE drivers (name TEXT NOT NULL);
                 INSERT INTO drivers (name) VALUES ('Anna Schmidt');
                 PRAGMA user_version = 3;",
            )
            .unwrap();
        let (source, _db) = data_folder("Cleo");
        let file = |name: &str| {
            let path = fs::read_dir(source.path().join(name)).unwrap().next();
            let path = path.unwrap().unwrap().path();
            let name = format!("{name}/{}", path.file_name().unwrap().to_str().unwrap());
            (name, fs::read(path).unwrap())
        };
        // The only profile files a backup needs: one of each kind.
        let race = file("races");
        let track = ("tracks/standard.json", {
            fs::read(source.path().join("tracks/standard.json")).unwrap()
        });
        let zip = zip_of(&[
            ("manifest.json", &manifest_json(BACKUP_FORMAT, 1)),
            ("slotpilot.db", &fs::read(&path).unwrap()),
            (track.0, &track.1),
            (&race.0, &race.1),
        ]);
        let target = tempfile::tempdir().unwrap();
        assert!(matches!(
            stage(target.path(), &zip),
            Err(BackupError::Database(DbError::TooOld { version: 3 }))
        ));
        assert_eq!(hidden_in(target.path()), Vec::<String>::new());
    }

    #[test]
    fn profiles_keep_their_uuids_in_a_backup_and_get_them_before_an_older_one_is_applied() {
        let uuids = |dir: &Path| -> Vec<_> {
            let profiles = ProfileDir::new(dir).load();
            let tracks = profiles.tracks.iter().map(|track| track.uuid.unwrap());
            let races = profiles.races.iter().map(|race| race.uuid.unwrap());
            tracks.chain(races).collect()
        };
        let (source, db) = data_folder("Anna");
        let target = tempfile::tempdir().unwrap();
        stage(target.path(), &backup_of(source.path(), &db))
            .unwrap()
            .apply(target.path())
            .unwrap();
        assert_eq!(uuids(target.path()), uuids(source.path()));

        // As a version before the UUIDs wrote it.
        let file = source.path().join("tracks/standard.json");
        let old: String = (fs::read_to_string(&file).unwrap().split_inclusive('\n'))
            .filter(|line| !line.contains("\"uuid\""))
            .collect();
        fs::write(&file, &old).unwrap();
        stage(target.path(), &backup_of(source.path(), &db))
            .unwrap()
            .apply(target.path())
            .unwrap();
        let restored = fs::read_to_string(target.path().join("tracks/standard.json")).unwrap();
        assert_ne!(restored, old);
        assert!(restored.contains("\"uuid\""), "{restored}");
    }

    #[test]
    fn a_backup_with_the_evenings_of_0_3_0_restores() {
        let old = tempfile::tempdir().unwrap();
        let path = old.path().join("old.db");
        db::write_version(
            &path,
            19,
            include_str!("../tests/data/series-and-evenings.sql"),
        );
        let (source, _db) = data_folder("Cleo");
        let mut entries = vec![
            ("manifest.json".to_owned(), manifest_json(BACKUP_FORMAT, 1)),
            ("slotpilot.db".to_owned(), fs::read(&path).unwrap()),
        ];
        for folder in ["tracks", "races"] {
            for file in fs::read_dir(source.path().join(folder)).unwrap() {
                let file = file.unwrap();
                let name = format!("{folder}/{}", file.file_name().to_str().unwrap());
                entries.push((name, fs::read(file.path()).unwrap()));
            }
        }
        let entries: Vec<_> = entries
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect();
        let target = tempfile::tempdir().unwrap();
        stage(target.path(), &zip_of(&entries))
            .unwrap()
            .apply(target.path())
            .unwrap();
        let db = Database::open(&target.path().join(db::FILE_NAME)).unwrap();
        assert_eq!(db.open_evening().unwrap().unwrap().name, "Tonight");
        let series = db.series(crate::SeriesId(1)).unwrap().unwrap();
        assert_eq!(series.rounds.len(), 5);
        assert!(series.rounds.iter().all(|round| round.evening.is_some()));
        assert_eq!(db.table_of(&series).unwrap().rows[0].total, 29);
        // And a backup of today brings the evenings planned back.
        let planned = db.all_evenings().unwrap();
        crate::identity::tests::assert_all_have_one(&db);
        let uuids = crate::identity::tests::uuids(&db);
        let backup = backup_of(target.path(), &db);
        let again = tempfile::tempdir().unwrap();
        stage(again.path(), &backup)
            .unwrap()
            .apply(again.path())
            .unwrap();
        let db = Database::open(&again.path().join(db::FILE_NAME)).unwrap();
        assert_eq!(db.all_evenings().unwrap(), planned);
        assert_eq!(crate::identity::tests::uuids(&db), uuids);
    }

    #[test]
    fn a_backup_of_0_1_0_restores() {
        let old = tempfile::tempdir().unwrap();
        let path = old.path().join("old.db");
        db::write_version(
            &path,
            db::OLDEST_VERSION,
            "INSERT INTO drivers (first_name, last_name, short_name)
                 VALUES ('Anna', 'Schmidt', 'SMI');",
        );
        let (source, _db) = data_folder("Cleo");
        let race = fs::read_dir(source.path().join("races")).unwrap().next();
        let race = race.unwrap().unwrap().path();
        let race_name = format!("races/{}", race.file_name().unwrap().to_str().unwrap());
        let zip = zip_of(&[
            ("manifest.json", &manifest_json(BACKUP_FORMAT, 1)),
            ("slotpilot.db", &fs::read(&path).unwrap()),
            (
                "tracks/standard.json",
                &fs::read(source.path().join("tracks/standard.json")).unwrap(),
            ),
            (&race_name, &fs::read(&race).unwrap()),
        ]);
        let target = tempfile::tempdir().unwrap();
        stage(target.path(), &zip)
            .unwrap()
            .apply(target.path())
            .unwrap();
        let db = Database::open(&target.path().join(db::FILE_NAME)).unwrap();
        let names: Vec<_> = db.drivers().unwrap().into_iter().map(|d| d.name).collect();
        assert_eq!(names, [crate::DriverName::new("Anna", Some("Schmidt"))]);
        crate::identity::tests::assert_all_have_one(&db);
    }

    #[test]
    fn an_archive_without_usable_profiles_is_refused() {
        let (source, db) = data_folder("Anna");
        fs::remove_dir_all(source.path().join("races")).unwrap();
        let zip = backup_of(source.path(), &db);
        let target = tempfile::tempdir().unwrap();
        assert!(matches!(
            stage(target.path(), &zip),
            Err(BackupError::NoProfiles)
        ));
    }

    #[test]
    fn a_failed_apply_puts_everything_back() {
        let (source, db) = data_folder("Anna");
        let zip = backup_of(source.path(), &db);
        let (target, target_db) = data_folder("Bert");
        drop(target_db);
        let staged = stage(target.path(), &zip).unwrap();
        let mut renames = 0;
        let result = staged.apply_with(
            target.path(),
            |from, to| {
                renames += 1;
                // Fails half-way: the database and the tracks are swapped.
                if renames == 5 {
                    return Err(io::Error::other("disk gone"));
                }
                fs::rename(from, to)
            },
            || Ok(()),
        );
        assert!(matches!(result, Err(BackupError::Io(_))));
        let db = Database::open(&target.path().join(db::FILE_NAME)).unwrap();
        let drivers: Vec<_> = db
            .drivers()
            .unwrap()
            .into_iter()
            .map(|d| d.name.full())
            .collect();
        assert_eq!(drivers, ["Bert"]);
        assert!(target.path().join("tracks").is_dir());
        assert!(target.path().join("races").is_dir());
        assert!(target.path().join("photos/1.png").is_file());
    }

    #[test]
    fn a_database_that_does_not_open_once_applied_puts_everything_back() {
        let (source, db) = data_folder("Anna");
        let zip = backup_of(source.path(), &db);
        let (target, target_db) = data_folder("Bert");
        drop(target_db);
        let staged = stage(target.path(), &zip).unwrap();
        let path = target.path().join(db::FILE_NAME);
        let result: Result<Database, _> = staged.apply_then(target.path(), || {
            // The restored database is in place, but does not open.
            assert_eq!(drivers_in(target.path()), ["Anna"]);
            Err(BackupError::Io(io::Error::other("disk gone")))
        });
        assert!(matches!(result, Err(BackupError::Io(_))));
        assert_eq!(drivers_in(target.path()), ["Bert"]);
        assert!(path.is_file());
        assert!(target.path().join("photos/1.png").is_file());
        assert_eq!(hidden_in(target.path()), Vec::<String>::new());

        // Opened, it is what the restore gives.
        let staged = stage(target.path(), &zip).unwrap();
        let opened = staged
            .apply_then(target.path(), || {
                Database::open(&path).map_err(BackupError::Database)
            })
            .unwrap();
        let drivers: Vec<_> = opened
            .drivers()
            .unwrap()
            .into_iter()
            .map(|d| d.name.full())
            .collect();
        assert_eq!(drivers, ["Anna"]);
    }

    /// The hidden files and folders in `dir`.
    fn hidden_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with('.'))
            .collect();
        names.sort();
        names
    }

    fn drivers_in(dir: &Path) -> Vec<String> {
        Database::open(&dir.join(db::FILE_NAME))
            .unwrap()
            .drivers()
            .unwrap()
            .into_iter()
            .map(|driver| driver.name.full())
            .collect()
    }

    #[test]
    fn an_apply_cut_off_anywhere_is_completed_at_the_next_start() {
        let (source, db) = data_folder("Anna");
        fs::remove_dir_all(source.path().join("melodies")).unwrap();
        let zip = backup_of(source.path(), &db);
        let mut total = None;
        for crash_after in 0.. {
            if total.is_some_and(|total| crash_after > total) {
                break;
            }
            let (target, target_db) = data_folder("Bert");
            drop(target_db);
            // Left by the database as if it was open: never meets the new one.
            fs::write(target.path().join("slotpilot.db-wal"), b"stale").unwrap();
            let staged = stage(target.path(), &zip).unwrap();
            let mut renames = 0;
            let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                staged.apply_with(
                    target.path(),
                    |from, to| {
                        if crash_after == 0 {
                            panic!("the power goes");
                        }
                        fs::rename(from, to)?;
                        renames += 1;
                        if renames == crash_after {
                            panic!("the power goes");
                        }
                        Ok(())
                    },
                    || Ok(()),
                )
            }));
            if crashed.is_ok() {
                total = Some(renames);
            }
            assert!(
                hidden_in(target.path()).contains(&APPLYING_FILE.to_owned()) != crashed.is_ok(),
                "after {crash_after} renames: {:?}",
                hidden_in(target.path())
            );
            // The next start, at once: the folders of the restore go even
            // though they are new.
            recover_restore_with(target.path(), Duration::from_secs(600)).unwrap();
            assert_eq!(
                drivers_in(target.path()),
                ["Anna"],
                "after {crash_after} renames"
            );
            assert!(
                !target.path().join("melodies").exists(),
                "after {crash_after}"
            );
            assert!(!target.path().join("slotpilot.db-wal").exists());
            assert!(target.path().join("tracks/standard.json").is_file());
            assert!(target.path().join("photos/1.png").is_file());
            assert!(target.path().join("speech-cache/x.wav").is_file());
            assert_eq!(
                hidden_in(target.path()),
                Vec::<String>::new(),
                "after {crash_after}"
            );
            // A second start finds nothing more to do.
            recover_restore_with(target.path(), Duration::ZERO).unwrap();
            assert_eq!(drivers_in(target.path()), ["Anna"]);
        }
        assert!(total.unwrap() >= 7, "{total:?}");
    }

    #[test]
    fn stale_hidden_folders_of_backups_and_restores_go_at_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        for folder in [
            ".restore-a1",
            ".restore-old-b2",
            ".backup-c3",
            ".other",
            "restore-x",
        ] {
            fs::create_dir_all(dir.join(folder).join("tracks")).unwrap();
            fs::write(dir.join(folder).join("slotpilot.db"), b"db").unwrap();
        }
        fs::write(dir.join(".restore-file"), b"not a folder").unwrap();
        // Still new: a backup or restore may be under way.
        recover_restore_with(dir, Duration::from_secs(600)).unwrap();
        assert_eq!(
            hidden_in(dir),
            [
                ".backup-c3",
                ".other",
                ".restore-a1",
                ".restore-file",
                ".restore-old-b2"
            ]
        );
        recover_restore_with(dir, Duration::ZERO).unwrap();
        assert_eq!(hidden_in(dir), [".other", ".restore-file"]);
        assert!(dir.join("restore-x/slotpilot.db").is_file());
    }

    #[test]
    fn a_marker_that_points_elsewhere_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        fs::create_dir_all(dir.join("photos")).unwrap();
        for marker in [
            r#"{"staged": "..", "old": ".restore-old-x", "names": ["photos"], "staged_has": []}"#,
            r#"{"staged": ".restore-x", "old": ".restore-old-x", "names": ["../photos"], "staged_has": []}"#,
            "not json",
        ] {
            fs::write(dir.join(APPLYING_FILE), marker).unwrap();
            assert!(
                recover_restore_with(dir, Duration::ZERO).is_err(),
                "{marker}"
            );
            assert!(dir.join("photos").is_dir());
        }
    }
}
