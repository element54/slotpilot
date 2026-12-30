//! What taking a package over with some choices changes here, worked out
//! without changing anything: for the preview, and again for the import,
//! which does just that ([`super::apply`]).
//!
//! Everything of the package is first said in the UUIDs it has here, then
//! compared with what is here by its versions.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::io;

use super::answered::{Answered, DrivenHere, Names as _, meant};
use super::answers::{
    Conflict, Difference, ItemStatus, KeptReason, PackageChoices, PackageItemKind, PackageNote,
    PackageNoteKind, PackagePreview, PackageTally, PreviewItem, Side,
};
use super::differences::{Called, ResultState, State, renamed};
use super::document::map_ids;
use super::here::{Here, melody_name, photo_name, sha256};
use super::in_heats::{OfRun, settle_run};
use super::matching::{ChoiceError, Matched, Who};
use super::read::{PackageFiles, ReadPackage, ReadPackageError, ResultHead};
use super::{
    CarContent, DayContent, DriverContent, Item, PackageEntrant, PlanSection, ResultContent,
    SeriesContent, SeriesPackage, TeamContent,
};
use crate::cars::CarId;
use crate::data_import::DataImportError;
use crate::db::{Database, DbError};
use crate::drivers::DriverId;
use crate::evening::{Evening, EveningId};
use crate::identity::{self, ChangedWhere, ItemKind, Taken, UuidError, content_hash};
use crate::melodies::Melodies;
use crate::photos::Photos;
use crate::profile_dir::{ProfileDir, ProfileKind, Profiles};
use crate::record::RecordError;
use crate::results::{RaceResult, ResultId, ResultKind, SavedResult};
use crate::roster_file::name_key;
use crate::series::{Series, SeriesId};
use crate::teams::TeamId;
use crate::uuids::Uuid;

mod counted;

use counted::Counted;

/// Why a package was not tried out or taken over; nothing was changed then.
#[derive(Debug)]
pub enum TakeOverError {
    Choice(ChoiceError),
    /// A race day of the series is under way here.
    UnderWay,
    /// Something here or the choices are not as in the preview.
    Outdated,
    /// The file changed since it was checked.
    Read(ReadPackageError),
    Db(DbError),
    Io(io::Error),
    /// What was checked before did not fit after all.
    Record(String),
}

impl fmt::Display for TakeOverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TakeOverError::Choice(error) => write!(f, "{error}"),
            TakeOverError::UnderWay => f.write_str("a race day of the series is under way"),
            TakeOverError::Outdated => f.write_str("something changed since the preview"),
            TakeOverError::Read(error) => write!(f, "{error}"),
            TakeOverError::Db(error) => write!(f, "{error}"),
            TakeOverError::Io(error) => write!(f, "{error}"),
            TakeOverError::Record(what) => f.write_str(what),
        }
    }
}

impl std::error::Error for TakeOverError {}

impl From<ChoiceError> for TakeOverError {
    fn from(error: ChoiceError) -> Self {
        TakeOverError::Choice(error)
    }
}

impl From<ReadPackageError> for TakeOverError {
    fn from(error: ReadPackageError) -> Self {
        TakeOverError::Read(error)
    }
}

impl From<DbError> for TakeOverError {
    fn from(error: DbError) -> Self {
        TakeOverError::Db(error)
    }
}

impl From<rusqlite::Error> for TakeOverError {
    fn from(error: rusqlite::Error) -> Self {
        TakeOverError::Db(error.into())
    }
}

impl From<io::Error> for TakeOverError {
    fn from(error: io::Error) -> Self {
        TakeOverError::Io(error)
    }
}

impl From<UuidError> for TakeOverError {
    fn from(error: UuidError) -> Self {
        match error {
            UuidError::Db(error) => TakeOverError::Db(error),
            other => TakeOverError::Record(other.to_string()),
        }
    }
}

/// Of the copy it is tried out on.
impl From<DataImportError> for TakeOverError {
    fn from(error: DataImportError) -> Self {
        match error {
            DataImportError::Db(error) => TakeOverError::Db(error),
            DataImportError::Io(error) => TakeOverError::Io(error),
            other => TakeOverError::Record(other.to_string()),
        }
    }
}

impl From<RecordError> for TakeOverError {
    fn from(error: RecordError) -> Self {
        match error {
            RecordError::Db(error) => TakeOverError::Db(error),
            RecordError::Io(error) => TakeOverError::Io(error),
            other => TakeOverError::Record(other.to_string()),
        }
    }
}

/// What becomes of one thing of the package.
#[derive(Debug, Clone)]
pub(super) struct Step<T> {
    pub uuid: Uuid,
    /// The one here.
    pub id: Option<i64>,
    pub status: ItemStatus,
    pub reason: Option<KeptReason>,
    pub deleted_at: Option<String>,
    pub conflict: Option<Conflict>,
    pub differences: Vec<Difference>,
    pub taken: bool,
    pub required: bool,
    /// What is written here, named as here; `None`: nothing.
    pub write: Option<T>,
    /// Of a race day how many results deleted there go on counting for it.
    pub still_count: usize,
    /// Of a result: that is what is here, but for whom it names.
    pub ours: bool,
    /// Of a result in heats: its document with what follows from the heats
    /// worked out anew, where that is neither what is here nor theirs.
    pub document: Option<Box<RaceResult>>,
    /// Only that changes here.
    pub only_follows: bool,
    /// What is noted of its versions; `None`: nothing.
    pub settle: Option<Taken>,
    /// The hash of what is here.
    pub now: Option<String>,
    /// When it was changed last here.
    pub changed_at: Option<String>,
}

impl<T> Step<T> {
    fn new(uuid: Uuid, id: Option<i64>, status: ItemStatus) -> Self {
        Step {
            uuid,
            id,
            status,
            reason: None,
            deleted_at: None,
            conflict: None,
            differences: Vec::new(),
            taken: false,
            required: false,
            write: None,
            still_count: 0,
            ours: false,
            document: None,
            only_follows: false,
            settle: None,
            now: None,
            changed_at: None,
        }
    }

    fn kept(mut self, reason: KeptReason) -> Self {
        self.status = ItemStatus::Kept;
        self.reason = Some(reason);
        self
    }

    /// It is made here or takes the place of what is here.
    fn take(&mut self, content: T, settle: Taken) {
        self.taken = true;
        self.write = Some(content);
        self.settle = Some(settle);
    }

    fn count(&self, tally: &mut PackageTally) {
        let counted = match self.status {
            ItemStatus::New | ItemStatus::Deleted if self.taken => &mut tally.new,
            ItemStatus::New | ItemStatus::Deleted => &mut tally.left_out,
            ItemStatus::Updated => &mut tally.updated,
            ItemStatus::Conflict if self.taken => &mut tally.updated,
            ItemStatus::Conflict | ItemStatus::Kept => &mut tally.kept,
            ItemStatus::Unchanged => &mut tally.unchanged,
        };
        *counted += 1;
    }

    fn preview(&self, name: String) -> PreviewItem {
        PreviewItem {
            id: self.id,
            name,
            status: self.status,
            taken: self.taken,
            required: self.required,
            reason: self.reason,
            deleted_at: self.deleted_at.clone(),
            conflict: self.conflict.clone(),
            differences: self.differences.clone(),
            ..PreviewItem::unchanged(self.uuid)
        }
    }
}

/// What becomes of a race profile of the package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ProfileMatch {
    /// It is the one here with this UUID, known already.
    Known(Uuid),
    /// It has the content of the one here with this UUID, and is it from
    /// now on.
    Joined(Uuid),
    /// None here.
    None,
}

/// What a package changes here.
#[derive(Debug)]
pub(super) struct Plan {
    pub who: Matched,
    pub series: Step<SeriesContent>,
    pub days: Vec<Step<DayContent>>,
    pub results: Vec<Step<ResultContent>>,
    /// The results here the package does not have whose standings follow
    /// from heats taken from it.
    pub further_results: Vec<(ResultId, ResultState)>,
    /// Of each result the race day it is of, by its place in the package.
    days_of_results: Vec<Option<usize>>,
    /// The results brought in one by one before that are now the package's.
    pub replaced: HashSet<i64>,
    pub drivers: Vec<Step<DriverContent>>,
    pub cars: Vec<Step<CarContent>>,
    pub teams: Vec<Step<TeamContent>>,
    pub race_profiles: Vec<Step<()>>,
    pub profile_matches: Vec<ProfileMatch>,
    pub notes: Vec<PackageNote>,
    pub preview: PackagePreview,
}

/// The UUIDs of the package that are others here, and what will not be here.
#[derive(Debug, Clone, Default)]
pub(super) struct Names {
    here: HashMap<Uuid, Uuid>,
    gone: HashSet<Uuid>,
}

impl Names {
    /// These, but `who` for whatever has one of the UUIDs `there`.
    fn with(&mut self, there: &[Uuid], who: Uuid) {
        for uuid in there {
            self.here.insert(*uuid, who);
            self.gone.remove(uuid);
        }
    }

    /// The UUID here of what the package calls `uuid`.
    pub fn here(&self, uuid: Uuid) -> Uuid {
        self.here.get(&uuid).copied().unwrap_or(uuid)
    }

    /// As [`here`](Self::here); `None` for what will not be here.
    fn left(&self, uuid: Uuid) -> Option<Uuid> {
        (!self.gone.contains(&uuid)).then(|| self.here(uuid))
    }

    /// Who enters, without whoever will not be here, as
    /// [`Database::entrants_left`] has it for those here.
    fn entrants(&self, entrants: &[PackageEntrant]) -> Vec<PackageEntrant> {
        // Two of the package may be one here, who enters once.
        let mut seen = HashSet::new();
        let mut left = Vec::with_capacity(entrants.len());
        for entrant in entrants {
            let crew = std::iter::once(&entrant.driver).chain(&entrant.co_drivers);
            let crew = crew.filter_map(|driver| self.left(*driver));
            let mut crew = crew
                .filter(|driver| seen.insert(*driver))
                .collect::<Vec<_>>();
            if crew.is_empty() {
                continue;
            }
            left.push(PackageEntrant {
                driver: crew.remove(0),
                co_drivers: crew,
                car: entrant.car.and_then(|car| self.left(car)),
                team: entrant.team.and_then(|team| self.left(team)),
            });
        }
        left
    }

    fn plan(&self, plan: &[PlanSection]) -> Vec<PlanSection> {
        let sections = plan.iter().map(|section| PlanSection {
            kind: section.kind,
            race_profile: section.race_profile.map(|uuid| self.here(uuid)),
        });
        sections.collect()
    }

    fn series(&self, series: &SeriesContent) -> SeriesContent {
        SeriesContent {
            entrants: self.entrants(&series.entrants),
            plan: self.plan(&series.plan),
            ..series.clone()
        }
    }

    fn day(&self, day: &DayContent) -> DayContent {
        let mut day = day.clone();
        day.entrants = day.entrants.map(|entrants| self.entrants(&entrants));
        day.plan = day.plan.map(|plan| self.plan(&plan));
        if let Some(driven) = &mut day.driven {
            for section in &mut driven.sections {
                section.race_profile = section.race_profile.map(|uuid| self.here(uuid));
            }
        }
        day.race = day.race.and_then(|uuid| self.left(uuid));
        day.qualifying = day.qualifying.and_then(|uuid| self.left(uuid));
        day
    }

    fn driver(&self, driver: &DriverContent) -> DriverContent {
        DriverContent {
            preferred_car: driver.preferred_car.and_then(|car| self.left(car)),
            ..driver.clone()
        }
    }

    fn team(&self, team: &TeamContent) -> TeamContent {
        let mut seen = HashSet::new();
        let members = team.members.iter().filter_map(|driver| self.left(*driver));
        TeamContent {
            members: members.filter(|driver| seen.insert(*driver)).collect(),
            ..team.clone()
        }
    }

    /// Deleted since or not, a result goes on naming whoever drove.
    fn result(&self, result: &ResultContent) -> ResultContent {
        let named = |list: &[Option<Uuid>]| {
            let named = list.iter().map(|uuid| uuid.map(|uuid| self.here(uuid)));
            named.collect()
        };
        ResultContent {
            drivers: named(&result.drivers),
            cars: named(&result.cars),
            teams: named(&result.teams),
            ..result.clone()
        }
    }
}

/// Everybody and everything the taken things of a package name, by the
/// UUIDs of the package.
#[derive(Default)]
struct Needed(HashSet<Uuid>);

impl Needed {
    fn entrants(&mut self, entrants: &[PackageEntrant]) {
        for entrant in entrants {
            self.0.insert(entrant.driver);
            self.0.extend(&entrant.co_drivers);
            self.0.extend(entrant.car);
            self.0.extend(entrant.team);
        }
    }

    fn result(&mut self, result: &ResultContent) {
        let named = [&result.drivers, &result.cars, &result.teams];
        self.0.extend(named.into_iter().flatten().flatten());
    }
}

/// How far a race day is: one planned never takes the place of one driven.
fn progress(day: &DayContent) -> u8 {
    match (&day.driven, day.race) {
        (Some(_), _) => 2,
        (None, Some(_)) => 1,
        (None, None) => 0,
    }
}

/// The runs a race day of a package names.
fn runs(day: &DayContent) -> impl Iterator<Item = &String> {
    let driven = day.driven.iter();
    driven.flat_map(|driven| {
        let sections = driven.sections.iter().filter_map(|s| s.run.as_ref());
        let counted = driven.counted.iter();
        sections.chain(counted.flat_map(|c| c.race.iter().chain(&c.qualifying)))
    })
}

/// The race days of a package among those here.
pub(super) struct FoundDays {
    /// The series here, and whether only its runs say so.
    pub series: Option<SeriesId>,
    /// Of each day the evening it is.
    days: Vec<Option<EveningId>>,
}

/// Finds the series of `package` and its days here. By their UUIDs; and as
/// two copies of a data folder made before there were UUIDs each gave the
/// same things others, also by the runs driven, whose ids are random: a
/// series of the same name with one of them is the same.
pub(super) fn find_days(
    db: &Database,
    package: &SeriesPackage,
    evenings: &[Evening],
) -> Result<FoundDays, DbError> {
    fn all<T>(item: &Item<T>) -> Vec<Uuid> {
        let uuids = std::iter::once(&item.uuid).chain(&item.further_uuids);
        uuids.copied().collect()
    }
    let mut by_run: HashMap<&str, &Evening> = HashMap::new();
    for evening in evenings {
        for run in evening.sections.iter().filter_map(|s| s.run.as_deref()) {
            by_run.insert(run, evening);
        }
    }
    // The race of a day may be assigned by hand, without a section.
    let mut assigned: HashMap<String, &Evening> = HashMap::new();
    for evening in evenings {
        let race = evening.day.round.as_ref().and_then(|round| round.race);
        let run = race.map(|id| db.run_of_result(ResultId(id))).transpose()?;
        assigned.extend(run.flatten().map(|run| (run, evening)));
    }
    let results = package.results.iter();
    let run_of: HashMap<Uuid, &String> =
        results.map(|item| (item.uuid, &item.content.run)).collect();
    let driven = |day: &Item<DayContent>| {
        let mut found = runs(&day.content).filter_map(|run| by_run.get(run.as_str()));
        let race = day.content.race.and_then(|race| run_of.get(&race));
        let assigned = race.and_then(|run| assigned.get(*run));
        found.next().or(assigned).copied()
    };

    let mut series = db
        .items_of_uuids::<SeriesId>(&all(&package.series))?
        .first()
        .copied();
    let mut by_runs = false;
    if series.is_none() {
        let name = name_key(&package.series.content.name);
        let rounds = package
            .days
            .iter()
            .filter_map(|day| driven(day)?.day.round.as_ref());
        let same = rounds
            .filter(|round| name_key(&round.series_name) == name)
            .map(|round| SeriesId(round.series));
        series = same.into_iter().next();
        by_runs = series.is_some();
    }

    let mut used = HashSet::new();
    let mut days = vec![None; package.days.len()];
    for (day, found) in package.days.iter().zip(&mut days) {
        let known = db.items_of_uuids::<EveningId>(&all(day))?;
        *found = known.into_iter().find(|id| used.insert(id.0));
    }
    for (day, found) in package.days.iter().zip(&mut days) {
        if found.is_some() {
            continue;
        }
        let same = driven(day).filter(|evening| !used.contains(&evening.id));
        let same = same.or_else(|| {
            let content = &day.content;
            let planned = |evening: &&Evening| {
                let of_series = evening
                    .day
                    .round
                    .as_ref()
                    .map(|round| SeriesId(round.series));
                of_series == series
                    && !evening.has_begun()
                    && !used.contains(&evening.id)
                    && evening.name == content.name
                    && evening.day.date == content.date
            };
            let mut same = evenings.iter().filter(planned);
            match (same.next(), same.next()) {
                (Some(only), None) if by_runs && progress(content) == 0 => Some(only),
                _ => None,
            }
        });
        if let Some(evening) = same {
            used.insert(evening.id);
            *found = Some(EveningId(evening.id));
        }
    }
    Ok(FoundDays { series, days })
}

/// What is looked at to make a [`Plan`].
struct Planner<'a> {
    db: &'a Database,
    files: &'a ProfileDir,
    profiles: &'a Profiles,
    here: Here,
    read: &'a ReadPackage,
    package: &'a SeriesPackage,
    archive: PackageFiles,
    /// The results brought in one by one, by when they began.
    alone: HashMap<String, Vec<i64>>,
    choices: &'a PackageChoices,
    names: Names,
    called: Called,
    /// Whoever of the package was somebody else here.
    answered: Vec<Answered>,
    /// The results driven here of the runs the package or the series has;
    /// only read if anybody was.
    driven_here: Vec<DrivenHere>,
    /// The results deleted here that come back.
    back: HashSet<Uuid>,
    /// The results that never were here, of where the package was written.
    driven_there: HashSet<Uuid>,
}

/// Makes the plan of taking `read` over with `choices`, onto the database
/// `db` with the data folder of `files`. Changes nothing.
pub(super) fn plan(
    db: &Database,
    files: &ProfileDir,
    profiles: &Profiles,
    read: &ReadPackage,
    choices: &PackageChoices,
) -> Result<Plan, TakeOverError> {
    let who = Matched::of(db, &read.package, choices)??;
    let planner = Planner {
        db,
        files,
        profiles,
        here: Here::read(db, profiles)?,
        read,
        package: &read.package,
        archive: read.files()?,
        alone: brought_in_alone(db)?,
        choices,
        names: Names::default(),
        called: Called::default(),
        answered: Vec::new(),
        driven_here: Vec::new(),
        back: HashSet::new(),
        driven_there: HashSet::new(),
    };
    planner.plan(who)
}

fn brought_in_alone(db: &Database) -> Result<HashMap<String, Vec<i64>>, DbError> {
    let mut statement = db.conn().prepare(
        "SELECT id, json_extract(document, '$.started_at') FROM results
         WHERE imported AND import IS NULL AND run LIKE 'import-%' AND json_valid(document)
         ORDER BY id",
    )?;
    let mut rows = statement.query([])?;
    let mut alone: HashMap<String, Vec<i64>> = HashMap::new();
    while let Some(row) = rows.next()? {
        if let Some(began) = row.get::<_, Option<String>>(1)? {
            alone.entry(began).or_default().push(row.get(0)?);
        }
    }
    Ok(alone)
}

impl Planner<'_> {
    fn plan(mut self, who: Matched) -> Result<Plan, TakeOverError> {
        let package = self.package;
        let evenings = self.db.all_evenings()?;
        let found = find_days(self.db, package, &evenings)?;
        let series = found.series.map(|id| self.db.series(id)).transpose()?;
        let series = series.flatten();
        for id in found.days.iter().flatten().map(|id| id.0).chain(
            (series.iter())
                .flat_map(|series| &series.rounds)
                .filter_map(|round| round.evening),
        ) {
            let mut evenings = evenings.iter();
            let evening = evenings.find(|evening| evening.id == id);
            if evening.is_some_and(|evening| evening.is_open() || evening.running.is_some()) {
                return Err(TakeOverError::UnderWay);
            }
        }

        // Who is who, and who will not be here.
        self.name_people::<DriverId, _>(&package.drivers, &who.drivers)?;
        self.name_people::<CarId, _>(&package.cars, &who.cars)?;
        self.name_people::<TeamId, _>(&package.teams, &who.teams)?;
        let (mut race_profiles, profile_matches) = self.race_profiles()?;
        let days_of_results = self.days_of_results();
        let mut results = Vec::with_capacity(package.results.len());
        let mut replaced = HashSet::new();
        let mut similar = 0;
        let mut used = HashSet::new();
        for (index, item) in package.results.iter().enumerate() {
            let is = self.find_result(item, &self.read.heads[index], &mut used)?;
            let mut step = match is {
                FoundResult::Is(id) => {
                    self.learn(item, self.db.uuid(id)?);
                    Step::new(item.uuid, Some(id.0), ItemStatus::Unchanged)
                }
                FoundResult::Replaces(id) => {
                    self.learn(item, self.db.uuid(id)?);
                    replaced.insert(id.0);
                    Step::new(item.uuid, Some(id.0), ItemStatus::Updated)
                }
                FoundResult::None { looks_like } => {
                    self.learn(item, None);
                    similar += usize::from(looks_like);
                    Step::new(item.uuid, None, ItemStatus::New)
                }
            };
            // Deleted from a day that is still here, not with it.
            let day_here = days_of_results[index].is_none_or(|day| found.days[day].is_some());
            if step.id.is_none() && day_here {
                self.deleted(&mut step, ItemKind::Result, item)?;
                if step.status == ItemStatus::Deleted {
                    let back = self.takes_deleted(item.uuid);
                    let to = if back {
                        &mut self.back
                    } else {
                        &mut self.names.gone
                    };
                    to.insert(item.uuid);
                }
            }
            let track = self.read.heads[index].track_uuid;
            if step.status == ItemStatus::New
                && track.is_some_and(|track| package.has_track_of_writer(track))
            {
                self.driven_there.insert(item.uuid);
            }
            results.push(step);
        }
        self.learn_the_rest()?;
        if !self.answered.is_empty() {
            self.driven_here = self.read_driven_here(series.as_ref())?;
        }
        self.call_everything(series.as_ref())?;

        let series_step = self.series(series.as_ref())?;
        let mut days = Vec::with_capacity(package.days.len());
        for (item, id) in package.days.iter().zip(&found.days) {
            days.push(self.day(item, *id, series.as_ref())?);
        }
        for (index, item) in package.results.iter().enumerate() {
            let with_day = days_of_results[index].is_none_or(|day| {
                let day = &days[day];
                day.taken || day.status == ItemStatus::Unchanged || day.still_count > 0
            });
            let step = &mut results[index];
            match step.status {
                ItemStatus::New | ItemStatus::Deleted => {
                    let chosen = step.status == ItemStatus::New || self.takes_deleted(item.uuid);
                    let wanted = days_of_results[index].is_some()
                        || !self.choices.leave_out.contains(&item.uuid);
                    if with_day && chosen && wanted {
                        // One deleted here is taken by choice, not with its day.
                        step.required =
                            step.status == ItemStatus::New && days_of_results[index].is_some();
                        step.take(self.names.result(&item.content), Taken::Theirs);
                    }
                }
                ItemStatus::Updated => {
                    step.take(self.names.result(&item.content), Taken::Theirs);
                }
                _ => {
                    let id = ResultId(step.id.unwrap_or_default());
                    *step = self.result(item, id)?;
                }
            }
        }

        let further_results = self.settle_heats(&mut results)?;

        let mut needed = Needed::default();
        if series_step.write.is_some() {
            needed.entrants(&package.series.content.entrants);
        }
        for (item, _) in written(&package.days, &days) {
            needed.entrants(item.content.entrants.as_deref().unwrap_or_default());
        }
        for (item, _) in written(&package.results, &results) {
            needed.result(&item.content);
        }
        let teams = self.teams(&who.teams, &needed)?;
        for (item, _) in written(&package.teams, &teams) {
            needed.0.extend(&item.content.members);
        }
        let drivers = self.drivers(&who.drivers, &needed)?;
        for (item, _) in written(&package.drivers, &drivers) {
            needed.0.extend(item.content.preferred_car);
        }
        let cars = self.cars(&who.cars, &needed)?;
        for step in &mut race_profiles {
            let new = step.status == ItemStatus::New && !self.leaves_out(step.uuid);
            step.taken = new || step.status == ItemStatus::Deleted && self.takes_deleted(step.uuid);
        }

        let mut notes = Vec::new();
        for (what, count) in [
            (PackageNoteKind::ResultsReplaced, replaced.len()),
            (PackageNoteKind::SimilarResults, similar),
            (
                PackageNoteKind::StillCount,
                days.iter().map(|day| day.still_count).sum(),
            ),
        ] {
            if count > 0 {
                let name = None;
                notes.push(PackageNote { what, name, count });
            }
        }
        let mut plan = Plan {
            who,
            series: series_step,
            days,
            results,
            further_results,
            days_of_results,
            replaced,
            drivers,
            cars,
            teams,
            race_profiles,
            profile_matches,
            notes,
            preview: PackagePreview::empty(package.series.uuid),
        };
        self.preview(&mut plan)?;
        Ok(plan)
    }

    fn leaves_out(&self, uuid: Uuid) -> bool {
        self.choices.leave_out.contains(&uuid)
    }

    fn takes_deleted(&self, uuid: Uuid) -> bool {
        self.choices.take_deleted.contains(&uuid)
    }

    /// Notes that every UUID of `item` is `here`, if there is one.
    fn learn<T>(&mut self, item: &Item<T>, here: Option<Uuid>) {
        let here = here.unwrap_or(item.uuid);
        for uuid in std::iter::once(&item.uuid).chain(&item.further_uuids) {
            self.names.here.insert(*uuid, here);
        }
    }

    /// Makes `step`, of something not here, one deleted here, if it was.
    fn deleted<T, C>(
        &self,
        step: &mut Step<T>,
        kind: ItemKind,
        item: &Item<C>,
    ) -> Result<(), DbError> {
        for uuid in std::iter::once(&item.uuid).chain(&item.further_uuids) {
            if let Some(at) = self.db.deleted_here(kind, *uuid)? {
                step.status = ItemStatus::Deleted;
                step.deleted_at = Some(at);
                break;
            }
        }
        Ok(())
    }

    fn name_people<I: identity::Item, T>(
        &mut self,
        items: &[Item<T>],
        who: &[Who],
    ) -> Result<(), DbError> {
        for (item, who) in items.iter().zip(who) {
            match who.id {
                Some(id) => self.learn(item, self.db.uuid(I::from_number(id))?),
                None => {
                    self.learn(item, Some(who.own));
                    let mut step = Step::<()>::new(item.uuid, None, ItemStatus::New);
                    self.deleted(&mut step, I::KIND, item)?;
                    if step.status == ItemStatus::Deleted && !self.takes_deleted(item.uuid) {
                        self.names.gone.insert(item.uuid);
                    }
                }
            }
            self.answer::<I, _>(item, who)?;
        }
        Ok(())
    }

    /// Notes whom else here the UUIDs of `item`, who is `who`, name or did.
    fn answer<I: identity::Item, T>(&mut self, item: &Item<T>, who: &Who) -> Result<(), DbError> {
        let is = self.names.here(item.uuid);
        let there = std::iter::once(item.uuid).chain(item.further_uuids.iter().copied());
        let there: Vec<Uuid> = there.collect();
        let mut before = Vec::new();
        for uuid in &there {
            let mut holders: Vec<I> = self.db.dropped_from(*uuid, false)?;
            holders.extend(self.db.item_of_uuid::<I>(*uuid)?);
            for holder in holders {
                let own = self.db.uuid(holder)?;
                before.extend(own.filter(|own| *own != is && !before.contains(own)));
            }
        }
        if !before.is_empty() {
            self.answered.push(Answered {
                there,
                is,
                before,
                now: who.chosen && !self.names.gone.contains(&item.uuid),
            });
        }
        Ok(())
    }

    fn read_driven_here(&self, series: Option<&Series>) -> Result<Vec<DrivenHere>, DbError> {
        let mut runs: BTreeSet<String> = BTreeSet::new();
        if let Some(series) = series {
            runs.extend(self.db.series_runs(SeriesId(series.id))?);
        }
        let results = self.package.results.iter();
        runs.extend(results.map(|result| result.content.run.clone()));
        let mut driven = Vec::new();
        for run in runs {
            for mut saved in self.db.run_results(&run)? {
                if saved.imported {
                    continue;
                }
                let mut names = HashSet::new();
                map_ids(&mut saved.result, &mut |named, id| {
                    names.extend(self.here.uuid(named, id));
                    id
                });
                driven.push(DrivenHere {
                    run: run.clone(),
                    result: self.here.about(saved.id).map(|about| about.uuid),
                    names,
                });
            }
        }
        Ok(driven)
    }

    /// How to name what the package has here, where `now` is here: whoever
    /// `now` names stays the same one, so that only what else differs is
    /// compared. And who takes whose place in it after that, as what is not
    /// about somebody who `stays` follows the answer.
    fn named<T: super::answered::Names>(
        &self,
        now: &T,
        there: &T,
        stays: impl Fn(Uuid) -> bool,
    ) -> (Cow<'_, Names>, HashMap<Uuid, Uuid>) {
        let mut names = Cow::Borrowed(&self.names);
        let mut to = HashMap::new();
        if self.answered.is_empty() {
            return (names, to);
        }
        let is = |uuid| self.names.here(uuid);
        for meant in meant(&self.answered, &now.named(), &there.named(), is) {
            names.to_mut().with(&meant.of.there, meant.who);
            if meant.of.now && !stays(meant.who) {
                to.insert(meant.who, meant.of.is);
            }
        }
        (names, to)
    }

    /// `step` of what is `now` here, with others in the place of those `to`
    /// has, whatever else becomes of it. Nobody has to choose for that.
    fn follow<T: State + super::answered::Names>(
        &self,
        mut step: Step<T>,
        now: &T,
        to: &HashMap<Uuid, Uuid>,
    ) -> Step<T> {
        if to.is_empty() {
            return step;
        }
        let written = step.write.take().unwrap_or_else(|| now.clone());
        let written = written.renamed(to);
        if step.status != ItemStatus::Conflict {
            step.differences = now.differences(&written, &self.called);
            step.status = ItemStatus::Updated;
            step.reason = None;
            step.taken = true;
        }
        step.write = Some(written);
        step
    }

    /// Finds whom the package names without having them.
    fn learn_the_rest(&mut self) -> Result<(), DbError> {
        fn rest<I: identity::Item>(
            db: &Database,
            names: &mut Names,
            uuids: impl IntoIterator<Item = Uuid>,
            must_be_here: bool,
        ) -> Result<(), DbError> {
            for uuid in uuids {
                if names.here.contains_key(&uuid) {
                    continue;
                }
                match db.item_of_uuid::<I>(uuid)? {
                    Some(item) => {
                        let own = db.uuid(item)?.unwrap_or(uuid);
                        names.here.insert(uuid, own);
                    }
                    None => {
                        names.here.insert(uuid, uuid);
                        if must_be_here {
                            names.gone.insert(uuid);
                        }
                    }
                }
            }
            Ok(())
        }
        let package = self.package;
        let days = package.days.iter().map(|day| &day.content);
        let entrants = days.clone().flat_map(|day| day.entrants.iter().flatten());
        let entrants = entrants.chain(&package.series.content.entrants);
        let results = package.results.iter().map(|result| &result.content);
        let (db, names) = (self.db, &mut self.names);
        // In a field or a team only who is here; a result names anybody.
        let entering = entrants.clone();
        let entering = entering.flat_map(|e| std::iter::once(&e.driver).chain(&e.co_drivers));
        let members = package.teams.iter().flat_map(|team| &team.content.members);
        rest::<DriverId>(db, names, entering.chain(members).copied(), true)?;
        let preferred = package
            .drivers
            .iter()
            .filter_map(|d| d.content.preferred_car);
        let entering = entrants.clone().filter_map(|entrant| entrant.car);
        rest::<CarId>(db, names, entering.chain(preferred), true)?;
        rest::<TeamId>(db, names, entrants.filter_map(|entrant| entrant.team), true)?;
        for result in results {
            rest::<DriverId>(db, names, result.drivers.iter().copied().flatten(), false)?;
            rest::<CarId>(db, names, result.cars.iter().copied().flatten(), false)?;
            rest::<TeamId>(db, names, result.teams.iter().copied().flatten(), false)?;
        }
        let counting = days.flat_map(|day| day.race.into_iter().chain(day.qualifying));
        rest::<ResultId>(db, names, counting, true)
    }

    /// What everything is called that a difference may name.
    fn call_everything(&mut self, series: Option<&Series>) -> Result<(), DbError> {
        let mut names = HashMap::new();
        let db = self.db;
        for driver in db.drivers()? {
            if let Some(about) = self.here.about(driver.id) {
                names.insert(about.uuid, driver.name.full());
            }
        }
        for car in db.cars()? {
            if let Some(about) = self.here.about(car.id) {
                names.insert(about.uuid, car.name);
            }
        }
        for team in db.teams()? {
            if let Some(about) = self.here.about(team.id) {
                names.insert(about.uuid, team.name);
            }
        }
        for known in db.known_profiles()? {
            names.insert(known.uuid, known.name);
        }
        for track in db.foreign_tracks()? {
            names.insert(track.uuid, track.name);
        }
        for profile in &self.profiles.races {
            names.extend(profile.uuid.map(|uuid| (uuid, profile.name.clone())));
        }
        for profile in &self.profiles.tracks {
            names.extend(profile.uuid.map(|uuid| (uuid, profile.name.clone())));
        }
        for id in series
            .map(|series| db.series_result_ids(series))
            .unwrap_or_default()
        {
            let id = ResultId(id);
            if let (Some(about), Some(saved)) = (self.here.about(id), db.result(id)?) {
                let name = saved.name.unwrap_or(saved.result.race_profile.name);
                names.insert(about.uuid, name);
            }
        }
        // Then whatever only the package has.
        let package = self.package;
        let mut add = |uuid: Uuid, name: String| {
            names.entry(self.names.here(uuid)).or_insert(name);
        };
        for driver in &package.drivers {
            add(driver.uuid, driver.content.name());
        }
        for car in &package.cars {
            add(car.uuid, car.content.name.clone());
        }
        for team in &package.teams {
            add(team.uuid, team.content.name.clone());
        }
        for profile in &package.race_profiles {
            add(profile.uuid, profile.name.clone());
        }
        for track in &package.tracks {
            add(track.uuid, track.name.clone());
        }
        for (result, head) in package.results.iter().zip(&self.read.heads) {
            let name = result.content.name.as_ref().unwrap_or(&head.race_profile);
            add(result.uuid, name.clone());
        }
        self.called = Called(names);
        Ok(())
    }

    /// Compares `item`, which is `there` in the names of here, with what is
    /// here, `id`, which is `now`.
    fn compare<I: identity::Item, C, T: State>(
        &self,
        item: &Item<C>,
        id: I,
        now: &T,
        there: T,
    ) -> Result<Step<T>, TakeOverError> {
        let mut step = Step::new(item.uuid, Some(id.number()), ItemStatus::Unchanged);
        let hash = now.hash();
        step.changed_at = self.db.changed_at(id)?;
        let changed = self
            .db
            .changed_where(id, &hash, &item.versions, &there.hash())?;
        step.now = Some(hash);
        match changed {
            ChangedWhere::Nowhere => step.settle = Some(Taken::Same),
            ChangedWhere::Here => {
                step.differences = now.differences(&there, &self.called);
                step.settle = Some(Taken::Ours);
                step = step.kept(KeptReason::NewerHere);
            }
            ChangedWhere::There => {
                step.differences = now.differences(&there, &self.called);
                step.status = ItemStatus::Updated;
                step.take(there, Taken::Theirs);
            }
            ChangedWhere::Both => {
                // Two made apart complete each other. Later on something
                // missing may have been taken away.
                let (ours, theirs) = match self.db.have_met(id, &item.versions)? {
                    true => (now.clone(), there.clone()),
                    false => (now.completed(&there), there.completed(now)),
                };
                let of_theirs = match theirs == there {
                    true => Taken::Theirs,
                    false => Taken::Ours,
                };
                if ours == theirs {
                    step.differences = now.differences(&there, &self.called);
                    if ours == *now {
                        step.settle = Some(Taken::Ours);
                        return Ok(step.kept(KeptReason::NewerHere));
                    }
                    step.status = ItemStatus::Updated;
                    step.take(theirs, of_theirs);
                    return Ok(step);
                }
                step.status = ItemStatus::Conflict;
                step.differences = ours.differences(&theirs, &self.called);
                let preselected = match (&step.changed_at, &item.changed_at) {
                    (Some(here), Some(there)) if there > here => Side::There,
                    _ => Side::Here,
                };
                let side = self.choices.conflicts.get(&item.uuid).copied();
                let side = side.unwrap_or(preselected);
                step.conflict = Some(Conflict {
                    here_changed_at: step.changed_at.clone(),
                    there_changed_at: item.changed_at.clone(),
                    preselected,
                    side,
                });
                match side {
                    Side::There => step.take(theirs, of_theirs),
                    Side::Here => {
                        step.settle = Some(Taken::Ours);
                        step.write = (ours != *now).then_some(ours);
                    }
                }
            }
        }
        Ok(step)
    }

    fn series(&self, series: Option<&Series>) -> Result<Step<SeriesContent>, TakeOverError> {
        let item = &self.package.series;
        let Some(series) = series else {
            let mut step = Step::new(item.uuid, None, ItemStatus::New);
            step.take(self.names.series(&item.content), Taken::Theirs);
            return Ok(step);
        };
        let now = self.here.series(series);
        let drove = |who| self.driven_here.iter().any(|run| run.names.contains(&who));
        let (names, to) = self.named(&now, &item.content, drove);
        let there = names.series(&item.content);
        let step = self.compare(item, SeriesId(series.id), &now, there)?;
        Ok(self.follow(step, &now, &to))
    }

    fn day(
        &self,
        item: &Item<DayContent>,
        id: Option<EveningId>,
        series: Option<&Series>,
    ) -> Result<Step<DayContent>, TakeOverError> {
        let taken = || self.names.day(&item.content);
        let evening = id.map(|id| self.db.evening(id)).transpose()?.flatten();
        let Some(evening) = evening else {
            let mut step = Step::new(item.uuid, None, ItemStatus::New);
            // With the series, all of it came back or never was here.
            if series.is_some() {
                self.deleted(&mut step, ItemKind::RaceDay, item)?;
            }
            let chosen = match step.status {
                ItemStatus::Deleted => self.takes_deleted(item.uuid),
                _ => !self.leaves_out(item.uuid),
            };
            if chosen {
                step.take(taken(), Taken::Theirs);
            }
            return Ok(step);
        };
        let id = EveningId(evening.id);
        let mut step = Step::new(item.uuid, Some(id.0), ItemStatus::Updated);
        step.changed_at = self.db.changed_at(id)?;
        let of = evening.day.round.as_ref();
        let round = series.and_then(|series| {
            let of = of.filter(|round| round.series == series.id)?;
            series.rounds.iter().find(|round| round.id == of.round)
        });
        let Some(round) = round else {
            // It stayed when its series was deleted.
            if of.is_none() && series.is_none() && item.content.driven.is_some() {
                step.take(taken(), Taken::Theirs);
                return Ok(step);
            }
            return Ok(step.kept(KeptReason::NotInSeries));
        };
        let now = self.here.day(&evening, round, self.db.planned_date(id)?);
        let of_day = |run: &DrivenHere| {
            let counts = [now.race, now.qualifying];
            runs(&now).any(|of| *of == run.run)
                || run.result.is_some() && counts.contains(&run.result)
        };
        let of_day: Vec<_> = self.driven_here.iter().filter(|run| of_day(run)).collect();
        let drove = |who| of_day.iter().any(|run| run.names.contains(&who));
        let (names, to) = self.named(&now, &item.content, drove);
        let theirs = names.day(&item.content);
        let Counted {
            whole,
            there,
            still,
        } = self.counted(id, item, &now, &theirs)?;
        if progress(&whole) == progress(&there) {
            let mut step = self.compare(item, id, &now, there.clone())?;
            let same = whole == there;
            if whole != now && step.conflict.is_some() && !same {
                // Which results count is no question.
                step.differences = whole.differences(&there, &self.called);
                if !step.taken {
                    step.taken = true;
                    step.write = Some(whole);
                }
            } else if whole != now && (same || !step.taken) {
                step.settle = match same {
                    true => Some(Taken::Theirs),
                    false => Some(Taken::Ours),
                };
                step.differences = now.differences(&whole, &self.called);
                step.status = ItemStatus::Updated;
                (step.reason, step.conflict) = (None, None);
                step.taken = true;
                step.write = Some(whole);
            }
            let mut step = self.follow(step, &now, &to);
            step.still_count = still;
            if still > 0 && step.write.is_none() && step.conflict.is_none() {
                step.differences = now.differences(&theirs, &self.called);
                step = step.kept(KeptReason::DeletedThere);
            }
            return Ok(step);
        }
        step.now = Some(content_hash(&now));
        step.differences = now.differences(&there, &self.called);
        step.still_count = still;
        if progress(&now) > progress(&there) {
            step.settle = Some(Taken::Ours);
            step = step.kept(KeptReason::DrivenHere);
        } else {
            step.take(there, Taken::Theirs);
        }
        Ok(self.follow(step, &now, &to))
    }

    /// Of each result the race day it is of.
    fn days_of_results(&self) -> Vec<Option<usize>> {
        let mut by_run = HashMap::new();
        let mut by_uuid = HashMap::new();
        for (index, day) in self.package.days.iter().enumerate() {
            for run in runs(&day.content) {
                by_run.entry(run.as_str()).or_insert(index);
            }
            for uuid in day.content.race.iter().chain(&day.content.qualifying) {
                by_uuid.entry(*uuid).or_insert(index);
            }
        }
        // The heats of a race assigned by hand are of its run.
        for item in &self.package.results {
            if let Some(day) = by_uuid.get(&item.uuid) {
                by_run.entry(item.content.run.as_str()).or_insert(*day);
            }
        }
        let results = self.package.results.iter();
        let day = results.map(|item| by_run.get(item.content.run.as_str()).copied());
        day.collect()
    }

    /// Which result here `item` is.
    fn find_result(
        &mut self,
        item: &Item<ResultContent>,
        head: &ResultHead,
        used: &mut HashSet<i64>,
    ) -> Result<FoundResult, TakeOverError> {
        for uuid in std::iter::once(&item.uuid).chain(&item.further_uuids) {
            if let Some(id) = self.db.item_of_uuid::<ResultId>(*uuid)?
                && used.insert(id.0)
            {
                return Ok(FoundResult::Is(id));
            }
        }
        // As the series: two copies of a data folder of before the UUIDs.
        // The heats of a run are told apart by their number, the groups of
        // a practice by when they began.
        let of_run = self.db.run_results(&item.content.run)?;
        for saved in of_run {
            let result = &saved.result;
            if result.kind == head.kind
                && result.heat.map(|heat| heat.number) == head.heat
                && result.started_at == head.started_at
                && used.insert(saved.id.0)
            {
                return Ok(FoundResult::Is(saved.id));
            }
        }
        // Brought in by hand, as single results were before: under a run of
        // its own, named by the drivers and cars here.
        let alone = self.alone.get(&head.started_at);
        let mut looks_like = false;
        for &id in alone.into_iter().flatten() {
            if used.contains(&id) {
                continue;
            }
            let Some(saved) = self.db.result(ResultId(id))? else {
                continue;
            };
            let heat = saved.result.heat.map(|heat| heat.number);
            if saved.result.kind != head.kind || heat != head.heat {
                continue;
            }
            looks_like = true;
            let there = self.archive.result(item)?;
            if same_run(&saved, &there) && self.db.run_results(&saved.run)?.len() == 1 {
                used.insert(id);
                return Ok(FoundResult::Replaces(saved.id));
            }
        }
        Ok(FoundResult::None { looks_like })
    }

    /// The result `saved` here and `item`, which it is, both in the names of
    /// here, and who takes whose place in them.
    fn both_results(
        &mut self,
        item: &Item<ResultContent>,
        saved: SavedResult,
    ) -> Result<Both<ResultState>, TakeOverError> {
        // Nobody loses a race driven here to somebody else.
        let imported = saved.imported;
        let now = self.here.result(self.profiles, saved);
        let (names, to) = self.named(&now.content, &item.content, |_| !imported);
        let now = ResultState {
            content: now.content,
            document: now.document,
        };
        let mut there = ResultState {
            content: names.result(&item.content),
            document: now.document.clone(),
        };
        if there.content != now.content {
            // Another version may have written the same in other bytes.
            there.document = self.archive.result(item)?;
            there.content.sha256 = sha256(there.document.to_json().as_bytes());
        }
        Ok((now, there, to))
    }

    /// Works out what follows from the heats of the races in heats of which
    /// something is taken, once each result has its step. Answers those here
    /// that are not in the package.
    fn settle_heats(
        &mut self,
        steps: &mut [Step<ResultContent>],
    ) -> Result<Vec<(ResultId, ResultState)>, TakeOverError> {
        let mut runs: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (index, item) in self.package.results.iter().enumerate() {
            if matches!(
                self.read.heads[index].kind,
                ResultKind::Heat | ResultKind::Meeting
            ) {
                runs.entry(&item.content.run).or_default().push(index);
            }
        }
        let mut further = Vec::new();
        for indexes in runs.into_values() {
            further.extend(self.settle_run(&indexes, steps)?);
        }
        Ok(further)
    }

    /// As [`settle_heats`](Self::settle_heats), for the run of the results
    /// `indexes`.
    fn settle_run(
        &mut self,
        indexes: &[usize],
        steps: &mut [Step<ResultContent>],
    ) -> Result<Vec<(ResultId, ResultState)>, TakeOverError> {
        let package = self.package;
        // One not here before is as the package has it.
        let Some(id) = indexes.iter().find_map(|index| steps[*index].id) else {
            return Ok(Vec::new());
        };
        let run = self.db.run_of_result(ResultId(id))?.unwrap_or_default();
        let mut here = self.db.run_results(&run)?;
        let mut results = Vec::with_capacity(indexes.len());
        let mut before = Vec::with_capacity(indexes.len());
        let mut apart = false;
        for &index in indexes {
            let (item, step) = (&package.results[index], &steps[index]);
            let saved = here.iter().position(|saved| Some(saved.id.0) == step.id);
            let of_run = match saved.map(|at| here.remove(at)) {
                Some(saved) => {
                    let (now, mut theirs, to) = self.both_results(item, saved)?;
                    let mut ours = now.clone();
                    apart |= ours.content != theirs.content;
                    ours.content = ours.content.renamed(&to);
                    theirs.content = theirs.content.renamed(&to);
                    before.push(Some(now));
                    OfRun {
                        ours: Some(ours),
                        theirs: Some(theirs),
                        taken: Some(step.write.is_some() && !step.ours),
                    }
                }
                None => {
                    apart = true;
                    before.push(None);
                    OfRun {
                        ours: None,
                        theirs: Some(ResultState {
                            content: self.names.result(&item.content),
                            document: self.archive.result(item)?,
                        }),
                        taken: step.write.is_some().then_some(true),
                    }
                }
            };
            results.push(of_run);
        }
        if !apart {
            return Ok(Vec::new());
        }
        let mut further = Vec::with_capacity(here.len());
        for saved in here {
            further.push(saved.id);
            let packed = self.here.result(self.profiles, saved);
            results.push(OfRun {
                ours: Some(ResultState {
                    content: packed.content,
                    document: packed.document,
                }),
                theirs: None,
                taken: Some(false),
            });
        }

        let mut settled = settle_run(&results);
        let of_further = settled.split_off(indexes.len());
        for ((&index, now), settled) in indexes.iter().zip(before).zip(settled) {
            let Some(settled) = settled else { continue };
            let step = &mut steps[index];
            step.only_follows = step.write.is_none();
            if step.status != ItemStatus::Conflict
                && let Some(now) = now
            {
                step.differences = now.differences(&settled, &self.called);
                step.status = ItemStatus::Updated;
                step.reason = None;
                step.taken = true;
            }
            step.ours = false;
            step.write = Some(settled.content);
            step.document = Some(Box::new(settled.document));
        }
        let further = further.into_iter().zip(of_further);
        Ok(further
            .filter_map(|(id, settled)| Some((id, settled?)))
            .collect())
    }

    /// Compares the result `item` with the one here, `id`.
    fn result(
        &mut self,
        item: &Item<ResultContent>,
        id: ResultId,
    ) -> Result<Step<ResultContent>, TakeOverError> {
        let Some(saved) = self.db.result(id)? else {
            // Nobody can read it here: theirs is no worse.
            let mut step = Step::new(item.uuid, Some(id.0), ItemStatus::Updated);
            step.take(self.names.result(&item.content), Taken::Theirs);
            return Ok(step);
        };
        let (now, there, to) = self.both_results(item, saved)?;
        let step = self.compare(item, id, &now, there)?;
        let mut step = step.map(|state| state.content);
        if to.is_empty() {
            return Ok(step);
        }
        let differences = renamed(&now.content, &to, &self.called);
        step.differences.splice(0..0, differences);
        step.ours = step.write.is_none();
        let written = step.write.take().unwrap_or(now.content);
        step.write = Some(written.renamed(&to));
        if step.status != ItemStatus::Conflict {
            step.status = ItemStatus::Updated;
            step.reason = None;
            step.taken = true;
        }
        Ok(step)
    }

    fn drivers(
        &self,
        who: &[Who],
        needed: &Needed,
    ) -> Result<Vec<Step<DriverContent>>, TakeOverError> {
        let photos = Photos::new(self.files.root());
        let melodies = Melodies::new(self.files.root());
        self.people(&self.package.drivers, who, needed, |id: DriverId, there| {
            let Some(driver) = self.db.driver(id)? else {
                return Ok(None);
            };
            let photo = photos.read(id)?.as_ref().map(photo_name);
            let melody = melodies.read(id)?.as_ref().map(melody_name);
            let now = self.here.driver(&driver, photo, melody);
            let is = self.here.about(id).map(|about| about.uuid);
            let (names, to) = self.named(&now, there, |car| self.drove_with(is, car));
            Ok(Some((now, names.driver(there), to)))
        })
    }

    fn cars(&self, who: &[Who], needed: &Needed) -> Result<Vec<Step<CarContent>>, TakeOverError> {
        let photos = Photos::new(self.files.root()).cars();
        self.people(&self.package.cars, who, needed, |id: CarId, there| {
            let Some(car) = self.db.car(id)? else {
                return Ok(None);
            };
            let photo = photos.read(id)?.as_ref().map(photo_name);
            let now = self.here.car(&car, photo);
            Ok(Some((now, there.clone(), HashMap::new())))
        })
    }

    fn teams(&self, who: &[Who], needed: &Needed) -> Result<Vec<Step<TeamContent>>, TakeOverError> {
        let melodies = Melodies::new(self.files.root()).teams();
        self.people(&self.package.teams, who, needed, |id: TeamId, there| {
            let Some(team) = self.db.team(id)? else {
                return Ok(None);
            };
            let melody = melodies.read(id)?.as_ref().map(melody_name);
            let now = self.here.team(&team, melody);
            let is = self.here.about(id).map(|about| about.uuid);
            let (names, to) = self.named(&now, there, |driver| self.drove_with(is, driver));
            Ok(Some((now, names.team(there), to)))
        })
    }

    /// Whether `one` and `other` are named by one result driven here.
    fn drove_with(&self, one: Option<Uuid>, other: Uuid) -> bool {
        let mut driven = self.driven_here.iter();
        one.is_some_and(|one| {
            driven.any(|run| run.names.contains(&one) && run.names.contains(&other))
        })
    }

    /// What becomes of `items`; `both` answers what is here under an id,
    /// what the package has, in the names of here, and who takes whose place
    /// in it.
    fn people<I: identity::Item, T: Named + State + super::answered::Names>(
        &self,
        items: &[Item<T>],
        who: &[Who],
        needed: &Needed,
        both: impl Fn(I, &T) -> Result<Option<Both<T>>, TakeOverError>,
    ) -> Result<Vec<Step<T>>, TakeOverError> {
        let mut steps = Vec::with_capacity(items.len());
        for (item, who) in items.iter().zip(who) {
            let id = who.id.map(I::from_number);
            let states = id.map(|id| both(id, &item.content)).transpose()?.flatten();
            let required = needed.0.contains(&item.uuid)
                || item
                    .further_uuids
                    .iter()
                    .any(|uuid| needed.0.contains(uuid));
            let mut step = match (id, states) {
                (Some(id), Some((now, there, to))) => {
                    let step = self.compare(item, id, &now, there)?;
                    self.follow(step, &now, &to)
                }
                _ => {
                    let mut step = Step::new(item.uuid, None, ItemStatus::New);
                    self.deleted(&mut step, I::KIND, item)?;
                    let chosen = match step.status {
                        ItemStatus::Deleted => self.takes_deleted(item.uuid),
                        _ => required || !self.leaves_out(item.uuid),
                    };
                    if chosen {
                        step.take(item.content.in_names(&self.names), Taken::Theirs);
                    }
                    step
                }
            };
            step.required = required && step.status != ItemStatus::Deleted;
            steps.push(step);
        }
        Ok(steps)
    }

    /// Which race profiles here those of the package are. Learns their
    /// UUIDs.
    fn race_profiles(&mut self) -> Result<(Vec<Step<()>>, Vec<ProfileMatch>), TakeOverError> {
        let joined = self.db.profile_aliases()?;
        for (theirs, own) in &joined {
            self.names.here.insert(*theirs, *own);
        }
        let known = self.db.known_profiles()?.into_iter();
        let known: HashSet<Uuid> = known
            .filter(|profile| profile.kind == ProfileKind::Race)
            .map(|profile| profile.uuid)
            .collect();
        let mut steps = Vec::new();
        let mut matches = Vec::new();
        for profile in &self.package.race_profiles {
            let mut there = self.archive.race_profile(profile)?;
            let content = there.content();
            let own = joined.get(&profile.uuid).copied().unwrap_or(profile.uuid);
            let mut step = Step::new(profile.uuid, None, ItemStatus::New);
            let mut is = ProfileMatch::None;
            if let Some(here) = self.profiles.race_with_uuid(own) {
                is = ProfileMatch::Known(own);
                step.status = ItemStatus::Unchanged;
                // Its name may have been taken here.
                there.name.clone_from(&here.name);
                if here.content() != there.content() {
                    step = step.kept(KeptReason::OwnProfile);
                }
                step.now = Some(here.content());
            } else if known.contains(&own) {
                step.status = ItemStatus::Deleted;
            } else {
                let mut races = self.profiles.races.iter();
                let same = races.find(|race| race.content() == content);
                if let Some(uuid) = same.and_then(|race| race.uuid) {
                    is = ProfileMatch::Joined(uuid);
                    step.status = ItemStatus::Unchanged;
                    self.names.here.insert(profile.uuid, uuid);
                }
            }
            steps.push(step);
            matches.push(is);
        }
        Ok((steps, matches))
    }

    /// The day of `at` as the computer's time zone has it.
    fn local_date(&self, at: &str) -> Result<Option<String>, DbError> {
        let sql = "SELECT date(?1, 'localtime')";
        Ok(self.db.conn().query_row(sql, [at], |row| row.get(0))?)
    }

    /// Says what `plan` does.
    fn preview(&self, plan: &mut Plan) -> Result<(), TakeOverError> {
        fn tally<T>(steps: &[Step<T>]) -> PackageTally {
            let mut tally = PackageTally::default();
            steps.iter().for_each(|step| step.count(&mut tally));
            tally
        }
        fn all<T, C>(
            items: &[Item<C>],
            steps: &[Step<T>],
            name: impl Fn(&C) -> String,
        ) -> Vec<PreviewItem> {
            let steps = items.iter().zip(steps);
            steps
                .map(|(item, step)| step.preview(name(&item.content)))
                .collect()
        }
        let package = self.package;
        let preview = &mut plan.preview;
        preview.series = plan.series.preview(package.series.content.name.clone());
        for (item, step) in package.days.iter().zip(&plan.days) {
            let day = &item.content;
            let mut shown = step.preview(day.name.clone());
            shown.driven = Some(day.driven.is_some());
            let began = day.driven.as_ref().map(|driven| &driven.started_at);
            let began = began.map(|at| self.local_date(at)).transpose()?.flatten();
            shown.date = began.or_else(|| day.date.clone());
            let track = day.track.and_then(|uuid| self.called.0.get(&uuid));
            shown.track = track.cloned();
            preview.days.push(shown);
        }
        for (index, item) in package.results.iter().enumerate() {
            let head = &self.read.heads[index];
            let name = item.content.name.as_ref().unwrap_or(&head.race_profile);
            let mut shown = plan.results[index].preview(name.clone());
            shown.date = self.local_date(&head.started_at)?;
            shown.track = Some(head.track.clone());
            shown.result_kind = Some(head.kind);
            shown.heat = head.heat;
            let day = plan.days_of_results[index];
            shown.day = day.map(|day| package.days[day].uuid);
            preview.results.push(shown);
        }
        preview.drivers = all(&package.drivers, &plan.drivers, DriverContent::name);
        preview.cars = all(&package.cars, &plan.cars, |car| car.name.clone());
        preview.teams = all(&package.teams, &plan.teams, |team| team.name.clone());
        for (profile, step) in package.race_profiles.iter().zip(&plan.race_profiles) {
            preview
                .race_profiles
                .push(step.preview(profile.name.clone()));
        }
        preview.notes.clone_from(&plan.notes);
        preview.counts = BTreeMap::from([
            (
                PackageItemKind::Series,
                tally(std::slice::from_ref(&plan.series)),
            ),
            (PackageItemKind::Days, tally(&plan.days)),
            (PackageItemKind::Results, tally(&plan.results)),
            (PackageItemKind::Drivers, tally(&plan.drivers)),
            (PackageItemKind::Cars, tally(&plan.cars)),
            (PackageItemKind::Teams, tally(&plan.teams)),
            (PackageItemKind::RaceProfiles, tally(&plan.race_profiles)),
        ]);

        // Whatever is not shown but looked at is part of the state too.
        fn hashes<T>(steps: &[Step<T>]) -> Vec<&Option<String>> {
            steps.iter().map(|step| &step.now).collect()
        }
        let looked_at = [
            hashes(std::slice::from_ref(&plan.series)),
            hashes(&plan.days),
            hashes(&plan.results),
            hashes(&plan.drivers),
            hashes(&plan.cars),
            hashes(&plan.teams),
            hashes(&plan.race_profiles),
        ];
        let choices = self.choices;
        let state = content_hash(&(&*preview, looked_at, choices));
        preview.state = state;
        Ok(())
    }
}

/// What is here, what the package has, and who takes whose place.
type Both<T> = (T, T, HashMap<Uuid, Uuid>);

/// What something is called and is in the names of here.
trait Named {
    fn in_names(&self, names: &Names) -> Self;
}

impl Named for DriverContent {
    fn in_names(&self, names: &Names) -> Self {
        names.driver(self)
    }
}

impl Named for CarContent {
    fn in_names(&self, _: &Names) -> Self {
        self.clone()
    }
}

impl Named for TeamContent {
    fn in_names(&self, names: &Names) -> Self {
        names.team(self)
    }
}

impl<T> Step<T> {
    fn map<U>(self, content: impl FnOnce(T) -> U) -> Step<U> {
        Step {
            uuid: self.uuid,
            id: self.id,
            status: self.status,
            reason: self.reason,
            deleted_at: self.deleted_at,
            conflict: self.conflict,
            differences: self.differences,
            taken: self.taken,
            required: self.required,
            write: self.write.map(content),
            still_count: self.still_count,
            ours: self.ours,
            document: self.document,
            only_follows: self.only_follows,
            settle: self.settle,
            now: self.now,
            changed_at: self.changed_at,
        }
    }
}

/// The items something is written of.
fn written<'a, C, T>(
    items: &'a [Item<C>],
    steps: &'a [Step<T>],
) -> impl Iterator<Item = (&'a Item<C>, &'a Step<T>)> {
    let steps = items.iter().zip(steps);
    steps.filter(|(_, step)| step.write.is_some())
}

enum FoundResult {
    Is(ResultId),
    /// One brought in alone before takes its place.
    Replaces(ResultId),
    None {
        /// One brought in alone is of the same kind and time, but not the
        /// same.
        looks_like: bool,
    },
}

/// Whether `saved`, brought in alone, is `there`: the same but for who and
/// what it names, which bringing it in replaced. Both began and ended in
/// the same second, and have the same times to the thousandth.
fn same_run(saved: &SavedResult, there: &RaceResult) -> bool {
    let timed = |entry: &crate::results::ResultEntry| {
        entry.laps > 0 && (entry.time_s.is_some() || entry.best_lap_s.is_some())
    };
    there.entries.iter().any(timed) && without_names(&saved.result) == without_names(there)
}

fn without_names(result: &RaceResult) -> RaceResult {
    let mut result = result.clone();
    for entry in result.entries.iter_mut().chain(&mut result.standings_after) {
        entry.driver = None;
        entry.drivers.clear();
        entry.driver_changes.clear();
        entry.lap_drivers.clear();
        entry.car = None;
        entry.runs.iter_mut().for_each(|run| run.car = None);
        if let Some(team) = &mut entry.team {
            team.id = None;
        }
    }
    for event in &mut result.events {
        event.driver = None;
        event.by = None;
        event.device = None;
    }
    let penalties = result.penalties.iter_mut().map(|p| &mut p.driver);
    let corrections = result.corrections.iter_mut().map(|c| &mut c.driver);
    penalties
        .chain(corrections)
        .for_each(|driver| *driver = None);
    super::document::map_ids(&mut result, &mut |_, _| 0);
    result.track.id.clear();
    result.track.uuid = None;
    result.track.lanes.clear();
    result.race_profile.id.clear();
    result
}
