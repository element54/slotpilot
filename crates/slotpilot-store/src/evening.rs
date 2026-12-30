//! Race evenings: a plan of sections (practice, qualifying and races, each
//! under a race profile) that race control drives one after the other.
//!
//! A template ([`EveningTemplate`]) keeps a plan to start evenings from,
//! like a points scheme of a series; an evening takes a copy of it, so
//! changing the template later changes no evening. An evening
//! ([`Evening`]) knows where it stands: which section is next, which run
//! is under way for it, which sections are done (with the run whose result
//! counts) or skipped, and what it assigned to a race series. The state
//! machine is pure; the database keeps an evening until it is finished,
//! also over days, so it survives a crash of the service. The overview of
//! an evening is worked out from the results of its runs whenever asked
//! ([`crate::evening_overview`]).
//!
//! An evening may be planned before it begins, alone or as a round of a
//! series, and then has a day, a track, entrants and a plan of its own or
//! those of the series ([`EveningDay`]; planning: [`crate::evening_plan`]).

use std::fmt;

use rusqlite::{OptionalExtension, params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::db::{Database, DbError};
use crate::entrants::EntrantInput;
use crate::foreign_tracks::DayTrack;
use crate::results::{RaceResult, ResultId, ResultKind};
use crate::series::{RoundId, SeriesError, SeriesId, SeriesKind};

/// The most sections an evening may have.
pub const MAX_EVENING_SECTIONS: usize = 40;
/// The most characters of the name of an evening or a template.
pub const MAX_EVENING_NAME_CHARS: usize = 80;

/// An evening template's id, assigned by the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EveningTemplateId(pub i64);

/// An evening's id, assigned by the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EveningId(pub i64);

/// What a section of an evening drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SectionKind {
    Practice,
    Qualifying,
    /// A race of any format of its race profile: one driver per lane,
    /// in heats, knock-out, a tournament bracket, a consistency race.
    Race,
}

/// A section of a template: what it drives under which race profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = EveningTemplateSection))]
#[serde(deny_unknown_fields)]
pub struct TemplateSection {
    pub kind: SectionKind,
    /// The race profile's id.
    pub race_profile: String,
}

/// A saved plan of an evening.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EveningTemplate {
    pub id: i64,
    pub name: String,
    pub sections: Vec<TemplateSection>,
}

/// What the user enters to create or change a template.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EveningTemplateInput {
    pub name: String,
    pub sections: Vec<TemplateSection>,
}

/// Where a section of an evening stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = EveningSectionStatus))]
#[serde(rename_all = "snake_case")]
pub enum SectionStatus {
    /// Still to drive.
    #[default]
    Pending,
    /// Driven: its run's result counts.
    Done,
    /// Race control skipped it.
    Skipped,
}

/// A section of an evening.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EveningSection {
    pub kind: SectionKind,
    /// The race profile's id.
    pub race_profile: String,
    /// The race profile's name when the evening began.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub profile_name: String,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub status: SectionStatus,
    /// The run whose result counts for the section, once done; after a
    /// repeat, the newest.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub run: Option<String>,
}

/// The run under way for a section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EveningRun {
    /// The section's index, counting from 0.
    pub section: usize,
    pub run: String,
}

/// What an evening assigned to a race series: its final race and the
/// qualifying before it, as runs, to a round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EveningSeries {
    pub series: i64,
    pub round: i64,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub race: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub qualifying: Option<String>,
}

/// A race evening and where it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Evening {
    pub id: i64,
    pub name: String,
    /// When it began, in UTC; `None` while planned.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub started_at: Option<String>,
    /// When race control finished it, in UTC; `None` while open.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub finished_at: Option<String>,
    pub sections: Vec<EveningSection>,
    /// The section to drive next, counting from 0; `None` once every
    /// section is done or skipped, and once finished.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub current: Option<usize>,
    /// The run under way for a section, if any.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub running: Option<EveningRun>,
    /// What it assigned to a series, if anything.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub series: Option<EveningSeries>,
    /// When, where and who, and the series it belongs to.
    pub day: EveningDay,
}

/// What is planned of an evening: when, where, who and what. It is written
/// by the planning ([`crate::evening_plan`]) and when the evening begins,
/// never by [`Database::save_evening`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EveningDay {
    /// `YYYY-MM-DD`: the day planned, or without one the day it began or
    /// its round's race was driven.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub date: Option<String>,
    /// The track profile's id; there may be no such profile any more.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub track: Option<String>,
    /// The track of another installation it is on, which has no profile
    /// here; `track` is then `null`. Missing otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub foreign_track: Option<DayTrack>,
    /// Who drives: until the evening begins those of the series unless it
    /// has its own, then those it began with. Without anybody deleted
    /// since.
    pub entrants: Vec<EntrantInput>,
    /// Whether `entrants` are its own, not those of the series.
    pub own_entrants: bool,
    /// What to drive: until the evening begins the plan of the series
    /// unless it has its own, then what its sections are.
    pub plan: Vec<TemplateSection>,
    /// Whether `plan` is its own, not that of the series.
    pub own_plan: bool,
    /// The round of a series it is; `None` for an evening of its own.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub round: Option<EveningRound>,
    /// It does not take place.
    pub cancelled: bool,
}

/// The round of a series an evening is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EveningRound {
    /// The round's id.
    pub round: i64,
    pub series: i64,
    pub series_name: String,
    /// Whether drivers or teams collect points in the series.
    pub kind: SeriesKind,
    /// The series is closed: nothing of the evening's plan changes.
    pub closed: bool,
    /// The round's number in the series, counting from 1; what a round
    /// without a name is called by.
    pub number: usize,
    /// The race result that counts, driven at the evening or assigned by
    /// hand.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub race: Option<i64>,
}

/// Where an evening stands as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum EveningStatus {
    /// Still to begin.
    Planned,
    /// Planned once, but it does not take place.
    Cancelled,
    /// Begun and not finished.
    UnderWay,
    /// Finished; or never begun, but its round has a race, driven
    /// otherwise and assigned to it.
    Done,
}

/// The race evening a saved result belongs to: the one whose sections
/// count its run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ResultEvening))]
pub struct RunEvening {
    /// The evening's id.
    pub id: i64,
    /// What it is called: its own name, else its series and its number in
    /// it.
    pub name: String,
    /// The series and its number there; left out for an evening of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub series: Option<RunEveningSeries>,
    /// The section that counts the run, counting from 0.
    pub section: usize,
}

/// The series of the evening a saved result belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ResultEveningSeries))]
pub struct RunEveningSeries {
    pub name: String,
    /// The evening's number in the series, counting from 1.
    pub number: usize,
}

/// What the database keeps of an evening in its `state` column.
#[derive(Debug, Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    sections: Vec<EveningSection>,
    #[serde(default)]
    current: Option<usize>,
    #[serde(default)]
    running: Option<EveningRun>,
    #[serde(default)]
    series: Option<EveningSeries>,
}

/// Why an evening or a template was not changed.
#[derive(Debug)]
pub enum EveningError {
    UnknownEvening,
    UnknownTemplate,
    /// No section with that index.
    UnknownSection,
    EmptyName,
    NameTooLong,
    /// No sections, more than [`MAX_EVENING_SECTIONS`], or one without a
    /// race profile.
    InvalidSections,
    /// The evening is finished.
    Finished,
    /// Another evening is open: finish it first.
    AlreadyOpen,
    /// A run of the evening is under way.
    RunUnderWay,
    /// The section is not in a state that allows it, e.g. skipping one
    /// that is done.
    NotAllowed,
    Db(DbError),
}

impl fmt::Display for EveningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            EveningError::UnknownEvening => "no such evening",
            EveningError::UnknownTemplate => "no such evening template",
            EveningError::UnknownSection => "no such section",
            EveningError::EmptyName => "the name must not be empty",
            EveningError::NameTooLong => "the name is too long",
            EveningError::InvalidSections => "the sections are not valid",
            EveningError::Finished => "the evening is finished",
            EveningError::AlreadyOpen => "another evening is open",
            EveningError::RunUnderWay => "a run of the evening is under way",
            EveningError::NotAllowed => "not allowed for this section",
            EveningError::Db(error) => return write!(f, "{error}"),
        };
        f.write_str(text)
    }
}

impl std::error::Error for EveningError {}

impl From<DbError> for EveningError {
    fn from(error: DbError) -> Self {
        EveningError::Db(error)
    }
}

impl From<rusqlite::Error> for EveningError {
    fn from(error: rusqlite::Error) -> Self {
        EveningError::Db(DbError::Sqlite(error))
    }
}

/// `name` trimmed, if it is valid.
pub(crate) fn checked_name(name: &str) -> Result<String, EveningError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(EveningError::EmptyName);
    }
    if name.chars().count() > MAX_EVENING_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(EveningError::NameTooLong);
    }
    Ok(name.to_owned())
}

impl EveningTemplateInput {
    fn checked(&self) -> Result<EveningTemplateInput, EveningError> {
        let name = checked_name(&self.name)?;
        if self.sections.is_empty()
            || self.sections.len() > MAX_EVENING_SECTIONS
            || self
                .sections
                .iter()
                .any(|section| section.race_profile.trim().is_empty())
        {
            return Err(EveningError::InvalidSections);
        }
        Ok(EveningTemplateInput {
            name,
            sections: self.sections.clone(),
        })
    }
}

impl Evening {
    /// A new evening of `sections`, begun at `started_at`, the first
    /// section next; its id is 0 until it is saved.
    pub fn new(name: &str, started_at: String, sections: Vec<EveningSection>) -> Self {
        let mut evening = Evening {
            id: 0,
            name: name.to_owned(),
            started_at: Some(started_at),
            finished_at: None,
            sections,
            current: None,
            running: None,
            series: None,
            day: EveningDay::default(),
        };
        evening.current = evening.next_pending();
        evening
    }

    /// Whether it began, finished or not.
    pub fn has_begun(&self) -> bool {
        self.started_at.is_some()
    }

    /// Whether it is under way: begun and not finished.
    pub fn is_open(&self) -> bool {
        self.has_begun() && self.finished_at.is_none()
    }

    pub fn status(&self) -> EveningStatus {
        if self.is_open() {
            EveningStatus::UnderWay
        } else if self.has_begun()
            || (self.day.round.as_ref()).is_some_and(|round| round.race.is_some())
        {
            EveningStatus::Done
        } else if self.day.cancelled {
            EveningStatus::Cancelled
        } else {
            EveningStatus::Planned
        }
    }

    /// The first section still to drive.
    fn next_pending(&self) -> Option<usize> {
        self.sections
            .iter()
            .position(|section| section.status == SectionStatus::Pending)
    }

    fn section(&self, index: usize) -> Result<&EveningSection, EveningError> {
        self.sections.get(index).ok_or(EveningError::UnknownSection)
    }

    fn ensure_open(&self) -> Result<(), EveningError> {
        if self.is_open() {
            Ok(())
        } else if self.has_begun() {
            Err(EveningError::Finished)
        } else {
            Err(EveningError::NotAllowed)
        }
    }

    /// Skips section `index`: one still to drive, or the one being
    /// repeated (which then keeps its result). Not the one whose run is
    /// under way.
    pub fn skip(&mut self, index: usize) -> Result<(), EveningError> {
        self.ensure_open()?;
        let status = self.section(index)?.status;
        if self
            .running
            .as_ref()
            .is_some_and(|run| run.section == index)
        {
            return Err(EveningError::RunUnderWay);
        }
        match status {
            SectionStatus::Pending => self.sections[index].status = SectionStatus::Skipped,
            SectionStatus::Done if self.current == Some(index) => {}
            _ => return Err(EveningError::NotAllowed),
        }
        if self.current == Some(index) {
            self.current = self.next_pending();
        }
        Ok(())
    }

    /// Makes section `index`, done or skipped, the next to drive. A done
    /// section keeps its result until the new one replaces it.
    pub fn repeat(&mut self, index: usize) -> Result<(), EveningError> {
        self.ensure_open()?;
        let status = self.section(index)?.status;
        if self.running.is_some() {
            return Err(EveningError::RunUnderWay);
        }
        match status {
            SectionStatus::Done => {}
            SectionStatus::Skipped => self.sections[index].status = SectionStatus::Pending,
            SectionStatus::Pending => return Err(EveningError::NotAllowed),
        }
        self.current = Some(index);
        Ok(())
    }

    /// Finishes the evening at `at`, also with sections left; not while a
    /// run of it is under way.
    pub fn finish(&mut self, at: String) -> Result<(), EveningError> {
        self.ensure_open()?;
        if self.running.is_some() {
            return Err(EveningError::RunUnderWay);
        }
        self.finished_at = Some(at);
        self.current = None;
        Ok(())
    }

    /// Opens a finished evening again, to repeat sections or drive those
    /// left; the first of these comes next.
    pub(crate) fn reopen(&mut self) -> Result<(), EveningError> {
        if !self.has_begun() || self.is_open() {
            return Err(EveningError::NotAllowed);
        }
        self.finished_at = None;
        self.current = self.next_pending();
        Ok(())
    }

    /// Notes that run `run` of `kind` (`None`: nothing an evening drives,
    /// e.g. a mini race) is under way: it becomes the run of the next
    /// section if that drives the same kind. Answers whether anything
    /// changed.
    pub fn run_began(&mut self, run: &str, kind: Option<SectionKind>) -> bool {
        if !self.is_open() || self.running.is_some() {
            return false;
        }
        let known = self
            .sections
            .iter()
            .any(|section| section.run.as_deref() == Some(run));
        let Some(current) = self.current else {
            return false;
        };
        if known || kind != Some(self.sections[current].kind) {
            return false;
        }
        self.running = Some(EveningRun {
            section: current,
            run: run.to_owned(),
        });
        true
    }

    /// Notes that the result of run `run` was saved: if it is the run of a
    /// section under way, that section is done with it (replacing a result
    /// it had) and the next section still to drive comes next. Answers the
    /// section.
    pub fn run_saved(&mut self, run: &str) -> Option<usize> {
        let index = self
            .running
            .as_ref()
            .filter(|running| running.run == run)?
            .section;
        self.running = None;
        let section = &mut self.sections[index];
        section.status = SectionStatus::Done;
        section.run = Some(run.to_owned());
        self.current = self.next_pending();
        Some(index)
    }

    /// Notes that run `run` was thrown away with its results: a section it
    /// was under way for or done with is to drive again, one done with
    /// before those after it. Answers whether anything changed.
    pub fn run_forgotten(&mut self, run: &str) -> bool {
        let mut changed = false;
        if self
            .running
            .as_ref()
            .is_some_and(|running| running.run == run)
        {
            self.running = None;
            changed = true;
        }
        let open = self.is_open();
        for (index, section) in self.sections.iter_mut().enumerate() {
            if section.run.as_deref() == Some(run) {
                section.status = SectionStatus::Pending;
                section.run = None;
                changed = true;
                if open && self.current.is_none_or(|current| index < current) {
                    self.current = Some(index);
                }
            }
        }
        changed
    }

    /// Notes that no run is under way any more, e.g. one thrown away
    /// before it saved anything. Answers whether anything changed.
    pub fn run_gone(&mut self) -> bool {
        self.running.take().is_some()
    }

    /// The final race: the last race of the plan not skipped, once done;
    /// of a finished evening the last race done.
    pub fn final_race(&self) -> Option<usize> {
        let races = || {
            self.sections
                .iter()
                .enumerate()
                .filter(|(_, section)| section.kind == SectionKind::Race)
        };
        if self.is_open() {
            races()
                .rev()
                .find(|(_, section)| section.status != SectionStatus::Skipped)
                .filter(|(_, section)| section.status == SectionStatus::Done)
                .map(|(index, _)| index)
        } else {
            races()
                .rev()
                .find(|(_, section)| section.status == SectionStatus::Done)
                .map(|(index, _)| index)
        }
    }

    /// The last race done, final or not.
    pub fn last_race_done(&self) -> Option<usize> {
        self.sections.iter().rposition(|section| {
            section.kind == SectionKind::Race && section.status == SectionStatus::Done
        })
    }

    /// The last qualifying done before section `index`.
    pub fn qualifying_before(&self, index: usize) -> Option<usize> {
        self.sections[..index.min(self.sections.len())]
            .iter()
            .rposition(|section| {
                section.kind == SectionKind::Qualifying && section.status == SectionStatus::Done
            })
    }

    /// The runs whose results count, by section; `None` for sections not
    /// done.
    pub fn runs(&self) -> Vec<Option<&str>> {
        self.sections
            .iter()
            .map(|section| {
                (section.status == SectionStatus::Done)
                    .then_some(section.run.as_deref())
                    .flatten()
            })
            .collect()
    }

    /// The section whose result run `run` is, if any (see [`Self::runs`]).
    pub fn section_of_run(&self, run: &str) -> Option<usize> {
        self.runs().iter().position(|counted| *counted == Some(run))
    }

    pub(crate) fn state_json(&self) -> String {
        serde_json::to_string(&State {
            sections: self.sections.clone(),
            current: self.current,
            running: self.running.clone(),
            series: self.series.clone(),
        })
        .expect("an evening serializes")
    }
}

/// The JSON of column `index` of `row`, whose id is in column 0, read.
/// One that cannot be read is an error, never a default: what a default
/// hid, the next save would write over.
pub(crate) fn json_column<T: DeserializeOwned>(
    row: &rusqlite::Row<'_>,
    index: usize,
) -> rusqlite::Result<T> {
    let text: String = row.get(index)?;
    serde_json::from_str(&text).map_err(|error| {
        let id: i64 = row.get(0).unwrap_or_default();
        let name = row.as_ref().column_name(index).unwrap_or("?").to_owned();
        rusqlite::Error::FromSqlConversionFailure(
            index,
            rusqlite::types::Type::Text,
            format!("row {id}, {name}: {error}").into(),
        )
    })
}

/// The rows of `rows` that can be read; one whose JSON cannot be read is
/// left out of the list and said in the log, at error level.
fn readable<T>(
    what: &str,
    rows: impl Iterator<Item = rusqlite::Result<T>>,
) -> Result<Vec<T>, DbError> {
    let mut read = Vec::new();
    for row in rows {
        match row {
            Ok(row) => read.push(row),
            Err(error @ rusqlite::Error::FromSqlConversionFailure(..)) => {
                tracing::error!("cannot read {what}, left out: {error}");
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(read)
}

/// A template row: id, name, sections as JSON.
fn template_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<EveningTemplate> {
    Ok(EveningTemplate {
        id: row.get(0)?,
        name: row.get(1)?,
        sections: json_column(row, 2)?,
    })
}

/// Evenings with their rounds and series. One of a round is called as the
/// round, whatever it was called before. The date and track are the
/// evening's own or, where it has none, the round's: those of a planned
/// round are kept there only. A track is a profile here or a foreign one,
/// never both. A date nobody planned is the day it began or
/// the round's race was driven, by the computer's time zone.
const SELECT_EVENINGS: &str = "
    SELECT evenings.id,
        coalesce(round.name, evenings.name),
        evenings.started_at, evenings.finished_at, evenings.state,
        coalesce(evenings.date, round.date, date(evenings.started_at, 'localtime'),
            (SELECT CASE WHEN json_valid(document)
                 THEN date(json_extract(document, '$.started_at'), 'localtime') END
             FROM results WHERE results.id = round.race_result)),
        coalesce(evenings.track_id,
            CASE WHEN evenings.foreign_track IS NULL THEN round.track_id END),
        evenings.entrants, evenings.plan, evenings.cancelled,
        round.id, series.id, series.name, series.closed,
        (SELECT count(*) FROM series_rounds AS other
         WHERE other.series_id = round.series_id
             AND (other.date IS NULL, coalesce(other.date, ''), other.id)
                 <= (round.date IS NULL, coalesce(round.date, ''), round.id)),
        round.race_result, series.entrants, series.plan, series.kind,
        foreign_tracks.uuid, foreign_tracks.name
    FROM evenings
    LEFT JOIN series_rounds AS round ON round.id = evenings.round_id
    LEFT JOIN series ON series.id = round.series_id
    LEFT JOIN foreign_tracks ON foreign_tracks.uuid = coalesce(evenings.foreign_track,
        CASE WHEN evenings.track_id IS NULL THEN round.foreign_track END)";

/// The JSON of column `index` of `row`, if it has any.
fn json_if_any<T: DeserializeOwned>(
    row: &rusqlite::Row<'_>,
    index: usize,
) -> rusqlite::Result<Option<T>> {
    match row.get_ref(index)? {
        rusqlite::types::ValueRef::Null => Ok(None),
        _ => json_column(row, index).map(Some),
    }
}

/// An evening of [`SELECT_EVENINGS`]; its entrants may still name somebody
/// deleted since.
fn evening_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Evening> {
    let state: State = json_column(row, 4)?;
    let started_at: Option<String> = row.get(2)?;
    let begun = started_at.is_some();
    let entrants: Option<Vec<EntrantInput>> = json_if_any(row, 7)?;
    let plan: Option<Vec<TemplateSection>> = json_if_any(row, 8)?;
    let round = match row.get(10)? {
        None => None,
        Some(round) => Some(EveningRound {
            round,
            series: row.get(11)?,
            series_name: row.get(12)?,
            kind: SeriesKind::parse(&row.get::<_, String>(18)?),
            closed: row.get(13)?,
            number: row.get(14)?,
            race: row.get(15)?,
        }),
    };
    let day = EveningDay {
        date: row.get(5)?,
        track: row.get(6)?,
        foreign_track: DayTrack::in_row(row, 19)?,
        own_entrants: entrants.is_some(),
        entrants: match entrants {
            Some(own) => own,
            None if begun => Vec::new(),
            None => json_if_any(row, 16)?.unwrap_or_default(),
        },
        own_plan: begun || plan.is_some(),
        plan: match plan {
            _ if begun => (state.sections.iter())
                .map(|section| TemplateSection {
                    kind: section.kind,
                    race_profile: section.race_profile.clone(),
                })
                .collect(),
            Some(own) => own,
            None => json_if_any(row, 17)?.unwrap_or_default(),
        },
        round,
        cancelled: row.get(9)?,
    };
    Ok(Evening {
        id: row.get(0)?,
        name: row.get(1)?,
        started_at,
        finished_at: row.get(3)?,
        sections: state.sections,
        current: state.current,
        running: state.running,
        series: state.series,
        day,
    })
}

impl Database {
    /// The saved templates, by name.
    pub fn evening_templates(&self) -> Result<Vec<EveningTemplate>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT id, name, sections FROM evening_templates ORDER BY name COLLATE NOCASE, id",
        )?;
        readable(
            "an evening template",
            statement.query_map([], template_from_row)?,
        )
    }

    pub fn evening_template(
        &self,
        id: EveningTemplateId,
    ) -> Result<Option<EveningTemplate>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT id, name, sections FROM evening_templates WHERE id = ?1",
                [id.0],
                template_from_row,
            )
            .optional()?)
    }

    pub fn create_evening_template(
        &self,
        input: &EveningTemplateInput,
    ) -> Result<EveningTemplate, EveningError> {
        let input = input.checked()?;
        let json = serde_json::to_string(&input.sections).expect("sections serialize");
        self.conn().execute(
            "INSERT INTO evening_templates (name, sections) VALUES (?1, ?2)",
            params![input.name, json],
        )?;
        Ok(EveningTemplate {
            id: self.conn().last_insert_rowid(),
            name: input.name,
            sections: input.sections,
        })
    }

    /// Changes a template; evenings begun from it stay as they are.
    pub fn update_evening_template(
        &self,
        id: EveningTemplateId,
        input: &EveningTemplateInput,
    ) -> Result<EveningTemplate, EveningError> {
        let input = input.checked()?;
        let json = serde_json::to_string(&input.sections).expect("sections serialize");
        let changed = self.conn().execute(
            "UPDATE evening_templates SET name = ?2, sections = ?3 WHERE id = ?1",
            params![id.0, input.name, json],
        )?;
        if changed == 0 {
            return Err(EveningError::UnknownTemplate);
        }
        Ok(EveningTemplate {
            id: id.0,
            name: input.name,
            sections: input.sections,
        })
    }

    pub fn delete_evening_template(&self, id: EveningTemplateId) -> Result<(), EveningError> {
        let deleted = self
            .conn()
            .execute("DELETE FROM evening_templates WHERE id = ?1", [id.0])?;
        if deleted == 0 {
            return Err(EveningError::UnknownTemplate);
        }
        Ok(())
    }

    /// The evenings of [`SELECT_EVENINGS`] with `rest` after it.
    fn evenings_where(&self, rest: &str) -> Result<Vec<Evening>, DbError> {
        let mut evenings = {
            let mut statement = self.conn().prepare(&format!("{SELECT_EVENINGS} {rest}"))?;
            readable("an evening", statement.query_map([], evening_from_row)?)?
        };
        for evening in &mut evenings {
            self.leave_out_deleted(evening)?;
        }
        Ok(evenings)
    }

    fn leave_out_deleted(&self, evening: &mut Evening) -> Result<(), DbError> {
        let entrants = std::mem::take(&mut evening.day.entrants);
        evening.day.entrants = self.entrants_left(entrants)?;
        Ok(())
    }

    /// Every evening begun, the open one first, then the newest first.
    pub fn evenings(&self) -> Result<Vec<Evening>, DbError> {
        self.evenings_where(
            "WHERE evenings.started_at IS NOT NULL
             ORDER BY evenings.finished_at IS NOT NULL, evenings.started_at DESC,
                 evenings.id DESC",
        )
    }

    /// Every evening, planned ones too: the one under way first, then those
    /// planned by date, the next first and those without a date last, then
    /// those done or cancelled, the newest first.
    pub fn all_evenings(&self) -> Result<Vec<Evening>, DbError> {
        let mut evenings = self.evenings_where("ORDER BY evenings.id")?;
        evenings.sort_by(|a, b| {
            let group = |evening: &Evening| match evening.status() {
                EveningStatus::UnderWay => 0,
                EveningStatus::Planned => 1,
                EveningStatus::Done | EveningStatus::Cancelled => 2,
            };
            group(a).cmp(&group(b)).then_with(|| {
                let (first, second) = (&a.day.date, &b.day.date);
                if group(a) == 2 {
                    second.cmp(first).then(b.id.cmp(&a.id))
                } else {
                    (first.is_none(), first, a.id).cmp(&(second.is_none(), second, b.id))
                }
            })
        });
        Ok(evenings)
    }

    /// Evening `id`, planned or begun.
    pub fn evening(&self, id: EveningId) -> Result<Option<Evening>, DbError> {
        self.one_evening("WHERE evenings.id = ?1", [id.0])
    }

    /// The evening `round` is.
    pub fn evening_of_round(&self, round: RoundId) -> Result<Option<Evening>, DbError> {
        self.one_evening("WHERE evenings.round_id = ?1", [round.0])
    }

    fn one_evening(
        &self,
        rest: &str,
        params: impl rusqlite::Params,
    ) -> Result<Option<Evening>, DbError> {
        let mut evening = self
            .conn()
            .query_row(
                &format!("{SELECT_EVENINGS} {rest}"),
                params,
                evening_from_row,
            )
            .optional()?;
        if let Some(evening) = &mut evening {
            self.leave_out_deleted(evening)?;
        }
        Ok(evening)
    }

    /// The evening still open, if there is one.
    pub fn open_evening(&self) -> Result<Option<Evening>, DbError> {
        self.one_evening(
            "WHERE evenings.started_at IS NOT NULL AND evenings.finished_at IS NULL
             ORDER BY evenings.id DESC LIMIT 1",
            [],
        )
    }

    /// Saves a new evening begun without being planned (its id and day are
    /// set); only while no other is open.
    pub fn create_evening(&self, evening: &mut Evening) -> Result<(), EveningError> {
        evening.name = checked_name(&evening.name)?;
        if evening.sections.is_empty() || evening.sections.len() > MAX_EVENING_SECTIONS {
            return Err(EveningError::InvalidSections);
        }
        if self.open_evening()?.is_some() {
            return Err(EveningError::AlreadyOpen);
        }
        self.conn().execute(
            "INSERT INTO evenings (name, started_at, finished_at, state)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                evening.name,
                evening.started_at,
                evening.finished_at,
                evening.state_json()
            ],
        )?;
        evening.id = self.conn().last_insert_rowid();
        self.read_day(evening)?;
        Ok(())
    }

    /// Reads the day of `evening`, saved, as it is in the database now.
    pub(crate) fn read_day(&self, evening: &mut Evening) -> Result<(), DbError> {
        if let Some(saved) = self.evening(EveningId(evening.id))? {
            evening.day = saved.day;
        }
        Ok(())
    }

    /// Writes where `evening` stands: its sections, runs and end, not its
    /// name nor its day.
    pub fn save_evening(&self, evening: &Evening) -> Result<(), EveningError> {
        let changed = self.conn().execute(
            "UPDATE evenings SET finished_at = ?2, state = ?3 WHERE id = ?1",
            params![evening.id, evening.finished_at, evening.state_json()],
        )?;
        if changed == 0 {
            return Err(EveningError::UnknownEvening);
        }
        Ok(())
    }

    /// The evening whose sections count run `run` now, if any: not one it
    /// is under way for, not one a repeat replaced, not of an evening
    /// deleted.
    pub fn evening_of_run(&self, run: &str) -> Result<Option<RunEvening>, DbError> {
        Ok(self.evenings()?.into_iter().find_map(|evening| {
            evening.section_of_run(run).map(|section| RunEvening {
                id: evening.id,
                name: evening.title(),
                series: evening.day.round.as_ref().map(|round| RunEveningSeries {
                    name: round.series_name.clone(),
                    number: round.number,
                }),
                section,
            })
        }))
    }

    /// The result of the whole of run `run` (not one of its heats), if
    /// one is saved.
    pub fn whole_run_result(&self, run: &str) -> Result<Option<(ResultId, RaceResult)>, DbError> {
        Ok(self
            .run_results(run)?
            .into_iter()
            .rev()
            .find(|saved| saved.result.kind != ResultKind::Heat)
            .map(|saved| (saved.id, saved.result)))
    }

    /// The overview of `evening` as its results stand now.
    pub fn evening_overview(
        &self,
        evening: &Evening,
    ) -> Result<crate::evening_overview::EveningOverview, DbError> {
        let mut results = std::collections::HashMap::new();
        for run in evening.runs().into_iter().flatten() {
            if let Some((id, result)) = self.whole_run_result(run)? {
                results.insert(run.to_owned(), (id.0, result));
            }
        }
        let mut overview = crate::evening_overview::evening_overview(evening, &results);
        for (section, run) in overview.sections.iter_mut().zip(evening.runs()) {
            if let Some(run) = run {
                section.name = self.run_name(run)?;
            }
        }
        Ok(overview)
    }

    /// Assigns the final race of `evening` and the qualifying before it to
    /// the round of a series it is, replacing what it assigned before when a
    /// section was repeated; nothing for an evening of no series, or before
    /// the final race is driven. What it assigned to a round it is no more
    /// is forgotten. `evening` changes as far as it worked, also if the rest
    /// is refused; it is to be saved then.
    pub fn assign_evening_series(&self, evening: &mut Evening) -> Result<(), SeriesError> {
        let own = evening.day.round.as_ref();
        let own = own.map(|own| (SeriesId(own.series), RoundId(own.round)));
        if (evening.series.as_ref()).is_some_and(|held| own.is_none_or(|own| own.1.0 != held.round))
        {
            evening.series = None;
        }
        let (Some((series, round)), Some(final_race)) = (own, evening.final_race()) else {
            return Ok(());
        };
        let race = evening.sections[final_race].run.clone();
        let qualifying = evening
            .qualifying_before(final_race)
            .and_then(|index| evening.sections[index].run.clone());
        let mut held = evening.series.clone().unwrap_or(EveningSeries {
            series: series.0,
            round: round.0,
            race: None,
            qualifying: None,
        });
        if self.replace_in_round(series, round, held.race.as_deref(), race.as_deref())? {
            held.race = race;
            evening.series = Some(held.clone());
            self.read_day(evening)?;
        }
        // Nothing without the race: its result may be saved only later.
        if held.race.is_some()
            && self.replace_in_round(
                series,
                round,
                held.qualifying.as_deref(),
                qualifying.as_deref(),
            )?
        {
            held.qualifying = qualifying;
            evening.series = Some(held);
        }
        Ok(())
    }

    /// Puts the result of run `new` into `round` of `series` in place of
    /// that of run `old`; the old one stays if the new one is refused.
    /// Answers whether there was anything to do and the new one is saved.
    fn replace_in_round(
        &self,
        series: SeriesId,
        round: RoundId,
        old: Option<&str>,
        new: Option<&str>,
    ) -> Result<bool, SeriesError> {
        if old == new {
            return Ok(false);
        }
        let result = |run: Option<&str>| -> Result<Option<ResultId>, DbError> {
            let found = run.map(|run| self.whole_run_result(run)).transpose()?;
            Ok(found.flatten().map(|(id, _)| id))
        };
        let (old, saved) = (result(old)?, result(new)?);
        if new.is_some() && saved.is_none() {
            return Ok(false);
        }
        self.atomically(|_| {
            if let Some(old) = old {
                self.unassign_result(series, old)?;
            }
            if let Some(saved) = saved {
                self.assign_result(series, Some(round), saved)?;
            }
            Ok(true)
        })
    }

    /// Reads again what `evening`, begun, is called, its day and the series
    /// it belongs to, e.g. after the series changed; where it stands stays as
    /// `evening` has it. `false` if it was deleted.
    pub fn refresh_evening(&self, evening: &mut Evening) -> Result<bool, DbError> {
        let Some(saved) = self.evening(EveningId(evening.id))? else {
            return Ok(false);
        };
        evening.name = saved.name;
        evening.day = saved.day;
        Ok(true)
    }

    /// Writes who drives at `evening`, begun: whoever is in the field now.
    pub fn save_evening_entrants(&self, evening: &Evening) -> Result<(), EveningError> {
        let entrants = serde_json::to_string(&evening.day.entrants).expect("entrants serialize");
        self.conn().execute(
            "UPDATE evenings SET entrants = ?2 WHERE id = ?1 AND started_at IS NOT NULL",
            params![evening.id, entrants],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(kind: SectionKind, profile: &str) -> EveningSection {
        EveningSection {
            kind,
            race_profile: profile.to_owned(),
            profile_name: profile.to_uppercase(),
            status: SectionStatus::Pending,
            run: None,
        }
    }

    /// Practice, qualifying, two races.
    fn evening() -> Evening {
        Evening::new(
            "Club night",
            "2026-12-16T18:00:00Z".to_owned(),
            vec![
                section(SectionKind::Practice, "free"),
                section(SectionKind::Qualifying, "quali"),
                section(SectionKind::Race, "sprint"),
                section(SectionKind::Race, "main"),
            ],
        )
    }

    /// Drives the next section with run `run`.
    fn drive(evening: &mut Evening, run: &str) {
        let kind = evening.sections[evening.current.unwrap()].kind;
        assert!(evening.run_began(run, Some(kind)));
        assert!(evening.run_saved(run).is_some());
    }

    #[test]
    fn sections_are_driven_in_order() {
        let mut evening = evening();
        assert_eq!(evening.current, Some(0));
        // A run of another kind, e.g. a mini race, does not count.
        assert!(!evening.run_began("mini", None));
        assert!(!evening.run_began("race", Some(SectionKind::Race)));
        assert!(evening.run_began("p", Some(SectionKind::Practice)));
        assert_eq!(
            evening.running,
            Some(EveningRun {
                section: 0,
                run: "p".to_owned()
            })
        );
        // Under way, another run does not take its place.
        assert!(!evening.run_began("other", Some(SectionKind::Practice)));
        // A result of another run changes nothing.
        assert_eq!(evening.run_saved("other"), None);
        assert_eq!(evening.run_saved("p"), Some(0));
        assert_eq!(evening.sections[0].status, SectionStatus::Done);
        assert_eq!(evening.sections[0].run.as_deref(), Some("p"));
        assert_eq!(evening.current, Some(1));
        assert_eq!(evening.running, None);
        // The run just over is not the next section's.
        assert!(!evening.run_began("p", Some(SectionKind::Qualifying)));
        drive(&mut evening, "q");
        drive(&mut evening, "r1");
        assert_eq!(evening.final_race(), None);
        drive(&mut evening, "r2");
        assert_eq!(evening.current, None);
        assert_eq!(evening.final_race(), Some(3));
        assert_eq!(evening.qualifying_before(3), Some(1));
        assert_eq!(
            evening.runs(),
            [Some("p"), Some("q"), Some("r1"), Some("r2")]
        );
    }

    #[test]
    fn a_run_thrown_away_leaves_its_section_to_drive() {
        let mut evening = evening();
        assert!(evening.run_began("p", Some(SectionKind::Practice)));
        // Discarded before it saved anything.
        assert!(evening.run_gone());
        assert!(!evening.run_gone());
        assert_eq!(evening.current, Some(0));
        assert!(evening.run_began("p2", Some(SectionKind::Practice)));
        assert!(evening.run_forgotten("p2"));
        assert_eq!(evening.running, None);
        drive(&mut evening, "p3");
        drive(&mut evening, "q");
        drive(&mut evening, "r1");
        drive(&mut evening, "r2");
        // A result deleted: the section is to drive again.
        assert!(evening.run_forgotten("r1"));
        assert_eq!(evening.sections[2].status, SectionStatus::Pending);
        assert_eq!(evening.current, Some(2));
    }

    #[test]
    fn a_section_thrown_away_once_done_is_driven_before_those_after_it() {
        let mut evening = evening();
        drive(&mut evening, "p");
        drive(&mut evening, "q");
        assert_eq!(evening.current, Some(2));
        assert!(evening.run_forgotten("q"));
        assert_eq!(evening.sections[1].status, SectionStatus::Pending);
        assert_eq!(evening.current, Some(1));
        drive(&mut evening, "q2");
        assert_eq!(evening.current, Some(2));
        // One before it being repeated stays next.
        evening.repeat(0).unwrap();
        assert!(evening.run_forgotten("q2"));
        assert_eq!(evening.current, Some(0));
        // A later one changes nothing of what is next.
        drive(&mut evening, "p2");
        drive(&mut evening, "q3");
        drive(&mut evening, "r1");
        evening.repeat(0).unwrap();
        assert!(evening.run_forgotten("r1"));
        assert_eq!(evening.current, Some(0));
    }

    #[test]
    fn sections_can_be_skipped() {
        let mut evening = evening();
        evening.skip(0).unwrap();
        assert_eq!(evening.sections[0].status, SectionStatus::Skipped);
        assert_eq!(evening.current, Some(1));
        // A later section, not the next.
        evening.skip(2).unwrap();
        assert_eq!(evening.current, Some(1));
        drive(&mut evening, "q");
        assert_eq!(evening.current, Some(3));
        assert!(matches!(evening.skip(1), Err(EveningError::NotAllowed)));
        assert!(matches!(evening.skip(9), Err(EveningError::UnknownSection)));
        assert!(evening.run_began("r", Some(SectionKind::Race)));
        assert!(matches!(evening.skip(3), Err(EveningError::RunUnderWay)));
        evening.run_saved("r");
        assert_eq!(evening.final_race(), Some(3));
    }

    #[test]
    fn the_final_race_is_the_last_not_skipped() {
        let mut evening = evening();
        drive(&mut evening, "p");
        drive(&mut evening, "q");
        drive(&mut evening, "r1");
        evening.skip(3).unwrap();
        assert_eq!(evening.final_race(), Some(2));
        assert_eq!(evening.current, None);
    }

    #[test]
    fn a_repeated_section_keeps_its_result_until_the_new_one() {
        let mut evening = evening();
        drive(&mut evening, "p");
        drive(&mut evening, "q");
        assert!(matches!(evening.repeat(2), Err(EveningError::NotAllowed)));
        evening.repeat(1).unwrap();
        assert_eq!(evening.current, Some(1));
        assert_eq!(evening.sections[1].run.as_deref(), Some("q"));
        // The old run is not taken again.
        assert!(!evening.run_began("q", Some(SectionKind::Qualifying)));
        assert!(evening.run_began("q2", Some(SectionKind::Qualifying)));
        assert!(matches!(evening.repeat(0), Err(EveningError::RunUnderWay)));
        // Thrown away: the old result still counts.
        assert!(evening.run_forgotten("q2"));
        assert_eq!(evening.sections[1].status, SectionStatus::Done);
        assert_eq!(evening.sections[1].run.as_deref(), Some("q"));
        drive(&mut evening, "q3");
        assert_eq!(evening.sections[1].run.as_deref(), Some("q3"));
        assert_eq!(evening.current, Some(2));
        // Repeating and skipping it again keeps its result.
        evening.repeat(0).unwrap();
        evening.skip(0).unwrap();
        assert_eq!(evening.sections[0].status, SectionStatus::Done);
        assert_eq!(evening.current, Some(2));
        // A skipped section can be driven after all.
        evening.skip(2).unwrap();
        evening.repeat(2).unwrap();
        assert_eq!(evening.sections[2].status, SectionStatus::Pending);
        assert_eq!(evening.current, Some(2));
    }

    #[test]
    fn an_evening_finished_early_keeps_what_was_driven() {
        let mut evening = evening();
        drive(&mut evening, "p");
        drive(&mut evening, "q");
        drive(&mut evening, "r1");
        assert_eq!(evening.final_race(), None);
        evening.finish("2026-12-16T22:00:00Z".to_owned()).unwrap();
        assert!(!evening.is_open());
        assert_eq!(evening.current, None);
        assert_eq!(evening.final_race(), Some(2));
        assert_eq!(evening.last_race_done(), Some(2));
        assert!(matches!(evening.skip(3), Err(EveningError::Finished)));
        assert!(matches!(evening.repeat(2), Err(EveningError::Finished)));
        assert!(!evening.run_began("x", Some(SectionKind::Race)));
    }

    #[test]
    fn not_finished_while_a_run_is_under_way() {
        let mut evening = evening();
        assert!(evening.run_began("p", Some(SectionKind::Practice)));
        assert!(matches!(
            evening.finish("x".to_owned()),
            Err(EveningError::RunUnderWay)
        ));
    }

    fn input(name: &str) -> EveningTemplateInput {
        EveningTemplateInput {
            name: name.to_owned(),
            sections: vec![
                TemplateSection {
                    kind: SectionKind::Qualifying,
                    race_profile: "quali".to_owned(),
                },
                TemplateSection {
                    kind: SectionKind::Race,
                    race_profile: "main".to_owned(),
                },
            ],
        }
    }

    #[test]
    fn templates_are_saved_changed_and_deleted() {
        let db = Database::open_in_memory().unwrap();
        let saved = db.create_evening_template(&input("  Club  ")).unwrap();
        assert_eq!(saved.name, "Club");
        assert_eq!(
            db.evening_templates().unwrap(),
            std::slice::from_ref(&saved)
        );
        let mut changed = input("Cup");
        changed.sections.pop();
        let id = EveningTemplateId(saved.id);
        db.update_evening_template(id, &changed).unwrap();
        let read = db.evening_template(id).unwrap().unwrap();
        assert_eq!(read.name, "Cup");
        assert_eq!(read.sections.len(), 1);
        assert!(matches!(
            db.create_evening_template(&EveningTemplateInput {
                sections: Vec::new(),
                ..input("x")
            }),
            Err(EveningError::InvalidSections)
        ));
        assert!(matches!(
            db.create_evening_template(&input(" ")),
            Err(EveningError::EmptyName)
        ));
        db.delete_evening_template(id).unwrap();
        assert!(matches!(
            db.delete_evening_template(id),
            Err(EveningError::UnknownTemplate)
        ));
    }

    #[test]
    fn evenings_are_kept_until_finished() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.open_evening().unwrap(), None);
        let mut first = evening();
        db.create_evening(&mut first).unwrap();
        assert!(first.id > 0);
        assert!(matches!(
            db.create_evening(&mut evening()),
            Err(EveningError::AlreadyOpen)
        ));
        assert!(first.run_began("p", Some(SectionKind::Practice)));
        db.save_evening(&first).unwrap();
        assert_eq!(db.open_evening().unwrap(), Some(first.clone()));
        first.run_saved("p");
        first.finish("2026-12-17T01:00:00Z".to_owned()).unwrap();
        db.save_evening(&first).unwrap();
        assert_eq!(db.open_evening().unwrap(), None);
        let mut second = evening();
        db.create_evening(&mut second).unwrap();
        let list = db.evenings().unwrap();
        assert_eq!(
            list.iter().map(|e| e.id).collect::<Vec<_>>(),
            [second.id, first.id]
        );
        assert_eq!(
            db.evening(EveningId(first.id)).unwrap(),
            Some(first.clone())
        );
        db.delete_day(EveningId(first.id)).unwrap();
        assert_eq!(db.evening(EveningId(first.id)).unwrap(), None);
    }

    #[test]
    fn an_evening_that_cannot_be_read_is_reported_not_emptied() {
        let db = Database::open_in_memory().unwrap();
        let mut finished = evening();
        db.create_evening(&mut finished).unwrap();
        finished.finish("2026-12-17T01:00:00Z".to_owned()).unwrap();
        db.save_evening(&finished).unwrap();
        let mut open = evening();
        db.create_evening(&mut open).unwrap();
        let broken = r#"{"sections": [{"kind": "rac"#;
        db.conn()
            .execute(
                "UPDATE evenings SET state = ?2 WHERE id = ?1",
                params![open.id, broken],
            )
            .unwrap();
        assert!(db.open_evening().is_err());
        assert!(db.evening(EveningId(open.id)).is_err());
        // Still open: no second one, and nothing written over it.
        assert!(db.create_evening(&mut evening()).is_err());
        let list = db.evenings().unwrap();
        assert_eq!(list.iter().map(|e| e.id).collect::<Vec<_>>(), [finished.id]);
        let kept: String = db
            .conn()
            .query_row(
                "SELECT state FROM evenings WHERE id = ?1",
                [open.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(kept, broken);

        let template = db
            .create_evening_template(&EveningTemplateInput {
                name: "Club night".to_owned(),
                sections: vec![TemplateSection {
                    kind: SectionKind::Race,
                    race_profile: "laps".to_owned(),
                }],
            })
            .unwrap();
        db.conn()
            .execute(
                "UPDATE evening_templates SET sections = 'x' WHERE id = ?1",
                [template.id],
            )
            .unwrap();
        assert!(db.evening_template(EveningTemplateId(template.id)).is_err());
        assert!(db.evening_templates().unwrap().is_empty());
    }

    #[test]
    fn the_final_race_and_its_qualifying_go_to_the_series() {
        use crate::results::tests::sample;
        use crate::series::{PointsScheme, RoundInput, SeriesInput};
        let db = Database::open_in_memory().unwrap();
        let series = SeriesId(
            db.create_series(&SeriesInput {
                name: "Cup".to_owned(),
                scheme: PointsScheme::f1(),
                ..SeriesInput::default()
            })
            .unwrap()
            .id,
        );
        let round = db.add_round(series, &RoundInput::default()).unwrap();
        let save = |run: &str, kind: ResultKind| {
            let mut result = sample();
            result.kind = kind;
            db.save_result(run, &result).unwrap()
        };
        let mut evening = evening();
        db.create_evening(&mut evening).unwrap();
        // It takes the place of the evening planned for the round.
        let id = EveningId(evening.id);
        evening = db.put_in_series(id, series, Some(round)).unwrap();
        drive(&mut evening, "p");
        save("p", ResultKind::Practice);
        drive(&mut evening, "q");
        let q = save("q", ResultKind::Qualifying);
        drive(&mut evening, "r1");
        let r1 = save("r1", ResultKind::Race);
        // Not the final race yet: nothing assigned.
        db.assign_evening_series(&mut evening).unwrap();
        assert_eq!(evening.series, None);
        drive(&mut evening, "r2");
        let r2 = save("r2", ResultKind::Race);
        db.assign_evening_series(&mut evening).unwrap();
        let held = db.series(series).unwrap().unwrap().rounds;
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].race, Some(r2.0));
        assert_eq!(held[0].qualifying, Some(q.0));
        assert!(db.assignments(r1).unwrap().is_empty());
        let day = evening.day.round.clone().unwrap();
        assert_eq!((day.round, day.race), (round.0, Some(r2.0)));
        assert_eq!(db.all_evenings().unwrap().len(), 1);
        // Nothing new: nothing to do.
        let before = evening.clone();
        db.assign_evening_series(&mut evening).unwrap();
        assert_eq!(evening, before);
        // The final repeated: the new race replaces the old in its round.
        evening.repeat(3).unwrap();
        drive(&mut evening, "r3");
        let r3 = save("r3", ResultKind::Race);
        db.assign_evening_series(&mut evening).unwrap();
        let held = db.series(series).unwrap().unwrap().rounds;
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].race, Some(r3.0));
        assert!(db.assignments(r2).unwrap().is_empty());
        assert_eq!(
            evening.series,
            Some(EveningSeries {
                series: series.0,
                round: round.0,
                race: Some("r3".to_owned()),
                qualifying: Some("q".to_owned()),
            })
        );
    }

    #[test]
    fn an_evening_of_no_series_assigns_nothing() {
        let db = Database::open_in_memory().unwrap();
        let mut evening = evening();
        for run in ["p", "q", "r1", "r2"] {
            drive(&mut evening, run);
        }
        db.assign_evening_series(&mut evening).unwrap();
        assert_eq!(evening.series, None);
    }

    #[test]
    fn a_run_belongs_to_the_evening_that_counts_it() {
        let db = Database::open_in_memory().unwrap();
        let mut evening = evening();
        db.create_evening(&mut evening).unwrap();
        drive(&mut evening, "p");
        drive(&mut evening, "q");
        // Under way: not counted yet.
        assert!(evening.run_began("r1", Some(SectionKind::Race)));
        db.save_evening(&evening).unwrap();
        let of = |run: &str| db.evening_of_run(run).unwrap();
        assert_eq!(
            of("q"),
            Some(RunEvening {
                id: evening.id,
                name: "Club night".to_owned(),
                series: None,
                section: 1,
            })
        );
        assert_eq!(of("r1"), None);
        assert_eq!(of("elsewhere"), None);
        // Repeated: the old run counts until the new one is saved.
        evening.run_saved("r1");
        evening.repeat(1).unwrap();
        db.save_evening(&evening).unwrap();
        assert_eq!(of("q").map(|found| found.section), Some(1));
        drive(&mut evening, "q2");
        db.save_evening(&evening).unwrap();
        assert_eq!(of("q"), None);
        assert_eq!(of("q2").map(|found| found.section), Some(1));
        assert_eq!(of("r1").map(|found| found.section), Some(2));
        // Of a finished evening still; of a deleted one no more.
        evening.finish("2026-12-17T01:00:00Z".to_owned()).unwrap();
        db.save_evening(&evening).unwrap();
        assert_eq!(of("p").map(|found| found.id), Some(evening.id));
        db.delete_day(EveningId(evening.id)).unwrap();
        assert_eq!(of("p"), None);
    }

    #[test]
    fn the_overview_reads_the_results_of_the_runs() {
        use crate::results::tests::sample;
        let db = Database::open_in_memory().unwrap();
        let mut evening = evening();
        drive(&mut evening, "p");
        let mut practice = sample();
        practice.kind = ResultKind::Practice;
        let id = db.save_result("p", &practice).unwrap();
        let overview = db.evening_overview(&evening).unwrap();
        assert_eq!(overview.sections[0].result, Some(id.0));
        assert_eq!(overview.sections[0].name, None);
        assert_eq!(overview.rows.len(), 1);
        db.set_run_name("p", Some("Warm-up")).unwrap();
        let overview = db.evening_overview(&evening).unwrap();
        assert_eq!(overview.sections[0].name.as_deref(), Some("Warm-up"));
        assert_eq!(overview.sections[1].name, None);
    }
}
