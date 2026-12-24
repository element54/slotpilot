//! How much went on at the track: laps, races, race days, drivers and the
//! way driven, how the laps spread over the months, who drove most and won
//! most in a row, and the most the track has seen.
//!
//! Where the numbers come from:
//! - The laps of the track are those of the lap log ([`LapSums`]), whatever
//!   became of them, by when they ended, with those deleted since that only
//!   the day totals have.
//! - The laps of a driver are those the results count, by when the run
//!   began, as in the [statistics](crate::statistics). They are the counted
//!   laps of the lap log, and stay when that is deleted.
//! - Races, places and wins come from the results as the statistics take
//!   them ([`RunFacts`]). Results of another installation and runs on the
//!   simulator were not driven on this track and are left out.
//!
//! [`ActivitySource`] holds what is counted, for the service to keep until
//! it changes; [`ActivitySource::activity`] counts it for a filter.

#[cfg(test)]
pub(crate) mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde::Serialize;

use crate::calendar::{Day, LocalTime, Period, utc_text};
use crate::lap_log::{LapKind, LapSums, utc_millis};
use crate::results::{ResultDriver, ResultKind, ResultProfile};
use crate::statistics::{EntryFacts, Names, RunFacts, StatisticsFilter};

/// How many rows a list of the best has at most.
const LISTED: usize = 10;
/// From how many wins in a row on it is a streak.
const STREAK: usize = 2;
/// The course of the laps goes by month up to so many, else by year.
const MONTHS_SHOWN: i64 = 36;
/// Years without laps are listed up to so many: a computer's clock that was
/// wrong makes no endless list.
const YEARS_SHOWN: i64 = 200;

/// How long the lanes of each track profile are today, by its id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaneLengths(BTreeMap<String, Vec<Option<u32>>>);

impl FromIterator<(String, Vec<Option<u32>>)> for LaneLengths {
    /// From the id of each track profile and its lanes' lengths in
    /// millimetres.
    fn from_iter<T: IntoIterator<Item = (String, Vec<Option<u32>>)>>(tracks: T) -> Self {
        Self(tracks.into_iter().collect())
    }
}

impl LaneLengths {
    /// How long `lane` (counting from 1) of `track` is, by `then`, the
    /// lengths of the lanes as the laps were driven, else today; if neither
    /// has it, the mean of the lanes known, and that it is only that.
    pub(crate) fn of(
        &self,
        track: Option<&str>,
        lane: Option<usize>,
        then: &[Option<u32>],
    ) -> Option<(u32, bool)> {
        let today = track.and_then(|track| self.0.get(track));
        let today = today.map_or(&[][..], Vec::as_slice);
        let of_lane = |lengths: &[Option<u32>]| *lengths.get(lane?.checked_sub(1)?)?;
        if let Some(mm) = of_lane(then).or_else(|| of_lane(today)) {
            return Some((mm, false));
        }
        Some((mean(then).or_else(|| mean(today))?, true))
    }
}

/// The mean of the lengths known.
fn mean(lengths: &[Option<u32>]) -> Option<u32> {
    let known: Vec<u64> = lengths.iter().flatten().map(|&mm| mm.into()).collect();
    let count = known.len() as u64;
    let mean = (known.iter().sum::<u64>() + count / 2).checked_div(count)?;
    u32::try_from(mean).ok()
}

/// The way driven in laps.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityDistance))]
pub struct Distance {
    /// In millimetres; `null` if no length of any of the lanes is known.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub mm: Option<u64>,
    /// Laps on a lane whose length is not known are in it, with the mean of
    /// the track's lanes.
    pub approximate: bool,
    /// Laps that are not in it, as no length of their track is known.
    pub laps_without: u64,
}

impl Distance {
    /// Nothing driven yet.
    fn none() -> Self {
        Self {
            mm: Some(0),
            ..Self::default()
        }
    }

    /// Adds `laps` on a lane of `length`, which may be only a mean.
    fn add(&mut self, laps: u64, length: Option<(u32, bool)>) {
        if laps == 0 {
            return;
        }
        match length {
            Some((mm, mean)) => {
                self.add_mm(laps.saturating_mul(mm.into()));
                self.approximate |= mean;
            }
            None => {
                self.laps_without += laps;
                self.mm = self.mm.filter(|&mm| mm > 0);
            }
        }
    }

    fn add_mm(&mut self, mm: u64) {
        if mm > 0 {
            self.mm = Some(self.mm.unwrap_or(0).saturating_add(mm));
        }
    }
}

/// What to count.
#[derive(Debug, Clone, Default)]
pub struct ActivityQuery {
    /// The period, track and series.
    pub filter: StatisticsFilter,
    /// The period by name, if `filter` has its instants from there.
    pub period: Option<Period>,
    /// The time in Unix seconds.
    pub now: i64,
}

/// A period in Unix seconds: from its begin to before its end.
type Span = (Option<i64>, Option<i64>);

fn span(filter: &StatisticsFilter) -> Span {
    let seconds = |text: &Option<String>| Some(utc_millis(text.as_ref()?)? / 1_000);
    (seconds(&filter.from), seconds(&filter.to))
}

impl ActivityQuery {
    /// The period to compare with: the one before of the same length, of
    /// one still running as much as has passed of it. `None` if it has no
    /// begin or none of it has passed.
    fn before(&self, time: &LocalTime) -> Option<(i64, i64)> {
        let today = time.day(self.now);
        if let Some(period) = self.period {
            let (first, end) = period.days_before(today);
            return Some((time.begins(first), time.begins(end)));
        }
        let (from, to) = span(&self.filter);
        let from = from?;
        if from >= self.now || to.is_some_and(|to| to <= from) {
            return None;
        }
        // In whole days, which the change of the clocks makes longer or
        // shorter.
        let midnight = |at: i64| Some(time.day(at)).filter(|&day| time.begins(day) == at);
        let whole = match to {
            Some(to) => midnight(from).zip(midnight(to).map(Some)),
            None => midnight(from).map(|first| (first, None)),
        };
        if let Some((first, end)) = whole {
            let passed = today.0 + 1 - first.0;
            let days = end.map_or(passed, |end| end.0 - first.0);
            let before = Day(first.0 - days);
            let until = Day(before.0 + days.min(passed));
            return Some((time.begins(before), time.begins(until)));
        }
        let passed = self.now - from;
        let length = to.map_or(passed, |to| to - from);
        Some((from - length, from - length + length.min(passed)))
    }
}

/// The first and last day of a period, by the calendar of the service's
/// time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityDays))]
pub struct Days {
    /// `2026-12-24`; `null` for everything since the beginning.
    #[cfg_attr(feature = "openapi", schema(value_type = Option<String>, required = true))]
    pub first: Option<Day>,
    /// Today for a period still running; `null` for everything until now.
    #[cfg_attr(feature = "openapi", schema(value_type = Option<String>, required = true))]
    pub last: Option<Day>,
}

/// How much went on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityTotals))]
pub struct Totals {
    /// Every lap driven on the track: of races, qualifying and practice,
    /// also of runs thrown away, and laps driven without a run.
    pub laps: u64,
    /// The way driven in them.
    pub distance: Distance,
    /// Races, mini races and races in heats as a whole.
    pub races: usize,
    /// Days with a race or a heat of one.
    pub race_days: usize,
    /// Drivers with a race or a lap in the results.
    pub drivers: usize,
}

/// The period before, to compare with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityBefore))]
pub struct Before {
    pub days: Days,
    pub totals: Totals,
}

/// What a point of the course of the laps is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityUnit))]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Month,
    Year,
}

/// The laps of a month or year.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityPoint))]
pub struct Point {
    /// `2026-12`, or `2026` for a year.
    pub period: String,
    /// Laps of practice and qualifying.
    pub training: u64,
    /// Laps of races, heats and mini races.
    pub races: u64,
    /// Laps driven without a run.
    pub free: u64,
}

/// How the laps spread over the period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityCourse))]
pub struct Course {
    /// Months, or years for more than three of them.
    pub unit: Unit,
    /// Oldest first, those without laps between them included.
    pub points: Vec<Point>,
}

/// Wins of a driver in a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct WinningStreak {
    pub wins: usize,
    /// Those of them in a team.
    pub wins_in_team: usize,
    /// The days of the first and the last of them.
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub first: Day,
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub last: Day,
    /// The driver has not lost a race since, in the period.
    pub running: bool,
}

/// How much one driver did.
#[derive(Debug, Clone, PartialEq)]
pub struct DriverActivity {
    /// As the newest result names them.
    pub driver: ResultDriver,
    /// The laps the results count for them.
    pub laps: u64,
    pub distance: Distance,
    pub races: usize,
    pub race_days: usize,
    /// The longest; of equal ones the first.
    pub streak: Option<WinningStreak>,
}

/// A driver among those with the most laps.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityLapsRow))]
pub struct LapsRow {
    /// Drivers with as many share a place.
    pub place: usize,
    pub driver: ResultDriver,
    pub laps: u64,
    pub distance: Distance,
}

/// A driver among those with the most race days.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityRaceDaysRow))]
pub struct RaceDaysRow {
    /// Drivers with as many share a place.
    pub place: usize,
    pub driver: ResultDriver,
    pub race_days: usize,
    pub races: usize,
}

/// A driver among those with the most wins in a row.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityStreakRow))]
pub struct StreakRow {
    /// Drivers with as many share a place.
    pub place: usize,
    pub driver: ResultDriver,
    pub streak: WinningStreak,
}

/// The day with the most laps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityBusiestDay))]
pub struct BusiestDay {
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub day: Day,
    pub laps: u64,
}

/// A race, to title and link it as the results do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityRace))]
pub struct Race {
    /// The id of the saved result.
    pub result: i64,
    pub kind: ResultKind,
    /// A mini race, set up without a race profile.
    pub mini: bool,
    /// The name race control gave the run, if any.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub name: Option<String>,
    /// When it began, in UTC.
    pub started_at: String,
    pub track: ResultProfile,
}

/// The race with the most starters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityMostStarters))]
pub struct MostStarters {
    pub race: Race,
    /// A team is one starter.
    pub starters: usize,
}

/// Who drove in a race; neither if that is not known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityStarter))]
pub struct Starter {
    /// The driver, of a team the one who started.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub driver: Option<ResultDriver>,
    /// The name of the team.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub team: Option<String>,
}

/// The race whose first two were closest.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ActivityClosestFinish))]
pub struct ClosestFinish {
    pub race: Race,
    /// The time between them, in seconds, after as many laps.
    pub gap_s: f64,
    pub laps: usize,
    pub first: Starter,
    pub second: Starter,
}

/// How much went on at the track in a period.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Activity {
    pub days: Days,
    pub totals: Totals,
    /// The period before of the same length: for a month or year the one
    /// before, for one still running as many days of it as have begun.
    /// `null` without a begin.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub before: Option<Before>,
    pub course: Course,
    /// The ten with the most laps in the results, practice and qualifying
    /// included.
    pub most_laps: Vec<LapsRow>,
    /// The ten with the most days with a race.
    pub most_race_days: Vec<RaceDaysRow>,
    /// The ten with the most wins in a row, two at least, in races of more
    /// than one starter.
    pub winning_streaks: Vec<StreakRow>,
    /// The day with the most laps, of equal ones the first.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub busiest_day: Option<BusiestDay>,
    /// The race with the most starters, two at least; of equal ones the
    /// first.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub most_starters: Option<MostStarters>,
    /// The race with the least time between the first two after as many
    /// laps, of equal ones the first; only of races that laps and time
    /// decide and whose times are known.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub closest_finish: Option<ClosestFinish>,
}

/// What is counted: the facts of the results and the laps of the log.
pub struct ActivitySource {
    facts: Arc<Vec<RunFacts>>,
    laps: LapSums,
    /// The runs driven on this track, oldest first.
    runs: Vec<OwnRun>,
    /// The first day with a lap in the log.
    first_day: Option<Day>,
    names: BTreeMap<i64, ResultDriver>,
}

/// A run driven on this track.
pub(crate) struct OwnRun {
    /// Its place in the facts.
    fact: usize,
    /// The local day it began.
    pub day: Day,
    /// Its place in the drives of the log.
    drive: Option<usize>,
    /// The day is one of races: a race or a heat; not the overall result
    /// of heats, which have days of their own.
    pub race_day: bool,
}

/// Laps of the track that a filter lets through.
struct Driven<'a> {
    day: Day,
    kind: LapKind,
    track: Option<&'a str>,
    lane: Option<usize>,
    laps: u64,
    /// The length of the lane then, and of all lanes.
    length_mm: Option<u32>,
    then: &'a [Option<u32>],
    /// For laps deleted: the way in those whose length was known, and how
    /// many others there are.
    deleted: Option<(u64, u64)>,
}

/// The laps of the track in a period, added up.
struct TrackLaps {
    laps: u64,
    distance: Distance,
    /// By day: training, races and free driving.
    days: BTreeMap<Day, [u64; 3]>,
}

/// What is added up of a driver.
struct Tally {
    laps: u64,
    distance: Distance,
    races: usize,
    race_days: HashSet<Day>,
    longest: Option<WinningStreak>,
    current: Option<WinningStreak>,
}

impl Tally {
    fn new() -> Self {
        Self {
            laps: 0,
            distance: Distance::none(),
            races: 0,
            race_days: HashSet::new(),
            longest: None,
            current: None,
        }
    }

    /// Counts a race of more than one starter on `day`: won, and whether in
    /// a team, or not.
    fn raced(&mut self, day: Day, won: Option<bool>) {
        let Some(in_team) = won else {
            self.current = None;
            return;
        };
        let current = self.current.get_or_insert(WinningStreak {
            wins: 0,
            wins_in_team: 0,
            first: day,
            last: day,
            running: true,
        });
        current.wins += 1;
        current.wins_in_team += usize::from(in_team);
        current.last = day;
        if self.longest.is_none_or(|held| current.wins > held.wins) {
            self.longest = Some(*current);
        }
    }

    fn streak(&self) -> Option<WinningStreak> {
        self.longest.map(|longest| WinningStreak {
            running: self.current == Some(longest),
            ..longest
        })
    }
}

impl ActivitySource {
    /// Whether `other` was put together from the very same results.
    pub fn same_results(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.facts, &other.facts)
    }

    /// From the facts of the saved results, oldest first, and the lap log.
    pub fn new(facts: Arc<Vec<RunFacts>>, laps: LapSums, time: &LocalTime) -> Self {
        let mut of_result = HashMap::new();
        let mut of_run = HashMap::new();
        for (index, drive) in laps.drives.iter().enumerate() {
            match (drive.result, &drive.run) {
                (Some(result), _) => {
                    of_result.insert(result, index);
                }
                (None, Some(run)) => {
                    of_run.insert(run.as_str(), index);
                }
                (None, None) => {}
            }
        }
        // The overall result of a race in heats is always left out, so its
        // heats tell whether it was on the simulator.
        let simulated: HashSet<&str> = facts
            .iter()
            .filter(|run| run.kind != ResultKind::Meeting && laps.left_out.contains(&run.result))
            .map(|run| run.run.as_str())
            .collect();
        let in_heats: HashSet<&str> = facts
            .iter()
            .filter(|run| run.kind == ResultKind::Heat && !run.imported)
            .map(|run| run.run.as_str())
            .collect();
        let mut days = time.days();
        let runs = facts
            .iter()
            .enumerate()
            .filter(|(_, run)| !run.imported && !simulated.contains(run.run.as_str()))
            .map(|(fact, run)| OwnRun {
                fact,
                day: days.day(utc_millis(&run.started_at).unwrap_or(0) / 1_000),
                // Practice of the past has no result, only laps.
                drive: match run.result {
                    0 => of_run.get(run.run.as_str()).copied(),
                    result => of_result.get(&result).copied(),
                },
                race_day: match run.kind {
                    ResultKind::Race | ResultKind::Heat => true,
                    ResultKind::Meeting => !in_heats.contains(run.run.as_str()),
                    ResultKind::Practice | ResultKind::Qualifying => false,
                },
            })
            .collect();
        let first_day = (laps.laps.iter().map(|sum| sum.day))
            .chain(laps.deleted.iter().map(|sum| sum.day))
            .min();
        Self {
            names: Names::of(&facts).drivers,
            runs,
            first_day,
            laps,
            facts,
        }
    }

    /// The laps of the log.
    pub(crate) fn laps(&self) -> &LapSums {
        &self.laps
    }

    /// Everyone in the results as the newest names them, with the year of
    /// birth only where two share a name.
    pub(crate) fn names(&self) -> &BTreeMap<i64, ResultDriver> {
        &self.names
    }

    /// The runs `filter` lets through, oldest first.
    pub(crate) fn runs<'a>(
        &'a self,
        filter: &'a StatisticsFilter,
    ) -> impl Iterator<Item = (&'a OwnRun, &'a RunFacts)> {
        self.runs
            .iter()
            .map(|own| (own, &self.facts[own.fact]))
            .filter(|(_, run)| filter.includes(run))
    }

    /// How long the lanes were in the drive at `index`.
    fn then(&self, index: usize) -> &[Option<u32>] {
        &self.laps.drives[index].lane_lengths_mm
    }

    /// Every lap of the track `filter` lets through.
    fn driven<'a>(
        &'a self,
        filter: &'a StatisticsFilter,
        time: &LocalTime,
        mut each: impl FnMut(Driven<'a>),
    ) {
        let (from, to) = span(filter);
        let in_track = |track: &Option<String>| filter.track.is_none() || filter.track == *track;
        // The runs of the series, by those its results name.
        let runs: Option<HashSet<&str>> = filter.runs.as_ref().map(|runs| {
            let of_series = |run: &&RunFacts| run.runs().any(|run| runs.contains(run));
            let known = self.facts.iter().filter(of_series);
            let known = known.map(|run| run.run.as_str());
            known.chain(runs.iter().map(String::as_str)).collect()
        });
        let drives: Vec<bool> = (self.laps.drives.iter())
            .map(|drive| {
                let run = || drive.run.as_deref();
                in_track(&drive.track)
                    && runs
                        .as_ref()
                        .is_none_or(|runs| run().is_some_and(|run| runs.contains(run)))
            })
            .collect();
        for sum in &self.laps.laps {
            if !drives[sum.drive]
                || from.is_some_and(|from| sum.at < from)
                || to.is_some_and(|to| sum.at >= to)
            {
                continue;
            }
            let drive = &self.laps.drives[sum.drive];
            each(Driven {
                day: sum.day,
                kind: drive.kind,
                track: drive.track.as_deref(),
                lane: sum.lane,
                laps: sum.laps,
                length_mm: sum.length_mm,
                then: &drive.lane_lengths_mm,
                deleted: None,
            });
        }
        if runs.is_none() {
            let (from, to) = (
                from.map(|from| time.day(from)),
                to.map(|to| time.day(to - 1)),
            );
            for sum in &self.laps.deleted {
                if in_track(&sum.track)
                    && from.is_none_or(|from| sum.day >= from)
                    && to.is_none_or(|to| sum.day <= to)
                {
                    each(Driven {
                        day: sum.day,
                        kind: sum.kind,
                        track: sum.track.as_deref(),
                        lane: sum.lane,
                        laps: sum.laps,
                        length_mm: None,
                        then: sum.drive.map_or(&[], |drive| self.then(drive)),
                        deleted: Some((sum.distance_mm, sum.without_length)),
                    });
                }
            }
            return;
        }
        // Of laps deleted the day totals do not know the run; its result
        // still has those that counted.
        for (own, run) in self.runs(filter) {
            let Some(index) = own.drive.filter(|&index| drives[index]) else {
                continue;
            };
            let drive = &self.laps.drives[index];
            if !drive.laps_deleted {
                continue;
            }
            for entry in &run.entries {
                each(Driven {
                    day: own.day,
                    kind: drive.kind,
                    track: drive.track.as_deref(),
                    lane: entry.lane,
                    laps: entry.total_laps as u64,
                    length_mm: None,
                    then: &drive.lane_lengths_mm,
                    deleted: None,
                });
            }
        }
    }

    fn track_laps(
        &self,
        filter: &StatisticsFilter,
        lengths: &LaneLengths,
        time: &LocalTime,
    ) -> TrackLaps {
        let mut sum = TrackLaps {
            laps: 0,
            distance: Distance::none(),
            days: BTreeMap::new(),
        };
        self.driven(filter, time, |driven| {
            sum.laps += driven.laps;
            let group = match driven.kind {
                LapKind::Practice | LapKind::Qualifying => 0,
                LapKind::Race | LapKind::Mini => 1,
                LapKind::Free => 2,
            };
            sum.days.entry(driven.day).or_default()[group] += driven.laps;
            let (mm, without) = driven.deleted.unwrap_or((0, driven.laps));
            sum.distance.add_mm(mm);
            let length = match driven.length_mm {
                Some(mm) => Some((mm, false)),
                None => lengths.of(driven.track, driven.lane, driven.then),
            };
            sum.distance.add(without, length);
        });
        sum
    }

    /// How much each driver did in the runs `filter` lets through.
    pub fn drivers(&self, filter: &StatisticsFilter, lengths: &LaneLengths) -> Vec<DriverActivity> {
        let mut drivers: BTreeMap<i64, Tally> = BTreeMap::new();
        for (own, run) in self.runs(filter) {
            let raced = run.race || run.kind == ResultKind::Heat;
            // Who took part, in how many entries, and whether they won, alone
            // or in a team.
            let mut people: BTreeMap<i64, (usize, Option<bool>)> = BTreeMap::new();
            for entry in &run.entries {
                for person in entry.people().filter(|_| raced) {
                    let won = (entry.place == Some(1)).then_some(!entry.members.is_empty());
                    let held = people.entry(person.id).or_default();
                    *held = (held.0 + 1, held.1.or(won));
                }
                for drove in &entry.drove {
                    let Some(driver) = drove.driver.as_ref().filter(|_| drove.laps > 0) else {
                        continue;
                    };
                    let laps = drove.laps as u64;
                    let tally = drivers.entry(driver.id).or_insert_with(Tally::new);
                    tally.laps += laps;
                    let then = own.drive.map_or(&[][..], |drive| self.then(drive));
                    let length = lengths.of(Some(&run.track.id), entry.lane, then);
                    tally.distance.add(laps, length);
                }
            }
            for (id, (entries, won)) in people {
                let tally = drivers.entry(id).or_insert_with(Tally::new);
                if own.race_day {
                    tally.race_days.insert(own.day);
                }
                if run.race {
                    // As the statistics count somebody on two lanes.
                    tally.races += entries;
                    if run.entries.len() > 1 {
                        tally.raced(own.day, won);
                    }
                }
            }
        }
        drivers
            .into_iter()
            .map(|(id, tally)| DriverActivity {
                driver: self.names[&id].clone(),
                laps: tally.laps,
                distance: tally.distance,
                races: tally.races,
                race_days: tally.race_days.len(),
                streak: tally.streak(),
            })
            .collect()
    }

    fn totals(
        &self,
        filter: &StatisticsFilter,
        laps: &TrackLaps,
        drivers: &[DriverActivity],
    ) -> Totals {
        let race_days = self.runs(filter).filter(|(own, _)| own.race_day);
        Totals {
            laps: laps.laps,
            distance: laps.distance,
            races: self.runs(filter).filter(|(_, run)| run.race).count(),
            race_days: race_days
                .map(|(own, _)| own.day)
                .collect::<HashSet<_>>()
                .len(),
            drivers: drivers.len(),
        }
    }

    /// The race with the most starters `filter` lets through.
    pub fn most_starters(&self, filter: &StatisticsFilter) -> Option<MostStarters> {
        let races = self.runs(filter).map(|(_, run)| run);
        // Of equal ones the last found counts, so they go backwards.
        let races: Vec<&RunFacts> = races.filter(|run| run.race).collect();
        let most = races.iter().rev().max_by_key(|run| run.entries.len())?;
        (most.entries.len() > 1).then(|| MostStarters {
            race: race_of(most),
            starters: most.entries.len(),
        })
    }

    /// The race `filter` lets through whose first two were closest.
    pub fn closest_finish(&self, filter: &StatisticsFilter) -> Option<ClosestFinish> {
        let (_, (gap_ms, first, second), run) = self
            .runs(filter)
            .enumerate()
            .filter_map(|(at, (_, run))| Some((at, finish(run)?, run)))
            .min_by_key(|&(at, (gap_ms, ..), _)| (gap_ms, at))?;
        Some(ClosestFinish {
            race: race_of(run),
            gap_s: gap_ms as f64 / 1_000.0,
            laps: first.total_laps,
            first: starter_of(first),
            second: starter_of(second),
        })
    }

    /// The activity `query` asks for, with the lanes as long as `lengths`
    /// says where the log does not know.
    pub fn activity(
        &self,
        query: &ActivityQuery,
        lengths: &LaneLengths,
        time: &LocalTime,
    ) -> Activity {
        let filter = &query.filter;
        let laps = self.track_laps(filter, lengths, time);
        let mut drivers = self.drivers(filter, lengths);
        drivers.sort_by(|a, b| {
            (a.driver.name.cmp(&b.driver.name)).then(a.driver.id.cmp(&b.driver.id))
        });
        let before = query.before(time).map(|(from, to)| {
            let filter = StatisticsFilter {
                from: Some(utc_text(from)),
                to: Some(utc_text(to)),
                ..filter.clone()
            };
            let laps = self.track_laps(&filter, lengths, time);
            let drivers = self.drivers(&filter, lengths);
            Before {
                days: Days {
                    first: Some(time.day(from)),
                    last: Some(time.day(to - 1)),
                },
                totals: self.totals(&filter, &laps, &drivers),
            }
        });
        let (from, to) = span(filter);
        let today = time.day(query.now);
        let first = from.map(|from| time.day(from));
        let days = Days {
            first,
            last: match to {
                Some(to) => Some(time.day(to - 1)),
                None => first.map(|first| first.max(today)),
            },
        };
        let mut busiest_day: Option<BusiestDay> = None;
        for (&day, groups) in &laps.days {
            let laps = groups.iter().sum();
            if laps > busiest_day.map_or(0, |held| held.laps) {
                busiest_day = Some(BusiestDay { day, laps });
            }
        }
        Activity {
            days,
            totals: self.totals(filter, &laps, &drivers),
            before,
            course: self.course(days, today, &laps.days),
            most_laps: best(&drivers, |row| Some(row.laps).filter(|&laps| laps > 0))
                .map(|(place, row)| LapsRow {
                    place,
                    driver: row.driver.clone(),
                    laps: row.laps,
                    distance: row.distance,
                })
                .collect(),
            most_race_days: best(&drivers, |row| Some(row.race_days).filter(|&days| days > 0))
                .map(|(place, row)| RaceDaysRow {
                    place,
                    driver: row.driver.clone(),
                    race_days: row.race_days,
                    races: row.races,
                })
                .collect(),
            winning_streaks: best(&drivers, |row| {
                row.streak.map(|s| s.wins).filter(|&wins| wins >= STREAK)
            })
            .filter_map(|(place, row)| {
                Some(StreakRow {
                    place,
                    driver: row.driver.clone(),
                    streak: row.streak?,
                })
            })
            .collect(),
            busiest_day,
            most_starters: self.most_starters(filter),
            closest_finish: self.closest_finish(filter),
        }
    }

    /// The laps of each day by month or year: from the begin of the period,
    /// but at the earliest from the first lap ever, to its end or today;
    /// without a begin from its first lap, without an end to its last.
    fn course(&self, period: Days, today: Day, days: &BTreeMap<Day, [u64; 3]>) -> Course {
        let mut months: BTreeMap<i64, [u64; 3]> = BTreeMap::new();
        for (day, laps) in days {
            let held = months.entry(day.month()).or_default();
            for (held, laps) in held.iter_mut().zip(laps) {
                *held += laps;
            }
        }
        let shown = (period.first.max(self.first_day), period.last);
        if let (Some(first), true) = (shown.0, period.first.is_some()) {
            let last = shown.1.unwrap_or(today).min(today);
            if self.first_day.is_some() && first <= last {
                months.entry(first.month()).or_default();
            }
        }
        if let (Some(last), false) = (shown.1, months.is_empty()) {
            months.entry(last.min(today).month()).or_default();
        }
        let ends = |months: &BTreeMap<i64, [u64; 3]>| {
            Some((*months.first_key_value()?.0, *months.last_key_value()?.0))
        };
        let Some((first, last)) = ends(&months) else {
            return Course {
                unit: Unit::Month,
                points: Vec::new(),
            };
        };
        let unit = if last - first < MONTHS_SHOWN {
            Unit::Month
        } else {
            Unit::Year
        };
        let mut sums: BTreeMap<i64, [u64; 3]> = BTreeMap::new();
        if unit == Unit::Month {
            sums = months;
            for month in first..=last {
                sums.entry(month).or_default();
            }
        } else {
            for (month, laps) in months {
                let held = sums.entry(month.div_euclid(12)).or_default();
                for (held, laps) in held.iter_mut().zip(laps) {
                    *held += laps;
                }
            }
            let (first, last) = (first.div_euclid(12), last.div_euclid(12));
            if last - first < YEARS_SHOWN {
                for year in first..=last {
                    sums.entry(year).or_default();
                }
            }
        }
        let points = sums.into_iter().map(|(at, [training, races, free])| Point {
            period: match unit {
                Unit::Month => format!("{:04}-{:02}", at.div_euclid(12), at.rem_euclid(12) + 1),
                Unit::Year => format!("{at:04}"),
            },
            training,
            races,
            free,
        });
        Course {
            unit,
            points: points.collect(),
        }
    }
}

/// The first ten of `rows` by `value`, the most first and else in their
/// order, without those that have none, each with its place.
fn best<T, V: Ord + Copy>(
    rows: &[T],
    value: impl Fn(&T) -> Option<V>,
) -> impl Iterator<Item = (usize, &T)> {
    let mut valued: Vec<(V, &T)> = rows
        .iter()
        .filter_map(|row| Some((value(row)?, row)))
        .collect();
    valued.sort_by_key(|&(value, _)| std::cmp::Reverse(value));
    valued.truncate(LISTED);
    let places: Vec<usize> = valued
        .iter()
        .map(|(value, _)| 1 + valued.partition_point(|(other, _)| other > value))
        .collect();
    places
        .into_iter()
        .zip(valued.into_iter().map(|(_, row)| row))
}

fn race_of(run: &RunFacts) -> Race {
    Race {
        result: run.result,
        kind: run.kind,
        mini: run.mini,
        name: run.name.clone(),
        started_at: run.started_at.clone(),
        track: run.track.clone(),
    }
}

pub(crate) fn starter_of(entry: &EntryFacts) -> Starter {
    Starter {
        driver: entry.driver.clone(),
        team: entry.team_name.clone(),
    }
}

/// The first two of a race and the milliseconds between them, if it tells:
/// it goes by laps and time, both have as many laps and total times, and
/// the times are in the order of the places.
pub(crate) fn finish(run: &RunFacts) -> Option<(i64, &EntryFacts, &EntryFacts)> {
    if !run.race || !run.by_distance {
        return None;
    }
    let placed = |place: usize| run.entries.iter().find(|entry| entry.place == Some(place));
    let (first, second) = (placed(1)?, placed(2)?);
    if first.total_laps == 0 || first.total_laps != second.total_laps {
        return None;
    }
    let gap_ms = ((second.total_s? - first.total_s?) * 1_000.0).round();
    (gap_ms >= 0.0).then_some((gap_ms as i64, first, second))
}
