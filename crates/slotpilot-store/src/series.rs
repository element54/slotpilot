//! Race series: rounds, each with one race result (a race, or the overall
//! result of a race in heats) and maybe a qualifying for the pole, a
//! points scheme copied into the series, dropped results and a tie-break.
//! A series is for drivers or for saved teams. The table is worked out
//! from the results whenever asked ([`crate::series_table`]); the series
//! keeps only which results its rounds have.
//!
//! Points schemes may be saved as templates beside the three built in
//! ([`PointsScheme::builtin`]); a series takes a copy when it is created,
//! so changing the template later changes no series.
//!
//! Every round is a race evening ([`crate::evening`]), from its planning
//! on, and may be done without one begun: with a race assigned by hand or
//! imported. The series keeps its regular drivers and its plan, which its
//! evenings follow until they have their own or begin
//! ([`crate::evening_plan`]).

use std::collections::HashMap;
use std::fmt;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::db::{Database, DbError};
use crate::entrants::EntrantInput;
use crate::evening::{EveningId, TemplateSection, json_column};
use crate::foreign_tracks::DayTrack;
use crate::results::{RaceResult, ResultId, ResultKind, results_touched};
use crate::series_table::{Table, series_table};

/// The most places a points scheme gives points for.
pub const MAX_SCHEME_PLACES: usize = 100;
/// The most points for a place or a bonus.
pub const MAX_POINTS: u32 = 10_000;
/// The most characters of the name of a series, a round or a template.
pub const MAX_SERIES_NAME_CHARS: usize = 80;
/// The most dropped results a series may have.
pub const MAX_DROP_RESULTS: u32 = 100;

/// A series' id, assigned by the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SeriesId(pub i64);

/// A round's id, assigned by the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoundId(pub i64);

/// A saved points scheme's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SchemeId(pub i64);

/// Who a series ranks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SeriesKind {
    /// Drivers: only races without teams count.
    #[default]
    Drivers,
    /// Saved teams: only races of saved teams count.
    Teams,
}

impl SeriesKind {
    fn as_str(self) -> &'static str {
        match self {
            SeriesKind::Drivers => "drivers",
            SeriesKind::Teams => "teams",
        }
    }

    pub(crate) fn parse(text: &str) -> Self {
        match text {
            "teams" => SeriesKind::Teams,
            _ => SeriesKind::Drivers,
        }
    }
}

/// How equal totals are told apart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TieBreak {
    /// More wins, then more second places and so on; then the better
    /// result in the last round both drove.
    #[default]
    Places,
    /// The better result in the last round both drove.
    LastRound,
    /// Equal totals share the place.
    Shared,
}

impl TieBreak {
    fn as_str(self) -> &'static str {
        match self {
            TieBreak::Places => "places",
            TieBreak::LastRound => "last_round",
            TieBreak::Shared => "shared",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "last_round" => TieBreak::LastRound,
            "shared" => TieBreak::Shared,
            _ => TieBreak::Places,
        }
    }
}

/// Points by place and the bonuses; a bonus of 0 is none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct PointsScheme {
    /// The points of each place, the first place first; places beyond get
    /// none. Not used when `linear`.
    #[serde(default)]
    pub points: Vec<u32>,
    /// The first place gets as many points as entries started, each
    /// following place one less.
    #[serde(default)]
    pub linear: bool,
    /// For the fastest lap of the race.
    #[serde(default)]
    pub fastest_lap: u32,
    /// For the pole of the round's qualifying.
    #[serde(default)]
    pub pole: u32,
    /// For every entry that started.
    #[serde(default)]
    pub participation: u32,
}

/// The names of the points schemes built in.
pub const BUILTIN_SCHEMES: [&str; 3] = ["f1", "linear", "club"];

impl PointsScheme {
    /// Grand prix points: 25-18-15-12-10-8-6-4-2-1.
    pub fn f1() -> Self {
        PointsScheme {
            points: vec![25, 18, 15, 12, 10, 8, 6, 4, 2, 1],
            ..PointsScheme::default()
        }
    }

    /// As many points for the first as entries started, one less for each
    /// following place.
    pub fn linear() -> Self {
        PointsScheme {
            linear: true,
            ..PointsScheme::default()
        }
    }

    /// For clubs: 10-8-6-5-4-3-2-1.
    pub fn club() -> Self {
        PointsScheme {
            points: vec![10, 8, 6, 5, 4, 3, 2, 1],
            ..PointsScheme::default()
        }
    }

    /// The scheme built in under `name` ([`BUILTIN_SCHEMES`]).
    pub fn builtin(name: &str) -> Option<Self> {
        match name {
            "f1" => Some(Self::f1()),
            "linear" => Some(Self::linear()),
            "club" => Some(Self::club()),
            _ => None,
        }
    }

    fn check(&self) -> Result<(), SeriesError> {
        let too_many = self.points.len() > MAX_SCHEME_PLACES;
        let too_high = self
            .points
            .iter()
            .chain([&self.fastest_lap, &self.pole, &self.participation])
            .any(|&points| points > MAX_POINTS);
        if too_many || too_high {
            Err(SeriesError::InvalidScheme)
        } else {
            Ok(())
        }
    }
}

/// A saved points scheme to start series from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SchemeTemplate {
    pub id: i64,
    pub name: String,
    pub scheme: PointsScheme,
}

/// A round of a series.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesRound))]
pub struct SeriesRound {
    pub id: i64,
    /// May be empty: then the round is named by its number.
    pub name: String,
    /// The planned day, `YYYY-MM-DD`.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub date: Option<String>,
    /// The planned track profile's id.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub track: Option<String>,
    /// The track of another installation it is planned on, which has no
    /// profile here; `track` is then `null`. Missing otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub foreign_track: Option<DayTrack>,
    /// The race result's id; `None` while the round is open.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub race: Option<i64>,
    /// The qualifying's id, for the pole.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub qualifying: Option<i64>,
    /// The id of the evening the round is.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub evening: Option<i64>,
    /// The evening does not take place: no result is assigned to the round
    /// unless it is chosen.
    pub cancelled: bool,
}

/// A series with its rounds, by date (rounds without one last), then in
/// the order they were added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Series {
    pub id: i64,
    pub name: String,
    pub kind: SeriesKind,
    pub scheme: PointsScheme,
    /// How many of the worst rounds of each competitor are dropped.
    pub drop_results: u32,
    pub tie_break: TieBreak,
    /// Closed: read only, offered nowhere to assign results.
    pub closed: bool,
    pub rounds: Vec<SeriesRound>,
    /// The regular drivers with their cars, whom its evenings begin with
    /// unless they have their own; without anybody deleted since.
    pub entrants: Vec<EntrantInput>,
    /// What its evenings drive unless they have their own plan; a copy, so
    /// changing or deleting the template it came from changes nothing.
    pub plan: Vec<TemplateSection>,
}

/// What the user enters to create or change a series.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SeriesInput {
    pub name: String,
    #[serde(default)]
    pub kind: SeriesKind,
    pub scheme: PointsScheme,
    #[serde(default)]
    pub drop_results: u32,
    #[serde(default)]
    pub tie_break: TieBreak,
}

/// What the user enters to plan or change a round.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesRoundInput))]
pub struct RoundInput {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub track: Option<String>,
}

/// Which result of a round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum RoundSlot {
    Race,
    Qualifying,
}

impl RoundSlot {
    fn column(self) -> &'static str {
        match self {
            RoundSlot::Race => "race_result",
            RoundSlot::Qualifying => "qualifying_result",
        }
    }

    /// The slot a result of `result`'s kind goes to, if it may count.
    pub fn of(result: &RaceResult) -> Option<RoundSlot> {
        match result.kind {
            ResultKind::Race if !result.mini => Some(RoundSlot::Race),
            ResultKind::Meeting => Some(RoundSlot::Race),
            ResultKind::Qualifying => Some(RoundSlot::Qualifying),
            _ => None,
        }
    }
}

/// Where a result is assigned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Assignment {
    pub series: i64,
    pub series_name: String,
    pub round: i64,
    /// The round's name, maybe empty.
    pub round_name: String,
    /// The round's number in the series, counting from 1.
    pub round_number: usize,
    pub slot: RoundSlot,
    pub closed: bool,
}

/// Why a series or a round was not changed.
#[derive(Debug)]
pub enum SeriesError {
    UnknownSeries,
    UnknownRound,
    UnknownScheme,
    UnknownResult,
    /// The name is empty.
    EmptyName,
    NameTooLong,
    /// Too many places, or points beyond [`MAX_POINTS`].
    InvalidScheme,
    /// More than [`MAX_DROP_RESULTS`].
    InvalidDropResults,
    /// A date that is not `YYYY-MM-DD`.
    InvalidDate,
    /// The series is closed.
    Closed,
    /// Practice, a heat, a mini race: nothing a series counts.
    NotCountable,
    /// A race with teams in a driver series, or one not of saved teams in
    /// a team series.
    WrongEntrants,
    Db(DbError),
}

impl fmt::Display for SeriesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            SeriesError::UnknownSeries => "no such series",
            SeriesError::UnknownRound => "no such round",
            SeriesError::UnknownScheme => "no such points scheme",
            SeriesError::UnknownResult => "no such result",
            SeriesError::EmptyName => "the name must not be empty",
            SeriesError::NameTooLong => "the name is too long",
            SeriesError::InvalidScheme => "the points scheme is not valid",
            SeriesError::InvalidDropResults => "too many dropped results",
            SeriesError::InvalidDate => "the date is not valid",
            SeriesError::Closed => "the series is closed",
            SeriesError::NotCountable => "the result does not count for a series",
            SeriesError::WrongEntrants => "the result's entrants do not fit the series",
            SeriesError::Db(error) => return write!(f, "{error}"),
        };
        f.write_str(text)
    }
}

impl std::error::Error for SeriesError {}

impl From<DbError> for SeriesError {
    fn from(error: DbError) -> Self {
        SeriesError::Db(error)
    }
}

impl From<rusqlite::Error> for SeriesError {
    fn from(error: rusqlite::Error) -> Self {
        SeriesError::Db(DbError::Sqlite(error))
    }
}

/// `name` trimmed, if it is valid; `empty_ok` for a round.
fn checked_name(name: &str, empty_ok: bool) -> Result<String, SeriesError> {
    let name = name.trim();
    if name.is_empty() && !empty_ok {
        return Err(SeriesError::EmptyName);
    }
    if name.chars().count() > MAX_SERIES_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(SeriesError::NameTooLong);
    }
    Ok(name.to_owned())
}

/// Whether `text` is a day as `YYYY-MM-DD`.
pub fn valid_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10
        || !bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
    {
        return false;
    }
    let month: u32 = text[5..7].parse().unwrap_or(0);
    let day: u32 = text[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

impl SeriesInput {
    pub(crate) fn checked(&self) -> Result<SeriesInput, SeriesError> {
        self.scheme.check()?;
        if self.drop_results > MAX_DROP_RESULTS {
            return Err(SeriesError::InvalidDropResults);
        }
        Ok(SeriesInput {
            name: checked_name(&self.name, false)?,
            ..self.clone()
        })
    }
}

impl RoundInput {
    pub(crate) fn checked(&self) -> Result<RoundInput, SeriesError> {
        let date = self
            .date
            .as_deref()
            .map(str::trim)
            .filter(|date| !date.is_empty());
        if date.is_some_and(|date| !valid_date(date)) {
            return Err(SeriesError::InvalidDate);
        }
        let track = self
            .track
            .as_deref()
            .map(str::trim)
            .filter(|track| !track.is_empty());
        if track.is_some_and(|track| track.chars().count() > 200) {
            return Err(SeriesError::NameTooLong);
        }
        Ok(RoundInput {
            name: checked_name(&self.name, true)?,
            date: date.map(str::to_owned),
            track: track.map(str::to_owned),
        })
    }
}

/// Whether `result` may count in a series of `kind`: a driver series takes
/// only runs without teams, a team series only runs of saved teams.
pub fn fits(kind: SeriesKind, result: &RaceResult) -> bool {
    match kind {
        SeriesKind::Drivers => result.entries.iter().all(|entry| entry.team.is_none()),
        SeriesKind::Teams => {
            !result.entries.is_empty()
                && result
                    .entries
                    .iter()
                    .all(|entry| entry.team.as_ref().is_some_and(|team| team.id.is_some()))
        }
    }
}

/// Whether results of `entrants` could count in a series of `kind`, as
/// [`fits`] will ask of them: a team is a saved one or several drivers.
pub fn entrants_fit(kind: SeriesKind, entrants: &[EntrantInput]) -> bool {
    entrants
        .iter()
        .all(|entrant| entrant_fits(kind, entrant.team.is_some(), !entrant.co_drivers.is_empty()))
}

/// As [`entrants_fit`], for one entrant: whether it is a saved `team`, and
/// whether it has several drivers.
pub(crate) fn entrant_fits(kind: SeriesKind, team: bool, several: bool) -> bool {
    match kind {
        SeriesKind::Drivers => !team && !several,
        SeriesKind::Teams => team,
    }
}

const SERIES_COLUMNS: &str =
    "id, name, kind, scheme, drop_results, tie_break, closed, entrants, plan";

/// A series row before its rounds are read.
fn series_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Series> {
    let kind: String = row.get(2)?;
    let scheme: String = row.get(3)?;
    let tie_break: String = row.get(5)?;
    let drop_results: i64 = row.get(4)?;
    Ok(Series {
        id: row.get(0)?,
        name: row.get(1)?,
        kind: SeriesKind::parse(&kind),
        scheme: serde_json::from_str(&scheme).unwrap_or_default(),
        drop_results: u32::try_from(drop_results).unwrap_or(0),
        tie_break: TieBreak::parse(&tie_break),
        closed: row.get::<_, i64>(6)? != 0,
        rounds: Vec::new(),
        entrants: json_column(row, 7)?,
        plan: json_column(row, 8)?,
    })
}

impl Database {
    /// The saved points schemes, by name.
    pub fn scheme_templates(&self) -> Result<Vec<SchemeTemplate>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT id, name, scheme FROM points_schemes ORDER BY name COLLATE NOCASE, id",
        )?;
        let rows = statement
            .query_map([], |row| {
                let scheme: String = row.get(2)?;
                Ok(SchemeTemplate {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    scheme: serde_json::from_str(&scheme).unwrap_or_default(),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Saves a points scheme as a template.
    pub fn create_scheme_template(
        &self,
        name: &str,
        scheme: &PointsScheme,
    ) -> Result<SchemeTemplate, SeriesError> {
        scheme.check()?;
        let name = checked_name(name, false)?;
        let json = serde_json::to_string(scheme).expect("a scheme serializes");
        self.conn().execute(
            "INSERT INTO points_schemes (name, scheme) VALUES (?1, ?2)",
            params![name, json],
        )?;
        Ok(SchemeTemplate {
            id: self.conn().last_insert_rowid(),
            name,
            scheme: scheme.clone(),
        })
    }

    /// Changes a template; series made from it stay as they are.
    pub fn update_scheme_template(
        &self,
        id: SchemeId,
        name: &str,
        scheme: &PointsScheme,
    ) -> Result<SchemeTemplate, SeriesError> {
        scheme.check()?;
        let name = checked_name(name, false)?;
        let json = serde_json::to_string(scheme).expect("a scheme serializes");
        let changed = self.conn().execute(
            "UPDATE points_schemes SET name = ?2, scheme = ?3 WHERE id = ?1",
            params![id.0, name, json],
        )?;
        if changed == 0 {
            return Err(SeriesError::UnknownScheme);
        }
        Ok(SchemeTemplate {
            id: id.0,
            name,
            scheme: scheme.clone(),
        })
    }

    pub fn delete_scheme_template(&self, id: SchemeId) -> Result<(), SeriesError> {
        let deleted = self
            .conn()
            .execute("DELETE FROM points_schemes WHERE id = ?1", [id.0])?;
        if deleted == 0 {
            return Err(SeriesError::UnknownScheme);
        }
        Ok(())
    }

    /// Every series with its rounds, open ones first, then by name.
    pub fn series_list(&self) -> Result<Vec<Series>, DbError> {
        let mut statement = self.conn().prepare(&format!(
            "SELECT {SERIES_COLUMNS} FROM series ORDER BY closed, name COLLATE NOCASE, id"
        ))?;
        let mut list = statement
            .query_map([], series_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        for series in &mut list {
            self.complete_series(series)?;
        }
        Ok(list)
    }

    pub fn series(&self, id: SeriesId) -> Result<Option<Series>, DbError> {
        let series = self
            .conn()
            .query_row(
                &format!("SELECT {SERIES_COLUMNS} FROM series WHERE id = ?1"),
                [id.0],
                series_from_row,
            )
            .optional()?;
        match series {
            Some(mut series) => {
                self.complete_series(&mut series)?;
                Ok(Some(series))
            }
            None => Ok(None),
        }
    }

    /// Reads the rounds of `series`, and leaves out who was deleted.
    fn complete_series(&self, series: &mut Series) -> Result<(), DbError> {
        series.rounds = self.rounds(SeriesId(series.id))?;
        series.entrants = self.entrants_left(std::mem::take(&mut series.entrants))?;
        Ok(())
    }

    fn rounds(&self, series: SeriesId) -> Result<Vec<SeriesRound>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT round.id, round.name, round.date, round.track_id, round.race_result,
                 round.qualifying_result, evenings.id, coalesce(evenings.cancelled, 0),
                 foreign_tracks.uuid, foreign_tracks.name
             FROM series_rounds AS round LEFT JOIN evenings ON evenings.round_id = round.id
             LEFT JOIN foreign_tracks ON foreign_tracks.uuid = round.foreign_track
             WHERE round.series_id = ?1 ORDER BY round.date IS NULL, round.date, round.id",
        )?;
        let rounds = statement
            .query_map([series.0], |row| {
                Ok(SeriesRound {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    date: row.get(2)?,
                    track: row.get(3)?,
                    foreign_track: DayTrack::in_row(row, 8)?,
                    race: row.get(4)?,
                    qualifying: row.get(5)?,
                    evening: row.get(6)?,
                    cancelled: row.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rounds)
    }

    /// The series, or the error for an unknown one or, with `open`, a
    /// closed one.
    pub(crate) fn series_to_change(&self, id: SeriesId, open: bool) -> Result<Series, SeriesError> {
        let series = self.series(id)?.ok_or(SeriesError::UnknownSeries)?;
        if open && series.closed {
            return Err(SeriesError::Closed);
        }
        Ok(series)
    }

    pub fn create_series(&self, input: &SeriesInput) -> Result<Series, SeriesError> {
        let input = input.checked()?;
        let scheme = serde_json::to_string(&input.scheme).expect("a scheme serializes");
        self.conn().execute(
            "INSERT INTO series (name, kind, scheme, drop_results, tie_break)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                input.name,
                input.kind.as_str(),
                scheme,
                input.drop_results,
                input.tie_break.as_str()
            ],
        )?;
        let id = SeriesId(self.conn().last_insert_rowid());
        results_touched();
        self.series(id)?.ok_or(SeriesError::UnknownSeries)
    }

    /// Writes series `id`, or a new one, all at once and also a closed one,
    /// as another installation has it: with its entrants and its plan.
    pub(crate) fn write_series(
        &self,
        id: Option<SeriesId>,
        input: &SeriesInput,
        closed: bool,
        entrants: &[EntrantInput],
        plan: &[TemplateSection],
    ) -> Result<SeriesId, SeriesError> {
        let input = input.checked()?;
        let id = match id {
            Some(id) => id,
            None => SeriesId(self.create_series(&input)?.id),
        };
        self.conn().execute(
            "UPDATE series SET name = ?2, kind = ?3, scheme = ?4, drop_results = ?5,
                 tie_break = ?6, closed = ?7, entrants = ?8, plan = ?9 WHERE id = ?1",
            params![
                id.0,
                input.name,
                input.kind.as_str(),
                serde_json::to_string(&input.scheme).expect("a scheme serializes"),
                input.drop_results,
                input.tie_break.as_str(),
                closed,
                serde_json::to_string(entrants).expect("entrants serialize"),
                serde_json::to_string(plan).expect("a plan serializes"),
            ],
        )?;
        results_touched();
        Ok(id)
    }

    /// Changes name, kind, scheme, dropped results and tie-break of an open
    /// series; the table follows at once. Another kind only while nobody
    /// is in its field or in that of an evening still planned who could not
    /// count in it.
    pub fn update_series(&self, id: SeriesId, input: &SeriesInput) -> Result<Series, SeriesError> {
        let series = self.series_to_change(id, true)?;
        let input = input.checked()?;
        if input.kind != series.kind {
            let fits = |entrants: &[EntrantInput]| entrants_fit(input.kind, entrants);
            let planned = series.rounds.iter().filter_map(|round| round.evening);
            let mut fit = fits(&series.entrants);
            for id in planned {
                let evening = self.evening(EveningId(id))?;
                fit &= evening.is_none_or(|it| it.has_begun() || fits(&it.day.entrants));
            }
            if !fit {
                return Err(SeriesError::WrongEntrants);
            }
        }
        let scheme = serde_json::to_string(&input.scheme).expect("a scheme serializes");
        self.conn().execute(
            "UPDATE series SET name = ?2, kind = ?3, scheme = ?4, drop_results = ?5,
             tie_break = ?6 WHERE id = ?1",
            params![
                id.0,
                input.name,
                input.kind.as_str(),
                scheme,
                input.drop_results,
                input.tie_break.as_str()
            ],
        )?;
        results_touched();
        self.series(id)?.ok_or(SeriesError::UnknownSeries)
    }

    /// Closes or opens a series again.
    pub fn set_series_closed(&self, id: SeriesId, closed: bool) -> Result<Series, SeriesError> {
        self.series_to_change(id, false)?;
        self.conn().execute(
            "UPDATE series SET closed = ?2 WHERE id = ?1",
            params![id.0, closed],
        )?;
        results_touched();
        self.series(id)?.ok_or(SeriesError::UnknownSeries)
    }

    /// Deletes a series with its rounds; the results stay, and so do the
    /// evenings begun, which then are of no series.
    pub fn delete_series(&self, id: SeriesId) -> Result<(), SeriesError> {
        self.atomically(|_| {
            for round in self.series_to_change(id, false)?.rounds {
                self.remove_round(RoundId(round.id))?;
            }
            self.conn()
                .execute("DELETE FROM series WHERE id = ?1", [id.0])?;
            results_touched();
            Ok(())
        })
    }

    /// Plans a round of an open series, an evening not begun.
    pub fn add_round(&self, series: SeriesId, input: &RoundInput) -> Result<RoundId, SeriesError> {
        self.atomically(|_| {
            let round = self.add_round_without_evening(series, input)?;
            self.add_evening_of_round(round)?;
            Ok(round)
        })
    }

    /// Adds a round to an open series for an evening that is there; whoever
    /// calls it makes that one the round's in the same step.
    pub(crate) fn add_round_without_evening(
        &self,
        series: SeriesId,
        input: &RoundInput,
    ) -> Result<RoundId, SeriesError> {
        self.series_to_change(series, true)?;
        let input = input.checked()?;
        self.conn().execute(
            "INSERT INTO series_rounds (series_id, name, date, track_id)
             VALUES (?1, ?2, ?3, ?4)",
            params![series.0, input.name, input.date, input.track],
        )?;
        let round = RoundId(self.conn().last_insert_rowid());
        results_touched();
        Ok(round)
    }

    /// The series round `round` belongs to.
    fn series_of_round(&self, round: RoundId) -> Result<SeriesId, SeriesError> {
        self.conn()
            .query_row(
                "SELECT series_id FROM series_rounds WHERE id = ?1",
                [round.0],
                |row| row.get(0).map(SeriesId),
            )
            .optional()?
            .ok_or(SeriesError::UnknownRound)
    }

    /// Changes a round. Without a track it stays on a foreign one it is on.
    pub fn update_round(&self, round: RoundId, input: &RoundInput) -> Result<(), SeriesError> {
        let series = self.series_of_round(round)?;
        self.series_to_change(series, true)?;
        let input = input.checked()?;
        self.conn().execute(
            "UPDATE series_rounds SET name = ?2, date = ?3, track_id = ?4,
                 foreign_track = CASE WHEN ?4 IS NULL THEN foreign_track END
             WHERE id = ?1",
            params![round.0, input.name, input.date, input.track],
        )?;
        results_touched();
        Ok(())
    }

    /// Deletes a round; its results stay saved, and so does its evening if
    /// it began, which then is of no series.
    pub fn delete_round(&self, round: RoundId) -> Result<(), SeriesError> {
        let series = self.series_of_round(round)?;
        self.series_to_change(series, true)?;
        self.atomically(|_| self.remove_round(round))?;
        results_touched();
        Ok(())
    }

    /// Assigns result `result` to round `round` of `series`: a race or the
    /// overall result of a race in heats as the round's race, a qualifying
    /// as its qualifying. Without a round, to the first round not cancelled
    /// nor under way without a race, or to a new one (named after nothing, dated the day the
    /// result was driven, on its track) if every round has one. A result
    /// assigned to another round of the series moves; one the round had
    /// in that place is replaced. Answers the round.
    ///
    /// This is what assigning before the run (the setup's choice) and after
    /// it (the results page) both go through.
    pub fn assign_result(
        &self,
        series: SeriesId,
        round: Option<RoundId>,
        result: ResultId,
    ) -> Result<RoundId, SeriesError> {
        // A round added for it goes again if the result cannot be assigned.
        self.atomically(|_| {
            let held = self.series_to_change(series, true)?;
            let saved = self.result(result)?.ok_or(SeriesError::UnknownResult)?;
            let slot = RoundSlot::of(&saved.result).ok_or(SeriesError::NotCountable)?;
            if !fits(held.kind, &saved.result) {
                return Err(SeriesError::WrongEntrants);
            }
            // Its own final race is still to come, and would take the place.
            let under_way = self.open_evening()?.and_then(|evening| evening.day.round);
            let under_way = under_way.map(|round| round.round);
            let round = match round {
                Some(round) => {
                    if !held.rounds.iter().any(|r| r.id == round.0) {
                        return Err(SeriesError::UnknownRound);
                    }
                    round
                }
                None => match (held.rounds.iter()).find(|r| {
                    r.race.is_none() && !r.cancelled && Some(r.id) != under_way
                }) {
                    Some(open) => RoundId(open.id),
                    None => {
                        let date: Option<String> = self
                            .conn()
                            .query_row(
                                "SELECT date(?1, 'localtime')",
                                [&saved.result.started_at],
                                |row| row.get(0),
                            )
                            .optional()?
                            .flatten();
                        let track = Some(saved.result.track.id.clone())
                            .filter(|track| !track.is_empty() && !self.is_imported(result));
                        self.add_round(
                            series,
                            &RoundInput {
                                name: String::new(),
                                date,
                                track,
                            },
                        )?
                    }
                },
            };
            let column = slot.column();
            self.conn().execute(
                &format!(
                    "UPDATE series_rounds SET {column} = NULL WHERE series_id = ?1 AND {column} = ?2"
                ),
                params![series.0, result.0],
            )?;
            self.conn().execute(
                &format!("UPDATE series_rounds SET {column} = ?2 WHERE id = ?1"),
                params![round.0, result.0],
            )?;
            // It took place after all.
            self.conn().execute(
                "UPDATE evenings SET cancelled = 0 WHERE round_id = ?1 AND cancelled",
                [round.0],
            )?;
            results_touched();
            Ok(round)
        })
    }

    /// Takes result `result` out of every round of `series`.
    pub fn unassign_result(&self, series: SeriesId, result: ResultId) -> Result<(), SeriesError> {
        self.series_to_change(series, true)?;
        for slot in [RoundSlot::Race, RoundSlot::Qualifying] {
            let column = slot.column();
            self.conn().execute(
                &format!(
                    "UPDATE series_rounds SET {column} = NULL
                     WHERE series_id = ?1 AND {column} = ?2"
                ),
                params![series.0, result.0],
            )?;
        }
        results_touched();
        Ok(())
    }

    /// Where result `result` is assigned, in every series.
    pub fn assignments(&self, result: ResultId) -> Result<Vec<Assignment>, DbError> {
        let mut found = Vec::new();
        for series in self.series_list()? {
            for (index, round) in series.rounds.iter().enumerate() {
                for (slot, id) in [
                    (RoundSlot::Race, round.race),
                    (RoundSlot::Qualifying, round.qualifying),
                ] {
                    if id == Some(result.0) {
                        found.push(Assignment {
                            series: series.id,
                            series_name: series.name.clone(),
                            round: round.id,
                            round_name: round.name.clone(),
                            round_number: index + 1,
                            slot,
                            closed: series.closed,
                        });
                    }
                }
            }
        }
        Ok(found)
    }

    /// The ids of every result assigned to a round of `series`.
    pub fn series_result_ids(&self, series: &Series) -> Vec<i64> {
        series
            .rounds
            .iter()
            .flat_map(|round| [round.race, round.qualifying])
            .flatten()
            .collect()
    }

    /// The documents of the results assigned to `series`, by id; those
    /// that cannot be read are left out.
    pub fn series_results(&self, series: &Series) -> Result<HashMap<i64, RaceResult>, DbError> {
        let mut results = HashMap::new();
        for id in self.series_result_ids(series) {
            if let Some(saved) = self.result(ResultId(id))? {
                results.insert(id, saved.result);
            }
        }
        Ok(results)
    }

    /// The table of `series` as its results stand now.
    pub fn table_of(&self, series: &Series) -> Result<Table, DbError> {
        Ok(series_table(series, &self.series_results(series)?))
    }

    /// The series still open, each with its table, e.g. for a slide show.
    pub fn open_series_tables(&self) -> Result<Vec<(Series, Table)>, DbError> {
        self.series_list()?
            .into_iter()
            .filter(|series| !series.closed)
            .map(|series| {
                let table = self.table_of(&series)?;
                Ok((series, table))
            })
            .collect()
    }

    /// The run ids of every result assigned to `series`, so that its
    /// heats count with their overall result.
    pub fn series_runs(&self, series: SeriesId) -> Result<Vec<String>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT DISTINCT results.run FROM results JOIN series_rounds
             ON results.id IN (series_rounds.race_result, series_rounds.qualifying_result)
             WHERE series_rounds.series_id = ?1",
        )?;
        let runs = statement
            .query_map([series.0], |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(runs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::ResultTeam;
    use crate::results::tests::sample;

    fn cup() -> SeriesInput {
        SeriesInput {
            name: " Winter Cup ".to_owned(),
            kind: SeriesKind::Drivers,
            scheme: PointsScheme::club(),
            drop_results: 0,
            tie_break: TieBreak::Places,
        }
    }

    fn qualifying() -> RaceResult {
        let mut result = sample();
        result.kind = ResultKind::Qualifying;
        result
    }

    #[test]
    fn series_are_created_changed_closed_and_deleted() {
        let db = Database::open_in_memory().unwrap();
        let series = db.create_series(&cup()).unwrap();
        assert_eq!(series.name, "Winter Cup");
        assert_eq!(series.scheme, PointsScheme::club());
        let id = SeriesId(series.id);
        let changed = db
            .update_series(
                id,
                &SeriesInput {
                    drop_results: 2,
                    tie_break: TieBreak::Shared,
                    ..cup()
                },
            )
            .unwrap();
        assert_eq!(changed.drop_results, 2);
        assert_eq!(changed.tie_break, TieBreak::Shared);
        let closed = db.set_series_closed(id, true).unwrap();
        assert!(closed.closed);
        assert!(matches!(
            db.update_series(id, &cup()),
            Err(SeriesError::Closed)
        ));
        assert!(matches!(
            db.add_round(id, &RoundInput::default()),
            Err(SeriesError::Closed)
        ));
        db.set_series_closed(id, false).unwrap();
        db.delete_series(id).unwrap();
        assert!(db.series(id).unwrap().is_none());
    }

    #[test]
    fn inputs_are_checked() {
        let db = Database::open_in_memory().unwrap();
        let empty = SeriesInput {
            name: "  ".to_owned(),
            ..cup()
        };
        assert!(matches!(
            db.create_series(&empty),
            Err(SeriesError::EmptyName)
        ));
        let huge = SeriesInput {
            scheme: PointsScheme {
                points: vec![1; MAX_SCHEME_PLACES + 1],
                ..PointsScheme::default()
            },
            ..cup()
        };
        assert!(matches!(
            db.create_series(&huge),
            Err(SeriesError::InvalidScheme)
        ));
        let id = SeriesId(db.create_series(&cup()).unwrap().id);
        let bad_date = RoundInput {
            date: Some("2026-13-01".to_owned()),
            ..RoundInput::default()
        };
        assert!(matches!(
            db.add_round(id, &bad_date),
            Err(SeriesError::InvalidDate)
        ));
        assert!(valid_date("2026-12-16"));
        assert!(!valid_date("2026-12-1"));
    }

    #[test]
    fn templates_are_saved_apart_from_series() {
        let db = Database::open_in_memory().unwrap();
        let template = db
            .create_scheme_template("Mine", &PointsScheme::f1())
            .unwrap();
        let series = db
            .create_series(&SeriesInput {
                scheme: template.scheme.clone(),
                ..cup()
            })
            .unwrap();
        db.update_scheme_template(SchemeId(template.id), "Mine", &PointsScheme::club())
            .unwrap();
        assert_eq!(
            db.scheme_templates().unwrap()[0].scheme,
            PointsScheme::club()
        );
        let series = db.series(SeriesId(series.id)).unwrap().unwrap();
        assert_eq!(
            series.scheme,
            PointsScheme::f1(),
            "the series kept its copy"
        );
        db.delete_scheme_template(SchemeId(template.id)).unwrap();
        assert!(db.scheme_templates().unwrap().is_empty());
    }

    #[test]
    fn rounds_come_by_date_and_take_results() {
        let db = Database::open_in_memory().unwrap();
        let id = SeriesId(db.create_series(&cup()).unwrap().id);
        let later = db
            .add_round(
                id,
                &RoundInput {
                    name: "Later".to_owned(),
                    date: Some("2027-02-01".to_owned()),
                    track: None,
                },
            )
            .unwrap();
        let first = db
            .add_round(
                id,
                &RoundInput {
                    name: "First".to_owned(),
                    date: Some("2027-01-01".to_owned()),
                    track: Some("home".to_owned()),
                },
            )
            .unwrap();
        let names: Vec<String> = db
            .series(id)
            .unwrap()
            .unwrap()
            .rounds
            .into_iter()
            .map(|round| round.name)
            .collect();
        assert_eq!(names, ["First", "Later"]);
        let quali = db.save_result("run-1", &qualifying()).unwrap();
        let race = db.save_result("run-2", &sample()).unwrap();
        // Without a round: the first one without a race.
        assert_eq!(db.assign_result(id, None, quali).unwrap(), first);
        assert_eq!(db.assign_result(id, None, race).unwrap(), first);
        let another = db.save_result("run-3", &sample()).unwrap();
        assert_eq!(db.assign_result(id, None, another).unwrap(), later);
        // A third race makes a new round, dated the day it was driven.
        let third = db.save_result("run-4", &sample()).unwrap();
        let new = db.assign_result(id, None, third).unwrap();
        let series = db.series(id).unwrap().unwrap();
        let round = series.rounds.iter().find(|r| r.id == new.0).unwrap();
        assert_eq!(round.track.as_deref(), Some("home"));
        assert!(round.date.as_deref().is_some_and(valid_date));
        let assigned = db.assignments(race).unwrap();
        assert_eq!(assigned.len(), 1);
        assert_eq!(assigned[0].round, first.0);
        assert_eq!(assigned[0].slot, RoundSlot::Race);
        // Moving a race to another round leaves the first open.
        db.assign_result(id, Some(later), race).unwrap();
        let series = db.series(id).unwrap().unwrap();
        let round = |id: RoundId| series.rounds.iter().find(|r| r.id == id.0).unwrap();
        assert_eq!(round(first).race, None);
        assert_eq!(round(first).qualifying, Some(quali.0));
        assert_eq!(round(later).race, Some(race.0));
        let mut runs = db.series_runs(id).unwrap();
        runs.sort();
        assert_eq!(runs, ["run-1", "run-2", "run-4"]);
        db.unassign_result(id, race).unwrap();
        assert!(db.assignments(race).unwrap().is_empty());
        // Deleting a result opens its round.
        db.delete_result(quali).unwrap();
        let series = db.series(id).unwrap().unwrap();
        assert!(series.rounds.iter().all(|round| round.qualifying.is_none()));
    }

    #[test]
    fn only_races_that_fit_the_series_count() {
        let db = Database::open_in_memory().unwrap();
        let drivers = SeriesId(db.create_series(&cup()).unwrap().id);
        let teams = SeriesId(
            db.create_series(&SeriesInput {
                kind: SeriesKind::Teams,
                ..cup()
            })
            .unwrap()
            .id,
        );
        let mut practice = sample();
        practice.kind = ResultKind::Practice;
        let practice = db.save_result("p", &practice).unwrap();
        assert!(matches!(
            db.assign_result(drivers, None, practice),
            Err(SeriesError::NotCountable)
        ));
        let mut mini = sample();
        mini.mini = true;
        let mini = db.save_result("m", &mini).unwrap();
        assert!(matches!(
            db.assign_result(drivers, None, mini),
            Err(SeriesError::NotCountable)
        ));
        let race = db.save_result("r", &sample()).unwrap();
        assert!(matches!(
            db.assign_result(teams, None, race),
            Err(SeriesError::WrongEntrants)
        ));
        let mut team_race = sample();
        for entry in &mut team_race.entries {
            entry.team = Some(ResultTeam {
                id: Some(1),
                name: "T".to_owned(),
                short_name: "TTT".to_owned(),
            });
        }
        let team_race = db.save_result("t", &team_race).unwrap();
        assert!(matches!(
            db.assign_result(drivers, None, team_race),
            Err(SeriesError::WrongEntrants)
        ));
        db.assign_result(teams, None, team_race).unwrap();
        assert!(matches!(
            db.assign_result(drivers, None, ResultId(999)),
            Err(SeriesError::UnknownResult)
        ));
    }

    #[test]
    fn the_table_follows_the_results() {
        let db = Database::open_in_memory().unwrap();
        let id = SeriesId(db.create_series(&cup()).unwrap().id);
        let race = db.save_result("r", &sample()).unwrap();
        db.assign_result(id, None, race).unwrap();
        let series = db.series(id).unwrap().unwrap();
        let table = db.table_of(&series).unwrap();
        assert_eq!(table.rows.len(), 1, "the entry without a driver has none");
        assert_eq!(table.rows[0].total, 10);
        let open = db.open_series_tables().unwrap();
        assert_eq!(open.len(), 1);
        db.set_series_closed(id, true).unwrap();
        assert!(db.open_series_tables().unwrap().is_empty());
    }
}
