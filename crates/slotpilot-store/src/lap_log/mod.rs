//! The lap log: every lap driven on the track, one row each, with who
//! drove it in what and all that was known of it then; beside it the
//! passes that did not count, with their reason.
//!
//! Laps hang on a *drive* (`lap_drives`): a practice, a qualifying, a race
//! or one heat of a race in heats, one attempt each (a heat driven again is
//! another drive), or free driving; later also laps of an import. The drive
//! says what became of its laps ([`DriveState`]) and where they come from
//! ([`LapOrigin`]).
//!
//! The rule everything here keeps: the counted laps of a drive are exactly
//! the laps of its saved result. That is so because they are always written
//! from the result, in the transaction that saves, changes or deletes it
//! ([`project`]); what the result does not hold (when each lap ended, the
//! place, the device) comes from [`LapNotes`]. The laps a run under way
//! writes meanwhile ([`Database::log_laps`]) are replaced then. If only the
//! log cannot be written, the result is saved all the same and stays marked
//! as due (`results.lap_log`), and [`Database::take_over_results`] makes up
//! for it, as it does for the results of versions without a lap log.

mod delete;
mod free;
mod notes;
mod past;
mod project;
mod query;
#[cfg(test)]
mod query_tests;
mod sums;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{ErrorCode, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::calendar::Day;
use crate::db::{Database, DbError};
use crate::result_bounds::read_document;
use crate::results::{RaceResult, ResultId, ResultKind, ResultRound, results_touched};

pub(crate) use delete::LAPS_DELETED;
pub use delete::LapsDeleted;
pub use free::{FreeLap, FreeLaps};
pub use notes::{DrivenLap, LapNotes, LapStint, PassReason, UncountedPass};
use project::{LapRow, PassRow, Rows, project};
pub use query::{
    EarlyPasses, LAPS_CSV_COLUMNS, LapCursor, LapDriver, LapFilter, LapKind, LapProfile, LapRef,
    LapState, LapTotals, LapsRead, LoggedLap, PassesCounted, TrackLane,
};
pub(crate) use sums::LapSum;
pub use sums::{LAP_ROWS_STEP, LapDrives, LapPlace, LapRows, LapSums, SumUp, UsualLaps};

/// The tables of the lap log. Times are Unix milliseconds in UTC, lengths
/// millimetres; what is not known is NULL.
pub(crate) const LAP_LOG: &str = "
-- What the lap log has of a result: 0 not yet, 1 its laps, 2 left out (the
-- overall result of a race in heats, a run on the simulator, a result
-- imported from another installation).
ALTER TABLE results
    ADD COLUMN lap_log INTEGER NOT NULL DEFAULT 0 CHECK (lap_log IN (0, 1, 2));
CREATE INDEX results_lap_log_due ON results (id) WHERE lap_log = 0;

CREATE TABLE lap_drives (
    -- In the order driven here, also while the computer's clock is wrong;
    -- only laps taken over or imported come later than they were driven.
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run TEXT,
    -- The heat of a race in heats, counting from 1, and its round.
    heat INTEGER,
    round TEXT CHECK (round IN ('heats', 'final', 'bracket')),
    result INTEGER REFERENCES results (id) ON DELETE SET NULL,
    kind TEXT NOT NULL CHECK (kind IN ('practice', 'qualifying', 'race', 'mini', 'free')),
    state TEXT NOT NULL CHECK (state IN
        ('under_way', 'counted', 'discarded', 'restarted', 'deleted', 'free')),
    origin TEXT NOT NULL CHECK (origin IN ('measured', 'taken_over', 'imported')),
    -- The import that brought it, to take it back.
    import INTEGER,
    started_at INTEGER,
    ended_at INTEGER,
    -- It began before the drive before it ended: the computer's clock was
    -- wrong.
    clock_behind INTEGER NOT NULL DEFAULT 0 CHECK (clock_behind IN (0, 1)),
    track TEXT,
    track_name TEXT,
    race_profile TEXT,
    race_name TEXT,
    -- By track lane, as a JSON array.
    lane_lengths_mm TEXT
) STRICT;
CREATE INDEX lap_drives_run ON lap_drives (run, heat);
CREATE INDEX lap_drives_result ON lap_drives (result) WHERE result IS NOT NULL;
CREATE INDEX lap_drives_import ON lap_drives (import) WHERE import IS NOT NULL;
CREATE INDEX lap_drives_under_way ON lap_drives (id) WHERE state = 'under_way';

CREATE TABLE laps (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    drive INTEGER NOT NULL REFERENCES lap_drives (id) ON DELETE CASCADE,
    -- Whose laps of the drive belong together, counting from 1: the lane,
    -- or the driver where several drive on one lane after each other.
    entry INTEGER NOT NULL,
    lane INTEGER,
    -- The lap as the result counts it and as driven (NULL for a lap race
    -- control added), both counting from 1.
    number INTEGER,
    driven INTEGER,
    -- More than one for laps known only as a number, without times.
    laps INTEGER NOT NULL DEFAULT 1 CHECK (laps > 0),
    -- 0 for a lap taken off, by a penalty or by hand.
    counted INTEGER NOT NULL DEFAULT 1 CHECK (counted IN (0, 1)),
    -- When it ended; where that is not known (`time_known` 0), when its
    -- drive began.
    ended_at INTEGER NOT NULL,
    time_known INTEGER NOT NULL DEFAULT 1 CHECK (time_known IN (0, 1)),
    clock_ms INTEGER,
    time_ms INTEGER,
    -- How long the run was paused during the lap.
    paused_ms INTEGER,
    -- A JSON array, null for a sector not timed.
    sectors_ms TEXT,
    speed_mm_s INTEGER,
    driver INTEGER REFERENCES drivers (id) ON DELETE SET NULL,
    team INTEGER REFERENCES teams (id) ON DELETE SET NULL,
    car INTEGER REFERENCES cars (id) ON DELETE SET NULL,
    scale INTEGER,
    length_mm INTEGER,
    device TEXT,
    place INTEGER,
    -- In percent as the lap ended.
    fuel REAL,
    tires REAL,
    tire_type TEXT CHECK (tire_type IN ('slick', 'rain')),
    -- By driving style: the factor on what a lap uses normally.
    pace REAL,
    rain INTEGER CHECK (rain IN (0, 1)),
    pit_stop INTEGER CHECK (pit_stop IN (0, 1)),
    -- Counted with a penalty (empty tank, worn or wrong tires).
    penalised INTEGER CHECK (penalised IN (0, 1)),
    last INTEGER NOT NULL DEFAULT 0 CHECK (last IN (0, 1)),
    disqualified INTEGER NOT NULL DEFAULT 0 CHECK (disqualified IN (0, 1))
) STRICT;
CREATE INDEX laps_drive ON laps (drive);
CREATE INDEX laps_ended_at ON laps (ended_at);
CREATE INDEX laps_driver ON laps (driver, ended_at) WHERE driver IS NOT NULL;
CREATE INDEX laps_team ON laps (team) WHERE team IS NOT NULL;
CREATE INDEX laps_car ON laps (car) WHERE car IS NOT NULL;

-- Passes at start/finish that made no lap.
CREATE TABLE lap_passes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    drive INTEGER NOT NULL REFERENCES lap_drives (id) ON DELETE CASCADE,
    entry INTEGER,
    lane INTEGER,
    at INTEGER NOT NULL,
    time_known INTEGER NOT NULL DEFAULT 1 CHECK (time_known IN (0, 1)),
    clock_ms INTEGER,
    -- As a result names what became of a pass, or `removed` for a lap race
    -- control struck, which `driven` and `place` are of.
    reason TEXT NOT NULL,
    device TEXT,
    -- Since the pass before it on the lane.
    gap_ms INTEGER,
    driven INTEGER,
    place INTEGER
) STRICT;
CREATE INDEX lap_passes_drive ON lap_passes (drive);
CREATE INDEX lap_passes_at ON lap_passes (at);

-- What stays of laps deleted for good, so the totals of the track do not
-- change: the totals are those of the laps kept and these added up.
CREATE TABLE lap_day_totals (
    -- The day as the computer's time zone had it, `2026-12-24`.
    day TEXT NOT NULL,
    -- Empty, and lane 0, if unknown.
    track TEXT NOT NULL,
    lane INTEGER NOT NULL,
    kind TEXT NOT NULL,
    laps INTEGER NOT NULL,
    -- Those of them that counted.
    counted INTEGER NOT NULL,
    time_ms INTEGER NOT NULL,
    distance_mm INTEGER NOT NULL,
    -- Those of them whose lane length was not known.
    without_length INTEGER NOT NULL,
    PRIMARY KEY (day, track, lane, kind)
) STRICT, WITHOUT ROWID;

-- The laps with their drive and what became of each: `deducted` for a lap
-- taken off in a drive that counts, else what became of the drive. Count
-- laps as `sum(laps)`.
CREATE VIEW lap_log AS
SELECT laps.*,
    CASE WHEN lap_drives.state = 'counted' AND laps.counted = 0
        THEN 'deducted' ELSE lap_drives.state END AS state,
    lap_drives.kind, lap_drives.origin, lap_drives.import, lap_drives.run,
    lap_drives.heat, lap_drives.result, lap_drives.track,
    lap_drives.track_name, lap_drives.race_profile, lap_drives.race_name,
    lap_drives.started_at, lap_drives.clock_behind
FROM laps JOIN lap_drives ON lap_drives.id = laps.drive;
";

/// Which laps are off pace: they count, but their times say nothing about
/// the driving. Of the laps logged before none was known to be one.
pub(crate) const LAPS_OFF_PACE: &str = "
ALTER TABLE laps
    ADD COLUMN off_pace INTEGER NOT NULL DEFAULT 0 CHECK (off_pace IN (0, 1));
";

/// What became of a drive, and so of its laps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveState {
    /// Still driven, or not decided yet after a crash.
    UnderWay,
    /// Its result is saved: its laps count, but for those taken off.
    Counted,
    /// Race control threw it away.
    Discarded,
    /// Race control restarted the run.
    Restarted,
    /// Its result was deleted.
    Deleted,
    /// Driven while nothing was measured.
    Free,
}

impl DriveState {
    pub fn name(self) -> &'static str {
        match self {
            Self::UnderWay => "under_way",
            Self::Counted => "counted",
            Self::Discarded => "discarded",
            Self::Restarted => "restarted",
            Self::Deleted => "deleted",
            Self::Free => "free",
        }
    }
}

/// Where the laps of a drive come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum LapOrigin {
    /// Measured here as they were driven.
    Measured,
    /// Taken over from a result saved before there was a lap log.
    TakenOver,
    /// Brought by an import.
    Imported,
}

impl LapOrigin {
    fn name(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::TakenOver => "taken_over",
            Self::Imported => "imported",
        }
    }
}

/// What a drive is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveHead {
    /// The heat of a race in heats, counting from 1, and its round.
    pub heat: Option<(usize, ResultRound)>,
    pub kind: &'static str,
    pub started_ms: Option<i64>,
    /// Id and name of the track profile.
    pub track: (String, String),
    /// Id and name of the race profile, empty for a mini race.
    pub race_profile: (String, String),
}

impl DriveHead {
    /// The drive `result` is of.
    pub fn of(result: &RaceResult) -> Self {
        Self {
            heat: result.heat.map(|heat| (heat.number, heat.round)),
            kind: match result.kind {
                ResultKind::Practice => "practice",
                ResultKind::Qualifying => "qualifying",
                _ if result.mini => "mini",
                _ => "race",
            },
            started_ms: utc_millis(&result.started_at),
            track: (result.track.id.clone(), result.track.name.clone()),
            race_profile: (
                result.race_profile.id.clone(),
                result.race_profile.name.clone(),
            ),
        }
    }

    fn heat_number(&self) -> Option<usize> {
        self.heat.map(|(number, _)| number)
    }
}

/// Laps and passes a run under way has driven since the last batch.
#[derive(Debug, Clone, PartialEq)]
pub struct LapBatch {
    pub run: String,
    pub head: DriveHead,
    /// The first batch of the drive since the service holds it: whatever
    /// was written of it before (by the service before a crash) goes, since
    /// this batch has it again.
    pub first: bool,
    /// Only what is new.
    pub notes: LapNotes,
}

/// Counts every change to the lap log of any database opened by this
/// process, and every database opened (a restore opens another).
static LAPS_STAMP: AtomicU64 = AtomicU64::new(0);

/// Notes that the lap log may have changed.
pub(crate) fn laps_touched() {
    LAPS_STAMP.fetch_add(1, Ordering::Relaxed);
}

/// Whether laps could be written to the lap log, where the results are kept
/// (or deleted) all the same.
pub type LapsKept = Result<(), DbError>;

/// A result saved, and whether its laps are in the lap log.
#[derive(Debug)]
pub struct SavedWithLaps {
    pub id: ResultId,
    /// The error that kept them out; the result is saved all the same and
    /// its laps are taken over later.
    pub laps: LapsKept,
}

/// A run thrown away, and whether its laps are in the lap log.
#[derive(Debug)]
pub struct Forgotten {
    pub laps: LapsKept,
    /// Its results whose laps were not in the log before: if `laps` failed,
    /// what [`Database::keep_thrown_away`] needs to try again.
    pub due: Vec<RaceResult>,
    /// Whether what was handed over as under way was not in the log either.
    pub under_way_due: bool,
}

/// What one step of taking over results did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TakenOver {
    /// Results looked at, those left out included.
    pub results: usize,
    /// Rows written.
    pub laps: usize,
    /// Results are left to take over.
    pub more: bool,
}

/// The most results one step of taking over looks at.
const TAKE_OVER_RESULTS: usize = 100;

impl Database {
    /// A number that changes whenever the lap log may have changed (written
    /// or deleted through this process, a driver, car or team of it
    /// deleted, or another database opened), so what is worked out from it
    /// can be kept until it does. While cars drive that is every few
    /// seconds.
    pub fn laps_stamp(&self) -> u64 {
        LAPS_STAMP.load(Ordering::Relaxed)
    }

    /// Writes laps of a run under way.
    pub fn log_laps(&self, batch: &LapBatch) -> Result<(), DbError> {
        self.atomically(|db| {
            let heat = batch.head.heat_number();
            let drive = db.under_way_drive(&batch.run, heat)?;
            let drive = match drive {
                Some(drive) => drive,
                None => db.insert_drive(
                    Some(&batch.run),
                    &batch.head,
                    DriveState::UnderWay,
                    LapOrigin::Measured,
                )?,
            };
            if batch.first {
                db.clear_drive(drive)?;
            }
            db.set_lane_lengths(drive, &batch.notes.lane_lengths_mm)?;
            db.insert_rows(drive, &project::as_driven(&batch.notes, &batch.head))
        })
    }

    /// Saves `result` as part of `run` as
    /// [`save_or_replace_result`](Self::save_or_replace_result) does, with
    /// its laps and what `notes` know of them; without notes (a run on the
    /// simulator) its laps are left out for good.
    pub fn save_run_result(
        &self,
        run: &str,
        result: &RaceResult,
        notes: Option<&LapNotes>,
    ) -> Result<SavedWithLaps, DbError> {
        self.atomically(|db| {
            let existing = db
                .run_results(run)?
                .into_iter()
                .find(|saved| saved.result.kind == result.kind && saved.result.heat == result.heat);
            let id = match existing {
                Some(saved) => {
                    db.replace_document(saved.id, result)?;
                    saved.id
                }
                None => db.save_result(run, result)?,
            };
            let laps = match notes {
                Some(notes) => db.log_or_leave_due(id, run, result, Some(notes)),
                None => db.set_logged(id, Logged::LeftOut),
            };
            Ok(SavedWithLaps { id, laps })
        })
    }

    /// Race control threw `run` away or restarted it: its results are
    /// deleted, its laps stay as `state`. `under_way` is the heat (or the
    /// run) not saved yet, as a result so far. If only the lap log cannot
    /// be written, the results go all the same;
    /// [`keep_thrown_away`](Self::keep_thrown_away) makes up for it.
    pub fn forget_run(
        &self,
        run: &str,
        state: DriveState,
        under_way: Option<(&RaceResult, &LapNotes)>,
    ) -> Result<Forgotten, DbError> {
        self.atomically(|db| {
            let mut due = Vec::new();
            let mut under_way = under_way;
            for saved in db.run_results(run)? {
                let drive = db.drive_of(saved.id, run, &saved.result)?;
                let gone = drive.map_or(Ok(false), |drive| db.laps_are_deleted(drive))?;
                let is_due = !gone && db.logged(saved.id)? == Logged::Due;
                let same = under_way.is_some_and(|(result, _)| {
                    saved.result.kind == result.kind && saved.result.heat == result.heat
                });
                if same && !is_due {
                    under_way = None;
                } else if is_due && !same {
                    due.push(saved.result);
                }
            }
            let laps = db.keep_thrown_away(run, state, &due, under_way);
            db.delete_results_of(run)?;
            Ok(Forgotten {
                laps,
                due,
                under_way_due: under_way.is_some(),
            })
        })
    }

    /// Keeps the laps of `run`, thrown away, as `state`: those the log has
    /// of it, those of its results not in the log yet (`due`) and of what
    /// was not saved (`under_way`).
    pub fn keep_thrown_away(
        &self,
        run: &str,
        state: DriveState,
        due: &[RaceResult],
        under_way: Option<(&RaceResult, &LapNotes)>,
    ) -> LapsKept {
        self.atomically(|db| {
            for result in due.iter().filter(|due| due.kind != ResultKind::Meeting) {
                let mut notes = LapNotes::of_result(result);
                let heat = result.heat.map(|heat| heat.number);
                if let Some(drive) = db.under_way_drive(run, heat)? {
                    notes = notes.overlaid(db.stored_notes(drive)?);
                }
                if let Some(drive) = db.log_unsaved(run, result, &notes)? {
                    db.set_drive_state(drive, state)?;
                }
            }
            if let Some((result, notes)) = under_way {
                db.log_unsaved(run, result, notes)?;
            }
            laps_touched();
            db.conn().execute(
                "UPDATE lap_drives SET state = ?2
                 WHERE run = ?1 AND state IN ('under_way', 'counted')",
                params![run, state.name()],
            )?;
            Ok(())
        })
    }

    /// Race control threw a heat of `run` away, to be driven again: its
    /// laps stay as discarded. `heat` is the heat as a result so far. Asked
    /// for again, as a replay of the journal does, it changes nothing.
    pub fn discard_heat_laps(
        &self,
        run: &str,
        heat: &RaceResult,
        notes: &LapNotes,
    ) -> Result<(), DbError> {
        self.atomically(|db| {
            let head = DriveHead::of(heat);
            let kept: bool = db.conn().query_row(
                "SELECT EXISTS (SELECT 1 FROM lap_drives WHERE run = ?1 AND heat IS ?2
                     AND state IN ('discarded', 'restarted') AND started_at IS ?3)",
                params![run, head.heat_number(), head.started_ms],
                |row| row.get(0),
            )?;
            if kept {
                return Ok(());
            }
            if let Some(drive) = db.log_unsaved(run, heat, notes)? {
                db.set_drive_state(drive, DriveState::Discarded)?;
            }
            Ok(())
        })
    }

    /// Marks what is left of runs under way as discarded, but for `run`,
    /// which may go on: at the start of the service, for runs a crash
    /// ended that cannot be continued.
    pub fn discard_unfinished_laps(&self, run: Option<&str>) -> Result<usize, DbError> {
        laps_touched();
        // Deleted while the log could not be written.
        self.conn().execute(
            "UPDATE lap_drives SET state = 'deleted'
             WHERE state = 'counted' AND result IS NULL AND origin <> 'imported'",
            [],
        )?;
        Ok(self.conn().execute(
            "UPDATE lap_drives SET state = 'discarded'
             WHERE state = 'under_way' AND run IS NOT ?1
             AND NOT EXISTS (SELECT 1 FROM results
                 WHERE results.run = lap_drives.run AND results.lap_log = 0)",
            [run],
        )?)
    }

    /// Whether laps of saved results are still to be taken over.
    pub fn results_to_take_over(&self) -> Result<bool, DbError> {
        Ok(self.conn().query_row(
            "SELECT EXISTS (SELECT 1 FROM results WHERE lap_log = 0)",
            [],
            |row| row.get(0),
        )?)
    }

    /// Takes the laps of saved results that are not in the lap log over
    /// into it, oldest first, until about `laps` were written: all of this
    /// step or nothing, so it can stop at any time and go on later.
    /// `simulated` says which results are of runs on the simulator; they
    /// are left out, as are those imported from another installation,
    /// whose laps were not driven on this track.
    pub fn take_over_results(
        &self,
        laps: usize,
        simulated: impl Fn(&RaceResult) -> bool,
    ) -> Result<TakenOver, DbError> {
        self.atomically(|db| {
            let mut done = TakenOver::default();
            while done.laps < laps && done.results < TAKE_OVER_RESULTS {
                let next: Option<(i64, String, String, bool)> = db
                    .conn()
                    .prepare_cached(
                        "SELECT id, run, document, imported FROM results
                         WHERE lap_log = 0 ORDER BY id LIMIT 1",
                    )?
                    .query_row([], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                    })
                    .optional()?;
                let Some((id, run, document, imported)) = next else {
                    return Ok(done);
                };
                let id = ResultId(id);
                done.results += 1;
                let result: RaceResult = match read_document(&document) {
                    Ok(result) => result,
                    Err(error) => {
                        tracing::warn!("result {} is not read, nor its laps: {error}", id.0);
                        db.set_logged(id, Logged::LeftOut)?;
                        continue;
                    }
                };
                // Laps of it here already are of a run whose log failed.
                let known = db.drive_of(id, &run, &result)?.is_some();
                if !known && (imported || simulated(&result)) {
                    db.set_logged(id, Logged::LeftOut)?;
                    continue;
                }
                match db.atomically(|db| db.log_result(id, &run, &result, None)) {
                    Ok(rows) => done.laps += rows,
                    Err(DbError::Sqlite(error))
                        if error.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) =>
                    {
                        tracing::error!("the laps of result {} are not taken over: {error}", id.0);
                        db.set_logged(id, Logged::LeftOut)?;
                    }
                    Err(error) => return Err(error),
                }
            }
            done.more = db.results_to_take_over()?;
            Ok(done)
        })
    }

    /// How many laps the lap log has in each state, by its name.
    pub fn lap_counts(&self) -> Result<BTreeMap<String, u64>, DbError> {
        let counts = self
            .conn()
            .prepare("SELECT state, sum(laps) FROM lap_log GROUP BY state")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        Ok(counts)
    }

    /// Result `id` was changed: brings its laps in line. A result whose
    /// laps are left out or still due is not touched.
    pub(crate) fn relog_result(&self, id: ResultId, result: &RaceResult) -> Result<(), DbError> {
        if self.logged(id)? != Logged::Yes {
            return Ok(());
        }
        let run: String =
            self.conn()
                .query_row("SELECT run FROM results WHERE id = ?1", [id.0], |row| {
                    row.get(0)
                })?;
        if let Err(error) = self.log_or_leave_due(id, &run, result, None) {
            tracing::error!(
                "cannot bring the laps of result {} in line, tried again later: {error}",
                id.0
            );
        }
        Ok(())
    }

    /// Result `id` is about to be deleted: its laps stay as deleted.
    pub(crate) fn keep_laps_of_deleted(&self, id: ResultId) -> Result<(), DbError> {
        let outcome = self.atomically(|db| {
            if db.logged(id)? == Logged::Due
                && !db.is_imported(id)
                && let Some(saved) = db.result(id)?
            {
                db.log_result(id, &saved.run, &saved.result, None)?;
            }
            laps_touched();
            db.conn().execute(
                "UPDATE lap_drives SET state = 'deleted' WHERE result = ?1",
                [id.0],
            )?;
            Ok::<_, DbError>(())
        });
        if let Err(error) = outcome {
            tracing::error!("cannot keep the laps of result {}: {error}", id.0);
        }
        Ok(())
    }

    /// Writes the laps of result `id`; if that fails, nothing of them is
    /// changed and the result is marked as due.
    fn log_or_leave_due(
        &self,
        id: ResultId,
        run: &str,
        result: &RaceResult,
        notes: Option<&LapNotes>,
    ) -> Result<(), DbError> {
        let logged = self.atomically(|db| db.log_result(id, run, result, notes));
        if logged.is_err() {
            self.set_logged(id, Logged::Due)?;
        }
        logged.map(drop)
    }

    /// Writes the laps of result `id` in place of those the log has of it,
    /// and answers how many rows. Without `notes`, what it holds of them
    /// already is kept, and the rest worked out from the result. Laps
    /// deleted for good stay so: then it writes none.
    fn log_result(
        &self,
        id: ResultId,
        run: &str,
        result: &RaceResult,
        notes: Option<&LapNotes>,
    ) -> Result<usize, DbError> {
        if result.kind == ResultKind::Meeting {
            self.set_logged(id, Logged::LeftOut)?;
            return Ok(0);
        }
        let head = DriveHead::of(result);
        let known = self.drive_of(id, run, result)?;
        let origin = match notes {
            Some(_) => LapOrigin::Measured,
            None => LapOrigin::TakenOver,
        };
        let worked_out;
        let notes = match (notes, known) {
            (Some(notes), _) => notes,
            (None, Some(drive)) => {
                let stored = self.stored_notes(drive)?;
                worked_out = if self.logged(id)? == Logged::Yes {
                    stored
                } else {
                    LapNotes::of_result(result).overlaid(stored)
                };
                &worked_out
            }
            (None, None) => {
                worked_out = LapNotes::of_result(result);
                &worked_out
            }
        };
        let drive = match known {
            Some(drive) => drive,
            None => self.insert_drive(Some(run), &head, DriveState::Counted, origin)?,
        };
        let rows = if self.laps_are_deleted(drive)? {
            Rows::default()
        } else {
            project(result, notes)
        };
        self.clear_drive(drive)?;
        self.set_lane_lengths(drive, &notes.lane_lengths_mm)?;
        self.insert_rows(drive, &rows)?;
        self.conn()
            .prepare_cached(
                "UPDATE lap_drives SET state = 'counted', result = ?2, ended_at = ?3 WHERE id = ?1",
            )?
            .execute(params![drive, id.0, utc_millis(&result.ended_at)])?;
        self.set_logged(id, Logged::Yes)?;
        Ok(rows.laps.len() + rows.passes.len())
    }

    /// Writes the laps of what was driven of `run` and will not be saved,
    /// and answers its drive; `None` if nothing was driven.
    fn log_unsaved(
        &self,
        run: &str,
        result: &RaceResult,
        notes: &LapNotes,
    ) -> Result<Option<i64>, DbError> {
        let head = DriveHead::of(result);
        let known = self.under_way_drive(run, head.heat_number())?;
        let rows = project(result, notes);
        if rows.laps.is_empty() && rows.passes.is_empty() {
            if let Some(drive) = known {
                self.conn()
                    .execute("DELETE FROM lap_drives WHERE id = ?1", [drive])?;
            }
            return Ok(None);
        }
        let drive = match known {
            Some(drive) => drive,
            None => {
                self.insert_drive(Some(run), &head, DriveState::UnderWay, LapOrigin::Measured)?
            }
        };
        self.clear_drive(drive)?;
        self.set_lane_lengths(drive, &notes.lane_lengths_mm)?;
        self.insert_rows(drive, &rows)?;
        self.conn().execute(
            // A run of a qualifying thrown away began later than the drive.
            "UPDATE lap_drives SET started_at = ?2, ended_at = ?3 WHERE id = ?1",
            params![drive, head.started_ms, utc_millis(&result.ended_at)],
        )?;
        Ok(Some(drive))
    }

    /// The drive result `id` of `run` has or is to take: its own, that of
    /// the run under way, or that of an earlier result deleted.
    fn drive_of(
        &self,
        id: ResultId,
        run: &str,
        result: &RaceResult,
    ) -> Result<Option<i64>, DbError> {
        Ok(self
            .conn()
            .prepare_cached(
                "SELECT id FROM lap_drives
                 WHERE result = ?1 OR (run = ?2 AND heat IS ?3 AND kind = ?4
                     AND result IS NULL AND state IN ('under_way', 'deleted'))
                 ORDER BY result IS NULL, id DESC LIMIT 1",
            )?
            .query_row(
                params![
                    id.0,
                    run,
                    result.heat.map(|heat| heat.number),
                    DriveHead::of(result).kind
                ],
                |row| row.get(0),
            )
            .optional()?)
    }

    fn under_way_drive(&self, run: &str, heat: Option<usize>) -> Result<Option<i64>, DbError> {
        Ok(self
            .conn()
            .prepare_cached(
                "SELECT id FROM lap_drives
                 WHERE run = ?1 AND heat IS ?2 AND state = 'under_way'
                 ORDER BY id DESC LIMIT 1",
            )?
            .query_row(params![run, heat], |row| row.get(0))
            .optional()?)
    }

    fn insert_drive(
        &self,
        run: Option<&str>,
        head: &DriveHead,
        state: DriveState,
        origin: LapOrigin,
    ) -> Result<i64, DbError> {
        let behind = origin == LapOrigin::Measured
            && match (head.started_ms, self.last_measured_ms()?) {
                (Some(started), Some(last)) => started + CLOCK_TOLERANCE_MS < last,
                _ => false,
            };
        self.conn()
            .prepare_cached(
                "INSERT INTO lap_drives (run, heat, round, kind, state, origin, started_at,
                     clock_behind, track, track_name, race_profile, race_name)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                     nullif(?11, ''), nullif(?12, ''))",
            )?
            .execute(params![
                run,
                head.heat_number(),
                head.heat.map(|(_, round)| match round {
                    ResultRound::Heats => "heats",
                    ResultRound::Final => "final",
                    ResultRound::Bracket => "bracket",
                }),
                head.kind,
                state.name(),
                origin.name(),
                head.started_ms,
                behind,
                head.track.0,
                head.track.1,
                head.race_profile.0,
                head.race_profile.1,
            ])?;
        Ok(self.conn().last_insert_rowid())
    }

    /// When the last drive measured here ended, as far as known.
    fn last_measured_ms(&self) -> Result<Option<i64>, DbError> {
        let last: Option<Option<i64>> = self
            .conn()
            .prepare_cached(
                "SELECT coalesce(ended_at,
                     (SELECT max(ended_at) FROM laps WHERE laps.drive = lap_drives.id),
                     started_at)
                 FROM lap_drives WHERE origin = 'measured' ORDER BY id DESC LIMIT 1",
            )?
            .query_row([], |row| row.get(0))
            .optional()?;
        Ok(last.flatten())
    }

    fn set_drive_state(&self, drive: i64, state: DriveState) -> Result<(), DbError> {
        laps_touched();
        self.conn().execute(
            "UPDATE lap_drives SET state = ?2 WHERE id = ?1",
            params![drive, state.name()],
        )?;
        Ok(())
    }

    fn set_lane_lengths(&self, drive: i64, lengths: &[Option<u32>]) -> Result<(), DbError> {
        if lengths.iter().any(Option::is_some) {
            let json = serde_json::to_string(lengths).expect("numbers serialize");
            self.conn()
                .prepare_cached("UPDATE lap_drives SET lane_lengths_mm = ?2 WHERE id = ?1")?
                .execute(params![drive, json])?;
        }
        Ok(())
    }

    fn clear_drive(&self, drive: i64) -> Result<(), DbError> {
        laps_touched();
        for sql in [
            "DELETE FROM laps WHERE drive = ?1",
            "DELETE FROM lap_passes WHERE drive = ?1",
        ] {
            self.conn().prepare_cached(sql)?.execute([drive])?;
        }
        Ok(())
    }

    fn insert_rows(&self, drive: i64, rows: &Rows) -> Result<(), DbError> {
        laps_touched();
        // Drivers, teams and cars deleted meanwhile are left empty.
        let mut lap = self.conn().prepare_cached(
            "INSERT INTO laps (drive, entry, lane, number, driven, laps, counted, ended_at,
                 time_known, clock_ms, time_ms, paused_ms, sectors_ms, speed_mm_s,
                 driver, team, car, scale, length_mm, device, place, fuel, tires, tire_type,
                 pace, rain, pit_stop, penalised, last, disqualified, off_pace)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                 (SELECT id FROM drivers WHERE id = ?15), (SELECT id FROM teams WHERE id = ?16),
                 (SELECT id FROM cars WHERE id = ?17), ?18, ?19, ?20, ?21, ?22, ?23, ?24,
                 ?25, ?26, ?27, ?28, ?29, ?30, ?31)",
        )?;
        for LapRow {
            entry,
            lane,
            number,
            driven,
            laps,
            counted,
            ended_ms,
            time_known,
            clock_ms,
            time_ms,
            paused_ms,
            sectors_ms,
            speed_mm_s,
            driver,
            team,
            car,
            scale,
            length_mm,
            device,
            place,
            fuel,
            tires,
            tire_type,
            pace,
            rain,
            pit_stop,
            penalised,
            off_pace,
            last,
            disqualified,
        } in &rows.laps
        {
            lap.execute(params![
                drive,
                entry,
                lane,
                number,
                driven,
                laps,
                counted,
                ended_ms,
                time_known,
                clock_ms,
                time_ms,
                paused_ms,
                sectors_ms,
                speed_mm_s,
                driver,
                team,
                car,
                scale,
                length_mm,
                device,
                place,
                fuel,
                tires,
                tire_type,
                pace,
                rain,
                pit_stop,
                penalised,
                last,
                disqualified,
                off_pace,
            ])?;
        }
        let mut pass = self.conn().prepare_cached(
            "INSERT INTO lap_passes (drive, entry, lane, at, time_known, clock_ms, reason,
                 device, gap_ms, driven, place)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )?;
        for PassRow {
            entry,
            lane,
            at_ms,
            time_known,
            clock_ms,
            reason,
            device,
            gap_ms,
            driven,
            place,
        } in &rows.passes
        {
            pass.execute(params![
                drive,
                entry,
                lane,
                at_ms,
                time_known,
                clock_ms,
                reason.name(),
                device,
                gap_ms,
                driven,
                place,
            ])?;
        }
        Ok(())
    }

    /// What the log holds of `drive` beside its result.
    fn stored_notes(&self, drive: i64) -> Result<LapNotes, DbError> {
        let lengths: Option<String> = self.conn().query_row(
            "SELECT lane_lengths_mm FROM lap_drives WHERE id = ?1",
            [drive],
            |row| row.get(0),
        )?;
        let mut notes = LapNotes {
            lane_lengths_mm: lengths
                .and_then(|json| serde_json::from_str(&json).ok())
                .unwrap_or_default(),
            ..LapNotes::default()
        };
        let mut laps = self.conn().prepare_cached(
            "SELECT entry, lane, driver, driven, time_ms, clock_ms,
                 iif(time_known, ended_at, NULL), place, device, penalised,
                 off_pace
             FROM laps WHERE drive = ?1 AND driven IS NOT NULL ORDER BY id",
        )?;
        let mut rows = laps.query([drive])?;
        while let Some(row) = rows.next()? {
            let driver = row.get(2)?;
            notes
                .stint(row.get(0)?, row.get(1)?, driver)
                .laps
                .push(DrivenLap {
                    number: row.get(3)?,
                    time_ms: row.get(4)?,
                    clock_ms: row.get(5)?,
                    ended_ms: row.get(6)?,
                    place: row.get(7)?,
                    device: row.get(8)?,
                    penalised: row.get::<_, Option<bool>>(9)?.unwrap_or(false),
                    off_pace: row.get(10)?,
                    driver,
                });
        }
        let mut passes = self.conn().prepare_cached(
            "SELECT entry, lane, iif(time_known, at, NULL), clock_ms, reason, device, gap_ms,
                 driven, place
             FROM lap_passes WHERE drive = ?1 ORDER BY id",
        )?;
        let mut rows = passes.query([drive])?;
        while let Some(row) = rows.next()? {
            let (entry, lane): (Option<usize>, Option<usize>) = (row.get(0)?, row.get(1)?);
            let (at_ms, clock_ms, gap_ms) = (row.get(2)?, row.get(3)?, row.get(6)?);
            let reason: String = row.get(4)?;
            let device = row.get(5)?;
            let Some(reason) = PassReason::named(&reason) else {
                continue;
            };
            match (reason, entry, row.get(7)?) {
                // A lap struck, which counts again if that is taken back.
                (PassReason::Removed, Some(entry), Some(number)) => {
                    notes.stint(entry, lane, None).laps.push(DrivenLap {
                        number,
                        time_ms: gap_ms,
                        clock_ms,
                        ended_ms: at_ms,
                        place: row.get(8)?,
                        device,
                        penalised: false,
                        // The result says it.
                        off_pace: false,
                        driver: None,
                    });
                }
                _ => notes.passes.push(UncountedPass {
                    entry,
                    lane,
                    at_ms,
                    clock_ms,
                    reason,
                    device,
                    gap_ms,
                }),
            }
        }
        Ok(notes)
    }

    fn logged(&self, id: ResultId) -> Result<Logged, DbError> {
        let logged: Option<i64> = self
            .conn()
            .prepare_cached("SELECT lap_log FROM results WHERE id = ?1")?
            .query_row([id.0], |row| row.get(0))
            .optional()?;
        Ok(match logged {
            Some(1) => Logged::Yes,
            Some(0) => Logged::Due,
            _ => Logged::LeftOut,
        })
    }

    fn set_logged(&self, id: ResultId, logged: Logged) -> Result<(), DbError> {
        self.conn()
            .prepare_cached("UPDATE results SET lap_log = ?2 WHERE id = ?1")?
            .execute(params![id.0, logged as i64])?;
        Ok(())
    }

    /// Deletes every result of `run` and its name.
    fn delete_results_of(&self, run: &str) -> Result<usize, DbError> {
        let deleted = self
            .conn()
            .execute("DELETE FROM results WHERE run = ?1", [run])?;
        self.conn()
            .execute("DELETE FROM run_names WHERE run = ?1", [run])?;
        results_touched();
        Ok(deleted)
    }
}

/// How much earlier than the end of the drive before it a drive may begin
/// before the computer's clock counts as wrong: results keep whole seconds.
const CLOCK_TOLERANCE_MS: i64 = 2_000;

/// What the lap log has of a result, as `results.lap_log` keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Logged {
    Due = 0,
    Yes = 1,
    LeftOut = 2,
}

/// `text`, UTC as results keep it (`2026-12-24T18:00:00Z`), as Unix
/// milliseconds.
pub fn utc_millis(text: &str) -> Option<i64> {
    let text = crate::statistics::utc_instant(text)?;
    let number = |range: std::ops::Range<usize>| text[range].parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let days = Day::of(year, month, day).0;
    Some((days * 86_400 + hour * 3_600 + minute * 60 + second) * 1_000)
}
