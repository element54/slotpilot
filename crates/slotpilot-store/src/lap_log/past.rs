//! The laps a data import brings from another race program: the drives of
//! its results and those of laps without one, with the import's number.

use rusqlite::params;

use super::project::as_driven;
use super::{DriveHead, DriveState, LapNotes, LapOrigin, laps_touched};
use crate::db::{Database, DbError};
use crate::results::{RaceResult, ResultId};

impl Database {
    /// Writes the laps of result `id`, brought by `import`, in place of
    /// those the log has of it.
    pub(crate) fn log_past_result(
        &self,
        id: ResultId,
        run: &str,
        result: &RaceResult,
        notes: &LapNotes,
        import: i64,
    ) -> Result<(), DbError> {
        self.log_result(id, run, result, Some(notes))?;
        self.set_import_of_drives(run, import)
    }

    /// Writes laps without a result, brought by `import`, in place of those
    /// the log has of `run`: practice counts, anything else is as thrown
    /// away.
    pub(crate) fn log_past_laps(
        &self,
        run: &str,
        head: &DriveHead,
        notes: &LapNotes,
        import: i64,
    ) -> Result<(), DbError> {
        let known: Option<i64> = {
            let mut statement = self
                .conn()
                .prepare_cached("SELECT id FROM lap_drives WHERE run = ?1")?;
            let mut rows = statement.query([run])?;
            rows.next()?.map(|row| row.get(0)).transpose()?
        };
        let state = if head.kind == "practice" {
            DriveState::Counted
        } else {
            DriveState::Discarded
        };
        let drive = match known {
            Some(drive) => drive,
            None => self.insert_drive(Some(run), head, state, LapOrigin::Imported)?,
        };
        self.conn().execute(
            "UPDATE lap_drives SET track = ?2, track_name = ?3 WHERE id = ?1",
            params![drive, head.track.0, head.track.1],
        )?;
        if !self.laps_are_deleted(drive)? {
            self.clear_drive(drive)?;
            self.set_lane_lengths(drive, &notes.lane_lengths_mm)?;
            self.insert_rows(drive, &as_driven(notes, head))?;
        }
        self.set_import_of_drives(run, import)
    }

    /// Notes that the laps of `run` came with `import`.
    pub(crate) fn set_import_of_drives(&self, run: &str, import: i64) -> Result<(), DbError> {
        self.conn()
            .prepare_cached(
                "UPDATE lap_drives SET origin = 'imported', import = ?2 WHERE run = ?1",
            )?
            .execute(params![run, import])?;
        Ok(())
    }

    /// Takes the laps of `run`, which an import brought, out of the log
    /// again, also those deleted that only the day totals have.
    pub(crate) fn forget_past_laps(&self, run: &str) -> Result<(), DbError> {
        laps_touched();
        for sql in [
            "DELETE FROM lap_day_totals WHERE drive IN (SELECT id FROM lap_drives WHERE run = ?1)",
            "DELETE FROM lap_drives WHERE run = ?1",
        ] {
            self.conn().prepare_cached(sql)?.execute([run])?;
        }
        Ok(())
    }

    /// How many laps the log has, those deleted and kept as day totals
    /// included.
    pub(crate) fn laps_in_all(&self) -> Result<i64, DbError> {
        Ok(self.conn().query_row(
            "SELECT (SELECT coalesce(sum(laps), 0) FROM laps)
                 + (SELECT coalesce(sum(laps), 0) FROM lap_day_totals)",
            [],
            |row| row.get(0),
        )?)
    }
}
