//! Laps driven while nothing is measured. Nobody is known to drive them,
//! so they have no driver, car or team and count for the track alone.

use rusqlite::{OptionalExtension, params};

use super::project::{LapRow, PassRow, Rows};
use super::{DriveHead, DriveState, LapOrigin, UncountedPass};
use crate::db::{Database, DbError};

/// How long nothing may be driven before the next lap begins another drive.
const DRIVE_GAP_MS: i64 = 30 * 60 * 1_000;

/// Laps and passes of free driving since the last ones.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FreeLaps {
    /// Id and name of the track profile.
    pub track: (String, String),
    /// How long each track lane is, in millimetres.
    pub lane_lengths_mm: Vec<Option<u32>>,
    pub laps: Vec<FreeLap>,
    /// Passes that came too soon after the one before.
    pub passes: Vec<UncountedPass>,
}

/// A lap of free driving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeLap {
    /// The track lane, counting from 1.
    pub lane: usize,
    /// When it ended, in Unix milliseconds.
    pub ended_ms: i64,
    pub time_ms: u64,
    /// The id of the device that reported the pass.
    pub device: Option<String>,
}

impl Database {
    /// Writes laps of free driving: to the drive before them, if that was
    /// free driving on the same track a short time ago, else to a new one.
    pub fn log_free_laps(&self, free: &FreeLaps) -> Result<(), DbError> {
        let begun = |lap: &FreeLap| lap.ended_ms - lap.time_ms as i64;
        let ends = free.laps.iter().map(|lap| lap.ended_ms);
        let passes = || free.passes.iter().filter_map(|pass| pass.at_ms);
        let Some(last) = ends.chain(passes()).max() else {
            return Ok(());
        };
        let first = free.laps.iter().map(begun).chain(passes()).min();
        let first = first.unwrap_or(last);
        let rows = Rows {
            laps: free
                .laps
                .iter()
                .map(|lap| LapRow {
                    entry: lap.lane,
                    lane: Some(lap.lane),
                    laps: 1,
                    counted: true,
                    ended_ms: lap.ended_ms,
                    time_known: true,
                    time_ms: Some(lap.time_ms),
                    length_mm: free.lane_lengths_mm.get(lap.lane - 1).copied().flatten(),
                    device: lap.device.clone(),
                    ..LapRow::default()
                })
                .collect(),
            passes: free
                .passes
                .iter()
                .map(|pass| PassRow {
                    entry: pass.entry,
                    lane: pass.lane,
                    at_ms: pass.at_ms.unwrap_or(last),
                    time_known: pass.at_ms.is_some(),
                    clock_ms: None,
                    reason: pass.reason,
                    device: pass.device.clone(),
                    gap_ms: pass.gap_ms,
                    driven: None,
                    place: None,
                })
                .collect(),
        };
        self.atomically(|db| {
            let drive = match db.free_drive_before(free, first)? {
                Some(drive) => drive,
                None => {
                    let head = DriveHead {
                        heat: None,
                        kind: "free",
                        started_ms: Some(first),
                        track: free.track.clone(),
                        race_profile: (String::new(), String::new()),
                    };
                    let drive =
                        db.insert_drive(None, &head, DriveState::Free, LapOrigin::Measured)?;
                    db.set_lane_lengths(drive, &free.lane_lengths_mm)?;
                    drive
                }
            };
            db.insert_rows(drive, &rows)?;
            db.conn()
                .prepare_cached("UPDATE lap_drives SET ended_at = ?2 WHERE id = ?1")?
                .execute(params![drive, last])?;
            Ok(())
        })
    }

    /// The drive written last, if laps of `free` from `first` on belong to
    /// it.
    fn free_drive_before(&self, free: &FreeLaps, first: i64) -> Result<Option<i64>, DbError> {
        let lengths = free
            .lane_lengths_mm
            .iter()
            .any(Option::is_some)
            .then(|| serde_json::to_string(&free.lane_lengths_mm).expect("numbers serialize"));
        Ok(self
            .conn()
            .prepare_cached(
                "SELECT id FROM (SELECT * FROM lap_drives ORDER BY id DESC LIMIT 1)
                 WHERE kind = 'free' AND origin = 'measured' AND track = ?1 AND track_name = ?2
                     AND lane_lengths_mm IS ?3 AND ?4 - ended_at BETWEEN ?5 AND ?6",
            )?
            .query_row(
                params![
                    free.track.0,
                    free.track.1,
                    lengths,
                    first,
                    // Laps overlap: other lanes drive meanwhile.
                    -DRIVE_GAP_MS,
                    DRIVE_GAP_MS
                ],
                |row| row.get(0),
            )
            .optional()?)
    }
}
