//! Taking over the data of another race program, read by the crate
//! `slotpilot-import` into its neutral [`Model`]: what a [`Choice`] of it
//! brings, applying it, completing what is there, and taking an import
//! back.
//!
//! Nothing here knows a source format. Every object has a key that is the
//! same in every state of the source, and each import keeps what it brings
//! of each object as a *record* (`import_records`): for a run its entries
//! and laps, for a driver only that it is needed. What is in the database
//! is always worked out from the records of all imports together
//! ([`rebuild`]): two imports of one race complete each other whichever
//! came first, an import repeated changes nothing, and taking one back
//! leaves what the others bring. `import_targets` says which object here
//! each key became, and holds how it was written: if it is different now,
//! somebody changed it, and it is not touched again.
//!
//! The preview is the import itself, done and taken back
//! ([`Database::preview_import`]), so its numbers cannot differ.

mod apply;
mod convert;
mod rebuild;
#[cfg(test)]
mod tests;
mod trial;
mod undo;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use slotpilot_import::Model;

use crate::db::{Database, DbError};
use crate::melodies::Melodies;
use crate::photos::Photos;
use crate::profile_dir::{ProfileDir, SaveError};
use crate::record::RecordError;
use crate::series::SeriesError;

pub use apply::{NameProposal, track_is_clear};
pub use trial::TrialCopy;

/// The tables of the data import.
pub(crate) const DATA_IMPORT: &str = "
CREATE TABLE imports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- The id of the source format.
    format TEXT NOT NULL,
    -- Unix milliseconds, UTC.
    made_at INTEGER NOT NULL,
    made_by TEXT,
    -- The time zone its local times were turned to UTC with.
    zone TEXT NOT NULL,
    -- The backup made before.
    backup TEXT,
    -- What was chosen and what it did, as JSON.
    choice TEXT NOT NULL,
    report TEXT NOT NULL
) STRICT;

-- What an import brings of each object, by the key of the object.
CREATE TABLE import_records (
    import INTEGER NOT NULL REFERENCES imports (id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    key TEXT NOT NULL,
    content TEXT NOT NULL,
    PRIMARY KEY (kind, key, import)
) STRICT;
CREATE INDEX import_records_import ON import_records (import);

-- What the imports made here of an object: its id, a hash of the records it
-- was made of, and one of how it was written.
CREATE TABLE import_targets (
    kind TEXT NOT NULL,
    key TEXT NOT NULL,
    target TEXT NOT NULL,
    records TEXT NOT NULL,
    written TEXT NOT NULL,
    PRIMARY KEY (kind, key)
) STRICT;

-- What a name or a track was mapped to last, to propose it again; JSON.
CREATE TABLE import_mappings (
    kind TEXT NOT NULL CHECK (kind IN ('name', 'track')),
    key TEXT NOT NULL,
    mapping TEXT NOT NULL,
    PRIMARY KEY (kind, key)
) STRICT;
";

/// A kind of data an import can bring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ImportKind {
    /// Drivers and teams.
    Names,
    Cars,
    Tracks,
    /// Race profiles.
    Templates,
    PointsTables,
    /// Runs with a result: races, and qualifying and practice beside them.
    Races,
    /// Laps without a result, such as practice.
    Laps,
    Series,
}

/// What a name of the source becomes here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "as", rename_all = "snake_case", deny_unknown_fields)]
pub enum NameTarget {
    /// A driver of its own.
    Driver {},
    /// A team of its own, without members.
    Team {},
    /// The same as another name of the source, by its key.
    SameAs { name: String },
    /// A driver there already.
    ExistingDriver { driver: i64 },
    /// A team there already.
    ExistingTeam { team: i64 },
    /// Nobody: "unknown" in the races.
    LeaveOut {},
}

/// What a track of the source becomes here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "as", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrackTarget {
    /// A track profile there already, by id.
    Existing { track: String },
    /// A new track profile.
    New {},
    /// Only its name, in the results.
    NameOnly {},
}

/// What to take of a source, and what its names become. Names and tracks
/// left out become what is proposed for them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ImportChoice))]
#[serde(default, deny_unknown_fields)]
pub struct Choice {
    pub kinds: BTreeSet<ImportKind>,
    /// Only what was driven on or after this day, `YYYY-MM-DD`, as the
    /// source has it.
    pub from: Option<String>,
    /// Only what was driven on or before this day.
    pub to: Option<String>,
    /// Only races in which one of these names drove, and laps of theirs, by
    /// key; empty: all.
    pub drivers: BTreeSet<String>,
    /// Races not to take, by key.
    pub without: BTreeSet<String>,
    /// Races to bring again although their result was deleted here.
    pub again: BTreeSet<String>,
    /// By key of the name.
    pub names: BTreeMap<String, NameTarget>,
    /// By key of the track.
    pub tracks: BTreeMap<String, TrackTarget>,
    /// The tracks whose laps count for records here, by key, with the
    /// shortest credible lap time in ms; only a track mapped to a track
    /// profile.
    pub records: BTreeMap<String, u32>,
}

/// Why a choice cannot be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceProblem {
    /// `from` or `to` is no day.
    NoDay,
    /// A name or track mapped is not in the source.
    UnknownKey,
    /// A name is the same as itself, directly or by way of others.
    NameCircle,
    UnknownDriver,
    UnknownTeam,
    /// No such track profile.
    UnknownTrack,
    /// Too little is known of a track for a new track profile.
    TrackNotClear,
    /// Records need a track profile and a shortest lap time above 0.
    Records,
}

/// Why an import or taking one back failed; nothing was changed then.
#[derive(Debug)]
pub enum DataImportError {
    Choice(ChoiceProblem),
    UnknownImport,
    /// A record of an import made before cannot be read. Going on without it
    /// would delete what it brought. Taking back `import` itself works.
    Damaged {
        import: i64,
        /// Its kind and key.
        record: String,
        error: serde_json::Error,
    },
    /// Something the import made was refused; that is a mistake in here.
    Refused(String),
    Io(std::io::Error),
    Db(DbError),
}

impl fmt::Display for DataImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Choice(problem) => write!(f, "the choice cannot be applied: {problem:?}"),
            Self::UnknownImport => write!(f, "no such import"),
            Self::Damaged {
                import,
                record,
                error,
            } => write!(
                f,
                "the record {record} of the import {import} cannot be read: {error}"
            ),
            Self::Refused(what) => write!(f, "refused: {what}"),
            Self::Io(error) => write!(f, "{error}"),
            Self::Db(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for DataImportError {}

impl From<DbError> for DataImportError {
    fn from(error: DbError) -> Self {
        Self::Db(error)
    }
}

impl From<rusqlite::Error> for DataImportError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Db(error.into())
    }
}

impl From<ChoiceProblem> for DataImportError {
    fn from(problem: ChoiceProblem) -> Self {
        Self::Choice(problem)
    }
}

impl From<RecordError> for DataImportError {
    fn from(error: RecordError) -> Self {
        match error {
            RecordError::Db(error) => Self::Db(error),
            RecordError::Io(error) => Self::Io(error),
            other => Self::Refused(other.to_string()),
        }
    }
}

impl From<SeriesError> for DataImportError {
    fn from(error: SeriesError) -> Self {
        match error {
            SeriesError::Db(error) => Self::Db(error),
            other => Self::Refused(format!("{other:?}")),
        }
    }
}

impl From<SaveError> for DataImportError {
    fn from(error: SaveError) -> Self {
        match error {
            SaveError::Io(error) => Self::Io(error),
            other => Self::Refused(other.to_string()),
        }
    }
}

/// What became, or would become, of an object of the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ImportStatus))]
#[serde(rename_all = "snake_case")]
pub enum Status {
    New,
    /// There already, but it gets lanes or laps it did not have.
    Completed,
    /// There already as it is in the source.
    There,
    /// There already and changed here since; it stays as it is.
    Changed,
    /// Brought before and deleted here since; it stays deleted.
    Deleted,
    /// Taken back.
    Removed,
}

/// How many objects of a kind became what.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ImportTally))]
#[serde(default)]
pub struct Tally {
    pub new: usize,
    pub completed: usize,
    pub there: usize,
    /// Changed here since, so left as they are; taking back: races removed
    /// that were corrected or penalised here or are in a round of another
    /// series, and overall results of race days, which are not in `removed`.
    pub changed: usize,
    /// Deleted here since, so left out.
    pub deleted: usize,
    /// Taken back.
    pub removed: usize,
}

impl Tally {
    fn count(&mut self, status: Status) {
        *match status {
            Status::New => &mut self.new,
            Status::Completed => &mut self.completed,
            Status::There => &mut self.there,
            Status::Changed => &mut self.changed,
            Status::Deleted => &mut self.deleted,
            Status::Removed => &mut self.removed,
        } += 1;
    }
}

/// What an import does not take as it is in the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Misfit {
    /// Laps whose day, track and kind are lost: left out.
    LapsWithoutSession,
    /// A race with more entries than a result may have: left out.
    TooManyEntries,
    /// The inputs and outputs of a new track profile are not wired: which
    /// pin switches what cannot be told for certain.
    TrackNotWired,
    /// A template never named: left out.
    TemplateWithoutName,
    /// A template that ends by laps or time, whichever comes first, or not
    /// at all: left out.
    TemplateEnd,
    /// Its track, drivers, lanes and points table are no part of a race
    /// profile.
    TemplateParts,
    /// Its settings differ from those an earlier import brought, which stay.
    TemplateDiffers,
    /// Points below 0, too high or for too many places: left out.
    PointsTable,
    /// No points table gives the points of a race day's standings, or two
    /// share a place: the day is left out of the series.
    DayPoints,
    /// Drivers and teams, or somebody left out, in one race day: a series
    /// has only the one or the other, so the day is left out.
    DayEntrants,
    /// A race day without standings or without any race taken: left out of
    /// the series.
    DayEmpty,
    /// The series here is closed: nothing was added.
    SeriesClosed,
}

/// Something the import does not take as it is.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ImportMisfit))]
pub struct Note {
    pub what: Misfit,
    /// The track, template, points table or series it is about, if one.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub name: Option<String>,
    pub count: usize,
}

/// Why something an import made stays when it is taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum KeptBecause {
    /// Something else uses it by now.
    Used,
    /// It was changed since.
    Changed,
}

/// Something an import made that stays when it is taken back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ImportKept))]
pub struct Kept {
    pub kind: ImportKind,
    pub name: String,
    pub because: KeptBecause,
}

/// What an import did, or would do.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ImportReport))]
#[serde(default)]
pub struct Report {
    /// By kind of data; races one by one, whatever results they have.
    pub kinds: BTreeMap<ImportKind, Tally>,
    /// Laps more in the lap log than before, below 0 if fewer.
    pub laps: i64,
    /// What it does not take as it is.
    pub notes: Vec<Note>,
    /// Taking back: what stays.
    pub kept: Vec<Kept>,
}

impl Report {
    fn count(&mut self, kind: ImportKind, status: Status) {
        self.kinds.entry(kind).or_default().count(status);
    }

    fn note(&mut self, what: Misfit, name: Option<&str>, count: usize) {
        if count == 0 {
            return;
        }
        let known = self
            .notes
            .iter_mut()
            .find(|note| note.what == what && note.name.as_deref() == name);
        match known {
            Some(note) => note.count += count,
            None => self.notes.push(Note {
                what,
                name: name.map(str::to_owned),
                count,
            }),
        }
    }
}

/// An import applied, or tried out.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub import: i64,
    pub report: Report,
    /// What became of each race, by key.
    pub races: BTreeMap<String, Status>,
    /// The keys of the names that occur in what was chosen.
    pub names: BTreeSet<String>,
}

/// The files beside the database an import looks at or changes.
#[derive(Clone, Copy)]
pub struct ImportFiles<'a> {
    pub profiles: &'a ProfileDir,
    pub photos: &'a Photos,
    pub melodies: &'a Melodies,
    /// The ids of the track and the race profile chosen now.
    pub chosen: (&'a str, &'a str),
    /// Who and what is chosen for the next run.
    pub field: &'a InField,
}

/// The ids of the drivers, teams and cars chosen for the next run.
#[derive(Debug, Clone, Default)]
pub struct InField {
    pub drivers: BTreeSet<i64>,
    pub teams: BTreeSet<i64>,
    pub cars: BTreeSet<i64>,
}

/// What is kept of an import beside what it brings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportHead {
    /// The id of the source format.
    pub format: String,
    /// Unix milliseconds.
    pub made_at: i64,
    pub made_by: Option<String>,
    /// The name of the computer's time zone.
    pub zone: String,
    /// The name of the backup made before.
    pub backup: Option<String>,
}

/// An import made.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedImport {
    pub id: i64,
    pub head: ImportHead,
    pub choice: Choice,
    pub report: Report,
}

/// What ends a trial, so that it leaves nothing.
enum Tried {
    Done,
    Failed(DataImportError),
}

impl From<DbError> for Tried {
    fn from(error: DbError) -> Self {
        Self::Failed(error.into())
    }
}

impl Database {
    /// What [`apply_import`](Self::apply_import) would do: it is done, and
    /// taken back.
    pub fn preview_import(
        &self,
        model: &Model,
        choice: &Choice,
        files: ImportFiles<'_>,
    ) -> Result<Applied, DataImportError> {
        self.try_out(|db| {
            let mut trial = apply::Apply::new(db, model, choice, files, true)?;
            trial.run(&ImportHead::default(), &|_, _| ())
        })
    }

    /// Brings what `choice` takes of `model` into the database: all of it
    /// or nothing. `progress` hears how much of it is done.
    pub fn apply_import(
        &self,
        model: &Model,
        choice: &Choice,
        head: &ImportHead,
        files: ImportFiles<'_>,
        progress: &dyn Fn(usize, usize),
    ) -> Result<Applied, DataImportError> {
        let mut made = Vec::new();
        let outcome = self.atomically(|db| {
            let mut apply = apply::Apply::new(db, model, choice, files, false)?;
            let applied = apply.run(head, progress);
            made = std::mem::take(&mut apply.made_files);
            applied
        });
        if outcome.is_err() {
            for (kind, id) in made {
                if let Err(error) = files.profiles.delete(kind, &id) {
                    tracing::warn!("the profile {id} of a failed import stays: {error}");
                }
            }
        }
        outcome
    }

    /// Does `work` and takes all it changes back.
    fn try_out<T>(
        &self,
        work: impl FnOnce(&Self) -> Result<T, DataImportError>,
    ) -> Result<T, DataImportError> {
        let mut done = None;
        let tried: Result<(), Tried> = self.atomically(|db| {
            done = Some(work(db).map_err(Tried::Failed)?);
            Err(Tried::Done)
        });
        match (tried, done) {
            (Err(Tried::Failed(error)), _) => Err(error),
            (_, Some(done)) => Ok(done),
            _ => Err(DataImportError::Refused(
                "a trial without an end".to_owned(),
            )),
        }
    }

    /// The imports made and not taken back, newest first.
    pub fn imports(&self) -> Result<Vec<SavedImport>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT id, format, made_at, made_by, zone, backup, choice, report
             FROM imports ORDER BY id DESC",
        )?;
        let imports = statement
            .query_map([], |row| {
                let choice: String = row.get(6)?;
                let report: String = row.get(7)?;
                Ok(SavedImport {
                    id: row.get(0)?,
                    head: ImportHead {
                        format: row.get(1)?,
                        made_at: row.get(2)?,
                        made_by: row.get(3)?,
                        zone: row.get(4)?,
                        backup: row.get(5)?,
                    },
                    choice: serde_json::from_str(&choice).unwrap_or_default(),
                    report: serde_json::from_str(&report).unwrap_or_default(),
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(imports)
    }

    /// How far the computer's time zone is from UTC now, e.g. `UTC+01:00`.
    pub fn utc_offset(&self) -> Result<String, DbError> {
        let minutes: i64 = self.conn().query_row(
            "SELECT CAST(round((julianday('now', 'localtime') - julianday('now')) * 1440)
                 AS INTEGER)",
            [],
            |row| row.get(0),
        )?;
        let sign = if minutes < 0 { '-' } else { '+' };
        let minutes = minutes.abs();
        Ok(format!("UTC{sign}{:02}:{:02}", minutes / 60, minutes % 60))
    }

    /// What the object `key` of `kind` became here, if an import made it.
    fn import_target(&self, kind: &str, key: &str) -> Result<Option<Target>, DbError> {
        Ok(self
            .conn()
            .prepare_cached(
                "SELECT target, records, written FROM import_targets WHERE kind = ?1 AND key = ?2",
            )?
            .query_row([kind, key], |row| {
                Ok(Target {
                    id: row.get(0)?,
                    records: row.get(1)?,
                    written: row.get(2)?,
                })
            })
            .optional()?)
    }

    fn set_import_target(&self, kind: &str, key: &str, target: &Target) -> Result<(), DbError> {
        self.conn()
            .prepare_cached(
                "INSERT INTO import_targets (kind, key, target, records, written)
                 VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (kind, key) DO UPDATE SET
                 target = excluded.target, records = excluded.records, written = excluded.written",
            )?
            .execute(params![
                kind,
                key,
                target.id,
                target.records,
                target.written
            ])?;
        Ok(())
    }

    fn forget_import_target(&self, kind: &str, key: &str) -> Result<(), DbError> {
        self.conn()
            .prepare_cached("DELETE FROM import_targets WHERE kind = ?1 AND key = ?2")?
            .execute([kind, key])?;
        Ok(())
    }
}

/// What an object became here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Target {
    id: String,
    /// A hash of what the imports bring of it.
    records: String,
    /// A hash of how it was written.
    written: String,
}

impl Target {
    /// Its id as the database has it; 0, which nothing has, if it is none.
    fn number(&self) -> i64 {
        self.id.parse().unwrap_or(0)
    }
}

/// A hash of `text`, to see whether it changed.
fn hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("plain data serializes")
}
