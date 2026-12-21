//! The backup made before the database schema is brought up to date.
//!
//! When a new version of SlotPilot starts on a database an older one wrote
//! ([`pending_migrations`]), the service first backs up everything as an
//! automatic backup would: the database as it still is, the profiles,
//! photos, melodies and extension packages, and the speech voices if the
//! automatic backups hold them ([`AutoBackupSettings::voices`]). The file
//! goes into the folder of the automatic backups
//! ([`AutoBackupSettings::folder`]) as `slotpilot-before-update-<UTC
//! time>.zip`. Of these the newest [`UPDATE_BACKUPS_KEPT`] stay, whatever
//! the automatic backups keep ([`prune_update_backups`]).
//!
//! The database is read without bringing it up to date: only the
//! `settings` table, which every version has, and a copy of the whole
//! file. If the backup fails, the database stays as it was.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::auto_backup::{
    AutoBackupError, AutoBackupJob, BackupFileKind, UPDATE_BACKUP_PREFIX, prune_backups,
};
use crate::backup::{Content, DatabaseCopy};
use crate::db::{self, Database, DbError};

pub use crate::db::{PendingMigrations, pending_migrations};

/// How many backups made before an update are kept.
pub const UPDATE_BACKUPS_KEPT: u32 = 3;

/// A backup written before an update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateBackup {
    /// The folder it is in: that of the automatic backups.
    pub folder: PathBuf,
    /// Its file name, `slotpilot-before-update-<UTC time>.zip`.
    pub name: String,
}

/// Why the backup before an update could not be made.
#[derive(Debug)]
pub enum UpdateBackupError {
    /// The database cannot be read.
    Database(DbError),
    /// The backup cannot be written into `folder`.
    Write {
        folder: PathBuf,
        error: AutoBackupError,
    },
}

impl fmt::Display for UpdateBackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpdateBackupError::Database(error) => write!(f, "{error}"),
            UpdateBackupError::Write { folder, error } => {
                write!(f, "cannot write it into {}: {error}", folder.display())
            }
        }
    }
}

impl std::error::Error for UpdateBackupError {}

impl From<DbError> for UpdateBackupError {
    fn from(error: DbError) -> Self {
        UpdateBackupError::Database(error)
    }
}

/// Backs up the data folder `data_dir`, with its database as it is, into
/// the folder of the automatic backups, before the database is brought up
/// to date. Call it only when [`pending_migrations`] found some, before
/// [`Database::open`]. Prunes nothing: see [`prune_update_backups`].
pub fn write_update_backup(
    data_dir: &Path,
    app_version: &str,
    now: SystemTime,
) -> Result<UpdateBackup, UpdateBackupError> {
    let db = Database::open_as_it_is(&data_dir.join(db::FILE_NAME))?;
    let settings = db.auto_backup_settings()?;
    let (folder, make_folder) = settings.folder(data_dir);
    let copy = DatabaseCopy::take(data_dir, &db).map_err(|error| UpdateBackupError::Write {
        folder: data_dir.to_path_buf(),
        error: error.into(),
    })?;
    drop(db);
    let job = AutoBackupJob {
        data_dir,
        folder: &folder,
        make_folder,
        content: Content {
            voices: settings.voices,
        },
        app_version,
        now,
    };
    match job.write_named(&copy, UPDATE_BACKUP_PREFIX) {
        Ok(name) => Ok(UpdateBackup { folder, name }),
        Err(error) => Err(UpdateBackupError::Write { folder, error }),
    }
}

/// Deletes the oldest backups made before an update in `folder` so that
/// [`UPDATE_BACKUPS_KEPT`] stay, as [`crate::prune_auto_backups`] does
/// with automatic ones; `written` always stays. Returns the names deleted.
pub fn prune_update_backups(folder: &Path, written: &str) -> io::Result<Vec<String>> {
    prune_backups(
        folder,
        BackupFileKind::BeforeUpdate,
        UPDATE_BACKUP_PREFIX,
        UPDATE_BACKUPS_KEPT,
        written,
    )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Read;
    use std::time::{Duration, UNIX_EPOCH};

    use rusqlite::Connection;
    use zip::ZipArchive;

    use super::*;
    use crate::auto_backup::{AUTO_BACKUP_PREFIX, backup_files, prune_auto_backups};

    /// 2026-12-14 at 03:00 UTC.
    fn at_three() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_797_217_200)
    }

    /// The number of migrations there are.
    fn latest() -> usize {
        Database::open_in_memory()
            .unwrap()
            .schema_version()
            .unwrap() as usize
    }

    /// A data folder whose database 0.1.0 wrote (schema version
    /// [`db::OLDEST_VERSION`]), with `fill` run on it, a track profile, a
    /// photo and a voice.
    fn old_data_folder(fill: &str) -> tempfile::TempDir {
        let data = tempfile::tempdir().unwrap();
        db::write_version(&data.path().join(db::FILE_NAME), db::OLDEST_VERSION, fill);
        for (folder, file) in [
            ("tracks", "home.json"),
            ("photos", "driver-1.jpg"),
            ("voices", "de/voice.onnx"),
        ] {
            let path = data.path().join(folder).join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"x").unwrap();
        }
        data
    }

    fn version_of(path: &Path) -> i64 {
        Connection::open(path)
            .unwrap()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }

    fn names_in(archive: &Path) -> Vec<String> {
        let zip = ZipArchive::new(fs::File::open(archive).unwrap()).unwrap();
        zip.file_names()
            .map(|name| name.unwrap().into_owned())
            .collect()
    }

    #[test]
    fn migrations_are_pending_only_for_a_database_of_an_older_version() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(db::FILE_NAME);
        // No database yet: a new installation, nothing to back up.
        assert_eq!(pending_migrations(&path).unwrap(), None);
        assert!(!path.exists(), "looking makes no file");
        // An empty file: new as well.
        fs::write(&path, b"").unwrap();
        assert_eq!(pending_migrations(&path).unwrap(), None);
        fs::remove_file(&path).unwrap();

        // Of a version before 0.1.0: `open` refuses it, nothing to back up.
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 3)
            .unwrap();
        assert_eq!(pending_migrations(&path).unwrap(), None);
        fs::remove_file(&path).unwrap();

        db::write_version(&path, db::OLDEST_VERSION, "");
        let before = fs::read(&path).unwrap();
        assert_eq!(
            pending_migrations(&path).unwrap(),
            Some(PendingMigrations {
                from: db::OLDEST_VERSION,
                to: latest()
            })
        );
        assert_eq!(fs::read(&path).unwrap(), before, "looking changes nothing");

        drop(Database::open(&path).unwrap());
        assert_eq!(pending_migrations(&path).unwrap(), None, "up to date");

        // From a newer version: `open` refuses it, nothing to back up.
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", latest() as i64 + 1)
            .unwrap();
        assert_eq!(pending_migrations(&path).unwrap(), None);
    }

    #[test]
    fn a_file_that_is_no_database_cannot_be_looked_at() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(db::FILE_NAME);
        fs::write(&path, b"this is not a database, but long enough to be read").unwrap();
        assert!(pending_migrations(&path).is_err());
    }

    #[test]
    fn the_backup_holds_the_database_as_it_was_and_goes_into_the_data_folders_backups() {
        let data = old_data_folder("INSERT INTO settings (key, value) VALUES ('x', '1');");
        let db_path = data.path().join(db::FILE_NAME);
        let written = write_update_backup(data.path(), "9.9.9", at_three()).unwrap();
        assert_eq!(written.folder, data.path().join("backups"));
        assert_eq!(written.name, "slotpilot-before-update-20261214T030000Z.zip");
        let archive = written.folder.join(&written.name);
        let names = names_in(&archive);
        for name in [
            "manifest.json",
            "slotpilot.db",
            "tracks/home.json",
            "photos/driver-1.jpg",
        ] {
            assert!(names.iter().any(|n| n == name), "{name} in {names:?}");
        }
        assert!(
            !names.iter().any(|name| name.starts_with("voices/")),
            "no voices, as the automatic backups by default"
        );

        // The database in it is the old one, not brought up to date.
        let mut zip = ZipArchive::new(fs::File::open(&archive).unwrap()).unwrap();
        let mut bytes = Vec::new();
        zip.by_name("slotpilot.db")
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        let copy = tempfile::tempdir().unwrap();
        let copy = copy.path().join("copy.db");
        fs::write(&copy, bytes).unwrap();
        assert_eq!(version_of(&copy), db::OLDEST_VERSION as i64);
        let value: String = Connection::open(&copy)
            .unwrap()
            .query_row("SELECT value FROM settings WHERE key = 'x'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(value, "1");
        // And so is the database itself.
        assert_eq!(version_of(&db_path), db::OLDEST_VERSION as i64);
        // No hidden copy is left in the data folder.
        let left: Vec<_> = fs::read_dir(data.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with('.'))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        // It is one of the service's own backups.
        let listed = backup_files(&written.folder, BackupFileKind::BeforeUpdate).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, written.name);
    }

    #[test]
    fn the_backup_goes_where_the_automatic_backups_go_with_their_voices() {
        let target = tempfile::tempdir().unwrap();
        let settings = serde_json::json!({
            "voices": true,
            "target": target.path().to_str().unwrap(),
        });
        let data = old_data_folder(&format!(
            "INSERT INTO settings (key, value) VALUES ('auto_backup', '{settings}');"
        ));
        let written = write_update_backup(data.path(), "9.9.9", at_three()).unwrap();
        assert_eq!(written.folder, target.path());
        let names = names_in(&target.path().join(&written.name));
        assert!(
            names.iter().any(|name| name == "voices/de/voice.onnx"),
            "{names:?}"
        );
        assert!(!data.path().join("backups").exists());
    }

    #[test]
    fn a_second_backup_in_the_same_second_gets_a_number() {
        let data = old_data_folder("");
        let first = write_update_backup(data.path(), "9.9.9", at_three()).unwrap();
        let second = write_update_backup(data.path(), "9.9.9", at_three()).unwrap();
        assert_eq!(first.name, "slotpilot-before-update-20261214T030000Z.zip");
        assert_eq!(
            second.name,
            "slotpilot-before-update-20261214T030000Z-2.zip"
        );
    }

    #[test]
    fn a_backup_that_cannot_be_written_leaves_the_database_as_it_was() {
        let gone = tempfile::tempdir().unwrap().path().join("stick");
        let settings = serde_json::json!({ "target": gone.to_str().unwrap() });
        let data = old_data_folder(&format!(
            "INSERT INTO settings (key, value) VALUES ('auto_backup', '{settings}');"
        ));
        let db_path = data.path().join(db::FILE_NAME);
        let before = fs::read(&db_path).unwrap();
        let error = write_update_backup(data.path(), "9.9.9", at_three()).unwrap_err();
        match &error {
            UpdateBackupError::Write {
                folder,
                error: AutoBackupError::TargetMissing,
            } => assert_eq!(folder, &gone),
            other => panic!("unexpected {other:?}"),
        }
        assert!(error.to_string().contains("stick"), "{error}");
        assert_eq!(fs::read(&db_path).unwrap(), before);
        assert!(!gone.exists(), "a folder set is never made");
    }

    #[test]
    fn the_newest_three_backups_before_an_update_stay_whatever_the_automatic_ones_keep() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let names = [
            "slotpilot-before-update-20261210T030000Z.zip",
            "slotpilot-before-update-20261211T030000Z.zip",
            "slotpilot-before-update-20261212T030000Z.zip",
            "slotpilot-before-update-20261213T030000Z.zip",
        ];
        for name in names {
            fs::write(folder.join(name), b"x").unwrap();
        }
        let auto = format!("{AUTO_BACKUP_PREFIX}20261201T030000Z.zip");
        fs::write(folder.join(&auto), b"x").unwrap();
        fs::write(folder.join("notes.txt"), b"x").unwrap();
        let written = "slotpilot-before-update-20261214T030000Z.zip";
        fs::write(folder.join(written), b"x").unwrap();

        let deleted = prune_update_backups(folder, written).unwrap();
        assert_eq!(deleted, [names[1], names[0]]);
        let kept: Vec<_> = backup_files(folder, BackupFileKind::BeforeUpdate)
            .unwrap()
            .into_iter()
            .map(|file| file.name)
            .collect();
        assert_eq!(kept, [written, names[3], names[2]]);
        assert!(folder.join(&auto).exists());
        assert!(folder.join("notes.txt").exists());

        // Pruning automatic backups leaves them alone.
        prune_auto_backups(folder, 1, &auto).unwrap();
        assert_eq!(
            backup_files(folder, BackupFileKind::BeforeUpdate)
                .unwrap()
                .len(),
            3
        );
    }

    #[test]
    fn the_service_knows_its_backups_before_an_update_by_name() {
        for name in [
            "slotpilot-before-update-20261214T030000Z.zip",
            "slotpilot-before-update-20261214T030000Z-2.zip",
        ] {
            assert_eq!(
                BackupFileKind::of(name),
                Some(BackupFileKind::BeforeUpdate),
                "{name}"
            );
        }
        for name in [
            "slotpilot-before-update-.zip",
            "slotpilot-before-update-20261214T030000Z.zip.tmp",
            ".slotpilot-before-update-20261214T030000Z.zip",
        ] {
            assert_eq!(BackupFileKind::of(name), None, "{name}");
        }
    }
}
