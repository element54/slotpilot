//! Deleting the laps of a period for good. A run goes as a whole, with the
//! day it began; free driving lap by lap. What stays is `lap_day_totals`,
//! so the totals of the track do not change, and the drive of each run,
//! marked, so that nothing brings its laps back: a result corrected later
//! writes none for it ([`Database::log_result`]).

use rusqlite::params;
use serde::Serialize;

use super::laps_touched;
use super::query::TOTALS;
use crate::db::{Database, DbError};

/// The drives whose laps were deleted.
pub(crate) const LAPS_DELETED: &str = "
-- Its laps and passes were deleted for good: none are written for it again.
ALTER TABLE lap_drives
    ADD COLUMN laps_deleted INTEGER NOT NULL DEFAULT 0 CHECK (laps_deleted IN (0, 1));
";

/// What deleting a period takes from the lap log, or took.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LapsDeleted {
    pub laps: i64,
    /// Passes that did not count.
    pub passes: i64,
    /// Runs and heats whose laps go; free driving is none.
    pub runs: i64,
}

impl std::ops::AddAssign for LapsDeleted {
    fn add_assign(&mut self, other: Self) {
        self.laps += other.laps;
        self.passes += other.passes;
        self.runs += other.runs;
    }
}

/// The drives of runs begun in [?1, ?2) whose laps are still there; not
/// the run under way.
const RUNS: &str = "SELECT id FROM lap_drives
    WHERE kind <> 'free' AND state <> 'under_way' AND laps_deleted = 0
        AND coalesce(started_at,
            (SELECT min(ended_at) FROM laps WHERE laps.drive = lap_drives.id)) >= ?1
        AND coalesce(started_at,
            (SELECT min(ended_at) FROM laps WHERE laps.drive = lap_drives.id)) < ?2";

/// Free driving in [?1, ?2).
const FREE: &str = "ended_at >= ?1 AND ended_at < ?2
    AND (SELECT kind FROM lap_drives WHERE id = drive) = 'free'";
const FREE_PASSES: &str = "at >= ?1 AND at < ?2
    AND (SELECT kind FROM lap_drives WHERE id = drive) = 'free'";

impl Database {
    /// What [`delete_laps`](Self::delete_laps) would take of the period
    /// from `from` to before `to`, in Unix milliseconds.
    pub fn laps_to_delete(&self, from: i64, to: i64) -> Result<LapsDeleted, DbError> {
        let count = |sql: &str| {
            self.conn()
                .query_row(sql, [from, to], |row| row.get::<_, i64>(0))
        };
        Ok(LapsDeleted {
            laps: count(&format!(
                "SELECT (SELECT coalesce(sum(laps), 0) FROM laps WHERE drive IN ({RUNS}))
                     + (SELECT coalesce(sum(laps), 0) FROM laps WHERE {FREE})"
            ))?,
            passes: count(&format!(
                "SELECT (SELECT count(*) FROM lap_passes WHERE drive IN ({RUNS}))
                     + (SELECT count(*) FROM lap_passes WHERE {FREE_PASSES})"
            ))?,
            runs: count(&format!(
                "SELECT count(*) FROM ({RUNS}) AS run
                 WHERE EXISTS (SELECT 1 FROM laps WHERE drive = run.id)
                     OR EXISTS (SELECT 1 FROM lap_passes WHERE drive = run.id)"
            ))?,
        })
    }

    /// Deletes the laps of the period from `from` to before `to` (Unix
    /// milliseconds), about `rows` in this step: all of it, with the day
    /// totals that stay, or nothing. `None` once there is nothing left.
    pub fn delete_laps(
        &self,
        from: i64,
        to: i64,
        rows: usize,
    ) -> Result<Option<LapsDeleted>, DbError> {
        let deleted = self.atomically(|db| {
            let mut deleted = LapsDeleted::default();
            let mut any = false;
            let drives: Vec<i64> = db
                .conn()
                .prepare_cached(&format!("{RUNS} ORDER BY id LIMIT 200"))?
                .query_map([from, to], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            let mut done = 0;
            for drive in drives {
                any = true;
                let gone = db.delete_rows(
                    "SELECT id FROM laps WHERE drive = ?1 AND ?2 = ?2",
                    "SELECT id FROM lap_passes WHERE drive = ?1 AND ?2 = ?2",
                    [drive, 0],
                )?;
                db.conn()
                    .prepare_cached("UPDATE lap_drives SET laps_deleted = 1 WHERE id = ?1")?
                    .execute([drive])?;
                deleted.runs += i64::from(gone.rows > 0);
                deleted.laps += gone.laps;
                deleted.passes += gone.passes;
                done += gone.rows;
                if done >= rows {
                    return Ok::<_, DbError>(Some(deleted));
                }
            }
            if any {
                return Ok(Some(deleted));
            }
            let gone = db.delete_rows(
                &format!("SELECT id FROM laps WHERE {FREE} LIMIT {rows}"),
                &format!("SELECT id FROM lap_passes WHERE {FREE_PASSES} LIMIT {rows}"),
                [from, to],
            )?;
            if gone.rows == 0 {
                return Ok(None);
            }
            db.conn().execute(
                "DELETE FROM lap_drives WHERE kind = 'free'
                 AND NOT EXISTS (SELECT 1 FROM laps WHERE drive = lap_drives.id)
                 AND NOT EXISTS (SELECT 1 FROM lap_passes WHERE drive = lap_drives.id)",
                [],
            )?;
            deleted.laps += gone.laps;
            deleted.passes += gone.passes;
            Ok(Some(deleted))
        })?;
        laps_touched();
        // The statistics count imported practice from the log.
        crate::results::results_touched();
        Ok(deleted)
    }

    /// Deletes the laps and passes whose ids the two queries give for
    /// `of`, adding the laps to the day totals.
    fn delete_rows(&self, laps: &str, passes: &str, of: [i64; 2]) -> Result<Gone, DbError> {
        self.conn()
            .prepare_cached(&format!(
                "INSERT INTO lap_day_totals (day, track, lane, kind, drive, laps, counted, time_ms,
                     distance_mm, without_length)
                 SELECT date(lap.ended_at / 1000, 'unixepoch', 'localtime'),
                     coalesce(drive.track, ''), coalesce(lap.lane, 0), drive.kind,
                     iif(drive.import IS NULL, 0, drive.id), {TOTALS}
                 FROM laps AS lap JOIN lap_drives AS drive ON drive.id = lap.drive
                 WHERE lap.id IN ({laps})
                 GROUP BY 1, 2, 3, 4, 5
                 ON CONFLICT (day, track, lane, kind, drive) DO UPDATE SET
                     laps = laps + excluded.laps, counted = counted + excluded.counted,
                     time_ms = time_ms + excluded.time_ms,
                     distance_mm = distance_mm + excluded.distance_mm,
                     without_length = without_length + excluded.without_length"
            ))?
            .execute(of)?;
        let (rows, laps) = {
            let mut delete = self.conn().prepare_cached(&format!(
                "DELETE FROM laps WHERE id IN ({laps}) RETURNING laps"
            ))?;
            let gone = delete
                .query_map(of, |row| row.get::<_, i64>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            (gone.len(), gone.iter().sum())
        };
        let passes = self
            .conn()
            .prepare_cached(&format!("DELETE FROM lap_passes WHERE id IN ({passes})"))?
            .execute(params![of[0], of[1]])?;
        Ok(Gone {
            rows: rows + passes,
            laps,
            passes: passes as i64,
        })
    }

    /// Whether the laps of `drive` were deleted for good.
    pub(super) fn laps_are_deleted(&self, drive: i64) -> Result<bool, DbError> {
        Ok(self
            .conn()
            .prepare_cached("SELECT laps_deleted FROM lap_drives WHERE id = ?1")?
            .query_row([drive], |row| row.get(0))?)
    }
}

/// What one step deleted.
struct Gone {
    /// Rows of laps and passes.
    rows: usize,
    laps: i64,
    passes: i64,
}
