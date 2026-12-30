//! A race over several lanes: lap or time races, finish rules and standings.

use std::cmp::Reverse;
use std::time::Duration;

use crate::consistency::{RaceSpread, last_off_mean_ms, race_spread};
use crate::correction::{
    Correction, CorrectionBook, CorrectionError, CorrectionId, CorrectionRecord, TimedLap,
};
use crate::driving_style::{DrivingStyle, Pace, StyleReference};
use crate::fuel::{EmptyTank, FULL_TANK, FuelGauge, FuelRules, Tank};
use crate::knockout::{
    Knockout, KnockoutDue, KnockoutEvent, KnockoutInterval, KnockoutRules, KnockoutState,
};
use crate::lap::{FirstPass, LaneTimer, PassOutcome, Rejection};
use crate::penalty::{
    Penalty, PenaltyBook, PenaltyError, PenaltyId, PenaltyRecord, StopAndGoDue, StopAndGoRules,
};
use crate::time::Timestamp;
use crate::tires::{NEW_TIRES, TireGauge, TireRules, TireType, Tires, WornTires};
use crate::weather::{RainRules, Weather, WeatherChange, WeatherEvent};

/// What ends a race.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceMode {
    /// The goal is to complete this many laps.
    Laps(usize),
    /// The goal is the first pass after this time has run out; the running
    /// lap is always driven to the end.
    Time(Duration),
}

/// When a driver's race is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishRule {
    /// Every driver finishes when they reach the goal themselves.
    EachDriver,
    /// The leader finishes on reaching the goal; from then on, every other
    /// driver finishes at their next pass.
    AfterLeader,
}

/// What happens when the time of a time race runs out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TimeEnd {
    /// Every driver drives the lap under way to the end, as the
    /// [`FinishRule`] says.
    #[default]
    FinishLap,
    /// The power goes off at once, and passes count no more once the cars
    /// have rolled out ([`ROLL_OUT`]): the race
    /// waits in [`RaceState::TimeUp`] until race control enters how far each car
    /// got on its last lap, its metre lap ([`Race::enter_metre_laps`]),
    /// which places drivers on the same laps. The finish rule has no effect.
    MetreLap,
}

/// What happens to the lap each car is on when the race is paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunningLapOnPause {
    /// The lap keeps running; its time includes the pause.
    Continue,
    /// The lap is dropped; after resuming, the next pass only starts timing.
    Restart,
}

/// Whether the clock of a time race runs during a pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceClockOnPause {
    Runs,
    Stops,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PauseRules {
    pub running_lap: RunningLapOnPause,
    pub race_clock: RaceClockOnPause,
}

/// The rules of a race, from the race profile.
#[derive(Debug, Clone, PartialEq)]
pub struct RaceRules {
    pub mode: RaceMode,
    pub finish_rule: FinishRule,
    /// What a time race does when its time runs out; nothing in a lap or
    /// knock-out race.
    pub time_end: TimeEnd,
    pub pause: PauseRules,
    /// `None` for a race without fuel.
    pub fuel: Option<FuelRules>,
    /// `None` for a race without tire wear.
    pub tires: Option<TireRules>,
    /// `None` for a race without rain.
    pub rain: Option<RainRules>,
    /// `None` for fuel and tire wear the same on every lap; else they
    /// follow the pace of each lap.
    pub driving_style: Option<DrivingStyle>,
    pub stop_and_go: StopAndGoRules,
    /// What places the drivers.
    pub ranking: Ranking,
    /// `None` for a race to its goal; else a knock-out race, which ends
    /// when one driver is left, whatever `mode`, `finish_rule` and
    /// `ranking` say, placing the drivers in reverse order of going out.
    pub knockout: Option<KnockoutRules>,
}

impl RaceRules {
    /// Whether a race by these rules ends with the metre lap: a time race,
    /// not a knock-out race, with [`TimeEnd::MetreLap`].
    pub fn ends_with_metre_lap(&self) -> bool {
        matches!(self.mode, RaceMode::Time(_))
            && self.knockout.is_none()
            && self.time_end == TimeEnd::MetreLap
    }
}

/// What places the drivers of a race.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Ranking {
    /// Most laps, then who completed them first.
    #[default]
    Distance,
    /// A consistency race: the smallest spread of the lap times, every lap
    /// but the first ([`race_spread`]), with time penalties on top; on a
    /// tie more laps. Drivers with fewer than
    /// [`RATED_LAPS`](crate::consistency::RATED_LAPS) laps counted come
    /// after those rated, by laps. The goal (laps or time) and the finish
    /// stay as in any race.
    Consistency,
}

/// Where the car of a lane stands to refuel: the lane's refuel point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RefuelPoint {
    /// Over the start/finish sensor, from a pass until it leaves the
    /// sensor.
    #[default]
    StartFinish,
    /// Apart from start/finish, over a refuel sensor of its own or in a
    /// refuel zone: from [`Race::enter_refuel_point`] until
    /// [`Race::leave_refuel_point`]. Start/finish only counts laps.
    Apart,
    /// The lane has no refuel point and never refuels.
    Nowhere,
}

/// Per-lane settings, from the track profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaneSettings {
    /// Passes sooner than this after the last counted pass are ignored.
    pub min_lap: Duration,
    pub refuel_point: RefuelPoint,
}

impl LaneSettings {
    /// A lane that refuels at start/finish.
    pub fn new(min_lap: Duration) -> Self {
        Self {
            min_lap,
            refuel_point: RefuelPoint::StartFinish,
        }
    }
}

/// The settings of the track a race runs on, from the track profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackSettings {
    pub first_pass: FirstPass,
    /// One entry per lane, in lane order.
    pub lanes: Vec<LaneSettings>,
}

/// Where a race stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceState {
    Running,
    Paused,
    /// The time of a race that ends with the metre lap ran out: only what
    /// happened before and is reported late still counts, and race control
    /// enters the metre laps ([`Race::enter_metre_laps`]) before the race
    /// is over.
    TimeUp,
    /// Everyone has finished, or race control ended the race.
    Over,
}

/// Why a race control command was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlError {
    /// Only a running race can be paused.
    NotRunning,
    /// Only a paused race can be resumed.
    NotPaused,
    /// The race is already over.
    Over,
    /// The race has no rain.
    NoRain,
    /// Metre laps are only entered once the time ran out.
    NotTimeUp,
}

/// How long after its time ran out a race ending with the metre lap still
/// counts a car over start/finish: the power is off and the cars roll out.
pub const ROLL_OUT: Duration = Duration::from_secs(3);

/// What happened to a pass reported during a race.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RacePass {
    /// The first pass: timing starts, no lap is completed yet.
    Started,
    /// A lap was completed in the given time.
    Lap(Duration),
    /// A lap was completed that counts, but whose time, the one given, says
    /// nothing about the driving ([`TimedLap::off_pace`]).
    LapOffPace(Duration),
    /// The last lap was completed in the given time; this driver is finished.
    Finished(Duration),
    /// The pass was not counted.
    Rejected(RaceRejection),
}

/// Why a pass was not counted during a race.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceRejection {
    /// Rejected by the lane's timer.
    Lane(Rejection),
    /// The driver on this lane has already finished.
    AlreadyFinished,
    /// The race is paused.
    Paused,
    /// The race is over.
    Over,
    /// There is no such lane in this race.
    UnknownLane,
    /// The lap was driven on an empty tank and does not count. The pass
    /// still times the next lap.
    EmptyTank,
    /// The driver on this lane is disqualified.
    Disqualified,
    /// The lap was driven on worn tires and does not count. The pass
    /// still times the next lap.
    WornTires,
    /// The driver on this lane was knocked out of a knock-out race.
    KnockedOut,
    /// In a staggered start, the lane's own green had not come yet
    /// ([`Race::stagger`]). Whether it is a false start is not decided
    /// here.
    BeforeGreen,
}

/// A change of tires in a race.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TireChangeRecord {
    /// When it was done, and the race clock then.
    pub at: Timestamp,
    pub clock: Duration,
    /// The laps the driver had completed.
    pub lap: usize,
    pub tire_type: TireType,
}

/// A lap completed as the gauges saw it, counted or not: the race clock
/// then and the levels it left, for saved results to replay the gauges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LapLevel {
    pub clock: Duration,
    /// Percent in the tank; `None` without fuel.
    pub fuel: Option<f64>,
    /// Percent of new tires; `None` without tire wear.
    pub tires: Option<f64>,
    /// By driving style, the factor on the normal amount of a lap judged
    /// by it; `None` without driving style and for a lap not judged, which
    /// used the normal amount.
    pub pace: Option<f64>,
}

/// Fuel taken in at the refuel point on the race clock: from `from` to
/// `to` the level rose evenly from `from_level` to `to_level`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClockInflow {
    pub from: Duration,
    pub to: Duration,
    pub from_level: f64,
    pub to_level: f64,
}

/// What the gauges of a lane did in a race.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneLevels {
    /// Fuel and tires at the start; `None` without.
    pub start_fuel: Option<f64>,
    pub start_tires: Option<f64>,
    /// Every lap completed, in order.
    pub laps: Vec<LapLevel>,
    /// The fuel taken in, in order.
    pub inflows: Vec<ClockInflow>,
}

/// What the tires cost a driver so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TireTally {
    /// Penalty time for worn tires and the wrong type.
    pub penalty: Duration,
    /// Laps driven on worn tires, counted or not.
    pub worn_laps: usize,
    /// Laps driven on the wrong type for the weather.
    pub wrong_type_laps: usize,
}

/// What the weather did in a race, at `at` (controller time); the event's
/// clock is the race clock then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeatherRecord {
    pub at: Timestamp,
    pub event: WeatherEvent,
}

/// How far a driver is behind the leader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    /// Behind by this many laps.
    Laps(usize),
    /// On the same lap, this much later across the line.
    Time(Duration),
}

/// One row of the standings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// Lane index, counting from 0.
    pub lane: usize,
    pub laps: usize,
    /// The last and the best of the laps driven at pace: without those
    /// whose time says nothing ([`TimedLap::off_pace`]).
    pub last_lap: Option<Duration>,
    pub best_lap: Option<Duration>,
    pub finished: bool,
    /// `None` for the leader, and for everyone while no lap is completed.
    pub gap: Option<Gap>,
    /// Penalty time added to this driver's total, e.g. for laps on an
    /// empty tank or by race control.
    pub penalty: Duration,
    /// Laps taken off by penalties; `laps` is without them.
    pub laps_deducted: usize,
    pub disqualified: bool,
    /// The stop-and-go this driver still has to serve, if any.
    pub stop_and_go: Option<StopAndGoDue>,
    /// In a consistency race, the spread of this driver's laps; `None` in
    /// any other.
    pub consistency: Option<LiveConsistency>,
    /// In a knock-out race, when this driver went out, if they did.
    pub knocked_out: Option<Knockout>,
    /// In a knock-out race, whether this driver is the one warned to go
    /// out at the end of the section.
    pub in_danger: bool,
    /// In a race that ends with the metre lap, how far this driver got on
    /// the last lap, in marks, once race control entered it; `None` before,
    /// in any other race and for a lane left out.
    pub metre_lap: Option<u32>,
}

/// How evenly a driver laps in a consistency race.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveConsistency {
    pub spread: RaceSpread,
    /// How far the last lap is off the mean of the counted laps, in
    /// milliseconds, slower above 0; `None` until it is one of them.
    pub last_off_mean_ms: Option<i64>,
}

#[derive(Debug, Clone)]
struct Lane {
    timer: LaneTimer,
    /// When this driver finished, if they did: their last counted lap's end.
    finished_at: Option<Timestamp>,
    /// `None` in a race without fuel.
    tank: Option<Tank>,
    /// `None` in a race without tire wear.
    tires: Option<Tires>,
    tire_tally: TireTally,
    tire_changes: Vec<TireChangeRecord>,
    /// The type of the tires the car started on, with tires.
    start_tires: Option<TireType>,
    /// The levels at the start (fuel, tires) and after every lap.
    start_levels: (Option<f64>, Option<f64>),
    lap_levels: Vec<LapLevel>,
    penalty: Duration,
    /// The race clock when each counted lap was completed; parallel to
    /// the timer's laps.
    lap_clocks: Vec<Duration>,
    refuel_point: RefuelPoint,
    /// Whether the car stands at its lane's refuel point.
    at_refuel_point: bool,
    /// Whether the car stands where it serves a stop-and-go: its refuel
    /// point apart from start/finish, if it has one, else start/finish.
    at_penalty_point: bool,
    /// Since when it stands there while the race runs.
    stand_since: Option<Timestamp>,
    /// The car gets no more fuel, e.g. after its last pit stop allowed.
    refuel_barred: bool,
    /// The best of the laps judged by driving style.
    style_best: Option<Duration>,
    /// The running lap had a pit stop or a pause, so it is not judged by
    /// driving style.
    lap_disturbed: bool,
    /// Nobody drives on the lane, so it takes no part in knock-outs.
    left_out: bool,
    min_lap: Duration,
    /// In a staggered start, the running time after the start signal at
    /// which the lane gets its own green; zero for the start signal.
    green: Duration,
    /// Whether the timer runs from the lane's green: from the start for
    /// a lane without a gap, else once its green has come.
    green_seen: bool,
    /// The car started within a lap begun in the heat before.
    starts_within_lap: bool,
    /// In a race ending with the metre lap, this driver owes none (see
    /// [`Race::owe_metre_laps`]).
    owes_none: bool,
}

impl Lane {
    /// A car on a lane with `settings` that begins at `at`, timed by
    /// `timer`, with the fuel and tires `supplies`.
    fn new(
        settings: LaneSettings,
        timer: LaneTimer,
        (tank, tires): (Option<Tank>, Option<Tires>),
        at: Timestamp,
    ) -> Self {
        Self {
            timer,
            finished_at: None,
            start_tires: tires.as_ref().map(Tires::tire_type),
            start_levels: (
                tank.as_ref().map(|tank| tank.level(at)),
                tires.as_ref().and_then(Tires::wear_level),
            ),
            lap_levels: Vec::new(),
            tank,
            tires,
            tire_tally: TireTally::default(),
            tire_changes: Vec::new(),
            penalty: Duration::ZERO,
            lap_clocks: Vec::new(),
            refuel_point: settings.refuel_point,
            at_refuel_point: false,
            at_penalty_point: false,
            stand_since: None,
            refuel_barred: false,
            style_best: None,
            lap_disturbed: false,
            left_out: false,
            min_lap: settings.min_lap,
            green: Duration::ZERO,
            green_seen: true,
            starts_within_lap: false,
            owes_none: false,
        }
    }

    fn finished(&self) -> bool {
        self.finished_at.is_some()
    }
}

#[derive(Debug, Clone)]
pub struct Race {
    rules: RaceRules,
    start: Timestamp,
    first_pass: FirstPass,
    lanes: Vec<Lane>,
    /// When the first driver finished.
    first_finish: Option<Timestamp>,
    /// When the current pause began, if the race is paused.
    paused_since: Option<Timestamp>,
    /// Total length of all completed pauses.
    paused_total: Duration,
    /// Every completed pause: from and to.
    pauses: Vec<(Timestamp, Timestamp)>,
    /// When the race ended, if it is over.
    ended_at: Option<Timestamp>,
    penalties: PenaltyBook,
    corrections: CorrectionBook,
    /// `None` in a race without rain.
    weather: Option<Weather>,
    weather_log: Vec<WeatherRecord>,
    /// Boxed, as few races knock out.
    knockout: Box<KnockoutBook>,
    /// Laps added by hand count as completed at the lane's last pass (see
    /// [`Race::rank_added_laps_by_last_pass`]).
    added_laps_at_last_pass: bool,
    /// Lanes left out are placed by their laps like any other (see
    /// [`Race::let_lanes_left_out_lead`]).
    left_out_lead: bool,
    /// In a race that ends with the metre lap: whether its time ran out,
    /// which ended it at its last moment.
    time_up: bool,
    /// The metre lap of each lane, in lane order; `None` until race control
    /// entered it, and if it never did.
    metre_laps: Vec<Option<u32>>,
    /// The race waits for its metre laps no more: they were entered, race
    /// control ended the race without them, or nobody owes one.
    metre_laps_settled: bool,
    /// While the race waits for the metre laps, how it stood before its
    /// time ran out, for what is reported late ([`Race::at_its_time`]).
    before_end: Option<Box<BeforeEnd>>,
    /// The passes reported from after its time ran out, up to
    /// [`ROLL_OUT`], in order.
    rolled_out: Vec<RolledOut>,
    /// No pass counts after the time ran out (see
    /// [`Race::stop_dead_at_its_time`]).
    stops_dead: bool,
}

/// A pass of a car rolling out after the time of a race ending with the
/// metre lap ran out.
#[derive(Debug, Clone, Copy)]
struct RolledOut {
    lane: usize,
    at: Timestamp,
    outcome: RacePass,
}

/// What the end of its time changed in a race ending with the metre lap,
/// as it was before.
#[derive(Debug, Clone)]
struct BeforeEnd {
    lanes: Vec<Lane>,
    paused_since: Option<Timestamp>,
    paused_total: Duration,
    pauses: Vec<(Timestamp, Timestamp)>,
    penalties: PenaltyBook,
    weather: Option<Weather>,
    weather_log: Vec<WeatherRecord>,
}

/// What happened in the knock-outs of a race.
#[derive(Debug, Clone, Default)]
struct KnockoutBook {
    /// The drivers knocked out, in order.
    knockouts: Vec<Knockout>,
    log: Vec<KnockoutEvent>,
    /// The last section whose warning came.
    warned: usize,
}

impl Race {
    /// A race whose start signal was given at `start` (controller time).
    /// Every tank is full.
    pub fn start(track: TrackSettings, rules: RaceRules, start: Timestamp) -> Self {
        Self::start_with_fuel(track, rules, start, &[])
    }

    /// [`Race::start`] with `fuel` percent in the tank of each lane, in
    /// lane order; lanes left out have a full tank. Without fuel in
    /// `rules` there are no tanks.
    pub fn start_with_fuel(
        track: TrackSettings,
        rules: RaceRules,
        start: Timestamp,
        fuel: &[f64],
    ) -> Self {
        Self::start_with(track, rules, start, fuel, &[])
    }

    /// [`Race::start_with_fuel`] with slicks worn to `tires` percent on
    /// each lane, in lane order; lanes left out have new ones. Without
    /// tire wear in `rules` there are no tires.
    pub fn start_with(
        track: TrackSettings,
        rules: RaceRules,
        start: Timestamp,
        fuel: &[f64],
        tires: &[f64],
    ) -> Self {
        let lanes = track
            .lanes
            .iter()
            .enumerate()
            .map(|(index, lane)| {
                let tank = rules.fuel.clone().map(|rules| {
                    Tank::filled_to(rules, fuel.get(index).copied().unwrap_or(FULL_TANK))
                });
                let tires = rules.tires.clone().map(|rules| {
                    Tires::worn_to(rules, tires.get(index).copied().unwrap_or(NEW_TIRES))
                });
                let timer = LaneTimer::started_at(lane.min_lap, start, track.first_pass);
                Lane::new(*lane, timer, (tank, tires), start)
            })
            .collect();
        Self {
            start,
            first_pass: track.first_pass,
            lanes,
            first_finish: None,
            paused_since: None,
            paused_total: Duration::ZERO,
            pauses: Vec::new(),
            ended_at: None,
            penalties: PenaltyBook::new(rules.stop_and_go),
            corrections: CorrectionBook::new(),
            weather: rules.rain.clone().map(Weather::new),
            weather_log: Vec::new(),
            knockout: Box::default(),
            added_laps_at_last_pass: false,
            left_out_lead: false,
            time_up: false,
            metre_laps: Vec::new(),
            metre_laps_settled: false,
            before_end: None,
            rolled_out: Vec::new(),
            stops_dead: false,
            rules,
        }
    }

    /// Takes laps added by hand to a lane that completed laps of its own
    /// as completed at its last pass, as SlotPilot did before, so that on
    /// the same laps they win against a lane whose last pass came later.
    /// Only for a run begun so, whose journal must replay as it was
    /// raced: anything else places them after the laps driven.
    pub fn rank_added_laps_by_last_pass(&mut self) {
        self.added_laps_at_last_pass = true;
    }

    /// Places a car on a lane left out by its laps like any other, as
    /// SlotPilot did before, so that it may lead and, with the finish after
    /// the leader, finish everyone. Only for a run begun so, whose journal
    /// must replay as it was raced: anything else places such lanes after
    /// the lanes with a driver.
    pub fn let_lanes_left_out_lead(&mut self) {
        self.left_out_lead = true;
    }

    /// Counts no pass after the time of a race ending with the metre lap
    /// ran out, as SlotPilot did before. Only for a run begun so, whose
    /// journal must replay as it was raced: anything else counts a car that
    /// rolls over the line ([`ROLL_OUT`]).
    pub fn stop_dead_at_its_time(&mut self) {
        self.stops_dead = true;
    }

    /// Whether `lane` is left out and so placed after the lanes with a
    /// driver.
    fn placed_after(&self, lane: usize) -> bool {
        !self.left_out_lead && self.left_out(lane)
    }

    /// Whether race control added laps to `lane` by hand (more than it
    /// took off), which have no time.
    pub fn laps_added(&self, lane: usize) -> bool {
        self.corrections.lap_adjustment(lane) > 0
    }

    /// Nobody drives on `lane`: the race does not wait for it to finish
    /// (a car may still drive there), it takes no part in the knock-outs
    /// of a knock-out race and is never on its final lap. Call it before
    /// the first pass.
    pub fn leave_out(&mut self, lane: usize) {
        if let Some(state) = self.lanes.get_mut(lane) {
            state.left_out = true;
        }
    }

    /// The type of the tires the car on `lane` started on; `None` in a race
    /// without tires.
    pub fn tires_at_start(&self, lane: usize) -> Option<TireType> {
        self.lanes.get(lane)?.start_tires
    }

    /// The driver on `lane` makes way for another at `at`, with a car of
    /// their own: `lane` keeps its laps and gets no more passes, and the
    /// new driver goes on as a lane of their own, whose number is given
    /// back. They start with a full tank and new tires for the weather, and
    /// their first pass starts their first lap; the lap under way is
    /// nobody's. Only for a practice, where nobody races the others.
    pub(crate) fn hand_over(&mut self, lane: usize, at: Timestamp) -> usize {
        self.advance(at);
        let wet = self.wet();
        let before = &mut self.lanes[lane];
        before.left_out = true;
        before.at_refuel_point = false;
        before.at_penalty_point = false;
        before.stand_since = None;
        if let Some(tank) = &mut before.tank {
            tank.leave(at);
        }
        if let Some(tires) = &mut before.tires {
            tires.leave();
        }
        let settings = LaneSettings {
            min_lap: before.min_lap,
            refuel_point: before.refuel_point,
        };
        let supplies = (
            self.rules.fuel.clone().map(Tank::full),
            (self.rules.tires.clone()).map(|rules| Tires::fitted(rules, wet, at)),
        );
        let timer = LaneTimer::started_at(settings.min_lap, at, FirstPass::StartsTiming);
        self.lanes.push(Lane::new(settings, timer, supplies, at));
        self.lanes.len() - 1
    }

    /// A staggered start: each lane gets its own green `gaps` after the
    /// start signal, in lane order (lanes left out have none), counted in
    /// running time, so a pause holds a green still to come. The race
    /// clock runs from the start signal, the first green. Passes before a
    /// lane's green are not counted ([`RaceRejection::BeforeGreen`]); its
    /// lap 1 is timed from its green. Call it before the first pass.
    pub fn stagger(&mut self, gaps: &[Duration]) {
        for (state, &gap) in self.lanes.iter_mut().zip(gaps) {
            state.green = gap;
            state.green_seen = gap.is_zero();
        }
    }

    /// The cars of the lanes marked in `within` (in lane order; lanes left
    /// out are not) start where they stopped in the heat before, within a
    /// lap. Their first pass completes that lap whatever the grid, however
    /// soon it comes, as a lap off pace ([`TimedLap::off_pace`]); it uses
    /// fuel and tires as any lap, as nothing was used for it before. Call
    /// it before the first pass, and not in a staggered start.
    pub fn start_within_lap(&mut self, within: &[bool]) {
        for (state, &within) in self.lanes.iter_mut().zip(within) {
            if within {
                state.timer = LaneTimer::started_within_lap(state.min_lap, self.start);
                state.starts_within_lap = true;
            }
        }
    }

    /// Whether the car on `lane` started within a lap begun in the heat
    /// before ([`Race::start_within_lap`]).
    pub fn starts_within_lap(&self, lane: usize) -> bool {
        self.lanes
            .get(lane)
            .is_some_and(|state| state.starts_within_lap)
    }

    /// Whether the car on `lane` stands within a lap now, so that from
    /// there its next pass at start/finish completes one: it started past
    /// the line or has passed it, also if its passes were only added by
    /// hand.
    pub fn within_lap(&self, lane: usize) -> bool {
        self.lanes
            .get(lane)
            .is_some_and(|state| state.timer.within_lap())
            || self.counted_laps(lane) > 0
    }

    /// Which lanes owe a metre lap in a race ending with it, in lane order
    /// (lanes left out do); all of them unless told otherwise. With none
    /// owed the race waits for nothing: it is over once the cars have
    /// rolled out, [`ROLL_OUT`] after its time.
    pub fn owe_metre_laps(&mut self, owe: &[bool]) {
        for (state, &owes) in self.lanes.iter_mut().zip(owe) {
            state.owes_none = !owes;
        }
    }

    /// Whether `lane` owes a metre lap: in a race ending with it, unless
    /// told otherwise ([`Race::owe_metre_laps`]) or left out.
    pub fn owes_metre_lap(&self, lane: usize) -> bool {
        self.rules.ends_with_metre_lap()
            && self.lanes.get(lane).is_some_and(|state| !state.owes_none)
            && !self.left_out(lane)
    }

    /// How long after the start signal, in running time, `lane` gets its
    /// green; zero without a staggered start.
    pub fn start_gap(&self, lane: usize) -> Duration {
        self.lanes
            .get(lane)
            .map_or(Duration::ZERO, |state| state.green)
    }

    /// When `lane` gets or got its green (controller time), as far as known
    /// now: a later pause moves a green still to come. `None` while the
    /// race is paused before it, if the race ended before it and for an
    /// unknown lane.
    pub fn green_at(&self, lane: usize) -> Option<Timestamp> {
        let mut at = self.start + self.lanes.get(lane)?.green;
        for &(from, to) in &self.pauses {
            if from < at {
                at = at + to.since(from).unwrap_or_default();
            }
        }
        if self.paused_since.is_some_and(|since| since < at)
            || self.ended_at.is_some_and(|ended| ended < at)
        {
            return None;
        }
        Some(at)
    }

    /// The running time left at `now` until `lane` gets its green; zero
    /// once it has, and for an unknown lane. It stands still in a pause.
    pub fn green_in(&self, lane: usize, now: Timestamp) -> Duration {
        self.lanes.get(lane).map_or(Duration::ZERO, |state| {
            state.green.saturating_sub(self.racing_time(now))
        })
    }

    /// Starts the timer of every lane whose green has come by `now` from
    /// its green.
    fn give_greens(&mut self, now: Timestamp) {
        for lane in 0..self.lanes.len() {
            if self.lanes[lane].green_seen {
                continue;
            }
            let Some(green) = self.green_at(lane).filter(|&green| green <= now) else {
                continue;
            };
            let state = &mut self.lanes[lane];
            state.timer = LaneTimer::started_at(state.min_lap, green, self.first_pass);
            state.green_seen = true;
        }
    }

    /// Whether `lane` gets its green after `at`.
    fn before_green(&self, lane: usize, at: Timestamp) -> bool {
        let state = &self.lanes[lane];
        !state.green.is_zero() && self.green_at(lane).is_none_or(|green| at < green)
    }

    /// Whether nobody drives on `lane` (see [`Race::leave_out`]); never
    /// while every lane is left out, as nobody would drive at all then.
    pub fn left_out(&self, lane: usize) -> bool {
        self.lanes.get(lane).is_some_and(|state| state.left_out)
            && self.lanes.iter().any(|state| !state.left_out)
    }

    /// How long the lap under way on `lane` has run at `now`, as its lap
    /// time will count it: from the last counted pass, or from the start
    /// (the lane's green) where the first pass completes lap 1, and
    /// through a pause if the rules keep the running lap. `None` while the
    /// race does not run (a pause, the time up for the metre lap, over),
    /// before timing started, for a driver finished, disqualified or
    /// knocked out, for a lane nobody drives on and an unknown lane.
    pub fn lap_under_way(&self, lane: usize, now: Timestamp) -> Option<Duration> {
        let state = self.lanes.get(lane)?;
        if self.state() != RaceState::Running
            || self.time_up_by(now).is_some()
            || state.finished()
            || self.left_out(lane)
            || self.penalties.disqualified(lane)
            || self.knocked_out(lane).is_some()
        {
            return None;
        }
        let since = if state.green_seen {
            state.timer.running_since()?
        } else {
            // A green come by now that no pass has taken in yet.
            let green = self.green_at(lane).filter(|&green| green <= now)?;
            (self.first_pass == FirstPass::CompletesLap).then_some(green)?
        };
        now.since(since)
    }

    /// The rules this race runs by.
    pub fn rules(&self) -> &RaceRules {
        &self.rules
    }

    pub fn state(&self) -> RaceState {
        if self.ended_at.is_some() {
            if self.awaits_metre_laps() {
                RaceState::TimeUp
            } else {
                RaceState::Over
            }
        } else if self.paused_since.is_some() {
            RaceState::Paused
        } else {
            RaceState::Running
        }
    }

    /// Pauses the race at `at`, e.g. for chaos. Passes are rejected until
    /// the race is resumed.
    pub fn pause(&mut self, at: Timestamp) -> Result<(), ControlError> {
        self.advance_if_time_up(at);
        match self.state() {
            RaceState::Over => Err(ControlError::Over),
            RaceState::Paused | RaceState::TimeUp => Err(ControlError::NotRunning),
            RaceState::Running => {
                self.advance(at);
                self.paused_since = Some(at);
                for lane in &mut self.lanes {
                    lane.stand_since = None;
                    lane.lap_disturbed = true;
                }
                for tank in self.lanes.iter_mut().filter_map(|lane| lane.tank.as_mut()) {
                    tank.pause(at);
                }
                for tires in self.lanes.iter_mut().filter_map(|lane| lane.tires.as_mut()) {
                    tires.pause();
                }
                Ok(())
            }
        }
    }

    pub fn resume(&mut self, at: Timestamp) -> Result<(), ControlError> {
        // With the race clock running in pauses, the time may have run out.
        self.advance_if_time_up(at);
        match self.state() {
            RaceState::Over => Err(ControlError::Over),
            RaceState::Running | RaceState::TimeUp => Err(ControlError::NotPaused),
            RaceState::Paused => {
                self.advance(at);
                self.close_pause(at);
                let refuels: Vec<bool> = (0..self.lanes.len())
                    .map(|lane| self.refuels(lane))
                    .collect();
                for (lane, refuels) in self.lanes.iter_mut().zip(refuels) {
                    if lane.at_penalty_point && !lane.finished() {
                        lane.stand_since = Some(at);
                    }
                    let standing = lane.at_refuel_point && refuels;
                    if let Some(tank) = &mut lane.tank {
                        tank.resume(at);
                        // Also a car that got there during the pause.
                        if standing {
                            tank.arrive(at);
                        }
                    }
                    if let Some(tires) = &mut lane.tires {
                        tires.resume(at);
                        if standing {
                            tires.arrive(at);
                        }
                    }
                }
                if self.rules.pause.running_lap == RunningLapOnPause::Restart {
                    for lane in self.lanes.iter_mut().filter(|lane| !lane.finished()) {
                        lane.timer.restart_timing(at);
                    }
                }
                // A knock-out that fell due in the pause comes now.
                self.knock_out(at);
                Ok(())
            }
        }
    }

    fn close_pause(&mut self, at: Timestamp) {
        if let Some(since) = self.paused_since.take() {
            self.paused_total += at.since(since).unwrap_or_default();
            self.pauses.push((since, at));
        }
    }

    /// Ends the race at `at` with a result: drivers who have not finished
    /// are classified with the laps they have. A race waiting for its
    /// metre laps ends without them, where its time ran out.
    pub fn end(&mut self, at: Timestamp) -> Result<(), ControlError> {
        self.advance_if_time_up(at);
        match self.state() {
            RaceState::Over => Err(ControlError::Over),
            RaceState::TimeUp => {
                self.settle_metre_laps();
                Ok(())
            }
            RaceState::Running | RaceState::Paused => {
                self.close(at);
                Ok(())
            }
        }
    }

    /// Ends the time of a race ending with the metre lap at `at`, before it
    /// ran out: the race waits for the metre laps then
    /// ([`RaceState::TimeUp`]), as if its time had run out there.
    pub(crate) fn end_time(&mut self, at: Timestamp) -> Result<(), ControlError> {
        self.advance(at);
        match self.state() {
            RaceState::Over => Err(ControlError::Over),
            RaceState::TimeUp => Ok(()),
            RaceState::Running | RaceState::Paused => {
                self.run_out(at);
                Ok(())
            }
        }
    }

    /// Race control enters the metre laps of a race whose time ran out
    /// ([`RaceState::TimeUp`]): how far each car got on its last lap, in
    /// marks, in lane order (a lane missing has 0; those of a lane that
    /// owes none do not count). The race is then over, where its time ran
    /// out. `at` is when they were entered.
    pub fn enter_metre_laps(&mut self, marks: &[u32], at: Timestamp) -> Result<(), ControlError> {
        self.advance(at);
        match self.state() {
            RaceState::TimeUp => {
                self.metre_laps = (0..self.lanes.len())
                    .map(|lane| {
                        self.owes_metre_lap(lane)
                            .then(|| marks.get(lane).copied().unwrap_or(0))
                    })
                    .collect();
                self.settle_metre_laps();
                Ok(())
            }
            RaceState::Over => Err(ControlError::Over),
            RaceState::Running | RaceState::Paused => Err(ControlError::NotTimeUp),
        }
    }

    /// The lanes without a metre lap, should the race end now: each that
    /// owes one, in lane order. Empty in a race not ending with the metre
    /// lap, and once it is over.
    pub fn open_metre_laps(&self) -> Vec<usize> {
        if self.is_over() {
            return Vec::new();
        }
        (0..self.lanes.len())
            .filter(|&lane| self.owes_metre_lap(lane))
            .collect()
    }

    /// [`Race::end`] with the metre laps of [`Race::open_metre_laps`] in
    /// `marks`, in lane order; a lane missing has 0, and those of a lane
    /// that owes none do not count.
    pub fn end_with_metre_laps(
        &mut self,
        marks: &[u32],
        at: Timestamp,
    ) -> Result<(), ControlError> {
        self.advance_if_time_up(at);
        let open = self.open_metre_laps();
        self.end(at)?;
        for lane in open {
            self.give_metre_lap(lane, marks.get(lane).copied().unwrap_or(0));
        }
        Ok(())
    }

    /// Whether the time ran out and race control has not entered the
    /// metre laps nor ended the race yet.
    fn awaits_metre_laps(&self) -> bool {
        self.time_up && !self.metre_laps_settled
    }

    /// The race waits for its metre laps no more.
    fn settle_metre_laps(&mut self) {
        self.metre_laps_settled = true;
        self.before_end = None;
    }

    /// The race is over by `now` if it waits for its metre laps, nobody
    /// owes one, and the cars have rolled out.
    fn end_rolled_out(&mut self, now: Timestamp) {
        if self.rolled_out_by(now) {
            self.settle_metre_laps();
        }
    }

    /// Whether the race is over by `now` without anyone ending it, once
    /// worked out: its time ran out, nobody owes a metre lap, and the cars
    /// have rolled out. `false` once it is over.
    pub fn rolled_out_by(&self, now: Timestamp) -> bool {
        let up = if self.awaits_metre_laps() {
            self.ended_at
        } else {
            self.time_up_by(now)
        };
        !self.lanes.is_empty()
            && self.lanes.iter().all(|state| state.owes_none)
            && up.is_some_and(|up| now > up + ROLL_OUT)
    }

    /// Gives `lane` of a race that is over its metre lap in marks after
    /// all: it ended early, or the race in heats before the driver's last
    /// heat, so this was it.
    pub(crate) fn give_metre_lap(&mut self, lane: usize, marks: u32) {
        self.metre_laps.resize(self.lanes.len(), None);
        if let Some(own) = self.metre_laps.get_mut(lane) {
            *own = Some(marks);
        }
    }

    /// The metre lap of `lane` once race control entered it; `None` before,
    /// in any other race, for a lane left out and one that owes none.
    pub fn metre_lap(&self, lane: usize) -> Option<u32> {
        if self.left_out(lane) {
            return None;
        }
        self.metre_laps.get(lane).copied().flatten()
    }

    /// The metre lap of `lane` as it places drivers: 0 until entered.
    fn marks(&self, lane: usize) -> u32 {
        self.metre_lap(lane).unwrap_or(0)
    }

    /// Works the race out up to `at` if the time of a race ending with the
    /// metre lap ran out by then, so that a command of race control meets
    /// it waiting for the metre laps ([`RaceState::TimeUp`]). Every other
    /// command is judged by the race as it stood before `at`: one that
    /// comes just after the last knock-out fell due is still taken.
    fn advance_if_time_up(&mut self, at: Timestamp) {
        if self.time_up_by(at).is_some() || self.awaits_metre_laps() {
            self.advance(at);
        }
    }

    /// When the time of a race ending with the metre lap runs out, if it
    /// did by `now`: the moment the race clock reached its length. With the
    /// race clock stopped in a pause, it does not run out then.
    fn time_up_by(&self, now: Timestamp) -> Option<Timestamp> {
        if !self.rules.ends_with_metre_lap() || self.ended_at.is_some() {
            return None;
        }
        let RaceMode::Time(duration) = self.rules.mode else {
            return None;
        };
        if self.paused_since.is_some() && self.rules.pause.race_clock == RaceClockOnPause::Stops {
            return None;
        }
        let up = self.start + duration + self.clock_stopped_for();
        (now > up).then_some(up)
    }

    /// The time of a race ending with the metre lap runs out at `up`: it
    /// stops there, with everything worked out up to then.
    fn run_out(&mut self, up: Timestamp) {
        self.before_end = Some(Box::new(BeforeEnd {
            lanes: self.lanes.clone(),
            paused_since: self.paused_since,
            paused_total: self.paused_total,
            pauses: self.pauses.clone(),
            penalties: self.penalties.clone(),
            weather: self.weather.clone(),
            weather_log: self.weather_log.clone(),
        }));
        self.work_out(up);
        self.time_up = true;
        self.seal(up);
        self.count_rolled_out(up);
    }

    /// Counts the passes of the cars rolling out after the time ran out at
    /// `up`, as far as they are reported: at most one of each lane. A lap
    /// they complete is off pace; without power it uses no fuel and wears
    /// no tires, and costs nothing for either.
    fn count_rolled_out(&mut self, up: Timestamp) {
        let mut passes = std::mem::take(&mut self.rolled_out);
        let mut counted = vec![false; self.lanes.len()];
        for pass in &mut passes {
            pass.outcome = if counted[pass.lane] {
                RacePass::Rejected(RaceRejection::Over)
            } else {
                self.roll_over_line(pass.lane, pass.at, up)
            };
            counted[pass.lane] |= !matches!(pass.outcome, RacePass::Rejected(_));
        }
        self.rolled_out = passes;
    }

    /// The car on `lane` rolled over start/finish at `at`, after the time
    /// ran out at `up`.
    fn roll_over_line(&mut self, lane: usize, at: Timestamp, up: Timestamp) -> RacePass {
        if self.before_green(lane, at) {
            return RacePass::Rejected(RaceRejection::BeforeGreen);
        }
        // The race clock stands, but the lap was completed after it.
        let clock = self.elapsed(up) + at.since(up).unwrap_or_default();
        let state = &mut self.lanes[lane];
        match state.timer.record_rolling_out(at) {
            PassOutcome::Started => RacePass::Started,
            PassOutcome::Rejected(why) => RacePass::Rejected(RaceRejection::Lane(why)),
            PassOutcome::Lap(lap) => {
                state.lap_clocks.push(clock);
                RacePass::LapOffPace(lap)
            }
        }
    }

    /// Takes a pass on `lane` at `at` if its car may be rolling out: the
    /// race waits for its metre laps, and its time ran out, while it ran
    /// and not in a pause, up to [`ROLL_OUT`] before. `None` for any other
    /// pass. As with what is reported late ([`Race::at_its_time`]), the
    /// race then stands the same in whatever order the passes come in.
    fn record_rolling_out(&mut self, lane: usize, at: Timestamp) -> Option<RacePass> {
        self.advance_if_time_up(at);
        let up = self.ended_at.filter(|_| self.awaits_metre_laps())?;
        let ran = |before: &BeforeEnd| before.paused_since.is_none();
        if self.stops_dead
            || at <= up
            || at > up + ROLL_OUT
            || !self.before_end.as_deref().is_some_and(ran)
            || lane >= self.lanes.len()
            || self.penalties.disqualified(lane)
        {
            return None;
        }
        self.arrive_at_start_finish(lane, at);
        let index = self
            .rolled_out
            .partition_point(|pass| (pass.at, pass.lane) <= (at, lane));
        self.rolled_out.insert(
            index,
            RolledOut {
                lane,
                at,
                outcome: RacePass::Rejected(RaceRejection::Over),
            },
        );
        self.reopen(up);
        self.run_out(up);
        Some(self.rolled_out[index].outcome)
    }

    /// Takes in `event`, which the track reported for `at`. If the time of
    /// a race ending with the metre lap ran out since, but race control has
    /// not entered the metre laps nor ended the race yet, the race goes
    /// back to how it stood before its end, takes the event and ends again
    /// where it did: it then stands as if the event had been reported at
    /// once, which is also how a journal replays it. What race control did
    /// meanwhile stays.
    fn at_its_time<T>(&mut self, at: Timestamp, event: impl FnOnce(&mut Self) -> T) -> T {
        let up = self.reopen(at);
        let outcome = event(self);
        if let Some(up) = up {
            self.run_out(up);
        }
        outcome
    }

    /// Takes the end of the time back if the race waits for its metre laps
    /// and `at` was not after it; gives when the time ran out.
    fn reopen(&mut self, at: Timestamp) -> Option<Timestamp> {
        let up = self.ended_at.filter(|&up| at <= up)?;
        if !self.awaits_metre_laps() {
            return None;
        }
        let before = *self.before_end.take()?;
        let ended = std::mem::replace(&mut self.lanes, before.lanes);
        for (lane, ended) in self.lanes.iter_mut().zip(ended) {
            lane.at_refuel_point = ended.at_refuel_point;
            lane.at_penalty_point = ended.at_penalty_point;
            lane.refuel_barred |= ended.refuel_barred;
        }
        self.paused_since = before.paused_since;
        self.paused_total = before.paused_total;
        self.pauses = before.pauses;
        self.penalties.reopen(&before.penalties);
        self.weather = before.weather;
        self.weather_log = before.weather_log;
        self.time_up = false;
        self.ended_at = None;
        Some(up)
    }

    /// Whether the time of a race ending with the metre lap had run out at
    /// `at`, while it runs, is paused or waits for the metre laps.
    pub fn time_ran_out(&self, at: Timestamp) -> bool {
        if self.awaits_metre_laps() {
            self.ended_at.is_some_and(|up| at > up)
        } else {
            self.time_up_by(at).is_some()
        }
    }

    /// Whether the race ended, or waits to, because its time ran out for the
    /// metre lap: its cars stopped wherever they were, and nobody finished
    /// by a pass.
    pub fn ended_by_metre_lap(&self) -> bool {
        self.time_up
    }

    /// Whether what the track reports for `at` counts now: the race runs,
    /// or it waits for its metre laps and ran until its time was up, which
    /// was not before `at`.
    pub fn counts_at(&self, at: Timestamp) -> bool {
        let ran = match self.state() {
            RaceState::Running => true,
            RaceState::TimeUp => self
                .before_end
                .as_ref()
                .is_some_and(|before| before.paused_since.is_none()),
            RaceState::Paused | RaceState::Over => false,
        };
        ran && !self.time_ran_out(at)
    }

    /// The race is over at `at`: no fuel flows any more, and no tires
    /// are changed.
    fn close(&mut self, at: Timestamp) {
        self.advance(at);
        // The last knock-out may have ended it.
        if !self.is_over() {
            self.seal(at);
        }
    }

    /// Ends the race at `at`, with everything worked out up to then.
    fn seal(&mut self, at: Timestamp) {
        self.close_pause(at);
        self.ended_at = Some(at);
        self.close_penalties();
        for lane in &mut self.lanes {
            if let Some(tank) = &mut lane.tank {
                tank.leave(at);
            }
            if let Some(tires) = &mut lane.tires {
                tires.leave();
            }
        }
    }

    /// Works out the weather and the tire changes up to `now`: rain that
    /// began or ended, its warnings, and tires changed by cars that have
    /// stood long enough. Every other change of the race does it first;
    /// call it besides regularly while the race is live.
    pub fn advance(&mut self, now: Timestamp) {
        if self.ended_at.is_some() {
            self.end_rolled_out(now);
            return;
        }
        match self.time_up_by(now) {
            Some(up) => {
                self.run_out(up);
                self.end_rolled_out(now);
            }
            None => self.work_out(now),
        }
    }

    /// [`Self::advance`] while the time of the race has not run out.
    fn work_out(&mut self, now: Timestamp) {
        self.give_greens(now);
        let clock = self.elapsed(now);
        let events = match &mut self.weather {
            Some(weather) => weather.advance(clock),
            None => Vec::new(),
        };
        for event in events {
            let before = clock.saturating_sub(event.clock);
            let at = Timestamp::from_duration(now.since_origin().saturating_sub(before));
            self.weather_happens(event, at);
        }
        self.settle_tires(now);
        self.knock_out(now);
    }

    /// The weather does `event` at `at`: tires changed by then were changed
    /// for the weather before.
    fn weather_happens(&mut self, event: WeatherEvent, at: Timestamp) {
        if let WeatherChange::Changed { rain } = event.kind {
            self.settle_tires(at);
            for tires in self.lanes.iter_mut().filter_map(|lane| lane.tires.as_mut()) {
                tires.turn_weather(rain, at);
            }
        }
        self.weather_log.push(WeatherRecord { at, event });
    }

    /// Changes the tires of cars that have stood long enough by `until` and
    /// need it, in the weather as it was up to then.
    fn settle_tires(&mut self, until: Timestamp) {
        for lane in 0..self.lanes.len() {
            let state = &mut self.lanes[lane];
            let Some(change) = state.tires.as_mut().and_then(|t| t.settle(until)) else {
                continue;
            };
            let lap = state.timer.lap_count();
            let clock = self.elapsed(change.at);
            self.lanes[lane].tire_changes.push(TireChangeRecord {
                at: change.at,
                clock,
                lap,
                tire_type: change.tire_type,
            });
        }
    }

    /// Race control calls rain (`rain`) or dry weather at `at`; it comes
    /// after the warning time of the rules. Refused in a race without
    /// rain and once it is over.
    pub fn call_weather(&mut self, rain: bool, at: Timestamp) -> Result<(), ControlError> {
        self.advance_if_time_up(at);
        if self.ended_at.is_some() {
            return Err(ControlError::Over);
        }
        if self.weather.is_none() {
            return Err(ControlError::NoRain);
        }
        self.advance(at);
        let clock = self.elapsed(at);
        let events = match &mut self.weather {
            Some(weather) => weather.call(rain, clock),
            None => Vec::new(),
        };
        for event in events {
            self.weather_happens(event, at);
        }
        self.settle_tires(at);
        Ok(())
    }

    /// Whether it rains.
    pub fn wet(&self) -> bool {
        self.weather.as_ref().is_some_and(Weather::wet)
    }

    /// The change of weather coming: rain or dry, and when on the race
    /// clock; `None` without rain or while nothing is coming.
    pub fn weather_coming(&self) -> Option<(bool, Duration)> {
        self.weather.as_ref()?.pending()
    }

    /// Whether the race has rain at all.
    pub fn has_rain(&self) -> bool {
        self.weather.is_some()
    }

    /// What the weather did so far, in order.
    pub fn weather_log(&self) -> &[WeatherRecord] {
        &self.weather_log
    }

    /// The tires of `lane` at `now`; `None` in a race without tire wear.
    pub fn tires(&self, lane: usize, now: Timestamp) -> Option<TireGauge> {
        self.lanes
            .get(lane)?
            .tires
            .as_ref()
            .map(|tires| tires.gauge(now))
    }

    /// The tire changes of `lane` so far, in order.
    pub fn tire_changes(&self, lane: usize) -> &[TireChangeRecord] {
        self.lanes
            .get(lane)
            .map_or(&[], |state| state.tire_changes.as_slice())
    }

    /// What the tires cost `lane` so far.
    pub fn tire_tally(&self, lane: usize) -> TireTally {
        self.lanes
            .get(lane)
            .map_or_else(TireTally::default, |state| state.tire_tally)
    }

    /// The percent of tread `lane`'s tires have left, once the race is
    /// over; `None` before, and in a race without tire wear.
    pub fn tires_left(&self, lane: usize) -> Option<f64> {
        self.ended_at?;
        Some(self.lanes.get(lane)?.tires.as_ref()?.level())
    }

    /// Stop-and-gos still due can no longer be served.
    fn close_penalties(&mut self) {
        for lane in 0..self.lanes.len() {
            self.penalties.close(lane);
        }
    }

    /// Race time at `now`. If the race clock stops during pauses, pauses
    /// are not counted. Once the time of a race ending with the metre lap
    /// ran out it stands still, but a moment before keeps its own.
    pub fn elapsed(&self, now: Timestamp) -> Duration {
        if self.time_up && self.ended_at.is_some_and(|up| now < up) {
            return self.clock_of(now);
        }
        let clock_stops = self.rules.pause.race_clock == RaceClockOnPause::Stops;
        let until = match (self.ended_at, self.paused_since) {
            (Some(ended), _) => ended,
            (None, Some(paused)) if clock_stops => paused,
            _ => now,
        };
        let elapsed = until.since(self.start).unwrap_or_default();
        if clock_stops {
            elapsed.saturating_sub(self.paused_total)
        } else {
            elapsed
        }
    }

    /// Whether the race clock runs now: not once the race is over or its
    /// time ran out for the metre lap, and in a pause only if the race
    /// profile lets it go on.
    pub fn clock_runs(&self) -> bool {
        self.ended_at.is_none()
            && (self.paused_since.is_none()
                || self.rules.pause.race_clock == RaceClockOnPause::Runs)
    }

    /// The race clock at `at`, also for a moment past: pauses before it are
    /// left out if the race clock stops during them.
    fn clock_of(&self, at: Timestamp) -> Duration {
        let at = self.ended_at.map_or(at, |ended| at.min(ended));
        let since = at.since(self.start).unwrap_or_default();
        if self.rules.pause.race_clock != RaceClockOnPause::Stops {
            return since;
        }
        let open = self.paused_since.map(|from| (from, at));
        let paused: Duration = self
            .pauses
            .iter()
            .copied()
            .chain(open)
            .map(|(from, to)| to.min(at).since(from).unwrap_or_default())
            .sum();
        since.saturating_sub(paused)
    }

    /// What the gauges of `lane` did so far: the levels at the start and
    /// after every lap, and the fuel taken in; `None` without fuel and tire
    /// wear.
    pub fn levels(&self, lane: usize) -> Option<LaneLevels> {
        let state = self.lanes.get(lane)?;
        if state.tank.is_none() && state.tires.as_ref().is_none_or(|tires| !tires.wears()) {
            return None;
        }
        Some(LaneLevels {
            start_fuel: state.start_levels.0,
            start_tires: state.start_levels.1,
            laps: state.lap_levels.clone(),
            inflows: state
                .tank
                .as_ref()
                .map_or(&[][..], Tank::inflows)
                .iter()
                .map(|inflow| ClockInflow {
                    from: self.clock_of(inflow.from),
                    to: self.clock_of(inflow.to),
                    from_level: inflow.from_level,
                    to_level: inflow.to_level,
                })
                .collect(),
        })
    }

    /// Time added to the race clock by pauses, if it stops during them.
    fn clock_stopped_for(&self) -> Duration {
        match self.rules.pause.race_clock {
            RaceClockOnPause::Runs => Duration::ZERO,
            RaceClockOnPause::Stops => self.paused_total,
        }
    }

    /// Records a pass at start/finish on `lane` (counting from 0). One from
    /// before the time of a race ending with the metre lap ran out counts
    /// also when it is reported after that, until race control enters the
    /// metre laps or ends the race; so does, as a lap off pace, the first
    /// of the lane up to [`ROLL_OUT`] after it.
    pub fn record(&mut self, lane: usize, at: Timestamp) -> RacePass {
        if let Some(pass) = self.record_rolling_out(lane, at) {
            return pass;
        }
        self.at_its_time(at, |race| race.record_now(lane, at))
    }

    /// The car on `lane` stands or passes over start/finish at `at`.
    fn arrive_at_start_finish(&mut self, lane: usize, at: Timestamp) {
        if let Some(state) = self.lanes.get_mut(lane)
            && state.refuel_point == RefuelPoint::StartFinish
        {
            state.at_refuel_point = true;
        }
        self.arrive_at_penalty_point(lane, RefuelPoint::StartFinish, at);
    }

    fn record_now(&mut self, lane: usize, at: Timestamp) -> RacePass {
        self.advance(at);
        self.arrive_at_start_finish(lane, at);
        match self.state() {
            RaceState::Over | RaceState::TimeUp => return RacePass::Rejected(RaceRejection::Over),
            RaceState::Paused => return RacePass::Rejected(RaceRejection::Paused),
            RaceState::Running => {}
        }
        let Some(state) = self.lanes.get_mut(lane) else {
            return RacePass::Rejected(RaceRejection::UnknownLane);
        };
        if state.finished() {
            return RacePass::Rejected(RaceRejection::AlreadyFinished);
        }
        if self.penalties.disqualified(lane) {
            return RacePass::Rejected(RaceRejection::Disqualified);
        }
        if self.knocked_out(lane).is_some() {
            return RacePass::Rejected(RaceRejection::KnockedOut);
        }
        if self.before_green(lane, at) {
            return RacePass::Rejected(RaceRejection::BeforeGreen);
        }
        let state = &mut self.lanes[lane];
        let outcome = state.timer.record(at);
        let lap = match outcome {
            PassOutcome::Lap(lap) => lap,
            _ => {
                if outcome == PassOutcome::Started {
                    state.lap_disturbed = false;
                }
                self.begin_stop(lane, at);
                return match outcome {
                    PassOutcome::Rejected(why) => RacePass::Rejected(RaceRejection::Lane(why)),
                    _ => RacePass::Started,
                };
            }
        };
        let pace = self.pace(lane, lap, at);
        let style = self.rules.driving_style.as_ref();
        let fuel_pace = pace.filter(|_| style.is_some_and(|style| style.fuel));
        let tire_pace = pace.filter(|_| style.is_some_and(|style| style.tires));
        let state = &mut self.lanes[lane];
        let apart = state.refuel_point == RefuelPoint::Apart;
        let had_fuel = state.tank.as_mut().is_none_or(|tank| {
            if apart {
                tank.complete_lap_during_stop(at, fuel_pace)
            } else {
                tank.complete_paced_lap(fuel_pace)
            }
        });
        let tire_lap = state
            .tires
            .as_mut()
            .map(|tires| tires.complete_lap(apart, tire_pace));
        if pace.is_some_and(|pace| pace.judged) {
            state.style_best = Some(state.style_best.map_or(lap, |best| best.min(lap)));
        }
        state.lap_disturbed = false;
        let tire_rules = self.rules.tires.as_ref();
        let clock = self.elapsed(at);
        let state = &mut self.lanes[lane];
        state.lap_levels.push(LapLevel {
            clock,
            fuel: state.tank.as_ref().map(|tank| tank.level(at)),
            tires: state.tires.as_ref().and_then(Tires::wear_level),
            pace: pace.filter(|pace| pace.judged).map(|pace| pace.factor),
        });
        if let Some(lap) = tire_lap {
            state.tire_tally.worn_laps += usize::from(lap.worn);
            state.tire_tally.wrong_type_laps += usize::from(lap.wrong_type);
        }
        let mut penalty = Duration::ZERO;
        if !had_fuel {
            match self.rules.fuel.as_ref().map(|fuel| fuel.empty_tank) {
                Some(EmptyTank::Penalty(fuel)) => penalty += fuel,
                _ => {
                    state.timer.uncount_last_lap();
                    self.begin_stop(lane, at);
                    return RacePass::Rejected(RaceRejection::EmptyTank);
                }
            }
        }
        if let (Some(lap), Some(rules)) = (tire_lap, tire_rules) {
            if lap.worn && rules.worn == WornTires::LapsDoNotCount {
                state.timer.uncount_last_lap();
                self.begin_stop(lane, at);
                return RacePass::Rejected(RaceRejection::WornTires);
            }
            let worn = rules.worn_penalty(lap.level).unwrap_or_default();
            let wrong = if lap.wrong_type {
                rules.wrong_type_penalty
            } else {
                Duration::ZERO
            };
            state.tire_tally.penalty += worn + wrong;
        }
        state.penalty += penalty;
        let clock = self.elapsed(at);
        self.lanes[lane].lap_clocks.push(clock);
        let count = self.lanes[lane].timer.lap_count();
        self.penalties.lap_completed(lane, count);
        if !self.finishes(lane, at) {
            self.begin_stop(lane, at);
            self.knock_out(at);
            if self.lanes[lane].timer.last_lap_off_pace() {
                return RacePass::LapOffPace(lap);
            }
            return RacePass::Lap(lap);
        }
        self.finish(lane, at, at);
        RacePass::Finished(lap)
    }

    /// How the lap of `lap` that `lane` completed at `at` is driven by
    /// driving style; `None` without. A lap that will not count, one with
    /// a pit stop or a pause, one begun in the heat before, and a lap
    /// without a reference use the normal amount; only the last is judged,
    /// setting the reference.
    fn pace(&self, lane: usize, lap: Duration, at: Timestamp) -> Option<Pace> {
        let style = self.rules.driving_style.as_ref()?;
        let state = &self.lanes[lane];
        let apart = state.refuel_point == RefuelPoint::Apart;
        let penalised_when_empty = matches!(
            self.rules.fuel.as_ref().map(|fuel| fuel.empty_tank),
            Some(EmptyTank::Penalty(_))
        );
        let fuel_counts = penalised_when_empty
            || state
                .tank
                .as_ref()
                .is_none_or(|tank| tank.lap_level(at, apart) > 0.0);
        let tires_count = match (&state.tires, &self.rules.tires) {
            (Some(tires), Some(rules)) => {
                rules.worn != WornTires::LapsDoNotCount || !rules.is_worn(tires.level())
            }
            _ => true,
        };
        // A stand under way at a refuel point apart that spans start/finish.
        let standing = state
            .stand_since
            .and_then(|since| at.since(since))
            .is_some_and(|stood| stood >= style.pit_stand);
        let off_pace = state.timer.last_lap_off_pace();
        if !fuel_counts || !tires_count || state.lap_disturbed || standing || off_pace {
            return Some(Pace::NORMAL);
        }
        let reference = match style.reference {
            StyleReference::OwnBest => state.style_best,
            StyleReference::FastestOfAll => {
                self.lanes.iter().filter_map(|lane| lane.style_best).min()
            }
        };
        Some(Pace {
            factor: reference.map_or(1.0, |reference| style.factor(lap, reference)),
            judged: true,
        })
    }

    /// The car on `lane` is over start/finish at `at`: a refuelling stop
    /// begins if the lane refuels there.
    fn begin_stop(&mut self, lane: usize, at: Timestamp) {
        let state = &mut self.lanes[lane];
        if state.refuel_point == RefuelPoint::StartFinish && !state.refuel_barred {
            if let Some(tank) = &mut state.tank {
                tank.arrive(at);
            }
            if let Some(tires) = &mut state.tires {
                tires.arrive(at);
            }
        }
    }

    /// The driver on `lane` finished with the lap completed at `at`, which
    /// is known at `now` (later, when a correction brought them to their
    /// goal). They get no more fuel from `now` on, also not for standing
    /// at the refuel point; if they were the last, the race ends at `now`.
    fn finish(&mut self, lane: usize, at: Timestamp, now: Timestamp) {
        let state = &mut self.lanes[lane];
        state.finished_at = Some(at);
        state.stand_since = None;
        if let Some(tank) = &mut state.tank {
            tank.leave(now);
        }
        if let Some(tires) = &mut state.tires {
            tires.leave();
        }
        self.penalties.close(lane);
        self.first_finish.get_or_insert(at);
        self.end_if_everyone_is_done(now);
    }

    /// The car on `lane` left the start/finish sensor at `at`, ending a
    /// refuelling stop if the lane refuels there.
    pub fn leave(&mut self, lane: usize, at: Timestamp) {
        self.at_its_time(at, |race| {
            race.advance(at);
            race.leave_point(lane, RefuelPoint::StartFinish, at);
            race.leave_penalty_point(lane, RefuelPoint::StartFinish, at);
        });
    }

    /// Where the car on `lane` serves a stop-and-go.
    fn penalty_point(&self, lane: usize) -> Option<RefuelPoint> {
        self.lanes.get(lane).map(|state| match state.refuel_point {
            RefuelPoint::Apart => RefuelPoint::Apart,
            _ => RefuelPoint::StartFinish,
        })
    }

    /// The car on `lane` reached `point` at `at`.
    fn arrive_at_penalty_point(&mut self, lane: usize, point: RefuelPoint, at: Timestamp) {
        if self.penalty_point(lane) != Some(point) {
            return;
        }
        let running = self.state() == RaceState::Running;
        let state = &mut self.lanes[lane];
        state.at_penalty_point = true;
        // A new arrival: it must have left since the last one.
        state.stand_since = (running && !state.finished()).then_some(at);
    }

    /// The car on `lane` left `point` at `at`: a long enough stand there
    /// serves a stop-and-go that is due.
    fn leave_penalty_point(&mut self, lane: usize, point: RefuelPoint, at: Timestamp) {
        if self.penalty_point(lane) != Some(point) {
            return;
        }
        let state = &mut self.lanes[lane];
        state.at_penalty_point = false;
        let stood = state
            .stand_since
            .take()
            .and_then(|since| at.since(since))
            .unwrap_or_default();
        if self
            .rules
            .driving_style
            .as_ref()
            .is_some_and(|style| stood >= style.pit_stand)
        {
            state.lap_disturbed = true;
        }
        if stood >= self.rules.stop_and_go.stand {
            self.penalties.serve(lane);
        }
    }

    /// How long the car on `lane` has stood still at `now` where it serves
    /// a stop-and-go, while one is due; `None` if it is not standing there
    /// or owes none.
    pub fn stop_and_go_stand(&self, lane: usize, now: Timestamp) -> Option<Duration> {
        let state = self.lanes.get(lane)?;
        self.penalties.due(lane, state.timer.lap_count())?;
        state
            .stand_since
            .map(|since| now.since(since).unwrap_or_default())
    }

    /// Gives `penalty` to the driver on `lane` at `at`, also after the
    /// race is over.
    pub fn penalize(
        &mut self,
        lane: usize,
        penalty: Penalty,
        at: Timestamp,
    ) -> Result<PenaltyId, PenaltyError> {
        if lane >= self.lanes.len() {
            return Err(PenaltyError::UnknownLane);
        }
        self.advance_if_time_up(at);
        if self.rules.knockout.is_some() {
            self.advance(at);
        }
        let state = &self.lanes[lane];
        let open = !state.finished() && self.ended_at.is_none() && self.knocked_out(lane).is_none();
        let id = self
            .penalties
            .give(lane, penalty, state.timer.lap_count(), open);
        if penalty == Penalty::Disqualified {
            let state = &mut self.lanes[lane];
            state.stand_since = None;
            // A stop under way ends: a disqualified car gets no more fuel.
            if let Some(tank) = &mut state.tank {
                tank.leave(at);
            }
            if let Some(tires) = &mut state.tires {
                tires.leave();
            }
            self.end_if_everyone_is_done(at);
        }
        // Laps taken off may change who is last.
        self.knock_out(at);
        Ok(id)
    }

    /// Takes the penalty `id` back.
    pub fn revoke_penalty(&mut self, id: PenaltyId) -> Result<PenaltyRecord, PenaltyError> {
        self.penalties.revoke(id)
    }

    /// The penalties of this race.
    pub fn penalties(&self) -> &PenaltyBook {
        &self.penalties
    }

    /// Ends the race at `at` once every driver has finished or is
    /// disqualified. Lanes nobody drives on are not waited for, unless
    /// every lane is left out.
    fn end_if_everyone_is_done(&mut self, at: Timestamp) {
        // Also not while waiting for the metre laps.
        if self.ended_at.is_some() {
            return;
        }
        if self.rules.knockout.is_some() {
            self.knock_out(at);
            return;
        }
        let done = (0..self.lanes.len()).all(|lane| {
            self.left_out(lane) || self.lanes[lane].finished() || self.penalties.disqualified(lane)
        });
        if done && !self.is_over() {
            self.close(at.max(self.latest_moment()));
        }
    }

    /// The latest moment the race knows of: a lap completed, a finish or
    /// the begin of the pause under way. The race never ends before it.
    fn latest_moment(&self) -> Timestamp {
        let laps = self.lanes.iter().filter_map(|lane| {
            let last = lane.timer.timed_laps().last().map(|lap| lap.end);
            last.max(lane.finished_at)
        });
        let pauses = self.pauses.iter().map(|&(_, to)| to);
        laps.chain(pauses)
            .chain(self.paused_since)
            .fold(self.start, Timestamp::max)
    }

    /// The lanes still in a knock-out race: not knocked out, not
    /// disqualified and not left out, in lane order.
    fn remaining(&self) -> Vec<usize> {
        (0..self.lanes.len())
            .filter(|&lane| {
                !self.lanes[lane].left_out
                    && !self.penalties.disqualified(lane)
                    && self.knocked_out(lane).is_none()
            })
            .collect()
    }

    /// Of the lanes still in, the one placed last now.
    fn last_remaining(&self) -> Option<usize> {
        let remaining = self.remaining();
        self.distance_ranking()
            .into_iter()
            .rfind(|lane| remaining.contains(lane))
    }

    /// The racing time at `now`: from the start signal, without any
    /// pause, whatever the race clock does during them.
    fn racing_time(&self, now: Timestamp) -> Duration {
        let until = self.ended_at.or(self.paused_since).unwrap_or(now);
        until
            .since(self.start)
            .unwrap_or_default()
            .saturating_sub(self.paused_total)
    }

    /// `ahead` before `now`.
    fn before(now: Timestamp, ahead: Duration) -> Timestamp {
        Timestamp::from_duration(now.since_origin().saturating_sub(ahead))
    }

    /// Works out the warnings and knock-outs of a knock-out race due by
    /// `now`, each at its own moment; ends the race once one driver is
    /// left. Nothing falls while the race is paused.
    fn knock_out(&mut self, now: Timestamp) {
        let Some(rules) = self.rules.knockout else {
            return;
        };
        loop {
            if self.is_over() {
                return;
            }
            let taking_part = self.lanes.iter().filter(|lane| !lane.left_out).count();
            let remaining = self.remaining();
            if remaining.len() < 2 {
                if taking_part >= 2 {
                    self.seal(now);
                }
                return;
            }
            if self.state() != RaceState::Running {
                return;
            }
            let section = self.knockout.knockouts.len() + 1;
            let warned = self.knockout.warned >= section;
            let (warn_at, out_at) = match rules.every {
                KnockoutInterval::Laps(every) => {
                    let leader = remaining
                        .iter()
                        .map(|&lane| self.net_laps(lane))
                        .max()
                        .unwrap_or(0);
                    let end = every.max(1) * section;
                    let warn = rules.warn_laps > 0 && leader + rules.warn_laps >= end;
                    (warn.then_some(now), (leader >= end).then_some(now))
                }
                KnockoutInterval::Time(every) => {
                    let clock = self.racing_time(now);
                    let end = every * section as u32;
                    let warn = end.saturating_sub(rules.warn_time);
                    let warn_at = (!rules.warn_time.is_zero() && clock >= warn)
                        .then(|| Self::before(now, clock - warn));
                    let out_at = (clock >= end).then(|| Self::before(now, clock - end));
                    (warn_at, out_at)
                }
            };
            if let (Some(at), false) = (warn_at, warned) {
                self.knockout.warned = section;
                if let Some(lane) = self.last_remaining() {
                    self.knockout
                        .log
                        .push(KnockoutEvent::Warning { lane, at, section });
                }
            }
            let Some(at) = out_at else {
                return;
            };
            let Some(lane) = self.last_remaining() else {
                return;
            };
            let knockout = Knockout {
                lane,
                at,
                clock: self.elapsed(at),
                laps: self.net_laps(lane),
                section,
            };
            self.knockout.knockouts.push(knockout);
            self.knockout.log.push(KnockoutEvent::Out(knockout));
            self.knockout.warned = self.knockout.warned.max(section);
            let state = &mut self.lanes[lane];
            state.stand_since = None;
            if let Some(tank) = &mut state.tank {
                tank.leave(at);
            }
            if let Some(tires) = &mut state.tires {
                tires.leave();
            }
            self.penalties.close(lane);
            if self.remaining().len() < 2 {
                self.seal(at);
                return;
            }
        }
    }

    /// When the driver on `lane` was knocked out, if they were.
    pub fn knocked_out(&self, lane: usize) -> Option<Knockout> {
        self.knockout
            .knockouts
            .iter()
            .find(|k| k.lane == lane)
            .copied()
    }

    /// The drivers knocked out so far, in order.
    pub fn knockouts(&self) -> &[Knockout] {
        &self.knockout.knockouts
    }

    /// The warnings and knock-outs so far, in order.
    pub fn knockout_log(&self) -> &[KnockoutEvent] {
        &self.knockout.log
    }

    /// The driver warned to go out at the end of the section, while the
    /// race runs: whoever of those still in is last now.
    fn danger(&self) -> Option<usize> {
        let section = self.knockout.knockouts.len() + 1;
        (self.rules.knockout.is_some() && !self.is_over() && self.knockout.warned >= section)
            .then(|| self.last_remaining())
            .flatten()
    }

    /// Where a knock-out race stands at `now`; `None` in any other race.
    pub fn knockout_state(&self, now: Timestamp) -> Option<KnockoutState> {
        let rules = self.rules.knockout?;
        let section = self.knockout.knockouts.len() + 1;
        let remaining = self.remaining();
        let due = match rules.every {
            KnockoutInterval::Laps(every) => {
                let leader = remaining
                    .iter()
                    .map(|&lane| self.net_laps(lane))
                    .max()
                    .unwrap_or(0);
                KnockoutDue::Laps((every.max(1) * section).saturating_sub(leader))
            }
            KnockoutInterval::Time(every) => {
                KnockoutDue::Time((every * section as u32).saturating_sub(self.racing_time(now)))
            }
        };
        Some(KnockoutState {
            section,
            due,
            remaining: remaining.len(),
            danger: self.danger(),
        })
    }

    /// Lane indices, best first, in a knock-out race: those still in by
    /// distance, then those knocked out, the last to go first, then lanes
    /// left out and the disqualified.
    fn knockout_ranking(&self) -> Vec<usize> {
        let remaining = self.remaining();
        let mut order: Vec<usize> = self
            .distance_ranking()
            .into_iter()
            .filter(|lane| remaining.contains(lane))
            .collect();
        order.extend(
            self.knockout
                .knockouts
                .iter()
                .rev()
                .map(|k| k.lane)
                .filter(|&lane| !self.penalties.disqualified(lane)),
        );
        order.extend((0..self.lanes.len()).filter(|&lane| {
            self.lanes[lane].left_out
                && !self.penalties.disqualified(lane)
                && self.knocked_out(lane).is_none()
        }));
        order.extend(
            self.distance_ranking()
                .into_iter()
                .filter(|&lane| self.penalties.disqualified(lane)),
        );
        order
    }

    /// `lane`'s laps, corrected, with those set by hand and without those
    /// taken off by penalties.
    fn net_laps(&self, lane: usize) -> usize {
        self.counted_laps(lane)
            .saturating_sub(self.penalties.laps(lane))
    }

    /// `lane`'s laps, corrected and with those set by hand.
    fn counted_laps(&self, lane: usize) -> usize {
        let timed = self.timed_laps(lane).len() as i64;
        let count = timed.saturating_add(self.corrections.lap_adjustment(lane));
        usize::try_from(count).unwrap_or(0)
    }

    /// `lane`'s completed laps as corrected, with when each was completed.
    fn timed_laps(&self, lane: usize) -> Vec<TimedLap> {
        self.lanes.get(lane).map_or_else(Vec::new, |state| {
            self.corrections.apply(lane, state.timer.timed_laps())
        })
    }

    /// The race clock at `at`, a moment `lane` completed a lap (or one a
    /// correction moved it to): from the clock of the lap timed then or
    /// just after.
    fn clock_at(&self, lane: usize, at: Timestamp) -> Duration {
        let state = &self.lanes[lane];
        let timed = state.timer.timed_laps();
        let laps = timed.iter().zip(&state.lap_clocks);
        let after = laps.clone().find(|(lap, _)| lap.end >= at);
        match after.or_else(|| laps.clone().next_back()) {
            Some((lap, &clock)) => match lap.end.since(at) {
                Some(before) => clock.saturating_sub(before),
                None => clock + at.since(lap.end).unwrap_or_default(),
            },
            None => self.elapsed(at),
        }
    }

    /// Corrects the laps of `lane` at `at`, e.g. after a pass the sensor
    /// missed; also after the race is over. A lane the correction brings
    /// to its goal finishes with its last counted lap.
    pub fn correct(
        &mut self,
        lane: usize,
        correction: Correction,
        at: Timestamp,
    ) -> Result<CorrectionId, CorrectionError> {
        if lane >= self.lanes.len() {
            return Err(CorrectionError::UnknownLane);
        }
        if self.rules.knockout.is_some() {
            self.advance(at);
        }
        let laps = self.timed_laps(lane);
        let count = self.counted_laps(lane) as i64;
        CorrectionBook::check(correction, &laps, count, at)?;
        let id = self.corrections.give(lane, correction);
        self.finish_if_corrected_to_goal(lane, at);
        self.knock_out(at);
        Ok(id)
    }

    /// Finishes `lane` with its last counted lap if a correction made at
    /// `at` brought it to its goal while it was still driving.
    fn finish_if_corrected_to_goal(&mut self, lane: usize, at: Timestamp) {
        if self.ended_at.is_some()
            || self.lanes[lane].finished()
            || self.penalties.disqualified(lane)
        {
            return;
        }
        let Some(last) = self.timed_laps(lane).last().map(|lap| lap.end) else {
            return;
        };
        if self.finishes(lane, last) {
            self.finish(lane, last, at.max(last));
        }
    }

    /// Takes the correction `id` back; only the latest of its lane.
    pub fn revoke_correction(
        &mut self,
        id: CorrectionId,
    ) -> Result<CorrectionRecord, CorrectionError> {
        self.corrections.revoke(id)
    }

    /// The corrections of this race.
    pub fn corrections(&self) -> &CorrectionBook {
        &self.corrections
    }

    /// The car on `lane` reached its refuel point apart from start/finish
    /// at `at`: it stands over its refuel sensor or entered its refuel
    /// zone. Ignored on a lane that refuels elsewhere or nowhere.
    pub fn enter_refuel_point(&mut self, lane: usize, at: Timestamp) {
        self.at_its_time(at, |race| race.enter_refuel_point_now(lane, at));
    }

    fn enter_refuel_point_now(&mut self, lane: usize, at: Timestamp) {
        self.advance(at);
        let running = self.state() == RaceState::Running;
        let refuels = self.refuels(lane);
        let Some(state) = self
            .lanes
            .get_mut(lane)
            .filter(|state| state.refuel_point == RefuelPoint::Apart)
        else {
            return;
        };
        state.at_refuel_point = true;
        if running && refuels {
            if let Some(tank) = &mut state.tank {
                tank.arrive(at);
            }
            if let Some(tires) = &mut state.tires {
                tires.arrive(at);
            }
        }
        self.arrive_at_penalty_point(lane, RefuelPoint::Apart, at);
    }

    /// The car on `lane` left its refuel point apart from start/finish at
    /// `at`, ending a refuelling stop.
    pub fn leave_refuel_point(&mut self, lane: usize, at: Timestamp) {
        self.at_its_time(at, |race| {
            race.advance(at);
            race.leave_point(lane, RefuelPoint::Apart, at);
            race.leave_penalty_point(lane, RefuelPoint::Apart, at);
        });
    }

    /// The car on `lane` left `point` at `at`; only matters if it is the
    /// lane's refuel point.
    fn leave_point(&mut self, lane: usize, point: RefuelPoint, at: Timestamp) {
        let Some(state) = self
            .lanes
            .get_mut(lane)
            .filter(|state| state.refuel_point == point)
        else {
            return;
        };
        state.at_refuel_point = false;
        if let Some(tank) = &mut state.tank {
            tank.leave(at);
        }
        if let Some(tires) = &mut state.tires {
            tires.leave();
        }
    }

    /// From `at` on the car on `lane` gets no more fuel, e.g. once it has
    /// made the last pit stop the race allows; a stop under way ends.
    pub fn bar_refuel(&mut self, lane: usize, at: Timestamp) {
        self.at_its_time(at, |race| race.bar_refuel_now(lane, at));
    }

    fn bar_refuel_now(&mut self, lane: usize, at: Timestamp) {
        self.advance(at);
        let Some(state) = self.lanes.get_mut(lane) else {
            return;
        };
        state.refuel_barred = true;
        if let Some(tank) = &mut state.tank {
            tank.leave(at);
        }
        if let Some(tires) = &mut state.tires {
            tires.leave();
        }
    }

    /// Whether the car on `lane` may still take fuel and change tires: it
    /// has not finished, is not barred from refuelling, disqualified or
    /// knocked out.
    fn refuels(&self, lane: usize) -> bool {
        self.lanes.get(lane).is_some_and(|state| {
            !state.finished()
                && !state.refuel_barred
                && !self.penalties.disqualified(lane)
                && self.knocked_out(lane).is_none()
        })
    }

    /// Whether the car on `lane` gets no more fuel.
    pub fn refuel_barred(&self, lane: usize) -> bool {
        self.lanes
            .get(lane)
            .is_some_and(|state| state.refuel_barred)
    }

    /// Whether the car on `lane` stands at its lane's refuel point now,
    /// whatever the state of the race.
    pub fn at_refuel_point(&self, lane: usize) -> bool {
        self.lanes
            .get(lane)
            .is_some_and(|lane| lane.at_refuel_point)
    }

    /// The times of the laps `lane` has completed, in order, as
    /// corrected.
    pub fn laps(&self, lane: usize) -> Vec<Duration> {
        self.timed_laps(lane).iter().map(|lap| lap.time).collect()
    }

    /// The laps of `lane`, as corrected and counted from 1, that count but
    /// whose times say nothing ([`TimedLap::off_pace`]), in order.
    pub fn laps_off_pace(&self, lane: usize) -> Vec<usize> {
        let laps = self.timed_laps(lane);
        (1..=laps.len())
            .filter(|&lap| laps[lap - 1].off_pace)
            .collect()
    }

    /// The laps of `lane` as a consistency race looks at them: its first,
    /// which such a race leaves out anyway, then every lap at pace.
    pub(crate) fn laps_at_pace(&self, lane: usize) -> Vec<Duration> {
        self.timed_laps(lane)
            .iter()
            .enumerate()
            .filter(|(index, lap)| *index == 0 || !lap.off_pace)
            .map(|(_, lap)| lap.time)
            .collect()
    }

    /// Whether the last lap of `lane` counts without a time that says
    /// anything ([`TimedLap::off_pace`]).
    pub(crate) fn last_lap_off_pace(&self, lane: usize) -> bool {
        self.timed_laps(lane).last().is_some_and(|lap| lap.off_pace)
    }

    /// The race clock at the end of each of `lane`'s laps as corrected,
    /// in order, e.g. to tell who drove them.
    pub fn lap_clocks(&self, lane: usize) -> Vec<Duration> {
        if lane >= self.lanes.len() {
            return Vec::new();
        }
        self.timed_laps(lane)
            .iter()
            .map(|lap| self.clock_at(lane, lap.end))
            .collect()
    }

    /// `lane`'s laps as timed, before any correction, each ending at the
    /// race clock it was completed at (a [`Timestamp`] from the start
    /// signal), e.g. to correct them again in a saved result.
    pub fn raw_laps(&self, lane: usize) -> Vec<TimedLap> {
        self.lanes.get(lane).map_or_else(Vec::new, |state| {
            state
                .timer
                .timed_laps()
                .iter()
                .zip(&state.lap_clocks)
                .map(|(lap, &clock)| TimedLap {
                    end: Timestamp::from_duration(clock),
                    ..*lap
                })
                .collect()
        })
    }

    /// `lane`'s total so far: the race clock when its last counted lap was
    /// completed (from the start signal, without pauses if the clock stops
    /// during them), plus its penalties. `None` before its first lap.
    pub fn total_time(&self, lane: usize) -> Option<Duration> {
        let last = self.timed_laps(lane).last()?.end;
        Some(self.clock_at(lane, last) + self.penalty(lane))
    }

    /// Penalty time added to `lane`'s total so far.
    pub fn penalty(&self, lane: usize) -> Duration {
        self.lanes.get(lane).map_or(Duration::ZERO, |state| {
            state.penalty + state.tire_tally.penalty + self.penalties.time(lane)
        })
    }

    /// The tank of `lane` at `now`; `None` in a race without fuel.
    pub fn fuel(&self, lane: usize, now: Timestamp) -> Option<FuelGauge> {
        let lane = self.lanes.get(lane)?;
        lane.tank.as_ref().map(|tank| tank.gauge(now))
    }

    /// The percent of fuel `lane` has left, once the race is over; `None`
    /// before, and in a race without fuel.
    pub fn fuel_left(&self, lane: usize) -> Option<f64> {
        let ended = self.ended_at?;
        Some(self.lanes.get(lane)?.tank.as_ref()?.level(ended))
    }

    /// Whether the lap `lane` completed at `at` ends its race. After the
    /// leader, only a lap completed once the leader had finished does,
    /// so a correction to a lap from before leaves the driver racing.
    fn finishes(&self, lane: usize, at: Timestamp) -> bool {
        match self.rules.finish_rule {
            FinishRule::EachDriver => self.reached_goal(lane, at),
            FinishRule::AfterLeader => {
                self.first_finish.is_some_and(|first| at >= first)
                    || (self.reached_goal(lane, at) && self.leader() == Some(lane))
            }
        }
    }

    fn reached_goal(&self, lane: usize, at: Timestamp) -> bool {
        // Nobody finishes a race ending with the metre lap by a pass.
        if self.rules.knockout.is_some() || self.rules.ends_with_metre_lap() {
            return false;
        }
        match self.rules.mode {
            RaceMode::Laps(laps) => self.net_laps(lane) >= laps,
            RaceMode::Time(duration) => at >= self.start + duration + self.clock_stopped_for(),
        }
    }

    /// Who is ahead on the track: the most laps, also in a consistency
    /// race, where it decides who finishes after the leader. Never a lane
    /// left out.
    fn leader(&self) -> Option<usize> {
        self.distance_ranking()
            .into_iter()
            .find(|&lane| !self.placed_after(lane))
    }

    /// Lane indices, leader first, as the race's ranking places them.
    fn ranking(&self) -> Vec<usize> {
        if self.rules.knockout.is_some() {
            return self.knockout_ranking();
        }
        match self.rules.ranking {
            Ranking::Distance => self.distance_ranking(),
            Ranking::Consistency => self.consistency_ranking(),
        }
    }

    /// Lane indices, leader first: most laps (without those taken off),
    /// then the longest metre lap, then who completed their laps first
    /// (penalties added; laps added by hand after laps driven), then lane
    /// order; lanes left out after those with a driver, the disqualified
    /// last.
    fn distance_ranking(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.lanes.len()).collect();
        order.sort_by_cached_key(|&lane| {
            (
                self.penalties.disqualified(lane),
                self.placed_after(lane),
                Reverse(self.net_laps(lane)),
                Reverse(self.marks(lane)),
                self.crossed_key(lane),
                lane,
            )
        });
        order
    }

    /// Lane indices, best first, in a consistency race: the smallest
    /// spread with time penalties on top, then more laps; those not rated
    /// yet after them by laps; then as in a race by distance.
    fn consistency_ranking(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.lanes.len()).collect();
        order.sort_by_cached_key(|&lane| {
            let score = self.spread(lane).score(self.penalty(lane));
            (
                self.penalties.disqualified(lane),
                self.placed_after(lane),
                score.is_none(),
                score,
                Reverse(self.net_laps(lane)),
                Reverse(self.marks(lane)),
                self.crossed_key(lane),
                lane,
            )
        });
        order
    }

    /// [`Self::crossed`] as it orders lanes on the same laps: earlier
    /// first; then the lanes with laps added by hand, which have no time
    /// (also when they completed laps of their own), by their last pass;
    /// a lane that completed no lap (whose laps were all set by hand)
    /// last.
    fn crossed_key(&self, lane: usize) -> (bool, bool, Option<Timestamp>) {
        let crossed = self.crossed(lane);
        let added = !self.added_laps_at_last_pass && self.laps_added(lane);
        (added, crossed.is_none(), crossed)
    }

    /// The spread of `lane`'s laps as a consistency race counts them.
    fn spread(&self, lane: usize) -> RaceSpread {
        race_spread([self.laps_at_pace(lane).as_slice()])
    }

    /// How evenly `lane` laps, in a consistency race; `None` in any other.
    fn live_consistency(&self, lane: usize) -> Option<LiveConsistency> {
        (self.rules.ranking == Ranking::Consistency).then(|| {
            let laps = self.laps_at_pace(lane);
            LiveConsistency {
                spread: race_spread([laps.as_slice()]),
                last_off_mean_ms: last_off_mean_ms(&laps),
            }
        })
    }

    /// When `lane` completed its last counted lap, with its penalties added.
    pub(crate) fn crossed(&self, lane: usize) -> Option<Timestamp> {
        self.timed_laps(lane)
            .last()
            .map(|lap| lap.end + self.penalty(lane))
    }

    /// Current standings, leader first.
    pub fn standings(&self) -> Vec<Standing> {
        let ranking = self.ranking();
        let danger = self.danger();
        let Some(&leader) = ranking.first() else {
            return Vec::new();
        };
        let leader_crossed = self.crossed(leader);
        let leader_laps = self.net_laps(leader);
        ranking
            .iter()
            .enumerate()
            .map(|(position, &lane)| {
                let state = &self.lanes[lane];
                let timer = &state.timer;
                let mut timed = self.timed_laps(lane);
                timed.retain(|lap| !lap.off_pace);
                let laps = self.net_laps(lane);
                let disqualified = self.penalties.disqualified(lane);
                let consistency = self.live_consistency(lane);
                let knocked_out = self.knocked_out(lane);
                let gap = if position == 0
                    || leader_laps == 0
                    || disqualified
                    || consistency.is_some()
                    || knocked_out.is_some()
                {
                    None
                } else if laps < leader_laps {
                    Some(Gap::Laps(leader_laps - laps))
                } else {
                    self.crossed(lane)
                        .zip(leader_crossed)
                        .and_then(|(own, leaders)| own.since(leaders))
                        .map(Gap::Time)
                };
                Standing {
                    lane,
                    laps,
                    last_lap: timed.last().map(|lap| lap.time),
                    best_lap: timed.iter().map(|lap| lap.time).min(),
                    finished: state.finished(),
                    gap,
                    penalty: self.penalty(lane),
                    laps_deducted: self.penalties.laps(lane),
                    disqualified,
                    stop_and_go: self.penalties.due(lane, timer.lap_count()),
                    consistency,
                    knocked_out,
                    in_danger: danger == Some(lane),
                    metre_lap: self.metre_lap(lane),
                }
            })
            .collect()
    }

    /// When the driver on `lane` finished; `None` while they still drive.
    /// Once they have, nothing makes them drive again: penalties and
    /// corrections, also one taken back, leave them finished.
    pub fn finished_at(&self, lane: usize) -> Option<Timestamp> {
        self.lanes.get(lane)?.finished_at
    }

    /// Whether every driver has finished or race control ended the race.
    pub fn is_over(&self) -> bool {
        self.state() == RaceState::Over
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::penalty::PenaltyStatus;

    const MIN_LAP: Duration = Duration::from_millis(1_500);
    const START: Timestamp = Timestamp::from_millis(10_000);

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    /// `millis` after the start signal.
    fn t(millis: u64) -> Timestamp {
        START + ms(millis)
    }

    const CONTINUE: PauseRules = PauseRules {
        running_lap: RunningLapOnPause::Continue,
        race_clock: RaceClockOnPause::Runs,
    };

    fn track(lanes: usize) -> TrackSettings {
        TrackSettings {
            first_pass: FirstPass::CompletesLap,
            lanes: vec![LaneSettings::new(MIN_LAP); lanes],
        }
    }

    fn race_with(lanes: usize, mode: RaceMode, pause: PauseRules) -> Race {
        let rules = RaceRules {
            driving_style: None,
            stop_and_go: Default::default(),
            ranking: Default::default(),
            knockout: None,
            mode,
            finish_rule: FinishRule::EachDriver,
            time_end: TimeEnd::FinishLap,
            pause,
            fuel: None,
            tires: None,
            rain: None,
        };
        Race::start(track(lanes), rules, START)
    }

    fn race(lanes: usize, mode: RaceMode, finish_rule: FinishRule) -> Race {
        let rules = RaceRules {
            driving_style: None,
            stop_and_go: Default::default(),
            ranking: Default::default(),
            knockout: None,
            mode,
            finish_rule,
            time_end: TimeEnd::FinishLap,
            pause: CONTINUE,
            fuel: None,
            tires: None,
            rain: None,
        };
        Race::start(track(lanes), rules, START)
    }

    #[test]
    fn passes_count_as_laps_per_lane() {
        let mut race = race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(race.record(0, t(4_000)), RacePass::Lap(ms(4_000)));
        assert_eq!(race.record(1, t(4_500)), RacePass::Lap(ms(4_500)));
        assert_eq!(race.record(0, t(8_100)), RacePass::Lap(ms(4_100)));
        let laps: Vec<_> = race.standings().iter().map(|s| (s.lane, s.laps)).collect();
        assert_eq!(laps, [(0, 2), (1, 1)]);
    }

    #[test]
    fn first_pass_follows_the_grid_setting() {
        let mut track = track(1);
        track.first_pass = FirstPass::StartsTiming;
        let rules = race(1, RaceMode::Laps(10), FinishRule::EachDriver).rules;
        let mut race = Race::start(track, rules, START);
        assert_eq!(race.record(0, t(300)), RacePass::Started);
        assert_eq!(race.record(0, t(4_300)), RacePass::Lap(ms(4_000)));
    }

    #[test]
    fn lane_rejections_are_passed_on() {
        let mut race = race(1, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(
            race.record(0, t(200)),
            RacePass::Rejected(RaceRejection::Lane(Rejection::TooSoon))
        );
    }

    #[test]
    fn unknown_lane_is_rejected() {
        let mut race = race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(
            race.record(2, t(4_000)),
            RacePass::Rejected(RaceRejection::UnknownLane)
        );
    }

    fn standing(race: &Race, lane: usize) -> Standing {
        race.standings()
            .into_iter()
            .find(|standing| standing.lane == lane)
            .unwrap()
    }

    #[test]
    fn a_missed_pass_is_added_by_splitting_the_long_lap() {
        let mut race = race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(0, t(12_000));
        race.record(1, t(4_000));
        race.record(1, t(8_000));
        race.record(1, t(12_500));
        assert_eq!(order(&race), [1, 0]);
        let id = race
            .correct(0, Correction::SplitLap { lap: 2 }, t(13_000))
            .unwrap();
        assert_eq!(id, CorrectionId(0));
        assert_eq!(race.laps(0), [ms(4_000), ms(4_000), ms(4_000)]);
        let corrected = standing(&race, 0);
        assert_eq!(corrected.laps, 3);
        assert_eq!(corrected.best_lap, Some(ms(4_000)));
        assert_eq!(race.total_time(0), Some(ms(12_000)));
        // Lane 0 completed its third lap before lane 1 did.
        assert_eq!(order(&race), [0, 1]);
        // Laps after it come on top.
        race.record(0, t(16_100));
        assert_eq!(race.laps(0).len(), 4);
        assert_eq!(race.laps(0)[3], ms(4_100));
    }

    #[test]
    fn a_removed_lap_goes_into_the_next_one() {
        let mut race = race(1, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(0, t(5_600));
        race.correct(0, Correction::RemoveLap { lap: 2 }, t(6_000))
            .unwrap();
        assert_eq!(race.laps(0), [ms(4_000)]);
        assert_eq!(race.total_time(0), Some(ms(4_000)));
        race.record(0, t(8_100));
        assert_eq!(race.laps(0), [ms(4_000), ms(4_100)]);
        assert_eq!(standing(&race, 0).laps, 2);
        assert_eq!(race.total_time(0), Some(ms(8_100)));
    }

    #[test]
    fn a_lap_time_set_moves_the_pass() {
        let mut race = race(1, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(0, t(8_000));
        let set = Correction::SetLapTime {
            lap: 2,
            time: ms(3_500),
        };
        race.correct(0, set, t(9_000)).unwrap();
        assert_eq!(race.laps(0), [ms(4_000), ms(3_500)]);
        assert_eq!(race.total_time(0), Some(ms(7_500)));
        assert_eq!(standing(&race, 0).last_lap, Some(ms(3_500)));
        // Not past the moment it is set.
        let too_long = Correction::SetLapTime {
            lap: 2,
            time: ms(6_000),
        };
        assert_eq!(
            race.correct(0, too_long, t(9_000)),
            Err(CorrectionError::InvalidTime)
        );
    }

    #[test]
    fn a_driver_finished_at_a_moment_stays_finished() {
        let mut race = race(3, RaceMode::Laps(2), FinishRule::EachDriver);
        race.record(0, t(4_000));
        assert_eq!(race.finished_at(0), None);
        race.record(0, t(8_000));
        assert_eq!(race.finished_at(0), Some(t(8_000)));
        // Neither laps taken off nor a penalty make them drive again.
        race.correct(0, Correction::RemoveLap { lap: 1 }, t(9_000))
            .unwrap();
        race.penalize(0, Penalty::Laps(1), t(9_000)).unwrap();
        assert_eq!(race.finished_at(0), Some(t(8_000)));
        // Finished by a correction: with the last lap counted.
        race.record(1, t(10_000));
        let id = race
            .correct(1, Correction::AdjustLaps(1), t(12_000))
            .unwrap();
        assert_eq!(race.finished_at(1), Some(t(10_000)));
        race.revoke_correction(id).unwrap();
        assert_eq!(race.finished_at(1), Some(t(10_000)));
        assert_eq!(race.finished_at(2), None);
        assert_eq!(race.finished_at(3), None, "no such lane");
    }

    #[test]
    fn laps_are_set_without_times_and_corrections_taken_back() {
        let mut race = race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(0, t(4_000));
        let id = race
            .correct(0, Correction::AdjustLaps(2), t(5_000))
            .unwrap();
        assert_eq!(standing(&race, 0).laps, 3);
        assert_eq!(race.laps(0), [ms(4_000)]);
        assert_eq!(
            race.correct(1, Correction::AdjustLaps(-1), t(5_000)),
            Err(CorrectionError::InvalidLaps)
        );
        assert_eq!(
            race.correct(2, Correction::AdjustLaps(1), t(5_000)),
            Err(CorrectionError::UnknownLane)
        );
        assert!(race.revoke_correction(id).unwrap().revoked);
        assert_eq!(standing(&race, 0).laps, 1);
        assert_eq!(race.corrections().records().len(), 1);
    }

    #[test]
    fn a_correction_that_reaches_the_goal_finishes_at_the_last_pass() {
        let mut race = race(2, RaceMode::Laps(3), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(0, t(12_000));
        race.record(1, t(4_000));
        race.correct(0, Correction::SplitLap { lap: 2 }, t(13_000))
            .unwrap();
        let finished = standing(&race, 0);
        assert!(finished.finished);
        assert_eq!(finished.laps, 3);
        assert_eq!(race.total_time(0), Some(ms(12_000)));
        assert!(!race.is_over());
        assert_eq!(
            race.record(0, t(16_000)),
            RacePass::Rejected(RaceRejection::AlreadyFinished)
        );
        // The last driver brought to the goal ends the race, when the
        // correction is made: the race clock ran until then.
        race.correct(1, Correction::AdjustLaps(2), t(14_000))
            .unwrap();
        assert!(race.is_over());
        assert_eq!(race.finished_at(1), Some(t(4_000)));
        assert_eq!(race.elapsed(t(30_000)), ms(14_000));
        // Its laps added by hand have no time: it comes after lane 0,
        // which drove all of its laps, though its last pass came first.
        assert_eq!(order(&race), [0, 1]);
    }

    #[test]
    fn the_race_clock_runs_until_the_end_and_in_a_pause_as_the_rules_say() {
        for (clock, in_pause) in [
            (RaceClockOnPause::Runs, true),
            (RaceClockOnPause::Stops, false),
        ] {
            let mut race = race(1, RaceMode::Laps(2), FinishRule::EachDriver);
            race.rules.pause.race_clock = clock;
            assert!(race.clock_runs());
            race.pause(t(5_000)).unwrap();
            assert_eq!(race.clock_runs(), in_pause);
            race.resume(t(9_000)).unwrap();
            assert!(race.clock_runs());
            race.end(t(12_000)).unwrap();
            assert!(!race.clock_runs());

            // Waiting for the metre laps, it stands at the race's length.
            let mut metre = metre_race(1, FinishRule::EachDriver, clock);
            assert!(metre.clock_runs());
            metre.advance(t(60_010));
            assert_eq!(metre.state(), RaceState::TimeUp);
            assert!(!metre.clock_runs());
        }
    }

    #[test]
    fn a_correction_that_ends_a_paused_race_ends_the_pause_when_made() {
        let mut race = race(2, RaceMode::Laps(2), FinishRule::EachDriver);
        race.rules.pause.race_clock = RaceClockOnPause::Stops;
        race.record(0, t(4_000));
        race.record(0, t(8_000));
        race.record(1, t(5_000));
        race.pause(t(10_000)).unwrap();
        race.correct(1, Correction::AdjustLaps(1), t(14_000))
            .unwrap();
        assert!(race.is_over());
        assert_eq!(race.elapsed(t(30_000)), ms(10_000));
    }

    #[test]
    fn a_correction_that_ends_the_race_keeps_the_fuel_taken_in_until_then() {
        let mut race = fuel_race(1, EmptyTank::LapsDoNotCount);
        race.rules.mode = RaceMode::Laps(2);
        race.record(0, t(4_000)); // 60 left, on the sensor: fuel from 5 s on
        race.correct(0, Correction::AdjustLaps(1), t(7_000))
            .unwrap();
        assert!(race.is_over());
        assert_eq!(race.finished_at(0), Some(t(4_000)));
        assert_eq!(race.fuel_left(0), Some(80.0));
        assert_eq!(race.fuel(0, t(20_000)).unwrap().level, 80.0);
    }

    #[test]
    fn raw_laps_stay_as_timed_on_the_race_clock() {
        let mut race = race(1, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(0, t(12_000));
        race.correct(0, Correction::SplitLap { lap: 2 }, t(13_000))
            .unwrap();
        let raw: Vec<_> = race
            .raw_laps(0)
            .iter()
            .map(|lap| (lap.time, lap.end))
            .collect();
        assert_eq!(
            raw,
            [
                (ms(4_000), Timestamp::from_millis(4_000)),
                (ms(8_000), Timestamp::from_millis(12_000)),
            ]
        );
    }

    #[test]
    fn corrected_laps_end_on_the_race_clock() {
        let mut race = race(1, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(0, t(12_000));
        race.correct(0, Correction::SplitLap { lap: 2 }, t(13_000))
            .unwrap();
        assert_eq!(race.lap_clocks(0), [ms(4_000), ms(8_000), ms(12_000)]);
        assert!(race.lap_clocks(5).is_empty());
    }

    #[test]
    fn corrections_go_on_after_the_race() {
        let mut race = race(1, RaceMode::Laps(1), FinishRule::EachDriver);
        race.record(0, t(4_000));
        assert!(race.is_over());
        race.correct(0, Correction::SplitLap { lap: 1 }, t(20_000))
            .unwrap();
        assert_eq!(standing(&race, 0).laps, 2);
        // Taking laps off leaves the driver finished.
        race.correct(0, Correction::RemoveLap { lap: 2 }, t(20_000))
            .unwrap();
        race.correct(0, Correction::RemoveLap { lap: 1 }, t(20_000))
            .unwrap();
        assert!(standing(&race, 0).finished);
        assert_eq!(standing(&race, 0).laps, 0);
    }

    #[test]
    fn lap_race_each_driver_finishes_after_all_laps() {
        let mut race = race(2, RaceMode::Laps(2), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(1, t(5_000));
        assert_eq!(race.record(0, t(8_000)), RacePass::Finished(ms(4_000)));
        assert!(!race.is_over());
        // Lane 1 still has to complete its second lap.
        assert_eq!(race.record(1, t(10_000)), RacePass::Finished(ms(5_000)));
        assert!(race.is_over());
    }

    #[test]
    fn passes_after_finishing_are_rejected() {
        let mut race = race(2, RaceMode::Laps(1), FinishRule::EachDriver);
        race.record(0, t(4_000));
        assert_eq!(
            race.record(0, t(8_000)),
            RacePass::Rejected(RaceRejection::AlreadyFinished)
        );
        assert_eq!(race.standings()[0].laps, 1);
    }

    #[test]
    fn lap_race_after_leader_others_finish_at_their_next_pass() {
        let mut race = race(2, RaceMode::Laps(2), FinishRule::AfterLeader);
        race.record(0, t(4_000));
        assert_eq!(race.record(0, t(8_000)), RacePass::Finished(ms(4_000)));
        // Lane 1 has not completed a lap yet; its first pass ends its race.
        assert_eq!(race.record(1, t(9_000)), RacePass::Finished(ms(9_000)));
        assert!(race.is_over());
        let laps: Vec<_> = race.standings().iter().map(|s| (s.lane, s.laps)).collect();
        assert_eq!(laps, [(0, 2), (1, 1)]);
    }

    /// A race of 10 laps after the leader: lane 0 laps every 10 s and
    /// finishes at 100 s; lane 1 has 9 laps, the last at 98 s.
    fn leader_finished_at_100_s() -> Race {
        let mut race = race(2, RaceMode::Laps(10), FinishRule::AfterLeader);
        let mut passes: Vec<(u64, usize)> = (1..=10).map(|k| (k * 10_000, 0)).collect();
        passes.extend((1..=8).map(|k| (k * 11_000, 1)));
        passes.push((98_000, 1));
        passes.sort_unstable();
        for (at, lane) in passes {
            race.record(lane, t(at));
        }
        assert_eq!(race.finished_at(0), Some(t(100_000)));
        assert!(!standing(&race, 1).finished);
        race
    }

    #[test]
    fn after_the_leader_a_correction_leaves_a_driver_racing() {
        let mut race = leader_finished_at_100_s();
        // Lap 5 (44 s to 55 s) took 10.5 s: its pass moves to 54.5 s.
        let set = Correction::SetLapTime {
            lap: 5,
            time: ms(10_500),
        };
        race.correct(1, set, t(101_000)).unwrap();
        let driving = standing(&race, 1);
        assert!(!driving.finished);
        assert_eq!(driving.laps, 9);
        // Their next pass, after the leader's finish, ends their race.
        assert_eq!(race.record(1, t(108_000)), RacePass::Finished(ms(10_000)));
        assert_eq!(standing(&race, 1).laps, 10);
        assert_eq!(race.total_time(1), Some(ms(108_000)));
        assert!(race.is_over());
    }

    #[test]
    fn after_the_leader_laps_set_by_hand_do_not_finish_a_driver_still_racing() {
        let mut race = leader_finished_at_100_s();
        race.correct(1, Correction::AdjustLaps(-1), t(101_000))
            .unwrap();
        assert!(!standing(&race, 1).finished);
        race.correct(1, Correction::AdjustLaps(1), t(102_000))
            .unwrap();
        assert!(!standing(&race, 1).finished);
        assert_eq!(race.record(1, t(108_000)), RacePass::Finished(ms(10_000)));
        assert_eq!(race.total_time(1), Some(ms(108_000)));
    }

    #[test]
    fn time_race_after_the_leader_a_correction_does_not_finish_a_driver_still_racing() {
        let mut race = race(2, RaceMode::Time(ms(60_000)), FinishRule::AfterLeader);
        race.record(0, t(30_000));
        race.record(1, t(31_000));
        race.record(0, t(50_000));
        race.record(1, t(59_000));
        assert_eq!(race.record(0, t(61_000)), RacePass::Finished(ms(11_000)));
        race.correct(1, Correction::SplitLap { lap: 2 }, t(62_000))
            .unwrap();
        let driving = standing(&race, 1);
        assert!(!driving.finished);
        assert_eq!(driving.laps, 3);
        assert_eq!(race.record(1, t(70_000)), RacePass::Finished(ms(11_000)));
        assert_eq!(standing(&race, 1).laps, 4);
    }

    #[test]
    fn after_the_leader_a_correction_finishes_a_driver_past_the_leaders_finish() {
        let mut race = race(2, RaceMode::Laps(4), FinishRule::AfterLeader);
        race.record(0, t(10_000));
        race.record(1, t(11_000));
        race.record(0, t(20_000));
        race.record(1, t(22_000));
        race.record(0, t(30_000));
        // Lane 1's third lap comes before anyone has finished.
        assert_eq!(race.record(1, t(35_000)), RacePass::Lap(ms(13_000)));
        // A missed pass of the leader at 15 s brings them to the goal at
        // 30 s; lane 1's last lap, at 35 s, comes after it.
        race.correct(0, Correction::SplitLap { lap: 2 }, t(36_000))
            .unwrap();
        assert_eq!(race.finished_at(0), Some(t(30_000)));
        assert!(!standing(&race, 1).finished);
        let set = Correction::SetLapTime {
            lap: 2,
            time: ms(10_500),
        };
        race.correct(1, set, t(37_000)).unwrap();
        let finished = standing(&race, 1);
        assert!(finished.finished);
        assert_eq!(finished.laps, 3);
        assert_eq!(race.total_time(1), Some(ms(35_000)));
        assert!(race.is_over());
    }

    #[test]
    fn after_the_leader_a_correction_bringing_a_driver_ahead_finishes_them_at_the_goal() {
        let mut race = leader_finished_at_100_s();
        // A missed pass: lane 1 reached 10 laps at 98 s, before the leader.
        race.correct(1, Correction::SplitLap { lap: 9 }, t(101_000))
            .unwrap();
        let finished = standing(&race, 1);
        assert!(finished.finished);
        assert_eq!(finished.laps, 10);
        assert_eq!(race.total_time(1), Some(ms(98_000)));
    }

    // Penalties.

    const STOP_AND_GO: StopAndGoRules = StopAndGoRules {
        stand: Duration::from_millis(5_000),
        within_laps: 2,
        replacement: Duration::from_millis(15_000),
    };

    fn penalty_race(lanes: usize, mode: RaceMode) -> Race {
        let mut race = race(lanes, mode, FinishRule::EachDriver);
        race.rules.stop_and_go = STOP_AND_GO;
        race.penalties = PenaltyBook::new(STOP_AND_GO);
        race
    }

    fn order(race: &Race) -> Vec<usize> {
        race.standings().iter().map(|s| s.lane).collect()
    }

    fn consistency_race(lanes: usize, mode: RaceMode, finish_rule: FinishRule) -> Race {
        let mut rules = race(lanes, mode, finish_rule).rules;
        rules.ranking = Ranking::Consistency;
        Race::start(track(lanes), rules, START)
    }

    /// Drives `laps` (in milliseconds) on `lane`, the first pass after the
    /// first lap time.
    fn drive(race: &mut Race, lane: usize, laps: &[u64]) {
        let mut at = 0;
        for lap in laps {
            at += lap;
            race.record(lane, t(at));
        }
    }

    #[test]
    fn a_consistency_race_places_by_the_smallest_spread() {
        let mut race = consistency_race(2, RaceMode::Laps(20), FinishRule::EachDriver);
        drive(
            &mut race,
            0,
            &[3_000, 3_000, 3_500, 3_000, 3_500, 3_000, 3_500],
        );
        drive(&mut race, 1, &[4_000, 4_000, 4_100, 4_000, 4_100, 4_000]);
        assert_eq!(order(&race), [1, 0]);
        let even = standing(&race, 1);
        assert_eq!(even.gap, None);
        let consistency = even.consistency.unwrap();
        assert_eq!(consistency.spread.counted, 5);
        assert_eq!(
            consistency.spread.spread,
            Some(Duration::from_micros(48_990))
        );
        assert_eq!(consistency.last_off_mean_ms, Some(-40));
        assert_eq!(
            standing(&race, 0).consistency.unwrap().spread.spread,
            Some(ms(250))
        );
    }

    #[test]
    fn a_distance_race_has_no_spread() {
        let mut race = race(1, RaceMode::Laps(20), FinishRule::EachDriver);
        drive(&mut race, 0, &[3_000, 3_000, 3_000]);
        assert_eq!(standing(&race, 0).consistency, None);
    }

    #[test]
    fn fewer_than_five_laps_come_after_the_rated_by_laps() {
        let mut race = consistency_race(3, RaceMode::Laps(20), FinishRule::EachDriver);
        drive(&mut race, 0, &[3_000, 3_000, 3_000, 3_000, 3_000]);
        drive(&mut race, 1, &[3_000, 3_000, 4_000, 3_000, 4_000, 3_000]);
        drive(&mut race, 2, &[3_000, 3_000, 3_000]);
        assert_eq!(order(&race), [1, 0, 2]);
        assert_eq!(standing(&race, 0).consistency.unwrap().spread.rated(), None);
    }

    #[test]
    fn on_the_same_spread_more_laps_win() {
        let mut race = consistency_race(2, RaceMode::Laps(20), FinishRule::EachDriver);
        drive(&mut race, 0, &[3_000; 6]);
        drive(&mut race, 1, &[3_000; 7]);
        assert_eq!(order(&race), [1, 0]);
    }

    #[test]
    fn time_penalties_add_to_the_spread_and_the_disqualified_come_last() {
        let mut race = consistency_race(3, RaceMode::Laps(20), FinishRule::EachDriver);
        drive(&mut race, 0, &[3_000; 6]);
        drive(&mut race, 1, &[3_000, 3_000, 3_200, 3_000, 3_200, 3_000]);
        drive(&mut race, 2, &[3_000; 6]);
        assert_eq!(order(&race), [0, 2, 1]);
        race.penalize(0, Penalty::Time(ms(1_000)), t(20_000))
            .unwrap();
        race.penalize(2, Penalty::Disqualified, t(20_000)).unwrap();
        assert_eq!(order(&race), [1, 0, 2]);
    }

    #[test]
    fn the_leader_by_distance_ends_a_consistency_race_after_the_leader() {
        let mut race = consistency_race(2, RaceMode::Laps(7), FinishRule::AfterLeader);
        // Lane 1 is even but slow; lane 0 reaches the goal first.
        drive(&mut race, 1, &[4_000, 4_000, 4_000, 4_000, 4_000, 4_000]);
        drive(
            &mut race,
            0,
            &[3_000, 3_000, 3_500, 3_000, 3_500, 3_000, 3_500],
        );
        assert!(standing(&race, 0).finished);
        assert_eq!(race.record(1, t(28_000)), RacePass::Finished(ms(4_000)));
        assert_eq!(order(&race), [1, 0]);
    }

    #[test]
    fn time_penalty_adds_to_the_total_and_the_ranking() {
        let mut race = penalty_race(2, RaceMode::Laps(10));
        race.record(0, t(4_000));
        race.record(1, t(4_500));
        assert_eq!(
            race.penalize(0, Penalty::Time(ms(1_000)), t(5_000)),
            Ok(PenaltyId(0))
        );
        assert_eq!(order(&race), [1, 0]);
        assert_eq!(race.total_time(0), Some(ms(5_000)));
        assert_eq!(race.penalty(0), ms(1_000));
        assert_eq!(race.standings()[1].penalty, ms(1_000));
        assert_eq!(race.standings()[1].gap, Some(Gap::Time(ms(500))));
    }

    #[test]
    fn lap_penalty_takes_laps_off_and_delays_the_finish() {
        let mut race = penalty_race(2, RaceMode::Laps(2));
        race.record(0, t(4_000));
        race.record(1, t(4_500));
        race.penalize(0, Penalty::Laps(1), t(5_000)).unwrap();
        let standing = &race.standings()[1];
        assert_eq!(
            (standing.lane, standing.laps, standing.laps_deducted),
            (0, 0, 1)
        );
        assert_eq!(race.record(0, t(8_000)), RacePass::Lap(ms(4_000)));
        assert_eq!(race.record(0, t(12_000)), RacePass::Finished(ms(4_000)));
        assert_eq!(race.standings()[0].laps, 2);
    }

    #[test]
    fn disqualified_driver_is_last_and_no_longer_counts() {
        let mut race = penalty_race(2, RaceMode::Laps(3));
        race.record(0, t(4_000));
        race.record(0, t(8_000));
        race.penalize(0, Penalty::Disqualified, t(8_500)).unwrap();
        assert_eq!(order(&race), [1, 0]);
        assert!(race.standings()[1].disqualified);
        assert_eq!(race.standings()[0].gap, None);
        assert_eq!(
            race.record(0, t(12_000)),
            RacePass::Rejected(RaceRejection::Disqualified)
        );
        // The race is over once everyone else has finished.
        race.record(1, t(5_000));
        race.record(1, t(10_000));
        assert_eq!(race.record(1, t(15_000)), RacePass::Finished(ms(5_000)));
        assert!(race.is_over());
    }

    #[test]
    fn revoking_disqualification_restores_the_driver() {
        let mut race = penalty_race(2, RaceMode::Laps(10));
        race.record(0, t(4_000));
        let id = race.penalize(0, Penalty::Disqualified, t(4_500)).unwrap();
        race.revoke_penalty(id).unwrap();
        assert_eq!(order(&race), [0, 1]);
        assert_eq!(race.record(0, t(8_000)), RacePass::Lap(ms(4_000)));
    }

    #[test]
    fn unknown_lane_cannot_be_penalised() {
        let mut race = penalty_race(1, RaceMode::Laps(10));
        assert_eq!(
            race.penalize(1, Penalty::Laps(1), t(1_000)),
            Err(PenaltyError::UnknownLane)
        );
    }

    #[test]
    fn stop_and_go_is_served_standing_over_start_finish() {
        let mut race = penalty_race(1, RaceMode::Laps(10));
        race.record(0, t(4_000));
        let id = race.penalize(0, Penalty::StopAndGo, t(5_000)).unwrap();
        assert_eq!(
            race.standings()[0].stop_and_go,
            Some(StopAndGoDue { id, laps_left: 2 })
        );
        race.record(0, t(8_000));
        assert_eq!(race.stop_and_go_stand(0, t(10_000)), Some(ms(2_000)));
        race.leave(0, t(13_000));
        assert_eq!(race.standings()[0].stop_and_go, None);
        assert_eq!(
            race.penalties().record(id).unwrap().status,
            PenaltyStatus::Served
        );
        assert_eq!(race.penalty(0), ms(0));
    }

    #[test]
    fn too_short_a_stand_does_not_serve_it() {
        let mut race = penalty_race(1, RaceMode::Laps(10));
        race.record(0, t(4_000));
        race.penalize(0, Penalty::StopAndGo, t(5_000)).unwrap();
        race.record(0, t(8_000));
        race.leave(0, t(12_999));
        assert!(race.standings()[0].stop_and_go.is_some());
    }

    #[test]
    fn standing_during_a_pause_does_not_count() {
        let mut race = penalty_race(1, RaceMode::Laps(10));
        race.record(0, t(4_000));
        race.penalize(0, Penalty::StopAndGo, t(5_000)).unwrap();
        race.record(0, t(8_000));
        race.pause(t(9_000)).unwrap();
        race.resume(t(20_000)).unwrap();
        race.leave(0, t(24_000));
        assert!(race.standings()[0].stop_and_go.is_some());
    }

    #[test]
    fn standing_from_resume_counts() {
        let mut race = penalty_race(1, RaceMode::Laps(10));
        race.record(0, t(4_000));
        race.penalize(0, Penalty::StopAndGo, t(5_000)).unwrap();
        race.pause(t(6_000)).unwrap();
        race.record(0, t(7_000));
        race.resume(t(20_000)).unwrap();
        race.leave(0, t(25_000));
        assert!(race.standings()[0].stop_and_go.is_none());
    }

    #[test]
    fn stop_and_go_is_served_at_a_refuel_point_apart() {
        let mut track = track(1);
        track.lanes[0].refuel_point = RefuelPoint::Apart;
        let rules = penalty_race(1, RaceMode::Laps(10)).rules;
        let mut race = Race::start(track, rules, START);
        race.record(0, t(4_000));
        race.penalize(0, Penalty::StopAndGo, t(5_000)).unwrap();
        // Standing over start/finish does not serve it there.
        race.record(0, t(8_000));
        race.leave(0, t(14_000));
        assert!(race.standings()[0].stop_and_go.is_some());
        race.enter_refuel_point(0, t(15_000));
        race.leave_refuel_point(0, t(20_000));
        assert!(race.standings()[0].stop_and_go.is_none());
    }

    #[test]
    fn stop_and_go_not_served_in_time_is_replaced() {
        let mut race = penalty_race(1, RaceMode::Laps(10));
        race.record(0, t(4_000));
        let id = race.penalize(0, Penalty::StopAndGo, t(5_000)).unwrap();
        race.record(0, t(8_000));
        race.record(0, t(12_000));
        assert_eq!(
            race.standings()[0].stop_and_go.map(|due| due.laps_left),
            Some(0)
        );
        race.record(0, t(16_000));
        assert_eq!(
            race.penalties().record(id).unwrap().status,
            PenaltyStatus::Replaced
        );
        assert_eq!(race.penalty(0), ms(15_000));
    }

    #[test]
    fn stop_and_go_due_at_the_finish_is_replaced() {
        let mut race = penalty_race(1, RaceMode::Laps(2));
        race.record(0, t(4_000));
        race.penalize(0, Penalty::StopAndGo, t(5_000)).unwrap();
        assert_eq!(race.record(0, t(8_000)), RacePass::Finished(ms(4_000)));
        assert_eq!(race.penalty(0), ms(15_000));
    }

    #[test]
    fn stop_and_go_due_when_the_race_ends_is_replaced() {
        let mut race = penalty_race(1, RaceMode::Laps(10));
        race.record(0, t(4_000));
        race.penalize(0, Penalty::StopAndGo, t(5_000)).unwrap();
        race.end(t(6_000)).unwrap();
        assert_eq!(race.penalty(0), ms(15_000));
    }

    #[test]
    fn penalties_can_be_given_after_the_race() {
        let mut race = penalty_race(2, RaceMode::Laps(1));
        race.record(0, t(4_000));
        race.record(1, t(4_500));
        assert!(race.is_over());
        race.penalize(0, Penalty::Time(ms(1_000)), t(9_000))
            .unwrap();
        race.penalize(1, Penalty::StopAndGo, t(9_000)).unwrap();
        assert_eq!(race.penalty(1), ms(15_000));
        assert_eq!(order(&race), [0, 1]);
    }

    #[test]
    fn time_race_laps_before_the_time_is_up_do_not_finish() {
        let mut race = race(1, RaceMode::Time(ms(60_000)), FinishRule::EachDriver);
        assert_eq!(race.record(0, t(59_999)), RacePass::Lap(ms(59_999)));
    }

    #[test]
    fn time_race_each_driver_finishes_at_first_pass_after_the_time() {
        let mut race = race(2, RaceMode::Time(ms(60_000)), FinishRule::EachDriver);
        race.record(0, t(30_000));
        race.record(1, t(31_000));
        assert_eq!(race.record(1, t(60_500)), RacePass::Finished(ms(29_500)));
        assert!(!race.is_over());
        assert_eq!(race.record(0, t(61_000)), RacePass::Finished(ms(31_000)));
        assert!(race.is_over());
    }

    #[test]
    fn time_race_pass_exactly_when_time_is_up_finishes() {
        let mut race = race(1, RaceMode::Time(ms(60_000)), FinishRule::EachDriver);
        assert_eq!(race.record(0, t(60_000)), RacePass::Finished(ms(60_000)));
    }

    #[test]
    fn time_race_after_leader_others_keep_going_until_the_leader_finishes() {
        let mut race = race(2, RaceMode::Time(ms(60_000)), FinishRule::AfterLeader);
        race.record(0, t(20_000));
        race.record(0, t(40_000)); // lane 0 leads with 2 laps
        race.record(1, t(25_000));
        // Time is up, but lane 1 is not the leader: it keeps going.
        assert_eq!(race.record(1, t(60_500)), RacePass::Lap(ms(35_500)));
        assert_eq!(race.record(0, t(61_000)), RacePass::Finished(ms(21_000)));
        assert!(!race.is_over());
        assert_eq!(race.record(1, t(64_000)), RacePass::Finished(ms(3_500)));
        assert!(race.is_over());
    }

    fn metre_race(lanes: usize, finish_rule: FinishRule, race_clock: RaceClockOnPause) -> Race {
        let mut rules = race(lanes, RaceMode::Time(ms(60_000)), finish_rule).rules;
        rules.time_end = TimeEnd::MetreLap;
        rules.pause.race_clock = race_clock;
        Race::start(track(lanes), rules, START)
    }

    #[test]
    fn a_metre_lap_race_stops_where_its_time_runs_out() {
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        assert_eq!(race.record(0, t(30_000)), RacePass::Lap(ms(30_000)));
        // A pass right when the time runs out still counts, and finishes
        // nobody.
        assert_eq!(race.record(1, t(60_000)), RacePass::Lap(ms(60_000)));
        assert_eq!(race.state(), RaceState::Running);
        race.advance(t(60_100));
        assert_eq!(race.state(), RaceState::TimeUp);
        assert!(!race.is_over());
        assert_eq!(race.elapsed(t(90_000)), ms(60_000));
        assert_eq!(
            race.record(0, t(63_001)),
            RacePass::Rejected(RaceRejection::Over)
        );
        assert!(race.standings().iter().all(|s| !s.finished));
        assert_eq!(race.pause(t(61_000)), Err(ControlError::NotRunning));
        assert_eq!(race.resume(t(61_000)), Err(ControlError::NotPaused));
    }

    /// What the track reported to a race on two lanes.
    #[derive(Clone, Copy)]
    enum Report {
        Pass(usize, u64),
        Leave(usize, u64),
        Enter(usize, u64),
        Exit(usize, u64),
    }

    impl Report {
        fn tell(self, race: &mut Race) {
            match self {
                Self::Pass(lane, at) => {
                    race.record(lane, t(at));
                }
                Self::Leave(lane, at) => race.leave(lane, t(at)),
                Self::Enter(lane, at) => race.enter_refuel_point(lane, t(at)),
                Self::Exit(lane, at) => race.leave_refuel_point(lane, t(at)),
            }
        }
    }

    /// Reports `late` to `race` before its time of 60 s is noticed to have
    /// run out, and to a copy of it after: both must stand the same, and
    /// the same as a journal without the tick replays it. Gives the late
    /// one.
    fn late_as_on_time(race: &Race, late: &[Report]) -> Race {
        let mut on_time = race.clone();
        let mut after = race.clone();
        after.advance(t(60_010));
        assert_eq!(after.state(), RaceState::TimeUp);
        for report in late {
            report.tell(&mut on_time);
            report.tell(&mut after);
            assert_eq!(after.state(), RaceState::TimeUp);
        }
        on_time.advance(t(60_010));
        assert_eq!(format!("{after:?}"), format!("{on_time:?}"));
        after
    }

    #[test]
    fn a_pass_from_before_the_time_ran_out_counts_when_reported_after_it() {
        for clock in [RaceClockOnPause::Runs, RaceClockOnPause::Stops] {
            let mut race = metre_race(2, FinishRule::EachDriver, clock);
            race.record(0, t(30_000));
            race.record(1, t(31_000));
            let late = late_as_on_time(&race, &[Report::Pass(1, 59_990)]);
            assert_eq!(order(&late), [1, 0]);
            assert_eq!(late.laps(1), [ms(31_000), ms(28_990)]);
            assert_eq!(standing(&late, 1).best_lap, Some(ms(28_990)));
            assert_eq!(late.lap_clocks(1), [ms(31_000), ms(59_990)]);
            assert_eq!(late.elapsed(t(90_000)), ms(60_000));
        }
    }

    #[test]
    fn late_passes_count_until_the_metre_laps_are_entered_or_the_race_is_ended() {
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.advance(t(60_010));
        assert_eq!(race.record(0, t(30_000)), RacePass::Lap(ms(30_000)));
        // Exactly the end still counts, but no pass right after another.
        assert_eq!(race.record(1, t(60_000)), RacePass::Lap(ms(60_000)));
        let over = RacePass::Rejected(RaceRejection::Over);
        let too_soon = RacePass::Rejected(RaceRejection::Lane(Rejection::TooSoon));
        assert_eq!(race.record(1, t(60_001)), too_soon);
        assert_eq!(race.record(0, t(30_100)), too_soon);
        let mut ended = race.clone();
        ended.end(t(62_000)).unwrap();
        race.enter_metre_laps(&[3, 4], t(62_000)).unwrap();
        for mut race in [race, ended] {
            assert_eq!(race.record(0, t(59_000)), over);
            assert_eq!(standing(&race, 0).laps, 1);
            assert!(race.is_over());
        }
    }

    #[test]
    fn the_race_clock_of_a_late_pass_is_its_own() {
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Stops);
        race.pause(t(20_000)).unwrap();
        race.resume(t(25_000)).unwrap();
        race.advance(t(65_010));
        assert_eq!(race.state(), RaceState::TimeUp);
        assert_eq!(race.elapsed(t(64_990)), ms(59_990));
        assert_eq!(race.elapsed(t(66_000)), ms(60_000));
        race.record(0, t(64_990));
        assert_eq!(race.lap_clocks(0), [ms(59_990)]);
    }

    #[test]
    fn a_late_pass_of_a_race_whose_time_ran_out_in_a_pause_does_not_count() {
        // As if it had been reported during the pause.
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.pause(t(50_000)).unwrap();
        race.advance(t(60_010));
        assert!(!race.counts_at(t(55_000)));
        assert_eq!(
            race.record(0, t(55_000)),
            RacePass::Rejected(RaceRejection::Paused)
        );
        assert_eq!(race.state(), RaceState::TimeUp);
        assert_eq!(race.elapsed(t(80_000)), ms(60_000));
    }

    #[test]
    fn a_late_pass_uses_fuel_and_tires_and_costs_its_penalties() {
        let mut rules = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs).rules;
        rules.fuel = Some(FuelRules {
            consumption_per_lap: 50.0,
            empty_tank: EmptyTank::Penalty(ms(4_000)),
            ..FuelRules::default()
        });
        rules.tires = Some(TireRules {
            wear_per_lap: 60.0,
            worn_level: 50.0,
            worn: WornTires::Penalty(ms(3_000)),
            ..TireRules::default()
        });
        let mut race = Race::start(track(2), rules, START);
        race.record(0, t(20_000));
        race.leave(0, t(20_050));
        race.record(0, t(40_000));
        race.leave(0, t(40_050));
        let late = late_as_on_time(&race, &[Report::Pass(0, 59_000), Report::Leave(0, 59_050)]);
        assert_eq!(late.fuel_left(0), Some(0.0));
        assert_eq!(late.penalty(0), ms(4_000 + 2 * 3_000));
        assert_eq!(standing(&late, 0).laps, 3);
        // A car that stays over start/finish refuels until the end.
        let mut rules = race.rules.clone();
        rules.tires = None;
        let mut race = Race::start(track(2), rules, START);
        race.record(0, t(20_000));
        race.leave(0, t(20_050));
        let late = late_as_on_time(&race, &[Report::Pass(0, 57_000)]);
        assert_eq!(late.fuel_left(0), Some(15.0));
    }

    #[test]
    fn a_refuelling_stop_reported_late_counts_as_it_was() {
        let mut settings = track(2);
        settings.lanes[0].refuel_point = RefuelPoint::Apart;
        let mut rules = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs).rules;
        rules.fuel = Some(FuelRules {
            consumption_per_lap: 50.0,
            ..FuelRules::default()
        });
        let mut race = Race::start(settings, rules, START);
        race.record(0, t(20_000));
        race.record(0, t(40_000));
        let late = late_as_on_time(&race, &[Report::Enter(0, 56_000), Report::Exit(0, 59_000)]);
        assert_eq!(late.fuel_left(0), Some(15.0));
        // One under way when the time ran out was over sooner.
        race.enter_refuel_point(0, t(56_000));
        let late = late_as_on_time(&race, &[Report::Exit(0, 59_000), Report::Pass(1, 59_500)]);
        assert_eq!(late.fuel_left(0), Some(15.0));
    }

    #[test]
    fn a_stop_and_go_served_before_the_end_but_reported_after_it_counts() {
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.record(0, t(50_000));
        race.leave(0, t(50_050));
        let id = race.penalize(0, Penalty::StopAndGo, t(51_000)).unwrap();
        let revoked = race.penalize(1, Penalty::StopAndGo, t(51_000)).unwrap();
        let status = |race: &Race, id| race.penalties().record(id).unwrap().status;
        let mut late = late_as_on_time(&race, &[Report::Pass(0, 53_000), Report::Leave(0, 59_000)]);
        assert_eq!(status(&late, id), PenaltyStatus::Served);
        assert_eq!(status(&late, revoked), PenaltyStatus::Replaced);
        // What race control does while the time is up stays.
        late.revoke_penalty(revoked).unwrap();
        let given = late.penalize(1, Penalty::StopAndGo, t(61_000)).unwrap();
        late.correct(1, Correction::AdjustLaps(2), t(61_000))
            .unwrap();
        late.record(1, t(59_990));
        assert_eq!(status(&late, revoked), PenaltyStatus::Revoked);
        assert_eq!(status(&late, given), PenaltyStatus::Replaced);
        assert_eq!(standing(&late, 1).laps, 3);
    }

    #[test]
    fn a_late_pass_of_a_disqualified_driver_does_not_count() {
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.advance(t(60_010));
        race.penalize(0, Penalty::Disqualified, t(61_000)).unwrap();
        assert_eq!(
            race.record(0, t(59_990)),
            RacePass::Rejected(RaceRejection::Disqualified)
        );
        assert_eq!(race.record(1, t(59_990)), RacePass::Lap(ms(59_990)));
    }

    #[test]
    fn a_late_lap_on_tires_for_the_weather_when_it_was_driven_costs_nothing() {
        // Rain begins between the pass and the end.
        let mut rules = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs).rules;
        rules.tires = Some(TireRules::default());
        rules.rain = Some(manual_rain());
        let warning = rules.rain.as_ref().unwrap().warning;
        let mut race = Race::start(track(2), rules, START);
        race.call_weather(true, t(59_500 - warning.as_millis() as u64))
            .unwrap();
        let late = late_as_on_time(&race, &[Report::Pass(0, 59_000), Report::Pass(1, 59_900)]);
        assert!(late.wet());
        assert_eq!(late.tire_tally(0).wrong_type_laps, 0);
        assert_eq!(late.tire_tally(1).wrong_type_laps, 1);
    }

    #[test]
    fn what_is_reported_counts_up_to_the_end_of_the_time() {
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs);
        for _ in 0..2 {
            assert!(race.counts_at(t(60_000)));
            assert!(!race.counts_at(t(60_001)));
            assert!(!race.time_ran_out(t(60_000)));
            assert!(race.time_ran_out(t(60_001)));
            race.advance(t(60_010));
        }
        race.enter_metre_laps(&[1], t(61_000)).unwrap();
        assert!(!race.counts_at(t(59_000)));
    }

    #[test]
    fn a_disqualification_just_after_the_time_ran_out_leaves_the_end_where_it_was() {
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.penalize(0, Penalty::Disqualified, t(62_000)).unwrap();
        assert_eq!(race.state(), RaceState::TimeUp);
        assert_eq!(race.elapsed(t(90_000)), ms(60_000));
    }

    #[test]
    fn a_pass_after_the_time_ran_out_ends_the_time_first() {
        let mut race = metre_race(1, FinishRule::AfterLeader, RaceClockOnPause::Runs);
        race.record(0, t(30_000));
        assert_eq!(
            race.record(0, t(63_001)),
            RacePass::Rejected(RaceRejection::Over)
        );
        assert_eq!(race.state(), RaceState::TimeUp);
        assert_eq!(standing(&race, 0).laps, 1);
    }

    // Rolling out after the time.

    #[test]
    fn a_car_rolling_over_the_line_after_the_time_completes_a_lap() {
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.record(0, t(30_000));
        race.record(1, t(31_000));
        race.record(1, t(58_000));
        // Stopped just before the line but for its last metre: a second
        // after the end.
        assert_eq!(
            race.record(0, t(61_000)),
            RacePass::LapOffPace(ms(31_000)),
            "the pass ends the time first"
        );
        assert_eq!(race.state(), RaceState::TimeUp);
        // Right at the end of the time to roll out.
        assert_eq!(race.record(1, t(63_000)), RacePass::LapOffPace(ms(5_000)));
        assert_eq!(race.elapsed(t(70_000)), ms(60_000));
        assert_eq!(standing(&race, 0).laps, 2);
        assert_eq!(race.laps_off_pace(0), [2]);
        assert_eq!(race.laps_off_pace(1), [3]);
        // Never the last or best lap time.
        let s = standing(&race, 1);
        assert_eq!((s.laps, s.last_lap), (3, Some(ms(27_000))));
        assert_eq!(s.best_lap, Some(ms(27_000)));
        // Completed after the length, whatever the clock shows.
        assert_eq!(race.lap_clocks(0), [ms(30_000), ms(61_000)]);
        assert_eq!(race.total_time(0), Some(ms(61_000)));
        race.enter_metre_laps(&[1, 1], t(70_000)).unwrap();
        assert_eq!(standing(&race, 0).laps, 2);
        assert!(race.raw_laps(0)[1].off_pace);
    }

    #[test]
    fn at_most_one_pass_of_each_lane_counts_while_rolling_out() {
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.record(0, t(59_000));
        let too_soon = RacePass::Rejected(RaceRejection::Lane(Rejection::TooSoon));
        let over = RacePass::Rejected(RaceRejection::Over);
        // A pass that does not count leaves the one.
        assert_eq!(race.record(0, t(60_400)), too_soon);
        assert_eq!(race.record(0, t(61_000)), RacePass::LapOffPace(ms(2_000)));
        assert_eq!(race.record(0, t(62_900)), over);
        assert_eq!(standing(&race, 0).laps, 2);
        assert_eq!(race.record(7, t(61_000)), over);
    }

    #[test]
    fn a_first_pass_rolling_out_only_starts_timing() {
        let mut settings = track(1);
        settings.first_pass = FirstPass::StartsTiming;
        let rules = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs).rules;
        let mut race = Race::start(settings, rules, START);
        assert_eq!(race.record(0, t(60_500)), RacePass::Started);
        assert_eq!(
            race.record(0, t(62_500)),
            RacePass::Rejected(RaceRejection::Over)
        );
        assert_eq!(standing(&race, 0).laps, 0);
        // Its real first pass comes in late: the one rolling out completed
        // a lap.
        assert_eq!(race.record(0, t(40_000)), RacePass::Started);
        assert_eq!(standing(&race, 0).laps, 1);
        assert_eq!(standing(&race, 0).best_lap, None);
    }

    #[test]
    fn passes_rolling_out_count_until_the_metre_laps_are_entered_or_the_race_is_ended() {
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.record(0, t(30_000));
        race.advance(t(60_010));
        let mut ended = race.clone();
        ended.end(t(60_500)).unwrap();
        race.enter_metre_laps(&[3, 4], t(60_500)).unwrap();
        for mut race in [race, ended] {
            let over = RacePass::Rejected(RaceRejection::Over);
            assert_eq!(race.record(0, t(60_400)), over);
            assert_eq!(standing(&race, 0).laps, 1);
        }
    }

    #[test]
    fn nothing_rolls_out_of_a_pause() {
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.pause(t(50_000)).unwrap();
        race.advance(t(60_010));
        assert_eq!(
            race.record(0, t(60_500)),
            RacePass::Rejected(RaceRejection::Over)
        );
        // With the race clock stopped in pauses, the time runs out later.
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Stops);
        race.pause(t(20_000)).unwrap();
        race.resume(t(25_000)).unwrap();
        assert_eq!(race.record(0, t(66_000)), RacePass::LapOffPace(ms(66_000)));
        assert_eq!(race.lap_clocks(0), [ms(61_000)]);
    }

    #[test]
    fn a_disqualified_driver_completes_no_lap_rolling_out_but_keeps_one_completed() {
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.record(0, t(60_500));
        let id = race.penalize(0, Penalty::Disqualified, t(61_000)).unwrap();
        race.penalize(1, Penalty::Disqualified, t(61_000)).unwrap();
        assert_eq!(
            race.record(1, t(60_900)),
            RacePass::Rejected(RaceRejection::Over)
        );
        // Something late works the end out again.
        race.leave(1, t(59_000));
        race.revoke_penalty(id).unwrap();
        assert_eq!(standing(&race, 0).laps, 1);
        assert_eq!(standing(&race, 1).laps, 0);
    }

    #[test]
    fn passes_rolling_out_and_late_ones_count_the_same_in_any_order() {
        let mut settings = track(2);
        settings.lanes[1].min_lap = ms(5_000);
        let mut rules = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs).rules;
        rules.fuel = Some(FuelRules::default());
        let mut start = Race::start(settings, rules, START);
        start.record(0, t(30_000));
        start.leave(0, t(30_050));
        start.record(1, t(31_000));
        start.leave(1, t(31_050));
        // Lane 1's pass at 57 s leaves the one at 61 s too soon.
        let passes = [
            (0, 55_000),
            (1, 57_000),
            (0, 60_800),
            (1, 61_000),
            (0, 62_900),
        ];
        let stands = |order: &[usize]| {
            let mut race = start.clone();
            for &index in order {
                let (lane, at) = passes[index];
                race.record(lane, t(at));
            }
            // Where the cars stand now is not a matter of the order.
            for lane in &mut race.lanes {
                (lane.at_refuel_point, lane.at_penalty_point) = (false, false);
            }
            race.advance(t(63_000));
            format!("{race:?}")
        };
        let in_time = stands(&[0, 1, 2, 3, 4]);
        for order in [
            [2, 3, 4, 0, 1],
            [4, 2, 0, 3, 1],
            [3, 1, 4, 2, 0],
            [4, 3, 2, 1, 0],
        ] {
            assert_eq!(stands(&order), in_time, "{order:?}");
        }
        let mut race = start.clone();
        for (lane, at) in passes {
            race.record(lane, t(at));
        }
        assert_eq!(standing(&race, 0).laps, 3);
        assert_eq!(standing(&race, 1).laps, 2);
    }

    #[test]
    fn a_lap_completed_rolling_out_uses_no_fuel_and_no_tires_and_costs_nothing() {
        let mut rules = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs).rules;
        rules.fuel = Some(FuelRules {
            consumption_per_lap: 60.0,
            empty_tank: EmptyTank::LapsDoNotCount,
            ..FuelRules::default()
        });
        rules.tires = Some(TireRules {
            wear_per_lap: 60.0,
            worn_level: 50.0,
            worn: WornTires::Penalty(ms(3_000)),
            ..TireRules::default()
        });
        let mut race = Race::start(track(1), rules, START);
        race.record(0, t(50_000));
        race.leave(0, t(50_050));
        let id = race.penalize(0, Penalty::StopAndGo, t(51_000)).unwrap();
        race.advance(t(60_010));
        let (fuel, tires) = (race.fuel_left(0), race.tires_left(0));
        let penalty = race.penalty(0);
        assert_eq!(race.record(0, t(60_500)), RacePass::LapOffPace(ms(10_500)));
        assert_eq!((race.fuel_left(0), race.tires_left(0)), (fuel, tires));
        assert_eq!(race.penalty(0), penalty);
        assert_eq!(
            race.penalties().record(id).unwrap().status,
            PenaltyStatus::Replaced
        );
        assert_eq!(race.levels(0).unwrap().laps.len(), 1);
        // Standing on the line it does not refuel either.
        assert_eq!(race.fuel(0, t(80_000)).unwrap().level, 40.0);
        assert_eq!(standing(&race, 0).laps, 2);
    }

    #[test]
    fn a_lap_completed_rolling_out_is_no_reference_and_not_in_the_spread() {
        let mut rules = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs).rules;
        rules.ranking = Ranking::Consistency;
        rules.driving_style = Some(DrivingStyle::default());
        let mut race = Race::start(track(1), rules, START);
        for lap in 1..=6 {
            race.record(0, t(lap * 9_500));
        }
        race.advance(t(60_010));
        let before = standing(&race, 0).consistency.unwrap();
        race.record(0, t(60_100));
        let after = standing(&race, 0);
        assert_eq!(after.laps, 7);
        assert_eq!(after.consistency, Some(before));
        assert_eq!(race.lanes[0].style_best, Some(ms(9_500)));
    }

    #[test]
    fn on_the_same_laps_and_marks_who_rolled_over_the_line_first_wins() {
        let mut race = metre_race(3, FinishRule::EachDriver, RaceClockOnPause::Runs);
        for (lane, at) in [(0, 60_900), (1, 60_300), (2, 60_600)] {
            race.record(lane, t(at));
        }
        let mut marks = race.clone();
        race.enter_metre_laps(&[4, 4, 4], t(70_000)).unwrap();
        assert_eq!(order(&race), [1, 2, 0]);
        assert_eq!(race.standings()[1].gap, Some(Gap::Time(ms(300))));
        marks.enter_metre_laps(&[5, 4, 4], t(70_000)).unwrap();
        assert_eq!(order(&marks), [0, 1, 2]);
    }

    #[test]
    fn a_race_whose_lanes_owe_no_metre_lap_is_over_once_the_cars_rolled_out() {
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.record(0, t(30_000));
        race.owe_metre_laps(&[false, false]);
        assert!(!race.owes_metre_lap(0));
        race.advance(t(63_000));
        assert_eq!(race.state(), RaceState::TimeUp);
        // Late reports and cars rolling out count until then.
        assert_eq!(race.record(1, t(59_000)), RacePass::Lap(ms(59_000)));
        assert_eq!(race.record(0, t(63_000)), RacePass::LapOffPace(ms(33_000)));
        race.advance(t(63_001));
        assert!(race.is_over());
        assert_eq!(race.elapsed(t(70_000)), ms(60_000));
        assert_eq!(
            race.record(1, t(59_900)),
            RacePass::Rejected(RaceRejection::Over)
        );
        // With one owed it waits, and only that one counts.
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.owe_metre_laps(&[false, true]);
        race.advance(t(90_000));
        assert_eq!(race.state(), RaceState::TimeUp);
        race.enter_metre_laps(&[9, 4], t(90_000)).unwrap();
        assert_eq!((race.metre_lap(0), race.metre_lap(1)), (None, Some(4)));
        // Every lane owes one unless told otherwise, but only in a race
        // ending with them.
        let race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs);
        assert!(race.owes_metre_lap(0) && !race.owes_metre_lap(1));
    }

    #[test]
    fn a_race_of_before_stops_dead_at_its_time() {
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.stop_dead_at_its_time();
        race.record(0, t(30_000));
        assert_eq!(
            race.record(0, t(60_001)),
            RacePass::Rejected(RaceRejection::Over)
        );
        assert_eq!(standing(&race, 0).laps, 1);
    }

    #[test]
    fn a_race_finishing_the_lap_has_no_lap_off_pace() {
        let mut race = race(1, RaceMode::Time(ms(60_000)), FinishRule::EachDriver);
        race.record(0, t(58_000));
        assert_eq!(race.record(0, t(61_000)), RacePass::Finished(ms(3_000)));
        assert!(race.laps_off_pace(0).is_empty());
        assert_eq!(standing(&race, 0).best_lap, Some(ms(3_000)));
    }

    #[test]
    fn metre_laps_place_drivers_on_the_same_laps() {
        let mut race = metre_race(3, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.record(0, t(20_000));
        race.record(1, t(21_000));
        race.record(2, t(22_000));
        race.record(2, t(40_000));
        race.advance(t(61_000));
        assert_eq!(
            race.enter_metre_laps(&[5, 9, 1], t(70_000)),
            Ok(()),
            "entered while the time is up"
        );
        assert!(race.is_over());
        assert_eq!(order(&race), [2, 1, 0]);
        assert_eq!(race.standings()[1].metre_lap, Some(9));
        // The race ended where its time ran out.
        assert_eq!(race.elapsed(t(90_000)), ms(60_000));
        assert_eq!(
            race.enter_metre_laps(&[0, 0, 0], t(71_000)),
            Err(ControlError::Over)
        );
    }

    #[test]
    fn on_the_same_metre_lap_who_got_there_first_wins() {
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.record(1, t(20_000));
        race.record(0, t(21_000));
        race.enter_metre_laps(&[4], t(61_000)).unwrap();
        // Lane 1 has no metre lap given: 0.
        assert_eq!(order(&race), [0, 1]);
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.record(1, t(20_000));
        race.record(0, t(21_000));
        race.enter_metre_laps(&[4, 4], t(61_000)).unwrap();
        assert_eq!(order(&race), [1, 0]);
    }

    #[test]
    fn metre_laps_wait_for_the_time() {
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs);
        assert_eq!(
            race.enter_metre_laps(&[3], t(30_000)),
            Err(ControlError::NotTimeUp)
        );
        assert_eq!(race.standings()[0].metre_lap, None);
    }

    #[test]
    fn ending_a_race_waiting_for_its_metre_laps_leaves_them_out() {
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.record(0, t(20_000));
        race.advance(t(60_500));
        race.end(t(65_000)).unwrap();
        assert!(race.is_over());
        assert_eq!(race.elapsed(t(70_000)), ms(60_000));
        assert!(race.standings().iter().all(|s| s.metre_lap.is_none()));
        // Ended before the time ran out, it waits for nothing.
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.end(t(30_000)).unwrap();
        assert!(race.is_over());
    }

    #[test]
    fn a_race_ended_early_takes_the_metre_lap_of_every_lane_that_raced() {
        let laps_and_marks = |race: &Race| {
            let standings = race.standings().into_iter();
            standings
                .map(|s| (s.lane, s.laps, s.metre_lap))
                .collect::<Vec<_>>()
        };
        let mut race = metre_race(4, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.leave_out(3);
        race.record(0, t(20_000));
        race.record(1, t(21_000));
        race.record(2, t(22_000));
        assert_eq!(race.open_metre_laps(), [0, 1, 2]);
        race.pause(t(30_000)).unwrap();
        let mut plain = race.clone();
        // On the same laps the marks place them; whoever is missing has 0.
        race.end_with_metre_laps(&[5, 40], t(31_000)).unwrap();
        assert!(race.is_over() && !race.ended_by_metre_lap());
        assert_eq!(race.elapsed(t(90_000)), ms(31_000));
        assert_eq!(
            laps_and_marks(&race),
            [
                (1, 1, Some(40)),
                (0, 1, Some(5)),
                (2, 1, Some(0)),
                (3, 0, None)
            ]
        );
        assert_eq!(race.open_metre_laps(), []);
        assert_eq!(
            race.end_with_metre_laps(&[9], t(32_000)),
            Err(ControlError::Over)
        );
        // A correction after the end still ranks by the marks.
        race.correct(2, Correction::AdjustLaps(1), t(33_000))
            .unwrap();
        assert_eq!(laps_and_marks(&race)[0], (2, 2, Some(0)));

        // Ended without them, nobody has one.
        plain.end(t(31_000)).unwrap();
        assert!(plain.standings().iter().all(|s| s.metre_lap.is_none()));
        assert_eq!(plain.open_metre_laps(), []);
    }

    #[test]
    fn a_race_whose_time_ran_out_meanwhile_ends_there_with_the_metre_laps_given() {
        let mut race = metre_race(2, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.record(0, t(20_000));
        race.record(1, t(21_000));
        let mut entered = race.clone();
        race.end_with_metre_laps(&[5, 40], t(61_000)).unwrap();
        assert_eq!(race.elapsed(t(90_000)), ms(60_000));
        entered.enter_metre_laps(&[5, 40], t(61_000)).unwrap();
        assert_eq!(format!("{race:?}"), format!("{entered:?}"));
    }

    #[test]
    fn a_race_not_ending_with_the_metre_lap_has_none_open() {
        let mut race = race(2, RaceMode::Time(ms(60_000)), FinishRule::EachDriver);
        assert_eq!(race.open_metre_laps(), []);
        race.end_with_metre_laps(&[5, 40], t(30_000)).unwrap();
        assert!(race.standings().iter().all(|s| s.metre_lap.is_none()));
    }

    #[test]
    fn the_time_of_a_metre_lap_race_runs_out_in_a_pause_if_its_clock_runs() {
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.pause(t(50_000)).unwrap();
        race.advance(t(70_000));
        assert_eq!(race.state(), RaceState::TimeUp);
        assert_eq!(race.elapsed(t(80_000)), ms(60_000));
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Stops);
        race.pause(t(50_000)).unwrap();
        race.advance(t(70_000));
        assert_eq!(race.state(), RaceState::Paused);
        race.resume(t(80_000)).unwrap();
        assert_eq!(race.state(), RaceState::Running);
        race.advance(t(90_001));
        assert_eq!(race.state(), RaceState::TimeUp);
        assert_eq!(race.elapsed(t(95_000)), ms(60_000));
    }

    #[test]
    fn a_disqualification_while_metre_laps_are_entered_ends_nothing() {
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.advance(t(61_000));
        race.penalize(0, Penalty::Disqualified, t(62_000)).unwrap();
        assert_eq!(race.state(), RaceState::TimeUp);
    }

    #[test]
    fn a_knock_out_race_never_waits_for_metre_laps() {
        let mut rules = race(2, RaceMode::Time(ms(60_000)), FinishRule::EachDriver).rules;
        rules.time_end = TimeEnd::MetreLap;
        rules.knockout = Some(KnockoutRules {
            every: crate::knockout::KnockoutInterval::Laps(100),
            warn_laps: 0,
            warn_time: Duration::ZERO,
        });
        assert!(!rules.ends_with_metre_lap());
        rules.knockout = None;
        rules.mode = RaceMode::Laps(10);
        assert!(!rules.ends_with_metre_lap());
    }

    /// A knock-out race of two with rain, a section every 60 s: the
    /// knock-out at 60 s leaves one and ends it. Lane 0 leads, and the race
    /// was last worked out just before the knock-out fell due.
    fn race_before_its_last_knock_out() -> Race {
        let mut rules = race(2, RaceMode::Laps(100), FinishRule::EachDriver).rules;
        rules.knockout = Some(KnockoutRules::new(KnockoutInterval::Time(ms(60_000))));
        rules.rain = Some(manual_rain());
        let mut race = Race::start(track(2), rules, START);
        race.record(0, t(3_000));
        race.advance(t(59_900));
        assert_eq!(race.state(), RaceState::Running);
        race
    }

    // A command of race control that comes after the last knock-out fell
    // due, before anything worked it out, is judged by the race as it
    // stood: it is taken, and the knock-out ends the race.

    #[test]
    fn a_pause_after_the_last_knock_out_fell_due_is_taken() {
        let mut race = race_before_its_last_knock_out();
        assert_eq!(race.pause(t(60_500)), Ok(()));
        assert!(race.is_over());
        assert_eq!(race.knocked_out(1).map(|k| k.at), Some(t(60_000)));
    }

    #[test]
    fn ending_a_race_after_its_last_knock_out_fell_due_is_taken() {
        let mut race = race_before_its_last_knock_out();
        assert_eq!(race.end(t(60_500)), Ok(()));
        assert!(race.is_over());
        assert_eq!(order(&race), [0, 1]);
    }

    #[test]
    fn a_weather_call_after_the_last_knock_out_fell_due_is_taken() {
        let mut race = race_before_its_last_knock_out();
        assert_eq!(race.call_weather(true, t(60_500)), Ok(()));
        assert!(race.is_over());
        assert_eq!(
            race.weather_log().iter().map(|r| r.at).collect::<Vec<_>>(),
            [t(60_500)]
        );
    }

    #[test]
    fn standings_rank_by_laps_then_by_who_got_there_first() {
        let mut race = race(3, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(2, t(3_900));
        race.record(1, t(4_000));
        race.record(0, t(4_100));
        race.record(1, t(8_000));
        let order: Vec<_> = race.standings().iter().map(|s| s.lane).collect();
        assert_eq!(order, [1, 2, 0]);
    }

    #[test]
    fn laps_set_by_hand_alone_come_after_as_many_laps_driven() {
        let mut race = race(3, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(1, t(4_000));
        race.correct(0, Correction::AdjustLaps(1), t(5_000))
            .unwrap();
        assert_eq!(order(&race), [1, 0, 2]);
        let mut race = consistency_race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(1, t(4_000));
        race.correct(0, Correction::AdjustLaps(1), t(5_000))
            .unwrap();
        assert_eq!(order(&race), [1, 0]);
    }

    #[test]
    fn laps_added_by_hand_come_after_as_many_laps_driven() {
        let mut race = race(3, RaceMode::Laps(3), FinishRule::EachDriver);
        // The sensor misses lane 0's third pass; the car stops after it.
        drive(&mut race, 0, &[4_000, 4_000]);
        drive(&mut race, 1, &[5_000, 5_000, 5_000]);
        drive(&mut race, 2, &[6_000, 6_000]);
        race.correct(0, Correction::AdjustLaps(1), t(16_000))
            .unwrap();
        assert_eq!(standing(&race, 0).laps, 3);
        assert_eq!(order(&race), [1, 0, 2]);
        // A lap taken off and given back again is no lap added.
        race.correct(2, Correction::AdjustLaps(-1), t(17_000))
            .unwrap();
        race.correct(2, Correction::AdjustLaps(1), t(17_000))
            .unwrap();
        race.record(2, t(18_000));
        assert_eq!(order(&race), [1, 2, 0]);
        // In a consistency race as well, on the same spread.
        let mut race = consistency_race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        drive(&mut race, 0, &[4_000]);
        drive(&mut race, 1, &[4_000, 4_000]);
        race.correct(0, Correction::AdjustLaps(1), t(9_000))
            .unwrap();
        assert_eq!(order(&race), [1, 0]);
    }

    #[test]
    fn a_run_begun_so_takes_laps_added_by_hand_as_completed_at_the_last_pass() {
        let mut race = race(2, RaceMode::Laps(3), FinishRule::EachDriver);
        race.rank_added_laps_by_last_pass();
        drive(&mut race, 0, &[4_000, 4_000]);
        drive(&mut race, 1, &[5_000, 5_000, 5_000]);
        race.correct(0, Correction::AdjustLaps(1), t(16_000))
            .unwrap();
        assert_eq!(order(&race), [0, 1]);
        // Laps all set by hand still come last.
        let mut race = race_with(2, RaceMode::Laps(10), CONTINUE);
        race.rank_added_laps_by_last_pass();
        race.record(1, t(4_000));
        race.correct(0, Correction::AdjustLaps(1), t(5_000))
            .unwrap();
        assert_eq!(order(&race), [1, 0]);
    }

    #[test]
    fn race_without_lanes_has_empty_standings() {
        let race = race(0, RaceMode::Laps(10), FinishRule::EachDriver);
        assert!(race.standings().is_empty());
    }

    #[test]
    fn standings_without_laps_follow_lane_order() {
        let race = race(3, RaceMode::Laps(10), FinishRule::EachDriver);
        let order: Vec<_> = race.standings().iter().map(|s| s.lane).collect();
        assert_eq!(order, [0, 1, 2]);
        assert!(race.standings().iter().all(|s| s.gap.is_none()));
    }

    #[test]
    fn standings_show_gaps_to_the_leader() {
        let mut race = race(3, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(1, t(4_250));
        race.record(0, t(8_000));
        race.record(1, t(8_600));
        race.record(0, t(12_000));
        let gaps: Vec<_> = race.standings().iter().map(|s| (s.lane, s.gap)).collect();
        assert_eq!(
            gaps,
            [(0, None), (1, Some(Gap::Laps(1))), (2, Some(Gap::Laps(3))),]
        );
        race.record(1, t(12_700));
        // Same lap count: the gap is the time between crossing the line.
        assert_eq!(race.standings()[1].gap, Some(Gap::Time(ms(700))));
    }

    #[test]
    fn standings_show_last_and_best_lap() {
        let mut race = race(1, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(0, t(7_800));
        race.record(0, t(11_900));
        let s = &race.standings()[0];
        assert_eq!(s.last_lap, Some(ms(4_100)));
        assert_eq!(s.best_lap, Some(ms(3_800)));
        assert!(!s.finished);
    }

    #[test]
    fn a_new_race_is_running() {
        let race = race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(race.state(), RaceState::Running);
    }

    #[test]
    fn race_is_over_when_everyone_has_finished() {
        let mut race = race(1, RaceMode::Laps(1), FinishRule::EachDriver);
        race.record(0, t(4_000));
        assert_eq!(race.state(), RaceState::Over);
    }

    #[test]
    fn the_race_ends_without_waiting_for_lanes_nobody_drives() {
        for finish_rule in [FinishRule::EachDriver, FinishRule::AfterLeader] {
            let mut race = race(4, RaceMode::Laps(2), finish_rule);
            race.leave_out(1);
            race.leave_out(3);
            // A car without a driver may drive along.
            race.record(1, t(3_000));
            race.record(0, t(4_000));
            race.record(2, t(4_500));
            race.record(0, t(8_000));
            assert!(!race.is_over(), "{finish_rule:?}");
            race.record(2, t(9_000));
            assert!(race.is_over(), "{finish_rule:?}");
            assert_eq!(race.elapsed(t(20_000)), ms(9_000));
        }
        // Without anyone left out every lane counts, and so it does with
        // every lane left out.
        let mut all = race(2, RaceMode::Laps(1), FinishRule::EachDriver);
        all.record(0, t(4_000));
        assert!(!all.is_over());
        let mut nobody = race(2, RaceMode::Laps(1), FinishRule::EachDriver);
        nobody.leave_out(0);
        nobody.leave_out(1);
        assert!(!nobody.left_out(0));
        nobody.record(0, t(4_000));
        assert!(!nobody.is_over());
        nobody.record(1, t(4_500));
        assert!(nobody.is_over());
    }

    /// A race of 3 laps after the leader, nobody entered on lane 2: a car
    /// drives there anyway, 3 laps by 6 s, ahead of lanes 0 and 1.
    fn a_car_ahead_on_a_lane_left_out() -> Race {
        let mut race = race(3, RaceMode::Laps(3), FinishRule::AfterLeader);
        race.leave_out(2);
        for (lane, at) in [(2, 2_000), (2, 4_000), (0, 4_500), (1, 5_000), (2, 6_000)] {
            race.record(lane, t(at));
        }
        race
    }

    #[test]
    fn a_car_on_a_lane_left_out_never_leads_nor_finishes_the_others() {
        let mut race = a_car_ahead_on_a_lane_left_out();
        assert_eq!(order(&race), [0, 1, 2]);
        assert_eq!(standing(&race, 1).gap, Some(Gap::Time(ms(500))));
        assert!(!standing(&race, 2).finished);
        assert_eq!(race.record(0, t(9_000)), RacePass::Lap(ms(4_500)));
        assert_eq!(race.record(0, t(13_500)), RacePass::Finished(ms(4_500)));
        // After the leader, also the car on the lane left out.
        assert_eq!(race.record(2, t(14_000)), RacePass::Finished(ms(8_000)));
        assert_eq!(race.record(1, t(15_000)), RacePass::Finished(ms(10_000)));
        assert!(race.is_over());
        assert_eq!(order(&race), [0, 1, 2]);
        // In a consistency race as well.
        let mut race = consistency_race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        race.leave_out(0);
        drive(&mut race, 0, &[4_000, 4_000]);
        drive(&mut race, 1, &[4_500]);
        assert_eq!(order(&race), [1, 0]);
    }

    #[test]
    fn a_run_begun_so_lets_a_car_on_a_lane_left_out_lead() {
        let mut race = race(3, RaceMode::Laps(3), FinishRule::AfterLeader);
        race.let_lanes_left_out_lead();
        race.leave_out(2);
        for (lane, at) in [(2, 2_000), (2, 4_000), (0, 4_500), (1, 5_000), (2, 6_000)] {
            race.record(lane, t(at));
        }
        assert_eq!(order(&race), [2, 0, 1]);
        assert!(standing(&race, 2).finished);
        assert_eq!(race.record(0, t(9_000)), RacePass::Finished(ms(4_500)));
    }

    #[test]
    fn a_time_race_ends_without_waiting_for_lanes_nobody_drives() {
        let mut race = race(3, RaceMode::Time(ms(10_000)), FinishRule::EachDriver);
        race.leave_out(2);
        race.record(0, t(6_000));
        race.record(1, t(7_000));
        race.record(0, t(11_000));
        race.record(1, t(12_000));
        assert!(race.is_over());
    }

    #[test]
    fn passes_during_a_pause_are_rejected() {
        let mut race = race(1, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(race.pause(t(2_000)), Ok(()));
        assert_eq!(race.state(), RaceState::Paused);
        assert_eq!(
            race.record(0, t(4_000)),
            RacePass::Rejected(RaceRejection::Paused)
        );
        assert_eq!(race.resume(t(10_000)), Ok(()));
        assert_eq!(race.state(), RaceState::Running);
        assert_eq!(race.record(0, t(12_000)), RacePass::Lap(ms(12_000)));
    }

    #[test]
    fn pause_and_resume_must_alternate() {
        let mut race = race(1, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(race.resume(t(1_000)), Err(ControlError::NotPaused));
        race.pause(t(2_000)).unwrap();
        assert_eq!(race.pause(t(3_000)), Err(ControlError::NotRunning));
    }

    #[test]
    fn running_lap_can_continue_through_a_pause() {
        let mut race = race_with(1, RaceMode::Laps(10), CONTINUE);
        race.record(0, t(4_000));
        race.pause(t(5_000)).unwrap();
        race.resume(t(20_000)).unwrap();
        // The lap from 4 s to 22 s includes the 15 s pause.
        assert_eq!(race.record(0, t(22_000)), RacePass::Lap(ms(18_000)));
    }

    #[test]
    fn running_lap_can_restart_after_a_pause() {
        let pause = PauseRules {
            running_lap: RunningLapOnPause::Restart,
            ..CONTINUE
        };
        let mut race = race_with(1, RaceMode::Laps(10), pause);
        race.record(0, t(4_000));
        race.pause(t(5_000)).unwrap();
        race.resume(t(20_000)).unwrap();
        assert_eq!(race.record(0, t(20_500)), RacePass::Started);
        assert_eq!(race.record(0, t(24_500)), RacePass::Lap(ms(4_000)));
        assert_eq!(race.standings()[0].laps, 2);
    }

    #[test]
    fn race_clock_can_run_during_a_pause() {
        let mut race = race_with(1, RaceMode::Time(ms(60_000)), CONTINUE);
        race.pause(t(30_000)).unwrap();
        assert_eq!(race.elapsed(t(40_000)), ms(40_000));
        race.resume(t(50_000)).unwrap();
        assert_eq!(race.record(0, t(60_000)), RacePass::Finished(ms(60_000)));
    }

    #[test]
    fn race_clock_can_stop_during_a_pause() {
        let pause = PauseRules {
            race_clock: RaceClockOnPause::Stops,
            ..CONTINUE
        };
        let mut race = race_with(1, RaceMode::Time(ms(60_000)), pause);
        race.pause(t(30_000)).unwrap();
        assert_eq!(race.elapsed(t(40_000)), ms(30_000));
        race.resume(t(50_000)).unwrap();
        assert_eq!(race.elapsed(t(55_000)), ms(35_000));
        // 20 s of pause: the time is up at 80 s instead of 60 s.
        assert_eq!(race.record(0, t(79_999)), RacePass::Lap(ms(79_999)));
        assert_eq!(race.record(0, t(82_000)), RacePass::Finished(ms(2_001)));
    }

    #[test]
    fn ending_the_race_classifies_drivers_who_have_not_finished() {
        let mut race = race(2, RaceMode::Laps(3), FinishRule::EachDriver);
        for at in [4_000, 8_000, 12_000] {
            race.record(0, t(at));
        }
        race.record(1, t(5_000)); // then lane 1 breaks down
        assert_eq!(race.end(t(30_000)), Ok(()));
        assert_eq!(race.state(), RaceState::Over);
        assert!(race.is_over());
        let result: Vec<_> = race
            .standings()
            .iter()
            .map(|s| (s.lane, s.laps, s.finished))
            .collect();
        assert_eq!(result, [(0, 3, true), (1, 1, false)]);
        assert_eq!(
            race.record(1, t(31_000)),
            RacePass::Rejected(RaceRejection::Over)
        );
    }

    #[test]
    fn a_paused_race_can_be_ended() {
        let mut race = race(1, RaceMode::Laps(3), FinishRule::EachDriver);
        race.pause(t(2_000)).unwrap();
        assert_eq!(race.end(t(3_000)), Ok(()));
        assert_eq!(race.state(), RaceState::Over);
    }

    #[test]
    fn a_race_that_is_over_cannot_be_controlled() {
        let mut race = race(1, RaceMode::Laps(3), FinishRule::EachDriver);
        race.end(t(1_000)).unwrap();
        assert_eq!(race.end(t(2_000)), Err(ControlError::Over));
        assert_eq!(race.pause(t(2_000)), Err(ControlError::Over));
        assert_eq!(race.resume(t(2_000)), Err(ControlError::Over));
    }

    #[test]
    fn race_time_stops_when_the_race_is_over() {
        let mut race = race(1, RaceMode::Laps(3), FinishRule::EachDriver);
        race.end(t(30_000)).unwrap();
        assert_eq!(race.elapsed(t(45_000)), ms(30_000));
    }

    fn fuel_race(lanes: usize, empty_tank: EmptyTank) -> Race {
        let rules = RaceRules {
            driving_style: None,
            tires: None,
            rain: None,
            stop_and_go: Default::default(),
            ranking: Default::default(),
            knockout: None,
            mode: RaceMode::Laps(100),
            finish_rule: FinishRule::EachDriver,
            time_end: Default::default(),
            pause: CONTINUE,
            fuel: Some(FuelRules {
                consumption_per_lap: 40.0,
                low_level: 20.0,
                reminders: vec![20],
                refuelling: crate::fuel::Refuelling::Rate { per_second: 10.0 },
                delay: ms(1_000),
                empty_tank,
                carry_between_heats: true,
            }),
        };
        Race::start(track(lanes), rules, START)
    }

    #[test]
    fn the_levels_of_every_lap_and_the_fuel_taken_in_are_kept_on_the_race_clock() {
        let mut race = fuel_race(1, EmptyTank::LapsDoNotCount);
        race.rules.pause.race_clock = RaceClockOnPause::Stops;
        race.record(0, t(4_000)); // 60 left, on the sensor
        race.leave(0, t(7_000)); // 2 s of fuel: 80
        race.pause(t(8_000)).unwrap();
        race.resume(t(18_000)).unwrap();
        race.record(0, t(22_000)); // 40 left, 12 s on the race clock
        race.leave(0, t(22_010));
        race.record(0, t(26_000)); // 0 left
        race.record(0, t(30_000)); // empty, not counted, on the sensor
        race.pause(t(31_500)).unwrap(); // 0.5 s of fuel
        let levels = race.levels(0).expect("a race with fuel");
        assert_eq!((levels.start_fuel, levels.start_tires), (Some(100.0), None));
        let laps: Vec<_> = levels
            .laps
            .iter()
            .map(|lap| (lap.clock, lap.fuel))
            .collect();
        assert_eq!(
            laps,
            [
                (ms(4_000), Some(60.0)),
                (ms(12_000), Some(40.0)),
                (ms(16_000), Some(0.0)),
                (ms(20_000), Some(0.0)),
            ]
        );
        assert!(levels.laps.iter().all(|lap| lap.pace.is_none()));
        assert_eq!(
            levels.inflows,
            [
                ClockInflow {
                    from: ms(5_000),
                    to: ms(7_000),
                    from_level: 60.0,
                    to_level: 80.0
                },
                ClockInflow {
                    from: ms(21_000),
                    to: ms(21_500),
                    from_level: 0.0,
                    to_level: 5.0
                },
            ]
        );
        assert_eq!(race_with(1, RaceMode::Laps(3), CONTINUE).levels(0), None);
    }

    #[test]
    fn the_tire_levels_of_every_lap_are_kept_counted_or_not() {
        let mut race = tire_race(WornTires::LapsDoNotCount, None);
        laps(&mut race, 4_000, 4);
        let levels = race.levels(0).expect("a race with tires");
        assert_eq!((levels.start_fuel, levels.start_tires), (None, Some(100.0)));
        let tires: Vec<_> = levels.laps.iter().map(|lap| lap.tires).collect();
        assert_eq!(tires, [Some(70.0), Some(40.0), Some(10.0), Some(0.0)]);
        assert!(levels.inflows.is_empty());
    }

    #[test]
    fn a_race_without_fuel_has_no_tanks() {
        let race = race(1, RaceMode::Laps(3), FinishRule::EachDriver);
        assert_eq!(race.fuel(0, t(0)), None);
    }

    #[test]
    fn laps_use_fuel() {
        let mut race = fuel_race(1, EmptyTank::LapsDoNotCount);
        assert_eq!(race.fuel(0, t(0)).map(|g| g.level), Some(100.0));
        race.record(0, t(4_000));
        race.leave(0, t(4_010));
        assert_eq!(race.fuel(0, t(5_000)).map(|g| g.level), Some(60.0));
    }

    #[test]
    fn laps_on_an_empty_tank_can_be_left_uncounted() {
        let mut race = fuel_race(1, EmptyTank::LapsDoNotCount);
        for at in [4_000, 8_000, 12_000] {
            assert!(matches!(race.record(0, t(at)), RacePass::Lap(_)));
            race.leave(0, t(at + 10));
        }
        assert!(race.fuel(0, t(12_100)).unwrap().empty);
        assert_eq!(
            race.record(0, t(16_000)),
            RacePass::Rejected(RaceRejection::EmptyTank)
        );
        assert_eq!(race.standings()[0].laps, 3);
        // The uncounted pass still times the next lap.
        race.leave(0, t(16_010));
        assert_eq!(
            race.record(0, t(19_000)),
            RacePass::Rejected(RaceRejection::EmptyTank)
        );
    }

    #[test]
    fn laps_on_an_empty_tank_can_cost_a_penalty() {
        let mut race = fuel_race(2, EmptyTank::Penalty(ms(5_000)));
        for at in [4_000, 8_000, 12_000, 16_000] {
            race.record(0, t(at));
            race.leave(0, t(at + 10));
            race.record(1, t(at + 1_000));
            // Lane 1 stops for 1 s of fuel after lap 3.
            let stop = if at == 12_000 { 2_000 } else { 10 };
            race.leave(1, t(at + 1_000 + stop));
        }
        // Lane 0 drove lap 4 on an empty tank: 16 s + 5 s penalty is
        // behind lane 1 at 17 s.
        let standings = race.standings();
        let order: Vec<_> = standings.iter().map(|s| (s.lane, s.laps)).collect();
        assert_eq!(order, [(1, 4), (0, 4)]);
        assert_eq!(standings[1].penalty, ms(5_000));
        assert_eq!(standings[1].gap, Some(Gap::Time(ms(4_000))));
    }

    #[test]
    fn a_car_barred_from_refuelling_gets_no_more_fuel() {
        let mut race = fuel_race(1, EmptyTank::LapsDoNotCount);
        race.record(0, t(4_000)); // 60 left, on the sensor
        // 1 s of filling, then barred: the stop under way ends.
        race.bar_refuel(0, t(6_000));
        assert!(race.refuel_barred(0));
        let gauge = race.fuel(0, t(8_000)).unwrap();
        assert_eq!(gauge.level, 70.0);
        assert!(!gauge.refuelling);
        race.leave(0, t(8_000));
        race.record(0, t(10_000)); // 30 left
        assert_eq!(race.fuel(0, t(15_000)).unwrap().level, 30.0);
        // Apart from start/finish too.
        let mut race = fuel_race_refuelling_at(RefuelPoint::Apart);
        race.record(0, t(4_000));
        race.bar_refuel(0, t(5_000));
        race.enter_refuel_point(0, t(6_000));
        assert_eq!(race.fuel(0, t(10_000)).unwrap().level, 60.0);
        assert!(race.at_refuel_point(0));
    }

    #[test]
    fn a_car_barred_from_refuelling_gets_no_fuel_after_a_pause_either() {
        let mut race = fuel_race(1, EmptyTank::LapsDoNotCount);
        race.record(0, t(4_000)); // 60 left, on the sensor
        race.bar_refuel(0, t(4_500));
        race.pause(t(5_000)).unwrap();
        race.resume(t(6_000)).unwrap();
        assert_eq!(race.fuel(0, t(12_000)).unwrap().level, 60.0);
    }

    #[test]
    fn a_disqualified_car_gets_no_more_fuel() {
        let mut race = fuel_race(2, EmptyTank::LapsDoNotCount);
        race.record(0, t(4_000)); // 60 left, on the sensor
        race.penalize(0, Penalty::Disqualified, t(4_500)).unwrap();
        assert_eq!(race.fuel(0, t(5_500)).unwrap().level, 60.0);
        race.pause(t(6_000)).unwrap();
        race.resume(t(7_000)).unwrap();
        assert_eq!(race.fuel(0, t(12_000)).unwrap().level, 60.0);
    }

    #[test]
    fn a_car_knocked_out_gets_no_fuel_after_a_pause() {
        let mut race = fuel_race(3, EmptyTank::LapsDoNotCount);
        race.rules.knockout = Some(KnockoutRules::new(KnockoutInterval::Laps(2)));
        for (lane, at) in [(0, 2_000), (1, 2_100), (2, 2_200)] {
            race.record(lane, t(at)); // 60 left
            race.leave(lane, t(at + 10));
        }
        race.record(0, t(4_000));
        assert_eq!(race.knocked_out(2).map(|k| k.lane), Some(2));
        // It stands on the sensor through a pause.
        race.record(2, t(4_500));
        race.pause(t(5_000)).unwrap();
        race.resume(t(6_000)).unwrap();
        assert_eq!(race.fuel(2, t(12_000)).unwrap().level, 60.0);
    }

    #[test]
    fn standing_over_the_sensor_refuels() {
        let mut race = fuel_race(1, EmptyTank::LapsDoNotCount);
        race.record(0, t(4_000)); // 60 left
        let gauge = race.fuel(0, t(7_000)).unwrap();
        assert_eq!(gauge.level, 80.0);
        assert!(gauge.refuelling);
        race.leave(0, t(8_000));
        assert_eq!(race.fuel(0, t(9_000)).unwrap().level, 90.0);
    }

    #[test]
    fn an_empty_car_refuels_after_its_uncounted_pass() {
        let mut race = fuel_race(1, EmptyTank::LapsDoNotCount);
        for at in [4_000, 8_000, 12_000] {
            race.record(0, t(at));
            race.leave(0, t(at + 10));
        }
        race.record(0, t(16_000)); // empty, not counted
        race.leave(0, t(21_000)); // 4 s of filling
        assert_eq!(race.fuel(0, t(22_000)).unwrap().level, 40.0);
        assert!(matches!(race.record(0, t(25_000)), RacePass::Lap(_)));
    }

    #[test]
    fn no_fuel_flows_during_a_pause() {
        let mut race = fuel_race(1, EmptyTank::LapsDoNotCount);
        race.record(0, t(4_000)); // 60 left, on the sensor
        race.pause(t(6_000)).unwrap(); // 1 s of filling
        assert_eq!(race.fuel(0, t(20_000)).unwrap().level, 70.0);
        race.resume(t(20_000)).unwrap();
        assert_eq!(race.fuel(0, t(22_000)).unwrap().level, 80.0);
    }

    #[test]
    fn a_race_may_start_with_tanks_partly_empty() {
        let full = fuel_race(2, EmptyTank::LapsDoNotCount);
        let mut race = Race::start_with_fuel(track(2), full.rules.clone(), START, &[30.0, 0.0]);
        assert_eq!(race.fuel(0, t(0)).unwrap().level, 30.0);
        assert!(race.fuel(1, t(0)).unwrap().empty);
        assert_eq!(race.record(0, t(4_000)), RacePass::Lap(ms(4_000)));
        assert!(race.fuel(0, t(4_100)).unwrap().empty);
        assert_eq!(
            race.record(1, t(4_500)),
            RacePass::Rejected(RaceRejection::EmptyTank)
        );
    }

    #[test]
    fn a_driver_at_the_finish_gets_no_more_fuel() {
        for point in [RefuelPoint::StartFinish, RefuelPoint::Apart] {
            let mut track = track(2);
            track.lanes[0].refuel_point = point;
            let mut rules = fuel_race(1, EmptyTank::LapsDoNotCount).rules.clone();
            rules.mode = RaceMode::Laps(1);
            let mut race = Race::start(track, rules, START);
            race.enter_refuel_point(0, t(3_900));
            assert_eq!(race.record(0, t(4_000)), RacePass::Finished(ms(4_000)));
            // It stays where it would refuel while the other lane drives.
            assert_eq!(race.fuel(0, t(20_000)).unwrap().level, 60.0);
            race.leave(0, t(21_000));
            race.leave_refuel_point(0, t(21_000));
            assert_eq!(race.fuel(0, t(22_000)).unwrap().level, 60.0);
        }
    }

    #[test]
    fn the_pass_at_the_finish_gives_no_fuel_at_once() {
        let mut rules = fuel_race(1, EmptyTank::LapsDoNotCount).rules.clone();
        rules.mode = RaceMode::Laps(1);
        let fuel = rules.fuel.as_mut().unwrap();
        fuel.refuelling = crate::fuel::Refuelling::Full;
        fuel.delay = Duration::ZERO;
        let mut race = Race::start(track(1), rules, START);
        race.record(0, t(4_000));
        assert_eq!(race.fuel_left(0), Some(60.0));
    }

    #[test]
    fn no_fuel_flows_once_the_race_is_over() {
        let mut race = fuel_race(1, EmptyTank::LapsDoNotCount);
        race.record(0, t(4_000)); // stays: fuel from 5 s on, 10 % a second
        race.end(t(7_000)).unwrap();
        let gauge = race.fuel(0, t(20_000)).unwrap();
        assert_eq!(gauge.level, 80.0);
        assert!(!gauge.refuelling);
    }

    #[test]
    fn keeps_every_lap_time_and_the_total() {
        let mut race = race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(0, t(7_800));
        assert_eq!(race.laps(0), &[ms(4_000), ms(3_800)]);
        assert_eq!(race.laps(1), &[] as &[Duration]);
        assert_eq!(race.laps(5), &[] as &[Duration]);
        assert_eq!(race.total_time(0), Some(ms(7_800)));
        assert_eq!(race.total_time(1), None);
    }

    #[test]
    fn the_total_leaves_out_pauses_when_the_clock_stops() {
        let pause = PauseRules {
            race_clock: RaceClockOnPause::Stops,
            ..CONTINUE
        };
        let mut race = race_with(1, RaceMode::Laps(10), pause);
        race.pause(t(1_000)).unwrap();
        race.resume(t(6_000)).unwrap();
        race.record(0, t(9_000));
        assert_eq!(race.total_time(0), Some(ms(4_000)));
    }

    #[test]
    fn the_total_includes_penalties() {
        let mut race = fuel_race(1, EmptyTank::Penalty(ms(5_000)));
        for at in [4_000, 8_000, 12_000, 16_000] {
            race.record(0, t(at));
            race.leave(0, t(at + 10));
        }
        assert_eq!(race.total_time(0), Some(ms(21_000)));
    }

    fn fuel_race_refuelling_at(point: RefuelPoint) -> Race {
        let race = fuel_race(1, EmptyTank::LapsDoNotCount);
        let mut track = track(1);
        track.lanes[0].refuel_point = point;
        Race::start(track, race.rules.clone(), START)
    }

    #[test]
    fn a_lane_refuels_at_start_finish_unless_its_profile_says_otherwise() {
        assert_eq!(
            LaneSettings::new(MIN_LAP).refuel_point,
            RefuelPoint::StartFinish
        );
    }

    #[test]
    fn a_lane_with_a_refuel_point_apart_refuels_there_not_at_start_finish() {
        let mut race = fuel_race_refuelling_at(RefuelPoint::Apart);
        race.record(0, t(4_000)); // 60 left
        assert!(!race.at_refuel_point(0));
        assert_eq!(race.fuel(0, t(7_000)).unwrap().level, 60.0);
        race.leave(0, t(7_000));
        race.enter_refuel_point(0, t(8_000));
        assert!(race.at_refuel_point(0));
        let gauge = race.fuel(0, t(11_000)).unwrap();
        assert_eq!(gauge.level, 80.0);
        assert!(gauge.refuelling);
        race.leave_refuel_point(0, t(12_000));
        assert!(!race.at_refuel_point(0));
        assert_eq!(race.fuel(0, t(13_000)).unwrap().level, 90.0);
    }

    #[test]
    fn a_refuel_zone_may_span_start_finish() {
        let mut race = fuel_race_refuelling_at(RefuelPoint::Apart);
        race.record(0, t(4_000)); // 60 left
        race.enter_refuel_point(0, t(6_000));
        // 2 s of filling: 80, then the pass inside the zone: 40.
        assert!(matches!(race.record(0, t(9_000)), RacePass::Lap(_)));
        race.leave(0, t(9_010));
        assert_eq!(race.fuel(0, t(10_000)).unwrap().level, 50.0);
        race.leave_refuel_point(0, t(11_000));
        assert_eq!(race.fuel(0, t(20_000)).unwrap().level, 60.0);
    }

    #[test]
    fn the_refuel_sensor_of_a_lane_refuelling_at_start_finish_is_ignored() {
        let mut race = fuel_race(1, EmptyTank::LapsDoNotCount);
        race.record(0, t(4_000));
        race.leave(0, t(4_010));
        race.enter_refuel_point(0, t(5_000));
        assert!(!race.at_refuel_point(0));
        assert_eq!(race.fuel(0, t(9_000)).unwrap().level, 60.0);
    }

    /// Where start/finish is the exit of the refuel zone, a car leaves it
    /// with every pass: mostly without having entered it.
    #[test]
    fn leaving_the_refuel_point_unentered_changes_nothing() {
        let mut plain = fuel_race_refuelling_at(RefuelPoint::Apart);
        let mut exits = fuel_race_refuelling_at(RefuelPoint::Apart);
        for race in [&mut plain, &mut exits] {
            race.penalize(0, Penalty::StopAndGo, t(1_000)).unwrap();
        }
        for at in [4_000, 8_000, 12_000] {
            exits.leave_refuel_point(0, t(at));
            assert_eq!(exits.record(0, t(at)), plain.record(0, t(at)));
            assert_eq!(exits.fuel(0, t(at)), plain.fuel(0, t(at)));
            assert_eq!(exits.standings(), plain.standings());
        }
        assert_eq!(exits.laps(0).len(), 3);
        assert!(exits.standings()[0].stop_and_go.is_some());
    }

    #[test]
    fn a_stop_may_end_with_the_pass_at_start_finish() {
        // Whichever of the two is reported first.
        for exit_first in [true, false] {
            let mut settings = track(1);
            settings.lanes[0].refuel_point = RefuelPoint::Apart;
            let mut rules = fuel_race(1, EmptyTank::LapsDoNotCount).rules;
            rules.tires = Some(tire_rules(WornTires::LapsDoNotCount));
            let mut race = Race::start(settings, rules, START);
            race.record(0, t(4_000)); // 60 left
            race.penalize(0, Penalty::StopAndGo, t(4_500)).unwrap();
            race.enter_refuel_point(0, t(5_000));
            if exit_first {
                race.leave_refuel_point(0, t(11_000));
            }
            assert_eq!(race.record(0, t(11_000)), RacePass::Lap(ms(7_000)));
            if !exit_first {
                race.leave_refuel_point(0, t(11_000));
            }
            // 5 s of fuel fill the tank before the lap is taken off.
            assert_eq!(race.fuel(0, t(20_000)).unwrap().level, 60.0);
            assert!(!race.at_refuel_point(0));
            assert_eq!(race.tire_changes(0).len(), 1);
            assert!(race.standings()[0].stop_and_go.is_none());
        }
    }

    #[test]
    fn a_stop_and_go_served_until_the_finishing_pass_is_served() {
        let mut settings = track(1);
        settings.lanes[0].refuel_point = RefuelPoint::Apart;
        let rules = penalty_race(1, RaceMode::Laps(2)).rules;
        let mut race = Race::start(settings, rules, START);
        race.record(0, t(4_000));
        let id = race.penalize(0, Penalty::StopAndGo, t(5_000)).unwrap();
        race.enter_refuel_point(0, t(6_000));
        race.leave_refuel_point(0, t(12_000));
        assert_eq!(race.record(0, t(12_000)), RacePass::Finished(ms(8_000)));
        assert_eq!(
            race.penalties().record(id).unwrap().status,
            PenaltyStatus::Served
        );
    }

    #[test]
    fn a_lane_without_a_refuel_point_never_refuels() {
        let mut race = fuel_race_refuelling_at(RefuelPoint::Nowhere);
        race.record(0, t(4_000));
        race.enter_refuel_point(0, t(4_100));
        assert!(!race.at_refuel_point(0));
        assert_eq!(race.fuel(0, t(9_000)).unwrap().level, 60.0);
    }

    #[test]
    fn standing_at_start_finish_is_standing_at_the_refuel_point() {
        let mut race = fuel_race(1, EmptyTank::LapsDoNotCount);
        assert!(!race.at_refuel_point(0));
        race.record(0, t(4_000));
        assert!(race.at_refuel_point(0));
        race.leave(0, t(4_010));
        assert!(!race.at_refuel_point(0));
        // Also when the pass does not count, e.g. during a pause.
        race.pause(t(5_000)).unwrap();
        race.record(0, t(6_000));
        assert!(race.at_refuel_point(0));
        assert!(!race.at_refuel_point(7));
    }

    #[test]
    fn a_car_that_reached_its_refuel_point_during_a_pause_refuels_after_it() {
        let mut race = fuel_race_refuelling_at(RefuelPoint::Apart);
        race.record(0, t(4_000)); // 60 left
        race.pause(t(5_000)).unwrap();
        race.enter_refuel_point(0, t(6_000));
        assert_eq!(race.fuel(0, t(9_000)).unwrap().level, 60.0);
        race.resume(t(10_000)).unwrap();
        // The delay of 1 s, then 10 % a second.
        assert_eq!(race.fuel(0, t(13_000)).unwrap().level, 80.0);
    }

    fn tire_rules(worn: WornTires) -> TireRules {
        TireRules {
            wear: true,
            wear_per_lap: 30.0,
            worn_level: 20.0,
            reminders: vec![30],
            change_time: ms(5_000),
            worn,
            wrong_type_penalty: ms(1_000),
            rain_tires_dry_factor: 2.0,
            carry_between_heats: true,
            change_fitting: false,
        }
    }

    fn tire_race(worn: WornTires, rain: Option<RainRules>) -> Race {
        let mut rules = race(1, RaceMode::Laps(100), FinishRule::EachDriver).rules;
        rules.tires = Some(tire_rules(worn));
        rules.rain = rain;
        Race::start(track(1), rules, START)
    }

    fn manual_rain() -> RainRules {
        RainRules {
            random: None,
            grid: None,
            warning: ms(10_000),
            seed: 1,
        }
    }

    /// Passes of lane 0 every 4 s from `from` on, `count` of them.
    fn laps(race: &mut Race, from: u64, count: u64) -> Vec<RacePass> {
        (0..count)
            .map(|lap| {
                let at = t(from + lap * 4_000);
                let pass = race.record(0, at);
                race.leave(0, t(from + lap * 4_000 + 10));
                pass
            })
            .collect()
    }

    #[test]
    fn a_race_without_tire_wear_or_rain_has_neither() {
        let mut race = race(1, RaceMode::Laps(3), FinishRule::EachDriver);
        assert_eq!(race.tires(0, t(0)), None);
        assert!(!race.has_rain());
        assert_eq!(race.call_weather(true, t(0)), Err(ControlError::NoRain));
    }

    #[test]
    fn laps_on_worn_tires_can_be_left_uncounted() {
        let mut race = tire_race(WornTires::LapsDoNotCount, None);
        // Driven on 100, 70, 40 and 10 %: the fourth is on worn tires.
        let passes = laps(&mut race, 4_000, 4);
        assert!(matches!(passes[2], RacePass::Lap(_)));
        assert_eq!(passes[3], RacePass::Rejected(RaceRejection::WornTires));
        assert_eq!(race.standings()[0].laps, 3);
        assert_eq!(race.tire_tally(0).worn_laps, 1);
        assert_eq!(race.penalty(0), Duration::ZERO);
    }

    #[test]
    fn laps_on_worn_tires_can_cost_a_rising_penalty() {
        let worn = WornTires::RisingPenalty {
            at_level: ms(200),
            at_zero: ms(1_000),
        };
        let mut race = tire_race(worn, None);
        let passes = laps(&mut race, 4_000, 5);
        assert!(passes.iter().all(|pass| matches!(pass, RacePass::Lap(_))));
        // The fourth lap on 10 % (600 ms), the fifth on 0 % (1 s).
        assert_eq!(race.penalty(0), ms(1_600));
        assert_eq!(race.tire_tally(0).penalty, ms(1_600));
        assert_eq!(race.tire_tally(0).worn_laps, 2);
        assert_eq!(race.total_time(0), Some(ms(20_000 + 1_600)));
    }

    #[test]
    fn standing_at_the_refuel_point_for_the_change_time_gives_new_tires() {
        let mut race = tire_race(WornTires::LapsDoNotCount, None);
        laps(&mut race, 4_000, 3); // 10 % left
        // The car stops on the sensor at its fourth pass.
        race.record(0, t(16_000));
        assert_eq!(race.tires(0, t(18_000)).unwrap().changing, Some(ms(2_000)));
        race.advance(t(21_000));
        let gauge = race.tires(0, t(21_000)).unwrap();
        assert_eq!((gauge.level, gauge.changes), (100.0, 1));
        assert_eq!(
            race.tire_changes(0),
            [TireChangeRecord {
                at: t(21_000),
                clock: ms(21_000),
                lap: 3,
                tire_type: TireType::Slick,
            }]
        );
        race.leave(0, t(22_000));
        assert!(matches!(race.record(0, t(26_000)), RacePass::Lap(_)));
    }

    #[test]
    fn a_change_is_done_when_due_whenever_it_is_noticed() {
        let mut race = tire_race(WornTires::LapsDoNotCount, None);
        race.record(0, t(4_000));
        // Nothing looks until the car leaves.
        race.leave(0, t(30_000));
        assert_eq!(race.tire_changes(0)[0].at, t(9_000));
    }

    #[test]
    fn a_short_stop_a_pause_or_a_bar_keeps_the_old_tires() {
        let mut race = tire_race(WornTires::LapsDoNotCount, None);
        race.record(0, t(4_000));
        race.leave(0, t(8_000));
        race.record(0, t(12_000));
        race.pause(t(14_000)).unwrap();
        race.resume(t(20_000)).unwrap();
        race.advance(t(24_000));
        assert!(race.tire_changes(0).is_empty());
        race.advance(t(25_000));
        assert_eq!(race.tire_changes(0).len(), 1);
        race.leave(0, t(26_000));
        race.bar_refuel(0, t(27_000));
        race.record(0, t(30_000));
        race.advance(t(40_000));
        assert_eq!(race.tire_changes(0).len(), 1);
    }

    #[test]
    fn the_wrong_tires_for_the_weather_cost_a_penalty_a_lap() {
        let mut race = tire_race(WornTires::LapsDoNotCount, Some(manual_rain()));
        race.call_weather(true, t(1_000)).unwrap();
        assert_eq!(race.weather_coming(), Some((true, ms(11_000))));
        laps(&mut race, 4_000, 2); // dry, then dry until 11 s
        assert_eq!(race.penalty(0), Duration::ZERO);
        assert!(race.wet() || race.weather_coming().is_some());
        laps(&mut race, 12_000, 1); // wet on slicks
        assert!(race.wet());
        assert_eq!(race.penalty(0), ms(1_000));
        assert_eq!(race.tire_tally(0).wrong_type_laps, 1);
        // A change in the rain puts rain tires on; the lap that brings the
        // car there is on worn tires and does not count.
        assert_eq!(
            race.record(0, t(16_000)),
            RacePass::Rejected(RaceRejection::WornTires)
        );
        assert_eq!(race.tire_tally(0).wrong_type_laps, 2);
        race.leave(0, t(22_000));
        assert_eq!(race.tires(0, t(22_000)).unwrap().tire_type, TireType::Rain);
        laps(&mut race, 26_000, 1);
        assert_eq!(race.penalty(0), ms(1_000));
        // Dry again: rain tires are wrong and wear twice as fast.
        race.call_weather(false, t(27_000)).unwrap();
        laps(&mut race, 38_000, 1);
        assert_eq!(race.penalty(0), ms(2_000));
        assert_eq!(race.tires(0, t(38_000)).unwrap().level, 100.0 - 30.0 - 60.0);
        let log: Vec<_> = race
            .weather_log()
            .iter()
            .map(|record| (record.at, record.event.kind))
            .collect();
        assert_eq!(
            log,
            [
                (
                    t(1_000),
                    WeatherChange::Warning {
                        rain: true,
                        at: ms(11_000)
                    }
                ),
                (t(11_000), WeatherChange::Changed { rain: true }),
                (
                    t(27_000),
                    WeatherChange::Warning {
                        rain: false,
                        at: ms(37_000)
                    }
                ),
                (t(37_000), WeatherChange::Changed { rain: false }),
            ]
        );
    }

    #[test]
    fn without_tire_wear_rain_still_asks_for_the_right_tires() {
        let mut rules = race(1, RaceMode::Laps(100), FinishRule::EachDriver).rules;
        rules.tires = Some(TireRules::without_wear(ms(5_000), ms(1_000)));
        rules.rain = Some(manual_rain());
        let mut race = Race::start(track(1), rules, START);
        race.call_weather(true, t(1_000)).unwrap();
        laps(&mut race, 4_000, 2); // dry
        laps(&mut race, 12_000, 1); // wet on slicks
        assert_eq!(race.penalty(0), ms(1_000));
        assert_eq!(race.tire_tally(0).wrong_type_laps, 1);
        // The car stops for rain tires; the lap that brings it there was
        // still on slicks.
        assert!(matches!(race.record(0, t(16_000)), RacePass::Lap(_)));
        race.leave(0, t(22_000));
        assert_eq!(race.tire_changes(0).len(), 1);
        let gauge = race.tires(0, t(22_000)).unwrap();
        assert_eq!((gauge.tire_type, gauge.level), (TireType::Rain, 100.0));
        laps(&mut race, 26_000, 1);
        assert_eq!(race.penalty(0), ms(2_000));
        assert_eq!(race.tire_tally(0).worn_laps, 0);
        // No levels to keep without wear or fuel.
        assert_eq!(race.levels(0), None);
    }

    /// A race with rain race control calls, 10 s after its warning, and
    /// tires without wear, changed in 5 s.
    fn typed_tire_race() -> Race {
        let mut rules = race(1, RaceMode::Laps(100), FinishRule::EachDriver).rules;
        rules.tires = Some(TireRules::without_wear(ms(5_000), ms(1_000)));
        rules.rain = Some(manual_rain());
        Race::start(track(1), rules, START)
    }

    /// The tire changes of lane 0: when, and to which type.
    fn changes(race: &Race) -> Vec<(Timestamp, TireType)> {
        race.tire_changes(0)
            .iter()
            .map(|change| (change.at, change.tire_type))
            .collect()
    }

    #[test]
    fn without_wear_a_stop_on_tires_that_suit_the_weather_changes_none() {
        let mut race = typed_tire_race();
        race.record(0, t(4_000));
        race.advance(t(7_000));
        assert_eq!(race.tires(0, t(7_000)).unwrap().changing, None);
        race.leave(0, t(20_000));
        assert_eq!(changes(&race), []);
        assert_eq!(race.tires(0, t(20_000)).unwrap().changes, 0);
    }

    #[test]
    fn without_wear_rain_beginning_in_a_stand_starts_the_change_time() {
        // Whether the race is looked at in between or only at the end.
        for looks in [vec![], vec![t(8_000), t(12_500), t(15_900), t(16_100)]] {
            let mut race = typed_tire_race();
            race.call_weather(true, t(1_000)).unwrap(); // rain at 11 s
            race.record(0, t(4_000));
            for at in looks {
                race.advance(at);
                assert_eq!(
                    race.tires(0, at).unwrap().changing,
                    at.since(t(11_000)).filter(|stood| *stood < ms(5_000))
                );
            }
            race.leave(0, t(30_000));
            assert_eq!(changes(&race), [(t(16_000), TireType::Rain)]);
            assert_eq!(race.tire_changes(0)[0].clock, ms(16_000));
        }
    }

    #[test]
    fn without_wear_a_stand_ending_before_the_change_time_since_the_rain_changes_none() {
        let mut race = typed_tire_race();
        race.call_weather(true, t(1_000)).unwrap(); // rain at 11 s
        race.record(0, t(4_000));
        race.leave(0, t(15_990));
        race.advance(t(30_000));
        assert_eq!(changes(&race), []);
    }

    #[test]
    fn without_wear_rain_ending_in_a_stand_settles_which_tires_are_needed() {
        let mut race = typed_tire_race();
        race.call_weather(true, t(1_000)).unwrap(); // rain at 11 s
        race.advance(t(12_000));
        race.call_weather(false, t(12_000)).unwrap(); // dry at 22 s
        // On slicks from 19 s: dry again before the change is done.
        race.record(0, t(19_000));
        race.leave(0, t(28_000));
        assert_eq!(changes(&race), []);
        // On rain tires as the rain ends: slicks from then on.
        race.call_weather(true, t(30_000)).unwrap(); // rain at 40 s
        race.record(0, t(41_000));
        race.leave(0, t(47_000));
        race.call_weather(false, t(50_000)).unwrap(); // dry at 60 s
        race.record(0, t(52_000));
        race.leave(0, t(70_000));
        assert_eq!(
            changes(&race),
            [(t(46_000), TireType::Rain), (t(65_000), TireType::Slick)]
        );
    }

    #[test]
    fn without_wear_rain_race_control_begins_at_once_starts_the_change_time() {
        let mut rules = typed_tire_race().rules;
        rules.rain.as_mut().unwrap().warning = Duration::ZERO;
        let mut race = Race::start(track(1), rules, START);
        race.record(0, t(4_000));
        race.call_weather(true, t(12_000)).unwrap();
        assert_eq!(changes(&race), []);
        race.advance(t(30_000));
        assert_eq!(changes(&race), [(t(17_000), TireType::Rain)]);
    }

    #[test]
    fn without_wear_a_pause_in_the_stand_starts_the_change_time_anew() {
        for clock in [RaceClockOnPause::Stops, RaceClockOnPause::Runs] {
            let mut rules = typed_tire_race().rules;
            rules.pause.race_clock = clock;
            let mut race = Race::start(track(1), rules, START);
            race.call_weather(true, t(1_000)).unwrap(); // rain at 11 s
            race.record(0, t(4_000));
            race.pause(t(9_000)).unwrap();
            race.advance(t(20_000));
            race.resume(t(20_000)).unwrap();
            race.advance(t(40_000));
            // Rain comes 2 s after the resume, or came during the pause.
            let due = match clock {
                RaceClockOnPause::Stops => 27_000,
                RaceClockOnPause::Runs => 25_000,
            };
            assert_eq!(changes(&race), [(t(due), TireType::Rain)]);
        }
    }

    #[test]
    fn without_wear_a_barred_stop_keeps_the_wrong_tires() {
        let mut race = typed_tire_race();
        race.call_weather(true, t(1_000)).unwrap(); // rain at 11 s
        race.bar_refuel(0, t(2_000));
        race.record(0, t(4_000));
        race.advance(t(13_000));
        assert_eq!(race.tires(0, t(13_000)).unwrap().changing, None);
        race.leave(0, t(30_000));
        assert_eq!(changes(&race), []);
        // Barred while it stands.
        let mut race = typed_tire_race();
        race.call_weather(true, t(1_000)).unwrap();
        race.record(0, t(4_000));
        race.bar_refuel(0, t(13_000));
        race.advance(t(30_000));
        assert_eq!(changes(&race), []);
    }

    #[test]
    fn with_wear_every_long_enough_stand_changes_the_tires() {
        let mut race = tire_race(WornTires::LapsDoNotCount, Some(manual_rain()));
        race.call_weather(true, t(1_000)).unwrap(); // rain at 11 s
        race.record(0, t(4_000));
        race.leave(0, t(10_000));
        // Rain in the stand: changed when the car stood long enough.
        race.record(0, t(10_000));
        race.leave(0, t(16_000));
        race.record(0, t(20_000));
        race.leave(0, t(26_000));
        assert_eq!(
            changes(&race),
            [
                (t(9_000), TireType::Slick),
                (t(15_000), TireType::Rain),
                (t(25_000), TireType::Rain)
            ]
        );
    }

    #[test]
    fn the_weather_follows_the_race_clock_through_pauses() {
        let mut rules = tire_race(WornTires::LapsDoNotCount, Some(manual_rain()))
            .rules
            .clone();
        rules.pause.race_clock = RaceClockOnPause::Stops;
        let mut race = Race::start(track(1), rules, START);
        race.call_weather(true, t(1_000)).unwrap();
        race.pause(t(5_000)).unwrap();
        race.advance(t(30_000));
        assert!(!race.wet());
        race.resume(t(30_000)).unwrap();
        race.advance(t(36_000));
        assert!(race.wet());
        // 6 s after the resume, on the race clock at 11 s.
        let started = race.weather_log()[1];
        assert_eq!((started.at, started.event.clock), (t(36_000), ms(11_000)));
    }

    #[test]
    fn tires_carry_their_level_to_a_race_started_with_them() {
        let rules = tire_race(WornTires::LapsDoNotCount, None).rules.clone();
        let mut race = Race::start_with(track(2), rules, START, &[], &[40.0]);
        assert_eq!(race.tires(0, t(0)).unwrap().level, 40.0);
        assert_eq!(race.tires(1, t(0)).unwrap().level, 100.0);
        assert_eq!(race.tires_left(0), None);
        race.end(t(1_000)).unwrap();
        assert_eq!(race.tires_left(0), Some(40.0));
    }

    /// A race of `lanes` lanes with 10 % of fuel and 10 % of tread a lap,
    /// by driving style as `style` says.
    fn style_race(lanes: usize, style: DrivingStyle) -> Race {
        let mut rules = race(lanes, RaceMode::Laps(100), FinishRule::EachDriver).rules;
        rules.fuel = Some(FuelRules {
            consumption_per_lap: 10.0,
            reminders: Vec::new(),
            ..FuelRules::default()
        });
        rules.tires = Some(TireRules {
            wear_per_lap: 10.0,
            reminders: Vec::new(),
            ..TireRules::default()
        });
        rules.driving_style = Some(style);
        Race::start(track(lanes), rules, START)
    }

    fn fuel_level(race: &Race, lane: usize) -> f64 {
        race.fuel(lane, t(0)).unwrap().level
    }

    fn tire_level(race: &Race, lane: usize) -> f64 {
        race.tires(lane, t(0)).unwrap().level
    }

    fn assert_close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    }

    /// Passes of `lane` after laps of the given times, from 0 on, each
    /// leaving the sensor at once.
    fn lap_times(race: &mut Race, lane: usize, from: u64, times: &[u64]) -> u64 {
        let mut at = from;
        for time in times {
            at += time;
            race.record(lane, t(at));
            race.leave(lane, t(at + 10));
        }
        at
    }

    #[test]
    fn without_driving_style_every_lap_uses_the_same() {
        let mut rules = style_race(1, DrivingStyle::default()).rules;
        rules.driving_style = None;
        let mut race = Race::start(track(1), rules, START);
        lap_times(&mut race, 0, 0, &[4_000, 4_000, 8_000]);
        assert_close(fuel_level(&race, 0), 70.0);
        assert_eq!(race.fuel(0, t(0)).unwrap().consumption, None);
    }

    #[test]
    fn by_driving_style_the_pace_against_the_own_best_sets_the_consumption() {
        let mut race = style_race(1, DrivingStyle::default());
        // The first lap has no reference: the normal amount.
        lap_times(&mut race, 0, 0, &[4_000]);
        assert_close(fuel_level(&race, 0), 90.0);
        // As fast as the best: 1.5 times.
        let at = lap_times(&mut race, 0, 4_000, &[4_000]);
        assert_close(fuel_level(&race, 0), 75.0);
        // 20 % slower: 0.7 times.
        let at = lap_times(&mut race, 0, at, &[4_800]);
        assert_close(fuel_level(&race, 0), 68.0);
        // 10 % slower: half way, 1.1 times.
        lap_times(&mut race, 0, at, &[4_400]);
        assert_close(fuel_level(&race, 0), 57.0);
        // The tires alike.
        assert_close(tire_level(&race, 0), 57.0);
        let gauge = race.fuel(0, t(0)).unwrap();
        let consumption = gauge.consumption.unwrap();
        assert_close(consumption.last_lap.amount, 11.0);
        assert_close(consumption.last_lap.factor, 1.1);
        // 57 % at (15 + 7 + 11) / 3 = 11 % a lap: 6 laps, the last on 2 %.
        assert_eq!(consumption.laps_left, 6);
    }

    #[test]
    fn fuel_and_tires_follow_the_driving_style_apart() {
        let style = DrivingStyle {
            fuel: false,
            ..DrivingStyle::default()
        };
        let mut race = style_race(1, style);
        lap_times(&mut race, 0, 0, &[4_000, 4_000]);
        assert_close(fuel_level(&race, 0), 80.0);
        assert_eq!(race.fuel(0, t(0)).unwrap().consumption, None);
        assert_close(tire_level(&race, 0), 75.0);
        assert!(race.tires(0, t(0)).unwrap().consumption.is_some());
    }

    #[test]
    fn the_fastest_lap_of_all_can_be_the_reference() {
        let style = DrivingStyle {
            reference: StyleReference::FastestOfAll,
            ..DrivingStyle::default()
        };
        let mut race = style_race(2, style);
        // Nobody has a lap yet: the normal amount.
        lap_times(&mut race, 0, 0, &[4_000]);
        assert_close(fuel_level(&race, 0), 90.0);
        // The first lap of lane 2 is measured against lane 1's.
        lap_times(&mut race, 1, 0, &[4_800]);
        assert_close(fuel_level(&race, 1), 93.0);
    }

    #[test]
    fn a_lap_with_a_pause_uses_the_normal_amount_and_sets_no_reference() {
        let mut race = style_race(1, DrivingStyle::default());
        let at = lap_times(&mut race, 0, 0, &[4_000]);
        race.pause(t(at + 1_000)).unwrap();
        race.resume(t(at + 3_000)).unwrap();
        // 6 s with the pause: neither 0.7 times nor a new reference.
        let at = lap_times(&mut race, 0, at, &[6_000]);
        assert_close(fuel_level(&race, 0), 80.0);
        let consumption = race.fuel(0, t(0)).unwrap().consumption.unwrap();
        assert_close(consumption.last_lap.factor, 1.0);
        lap_times(&mut race, 0, at, &[4_000]);
        assert_close(fuel_level(&race, 0), 65.0);
    }

    #[test]
    fn a_lap_with_a_pit_stop_uses_the_normal_amount() {
        let mut race = style_race(1, DrivingStyle::default());
        let at = lap_times(&mut race, 0, 0, &[4_000]);
        // The car stands at start/finish for half a second: no pit stop.
        let at = at + 4_000;
        race.record(0, t(at));
        race.leave(0, t(at + 500));
        assert_close(fuel_level(&race, 0), 75.0);
        let at = lap_times(&mut race, 0, at, &[4_800]);
        assert_close(fuel_level(&race, 0), 68.0);
        // Now it stands for a pit stop (1 s), shorter than the delay of 2 s.
        let at = at + 4_000;
        race.record(0, t(at));
        race.leave(0, t(at + 1_500));
        assert_close(fuel_level(&race, 0), 53.0);
        // The lap after it, slow from the stop, uses the normal amount.
        lap_times(&mut race, 0, at, &[6_000]);
        assert_close(fuel_level(&race, 0), 43.0);
    }

    #[test]
    fn a_lap_that_does_not_count_uses_the_normal_amount() {
        let mut rules = style_race(1, DrivingStyle::default()).rules;
        rules.tires = Some(TireRules {
            wear_per_lap: 10.0,
            reminders: Vec::new(),
            worn: WornTires::LapsDoNotCount,
            ..TireRules::default()
        });
        let mut race = Race::start_with(track(1), rules, START, &[], &[30.0]);
        lap_times(&mut race, 0, 0, &[4_000, 4_000]);
        // The laps on 30 % and 20 % count, leaving 5 % after the second
        // (1.5 times); the next ones do not count and use the normal
        // amount.
        let passes = (0..2)
            .map(|lap| {
                let at = 12_000 + lap * 5_000;
                let pass = race.record(0, t(at));
                race.leave(0, t(at + 10));
                pass
            })
            .collect::<Vec<_>>();
        assert_eq!(
            passes,
            [
                RacePass::Rejected(RaceRejection::WornTires),
                RacePass::Rejected(RaceRejection::WornTires)
            ]
        );
        assert_close(fuel_level(&race, 0), 55.0);
    }

    fn staggered(lanes: usize, laps: usize, gaps: &[u64]) -> Race {
        let mut race = race(lanes, RaceMode::Laps(laps), FinishRule::EachDriver);
        race.stagger(&gaps.iter().map(|&gap| ms(gap)).collect::<Vec<_>>());
        race
    }

    #[test]
    fn without_a_stagger_every_lane_is_green_at_the_start() {
        let race = race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(race.green_at(1), Some(START));
        assert_eq!(race.green_in(1, t(0)), Duration::ZERO);
        assert_eq!(race.start_gap(1), Duration::ZERO);
        assert_eq!(race.green_at(2), None, "no such lane");
    }

    #[test]
    fn passes_before_a_lanes_green_are_not_counted() {
        let mut race = staggered(2, 10, &[0, 3_000]);
        assert_eq!(race.start_gap(1), ms(3_000));
        assert_eq!(
            race.record(1, t(2_000)),
            RacePass::Rejected(RaceRejection::BeforeGreen)
        );
        assert_eq!(race.record(0, t(4_000)), RacePass::Lap(ms(4_000)));
        // Reported late, from before the green.
        assert_eq!(
            race.record(1, t(2_900)),
            RacePass::Rejected(RaceRejection::BeforeGreen)
        );
        assert_eq!(race.record(1, t(7_000)), RacePass::Lap(ms(4_000)));
        assert_eq!(race.laps(1), [ms(4_000)]);
    }

    #[test]
    fn lap_one_is_timed_from_the_lanes_own_green() {
        let mut track = track(2);
        track.first_pass = FirstPass::StartsTiming;
        let rules = race(2, RaceMode::Laps(10), FinishRule::EachDriver).rules;
        let mut race = Race::start(track, rules, START);
        race.stagger(&[ms(0), ms(3_000)]);
        assert_eq!(
            race.record(1, t(2_900)),
            RacePass::Rejected(RaceRejection::BeforeGreen)
        );
        assert_eq!(race.record(1, t(3_100)), RacePass::Started);
        assert_eq!(race.record(1, t(7_100)), RacePass::Lap(ms(4_000)));
    }

    #[test]
    fn green_comes_after_the_gap_in_running_time() {
        let race = staggered(3, 10, &[0, 3_000, 1_500]);
        assert_eq!(race.green_at(0), Some(t(0)));
        assert_eq!(race.green_at(1), Some(t(3_000)));
        assert_eq!(race.green_at(2), Some(t(1_500)));
        assert_eq!(race.green_in(1, t(1_000)), ms(2_000));
        assert_eq!(race.green_in(1, t(5_000)), Duration::ZERO);
        assert_eq!(race.green_in(3, t(0)), Duration::ZERO, "no such lane");
    }

    #[test]
    fn a_pause_holds_the_greens_still_to_come() {
        let mut race = race_with(2, RaceMode::Laps(10), CONTINUE);
        race.stagger(&[ms(0), ms(5_000)]);
        race.pause(t(2_000)).unwrap();
        assert_eq!(race.green_in(1, t(4_000)), ms(3_000));
        assert_eq!(race.green_at(1), None, "not known during the pause");
        race.resume(t(6_000)).unwrap();
        assert_eq!(race.green_at(1), Some(t(9_000)));
        assert_eq!(race.green_in(1, t(7_000)), ms(2_000));
        assert_eq!(
            race.record(1, t(8_500)),
            RacePass::Rejected(RaceRejection::BeforeGreen)
        );
        assert_eq!(race.record(1, t(13_000)), RacePass::Lap(ms(4_000)));
    }

    #[test]
    fn a_green_before_a_pause_stays_where_it_was() {
        let mut race = race_with(2, RaceMode::Laps(10), CONTINUE);
        race.stagger(&[ms(0), ms(1_000)]);
        race.pause(t(2_000)).unwrap();
        race.resume(t(3_000)).unwrap();
        assert_eq!(race.green_at(1), Some(t(1_000)));
        // The running lap went on through the pause.
        assert_eq!(race.record(1, t(5_000)), RacePass::Lap(ms(4_000)));
    }

    #[test]
    fn a_restarted_lap_after_a_pause_also_restarts_on_a_staggered_lane() {
        let restart = PauseRules {
            running_lap: RunningLapOnPause::Restart,
            race_clock: RaceClockOnPause::Runs,
        };
        let mut race = race_with(2, RaceMode::Laps(10), restart);
        race.stagger(&[ms(0), ms(1_000)]);
        race.pause(t(2_000)).unwrap();
        race.resume(t(3_000)).unwrap();
        assert_eq!(race.record(1, t(3_500)), RacePass::Started);
        assert_eq!(race.record(1, t(7_500)), RacePass::Lap(ms(4_000)));
    }

    #[test]
    fn the_finish_on_the_race_clock_places_a_staggered_race() {
        let mut race = staggered(3, 2, &[0, 2_000, 1_000]);
        lap_times(&mut race, 0, 0, &[4_000, 4_000]); // across at 8 s
        lap_times(&mut race, 1, 2_000, &[3_500, 3_500]); // at 9 s
        lap_times(&mut race, 2, 1_000, &[3_000, 3_400]); // at 7.4 s
        assert!(race.is_over());
        assert_eq!(order(&race), [2, 0, 1]);
        assert_eq!(race.total_time(1), Some(ms(9_000)));
        let slowest = standing(&race, 1);
        assert_eq!(slowest.best_lap, Some(ms(3_500)));
        assert_eq!(slowest.gap, Some(Gap::Time(ms(1_600))));
        assert_eq!(race.laps(2), [ms(3_000), ms(3_400)]);
    }

    #[test]
    fn the_lap_under_way_runs_from_the_last_counted_pass() {
        let mut race = race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        // Lap 1 is timed from the start where the grid stands past the line.
        assert_eq!(race.lap_under_way(0, t(1_000)), Some(ms(1_000)));
        race.record(0, t(4_000));
        assert_eq!(race.lap_under_way(0, t(5_500)), Some(ms(1_500)));
        // A pass too soon times nothing new.
        race.record(0, t(4_500));
        assert_eq!(race.lap_under_way(0, t(5_500)), Some(ms(1_500)));
        assert_eq!(race.lap_under_way(1, t(5_500)), Some(ms(5_500)));
        assert_eq!(race.lap_under_way(2, t(5_500)), None, "no such lane");
    }

    #[test]
    fn before_the_lap_under_way_is_timed_there_is_none() {
        let mut track = track(1);
        track.first_pass = FirstPass::StartsTiming;
        let rules = race(1, RaceMode::Laps(10), FinishRule::EachDriver).rules;
        let mut race = Race::start(track, rules, START);
        assert_eq!(race.lap_under_way(0, t(200)), None);
        race.record(0, t(300));
        assert_eq!(race.lap_under_way(0, t(1_300)), Some(ms(1_000)));
    }

    #[test]
    fn a_lap_kept_through_a_pause_runs_on_with_the_pause_in_it() {
        let mut race = race_with(1, RaceMode::Laps(10), CONTINUE);
        race.record(0, t(1_600));
        race.pause(t(2_000)).unwrap();
        assert_eq!(race.lap_under_way(0, t(3_000)), None, "paused");
        race.resume(t(4_000)).unwrap();
        assert_eq!(race.lap_under_way(0, t(5_000)), Some(ms(3_400)));
        assert_eq!(race.record(0, t(6_000)), RacePass::Lap(ms(4_400)));
    }

    #[test]
    fn a_lap_dropped_in_a_pause_is_under_way_again_from_the_next_pass() {
        let restart = PauseRules {
            running_lap: RunningLapOnPause::Restart,
            race_clock: RaceClockOnPause::Runs,
        };
        let mut race = race_with(1, RaceMode::Laps(10), restart);
        race.record(0, t(1_600));
        race.pause(t(2_000)).unwrap();
        race.resume(t(4_000)).unwrap();
        assert_eq!(race.lap_under_way(0, t(4_200)), None);
        assert_eq!(race.record(0, t(4_500)), RacePass::Started);
        assert_eq!(race.lap_under_way(0, t(5_000)), Some(ms(500)));
    }

    #[test]
    fn drivers_done_or_out_have_no_lap_under_way() {
        let mut race = race(4, RaceMode::Laps(1), FinishRule::EachDriver);
        race.leave_out(3);
        assert!(matches!(race.record(0, t(4_000)), RacePass::Finished(_)));
        race.penalize(1, Penalty::Disqualified, t(4_100)).unwrap();
        assert_eq!(race.lap_under_way(0, t(5_000)), None, "finished");
        assert_eq!(race.lap_under_way(1, t(5_000)), None, "disqualified");
        assert_eq!(race.lap_under_way(2, t(5_000)), Some(ms(5_000)));
        assert_eq!(race.lap_under_way(3, t(5_000)), None, "nobody drives");
        race.end(t(6_000)).unwrap();
        assert_eq!(race.lap_under_way(2, t(6_500)), None, "over");
    }

    #[test]
    fn a_staggered_lane_has_its_lap_under_way_from_its_green() {
        let race = staggered(2, 10, &[0, 3_000]);
        assert_eq!(race.lap_under_way(1, t(2_000)), None, "before its green");
        assert_eq!(race.lap_under_way(1, t(4_000)), Some(ms(1_000)));
        let mut track = track(2);
        track.first_pass = FirstPass::StartsTiming;
        let rules = race.rules.clone();
        let mut race = Race::start(track, rules, START);
        race.stagger(&[ms(0), ms(3_000)]);
        assert_eq!(race.lap_under_way(1, t(4_000)), None);
        race.record(1, t(4_000));
        assert_eq!(race.lap_under_way(1, t(4_500)), Some(ms(500)));
    }

    #[test]
    fn once_the_time_ran_out_for_the_metre_lap_no_lap_is_under_way() {
        let mut race = metre_race(1, FinishRule::EachDriver, RaceClockOnPause::Runs);
        race.record(0, t(58_000));
        assert_eq!(race.lap_under_way(0, t(59_000)), Some(ms(1_000)));
        assert_eq!(race.lap_under_way(0, t(60_100)), None);
        race.advance(t(60_100));
        assert_eq!(race.lap_under_way(0, t(61_000)), None);
    }
}
