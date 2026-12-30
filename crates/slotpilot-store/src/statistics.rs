//! Statistics of drivers, cars and saved teams, worked out from the saved
//! results: races, wins and podiums, laps driven, the best lap on each
//! track profile and how it developed, how evenly a driver lapped, and the
//! duel record of two drivers.
//!
//! Nothing is kept apart from the results: [`run_facts`] takes from each
//! saved result what the statistics need (cheap to keep, so the service
//! may hold it until the results change), and the other functions count
//! those facts for the runs a [`StatisticsFilter`] lets through.
//!
//! What counts:
//! - Races are races, mini races and the overall result of a race in heats
//!   (not each heat). A race of a single entry is driven, but no win or
//!   podium. A disqualified entry drove the race without a place and is
//!   counted apart; those behind it move up.
//! - A team's place counts for every driver of the team, counted apart as
//!   well; a saved team has statistics of its own.
//! - Laps and best laps come from every kind of run (practice and
//!   qualifying too), each lap for the driver who drove it, as corrected;
//!   the overall result of a race in heats repeats its heats and is left
//!   out. Best laps of disqualified entries do not count, as in the
//!   records.
//! - A result taken over from another race program may name a best lap
//!   without the times of all laps: it counts for whoever drove the entry
//!   alone, else for the team. How evenly someone lapped comes from single
//!   laps only.
//! - Best laps of such a result that are too short to be real ones do not
//!   count: shorter than its import says, else than half the usual lap time
//!   of the track, if known ([`UsualLaps`]). The laps themselves do.
//! - The laps of an entry are those its result counts, as in the lap log:
//!   without those taken off, with those only known as a number.
//! - Of the past taken over from another race program, the overall result
//!   of a race day is left out, as its heats are races there; laps of
//!   practice without a result count for whoever drove them
//!   ([`Database::past_practice`]), but not as best laps.
//! - Reaction times at the start come from races, mini races, heats and
//!   qualifying (never the overall result of a race in heats), each for
//!   the driver who started the entry; those of disqualified entries do
//!   not count, as their best laps.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, UNIX_EPOCH};

use serde::Serialize;

use crate::db::{Database, DbError};
use crate::drivers::DriverName;
use crate::lap_log::UsualLaps;
use crate::namesakes::{name_newest, show_needed_years};
use crate::race_moments::{RaceMoments, race_moments};
use crate::result_track::OwnTracks;
use crate::results::{
    ResultCar, ResultDriver, ResultEntry, ResultHeat, ResultKind, ResultProfile, ResultRanking,
    SavedResult, in_driving_order, utc_timestamp,
};

/// What of the saved results the statistics look at: the runs on a track
/// profile, started within a period, of a series.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatisticsFilter {
    /// Runs started at or after this instant, in UTC as
    /// `YYYY-MM-DDTHH:MM:SSZ` (as results keep it; see [`utc_instant`]).
    pub from: Option<String>,
    /// Runs started before this instant.
    pub to: Option<String>,
    /// Runs on the track of this id (as [`OwnTracks::counted_on`] gives it,
    /// so a track of another installation has an id of its own).
    pub track: Option<String>,
    /// Only these runs: those with a result assigned to a series (all
    /// results of a run, so the heats count with their overall result).
    pub runs: Option<BTreeSet<String>>,
}

impl StatisticsFilter {
    /// Whether the statistics count `run`.
    pub fn includes(&self, run: &RunFacts) -> bool {
        self.from
            .as_ref()
            .is_none_or(|from| run.started_at.as_str() >= from.as_str())
            && self
                .to
                .as_ref()
                .is_none_or(|to| run.started_at.as_str() < to.as_str())
            && self
                .track
                .as_ref()
                .is_none_or(|track| *track == run.track.id)
            && self
                .runs
                .as_ref()
                .is_none_or(|runs| run.runs().any(|run| runs.contains(run)))
    }
}

/// `text`, an instant in UTC as RFC 3339 writes it with `Z`
/// (`2026-12-16T09:30:00Z`, also with a fraction of a second, which is
/// dropped), in the form results keep their start in, so the two compare
/// as text; `None` for anything else.
pub fn utc_instant(text: &str) -> Option<String> {
    let text = text.strip_suffix('Z')?;
    let (whole, fraction) = match text.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (text, None),
    };
    if fraction.is_some_and(|fraction| {
        fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit())
    }) {
        return None;
    }
    let bytes = whole.as_bytes();
    let shape = b"dddd-dd-ddTdd:dd:dd";
    if bytes.len() != shape.len()
        || !bytes.iter().zip(shape).all(|(byte, want)| match want {
            b'd' => byte.is_ascii_digit(),
            other => byte == other,
        })
    {
        return None;
    }
    let number = |range: std::ops::Range<usize>| whole[range].parse::<u32>().ok();
    let (month, day) = (number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let valid = (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour <= 23
        && minute <= 59
        && second <= 60;
    valid.then(|| format!("{whole}Z"))
}

/// A saved team, as a result names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = StatisticsTeam))]
pub struct StatTeam {
    pub id: i64,
    pub name: String,
    pub short_name: String,
}

/// What the statistics take from one saved result.
#[derive(Debug, Clone, PartialEq)]
pub struct RunFacts {
    /// The id of the saved result.
    pub result: i64,
    /// The run it belongs to.
    pub run: String,
    /// For a race of the past: the run of the overall result of the race
    /// day it was a heat of, which itself is left out. A series counts
    /// that result, and so its heats.
    pub race_day: Option<String>,
    /// Imported from another installation: it counts, on its own track.
    pub imported: bool,
    pub kind: ResultKind,
    pub mini: bool,
    /// Which heat it is, for a heat of a race in heats.
    pub heat: Option<ResultHeat>,
    /// The name race control gave the run, if any.
    pub name: Option<String>,
    /// When the run began, in UTC.
    pub started_at: String,
    /// The track it counts on ([`OwnTracks::counted_on`]).
    pub track: ResultProfile,
    /// A race, mini race or the overall result of a race in heats: its
    /// entries drove a race.
    pub race: bool,
    /// Most laps, then the shortest total time placed its entries: no
    /// consistency or knock-out race, no bracket and no metre lap.
    pub by_distance: bool,
    /// What a race or heat driven with SlotPilot tells beyond that; `None`
    /// for any other, and where it is not known.
    pub moments: Option<Box<RaceMoments>>,
    pub entries: Vec<EntryFacts>,
}

/// What the statistics take from one entry of a saved result.
#[derive(Debug, Clone, PartialEq)]
pub struct EntryFacts {
    /// The lane, counting from 1; `None` in the overall result of a race
    /// in heats.
    pub lane: Option<usize>,
    /// The driver, the one who started for a team.
    pub driver: Option<ResultDriver>,
    /// Every driver of a team (the starter among them); empty for a single
    /// driver.
    pub members: Vec<ResultDriver>,
    /// The saved team, if a saved team drove.
    pub team: Option<StatTeam>,
    /// The name of the team, saved or not.
    pub team_name: Option<String>,
    pub car: Option<ResultCar>,
    /// The place in a race of more than one entry, those disqualified
    /// before it left out; `None` when disqualified and in anything but a
    /// race.
    pub place: Option<usize>,
    pub disqualified: bool,
    /// The laps its result counts, also in the overall result of a race in
    /// heats, and the time for them (`None` if not known).
    pub total_laps: usize,
    pub total_s: Option<f64>,
    /// The laps each driver drove, in the order they first drove; empty in
    /// the overall result of a race in heats.
    pub drove: Vec<Drove>,
    /// How evenly a single driver lapped (the result's consistency rating);
    /// `None` for teams, the disqualified, the overall result of a race in
    /// heats and fewer laps than the rating needs.
    pub spread_s: Option<f64>,
    /// The reaction time at the start of the driver who started (`driver`,
    /// for a team its starter), in a race, mini race, heat or qualifying;
    /// `None` without one, for the disqualified, in the overall result of
    /// a race in heats and in an imported result.
    pub reaction_s: Option<f64>,
    /// If it drove with several cars (or for a while without one), as only
    /// in a practice whose drivers changed: its part with each of them.
    pub by_car: Vec<EntryFacts>,
}

/// The laps one driver drove in an entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Drove {
    /// `None` for laps of an entry without a driver.
    pub driver: Option<ResultDriver>,
    pub laps: usize,
    /// The best of them, also if a result taken over from another race
    /// program only names it; `None` if the entry was disqualified, or if
    /// none of the past is long enough to be credible.
    pub best_s: Option<f64>,
    /// How many of them on which lane: on several in a qualifying whose
    /// drivers change lanes.
    pub lanes: Vec<(Option<usize>, usize)>,
}

impl Drove {
    /// Counts `laps` more, driven on `lane`.
    fn count(&mut self, lane: Option<usize>, laps: usize) {
        self.laps += laps;
        match self.lanes.iter_mut().find(|(on, _)| *on == lane) {
            Some((_, held)) => *held += laps,
            None => self.lanes.push((lane, laps)),
        }
    }
}

impl RunFacts {
    /// The runs a series may count it by.
    pub(crate) fn runs(&self) -> impl Iterator<Item = &String> {
        [&self.run].into_iter().chain(&self.race_day)
    }
}

impl EntryFacts {
    /// Whether driver `id` drove the entry, and whether in a team.
    fn driver_part(&self, id: i64) -> Option<Part> {
        if self.members.is_empty() {
            (self.driver.as_ref().map(|driver| driver.id) == Some(id)).then_some(Part::Alone)
        } else {
            self.members
                .iter()
                .any(|driver| driver.id == id)
                .then_some(Part::InTeam)
        }
    }

    /// Everyone who drove the entry: the team's drivers, else the driver.
    pub(crate) fn people(&self) -> impl Iterator<Item = &ResultDriver> {
        let alone = if self.members.is_empty() {
            self.driver.as_ref()
        } else {
            None
        };
        self.members.iter().chain(alone)
    }

    /// What it did with each of its cars; itself, if with one.
    pub(crate) fn of_cars(&self) -> &[EntryFacts] {
        match &self.by_car[..] {
            [] => std::slice::from_ref(self),
            parts => parts,
        }
    }

    fn laps(&self) -> usize {
        self.drove.iter().map(|drove| drove.laps).sum()
    }

    /// The reaction time of driver `id`: the entry's, if they started it.
    fn reaction_of(&self, id: i64) -> Option<f64> {
        self.reaction_s
            .filter(|_| self.driver.as_ref().map(|driver| driver.id) == Some(id))
    }

    /// The laps of driver `id`.
    fn laps_of(&self, id: i64) -> usize {
        self.drove_by(id).map(|drove| drove.laps).sum()
    }

    fn drove_by(&self, id: i64) -> impl Iterator<Item = &Drove> {
        self.drove
            .iter()
            .filter(move |drove| drove.driver.as_ref().map(|driver| driver.id) == Some(id))
    }
}

/// How someone took part in an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Alone,
    InTeam,
}

/// The facts of every result in `results`, oldest first; laps more than
/// `outlier_percent` slower than the median are left out of the spreads.
///
/// Best laps of the past too short to be real ones are left out: shorter
/// than the import says, else than half of what laps `usual`ly take on the
/// track.
///
/// Each counts on one of the tracks here, `own`, or on that of another
/// installation.
pub fn run_facts(
    results: &[SavedResult],
    outlier_percent: u32,
    usual: &UsualLaps,
    own: &OwnTracks,
) -> Vec<RunFacts> {
    let mut ordered: Vec<&SavedResult> = results
        .iter()
        .filter(|saved| saved.past.is_none() || saved.result.kind != ResultKind::Meeting)
        .collect();
    in_driving_order(&mut ordered);
    let mut runs: Vec<RunFacts> = ordered
        .iter()
        .map(|saved| facts_of(saved, outlier_percent, usual, own))
        .collect();
    let days: Vec<&SavedResult> = results
        .iter()
        .filter(|saved| saved.past.is_some() && saved.result.kind == ResultKind::Meeting)
        .collect();
    if !days.is_empty() {
        for (run, saved) in runs.iter_mut().zip(&ordered) {
            let day = days.iter().find(|day| is_heat_of(saved, day));
            run.race_day = day.map(|day| day.run.clone());
        }
    }
    runs
}

/// Whether `race` of the past was a heat of the race day whose overall
/// result is `day`: it ended while that lasted, and everyone in it is in
/// the standings of the day. Nothing saved with a result says so.
fn is_heat_of(race: &SavedResult, day: &SavedResult) -> bool {
    fn who(entry: &ResultEntry) -> (Option<i64>, Option<&str>) {
        let driver = entry.driver.as_ref().map(|driver| driver.id);
        (driver, entry.team.as_ref().map(|team| team.name.as_str()))
    }
    let (race_ended, day) = (&race.result.ended_at, &day.result);
    race.past.is_some()
        && race.result.kind == ResultKind::Race
        && day.started_at < *race_ended
        && *race_ended <= day.ended_at
        && (race.result.entries.iter())
            .all(|entry| day.entries.iter().any(|held| who(held) == who(entry)))
}

/// When each driver in `runs` last drove, by id: the start of their last
/// run, of any kind, alone or in a team.
pub fn last_driven(runs: &[RunFacts]) -> BTreeMap<i64, &str> {
    let mut last: BTreeMap<i64, &str> = BTreeMap::new();
    for run in runs {
        for driver in run.entries.iter().flat_map(EntryFacts::people) {
            let at = last.entry(driver.id).or_default();
            *at = (*at).max(&run.started_at);
        }
    }
    last
}

fn facts_of(
    saved: &SavedResult,
    outlier_percent: u32,
    usual: &UsualLaps,
    own: &OwnTracks,
) -> RunFacts {
    let result = &saved.result;
    let credible_from = saved.credible_from_s(usual);
    let race = matches!(result.kind, ResultKind::Race | ResultKind::Meeting);
    let overall = result.kind == ResultKind::Meeting;
    let placed = race && result.entries.len() > 1;
    let started = matches!(
        result.kind,
        ResultKind::Race | ResultKind::Heat | ResultKind::Qualifying
    );
    let consistency = if overall {
        Vec::new()
    } else {
        result.consistency(outlier_percent, &[])
    };
    let entries = result
        .entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let mut members = entry.drivers.clone();
            if !members.is_empty()
                && let Some(driver) = &entry.driver
                && !members.iter().any(|member| member.id == driver.id)
            {
                members.insert(0, driver.clone());
            }
            let place = (placed && !entry.disqualified).then(|| {
                1 + result
                    .entries
                    .iter()
                    .filter(|other| !other.disqualified && other.position < entry.position)
                    .count()
            });
            let drove = if overall {
                Vec::new()
            } else {
                drove(saved, entry, credible_from, |_| true)
            };
            let spread_s = if members.is_empty() && !entry.disqualified {
                consistency.get(index).and_then(|rating| rating.spread_s)
            } else {
                None
            };
            let facts = EntryFacts {
                lane: entry.lane,
                driver: entry.driver.clone(),
                members,
                team: entry.team.as_ref().and_then(|team| {
                    team.id.map(|id| StatTeam {
                        id,
                        name: team.name.clone(),
                        short_name: team.short_name.clone(),
                    })
                }),
                team_name: entry.team.as_ref().map(|team| team.name.clone()),
                car: entry.car.clone(),
                place,
                total_laps: entry.laps,
                total_s: entry.time_s,
                disqualified: entry.disqualified,
                drove,
                spread_s,
                // Another installation's sensors and start light time
                // otherwise: an imported reaction time counts nowhere.
                reaction_s: entry.reaction_s.filter(|time| {
                    started
                        && !saved.imported
                        && !entry.disqualified
                        && time.is_finite()
                        && *time >= 0.0
                }),
                by_car: Vec::new(),
            };
            EntryFacts {
                by_car: by_car(saved, entry, credible_from, &facts),
                ..facts
            }
        })
        .collect();
    RunFacts {
        result: saved.id.0,
        run: saved.run.clone(),
        race_day: None,
        imported: saved.imported,
        kind: result.kind,
        mini: result.mini,
        heat: result.heat,
        name: saved.name.clone(),
        started_at: result.started_at.clone(),
        track: own.counted_on(saved),
        race,
        by_distance: result.ranking == ResultRanking::Distance && !result.ended_by_metre_lap(),
        moments: race_moments(saved).map(Box::new),
        entries,
    }
}

/// `facts`, those of `entry` of `saved`, for each car it drove with, if
/// those were several: with its laps and its lane. A car that did no lap
/// counts only as the entry's own.
fn by_car(
    saved: &SavedResult,
    entry: &ResultEntry,
    from: f64,
    facts: &EntryFacts,
) -> Vec<EntryFacts> {
    let mut cars: Vec<Option<&ResultCar>> = Vec::new();
    for run in entry.runs.iter().filter(|run| run.laps > 0) {
        let car = entry.car_in(Some(run.run));
        if !cars.iter().any(|known| same_car(*known, car)) {
            cars.push(car);
        }
    }
    if cars.len() < 2 {
        return Vec::new();
    }
    let part = |car: Option<&ResultCar>| {
        let with_it = |lap: usize| same_car(entry.car_of_lap(lap), car);
        let laps = entry.laps_at_pace().filter(|(lap, _)| with_it(*lap));
        let best = laps.min_by(|a, b| a.1.total_cmp(&b.1));
        let lane = best.and_then(|(lap, _)| entry.lane_of_lap(lap));
        EntryFacts {
            lane: lane.or(facts.lane),
            car: car.cloned(),
            drove: drove(saved, entry, from, with_it),
            ..facts.clone()
        }
    };
    cars.into_iter().map(part).collect()
}

fn same_car(a: Option<&ResultCar>, b: Option<&ResultCar>) -> bool {
    a.map(|car| car.id) == b.map(|car| car.id)
}

/// Who drove how many of the laps `entry` of `saved` counts, of those (from
/// 0) that `counts` picks, and their best of those that took `from` seconds
/// or longer, none off pace.
fn drove(
    saved: &SavedResult,
    entry: &ResultEntry,
    from: f64,
    counts: impl Fn(usize) -> bool,
) -> Vec<Drove> {
    let mut drove: Vec<Drove> = Vec::new();
    let mut last = None;
    let laps = entry.lap_times_s.iter().enumerate();
    for (lap, &time) in laps.filter(|(lap, _)| counts(*lap)) {
        let index = part_of(&mut drove, entry.lap_driver(lap));
        let held = &mut drove[index];
        if lap < entry.laps {
            held.count(entry.lane_of_lap(lap), 1);
            last = Some(index);
        }
        if !entry.disqualified
            && !entry.is_off_pace(lap)
            && time.is_finite()
            && time > 0.0
            && time >= from
            && held.best_s.is_none_or(|best| time < best)
        {
            held.best_s = Some(time);
        }
    }
    // Laps without a time, as the lap log counts them.
    let more = entry.laps.saturating_sub(entry.lap_times_s.len());
    if more > 0 {
        let index = last.unwrap_or_else(|| part_of(&mut drove, entry.driver.as_ref()));
        drove[index].count(entry.lane, more);
    }
    if let Some((best, driver)) = saved.named_best(entry, from) {
        let index = part_of(&mut drove, driver);
        drove[index].best_s = Some(best);
    }
    drove
}

/// The part of `driver` in `drove`, added if there is none.
fn part_of(drove: &mut Vec<Drove>, driver: Option<&ResultDriver>) -> usize {
    let id = driver.map(|driver| driver.id);
    let known = drove
        .iter()
        .position(|held| held.driver.as_ref().map(|driver| driver.id) == id);
    known.unwrap_or_else(|| {
        drove.push(Drove {
            driver: driver.cloned(),
            laps: 0,
            best_s: None,
            lanes: Vec::new(),
        });
        drove.len() - 1
    })
}

impl Database {
    /// Laps of practice taken over from another race program, which has no
    /// results of them: a run for each, without places or best laps.
    pub fn past_practice(&self) -> Result<Vec<RunFacts>, DbError> {
        let mut statement = self.conn().prepare(
            "SELECT drive.id, drive.run, drive.started_at, drive.track, drive.track_name,
                 lap.lane, sum(lap.laps),
                 drivers.id, drivers.first_name, drivers.last_name, drivers.short_name,
                 teams.id, teams.name, teams.short_name, cars.id, cars.name
             FROM lap_drives AS drive JOIN laps AS lap ON lap.drive = drive.id
             LEFT JOIN drivers ON drivers.id = lap.driver
             LEFT JOIN teams ON teams.id = lap.team
             LEFT JOIN cars ON cars.id = lap.car
             WHERE drive.import IS NOT NULL AND drive.result IS NULL
                 AND drive.state = 'counted' AND lap.counted = 1
             GROUP BY drive.id, lap.lane, lap.driver, lap.team, lap.car
             ORDER BY drive.started_at, drive.id",
        )?;
        let mut rows = statement.query([])?;
        let mut runs: Vec<RunFacts> = Vec::new();
        let mut held = None;
        while let Some(row) = rows.next()? {
            let drive: i64 = row.get(0)?;
            if held != Some(drive) {
                held = Some(drive);
                let started: i64 = row.get::<_, Option<i64>>(2)?.unwrap_or_default();
                let started = Duration::from_millis(started.try_into().unwrap_or(0));
                runs.push(RunFacts {
                    result: 0,
                    run: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    race_day: None,
                    imported: false,
                    kind: ResultKind::Practice,
                    mini: false,
                    heat: None,
                    name: None,
                    started_at: utc_timestamp(UNIX_EPOCH + started),
                    track: ResultProfile {
                        id: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                        name: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                    },
                    race: false,
                    by_distance: false,
                    moments: None,
                    entries: Vec::new(),
                });
            }
            let driver = match row.get::<_, Option<i64>>(7)? {
                Some(id) => Some(ResultDriver {
                    id,
                    name: DriverName {
                        first: row.get(8)?,
                        last: row.get(9)?,
                    }
                    .full(),
                    short_name: row.get(10)?,
                    birth_year: None,
                }),
                None => None,
            };
            let team = match row.get::<_, Option<i64>>(11)? {
                Some(id) => Some(StatTeam {
                    id,
                    name: row.get(12)?,
                    short_name: row.get(13)?,
                }),
                None => None,
            };
            let car = match row.get::<_, Option<i64>>(14)? {
                Some(id) => Some(ResultCar {
                    id,
                    name: row.get(15)?,
                }),
                None => None,
            };
            let laps = row.get(6)?;
            let entry = EntryFacts {
                lane: row.get(5)?,
                driver: driver.clone(),
                members: Vec::new(),
                team_name: team.as_ref().map(|team| team.name.clone()),
                team,
                car,
                place: None,
                disqualified: false,
                total_laps: laps,
                total_s: None,
                drove: vec![Drove {
                    driver,
                    laps,
                    best_s: None,
                    lanes: vec![(row.get(5)?, laps)],
                }],
                spread_s: None,
                reaction_s: None,
                by_car: Vec::new(),
            };
            if let Some(run) = runs.last_mut() {
                run.entries.push(entry);
            }
        }
        Ok(runs)
    }
}

/// `runs`, oldest first, with those of `practice` among them.
pub fn with_practice(mut runs: Vec<RunFacts>, practice: Vec<RunFacts>) -> Vec<RunFacts> {
    if !practice.is_empty() {
        runs.extend(practice);
        runs.sort_by(|a, b| a.started_at.cmp(&b.started_at));
    }
    runs
}

/// The key figures of a driver, a car or a team.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = StatisticsFigures))]
pub struct Figures {
    /// Races driven: races, mini races and races in heats (as a whole).
    pub races: usize,
    /// Of them, in a team (only for drivers).
    pub races_in_team: usize,
    /// First places, in races of more than one entry.
    pub wins: usize,
    pub wins_in_team: usize,
    /// Places 1 to 3, in races of more than one entry.
    pub podiums: usize,
    pub podiums_in_team: usize,
    /// Races disqualified in: driven, without a place.
    pub disqualified: usize,
    /// Laps driven in every kind of run.
    pub laps: usize,
    /// The best reaction time at a start (races, mini races, heats and
    /// qualifying started through a start mode), in seconds; a driver's
    /// only where they started the entry. `None` without any.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub best_reaction_s: Option<f64>,
    /// The mean of those reaction times, in seconds; `None` without any.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub mean_reaction_s: Option<f64>,
    /// How many reaction times the mean is of.
    #[serde(skip)]
    reactions: usize,
    /// Their sum, in seconds.
    #[serde(skip)]
    reaction_sum_s: f64,
}

impl Figures {
    /// Counts the reaction time of a start, if there is one.
    fn react(&mut self, reaction: Option<f64>) {
        let Some(time) = reaction else {
            return;
        };
        self.reactions += 1;
        self.reaction_sum_s += time;
        self.mean_reaction_s = Some(self.reaction_sum_s / self.reactions as f64);
        if self.best_reaction_s.is_none_or(|best| time < best) {
            self.best_reaction_s = Some(time);
        }
    }

    /// Counts `entry` of `run` with `laps` and the reaction time
    /// `reaction`.
    fn count(
        &mut self,
        run: &RunFacts,
        entry: &EntryFacts,
        part: Part,
        laps: usize,
        reaction: Option<f64>,
    ) {
        self.laps += laps;
        self.react(reaction);
        if !run.race {
            return;
        }
        let team = part == Part::InTeam;
        self.races += 1;
        self.races_in_team += usize::from(team);
        if entry.disqualified {
            self.disqualified += 1;
        }
        if let Some(place) = entry.place {
            if place == 1 {
                self.wins += 1;
                self.wins_in_team += usize::from(team);
            }
            if place <= 3 {
                self.podiums += 1;
                self.podiums_in_team += usize::from(team);
            }
        }
    }
}

/// The best lap on a track profile.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = StatisticsBestLap))]
pub struct BestLap {
    pub track: ResultProfile,
    pub time_s: f64,
    /// The id of the saved result it was driven in.
    pub result: i64,
    /// That result's kind; with `heat`, `mini` and `name` it titles the
    /// result as the results list does.
    pub kind: ResultKind,
    /// Which heat it is, for a heat of a race in heats.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub heat: Option<ResultHeat>,
    /// A mini race, set up without a race profile.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "openapi", schema(default = false))]
    pub mini: bool,
    /// The name race control gave the run, if any.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub name: Option<String>,
    /// When that run began, in UTC.
    pub started_at: String,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub lane: Option<usize>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub driver: Option<ResultDriver>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub car: Option<ResultCar>,
}

/// The best lap of a run on one lane, for the development of the best lap.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = StatisticsLapPoint))]
pub struct LapPoint {
    /// The track profile's id.
    pub track: String,
    pub result: i64,
    pub started_at: String,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub lane: Option<usize>,
    pub time_s: f64,
}

/// How evenly a driver lapped in a run.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = StatisticsSpreadPoint))]
pub struct SpreadPoint {
    /// The track profile's id.
    pub track: String,
    pub result: i64,
    pub kind: ResultKind,
    pub started_at: String,
    /// The standard deviation of the laps counted, in seconds.
    pub spread_s: f64,
}

/// A driver's place in a list of drivers.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = StatisticsDriverRow))]
pub struct DriverRow {
    pub driver: ResultDriver,
    pub figures: Figures,
    /// The best lap, if the statistics are of one track profile.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub best_lap_s: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = StatisticsCarRow))]
pub struct CarRow {
    pub car: ResultCar,
    pub figures: Figures,
    /// The best lap, if the statistics are of one track profile.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub best_lap_s: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = StatisticsTeamRow))]
pub struct TeamRow {
    pub team: StatTeam,
    pub figures: Figures,
    /// The best lap, if the statistics are of one track profile.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub best_lap_s: Option<f64>,
}

/// The key figures of every driver, car and saved team with runs.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct StatisticsOverview {
    /// Every track profile with saved results, whatever the filter, by
    /// name.
    pub tracks: Vec<ResultProfile>,
    /// Most wins first, then most podiums, races and laps.
    pub drivers: Vec<DriverRow>,
    pub cars: Vec<CarRow>,
    pub teams: Vec<TeamRow>,
}

/// A car someone drove, or a team someone drove in.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = StatisticsCarUse))]
pub struct CarUse {
    pub car: ResultCar,
    pub races: usize,
    pub laps: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = StatisticsDriverUse))]
pub struct DriverUse {
    pub driver: ResultDriver,
    pub races: usize,
    pub laps: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = StatisticsTeamUse))]
pub struct TeamUse {
    pub team: StatTeam,
    pub races: usize,
    pub laps: usize,
}

/// The statistics of one driver.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct DriverStatistics {
    /// The driver as the newest result names them.
    pub driver: ResultDriver,
    pub figures: Figures,
    /// The best lap on each track profile, by the track's name.
    pub best_laps: Vec<BestLap>,
    /// The best lap of each run on each lane, oldest first.
    pub laps: Vec<LapPoint>,
    /// How evenly they lapped in each run rated (driving alone), oldest
    /// first.
    pub consistency: Vec<SpreadPoint>,
    /// The cars they drove, most laps first.
    pub cars: Vec<CarUse>,
    /// The saved teams they drove in, most races first.
    pub teams: Vec<TeamUse>,
}

/// The statistics of one car.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CarStatistics {
    /// The car as the newest result names it.
    pub car: ResultCar,
    pub figures: Figures,
    pub best_laps: Vec<BestLap>,
    pub laps: Vec<LapPoint>,
    /// Who drove it, most laps first.
    pub drivers: Vec<DriverUse>,
}

/// The statistics of one saved team.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct TeamStatistics {
    /// The team as the newest result names it.
    pub team: StatTeam,
    pub figures: Figures,
    pub best_laps: Vec<BestLap>,
    pub laps: Vec<LapPoint>,
    /// Its drivers, most laps first.
    pub drivers: Vec<DriverUse>,
}

/// Who of two drivers came before the other in the races they both drove.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Duel {
    /// Races both drove, not in the same team.
    pub races: usize,
    /// Races the first came before the second.
    pub first_ahead: usize,
    /// Races the second came before the first.
    pub second_ahead: usize,
}

/// Keeps the faster of `best` and a lap; of equal times the first.
fn keep_best(best: &mut BTreeMap<String, BestLap>, lap: BestLap) {
    match best.get(&lap.track.id) {
        Some(held) if held.time_s <= lap.time_s => {}
        _ => {
            best.insert(lap.track.id.clone(), lap);
        }
    }
}

fn best_laps_by_name(best: BTreeMap<String, BestLap>) -> Vec<BestLap> {
    let mut list: Vec<BestLap> = best.into_values().collect();
    list.sort_by(|a, b| {
        a.track
            .name
            .cmp(&b.track.name)
            .then(a.track.id.cmp(&b.track.id))
    });
    list
}

/// A best lap of `entry` in `run` by `drove`, if it has one.
fn best_lap(run: &RunFacts, entry: &EntryFacts, drove: &Drove) -> Option<BestLap> {
    Some(BestLap {
        track: run.track.clone(),
        time_s: drove.best_s?,
        result: run.result,
        kind: run.kind,
        heat: run.heat,
        mini: run.mini,
        name: run.name.clone(),
        started_at: run.started_at.clone(),
        lane: entry.lane,
        driver: drove.driver.clone(),
        car: entry.car.clone(),
    })
}

/// The best laps of a subject in `runs`: of the laps of an entry that
/// `drove` picks.
struct Laps {
    best: BTreeMap<String, BestLap>,
    points: Vec<LapPoint>,
}

impl Laps {
    fn new() -> Self {
        Laps {
            best: BTreeMap::new(),
            points: Vec::new(),
        }
    }

    fn add<'a>(
        &mut self,
        run: &RunFacts,
        entry: &EntryFacts,
        drove: impl Iterator<Item = &'a Drove>,
    ) {
        let fastest = drove
            .filter_map(|drove| best_lap(run, entry, drove))
            .min_by(|a, b| a.time_s.total_cmp(&b.time_s));
        if let Some(lap) = fastest {
            self.points.push(LapPoint {
                track: lap.track.id.clone(),
                result: run.result,
                started_at: run.started_at.clone(),
                lane: entry.lane,
                time_s: lap.time_s,
            });
            keep_best(&mut self.best, lap);
        }
    }
}

/// What the statistics count of one driver, car or team.
#[derive(Default)]
struct Tally {
    figures: Figures,
    best_lap_s: Option<f64>,
}

impl Tally {
    fn best(&mut self, time: Option<f64>) {
        if let Some(time) = time
            && self.best_lap_s.is_none_or(|best| time < best)
        {
            self.best_lap_s = Some(time);
        }
    }
}

fn fastest<'a>(drove: impl Iterator<Item = &'a Drove>) -> Option<f64> {
    drove
        .filter_map(|drove| drove.best_s)
        .min_by(f64::total_cmp)
}

/// The drivers held in `drivers`, with the years of birth those of the
/// same name need.
fn named(drivers: BTreeMap<i64, Option<ResultDriver>>) -> BTreeMap<i64, ResultDriver> {
    let mut named: BTreeMap<i64, ResultDriver> = drivers
        .into_iter()
        .filter_map(|(id, driver)| Some((id, driver?)))
        .collect();
    show_needed_years(named.values_mut());
    named
}

/// The names of drivers, cars and teams as the newest of `runs` gives
/// them.
#[derive(Default)]
pub(crate) struct Names {
    pub(crate) drivers: BTreeMap<i64, ResultDriver>,
    cars: BTreeMap<i64, ResultCar>,
    teams: BTreeMap<i64, StatTeam>,
    tracks: BTreeMap<String, ResultProfile>,
}

impl Names {
    pub(crate) fn of(runs: &[RunFacts]) -> Self {
        let mut names = Names::default();
        let mut drivers: BTreeMap<i64, Option<ResultDriver>> = BTreeMap::new();
        for run in runs {
            (names.tracks).insert(run.track.id.clone(), run.track.clone());
            for entry in &run.entries {
                let drove = entry.drove.iter().filter_map(|drove| drove.driver.as_ref());
                for driver in entry.people().chain(entry.driver.as_ref()).chain(drove) {
                    name_newest(drivers.entry(driver.id).or_default(), driver);
                }
                for car in entry.of_cars().iter().filter_map(|part| part.car.as_ref()) {
                    names.cars.insert(car.id, car.clone());
                }
                if let Some(team) = &entry.team {
                    names.teams.insert(team.id, team.clone());
                }
            }
        }
        names.drivers = named(drivers);
        names
    }
}

/// Most wins first, then most podiums, races and laps.
fn by_success(a: &Figures, b: &Figures) -> std::cmp::Ordering {
    (b.wins, b.podiums, b.races, b.laps).cmp(&(a.wins, a.podiums, a.races, a.laps))
}

/// The key figures of every driver, car and saved team in the runs of
/// `runs` that `filter` lets through.
pub fn overview(runs: &[RunFacts], filter: &StatisticsFilter) -> StatisticsOverview {
    let names = Names::of(runs);
    let mut drivers: BTreeMap<i64, Tally> = BTreeMap::new();
    let mut cars: BTreeMap<i64, Tally> = BTreeMap::new();
    let mut teams: BTreeMap<i64, Tally> = BTreeMap::new();
    for run in runs.iter().filter(|run| filter.includes(run)) {
        for entry in &run.entries {
            for driver in entry.people() {
                let part = entry.driver_part(driver.id).unwrap_or(Part::Alone);
                let tally = drivers.entry(driver.id).or_default();
                tally.figures.count(
                    run,
                    entry,
                    part,
                    entry.laps_of(driver.id),
                    entry.reaction_of(driver.id),
                );
                tally.best(fastest(entry.drove_by(driver.id)));
            }
            // Laps of a team's driver who is not among its drivers (the
            // team changed since) still count for them.
            for drove in &entry.drove {
                if let Some(driver) = &drove.driver
                    && entry.driver_part(driver.id).is_none()
                {
                    let tally = drivers.entry(driver.id).or_default();
                    tally.figures.laps += drove.laps;
                    tally.best(drove.best_s);
                }
            }
            for part in entry.of_cars() {
                let Some(car) = &part.car else {
                    continue;
                };
                let tally = cars.entry(car.id).or_default();
                tally
                    .figures
                    .count(run, part, Part::Alone, part.laps(), part.reaction_s);
                tally.best(fastest(part.drove.iter()));
            }
            if let Some(team) = &entry.team {
                let tally = teams.entry(team.id).or_default();
                tally
                    .figures
                    .count(run, entry, Part::Alone, entry.laps(), entry.reaction_s);
                tally.best(fastest(entry.drove.iter()));
            }
        }
    }
    let one_track = filter.track.is_some();
    let best = |tally: &Tally| tally.best_lap_s.filter(|_| one_track);
    let mut drivers: Vec<DriverRow> = drivers
        .into_iter()
        .map(|(id, tally)| DriverRow {
            driver: names.drivers[&id].clone(),
            figures: tally.figures,
            best_lap_s: best(&tally),
        })
        .collect();
    drivers
        .sort_by(|a, b| by_success(&a.figures, &b.figures).then(a.driver.name.cmp(&b.driver.name)));
    let mut cars: Vec<CarRow> = cars
        .into_iter()
        .map(|(id, tally)| CarRow {
            car: names.cars[&id].clone(),
            figures: tally.figures,
            best_lap_s: best(&tally),
        })
        .collect();
    cars.sort_by(|a, b| by_success(&a.figures, &b.figures).then(a.car.name.cmp(&b.car.name)));
    let mut teams: Vec<TeamRow> = teams
        .into_iter()
        .map(|(id, tally)| TeamRow {
            team: names.teams[&id].clone(),
            figures: tally.figures,
            best_lap_s: best(&tally),
        })
        .collect();
    teams.sort_by(|a, b| by_success(&a.figures, &b.figures).then(a.team.name.cmp(&b.team.name)));
    let mut tracks: Vec<ResultProfile> = names.tracks.into_values().collect();
    tracks.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    StatisticsOverview {
        tracks,
        drivers,
        cars,
        teams,
    }
}

/// Adds `laps` in `races` races to what `key` used.
fn use_of<K: Ord>(uses: &mut BTreeMap<K, (usize, usize)>, key: K, race: bool, laps: usize) {
    let held = uses.entry(key).or_default();
    held.0 += usize::from(race);
    held.1 += laps;
}

/// Most laps first, then most races.
fn by_laps<T>(list: &mut [T], counts: impl Fn(&T) -> (usize, usize)) {
    list.sort_by(|a, b| {
        let (a, b) = (counts(a), counts(b));
        (b.1, b.0).cmp(&(a.1, a.0))
    });
}

/// The statistics of driver `id` in the runs `filter` lets through; the
/// driver named as the newest of all `runs` names them, else as `known`
/// (e.g. a driver of the roster without results). `None` if neither
/// knows them.
pub fn driver_statistics(
    runs: &[RunFacts],
    filter: &StatisticsFilter,
    id: i64,
    known: Option<ResultDriver>,
) -> Option<DriverStatistics> {
    let driver = Names::of(runs).drivers.remove(&id).or(known)?;
    let mut figures = Figures::default();
    let mut laps = Laps::new();
    let mut consistency = Vec::new();
    let mut cars: BTreeMap<i64, (usize, usize)> = BTreeMap::new();
    let mut car_names: BTreeMap<i64, ResultCar> = BTreeMap::new();
    let mut teams: BTreeMap<i64, (usize, usize)> = BTreeMap::new();
    let mut team_names: BTreeMap<i64, StatTeam> = BTreeMap::new();
    for run in runs.iter().filter(|run| filter.includes(run)) {
        for entry in &run.entries {
            let part = entry.driver_part(id);
            let own = entry.laps_of(id);
            if part.is_none() && own == 0 {
                continue;
            }
            match part {
                Some(part) => figures.count(run, entry, part, own, entry.reaction_of(id)),
                // Laps of a driver not (any more) among a team's drivers:
                // only the laps count for them.
                None => figures.laps += own,
            }
            laps.add(run, entry, entry.drove_by(id));
            if part == Some(Part::Alone)
                && let Some(spread_s) = entry.spread_s
            {
                consistency.push(SpreadPoint {
                    track: run.track.id.clone(),
                    result: run.result,
                    kind: run.kind,
                    started_at: run.started_at.clone(),
                    spread_s,
                });
            }
            let race = run.race && part.is_some();
            for part in entry.of_cars() {
                if let Some(car) = &part.car {
                    use_of(&mut cars, car.id, race, part.laps_of(id));
                    car_names.insert(car.id, car.clone());
                }
            }
            if let Some(team) = &entry.team {
                use_of(&mut teams, team.id, race, own);
                team_names.insert(team.id, team.clone());
            }
        }
    }
    let mut cars: Vec<CarUse> = cars
        .into_iter()
        .map(|(id, (races, laps))| CarUse {
            car: car_names[&id].clone(),
            races,
            laps,
        })
        .collect();
    by_laps(&mut cars, |used| (used.races, used.laps));
    let mut teams: Vec<TeamUse> = teams
        .into_iter()
        .map(|(id, (races, laps))| TeamUse {
            team: team_names[&id].clone(),
            races,
            laps,
        })
        .collect();
    teams.sort_by_key(|used| std::cmp::Reverse((used.races, used.laps)));
    Some(DriverStatistics {
        driver,
        figures,
        best_laps: best_laps_by_name(laps.best),
        laps: laps.points,
        consistency,
        cars,
        teams,
    })
}

/// The drivers of `entries`, with their races and laps.
fn drivers_of<'a>(entries: impl Iterator<Item = (&'a RunFacts, &'a EntryFacts)>) -> Vec<DriverUse> {
    let mut uses: BTreeMap<i64, (usize, usize)> = BTreeMap::new();
    let mut names: BTreeMap<i64, Option<ResultDriver>> = BTreeMap::new();
    for (run, entry) in entries {
        for driver in entry.people() {
            name_newest(names.entry(driver.id).or_default(), driver);
            use_of(&mut uses, driver.id, run.race, entry.laps_of(driver.id));
        }
        for drove in &entry.drove {
            if let Some(driver) = &drove.driver
                && entry.driver_part(driver.id).is_none()
            {
                name_newest(names.entry(driver.id).or_default(), driver);
                use_of(&mut uses, driver.id, false, drove.laps);
            }
        }
    }
    let names = named(names);
    let mut list: Vec<DriverUse> = uses
        .into_iter()
        .map(|(id, (races, laps))| DriverUse {
            driver: names[&id].clone(),
            races,
            laps,
        })
        .collect();
    by_laps(&mut list, |used| (used.races, used.laps));
    list
}

/// The statistics of car `id`, as [`driver_statistics`] those of a driver.
pub fn car_statistics(
    runs: &[RunFacts],
    filter: &StatisticsFilter,
    id: i64,
    known: Option<ResultCar>,
) -> Option<CarStatistics> {
    let car = Names::of(runs).cars.remove(&id).or(known)?;
    let entries = || {
        runs.iter()
            .filter(|run| filter.includes(run))
            .flat_map(|run| {
                let parts = run.entries.iter().flat_map(|entry| entry.of_cars());
                parts.map(move |entry| (run, entry))
            })
            .filter(|(_, entry)| entry.car.as_ref().map(|car| car.id) == Some(id))
    };
    let (figures, laps) = entity_figures(entries());
    Some(CarStatistics {
        car,
        figures,
        best_laps: best_laps_by_name(laps.best),
        laps: laps.points,
        drivers: drivers_of(entries()),
    })
}

/// The statistics of saved team `id`, as [`driver_statistics`] those of a
/// driver.
pub fn team_statistics(
    runs: &[RunFacts],
    filter: &StatisticsFilter,
    id: i64,
    known: Option<StatTeam>,
) -> Option<TeamStatistics> {
    let team = Names::of(runs).teams.remove(&id).or(known)?;
    let entries = || {
        runs.iter()
            .filter(|run| filter.includes(run))
            .flat_map(|run| run.entries.iter().map(move |entry| (run, entry)))
            .filter(|(_, entry)| entry.team.as_ref().map(|team| team.id) == Some(id))
    };
    let (figures, laps) = entity_figures(entries());
    Some(TeamStatistics {
        team,
        figures,
        best_laps: best_laps_by_name(laps.best),
        laps: laps.points,
        drivers: drivers_of(entries()),
    })
}

/// The figures and laps of a car's or a team's entries.
fn entity_figures<'a>(
    entries: impl Iterator<Item = (&'a RunFacts, &'a EntryFacts)>,
) -> (Figures, Laps) {
    let mut figures = Figures::default();
    let mut laps = Laps::new();
    for (run, entry) in entries {
        figures.count(run, entry, Part::Alone, entry.laps(), entry.reaction_s);
        laps.add(run, entry, entry.drove.iter());
    }
    (figures, laps)
}

/// The duel record of drivers `first` and `second` in the races `filter`
/// lets through that both drove, each as a driver or in a team, but not in
/// the same entry. The better place comes before; disqualified comes after
/// anyone placed; two disqualified or equal places decide nothing.
pub fn duel(runs: &[RunFacts], filter: &StatisticsFilter, first: i64, second: i64) -> Duel {
    let mut duel = Duel::default();
    for run in runs.iter().filter(|run| run.race && filter.includes(run)) {
        let find = |id: i64| {
            run.entries
                .iter()
                .position(|entry| entry.driver_part(id).is_some())
        };
        let (Some(a), Some(b)) = (find(first), find(second)) else {
            continue;
        };
        if a == b {
            continue;
        }
        duel.races += 1;
        let rank = |index: usize| run.entries[index].place.unwrap_or(usize::MAX);
        match rank(a).cmp(&rank(b)) {
            std::cmp::Ordering::Less => duel.first_ahead += 1,
            std::cmp::Ordering::Greater => duel.second_ahead += 1,
            std::cmp::Ordering::Equal => {}
        }
    }
    duel
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::result_track::{FOREIGN_TRACK, ResultTrack};
    use crate::results::tests::sample;
    use crate::results::{RaceResult, ResultEntry, ResultId, ResultTeam};

    fn driver(id: i64, name: &str) -> ResultDriver {
        ResultDriver {
            id,
            name: name.to_owned(),
            short_name: name[..3].to_uppercase(),
            birth_year: None,
        }
    }

    fn car(id: i64) -> ResultCar {
        ResultCar {
            id,
            name: format!("Car {id}"),
        }
    }

    /// An entry of `who` in place `position` with `laps`.
    fn entry(position: usize, who: Option<ResultDriver>, laps: &[f64]) -> ResultEntry {
        let mut entry = sample().entries[0].clone();
        entry.position = position;
        entry.lane = Some(position);
        entry.driver = who;
        entry.car = Some(car(position as i64));
        entry.lap_times_s = laps.to_vec();
        entry.laps = laps.len();
        entry.time_s = Some(laps.iter().sum());
        entry.best_lap_s = laps.iter().copied().min_by(f64::total_cmp);
        entry
    }

    fn race(kind: ResultKind, started_at: &str, entries: Vec<ResultEntry>) -> RaceResult {
        let mut result = sample();
        result.kind = kind;
        result.started_at = started_at.to_owned();
        result.events = Vec::new();
        result.entries = entries;
        result
    }

    fn saved(results: Vec<RaceResult>) -> Vec<SavedResult> {
        results
            .into_iter()
            .enumerate()
            .map(|(index, result)| SavedResult {
                id: ResultId(index as i64 + 1),
                run: format!("run-{index}"),
                result,
                certificate: None,
                imported: false,
                past: None,
                name: None,
            })
            .collect()
    }

    fn anna() -> ResultDriver {
        driver(1, "Anna")
    }
    fn ben() -> ResultDriver {
        driver(2, "Ben")
    }
    fn cleo() -> ResultDriver {
        driver(3, "Cleo")
    }

    const DAY_1: &str = "2026-03-01T18:00:00Z";
    const DAY_2: &str = "2026-03-08T18:00:00Z";

    fn all() -> StatisticsFilter {
        StatisticsFilter::default()
    }

    fn figures_of(runs: &[RunFacts], id: i64) -> Figures {
        driver_statistics(runs, &all(), id, None).unwrap().figures
    }

    #[test]
    fn a_practice_with_several_cars_counts_the_laps_of_each() {
        // Two laps without a car, three with car 7, the best with car 8.
        let mut mia = entry(1, Some(driver(1, "Mia")), &[4.6, 4.7, 4.1, 4.2, 4.3, 3.9]);
        mia.car = Some(car(8));
        mia.lane = Some(2);
        mia.timed_laps = Vec::new();
        let stint = |run, lane, laps, own: Option<ResultCar>| crate::results::ResultRun {
            run,
            lane,
            laps,
            timed_laps: 0,
            without_car: run == 1,
            car: own,
        };
        mia.runs = vec![
            stint(1, 1, 2, None),
            stint(3, 1, 3, Some(car(7))),
            stint(4, 2, 1, None),
        ];
        let practice = race(ResultKind::Practice, "2026-12-29T18:00:00Z", vec![mia]);
        let runs = run_facts(&saved(vec![practice]), 7);
        let track = runs[0].track.id.clone();
        let filter = StatisticsFilter {
            track: Some(track),
            ..StatisticsFilter::default()
        };
        let cars: Vec<_> = (overview(&runs, &filter).cars.iter())
            .map(|row| (row.car.id, row.figures.laps, row.best_lap_s))
            .collect();
        assert_eq!(cars, [(7, 3, Some(4.1)), (8, 1, Some(3.9))]);
        let seven = car_statistics(&runs, &filter, 7, None).unwrap();
        assert_eq!((seven.figures.laps, seven.laps[0].lane), (3, Some(1)));
        assert_eq!(seven.drivers[0].laps, 3);
        let mia = driver_statistics(&runs, &filter, 1, None).unwrap();
        assert_eq!(mia.figures.laps, 6);
        let used: Vec<_> = mia
            .cars
            .iter()
            .map(|used| (used.car.id, used.laps))
            .collect();
        assert_eq!(used, [(7, 3), (8, 1)]);
    }

    #[test]
    fn imported_results_count_with_their_best_laps_on_a_foreign_track() {
        let mut results = saved(vec![
            race(
                ResultKind::Race,
                DAY_1,
                vec![entry(1, Some(anna()), &[4.0])],
            ),
            race(
                ResultKind::Race,
                DAY_2,
                vec![entry(1, Some(anna()), &[3.0])],
            ),
        ]);
        results[1].imported = true;
        results[1].result.track = ResultTrack::named("home", "Club Track");
        let runs = run_facts(&results, 50);
        assert_eq!(figures_of(&runs, 1).races, 2);
        let anna = driver_statistics(&runs, &all(), 1, None).unwrap();
        let tracks: Vec<(&str, f64)> = anna
            .best_laps
            .iter()
            .map(|lap| (lap.track.id.as_str(), lap.time_s))
            .collect();
        assert_eq!(tracks, [("foreign:Club Track", 3.0), ("home", 4.0)]);
        let home = StatisticsFilter {
            track: Some("home".to_owned()),
            ..all()
        };
        assert_eq!(
            driver_statistics(&runs, &home, 1, None)
                .unwrap()
                .figures
                .races,
            1
        );
        assert!(
            overview(&runs, &all())
                .tracks
                .iter()
                .any(|track| track.id == "foreign:Club Track")
        );
    }

    #[test]
    fn foreign_tracks_are_told_apart_by_their_uuid_and_own_ones_recognised() {
        let [here, one, other] = [(); 3].map(|()| crate::new_uuid());
        let on = |id: &str, uuid, best, imported| {
            let mut result = race(
                ResultKind::Race,
                DAY_1,
                vec![entry(1, Some(anna()), &[best])],
            );
            result.track = ResultTrack {
                uuid,
                ..ResultTrack::named(id, "Club")
            };
            let mut saved = saved(vec![result]).remove(0);
            saved.imported = imported;
            saved
        };
        let results = [
            // Driven here, under the id the profile had then.
            on("old", Some(here), 5.0, false),
            on("home", None, 5.1, false),
            // Driven elsewhere, on a track that is known here too.
            on("theirs", Some(here), 4.9, true),
            on("home", Some(one), 4.8, true),
            on("home", Some(other), 4.7, true),
            on("home", None, 4.6, true),
            on("club", None, 4.5, true),
        ];
        let mut profile = crate::TrackProfile::from_json(
            "home",
            include_str!("../../../schemas/examples/track.v2.minimal.json"),
        )
        .unwrap();
        profile.uuid = Some(here);
        let own = OwnTracks::of(&[profile]);
        let runs = super::run_facts(&results, 50, &UsualLaps::default(), &own);
        let anna = driver_statistics(&runs, &all(), 1, None).unwrap();
        let mut found: Vec<(String, f64)> = (anna.best_laps.iter())
            .map(|lap| (lap.track.id.clone(), lap.time_s))
            .collect();
        found.sort_by(|a, b| b.1.total_cmp(&a.1));
        assert_eq!(
            found,
            [
                ("home".to_owned(), 4.9),
                (format!("{FOREIGN_TRACK}{one}"), 4.8),
                (format!("{FOREIGN_TRACK}{other}"), 4.7),
                (format!("{FOREIGN_TRACK}Club"), 4.5),
            ]
        );
        let tracks = overview(&runs, &all()).tracks;
        assert_eq!(tracks.len(), 4);
        assert!(tracks.iter().all(|track| track.name == "Club"));
        for (track, races) in [("home", 3), ("foreign:Club", 2), (&*found[1].0, 1)] {
            let filter = StatisticsFilter {
                track: Some(track.to_owned()),
                ..all()
            };
            let counted = overview(&runs, &filter).drivers[0].figures.races;
            assert_eq!(counted, races, "{track}");
        }
    }

    /// An entry as the data import makes it of a result that names a best
    /// lap: `laps` counted, those of `timed` with their times.
    fn past_entry(
        position: usize,
        who: Option<ResultDriver>,
        (laps, best): (usize, f64),
        timed: &[f64],
    ) -> ResultEntry {
        let mut entry = entry(position, who, timed);
        entry.laps = laps;
        entry.untimed_laps = laps as i64 - timed.len() as i64;
        entry.best_lap_s = Some(best);
        entry
    }

    /// `results` as those of the track's own past.
    fn past(results: Vec<RaceResult>) -> Vec<SavedResult> {
        let mut results = saved(results);
        for saved in &mut results {
            saved.past = Some(crate::results::Past {
                import: 1,
                records_from_ms: None,
            });
        }
        results
    }

    /// The facts of `results` while no usual lap time is known.
    fn run_facts(results: &[SavedResult], outlier_percent: u32) -> Vec<RunFacts> {
        super::run_facts(
            results,
            outlier_percent,
            &UsualLaps::default(),
            &OwnTracks::default(),
        )
    }

    /// The best lap in seconds of driver `id` in `results`: that of the
    /// overview, which has to be that of their own page.
    fn best_of(results: &[SavedResult], id: i64) -> Option<f64> {
        best_with(results, &UsualLaps::default(), id)
    }

    /// The same where laps usually take `usual`.
    fn best_with(results: &[SavedResult], usual: &UsualLaps, id: i64) -> Option<f64> {
        let runs = super::run_facts(results, 50, usual, &OwnTracks::default());
        let home = StatisticsFilter {
            track: Some("home".to_owned()),
            ..all()
        };
        let rows = overview(&runs, &home).drivers;
        let row = rows.iter().find(|row| row.driver.id == id)?.best_lap_s;
        let page = driver_statistics(&runs, &home, id, None).unwrap();
        assert_eq!(page.best_laps.first().map(|lap| lap.time_s), row);
        let points = page.laps.iter().map(|lap| lap.time_s);
        assert_eq!(points.min_by(f64::total_cmp), row);
        row
    }

    #[test]
    fn a_best_lap_a_past_result_names_counts_for_its_only_driver() {
        let results = past(vec![
            race(
                ResultKind::Race,
                DAY_1,
                vec![
                    // No lap has a time; some have; all have.
                    past_entry(1, Some(anna()), (20, 4.2), &[]),
                    past_entry(2, Some(ben()), (3, 4.4), &[4.9, 4.6]),
                    past_entry(3, Some(cleo()), (2, 4.7), &[4.8, 4.7]),
                ],
            ),
            race(
                ResultKind::Qualifying,
                DAY_2,
                vec![past_entry(1, Some(anna()), (5, 4.1), &[])],
            ),
        ]);
        assert_eq!(best_of(&results, 1), Some(4.1));
        assert_eq!(best_of(&results, 2), Some(4.4));
        assert_eq!(best_of(&results, 3), Some(4.7));
        let runs = run_facts(&results, 50);
        // Each run has its best lap once, and no lap more is counted.
        let anna = driver_statistics(&runs, &all(), 1, None).unwrap();
        let points: Vec<f64> = anna.laps.iter().map(|lap| lap.time_s).collect();
        assert_eq!(points, [4.2, 4.1]);
        assert_eq!(anna.figures.laps, 25);
        assert_eq!(
            (anna.best_laps[0].result, anna.best_laps[0].time_s),
            (2, 4.1)
        );
        // Entry 1 of both runs drove car 1.
        let car = car_statistics(&runs, &all(), 1, None).unwrap();
        assert_eq!(car.best_laps[0].time_s, 4.1);
        // How evenly someone lapped comes from single laps alone.
        assert!(anna.consistency.is_empty());
    }

    #[test]
    fn a_named_best_lap_counts_whatever_became_of_the_number_of_laps() {
        // A lap taken off: as many laps as times are left, still the best
        // of all is none of them.
        let mut deducted = past_entry(1, Some(anna()), (3, 4.2), &[4.9, 4.6]);
        deducted.laps = 2;
        deducted.laps_deducted = 1;
        // Race control of the other program counted a lap less than driven,
        // and a lap has no time.
        let recounted = past_entry(2, Some(ben()), (2, 4.3), &[4.9, 4.6]);
        let results = past(vec![race(
            ResultKind::Race,
            DAY_1,
            vec![deducted, recounted],
        )]);
        assert_eq!(best_of(&results, 1), Some(4.2));
        assert_eq!(best_of(&results, 2), Some(4.3));
    }

    #[test]
    fn a_named_best_lap_of_a_team_is_no_drivers() {
        let team = |id| {
            Some(ResultTeam {
                id: Some(id),
                name: format!("Team {id}"),
                short_name: "T".to_owned(),
            })
        };
        // The past knows a team only by its name; a result file may know
        // its drivers.
        let mut unknown = past_entry(1, None, (20, 4.2), &[]);
        unknown.team = team(5);
        let mut several = past_entry(2, Some(anna()), (3, 4.0), &[4.9]);
        several.team = team(6);
        several.drivers = vec![anna(), ben()];
        let mut alone = past_entry(3, Some(cleo()), (3, 4.5), &[4.9]);
        alone.team = team(7);
        alone.drivers = vec![cleo()];
        let results = past(vec![race(
            ResultKind::Race,
            DAY_1,
            vec![unknown, several, alone],
        )]);
        assert_eq!(best_of(&results, 1), Some(4.9));
        assert_eq!(best_of(&results, 2), None);
        assert_eq!(best_of(&results, 3), Some(4.5));
        let runs = run_facts(&results, 50);
        for (id, best, driver) in [(5, 4.2, None), (6, 4.0, None), (7, 4.5, Some(3))] {
            let team = team_statistics(&runs, &all(), id, None).unwrap();
            assert_eq!(team.best_laps[0].time_s, best);
            assert_eq!(team.best_laps[0].driver.as_ref().map(|d| d.id), driver);
        }
    }

    #[test]
    fn a_named_best_lap_does_not_count_if_nobody_knows_whose_or_disqualified() {
        let mut disqualified = past_entry(1, Some(anna()), (20, 4.2), &[]);
        disqualified.disqualified = true;
        let nobody = past_entry(2, None, (20, 4.1), &[]);
        let nonsense = past_entry(3, Some(cleo()), (20, 0.0), &[]);
        let results = past(vec![race(
            ResultKind::Race,
            DAY_1,
            vec![disqualified, nobody, nonsense],
        )]);
        let runs = run_facts(&results, 50);
        for car in 1..=3 {
            let car = car_statistics(&runs, &all(), car, None).unwrap();
            assert!(car.best_laps.is_empty());
        }
        assert_eq!(best_of(&results, 1), None);
        assert_eq!(best_of(&results, 3), None);
    }

    #[test]
    fn the_overall_result_of_a_past_race_day_gives_no_best_lap() {
        let mut day = race(
            ResultKind::Meeting,
            DAY_1,
            vec![past_entry(1, Some(anna()), (0, 3.9), &[])],
        );
        day.entries[0].untimed_laps = 0;
        let heat = race(
            ResultKind::Race,
            DAY_1,
            vec![past_entry(1, Some(anna()), (20, 4.2), &[])],
        );
        assert_eq!(best_of(&past(vec![day, heat]), 1), Some(4.2));
    }

    #[test]
    fn a_result_measured_here_has_only_its_single_laps() {
        // Whatever an old or corrected result says its best lap is: laps
        // added by hand, one struck in the qualifying, a time changed.
        let mut added = entry(1, Some(anna()), &[4.5, 4.4]);
        added.laps = 5;
        added.best_lap_s = Some(4.0);
        let mut struck = entry(2, Some(ben()), &[4.5, 4.4]);
        struck.laps_deducted = 1;
        struck.best_lap_s = Some(4.5);
        let mut without = entry(3, Some(cleo()), &[]);
        without.laps = 5;
        without.best_lap_s = Some(4.0);
        let results = saved(vec![race(
            ResultKind::Qualifying,
            DAY_1,
            vec![added, struck, without],
        )]);
        assert_eq!(best_of(&results, 1), Some(4.4));
        assert_eq!(best_of(&results, 2), Some(4.4));
        assert_eq!(best_of(&results, 3), None);
        // The same in the past, which knows more than its single laps.
        let mut past = results;
        past[0].past = Some(crate::results::Past {
            import: 1,
            records_from_ms: None,
        });
        assert_eq!(best_of(&past, 1), Some(4.0));
        assert_eq!(best_of(&past, 2), Some(4.4));
    }

    /// Laps on the track of the tests usually take 4 s.
    fn usual() -> UsualLaps {
        UsualLaps([("home".to_owned(), 4_000)].into())
    }

    /// A past race of three that name a best lap a sensor made: Anna without
    /// lap times, Ben with credible ones, Cleo with a single lap as short.
    fn wrong_times(records_from_ms: Option<u32>) -> Vec<SavedResult> {
        let mut results = past(vec![race(
            ResultKind::Race,
            DAY_1,
            vec![
                past_entry(1, Some(anna()), (20, 0.079), &[]),
                past_entry(2, Some(ben()), (20, 0.3), &[4.3, 4.2]),
                past_entry(3, Some(cleo()), (20, 0.5), &[4.6, 0.5, 4.5]),
            ],
        )]);
        results[0].past = Some(crate::results::Past {
            import: 1,
            records_from_ms,
        });
        results
    }

    #[test]
    fn past_best_laps_too_short_to_be_real_do_not_count() {
        for (from_ms, usual) in [(Some(2_700), UsualLaps::default()), (None, usual())] {
            let results = wrong_times(from_ms);
            let best = |id| best_with(&results, &usual, id);
            assert_eq!([best(1), best(2), best(3)], [None, Some(4.2), Some(4.5)]);
            // Everything else stays.
            let runs = super::run_facts(&results, 50, &usual, &OwnTracks::default());
            let anna = figures_of(&runs, 1);
            assert_eq!((anna.races, anna.wins, anna.laps), (1, 1, 20));
            assert_eq!(figures_of(&runs, 3).laps, 20);
            assert_eq!(runs[0].entries[2].place, Some(3));
        }
    }

    #[test]
    fn without_a_usual_lap_time_every_past_best_lap_counts() {
        let results = wrong_times(None);
        assert_eq!(best_of(&results, 1), Some(0.079));
        let elsewhere = UsualLaps([("away".to_owned(), 4_000)].into());
        assert_eq!(best_with(&results, &elsewhere, 2), Some(0.3));
    }

    #[test]
    fn a_past_best_lap_at_the_limit_counts() {
        let named = |best| {
            let entry = past_entry(1, Some(anna()), (20, best), &[]);
            past(vec![race(ResultKind::Race, DAY_1, vec![entry])])
        };
        assert_eq!(best_with(&named(2.0), &usual(), 1), Some(2.0));
        assert_eq!(best_with(&named(1.999), &usual(), 1), None);
        // What the import says goes before the usual time, either way.
        for (from_ms, best) in [(1_501, None), (1_500, Some(1.5))] {
            let mut results = named(1.5);
            results[0].past.as_mut().unwrap().records_from_ms = Some(from_ms);
            assert_eq!(best_with(&results, &usual(), 1), best);
        }
    }

    #[test]
    fn a_named_best_lap_counts_beside_a_single_one_too_short() {
        let entry = past_entry(1, Some(anna()), (20, 3.9), &[0.2, 4.1]);
        let results = past(vec![race(ResultKind::Race, DAY_1, vec![entry])]);
        assert_eq!(best_with(&results, &usual(), 1), Some(3.9));
    }

    #[test]
    fn short_laps_measured_here_or_elsewhere_count() {
        let short = entry(1, Some(anna()), &[0.5, 4.1]);
        let mut results = saved(vec![race(ResultKind::Race, DAY_1, vec![short])]);
        assert_eq!(best_with(&results, &usual(), 1), Some(0.5));
        results[0].imported = true;
        let runs = super::run_facts(&results, 50, &usual(), &OwnTracks::default());
        let anna = driver_statistics(&runs, &all(), 1, None).unwrap();
        assert_eq!(anna.best_laps[0].time_s, 0.5);
    }

    #[test]
    fn a_past_result_from_another_installation_keeps_its_best_lap() {
        let mut results = saved(vec![race(
            ResultKind::Race,
            DAY_1,
            vec![past_entry(1, Some(anna()), (20, 4.2), &[])],
        )]);
        results[0].imported = true;
        let runs = run_facts(&results, 50);
        let anna = driver_statistics(&runs, &all(), 1, None).unwrap();
        assert_eq!(anna.best_laps[0].time_s, 4.2);
        assert!(anna.best_laps[0].track.id.starts_with(FOREIGN_TRACK));
    }

    #[test]
    fn a_series_filter_counts_only_its_runs() {
        let runs = run_facts(
            &saved(vec![
                race(
                    ResultKind::Race,
                    DAY_1,
                    vec![entry(1, Some(anna()), &[4.0])],
                ),
                race(
                    ResultKind::Race,
                    DAY_2,
                    vec![entry(1, Some(anna()), &[4.0])],
                ),
            ]),
            50,
        );
        let series = StatisticsFilter {
            runs: Some(["run-1".to_owned()].into()),
            ..all()
        };
        assert_eq!(
            driver_statistics(&runs, &series, 1, None)
                .unwrap()
                .figures
                .races,
            1
        );
        assert_eq!(figures_of(&runs, 1).races, 2);
    }

    #[test]
    fn wins_and_podiums_come_from_races_not_practice_or_heats() {
        let laps = [4.0, 4.1];
        let runs = run_facts(
            &saved(vec![
                race(
                    ResultKind::Race,
                    DAY_1,
                    vec![
                        entry(1, Some(anna()), &laps),
                        entry(2, Some(ben()), &laps),
                        entry(3, Some(cleo()), &laps),
                    ],
                ),
                race(
                    ResultKind::Practice,
                    DAY_1,
                    vec![entry(1, Some(ben()), &laps), entry(2, Some(anna()), &laps)],
                ),
                race(
                    ResultKind::Heat,
                    DAY_2,
                    vec![entry(1, Some(ben()), &laps), entry(2, Some(anna()), &laps)],
                ),
                race(
                    ResultKind::Meeting,
                    DAY_2,
                    vec![entry(1, Some(ben()), &[]), entry(2, Some(anna()), &[])],
                ),
            ]),
            50,
        );
        let anna = figures_of(&runs, 1);
        assert_eq!(
            (anna.races, anna.wins, anna.podiums, anna.laps),
            (2, 1, 2, 6),
            "{anna:?}"
        );
        let ben = figures_of(&runs, 2);
        assert_eq!((ben.races, ben.wins, ben.podiums), (2, 1, 2));
        let cleo = figures_of(&runs, 3);
        assert_eq!((cleo.races, cleo.wins, cleo.podiums), (1, 0, 1));
    }

    #[test]
    fn a_race_of_one_driver_is_no_win() {
        let runs = run_facts(
            &saved(vec![race(
                ResultKind::Race,
                DAY_1,
                vec![entry(1, Some(anna()), &[4.0])],
            )]),
            50,
        );
        let anna = figures_of(&runs, 1);
        assert_eq!(
            (anna.races, anna.wins, anna.podiums, anna.laps),
            (1, 0, 0, 1)
        );
    }

    #[test]
    fn the_disqualified_drive_without_a_place_and_the_rest_move_up() {
        let mut first = entry(3, Some(anna()), &[3.0, 3.0]);
        first.disqualified = true;
        let runs = run_facts(
            &saved(vec![race(
                ResultKind::Race,
                DAY_1,
                vec![
                    entry(1, Some(ben()), &[4.0]),
                    entry(2, Some(cleo()), &[4.5]),
                    first,
                ],
            )]),
            50,
        );
        let figures = figures_of(&runs, 1);
        assert_eq!(
            (
                figures.races,
                figures.disqualified,
                figures.wins,
                figures.podiums,
                figures.laps
            ),
            (1, 1, 0, 0, 2)
        );
        // Their laps are no best laps.
        assert!(
            driver_statistics(&runs, &all(), 1, None)
                .unwrap()
                .best_laps
                .is_empty()
        );
        // Saved results place the disqualified last; one placed before
        // the others would not hold them back.
        let mut early = entry(1, Some(anna()), &[3.0]);
        early.disqualified = true;
        let runs = run_facts(
            &saved(vec![race(
                ResultKind::Race,
                DAY_1,
                vec![
                    early,
                    entry(2, Some(ben()), &[4.0]),
                    entry(3, Some(cleo()), &[4.5]),
                ],
            )]),
            50,
        );
        assert_eq!(figures_of(&runs, 2).wins, 1);
        assert_eq!(figures_of(&runs, 3).podiums, 1);
    }

    #[test]
    fn a_team_place_counts_for_every_driver_and_laps_for_who_drove_them() {
        let mut team = entry(1, Some(anna()), &[4.0, 3.9, 4.2]);
        team.team = Some(ResultTeam {
            id: Some(9),
            name: "Red".to_owned(),
            short_name: "RED".to_owned(),
        });
        team.drivers = vec![anna(), ben()];
        team.lap_drivers = vec![1, 2, 2];
        let runs = run_facts(
            &saved(vec![race(
                ResultKind::Race,
                DAY_1,
                vec![team, entry(2, Some(cleo()), &[4.5])],
            )]),
            50,
        );
        let anna = figures_of(&runs, 1);
        assert_eq!(
            (
                anna.races,
                anna.races_in_team,
                anna.wins,
                anna.wins_in_team,
                anna.laps
            ),
            (1, 1, 1, 1, 1)
        );
        let ben_stats = driver_statistics(&runs, &all(), 2, None).unwrap();
        assert_eq!(
            (ben_stats.figures.wins_in_team, ben_stats.figures.laps),
            (1, 2)
        );
        assert_eq!(ben_stats.best_laps[0].time_s, 3.9);
        assert_eq!(ben_stats.teams[0].team.name, "Red");
        // Driving in a team rates no consistency of one driver.
        assert!(ben_stats.consistency.is_empty());

        let team = team_statistics(&runs, &all(), 9, None).unwrap();
        assert_eq!(
            (team.figures.races, team.figures.wins, team.figures.laps),
            (1, 1, 3)
        );
        assert_eq!(team.best_laps[0].time_s, 3.9);
        assert_eq!(team.best_laps[0].driver.as_ref().unwrap().name, "Ben");
        assert_eq!(
            team.drivers
                .iter()
                .map(|used| (used.driver.name.as_str(), used.races, used.laps))
                .collect::<Vec<_>>(),
            [("Ben", 1, 2), ("Anna", 1, 1)]
        );

        let overview = overview(&runs, &all());
        assert_eq!(overview.teams[0].team.id, 9);
        assert_eq!(overview.teams[0].figures.wins, 1);
        // A team put together for the run has no statistics of its own.
        assert_eq!(overview.teams.len(), 1);
    }

    #[test]
    fn cars_count_their_races_laps_and_drivers() {
        let mut second = entry(1, Some(ben()), &[3.8]);
        second.car = Some(car(1));
        let runs = run_facts(
            &saved(vec![
                race(
                    ResultKind::Race,
                    DAY_1,
                    vec![
                        entry(1, Some(anna()), &[4.0, 4.1]),
                        entry(2, Some(ben()), &[4.4]),
                    ],
                ),
                race(ResultKind::Practice, DAY_2, vec![second]),
            ]),
            50,
        );
        let car = car_statistics(&runs, &all(), 1, None).unwrap();
        assert_eq!(car.car.name, "Car 1");
        assert_eq!(
            (car.figures.races, car.figures.wins, car.figures.laps),
            (1, 1, 3)
        );
        assert_eq!(car.best_laps[0].time_s, 3.8);
        assert_eq!(car.best_laps[0].driver.as_ref().unwrap().name, "Ben");
        assert_eq!(
            car.drivers
                .iter()
                .map(|used| (used.driver.name.as_str(), used.races, used.laps))
                .collect::<Vec<_>>(),
            [("Anna", 1, 2), ("Ben", 0, 1)]
        );
        let anna = driver_statistics(&runs, &all(), 1, None).unwrap();
        assert_eq!(anna.cars[0].car.id, 1);
        assert_eq!((anna.cars[0].races, anna.cars[0].laps), (1, 2));
    }

    #[test]
    fn best_laps_come_per_track_and_run_and_lane() {
        let mut elsewhere = race(
            ResultKind::Qualifying,
            DAY_2,
            vec![entry(2, Some(anna()), &[5.0, 4.9])],
        );
        elsewhere.track = ResultTrack::named("club", "Club");
        let runs = run_facts(
            &saved(vec![
                race(
                    ResultKind::Practice,
                    DAY_1,
                    vec![entry(1, Some(anna()), &[4.2, 4.1])],
                ),
                race(
                    ResultKind::Practice,
                    DAY_2,
                    vec![entry(3, Some(anna()), &[4.0, 4.3])],
                ),
                elsewhere,
            ]),
            50,
        );
        let anna = driver_statistics(&runs, &all(), 1, None).unwrap();
        assert_eq!(
            anna.best_laps
                .iter()
                .map(|lap| (lap.track.name.as_str(), lap.time_s, lap.lane))
                .collect::<Vec<_>>(),
            [("Club", 4.9, Some(2)), ("Home", 4.0, Some(3))]
        );
        assert_eq!(
            anna.laps
                .iter()
                .map(|point| (point.track.as_str(), point.result, point.lane, point.time_s))
                .collect::<Vec<_>>(),
            [
                ("home", 1, Some(1), 4.1),
                ("home", 2, Some(3), 4.0),
                ("club", 3, Some(2), 4.9)
            ]
        );
    }

    #[test]
    fn a_best_lap_names_its_run_as_the_results_do() {
        use crate::results::{ResultHeat, ResultRound};
        let mut heat = race(
            ResultKind::Heat,
            DAY_1,
            vec![entry(1, Some(anna()), &[4.2, 4.1])],
        );
        heat.heat = Some(ResultHeat {
            number: 3,
            round: ResultRound::Heats,
        });
        let mut results = saved(vec![
            heat,
            race(
                ResultKind::Practice,
                DAY_2,
                vec![entry(2, Some(anna()), &[4.5])],
            ),
        ]);
        results[0].name = Some("Club race".to_owned());
        let runs = run_facts(&results, 50);
        let lap = &driver_statistics(&runs[..1], &all(), 1, None)
            .unwrap()
            .best_laps[0];
        assert_eq!(lap.name.as_deref(), Some("Club race"));
        assert_eq!(lap.kind, ResultKind::Heat);
        assert_eq!(
            lap.heat,
            Some(ResultHeat {
                number: 3,
                round: ResultRound::Heats,
            })
        );
        assert!(!lap.mini);
        let lap = &driver_statistics(&runs[1..], &all(), 1, None)
            .unwrap()
            .best_laps[0];
        assert_eq!(lap.name, None);
        assert_eq!(lap.kind, ResultKind::Practice);
        assert_eq!(lap.heat, None);
    }

    #[test]
    fn filters_take_a_period_and_a_track() {
        let runs = run_facts(
            &saved(vec![
                race(
                    ResultKind::Race,
                    DAY_1,
                    vec![
                        entry(1, Some(anna()), &[4.0]),
                        entry(2, Some(ben()), &[4.4]),
                    ],
                ),
                race(
                    ResultKind::Race,
                    DAY_2,
                    vec![
                        entry(1, Some(ben()), &[4.0]),
                        entry(2, Some(anna()), &[4.4]),
                    ],
                ),
            ]),
            50,
        );
        let since = StatisticsFilter {
            from: Some("2026-03-05T00:00:00Z".to_owned()),
            ..all()
        };
        assert_eq!(
            driver_statistics(&runs, &since, 1, None)
                .unwrap()
                .figures
                .wins,
            0
        );
        let until = StatisticsFilter {
            to: Some(DAY_2.to_owned()),
            ..all()
        };
        assert_eq!(
            driver_statistics(&runs, &until, 1, None)
                .unwrap()
                .figures
                .wins,
            1
        );
        let other = StatisticsFilter {
            track: Some("club".to_owned()),
            ..all()
        };
        let overview = overview(&runs, &other);
        assert!(overview.drivers.is_empty());
        // Every track is offered whatever the filter.
        assert_eq!(overview.tracks.len(), 1);
        // Best laps only with one track.
        let home = StatisticsFilter {
            track: Some("home".to_owned()),
            ..all()
        };
        let rows = super::overview(&runs, &home).drivers;
        assert_eq!(rows[0].best_lap_s, Some(4.0));
        assert_eq!(super::overview(&runs, &all()).drivers[0].best_lap_s, None);
    }

    #[test]
    fn the_overview_lists_the_most_successful_first() {
        let runs = run_facts(
            &saved(vec![race(
                ResultKind::Race,
                DAY_1,
                vec![
                    entry(1, Some(cleo()), &[4.0]),
                    entry(2, Some(anna()), &[4.4]),
                    entry(3, Some(ben()), &[4.4]),
                ],
            )]),
            50,
        );
        let overview = overview(&runs, &all());
        assert_eq!(
            overview
                .drivers
                .iter()
                .map(|row| row.driver.name.as_str())
                .collect::<Vec<_>>(),
            ["Cleo", "Anna", "Ben"]
        );
        assert_eq!(overview.cars.len(), 3);
    }

    #[test]
    fn names_are_those_of_the_newest_result() {
        let runs = run_facts(
            &saved(vec![
                race(
                    ResultKind::Practice,
                    DAY_1,
                    vec![entry(1, Some(anna()), &[4.0])],
                ),
                race(
                    ResultKind::Practice,
                    DAY_2,
                    vec![entry(1, Some(driver(1, "Anna Berg")), &[4.0])],
                ),
            ]),
            50,
        );
        assert_eq!(
            driver_statistics(&runs, &all(), 1, None)
                .unwrap()
                .driver
                .name,
            "Anna Berg"
        );
        // Unknown to the results: as known, else none.
        assert_eq!(
            driver_statistics(&runs, &all(), 5, Some(driver(5, "Eve")))
                .unwrap()
                .figures,
            Figures::default()
        );
        assert!(driver_statistics(&runs, &all(), 5, None).is_none());
    }

    #[test]
    fn consistency_is_rated_per_run_of_a_single_driver() {
        let laps = [5.0, 4.0, 4.2, 4.0, 4.2, 4.0, 4.2];
        let runs = run_facts(
            &saved(vec![
                race(
                    ResultKind::Practice,
                    DAY_1,
                    vec![entry(1, Some(anna()), &laps)],
                ),
                race(
                    ResultKind::Practice,
                    DAY_2,
                    vec![entry(1, Some(anna()), &laps[..3])],
                ),
            ]),
            50,
        );
        let anna = driver_statistics(&runs, &all(), 1, None).unwrap();
        assert_eq!(anna.consistency.len(), 1);
        assert_eq!(anna.consistency[0].spread_s, 0.1);
        assert_eq!(anna.consistency[0].kind, ResultKind::Practice);
    }

    #[test]
    fn the_duel_counts_who_came_first_in_shared_races() {
        let mut out = entry(3, Some(anna()), &[4.0]);
        out.disqualified = true;
        let mut team = entry(1, Some(ben()), &[4.0]);
        team.drivers = vec![ben(), anna()];
        let runs = run_facts(
            &saved(vec![
                race(
                    ResultKind::Race,
                    DAY_1,
                    vec![
                        entry(1, Some(anna()), &[4.0]),
                        entry(2, Some(ben()), &[4.4]),
                    ],
                ),
                race(
                    ResultKind::Race,
                    DAY_1,
                    vec![
                        entry(1, Some(ben()), &[4.0]),
                        entry(2, Some(cleo()), &[4.4]),
                        out,
                    ],
                ),
                // Practice is no race; nor is a race without the other.
                race(
                    ResultKind::Practice,
                    DAY_2,
                    vec![
                        entry(1, Some(ben()), &[4.0]),
                        entry(2, Some(anna()), &[4.4]),
                    ],
                ),
                race(
                    ResultKind::Race,
                    DAY_2,
                    vec![
                        entry(1, Some(ben()), &[4.0]),
                        entry(2, Some(cleo()), &[4.4]),
                    ],
                ),
                // In the same team: no duel.
                race(
                    ResultKind::Race,
                    DAY_2,
                    vec![team, entry(2, Some(cleo()), &[4.4])],
                ),
                race(
                    ResultKind::Meeting,
                    DAY_2,
                    vec![entry(1, Some(anna()), &[]), entry(2, Some(ben()), &[])],
                ),
            ]),
            50,
        );
        assert_eq!(
            duel(&runs, &all(), 1, 2),
            Duel {
                races: 3,
                first_ahead: 2,
                second_ahead: 1
            }
        );
        assert_eq!(duel(&runs, &all(), 2, 1).second_ahead, 2);
    }

    /// `entry` with the reaction time `reaction_s` at the start.
    fn reacting(mut entry: ResultEntry, reaction_s: f64) -> ResultEntry {
        entry.reaction_s = Some(reaction_s);
        entry
    }

    fn reactions(figures: &Figures) -> (Option<f64>, Option<f64>) {
        (figures.best_reaction_s, figures.mean_reaction_s)
    }

    #[test]
    fn reaction_times_come_from_races_heats_and_qualifying_not_the_overall_result() {
        let mut mini = race(
            ResultKind::Race,
            DAY_2,
            vec![reacting(entry(1, Some(anna()), &[4.0]), 0.5)],
        );
        mini.mini = true;
        let runs = run_facts(
            &saved(vec![
                race(
                    ResultKind::Race,
                    DAY_1,
                    vec![
                        reacting(entry(1, Some(anna()), &[4.0]), 0.375),
                        reacting(entry(2, Some(ben()), &[4.4]), 0.75),
                    ],
                ),
                race(
                    ResultKind::Heat,
                    DAY_1,
                    vec![reacting(entry(1, Some(anna()), &[4.0]), 0.25)],
                ),
                race(
                    ResultKind::Qualifying,
                    DAY_2,
                    vec![reacting(entry(1, Some(anna()), &[4.0]), 0.375)],
                ),
                mini,
                // The overall result repeats its heats.
                race(
                    ResultKind::Meeting,
                    DAY_2,
                    vec![reacting(entry(1, Some(anna()), &[]), 0.125)],
                ),
                race(
                    ResultKind::Practice,
                    DAY_2,
                    vec![reacting(entry(1, Some(anna()), &[4.0]), 0.125)],
                ),
            ]),
            50,
        );
        assert_eq!(reactions(&figures_of(&runs, 1)), (Some(0.25), Some(0.375)));
        assert_eq!(reactions(&figures_of(&runs, 2)), (Some(0.75), Some(0.75)));
        // Cars count the reactions of the starts they made.
        let car = car_statistics(&runs, &all(), 2, None).unwrap();
        assert_eq!(reactions(&car.figures), (Some(0.75), Some(0.75)));
        let overview = overview(&runs, &all());
        let anna = overview
            .drivers
            .iter()
            .find(|row| row.driver.id == 1)
            .unwrap();
        assert_eq!(reactions(&anna.figures), (Some(0.25), Some(0.375)));
        let car = overview.cars.iter().find(|row| row.car.id == 1).unwrap();
        assert_eq!(reactions(&car.figures), (Some(0.25), Some(0.375)));
    }

    #[test]
    fn a_team_reaction_counts_for_the_driver_who_started() {
        let mut team = reacting(entry(1, Some(ben()), &[4.0, 3.9]), 0.25);
        team.team = Some(ResultTeam {
            id: Some(9),
            name: "Red".to_owned(),
            short_name: "RED".to_owned(),
        });
        team.drivers = vec![anna(), ben()];
        team.lap_drivers = vec![2, 1];
        let runs = run_facts(
            &saved(vec![race(
                ResultKind::Race,
                DAY_1,
                vec![team, reacting(entry(2, Some(cleo()), &[4.5]), 0.5)],
            )]),
            50,
        );
        assert_eq!(reactions(&figures_of(&runs, 2)), (Some(0.25), Some(0.25)));
        assert_eq!(reactions(&figures_of(&runs, 1)), (None, None));
        let team = team_statistics(&runs, &all(), 9, None).unwrap();
        assert_eq!(reactions(&team.figures), (Some(0.25), Some(0.25)));
        let overview = overview(&runs, &all());
        assert_eq!(
            reactions(&overview.teams[0].figures),
            (Some(0.25), Some(0.25))
        );
        let anna = overview
            .drivers
            .iter()
            .find(|row| row.driver.id == 1)
            .unwrap();
        assert_eq!(reactions(&anna.figures), (None, None));
    }

    #[test]
    fn reaction_times_of_imported_results_do_not_count() {
        let mut results = saved(vec![
            race(
                ResultKind::Race,
                DAY_1,
                vec![reacting(entry(1, Some(anna()), &[4.0]), 0.25)],
            ),
            race(
                ResultKind::Race,
                DAY_2,
                vec![reacting(entry(1, Some(anna()), &[3.0]), 0.0)],
            ),
        ]);
        // Another installation's sensors and start light time otherwise.
        results[1].imported = true;
        let runs = run_facts(&results, 50);
        assert_eq!(figures_of(&runs, 1).races, 2);
        assert_eq!(reactions(&figures_of(&runs, 1)), (Some(0.25), Some(0.25)));
        let car = car_statistics(&runs, &all(), 1, None).unwrap();
        assert_eq!(reactions(&car.figures), (Some(0.25), Some(0.25)));
    }

    #[test]
    fn reaction_times_follow_the_filter_and_leave_out_the_disqualified() {
        let mut out = reacting(entry(2, Some(anna()), &[4.0]), 0.125);
        out.disqualified = true;
        let mut elsewhere = race(
            ResultKind::Race,
            DAY_2,
            vec![reacting(entry(1, Some(anna()), &[4.0]), 0.75)],
        );
        elsewhere.track = ResultTrack::named("club", "Club");
        let runs = run_facts(
            &saved(vec![
                race(
                    ResultKind::Race,
                    DAY_1,
                    vec![reacting(entry(1, Some(anna()), &[4.0]), 0.25)],
                ),
                race(
                    ResultKind::Race,
                    DAY_1,
                    vec![entry(1, Some(ben()), &[4.0]), out],
                ),
                elsewhere,
            ]),
            50,
        );
        assert_eq!(reactions(&figures_of(&runs, 1)), (Some(0.25), Some(0.5)));
        let of = |filter: StatisticsFilter| {
            reactions(&driver_statistics(&runs, &filter, 1, None).unwrap().figures)
        };
        let since = StatisticsFilter {
            from: Some("2026-03-05T00:00:00Z".to_owned()),
            ..all()
        };
        assert_eq!(of(since), (Some(0.75), Some(0.75)));
        let home = StatisticsFilter {
            track: Some("home".to_owned()),
            ..all()
        };
        assert_eq!(of(home), (Some(0.25), Some(0.25)));
        let series = StatisticsFilter {
            runs: Some(["run-2".to_owned()].into()),
            ..all()
        };
        assert_eq!(of(series), (Some(0.75), Some(0.75)));
        let nothing = StatisticsFilter {
            runs: Some(["run-1".to_owned()].into()),
            ..all()
        };
        assert_eq!(of(nothing), (None, None));
    }

    #[test]
    fn instants_are_taken_in_utc_as_results_keep_them() {
        assert_eq!(
            utc_instant("2026-12-16T09:30:00Z").as_deref(),
            Some("2026-12-16T09:30:00Z")
        );
        assert_eq!(
            utc_instant("2026-12-16T09:30:00.123Z").as_deref(),
            Some("2026-12-16T09:30:00Z")
        );
        for wrong in [
            "",
            "2026-12-16",
            "2026-12-16T09:30:00",
            "2026-12-16T09:30:00+01:00",
            "2026-13-16T09:30:00Z",
            "2026-12-16T24:30:00Z",
            "2026-12-16T09:30:00.Z",
            "x026-12-16T09:30:00Z",
        ] {
            assert_eq!(utc_instant(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn results_saved_by_older_versions_count() {
        // As the first versions wrote them: no team, lap drivers, timed
        // laps, pit stops or ranking.
        let entry = |position: usize, id: i64, name: &str, laps: &str| {
            format!(
                r#"{{"position": {position}, "lane": {position},
                    "driver": {{"id": {id}, "name": "{name}", "short_name": "XXX"}},
                    "car": null, "laps": 3, "time_s": 12.5, "best_lap_s": 4.0,
                    "penalty_s": 0.0, "finished": true, "heats": null,
                    "lap_times_s": {laps}}}"#
            )
        };
        let document = format!(
            r#"{{"format": "slotpilot.result", "version": 1, "kind": "race", "heat": null,
                "started_at": "2026-12-13T17:50:22Z", "ended_at": "2026-12-13T17:55:22Z",
                "track": {{"id": "home", "name": "Home"}},
                "race_profile": {{"id": "laps", "name": "Laps"}},
                "length": {{"kind": "laps", "laps": 3}},
                "entries": [{}, {}], "events": []}}"#,
            entry(1, 1, "Anna", "[4.2, 4.0, 4.3]"),
            entry(2, 2, "Ben", "[4.4, 4.1, 4.5]")
        );
        let result: RaceResult = serde_json::from_str(&document).unwrap();
        let runs = run_facts(&saved(vec![result]), 50);
        let anna = driver_statistics(&runs, &all(), 1, None).unwrap();
        assert_eq!(
            (anna.figures.races, anna.figures.wins, anna.figures.laps),
            (1, 1, 3)
        );
        assert_eq!(anna.best_laps[0].time_s, 4.0);
        // Saved before reaction times were kept: none.
        assert_eq!(reactions(&anna.figures), (None, None));
        assert_eq!(duel(&runs, &all(), 2, 1).second_ahead, 1);
    }

    #[test]
    fn drivers_last_drove_in_any_run_alone_or_in_a_team() {
        let mut team = entry(1, Some(anna()), &[9.0]);
        team.drivers = vec![anna(), ben()];
        let runs = run_facts(
            &saved(vec![
                race(ResultKind::Practice, DAY_2, vec![team]),
                race(
                    ResultKind::Race,
                    DAY_1,
                    vec![entry(1, Some(ben()), &[9.0]), entry(2, Some(cleo()), &[])],
                ),
            ]),
            10,
        );
        let last: Vec<_> = last_driven(&runs).into_iter().collect();
        assert_eq!(last, [(1, DAY_2), (2, DAY_2), (3, DAY_1)]);
    }

    #[test]
    fn laps_are_those_the_result_counts() {
        // Known only as a number, some without a time, some taken off.
        let mut number = entry(1, Some(anna()), &[]);
        number.laps = 30;
        let mut some = entry(2, Some(ben()), &[5.0, 5.0]);
        some.laps = 3;
        let mut fewer = entry(3, Some(cleo()), &[5.0, 4.0, 5.0]);
        fewer.laps = 2;
        let results = saved(vec![race(
            ResultKind::Race,
            DAY_1,
            vec![number, some, fewer],
        )]);
        let facts = run_facts(&results, 0);
        let laps: Vec<usize> = facts[0].entries.iter().map(EntryFacts::laps).collect();
        assert_eq!(laps, [30, 3, 2]);
        assert_eq!(facts[0].entries[0].drove[0].best_s, None);
    }

    #[test]
    fn a_race_day_of_the_past_counts_by_its_heats_and_in_its_time() {
        let entries = || {
            vec![
                entry(1, Some(anna()), &[5.0]),
                entry(2, Some(ben()), &[6.0]),
            ]
        };
        let mut results = saved(vec![
            race(ResultKind::Race, DAY_2, entries()),
            race(ResultKind::Race, DAY_1, entries()),
            race(ResultKind::Meeting, DAY_1, entries()),
        ]);
        for result in &mut results[1..] {
            result.past = Some(crate::results::Past {
                import: 1,
                records_from_ms: None,
            });
        }
        let facts = run_facts(&results, 0);
        let order: Vec<i64> = facts.iter().map(|run| run.result).collect();
        assert_eq!(order, [2, 1]);
    }

    #[test]
    fn a_series_with_a_race_day_of_the_past_counts_its_heats() {
        let race_until = |ended_at: &str, who: Vec<ResultDriver>| {
            let entries = (1..).zip(who);
            let entries = entries.map(|(place, who)| entry(place, Some(who), &[5.0]));
            let mut race = race(ResultKind::Race, "2026-03-01T17:00:00Z", entries.collect());
            race.ended_at = ended_at.to_owned();
            race
        };
        let mut day = race_until("2026-03-01T19:00:00Z", vec![anna(), ben()]);
        day.kind = ResultKind::Meeting;
        let mut results = saved(vec![
            race_until("2026-03-01T17:10:00Z", vec![anna(), ben()]),
            race_until("2026-03-01T19:00:00Z", vec![ben()]),
            // With somebody who is not in the standings, and later.
            race_until("2026-03-01T18:00:00Z", vec![ben(), cleo()]),
            race_until("2026-03-01T19:00:01Z", vec![anna(), ben()]),
            // Driven here.
            race_until("2026-03-01T17:10:00Z", vec![anna(), ben()]),
            day,
        ]);
        for index in [0, 1, 2, 3, 5] {
            results[index].past = Some(crate::results::Past {
                import: 1,
                records_from_ms: None,
            });
        }
        let series = StatisticsFilter {
            runs: Some(["run-5".to_owned()].into()),
            ..all()
        };
        let facts = run_facts(&results, 0);
        let counted = facts.iter().filter(|run| series.includes(run));
        let counted: Vec<i64> = counted.map(|run| run.result).collect();
        assert_eq!(counted, [1, 2]);
    }
}
