//! Backups of the data folder: writing one, and restoring one in setup.

use slotpilot_store::SeriesId;
use slotpilot_store::backup::BACKUP_PREFIX;
use slotpilot_store::series_package::{PackageError, PackageStamp, write_series_package};

use super::*;

/// Why a backup could not be restored.
#[derive(Debug)]
pub enum RestoreError {
    /// Only in setup, not while a run is under way or offered for recovery.
    NotInSetup,
    Backup(BackupError),
}

impl From<BackupError> for RestoreError {
    fn from(error: BackupError) -> Self {
        RestoreError::Backup(error)
    }
}

impl From<std::io::Error> for RestoreError {
    fn from(error: std::io::Error) -> Self {
        RestoreError::Backup(BackupError::Io(error))
    }
}

impl App {
    /// The data folder: profiles, database, photos and voices.
    pub fn data_dir(&self) -> &Path {
        self.profile_dir.root()
    }

    /// Writes a backup of the data folder with everything to `out`, made
    /// at `now`. Call it holding [`backup_lock`](Self::backup_lock).
    pub fn write_backup<W: Write + Seek>(&self, out: W, now: SystemTime) -> Result<W, BackupError> {
        let copy = self.copy_database()?;
        slotpilot_store::write_backup_of(
            self.data_dir(),
            &copy,
            Content::default(),
            env!("CARGO_PKG_VERSION"),
            &utc_timestamp(now),
            out,
        )
    }

    /// A consistent copy of the database for a backup; the database is
    /// held only while it is copied.
    pub fn copy_database(&self) -> Result<DatabaseCopy, BackupError> {
        self.write_laps();
        let db = self.roster.db();
        DatabaseCopy::take(self.data_dir(), &db)
    }

    /// Writes the package of `series` to `out`, made at `now`. Backups and
    /// restores wait for it, and it for them.
    pub fn write_series_package<W: Write + Seek>(
        &self,
        series: SeriesId,
        out: W,
        now: SystemTime,
    ) -> Result<W, PackageError> {
        let _busy = self.backup_lock();
        let stamp = PackageStamp {
            app_version: env!("CARGO_PKG_VERSION"),
            created_at: &utc_timestamp(now),
        };
        write_series_package(&self.profile_dir, || self.roster.db(), series, stamp, out)
    }

    /// Held while a backup or a package is written or one is restored.
    pub fn backup_lock(&self) -> MutexGuard<'_, ()> {
        self.backup_busy.lock_or_recover()
    }

    /// Whether a race ended since the last automatic backup that worked.
    pub fn race_ended(&self) -> bool {
        self.race_ended.load(Ordering::SeqCst)
    }

    /// Whether a race ended since the last automatic backup that worked,
    /// forgotten at once: taken by a backup before it copies the
    /// database, so a race that ends while it is written is noted anew.
    pub fn take_race_ended(&self) -> bool {
        self.race_ended.swap(false, Ordering::SeqCst)
    }

    /// Notes again that a race ended, when the backup that took it failed.
    pub fn note_race_ended(&self) {
        self.race_ended.store(true, Ordering::SeqCst);
    }

    /// Tells race control about automatic backups, if that changed.
    pub fn set_backup_notice(&self, notice: Option<BackupNotice>) {
        let changed = {
            let mut current = self.backup_notice.lock_or_recover();
            let changed = *current != notice;
            *current = notice;
            changed
        };
        if changed {
            self.publish_status();
        }
    }

    /// Replaces the database, the profiles, the photos and the voices with
    /// those of a checked backup; only in setup. First writes a backup of
    /// what is there into the `backups/` folder of the data folder, and
    /// returns where, relative to the data folder. Afterwards the service
    /// goes on with the restored data: profiles, drivers and cars, lanes,
    /// setup choices, users and their logins.
    pub fn restore(&self, staged: StagedRestore, now: SystemTime) -> Result<PathBuf, RestoreError> {
        self.write_laps();
        let data_dir = self.data_dir().to_path_buf();
        let safety = {
            let mut session = self.session();
            if !session.waits_in_setup() || session.importing() {
                return Err(RestoreError::NotInSetup);
            }
            let mut db = self.roster.db();
            let safety = write_safety_backup(&data_dir, &db, now)?;
            // Close the database file before it is swapped.
            *db = Database::open_in_memory().map_err(BackupError::Database)?;
            let path = data_dir.join(db::FILE_NAME);
            // A restored database that does not open is taken out again,
            // and what was there before put back.
            let applied = staged.apply_then(&data_dir, || {
                Database::open(&path).map_err(|error| {
                    tracing::error!("cannot open the restored {}: {error}", path.display());
                    BackupError::Database(error)
                })
            });
            match applied {
                Ok(opened) => *db = opened,
                Err(error) => {
                    match Database::open(&path) {
                        Ok(previous) => *db = previous,
                        // Never on with an empty database in memory, which
                        // would offer anyone to become the first
                        // administrator and keep no results.
                        Err(again) => crate::fail(format!(
                            "cannot open {} again after a failed restore: {again}; \
                             the data before the restore is in {}",
                            path.display(),
                            data_dir.join(&safety).display()
                        )),
                    }
                    return Err(error.into());
                }
            }
            drop(db);
            // What it held is of the database before.
            *self.evening.lock_or_recover() = crate::evening::EveningRuntime::default();
            // Spoken texts may come from voices that are gone now.
            let cache = data_dir.join(crate::speech::CACHE_FOLDER);
            if let Err(error) = fs::remove_dir_all(&cache)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!("cannot clear {}: {error}", cache.display());
            }
            self.profiles_changed.store(false, Ordering::SeqCst);
            let profiles = self.profile_dir.load();
            report_problems(&profiles);
            self.read_own_tracks(&profiles);
            if let Err(error) = session.set_profiles(profiles.tracks, profiles.races) {
                tracing::error!("cannot use the restored profiles: {error:?}");
            }
            self.read_track_logos(&mut session);
            *self.choices_written.lock_or_recover() = None;
            *self.power_test.lock_or_recover() = None;
            safety
        };
        self.note_profiles();
        self.load_speech_settings();
        self.refresh_voices();
        self.load_free_driving();
        self.load_appearance();
        self.restore_choices();
        self.load_evening();
        // The backup may be of the middle of a run.
        self.discard_unfinished_laps();
        // The packages and whether each is on came with the backup.
        self.views_revision.fetch_add(1, Ordering::SeqCst);
        // So are the presets.
        self.presets_revision.fetch_add(1, Ordering::SeqCst);
        // And so are the drivers, teams and cars.
        self.roster_changed();
        Ok(safety)
    }
}

/// Writes a backup of `data_dir`, whose database is open as `db`.
fn backup_to<W: Write + Seek>(
    data_dir: &Path,
    db: &Database,
    out: W,
    now: SystemTime,
) -> Result<W, BackupError> {
    slotpilot_store::write_backup(
        data_dir,
        db,
        env!("CARGO_PKG_VERSION"),
        &utc_timestamp(now),
        out,
    )
}

/// Writes a backup of `data_dir` before a restore, as
/// [`write_named_backup`] does.
fn write_safety_backup(
    data_dir: &Path,
    db: &Database,
    now: SystemTime,
) -> Result<PathBuf, BackupError> {
    write_named_backup(data_dir, SAFETY_BACKUP_PREFIX, now, |file| {
        backup_to(data_dir, db, file, now).map(drop)
    })
}

/// Writes a backup with `write` into the `backups/` folder of `data_dir`,
/// named by `prefix` and `now`, and returns its path relative to
/// `data_dir`.
pub(super) fn write_named_backup(
    data_dir: &Path,
    prefix: &str,
    now: SystemTime,
    write: impl FnOnce(&mut fs::File) -> Result<(), BackupError>,
) -> Result<PathBuf, BackupError> {
    let folder = data_dir.join(BACKUPS_FOLDER);
    let stamp: String = utc_timestamp(now)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let mut file = AtomicFile::create_private_in(&folder, BACKUP_PREFIX)?;
    write(file.file_mut())?;
    let mut number = 1;
    loop {
        let name = if number == 1 {
            format!("{prefix}{stamp}.zip")
        } else {
            format!("{prefix}{stamp}-{number}.zip")
        };
        match file.commit_new(&folder.join(&name)) {
            Ok(()) => return Ok(Path::new(BACKUPS_FOLDER).join(name)),
            Err(refused) if refused.error.kind() == std::io::ErrorKind::AlreadyExists => {
                file = refused.file;
                number += 1;
            }
            Err(refused) => return Err(refused.error.into()),
        }
    }
}
