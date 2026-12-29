//! Reading the lap log: laps by filters in pages, their totals and the
//! passes that did not count. Every step here looks at so many laps at
//! most, for the caller to let go of the database in between: the log
//! grows without limit, and a race may be under way.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::str::FromStr;
use std::time::{Duration, UNIX_EPOCH};

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, Value, ValueRef};
use rusqlite::{OptionalExtension, Row, params, params_from_iter};
use serde::{Deserialize, Serialize};

use super::LapOrigin;
use crate::csv::csv_row;
use crate::db::{Database, DbError};
use crate::results::utc_timestamp;

/// How many laps one step looks at.
#[cfg(not(test))]
fn step_laps() -> i64 {
    10_000
}

#[cfg(test)]
thread_local! {
    /// Few in tests, which have few laps.
    pub(super) static STEP: std::cell::Cell<i64> = const { std::cell::Cell::new(7) };
}

#[cfg(test)]
fn step_laps() -> i64 {
    STEP.get()
}

/// Whose laps are meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LapDriver {
    /// Nobody is known to have driven them.
    Unknown,
    Id(i64),
}

/// What a lap was driven in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum LapKind {
    Practice,
    Qualifying,
    Race,
    Mini,
    /// No run: driven while nothing was measured.
    Free,
}

impl LapKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Practice => "practice",
            Self::Qualifying => "qualifying",
            Self::Race => "race",
            Self::Mini => "mini",
            Self::Free => "free",
        }
    }
}

/// What became of a lap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum LapState {
    /// Its run is still under way, or not decided yet after a crash.
    UnderWay,
    /// It is one of its result.
    Counted,
    /// Driven, but taken off by a penalty or a correction.
    Deducted,
    /// Its run was thrown away.
    Discarded,
    /// Its run was restarted.
    Restarted,
    /// Its result was deleted.
    Deleted,
    /// Driven without a run.
    Free,
}

impl LapState {
    pub fn name(self) -> &'static str {
        match self {
            Self::UnderWay => "under_way",
            Self::Counted => "counted",
            Self::Deducted => "deducted",
            Self::Discarded => "discarded",
            Self::Restarted => "restarted",
            Self::Deleted => "deleted",
            Self::Free => "free",
        }
    }
}

/// Reads an enum from its name in the log, which the tables check.
macro_rules! read_by_name {
    ($name:ident: $($variant:ident),+) => {
        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                let name = value.as_str()?;
                [$(Self::$variant),+]
                    .into_iter()
                    .find(|known| known.name() == name)
                    .ok_or(FromSqlError::InvalidType)
            }
        }
    };
}
read_by_name!(LapKind: Practice, Qualifying, Race, Mini, Free);
read_by_name!(LapState: UnderWay, Counted, Deducted, Discarded, Restarted, Deleted, Free);
read_by_name!(LapOrigin: Measured, TakenOver, Imported);

/// Which laps are meant: those that fit everything given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LapFilter {
    /// Ended at or after this time, in Unix milliseconds.
    pub from: Option<i64>,
    /// Ended before this time.
    pub to: Option<i64>,
    /// The id of a track profile.
    pub track: Option<String>,
    /// The track lane, counting from 1.
    pub lane: Option<i64>,
    pub driver: Option<LapDriver>,
    pub car: Option<i64>,
    pub kind: Option<LapKind>,
    pub state: Option<LapState>,
    pub origin: Option<LapOrigin>,
}

impl LapFilter {
    /// The conditions on `lap` (laps) and `drive` (lap_drives) but for the
    /// time, with their values.
    fn conditions(&self) -> (String, Vec<Value>) {
        let (mut sql, mut values) = (String::new(), Vec::new());
        let mut add = |condition: &str, value: Value| {
            values.push(value);
            let _ = write!(sql, " AND {condition} ?{}", values.len());
        };
        if let Some(track) = &self.track {
            add("drive.track =", track.clone().into());
        }
        if let Some(lane) = self.lane {
            add("lap.lane =", lane.into());
        }
        if let Some(car) = self.car {
            add("lap.car =", car.into());
        }
        if let Some(kind) = self.kind {
            add("drive.kind =", kind.name().to_owned().into());
        }
        if let Some(origin) = self.origin {
            add("drive.origin =", origin.name().to_owned().into());
        }
        if let Some(LapDriver::Id(driver)) = self.driver {
            add("lap.driver =", driver.into());
        }
        match self.state {
            None => {}
            Some(LapState::Deducted) => {
                sql.push_str(" AND drive.state = 'counted' AND lap.counted = 0")
            }
            Some(LapState::Counted) => {
                sql.push_str(" AND drive.state = 'counted' AND lap.counted = 1")
            }
            Some(state) => add("drive.state =", state.name().to_owned().into()),
        }
        if self.driver == Some(LapDriver::Unknown) {
            sql.push_str(" AND lap.driver IS NULL");
        }
        (sql, values)
    }

    /// Whether the days kept of laps deleted can be told by it too.
    fn fits_days(&self) -> bool {
        self.driver.is_none() && self.car.is_none() && self.state.is_none() && self.origin.is_none()
    }
}

/// A place in the laps, newest first: the lap before it was the last read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LapCursor {
    ended_ms: i64,
    id: i64,
}

impl LapCursor {
    const NEWEST: Self = Self {
        ended_ms: i64::MAX,
        id: i64::MAX,
    };
}

impl std::fmt::Display for LapCursor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.ended_ms, self.id)
    }
}

impl FromStr for LapCursor {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let (ended_ms, id) = text.split_once('.').ok_or(())?;
        Ok(Self {
            ended_ms: ended_ms.parse().map_err(drop)?,
            id: id.parse().map_err(drop)?,
        })
    }
}

/// A driver, team or car of a lap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LapRef {
    pub id: i64,
    pub name: String,
}

/// A track or race profile of a lap, by the name it had then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LapProfile {
    pub id: String,
    pub name: String,
}

/// A lap of the lap log. What is not known is `null`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = LoggedLap))]
pub struct LoggedLap {
    pub id: i64,
    /// When it ended, in UTC (RFC 3339, with milliseconds); if that is not
    /// known (`time_known`), when its run began.
    pub ended_at: String,
    pub time_known: bool,
    /// The run seems to begin before the one before it ended: the
    /// computer's clock was wrong.
    pub clock_behind: bool,
    pub kind: LapKind,
    pub state: LapState,
    pub origin: LapOrigin,
    /// The saved result it is of.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub result: Option<i64>,
    /// The name race control gave the run.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub run_name: Option<String>,
    /// The heat of a race in heats, counting from 1.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub heat: Option<i64>,
    /// The track profile, by the name it had then.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub track: Option<LapProfile>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub race_profile: Option<LapProfile>,
    /// The track lane, counting from 1.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub lane: Option<i64>,
    /// Which lap it is in the result, counting from 1.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub number: Option<i64>,
    /// More than one for laps known only by their number, without times.
    pub laps: i64,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub time_ms: Option<i64>,
    /// The sector times; `null` for a sector not timed.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub sectors_ms: Option<Vec<Option<i64>>>,
    /// How long the run was paused during the lap.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub paused_ms: Option<i64>,
    /// The top speed at the lane's speed trap, in millimetres a second.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub speed_mm_s: Option<i64>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub driver: Option<LapRef>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub team: Option<LapRef>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub car: Option<LapRef>,
    /// The car's scale then, 1 to this.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub scale: Option<i64>,
    /// How long the lane was then, in millimetres.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub length_mm: Option<i64>,
    /// The id of the device in the track profile that reported it.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub device: Option<String>,
    /// On which place it ended.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub place: Option<i64>,
    /// The fuel left as it ended, in percent.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub fuel: Option<f64>,
    /// The tires left as it ended, in percent.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub tires: Option<f64>,
    /// `slick` or `rain`.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub tire_type: Option<String>,
    /// By driving style, the factor on the fuel a lap uses normally.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub pace: Option<f64>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub rain: Option<bool>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub pit_stop: Option<bool>,
    /// Counted with a penalty: with an empty tank, worn or wrong tires.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub penalised: Option<bool>,
    /// The lap counts, but its time says nothing about the driving: it was
    /// begun in the heat before, or completed rolling out after the time.
    pub off_pace: bool,
    /// The last lap of its driver in the run.
    pub last: bool,
    pub disqualified: bool,
}

/// Up to this many laps a page can have, newest first.
#[derive(Debug, Default)]
pub struct LapsRead {
    pub laps: Vec<LoggedLap>,
    /// Where to read on; `None` once there is nothing more. Fewer laps
    /// than asked for, even none, may still have more after them.
    pub older: Option<LapCursor>,
}

/// Laps counted together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LapTotals {
    pub laps: i64,
    /// Those of them in the results.
    pub counted: i64,
    /// Their lap times together.
    pub time_ms: i64,
    /// The way driven in them, as far as the lane lengths are known.
    pub distance_mm: i64,
    /// Those of them whose lane length is not known.
    pub without_length: i64,
}

impl std::ops::AddAssign for LapTotals {
    fn add_assign(&mut self, other: Self) {
        self.laps += other.laps;
        self.counted += other.counted;
        self.time_ms += other.time_ms;
        self.distance_mm += other.distance_mm;
        self.without_length += other.without_length;
    }
}

/// The track lane laps or passes are of: the id of the track profile,
/// empty if unknown, and the lane counting from 1, 0 if unknown.
pub type TrackLane = (String, i64);

/// Passes of one reason on a track lane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassesCounted {
    pub lane: TrackLane,
    pub reason: String,
    pub passes: i64,
}

/// How many passes on a track lane came too soon, by how soon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlyPasses {
    pub lane: TrackLane,
    /// While nobody was in a run: cars are placed by hand then.
    pub free: bool,
    /// The time since the pass before, down to a tenth of a second.
    pub gap_ms: i64,
    pub passes: i64,
}

/// The columns of the counts, over `lap` (laps) and `drive` (lap_drives).
pub(super) const TOTALS: &str = "sum(lap.laps),
    coalesce(sum(lap.laps) FILTER (WHERE drive.state = 'counted' AND lap.counted = 1), 0),
    coalesce(sum(lap.time_ms), 0),
    coalesce(sum(lap.length_mm * lap.laps), 0),
    coalesce(sum(lap.laps) FILTER (WHERE lap.length_mm IS NULL), 0)";

fn totals_from(row: &Row<'_>, first: usize) -> rusqlite::Result<LapTotals> {
    Ok(LapTotals {
        laps: row.get(first)?,
        counted: row.get(first + 1)?,
        time_ms: row.get(first + 2)?,
        distance_mm: row.get(first + 3)?,
        without_length: row.get(first + 4)?,
    })
}

/// `ms`, in Unix milliseconds, as RFC 3339 writes it in UTC.
fn utc_with_millis(ms: i64) -> String {
    let ms = u64::try_from(ms).unwrap_or_default();
    let whole = utc_timestamp(UNIX_EPOCH + Duration::from_secs(ms / 1_000));
    format!("{}.{:03}Z", whole.trim_end_matches('Z'), ms % 1_000)
}

impl Database {
    /// The lap [`step_laps`] laps after `before`: up to there one step reads.
    /// `None`: up to the oldest.
    fn step_end(
        &self,
        filter: &LapFilter,
        before: LapCursor,
    ) -> Result<Option<LapCursor>, DbError> {
        Ok(self
            .conn()
            .prepare_cached(
                "SELECT ended_at, id FROM laps
                 WHERE (ended_at, id) < (?1, ?2) AND ended_at >= ?3
                 ORDER BY ended_at DESC, id DESC LIMIT 1 OFFSET ?4",
            )?
            .query_row(
                params![
                    before.ended_ms,
                    before.id,
                    filter.from.unwrap_or(i64::MIN),
                    step_laps() - 1
                ],
                |row| {
                    Ok(LapCursor {
                        ended_ms: row.get(0)?,
                        id: row.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    /// The conditions for the laps of one step of `filter` after `before`,
    /// their values, and where the step ends.
    #[allow(clippy::type_complexity)]
    fn step(
        &self,
        filter: &LapFilter,
        before: Option<LapCursor>,
    ) -> Result<(String, Vec<Value>, Option<LapCursor>), DbError> {
        let newest = LapCursor {
            ended_ms: filter.to.unwrap_or(i64::MAX),
            id: i64::MIN,
        };
        let before = match before {
            Some(before) if filter.to.is_none_or(|to| before.ended_ms < to) => before,
            _ if filter.to.is_some() => newest,
            _ => LapCursor::NEWEST,
        };
        let end = self.step_end(filter, before)?;
        let (mut sql, mut values) = filter.conditions();
        let at = values.len();
        let _ = write!(
            sql,
            " AND (lap.ended_at, lap.id) < (?{}, ?{}) AND lap.ended_at >= ?{}",
            at + 1,
            at + 2,
            at + 3
        );
        values.push(before.ended_ms.into());
        values.push(before.id.into());
        values.push(filter.from.unwrap_or(i64::MIN).into());
        if let Some(end) = end {
            let _ = write!(
                sql,
                " AND (lap.ended_at, lap.id) >= (?{}, ?{})",
                at + 4,
                at + 5
            );
            values.push(end.ended_ms.into());
            values.push(end.id.into());
        }
        Ok((sql, values, end))
    }

    /// At most `limit` laps of `filter`, newest first: the latest, or
    /// those before `before`.
    pub fn read_laps(
        &self,
        filter: &LapFilter,
        before: Option<LapCursor>,
        limit: usize,
    ) -> Result<LapsRead, DbError> {
        let (conditions, values, end) = self.step(filter, before)?;
        let limit = limit.max(1);
        let mut statement = self.conn().prepare_cached(&format!(
            "SELECT lap.id, lap.ended_at, lap.time_known, drive.clock_behind, drive.kind,
                 iif(drive.state = 'counted' AND lap.counted = 0, 'deducted', drive.state),
                 drive.origin, drive.result, run_names.name, drive.heat, drive.track,
                 drive.track_name, drive.race_profile, drive.race_name, lap.lane, lap.number,
                 lap.laps, lap.time_ms, lap.sectors_ms, lap.paused_ms, lap.speed_mm_s,
                 lap.driver, drivers.first_name, drivers.last_name, lap.team, teams.name,
                 lap.car, cars.name, lap.scale, lap.length_mm, lap.device, lap.place, lap.fuel,
                 lap.tires, lap.tire_type, lap.pace, lap.rain, lap.pit_stop, lap.penalised,
                 lap.last, lap.disqualified, lap.off_pace
             FROM laps AS lap INDEXED BY laps_ended_at
             CROSS JOIN lap_drives AS drive ON drive.id = lap.drive
             LEFT JOIN run_names ON run_names.run = drive.run
             LEFT JOIN drivers ON drivers.id = lap.driver
             LEFT JOIN teams ON teams.id = lap.team
             LEFT JOIN cars ON cars.id = lap.car
             WHERE 1 {conditions}
             ORDER BY lap.ended_at DESC, lap.id DESC LIMIT {}",
            limit + 1
        ))?;
        let mut laps = statement
            .query_map(params_from_iter(values), |row| {
                let cursor = LapCursor {
                    id: row.get(0)?,
                    ended_ms: row.get(1)?,
                };
                Ok((cursor, lap_from(row)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let more = laps.len() > limit;
        laps.truncate(limit);
        let older = if more {
            laps.last().map(|(cursor, _)| *cursor)
        } else {
            end
        };
        Ok(LapsRead {
            laps: laps.into_iter().map(|(_, lap)| lap).collect(),
            older,
        })
    }

    /// Adds the next laps of `filter` before `before` to `totals`, by
    /// track lane, and answers where to go on; `None` once all are in.
    pub fn add_lap_totals(
        &self,
        filter: &LapFilter,
        before: Option<LapCursor>,
        totals: &mut BTreeMap<TrackLane, LapTotals>,
    ) -> Result<Option<LapCursor>, DbError> {
        let (conditions, values, end) = self.step(filter, before)?;
        let mut statement = self.conn().prepare_cached(&format!(
            "SELECT coalesce(drive.track, ''), coalesce(lap.lane, 0), {TOTALS}
             FROM laps AS lap INDEXED BY laps_ended_at
             CROSS JOIN lap_drives AS drive ON drive.id = lap.drive
             WHERE 1 {conditions} GROUP BY 1, 2"
        ))?;
        let mut rows = statement.query(params_from_iter(values))?;
        while let Some(row) = rows.next()? {
            let lane = (row.get(0)?, row.get(1)?);
            *totals.entry(lane).or_default() += totals_from(row, 2)?;
        }
        Ok(end)
    }

    /// What is kept of the laps deleted that `filter` means: of the days
    /// its period touches. `None` if the days do not tell, as with a
    /// driver.
    pub fn deleted_lap_totals(&self, filter: &LapFilter) -> Result<Option<LapTotals>, DbError> {
        if !filter.fits_days() {
            return Ok(None);
        }
        let totals = self
            .conn()
            .prepare_cached(
                "SELECT coalesce(sum(laps), 0), coalesce(sum(counted), 0),
                     coalesce(sum(time_ms), 0), coalesce(sum(distance_mm), 0),
                     coalesce(sum(without_length), 0)
                 FROM lap_day_totals
                 WHERE (?1 IS NULL OR day >= date(?1 / 1000, 'unixepoch', 'localtime'))
                     AND (?2 IS NULL OR day <= date((?2 - 1) / 1000, 'unixepoch', 'localtime'))
                     AND (?3 IS NULL OR track = ?3) AND (?4 IS NULL OR lane = ?4)
                     AND (?5 IS NULL OR kind = ?5)",
            )?
            .query_row(
                params![
                    filter.from,
                    filter.to,
                    filter.track,
                    filter.lane,
                    filter.kind.map(LapKind::name)
                ],
                |row| totals_from(row, 0),
            )?;
        Ok(Some(totals))
    }

    /// The passes that did not count, by track lane and reason. Of
    /// `filter` only the period, track, lane, kind and origin matter.
    pub fn uncounted_passes(&self, filter: &LapFilter) -> Result<Vec<PassesCounted>, DbError> {
        let passes = self
            .conn()
            .prepare_cached(&format!(
                "SELECT coalesce(drive.track, ''), coalesce(pass.lane, 0), pass.reason, count(*)
                 FROM lap_passes AS pass JOIN lap_drives AS drive ON drive.id = pass.drive
                 WHERE {PASSES} GROUP BY 1, 2, 3 ORDER BY 1, 2, 4 DESC, 3"
            ))?
            .query_map(params_of_passes(filter), |row| {
                Ok(PassesCounted {
                    lane: (row.get(0)?, row.get(1)?),
                    reason: row.get(2)?,
                    passes: row.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(passes)
    }

    /// How soon after the one before the passes came that came too soon;
    /// `filter` as for [`uncounted_passes`](Self::uncounted_passes).
    pub fn early_passes(&self, filter: &LapFilter) -> Result<Vec<EarlyPasses>, DbError> {
        let passes = self
            .conn()
            .prepare_cached(&format!(
                "SELECT coalesce(drive.track, ''), coalesce(pass.lane, 0), drive.kind = 'free',
                     pass.gap_ms / 100 * 100, count(*)
                 FROM lap_passes AS pass JOIN lap_drives AS drive ON drive.id = pass.drive
                 WHERE {PASSES} AND pass.reason = 'too_soon' AND pass.gap_ms IS NOT NULL
                 GROUP BY 1, 2, 3, 4"
            ))?
            .query_map(params_of_passes(filter), |row| {
                Ok(EarlyPasses {
                    lane: (row.get(0)?, row.get(1)?),
                    free: row.get(2)?,
                    gap_ms: row.get(3)?,
                    passes: row.get(4)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(passes)
    }

    /// The track profiles laps are of, by the name each had last.
    pub fn lap_tracks(&self) -> Result<Vec<LapProfile>, DbError> {
        // Of columns beside max(), SQLite takes those of its row.
        let tracks = self
            .conn()
            .prepare_cached(
                "SELECT track, track_name, max(id) FROM lap_drives
                 WHERE track IS NOT NULL GROUP BY track ORDER BY track_name COLLATE NOCASE, track",
            )?
            .query_map([], |row| {
                let id: String = row.get(0)?;
                let name: Option<String> = row.get(1)?;
                Ok(LapProfile {
                    name: name.unwrap_or_else(|| id.clone()),
                    id,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(tracks)
    }
}

/// Which passes a filter means, with [`params_of_passes`].
const PASSES: &str = "pass.at >= ?1 AND pass.at < ?2 AND (?3 IS NULL OR drive.track = ?3)
    AND (?4 IS NULL OR pass.lane = ?4) AND (?5 IS NULL OR drive.kind = ?5)
    AND (?6 IS NULL OR drive.origin = ?6)";

fn params_of_passes(filter: &LapFilter) -> impl rusqlite::Params + '_ {
    (
        filter.from.unwrap_or(i64::MIN),
        filter.to.unwrap_or(i64::MAX),
        &filter.track,
        filter.lane,
        filter.kind.map(LapKind::name),
        filter.origin.map(LapOrigin::name),
    )
}

/// The lap in `row`, as [`Database::read_laps`] asks for it.
fn lap_from(row: &Row<'_>) -> rusqlite::Result<LoggedLap> {
    let profile = |at: usize| -> rusqlite::Result<Option<LapProfile>> {
        let (id, name): (Option<String>, Option<String>) = (row.get(at)?, row.get(at + 1)?);
        Ok(id.map(|id| LapProfile {
            name: name.unwrap_or_else(|| id.clone()),
            id,
        }))
    };
    let known = |at: usize| -> rusqlite::Result<Option<LapRef>> {
        let (id, name): (Option<i64>, Option<String>) = (row.get(at)?, row.get(at + 1)?);
        let name = name.unwrap_or_default();
        Ok(id.map(|id| LapRef { id, name }))
    };
    let sectors: Option<String> = row.get(18)?;
    let (first, last): (Option<String>, Option<String>) = (row.get(22)?, row.get(23)?);
    let name = [first, last].into_iter().flatten().collect::<Vec<_>>();
    Ok(LoggedLap {
        id: row.get(0)?,
        ended_at: utc_with_millis(row.get(1)?),
        time_known: row.get(2)?,
        clock_behind: row.get(3)?,
        kind: row.get(4)?,
        state: row.get(5)?,
        origin: row.get(6)?,
        result: row.get(7)?,
        run_name: row.get(8)?,
        heat: row.get(9)?,
        track: profile(10)?,
        race_profile: profile(12)?,
        lane: row.get(14)?,
        number: row.get(15)?,
        laps: row.get(16)?,
        time_ms: row.get(17)?,
        sectors_ms: sectors.and_then(|sectors| serde_json::from_str(&sectors).ok()),
        paused_ms: row.get(19)?,
        speed_mm_s: row.get(20)?,
        driver: row.get::<_, Option<i64>>(21)?.map(|id| LapRef {
            id,
            name: name.join(" "),
        }),
        team: known(24)?,
        car: known(26)?,
        scale: row.get(28)?,
        length_mm: row.get(29)?,
        device: row.get(30)?,
        place: row.get(31)?,
        fuel: row.get(32)?,
        tires: row.get(33)?,
        tire_type: row.get(34)?,
        pace: row.get(35)?,
        rain: row.get(36)?,
        pit_stop: row.get(37)?,
        penalised: row.get(38)?,
        last: row.get(39)?,
        disqualified: row.get(40)?,
        off_pace: row.get(41)?,
    })
}

/// The columns of [`LoggedLap::csv_row`].
pub const LAPS_CSV_COLUMNS: [&str; 39] = [
    "ended_at",
    "time_known",
    "kind",
    "state",
    "origin",
    "result",
    "run_name",
    "heat",
    "track_id",
    "track",
    "race_profile_id",
    "race_profile",
    "lane",
    "lap",
    "laps",
    "time_s",
    "sectors_s",
    "paused_s",
    "speed_m_s",
    "driver_id",
    "driver",
    "team_id",
    "team",
    "car_id",
    "car",
    "scale",
    "length_m",
    "device",
    "place",
    "fuel_percent",
    "tires_percent",
    "tire_type",
    "pace",
    "rain",
    "pit_stop",
    "penalised",
    "disqualified",
    "clock_behind",
    "off_pace",
];

impl LoggedLap {
    /// Its line of a CSV file; what is not known is empty.
    pub fn csv_row(&self) -> String {
        fn text<T: ToString>(value: &Option<T>) -> String {
            value.as_ref().map(T::to_string).unwrap_or_default()
        }
        /// `value` thousandths, as "1.234".
        fn thousandths(value: Option<i64>) -> String {
            let split = |v: i64| format!("{}.{:03}", v / 1_000, v % 1_000);
            value.map(split).unwrap_or_default()
        }
        let profile = |value: &Option<LapProfile>| {
            let of = |LapProfile { id, name }: &_| [id.clone(), name.clone()];
            value.as_ref().map(of).unwrap_or_default()
        };
        let known = |value: &Option<LapRef>| {
            let of = |LapRef { id, name }: &_| [id.to_string(), name.clone()];
            value.as_ref().map(of).unwrap_or_default()
        };
        let [track_id, track] = profile(&self.track);
        let [race_id, race] = profile(&self.race_profile);
        let [driver_id, driver] = known(&self.driver);
        let [team_id, team] = known(&self.team);
        let [car_id, car] = known(&self.car);
        let sectors = self.sectors_ms.iter().flatten().copied();
        let columns: [String; LAPS_CSV_COLUMNS.len()] = [
            self.ended_at.clone(),
            self.time_known.to_string(),
            self.kind.name().to_owned(),
            self.state.name().to_owned(),
            self.origin.name().to_owned(),
            text(&self.result),
            text(&self.run_name),
            text(&self.heat),
            track_id,
            track,
            race_id,
            race,
            text(&self.lane),
            text(&self.number),
            self.laps.to_string(),
            thousandths(self.time_ms),
            sectors.map(thousandths).collect::<Vec<_>>().join(" "),
            thousandths(self.paused_ms),
            thousandths(self.speed_mm_s),
            driver_id,
            driver,
            team_id,
            team,
            car_id,
            car,
            text(&self.scale),
            thousandths(self.length_mm),
            text(&self.device),
            text(&self.place),
            text(&self.fuel),
            text(&self.tires),
            text(&self.tire_type),
            text(&self.pace),
            text(&self.rain),
            text(&self.pit_stop),
            text(&self.penalised),
            self.disqualified.to_string(),
            self.clock_behind.to_string(),
            self.off_pace.to_string(),
        ];
        csv_row(&columns)
    }
}
