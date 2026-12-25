//! Fun facts for the slide show: how far the cars drove and what that is as
//! far as, anniversaries, what happened on this day years ago, rivals, the
//! lucky lane and more.
//!
//! [`fun_facts`] finds those that fit today, with a quiz question
//! ([`Quiz`]) about those that suit it; [`FactRotation`] says which are
//! on. Each kind is a function in a file of this module, listed in
//! [`KINDS`], with the least data it needs beside it as constants. It gives
//! values, never sentences: those are the UI's.
//!
//! Rules of all of them:
//! - They count as the [activity](crate::activity) and the
//!   [statistics](crate::statistics) do, so no two pages disagree; results
//!   of other installations and runs on the simulator are out.
//! - Nobody is shown up: no facts on who is last, slowest or punished.
//! - Whoever is not known, or goes by a stand-in like "Guest 2", is never
//!   named ([`Known::career`]).
//! - Implausibly short laps are never the most of anything. A lap is too
//!   short if it took less than half of what laps usually take on its track
//!   (`UsualLaps::shortest_ms`).
//! - What an import does not know (lanes, clock times, lap times) is not
//!   claimed.

mod distance;
mod drivers;
mod known;
mod laps;
mod milestones;
#[cfg(test)]
mod moment_tests;
mod moments;
mod past_days;
mod quiz;
#[cfg(test)]
mod quiz_tests;
mod races;
mod rotation;
#[cfg(test)]
mod tests;
mod track;

use serde::Serialize;

use crate::activity::{ActivitySource, LaneLengths, Starter};
use crate::calendar::{Day, LocalTime};
use crate::lap_log::LapPlace;
use crate::results::{ResultDriver, ResultProfile};
use known::Known;

pub use distance::{Comparison, ComparisonPlace, ScaledDistance};
pub use milestones::MilestoneOf;
pub use quiz::{Quiz, QuizAnswer};
pub use rotation::{FactRotation, Round, Wanted};

/// How many facts of a kind a day has at most, so that a kind that fits
/// many drivers does not crowd out the others.
const A_DAY: usize = 3;

/// A fun fact: its kind with its values.
///
/// `track` is only given if laps were driven on more than one.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FunFact {
    /// The way driven, and what it is as far as.
    Distance {
        /// Whose; `null` for all cars together.
        #[cfg_attr(feature = "openapi", schema(required = true))]
        driver: Option<ResultDriver>,
        /// Only that of this year; `null` for all ever driven.
        #[cfg_attr(feature = "openapi", schema(required = true))]
        year: Option<i64>,
        metres: u64,
        /// The length of some laps is a mean or not known.
        approximate: bool,
        comparison: Comparison,
        /// The way at the size of the original, if the scale is known.
        #[cfg_attr(feature = "openapi", schema(required = true))]
        scaled: Option<ScaledDistance>,
    },
    /// A round number of laps, races or wins, just reached or soon to come.
    Milestone {
        of: MilestoneOf,
        /// Whose; `null` for those of the track.
        #[cfg_attr(feature = "openapi", schema(required = true))]
        driver: Option<ResultDriver>,
        number: u64,
        /// When it was reached; `null` if it is still to come.
        #[cfg_attr(feature = "openapi", schema(value_type = Option<String>, required = true))]
        day: Option<Day>,
        /// How many are left to it; 0 once reached.
        remaining: u64,
    },
    /// A race day this day of the year, years ago.
    OnThisDay {
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        years: i64,
        races: usize,
        laps: u64,
        /// Who alone won most races that day, and how many.
        #[cfg_attr(feature = "openapi", schema(required = true))]
        winner: Option<ResultDriver>,
        wins: usize,
        /// The first race day known.
        first: bool,
    },
    /// A driver's first race, this day of the year, years ago.
    FirstRace {
        driver: ResultDriver,
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        years: i64,
        /// All their races until today.
        races: usize,
    },
    /// The day with the most laps.
    BusiestDay {
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        laps: u64,
    },
    /// The race with the most starters.
    MostStarters {
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        starters: usize,
    },
    /// The most wins of a driver in a row.
    WinningStreak {
        driver: ResultDriver,
        wins: usize,
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        first: Day,
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        last: Day,
        /// It has not ended.
        running: bool,
    },
    /// The most laps of a driver on a day.
    MostLapsInADay {
        driver: ResultDriver,
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        laps: u64,
    },
    /// The race whose first two were closest.
    PhotoFinish {
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        /// The time between them, in seconds.
        gap_s: f64,
        laps: usize,
        /// Who they were; both `null` if one of them is not known.
        #[cfg_attr(feature = "openapi", schema(required = true))]
        first: Option<Starter>,
        #[cfg_attr(feature = "openapi", schema(required = true))]
        second: Option<Starter>,
    },
    /// Two drivers who often met, with about as many races for each. The
    /// one with more comes first.
    Rivals {
        first: ResultDriver,
        second: ResultDriver,
        races: usize,
        first_ahead: usize,
        second_ahead: usize,
        /// Their first race against each other.
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        since: Day,
    },
    /// A driver most often ahead of one who wins races as well.
    Nemesis {
        winner: ResultDriver,
        other: ResultDriver,
        races: usize,
        winner_ahead: usize,
        /// How many races the other has won.
        other_wins: usize,
    },
    /// The lane a driver drove most by far.
    FavouriteLane {
        driver: ResultDriver,
        #[cfg_attr(feature = "openapi", schema(required = true))]
        track: Option<ResultProfile>,
        lane: usize,
        /// Their share of laps on it, in percent.
        percent: u64,
    },
    /// Whose best lap on a track got better most in a month.
    MostImproved {
        driver: ResultDriver,
        #[cfg_attr(feature = "openapi", schema(required = true))]
        track: Option<ResultProfile>,
        /// `2026-12`.
        month: String,
        before_s: f64,
        now_s: f64,
    },
    /// A driver back after a long break.
    Comeback {
        driver: ResultDriver,
        /// The last race day before it and the first after.
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        left: Day,
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        back: Day,
        /// The race days of the driver since, that of the return included.
        race_days: usize,
    },
    /// Who was there on most race days.
    MostLoyal {
        driver: ResultDriver,
        race_days: usize,
        /// Of so many of the track.
        of: usize,
        /// In the last 12 months; else ever.
        last_year: bool,
    },
    /// Drivers with the same best lap to the thousandth.
    LapTwins {
        /// Two or three.
        drivers: Vec<ResultDriver>,
        #[cfg_attr(feature = "openapi", schema(required = true))]
        track: Option<ResultProfile>,
        time_s: f64,
    },
    /// The lane with the highest share of wins.
    LuckyLane {
        #[cfg_attr(feature = "openapi", schema(required = true))]
        track: Option<ResultProfile>,
        lane: usize,
        wins: usize,
        /// The races somebody started on it.
        races: usize,
    },
    /// How long the laps took one after the other.
    DrivingTime { seconds: u64 },
    /// When most goes on.
    BusiestTime {
        /// 1 for Monday to 7 for Sunday.
        weekday: i64,
        /// Its share of all laps, in percent.
        percent: u64,
        /// The hour with the most laps on that weekday, 0 to 23; `null` if
        /// the clock of too few laps is known.
        #[cfg_attr(feature = "openapi", schema(required = true))]
        hour: Option<i64>,
    },
    /// How fast the cars are on average, at the size of the original.
    ScaledSpeed {
        /// Of the model.
        metres_per_s: f64,
        /// The denominator of 1:n.
        scale: u32,
        approximate: bool,
    },
    /// What happens on average in a minute of a race.
    SixtySeconds {
        laps: f64,
        /// `null` if a length is not known.
        #[cfg_attr(feature = "openapi", schema(required = true))]
        metres: Option<u64>,
        approximate: bool,
    },
    /// When a lap with a round number was driven.
    RoundLap {
        number: u64,
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        /// `null` if the order of the laps that day is not known.
        #[cfg_attr(feature = "openapi", schema(required = true))]
        lane: Option<usize>,
        /// Only with the lane.
        #[cfg_attr(feature = "openapi", schema(required = true))]
        track: Option<ResultProfile>,
    },
    /// The minute with the most laps in a run.
    BusiestMinute {
        /// When it began, in UTC.
        at: String,
        laps: u64,
        /// How many lanes they were on.
        lanes: usize,
    },
    /// The lane most laps were driven on.
    MostDrivenLane {
        #[cfg_attr(feature = "openapi", schema(required = true))]
        track: Option<ResultProfile>,
        lane: usize,
        laps: u64,
        percent: u64,
    },
    /// The longest a lane was driven on without a minute off.
    LongestDrive {
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        #[cfg_attr(feature = "openapi", schema(required = true))]
        track: Option<ResultProfile>,
        lane: usize,
        /// About how long.
        minutes: u64,
        laps: u64,
    },
    /// The most places gained in a race driven with SlotPilot since the end
    /// of the first lap.
    CatchUp {
        who: Starter,
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        /// It was a heat of a race in heats.
        heat: bool,
        /// The place after the first lap and in the result.
        from: usize,
        to: usize,
    },
    /// The race in which the lead changed most often.
    LeadChanges {
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        heat: bool,
        changes: usize,
        starters: usize,
    },
    /// Who won most races without ever giving the lead away.
    StartToFinish { driver: ResultDriver, wins: usize },
    /// The fastest reaction to the green of a race, without a false start:
    /// until the first pass at a sensor.
    FastestReaction {
        driver: ResultDriver,
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        #[cfg_attr(feature = "openapi", schema(required = true))]
        track: Option<ResultProfile>,
        time_s: f64,
    },
    /// The race paused most often, chaos among it.
    ChaosRecord {
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        heat: bool,
        /// How often it was paused and went on.
        pauses: usize,
        /// How often of that by a chaos button at the track.
        chaos: usize,
    },
    /// The longest race without a pause, chaos or a lost connection.
    UndisturbedRace {
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        heat: bool,
        seconds: u64,
    },
    /// The shortest pit stop with new tires or at least half a tank taken.
    FastestPitStop {
        who: Starter,
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        stood_s: f64,
        /// The fuel taken in, in percent of a full tank; 0 without.
        fuel: u64,
        /// It got new tires.
        tires: bool,
    },
    /// The least fuel left at the finish after refuelling on the way.
    LastDrop {
        who: Starter,
        #[cfg_attr(feature = "openapi", schema(value_type = String))]
        day: Day,
        heat: bool,
        /// Of a full tank.
        percent: f64,
    },
    /// Who won most of the races it rained in.
    RainKing {
        driver: ResultDriver,
        wins: usize,
        /// All races it rained in.
        races: usize,
    },
}

/// A fact of the day.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// The name of its kind, one of [`KINDS`].
    pub kind: &'static str,
    /// The same as long as it is about the same, whatever its numbers.
    pub id: String,
    pub fact: FunFact,
    /// The question about it, if it suits one.
    pub quiz: Option<Quiz>,
}

/// What the facts are found in.
pub struct FactSource<'a> {
    pub activity: &'a ActivitySource,
    /// How long the lanes are today.
    pub lengths: &'a LaneLengths,
    /// The scale of the cars as the denominator of 1:n, if all have the
    /// same ([`one_scale`]).
    pub scale: Option<u32>,
    /// The time in Unix seconds.
    pub now: i64,
    pub time: &'a LocalTime,
    /// The laps that ended in the minute beginning at a time, in turn;
    /// empty if that cannot be told.
    pub laps_in_minute: &'a dyn Fn(i64) -> Vec<LapPlace>,
}

/// What a kind gives: facts, each with what it is about (a driver's id, a
/// year), unique in its kind.
type Facts = Vec<(String, FunFact)>;

/// What finds the facts of a kind.
type Find = fn(&Known) -> Facts;

/// Every kind: its name and what finds its facts.
const KINDS: [(&str, Find); 34] = [
    ("distance", distance::distance),
    ("milestone", milestones::milestone),
    ("on_this_day", past_days::on_this_day),
    ("first_race", past_days::first_race),
    ("busiest_day", track::busiest_day),
    ("most_starters", races::most_starters),
    ("winning_streak", races::winning_streak),
    ("most_laps_in_a_day", drivers::most_laps_in_a_day),
    ("photo_finish", races::photo_finish),
    ("rivals", races::rivals),
    ("nemesis", races::nemesis),
    ("favourite_lane", drivers::favourite_lane),
    ("most_improved", drivers::most_improved),
    ("comeback", drivers::comeback),
    ("most_loyal", drivers::most_loyal),
    ("lap_twins", drivers::lap_twins),
    ("lucky_lane", races::lucky_lane),
    ("driving_time", track::driving_time),
    ("busiest_time", track::busiest_time),
    ("scaled_speed", track::scaled_speed),
    ("sixty_seconds", track::sixty_seconds),
    ("round_lap", laps::round_lap),
    ("busiest_minute", laps::busiest_minute),
    ("most_driven_lane", laps::most_driven_lane),
    ("longest_drive", laps::longest_drive),
    ("catch_up", moments::catch_up),
    ("lead_changes", moments::lead_changes),
    ("start_to_finish", moments::start_to_finish),
    ("fastest_reaction", moments::fastest_reaction),
    ("chaos_record", moments::chaos_record),
    ("undisturbed_race", moments::undisturbed_race),
    ("fastest_pit_stop", moments::fastest_pit_stop),
    ("last_drop", moments::last_drop),
    ("rain_king", moments::rain_king),
];

/// The facts that fit today, in the order of the day: another one each day,
/// those of a kind spread evenly over it.
pub fn fun_facts(source: &FactSource) -> Vec<Found> {
    let known = Known::new(source);
    let mut placed: Vec<(f64, Found)> = Vec::new();
    for (kind, find) in KINDS {
        let mut facts = find(&known);
        // Of many, others each day.
        facts.sort_by_cached_key(|(about, _)| known.chance(&format!("{kind}/{about}")));
        facts.truncate(A_DAY);
        let count = facts.len() as f64;
        let begin = known.chance(kind) as f64 / u64::MAX as f64;
        placed.extend(facts.into_iter().enumerate().map(|(index, (about, fact))| {
            let id = format!("{kind}/{about}");
            let mut found = Found {
                kind,
                id,
                fact,
                quiz: None,
            };
            found.quiz = quiz::quiz(&known, &found);
            ((index as f64 + begin) / count, found)
        }));
    }
    placed.sort_by(|a, b| a.0.total_cmp(&b.0));
    placed.into_iter().map(|(_, found)| found).collect()
}

/// The scale every car has: the one all of `scales` give, those of the
/// race profiles and cars that have one; `None` if there are several or
/// none.
pub fn one_scale(scales: impl IntoIterator<Item = Option<u32>>) -> Option<u32> {
    let mut scales = scales.into_iter().flatten();
    let first = scales.next()?;
    scales.all(|scale| scale == first).then_some(first)
}

/// `part` of `all` in percent, rounded.
fn percent(part: u64, all: u64) -> u64 {
    (part * 200 + all) / (all * 2).max(1)
}

/// The only one of `rows` with the highest `value`; `None` if two share it.
fn alone_on_top<T, V: PartialOrd>(
    rows: impl IntoIterator<Item = T>,
    value: impl Fn(&T) -> V,
) -> Option<T> {
    let mut best: Option<(V, T)> = None;
    let mut shared = false;
    for row in rows {
        let at = value(&row);
        match &best {
            Some((held, _)) if at < *held => {}
            Some((held, _)) if at == *held => shared = true,
            _ => {
                best = Some((at, row));
                shared = false;
            }
        }
    }
    best.filter(|_| !shared).map(|(_, row)| row)
}
