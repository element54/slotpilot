//! The race session: holds the profiles and what runs (practice,
//! qualifying, a race, or a race in heats), applies race control commands
//! and track events, and describes it all for the browsers.
//!
//! This file holds the types and the few methods everything needs; the
//! other methods of [`Session`] live in the submodules by topic.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use slotpilot_cc::{Controller, Lanes, Lights, TrackEvent};

use crate::connector::LinkStatus;
use crate::devices::{DeviceGroup, DeviceId};
use slotpilot_core::pursuit;
use slotpilot_core::start_lights::{GREEN_FOR, Lamps, LightType, Phase, StartSequence};
use slotpilot_core::time::saturating_millis;
use slotpilot_core::{
    Announcement, Announcer, BounceWatch, Consumption, Correction, CorrectionId, CorrectionRecord,
    Drive, DuelSide, FuelGauge, Gap, HEAT_PLAN_VERSION, KnockoutDue, KnockoutInterval,
    MAX_LAP_ADJUSTMENT, MAX_PENALTY_LAPS, MAX_PENALTY_NAME_CHARS, Meeting, MeetingFormat,
    MeetingPass, MeetingRejection, MeetingStanding, MeetingState, ParticipantId, Penalty,
    PenaltyId, PenaltyRecord, PenaltyStatus, Practice, PracticeAnnouncer, PracticeEnd,
    PracticeRanking, Qualifying, QualifyingAnnouncement, QualifyingAnnouncer, QualifyingLength,
    QualifyingPass, QualifyingRejection, QualifyingState, Race, RaceMode, RacePass, RaceRejection,
    RaceRules, RaceState, RainRules, Ranking, Rejection, Round, Seat, Standing, StartMode,
    StopAndGoDue, Thirst, Timestamp, TireGauge, TireRules, TireType,
};
use slotpilot_store::lap_log::{DriveState, LapNotes};
use slotpilot_store::{
    ButtonKind, ChangePlan, ChangeProcedure, CommandAction, CommandButton, CommandGiver,
    CommandPenalty, CommandRun, DriverChangeSettings, FalseStart, LaneRefuel, LengthOf, Lengths,
    LoggedCommand, MiniRace, OnFailure, PassStatus, PenaltySource, PitExcess, QualifyingStyle,
    RaceProfile, RaceResult, RefuelPlace, ResultCorrection, ResultCorrectionKind, ResultDevice,
    ResultDriver, ResultEventKind, ResultKind, ResultLength, ResultPenalty, ResultPenaltyKind,
    ResultPenaltyStatus, ResultProfile, RuleBreach, RunLength, StartRefusal, TrackProfile,
    checked_run_name, rain_grid_of,
};

use crate::protocol::{
    AnnouncementDto, BracketDto, CarRef, ChangeRuleDto, ConsistencyDto, ConsumptionDto,
    ControlUnitRunDto, CorrectionDto, CorrectionEntryDto, DriverMetreLapDto, DriverRef, DuelDto,
    DuelSideDto, EntrantDto, EntrantInput, FieldEntryDto, FuelDto, FuelSourceDto, GapDto, HeatDto,
    KnockedOutDto, KnockoutDto, LaneDto, LaneEntry, LapClockDto, MeetingDto, MeetingStandingDto,
    Mode, NamedPenaltyDto, NextChangeDto, OpenMetreLapDto, PenaltyDto, PenaltyEntryDto,
    PenaltyRulesDto, PlaceDto, PodiumDto, PodiumRanking, PracticeDto, ProfileLists, ProfileRef,
    PursuitGapDto, QualifyingDto, QualifyingPlanDto, QualifyingRunDto, QualifyingSeatDto,
    QualifyingStandingDto, RECENT_LAPS, RaceStatus, RankingDto, RecordBeatenDto, RecoveryDto,
    RefuelDto, RoundDto, RoundStandingsDto, SeatDto, SeatMetreLap, SeriesChoice, SessionKind,
    SetupLengthDto, Snapshot, SpeechDto, StandingDto, StartLightsDto, StartOrder, Status,
    StopAndGoDto, StopAndGoRulesDto, TeamRef, ThirstDto, TireRulesDto, TiresDto, TrackDto,
    WeatherComingDto, WeatherDto,
};
use serde::{Deserialize, Serialize};

use crate::bytes::{hex, random_bytes};
use crate::command_log::{self, Acting, Concern};
use crate::crews::{self, Crews, DriverChange, Notice};
use crate::journal::{
    ControlUnitRun, JournalChange, JournalEntry, OLDEST_RULES_VERSION, RULES_VERSION,
};
use crate::lap_timing::{self, LapTiming, Measured};
use crate::pit_stops::PitStops;
use crate::podium;
use crate::qualifiers::{Place, Qualifiers};
use crate::reaction_times::{Reaction, ReactionTimes};
use crate::results::{self, PracticeStint, RunInfo};
use crate::run_log::{Moment, RunLog};

mod announce;
mod changes;
mod commands;
pub use commands::ButtonPress;
mod control_unit;
mod devices;
mod dto;
mod events;
mod field;
mod free_driving;
mod heats;
mod lap_notes;
mod metre_laps;
mod penalties;
mod pits;
mod power;
mod practice_lanes;
mod qualifying;
mod race_day;
mod ready;
mod recovery;
mod result;
mod run;
mod setup;
mod snapshot;
mod start;

use self::dto::*;
use self::field::Field;
use self::free_driving::FreeDriving;
use self::heats::*;
pub use self::lap_notes::UnsavedLaps;
use self::lap_notes::{LapNoter, Passed, thrown_away};
pub(crate) use self::lap_notes::{heat_index, lane_lengths_mm};
use self::qualifying::*;
pub use self::race_day::DaySetup;
use self::result::*;

/// A race control command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    /// Start the chosen kind; in qualifying between runs, the next run; in
    /// a race in heats between heats, the next heat.
    Start,
    Pause,
    Resume,
    /// End with a result.
    End,
    /// End the current qualifying run or heat early.
    EndRun,
    /// Drop the heat under way without a result; it is driven again next.
    DiscardHeat,
    /// Throw the race away without a result and go back to setup.
    Discard,
    /// Begin the same race from scratch.
    Restart,
    /// Leave a race that is over and go back to setup for the next one.
    BackToSetup,
    /// Call rain (`rain`) or dry weather in practice, a race or a heat.
    Weather {
        rain: bool,
    },
}

/// A change to the saved results that the session asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum ResultChange {
    /// A run, or a heat of it, is over: save its result as part of `run`.
    Save {
        run: String,
        result: Box<RaceResult>,
        /// What the lap log needs of its laps beside the result; `None` if
        /// they do not go there: the overall result of a race in heats and
        /// a run on the simulator.
        laps: Option<Box<LapNotes>>,
    },
    /// Race control threw the run away or restarted it: delete everything
    /// saved of it.
    Forget {
        run: String,
        /// What becomes of its laps.
        state: DriveState,
        /// What was driven and is not saved, if its laps go into the lap
        /// log.
        unsaved: Option<UnsavedLaps>,
    },
    /// Race control threw a heat of `run` away, to be driven again: only
    /// its laps are kept, in the lap log.
    ForgetHeat { run: String, unsaved: UnsavedLaps },
    /// Race control named `run` as it started it: keep the name.
    Name { run: String, name: String },
    /// A replay of the journal rebuilt this result of `run`: save it only
    /// if the run has none of its kind and heat, or one that differs,
    /// since the service may have stopped after writing the journal and
    /// before saving it (or saving it again, e.g. after a penalty).
    SaveIfMissing {
        run: String,
        result: Box<RaceResult>,
        laps: Option<Box<LapNotes>>,
    },
}

/// What the session remembers of the run under way to save its results.
struct RunRecord {
    id: String,
    info: RunInfo,
    /// Who drives on each lane: as the run began, in practice as it is now.
    lanes: Vec<LaneEntry>,
    /// In practice, who drove in each stint (`slotpilot_core::Practice`):
    /// those of the lanes first, in lane order.
    stints: Vec<PracticeStint>,
    length: Option<ResultLength>,
    /// The result of the whole run is saved.
    saved: bool,
    /// The heats of a race in heats whose results are saved.
    heats_saved: Vec<usize>,
    /// When each heat (or run of a qualifying) began, by index.
    heat_started: Vec<(usize, String)>,
    /// The track record, if a lap of the run beat it.
    record: Option<RecordBeatenDto>,
    /// In which heat (or run of a qualifying of several) that was, with the
    /// one beaten in those before.
    record_of: Option<(usize, Option<RecordBeatenDto>)>,
    /// Its laps go into the lap log.
    logs_laps: bool,
}

impl RunRecord {
    /// What the results of heat `index` share: the run's, begun when the
    /// heat began.
    fn heat_info(&self, index: usize) -> RunInfo {
        let mut info = self.info.clone();
        if let Some((_, started)) = self.heat_started.iter().rev().find(|(i, _)| *i == index) {
            info.started_at = started.clone();
        }
        info
    }
}

/// Why the session refused a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionError {
    /// The request does not fit the current race state.
    NotAllowed,
    /// No profile with that identifier.
    UnknownProfile,
    /// At least one track and one race profile are needed.
    NoProfiles,
    /// The race profile names a lane the track does not have.
    UnknownLane,
    /// A race in heats needs at least one driver.
    NoEntrants,
    /// A chaos switch is on: nothing starts or resumes until it is off.
    ChaosSwitchOn,
    /// A data import runs: nothing starts or resumes until it is over.
    ImportRunning,
    /// The settings do not make a valid race.
    Invalid,
    /// A metre lap entered is no mark of the track: its profile says how
    /// many a lap has.
    MarkTooLarge,
    /// The driver is not one of the lane's, or not in the field.
    UnknownDriver,
    /// A driver is listed twice in the field.
    DriverTwice,
    /// Someone of the field has no lane, and the run chosen would leave
    /// them out.
    DriversWithoutLane,
    /// The race profile starts only once every lane with a driver is
    /// ready, and some are not.
    NotReady,
}

/// What runs.
enum Heat {
    Practice {
        practice: Practice,
        announcer: PracticeAnnouncer,
    },
    /// A qualifying, with who its participants are.
    Qualifying {
        qualifying: Box<Qualifying>,
        qualifiers: Qualifiers,
        announcer: QualifyingAnnouncer,
    },
    Race {
        race: Race,
        announcer: Announcer,
    },
    /// A race in heats. Participant `i` is `entrants[i]`, who are in the
    /// order the race was started with.
    Meeting {
        meeting: Box<Meeting>,
        entrants: Vec<EntrantDto>,
        /// Announces the heat under way.
        announcer: Option<Announcer>,
    },
}

impl Heat {
    fn kind(&self) -> SessionKind {
        match self {
            Heat::Practice { .. } => SessionKind::Practice,
            Heat::Qualifying { .. } => SessionKind::Qualifying,
            Heat::Race { .. } | Heat::Meeting { .. } => SessionKind::Race,
        }
    }

    /// Where it stands, as the snapshot says.
    fn status(&self) -> RaceStatus {
        match self {
            Heat::Practice { practice, .. } => status(practice.state()),
            Heat::Qualifying { qualifying, .. } => match qualifying.state() {
                QualifyingState::BetweenRuns => RaceStatus::BetweenRuns,
                QualifyingState::Running => RaceStatus::Running,
                QualifyingState::Paused => RaceStatus::Paused,
                QualifyingState::Over => RaceStatus::Over,
            },
            Heat::Race { race, .. } => status(race.state()),
            Heat::Meeting { meeting, .. } => match meeting.state() {
                MeetingState::BetweenHeats => RaceStatus::BetweenRuns,
                MeetingState::Running => RaceStatus::Running,
                MeetingState::Paused => RaceStatus::Paused,
                MeetingState::TimeUp => RaceStatus::MetreLaps,
                MeetingState::Over => RaceStatus::Over,
            },
        }
    }

    /// The race under way: a race's own or that of the heat under way.
    fn race(&self) -> Option<&Race> {
        match self {
            Heat::Race { race, .. } => Some(race),
            Heat::Meeting { meeting, .. } => meeting.heat_race(),
            Heat::Practice { .. } | Heat::Qualifying { .. } => None,
        }
    }

    /// A qualifying and who its participants are; `None` for any other
    /// run, whose standings rows are the track lanes.
    fn qualifying(&self) -> Option<(&Qualifying, &Qualifiers)> {
        match self {
            Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            } => Some((qualifying, qualifiers)),
            _ => None,
        }
    }

    /// Whether what the track reports for `at` counts: it runs, or it waits
    /// for the metre laps and still ran then.
    fn counts_at(&self, at: Timestamp) -> bool {
        match self.race() {
            Some(race) => race.counts_at(at),
            None => self.status() == RaceStatus::Running,
        }
    }

    /// Whether the time had run out for the metre lap at `at`.
    fn time_ran_out(&self, at: Timestamp) -> bool {
        self.race().is_some_and(|race| race.time_ran_out(at))
    }
}

/// How long a flashing light stays on, and then off, in ms.
const FLASH_MS: u128 = 500;

pub struct Session {
    /// The devices of the track; the race runs on the main device's
    /// clock.
    devices: DeviceGroup,
    tracks: Vec<TrackProfile>,
    races: Vec<RaceProfile>,
    /// The chosen profiles, used by the current or next race; the race
    /// profile with `lengths` in place of its own.
    track: TrackProfile,
    race_profile: RaceProfile,
    /// The lengths race control set in setup in place of the chosen race
    /// profile's, only those that differ from it.
    lengths: Lengths,
    /// How a mini race is set up, and the race profile it stands for.
    mini: MiniRace,
    mini_profile: RaceProfile,
    /// What the next start begins.
    kind: SessionKind,
    /// What runs; `None` in setup.
    heat: Option<Heat>,
    /// Where the logos of the track profiles are served, by profile id.
    track_logos: HashMap<String, String>,
    /// The one list of who drives, for every kind of run, with their cars
    /// and lanes.
    field: Field,
    /// Drivers and cars by lane, as `field` has them (`show_field`); while a
    /// run continued from its journal is under way, as that has them. Lanes
    /// past the end have none.
    lane_entries: Vec<LaneEntry>,
    /// How the start order of a race in heats is decided.
    order: StartOrder,
    /// Driver ids in the order of the last random draw.
    draw: Vec<i64>,
    /// Driver ids by the result of the last qualifying, best first.
    qualifying_result: Option<Vec<i64>>,
    /// The run `qualifying_result` and `qualifying_best` are of, if known.
    qualifying_run: Option<String>,
    /// Driver ids in the order in which the drivers of a qualifying take
    /// turns ([`Session::qualifies_by_run`]), drawn at random and changed by
    /// hand.
    qualifying_draw: Vec<i64>,
    /// The best lap of each driver in the last qualifying, in ms, by
    /// driver id.
    qualifying_best: BTreeMap<i64, u64>,
    /// In a pursuit race, the start gap of each track lane: worked out
    /// from `qualifying_best` when the run begins, or taken from its
    /// journal. Empty in any other run.
    start_gaps: Vec<Duration>,
    /// In a pursuit race, the track lanes whose own green came after their
    /// start gap, announced and logged.
    greens_given: Vec<usize>,
    /// In a pursuit race, the track lanes whose false start before their
    /// own green was reported.
    early_lanes: Vec<usize>,
    /// Race events not yet sent to the browsers.
    announcements: Vec<AnnouncementDto>,
    /// The race events of the run under way, for the analysis.
    log: RunLog,
    /// Sector times and top speeds of the run under way.
    timing: LapTiming,
    /// The laps of the run under way as the lap log needs them.
    lap_notes: LapNoter,
    /// What is driven while nothing is measured.
    free: FreeDriving,
    /// Pit stops of the run under way.
    pits: PitStops,
    /// Reaction times of the starts of the run under way.
    reactions: ReactionTimes,
    /// The watch over each lane's start/finish sensor for bouncing, by
    /// driver as sector times go; reset per run.
    bounces: HashMap<lap_timing::Driver, BounceWatch>,
    /// Driver changes of the team lanes in the run under way.
    crews: Crews,
    /// In a race in heats, the heat `crews` are of, and those of the heats
    /// driven before.
    crews_heat: Option<usize>,
    past_crews: HashMap<usize, Crews>,
    /// In a race in heats (or a qualifying by run), the heat (run) that
    /// began or that the start lights counted down to last: on show from
    /// then on, also if the countdown was called off or the heat thrown
    /// away.
    called_up: Option<usize>,
    /// The run under way, for its results; `None` in setup.
    run: Option<RunRecord>,
    /// Results to save or delete, not yet taken.
    result_changes: Vec<ResultChange>,
    /// Whoever gives the command being applied; `None` for what nobody
    /// commands: track events, time running out, the race profile's rules.
    acting: Option<Acting>,
    /// Commands that took effect, for the log of commands, not yet taken.
    commands: Vec<LoggedCommand>,
    /// Changes to the journal of the run under way, not yet taken.
    journal_changes: Vec<JournalChange>,
    /// Runs begun by the command being applied, for the journal.
    new_runs: Vec<(String, String)>,
    /// The name race control gave the next run: the run the next start
    /// begins gets it, now or when the start lights go out. Kept for a
    /// restart, emptied once race control goes back to setup.
    next_run_name: Option<String>,
    /// Journal entries made while no run is under way, e.g. for the
    /// countdown of the start lights: journaled once the next run begins.
    pending_journal: Vec<JournalEntry>,
    /// While a journal is replayed: what it recorded.
    replay: Option<Replay>,
    /// The current time in UTC; tests set a clock of their own.
    wall_clock: fn() -> String,
    /// When the command being applied was given: what it begins and its
    /// journal entry share that time, as a replay of the journal has it.
    command_utc: Option<String>,
    /// While a race in heats is ended with them: the metre laps of the
    /// drivers who have none yet.
    end_metre_laps: Option<Vec<DriverMetreLapDto>>,
    /// After a recovery: how the controller clock maps to the race clock.
    clock: Option<ClockShift>,
    /// A run interrupted by a crash, until race control decides.
    recovery: Option<Recovery>,
    /// Race control restarted the run: the next start begins it again,
    /// unless other choices are made in setup meanwhile.
    restart_next: bool,
    /// The `RULES_VERSION` the run under way is raced by: this version's
    /// for a run begun now, the journal's for a run replayed from it.
    rules_version: u32,
    /// A start or resume waiting for the start lights to go out.
    countdown: Option<Countdown>,
    /// When the last countdown that ended in a start went out, for the
    /// green light.
    lights_out: Option<Timestamp>,
    /// The start mode the last countdown showed, for its green and its
    /// false starts after it.
    lights_mode: StartMode,
    /// The lanes whose false start in the last countdown still shows red,
    /// and until when: 3 s after the start or after the countdown was
    /// called off.
    false_starts_shown: Option<(Vec<usize>, Timestamp)>,
    /// Where between its shortest and longest the next hold of the start
    /// lights lies, from 0 to 1: random, fixed in tests.
    hold: fn() -> f64,
    /// Name, source and time of each penalty of the run, by heat (in a
    /// race in heats) and id.
    penalty_meta: HashMap<PenaltyKey, PenaltyMeta>,
    /// The status each penalty of the run was last seen in, to log a
    /// stop-and-go served or replaced.
    penalty_seen: HashMap<PenaltyKey, PenaltyStatus>,
    /// Penalties the race profile gives at the next start, e.g. for a
    /// false start.
    pending_penalties: Vec<PendingPenalty>,
    /// The race clock when each correction of the run was made, by heat
    /// (in a race in heats) and id.
    correction_at: HashMap<PenaltyKey, u64>,
    /// The chaos switches that are on, by device and lanes (none: one
    /// without a lane); as each device reported them since it connected.
    /// A lost device's stay on until it connects again.
    chaos_switches: Vec<(DeviceId, Lanes)>,
    /// Whether a data import holds the session in setup.
    importing: bool,
    /// When the last pause began, which cut the track power.
    paused_at: Option<Timestamp>,
    /// Whether a chaos switch made the pause under way, so switching the
    /// last one off resumes.
    switch_paused: bool,
    /// The last chaos switch was switched off during a pause a switch
    /// made: the service resumes, if race control could
    /// ([`Session::take_resume_due`]).
    resume_due: bool,
    /// How many starts began so far (a countdown to a start, or a start at
    /// once), so the app can tell a controller that keeps a timer of its
    /// own when one begins ([`Session::starts_begun`]).
    starts_begun: u64,
    /// What the track's Control Unit reported of its fuel and pit lane,
    /// whatever runs; empty on any other track.
    control_unit: ControlUnitFuel,
    /// On a Control Unit, how the run under way keeps its fuel, chosen when
    /// it began ([`Session::control_unit_next`]) and journaled; `None` in
    /// setup and on any other track.
    control_unit_run: Option<ControlUnitRun>,
    /// The fastest lap ever saved on a track profile, by its id, in ms
    /// (`None`: no lap yet), as the service last looked it up; `None`
    /// until it looks again, e.g. after a result was saved.
    track_record: Option<(String, Option<u64>)>,
    /// Who said by their ready button, or race control for them, that they
    /// are ready to start the race or the next heat, by track lane: whom
    /// the lane had then, so a lane whose drivers or car change waits
    /// again. Emptied when a run or heat begins; never journaled.
    ready: Vec<Option<ready::Seated>>,
}

/// What a Carrera Control Unit reported of the cars' fuel: its fuel mode
/// switch with whether a pit lane adapter is connected, each car's fuel
/// (0 to [`slotpilot_cc::FUEL_FULL`]) and which cars are in its pit lane,
/// by track lane.
#[derive(Debug, Clone, Default)]
struct ControlUnitFuel {
    mode: Option<(slotpilot_cc::FuelMode, bool)>,
    levels: Vec<Option<u8>>,
    in_pit: Vec<bool>,
    /// Per track lane, the level and the laps driven when the tank was last
    /// seen full or refilled, for the laps the fuel lasts.
    since: Vec<Option<(u8, usize)>>,
}

impl ControlUnitFuel {
    /// Another drives on `lane`, whose laps are counted from 0: the laps
    /// its fuel lasts are worked out from there.
    fn laps_count_anew(&mut self, lane: usize) {
        if let Some(since) = self.since.get_mut(lane) {
            *since = self
                .levels
                .get(lane)
                .copied()
                .flatten()
                .map(|level| (level, 0));
        }
    }
}

/// A penalty of the run: the heat of a race in heats (or the run of a
/// qualifying by run) it belongs to, and its id there.
type PenaltyKey = (Option<usize>, usize);

/// A penalty the race profile gives at the next start.
#[derive(Debug, Clone)]
struct PendingPenalty {
    /// The track lane whose driver gets it.
    lane: usize,
    penalty: Penalty,
    source: PenaltySource,
    /// For a chaos button that several lanes share: only for a lane
    /// somebody drives on.
    shared: bool,
}

/// What the race logic does not keep of a penalty.
#[derive(Debug, Clone)]
struct PenaltyMeta {
    name: Option<String>,
    source: PenaltySource,
    /// The race clock when it was given.
    at_ms: u64,
}

/// A penalty of the run, as the session finds it.
struct PenaltyView {
    /// With the row where whom it is for stands: the heat, and in a
    /// qualifying by run the run ([`Qualifiers::place`]).
    heat: Option<usize>,
    /// The standings row: the lane, in qualifying the participant's.
    row: usize,
    /// The run of a qualifying of several.
    run: Option<usize>,
    /// The track lane of the driver.
    lane: usize,
    record: PenaltyRecord,
}

/// A correction of the run, as the session finds it.
struct CorrectionView {
    /// With the row where whom it is for stands, see [`PenaltyView`].
    heat: Option<usize>,
    /// The standings row: the lane, in qualifying the participant's.
    row: usize,
    /// The run of a qualifying of several.
    run: Option<usize>,
    /// The track lane of the driver.
    lane: usize,
    record: CorrectionRecord,
}

/// What race control chose in setup, kept in the database so that it
/// survives a restart of the service. Drivers and cars are kept by id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupChoices {
    pub track: String,
    pub race: String,
    pub kind: SessionKind,
    pub mini: MiniRace,
    /// The field: who drives, for every kind of run. In choices kept up to
    /// 0.3.0 (without `lanes`) only for a race in heats.
    pub entrants: Vec<EntrantInput>,
    /// The lanes of the field; missing in choices kept up to 0.3.0, when
    /// who drove on the lanes was in the database apart from `entrants`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lanes: Option<LaneChoices>,
    pub order: StartOrder,
    pub draw: Vec<i64>,
    pub qualifying_result: Option<Vec<i64>>,
    /// The run of that qualifying; missing in choices kept up to 0.3.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qualifying_run: Option<String>,
    /// The best lap of each driver in the last qualifying, in ms, by
    /// driver id, for the start gaps of a pursuit race; drivers without
    /// a lap are missing. Empty in choices kept before pursuit races.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub qualifying_best: BTreeMap<i64, u64>,
    /// Driver ids in the order in which they take turns in a qualifying
    /// with more drivers than lanes; empty before one was set up.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub qualifying_draw: Vec<i64>,
    /// Which series the next results went to, in choices kept by versions
    /// up to 0.3.0: only an evening under way then still asks for it.
    #[serde(default, skip_serializing)]
    pub series: Option<SeriesChoice>,
    /// The name of the next run ([`Session::name_next_run`]); missing
    /// without one and in choices kept before it was part of setup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_name: Option<String>,
    /// The lengths race control set in place of the race profile's
    /// ([`Session::set_length`]); missing without any and in choices kept
    /// before they could be set.
    #[serde(default, skip_serializing_if = "Lengths::is_empty")]
    pub lengths: Lengths,
}

/// The lanes of the field, as [`SetupChoices`] keeps them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LaneChoices {
    /// The lane of each of the entrants, in their order; `null` for who
    /// waits without one.
    pub places: Vec<Option<usize>>,
    /// The car on each lane nobody is on, by lane.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cars: BTreeMap<usize, i64>,
}

/// A command that waits for the start lights.
struct Countdown {
    /// `Start` or `Resume`.
    command: Command,
    /// The start mode of the occasion.
    mode: StartMode,
    lights: Sequence,
    /// Who gave it.
    by: Option<CommandGiver>,
    /// Lanes whose false start was announced.
    false_starts: Vec<usize>,
}

/// Who times a countdown of the start lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sequence {
    /// The service, as the sequence of the start mode says.
    Own(StartSequence),
    /// The controller, with start lights of its own: the red lights it
    /// reported so far, and when it said they went out.
    Controller { red: u8, out: Option<Timestamp> },
}

impl Sequence {
    /// When the lights went out, if they have by `now`.
    fn out_by(&self, now: Timestamp) -> Option<Timestamp> {
        match *self {
            Sequence::Own(lights) => lights.is_go(now).then(|| lights.go_at()),
            Sequence::Controller { out, .. } => out.filter(|out| *out <= now),
        }
    }

    /// The start mode shown: the occasion's `mode`, or the five-light start
    /// for the reds of a controller's own start lights.
    fn shown_mode(&self, mode: StartMode) -> StartMode {
        match self {
            Sequence::Own(_) => mode,
            Sequence::Controller { .. } => StartMode::F1,
        }
    }

    /// Where the countdown is at `now`.
    fn phase(&self, now: Timestamp) -> Phase {
        match *self {
            Sequence::Own(sequence) => sequence.phase(now),
            Sequence::Controller { red, .. } => match self.out_by(now) {
                Some(out) => Phase::Go {
                    since: now.since(out).unwrap_or_default(),
                },
                None if red > 0 => Phase::Step(red),
                None => Phase::Ready,
            },
        }
    }
}

/// How long false starts show red after the start or after the countdown
/// was called off.
const FALSE_START_SHOWN: Duration = Duration::from_secs(3);

/// Whether the green light shows at `now` after the lights went out at
/// `out`.
fn green(out: Timestamp, now: Timestamp) -> bool {
    now.since(out).is_some_and(|since| since < GREEN_FOR)
}

/// What the start lights show at one moment, on screen and at the track.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LightsShown {
    /// The start mode shown.
    mode: StartMode,
    /// Where its sequence is; `None` when none runs.
    phase: Option<Phase>,
    /// Whether a countdown runs.
    counting: bool,
    /// Whether the race is paused.
    pause: bool,
    /// The lanes whose false start shows red.
    false_starts: Vec<usize>,
}

impl LightsShown {
    /// The lamps a start light of `light_type` shows: dark for a mode it
    /// cannot show, the pause lamps if `pause` (the yellow flashing off
    /// leaves them dark).
    fn lamps(&self, light_type: LightType, pause: bool) -> Lamps {
        slotpilot_core::start_lights::lamps(
            light_type,
            self.mode,
            self.phase,
            pause,
            !self.false_starts.is_empty(),
        )
    }

    /// The lights as the snapshot shows them: the lamps of the mode's own
    /// type of light, red on a drag tree while false starts show.
    fn dto(self) -> StartLightsDto {
        let light_type = match self.mode {
            StartMode::TrafficLight => LightType::TrafficLight,
            StartMode::DragSportsman | StartMode::DragPro => LightType::DragTree,
            StartMode::F1 | StartMode::RaceControl | StartMode::LeMans => LightType::F1,
        };
        let lamps = self.lamps(light_type, false);
        StartLightsDto {
            mode: self.mode.into(),
            counting: self.counting,
            step: match self.phase {
                Some(Phase::Step(step)) if self.counting => step,
                _ => 0,
            },
            red: lamps.red.count_ones() as u8,
            green: lamps.green,
            yellow: self.pause,
            // The traffic light's yellow is its only amber.
            ambers: lamps.ambers | u8::from(lamps.yellow),
            false_starts: self.false_starts,
            false_start_rows: Vec::new(),
        }
    }
}

/// What a replayed journal recorded beyond commands and track events.
struct Replay {
    /// The ids of the runs and when they began, in order.
    runs: VecDeque<(String, String)>,
    /// When the command being replayed was given, in UTC.
    utc: String,
    /// The run is a qualifying whose drivers take turns by run.
    by_run: bool,
    /// The journal knows the track record from before the run, so the
    /// laps replayed are held against it as they were.
    track_record: bool,
}

/// The race clock continues from `session_at` when the controller clock
/// shows `controller_at`, e.g. after a restart of the service, when the
/// controller clock may have begun again.
#[derive(Debug, Clone, Copy)]
struct ClockShift {
    controller_at: Timestamp,
    session_at: Timestamp,
}

/// A run interrupted by a crash.
struct Recovery {
    entries: Vec<JournalEntry>,
    clock_ms: Option<u64>,
    /// The run's id, for its results.
    run: Option<String>,
    info: RecoveryDto,
    /// As the log of commands names the run.
    command_run: CommandRun,
    /// What was driven and not saved, for the lap log if race control
    /// throws the run away.
    unsaved: Option<UnsavedLaps>,
}

impl Session {
    /// A session in setup, with the first profile of each list chosen.
    /// The main device of `devices` takes the id of the chosen track's.
    pub fn new(
        mut devices: DeviceGroup,
        tracks: Vec<TrackProfile>,
        races: Vec<RaceProfile>,
    ) -> Result<Self, SessionError> {
        let (Some(track), Some(race_profile)) = (tracks.first(), races.first()) else {
            return Err(SessionError::NoProfiles);
        };
        devices.set_track(track);
        let field = Field::new(track.lanes.len());
        Ok(Self {
            track: track.clone(),
            race_profile: race_profile.clone(),
            lengths: Lengths::default(),
            mini: MiniRace::default(),
            mini_profile: MiniRace::default()
                .profile()
                .map_err(|_| SessionError::Invalid)?,
            devices,
            tracks,
            races,
            kind: SessionKind::Race,
            heat: None,
            track_logos: HashMap::new(),
            field,
            lane_entries: Vec::new(),
            order: StartOrder::default(),
            draw: Vec::new(),
            qualifying_result: None,
            qualifying_run: None,
            qualifying_draw: Vec::new(),
            qualifying_best: BTreeMap::new(),
            start_gaps: Vec::new(),
            greens_given: Vec::new(),
            early_lanes: Vec::new(),
            announcements: Vec::new(),
            log: RunLog::default(),
            timing: LapTiming::default(),
            lap_notes: LapNoter::default(),
            free: FreeDriving::default(),
            pits: PitStops::default(),
            reactions: ReactionTimes::default(),
            bounces: HashMap::new(),
            crews: Crews::default(),
            crews_heat: None,
            past_crews: HashMap::new(),
            called_up: None,
            run: None,
            result_changes: Vec::new(),
            acting: None,
            commands: Vec::new(),
            journal_changes: Vec::new(),
            new_runs: Vec::new(),
            next_run_name: None,
            pending_journal: Vec::new(),
            replay: None,
            wall_clock: results::now_utc,
            command_utc: None,
            end_metre_laps: None,
            clock: None,
            recovery: None,
            restart_next: false,
            rules_version: RULES_VERSION,
            countdown: None,
            lights_out: None,
            lights_mode: StartMode::F1,
            false_starts_shown: None,
            hold: random_fraction,
            penalty_meta: HashMap::new(),
            penalty_seen: HashMap::new(),
            pending_penalties: Vec::new(),
            correction_at: HashMap::new(),
            chaos_switches: Vec::new(),
            importing: false,
            paused_at: None,
            switch_paused: false,
            resume_due: false,
            starts_begun: 0,
            control_unit: ControlUnitFuel::default(),
            control_unit_run: None,
            track_record: None,
            ready: Vec::new(),
        })
    }

    /// The time on the race clock: the main device's, shifted after a
    /// recovery.
    pub fn now(&self) -> Timestamp {
        self.shifted(self.devices.now())
    }

    /// `at` on the controller clock as a time on the race clock.
    fn shifted(&self, at: Timestamp) -> Timestamp {
        match self.clock {
            None => at,
            Some(shift) => {
                shift.session_at + at.since(shift.controller_at).unwrap_or(Duration::ZERO)
            }
        }
    }

    /// The current time in UTC; while replaying, or while a command is
    /// applied, when the command was given.
    fn utc(&self) -> String {
        match (&self.command_utc, &self.replay) {
            (Some(utc), _) => utc.clone(),
            (None, Some(replay)) => replay.utc.clone(),
            (None, None) => (self.wall_clock)(),
        }
    }
}

/// A new random id for a run.
fn run_id() -> String {
    hex(&random_bytes::<8>())
}

/// The seed of a run's rain, from its id (FNV-1a), so that a replay of
/// the journal, which keeps the id, draws the same weather.
fn rain_seed(run_id: &str) -> u64 {
    run_id.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A random number from 0 to 1.
fn random_fraction() -> f64 {
    f64::from(u32::from_le_bytes(random_bytes())) / f64::from(u32::MAX)
}

/// Shuffles `items` with the operating system's random numbers.
fn shuffle<T>(items: &mut [T]) {
    for last in (1..items.len()).rev() {
        let pick = u64::from_le_bytes(random_bytes()) % (last as u64 + 1);
        items.swap(last, pick as usize);
    }
}

/// A command the race logic refused, whatever its reason.
fn refused<E>(_: E) -> SessionError {
    SessionError::NotAllowed
}

fn find<'a, T>(
    profiles: &'a [T],
    id: &str,
    id_of: impl Fn(&T) -> &String,
) -> Result<&'a T, SessionError> {
    profiles
        .iter()
        .find(|profile| id_of(profile) == id)
        .ok_or(SessionError::UnknownProfile)
}

#[cfg(test)]
mod tests;
