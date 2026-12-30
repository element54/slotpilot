//! Automatic backups: what administrators set ([`AutoBackupSettings`]),
//! what happened so far ([`AutoBackupState`]), when the next one is due,
//! and the files themselves.
//!
//! An automatic backup is a backup as [`crate::backup`] writes it, put into
//! a folder ([`AutoBackupSettings::target`]: `backups/` in the data folder
//! unless another one is set, such as a USB stick or a network drive the
//! system has mounted) under a name of its own, `slotpilot-auto-<UTC
//! time>.zip`. Only files of that name are ever deleted, the oldest first
//! once more than [`AutoBackupSettings::keep`] are there; backups made by
//! hand and anything else in the folder stay. The backups made before an
//! update ([`crate::update_backup`]) go into the same folder under a name
//! of their own and are pruned apart.
//!
//! Times of day are local (the computer's time zone): a backup planned for
//! 3:00 is made at 3:00 on the clock. A backup missed, e.g. because the
//! computer was off, is due as soon as the service runs again.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::atomic_file::AtomicFile;
use crate::backup::{BACKUPS_FOLDER, BackupError, Content, DatabaseCopy, write_backup_of};
use crate::db::{Database, DbError};
use crate::results::utc_timestamp;

/// The start of the name of every automatic backup.
pub const AUTO_BACKUP_PREFIX: &str = "slotpilot-auto-";
/// The start of the name of the backup made before a restore.
pub const SAFETY_BACKUP_PREFIX: &str = "before-restore-";
/// The start of the name of the backup made before a data import, or before
/// one is taken back.
pub const IMPORT_BACKUP_PREFIX: &str = "before-import-";
/// The start of the name of the backup made before the database schema is
/// brought up to date.
pub const UPDATE_BACKUP_PREFIX: &str = "slotpilot-before-update-";
/// The most automatic backups that may be kept.
pub const MAX_KEEP: u32 = 1000;
/// How long after a failed backup the next try comes, in seconds.
pub const RETRY_AFTER_S: i64 = 15 * 60;
/// How old the last backup may get before race control is told, in
/// seconds: 7 days.
pub const OUTDATED_AFTER_S: i64 = 7 * 24 * 60 * 60;

const SETTINGS_KEY: &str = "auto_backup";
const DAY_S: i64 = 24 * 60 * 60;

/// How often a backup is planned.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum BackupSchedule {
    /// Never by the clock.
    Off,
    /// Every day at the time set.
    #[default]
    Daily,
    /// Once a week, on the weekday set, at the time set.
    Weekly,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    #[default]
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    /// 0 for Monday to 6 for Sunday.
    fn number(self) -> i64 {
        self as i64
    }
}

/// When and where the service backs up by itself, as administrators set
/// it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "openapi",
    derive(utoipa::ToSchema),
    schema(as = AutoBackupSettings)
)]
#[serde(deny_unknown_fields)]
pub struct AutoBackupSettings {
    /// Off, daily or weekly. Daily by default.
    pub schedule: BackupSchedule,
    /// The day of a weekly backup.
    pub weekday: Weekday,
    /// The time of day, local, as `HH:MM`; `03:00` by default.
    pub time: String,
    /// Also back up after each race that ended (a race, a mini race, a
    /// race in heats as a whole). On by default.
    pub after_race: bool,
    /// Whether the backups hold the speech voices, which may be large.
    pub voices: bool,
    /// The folder the backups go to, as an absolute path, e.g. a USB stick
    /// or a network drive the system has mounted; `null` for `backups/`
    /// in the data folder.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub target: Option<String>,
    /// How many automatic backups are kept, 1 to 1000; older ones are
    /// deleted.
    pub keep: u32,
}

impl Default for AutoBackupSettings {
    fn default() -> Self {
        AutoBackupSettings {
            schedule: BackupSchedule::Daily,
            weekday: Weekday::Monday,
            time: "03:00".to_owned(),
            after_race: true,
            voices: false,
            target: None,
            keep: 10,
        }
    }
}

/// Why settings for automatic backups are refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsProblem {
    /// The time is not `HH:MM`.
    Time,
    /// Fewer than 1 or more than [`MAX_KEEP`] to keep.
    Keep,
    /// The folder is empty or not an absolute path.
    Target,
}

impl AutoBackupSettings {
    /// Checks the settings, and trims the folder (an empty one is the data
    /// folder's).
    pub fn checked(mut self) -> Result<Self, SettingsProblem> {
        if self.minute_of_day().is_none() {
            return Err(SettingsProblem::Time);
        }
        if !(1..=MAX_KEEP).contains(&self.keep) {
            return Err(SettingsProblem::Keep);
        }
        self.target = self
            .target
            .map(|target| target.trim().to_owned())
            .filter(|target| !target.is_empty());
        if let Some(target) = &self.target
            && !Path::new(target).is_absolute()
        {
            return Err(SettingsProblem::Target);
        }
        Ok(self)
    }

    /// The time of day in minutes after midnight, if it is `HH:MM`.
    fn minute_of_day(&self) -> Option<i64> {
        let (hours, minutes) = self.time.split_once(':')?;
        let two_digits = |text: &str| text.len() == 2 && text.bytes().all(|b| b.is_ascii_digit());
        if !two_digits(hours) || !two_digits(minutes) {
            return None;
        }
        let (hours, minutes): (i64, i64) = (hours.parse().ok()?, minutes.parse().ok()?);
        (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
    }

    /// The latest time a backup was planned for, at or before `now`; both
    /// as local wall-clock time in seconds since 1970-01-01 00:00 (see
    /// [`local_time`]). `None` without a schedule.
    pub fn latest_planned(&self, now: i64) -> Option<i64> {
        let at = self.minute_of_day()? * 60;
        let today = now.div_euclid(DAY_S);
        match self.schedule {
            BackupSchedule::Off => None,
            BackupSchedule::Daily => {
                let planned = today * DAY_S + at;
                Some(if planned > now {
                    planned - DAY_S
                } else {
                    planned
                })
            }
            BackupSchedule::Weekly => {
                // 1970-01-01 was a Thursday.
                let weekday = (today + 3).rem_euclid(7);
                let back = (weekday - self.weekday.number()).rem_euclid(7);
                let planned = (today - back) * DAY_S + at;
                Some(if planned > now {
                    planned - 7 * DAY_S
                } else {
                    planned
                })
            }
        }
    }

    /// Whether the service backs up by itself at all.
    pub fn on(&self) -> bool {
        self.schedule != BackupSchedule::Off || self.after_race
    }

    /// The folder the backups go to: [`target`](Self::target), else
    /// `backups/` in the data folder `data_dir`; and whether the service
    /// may make it if it is missing (only the data folder's own, never one
    /// that should be a USB stick or a network drive).
    pub fn folder(&self, data_dir: &Path) -> (PathBuf, bool) {
        match &self.target {
            Some(target) => (PathBuf::from(target), false),
            None => (data_dir.join(BACKUPS_FOLDER), true),
        }
    }
}

/// A backup that worked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BackupDone {
    /// When, in Unix seconds.
    pub at: i64,
    /// The file's name in its folder.
    pub file: String,
}

/// Why an automatic backup failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum BackupFailureKind {
    /// The folder is not there, e.g. the USB stick is not plugged in.
    TargetMissing,
    /// Anything else, e.g. the disk is full.
    WriteFailed,
}

impl BackupFailureKind {
    fn as_str(self) -> &'static str {
        match self {
            BackupFailureKind::TargetMissing => "target_missing",
            BackupFailureKind::WriteFailed => "write_failed",
        }
    }

    fn parse(text: &str) -> Self {
        if text == "target_missing" {
            BackupFailureKind::TargetMissing
        } else {
            BackupFailureKind::WriteFailed
        }
    }
}

/// A backup that failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BackupFailure {
    /// When, in Unix seconds.
    pub at: i64,
    pub kind: BackupFailureKind,
    /// What the system said.
    pub detail: String,
}

/// What automatic backups did so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoBackupState {
    /// Since when backups count, in Unix seconds: when this SlotPilot first
    /// knew automatic backups. A backup planned before is not due.
    pub since: i64,
    pub last_success: Option<BackupDone>,
    pub last_failure: Option<BackupFailure>,
}

impl AutoBackupState {
    /// Whether the last backup tried failed.
    pub fn failing(&self) -> bool {
        match (&self.last_failure, &self.last_success) {
            (None, _) => false,
            (Some(_), None) => true,
            (Some(failure), Some(success)) => failure.at >= success.at,
        }
    }

    /// When the last backup that worked was made, else since when backups
    /// count.
    fn reference(&self) -> i64 {
        self.last_success
            .as_ref()
            .map_or(self.since, |success| success.at)
    }
}

/// Whether an automatic backup is due at `now` (Unix seconds): one was
/// planned since the last that worked, or a race ended since
/// (`race_ended`, if backups after races are on); but not within
/// [`RETRY_AFTER_S`] of one that failed. `local` turns Unix seconds into
/// local wall-clock time, as [`local_time`] does.
pub fn due(
    settings: &AutoBackupSettings,
    state: &AutoBackupState,
    race_ended: bool,
    now: i64,
    local: impl Fn(i64) -> i64,
) -> bool {
    if let Some(failure) = &state.last_failure
        && state.failing()
        && now - failure.at < RETRY_AFTER_S
    {
        return false;
    }
    let planned = settings
        .latest_planned(local(now))
        .is_some_and(|planned| local(state.reference()) < planned);
    planned || (race_ended && settings.after_race)
}

/// What race control is told about automatic backups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum BackupNotice {
    /// The last automatic backup failed.
    Failed,
    /// The last backup that worked is older than 7 days although backups
    /// are planned.
    Outdated,
}

/// What race control should be told at `now` (Unix seconds), if anything.
pub fn notice(
    settings: &AutoBackupSettings,
    state: &AutoBackupState,
    now: i64,
) -> Option<BackupNotice> {
    if !settings.on() {
        None
    } else if state.failing() {
        Some(BackupNotice::Failed)
    } else if settings.schedule != BackupSchedule::Off && now - state.reference() > OUTDATED_AFTER_S
    {
        Some(BackupNotice::Outdated)
    } else {
        None
    }
}

/// `utc` (Unix seconds) as local wall-clock time, in seconds since
/// 1970-01-01 00:00 on the local clock, by the computer's time zone (the
/// C library's, through SQLite). Without one, UTC.
pub fn local_time(utc: i64) -> i64 {
    let local = || -> rusqlite::Result<i64> {
        rusqlite::Connection::open_in_memory()?.query_row(
            "SELECT CAST(strftime('%s', ?1, 'unixepoch', 'localtime') AS INTEGER)",
            [utc],
            |row| row.get(0),
        )
    };
    local().unwrap_or(utc)
}

/// Unix seconds of `time`.
pub fn unix_seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| {
        i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
    })
}

impl Database {
    /// The settings of automatic backups; the defaults for any not stored
    /// or not readable.
    pub fn auto_backup_settings(&self) -> Result<AutoBackupSettings, DbError> {
        Ok(self
            .setting(SETTINGS_KEY)?
            .and_then(|json| serde_json::from_str(&json).ok())
            .and_then(over_defaults)
            .unwrap_or_default())
    }

    pub fn set_auto_backup_settings(
        &mut self,
        settings: &AutoBackupSettings,
    ) -> Result<(), DbError> {
        let json = serde_json::to_string(settings).expect("the settings serialize");
        self.set_setting(SETTINGS_KEY, &json)
    }

    /// What automatic backups did so far.
    pub fn auto_backup_state(&self) -> Result<AutoBackupState, DbError> {
        let row = self
            .conn()
            .query_row(
                "SELECT since, success_at, success_file, failure_at, failure_kind,
                        failure_detail
                 FROM auto_backup_state WHERE id = 1",
                [],
                |row| {
                    let success = match (row.get(1)?, row.get(2)?) {
                        (Some(at), Some(file)) => Some(BackupDone { at, file }),
                        _ => None,
                    };
                    let failure = match (row.get(3)?, row.get::<_, Option<String>>(4)?) {
                        (Some(at), Some(kind)) => Some(BackupFailure {
                            at,
                            kind: BackupFailureKind::parse(&kind),
                            detail: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                        }),
                        _ => None,
                    };
                    Ok(AutoBackupState {
                        since: row.get(0)?,
                        last_success: success,
                        last_failure: failure,
                    })
                },
            )
            .optional()?;
        Ok(row.unwrap_or(AutoBackupState {
            since: 0,
            last_success: None,
            last_failure: None,
        }))
    }

    /// Notes an automatic backup that worked.
    pub fn record_auto_backup_success(&mut self, done: &BackupDone) -> Result<(), DbError> {
        self.conn().execute(
            "UPDATE auto_backup_state SET success_at = ?1, success_file = ?2 WHERE id = 1",
            params![done.at, done.file],
        )?;
        Ok(())
    }

    /// Notes an automatic backup that failed.
    pub fn record_auto_backup_failure(&mut self, failure: &BackupFailure) -> Result<(), DbError> {
        self.conn().execute(
            "UPDATE auto_backup_state
             SET failure_at = ?1, failure_kind = ?2, failure_detail = ?3 WHERE id = 1",
            params![failure.at, failure.kind.as_str(), failure.detail],
        )?;
        Ok(())
    }
}

/// The settings `stored`, each field missing taken from the defaults;
/// `None` if they cannot be read.
fn over_defaults(stored: serde_json::Value) -> Option<AutoBackupSettings> {
    let serde_json::Value::Object(stored) = stored else {
        return None;
    };
    let mut settings = serde_json::to_value(AutoBackupSettings::default()).ok()?;
    settings.as_object_mut()?.extend(stored);
    serde_json::from_value(settings).ok()
}

/// What kind of backup a file is, by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum BackupFileKind {
    /// Made by the service on its schedule or after a race.
    Auto,
    /// Made by the service before a restore.
    Safety,
    /// Made by the service before an import of data or of the package of a
    /// series, or before a data import was taken back.
    BeforeImport,
    /// Made by the service before it brought the database schema up to
    /// date, for a new version.
    BeforeUpdate,
}

impl BackupFileKind {
    /// The kind of the backup named `name`, if it is one of the service's
    /// own.
    pub fn of(name: &str) -> Option<Self> {
        let stamped = |prefix: &str| {
            name.strip_prefix(prefix)
                .and_then(|rest| rest.strip_suffix(".zip"))
                .is_some_and(is_stamp)
        };
        if stamped(AUTO_BACKUP_PREFIX) {
            Some(BackupFileKind::Auto)
        } else if stamped(SAFETY_BACKUP_PREFIX) {
            Some(BackupFileKind::Safety)
        } else if stamped(IMPORT_BACKUP_PREFIX) {
            Some(BackupFileKind::BeforeImport)
        } else if stamped(UPDATE_BACKUP_PREFIX) {
            Some(BackupFileKind::BeforeUpdate)
        } else {
            None
        }
    }
}

/// Whether `text` is a time as in backup names, `20261215T030000Z`, maybe
/// followed by `-` and a number.
fn is_stamp(text: &str) -> bool {
    let (stamp, number) = match text.split_once('-') {
        Some((stamp, number)) => (stamp, Some(number)),
        None => (text, None),
    };
    let bytes = stamp.as_bytes();
    let digits = |range: std::ops::Range<usize>| bytes[range].iter().all(u8::is_ascii_digit);
    let stamp_ok =
        bytes.len() == 16 && digits(0..8) && bytes[8] == b'T' && digits(9..15) && bytes[15] == b'Z';
    let number_ok = number
        .is_none_or(|n| !n.is_empty() && n.len() < 6 && n.bytes().all(|b| b.is_ascii_digit()));
    stamp_ok && number_ok
}

/// A backup file of the service in a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BackupFile {
    /// The file's name, which says when it was made, in UTC.
    pub name: String,
    pub kind: BackupFileKind,
    pub size_bytes: u64,
    /// When the file was last written, in UTC, e.g. `2026-12-15T03:00:04Z`.
    pub modified_at: String,
    /// Whether its name says a time later than the newest backup and the
    /// clock now, so that the clock was wrong when it was named, or is now.
    /// Old automatic backups named so are pruned first.
    pub named_later: bool,
}

/// The backups of `kind` in `folder`, newest first; none if the folder is
/// not there.
pub fn backup_files(folder: &Path, kind: BackupFileKind) -> io::Result<Vec<BackupFile>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if BackupFileKind::of(&name) != Some(kind) {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let modified = metadata.modified().unwrap_or(UNIX_EPOCH);
        files.push(BackupFile {
            name,
            kind,
            size_bytes: metadata.len(),
            modified_at: utc_timestamp(modified),
            named_later: false,
        });
    }
    files.sort_by_key(|file| std::cmp::Reverse(sort_key(&file.name)));
    Ok(files)
}

/// Puts backup files, of all kinds, in the order the backup page lists
/// them, the one [`prune_auto_backups`] keeps them in: newest first by
/// name, but those named later than the newest backup after all others,
/// newest first too, each marked `named_later`.
///
/// The newest backup is `newest` (the last automatic backup that worked,
/// which pruning took for the newest when it wrote it) or the clock now,
/// whichever is later: a name later than both came from a clock that was
/// ahead, while one named while the clock was behind (a Raspberry Pi
/// before it has the time from the network) moves to its place by its
/// name as soon as the clock is right again. Names decide, not the times
/// the files were written, as for pruning: those come from the same clock
/// and change when files are copied.
pub fn order_backup_files(files: &mut [BackupFile], newest: Option<&str>, now: SystemTime) {
    let now = stamp(now);
    let reference = match newest.map(|name| sort_key(name).0) {
        Some(newest) if newest > now => newest,
        _ => now,
    };
    for file in files.iter_mut() {
        file.named_later = sort_key(&file.name).0 > reference;
    }
    files.sort_by(|a, b| {
        a.named_later
            .cmp(&b.named_later)
            .then_with(|| sort_key(&b.name).cmp(&sort_key(&a.name)))
            .then_with(|| b.name.cmp(&a.name))
    });
}

/// `time` as in backup names, `20261215T030000Z`.
fn stamp(time: SystemTime) -> String {
    utc_timestamp(time)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// A name's time, then its number (none being 1), for sorting.
fn sort_key(name: &str) -> (String, u32) {
    let stem = name.strip_suffix(".zip").unwrap_or(name);
    let stem = [
        AUTO_BACKUP_PREFIX,
        SAFETY_BACKUP_PREFIX,
        UPDATE_BACKUP_PREFIX,
    ]
    .iter()
    .find_map(|prefix| stem.strip_prefix(prefix))
    .unwrap_or(stem);
    match stem.split_once('-') {
        Some((stamp, number)) => (stamp.to_owned(), number.parse().unwrap_or(1)),
        None => (stem.to_owned(), 1),
    }
}

/// The name of an automatic backup made at `now`, numbered from 2 if one
/// of the same second is there.
pub fn auto_backup_name(now: SystemTime, number: u32) -> String {
    backup_name(AUTO_BACKUP_PREFIX, now, number)
}

/// The name `prefix`, the time `now` and, from 2, `number`.
pub(crate) fn backup_name(prefix: &str, now: SystemTime, number: u32) -> String {
    let stamp = stamp(now);
    if number <= 1 {
        format!("{prefix}{stamp}.zip")
    } else {
        format!("{prefix}{stamp}-{number}.zip")
    }
}

/// The start of the hidden name of a backup named `prefix…` being
/// written, such as `.slotpilot-auto-`.
pub(crate) fn partial_prefix(prefix: &str) -> String {
    format!(".{prefix}")
}
/// How old a hidden, half-written backup must be before it is taken for
/// one left behind (by a crash, or a stick pulled out), in seconds.
const PARTIAL_STALE_S: u64 = 24 * 60 * 60;

/// Why an automatic backup could not be written.
#[derive(Debug)]
pub enum AutoBackupError {
    /// The folder is not there.
    TargetMissing,
    Backup(BackupError),
}

impl std::fmt::Display for AutoBackupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AutoBackupError::TargetMissing => write!(f, "the folder is not there"),
            AutoBackupError::Backup(error) => write!(f, "{error}"),
        }
    }
}

impl From<BackupError> for AutoBackupError {
    fn from(error: BackupError) -> Self {
        AutoBackupError::Backup(error)
    }
}

impl From<io::Error> for AutoBackupError {
    fn from(error: io::Error) -> Self {
        AutoBackupError::Backup(BackupError::Io(error))
    }
}

/// Where an automatic backup goes, and with what.
pub struct AutoBackupJob<'a> {
    /// The data folder.
    pub data_dir: &'a Path,
    /// The folder the backup goes to.
    pub folder: &'a Path,
    /// Whether the folder is made if it is missing: only the data folder's
    /// own, never one that should be a USB stick or a network drive.
    pub make_folder: bool,
    pub content: Content,
    pub app_version: &'a str,
    pub now: SystemTime,
}

impl AutoBackupJob<'_> {
    /// Writes the backup with the database `copy` into the folder under a
    /// hidden name, gives it its own name once complete and returns that
    /// name.
    pub fn write(&self, copy: &DatabaseCopy) -> Result<String, AutoBackupError> {
        self.write_named(copy, AUTO_BACKUP_PREFIX)
    }

    /// As [`write`](Self::write), but named `prefix<UTC time>.zip`.
    pub(crate) fn write_named(
        &self,
        copy: &DatabaseCopy,
        prefix: &str,
    ) -> Result<String, AutoBackupError> {
        if self.make_folder {
            fs::create_dir_all(self.folder)?;
        } else if !self.folder.is_dir() {
            return Err(AutoBackupError::TargetMissing);
        }
        let mut file = AtomicFile::create_private_in(self.folder, &partial_prefix(prefix))?;
        write_backup_of(
            self.data_dir,
            copy,
            self.content,
            self.app_version,
            &utc_timestamp(self.now),
            file.file_mut(),
        )?;
        let mut number = 1;
        loop {
            let name = backup_name(prefix, self.now, number);
            let path = self.folder.join(&name);
            // Not `commit_new`: network drives may lack the hard links it
            // needs.
            if path.symlink_metadata().is_err() {
                file.commit(&path)?;
                return Ok(name);
            }
            number += 1;
        }
    }
}

/// Deletes the oldest automatic backups in `folder` so that `keep` stay,
/// and half-written ones left behind; returns the names deleted. Nothing
/// else in the folder is touched.
///
/// `written`, the backup just written, always stays and counts as the
/// newest, whatever its name says: names carry the time of the host's
/// clock, which may be behind (a Raspberry Pi without a clock of its own
/// before it has the time from the network) or was once ahead. After it
/// come the backups named no later than it, newest first, then those
/// named later, whose names the clock got wrong at some time, newest
/// first, so that they go before any others and never stay for good.
/// The names decide, not the times the files were written: those come
/// from the same clock (or a network drive's) and change when files are
/// copied.
pub fn prune_auto_backups(folder: &Path, keep: u32, written: &str) -> io::Result<Vec<String>> {
    prune_backups(
        folder,
        BackupFileKind::Auto,
        AUTO_BACKUP_PREFIX,
        keep,
        written,
    )
}

/// As [`prune_auto_backups`], for the backups of `kind`, named `prefix…`.
pub(crate) fn prune_backups(
    folder: &Path,
    kind: BackupFileKind,
    prefix: &str,
    keep: u32,
    written: &str,
) -> io::Result<Vec<String>> {
    let newest = sort_key(written);
    let partial = partial_prefix(prefix);
    let mut files: Vec<BackupFile> = backup_files(folder, kind)?
        .into_iter()
        .filter(|file| file.name != written)
        .collect();
    // Stable, so each part stays newest first.
    files.sort_by_key(|file| sort_key(&file.name) > newest);
    let mut deleted = Vec::new();
    for file in files.iter().skip((keep as usize).saturating_sub(1)) {
        fs::remove_file(folder.join(&file.name))?;
        deleted.push(file.name.clone());
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !(name.starts_with(&partial) && name.ends_with(".tmp")) {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age.as_secs() > PARTIAL_STALE_S);
        if stale {
            fs::remove_file(entry.path())?;
            deleted.push(name);
        }
    }
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::db;
    use crate::profile_dir::ProfileDir;

    /// 2026-12-14 (a Monday) at `hh:mm` UTC, in Unix seconds.
    fn monday(hh: i64, mm: i64) -> i64 {
        1_797_206_400 + hh * 3600 + mm * 60
    }

    fn daily(time: &str) -> AutoBackupSettings {
        AutoBackupSettings {
            time: time.to_owned(),
            ..AutoBackupSettings::default()
        }
    }

    fn weekly(weekday: Weekday, time: &str) -> AutoBackupSettings {
        AutoBackupSettings {
            schedule: BackupSchedule::Weekly,
            weekday,
            ..daily(time)
        }
    }

    fn state(since: i64, success: Option<i64>, failure: Option<i64>) -> AutoBackupState {
        AutoBackupState {
            since,
            last_success: success.map(|at| BackupDone {
                at,
                file: "x.zip".to_owned(),
            }),
            last_failure: failure.map(|at| BackupFailure {
                at,
                kind: BackupFailureKind::TargetMissing,
                detail: String::new(),
            }),
        }
    }

    fn utc(seconds: i64) -> i64 {
        seconds
    }

    #[test]
    fn by_default_backups_are_made_daily_at_three_and_after_each_race_into_the_data_folder() {
        let settings = AutoBackupSettings::default();
        assert_eq!(settings.schedule, BackupSchedule::Daily);
        assert_eq!(settings.time, "03:00");
        assert!(settings.after_race);
        assert!(!settings.voices);
        assert_eq!(settings.target, None);
        assert_eq!(settings.keep, 10);
    }

    #[test]
    fn the_monday_of_the_tests_is_the_14th_of_december_2026() {
        assert_eq!(
            utc_timestamp(UNIX_EPOCH + Duration::from_secs(monday(0, 0) as u64)),
            "2026-12-14T00:00:00Z"
        );
    }

    #[test]
    fn a_daily_backup_is_planned_for_today_once_its_time_has_come_else_yesterday() {
        let settings = daily("03:00");
        assert_eq!(settings.latest_planned(monday(3, 0)), Some(monday(3, 0)));
        assert_eq!(settings.latest_planned(monday(12, 0)), Some(monday(3, 0)));
        assert_eq!(
            settings.latest_planned(monday(2, 59)),
            Some(monday(3, 0) - DAY_S)
        );
    }

    #[test]
    fn a_weekly_backup_is_planned_for_its_weekday() {
        let settings = weekly(Weekday::Wednesday, "20:30");
        // Monday: last Wednesday, five days before.
        assert_eq!(
            settings.latest_planned(monday(12, 0)),
            Some(monday(20, 30) - 5 * DAY_S)
        );
        // Wednesday after 20:30: that day.
        let wednesday = monday(21, 0) + 2 * DAY_S;
        assert_eq!(
            settings.latest_planned(wednesday),
            Some(monday(20, 30) + 2 * DAY_S)
        );
        // Wednesday before: a week earlier.
        assert_eq!(
            settings.latest_planned(wednesday - 3600),
            Some(monday(20, 30) - 5 * DAY_S)
        );
        let settings = weekly(Weekday::Monday, "03:00");
        assert_eq!(settings.latest_planned(monday(3, 0)), Some(monday(3, 0)));
    }

    #[test]
    fn nothing_is_planned_without_a_schedule() {
        let settings = AutoBackupSettings {
            schedule: BackupSchedule::Off,
            after_race: false,
            ..AutoBackupSettings::default()
        };
        assert_eq!(settings.latest_planned(monday(12, 0)), None);
        assert!(!settings.on());
        assert!(
            AutoBackupSettings {
                after_race: true,
                ..settings
            }
            .on()
        );
    }

    #[test]
    fn a_backup_is_due_once_its_time_has_come_and_not_again_after_it_worked() {
        let settings = daily("03:00");
        let counted_since = monday(1, 0);
        let before = state(counted_since, None, None);
        assert!(!due(&settings, &before, false, monday(2, 59), utc));
        assert!(due(&settings, &before, false, monday(3, 0), utc));
        let done = state(counted_since, Some(monday(3, 0)), None);
        assert!(!due(&settings, &done, false, monday(23, 0), utc));
        assert!(due(&settings, &done, false, monday(3, 0) + DAY_S, utc));
    }

    #[test]
    fn a_backup_missed_while_the_computer_was_off_is_made_at_the_next_start() {
        let settings = daily("03:00");
        let last = state(0, Some(monday(3, 0) - 3 * DAY_S), None);
        assert!(due(&settings, &last, false, monday(9, 0), utc));
    }

    #[test]
    fn a_backup_planned_before_backups_counted_is_not_due() {
        // Updated at 20:00: the first backup comes at 3:00.
        let settings = daily("03:00");
        let updated = state(monday(20, 0), None, None);
        assert!(!due(&settings, &updated, false, monday(21, 0), utc));
        assert!(due(&settings, &updated, false, monday(3, 0) + DAY_S, utc));
    }

    #[test]
    fn the_time_of_day_is_local() {
        // Two hours ahead of UTC: 3:00 local is 1:00 UTC.
        let settings = daily("03:00");
        let ahead = |seconds: i64| seconds + 2 * 3600;
        let since = state(monday(0, 0), None, None);
        assert!(!due(&settings, &since, false, monday(0, 59), ahead));
        assert!(due(&settings, &since, false, monday(1, 0), ahead));
    }

    #[test]
    fn a_failed_backup_is_tried_again_after_a_while() {
        let settings = daily("03:00");
        let failed = state(0, Some(monday(3, 0) - DAY_S), Some(monday(3, 0)));
        assert!(!due(&settings, &failed, false, monday(3, 14), utc));
        assert!(due(&settings, &failed, false, monday(3, 15), utc));
        // An older failure does not hold back a backup that is due.
        let recovered = state(
            0,
            Some(monday(3, 0) - DAY_S),
            Some(monday(3, 0) - 2 * DAY_S),
        );
        assert!(due(&settings, &recovered, false, monday(3, 1), utc));
    }

    #[test]
    fn a_race_ended_makes_a_backup_due_only_if_asked_for() {
        let off = AutoBackupSettings {
            schedule: BackupSchedule::Off,
            after_race: false,
            ..AutoBackupSettings::default()
        };
        let done = state(0, Some(monday(3, 0)), None);
        assert!(!due(&off, &done, true, monday(22, 0), utc));
        let after_race = AutoBackupSettings {
            after_race: true,
            ..off
        };
        assert!(due(&after_race, &done, true, monday(22, 0), utc));
        assert!(!due(&after_race, &done, false, monday(22, 0), utc));
        let failed = state(0, Some(monday(3, 0)), Some(monday(21, 55)));
        assert!(!due(&after_race, &failed, true, monday(22, 0), utc));
    }

    #[test]
    fn race_control_hears_of_a_failure_or_of_a_last_backup_over_a_week_old() {
        let settings = daily("03:00");
        let now = monday(12, 0);
        assert_eq!(
            notice(&settings, &state(0, Some(now - DAY_S), None), now),
            None
        );
        assert_eq!(
            notice(&settings, &state(0, Some(now - DAY_S), Some(now - 60)), now),
            Some(BackupNotice::Failed)
        );
        assert_eq!(
            notice(&settings, &state(0, Some(now - 8 * DAY_S), None), now),
            Some(BackupNotice::Outdated)
        );
        // Never one yet: counted from when backups began to count.
        assert_eq!(
            notice(&settings, &state(now - DAY_S, None, None), now),
            None
        );
        assert_eq!(
            notice(&settings, &state(now - 8 * DAY_S, None, None), now),
            Some(BackupNotice::Outdated)
        );
        // Switched off: nothing.
        let off = AutoBackupSettings {
            schedule: BackupSchedule::Off,
            after_race: false,
            ..settings.clone()
        };
        assert_eq!(notice(&off, &state(0, None, Some(now)), now), None);
        // Only after races: a failure, but no age.
        let after_race = AutoBackupSettings {
            after_race: true,
            ..off
        };
        assert_eq!(notice(&after_race, &state(0, None, None), now), None);
        assert_eq!(
            notice(&after_race, &state(0, None, Some(now)), now),
            Some(BackupNotice::Failed)
        );
    }

    #[test]
    fn local_time_is_utc_moved_by_whole_quarter_hours() {
        let now = unix_seconds(SystemTime::now());
        let offset = local_time(now) - now;
        assert_eq!(offset % (15 * 60), 0, "{offset}");
        assert!(offset.abs() <= 14 * 3600, "{offset}");
    }

    #[test]
    fn settings_are_checked() {
        let ok = AutoBackupSettings {
            target: Some("  ".to_owned()),
            ..AutoBackupSettings::default()
        };
        assert_eq!(ok.checked().unwrap().target, None);
        for time in ["3:00", "24:00", "12:60", "ab:cd", "", "03:00:00"] {
            assert_eq!(daily(time).checked(), Err(SettingsProblem::Time), "{time}");
        }
        for keep in [0, MAX_KEEP + 1] {
            let settings = AutoBackupSettings {
                keep,
                ..AutoBackupSettings::default()
            };
            assert_eq!(settings.checked(), Err(SettingsProblem::Keep));
        }
        let relative = AutoBackupSettings {
            target: Some("backups".to_owned()),
            ..AutoBackupSettings::default()
        };
        assert_eq!(relative.checked(), Err(SettingsProblem::Target));
        let absolute = std::env::temp_dir().to_string_lossy().into_owned();
        let settings = AutoBackupSettings {
            target: Some(format!(" {absolute} ")),
            time: "23:59".to_owned(),
            keep: MAX_KEEP,
            ..AutoBackupSettings::default()
        };
        assert_eq!(settings.checked().unwrap().target, Some(absolute));
    }

    #[test]
    fn settings_are_the_defaults_until_stored_and_missing_fields_too() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(
            db.auto_backup_settings().unwrap(),
            AutoBackupSettings::default()
        );
        let settings = AutoBackupSettings {
            schedule: BackupSchedule::Weekly,
            weekday: Weekday::Sunday,
            time: "22:15".to_owned(),
            after_race: true,
            voices: true,
            target: Some("/mnt/nas".to_owned()),
            keep: 3,
        };
        db.set_auto_backup_settings(&settings).unwrap();
        assert_eq!(db.auto_backup_settings().unwrap(), settings);
        db.set_setting(SETTINGS_KEY, r#"{"schedule": "off"}"#)
            .unwrap();
        assert_eq!(
            db.auto_backup_settings().unwrap(),
            AutoBackupSettings {
                schedule: BackupSchedule::Off,
                ..AutoBackupSettings::default()
            }
        );
        db.set_setting(SETTINGS_KEY, "broken").unwrap();
        assert_eq!(
            db.auto_backup_settings().unwrap(),
            AutoBackupSettings::default()
        );
    }

    #[test]
    fn successes_and_failures_are_kept() {
        let mut db = Database::open_in_memory().unwrap();
        let fresh = db.auto_backup_state().unwrap();
        let now = unix_seconds(SystemTime::now());
        assert!((now - fresh.since).abs() < 60, "counts from its making");
        assert_eq!(fresh.last_success, None);
        assert_eq!(fresh.last_failure, None);
        let done = BackupDone {
            at: 100,
            file: "slotpilot-auto-x.zip".to_owned(),
        };
        db.record_auto_backup_success(&done).unwrap();
        let failure = BackupFailure {
            at: 200,
            kind: BackupFailureKind::TargetMissing,
            detail: "no stick".to_owned(),
        };
        db.record_auto_backup_failure(&failure).unwrap();
        let state = db.auto_backup_state().unwrap();
        assert_eq!(state.last_success, Some(done));
        assert_eq!(state.last_failure, Some(failure));
        assert!(state.failing());
    }

    #[test]
    fn a_new_database_counts_automatic_backups_from_its_making() {
        let folder = tempfile::tempdir().unwrap();
        let db = Database::open(&folder.path().join(db::FILE_NAME)).unwrap();
        let state = db.auto_backup_state().unwrap();
        let now = unix_seconds(SystemTime::now());
        assert!((now - state.since).abs() < 60);
        assert_eq!(
            db.auto_backup_settings().unwrap(),
            AutoBackupSettings::default(),
            "daily at 3:00"
        );
    }

    #[test]
    fn the_service_knows_its_own_backups_by_name() {
        let at = UNIX_EPOCH + Duration::from_secs(monday(3, 0) as u64);
        assert_eq!(
            auto_backup_name(at, 1),
            "slotpilot-auto-20261214T030000Z.zip"
        );
        assert_eq!(
            auto_backup_name(at, 2),
            "slotpilot-auto-20261214T030000Z-2.zip"
        );
        for name in [
            "slotpilot-auto-20261214T030000Z.zip",
            "slotpilot-auto-20261214T030000Z-2.zip",
        ] {
            assert_eq!(
                BackupFileKind::of(name),
                Some(BackupFileKind::Auto),
                "{name}"
            );
        }
        assert_eq!(
            BackupFileKind::of("before-restore-20261214T030000Z.zip"),
            Some(BackupFileKind::Safety)
        );
        for name in [
            "slotpilot-backup-20261214T030000Z.zip",
            "slotpilot-auto-20261214T030000Z.zip.tmp",
            "slotpilot-auto-.zip",
            "slotpilot-auto-2026121T030000Z.zip",
            "slotpilot-auto-20261214T030000Z-.zip",
            "slotpilot-auto-20261214T030000Z-x.zip",
            "slotpilot-auto-latest.zip",
            "my-slotpilot-auto-20261214T030000Z.zip",
            "notes.txt",
        ] {
            assert_eq!(BackupFileKind::of(name), None, "{name}");
        }
    }

    fn touch(folder: &Path, name: &str) {
        fs::write(folder.join(name), b"x").unwrap();
    }

    fn left(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn only_the_newest_automatic_backups_stay_and_nothing_else_is_touched() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        for name in [
            "slotpilot-auto-20261210T030000Z.zip",
            "slotpilot-auto-20261211T030000Z.zip",
            "slotpilot-auto-20261212T030000Z.zip",
            "slotpilot-auto-20261212T030000Z-2.zip",
            "slotpilot-auto-20261213T030000Z.zip",
            "slotpilot-backup-20261201T030000Z.zip",
            "before-restore-20261201T030000Z.zip",
            "holiday.jpg",
        ] {
            touch(dir, name);
        }
        fs::create_dir(dir.join("slotpilot-auto-20261209T030000Z.zip")).unwrap();
        let deleted = prune_auto_backups(dir, 3, "slotpilot-auto-20261213T030000Z.zip").unwrap();
        assert_eq!(
            deleted,
            [
                "slotpilot-auto-20261211T030000Z.zip",
                "slotpilot-auto-20261210T030000Z.zip"
            ]
        );
        assert_eq!(
            left(dir),
            [
                "before-restore-20261201T030000Z.zip",
                "holiday.jpg",
                "slotpilot-auto-20261209T030000Z.zip",
                "slotpilot-auto-20261212T030000Z-2.zip",
                "slotpilot-auto-20261212T030000Z.zip",
                "slotpilot-auto-20261213T030000Z.zip",
                "slotpilot-backup-20261201T030000Z.zip",
            ]
        );
    }

    #[test]
    fn a_backup_made_while_the_clock_is_behind_is_kept() {
        // A Raspberry Pi without a clock of its own, before it has the
        // time from the network, names its backup after 1970.
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        for name in [
            "slotpilot-auto-20261210T030000Z.zip",
            "slotpilot-auto-20261211T030000Z.zip",
            "slotpilot-auto-20261212T030000Z.zip",
            "slotpilot-auto-20261212T030000Z-2.zip",
            "slotpilot-auto-20261213T030000Z.zip",
            "slotpilot-auto-19700101T000012Z.zip",
        ] {
            touch(dir, name);
        }
        let deleted = prune_auto_backups(dir, 3, "slotpilot-auto-19700101T000012Z.zip").unwrap();
        assert_eq!(
            deleted,
            [
                "slotpilot-auto-20261212T030000Z.zip",
                "slotpilot-auto-20261211T030000Z.zip",
                "slotpilot-auto-20261210T030000Z.zip"
            ]
        );
        assert_eq!(
            left(dir),
            [
                "slotpilot-auto-19700101T000012Z.zip",
                "slotpilot-auto-20261212T030000Z-2.zip",
                "slotpilot-auto-20261213T030000Z.zip",
            ]
        );
    }

    #[test]
    fn backups_named_while_the_clock_was_ahead_go_first() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        for name in [
            "slotpilot-auto-20261210T030000Z.zip",
            "slotpilot-auto-20261211T030000Z.zip",
            "slotpilot-auto-20991230T030000Z.zip",
            "slotpilot-auto-20991231T030000Z.zip",
            "slotpilot-auto-20261216T030000Z.zip",
        ] {
            touch(dir, name);
        }
        let deleted = prune_auto_backups(dir, 3, "slotpilot-auto-20261216T030000Z.zip").unwrap();
        assert_eq!(
            deleted,
            [
                "slotpilot-auto-20991231T030000Z.zip",
                "slotpilot-auto-20991230T030000Z.zip"
            ]
        );
        // From then on the oldest go, as always.
        touch(dir, "slotpilot-auto-20261217T030000Z.zip");
        let deleted = prune_auto_backups(dir, 3, "slotpilot-auto-20261217T030000Z.zip").unwrap();
        assert_eq!(deleted, ["slotpilot-auto-20261210T030000Z.zip"]);
        assert_eq!(
            left(dir),
            [
                "slotpilot-auto-20261211T030000Z.zip",
                "slotpilot-auto-20261216T030000Z.zip",
                "slotpilot-auto-20261217T030000Z.zip",
            ]
        );
    }

    #[test]
    fn the_backup_just_written_stays_even_if_only_one_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        touch(dir, "slotpilot-auto-20261213T030000Z.zip");
        touch(dir, "slotpilot-auto-20261201T030000Z.zip");
        let deleted = prune_auto_backups(dir, 1, "slotpilot-auto-20261201T030000Z.zip").unwrap();
        assert_eq!(deleted, ["slotpilot-auto-20261213T030000Z.zip"]);
        assert_eq!(left(dir), ["slotpilot-auto-20261201T030000Z.zip"]);
    }

    #[test]
    fn half_written_backups_go_only_once_they_are_old() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        touch(dir, ".slotpilot-auto-abc.tmp");
        touch(dir, ".slotpilot-auto-old.tmp");
        let old = SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60);
        fs::File::options()
            .write(true)
            .open(dir.join(".slotpilot-auto-old.tmp"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        let deleted = prune_auto_backups(dir, 10, "slotpilot-auto-20261213T030000Z.zip").unwrap();
        assert_eq!(deleted, [".slotpilot-auto-old.tmp"]);
        assert_eq!(left(dir), [".slotpilot-auto-abc.tmp"]);
    }

    #[test]
    fn backups_are_listed_newest_first_with_their_size() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path();
        touch(dir, "slotpilot-auto-20261210T030000Z.zip");
        fs::write(dir.join("slotpilot-auto-20261211T030000Z.zip"), b"four").unwrap();
        touch(dir, "before-restore-20261212T030000Z.zip");
        let files = backup_files(dir, BackupFileKind::Auto).unwrap();
        let names: Vec<_> = files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "slotpilot-auto-20261211T030000Z.zip",
                "slotpilot-auto-20261210T030000Z.zip"
            ]
        );
        assert_eq!(files[0].size_bytes, 4);
        assert!(files[0].modified_at.ends_with('Z'));
        let safety = backup_files(dir, BackupFileKind::Safety).unwrap();
        assert_eq!(safety.len(), 1);
        assert!(
            backup_files(&dir.join("gone"), BackupFileKind::Auto)
                .unwrap()
                .is_empty()
        );
    }

    fn file(name: &str) -> BackupFile {
        BackupFile {
            name: name.to_owned(),
            kind: BackupFileKind::of(name).unwrap(),
            size_bytes: 1,
            modified_at: "2026-12-16T03:00:00Z".to_owned(),
            named_later: false,
        }
    }

    fn listed(files: &[BackupFile]) -> Vec<(&str, bool)> {
        files
            .iter()
            .map(|f| (f.name.as_str(), f.named_later))
            .collect()
    }

    /// 2026-12-16 00:00 UTC.
    fn december_16() -> SystemTime {
        UNIX_EPOCH + std::time::Duration::from_secs(1_797_379_200)
    }

    #[test]
    fn backups_named_later_than_the_newest_are_listed_last_and_marked() {
        let mut files = vec![
            file("slotpilot-auto-20261214T030000Z.zip"),
            file("slotpilot-auto-20991231T030000Z.zip"),
            file("before-restore-20261215T120000Z.zip"),
            file("slotpilot-auto-20261215T030000Z.zip"),
            file("slotpilot-before-update-20261214T180000Z.zip"),
            file("slotpilot-auto-20991230T030000Z.zip"),
            file("slotpilot-auto-20261215T030000Z-2.zip"),
        ];
        order_backup_files(
            &mut files,
            Some("slotpilot-auto-20261215T030000Z-2.zip"),
            december_16(),
        );
        assert_eq!(
            listed(&files),
            [
                ("before-restore-20261215T120000Z.zip", false),
                ("slotpilot-auto-20261215T030000Z-2.zip", false),
                ("slotpilot-auto-20261215T030000Z.zip", false),
                ("slotpilot-before-update-20261214T180000Z.zip", false),
                ("slotpilot-auto-20261214T030000Z.zip", false),
                ("slotpilot-auto-20991231T030000Z.zip", true),
                ("slotpilot-auto-20991230T030000Z.zip", true),
            ]
        );
    }

    #[test]
    fn the_list_follows_the_clock_while_it_is_behind_as_pruning_does() {
        // Started before the clock was set: the backup just written says
        // 1970, and pruning takes the others for named later.
        let mut files = vec![
            file("slotpilot-auto-20261213T030000Z.zip"),
            file("slotpilot-auto-19700101T000012Z.zip"),
            file("slotpilot-auto-20261212T030000Z.zip"),
        ];
        order_backup_files(
            &mut files,
            Some("slotpilot-auto-19700101T000012Z.zip"),
            UNIX_EPOCH + std::time::Duration::from_secs(60),
        );
        assert_eq!(
            listed(&files),
            [
                ("slotpilot-auto-19700101T000012Z.zip", false),
                ("slotpilot-auto-20261213T030000Z.zip", true),
                ("slotpilot-auto-20261212T030000Z.zip", true),
            ]
        );
        // Once the clock is right, nothing is named later than now, and
        // the next backup prunes the one of 1970 first.
        order_backup_files(
            &mut files,
            Some("slotpilot-auto-19700101T000012Z.zip"),
            december_16(),
        );
        assert_eq!(
            listed(&files),
            [
                ("slotpilot-auto-20261213T030000Z.zip", false),
                ("slotpilot-auto-20261212T030000Z.zip", false),
                ("slotpilot-auto-19700101T000012Z.zip", false),
            ]
        );
    }

    #[test]
    fn without_a_backup_that_worked_the_clock_alone_decides() {
        let mut files = vec![
            file("before-restore-20261210T030000Z.zip"),
            file("slotpilot-auto-20991231T030000Z.zip"),
        ];
        order_backup_files(&mut files, None, december_16());
        assert_eq!(
            listed(&files),
            [
                ("before-restore-20261210T030000Z.zip", false),
                ("slotpilot-auto-20991231T030000Z.zip", true),
            ]
        );
    }

    fn data_folder() -> (tempfile::TempDir, Database) {
        let folder = tempfile::tempdir().unwrap();
        ProfileDir::new(folder.path()).create_defaults().unwrap();
        let db = Database::open(&folder.path().join(db::FILE_NAME)).unwrap();
        (folder, db)
    }

    #[test]
    fn a_backup_is_written_under_its_own_name() {
        let (data, db) = data_folder();
        let target = tempfile::tempdir().unwrap();
        let now = UNIX_EPOCH + Duration::from_secs(monday(3, 0) as u64);
        let job = AutoBackupJob {
            data_dir: data.path(),
            folder: target.path(),
            make_folder: false,
            content: Content { voices: false },
            app_version: "1.2.3",
            now,
        };
        let copy = DatabaseCopy::take(data.path(), &db).unwrap();
        assert_eq!(
            job.write(&copy).unwrap(),
            "slotpilot-auto-20261214T030000Z.zip"
        );
        assert_eq!(
            job.write(&copy).unwrap(),
            "slotpilot-auto-20261214T030000Z-2.zip"
        );
        assert_eq!(
            left(target.path()),
            [
                "slotpilot-auto-20261214T030000Z-2.zip",
                "slotpilot-auto-20261214T030000Z.zip"
            ]
        );
        let zip = fs::read(target.path().join("slotpilot-auto-20261214T030000Z.zip")).unwrap();
        let staged = crate::stage_restore(
            data.path(),
            std::io::Cursor::new(zip),
            &crate::Limits::default(),
        )
        .unwrap();
        assert!(!staged.manifest.voices);
    }

    #[test]
    fn a_missing_folder_is_reported_and_never_made_unless_it_is_the_data_folders() {
        let (data, db) = data_folder();
        let gone = data.path().join("stick");
        let copy = DatabaseCopy::take(data.path(), &db).unwrap();
        let mut job = AutoBackupJob {
            data_dir: data.path(),
            folder: &gone,
            make_folder: false,
            content: Content::default(),
            app_version: "1.2.3",
            now: SystemTime::now(),
        };
        assert!(matches!(
            job.write(&copy),
            Err(AutoBackupError::TargetMissing)
        ));
        assert!(!gone.exists());
        job.make_folder = true;
        job.write(&copy).unwrap();
        assert_eq!(backup_files(&gone, BackupFileKind::Auto).unwrap().len(), 1);
    }
}
