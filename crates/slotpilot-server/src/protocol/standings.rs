//! The standings of a run, with the lap under way, gaps, knock-outs,
//! consistency and the next driver change.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Mode {
    Laps { laps: usize },
    Time { duration_ms: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Standing)]
pub struct StandingDto {
    pub lane: usize,
    pub laps: usize,
    #[schema(required = true)]
    pub last_lap_ms: Option<u64>,
    #[schema(required = true)]
    pub best_lap_ms: Option<u64>,
    /// The driver has driven the run to its end; false for one who had not
    /// when race control ended it. In qualifying one at a time it stays true
    /// after the driver's run, and is false for those still to come.
    pub finished: bool,
    #[schema(required = true)]
    pub gap: Option<GapDto>,
    /// The tank, in a race with fuel.
    #[schema(required = true)]
    pub fuel: Option<FuelDto>,
    /// The tires, in a race with tire wear; missing without.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub tires: Option<TiresDto>,
    /// Penalty time added to the driver's total, in ms.
    pub penalty_ms: u64,
    /// The times of the last laps, oldest first, at most
    /// `RECENT_LAPS`; the last is timed lap `timed_laps`.
    pub recent_laps_ms: Vec<u64>,
    /// The laps that have a time, as corrected; `recent_laps_ms` ends
    /// with the last of them. Unlike `laps`, penalties take none off and
    /// laps added by hand do not count.
    pub timed_laps: usize,
    /// The laps, counting from 1 as `timed_laps` counts them, whose times
    /// say nothing about the driving: begun in the heat before, or
    /// completed rolling out after the time of a race ending with the metre
    /// lap. They count, but are no best lap; missing without any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub laps_off_pace: Vec<usize>,
    /// The number of the best lap (`best_lap_ms`) among the timed laps,
    /// counted from 1 as `timed_laps` counts them; of equal times the
    /// first. Missing without a best lap.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub best_lap_number: Option<usize>,
    /// The best lap before the last one, to show how the last lap compares;
    /// `None` before the second lap.
    #[schema(required = true)]
    pub previous_best_lap_ms: Option<u64>,
    /// Laps taken off by penalties; `laps` is without them. In
    /// qualifying, the best laps struck.
    pub laps_deducted: usize,
    pub disqualified: bool,
    /// A stop-and-go still to serve.
    #[schema(required = true)]
    pub stop_and_go: Option<StopAndGoDto>,
    /// Pit stops made in the run (the heat).
    pub pit_stops: usize,
    /// Pit stops the race profile still requires; `None` without such a
    /// rule, outside races, and for a driver done.
    #[schema(required = true)]
    pub pit_stops_open: Option<usize>,
    /// The driver change the race profile's plan has next for a team lane;
    /// `None` without a plan, outside races, and for a driver done.
    #[schema(required = true)]
    pub next_change: Option<NextChangeDto>,
    /// How evenly the driver laps; only in a consistency race, which
    /// places by it, and there for everyone.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub consistency: Option<ConsistencyDto>,
    /// In a knock-out race, when the driver went out; missing for
    /// anyone still in, and in any other race.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub knocked_out: Option<KnockedOutDto>,
    /// In a knock-out race, the driver warned to go out at the end of the
    /// section: whoever is last now. Missing when false.
    #[serde(skip_serializing_if = "is_false")]
    #[schema(required = false)]
    pub in_danger: bool,
    /// In a race (or heat) ending with the metre lap, how far the driver
    /// got on the last lap, in marks, once race control entered it: on
    /// the same laps more come first. Missing before and in any other run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub metre_lap: Option<u32>,
    /// In practice and qualifying: the sector times of the best lap
    /// (`best_lap_ms`) in ms, by sector (sector 1 first, the last ending
    /// at start/finish), `null` for a sector not timed. Missing when it
    /// timed none, and in other runs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub best_sectors_ms: Vec<Option<u64>>,
    /// Once a run has begun: the driver's lap under way, for the race
    /// views' ghost and stopwatches; in practice and qualifying as the
    /// sector timing times it, in a race (in a race in heats, the heat
    /// under way) as the race times it. Missing in setup and in a race in
    /// heats between heats.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub lap_clock: Option<LapClockDto>,
    /// The reaction time of the start, in ms: from the green to the
    /// driver's first pass at start/finish or a timing point. Only after a
    /// start through a start mode of the start lights (a race, a heat, a
    /// qualifying run, a mini race), never after a resume; in a race in
    /// heats of the heat shown, in qualifying of the driver's own run.
    /// Missing until the driver reacted, and without such a start.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub reaction_ms: Option<u32>,
    /// The driver's reaction (`reaction_ms`) is the best of the standings
    /// shown (every driver on exactly that time has it). Missing when
    /// false.
    #[serde(skip_serializing_if = "is_false")]
    #[schema(required = false)]
    pub best_reaction: bool,
    /// When the driver reacted, on the race clock of `elapsed_ms` (of the
    /// run, the heat or the qualifying run), so the race views show the
    /// reaction for a few seconds from then. Only for the drivers of the
    /// latest start; missing for anyone else, e.g. the drivers of earlier
    /// runs of a qualifying one at a time.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub reaction_at_ms: Option<u64>,
}

/// The number, counted from 1, of the first of `laps` (each its time in ms
/// and whether that says nothing about the driving, in order) that is
/// `best`.
pub fn lap_number(laps: &[(u64, bool)], best: Option<u64>) -> Option<usize> {
    let best = (best?, false);
    Some(laps.iter().position(|lap| *lap == best)? + 1)
}

/// A driver's lap under way, for the race views' ghost, which drives a
/// reference lap against it, and their stopwatches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = LapClock)]
pub struct LapClockDto {
    /// How long the lap under way has run at this snapshot, in ms; `null`
    /// when none is timed and while the run does not run (a pause).
    ///
    /// In practice and qualifying from the last pass at start/finish:
    /// `null` before the first and after a pause or a start until the
    /// next. In a race as its lap time will count: from the last counted
    /// pass, or from the start (the lane's own green) where the first
    /// pass completes lap 1; through a pause if the race profile keeps the
    /// running lap (the pause is in it), else from the first pass after
    /// the resume. `null` for a driver finished, disqualified or knocked
    /// out, on a lane nobody drives on, and once the time ran out for the
    /// metre lap.
    #[schema(required = true)]
    pub running_ms: Option<u64>,
    /// By timing point of the lane (point 1 first): the time from the
    /// lap's start to the car's pass there, in ms; `null` for a point not
    /// passed (yet). Empty when no lap is timed or the lane has no timing
    /// points; in a race also when the lap under way did not begin at a
    /// pass after the last pause or start (lap 1 from the start, a lap
    /// kept through a pause).
    pub splits_ms: Vec<Option<u64>>,
    /// The driver's last counted lap (`last_lap_ms`) was timed whole: from
    /// a pass at start/finish to the next, without a pause or a start
    /// between; only then does it compare with the ghost.
    pub last_whole: bool,
}

pub(super) fn is_false(value: &bool) -> bool {
    !*value
}

/// The start gap a lane would get in the pursuit race about to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PursuitGap)]
pub struct PursuitGapDto {
    /// The track lane, counting from 0.
    pub lane: usize,
    /// How long after the first green the lane would get its own, in ms;
    /// 0 for a lane that starts with the first green.
    pub gap_ms: u64,
    /// The best lap of the lane's driver (with a team, the starting
    /// driver) in the last qualifying, in ms; `null` for a driver without
    /// a time there.
    #[schema(required = true)]
    pub best_ms: Option<u64>,
}

/// When a driver went out of a knock-out race.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = KnockedOut)]
pub struct KnockedOutDto {
    /// The laps the driver had then, without those taken off.
    pub lap: usize,
    /// The race clock then, in ms.
    pub at_ms: u64,
}

/// Where a knock-out race stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Knockout)]
pub struct KnockoutDto {
    /// How long each section lasts: laps of the leader, or racing time
    /// in ms (pauses never count).
    pub every: Mode,
    /// The section under way, counting from 1.
    pub section: usize,
    /// The drivers still in.
    pub remaining: usize,
    /// With sections by laps: the laps the leader still has to complete
    /// until the next knock-out; else `null`.
    #[schema(required = true)]
    pub laps_left: Option<usize>,
    /// With sections by time: the racing time until the next knock-out,
    /// in ms; else `null`.
    #[schema(required = true)]
    pub in_ms: Option<u64>,
}

/// How evenly a driver laps in a consistency race: the spread of every lap
/// but the first (of each heat), which places the drivers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = LiveConsistency)]
pub struct ConsistencyDto {
    /// The standard deviation of those laps with time penalties added, in
    /// whole ms; `null` before two of them.
    #[schema(required = true)]
    pub spread_ms: Option<u64>,
    /// How many laps it is of.
    pub laps: usize,
    /// Enough laps (five) count to place the driver by it; those not
    /// rated yet come after the others, by laps.
    pub rated: bool,
    /// How far the last lap was off the mean of those laps, in ms, slower
    /// above 0; `null` until the last lap is one of them, and over heats.
    #[schema(required = true)]
    pub last_off_mean_ms: Option<i64>,
}

impl ConsistencyDto {
    pub fn new(spread: RaceSpread, penalty: Duration, last_off_mean_ms: Option<i64>) -> Self {
        ConsistencyDto {
            spread_ms: spread.spread.map(|spread| {
                let micros = (spread + penalty).as_micros() + 500;
                u64::try_from(micros / 1_000).unwrap_or(u64::MAX)
            }),
            laps: spread.counted,
            rated: spread.rated().is_some(),
            last_off_mean_ms,
        }
    }
}

/// A planned driver change: who takes over, and in how long on the race
/// clock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = NextChange)]
pub struct NextChangeDto {
    pub driver: DriverRef,
    pub in_ms: u64,
}

/// How many of each lane's last laps the snapshot carries.
pub const RECENT_LAPS: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = Gap)]
pub enum GapDto {
    Laps { laps: usize },
    Time { ms: u64 },
}
