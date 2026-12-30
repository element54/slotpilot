//! Planning race evenings, alone or as the rounds of a series, and what
//! binds an evening to its round.
//!
//! Every round of a series is exactly one evening: it is made with the
//! round, goes with it unless it began, and an evening that drove for a
//! round without being it takes the place of the one planned there. The
//! round keeps what the series' table is made of (its results, its date,
//! which orders the rounds) and, for its evening, the name and the track;
//! so what is planned is written in one place, and an evening taken out of
//! its series gets them as its own.
//!
//! An evening follows the entrants and the plan of its series until it has
//! its own or begins; both begin with it as copies
//! ([`Database::begin_evening`]), so that a later change of the series
//! changes nothing driven.

use std::fmt;

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::db::{Database, DbError};
use crate::entrants::EntrantInput;
use crate::evening::{
    Evening, EveningDay, EveningError, EveningId, EveningSection, EveningStatus,
    MAX_EVENING_NAME_CHARS, MAX_EVENING_SECTIONS, TemplateSection, checked_name,
};
use crate::results::results_touched;
use crate::series::{RoundId, RoundInput, SeriesError, SeriesId, entrants_fit};
use crate::uuids::parse_uuid;

/// Evenings may be planned: one not begun has no `started_at`. What is
/// planned of it is in columns of its own, JSON in `entrants` and `plan`
/// (without any it follows its series), and `round_id` says which round of
/// a series it is. A series has regular drivers and a plan.
///
/// The evenings are made anew, as SQLite cannot make a column optional;
/// nothing refers to them, so foreign keys may stay on. Each round gets its
/// evening: the one that drove for it (of several the one whose race
/// counts, else the last), or a planned one. A round with a race but no
/// evening gets one that never began, which its race makes done.
pub(crate) const PLANNED_EVENINGS: &str = "
ALTER TABLE series ADD COLUMN entrants TEXT NOT NULL DEFAULT '[]';
ALTER TABLE series ADD COLUMN plan TEXT NOT NULL DEFAULT '[]';

ALTER TABLE evenings RENAME TO evenings_before;
CREATE TABLE evenings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- Empty for a round's evening that is called as the round.
    name TEXT NOT NULL,
    started_at TEXT,
    finished_at TEXT,
    state TEXT NOT NULL,
    -- Without any, those of its round.
    date TEXT,
    track_id TEXT,
    -- Without any, those of its series until it begins.
    entrants TEXT,
    plan TEXT,
    cancelled INTEGER NOT NULL DEFAULT 0 CHECK (cancelled IN (0, 1)),
    round_id INTEGER UNIQUE REFERENCES series_rounds (id) ON DELETE SET NULL,
    CHECK (started_at IS NOT NULL OR finished_at IS NULL)
) STRICT;
INSERT INTO evenings (id, name, started_at, finished_at, state)
    SELECT id, name, started_at, finished_at, state FROM evenings_before;
-- The ids of deleted evenings do not come back.
DELETE FROM sqlite_sequence WHERE name = 'evenings';
INSERT INTO sqlite_sequence (name, seq)
    SELECT 'evenings', seq FROM sqlite_sequence WHERE name = 'evenings_before';
DROP TABLE evenings_before;

UPDATE evenings SET round_id = drove.round
FROM (
    SELECT evening, round, row_number() OVER (
        PARTITION BY round ORDER BY counts DESC, evening DESC) AS nth
    FROM (
        SELECT driven.id AS evening, series_rounds.id AS round,
            EXISTS (SELECT 1 FROM results WHERE results.id = series_rounds.race_result
                AND results.run = driven.race) AS counts
        FROM (
            SELECT id,
                CASE WHEN json_valid(state) THEN json_extract(state, '$.series.round') END
                    AS round,
                CASE WHEN json_valid(state) THEN json_extract(state, '$.series.race') END
                    AS race
            FROM evenings
        ) AS driven
        JOIN series_rounds ON series_rounds.id = driven.round
    )
) AS drove
WHERE drove.nth = 1 AND evenings.id = drove.evening;

INSERT INTO evenings (name, state, round_id)
    SELECT '', '{}', id FROM series_rounds
    WHERE id NOT IN (SELECT round_id FROM evenings WHERE round_id IS NOT NULL)
    ORDER BY id;
";

/// An evening of a round is called as the round. A round without a name
/// takes the one its evening had, unless that only says what was driven: a
/// template's, or one several evenings have.
pub(crate) const NAMES_OF_ROUNDS: &str = "
UPDATE series_rounds SET name = own.name
FROM (
    SELECT round_id, name FROM evenings
    WHERE name NOT IN (SELECT name FROM evening_templates)
    GROUP BY name HAVING count(*) = 1
) AS own
WHERE own.round_id = series_rounds.id AND series_rounds.name = '' AND own.name <> '';
";

/// Until 0.3.0 a result could be assigned to a round once its evening was
/// over; only the run says then that the evening is the round's, and
/// [`PLANNED_EVENINGS`] gave the round an empty one beside it. Where the race
/// of a round is a run of a finished evening of no round, that evening
/// becomes the round's and the empty one goes. What the results count for
/// stays as it is, and so does the round's date, which orders the table; a
/// round without a name takes the evening's as in [`NAMES_OF_ROUNDS`].
///
/// Left alone: an evening with results in several rounds, a round whose own
/// evening began or has drivers or a plan of its own, and an evening still
/// open, whose final race is to come and would take the round.
pub(crate) const EVENINGS_ASSIGNED_BY_HAND: &str = "
CREATE TEMP TABLE joined AS
WITH runs AS (
    SELECT DISTINCT evenings.id AS evening, json_extract(state, section.fullkey || '.run') AS run
    FROM evenings,
        json_each(CASE WHEN json_valid(state) THEN state ELSE '{}' END, '$.sections') AS section
    WHERE json_extract(state, section.fullkey || '.status') = 'done'
),
held AS (
    SELECT DISTINCT runs.evening, round.id AS round, results.id = round.race_result AS race
    FROM series_rounds AS round
    JOIN results ON results.id IN (round.race_result, round.qualifying_result)
    JOIN runs ON runs.run = results.run
)
SELECT held.round, driven.id AS driven, own.id AS own, own.date, own.track_id
FROM held
JOIN evenings AS driven ON driven.id = held.evening
JOIN evenings AS own ON own.round_id = held.round
WHERE held.race
    AND driven.finished_at IS NOT NULL AND driven.round_id IS NULL
    AND own.started_at IS NULL AND NOT own.cancelled
    AND own.entrants IS NULL AND own.plan IS NULL
    AND (SELECT count(DISTINCT round) FROM held AS other
         WHERE other.evening = held.evening) = 1
    AND (SELECT count(DISTINCT evening) FROM held AS other
         WHERE other.round = held.round AND other.race) = 1;

DELETE FROM evenings WHERE id IN (SELECT own FROM joined);
UPDATE evenings SET round_id = joined.round, date = coalesce(evenings.date, joined.date),
    track_id = coalesce(evenings.track_id, joined.track_id)
FROM joined WHERE evenings.id = joined.driven;
UPDATE series_rounds SET name = driven.name
FROM joined JOIN evenings AS driven ON driven.id = joined.driven
WHERE series_rounds.id = joined.round AND series_rounds.name = ''
    AND driven.name NOT IN (SELECT name FROM evening_templates)
    AND (SELECT count(*) FROM evenings WHERE name = driven.name) = 1;
DROP TABLE joined;
";

/// The most evenings planned in one step.
pub const MAX_EVENINGS_AT_ONCE: usize = 100;

/// What the user enters to plan or change an evening.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EveningInput {
    /// At most 80 characters. Missing or empty only in a series: then the
    /// evening is called by the round's number.
    #[serde(default)]
    pub name: String,
    /// `YYYY-MM-DD`; missing or `null`: none yet.
    #[serde(default)]
    pub date: Option<String>,
    /// The track profile's id; missing or `null`: any.
    #[serde(default)]
    pub track: Option<String>,
    /// Without a `track`: the UUID of the track of another installation it
    /// is on; `null`: none. Missing: one it is on stays.
    #[serde(default, deserialize_with = "crate::drivers::given")]
    #[cfg_attr(feature = "openapi", schema(value_type = Option<String>))]
    pub foreign_track: Option<Option<String>>,
    /// Who drives, with their cars; missing or `null`: those of the series.
    #[serde(default)]
    pub entrants: Option<Vec<EntrantInput>>,
    /// What to drive; missing or `null`: the plan of the series.
    #[serde(default)]
    pub plan: Option<Vec<TemplateSection>>,
}

/// How an evening begins.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EveningStart {
    /// When, in UTC.
    pub at: String,
    /// What it drives.
    pub sections: Vec<EveningSection>,
    /// The track profile's id; `None`: as planned.
    pub track: Option<String>,
    /// Who is there; `None`: as planned.
    pub entrants: Option<Vec<EntrantInput>>,
}

/// Why an evening was not planned, changed or begun.
#[derive(Debug)]
pub enum PlanError {
    Evening(EveningError),
    /// Of the series or the round it is; also a date or a track that is
    /// not valid.
    Series(SeriesError),
    /// An entrant, a car or a team that does not exist, or a driver or a
    /// team entering twice.
    InvalidEntrants,
    /// No foreign track with that UUID is known here.
    UnknownTrack,
    /// The evening is not planned any more: it began, its race was driven,
    /// or it was cancelled.
    NotPlanned,
    /// The evening was driven on a track of another installation.
    DrivenElsewhere,
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlanError::Evening(error) => write!(f, "{error}"),
            PlanError::Series(error) => write!(f, "{error}"),
            PlanError::InvalidEntrants => f.write_str("the entrants are not valid"),
            PlanError::UnknownTrack => f.write_str("no such foreign track"),
            PlanError::NotPlanned => f.write_str("the evening is not planned any more"),
            PlanError::DrivenElsewhere => f.write_str("the evening was driven elsewhere"),
        }
    }
}

impl std::error::Error for PlanError {}

impl From<EveningError> for PlanError {
    fn from(error: EveningError) -> Self {
        PlanError::Evening(error)
    }
}

impl From<SeriesError> for PlanError {
    fn from(error: SeriesError) -> Self {
        PlanError::Series(error)
    }
}

impl From<DbError> for PlanError {
    fn from(error: DbError) -> Self {
        PlanError::Evening(EveningError::Db(error))
    }
}

impl From<rusqlite::Error> for PlanError {
    fn from(error: rusqlite::Error) -> Self {
        DbError::Sqlite(error).into()
    }
}

fn json<T: Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).expect("a plan serializes")
}

/// Whether `plan` may be kept; an empty one is none yet.
fn check_plan(plan: &[TemplateSection]) -> Result<(), PlanError> {
    let nameless = |section: &TemplateSection| section.race_profile.trim().is_empty();
    if plan.len() > MAX_EVENING_SECTIONS || plan.iter().any(nameless) {
        return Err(EveningError::InvalidSections.into());
    }
    Ok(())
}

impl Evening {
    /// What it is called where nobody sees its series: its name, else that
    /// of the series with the round's number.
    pub fn title(&self) -> String {
        match &self.day.round {
            Some(round) if self.name.is_empty() => {
                let number = round.number.to_string();
                let room = MAX_EVENING_NAME_CHARS - number.len() - 1;
                let series: String = round.series_name.chars().take(room).collect();
                format!("{} {number}", series.trim_end())
            }
            _ => self.name.clone(),
        }
    }
}

/// Refuses to change an evening of a closed series.
fn ensure_series_open(evening: &Evening) -> Result<(), PlanError> {
    match &evening.day.round {
        Some(round) if round.closed => Err(SeriesError::Closed.into()),
        _ => Ok(()),
    }
}

/// What binds rounds and evenings, for whoever changes one of them; each
/// runs within a step done all or not at all.
impl Database {
    /// Gives `round`, which has none, its evening.
    pub(crate) fn add_evening_of_round(&self, round: RoundId) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT INTO evenings (name, state, round_id) VALUES ('', '{}', ?1)",
            [round.0],
        )?;
        Ok(())
    }

    /// Makes `evening` the one of `round`, instead of the one planned there,
    /// whose UUIDs it takes on, or an earlier one that drove for it, which
    /// stays with its own.
    pub(crate) fn make_evening_of_round(
        &self,
        evening: EveningId,
        round: RoundId,
    ) -> Result<(), DbError> {
        if let Some(before) = self.evening_of_round(round)? {
            if before.id == evening.0 {
                return Ok(());
            }
            if !before.has_begun() {
                self.pass_uuids_on(EveningId(before.id), evening)?;
            }
            self.free_round(&before)?;
        }
        self.conn().execute(
            "UPDATE evenings SET round_id = ?2 WHERE id = ?1",
            [evening.0, round.0],
        )?;
        Ok(())
    }

    /// Deletes `round`, and its evening unless it began.
    pub(crate) fn remove_round(&self, round: RoundId) -> Result<(), DbError> {
        if let Some(evening) = self.evening_of_round(round)? {
            self.free_round(&evening)?;
        }
        self.conn()
            .execute("DELETE FROM series_rounds WHERE id = ?1", [round.0])?;
        Ok(())
    }

    /// Takes the round from `evening`: begun it stays, of no series, else
    /// it is deleted.
    fn free_round(&self, evening: &Evening) -> Result<(), DbError> {
        if evening.has_begun() {
            return self.make_independent(evening);
        }
        self.conn()
            .execute("DELETE FROM evenings WHERE id = ?1", [evening.id])?;
        Ok(())
    }

    /// Makes `evening` one of no series, with all it had of its round and
    /// series as its own.
    fn make_independent(&self, evening: &Evening) -> Result<(), DbError> {
        let day = &evening.day;
        // One begun has what it began with.
        let planned = !evening.has_begun();
        self.conn().execute(
            "UPDATE evenings SET round_id = NULL, name = ?2, date = ?3, track_id = ?4,
                 foreign_track = ?7, entrants = coalesce(?5, entrants), plan = coalesce(?6, plan)
             WHERE id = ?1",
            params![
                evening.id,
                evening.title(),
                day.date,
                day.track,
                planned.then(|| json(&day.entrants)),
                planned.then(|| json(&day.plan)),
                foreign_uuid(day),
            ],
        )?;
        Ok(())
    }
}

/// The UUID of the foreign track `day` is on, as the database has it.
fn foreign_uuid(day: &EveningDay) -> Option<String> {
    let track = day.foreign_track.as_ref();
    track.map(|track| track.uuid.to_string())
}

impl Database {
    fn evening_to_change(&self, id: EveningId) -> Result<Evening, PlanError> {
        let evening = self.evening(id)?.ok_or(EveningError::UnknownEvening)?;
        ensure_series_open(&evening)?;
        Ok(evening)
    }

    /// The foreign track `day` is on after a change to `input`, whose track
    /// here is `track`.
    fn foreign_track_after(
        &self,
        day: &EveningDay,
        track: Option<&String>,
        input: &EveningInput,
    ) -> Result<Option<String>, PlanError> {
        match (track, &input.foreign_track) {
            (Some(_), _) | (None, Some(None)) => Ok(None),
            (None, None) => Ok(foreign_uuid(day)),
            (None, Some(Some(wanted))) => {
                let uuid = parse_uuid(wanted).ok_or(PlanError::UnknownTrack)?;
                let known = self.foreign_track(uuid)?.ok_or(PlanError::UnknownTrack)?;
                Ok(Some(known.uuid.to_string()))
            }
        }
    }

    fn check_entrants(&self, entrants: &[EntrantInput]) -> Result<(), PlanError> {
        if self.entrants_are_valid(entrants)? {
            Ok(())
        } else {
            Err(PlanError::InvalidEntrants)
        }
    }

    /// Plans `evenings` at once, all or none: as rounds of `series`, which
    /// must be open, or each of its own, then with a name. Answers their
    /// ids in the same order. At least one and at most
    /// [`MAX_EVENINGS_AT_ONCE`].
    pub fn plan_evenings(
        &self,
        series: Option<SeriesId>,
        evenings: &[EveningInput],
    ) -> Result<Vec<EveningId>, PlanError> {
        if evenings.is_empty() || evenings.len() > MAX_EVENINGS_AT_ONCE {
            return Err(EveningError::InvalidSections.into());
        }
        self.atomically(|_| {
            let mut ids = Vec::with_capacity(evenings.len());
            for input in evenings {
                let id = match series {
                    Some(series) => {
                        let round = self.add_round(series, &RoundInput::default())?;
                        self.evening_of_round(round)?.map(|evening| evening.id)
                    }
                    None => {
                        self.conn()
                            .execute("INSERT INTO evenings (name, state) VALUES ('', '{}')", [])?;
                        Some(self.conn().last_insert_rowid())
                    }
                };
                let id = EveningId(id.ok_or(EveningError::UnknownEvening)?);
                self.update_day(id, input)?;
                ids.push(id);
            }
            Ok(ids)
        })
    }

    /// Changes what is planned of evening `id`. Its name, date and track
    /// may change at any time (a series puts its rounds in the order of
    /// their dates), its entrants and its plan until it begins; later both
    /// must be left out, which keeps them. A date shown only as the day it
    /// was driven ([`crate::evening::EveningDay::date`]) is none planned.
    pub fn update_day(&self, id: EveningId, input: &EveningInput) -> Result<Evening, PlanError> {
        self.atomically(|_| {
            let evening = self.evening_to_change(id)?;
            let begun = evening.has_begun();
            let planned_date = self.planned_date(id)?;
            if begun && (input.plan.is_some() || input.entrants.is_some()) {
                return Err(PlanError::NotPlanned);
            }
            let checked = RoundInput {
                name: input.name.clone(),
                date: input.date.clone(),
                track: input.track.clone(),
            }
            .checked()?;
            if let Some(entrants) = &input.entrants {
                self.check_entrants(entrants)?;
                if let Some(round) = &evening.day.round
                    && !entrants_fit(round.kind, entrants)
                {
                    return Err(SeriesError::WrongEntrants.into());
                }
            }
            check_plan(input.plan.as_deref().unwrap_or_default())?;
            let RoundInput { name, date, track } = checked;
            // The day it was driven, shown as nobody planned one, stays so:
            // planned it would change the order of the rounds.
            let date = date.filter(|date| {
                let shown = evening.day.date.as_ref() == Some(date);
                !shown || planned_date.is_some()
            });
            let foreign = self.foreign_track_after(&evening.day, track.as_ref(), input)?;
            let (name, date, track, foreign) = match &evening.day.round {
                // Kept with the round only.
                Some(round) => {
                    self.conn().execute(
                        "UPDATE series_rounds SET name = ?2, date = ?3, track_id = ?4,
                             foreign_track = ?5 WHERE id = ?1",
                        params![round.round, name, date, track, foreign],
                    )?;
                    results_touched();
                    (String::new(), None, None, None)
                }
                None => (checked_name(&name)?, date, track, foreign),
            };
            self.conn().execute(
                "UPDATE evenings SET name = ?2, date = ?3, track_id = ?4, foreign_track = ?5
                 WHERE id = ?1",
                params![id.0, name, date, track, foreign],
            )?;
            if !begun {
                self.conn().execute(
                    "UPDATE evenings SET entrants = ?2, plan = ?3 WHERE id = ?1",
                    params![
                        id.0,
                        input.entrants.as_ref().map(json),
                        input.plan.as_ref().map(json)
                    ],
                )?;
            }
            Ok(self.evening(id)?.ok_or(EveningError::UnknownEvening)?)
        })
    }

    /// Says that a planned evening does not take place, or that it does
    /// after all. It keeps its round, which counts for nobody and gets no
    /// result unless it is chosen for one; that brings it back.
    pub fn set_evening_cancelled(&self, id: EveningId, cancelled: bool) -> Result<(), PlanError> {
        let evening = self.evening_to_change(id)?;
        if !matches!(
            evening.status(),
            EveningStatus::Planned | EveningStatus::Cancelled
        ) {
            return Err(PlanError::NotPlanned);
        }
        self.conn().execute(
            "UPDATE evenings SET cancelled = ?2 WHERE id = ?1",
            params![id.0, cancelled],
        )?;
        Ok(())
    }

    /// Takes evening `id` out of its series: it stays with all it had, of
    /// its own; its round goes, so its results stay saved but do not count
    /// for the series any more. Not one that never began and whose race
    /// was assigned by hand: nothing would be left of it.
    pub fn take_out_of_series(&self, id: EveningId) -> Result<Evening, PlanError> {
        self.atomically(|_| {
            let mut evening = self.evening_to_change(id)?;
            let Some(round) = evening.day.round.clone() else {
                return Ok(evening);
            };
            if !evening.has_begun() && round.race.is_some() {
                return Err(PlanError::NotPlanned);
            }
            self.make_independent(&evening)?;
            self.remove_round(RoundId(round.round))?;
            evening.series = None;
            self.save_evening(&evening)?;
            results_touched();
            Ok(self.evening(id)?.ok_or(EveningError::UnknownEvening)?)
        })
    }

    /// Deletes evening `id` with its round, begun or not, but not while a
    /// run of it is under way. Its results stay saved; they do not count
    /// for the series any more.
    pub fn delete_day(&self, id: EveningId) -> Result<(), PlanError> {
        self.atomically(|_| {
            let evening = self.evening_to_change(id)?;
            if evening.running.is_some() {
                return Err(EveningError::RunUnderWay.into());
            }
            self.conn()
                .execute("DELETE FROM evenings WHERE id = ?1", [id.0])?;
            if let Some(round) = evening.day.round {
                self.remove_round(RoundId(round.round))?;
                results_touched();
            }
            Ok(())
        })
    }

    /// Puts evening `id` into `series`, open, with all it has: as a new
    /// round or, with `round`, in place of the evening planned there, whose
    /// name it takes, or gives its own to a round without one. One
    /// that drove brings its results, which must fit the series. An evening
    /// of another series leaves that one.
    pub fn put_in_series(
        &self,
        id: EveningId,
        series: SeriesId,
        round: Option<RoundId>,
    ) -> Result<Evening, PlanError> {
        self.atomically(|_| {
            let mut evening = self.evening_to_change(id)?;
            if let Some(own) = &evening.day.round {
                if own.series == series.0 && round.is_none_or(|round| round.0 == own.round) {
                    return Ok(evening);
                }
                evening = self.take_out_of_series(id)?;
            }
            let held = self.series_to_change(series, true)?;
            if !entrants_fit(held.kind, &evening.day.entrants) {
                return Err(SeriesError::WrongEntrants.into());
            }
            match round {
                Some(round) if held.rounds.iter().any(|held| held.id == round.0) => {
                    self.make_evening_of_round(id, round)?;
                    // A round without a name is called as it, but not by the
                    // name it has of its template.
                    self.conn().execute(
                        "UPDATE series_rounds SET name = ?2 WHERE id = ?1 AND name = ''
                             AND ?2 NOT IN (SELECT name FROM evening_templates)",
                        params![round.0, evening.name],
                    )?;
                }
                Some(_) => return Err(SeriesError::UnknownRound.into()),
                None => {
                    let foreign = foreign_uuid(&evening.day);
                    let round = self.add_round_without_evening(
                        series,
                        &RoundInput {
                            name: evening.name,
                            date: evening.day.date,
                            track: evening.day.track,
                        },
                    )?;
                    self.conn().execute(
                        "UPDATE series_rounds SET foreign_track = ?2 WHERE id = ?1",
                        params![round.0, foreign],
                    )?;
                    self.make_evening_of_round(id, round)?;
                    // Kept with the round only; nobody and nothing planned
                    // means those of the series.
                    self.conn().execute(
                        "UPDATE evenings SET name = '', date = NULL, track_id = NULL,
                             foreign_track = NULL,
                             entrants = nullif(entrants, '[]'), plan = nullif(plan, '[]')
                         WHERE id = ?1",
                        [id.0],
                    )?;
                }
            }
            let mut evening = self.evening(id)?.ok_or(EveningError::UnknownEvening)?;
            self.assign_evening_series(&mut evening)?;
            self.save_evening(&evening)?;
            results_touched();
            Ok(evening)
        })
    }

    /// Puts evening `id` into `series`, or takes it out (`None`), and
    /// changes it to `input`, as [`update_day`](Self::update_day) does: all
    /// or nothing. The entrants and the plan it had need not fit the
    /// series, as those of `input` count, or else the series' own.
    pub fn move_day(
        &self,
        id: EveningId,
        series: Option<SeriesId>,
        input: &EveningInput,
    ) -> Result<Evening, PlanError> {
        self.atomically(|_| {
            let evening = self.evening_to_change(id)?;
            let own = evening.day.round.as_ref().map(|round| round.series);
            if own != series.map(|series| series.0) {
                self.take_out_of_series(id)?;
                if let Some(series) = series {
                    if !evening.has_begun() {
                        self.conn().execute(
                            "UPDATE evenings SET entrants = '[]', plan = '[]' WHERE id = ?1",
                            [id.0],
                        )?;
                    }
                    self.put_in_series(id, series, None)?;
                }
            }
            self.update_day(id, input)
        })
    }

    /// Begins `evening`, planned, as `start` says; only while no other is
    /// open. Who drives where and what stay as they are now, whatever
    /// becomes of the series; the series and its other evenings do not
    /// change.
    pub fn begin_evening(
        &self,
        evening: &mut Evening,
        start: EveningStart,
    ) -> Result<(), PlanError> {
        self.atomically(|_| {
            let id = EveningId(evening.id);
            let saved = self.evening_to_change(id)?;
            if saved.status() != EveningStatus::Planned {
                return Err(PlanError::NotPlanned);
            }
            let sections = start.sections;
            if sections.is_empty() || sections.len() > MAX_EVENING_SECTIONS {
                return Err(EveningError::InvalidSections.into());
            }
            if self.open_evening()?.is_some() {
                return Err(EveningError::AlreadyOpen.into());
            }
            let entrants = start.entrants.unwrap_or(saved.day.entrants);
            self.check_entrants(&entrants)?;
            if let Some(round) = &saved.day.round {
                if !entrants_fit(round.kind, &entrants) {
                    return Err(SeriesError::WrongEntrants.into());
                }
                self.conn().execute(
                    "UPDATE series_rounds SET track_id = coalesce(?2, track_id),
                         foreign_track = CASE WHEN ?2 IS NULL THEN foreign_track END
                     WHERE id = ?1",
                    params![round.round, start.track],
                )?;
                if start.track.is_some() {
                    // What the evening had of its own comes before it.
                    self.conn().execute(
                        "UPDATE evenings SET track_id = NULL, foreign_track = NULL WHERE id = ?1",
                        [id.0],
                    )?;
                }
            } else {
                self.conn().execute(
                    "UPDATE evenings SET track_id = coalesce(?2, track_id),
                         foreign_track = CASE WHEN ?2 IS NULL THEN foreign_track END
                     WHERE id = ?1",
                    params![id.0, start.track],
                )?;
            }
            let begun = Evening::new(&saved.name, start.at, sections);
            self.conn().execute(
                "UPDATE evenings SET started_at = ?2, state = ?3, entrants = ?4 WHERE id = ?1",
                params![id.0, begun.started_at, begun.state_json(), json(&entrants)],
            )?;
            *evening = self.evening(id)?.ok_or(EveningError::UnknownEvening)?;
            Ok(())
        })
    }

    /// Opens `evening`, finished, again; only while no other is open. One
    /// driven on a track of another installation stays closed: what is
    /// driven here would take the place of its race there.
    pub fn reopen_evening(&self, evening: &mut Evening) -> Result<(), PlanError> {
        let mut saved = self.evening_to_change(EveningId(evening.id))?;
        if saved.has_begun() && saved.day.foreign_track.is_some() {
            return Err(PlanError::DrivenElsewhere);
        }
        saved.reopen()?;
        if self.open_evening()?.is_some() {
            return Err(EveningError::AlreadyOpen.into());
        }
        self.save_evening(&saved)?;
        *evening = saved;
        Ok(())
    }

    /// Keeps the regular drivers of an open series, whom its evenings not
    /// begun follow unless they have their own; only saved teams in a series
    /// of teams, and only single drivers in one of drivers.
    pub fn set_series_entrants(
        &self,
        id: SeriesId,
        entrants: &[EntrantInput],
    ) -> Result<(), PlanError> {
        let series = self.series_to_change(id, true)?;
        self.check_entrants(entrants)?;
        if !entrants_fit(series.kind, entrants) {
            return Err(SeriesError::WrongEntrants.into());
        }
        self.conn().execute(
            "UPDATE series SET entrants = ?2 WHERE id = ?1",
            params![id.0, json(entrants)],
        )?;
        Ok(())
    }

    /// Keeps the plan of an open series, which its evenings not begun
    /// follow unless they have their own; empty for none.
    pub fn set_series_plan(&self, id: SeriesId, plan: &[TemplateSection]) -> Result<(), PlanError> {
        self.series_to_change(id, true)?;
        check_plan(plan)?;
        self.conn().execute(
            "UPDATE series SET plan = ?2 WHERE id = ?1",
            params![id.0, json(plan)],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{FILE_NAME, OLDEST_VERSION, write_version};
    use crate::evening::{EveningTemplateId, EveningTemplateInput, SectionKind, SectionStatus};
    use crate::results::tests::sample;
    use crate::results::{ResultId, ResultKind};
    use crate::series::{PointsScheme, SeriesInput, SeriesKind};
    use crate::{CarId, CarInput, DriverId, DriverInput, Photos, TeamInput};

    /// A database with a series, three drivers, a car and a team of the
    /// last two drivers.
    struct Club {
        db: Database,
        series: SeriesId,
        drivers: [i64; 3],
        car: i64,
        team: i64,
    }

    fn club() -> Club {
        let db = Database::open_in_memory().unwrap();
        let series = db
            .create_series(&SeriesInput {
                name: "Cup".to_owned(),
                scheme: PointsScheme::club(),
                ..SeriesInput::default()
            })
            .unwrap();
        let driver = |name: &str| db.create_driver(&DriverInput::named(name, "ABC")).unwrap();
        let drivers = [driver("Anna"), driver("Bert"), driver("Cleo")].map(|driver| driver.id.0);
        let car = db
            .create_car(&CarInput {
                name: "GT3".to_owned(),
                ..CarInput::default()
            })
            .unwrap();
        let team = db
            .create_team(&TeamInput {
                name: "Red".to_owned(),
                short_name: "RED".to_owned(),
                spoken_name: None,
                members: vec![DriverId(drivers[1]), DriverId(drivers[2])],
            })
            .unwrap();
        Club {
            series: SeriesId(series.id),
            drivers,
            car: car.id.0,
            team: team.id.0,
            db,
        }
    }

    fn alone(driver: i64) -> EntrantInput {
        EntrantInput {
            driver,
            car: None,
            team: None,
            co_drivers: Vec::new(),
        }
    }

    fn plan(kinds: &[SectionKind]) -> Vec<TemplateSection> {
        kinds
            .iter()
            .map(|&kind| TemplateSection {
                kind,
                race_profile: "laps-10".to_owned(),
            })
            .collect()
    }

    fn start(at: &str, sections: Vec<EveningSection>) -> EveningStart {
        EveningStart {
            at: at.to_owned(),
            sections,
            ..EveningStart::default()
        }
    }

    fn on(date: &str) -> EveningInput {
        EveningInput {
            date: Some(date.to_owned()),
            ..EveningInput::default()
        }
    }

    fn named(name: &str) -> EveningInput {
        EveningInput {
            name: name.to_owned(),
            ..EveningInput::default()
        }
    }

    impl Club {
        fn evening(&self, id: EveningId) -> Evening {
            self.db.evening(id).unwrap().unwrap()
        }

        /// The evenings of the series' rounds in their order.
        fn order(&self) -> Vec<i64> {
            let series = self.db.series(self.series).unwrap().unwrap();
            let rounds = series.rounds.iter();
            rounds.map(|round| round.evening.unwrap()).collect()
        }

        fn round_of(&self, id: EveningId) -> RoundId {
            RoundId(self.evening(id).day.round.unwrap().round)
        }

        fn begin(&self, id: EveningId) -> Evening {
            let mut evening = self.evening(id);
            let sections = evening.day.plan.iter();
            let sections = sections
                .map(|section| EveningSection {
                    kind: section.kind,
                    race_profile: section.race_profile.clone(),
                    profile_name: "10 laps".to_owned(),
                    status: SectionStatus::Pending,
                    run: None,
                })
                .collect();
            self.db
                .begin_evening(&mut evening, start("2026-12-30T18:00:00Z", sections))
                .unwrap();
            evening
        }

        /// Drives the race of evening `id`, a plan of one race, to its end.
        fn drive(&self, id: EveningId, run: &str) -> (Evening, ResultId) {
            let mut evening = self.begin(id);
            assert!(evening.run_began(run, Some(SectionKind::Race)));
            let result = self.race(run);
            evening.run_saved(run);
            self.db.assign_evening_series(&mut evening).unwrap();
            evening.finish("2026-12-30T21:00:00Z".to_owned()).unwrap();
            self.db.save_evening(&evening).unwrap();
            (evening, result)
        }

        fn race(&self, run: &str) -> ResultId {
            let mut result = sample();
            result.kind = ResultKind::Race;
            self.db.save_result(run, &result).unwrap()
        }
    }

    #[test]
    fn evenings_of_a_series_are_planned_at_once_or_none() {
        let club = club();
        let days = [
            on("2027-02-05"),
            EveningInput {
                name: " Final ".to_owned(),
                track: Some("home".to_owned()),
                ..on("2027-03-05")
            },
            on("2027-01-08"),
        ];
        let ids = club.db.plan_evenings(Some(club.series), &days).unwrap();
        assert_eq!(ids.len(), 3);
        // The series has them by date, and so has the list of all.
        assert_eq!(club.order(), [ids[2].0, ids[0].0, ids[1].0]);
        let shown = club.db.all_evenings().unwrap();
        let shown: Vec<_> = shown.iter().map(|evening| evening.id).collect();
        assert_eq!(shown, club.order());
        let last = club.evening(ids[1]);
        assert_eq!(last.name, "Final");
        assert_eq!(last.day.track.as_deref(), Some("home"));
        assert_eq!(last.status(), EveningStatus::Planned);
        let round = last.day.round.unwrap();
        assert_eq!((round.number, round.series_name.as_str()), (3, "Cup"));
        // Not begun: not in the list of evenings driven, none is open.
        assert!(club.db.evenings().unwrap().is_empty());
        assert_eq!(club.db.open_evening().unwrap(), None);

        // One that is not valid: none of them is planned.
        let refused = club
            .db
            .plan_evenings(Some(club.series), &[on("2027-04-02"), on("soon")]);
        assert!(matches!(
            refused,
            Err(PlanError::Series(SeriesError::InvalidDate))
        ));
        assert_eq!(club.order().len(), 3);
        let unknown = club
            .db
            .plan_evenings(Some(SeriesId(99)), &[on("2027-04-02")]);
        assert!(matches!(
            unknown,
            Err(PlanError::Series(SeriesError::UnknownSeries))
        ));
        club.db.set_series_closed(club.series, true).unwrap();
        for refused in [
            club.db
                .plan_evenings(Some(club.series), &[on("2027-04-02")])
                .map(drop),
            club.db.update_day(ids[0], &on("2027-04-02")).map(drop),
            club.db.set_evening_cancelled(ids[0], true),
            club.db.take_out_of_series(ids[0]).map(drop),
            club.db.delete_day(ids[0]),
        ] {
            assert!(matches!(
                refused,
                Err(PlanError::Series(SeriesError::Closed))
            ));
        }
    }

    #[test]
    fn an_evening_of_its_own_needs_a_name() {
        let club = club();
        let refused = club.db.plan_evenings(None, &[on("2027-04-02")]);
        assert!(matches!(
            refused,
            Err(PlanError::Evening(EveningError::EmptyName))
        ));
        assert!(club.db.all_evenings().unwrap().is_empty());
        let input = EveningInput {
            entrants: Some(vec![alone(club.drivers[0])]),
            plan: Some(plan(&[SectionKind::Race])),
            track: Some("home".to_owned()),
            ..named("Birthday")
        };
        let id = club.db.plan_evenings(None, &[input]).unwrap()[0];
        let evening = club.evening(id);
        assert_eq!(
            (evening.name.as_str(), &evening.day.round),
            ("Birthday", &None)
        );
        assert_eq!(evening.day.entrants, [alone(club.drivers[0])]);
        assert_eq!(evening.day.plan, plan(&[SectionKind::Race]));
        assert!(club.order().is_empty());
        club.db.delete_day(id).unwrap();
        assert!(club.db.all_evenings().unwrap().is_empty());
    }

    #[test]
    fn a_new_date_moves_the_round_in_the_series() {
        let club = club();
        let ids = club
            .db
            .plan_evenings(
                Some(club.series),
                &[on("2027-01-08"), on("2027-02-05"), on("2027-03-05")],
            )
            .unwrap();
        club.db.update_day(ids[0], &on("2027-02-19")).unwrap();
        assert_eq!(club.order(), [ids[1].0, ids[0].0, ids[2].0]);
        // Without a date it comes last.
        club.db.update_day(ids[1], &named("")).unwrap();
        assert_eq!(club.order(), [ids[0].0, ids[2].0, ids[1].0]);
        assert_eq!(club.evening(ids[1]).day.round.unwrap().number, 3);
        // The series page of today changes the same.
        club.db
            .update_round(
                club.round_of(ids[1]),
                &RoundInput {
                    name: "Opening".to_owned(),
                    date: Some("2027-01-01".to_owned()),
                    track: Some("home".to_owned()),
                },
            )
            .unwrap();
        assert_eq!(club.order(), [ids[1].0, ids[0].0, ids[2].0]);
        let opening = club.evening(ids[1]);
        assert_eq!(opening.name, "Opening");
        assert_eq!(opening.day.track.as_deref(), Some("home"));
    }

    #[test]
    fn an_evening_follows_its_series_until_it_has_its_own_or_begins() {
        let club = club();
        let [anna, bert, cleo] = club.drivers;
        let ids = club
            .db
            .plan_evenings(
                Some(club.series),
                &[on("2027-01-08"), on("2027-02-05"), on("2027-03-05")],
            )
            .unwrap();
        let template = club
            .db
            .create_evening_template(&EveningTemplateInput {
                name: "Club night".to_owned(),
                sections: plan(&[SectionKind::Qualifying, SectionKind::Race]),
            })
            .unwrap();
        club.db
            .set_series_entrants(club.series, &[alone(anna), alone(bert)])
            .unwrap();
        club.db
            .set_series_plan(club.series, &template.sections)
            .unwrap();
        let day = club.evening(ids[0]).day;
        assert_eq!(day.entrants, [alone(anna), alone(bert)]);
        assert_eq!(day.plan, template.sections);
        assert!(!day.own_entrants && !day.own_plan);
        // The series' plan is a copy: the template may change and go.
        let id = EveningTemplateId(template.id);
        let other = EveningTemplateInput {
            name: "Other".to_owned(),
            sections: plan(&[SectionKind::Practice]),
        };
        club.db.update_evening_template(id, &other).unwrap();
        club.db.delete_evening_template(id).unwrap();
        assert_eq!(club.evening(ids[0]).day.plan, template.sections);

        // Its own from now on.
        let own = EveningInput {
            entrants: Some(vec![alone(cleo)]),
            plan: Some(plan(&[SectionKind::Race])),
            ..on("2027-02-05")
        };
        club.db.update_day(ids[1], &own).unwrap();
        // Begun with those of the series.
        let begun = club.begin(ids[0]);
        assert_eq!(begun.current, Some(0));
        assert_eq!(club.db.open_evening().unwrap(), Some(begun.clone()));

        club.db
            .set_series_entrants(club.series, &[alone(bert)])
            .unwrap();
        club.db
            .set_series_plan(club.series, &plan(&[SectionKind::Practice]))
            .unwrap();
        let day = club.evening(ids[0]).day;
        assert_eq!(day.entrants, [alone(anna), alone(bert)]);
        assert_eq!(day.plan, template.sections);
        let day = club.evening(ids[1]).day;
        assert_eq!(day.entrants, [alone(cleo)]);
        assert_eq!(day.plan, plan(&[SectionKind::Race]));
        let day = club.evening(ids[2]).day;
        assert_eq!(day.entrants, [alone(bert)]);
        assert_eq!(day.plan, plan(&[SectionKind::Practice]));
        // And back to those of the series.
        club.db.update_day(ids[1], &on("2027-02-05")).unwrap();
        assert_eq!(club.evening(ids[1]).day.entrants, [alone(bert)]);

        // Under way both are fixed: who comes and goes, setup says.
        let guest = EveningInput {
            entrants: Some(vec![alone(anna), alone(cleo)]),
            ..on("2027-01-08")
        };
        let fixed = EveningInput {
            plan: Some(plan(&[SectionKind::Race])),
            ..on("2027-01-08")
        };
        for input in [guest, fixed] {
            assert!(matches!(
                club.db.update_day(ids[0], &input),
                Err(PlanError::NotPlanned)
            ));
        }
        // Left out, they stay as they are.
        let moved = club.db.update_day(ids[0], &on("2027-01-09")).unwrap();
        assert_eq!(moved.day.entrants, [alone(anna), alone(bert)]);
        assert_eq!(moved.day.date.as_deref(), Some("2027-01-09"));
    }

    #[test]
    fn only_who_can_count_in_a_series_is_in_its_field() {
        let club = club();
        let [anna, bert, cleo] = club.drivers;
        let red = EntrantInput {
            team: Some(club.team),
            co_drivers: vec![cleo],
            ..alone(bert)
        };
        let shared = EntrantInput {
            co_drivers: vec![cleo],
            ..alone(bert)
        };
        let day = |entrants: Vec<EntrantInput>| EveningInput {
            entrants: Some(entrants),
            ..on("2027-01-08")
        };
        let wrong = |result: Result<(), PlanError>| {
            matches!(result, Err(PlanError::Series(SeriesError::WrongEntrants)))
        };
        let id = club
            .db
            .plan_evenings(Some(club.series), &[on("2027-01-08")]);
        let id = id.unwrap()[0];
        for team in [&red, &shared] {
            let entrants = [team.clone()];
            assert!(wrong(club.db.set_series_entrants(club.series, &entrants)));
            assert!(wrong(
                club.db.update_day(id, &day(entrants.to_vec())).map(drop)
            ));
            let planned = club
                .db
                .plan_evenings(Some(club.series), &[day(entrants.to_vec())]);
            assert!(wrong(planned.map(drop)));
        }
        assert_eq!(club.db.all_evenings().unwrap().len(), 1);

        // The kind stays while anybody in the field is of the other: of the
        // series, or of one of its evenings.
        let of = |kind: SeriesKind| {
            let series = club.db.series(club.series).unwrap().unwrap();
            let input = SeriesInput {
                name: series.name,
                kind,
                scheme: series.scheme,
                drop_results: series.drop_results,
                tie_break: series.tie_break,
            };
            club.db.update_series(club.series, &input)
        };
        club.db
            .set_series_entrants(club.series, &[alone(anna)])
            .unwrap();
        assert!(matches!(
            of(SeriesKind::Teams),
            Err(SeriesError::WrongEntrants)
        ));
        club.db.set_series_entrants(club.series, &[]).unwrap();
        club.db.update_day(id, &day(vec![alone(anna)])).unwrap();
        assert!(matches!(
            of(SeriesKind::Teams),
            Err(SeriesError::WrongEntrants)
        ));
        club.db.update_day(id, &on("2027-01-08")).unwrap();
        of(SeriesKind::Teams).unwrap();
        assert!(wrong(
            club.db.set_series_entrants(club.series, &[alone(anna)])
        ));
        club.db
            .set_series_entrants(club.series, std::slice::from_ref(&red))
            .unwrap();
        assert_eq!(club.evening(id).day.entrants, [red]);
    }

    #[test]
    fn who_is_deleted_drives_nowhere_any_more() {
        let folder = tempfile::tempdir().unwrap();
        let photos = Photos::new(folder.path());
        let club = club();
        let [anna, bert, cleo] = club.drivers;
        let red = EntrantInput {
            driver: bert,
            car: Some(club.car),
            team: Some(club.team),
            co_drivers: vec![cleo],
        };
        let id = club
            .db
            .plan_evenings(
                None,
                &[EveningInput {
                    name: "Club night".to_owned(),
                    entrants: Some(vec![red.clone(), alone(anna)]),
                    ..on("2027-01-08")
                }],
            )
            .unwrap()[0];
        let teams = SeriesInput {
            name: "Teams".to_owned(),
            kind: SeriesKind::Teams,
            ..SeriesInput::default()
        };
        let teams = SeriesId(club.db.create_series(&teams).unwrap().id);
        club.db.set_series_entrants(teams, &[red]).unwrap();
        club.db
            .set_series_entrants(club.series, &[alone(anna)])
            .unwrap();
        for twice in [
            vec![alone(anna), alone(anna)],
            vec![alone(99)],
            vec![EntrantInput {
                car: Some(99),
                ..alone(anna)
            }],
            vec![EntrantInput {
                team: Some(99),
                ..alone(anna)
            }],
        ] {
            assert!(matches!(
                club.db.set_series_entrants(club.series, &twice),
                Err(PlanError::InvalidEntrants)
            ));
        }
        club.db.delete_driver(DriverId(bert), &photos).unwrap();
        let left = EntrantInput {
            driver: cleo,
            car: Some(club.car),
            team: Some(club.team),
            co_drivers: Vec::new(),
        };
        assert_eq!(club.evening(id).day.entrants, [left.clone(), alone(anna)]);
        let field = |series| club.db.series(series).unwrap().unwrap().entrants;
        assert_eq!(field(teams), [left]);
        club.db.delete_team(crate::TeamId(club.team)).unwrap();
        club.db.delete_car(CarId(club.car), &photos.cars()).unwrap();
        assert_eq!(field(teams), [alone(cleo)]);
        assert_eq!(field(club.series), [alone(anna)]);
        club.db.delete_driver(DriverId(anna), &photos).unwrap();
        club.db.delete_driver(DriverId(cleo), &photos).unwrap();
        assert!(field(teams).is_empty() && field(club.series).is_empty());
        assert!(club.evening(id).day.entrants.is_empty());
        // Its own list, now empty, not that of the series.
        assert!(club.evening(id).day.own_entrants);
    }

    #[test]
    fn a_cancelled_evening_keeps_its_round_and_gets_no_result() {
        let club = club();
        let ids = club
            .db
            .plan_evenings(Some(club.series), &[on("2027-01-08"), on("2027-02-05")])
            .unwrap();
        club.db.set_evening_cancelled(ids[0], true).unwrap();
        assert_eq!(club.evening(ids[0]).status(), EveningStatus::Cancelled);
        assert_eq!(club.order(), [ids[0].0, ids[1].0]);
        let mut cancelled = club.evening(ids[0]);
        assert!(matches!(
            club.db
                .begin_evening(&mut cancelled, start("2027-01-08T18:00:00Z", Vec::new())),
            Err(PlanError::NotPlanned)
        ));
        // A race for the next round goes to the one after it.
        let race = club.race("r1");
        let round = club.db.assign_result(club.series, None, race).unwrap();
        assert_eq!(round, club.round_of(ids[1]));
        // Which is done by it, and planned again without it.
        assert_eq!(club.evening(ids[1]).status(), EveningStatus::Done);
        assert!(matches!(
            club.db.set_evening_cancelled(ids[1], true),
            Err(PlanError::NotPlanned)
        ));
        club.db.unassign_result(club.series, race).unwrap();
        assert_eq!(club.evening(ids[1]).status(), EveningStatus::Planned);
        // Chosen for a race, it took place after all.
        let round = club.round_of(ids[0]);
        club.db
            .assign_result(club.series, Some(round), race)
            .unwrap();
        club.db.unassign_result(club.series, race).unwrap();
        assert_eq!(club.evening(ids[0]).status(), EveningStatus::Planned);
        club.db.set_evening_cancelled(ids[0], true).unwrap();
        club.db.set_evening_cancelled(ids[0], false).unwrap();
        assert_eq!(club.evening(ids[0]).status(), EveningStatus::Planned);
    }

    #[test]
    fn a_race_goes_to_no_round_of_an_evening_under_way_unless_chosen() {
        let club = club();
        club.db
            .set_series_plan(club.series, &plan(&[SectionKind::Race]))
            .unwrap();
        let ids = club
            .db
            .plan_evenings(Some(club.series), &[on("2027-01-08"), on("2027-02-05")])
            .unwrap();
        let mut evening = club.begin(ids[0]);
        // Its own race is still to come and would take the place.
        let other = club.race("r1");
        let round = club.db.assign_result(club.series, None, other).unwrap();
        assert_eq!(round, club.round_of(ids[1]));
        assert!(evening.run_began("r2", Some(SectionKind::Race)));
        let own = club.race("r2");
        evening.run_saved("r2");
        club.db.assign_evening_series(&mut evening).unwrap();
        let race_of = |id| club.evening(id).day.round.unwrap().race;
        assert_eq!(race_of(ids[0]), Some(own.0));
        assert_eq!(race_of(ids[1]), Some(other.0));
    }

    /// The day a race was driven shows where nobody planned one; saved with
    /// the rest of a form, it must not put the round before the others.
    #[test]
    fn a_date_only_shown_is_not_planned_by_saving_it() {
        let club = club();
        let ids = club
            .db
            .plan_evenings(Some(club.series), &[named("First"), named("Second")])
            .unwrap();
        let race = club.race("r1");
        let second = club.round_of(ids[1]);
        club.db
            .assign_result(club.series, Some(second), race)
            .unwrap();
        let shown = club.evening(ids[1]).day.date;
        assert!(shown.is_some());
        let renamed = EveningInput {
            date: shown.clone(),
            ..named("Finale")
        };
        let saved = club.db.update_day(ids[1], &renamed).unwrap();
        assert_eq!((saved.name.as_str(), &saved.day.date), ("Finale", &shown));
        assert_eq!(club.order(), [ids[0].0, ids[1].0]);
        // Another one is planned.
        club.db.update_day(ids[1], &on("2027-01-08")).unwrap();
        assert_eq!(club.order(), [ids[1].0, ids[0].0]);
    }

    #[test]
    fn a_race_without_a_round_left_makes_an_evening_done_by_it() {
        let club = club();
        let race = club.race("r1");
        club.db.assign_result(club.series, None, race).unwrap();
        let all = club.db.all_evenings().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].status(), EveningStatus::Done);
        assert!(!all[0].has_begun());
        assert_eq!(all[0].day.round.as_ref().unwrap().race, Some(race.0));
        // Its date is the day of the race also once nobody says one.
        let id = EveningId(all[0].id);
        let date = all[0].day.date.clone();
        assert!(date.is_some());
        club.db.update_day(id, &named("")).unwrap();
        assert_eq!(club.evening(id).day.date, date);
        // Nothing of it would be left outside the series.
        assert!(matches!(
            club.db.take_out_of_series(id),
            Err(PlanError::NotPlanned)
        ));
        // The race goes: the evening is still to drive.
        club.db.delete_result(race).unwrap();
        assert_eq!(club.evening(id).status(), EveningStatus::Planned);
    }

    #[test]
    fn a_planned_evening_is_driven_for_its_round_and_opened_again() {
        let club = club();
        club.db
            .set_series_plan(club.series, &plan(&[SectionKind::Race]))
            .unwrap();
        let ids = club
            .db
            .plan_evenings(Some(club.series), &[on("2027-01-08"), on("2027-02-05")])
            .unwrap();
        // The second one first: its race is that of its own round.
        let (mut evening, race) = club.drive(ids[1], "r1");
        let held = club.evening(ids[1]);
        assert_eq!(held.day.round.as_ref().unwrap().race, Some(race.0));
        assert_eq!(held.status(), EveningStatus::Done);
        assert_eq!(club.evening(ids[0]).status(), EveningStatus::Planned);
        assert_eq!(club.order(), [ids[0].0, ids[1].0]);

        // Opened again, a repeat replaces the race in the round.
        club.db.reopen_evening(&mut evening).unwrap();
        assert_eq!(club.db.open_evening().unwrap(), Some(evening.clone()));
        assert_eq!(
            (evening.status(), evening.current),
            (EveningStatus::UnderWay, None)
        );
        let mut other = club.evening(ids[0]);
        let sections = evening.sections.clone();
        assert!(matches!(
            club.db
                .begin_evening(&mut other, start("2027-01-08T18:00:00Z", sections)),
            Err(PlanError::Evening(EveningError::AlreadyOpen))
        ));
        evening.repeat(0).unwrap();
        assert!(evening.run_began("r2", Some(SectionKind::Race)));
        let again = club.race("r2");
        evening.run_saved("r2");
        club.db.assign_evening_series(&mut evening).unwrap();
        club.db.save_evening(&evening).unwrap();
        let held = club.evening(ids[1]);
        assert_eq!(held.day.round.unwrap().race, Some(again.0));
        // Not twice.
        assert!(matches!(
            club.db.reopen_evening(&mut evening),
            Err(PlanError::Evening(EveningError::NotAllowed))
        ));
    }

    #[test]
    fn an_evening_taken_out_of_its_series_stands_alone() {
        let club = club();
        let [anna, ..] = club.drivers;
        club.db
            .set_series_entrants(club.series, &[alone(anna)])
            .unwrap();
        club.db
            .set_series_plan(club.series, &plan(&[SectionKind::Race]))
            .unwrap();
        let track = EveningInput {
            track: Some("home".to_owned()),
            ..on("2027-02-05")
        };
        let ids = club
            .db
            .plan_evenings(Some(club.series), &[on("2027-01-08"), track])
            .unwrap();
        let out = club.db.take_out_of_series(ids[1]).unwrap();
        assert_eq!(out.name, "Cup 2");
        assert_eq!(out.day.round, None);
        assert_eq!(out.day.date.as_deref(), Some("2027-02-05"));
        assert_eq!(out.day.track.as_deref(), Some("home"));
        assert_eq!(out.day.entrants, [alone(anna)]);
        assert_eq!(out.day.plan, plan(&[SectionKind::Race]));
        assert_eq!(club.order(), [ids[0].0]);
        // One driven: its race stays saved, but does not count.
        let (_, race) = club.drive(ids[0], "r1");
        assert_eq!(club.db.assignments(race).unwrap().len(), 1);
        let out = club.db.take_out_of_series(ids[0]).unwrap();
        assert_eq!((out.name.as_str(), &out.series), ("Cup 1", &None));
        assert_eq!(out.status(), EveningStatus::Done);
        assert!(club.order().is_empty());
        assert!(club.db.assignments(race).unwrap().is_empty());
        assert!(club.db.result(race).unwrap().is_some());
        // Again: nothing to do.
        club.db.take_out_of_series(ids[0]).unwrap();
    }

    #[test]
    fn deleting_leaves_results_and_never_a_round_without_an_evening() {
        let club = club();
        club.db
            .set_series_plan(club.series, &plan(&[SectionKind::Race]))
            .unwrap();
        let days = ["2027-01-08", "2027-02-05", "2027-03-05", "2027-04-02"].map(on);
        let ids = club.db.plan_evenings(Some(club.series), &days).unwrap();
        let (_, first) = club.drive(ids[0], "r1");
        let (_, second) = club.drive(ids[1], "r2");
        // The evening with its round.
        club.db.delete_day(ids[0]).unwrap();
        assert_eq!(club.db.evening(ids[0]).unwrap(), None);
        assert!(club.db.assignments(first).unwrap().is_empty());
        assert!(club.db.result(first).unwrap().is_some());
        assert_eq!(club.order(), [ids[1].0, ids[2].0, ids[3].0]);
        // The round alone: an evening planned goes with it, one begun stays.
        club.db.delete_round(club.round_of(ids[2])).unwrap();
        assert_eq!(club.db.evening(ids[2]).unwrap(), None);
        let mut begun = club.begin(ids[3]);
        let round = club.round_of(ids[3]);
        club.db.delete_round(round).unwrap();
        let alone = club.evening(ids[3]);
        assert_eq!((alone.name.as_str(), &alone.day.round), ("Cup 2", &None));
        assert_eq!(alone.day.date.as_deref(), Some("2027-04-02"));
        // Not while a run is under way.
        assert!(begun.run_began("r3", Some(SectionKind::Race)));
        club.db.save_evening(&begun).unwrap();
        assert!(matches!(
            club.db.delete_day(ids[3]),
            Err(PlanError::Evening(EveningError::RunUnderWay))
        ));
        // The series: what was only planned goes too.
        club.db.delete_series(club.series).unwrap();
        let all = club.db.all_evenings().unwrap();
        let all: Vec<_> = all.iter().map(|evening| evening.id).collect();
        assert_eq!(all, [ids[3].0, ids[1].0]);
        assert!(club.db.result(second).unwrap().is_some());
    }

    #[test]
    fn a_second_evening_for_a_round_takes_the_place_of_the_first() {
        let club = club();
        club.db
            .set_series_plan(club.series, &plan(&[SectionKind::Race]))
            .unwrap();
        let ids = club
            .db
            .plan_evenings(Some(club.series), &[on("2027-01-08")])
            .unwrap();
        let round = club.round_of(ids[0]);
        club.drive(ids[0], "r1");
        let input = EveningInput {
            plan: Some(plan(&[SectionKind::Race])),
            ..named("Once more")
        };
        let other = club.db.plan_evenings(None, &[input]).unwrap()[0];
        club.begin(other);
        let mut evening = club
            .db
            .put_in_series(other, club.series, Some(round))
            .unwrap();
        assert!(evening.run_began("r2", Some(SectionKind::Race)));
        let race = club.race("r2");
        evening.run_saved("r2");
        club.db.assign_evening_series(&mut evening).unwrap();
        assert_eq!(club.order(), [other.0]);
        assert_eq!(evening.day.round.as_ref().unwrap().race, Some(race.0));
        let first = club.evening(ids[0]);
        assert_eq!((first.name.as_str(), &first.day.round), ("Cup 1", &None));
    }

    #[test]
    fn who_is_there_and_where_is_of_that_evening_only() {
        let club = club();
        let [anna, bert, cleo] = club.drivers;
        club.db
            .set_series_entrants(club.series, &[alone(anna), alone(bert)])
            .unwrap();
        club.db
            .set_series_plan(club.series, &plan(&[SectionKind::Race]))
            .unwrap();
        let ids = club
            .db
            .plan_evenings(Some(club.series), &[on("2027-01-08"), on("2027-02-05")])
            .unwrap();
        let section = EveningSection {
            kind: SectionKind::Race,
            race_profile: "laps-10".to_owned(),
            profile_name: "10 laps".to_owned(),
            status: SectionStatus::Pending,
            run: None,
        };
        let there = |entrants: Vec<EntrantInput>| EveningStart {
            track: Some("away".to_owned()),
            entrants: Some(entrants),
            ..start("2027-01-08T18:00:00Z", vec![section.clone()])
        };
        let mut evening = club.evening(ids[0]);
        // A team has no place in a driver series, nor has anybody twice.
        let team = EntrantInput {
            team: Some(club.team),
            co_drivers: vec![cleo],
            ..alone(bert)
        };
        assert!(matches!(
            club.db.begin_evening(&mut evening, there(vec![team])),
            Err(PlanError::Series(SeriesError::WrongEntrants))
        ));
        assert!(matches!(
            club.db
                .begin_evening(&mut evening, there(vec![alone(anna), alone(anna)])),
            Err(PlanError::InvalidEntrants)
        ));
        assert_eq!(
            club.evening(ids[0]),
            evening,
            "refused: nothing of it is kept"
        );
        assert_eq!(evening.day.track, None);

        club.db
            .begin_evening(&mut evening, there(vec![alone(anna), alone(cleo)]))
            .unwrap();
        assert_eq!(evening.day.entrants, [alone(anna), alone(cleo)]);
        assert_eq!(evening.day.track.as_deref(), Some("away"));
        // A guest comes later.
        evening.day.entrants.push(alone(bert));
        club.db.save_evening_entrants(&evening).unwrap();
        assert_eq!(club.evening(ids[0]), evening);
        let series = club.db.series(club.series).unwrap().unwrap();
        assert_eq!(series.entrants, [alone(anna), alone(bert)]);
        let next = club.evening(ids[1]);
        assert_eq!(next.day.entrants, series.entrants);
        assert_eq!(next.day.track, None);
    }

    #[test]
    fn an_evening_of_its_own_goes_into_a_series_with_its_results() {
        let club = club();
        let input = EveningInput {
            plan: Some(plan(&[SectionKind::Race])),
            track: Some("home".to_owned()),
            ..named("Opening")
        };
        let ids = club
            .db
            .plan_evenings(None, &[input.clone(), named("Later")])
            .unwrap();
        let (_, race) = club.drive(ids[0], "r1");
        let evening = club.db.put_in_series(ids[0], club.series, None).unwrap();
        assert_eq!(evening.name, "Opening");
        assert_eq!(evening.day.track.as_deref(), Some("home"));
        assert_eq!(evening.day.round.as_ref().unwrap().race, Some(race.0));
        assert_eq!(evening.series.as_ref().unwrap().race.as_deref(), Some("r1"));
        // Once more changes nothing.
        let again = club.db.put_in_series(ids[0], club.series, None).unwrap();
        assert_eq!(again, evening);

        // One planned without anybody and anything follows the series then.
        let bert = alone(club.drivers[1]);
        club.db
            .set_series_entrants(club.series, std::slice::from_ref(&bert))
            .unwrap();
        let later = club.db.put_in_series(ids[1], club.series, None).unwrap();
        assert_eq!(later.day.entrants, [bert]);
        assert!(!later.day.own_entrants && !later.day.own_plan);

        // A closed series and one of teams do not take it.
        let teams = club
            .db
            .create_series(&SeriesInput {
                name: "Teams".to_owned(),
                kind: crate::SeriesKind::Teams,
                scheme: PointsScheme::club(),
                ..SeriesInput::default()
            })
            .unwrap();
        let refused = club.db.put_in_series(ids[0], SeriesId(teams.id), None);
        assert!(matches!(
            refused,
            Err(PlanError::Series(SeriesError::WrongEntrants))
        ));
        assert_eq!(club.evening(ids[0]), evening, "it stays where it was");
        club.db.set_series_closed(club.series, true).unwrap();
        assert!(matches!(
            club.db.put_in_series(ids[0], SeriesId(teams.id), None),
            Err(PlanError::Series(SeriesError::Closed))
        ));
    }

    #[test]
    fn an_evening_moves_as_changed_or_stays_as_it_was() {
        let club = club();
        let db = &club.db;
        let teams = db
            .create_series(&SeriesInput {
                name: "Teams".to_owned(),
                kind: crate::SeriesKind::Teams,
                ..SeriesInput::default()
            })
            .unwrap();
        let teams = SeriesId(teams.id);
        let own = EveningInput {
            entrants: Some(vec![alone(club.drivers[0])]),
            plan: Some(plan(&[SectionKind::Race])),
            ..named("Club night")
        };
        let id = db.plan_evenings(None, std::slice::from_ref(&own)).unwrap()[0];
        let before = club.evening(id);

        // Refused, whatever for: with all it had, where it was.
        db.set_series_closed(club.series, true).unwrap();
        let following = named("");
        let closed = db.move_day(id, Some(club.series), &following);
        assert!(matches!(
            closed,
            Err(PlanError::Series(SeriesError::Closed))
        ));
        assert_eq!(club.evening(id), before);
        db.set_series_closed(club.series, false).unwrap();
        assert!(matches!(
            db.move_day(id, Some(teams), &own),
            Err(PlanError::Series(SeriesError::WrongEntrants))
        ));
        assert_eq!(club.evening(id), before);

        // The drivers it had need not fit the series whose it takes.
        let moved = db.move_day(id, Some(teams), &following).unwrap();
        assert_eq!(moved.day.round.as_ref().unwrap().series, teams.0);
        assert!(!moved.day.own_entrants && !moved.day.own_plan);
        assert_eq!(moved.name, "");
        // On to another series, with drivers of its own.
        let moved = db.move_day(id, Some(club.series), &own).unwrap();
        assert_eq!(moved.day.round.as_ref().unwrap().series, club.series.0);
        assert_eq!(moved.day.entrants, own.entrants.clone().unwrap());
        assert_eq!(moved.name, "Club night");
        assert!(db.series(teams).unwrap().unwrap().rounds.is_empty());
        // Out of it, which needs a name.
        assert!(matches!(
            db.move_day(id, None, &following),
            Err(PlanError::Evening(EveningError::EmptyName))
        ));
        assert_eq!(club.evening(id), moved);
        let out = db.move_day(id, None, &own).unwrap();
        assert_eq!(out.day.round, None);
        assert_eq!(
            (out.name, out.day.entrants),
            (own.name, own.entrants.unwrap())
        );
    }

    #[test]
    fn an_evening_put_in_the_place_of_a_round_has_one_name_with_it() {
        let club = club();
        let planned = club
            .db
            .plan_evenings(Some(club.series), &[named(""), named("Finale"), named("")])
            .unwrap();
        let round = |evening| RoundId(club.evening(evening).day.round.unwrap().round);
        let rounds: Vec<_> = planned.into_iter().map(round).collect();
        club.db
            .create_evening_template(&EveningTemplateInput {
                name: "Club night".to_owned(),
                sections: plan(&[SectionKind::Race]),
            })
            .unwrap();
        let own = club
            .db
            .plan_evenings(
                None,
                &[named("Open night"), named("Second"), named("Club night")],
            )
            .unwrap();
        let mut called = Vec::new();
        for (evening, round) in own.into_iter().zip(rounds) {
            let put = club.db.put_in_series(evening, club.series, Some(round));
            called.push(put.unwrap().name);
        }
        // The name of a template says nothing about the day.
        assert_eq!(called, ["Open night", "Finale", ""]);
    }

    #[test]
    fn an_evening_whose_series_went_away_assigns_nothing_more() {
        let club = club();
        let id = club
            .db
            .plan_evenings(Some(club.series), &[on("2027-01-08")])
            .unwrap()[0];
        club.db
            .update_day(
                id,
                &EveningInput {
                    plan: Some(plan(&[SectionKind::Race])),
                    ..EveningInput::default()
                },
            )
            .unwrap();
        let (mut evening, _) = club.drive(id, "r1");
        club.db.delete_series(club.series).unwrap();
        assert!(club.db.refresh_evening(&mut evening).unwrap());
        assert_eq!(
            (evening.name.as_str(), &evening.day.round),
            ("Cup 1", &None)
        );
        assert!(evening.series.is_some());
        club.db.assign_evening_series(&mut evening).unwrap();
        assert_eq!(evening.series, None);
        club.db.delete_day(id).unwrap();
        assert!(!club.db.refresh_evening(&mut evening).unwrap());
    }

    /// Every schema version since 0.1.0, also those only made between
    /// releases, and an evening whose state cannot be read.
    #[test]
    fn every_schema_version_gets_an_evening_for_each_round() {
        let fill = include_str!("../tests/data/series-and-evenings.sql");
        let own = crate::db::tests::version_before(PLANNED_EVENINGS);
        assert_eq!(own, 20);
        for version in OLDEST_VERSION..=own {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join(FILE_NAME);
            write_version(&path, version, fill);
            rusqlite::Connection::open(&path)
                .unwrap()
                .execute("UPDATE evenings SET state = '{' WHERE id = 2", [])
                .unwrap();
            let db = Database::open(&path).unwrap();
            let rounds = db.series(SeriesId(1)).unwrap().unwrap().rounds;
            let evenings: Vec<_> = rounds.iter().map(|round| round.evening.unwrap()).collect();
            assert_eq!(evenings[..2], [1, 3], "{version}");
            let count =
                |sql: &str| -> i64 { db.conn().query_row(sql, [], |row| row.get(0)).unwrap() };
            assert_eq!(count("SELECT count(*) FROM evenings"), 6 + 4, "{version}");
            assert_eq!(count("SELECT count(*) FROM evenings WHERE state = '{'"), 1);
            assert_eq!(count("SELECT count(*) FROM pragma_foreign_key_check"), 0);
        }
    }

    /// Up to 0.3.0 both had a name; the table of the series and the list of
    /// evenings say the same one.
    #[test]
    fn a_round_and_its_evening_have_one_name() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        let version = crate::db::tests::version_before(PLANNED_EVENINGS);
        let fill = include_str!("../tests/data/series-and-evenings.sql");
        // Two evenings of the same name, neither a template's.
        let twice = "UPDATE evenings SET name = 'Fourth night' WHERE id = 2;";
        write_version(&path, version, &format!("{fill}{twice}"));
        let db = Database::open(&path).unwrap();
        let named = |id: i64| {
            let evening = db.evening(EveningId(id)).unwrap().unwrap();
            let round = evening.day.round.as_ref().map(|round| round.round);
            let rounds = db.series(SeriesId(1)).unwrap().unwrap().rounds;
            let round = rounds.into_iter().find(|held| Some(held.id) == round);
            (evening.name, round.map(|round| round.name))
        };
        let both = |name: &str| (name.to_owned(), Some(name.to_owned()));
        // The round's own goes before "Club night", the template's.
        assert_eq!(named(1), both("Opening"));
        assert_eq!(named(3), both("Third night"));
        assert_eq!(named(4), ("Fourth night".to_owned(), None));
        assert_eq!(named(5), ("Tonight".to_owned(), None));
        // Put into a round without a name, it brings its own.
        db.put_in_series(EveningId(4), SeriesId(1), Some(RoundId(5)))
            .unwrap();
        assert_eq!(named(4), both("Fourth night"));
    }

    /// Evening 6 and round 8 of the test data, told together only by the
    /// run, from the version of 0.3.0 and from that before the migration.
    #[test]
    fn an_evening_whose_race_was_assigned_by_hand_becomes_the_rounds() {
        let fill = include_str!("../tests/data/series-and-evenings.sql");
        let before = crate::db::tests::version_before(EVENINGS_ASSIGNED_BY_HAND);
        assert_eq!(before, 22);
        // What the update to 22 left of round 8.
        let own = "INSERT INTO evenings (id, name, state, round_id) VALUES (20, '', '{}', 8);";
        let another = "INSERT INTO series_rounds (id, series_id, name) VALUES (10, 1, '');";
        let open = |version: usize, more: &str| {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join(FILE_NAME);
            let own = if version == before { own } else { "" };
            write_version(&path, version, &format!("{fill}{own}{another}{more}"));
            Database::open(&path).unwrap()
        };
        let of_round = |db: &Database, id: i64| {
            let evening = db.evening_of_round(RoundId(id)).unwrap();
            evening.map(|evening| (evening.id, evening.name, evening.day.date))
        };
        let day = |date: &str| Some(date.to_owned());
        for version in [19, before] {
            let db = open(version, "");
            let named = "Autumn night".to_owned();
            assert_eq!(of_round(&db, 8), Some((6, named, day("2026-10-15"))));
            let of_series = |evening: &&Evening| {
                let round = evening.day.round.as_ref();
                round.is_some_and(|round| round.series == 3)
            };
            let all = db.all_evenings().unwrap();
            assert_eq!(all.iter().filter(of_series).count(), 1, "{version}");

            // The round's own name stays, and one several evenings have says
            // nothing.
            let db = open(
                version,
                "UPDATE series_rounds SET name = 'Final' WHERE id = 8;",
            );
            assert_eq!(of_round(&db, 8).unwrap().1, "Final");
            let twice = "UPDATE evenings SET name = 'Autumn night' WHERE id = 2;";
            assert_eq!(of_round(&open(version, twice), 8).unwrap().1, "");

            for more in [
                // Another round has its race, or its qualifying.
                "UPDATE series_rounds SET race_result = 109 WHERE id = 10;",
                "UPDATE series_rounds SET qualifying_result = 109 WHERE id = 10;",
                // It is still open.
                "UPDATE evenings SET finished_at = '2026-12-29T20:00:00Z' WHERE id = 5;
                 UPDATE evenings SET finished_at = NULL WHERE id = 6;",
                // It cannot be read.
                "UPDATE evenings SET state = '{' WHERE id = 6;",
                r#"UPDATE evenings SET state = '{"sections":["x",3]}' WHERE id = 6;"#,
                // The race was driven again, and does not count.
                "UPDATE evenings SET state = replace(state, 'final-6', 'again') WHERE id = 6;",
            ] {
                let db = open(version, more);
                let count =
                    |sql: &str| -> i64 { db.conn().query_row(sql, [], |row| row.get(0)).unwrap() };
                let own = "SELECT count(*) FROM evenings WHERE round_id = 8 AND started_at IS NULL";
                assert_eq!(count(own), 1, "{version}: {more}");
                let alone = "SELECT count(*) FROM evenings WHERE id = 6 AND round_id IS NULL";
                assert_eq!(count(alone), 1, "{version}: {more}");
            }
        }
        // Only since 22: the evening of the round has something of its own,
        // or the evening driven is another round's.
        for more in [
            "UPDATE evenings SET plan = '[]' WHERE id = 20;",
            "UPDATE evenings SET entrants = '[]' WHERE id = 20;",
            "UPDATE evenings SET cancelled = 1 WHERE id = 20;",
            "UPDATE evenings SET started_at = '2026-10-15T16:00:00Z' WHERE id = 20;",
            "UPDATE evenings SET round_id = 10 WHERE id = 6;",
        ] {
            assert_eq!(of_round(&open(before, more), 8).unwrap().0, 20, "{more}");
        }
        // A day and a track planned for either stay, those of the evening
        // driven first.
        let planned = "UPDATE evenings SET date = '2026-10-14', track_id = 'away' WHERE id = 20;
            UPDATE evenings SET track_id = 'club' WHERE id = 6;";
        let evening = open(before, planned).evening(EveningId(6)).unwrap();
        let shown = evening.unwrap().day;
        assert_eq!(shown.date, day("2026-10-14"));
        assert_eq!(shown.track.as_deref(), Some("club"));
    }
}
