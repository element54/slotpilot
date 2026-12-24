//! The whole lap log summed up by minute, small enough to keep: what the
//! track's activity is counted from. It is read in steps, for the caller to
//! let go of the database in between.

use std::collections::{BTreeSet, HashMap};

use super::query::LapKind;
use crate::calendar::{Day, LocalTime};
use crate::db::{Database, DbError};

/// How many laps to read in one step: a few milliseconds.
pub const LAP_ROWS_STEP: usize = 10_000;

const MINUTE_MS: i64 = 60_000;

/// Laps of a drive on a lane that ended in the same minute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LapSum {
    /// Its place in [`LapSums::drives`].
    pub drive: usize,
    /// When the minute began, in Unix seconds.
    pub at: i64,
    /// The local day of it.
    pub day: Day,
    /// The track lane, counting from 1.
    pub lane: Option<usize>,
    /// How long it was then.
    pub length_mm: Option<u32>,
    pub laps: u64,
}

/// What is known of a drive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SummedDrive {
    pub run: Option<String>,
    pub result: Option<i64>,
    pub kind: LapKind,
    /// The id of the track profile.
    pub track: Option<String>,
    /// By track lane.
    pub lane_lengths_mm: Vec<Option<u32>>,
    /// Only the day totals have its laps now.
    pub laps_deleted: bool,
}

/// What is left of laps deleted for good on a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeletedSum {
    pub day: Day,
    pub kind: LapKind,
    pub track: Option<String>,
    pub lane: Option<usize>,
    /// For laps of an import, their place in [`LapSums::drives`].
    pub drive: Option<usize>,
    pub laps: u64,
    /// The way driven in those whose lane length was known.
    pub distance_mm: u64,
    pub without_length: u64,
}

/// Every lap of the log, by drive, lane and minute, whatever became of it.
#[derive(Debug, Clone, Default)]
pub struct LapSums {
    pub(crate) laps: Vec<LapSum>,
    pub(crate) drives: Vec<SummedDrive>,
    pub(crate) deleted: Vec<DeletedSum>,
    /// The results whose laps are left out of the log though they were
    /// saved here: runs on the simulator, and the overall results of races
    /// in heats.
    pub(crate) left_out: BTreeSet<i64>,
}

/// Rows of the log as read.
pub struct LapRows(Vec<LapRow>);

struct LapRow {
    id: i64,
    drive: i64,
    ended_ms: i64,
    lane: Option<usize>,
    length_mm: Option<u32>,
    laps: u64,
}

/// What the log knows beside the laps.
pub struct LapDrives {
    /// Each with its id and lane lengths as stored.
    drives: Vec<(i64, SummedDrive, Option<String>)>,
    /// Each with the id of its drive.
    deleted: Vec<(DeletedSum, i64)>,
    left_out: BTreeSet<i64>,
}

/// Drive, minute, lane and its length.
type Key = (i64, i64, Option<usize>, Option<u32>);

/// Sums up the log as it is read: hand it [`Database::lap_rows`] until
/// there are no more, then finish with [`Database::lap_drives`].
#[derive(Default)]
pub struct SumUp {
    last: i64,
    laps: HashMap<Key, u64>,
}

impl SumUp {
    /// The last lap added, after which to read on.
    pub fn last(&self) -> i64 {
        self.last
    }

    /// Adds what was read; `false` if that was the end.
    pub fn add(&mut self, LapRows(rows): LapRows) -> bool {
        for row in &rows {
            let minute = row.ended_ms.div_euclid(MINUTE_MS);
            *self
                .laps
                .entry((row.drive, minute, row.lane, row.length_mm))
                .or_default() += row.laps;
        }
        if let Some(last) = rows.last() {
            self.last = last.id;
        }
        !rows.is_empty()
    }

    pub fn finish(self, known: LapDrives, time: &LocalTime) -> LapSums {
        let mut index = HashMap::with_capacity(known.drives.len());
        let mut drives = Vec::with_capacity(known.drives.len());
        for (id, mut drive, lengths) in known.drives {
            drive.lane_lengths_mm = lengths
                .and_then(|json| serde_json::from_str(&json).ok())
                .unwrap_or_default();
            index.insert(id, drives.len());
            drives.push(drive);
        }
        let mut days = time.days();
        let laps = self.laps.into_iter();
        let laps = laps.filter_map(|((drive, minute, lane, length_mm), laps)| {
            let at = minute * (MINUTE_MS / 1_000);
            Some(LapSum {
                // Gone since its laps were read.
                drive: *index.get(&drive)?,
                at,
                day: days.day(at),
                lane,
                length_mm,
                laps,
            })
        });
        let deleted = known.deleted.into_iter();
        let deleted = deleted.map(|(sum, drive)| DeletedSum {
            drive: index.get(&drive).copied(),
            ..sum
        });
        LapSums {
            laps: laps.collect(),
            drives,
            deleted: deleted.collect(),
            left_out: known.left_out,
        }
    }
}

impl Database {
    /// The next laps of the log, `limit` at most, after the one with the id
    /// `after`.
    pub fn lap_rows(&self, after: i64, limit: usize) -> Result<LapRows, DbError> {
        let mut statement = self.conn().prepare_cached(
            "SELECT id, drive, ended_at, lane, length_mm, laps FROM laps
             WHERE id > ?1 ORDER BY id LIMIT ?2",
        )?;
        let rows = statement.query_map([after, limit as i64], |row| {
            Ok(LapRow {
                id: row.get(0)?,
                drive: row.get(1)?,
                ended_ms: row.get(2)?,
                lane: row.get(3)?,
                length_mm: row.get(4)?,
                laps: row.get(5)?,
            })
        })?;
        Ok(LapRows(rows.collect::<Result<_, _>>()?))
    }

    /// The drives of the log, what is left of laps deleted, and the results
    /// it leaves out.
    pub fn lap_drives(&self) -> Result<LapDrives, DbError> {
        let drives = self
            .conn()
            .prepare_cached(
                "SELECT id, run, result, kind, track, laps_deleted, lane_lengths_mm
                 FROM lap_drives",
            )?
            .query_map([], |row| {
                let drive = SummedDrive {
                    run: row.get(1)?,
                    result: row.get(2)?,
                    kind: row.get(3)?,
                    track: row.get(4)?,
                    laps_deleted: row.get(5)?,
                    lane_lengths_mm: Vec::new(),
                };
                Ok((row.get(0)?, drive, row.get(6)?))
            })?
            .collect::<Result<_, _>>()?;
        let deleted = self
            .conn()
            .prepare_cached(
                "SELECT day, kind, nullif(track, ''), nullif(lane, 0), drive, laps,
                     distance_mm, without_length
                 FROM lap_day_totals",
            )?
            .query_map([], |row| {
                let day: String = row.get(0)?;
                let sum = DeletedSum {
                    day: day.parse().unwrap_or(Day(0)),
                    kind: row.get(1)?,
                    track: row.get(2)?,
                    lane: row.get(3)?,
                    drive: None,
                    laps: row.get(5)?,
                    distance_mm: row.get(6)?,
                    without_length: row.get(7)?,
                };
                Ok((sum, row.get(4)?))
            })?
            .collect::<Result<_, _>>()?;
        let left_out = self
            .conn()
            .prepare_cached("SELECT id FROM results WHERE lap_log = 2 AND imported = 0")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(LapDrives {
            drives,
            deleted,
            left_out,
        })
    }

    /// All of it in one go, holding the database meanwhile.
    #[cfg(test)]
    pub(crate) fn lap_sums(&self, time: &LocalTime) -> Result<LapSums, DbError> {
        let mut sums = SumUp::default();
        while sums.add(self.lap_rows(sums.last(), 7)?) {}
        Ok(sums.finish(self.lap_drives()?, time))
    }
}
