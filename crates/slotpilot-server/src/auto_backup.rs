//! Automatic backups, made by the service on the schedule administrators
//! set and, if they ask for it, after each race that ended
//! (`slotpilot_store::auto_backup` says when one is due).
//!
//! `main.rs` calls [`check`] every [`CHECK_INTERVAL`], the first time at
//! the start, so a backup missed while the computer was off is made then.
//! Nothing is backed up while a run is under way (running, paused or with
//! the start lights counting down); the backup follows once it is over.
//! A backup that fails is noted and tried again after a while; race
//! control is told (the status's `backup`) while the last one failed or
//! the last that worked is over a week old.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use slotpilot_store::auto_backup::{due, notice};
use slotpilot_store::{
    AutoBackupError, AutoBackupJob, AutoBackupSettings, AutoBackupState, BACKUPS_FOLDER,
    BackupDone, BackupFailure, BackupFailureKind, Content, local_time, prune_auto_backups,
    unix_seconds,
};

use crate::app::App;

/// How often the service looks whether a backup is due.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(30);

/// The folder automatic backups go to: the one set, else `backups/` in
/// the data folder; and whether the service may make it if it is missing
/// (only the data folder's own).
pub fn folder(data_dir: &Path, settings: &AutoBackupSettings) -> (PathBuf, bool) {
    match &settings.target {
        Some(target) => (PathBuf::from(target), false),
        None => (data_dir.join(BACKUPS_FOLDER), true),
    }
}

/// The settings and what backups did so far; `None` if the database
/// cannot be read.
pub fn read(app: &App) -> Option<(AutoBackupSettings, AutoBackupState)> {
    let db = app.roster().db();
    let read = db
        .auto_backup_settings()
        .and_then(|settings| Ok((settings, db.auto_backup_state()?)));
    match read {
        Ok(read) => Some(read),
        Err(error) => {
            tracing::error!("cannot read the settings of automatic backups: {error}");
            None
        }
    }
}

/// Backs up if a backup is due at `now` and no run is under way, then
/// tells race control what it should know.
pub fn check(app: &App, now: SystemTime) {
    let _busy = app.backup_lock();
    let Some((settings, state)) = read(app) else {
        return;
    };
    let seconds = unix_seconds(now);
    if due(&settings, &state, app.race_ended(), seconds, local_time) && !app.is_live() {
        let _ = run(app, &settings, now);
    }
    refresh_notice(app, now);
}

/// Tells race control what it should know about automatic backups at
/// `now`.
pub fn refresh_notice(app: &App, now: SystemTime) {
    if let Some((settings, state)) = read(app) {
        app.set_backup_notice(notice(&settings, &state, unix_seconds(now)));
    }
}

/// Makes an automatic backup now, as `settings` say, notes how it went
/// and deletes the oldest beyond those to keep. Call it holding
/// [`App::backup_lock`].
pub fn run(
    app: &App,
    settings: &AutoBackupSettings,
    now: SystemTime,
) -> Result<BackupDone, BackupFailure> {
    let (folder, make_folder) = folder(app.data_dir(), settings);
    let job = AutoBackupJob {
        data_dir: app.data_dir(),
        folder: &folder,
        make_folder,
        content: Content {
            voices: settings.voices,
        },
        app_version: env!("CARGO_PKG_VERSION"),
        now,
    };
    let written = app
        .copy_database()
        .map_err(AutoBackupError::from)
        .and_then(|copy| job.write(&copy));
    let at = unix_seconds(now);
    match written {
        Ok(file) => {
            tracing::info!("automatic backup written: {}", folder.join(&file).display());
            let done = BackupDone { at, file };
            if let Err(error) = app.roster().db().record_auto_backup_success(&done) {
                tracing::error!("cannot note the automatic backup: {error}");
            }
            app.forget_race_ended();
            match prune_auto_backups(&folder, settings.keep, &done.file) {
                Ok(deleted) => {
                    for name in deleted {
                        tracing::info!("old automatic backup deleted: {name}");
                    }
                }
                Err(error) => tracing::warn!(
                    "cannot delete old automatic backups in {}: {error}",
                    folder.display()
                ),
            }
            Ok(done)
        }
        Err(error) => {
            let kind = match error {
                AutoBackupError::TargetMissing => BackupFailureKind::TargetMissing,
                AutoBackupError::Backup(_) => BackupFailureKind::WriteFailed,
            };
            tracing::warn!(
                "automatic backup to {} failed: {error}; tried again later",
                folder.display()
            );
            let failure = BackupFailure {
                at,
                kind,
                detail: error.to_string(),
            };
            if let Err(error) = app.roster().db().record_auto_backup_failure(&failure) {
                tracing::error!("cannot note the failed automatic backup: {error}");
            }
            Err(failure)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::{Arc, Mutex};
    use std::time::UNIX_EPOCH;

    use slotpilot_store::{
        BackupFileKind, BackupNotice, BackupSchedule, Database, Role, backup_files, db,
    };
    use tempfile::TempDir;

    use super::*;
    use crate::app::tests::{app_on, snapshot, status};

    const STAFF: Option<Role> = Some(Role::RaceControl);
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    fn app() -> (App, TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(db::FILE_NAME);
        let db = Arc::new(Mutex::new(Database::open(&path).unwrap()));
        let (app, _events) = app_on(&folder, db);
        (app, folder)
    }

    fn settings(app: &App, change: impl FnOnce(&mut AutoBackupSettings)) {
        let mut settings = AutoBackupSettings::default();
        change(&mut settings);
        app.roster()
            .db()
            .set_auto_backup_settings(&settings)
            .unwrap();
    }

    /// Makes the last backup that worked `ago`, so one is due.
    fn last_backup(app: &App, ago: Duration) {
        let at = unix_seconds(SystemTime::now() - ago);
        let done = BackupDone {
            at,
            file: "x.zip".to_owned(),
        };
        app.roster().db().record_auto_backup_success(&done).unwrap();
    }

    fn backups_in(folder: &Path) -> Vec<String> {
        backup_files(folder, BackupFileKind::Auto)
            .unwrap()
            .into_iter()
            .map(|file| file.name)
            .collect()
    }

    #[test]
    fn a_backup_due_is_made_into_the_data_folder_and_noted() {
        let (app, folder) = app();
        last_backup(&app, 2 * DAY);
        check(&app, SystemTime::now());
        let names = backups_in(&folder.path().join("backups"));
        assert_eq!(names.len(), 1);
        let state = read(&app).unwrap().1;
        assert_eq!(state.last_success.unwrap().file, names[0]);
        // Not again until the next one is planned.
        check(&app, SystemTime::now());
        assert_eq!(backups_in(&folder.path().join("backups")).len(), 1);
    }

    #[test]
    fn a_fresh_service_backs_up_first_at_the_time_planned() {
        let (app, folder) = app();
        check(&app, SystemTime::now());
        assert!(!folder.path().join("backups").exists());
    }

    #[test]
    fn nothing_is_backed_up_while_a_run_is_under_way_but_afterwards() {
        let (app, folder) = app();
        last_backup(&app, 2 * DAY);
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(snapshot(&app)["state"], "running");
        check(&app, SystemTime::now());
        assert!(backups_in(&folder.path().join("backups")).is_empty());
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        check(&app, SystemTime::now());
        assert!(backups_in(&folder.path().join("backups")).is_empty());
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        check(&app, SystemTime::now());
        assert_eq!(backups_in(&folder.path().join("backups")).len(), 1);
    }

    #[test]
    fn a_race_that_ended_is_backed_up_if_asked_for() {
        let (app, folder) = app();
        settings(&app, |s| {
            s.schedule = BackupSchedule::Off;
            s.after_race = true;
        });
        check(&app, SystemTime::now());
        assert!(backups_in(&folder.path().join("backups")).is_empty());
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        check(&app, SystemTime::now());
        assert!(
            backups_in(&folder.path().join("backups")).is_empty(),
            "not after practice"
        );
        app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_kind","kind":"race"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        check(&app, SystemTime::now());
        assert_eq!(backups_in(&folder.path().join("backups")).len(), 1);
        check(&app, SystemTime::now() + Duration::from_secs(1));
        assert_eq!(backups_in(&folder.path().join("backups")).len(), 1);
    }

    #[test]
    fn a_missing_folder_is_noted_told_and_tried_again_later() {
        let (app, folder) = app();
        let stick = folder.path().join("stick");
        settings(&app, |s| {
            s.target = Some(stick.to_string_lossy().into_owned())
        });
        last_backup(&app, 2 * DAY);
        let now = SystemTime::now();
        check(&app, now);
        assert!(!stick.exists(), "never made");
        let state = read(&app).unwrap().1;
        assert_eq!(
            state.last_failure.unwrap().kind,
            BackupFailureKind::TargetMissing
        );
        assert_eq!(status(&app)["backup"], "failed");
        // The stick is back: tried again after a while.
        fs::create_dir(&stick).unwrap();
        check(&app, now + Duration::from_secs(60));
        assert!(backups_in(&stick).is_empty());
        check(&app, now + Duration::from_secs(16 * 60));
        assert_eq!(backups_in(&stick).len(), 1);
        assert_eq!(status(&app)["backup"], serde_json::Value::Null);
    }

    #[test]
    fn race_control_is_told_of_a_last_backup_over_a_week_old() {
        let (app, _folder) = app();
        settings(&app, |s| s.target = Some("/nowhere/at/all".to_owned()));
        last_backup(&app, 8 * DAY);
        refresh_notice(&app, SystemTime::now());
        assert_eq!(status(&app)["backup"], "outdated");
        assert_eq!(
            slotpilot_store::auto_backup::notice(
                &read(&app).unwrap().0,
                &read(&app).unwrap().1,
                unix_seconds(SystemTime::now())
            ),
            Some(BackupNotice::Outdated)
        );
    }

    #[test]
    fn only_the_newest_automatic_backups_are_kept() {
        let (app, folder) = app();
        settings(&app, |s| s.keep = 2);
        let backups = folder.path().join("backups");
        fs::create_dir_all(&backups).unwrap();
        fs::write(backups.join("before-restore-20200101T000000Z.zip"), b"x").unwrap();
        fs::write(backups.join("mine.zip"), b"x").unwrap();
        let settings = read(&app).unwrap().0;
        let start = SystemTime::now();
        for second in 0..4 {
            run(&app, &settings, start + Duration::from_secs(second)).unwrap();
        }
        let names = backups_in(&backups);
        assert_eq!(names.len(), 2);
        assert!(backups.join("before-restore-20200101T000000Z.zip").exists());
        assert!(backups.join("mine.zip").exists());
    }

    #[test]
    fn a_backup_made_while_the_clock_is_behind_stays_where_it_says() {
        let (app, folder) = app();
        settings(&app, |s| s.keep = 2);
        let settings = read(&app).unwrap().0;
        let start = SystemTime::now();
        for second in 0..2 {
            run(&app, &settings, start + Duration::from_secs(second)).unwrap();
        }
        // Started again before the clock was set: it says 1970.
        let done = run(&app, &settings, UNIX_EPOCH + Duration::from_secs(12)).unwrap();
        let backups = folder.path().join("backups");
        assert!(backups.join(&done.file).exists());
        let names = backups_in(&backups);
        assert_eq!(names.len(), 2);
        assert!(names.contains(&done.file));
    }
}
