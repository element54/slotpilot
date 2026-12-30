//! From the model of a source and a choice to the records of an import:
//! which races and laps are taken, who and what their names become, and the
//! drivers, teams, cars, profiles and points tables made for them.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::Duration;

use rusqlite::params;
use slotpilot_core::{MAX_LANES, RaceMode, TimeEnd};
use slotpilot_import::{
    self as source, Key, LocalDate, LocalDateTime, Model, Role, RunKind, StartIs,
};

use crate::cars::{Car, CarInput};
use crate::db::{Database, DbError};
use crate::drivers::{Driver, DriverId, DriverInput, DriverName};
use crate::profile::{
    ControllerChoice, DEFAULT_START_BUTTON_HOLD, DeviceId, DeviceProfile, Grid, LaneProfile,
    QualifyingSettings, QualifyingStyle, RaceProfile, TrackProfile,
};
use crate::profile_dir::ProfileKind;
use crate::result_import::MAX_RESULT_ENTRIES;
use crate::results::{ResultCar, ResultDriver, ResultKind, ResultTeam};
use crate::roster_file::same_name;
use crate::series::{PointsScheme, SeriesKind, valid_date};
use crate::teams::{Team, TeamId, TeamInput};

use super::convert::{
    EntryRecord, LapRecord, LooseStint, RunRecord, SessionRecord, StintRecord, TrackRef, Who,
};
use super::rebuild::{RoundRecord, SeriesRecord};
use super::undo;
use super::{
    Applied, Choice, ChoiceProblem, DataImportError, ImportFiles, ImportHead, ImportKind, Misfit,
    NameTarget, Report, Status, Target, TrackTarget, json,
};

/// The colours of the lanes of a new track profile, in turn.
const LANE_COLORS: [&str; 8] = [
    "#3b82f6", "#ef4444", "#22c55e", "#eab308", "#a855f7", "#f97316", "#06b6d4", "#ec4899",
];

/// What is proposed for a name of a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameProposal {
    pub target: NameTarget,
    /// It was mapped so by an earlier import, or is there already.
    pub known: bool,
}

/// An import on its way into the database.
pub(super) struct Apply<'a> {
    db: &'a Database,
    model: &'a Model,
    choice: &'a Choice,
    files: ImportFiles<'a>,
    /// Only tried out: no files are written.
    trial: bool,
    /// The number of the import, once it has one.
    import: i64,
    names: HashMap<&'a str, &'a source::Name>,
    drivers: Vec<Driver>,
    teams: Vec<Team>,
    cars: Vec<Car>,
    who: HashMap<String, Who>,
    car_of: HashMap<String, Option<ResultCar>>,
    track_of: HashMap<String, TrackRef>,
    days: (Option<LocalDate>, Option<LocalDate>),
    used_names: BTreeSet<String>,
    report: Report,
    /// The profile files made, to delete them again if the import fails.
    pub made_files: Vec<(ProfileKind, String)>,
}

impl<'a> Apply<'a> {
    pub fn new(
        db: &'a Database,
        model: &'a Model,
        choice: &'a Choice,
        files: ImportFiles<'a>,
        trial: bool,
    ) -> Result<Self, DataImportError> {
        let names: HashMap<_, _> = model.names.iter().map(|n| (n.name.as_str(), n)).collect();
        let name_keys: HashSet<&str> = model.names.iter().map(|n| n.key.as_str()).collect();
        let track_keys: HashSet<&str> = model.tracks.iter().map(|t| t.key.as_str()).collect();
        let known = choice.names.keys().chain(&choice.drivers);
        if !known
            .into_iter()
            .all(|key| name_keys.contains(key.as_str()))
            || !(choice.tracks.keys().chain(choice.records.keys()))
                .all(|key| track_keys.contains(key.as_str()))
        {
            return Err(ChoiceProblem::UnknownKey.into());
        }
        if choice.records.values().any(|&ms| ms == 0) {
            return Err(ChoiceProblem::Records.into());
        }
        Ok(Self {
            db,
            model,
            choice,
            files,
            trial,
            import: 0,
            names,
            drivers: db.drivers()?,
            teams: db.teams()?,
            cars: db.cars()?,
            who: HashMap::new(),
            car_of: HashMap::new(),
            track_of: HashMap::new(),
            days: (day(choice.from.as_deref())?, day(choice.to.as_deref())?),
            used_names: BTreeSet::new(),
            report: Report::default(),
            made_files: Vec::new(),
        })
    }

    pub fn run(
        &mut self,
        head: &ImportHead,
        progress: &dyn Fn(usize, usize),
    ) -> Result<Applied, DataImportError> {
        let laps_before = self.db.laps_in_all()?;
        self.db.conn().execute(
            "INSERT INTO imports (format, made_at, made_by, zone, backup, choice, report)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '{}')",
            params![
                head.format,
                head.made_at,
                head.made_by,
                head.zone,
                head.backup,
                json(self.choice)
            ],
        )?;
        self.import = self.db.conn().last_insert_rowid();
        self.map_tracks()?;
        let races = self.races()?;
        self.laps()?;
        self.listed()?;
        self.templates()?;
        self.points_tables()?;
        if self.takes(ImportKind::Series) {
            self.series(&races)?;
        }
        let rebuilt = self
            .db
            .rebuild(&self.choice.again, &mut self.report, progress)?;
        let mut of_races = BTreeMap::new();
        for race in &races {
            let statuses: Vec<Status> = rebuilt
                .iter()
                .filter(|(key, _)| {
                    key.split_once('/')
                        .is_some_and(|(of, _)| of == race.as_str())
                })
                .map(|(_, status)| *status)
                .collect();
            let status = status_of(&statuses);
            self.report.count(ImportKind::Races, status);
            of_races.insert(race.as_str().to_owned(), status);
        }
        self.report.laps = self.db.laps_in_all()? - laps_before;
        self.report.notes.sort();
        self.remember()?;
        self.db.conn().execute(
            "UPDATE imports SET report = ?2 WHERE id = ?1",
            params![self.import, json(&self.report)],
        )?;
        Ok(Applied {
            import: self.import,
            report: std::mem::take(&mut self.report),
            races: of_races,
            names: std::mem::take(&mut self.used_names),
        })
    }

    fn takes(&self, kind: ImportKind) -> bool {
        self.choice.kinds.contains(&kind)
    }

    fn in_period(&self, day: LocalDate) -> bool {
        self.days.0.is_none_or(|from| day >= from) && self.days.1.is_none_or(|to| day <= to)
    }

    /// Whether a name of the filter is among `names`.
    fn fits_drivers<'n>(&self, names: impl IntoIterator<Item = Option<&'n String>>) -> bool {
        self.choice.drivers.is_empty()
            || names.into_iter().flatten().any(|name| {
                (self.names.get(name.as_str()))
                    .is_some_and(|name| self.choice.drivers.contains(name.key.as_str()))
            })
    }

    /// Keeps that this import brings `content` of an object.
    fn record(&self, kind: &str, key: &str, content: &str) -> Result<(), DbError> {
        self.db
            .conn()
            .prepare_cached(
                "INSERT OR REPLACE INTO import_records (import, kind, key, content)
                 VALUES (?1, ?2, ?3, ?4)",
            )?
            .execute(params![self.import, kind, key, content])?;
        Ok(())
    }

    fn made(&self, kind: &str, key: &str, id: &str, written: String) -> Result<(), DbError> {
        let target = Target {
            id: id.to_owned(),
            records: String::new(),
            written,
        };
        self.db.set_import_target(kind, key, &target)
    }

    /// If an import made the object `id`, this one needs it too.
    fn needs(&self, kind: &str, id: i64) -> Result<(), DbError> {
        let keys = self
            .db
            .conn()
            .prepare_cached("SELECT key FROM import_targets WHERE kind = ?1 AND target = ?2")?
            .query_map(params![kind, id.to_string()], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        keys.iter().try_for_each(|key| self.record(kind, key, ""))
    }

    /// A time of the source in Unix ms, by the time zone of the computer.
    fn utc_ms(&self, local: LocalDateTime) -> Result<i64, DbError> {
        // The C library's rules, through SQLite, as everywhere here.
        let seconds: Option<i64> = self
            .db
            .conn()
            .prepare_cached("SELECT CAST(strftime('%s', ?1, 'utc') AS INTEGER)")?
            .query_row([local.to_string()], |row| row.get(0))?;
        Ok(seconds.unwrap_or_default() * 1_000 + i64::from(local.ms_of_day() % 1_000))
    }

    // Names.

    fn who(&mut self, name: Option<&String>) -> Result<Who, DataImportError> {
        let Some(name) = name.and_then(|name| self.names.get(name.as_str()).copied()) else {
            return Ok(Who::default());
        };
        self.used_names.insert(name.key.as_str().to_owned());
        self.who_is(name, 0)
    }

    fn who_is(&mut self, name: &'a source::Name, depth: usize) -> Result<Who, DataImportError> {
        let key = name.key.as_str();
        if let Some(who) = self.who.get(key) {
            return Ok(who.clone());
        }
        if depth > self.model.names.len() {
            return Err(ChoiceProblem::NameCircle.into());
        }
        let target = match self.choice.names.get(key) {
            Some(target) => target.clone(),
            None => {
                let (drivers, teams) = (&self.drivers, &self.teams);
                self.db
                    .propose_name(name, self.model, drivers, teams)?
                    .target
            }
        };
        let who = match target {
            NameTarget::Driver {} => Who {
                driver: Some(self.new_driver(name)?),
                team: None,
            },
            NameTarget::Team {} => Who {
                driver: None,
                team: Some(self.new_team(name)?),
            },
            NameTarget::SameAs { name: other } => {
                let other = self.model.names.iter().find(|n| n.key.as_str() == other);
                self.who_is(other.ok_or(ChoiceProblem::UnknownKey)?, depth + 1)?
            }
            NameTarget::ExistingDriver { driver } => {
                let known = self.drivers.iter().find(|known| known.id.0 == driver);
                let driver = result_driver(known.ok_or(ChoiceProblem::UnknownDriver)?);
                self.needs("driver", driver.id)?;
                self.report.count(ImportKind::Names, Status::There);
                Who {
                    driver: Some(driver),
                    team: None,
                }
            }
            NameTarget::ExistingTeam { team } => {
                let known = self.teams.iter().find(|known| known.id.0 == team);
                let team = result_team(known.ok_or(ChoiceProblem::UnknownTeam)?);
                self.needs("team", team.id.unwrap_or_default())?;
                self.report.count(ImportKind::Names, Status::There);
                Who {
                    driver: None,
                    team: Some(team),
                }
            }
            NameTarget::LeaveOut {} => Who::default(),
        };
        self.who.insert(key.to_owned(), who.clone());
        Ok(who)
    }

    fn new_driver(&mut self, name: &source::Name) -> Result<ResultDriver, DataImportError> {
        let key = name.key.as_str();
        self.record("driver", key, "")?;
        if let Some(target) = self.db.import_target("driver", key)?
            && let Some(known) = self.drivers.iter().find(|d| d.id.0 == target.number())
        {
            self.report.count(ImportKind::Names, Status::There);
            return Ok(result_driver(known));
        }
        let split = DriverName::split(shown(name));
        let driver = self.db.create_driver(&DriverInput {
            first_name: split.first,
            last_name: split.last,
            short_name: short_name(name),
            spoken_name: name
                .spoken_name
                .clone()
                .filter(|spoken| *spoken != name.name),
            birth_date: None,
            guest: Some(false),
        })?;
        let written = undo::row_hash(self.db, "driver", driver.id.0)?;
        self.made("driver", key, &driver.id.0.to_string(), written)?;
        self.report.count(ImportKind::Names, Status::New);
        let made = result_driver(&driver);
        self.drivers.push(driver);
        Ok(made)
    }

    fn new_team(&mut self, name: &source::Name) -> Result<ResultTeam, DataImportError> {
        let key = name.key.as_str();
        self.record("team", key, "")?;
        if let Some(target) = self.db.import_target("team", key)?
            && let Some(known) = self.teams.iter().find(|t| t.id.0 == target.number())
        {
            self.report.count(ImportKind::Names, Status::There);
            return Ok(result_team(known));
        }
        let team = self.db.create_team(&TeamInput {
            name: shown(name).to_owned(),
            short_name: short_name(name),
            spoken_name: name
                .spoken_name
                .clone()
                .filter(|spoken| *spoken != name.name),
            members: Vec::new(),
        })?;
        let written = undo::row_hash(self.db, "team", team.id.0)?;
        self.made("team", key, &team.id.0.to_string(), written)?;
        self.report.count(ImportKind::Names, Status::New);
        let made = result_team(&team);
        self.teams.push(team);
        Ok(made)
    }

    // Cars.

    fn car(&mut self, name: Option<&String>) -> Result<Option<ResultCar>, DataImportError> {
        let Some(name) = name.filter(|name| !name.trim().is_empty()) else {
            return Ok(None);
        };
        if let Some(car) = self.car_of.get(name) {
            return Ok(car.clone());
        }
        let Some(known) = self.model.cars.iter().find(|car| car.name == *name) else {
            return Ok(None);
        };
        let key = known.key.as_str();
        let made = self
            .db
            .import_target("car", key)?
            .map(|target| target.number());
        let mut same = self.cars.iter().filter(|car| same_name(&car.name, name));
        let there = (self.cars.iter().find(|car| Some(car.id.0) == made))
            .or_else(|| same.next().filter(|_| same.next().is_none()));
        let car = if let Some(car) = there {
            let car = ResultCar {
                id: car.id.0,
                name: car.name.clone(),
            };
            self.needs("car", car.id)?;
            self.report.count(ImportKind::Cars, Status::There);
            Some(car)
        } else if self.takes(ImportKind::Cars) {
            let car = self.db.create_car(&CarInput {
                name: name.clone(),
                maker: None,
                model: None,
                scale: None,
                class: None,
            })?;
            self.record("car", key, "")?;
            let written = undo::row_hash(self.db, "car", car.id.0)?;
            self.made("car", key, &car.id.0.to_string(), written)?;
            self.report.count(ImportKind::Cars, Status::New);
            let made = ResultCar {
                id: car.id.0,
                name: car.name.clone(),
            };
            self.cars.push(car);
            Some(made)
        } else {
            None
        };
        self.car_of.insert(name.clone(), car.clone());
        Ok(car)
    }

    /// The drivers, teams and cars the source lists, also those that drove
    /// in nothing taken, unless only some drivers are wanted.
    fn listed(&mut self) -> Result<(), DataImportError> {
        let model = self.model;
        if self.takes(ImportKind::Names) && self.choice.drivers.is_empty() {
            for name in model.names.iter().filter(|name| name.listed) {
                self.who(Some(&name.name))?;
            }
        }
        if self.takes(ImportKind::Cars) {
            for car in model.cars.iter().filter(|car| car.listed) {
                self.car(Some(&car.name))?;
            }
        }
        Ok(())
    }

    // Tracks.

    fn map_tracks(&mut self) -> Result<(), DataImportError> {
        let profiles = self.files.profiles.load().tracks;
        for track in &self.model.tracks {
            let key = track.key.as_str();
            let target = match self.choice.tracks.get(key) {
                Some(target) => target.clone(),
                None => self.db.propose_track(track, &profiles)?,
            };
            let records_from_ms = self.choice.records.get(key).copied();
            let known = |id: String, name: String| TrackRef {
                id,
                name,
                lap_length_mm: track.lap_length_mm,
                records_from_ms,
            };
            let mapped = match target {
                TrackTarget::Existing { track: id } => {
                    let profile = profiles.iter().find(|profile| profile.id == id);
                    let profile = profile.ok_or(ChoiceProblem::UnknownTrack)?;
                    let made = self.db.import_target("track", key)?;
                    if made.is_some_and(|target| target.id == id) {
                        self.record("track", key, "")?;
                    }
                    if track.races + track.laps > 0 || self.choice.tracks.contains_key(key) {
                        self.report.count(ImportKind::Tracks, Status::There);
                    }
                    known(id, profile.name.clone())
                }
                TrackTarget::New {} if self.takes(ImportKind::Tracks) => {
                    let made = self.db.import_target("track", key)?;
                    let there = made.and_then(|made| profiles.iter().find(|p| p.id == made.id));
                    self.record("track", key, "")?;
                    match there {
                        Some(profile) => {
                            self.report.count(ImportKind::Tracks, Status::There);
                            known(profile.id.clone(), profile.name.clone())
                        }
                        None => {
                            let profile = self.new_track(track)?;
                            known(profile.id, profile.name)
                        }
                    }
                }
                _ if records_from_ms.is_some() => return Err(ChoiceProblem::Records.into()),
                _ => TrackRef::by_name(&track.name, track.lap_length_mm),
            };
            self.track_of.insert(track.name.clone(), mapped);
        }
        Ok(())
    }

    fn new_track(&mut self, track: &source::Track) -> Result<TrackProfile, DataImportError> {
        let lanes = clear_lanes(track).ok_or(ChoiceProblem::TrackNotClear)?;
        let lane = |index: usize| LaneProfile {
            color: LANE_COLORS[index % LANE_COLORS.len()].to_owned(),
            min_lap: Duration::from_millis(track.min_lap_ms.unwrap_or(1_500).into()),
            length_cm: track
                .lap_length_mm
                .map(|length| (length + 5) / 10)
                .filter(|&length| length > 0),
            ..LaneProfile::default()
        };
        let mut profile = TrackProfile {
            id: self.files.profiles.free_id(ProfileKind::Track, &track.name),
            uuid: None,
            name: track.name.clone(),
            grid: Grid::PastLine,
            lanes: (0..lanes).map(lane).collect(),
            // Which pin does what is not certain, and a wrong output can
            // switch a relay: the simulator, until somebody wires it.
            devices: vec![DeviceProfile {
                main: true,
                ..DeviceProfile::new(
                    DeviceId::new("simulator").expect("a device id"),
                    "Simulator",
                    ControllerChoice::default(),
                )
            }],
            buttons: Vec::new(),
            keys: Vec::new(),
            start_button_hold: DEFAULT_START_BUTTON_HOLD,
            sensor_bounce: Default::default(),
            marks_per_lap: None,
        };
        if !self.trial {
            profile = self.files.profiles.create_track(&profile)?;
            self.made_files
                .push((ProfileKind::Track, profile.id.clone()));
        }
        let written = super::hash(&profile.content());
        self.made("track", track.key.as_str(), &profile.id, written)?;
        self.report.count(ImportKind::Tracks, Status::New);
        let wires = track.inputs.len() + track.outputs.len();
        self.report
            .note(Misfit::TrackNotWired, Some(&track.name), wires);
        Ok(profile)
    }

    fn track(&self, name: Option<&String>) -> TrackRef {
        let known = name.and_then(|name| self.track_of.get(name));
        known.cloned().unwrap_or_else(|| {
            TrackRef::by_name(name.map(String::as_str).unwrap_or_default(), None)
        })
    }

    // Races and laps.

    /// Keeps the races chosen, and answers their keys.
    fn races(&mut self) -> Result<Vec<Key>, DataImportError> {
        let mut taken = Vec::new();
        if !self.takes(ImportKind::Races) {
            return Ok(taken);
        }
        let model = self.model;
        for race in &model.races {
            if !self.in_period(race.started_at.date())
                || self.choice.without.contains(race.key.as_str())
                || !self.fits_drivers(race.entries.iter().map(|entry| entry.name.as_ref()))
            {
                continue;
            }
            if race.entries.len() > MAX_RESULT_ENTRIES {
                self.report.note(Misfit::TooManyEntries, None, 1);
                continue;
            }
            let ended_ms = self.utc_ms(race.ended_at)?;
            let start_measured = race.start_is == StartIs::Measured;
            let started_ms = if start_measured {
                self.utc_ms(race.started_at)?.min(ended_ms)
            } else {
                // Worked out from the end: also over a change of the clocks.
                ended_ms - race.ended_at.ms_since(race.started_at).max(0)
            };
            let mut runs: BTreeMap<RunKind, Vec<EntryRecord>> = BTreeMap::new();
            for entry in &race.entries {
                let record = EntryRecord {
                    key: entry.key.as_str().to_owned(),
                    who: self.who(entry.name.as_ref())?,
                    car: self.car(entry.car.as_ref())?,
                    lane: lane(entry.lane),
                    place: entry.place,
                    laps: entry.laps,
                    corrected: entry.corrected_laps,
                    total_ms: entry.total_ms,
                    best_ms: entry.best_ms,
                    heats: None,
                    stint: entry.stint.as_ref().map(|s| self.stint(s)).transpose()?,
                };
                runs.entry(entry.kind).or_default().push(record);
            }
            for (kind, entries) in runs {
                let kind = result_kind(kind);
                let record = RunRecord {
                    kind,
                    track: self.track(race.track.as_ref()),
                    started_ms,
                    start_measured,
                    ended_ms,
                    entries,
                };
                let key = format!("{}/{}", race.key, kind_name(kind));
                self.record("result", &key, &json(&record))?;
            }
            taken.push(race.key.clone());
        }
        Ok(taken)
    }

    fn stint(&self, stint: &source::Stint) -> Result<StintRecord, DbError> {
        let laps = stint.laps.iter().map(|lap| {
            let ended_ms = lap.ended_at.map(|at| self.utc_ms(at)).transpose()?;
            Ok(LapRecord(
                lap.number,
                lap.time_ms,
                lap.total_ms,
                ended_ms,
                lap.place.filter(|&place| place > 0),
            ))
        });
        Ok(StintRecord {
            key: stint.key.as_str().to_owned(),
            laps: laps.collect::<Result<_, DbError>>()?,
        })
    }

    /// Keeps the laps without a result.
    fn laps(&mut self) -> Result<(), DataImportError> {
        if !self.takes(ImportKind::Laps) {
            return Ok(());
        }
        let model = self.model;
        for session in &model.sessions {
            let (Some(kind), Some(started_at)) = (session.kind, session.started_at) else {
                // When and where they were driven, nobody knows, and a day
                // made up would be wrong in every count by day.
                let laps = session.stints.iter().map(|stint| stint.laps.len()).sum();
                self.report.note(Misfit::LapsWithoutSession, None, laps);
                continue;
            };
            if !self.in_period(started_at.date()) {
                continue;
            }
            let mut stints = Vec::new();
            for stint in &session.stints {
                if stint.laps.is_empty() || !self.fits_drivers([stint.name.as_ref()]) {
                    continue;
                }
                stints.push(LooseStint {
                    who: self.who(stint.name.as_ref())?,
                    car: self.car(stint.car.as_ref())?,
                    lane: lane(stint.slot.lane()),
                    stint: self.stint(stint)?,
                });
            }
            if stints.is_empty() {
                continue;
            }
            let record = SessionRecord {
                kind: result_kind(kind),
                track: self.track(session.track.as_ref()),
                started_ms: self.utc_ms(started_at)?,
                stints,
            };
            self.record("session", session.key.as_str(), &json(&record))?;
        }
        Ok(())
    }

    // Templates, points tables and series.

    fn templates(&mut self) -> Result<(), DataImportError> {
        if !self.takes(ImportKind::Templates) {
            return Ok(());
        }
        let model = self.model;
        for template in &model.templates {
            let name = template.name.trim();
            if name.is_empty() {
                self.report.note(Misfit::TemplateWithoutName, None, 1);
                continue;
            }
            let Some(mut profile) = race_profile(template) else {
                self.report.note(Misfit::TemplateEnd, Some(name), 1);
                continue;
            };
            let key = template.key.as_str();
            let made = self.db.import_target("template", key)?;
            let exists = |id: &str| self.files.profiles.exists(ProfileKind::Race, id);
            if let Some(made) = made.filter(|made| exists(&made.id)) {
                self.record("template", key, "")?;
                self.report.count(ImportKind::Templates, Status::There);
                if made.records != template.content.as_str() {
                    self.report.note(Misfit::TemplateDiffers, Some(name), 1);
                }
                continue;
            }
            profile.id = self.files.profiles.free_id(ProfileKind::Race, name);
            // Reading it back checks every rule of the format.
            if RaceProfile::from_json(&profile.id, &profile.to_json()).is_err() {
                self.report.note(Misfit::TemplateEnd, Some(name), 1);
                continue;
            }
            if !self.trial {
                profile = self.files.profiles.create_race(&profile)?;
                self.made_files
                    .push((ProfileKind::Race, profile.id.clone()));
            }
            self.record("template", key, "")?;
            let target = Target {
                id: profile.id.clone(),
                records: template.content.as_str().to_owned(),
                written: super::hash(&profile.content()),
            };
            self.db.set_import_target("template", key, &target)?;
            self.report.count(ImportKind::Templates, Status::New);
            self.report.note(Misfit::TemplateParts, None, 1);
        }
        Ok(())
    }

    fn points_tables(&mut self) -> Result<(), DataImportError> {
        if !self.takes(ImportKind::PointsTables) {
            return Ok(());
        }
        let model = self.model;
        let known = self.db.scheme_templates()?;
        for table in &model.points_tables {
            let Some(scheme) = scheme_of(&table.points).filter(|_| !table.name.trim().is_empty())
            else {
                self.report.note(Misfit::PointsTable, Some(&table.name), 1);
                continue;
            };
            let key = table.key.as_str();
            let made = self.db.import_target("points", key)?;
            let there = known.iter().find(|known| {
                made.as_ref().is_some_and(|made| made.number() == known.id)
                    || (same_name(&known.name, &table.name) && known.scheme == scheme)
            });
            if let Some(there) = there {
                self.needs("points", there.id)?;
                self.report.count(ImportKind::PointsTables, Status::There);
                continue;
            }
            let made = match self.db.create_scheme_template(&table.name, &scheme) {
                Ok(made) => made,
                Err(crate::series::SeriesError::Db(error)) => return Err(error.into()),
                Err(_) => {
                    self.report.note(Misfit::PointsTable, Some(&table.name), 1);
                    continue;
                }
            };
            self.record("points", key, "")?;
            let written = undo::row_hash(self.db, "points", made.id)?;
            self.made("points", key, &made.id.to_string(), written)?;
            self.report.count(ImportKind::PointsTables, Status::New);
        }
        Ok(())
    }

    /// Keeps the race days whose standings a series here gives exactly as
    /// the source has them: each as the overall result of its heats in a
    /// round of its own.
    fn series(&mut self, races: &[Key]) -> Result<(), DataImportError> {
        let model = self.model;
        let taken: HashSet<&Key> = races.iter().collect();
        let of_key: HashMap<&Key, &source::Race> =
            model.races.iter().map(|race| (&race.key, race)).collect();
        for group in &model.groups {
            let name = group.name.trim();
            let mut days = Vec::new();
            for day in &group.days {
                let heats: Vec<&source::Race> = day
                    .heats
                    .iter()
                    .filter_map(|heat| heat.race.as_ref())
                    .filter(|key| taken.contains(key))
                    .filter_map(|key| of_key.get(key).copied())
                    .collect();
                if day.standings.is_empty() || heats.is_empty() || name.is_empty() {
                    self.report.note(Misfit::DayEmpty, Some(name), 1);
                } else {
                    days.push((day, heats));
                }
            }
            // The points table that gives the points of most of its days.
            let schemes: Vec<PointsScheme> = model
                .points_tables
                .iter()
                .filter_map(|table| scheme_of(&table.points))
                .map(|scheme| PointsScheme {
                    // Of a day's standings only the places count.
                    fastest_lap: 0,
                    pole: 0,
                    ..scheme
                })
                .collect();
            let fitting = |scheme: &PointsScheme| {
                days.iter()
                    .filter(|(day, _)| gives_points(scheme, &day.standings))
                    .count()
            };
            let mut best: Option<(usize, &PointsScheme)> = None;
            for scheme in &schemes {
                let fits = fitting(scheme);
                // Of tables that fit as well the first, by their points, so
                // the order in the source does not matter.
                let better = best.is_none_or(|(most, held)| {
                    fits > most || fits == most && scheme.points < held.points
                });
                if fits > 0 && better {
                    best = Some((fits, scheme));
                }
            }
            let Some((_, scheme)) = best else {
                self.report.note(Misfit::DayPoints, Some(name), days.len());
                continue;
            };
            let mut kind = None;
            for (day, heats) in &days {
                if !gives_points(scheme, &day.standings) {
                    self.report.note(Misfit::DayPoints, Some(name), 1);
                    continue;
                }
                let mut entries = Vec::new();
                for standing in &day.standings {
                    let who = self.who(Some(&standing.name))?;
                    entries.push(self.standing(who, standing, day));
                }
                let own = kind_of(&entries).filter(|own| *own == *kind.get_or_insert(*own));
                if own.is_none() {
                    self.report.note(Misfit::DayEntrants, Some(name), 1);
                    continue;
                }
                self.race_day(group, day, heats, entries)?;
            }
            if let Some(kind) = kind {
                let record = SeriesRecord {
                    name: name.chars().take(crate::MAX_SERIES_NAME_CHARS).collect(),
                    kind,
                    scheme: scheme.clone(),
                };
                self.record("series", group.key.as_str(), &json(&record))?;
            }
        }
        Ok(())
    }

    fn standing(&self, who: Who, standing: &source::Standing, day: &source::Day) -> EntryRecord {
        let driven = day.heats.iter().flat_map(|heat| &heat.entries);
        let heats = driven.filter(|entry| {
            entry.result.is_some() && entry.name.as_deref() == Some(standing.name.as_str())
        });
        let best = (heats.clone())
            .filter_map(|entry| entry.result?.best_ms)
            .min();
        let key = self.names.get(standing.name.as_str()).map(|name| &name.key);
        EntryRecord {
            key: key.map(Key::to_string).unwrap_or_default(),
            who,
            car: None,
            lane: None,
            place: standing.place,
            laps: standing.laps,
            corrected: None,
            total_ms: standing.total_ms,
            best_ms: best,
            heats: Some(heats.count()),
            stint: None,
        }
    }

    fn race_day(
        &mut self,
        group: &source::Group,
        day: &source::Day,
        heats: &[&source::Race],
        entries: Vec<EntryRecord>,
    ) -> Result<(), DataImportError> {
        let mut started_ms = i64::MAX;
        let mut ended_ms = i64::MIN;
        for heat in heats {
            let end = self.utc_ms(heat.ended_at)?;
            ended_ms = ended_ms.max(end);
            started_ms = started_ms.min(end - heat.ended_at.ms_since(heat.started_at).max(0));
        }
        let first = heats.first().and_then(|heat| heat.track.as_ref());
        let one = heats.iter().all(|heat| heat.track.as_ref() == first);
        let mut track = self.track(first.filter(|_| one));
        // The heats have the laps.
        track.records_from_ms = None;
        let round = RoundRecord {
            series: group.key.as_str().to_owned(),
            date: day.date.to_string(),
            track: track.is_known().then(|| track.id.clone()),
        };
        let record = RunRecord {
            kind: ResultKind::Meeting,
            track,
            started_ms,
            start_measured: false,
            ended_ms,
            entries,
        };
        self.record("result", &format!("{}/day", day.key), &json(&record))?;
        self.record("round", day.key.as_str(), &json(&round))?;
        Ok(())
    }

    /// Keeps what names and tracks were mapped to, to propose it again.
    fn remember(&self) -> Result<(), DbError> {
        let mut statement = self.db.conn().prepare_cached(
            "INSERT OR REPLACE INTO import_mappings (kind, key, mapping) VALUES (?1, ?2, ?3)",
        )?;
        for (key, target) in &self.choice.names {
            statement.execute(["name", key, &json(target)])?;
        }
        for (key, target) in &self.choice.tracks {
            statement.execute(["track", key, &json(target)])?;
        }
        Ok(())
    }
}

/// The day `text` names.
fn day(text: Option<&str>) -> Result<Option<LocalDate>, ChoiceProblem> {
    let Some(text) = text else { return Ok(None) };
    let part = |range: std::ops::Range<usize>| text.get(range)?.parse::<u8>().ok();
    let date = || LocalDate::new(text.get(0..4)?.parse().ok()?, part(5..7)?, part(8..10)?);
    if !valid_date(text) {
        return Err(ChoiceProblem::NoDay);
    }
    date().map(Some).ok_or(ChoiceProblem::NoDay)
}

/// What became of a race with these of its results.
fn status_of(results: &[Status]) -> Status {
    let any = |status| results.contains(&status);
    let all = |status| results.iter().all(|&own| own == status);
    if all(Status::New) {
        Status::New
    } else if any(Status::New) || any(Status::Completed) {
        Status::Completed
    } else if any(Status::Changed) {
        Status::Changed
    } else if all(Status::Deleted) {
        Status::Deleted
    } else {
        Status::There
    }
}

fn result_kind(kind: RunKind) -> ResultKind {
    match kind {
        RunKind::Practice => ResultKind::Practice,
        RunKind::Qualifying => ResultKind::Qualifying,
        RunKind::Race => ResultKind::Race,
    }
}

fn kind_name(kind: ResultKind) -> &'static str {
    match kind {
        ResultKind::Practice => "practice",
        ResultKind::Qualifying => "qualifying",
        _ => "race",
    }
}

/// A lane a result can have.
fn lane(lane: Option<u32>) -> Option<u32> {
    lane.filter(|&lane| (1..=MAX_LANES as u32).contains(&lane))
}

/// The name a driver or team gets.
fn shown(name: &source::Name) -> &str {
    let full = name.full_name.as_deref().map(str::trim);
    full.filter(|full| !full.is_empty()).unwrap_or(&name.name)
}

/// Exactly 3 characters: the source's, else the first of the name.
fn short_name(name: &source::Name) -> String {
    let given = name.short_name.as_deref().unwrap_or_default().trim();
    if given.chars().count() == 3 && !given.contains(char::is_whitespace) {
        return given.to_uppercase();
    }
    let letters = shown(name).chars().filter(|c| c.is_alphanumeric());
    let mut short: String = letters.take(3).collect();
    while short.chars().count() < 3 {
        short.push('X');
    }
    short.to_uppercase()
}

pub(super) fn result_driver(driver: &Driver) -> ResultDriver {
    ResultDriver {
        id: driver.id.0,
        name: driver.name.full(),
        short_name: driver.short_name.clone(),
        birth_year: None,
    }
}

fn result_team(team: &Team) -> ResultTeam {
    ResultTeam {
        id: Some(team.id.0),
        name: team.name.clone(),
        short_name: team.short_name.clone(),
    }
}

/// How many lanes a new track profile of `track` gets, if that is clear:
/// not for a digital track, whose number is of cars.
fn clear_lanes(track: &source::Track) -> Option<usize> {
    let lanes = track.lanes? as usize;
    (track.kind == Some(source::TrackKind::Analog)
        && (1..=MAX_LANES).contains(&lanes)
        && !track.name.trim().is_empty())
    .then_some(lanes)
}

/// The race profile a template makes; `None` if it does not end by either
/// laps or time.
fn race_profile(template: &source::Template) -> Option<RaceProfile> {
    let mode = match (template.end.laps, template.end.time_ms) {
        (Some(laps), None) if laps > 0 => RaceMode::Laps(laps as usize),
        (None, Some(ms)) if ms > 0 => RaceMode::Time(Duration::from_millis(ms.into())),
        _ => return None,
    };
    let mut profile = RaceProfile::from_json(
        "import",
        r#"{"format": "slotpilot.race", "version": 1, "name": "Import",
            "mode": {"kind": "laps", "laps": 1}, "finish": "each_driver",
            "pause": {"running_lap": "continue", "race_clock": "stops"}}"#,
    )
    .ok()?;
    template.name.trim().clone_into(&mut profile.name);
    profile.rules.mode = mode;
    profile.rules.time_end = if template.part_laps {
        TimeEnd::MetreLap
    } else {
        TimeEnd::FinishLap
    };
    if let Some(qualifying) = &template.qualifying {
        profile.qualifying = QualifyingSettings {
            length: slotpilot_core::QualifyingLength::Laps(qualifying.laps as usize),
            style: match qualifying.lane {
                Some(lane) if lane > 0 => QualifyingStyle::OneAtATime {
                    lane: lane as usize - 1,
                },
                _ => QualifyingStyle::Simultaneous,
            },
        };
    }
    Some(profile)
}

/// The points scheme a table makes; `None` if it does not fit.
fn scheme_of(points: &source::Points) -> Option<PointsScheme> {
    let places = points.places.iter().map(|&points| u32::try_from(points));
    Some(PointsScheme {
        points: places.collect::<Result<_, _>>().ok()?,
        linear: false,
        fastest_lap: u32::try_from(points.fastest_lap).ok()?,
        pole: u32::try_from(points.pole).ok()?,
        participation: 0,
    })
    .filter(|scheme| !scheme.points.is_empty())
}

/// Whether `scheme` gives everybody in `standings` the points they have
/// there, every place taken once.
fn gives_points(scheme: &PointsScheme, standings: &[source::Standing]) -> bool {
    let mut places: Vec<(u32, i32)> = standings
        .iter()
        .filter_map(|standing| Some((standing.place?, standing.points)))
        .collect();
    places.sort_unstable();
    places.len() == standings.len()
        && places.iter().enumerate().all(|(index, &(place, points))| {
            let given = scheme.points.get(index).copied().unwrap_or(0);
            place as usize == index + 1 && i64::from(points) == i64::from(given)
        })
}

/// Whether drivers or teams drove; `None` for both, or if somebody is not
/// known.
fn kind_of(entries: &[EntryRecord]) -> Option<SeriesKind> {
    if entries.iter().all(|entry| entry.who.driver.is_some()) {
        Some(SeriesKind::Drivers)
    } else if entries.iter().all(|entry| entry.who.team.is_some()) {
        Some(SeriesKind::Teams)
    } else {
        None
    }
}

impl Database {
    /// What a name of a source may become: what an import before made of
    /// it or mapped it to, whoever has the same name here, or what its
    /// suggestion says.
    pub fn propose_name(
        &self,
        name: &source::Name,
        model: &Model,
        drivers: &[Driver],
        teams: &[Team],
    ) -> Result<NameProposal, DbError> {
        let key = name.key.as_str();
        let driver = |id: i64| drivers.iter().any(|driver| driver.id == DriverId(id));
        let team = |id: i64| teams.iter().any(|team| team.id == TeamId(id));
        let known = |target| {
            Ok(NameProposal {
                target,
                known: true,
            })
        };
        let mapped: Option<NameTarget> = self.import_mapping("name", key)?;
        match mapped {
            Some(NameTarget::ExistingDriver { driver: id }) if !driver(id) => {}
            Some(NameTarget::ExistingTeam { team: id }) if !team(id) => {}
            // The other name is not in this source: what became of it.
            Some(NameTarget::SameAs { name: other })
                if !model.names.iter().any(|own| own.key.as_str() == other) =>
            {
                let made = |kind| self.import_target(kind, &other);
                if let Some(made) = made("driver")?.filter(|made| driver(made.number())) {
                    return known(NameTarget::ExistingDriver {
                        driver: made.number(),
                    });
                }
                if let Some(made) = made("team")?.filter(|made| team(made.number())) {
                    return known(NameTarget::ExistingTeam {
                        team: made.number(),
                    });
                }
            }
            Some(target) => return known(target),
            None => {}
        }
        if self
            .import_target("driver", key)?
            .is_some_and(|made| driver(made.number()))
        {
            return known(NameTarget::Driver {});
        }
        if self
            .import_target("team", key)?
            .is_some_and(|made| team(made.number()))
        {
            return known(NameTarget::Team {});
        }
        let mut same = drivers
            .iter()
            .filter(|driver| same_name(&driver.name.full(), shown(name)));
        if let (Some(driver), None) = (same.next(), same.next()) {
            return known(NameTarget::ExistingDriver {
                driver: driver.id.0,
            });
        }
        let mut same = teams
            .iter()
            .filter(|team| same_name(&team.name, shown(name)));
        if let (Some(team), None) = (same.next(), same.next()) {
            return known(NameTarget::ExistingTeam { team: team.id.0 });
        }
        Ok(NameProposal {
            target: match name.suggestion.role {
                Role::Driver => NameTarget::Driver {},
                Role::Team => NameTarget::Team {},
                Role::LeaveOut => NameTarget::LeaveOut {},
            },
            known: false,
        })
    }

    /// What a track of a source may become: what an import before made of
    /// it or mapped it to, the track profile of its name, a new one if it
    /// was driven on and enough is known of it, or only its name.
    pub fn propose_track(
        &self,
        track: &source::Track,
        profiles: &[TrackProfile],
    ) -> Result<TrackTarget, DbError> {
        let key = track.key.as_str();
        let there = |id: &str| profiles.iter().any(|profile| profile.id == id);
        if let Some(made) = self.import_target("track", key)?
            && there(&made.id)
        {
            return Ok(TrackTarget::Existing { track: made.id });
        }
        match self.import_mapping("track", key)? {
            Some(TrackTarget::Existing { track }) if !there(&track) => {}
            Some(TrackTarget::New {}) if clear_lanes(track).is_none() => {}
            Some(target) => return Ok(target),
            None => {}
        }
        let mut same = profiles
            .iter()
            .filter(|profile| same_name(&profile.name, &track.name));
        if let (Some(profile), None) = (same.next(), same.next()) {
            return Ok(TrackTarget::Existing {
                track: profile.id.clone(),
            });
        }
        if track.races + track.laps > 0 && clear_lanes(track).is_some() {
            return Ok(TrackTarget::New {});
        }
        Ok(TrackTarget::NameOnly {})
    }

    fn import_mapping<T: serde::de::DeserializeOwned>(
        &self,
        kind: &str,
        key: &str,
    ) -> Result<Option<T>, DbError> {
        use rusqlite::OptionalExtension;
        let mapping: Option<String> = self
            .conn()
            .prepare_cached("SELECT mapping FROM import_mappings WHERE kind = ?1 AND key = ?2")?
            .query_row([kind, key], |row| row.get(0))
            .optional()?;
        Ok(mapping.and_then(|json| serde_json::from_str(&json).ok()))
    }
}

/// Whether a new track profile can be made of `track`.
pub fn track_is_clear(track: &source::Track) -> bool {
    clear_lanes(track).is_some()
}
