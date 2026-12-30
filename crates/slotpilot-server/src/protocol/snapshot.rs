//! The snapshot of the race ([`Snapshot`]) and the state of the session
//! it shows: what runs, practice, qualifying, a run offered for recovery,
//! the race evening.

use super::*;

/// Everything a race view needs to show the race.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Snapshot {
    /// What runs, or is chosen for the next start.
    pub kind: SessionKind,
    pub state: RaceStatus,
    /// The track profile of the race, or chosen for the next one.
    pub track: TrackDto,
    /// The race profile chosen for races. A mini race has none: `mode`,
    /// `fuel` and the rest then come from the status's `mini`.
    pub race_profile: ProfileRef,
    pub mode: Mode,
    /// Whether races and practice under the race profile use fuel.
    pub fuel: bool,
    /// The tank levels (percent) at which drivers are reminded to refuel;
    /// empty without fuel.
    pub fuel_reminders: Vec<u8>,
    /// The tire rules, if races and practice under the race profile wear
    /// tires; missing without, and on a track without a refuel point.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub tires: Option<TireRulesDto>,
    /// The weather, if races and practice under the race profile have
    /// rain; missing without, and on a track without a refuel point.
    /// Dry before the start and in qualifying.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub weather: Option<WeatherDto>,
    /// The race is a knock-out race (or the heat under way the knock-out
    /// final of a race in heats), and where it stands: in setup as it will
    /// begin, once over as it ended. Missing in any other run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub knockout: Option<KnockoutDto>,
    /// Race time in milliseconds.
    pub elapsed_ms: u64,
    /// Whether the race clock (`elapsed_ms`) runs now, so that a program
    /// may count on between two snapshots: while a run is under way, in a
    /// pause only if the race profile lets the race clock go on. It stands
    /// before the start (also while the start lights count down), between
    /// runs, while the metre laps are awaited and once the run is over. In
    /// a replay as at that moment of the run, also while the replay itself
    /// is paused.
    pub race_clock_running: bool,
    /// The track record: the fastest lap saved on the track profile, in ms,
    /// or a faster one of the run (the heat) shown. Missing without a lap
    /// saved, and in a replay.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub track_record_ms: Option<u64>,
    /// Leader first. Before the start, every lane in lane order.
    pub standings: Vec<StandingDto>,
    pub practice: PracticeDto,
    pub qualifying: QualifyingDto,
    /// The race in heats, if the race profile drives one; `None` for one
    /// driver per lane. While a heat runs, `track.lanes` and `standings`
    /// show that heat; between heats, the last heat driven, until the start
    /// lights count down to the next one (`shown_heat`).
    #[schema(required = true)]
    pub meeting: Option<MeetingDto>,
    /// The start lights, if the race profile has them and they show
    /// anything: red while they count down to a start or resume, green
    /// for a few seconds after the start, yellow during a pause.
    #[schema(required = true)]
    pub start_lights: Option<StartLightsDto>,
    /// Whether the track power should be on: in setup and between runs,
    /// so cars can drive to the grid, while a run runs and, unless the race
    /// profile says otherwise, while the start lights count down; off
    /// during a pause, after the end and while an interrupted run is
    /// offered.
    pub track_power: bool,
    /// Lanes without power while the rest of the track has it: for a while
    /// after a driver change, in a pursuit race until their own green and,
    /// if the race profile says so, once their driver has finished.
    pub power_cut: Vec<usize>,
    /// In setup, the next start is a pursuit race in which no driver has a
    /// best lap from the last qualifying: everyone starts together, which
    /// race control is told. Missing when false.
    #[serde(skip_serializing_if = "is_false")]
    #[schema(required = false)]
    pub pursuit_without_qualifying: bool,
    /// In setup, when the next start is a pursuit race: the start gap each
    /// lane with a driver would get if it started now, in lane order,
    /// worked out exactly as the start works them out. Missing in any
    /// other case.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub pursuit_preview: Vec<PursuitGapDto>,
    /// Before a race (in setup) or the next heat of a race in heats, on a
    /// track with ready buttons: which lanes are ready to start. Missing
    /// at any other time, also while the start lights count down, and
    /// when no lane with a driver has a ready button.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub ready: Option<ReadyDto>,
    /// In setup, who of the field (the status's `field`) keeps the next
    /// start from beginning, as they have no lane and would be left out: a
    /// start is refused with `drivers_without_lane`. Only for a race
    /// without heats and a mini race: practice starts without those who
    /// wait, in qualifying they take turns, and a race in heats seats
    /// everyone. Missing when nobody does.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub drivers_without_lane: Vec<EntrantDto>,
    /// In a race of one run ending with the metre lap, while it is under
    /// way: the track lanes that would have no metre lap should it end now,
    /// for `end` with their `metre_laps`. With drivers on some lanes only
    /// those, else every lane. In a race in heats the meeting's
    /// `open_metre_laps` says it instead. Missing if there is none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub open_metre_lap_lanes: Vec<usize>,
    /// The chaos switches that are on, by lane (`null`: one without a
    /// lane): nothing starts or resumes until they are off.
    pub chaos_switches: Vec<Option<usize>>,
    /// Track lanes whose start/finish sensor seems to bounce, for race
    /// control: more passes were rejected as too soon within a few laps
    /// than the track profile allows; a lane stays listed until as many
    /// laps passed without one. Empty in setup and when the race profile
    /// turns the notice off.
    pub sensor_bounce: Vec<usize>,
    /// The penalties of the run under way or just over (in a race in
    /// heats, of every heat driven so far), in order.
    pub penalties: Vec<PenaltyEntryDto>,
    /// The corrections of the run under way or just over (in a race in
    /// heats, of every heat driven so far), in order.
    pub corrections: Vec<CorrectionEntryDto>,
    /// The final classification for the race views' winner screen, once a
    /// race, a mini race, a qualifying or a race in heats (its overall
    /// result) is over; `None` otherwise, and after practice.
    #[schema(required = true)]
    pub podium: Option<PodiumDto>,
    /// Between the heats of a race in heats, the classification of the heat
    /// just driven (`meeting.shown_heat`) for the race views' finish
    /// screen, on its track lanes: never the final result, which is
    /// `podium`. `None` from the moment the start lights count down to the
    /// next heat, or it starts, also if that was called off; `None` after
    /// the last heat and outside a race in heats. Likewise between the runs
    /// of a qualifying whose drivers take turns (`qualifying.plan`), of the
    /// run just driven.
    #[schema(required = true)]
    pub heat_podium: Option<PodiumDto>,
    /// The series and round the race evening shown in `evening` is, as
    /// short as programs read it before evenings knew their series; the
    /// same as `evening.series`. Left out without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub series_choice: Option<SeriesChoice>,
    /// The name race control gave the next run in setup (`name_next_run`):
    /// a start without a name of its own names the run it begins with it.
    /// Kept for a restart, emptied by `back_to_setup`. Left out without
    /// one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub next_run_name: Option<String>,
    /// The race evening under way, or the one closed last until another run
    /// or evening begins (`status`: `done`), so that it can be opened
    /// again: its plan and where it stands, for race control and the race
    /// views between sections. Left out without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub evening: Option<EveningDto>,
}

/// Who is ready to start the race or the next heat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Ready)]
pub struct ReadyDto {
    /// The track lanes that must be ready, in lane order: those with a
    /// driver (all, for a race without any) that have a ready button.
    pub lanes: Vec<usize>,
    /// Those of `lanes` that are ready; the others wait.
    pub ready: Vec<usize>,
    /// The race profile lets the start buttons start only once every lane
    /// of `lanes` is ready; race control may start all the same.
    pub required: bool,
}

/// The race evening under way or just closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = SnapshotEvening)]
pub struct EveningDto {
    pub id: i64,
    /// What it is called: its own name, else its series and its number in it.
    pub name: String,
    /// `under_way`, or `done` once closed.
    pub status: slotpilot_store::EveningStatus,
    /// Something else was set up since it closed, so that displays do not
    /// show it any more; left out while not.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    pub set_aside: bool,
    /// The day planned, else the one it began, `YYYY-MM-DD`.
    #[schema(required = true)]
    pub date: Option<String>,
    /// The id of its track profile: the one it began on. The run set up or
    /// under way is on another once race control chose one (`track`).
    #[schema(required = true)]
    pub track: Option<String>,
    /// The series and round it is; left out for an evening of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub series: Option<EveningSeriesDto>,
    /// What race control has to know, as its results would not count as
    /// planned; left out without any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub problems: Vec<EveningProblem>,
    pub sections: Vec<EveningSectionDto>,
    /// The section to drive next, counting from 0; `null` once every
    /// section is done or skipped.
    #[schema(required = true)]
    pub current: Option<usize>,
    /// The section whose run is under way, if any; none once its result
    /// is saved.
    #[schema(required = true)]
    pub running: Option<usize>,
}

/// The round of a series a race evening is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = SnapshotEveningSeries)]
pub struct EveningSeriesDto {
    /// The series' id.
    pub series: i64,
    pub name: String,
    pub kind: slotpilot_store::SeriesKind,
    /// The round's id.
    pub round: i64,
    /// Counting from 1, by date.
    pub round_number: usize,
}

/// Why a race evening may not count as planned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EveningProblem {
    /// The race profile of the section next does not exist any more: the
    /// one chosen before stays chosen.
    UnknownRaceProfile,
    /// Teams drive in a series of drivers, or somebody without a saved
    /// team in one of teams: the race does not count for the series.
    WrongEntrants,
    /// The series is closed: the race does not count for it until it is
    /// opened again.
    SeriesClosed,
    /// The race was not assigned to the series for another reason, which
    /// the log has.
    NotAssigned,
}

/// A section of the race evening under way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = SnapshotEveningSection)]
pub struct EveningSectionDto {
    pub kind: slotpilot_store::SectionKind,
    /// The race profile's id.
    pub race_profile: String,
    /// The race profile's name when the evening began.
    pub profile_name: String,
    pub status: slotpilot_store::SectionStatus,
}

/// A series and one of its rounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SeriesChoice {
    /// The series' id.
    pub series: i64,
    /// The round's id; `null`: the first round without a race, or a new
    /// one if every round has one.
    #[serde(default)]
    #[schema(required = true)]
    pub round: Option<i64>,
}

/// A run interrupted by a crash, as race control is asked about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Recovery)]
pub struct RecoveryDto {
    pub kind: SessionKind,
    pub track: String,
    pub race_profile: String,
    /// When the run began, in UTC.
    pub started_at: String,
    /// How far the run got, in milliseconds of race time.
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RaceStatus {
    /// No race yet: waiting for the start.
    Setup,
    Running,
    Paused,
    /// Qualifying one at a time, or a race in heats: waiting for race
    /// control to start the next run or heat.
    BetweenRuns,
    /// The time of a race (or heat) ending with the metre lap ran out: the
    /// track power is off, passes count no more once the cars have rolled
    /// out (3 s), and race control enters
    /// how far each car got on its last lap (`enter_metre_laps`) before the
    /// race or heat is over. The standings are provisional meanwhile.
    MetreLaps,
    Over,
}

/// What runs: practice, qualifying, a race, or a mini race (a race set
/// up without a race profile).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    Practice,
    Qualifying,
    Race,
    Mini,
}

/// How practice runs, from the race profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Practice)]
pub struct PracticeDto {
    pub ranking: RankingDto,
    /// `None`: open-ended, race control ends it.
    #[schema(required = true)]
    pub time_limit_ms: Option<u64>,
    /// Where everyone who drove in the practice under way stands, best
    /// first, also those without a lane now, once race control changed the
    /// driver of a lane; empty until then, as the snapshot's `standings`
    /// say it all. Those have a row for each lane, with the laps of who
    /// drives there now in all their stints.
    pub standings: Vec<PracticeStandingDto>,
}

/// Where a driver or a team stands in a practice whose drivers changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PracticeStanding)]
pub struct PracticeStandingDto {
    /// `None` for laps driven on a lane nobody had.
    #[schema(required = true)]
    pub driver: Option<DriverRef>,
    /// The car they drive, or drove last.
    #[schema(required = true)]
    pub car: Option<CarRef>,
    #[schema(required = true)]
    pub team: Option<TeamRef>,
    /// The lane they drive on now (counting from 0); `None`: they wait, or
    /// left the field.
    #[schema(required = true)]
    pub on_lane: Option<usize>,
    /// In all their stints, on whatever lanes.
    pub laps: usize,
    #[schema(required = true)]
    pub last_lap_ms: Option<u64>,
    #[schema(required = true)]
    pub best_lap_ms: Option<u64>,
    /// The lane of the best lap; without one the lane they drove on last.
    pub lane: usize,
    /// They completed their last lap after the time limit.
    pub finished: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PracticeRanking)]
pub enum RankingDto {
    BestLap,
    Laps,
}

/// How qualifying runs, from the race profile, and who drives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Qualifying)]
pub struct QualifyingDto {
    /// How long each participant drives.
    pub length: Mode,
    /// One at a time: the lane everybody drives on; `None` when everyone
    /// drives at once.
    #[schema(required = true)]
    pub lane: Option<usize>,
    /// The participants of the current run, or of the next one between
    /// runs, by the lane whose driver they are. Empty outside qualifying.
    /// With a `plan` the lanes they drive on, and empty while the lanes
    /// still show the run before.
    pub run: Vec<usize>,
    /// Who drives when, if the drivers take turns: with more drivers than
    /// lanes, or when everyone drives on every lane. The track lanes and
    /// `standings` are then those of one run, as of one heat of a race in
    /// heats. Missing while everyone drives once and has a lane.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub plan: Option<QualifyingPlanDto>,
}

/// A qualifying whose drivers take turns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = QualifyingPlan)]
pub struct QualifyingPlanDto {
    /// Everyone who qualifies, in the order drawn or set by hand
    /// (`draw_qualifying_order`, `set_qualifying_order`), from which the
    /// runs follow.
    pub entrants: Vec<EntrantDto>,
    /// The runs in driving order: the groups, or one driver each when they
    /// go one after another.
    pub runs: Vec<QualifyingRunDto>,
    /// The run under way, else the next (from 0); `None` in setup and once
    /// the qualifying is over.
    #[schema(required = true)]
    pub current_run: Option<usize>,
    /// The run the track lanes and `standings` show (from 0): the current
    /// one once its start lights counted down, before that the one driven
    /// last. `None` in setup, where the lanes show the first.
    #[schema(required = true)]
    pub shown_run: Option<usize>,
    /// Where everyone stands over all runs, best lap first; empty in
    /// setup.
    pub standings: Vec<QualifyingStandingDto>,
}

/// One run of a qualifying whose drivers take turns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = QualifyingRun)]
pub struct QualifyingRunDto {
    /// Who drives on which lane; lanes left empty have no seat.
    pub seats: Vec<QualifyingSeatDto>,
    /// Whether the run has been driven.
    pub driven: bool,
}

/// Who drives on a lane in a run of a qualifying.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = QualifyingSeat)]
pub struct QualifyingSeatDto {
    pub lane: usize,
    /// The driver's id, as in `entrants`.
    pub driver: i64,
}

/// Where a driver stands in a qualifying whose drivers take turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = QualifyingStanding)]
pub struct QualifyingStandingDto {
    /// The driver's id, as in `entrants`.
    pub driver: i64,
    /// In all their runs.
    pub laps: usize,
    #[schema(required = true)]
    pub best_lap_ms: Option<u64>,
    /// The lane of the best lap; `None` without one.
    #[schema(required = true)]
    pub lane: Option<usize>,
    /// The driver has driven every run of theirs to its end.
    pub finished: bool,
    /// Best laps struck by penalties.
    pub laps_deducted: usize,
    pub disqualified: bool,
}
