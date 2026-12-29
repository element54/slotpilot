//! The whole lap log summed up by minute, small enough to keep: what the
//! track's activity is counted from. It is read in steps, for the caller to
//! let go of the database in between.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::query::LapKind;
use crate::calendar::{Day, LocalTime};
use crate::db::{Database, DbError};

/// How many laps to read in one step: a few milliseconds.
pub const LAP_ROWS_STEP: usize = 10_000;

const MINUTE_MS: i64 = 60_000;

/// The lane of a lap, counting from 1, and the id of its track.
pub type LapPlace = (Option<usize>, Option<String>);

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
    /// Whether the clock when they ended is known; if not, `at` is when
    /// their drive began.
    pub clock_known: bool,
    /// Those of them that took too short a time to be real laps: less than
    /// half the usual one ([`UsualLaps::shortest_ms`]).
    pub short: u64,
    /// Those of them that took a credible time, and how long together,
    /// without pauses: neither too short nor longer than three usual ones,
    /// as a car that stood.
    pub timed: u64,
    pub time_ms: u64,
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
    /// How long they took together, as far as known.
    pub time_ms: u64,
}

/// From how many laps with a time on it on the usual time of a track is
/// known.
const USUAL_FROM: usize = 100;

/// What a lap usually takes on each track, by its id, in milliseconds: the
/// median of all with a time but those off pace, from 100 of them on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UsualLaps(pub(crate) BTreeMap<String, u32>);

impl UsualLaps {
    /// The shortest credible lap time on `track`, half the usual one: a lap
    /// that took less was no real one. `None` if the usual one is not known.
    pub(crate) fn shortest_ms(&self, track: &str) -> Option<u32> {
        self.0.get(track).map(|usual| usual / 2)
    }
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
    pub(crate) usual: UsualLaps,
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
    clock_known: bool,
    /// Without pauses; `None` too for a lap off pace, whose time is neither
    /// a usual nor too short a one.
    time_ms: Option<u32>,
}

/// What the log knows beside the laps.
pub struct LapDrives {
    /// Each with its id and lane lengths as stored.
    drives: Vec<(i64, SummedDrive, Option<String>)>,
    /// Each with the id of its drive.
    deleted: Vec<(DeletedSum, i64)>,
    left_out: BTreeSet<i64>,
}

/// Drive, minute, lane and its length, and whether the clock is known.
type Key = (i64, i64, Option<usize>, Option<u32>, bool);

/// The laps of a key.
#[derive(Default)]
struct Held {
    laps: u64,
    times_ms: Vec<u32>,
}

/// Sums up the log as it is read: hand it [`Database::lap_rows`] until
/// there are no more, then finish with [`Database::lap_drives`].
#[derive(Default)]
pub struct SumUp {
    last: i64,
    laps: HashMap<Key, Held>,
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
            let key = (row.drive, minute, row.lane, row.length_mm, row.clock_known);
            let held = self.laps.entry(key).or_default();
            held.laps += row.laps;
            held.times_ms.extend(row.time_ms);
        }
        if let Some(last) = rows.last() {
            self.last = last.id;
        }
        !rows.is_empty()
    }

    /// What a lap usually takes on each track.
    pub fn usual(&self, known: &LapDrives) -> UsualLaps {
        let drives = known.drives.iter();
        let tracks: HashMap<i64, &str> = drives
            .filter_map(|(id, drive, _)| Some((*id, drive.track.as_deref()?)))
            .collect();
        let mut times: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
        for ((drive, ..), held) in &self.laps {
            if let Some(track) = tracks.get(drive) {
                times.entry(track).or_default().extend(&held.times_ms);
            }
        }
        let known = times.into_iter().filter(|(_, t)| t.len() >= USUAL_FROM);
        let usual = known.map(|(track, mut times)| {
            let middle = times.len() / 2;
            (track.to_owned(), *times.select_nth_unstable(middle).1)
        });
        UsualLaps(usual.collect())
    }

    pub fn finish(self, known: LapDrives, time: &LocalTime) -> LapSums {
        let usual = self.usual(&known);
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
        let laps = laps.filter_map(|((drive, minute, lane, length_mm, clock_known), held)| {
            let at = minute * (MINUTE_MS / 1_000);
            // Gone since its laps were read.
            let drive = *index.get(&drive)?;
            let track = drives[drive].track.as_ref();
            let (mut short, mut timed, mut time_ms) = (0, 0, 0);
            let known =
                track.and_then(|track| Some((usual.0.get(track)?, usual.shortest_ms(track)?)));
            if let Some((usual, shortest)) = known {
                for time in held.times_ms {
                    if time < shortest {
                        short += 1;
                    } else if time <= usual.saturating_mul(3) {
                        timed += 1;
                        time_ms += u64::from(time);
                    }
                }
            }
            Some(LapSum {
                drive,
                at,
                day: days.day(at),
                lane,
                length_mm,
                laps: held.laps,
                clock_known,
                short,
                timed,
                time_ms,
            })
        });
        let deleted = known.deleted.into_iter();
        let deleted = deleted.map(|(sum, drive)| DeletedSum {
            drive: index.get(&drive).copied(),
            ..sum
        });
        LapSums {
            laps: laps.collect(),
            deleted: deleted.collect(),
            left_out: known.left_out,
            drives,
            usual,
        }
    }
}

impl Database {
    /// The next laps of the log, `limit` at most, after the one with the id
    /// `after`.
    pub fn lap_rows(&self, after: i64, limit: usize) -> Result<LapRows, DbError> {
        let mut statement = self.conn().prepare_cached(
            "SELECT id, drive, ended_at, lane, length_mm, laps, time_known,
                 CASE WHEN laps = 1 AND off_pace = 0 THEN time_ms - coalesce(paused_ms, 0) END
             FROM laps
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
                clock_known: row.get(6)?,
                time_ms: (row.get::<_, Option<i64>>(7)?)
                    .and_then(|ms| u32::try_from(ms).ok())
                    .filter(|&ms| ms > 0),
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
                     distance_mm, without_length, time_ms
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
                    time_ms: row.get(8)?,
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

    /// The laps that ended in the minute beginning at `at` (Unix seconds),
    /// in turn: the lane and the track of each.
    pub fn laps_in_minute(&self, at: i64) -> Result<Vec<LapPlace>, DbError> {
        let from = at.saturating_mul(1_000);
        self.conn()
            .prepare_cached(
                "SELECT lane, track FROM laps JOIN lap_drives ON lap_drives.id = laps.drive
                 WHERE laps.ended_at >= ?1 AND laps.ended_at < ?2
                 ORDER BY laps.ended_at, laps.id",
            )?
            .query_map([from, from.saturating_add(MINUTE_MS)], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect::<Result<_, _>>()
            .map_err(DbError::from)
    }

    /// All of it in one go, holding the database meanwhile.
    #[cfg(test)]
    pub(crate) fn lap_sums(&self, time: &LocalTime) -> Result<LapSums, DbError> {
        let mut sums = SumUp::default();
        while sums.add(self.lap_rows(sums.last(), 7)?) {}
        Ok(sums.finish(self.lap_drives()?, time))
    }

    /// What a lap usually takes on each track, in one go.
    #[cfg(test)]
    pub(crate) fn usual_laps(&self) -> UsualLaps {
        let mut sums = SumUp::default();
        while sums.add(self.lap_rows(sums.last(), 7).unwrap()) {}
        sums.usual(&self.lap_drives().unwrap())
    }
}
