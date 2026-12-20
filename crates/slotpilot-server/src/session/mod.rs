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

use slotpilot_cc::{Controller, Lights, TrackEvent};

use crate::connector::LinkStatus;
use crate::devices::{DeviceGroup, DeviceId};
use slotpilot_core::pursuit;
use slotpilot_core::start_lights::{GREEN_FOR, Lamps, LightType, Phase, StartSequence};
use slotpilot_core::time::saturating_millis;
use slotpilot_core::{
    Announcement, Announcer, BounceWatch, Consumption, Correction, CorrectionId, CorrectionRecord,
    DuelSide, FuelGauge, Gap, HEAT_PLAN_VERSION, KnockoutDue, KnockoutInterval, MAX_LAP_ADJUSTMENT,
    Meeting, MeetingFormat, MeetingPass, MeetingRejection, MeetingStanding, MeetingState,
    ParticipantId, Penalty, PenaltyId, PenaltyRecord, PenaltyStatus, Practice, PracticeAnnouncer,
    PracticeEnd, PracticeRanking, Qualifying, QualifyingAnnouncement, QualifyingAnnouncer,
    QualifyingFormat, QualifyingLength, QualifyingPass, QualifyingRejection, QualifyingState, Race,
    RaceMode, RacePass, RaceRejection, RaceRules, RaceState, RainRules, Ranking, Rejection, Round,
    Seat, Standing, StartMode, StopAndGoDue, Thirst, Timestamp, TireGauge, TireRules, TireType,
};
use slotpilot_store::{
    ChangePlan, ChangeProcedure, ChaosKind, CommandAction, CommandGiver, CommandPenalty,
    CommandRun, DriverChangeSettings, FalseStart, LaneRefuel, LoggedCommand, MiniRace, OnFailure,
    PassStatus, PenaltySource, PitExcess, QualifyingStyle, RaceProfile, RaceResult, RefuelPlace,
    ResultCorrection, ResultCorrectionKind, ResultDevice, ResultDriver, ResultEventKind,
    ResultKind, ResultLength, ResultPenalty, ResultPenaltyKind, ResultPenaltyStatus, ResultProfile,
    RuleBreach, StartLight, TrackProfile, checked_run_name,
};

use crate::protocol::{
    AnnouncementDto, BracketDto, CarRef, ChangeRuleDto, ConsistencyDto, ConsumptionDto,
    CorrectionDto, CorrectionEntryDto, DriverRef, DuelDto, DuelSideDto, EntrantDto, EntrantInput,
    FuelDto, GapDto, HeatDto, KnockedOutDto, KnockoutDto, LaneDto, LaneEntry, LapClockDto,
    MeetingDto, MeetingStandingDto, Mode, NamedPenaltyDto, NextChangeDto, PenaltyDto,
    PenaltyEntryDto, PenaltyRulesDto, PlaceDto, PodiumDto, PodiumRanking, PracticeDto,
    ProfileLists, ProfileRef, PursuitGapDto, QualifyingDto, RECENT_LAPS, RaceStatus, RankingDto,
    RecordBeatenDto, RecoveryDto, RefuelDto, RoundDto, RoundStandingsDto, SeatDto, SeriesChoice,
    SessionKind, Snapshot, SpeechDto, StandingDto, StartLightsDto, StartOrder, Status,
    StopAndGoDto, StopAndGoRulesDto, TeamRef, ThirstDto, TireRulesDto, TiresDto, TrackDto,
    WeatherComingDto, WeatherDto,
};
use serde::{Deserialize, Serialize};

use crate::bytes::{hex, random_bytes};
use crate::command_log::{self, Acting, Concern};
use crate::crews::{self, Crews, DriverChange, Notice};
use crate::journal::{JournalChange, JournalEntry, RULES_VERSION};
use crate::lap_timing::{self, LapTiming, Measured};
use crate::pit_stops::PitStops;
use crate::podium;
use crate::reaction_times::{Reaction, ReactionTimes};
use crate::results::{self, RunInfo};
use crate::roster;
use crate::run_log::{Moment, RunLog};

mod announce;
mod changes;
mod commands;
mod devices;
mod dto;
mod events;
mod heats;
mod penalties;
mod pits;
mod power;
mod recovery;
mod result;
mod run;
mod setup;
mod snapshot;
mod start;

use self::dto::*;
use self::heats::*;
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
    },
    /// Race control threw the run away: delete everything saved of it.
    Forget { run: String },
    /// Race control named `run` as it started it: keep the name.
    Name { run: String, name: String },
    /// A replay of the journal rebuilt this result of `run`: save it only
    /// if the run has none of its kind and heat, or one that differs,
    /// since the service may have stopped after writing the journal and
    /// before saving it (or saving it again, e.g. after a penalty).
    SaveIfMissing {
        run: String,
        result: Box<RaceResult>,
    },
}

/// What the session remembers of the run under way to save its results.
struct RunRecord {
    id: String,
    info: RunInfo,
    /// Who drove on each lane when the run began.
    lanes: Vec<LaneEntry>,
    length: Option<ResultLength>,
    /// The result of the whole run is saved.
    saved: bool,
    /// The heats of a race in heats whose results are saved.
    heats_saved: Vec<usize>,
    /// When each heat began, by heat index.
    heat_started: Vec<(usize, String)>,
    /// The track record, if a lap of the run beat it.
    record: Option<RecordBeatenDto>,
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
    /// The settings do not make a valid race.
    Invalid,
    /// The driver is not one of the lane's.
    UnknownDriver,
}

/// What runs.
enum Heat {
    Practice {
        practice: Practice,
        announcer: PracticeAnnouncer,
    },
    Qualifying {
        qualifying: Qualifying,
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
                MeetingState::Over => RaceStatus::Over,
            },
        }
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
    /// The chosen profiles, used by the current or next race.
    track: TrackProfile,
    race_profile: RaceProfile,
    /// How a mini race is set up, and the race profile it stands for.
    mini: MiniRace,
    mini_profile: RaceProfile,
    /// What the next start begins.
    kind: SessionKind,
    /// What runs; `None` in setup.
    heat: Option<Heat>,
    /// Where the logos of the track profiles are served, by profile id.
    track_logos: HashMap<String, String>,
    /// Drivers and cars by lane; lanes past the end have none.
    lane_entries: Vec<LaneEntry>,
    /// Who drives in a race in heats, in the order race control chose.
    entrants: Vec<EntrantDto>,
    /// How the start order of a race in heats is decided.
    order: StartOrder,
    /// Driver ids in the order of the last random draw.
    draw: Vec<i64>,
    /// Driver ids by the result of the last qualifying, best first.
    qualifying_result: Option<Vec<i64>>,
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
    /// The series and round the results saved go to.
    series_choice: Option<SeriesChoice>,
    /// Who drove on each lane when the qualifying under way began.
    qualifying_drivers: Vec<Option<i64>>,
    /// Race events not yet sent to the browsers.
    announcements: Vec<AnnouncementDto>,
    /// The race events of the run under way, for the analysis.
    log: RunLog,
    /// Sector times and top speeds of the run under way.
    timing: LapTiming,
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
    /// In a race in heats, the heat that began or that the start lights
    /// counted down to last: on show from then on, also if the countdown
    /// was called off or the heat thrown away.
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
    /// false start: track lane, penalty and why.
    pending_penalties: Vec<(usize, Penalty, PenaltySource)>,
    /// The race clock when each correction of the run was made, by heat
    /// (in a race in heats) and id.
    correction_at: HashMap<PenaltyKey, u64>,
    /// The chaos switches that are on, by device and lane (`None`: one
    /// without a lane); as each device reported them since it connected.
    /// A lost device's stay on until it connects again.
    chaos_switches: Vec<(DeviceId, Option<usize>)>,
    /// When the last pause began, which cut the track power.
    paused_at: Option<Timestamp>,
    /// Whether a chaos switch made the pause under way, so switching the
    /// last one off resumes.
    switch_paused: bool,
    /// The last chaos switch was switched off during a pause a switch
    /// made: the service resumes, if race control could
    /// ([`Session::take_resume_due`]).
    resume_due: bool,
    /// The fastest lap ever saved on a track profile, by its id, in ms
    /// (`None`: no lap yet), as the service last looked it up; `None`
    /// until it looks again, e.g. after a result was saved.
    track_record: Option<(String, Option<u64>)>,
}

/// A penalty of the run: the heat of a race in heats it belongs to, and
/// its id there.
type PenaltyKey = (Option<usize>, usize);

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
    heat: Option<usize>,
    /// The standings row: the lane, in qualifying the participant.
    row: usize,
    /// The track lane of the driver.
    lane: usize,
    record: PenaltyRecord,
}

/// A correction of the run, as the session finds it.
struct CorrectionView {
    heat: Option<usize>,
    /// The standings row: the lane, in qualifying the participant.
    row: usize,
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
    pub entrants: Vec<EntrantInput>,
    pub order: StartOrder,
    pub draw: Vec<i64>,
    pub qualifying_result: Option<Vec<i64>>,
    /// The best lap of each driver in the last qualifying, in ms, by
    /// driver id, for the start gaps of a pursuit race; drivers without
    /// a lap are missing. Empty in choices kept before pursuit races.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub qualifying_best: BTreeMap<i64, u64>,
    /// Missing in choices kept before there were series.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series: Option<SeriesChoice>,
    /// The name of the next run ([`Session::name_next_run`]); missing
    /// without one and in choices kept before it was part of setup.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_name: Option<String>,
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
        }
    }
}

/// What a replayed journal recorded beyond commands and track events.
struct Replay {
    /// The ids of the runs and when they began, in order.
    runs: VecDeque<(String, String)>,
    /// When the command being replayed was given, in UTC.
    utc: String,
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
        Ok(Self {
            track: track.clone(),
            race_profile: race_profile.clone(),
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
            lane_entries: Vec::new(),
            entrants: Vec::new(),
            order: StartOrder::default(),
            draw: Vec::new(),
            qualifying_result: None,
            qualifying_best: BTreeMap::new(),
            start_gaps: Vec::new(),
            greens_given: Vec::new(),
            early_lanes: Vec::new(),
            series_choice: None,
            qualifying_drivers: Vec::new(),
            announcements: Vec::new(),
            log: RunLog::default(),
            timing: LapTiming::default(),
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
            paused_at: None,
            switch_paused: false,
            resume_due: false,
            track_record: None,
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

/// A random number from 0 to 1.
/// The seed of a run's rain, from its id (FNV-1a), so that a replay of
/// the journal, which keeps the id, draws the same weather.
fn rain_seed(run_id: &str) -> u64 {
    run_id.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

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
mod tests {
    use std::sync::Mutex;

    use slotpilot_cc_sim::Simulator;
    use slotpilot_core::{
        FinishRule, GroupSeeding, LaneRotation, MeetingFormat, PauseRules, QualifyingLength,
        RaceClockOnPause, RaceRules, RunningLapOnPause,
    };
    use slotpilot_store::{
        DeviceProfile, Grid, LampOutput, LaneProfile, LaneRotationFile, MeetingFormatFile,
        OnFailure, PracticeSettings, QualifyingSettings, QualifyingStyle, StartLightSettings,
    };

    use super::*;
    use crate::protocol::EntrantInput;
    use crate::protocol::{
        AnnouncementDto, CarRef, DriverRef, EntrantDto, PracticeDto, RankingDto, RoundDto,
        SessionKind, StartModeDto, StartOrder,
    };
    use slotpilot_store::ChangeRule;
    use slotpilot_store::ResultEventKind;

    impl Session {
        /// The status, with a connected simulator and the default speech
        /// settings, which the service fills in.
        fn status_now(&self) -> Status {
            let link = crate::connector::LinkStatus {
                kind: slotpilot_store::ControllerKind::Simulator,
                port: None,
                box_number: None,
                address: None,
                uid: None,
                state: crate::protocol::DeviceState::Connected,
                error: None,
                detail: None,
                found_config: None,
            };
            let speech = SpeechDto {
                output: slotpilot_store::SpeechOutput::Auto,
                muted: Vec::new(),
                short: Vec::new(),
                prepare: false,
                voices: Default::default(),
            };
            self.status(&[(self.track.main_device().id, link)], speech)
        }
    }

    fn track_profile(id: &str, lanes: usize) -> TrackProfile {
        TrackProfile {
            id: id.into(),
            name: format!("Track {id}"),
            grid: Grid::PastLine,
            lanes: (0..lanes)
                .map(|lane| LaneProfile {
                    name: (lane == 0).then(|| "Left".into()),
                    color: format!("#00000{lane}"),
                    min_lap: Duration::from_millis(1_500),
                    length_cm: (lane == 0).then_some(1_235),
                    ..LaneProfile::default()
                })
                .collect(),
            devices: vec![DeviceProfile {
                main: true,
                ..DeviceProfile::new(
                    slotpilot_store::DeviceId::new("simulator").unwrap(),
                    "Simulator",
                    slotpilot_store::ControllerChoice::default(),
                )
            }],
            chaos_buttons: Vec::new(),
            sensor_bounce: Default::default(),
        }
    }

    fn race_profile(id: &str, mode: RaceMode) -> RaceProfile {
        RaceProfile {
            id: id.into(),
            name: format!("Race {id}"),
            rules: RaceRules {
                driving_style: None,
                tires: None,
                rain: None,
                stop_and_go: Default::default(),
                ranking: Default::default(),
                knockout: None,
                mode,
                finish_rule: FinishRule::EachDriver,
                pause: PauseRules {
                    running_lap: RunningLapOnPause::Continue,
                    race_clock: RaceClockOnPause::Runs,
                },
                fuel: None,
            },
            practice: PracticeSettings::default(),
            qualifying: QualifyingSettings::default(),
            meeting: None,
            start_lights: None,
            penalties: Default::default(),
            pit_stops: Default::default(),
            driver_changes: Default::default(),
            lane_off_at_finish: None,
            scale: None,
            sensor_bounce_notice: true,
            pursuit: None,
        }
    }

    fn driver(lane: usize) -> LaneEntry {
        LaneEntry {
            driver: Some(DriverRef::named(
                lane as i64 + 1,
                &format!("Driver {lane}"),
                "DRV",
            )),
            car: None,
            team: None,
            drivers: Vec::new(),
        }
    }

    /// A session whose race profile is `profile`, on a two-lane track.
    fn with_profile(profile: RaceProfile) -> Setup {
        Setup::with(vec![track_profile("a", 2)], vec![profile])
    }

    fn best_laps(snapshot: &Snapshot) -> Vec<(usize, Option<u64>)> {
        snapshot
            .standings
            .iter()
            .map(|s| (s.lane, s.best_lap_ms))
            .collect()
    }

    #[test]
    fn the_kind_is_chosen_before_the_start() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        assert_eq!(setup.session.snapshot().kind, SessionKind::Race);
        setup.session.select_kind(SessionKind::Practice).unwrap();
        assert_eq!(setup.session.snapshot().kind, SessionKind::Practice);
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.session.select_kind(SessionKind::Race),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn practice_ranks_by_best_lap_and_runs_until_race_control_ends_it() {
        let mut setup = with_profile(race_profile("r", RaceMode::Laps(2)));
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 5_000);
        setup.pass(1, 4_000);
        setup.pass(0, 8_000);
        // More laps than the race profile's goal: practice goes on.
        setup.pass(0, 11_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.kind, SessionKind::Practice);
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(best_laps(&snapshot), [(0, Some(3_000)), (1, Some(4_000))]);
        assert_eq!(
            snapshot.practice,
            PracticeDto {
                ranking: RankingDto::BestLap,
                time_limit_ms: None
            }
        );
        setup.command_at(12_000, Command::End).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        // The start, best laps and the end, but no lap times: the very
        // first lap only sets the mark.
        assert_eq!(
            setup.session.take_announcements(),
            [
                AnnouncementDto::RaceStarted,
                AnnouncementDto::FastestLap {
                    lane: 1,
                    time_ms: 4_000
                },
                AnnouncementDto::PersonalBest {
                    lane: 0,
                    time_ms: 3_000
                },
                AnnouncementDto::FastestLap {
                    lane: 0,
                    time_ms: 3_000
                },
                AnnouncementDto::RaceOver { winner: Some(0) },
            ]
        );
    }

    #[test]
    fn practice_and_qualifying_announce_pauses_and_discarding() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.command_at(1_000, Command::Pause).unwrap();
        setup.command_at(2_000, Command::Resume).unwrap();
        setup.command_at(3_000, Command::Discard).unwrap();
        assert_eq!(
            setup.session.take_announcements(),
            [
                AnnouncementDto::RaceStarted,
                AnnouncementDto::RacePaused,
                AnnouncementDto::RaceResumed,
                AnnouncementDto::RaceDiscarded,
            ]
        );

        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(4_000, Command::Start).unwrap();
        setup.command_at(5_000, Command::Restart).unwrap();
        setup.command_at(6_000, Command::Start).unwrap();
        setup.command_at(7_000, Command::Pause).unwrap();
        assert_eq!(
            setup.session.take_announcements(),
            [
                AnnouncementDto::RaceStarted,
                AnnouncementDto::RaceRestarted,
                AnnouncementDto::RacePaused,
            ]
        );
    }

    #[test]
    fn practice_announces_its_time_running_out() {
        let mut profile = race_profile("r", RaceMode::Laps(2));
        profile.practice.end = PracticeEnd::TimeLimit(Duration::from_secs(10));
        let mut setup = with_profile(profile);
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.session.take_announcements();
        tick_at(&mut setup, 9_999);
        assert_eq!(setup.session.take_announcements(), []);
        tick_at(&mut setup, 10_000);
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::TimeUp]
        );
    }

    /// Each lane's recent laps and best lap before the last, by lane.
    fn recent_laps(snapshot: &Snapshot) -> Vec<(usize, Vec<u64>, Option<u64>)> {
        let mut laps: Vec<_> = snapshot
            .standings
            .iter()
            .map(|s| (s.lane, s.recent_laps_ms.clone(), s.previous_best_lap_ms))
            .collect();
        laps.sort_by_key(|(lane, _, _)| *lane);
        laps
    }

    #[test]
    fn standings_carry_the_recent_laps_and_the_best_before_the_last() {
        let mut setup = Setup::new(RaceMode::Laps(20));
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            recent_laps(&setup.session.snapshot()),
            [(0, vec![], None), (1, vec![], None)]
        );
        // Lane 0 laps 3.0, 2.5, 2.8; lane 1 one lap of 4.0.
        setup.pass(0, 3_000);
        setup.pass(1, 4_000);
        setup.pass(0, 5_500);
        setup.pass(0, 8_300);
        assert_eq!(
            recent_laps(&setup.session.snapshot()),
            [
                (0, vec![3_000, 2_500, 2_800], Some(2_500)),
                (1, vec![4_000], None)
            ]
        );
    }

    #[test]
    fn only_the_last_six_laps_are_sent() {
        let mut setup = Setup::new(RaceMode::Laps(20));
        setup.command_at(0, Command::Start).unwrap();
        // Laps of 2.0, 2.1, 2.2, … 2.7 s on lane 0.
        let mut at = 0;
        for lap in 0..8 {
            at += 2_000 + lap * 100;
            setup.pass(0, at);
        }
        let laps = recent_laps(&setup.session.snapshot());
        assert_eq!(
            laps[0],
            (
                0,
                vec![2_200, 2_300, 2_400, 2_500, 2_600, 2_700],
                Some(2_000)
            )
        );
    }

    #[test]
    fn qualifying_standings_carry_the_recent_laps() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        setup.pass(1, 7_500);
        assert_eq!(
            recent_laps(&setup.session.snapshot()),
            [(0, vec![], None), (1, vec![4_000, 3_500], Some(4_000))]
        );
    }

    #[test]
    fn heats_carry_the_recent_laps_by_track_lane() {
        let mut setup = meeting(2, 2, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 3_000);
        setup.pass(0, 3_500);
        assert_eq!(
            recent_laps(&setup.session.snapshot()),
            [(0, vec![3_500], None), (1, vec![3_000], None)]
        );
        setup.pass(1, 5_000);
        setup.pass(0, 7_500);
        // Between heats, the result of the last heat.
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
        assert_eq!(
            recent_laps(&snapshot),
            [
                (0, vec![3_500, 4_000], Some(3_500)),
                (1, vec![3_000, 2_000], Some(3_000))
            ]
        );
    }

    #[test]
    fn simultaneous_qualifying_ranks_everyone_by_best_lap() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.qualifying.run, [0, 1]);
        assert_eq!(snapshot.qualifying.lane, None);
        setup.pass(0, 5_000);
        setup.pass(1, 4_500);
        setup.at(6_000);
        assert_eq!(setup.session.snapshot().elapsed_ms, 6_000);
        setup.command_at(6_000, Command::EndRun).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Over);
        assert_eq!(best_laps(&snapshot), [(1, Some(4_500)), (0, Some(5_000))]);
    }

    #[test]
    fn qualifying_one_at_a_time_runs_the_drivers_after_another_on_one_lane() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.qualifying = QualifyingSettings {
            length: QualifyingLength::Laps(1),
            style: QualifyingStyle::OneAtATime { lane: 0 },
        };
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        assert_eq!(setup.session.snapshot().qualifying.lane, Some(0));

        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().qualifying.run, [0]);
        setup.session.take_announcements();
        setup.pass(0, 4_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
        assert_eq!(snapshot.qualifying.run, [1]);
        assert_eq!(snapshot.elapsed_ms, 0);
        // Drivers are named by the lane whose driver they are.
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::QualifyingRunOver {
                lane: 0,
                position: 1
            }]
        );

        // The second driver also drives on lane 0.
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(1, 13_000);
        setup.pass(0, 13_500);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Over);
        assert_eq!(best_laps(&snapshot), [(1, Some(3_500)), (0, Some(4_000))]);
        assert_eq!(
            setup.session.take_announcements(),
            [
                AnnouncementDto::RaceStarted,
                AnnouncementDto::FastestLap {
                    lane: 1,
                    time_ms: 3_500
                },
                AnnouncementDto::QualifyingRunOver {
                    lane: 1,
                    position: 1
                },
                AnnouncementDto::RaceOver { winner: Some(1) },
            ]
        );
    }

    /// The lanes whose drivers the snapshot says have finished.
    fn finished(setup: &Setup) -> Vec<usize> {
        let snapshot = setup.session.snapshot();
        let mut lanes: Vec<_> = snapshot
            .standings
            .iter()
            .filter(|s| s.finished)
            .map(|s| s.lane)
            .collect();
        lanes.sort();
        lanes
    }

    /// Two drivers about to qualify.
    fn qualifying(length: QualifyingLength, style: QualifyingStyle) -> Setup {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.qualifying = QualifyingSettings { length, style };
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup
    }

    #[test]
    fn simultaneous_qualifying_says_who_has_finished_and_announces_no_finish() {
        for length in [
            QualifyingLength::Laps(2),
            QualifyingLength::Time(Duration::from_secs(7)),
        ] {
            let mut setup = qualifying(length, QualifyingStyle::Simultaneous);
            setup.command_at(0, Command::Start).unwrap();
            setup.pass(0, 4_000);
            setup.pass(1, 5_000);
            assert!(finished(&setup).is_empty());
            setup.pass(0, 8_000);
            assert_eq!(finished(&setup), [0]);
            // Race control ends the run: the other driver had not finished.
            setup.command_at(9_000, Command::EndRun).unwrap();
            assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
            assert_eq!(finished(&setup), [0]);
            let announced = setup.session.take_announcements();
            assert!(
                !announced
                    .iter()
                    .any(|a| matches!(a, AnnouncementDto::Finished { .. })),
                "{announced:?}"
            );
            let (saved, _) = results(&mut setup);
            let saved: Vec<_> = saved[0].entries.iter().map(|e| e.finished).collect();
            assert_eq!(saved, [true, false]);
        }
    }

    #[test]
    fn one_at_a_time_drivers_stay_finished_also_after_a_crash() {
        let start = || {
            let style = QualifyingStyle::OneAtATime { lane: 0 };
            qualifying(QualifyingLength::Laps(1), style)
        };
        let mut before = start();
        before.command_at(0, Command::Start).unwrap();
        assert!(finished(&before).is_empty());
        before.pass(0, 4_000);
        assert_eq!(finished(&before), [0], "the next driver is still to come");
        before.command_at(10_000, Command::Start).unwrap();
        before.at(11_000);
        assert_eq!(finished(&before), [0]);

        let mut journal = Vec::new();
        journal_of(&mut before, &mut journal);
        let mut after = start();
        after.session.offer_recovery(journal, Some(11_000));
        after.session.recover().unwrap();
        assert_eq!(finished(&after), [0]);
        after.command_at(500, Command::Resume).unwrap();
        after.pass(0, 4_500);
        assert_eq!(after.session.snapshot().state, RaceStatus::Over);
        assert_eq!(finished(&after), [0, 1]);
    }

    /// The pit stops on the one lane go by who drives on it, not by the
    /// driver assigned to it, who has finished.
    #[test]
    fn a_later_driver_still_makes_pit_stops_on_the_qualifying_lane() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.qualifying = QualifyingSettings {
            length: QualifyingLength::Laps(1),
            style: QualifyingStyle::OneAtATime { lane: 0 },
        };
        let mut setup = Setup::with(vec![refuel_track()], vec![profile]);
        setup
            .session
            .set_lane_entries(vec![driver(0), driver(1), LaneEntry::default()]);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.command_at(10_000, Command::Start).unwrap();
        setup.refuel_enter(0, 11_000);
        setup.refuel_exit(0, 14_000);
        let snapshot = setup.session.snapshot();
        let stops = |lane| {
            let standing = snapshot.standings.iter().find(|s| s.lane == lane);
            standing.map(|s| s.pit_stops)
        };
        assert_eq!((stops(0), stops(1)), (Some(0), Some(1)));
    }

    #[test]
    fn qualifying_one_at_a_time_without_drivers_runs_every_lane() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.qualifying.style = QualifyingStyle::OneAtATime { lane: 1 };
        let mut setup = with_profile(profile);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().qualifying.run, [0]);
    }

    #[test]
    fn qualifying_on_a_lane_the_track_does_not_have_is_refused() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.qualifying.style = QualifyingStyle::OneAtATime { lane: 5 };
        let mut setup = with_profile(profile);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        assert_eq!(
            setup.command_at(0, Command::Start),
            Err(SessionError::UnknownLane)
        );
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    }

    #[test]
    fn ending_a_run_is_only_for_qualifying() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.command_at(1, Command::EndRun),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn races_collect_announcements_until_they_are_taken() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        assert_eq!(
            setup.session.take_announcements(),
            [
                AnnouncementDto::RaceStarted,
                AnnouncementDto::LapCompleted {
                    lane: 0,
                    lap: 1,
                    time_ms: 4_000
                }
            ]
        );
        assert_eq!(setup.session.take_announcements(), []);
        setup.command_at(5_000, Command::Discard).unwrap();
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::RaceDiscarded]
        );
    }

    #[test]
    fn race_control_sets_up_the_next_race_once_one_is_over() {
        let mut setup = Setup::new(RaceMode::Laps(1));
        assert_eq!(
            setup.session.command(Command::BackToSetup),
            Err(SessionError::NotAllowed),
            "nothing to leave in setup"
        );
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.command_at(1_000, Command::BackToSetup),
            Err(SessionError::NotAllowed),
            "a running race is ended or discarded first"
        );
        setup.pass(0, 3_000);
        setup.pass(1, 3_500);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        setup.session.take_announcements();

        setup.command_at(5_000, Command::BackToSetup).unwrap();
        assert!(setup.session.in_setup());
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        assert_eq!(
            setup.session.take_announcements(),
            [],
            "the race was not abandoned"
        );
    }

    #[test]
    fn practice_and_qualifying_also_go_back_to_setup_once_over() {
        for kind in [SessionKind::Practice, SessionKind::Qualifying] {
            let mut setup = Setup::new(RaceMode::Laps(1));
            setup.session.select_kind(kind).unwrap();
            setup.command_at(0, Command::Start).unwrap();
            setup.command_at(1_000, Command::End).unwrap();
            setup.command_at(2_000, Command::BackToSetup).unwrap();
            assert!(setup.session.in_setup(), "{kind:?}");
        }
    }

    #[test]
    fn a_race_in_heats_goes_back_to_setup_once_over() {
        let mut setup = meeting(2, 5, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.command_at(1_000, Command::BackToSetup),
            Err(SessionError::NotAllowed)
        );
        setup.command_at(2_000, Command::End).unwrap();
        setup.command_at(3_000, Command::BackToSetup).unwrap();
        assert!(setup.session.in_setup());
    }

    #[test]
    fn the_end_of_a_time_race_is_announced_as_time_passes() {
        let mut setup = Setup::new(RaceMode::Time(Duration::from_secs(60)));
        setup.command_at(0, Command::Start).unwrap();
        setup.session.take_announcements();
        setup.at(60_100);
        setup.session.tick();
        assert_eq!(
            setup.session.take_announcements().first(),
            Some(&AnnouncementDto::TimeUp)
        );
    }

    fn entrant(id: i64) -> EntrantDto {
        EntrantDto {
            driver: DriverRef::named(id, &format!("Driver {id}"), "DRV"),
            car: Some(CarRef {
                id: id * 10,
                name: format!("Car {id}"),
                scale: None,
                photo: Some(format!("/api/cars/{id}/photo?v=1")),
            }),
            team: None,
            drivers: Vec::new(),
        }
    }

    fn rotation() -> MeetingFormat {
        MeetingFormat::Rotation {
            rotation: LaneRotation::Sequential,
        }
    }

    /// A session on a `lanes`-lane track whose race profile drives `laps`
    /// laps per heat in `format`, with `drivers` chosen in manual order.
    fn meeting(lanes: usize, laps: usize, format: MeetingFormat, drivers: &[i64]) -> Setup {
        let mut profile = race_profile("r", RaceMode::Laps(laps));
        profile.meeting = Some(format);
        let mut setup = Setup::with(vec![track_profile("a", lanes)], vec![profile]);
        setup
            .session
            .set_entrants(drivers.iter().copied().map(entrant).collect())
            .unwrap();
        setup.session.set_start_order(StartOrder::Manual).unwrap();
        setup
    }

    fn start_order(setup: &Setup) -> Vec<i64> {
        let snapshot = setup.session.snapshot();
        let meeting = snapshot.meeting.unwrap();
        meeting.entrants.iter().map(|e| e.driver.id).collect()
    }

    /// Who drives on each lane of every heat, by driver id.
    fn plan(snapshot: &Snapshot) -> Vec<Vec<(usize, i64)>> {
        let meeting = snapshot.meeting.as_ref().unwrap();
        meeting
            .heats
            .iter()
            .map(|heat| heat.seats.iter().map(|s| (s.lane, s.driver)).collect())
            .collect()
    }

    fn lane_drivers(snapshot: &Snapshot) -> Vec<Option<i64>> {
        snapshot
            .track
            .lanes
            .iter()
            .map(|lane| lane.driver.as_ref().map(|d| d.id))
            .collect()
    }

    fn laps_by_lane(snapshot: &Snapshot) -> Vec<(usize, usize)> {
        snapshot
            .standings
            .iter()
            .map(|s| (s.lane, s.laps))
            .collect()
    }

    /// A session with tracks "a", "b" and race profiles "x", "y".
    fn two_of_each() -> Setup {
        Setup::with(
            vec![track_profile("a", 2), track_profile("b", 4)],
            vec![
                race_profile("x", RaceMode::Laps(10)),
                race_profile("y", RaceMode::Laps(20)),
            ],
        )
    }

    #[test]
    fn the_series_choice_is_kept_with_the_setup_choices() {
        let mut before = two_of_each();
        let choice = SeriesChoice {
            series: 4,
            round: Some(9),
        };
        before.session.set_series_choice(Some(choice));
        let choices = before.session.setup_choices();
        assert_eq!(choices.series, Some(choice));
        assert_eq!(before.session.snapshot().series_choice, Some(choice));
        let json = serde_json::to_string(&choices).unwrap();
        let mut after = two_of_each();
        after
            .session
            .restore_choices(&serde_json::from_str(&json).unwrap(), Vec::new())
            .unwrap();
        assert_eq!(after.session.series_choice(), Some(choice));
        // Choices kept before there were series have none.
        let mut old: serde_json::Value = serde_json::from_str(&json).unwrap();
        old.as_object_mut().unwrap().remove("series");
        let old: SetupChoices = serde_json::from_value(old).unwrap();
        assert_eq!(old.series, None);
    }

    #[test]
    fn the_name_of_the_next_run_is_kept_with_the_setup_choices() {
        let mut before = two_of_each();
        before.session.name_next_run(Some("Club race".to_owned()));
        let choices = before.session.setup_choices();
        assert_eq!(choices.next_run_name.as_deref(), Some("Club race"));
        let json = serde_json::to_string(&choices).unwrap();
        let mut after = two_of_each();
        after
            .session
            .restore_choices(&serde_json::from_str(&json).unwrap(), Vec::new())
            .unwrap();
        assert_eq!(
            after.session.snapshot().next_run_name.as_deref(),
            Some("Club race")
        );
        // Choices kept before the name was shared have none; without one,
        // none is written.
        let mut old: serde_json::Value = serde_json::from_str(&json).unwrap();
        old.as_object_mut().unwrap().remove("next_run_name");
        let old: SetupChoices = serde_json::from_value(old).unwrap();
        assert_eq!(old.next_run_name, None);
        assert!(
            !serde_json::to_string(&old)
                .unwrap()
                .contains("next_run_name")
        );
        // A name no start would take is dropped.
        let mut long = choices.clone();
        long.next_run_name = Some("x".repeat(61));
        after.session.restore_choices(&long, Vec::new()).unwrap();
        assert_eq!(after.session.snapshot().next_run_name, None);
    }

    #[test]
    fn setup_choices_are_restored_after_a_restart() {
        let mut before = two_of_each();
        before.session.select_track("b").unwrap();
        before.session.select_race("y").unwrap();
        before.session.select_kind(SessionKind::Practice).unwrap();
        before
            .session
            .set_entrants(vec![entrant(3), entrant(1)])
            .unwrap();
        before.session.set_start_order(StartOrder::Random).unwrap();
        let choices = before.session.setup_choices();
        assert_eq!(choices.track, "b");
        assert_eq!(choices.race, "y");
        assert_eq!(choices.kind, SessionKind::Practice);
        assert_eq!(
            choices.entrants,
            [
                EntrantInput {
                    driver: 3,
                    car: Some(30),
                    team: None,
                    co_drivers: Vec::new()
                },
                EntrantInput {
                    driver: 1,
                    car: Some(10),
                    team: None,
                    co_drivers: Vec::new()
                }
            ]
        );
        assert_eq!(choices.order, StartOrder::Random);

        let mut after = two_of_each();
        after
            .session
            .restore_choices(&choices, vec![entrant(3), entrant(1)])
            .unwrap();
        // The same draw, not a new one.
        assert_eq!(after.session.setup_choices(), choices);
        let snapshot = after.session.snapshot();
        assert_eq!(snapshot.kind, SessionKind::Practice);
        assert_eq!(snapshot.track.lanes.len(), 4);
    }

    #[test]
    fn restored_choices_skip_what_is_gone() {
        let mut before = two_of_each();
        before.session.select_track("b").unwrap();
        before.session.select_race("y").unwrap();
        before
            .session
            .set_entrants(vec![entrant(1), entrant(2)])
            .unwrap();
        before.session.set_start_order(StartOrder::Random).unwrap();
        let mut choices = before.session.setup_choices();
        choices.track = "gone".into();

        // Driver 2 was deleted meanwhile.
        let mut after = two_of_each();
        after
            .session
            .restore_choices(&choices, vec![entrant(1)])
            .unwrap();
        let restored = after.session.setup_choices();
        assert_eq!(restored.track, "a");
        assert_eq!(restored.race, "y");
        assert_eq!(restored.entrants.len(), 1);
        // The remaining driver was drawn: no new draw.
        assert_eq!(restored.draw, choices.draw);
    }

    #[test]
    fn choices_are_restored_only_in_setup() {
        let mut setup = two_of_each();
        let choices = setup.session.setup_choices();
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.session.restore_choices(&choices, Vec::new()),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn without_a_meeting_the_snapshot_has_none() {
        let setup = Setup::new(RaceMode::Laps(10));
        assert_eq!(setup.session.snapshot().meeting, None);
    }

    #[test]
    fn a_race_in_heats_shows_its_plan_before_the_start() {
        let setup = meeting(2, 2, rotation(), &[1, 2, 3]);
        let snapshot = setup.session.snapshot();
        let meeting = snapshot.meeting.as_ref().unwrap();
        assert_eq!(
            meeting.format,
            MeetingFormatFile::Rotation {
                rotation: LaneRotationFile::Sequential
            }
        );
        assert_eq!(meeting.order, StartOrder::Manual);
        assert_eq!(meeting.current_heat, None);
        assert_eq!(start_order(&setup), [1, 2, 3]);
        assert_eq!(
            plan(&snapshot),
            [
                vec![(0, 1), (1, 2)],
                vec![(0, 3), (1, 1)],
                vec![(0, 2), (1, 3)]
            ]
        );
        // The lanes show who drives first.
        assert_eq!(lane_drivers(&snapshot), [Some(1), Some(2)]);
        assert_eq!(snapshot.track.lanes[0].car.as_ref().unwrap().id, 10);
    }

    #[test]
    fn a_race_in_heats_needs_drivers() {
        let mut setup = meeting(2, 2, rotation(), &[]);
        assert_eq!(
            setup.command_at(0, Command::Start),
            Err(SessionError::NoEntrants)
        );
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        // No run is left behind that a race evening or the log would take
        // for one under way.
        assert_eq!(setup.session.run_id(), None);
        assert!(setup.session.take_journal_changes().is_empty());
    }

    #[test]
    fn drivers_are_chosen_once_and_only_in_setup() {
        let mut setup = meeting(2, 2, rotation(), &[1, 2]);
        assert_eq!(
            setup.session.set_entrants(vec![entrant(1), entrant(1)]),
            Err(SessionError::NotAllowed)
        );
        assert_eq!(start_order(&setup), [1, 2]);
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.session.set_entrants(vec![entrant(3)]),
            Err(SessionError::NotAllowed)
        );
        assert_eq!(
            setup.session.set_start_order(StartOrder::Random),
            Err(SessionError::NotAllowed)
        );
        assert_eq!(
            setup.session.draw_start_order(),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn a_random_start_order_stays_until_drawn_again() {
        let mut setup = meeting(2, 2, rotation(), &[1, 2, 3, 4, 5, 6]);
        setup.session.set_start_order(StartOrder::Random).unwrap();
        let drawn = start_order(&setup);
        let mut sorted = drawn.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, [1, 2, 3, 4, 5, 6]);
        assert_eq!(start_order(&setup), drawn, "the draw stays");
        // A new driver joins the draw; everyone is still there.
        let mut entrants: Vec<_> = drawn.iter().copied().map(entrant).collect();
        entrants.push(entrant(7));
        setup.session.set_entrants(entrants).unwrap();
        let mut sorted = start_order(&setup);
        sorted.sort_unstable();
        assert_eq!(sorted, [1, 2, 3, 4, 5, 6, 7]);
        setup.session.draw_start_order().unwrap();
        assert_eq!(start_order(&setup).len(), 7);
        assert_eq!(
            setup.session.snapshot().meeting.unwrap().order,
            StartOrder::Random
        );
    }

    #[test]
    fn the_start_order_can_come_from_the_last_qualifying() {
        let mut setup = meeting(2, 2, rotation(), &[3, 1, 2]);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup
            .session
            .set_start_order(StartOrder::Qualifying)
            .unwrap();
        // No qualifying yet: the chosen order.
        assert!(!setup.session.snapshot().meeting.unwrap().qualifying_result);
        assert_eq!(start_order(&setup), [3, 1, 2]);

        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 5_000);
        setup.pass(1, 4_000);
        setup.command_at(6_000, Command::End).unwrap();
        setup.command_at(7_000, Command::Discard).unwrap();
        setup.session.select_kind(SessionKind::Race).unwrap();

        // Lane 1 (driver 2) was faster than lane 0 (driver 1); driver 3
        // did not qualify and goes last.
        assert!(setup.session.snapshot().meeting.unwrap().qualifying_result);
        assert_eq!(start_order(&setup), [2, 1, 3]);
    }

    #[test]
    fn a_race_in_heats_runs_heat_by_heat() {
        let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.kind, SessionKind::Race);
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.meeting.as_ref().unwrap().current_heat, Some(0));
        assert_eq!(lane_drivers(&snapshot), [Some(1), Some(2)]);

        setup.pass(1, 3_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.standings[0].lane, 1);
        assert!(snapshot.standings[0].finished);
        setup.pass(0, 3_500);

        // Between heats: the last heat stays on show until the next starts
        // (or the start lights count down to it).
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
        assert_eq!(snapshot.elapsed_ms, 0);
        let meeting = snapshot.meeting.as_ref().unwrap();
        assert_eq!(meeting.current_heat, Some(1));
        assert!(meeting.heats[0].driven);
        assert_eq!(lane_drivers(&snapshot), [Some(1), Some(2)]);
        assert_eq!(laps_by_lane(&snapshot), [(1, 1), (0, 1)]);
        assert!(snapshot.standings.iter().all(|s| s.finished));
        let overall: Vec<_> = meeting
            .standings
            .iter()
            .map(|s| (s.driver, s.laps))
            .collect();
        assert_eq!(overall, [(2, 1), (1, 1), (3, 0)]);

        setup.command_at(10_000, Command::Start).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(lane_drivers(&snapshot), [Some(3), Some(1)]);
        assert_eq!(laps_by_lane(&snapshot), [(0, 0), (1, 0)]);
        setup.pass(0, 13_000);
        setup.pass(1, 14_000);
        setup.command_at(20_000, Command::Start).unwrap();
        setup.pass(0, 23_000);
        setup.pass(1, 24_000);

        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Over);
        let meeting = snapshot.meeting.unwrap();
        assert_eq!(meeting.current_heat, None);
        let overall: Vec<_> = meeting
            .standings
            .iter()
            .map(|s| (s.driver, s.laps, s.time_ms, s.heats))
            .collect();
        assert_eq!(
            overall,
            [(2, 2, 6_000, 2), (3, 2, 7_000, 2), (1, 2, 7_500, 2)]
        );
        assert_eq!(meeting.rounds.len(), 1);
        assert_eq!(meeting.rounds[0].round, RoundDto::Heats);
    }

    // --- Tournament brackets ------------------------------------------------

    /// Drivers 1, 2, 3 in a bracket of one lap per run on three lanes:
    /// driver 1 has a bye, 2 v 3 is driven on lanes 1 and 2, lane 3 stays
    /// unused. Driver 3 wins the duel (6.5 s against 7 s).
    fn bracket_after_its_first_duel() -> Setup {
        let mut setup = meeting(3, 1, MeetingFormat::Bracket, &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(1, 4_000);
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(0, 12_500);
        setup.pass(1, 14_000);
        setup
    }

    #[test]
    fn a_bracket_shows_its_duels_and_leaves_an_odd_lane_unused() {
        let mut setup = meeting(3, 1, MeetingFormat::Bracket, &[1, 2, 3]);
        let snapshot = setup.session.snapshot();
        let bracket = snapshot.meeting.as_ref().unwrap().bracket.clone().unwrap();
        assert_eq!(bracket.unused_lane, Some(2));
        assert!(
            bracket.unused_lane_off,
            "the simulator has a relay per lane"
        );
        assert_eq!(bracket.rounds, 2);
        assert_eq!(
            plan(&snapshot),
            [vec![(0, 2), (1, 3)], vec![(0, 3), (1, 2)]]
        );
        assert_eq!(bracket.duels[0].sides[1], DuelSideDto::Bye);
        assert_eq!(bracket.duels[0].winner, Some(0));
        assert!(snapshot.power_cut.is_empty(), "not in setup");
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().power_cut, [2]);
        setup.pass(2, 3_000);
        setup.pass(0, 3_000);
        setup.pass(1, 4_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
        assert_eq!(snapshot.power_cut, [2], "also between duels");
        assert_eq!(
            meeting(2, 1, MeetingFormat::Bracket, &[1, 2])
                .session
                .snapshot()
                .meeting
                .unwrap()
                .bracket
                .unwrap()
                .unused_lane,
            None
        );
    }

    #[test]
    fn a_bracket_is_driven_to_its_final_and_saved_with_its_duels() {
        let mut setup = bracket_after_its_first_duel();
        let snapshot = setup.session.snapshot();
        // The final: driver 1 against driver 3.
        assert_eq!(
            plan(&snapshot)[2..],
            [vec![(0, 1), (1, 3)], vec![(0, 3), (1, 1)]]
        );
        let bracket = snapshot.meeting.unwrap().bracket.unwrap();
        assert_eq!(bracket.duels[1].winner, Some(1));
        assert_eq!(
            bracket.duels[1].sides[1],
            DuelSideDto::Entrant {
                driver: 3,
                seed: 3,
                laps: 2,
                time_ms: 6_500,
                disqualified: false,
            }
        );
        setup.command_at(20_000, Command::Start).unwrap();
        setup.pass(0, 23_000);
        setup.pass(1, 24_000);
        setup.command_at(30_000, Command::Start).unwrap();
        setup.session.take_announcements();
        setup.pass(0, 33_000);
        setup.pass(1, 33_500);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Over);
        assert!(snapshot.power_cut.is_empty());
        let places: Vec<_> = snapshot
            .meeting
            .unwrap()
            .standings
            .iter()
            .map(|s| (s.driver, s.place.map(|p| (p.from, p.to))))
            .collect();
        assert_eq!(
            places,
            [(1, Some((1, 1))), (3, Some((2, 2))), (2, Some((3, 3)))]
        );
        let winner = setup
            .session
            .take_announcements()
            .into_iter()
            .find_map(|e| match e {
                AnnouncementDto::MeetingOver { winner } => Some(winner.map(|d| d.id)),
                _ => None,
            });
        assert_eq!(winner, Some(Some(1)));
        let (saved, _) = results(&mut setup);
        let heats = saved.iter().filter(|r| r.kind == ResultKind::Heat);
        assert!(
            heats
                .clone()
                .all(|r| r.heat.unwrap().round == slotpilot_store::ResultRound::Bracket)
        );
        assert_eq!(heats.count(), 4);
        let overall = saved
            .iter()
            .find(|r| r.kind == ResultKind::Meeting)
            .unwrap();
        assert_eq!(overall.ranking, slotpilot_store::ResultRanking::Bracket);
        let order: Vec<_> = overall
            .entries
            .iter()
            .map(|e| e.driver.as_ref().unwrap().id)
            .collect();
        assert_eq!(order, [1, 3, 2]);
        let bracket = overall.bracket.as_ref().unwrap();
        assert_eq!(bracket.duels.len(), 4);
        assert_eq!(bracket.duels[2].heats, [3, 4]);
        assert_eq!(bracket.duels[2].winner, Some(0));
        assert!(bracket.duels[3].third_place);
        assert_eq!(bracket.duels[3].heats, Vec::<usize>::new());
        let podium = setup.session.snapshot().podium.unwrap();
        assert_eq!(podium.entries[0].driver.as_ref().map(|d| d.id), Some(1));
    }

    #[test]
    fn a_bracket_under_way_survives_a_crash() {
        let mut before = bracket_after_its_first_duel();
        let mut journal = Vec::new();
        before.command_at(20_000, Command::Start).unwrap();
        before.pass(0, 23_000);
        journal_of(&mut before, &mut journal);
        let mut after = meeting(3, 1, MeetingFormat::Bracket, &[1, 2, 3]);
        after.session.offer_recovery(journal, Some(23_500));
        after.session.recover().unwrap();
        let a = before.session.snapshot();
        let b = after.session.snapshot();
        assert_eq!(plan(&a), plan(&b));
        assert_eq!(
            a.meeting.unwrap().bracket,
            b.meeting.as_ref().unwrap().bracket
        );
        assert_eq!(b.power_cut, [2]);
    }

    #[test]
    fn the_end_of_the_last_heat_names_the_overall_winner() {
        let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 3_000);
        setup.pass(0, 3_500);
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(0, 13_000);
        setup.pass(1, 14_000);
        setup.command_at(20_000, Command::Start).unwrap();
        setup.session.take_announcements();
        setup.pass(0, 23_000);
        setup.pass(1, 24_000);

        let events = setup.session.take_announcements();
        // Same heats as in `a_race_in_heats_runs_heat_by_heat`: driver 2
        // wins overall, while driver 3 wins the last heat.
        let winner = events.iter().find_map(|e| match e {
            AnnouncementDto::MeetingOver { winner } => Some(winner.as_ref().map(|d| d.id)),
            _ => None,
        });
        assert_eq!(winner, Some(Some(2)), "{events:?}");
        assert!(!events.iter().any(|e| matches!(
            e,
            AnnouncementDto::RaceOver { .. } | AnnouncementDto::HeatOver { .. }
        )));
    }

    #[test]
    fn passes_between_heats_and_after_the_last_announce_nothing() {
        let mut setup = meeting(2, 1, rotation(), &[1, 2]);
        let mut journal = Vec::new();
        let ends = |setup: &mut Setup| -> Vec<AnnouncementDto> {
            let mut events = setup.session.take_announcements();
            events.retain(|e| {
                matches!(
                    e,
                    AnnouncementDto::HeatOver { .. } | AnnouncementDto::MeetingOver { .. }
                )
            });
            events
        };
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 3_000);
        setup.pass(0, 3_500);
        assert_eq!(ends(&mut setup), [AnnouncementDto::HeatOver { heat: 1 }]);
        let log = log_of(&setup);
        // The cars roll on over the line.
        for (lane, at) in [(0, 6_000), (1, 6_500), (0, 9_000)] {
            setup.pass(lane, at);
            assert_eq!(setup.session.take_announcements(), []);
        }
        assert_eq!(log_of(&setup), log);

        // Replayed, the passes leave the same race.
        journal_of(&mut setup, &mut journal);
        let mut after = meeting(2, 1, rotation(), &[1, 2]);
        after.session.offer_recovery(journal, Some(9_000));
        after.session.recover().unwrap();
        assert_eq!(after.session.snapshot(), setup.session.snapshot());
        assert_eq!(log_of(&after), log);
        assert_eq!(after.session.take_announcements(), []);

        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(0, 13_000);
        assert_eq!(ends(&mut setup), []);
        setup.pass(1, 14_000);
        let end = ends(&mut setup);
        assert!(
            matches!(end[..], [AnnouncementDto::MeetingOver { .. }]),
            "{end:?}"
        );
        for (lane, at) in [(0, 16_000), (1, 17_000)] {
            setup.pass(lane, at);
            assert_eq!(setup.session.take_announcements(), []);
        }
    }

    #[test]
    fn a_penalty_or_correction_that_ends_a_heat_announces_its_end_once() {
        let ends = |setup: &mut Setup| -> Vec<AnnouncementDto> {
            let mut events = setup.session.take_announcements();
            events.retain(|e| {
                matches!(
                    e,
                    AnnouncementDto::HeatOver { .. } | AnnouncementDto::MeetingOver { .. }
                )
            });
            events
        };
        let mut setup = meeting(2, 2, rotation(), &[1, 2]);
        let mut journal = Vec::new();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 1_500);
        setup.pass(1, 3_000);
        give(&mut setup, 3_200, 1, PenaltyDto::Time { time_ms: 1_000 });
        assert_eq!(ends(&mut setup), [], "driver 1 still races");
        // The last driver still racing is disqualified.
        give(&mut setup, 3_500, 0, PenaltyDto::Disqualified);
        assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
        assert_eq!(ends(&mut setup), [AnnouncementDto::HeatOver { heat: 1 }]);
        // Another penalty for the heat driven ends nothing.
        give(&mut setup, 4_000, 1, PenaltyDto::Disqualified);
        assert_eq!(ends(&mut setup), []);

        // Replayed, the log is the same.
        journal_of(&mut setup, &mut journal);
        let mut after = meeting(2, 2, rotation(), &[1, 2]);
        after.session.offer_recovery(journal, Some(4_000));
        after.session.recover().unwrap();
        assert_eq!(after.session.snapshot(), setup.session.snapshot());
        assert_eq!(log_of(&after), log_of(&setup));

        // The last heat, over by a correction that finds a missed lap: the
        // end of the whole race.
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(0, 11_500);
        setup.pass(1, 12_800);
        setup.pass(0, 13_000);
        assert_eq!(ends(&mut setup), []);
        correct(&mut setup, 14_000, 1, CorrectionDto::SplitLap { lap: 1 });
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        let end = ends(&mut setup);
        assert!(
            matches!(end[..], [AnnouncementDto::MeetingOver { .. }]),
            "{end:?}"
        );
    }

    #[test]
    fn passes_after_any_other_run_announce_nothing() {
        // One lap each; qualifying one at a time has two runs.
        let mut profile = race_profile("r", RaceMode::Laps(1));
        profile.qualifying = QualifyingSettings {
            length: QualifyingLength::Laps(1),
            style: QualifyingStyle::OneAtATime { lane: 0 },
        };
        profile.practice.end = PracticeEnd::TimeLimit(Duration::from_secs(5));
        for kind in [
            SessionKind::Practice,
            SessionKind::Qualifying,
            SessionKind::Race,
        ] {
            let mut setup = with_profile(profile.clone());
            setup.session.set_lane_entries(vec![driver(0), driver(1)]);
            setup.session.select_kind(kind).unwrap();
            setup.command_at(0, Command::Start).unwrap();
            setup.pass(0, 3_000);
            if kind == SessionKind::Qualifying {
                assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
                assert!(!setup.session.take_announcements().is_empty());
                setup.pass(0, 6_000);
                assert_eq!(setup.session.take_announcements(), []);
                setup.command_at(7_000, Command::Start).unwrap();
                setup.pass(0, 10_000);
            } else {
                setup.pass(1, 10_000);
            }
            // Practice ends with the first pass after its time.
            setup.pass(0, 11_000);
            setup.pass(1, 11_500);
            assert_eq!(setup.session.snapshot().state, RaceStatus::Over, "{kind:?}");
            setup.session.take_announcements();
            setup.pass(0, 14_000);
            setup.pass(1, 14_500);
            assert_eq!(setup.session.take_announcements(), [], "{kind:?}");
        }
    }

    #[test]
    fn ending_a_race_in_heats_early_names_the_overall_winner() {
        let mut setup = meeting(2, 5, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 3_000);
        setup.session.take_announcements();
        setup.command_at(4_000, Command::End).unwrap();
        let events = setup.session.take_announcements();
        assert!(
            events.iter().any(
                |e| matches!(e, AnnouncementDto::MeetingOver { winner: Some(d) } if d.id == 2)
            ),
            "{events:?}"
        );
    }

    #[test]
    fn race_control_ends_or_discards_a_heat_and_ends_the_race() {
        let mut setup = meeting(2, 5, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.command_at(4_000, Command::Pause).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        setup.command_at(5_000, Command::Resume).unwrap();
        setup.command_at(6_000, Command::EndRun).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
        assert_eq!(snapshot.meeting.as_ref().unwrap().current_heat, Some(1));
        assert_eq!(
            setup.command_at(6_000, Command::DiscardHeat),
            Err(SessionError::NotAllowed)
        );

        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(0, 13_000);
        setup.command_at(14_000, Command::DiscardHeat).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
        let meeting = snapshot.meeting.as_ref().unwrap();
        assert_eq!(meeting.current_heat, Some(1), "the heat is driven again");
        assert!(!meeting.heats[1].driven);
        let laps: Vec<_> = meeting
            .standings
            .iter()
            .map(|s| (s.driver, s.laps))
            .collect();
        assert_eq!(laps, [(1, 1), (2, 0), (3, 0)]);

        setup.command_at(20_000, Command::End).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        assert_eq!(
            setup.command_at(21_000, Command::Start),
            Err(SessionError::NotAllowed)
        );
        setup.command_at(22_000, Command::Discard).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    }

    #[test]
    fn restarting_a_race_in_heats_begins_with_the_first_heat() {
        let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(1, 3_000);
        setup.command_at(5_000, Command::Restart).unwrap();
        // Back to setup with the same drivers; race control starts again.
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        assert_eq!(start_order(&setup), [1, 2, 3]);
        setup.session.take_announcements();
        setup.command_at(6_000, Command::Start).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.meeting.unwrap().current_heat, Some(0));
        assert!(
            setup
                .session
                .take_announcements()
                .contains(&AnnouncementDto::RaceRestarted)
        );
    }

    #[test]
    fn the_best_of_the_heats_drive_the_final() {
        let format = MeetingFormat::HeatsAndFinal {
            seeding: GroupSeeding::Consecutive,
            heat_rotation: None,
            finalists: None,
            final_rotation: None,
        };
        let mut setup = meeting(2, 1, format, &[1, 2, 3, 4]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(1, 4_000);
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(1, 12_500);
        setup.pass(0, 13_500);
        let snapshot = setup.session.snapshot();
        let meeting = snapshot.meeting.as_ref().unwrap();
        assert_eq!(meeting.heats.len(), 3);
        assert_eq!(meeting.heats[2].round, RoundDto::Final);
        // Driver 4 (2.5 s) and driver 1 (3 s) reach the final.
        assert_eq!(plan(&snapshot)[2], [(0, 4), (1, 1)]);
        assert_eq!(meeting.rounds.len(), 2);
        assert_eq!(meeting.rounds[1].round, RoundDto::Final);
        let finalists: Vec<_> = meeting
            .standings
            .iter()
            .map(|s| (s.driver, s.finalist))
            .collect();
        assert_eq!(finalists, [(4, true), (1, true), (3, false), (2, false)]);
    }

    #[test]
    fn heat_announcements_name_track_lanes() {
        let mut setup = meeting(3, 1, rotation(), &[1, 2]);
        let snapshot = setup.session.snapshot();
        // In the second heat, the drivers sit on other lanes than the
        // first lanes of the track.
        let second = plan(&snapshot)[1].clone();
        let last_lane = second.last().unwrap().0;
        assert_eq!(second.len(), 2);
        assert_ne!(last_lane, 1);

        setup.command_at(0, Command::Start).unwrap();
        for (lane, _) in plan(&snapshot)[0].clone() {
            setup.pass(lane, 3_000);
        }
        let events = setup.session.take_announcements();
        assert!(events.contains(&AnnouncementDto::HeatOver { heat: 1 }));
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, AnnouncementDto::RaceOver { .. })),
            "a heat is not the end of the race: {events:?}"
        );
        setup.command_at(10_000, Command::Start).unwrap();
        // One lap per heat: everybody is on the final lap from the start.
        assert_eq!(
            setup.session.take_announcements(),
            [
                AnnouncementDto::RaceStarted,
                AnnouncementDto::FinalLap { lane: 1 },
                AnnouncementDto::FinalLap { lane: last_lane },
            ]
        );
        setup.pass(last_lane, 13_000);
        assert_eq!(
            setup.session.take_announcements(),
            [
                AnnouncementDto::LapCompleted {
                    lane: last_lane,
                    lap: 1,
                    time_ms: 3_000
                },
                AnnouncementDto::Finished {
                    lane: last_lane,
                    position: 1
                },
            ]
        );
        setup.command_at(14_000, Command::DiscardHeat).unwrap();
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::HeatDiscarded { heat: 2 }]
        );
    }

    struct Setup {
        session: Session,
        sim: Simulator,
        events: std::sync::mpsc::Receiver<TrackEvent>,
        time: Arc<Mutex<Duration>>,
    }

    impl Setup {
        /// A session with a two-lane track and a race in `mode`.
        fn new(mode: RaceMode) -> Self {
            Self::with(vec![track_profile("a", 2)], vec![race_profile("r", mode)])
        }

        fn with(tracks: Vec<TrackProfile>, races: Vec<RaceProfile>) -> Self {
            let time = Arc::new(Mutex::new(Duration::ZERO));
            let reader = time.clone();
            let (sim, connection) =
                Simulator::with_clock(8, Arc::new(move || *reader.lock().unwrap()));
            let mut session =
                Session::new(main_device(connection.controller), tracks, races).unwrap();
            // What depends on the wall clock shows at once, not only when
            // a second begins at the wrong moment.
            session.wall_clock = ticking_clock;
            Setup {
                session,
                sim,
                events: connection.events,
                time,
            }
        }

        fn at(&self, millis: u64) -> &Self {
            *self.time.lock().unwrap() = Duration::from_millis(millis);
            self
        }

        /// A pass on `lane` at `millis`, delivered to the session.
        fn pass(&mut self, lane: usize, millis: u64) {
            self.at(millis);
            self.sim.pass(lane).unwrap();
            let event = self.events.try_recv().unwrap();
            self.session.track_event(event);
        }

        /// The car on `lane` leaves the sensor at `millis`.
        fn leave(&mut self, lane: usize, millis: u64) {
            self.at(millis);
            self.sim.leave(lane).unwrap();
            let event = self.events.try_recv().unwrap();
            self.session.track_event(event);
        }

        fn take_result_changes_and_announcements(&mut self) {
            self.session.take_result_changes();
            self.session.take_announcements();
        }

        fn command_at(&mut self, millis: u64, command: Command) -> Result<(), SessionError> {
            self.at(millis);
            self.session.command(command)
        }

        fn laps(&self) -> Vec<(usize, usize)> {
            let snapshot = self.session.snapshot();
            snapshot
                .standings
                .iter()
                .map(|s| (s.lane, s.laps))
                .collect()
        }
    }

    fn fuel_profile() -> RaceProfile {
        let mut profile = race_profile("fuel", RaceMode::Laps(50));
        profile.rules.fuel = Some(slotpilot_core::FuelRules {
            consumption_per_lap: 45.0,
            low_level: 20.0,
            reminders: vec![20, 10, 5],
            refuelling: slotpilot_core::Refuelling::Rate { per_second: 10.0 },
            delay: Duration::from_secs(1),
            empty_tank: slotpilot_core::EmptyTank::LapsDoNotCount,
            carry_between_heats: true,
        });
        profile
    }

    #[test]
    fn practice_uses_fuel_too_and_refuels_at_a_stop() {
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![fuel_profile()]);
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        let percent = |setup: &Setup| {
            let snapshot = setup.session.snapshot();
            let standing = snapshot.standings.iter().find(|s| s.lane == 0);
            standing.and_then(|s| s.fuel).map(|fuel| fuel.percent)
        };
        assert_eq!(percent(&setup), Some(100));
        setup.pass(0, 4_000);
        setup.leave(0, 4_010);
        setup.pass(0, 8_000);
        assert_eq!(percent(&setup), Some(10));
        let events = setup.session.take_announcements();
        assert!(events.contains(&AnnouncementDto::FuelLow {
            lane: 0,
            percent: 10
        }));
        // 1 s of delay, then 2 s at 10 % a second.
        setup.leave(0, 11_000);
        assert_eq!(percent(&setup), Some(30));
        setup.at(15_000);
        assert_eq!(percent(&setup), Some(30));
        // Qualifying stays without fuel.
        setup.command_at(16_000, Command::Discard).unwrap();
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(17_000, Command::Start).unwrap();
        assert_eq!(percent(&setup), None);
    }

    #[test]
    fn a_race_with_fuel_shows_the_tanks_and_announces_an_empty_one() {
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![fuel_profile()]);
        assert!(setup.session.snapshot().fuel);
        setup.command_at(0, Command::Start).unwrap();
        let tank = |setup: &Setup, lane: usize| {
            let snapshot = setup.session.snapshot();
            snapshot
                .standings
                .iter()
                .find(|s| s.lane == lane)
                .and_then(|s| s.fuel)
        };
        assert_eq!(tank(&setup, 0).map(|f| f.percent), Some(100));
        // 45 % a lap: three laps on a full tank, the last empties it.
        assert_eq!(tank(&setup, 0).map(|f| f.laps_left), Some(3));
        for at in [4_000, 8_000, 12_000] {
            setup.pass(0, at);
            setup.leave(0, at + 10);
        }
        let fuel = tank(&setup, 0).unwrap();
        assert!(fuel.empty);
        assert_eq!(fuel.percent, 0);
        assert_eq!(fuel.laps_left, 0);
        let events = setup.session.take_announcements();
        assert!(events.contains(&AnnouncementDto::FuelLow {
            lane: 0,
            percent: 10
        }));
        assert!(events.contains(&AnnouncementDto::FuelEmpty { lane: 0 }));
        // The fourth lap was driven on an empty tank and does not count;
        // the car stays on the sensor and refuels.
        setup.pass(0, 16_000);
        assert_eq!(setup.laps()[0], (0, 3));
        setup.at(18_000);
        let fuel = tank(&setup, 0).unwrap();
        assert!(fuel.refuelling);
        assert_eq!(fuel.percent, 10);
    }

    #[test]
    fn a_session_needs_profiles() {
        let (_sim, connection) = Simulator::new(2);
        let controller = connection.controller;
        let none = Session::new(
            main_device(controller.clone()),
            vec![],
            vec![race_profile("r", RaceMode::Laps(1))],
        );
        assert!(matches!(none, Err(SessionError::NoProfiles)));
        let none = Session::new(main_device(controller), vec![track_profile("a", 2)], vec![]);
        assert!(matches!(none, Err(SessionError::NoProfiles)));
    }

    #[test]
    fn the_devices_go_by_the_ids_of_the_chosen_track() {
        let (_sim, connection) = Simulator::new(2);
        let mut due = track_profile("b", 2);
        let due_id = slotpilot_store::DeviceId::new("due").unwrap();
        due.devices[0].id = due_id;
        let mut session = Session::new(
            main_device(connection.controller),
            vec![track_profile("a", 2), due],
            vec![race_profile("r", RaceMode::Laps(1))],
        )
        .unwrap();
        let simulator = slotpilot_store::DeviceId::new("simulator").unwrap();
        let (_, other) = Simulator::new(2);
        assert!(session.attach_device(simulator, other.controller.clone()));
        session.select_track("b").unwrap();
        // A device of the track chosen before is not taken any more.
        assert!(!session.attach_device(simulator, other.controller.clone()));
        assert!(session.attach_device(due_id, other.controller));
    }

    #[test]
    fn a_new_session_waits_for_the_start_and_lists_every_lane() {
        let setup = Setup::new(RaceMode::Laps(10));
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Setup);
        assert_eq!(snapshot.mode, Mode::Laps { laps: 10 });
        assert_eq!(snapshot.elapsed_ms, 0);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    }

    #[test]
    fn snapshot_shows_who_drives_on_each_lane() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        let anna = DriverRef {
            photo: Some("/api/drivers/7/photo?v=1".into()),
            ..DriverRef::named(7, "Anna", "ANN")
        };
        let car = CarRef {
            id: 3,
            name: "GT3".into(),
            scale: Some(24),
            photo: Some("/api/cars/3/photo?v=1".into()),
        };
        // An entry for every possible lane; the track has two.
        let mut entries = vec![LaneEntry::default(); 8];
        entries[1] = LaneEntry {
            driver: Some(anna.clone()),
            car: Some(car.clone()),
            team: None,
            drivers: Vec::new(),
        };
        setup.session.set_lane_entries(entries);
        let lanes = setup.session.snapshot().track.lanes;
        assert_eq!(lanes.len(), 2);
        assert_eq!((&lanes[0].driver, &lanes[0].car), (&None, &None));
        assert_eq!((&lanes[1].driver, &lanes[1].car), (&Some(anna), &Some(car)));

        // Fewer entries than lanes: the rest have nobody.
        setup.session.set_lane_entries(Vec::new());
        assert_eq!(setup.session.snapshot().track.lanes[1].driver, None);
    }

    #[test]
    fn a_lane_has_the_scale_of_the_race_profile_else_of_its_car() {
        let car = |scale| LaneEntry {
            car: Some(CarRef {
                id: 3,
                name: "GT3".into(),
                scale,
                photo: None,
            }),
            ..LaneEntry::default()
        };
        let scales = |setup: &mut Setup, entries| {
            setup.session.set_lane_entries(entries);
            let lanes = setup.session.snapshot().track.lanes;
            lanes.iter().map(|lane| lane.scale).collect::<Vec<_>>()
        };

        let mut setup = Setup::new(RaceMode::Laps(10));
        let entries = vec![car(Some(24)), car(None)];
        assert_eq!(scales(&mut setup, entries.clone()), [Some(24), None]);

        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.scale = Some(32);
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
        assert_eq!(scales(&mut setup, entries), [Some(32), Some(32)]);
        assert_eq!(scales(&mut setup, Vec::new()), [Some(32), Some(32)]);
    }

    #[test]
    fn snapshot_describes_the_chosen_profiles_and_the_choice() {
        let setup = Setup::with(
            vec![track_profile("a", 2), track_profile("b", 4)],
            vec![race_profile("r", RaceMode::Laps(10))],
        );
        let snapshot = setup.session.snapshot();
        assert_eq!(
            snapshot.track,
            TrackDto {
                id: "a".into(),
                name: "Track a".into(),
                logo: None,
                lanes: vec![
                    LaneDto {
                        name: Some("Left".into()),
                        color: "#000000".into(),
                        driver: None,
                        car: None,
                        refuel: RefuelDto::StartFinish,
                        length_cm: Some(1_235),
                        scale: None,
                        team: None,
                        drivers: Vec::new(),
                        green_in_ms: None,
                    },
                    LaneDto {
                        name: None,
                        color: "#000001".into(),
                        driver: None,
                        car: None,
                        refuel: RefuelDto::StartFinish,
                        length_cm: None,
                        scale: None,
                        team: None,
                        drivers: Vec::new(),
                        green_in_ms: None,
                    },
                ],
                power_relays: true,
                chaos_buttons: true,
            }
        );
        assert_eq!(
            snapshot.race_profile,
            ProfileRef {
                id: "r".into(),
                name: "Race r".into()
            }
        );
        let profiles = setup.session.status_now().profiles;
        let tracks: Vec<_> = profiles.tracks.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(tracks, ["a", "b"]);
        assert_eq!(profiles.races.len(), 1);
    }

    #[test]
    fn profiles_are_chosen_before_the_start() {
        let mut setup = Setup::with(
            vec![track_profile("a", 2), track_profile("b", 4)],
            vec![
                race_profile("short", RaceMode::Laps(10)),
                race_profile("timed", RaceMode::Time(Duration::from_secs(300))),
            ],
        );
        assert_eq!(setup.session.select_track("b"), Ok(()));
        assert_eq!(setup.session.select_race("timed"), Ok(()));
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.track.id, "b");
        assert_eq!(snapshot.standings.len(), 4);
        assert_eq!(
            snapshot.mode,
            Mode::Time {
                duration_ms: 300_000
            }
        );
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(3, 4_000);
        assert_eq!(setup.session.snapshot().standings[0].lane, 3);
    }

    #[test]
    fn unknown_profiles_cannot_be_chosen() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        assert_eq!(
            setup.session.select_track("x"),
            Err(SessionError::UnknownProfile)
        );
        assert_eq!(
            setup.session.select_race("x"),
            Err(SessionError::UnknownProfile)
        );
    }

    #[test]
    fn profiles_cannot_change_once_a_race_exists() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.session.select_track("a"),
            Err(SessionError::NotAllowed)
        );
        assert_eq!(
            setup.session.select_race("r"),
            Err(SessionError::NotAllowed)
        );
        assert_eq!(
            setup.session.set_profiles(
                vec![track_profile("a", 2)],
                vec![race_profile("r", RaceMode::Laps(3))]
            ),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn reloaded_profiles_keep_the_choice_if_it_still_exists() {
        let mut setup = Setup::with(
            vec![track_profile("a", 2), track_profile("b", 4)],
            vec![race_profile("r", RaceMode::Laps(10))],
        );
        setup.session.select_track("b").unwrap();
        assert_eq!(setup.session.chosen_profiles(), ("b", "r"));
        let reloaded = setup.session.set_profiles(
            vec![track_profile("a", 2), track_profile("b", 3)],
            vec![race_profile("s", RaceMode::Laps(5))],
        );
        assert_eq!(reloaded, Ok(()));
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.track.id, "b");
        assert_eq!(
            snapshot.track.lanes.len(),
            3,
            "the reloaded content is used"
        );
        assert_eq!(
            snapshot.race_profile.id, "s",
            "a vanished choice falls back to the first"
        );
        assert_eq!(setup.session.chosen_profiles(), ("b", "s"));
    }

    #[test]
    fn reloading_without_profiles_is_refused_and_keeps_the_old_ones() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        assert_eq!(
            setup
                .session
                .set_profiles(vec![], vec![race_profile("s", RaceMode::Laps(5))]),
            Err(SessionError::NoProfiles)
        );
        assert_eq!(setup.session.snapshot().race_profile.id, "r");
    }

    #[test]
    fn passes_before_the_start_are_ignored() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.pass(0, 4_000);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    }

    #[test]
    fn passes_on_lanes_the_track_does_not_have_are_ignored() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(5, 4_000);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    }

    #[test]
    fn the_race_starts_at_the_controller_time() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        assert_eq!(setup.command_at(10_000, Command::Start), Ok(()));
        setup.pass(0, 14_000);
        setup.at(15_500);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.elapsed_ms, 5_500);
        let leader = &snapshot.standings[0];
        assert_eq!((leader.lane, leader.laps), (0, 1));
        assert_eq!(leader.last_lap_ms, Some(4_000));
        assert_eq!(leader.best_lap_ms, Some(4_000));
        assert_eq!(snapshot.standings[1].gap, Some(GapDto::Laps { laps: 1 }));
    }

    #[test]
    fn gaps_on_the_same_lap_are_times() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 4_700);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.standings[1].gap, Some(GapDto::Time { ms: 700 }));
    }

    #[test]
    fn commands_that_do_not_fit_are_refused() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        for command in [
            Command::Pause,
            Command::Resume,
            Command::End,
            Command::Discard,
            Command::Restart,
        ] {
            assert_eq!(
                setup.command_at(0, command),
                Err(SessionError::NotAllowed),
                "{command:?}"
            );
        }
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.command_at(1, Command::Start),
            Err(SessionError::NotAllowed)
        );
        assert_eq!(
            setup.command_at(1, Command::Resume),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn race_control_pauses_resumes_and_ends() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.command_at(1_000, Command::Pause).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        setup.command_at(2_000, Command::Resume).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        setup.pass(1, 4_000);
        setup.command_at(5_000, Command::End).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Over);
        assert_eq!(snapshot.standings[0].lane, 1);
        assert!(!snapshot.standings[0].finished);
    }

    #[test]
    fn discard_goes_back_to_setup() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.command_at(5_000, Command::Discard).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
        assert_eq!(setup.command_at(6_000, Command::Start), Ok(()));
    }

    #[test]
    fn restart_waits_for_the_next_start() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.set_lane_entries(vec![driver(0)]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.command_at(5_000, Command::Restart).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Setup);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
        assert_eq!(snapshot.track.lanes[0].driver, driver(0).driver);
        // Passes before the start count for nothing.
        setup.pass(1, 6_000);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
        setup.session.take_announcements();
        setup.command_at(7_000, Command::Start).unwrap();
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::RaceRestarted]
        );
        setup.pass(1, 11_200);
        assert_eq!(
            setup.session.snapshot().standings[0].last_lap_ms,
            Some(4_200)
        );
    }

    #[test]
    fn a_start_after_new_choices_is_a_new_race() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.command_at(1_000, Command::Restart).unwrap();
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.session.take_announcements();
        setup.command_at(2_000, Command::Start).unwrap();
        assert!(
            !setup
                .session
                .take_announcements()
                .contains(&AnnouncementDto::RaceRestarted)
        );
    }

    #[test]
    fn finished_drivers_are_marked() {
        let mut setup = Setup::new(RaceMode::Laps(1));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        let snapshot = setup.session.snapshot();
        assert!(snapshot.standings[0].finished);
        assert_eq!(snapshot.state, RaceStatus::Running);
    }

    /// A wall clock a second later at every look, so that two looks at it
    /// never agree by chance.
    fn ticking_clock() -> String {
        static SECONDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seconds = SECONDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        slotpilot_store::utc_timestamp(
            std::time::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + seconds),
        )
    }

    /// The results saved since the last look, as (kind, entries by lane
    /// and laps), and the runs forgotten.
    fn results(setup: &mut Setup) -> (Vec<RaceResult>, Vec<String>) {
        let mut saved = Vec::new();
        let mut forgotten = Vec::new();
        for change in setup.session.take_result_changes() {
            match change {
                ResultChange::Save { result, .. } => saved.push(*result),
                ResultChange::Forget { run } => forgotten.push(run),
                ResultChange::SaveIfMissing { .. } | ResultChange::Name { .. } => {}
            }
        }
        (saved, forgotten)
    }

    /// The results a replay of the journal rebuilt, to be saved where they
    /// are missing, by run.
    fn rebuilt(setup: &mut Setup) -> Vec<(String, RaceResult)> {
        setup
            .session
            .take_result_changes()
            .into_iter()
            .filter_map(|change| match change {
                ResultChange::SaveIfMissing { run, result } => Some((run, *result)),
                _ => None,
            })
            .collect()
    }

    /// Drives `laps` (each lane's lap times in ms) from a start at
    /// `start`, the passes in the order they happen.
    fn drive_laps(setup: &mut Setup, start: u64, laps: &[&[u64]]) {
        let mut passes: Vec<(u64, usize)> = Vec::new();
        for (lane, times) in laps.iter().enumerate() {
            let mut at = start;
            for time in *times {
                at += time;
                passes.push((at, lane));
            }
        }
        passes.sort_unstable();
        for (at, lane) in passes {
            setup.pass(lane, at);
        }
    }

    #[test]
    fn a_consistency_race_shows_the_spread_and_is_saved_in_its_order() {
        let mut profile = race_profile("r", RaceMode::Laps(7));
        profile.rules.ranking = Ranking::Consistency;
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.command_at(0, Command::Start).unwrap();
        // Lane 0 is fast but uneven, lane 1 even.
        let uneven = [3_000, 3_000, 3_500, 3_000, 3_500, 3_000, 3_500];
        let even = [4_000, 4_000, 4_100, 4_000, 4_100, 4_000, 4_100];
        drive_laps(&mut setup, 0, &[&uneven[..6], &even[..6]]);
        let snapshot = setup.session.snapshot();
        let order: Vec<usize> = snapshot.standings.iter().map(|s| s.lane).collect();
        assert_eq!(order, [1, 0]);
        let leader = &snapshot.standings[0];
        assert_eq!(leader.gap, None);
        assert_eq!(
            leader.consistency,
            Some(ConsistencyDto {
                spread_ms: Some(49),
                laps: 5,
                rated: true,
                last_off_mean_ms: Some(-40),
            })
        );
        assert_eq!(snapshot.standings[1].gap, None);
        let value = serde_json::to_value(&snapshot).unwrap();
        crate::openapi::assert_matches(
            serde_json::json!({"$ref": "#/components/schemas/Snapshot"}),
            &value,
        );
        setup.pass(0, uneven.iter().sum());
        setup.pass(1, even.iter().sum());
        let (saved, _) = results(&mut setup);
        let race = saved.last().unwrap();
        assert_eq!(race.ranking, slotpilot_store::ResultRanking::Consistency);
        let lanes: Vec<_> = race.entries.iter().map(|entry| entry.lane).collect();
        assert_eq!(lanes, [Some(2), Some(1)]);
    }

    #[test]
    fn a_race_by_distance_shows_no_spread() {
        let mut setup = Setup::new(RaceMode::Laps(7));
        setup.command_at(0, Command::Start).unwrap();
        drive_laps(&mut setup, 0, &[&[3_000, 3_000, 3_000]]);
        let snapshot = setup.session.snapshot();
        assert!(snapshot.standings.iter().all(|s| s.consistency.is_none()));
        let value = serde_json::to_value(&snapshot).unwrap();
        assert!(value["standings"][0].get("consistency").is_none());
    }

    #[test]
    fn a_consistency_race_in_heats_places_by_the_spread_over_the_heats() {
        let mut profile = race_profile("r", RaceMode::Laps(4));
        profile.meeting = Some(rotation());
        profile.rules.ranking = Ranking::Consistency;
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
        setup
            .session
            .set_entrants([1, 2].map(entrant).into())
            .unwrap();
        setup.session.set_start_order(StartOrder::Manual).unwrap();
        // Driver 1 is fast but uneven, driver 2 even.
        let uneven: &[u64] = &[3_000, 3_000, 3_500, 3_000];
        let even: &[u64] = &[4_000, 4_000, 4_100, 4_000];
        for (heat, start) in [(0, 0), (1, 30_000)] {
            setup.command_at(start, Command::Start).unwrap();
            let seats = plan(&setup.session.snapshot())[heat].clone();
            let mut laps = [even, even];
            for (lane, driver) in seats {
                laps[lane] = if driver == 1 { uneven } else { even };
            }
            drive_laps(&mut setup, start, &laps);
            let shown = setup.session.snapshot();
            assert!(shown.standings.iter().all(|s| s.consistency.is_some()));
        }
        let snapshot = setup.session.snapshot();
        let standings = &snapshot.meeting.as_ref().unwrap().standings;
        let order: Vec<i64> = standings.iter().map(|s| s.driver).collect();
        assert_eq!(order, [2, 1]);
        assert_eq!(
            standings[0].consistency,
            Some(ConsistencyDto {
                spread_ms: Some(47),
                laps: 6,
                rated: true,
                last_off_mean_ms: None,
            })
        );
        let (saved, _) = results(&mut setup);
        let overall = saved.last().unwrap();
        assert_eq!(overall.kind, ResultKind::Meeting);
        assert_eq!(overall.ranking, slotpilot_store::ResultRanking::Consistency);
        assert!(
            saved
                .iter()
                .all(|result| result.ranking == slotpilot_store::ResultRanking::Consistency)
        );
    }

    #[test]
    fn a_finished_race_is_saved_once_with_every_lap() {
        let mut setup = Setup::new(RaceMode::Laps(2));
        setup.session.set_lane_entries(vec![driver(0)]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 4_500);
        assert_eq!(results(&mut setup), (vec![], vec![]));
        setup.pass(0, 7_900);
        setup.pass(1, 9_000);
        let (saved, _) = results(&mut setup);
        assert_eq!(saved.len(), 1);
        let result = &saved[0];
        assert_eq!(result.kind, slotpilot_store::ResultKind::Race);
        assert_eq!(result.length, Some(ResultLength::Laps { laps: 2 }));
        assert_eq!(result.track.id, "a");
        let entries: Vec<_> = result
            .entries
            .iter()
            .map(|e| (e.position, e.lane, e.laps, e.time_s, e.lap_times_s.clone()))
            .collect();
        assert_eq!(
            entries,
            [
                (1, Some(1), 2, Some(7.9), vec![4.0, 3.9]),
                (2, Some(2), 2, Some(9.0), vec![4.5, 4.5]),
            ]
        );
        assert_eq!(
            result.entries[0].driver.as_ref().map(|d| d.name.as_str()),
            Some("Driver 0")
        );
        assert!(result.entries[1].driver.is_none());
        // Nothing more once it is saved, also not when going back to setup.
        setup.command_at(10_000, Command::BackToSetup).unwrap();
        assert_eq!(results(&mut setup), (vec![], vec![]));
    }

    #[test]
    fn lanes_nobody_drove_or_was_put_on_are_left_out() {
        let mut setup = Setup::new(RaceMode::Laps(1));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        setup.command_at(5_000, Command::End).unwrap();
        let (saved, _) = results(&mut setup);
        let lanes: Vec<_> = saved[0].entries.iter().map(|e| e.lane).collect();
        assert_eq!(lanes, [Some(2)]);
    }

    #[test]
    fn a_discarded_or_restarted_run_is_forgotten() {
        let mut setup = Setup::new(RaceMode::Laps(5));
        setup.command_at(0, Command::Start).unwrap();
        setup.command_at(1_000, Command::Restart).unwrap();
        let (saved, forgotten) = results(&mut setup);
        assert!(saved.is_empty());
        assert_eq!(forgotten.len(), 1);
        setup.command_at(1_500, Command::Start).unwrap();
        setup.command_at(2_000, Command::Discard).unwrap();
        let (_, again) = results(&mut setup);
        assert_eq!(again.len(), 1);
        assert_ne!(again[0], forgotten[0]);
    }

    #[test]
    fn restarting_a_race_that_is_over_keeps_its_result() {
        let mut setup = Setup::new(RaceMode::Laps(1));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 4_100);
        setup.command_at(5_000, Command::Restart).unwrap();
        let (saved, forgotten) = results(&mut setup);
        assert_eq!(saved.len(), 1);
        assert!(forgotten.is_empty());
    }

    #[test]
    fn practice_and_qualifying_are_saved_when_over() {
        let mut setup = Setup::new(RaceMode::Laps(5));
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(0, 8_000);
        setup.command_at(9_000, Command::End).unwrap();
        let (saved, _) = results(&mut setup);
        assert_eq!(saved[0].kind, slotpilot_store::ResultKind::Practice);
        assert_eq!(saved[0].length, None);
        assert_eq!(saved[0].entries[0].lap_times_s, [4.0, 4.0]);
        assert_eq!(saved[0].entries[0].time_s, None);

        setup.command_at(10_000, Command::BackToSetup).unwrap();
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(11_000, Command::Start).unwrap();
        setup.pass(1, 15_000);
        setup.command_at(20_000, Command::End).unwrap();
        let (saved, _) = results(&mut setup);
        assert_eq!(saved[0].kind, slotpilot_store::ResultKind::Qualifying);
        assert_eq!(saved[0].entries[0].lane, Some(2));
        assert_eq!(saved[0].entries[0].best_lap_s, Some(4.0));
    }

    #[test]
    fn each_heat_and_the_overall_result_are_saved() {
        let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 5_000);
        let (saved, _) = results(&mut setup);
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].kind, slotpilot_store::ResultKind::Heat);
        assert_eq!(
            saved[0].heat,
            Some(slotpilot_store::ResultHeat {
                number: 1,
                round: slotpilot_store::ResultRound::Heats
            })
        );
        let drivers: Vec<_> = saved[0]
            .entries
            .iter()
            .map(|e| e.driver.as_ref().unwrap().id)
            .collect();
        assert_eq!(drivers, [1, 2]);
        for heat in 1..3 {
            let at = 10_000 * heat;
            setup.command_at(at, Command::Start).unwrap();
            setup.pass(0, at + 4_000);
            setup.pass(1, at + 5_000);
        }
        let (saved, _) = results(&mut setup);
        let kinds: Vec<_> = saved.iter().map(|r| r.kind).collect();
        use slotpilot_store::ResultKind::{Heat, Meeting};
        assert_eq!(kinds, [Heat, Heat, Meeting]);
        let overall = &saved[2];
        assert!(
            overall
                .entries
                .iter()
                .all(|e| e.lane.is_none() && e.heats == Some(2))
        );
        assert_eq!(overall.entries.len(), 3);
    }

    /// The journal as the database would hold it after the changes so far.
    fn journal_of(setup: &mut Setup, journal: &mut Vec<JournalEntry>) {
        for change in setup.session.take_journal_changes() {
            match change {
                JournalChange::Append(entry) => journal.push(*entry),
                JournalChange::Clear => journal.clear(),
            }
        }
    }

    /// A team on `lane`: the driver of `driver(lane)` starts, the one
    /// with id `lane + 11` takes over.
    fn team(lane: usize) -> LaneEntry {
        let starter = driver(lane).driver.unwrap();
        let relief = DriverRef::named(lane as i64 + 11, &format!("Relief {lane}"), "REL");
        LaneEntry {
            driver: Some(starter.clone()),
            car: None,
            team: Some(crate::protocol::TeamRef {
                id: Some(1),
                name: format!("Team {lane}"),
                short_name: "TEA".into(),
                spoken_name: None,
                melody: None,
            }),
            drivers: vec![starter, relief],
        }
    }

    #[test]
    fn a_team_hands_its_car_to_another_driver_who_gets_the_laps_after() {
        let mut setup = Setup::new(RaceMode::Laps(3));
        setup.session.set_lane_entries(vec![team(0), driver(1)]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.session.take_announcements();
        setup.at(5_000);
        setup.session.change_driver(0, 11).unwrap();
        let shown = setup.session.snapshot().track.lanes[0].clone();
        assert_eq!(shown.driver.map(|d| d.id), Some(11));
        assert_eq!(shown.team.map(|t| t.name), Some("Team 0".into()));
        assert_eq!(
            shown.drivers.iter().map(|d| d.id).collect::<Vec<_>>(),
            [1, 11]
        );
        assert!(matches!(
            setup.session.take_announcements()[..],
            [AnnouncementDto::DriverChange { lane: 0, ref driver }] if driver.id == 11
        ));
        setup.pass(0, 8_000);
        setup.pass(0, 11_000);
        setup.pass(1, 12_000);
        setup.pass(1, 14_000);
        setup.pass(1, 16_000);
        let (saved, _) = results(&mut setup);
        let entry = saved[0].entries.iter().find(|e| e.lane == Some(1)).unwrap();
        assert_eq!(entry.driver.as_ref().map(|d| d.id), Some(1), "who started");
        assert_eq!(entry.team.as_ref().map(|t| t.id), Some(Some(1)));
        assert_eq!(
            entry.drivers.iter().map(|d| d.id).collect::<Vec<_>>(),
            [1, 11]
        );
        assert_eq!(
            entry.driver_changes,
            [slotpilot_store::ResultDriverChange {
                at_s: 5.0,
                lap: 2,
                driver: 11,
            }]
        );
        assert_eq!(entry.lap_drivers, [1, 11, 11]);
        assert!(
            saved[0]
                .events
                .iter()
                .any(|e| e.kind == ResultEventKind::DriverChange && e.lane == Some(1))
        );
        // A single driver has none of it.
        let single = saved[0].entries.iter().find(|e| e.lane == Some(2)).unwrap();
        assert!(single.team.is_none() && single.lap_drivers.is_empty());
        // Back in setup, the lane shows who starts again.
        setup.command_at(17_000, Command::BackToSetup).unwrap();
        assert_eq!(
            setup.session.snapshot().track.lanes[0]
                .driver
                .as_ref()
                .map(|d| d.id),
            Some(1)
        );
    }

    #[test]
    fn only_a_team_driver_other_than_the_one_driving_takes_over_in_a_run() {
        let mut setup = Setup::new(RaceMode::Laps(3));
        setup.session.set_lane_entries(vec![team(0), driver(1)]);
        assert_eq!(
            setup.session.change_driver(0, 11),
            Err(SessionError::NotAllowed),
            "not in setup"
        );
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.session.change_driver(0, 1),
            Err(SessionError::NotAllowed),
            "already driving"
        );
        assert_eq!(
            setup.session.change_driver(1, 12),
            Err(SessionError::UnknownDriver),
            "a single driver"
        );
        assert_eq!(
            setup.session.change_driver(0, 99),
            Err(SessionError::UnknownDriver)
        );
        assert_eq!(
            setup.session.change_driver(5, 11),
            Err(SessionError::UnknownLane)
        );
        // During a pause it works.
        setup.command_at(1_000, Command::Pause).unwrap();
        assert_eq!(setup.session.change_driver(0, 11), Ok(()));
        assert_eq!(setup.session.change_driver(0, 1), Ok(()));
    }

    /// A time race whose plan changes drivers every 10 s, warned 3 s
    /// before, with a team on lane 0 and a single driver on lane 1.
    fn planned_changes() -> Setup {
        let mut profile = race_profile("r", RaceMode::Time(Duration::from_secs(600)));
        profile.driver_changes.plan = Some(ChangePlan {
            every: Duration::from_secs(10),
            warn: Duration::from_secs(3),
        });
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![team(0), driver(1)]);
        setup
    }

    fn next_change(setup: &Setup, lane: usize) -> Option<(i64, u64)> {
        let snapshot = setup.session.snapshot();
        let standing = snapshot.standings.iter().find(|s| s.lane == lane)?;
        standing
            .next_change
            .as_ref()
            .map(|next| (next.driver.id, next.in_ms))
    }

    fn soon(setup: &mut Setup) -> Vec<(usize, i64, u64)> {
        setup
            .session
            .take_announcements()
            .into_iter()
            .filter_map(|a| match a {
                AnnouncementDto::DriverChangeSoon {
                    lane, driver, in_s, ..
                } => Some((lane, driver.id, in_s)),
                _ => None,
            })
            .collect()
    }

    fn at_controller(setup: &Setup, lane: usize) -> Option<i64> {
        setup.session.snapshot().track.lanes[lane]
            .driver
            .as_ref()
            .map(|d| d.id)
    }

    #[test]
    fn the_plan_warns_of_a_change_and_hands_the_car_on_when_it_is_due() {
        let mut setup = planned_changes();
        assert_eq!(next_change(&setup, 0), None, "not in setup");
        setup.command_at(0, Command::Start).unwrap();
        setup.session.take_announcements();
        assert_eq!(next_change(&setup, 0), Some((11, 10_000)));
        assert_eq!(next_change(&setup, 1), None, "a single driver");
        tick_at(&mut setup, 6_500);
        assert_eq!(soon(&mut setup), []);
        tick_at(&mut setup, 7_100);
        assert_eq!(soon(&mut setup), [(0, 11, 3)]);
        assert_eq!(next_change(&setup, 0), Some((11, 2_900)));
        tick_at(&mut setup, 8_000);
        assert_eq!(soon(&mut setup), [], "warned once");
        tick_at(&mut setup, 10_000);
        assert_eq!(at_controller(&setup, 0), Some(11));
        assert!(setup.session.take_announcements().iter().any(
            |a| matches!(a, AnnouncementDto::DriverChange { lane: 0, driver } if driver.id == 11)
        ));
        assert_eq!(next_change(&setup, 0), Some((1, 10_000)), "round again");
        // A change by hand starts the interval again.
        setup.at(13_000);
        setup.session.change_driver(0, 1).unwrap();
        assert_eq!(next_change(&setup, 0), Some((11, 10_000)));
        tick_at(&mut setup, 20_000);
        assert_eq!(at_controller(&setup, 0), Some(1));
        tick_at(&mut setup, 23_000);
        assert_eq!(at_controller(&setup, 0), Some(11));
    }

    #[test]
    fn the_plan_waits_during_a_pause_and_is_not_followed_twice_after_a_crash() {
        let mut before = planned_changes();
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.command_at(5_000, Command::Pause).unwrap();
        tick_at(&mut before, 30_000);
        assert_eq!(at_controller(&before, 0), Some(1), "not during a pause");
        assert_eq!(next_change(&before, 0), Some((11, 0)), "due");
        before.command_at(30_000, Command::Resume).unwrap();
        tick_at(&mut before, 30_100);
        assert_eq!(at_controller(&before, 0), Some(11));
        before.take_result_changes_and_announcements();
        journal_of(&mut before, &mut journal);

        let mut after = planned_changes();
        after.session.offer_recovery(journal, Some(31_000));
        after.session.recover().unwrap();
        assert_eq!(at_controller(&after, 0), Some(11));
        let (driver, in_ms) = next_change(&after, 0).unwrap();
        assert_eq!(driver, 1);
        assert!(
            in_ms > 8_000,
            "{in_ms}: the change from the journal, not a new one"
        );
    }

    /// A session whose race profile has driver changes as `changes`, with
    /// a team on lane 0 and a single driver on lane 1.
    fn changing(mode: RaceMode, changes: DriverChangeSettings) -> Setup {
        let mut profile = race_profile("r", mode);
        profile.driver_changes = changes;
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![team(0), driver(1)]);
        setup
    }

    fn rule_breaches(setup: &mut Setup) -> Vec<(usize, ChangeRuleDto, Option<i64>)> {
        setup
            .session
            .take_announcements()
            .into_iter()
            .filter_map(|a| match a {
                AnnouncementDto::DriverChangeRule { lane, rule, driver } => {
                    Some((lane, rule, driver.map(|d| d.id)))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_change_takes_the_power_off_the_team_lane_for_a_while() {
        let mut setup = changing(
            RaceMode::Time(Duration::from_secs(600)),
            DriverChangeSettings {
                procedure: ChangeProcedure::PowerOff {
                    off: Duration::from_secs(3),
                },
                ..Default::default()
            },
        );
        setup.command_at(0, Command::Start).unwrap();
        assert!(setup.session.snapshot().power_cut.is_empty());
        setup.at(5_000);
        setup.session.change_driver(0, 11).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.power_cut, [0]);
        assert!(snapshot.track_power, "the other lanes drive on");
        setup.at(7_900);
        assert_eq!(setup.session.snapshot().power_cut, [0]);
        setup.at(8_000);
        assert!(setup.session.snapshot().power_cut.is_empty());
    }

    // --- A lane off at the finish --------------------------------------------

    /// A race of `laps` laps that switches a lane off `delay_ms` after its
    /// driver finished, on a three-lane track.
    fn off_at_finish(laps: usize, delay_ms: u64) -> Setup {
        let mut profile = race_profile("r", RaceMode::Laps(laps));
        profile.lane_off_at_finish = Some(Duration::from_millis(delay_ms));
        profile.practice.end = PracticeEnd::TimeLimit(Duration::from_secs(5));
        profile.qualifying.length = QualifyingLength::Laps(1);
        Setup::with(vec![track_profile("a", 3)], vec![profile])
    }

    fn cut(setup: &Setup) -> Vec<usize> {
        setup.session.snapshot().power_cut
    }

    #[test]
    fn a_finished_lane_keeps_its_power_unless_the_profile_says_otherwise() {
        let mut setup = Setup::new(RaceMode::Laps(1));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        setup.at(100_000);
        assert!(cut(&setup).is_empty());
    }

    #[test]
    fn a_lane_is_switched_off_a_while_after_its_driver_finished() {
        let mut setup = off_at_finish(1, 2_000);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        setup.at(5_900);
        assert!(cut(&setup).is_empty());
        setup.at(6_000);
        assert_eq!(cut(&setup), [1]);
        assert!(power(&setup), "the other lanes drive on");
        setup.pass(0, 7_000);
        setup.at(9_000);
        assert_eq!(cut(&setup), [0, 1]);
        // The last one ends the race: power is off as after any race.
        setup.pass(2, 10_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        assert!(cut(&setup).is_empty());
        assert!(!power(&setup));
        setup.command_at(11_000, Command::BackToSetup).unwrap();
        assert!(cut(&setup).is_empty() && power(&setup));
    }

    /// `track_profile("a", lanes)` with lanes 0 and 1 on one relay.
    fn sharing_a_relay(lanes: usize) -> TrackProfile {
        let mut track = track_profile("a", lanes);
        let relay = Some(slotpilot_store::OutputPin {
            device: track.main_device().id,
            output: 1,
            on: slotpilot_store::Level::High,
        });
        (track.lanes[0].power, track.lanes[1].power) = (relay, relay);
        track
    }

    #[test]
    fn a_relay_lanes_share_stays_on_while_one_of_them_drives() {
        let mut profile = race_profile("r", RaceMode::Laps(1));
        profile.lane_off_at_finish = Some(Duration::ZERO);
        let mut setup = Setup::with(vec![sharing_a_relay(4)], vec![profile]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        assert!(cut(&setup).is_empty(), "lane 0 still drives");
        setup.pass(2, 4_500);
        assert_eq!(cut(&setup), [2]);
        setup.pass(0, 5_000);
        assert_eq!(cut(&setup), [0, 1, 2]);
        assert!(power(&setup), "lane 3 drives on");
    }

    #[test]
    fn a_lane_switched_off_at_the_line_still_counts_the_finishing_lap() {
        let mut setup = off_at_finish(1, 0);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        assert_eq!(cut(&setup), [1]);
        // The contact bounces, and the car rolls off the sensor.
        setup.pass(1, 4_010);
        setup.leave(1, 4_020);
        setup.pass(0, 4_100);
        assert_eq!(setup.laps(), [(1, 1), (0, 1), (2, 0)]);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    }

    #[test]
    fn a_finished_lane_stays_off_through_a_pause_and_the_lights() {
        let mut setup = off_at_finish(1, 2_000);
        setup.session.races[0].start_lights = Some(lights(FalseStart::Report));
        setup.session.select_race("r").unwrap();
        setup.session.hold = || 0.0;
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        setup.pass(1, 10_000);
        // Paused during the delay: it passes meanwhile.
        chaos(&mut setup, 0, 11_000);
        assert!(!power(&setup));
        setup.command_at(20_000, Command::Resume).unwrap();
        assert!(setup.session.counting_down() && power(&setup));
        assert_eq!(cut(&setup), [1]);
        tick_at(&mut setup, 24_200);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert!(power(&setup));
        assert_eq!(cut(&setup), [1]);
    }

    #[test]
    fn a_correction_that_finishes_a_driver_switches_the_lane_off_for_good() {
        let mut setup = off_at_finish(2, 2_000);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        setup.at(5_000);
        assert!(cut(&setup).is_empty());
        let correction = CorrectionDto::AdjustLaps { laps: 1 };
        setup.session.correct(1, None, correction).unwrap();
        assert!(cut(&setup).is_empty());
        setup.at(6_000);
        assert_eq!(cut(&setup), [1]);
        // Taken back, the driver stays finished, and so the lane off.
        setup.session.revoke_correction(None, 0).unwrap();
        let standings = setup.session.snapshot().standings;
        assert!(standings.iter().any(|s| s.lane == 1 && s.finished));
        assert_eq!(cut(&setup), [1]);
    }

    #[test]
    fn a_disqualified_driver_keeps_the_power() {
        let mut setup = off_at_finish(5, 0);
        setup.command_at(0, Command::Start).unwrap();
        setup
            .session
            .give_penalty(1, None, PenaltyDto::Disqualified, None)
            .unwrap();
        setup.at(60_000);
        assert!(cut(&setup).is_empty());
    }

    #[test]
    fn a_heat_switches_off_the_lane_of_the_finished_driver() {
        // Two drivers on three lanes: in the second heat, seat and lane
        // differ.
        let mut setup = meeting(3, 1, rotation(), &[1, 2]);
        setup.session.races[0].lane_off_at_finish = Some(Duration::ZERO);
        setup.session.select_race("r").unwrap();
        let heats = plan(&setup.session.snapshot());
        let mut seat_is_not_lane = false;
        let mut at = 0;
        for heat in &heats {
            setup.command_at(at, Command::Start).unwrap();
            let (first, last) = (heat[0].0, heat[1].0);
            seat_is_not_lane |= first != 0;
            setup.pass(first, at + 4_000);
            assert_eq!(cut(&setup), [first]);
            setup.pass(last, at + 5_000);
            assert!(cut(&setup).is_empty(), "between heats and after the last");
            at += 10_000;
        }
        assert!(seat_is_not_lane, "{heats:?}");
    }

    #[test]
    fn qualifying_and_practice_with_an_end_switch_finished_lanes_off() {
        let mut setup = off_at_finish(5, 1_000);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(2, 4_000);
        assert!(cut(&setup).is_empty());
        setup.at(5_000);
        assert_eq!(cut(&setup), [2]);

        let mut setup = off_at_finish(5, 1_000);
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 4_500);
        setup.pass(1, 8_000);
        setup.at(9_000);
        assert_eq!(cut(&setup), [1]);
    }

    // --- Knock-out races -------------------------------------------------------

    /// A knock-out race on a track of `lanes` lanes with a driver on each
    /// lane of `driven`, one out `every` section.
    fn knockout(lanes: usize, driven: &[usize], every: KnockoutInterval) -> Setup {
        let mut profile = race_profile("r", RaceMode::Laps(100));
        profile.rules.knockout = Some(slotpilot_core::KnockoutRules {
            warn_time: Duration::from_secs(3),
            ..slotpilot_core::KnockoutRules::new(every)
        });
        let mut setup = Setup::with(vec![track_profile("a", lanes)], vec![profile]);
        let entries = (0..lanes)
            .map(|lane| {
                if driven.contains(&lane) {
                    driver(lane)
                } else {
                    LaneEntry::default()
                }
            })
            .collect();
        setup.session.set_lane_entries(entries);
        setup
    }

    fn knockout_events(setup: &mut Setup) -> Vec<AnnouncementDto> {
        setup
            .session
            .take_announcements()
            .into_iter()
            .filter(|event| {
                matches!(
                    event,
                    AnnouncementDto::KnockoutWarning { .. }
                        | AnnouncementDto::KnockedOut { .. }
                        | AnnouncementDto::RaceOver { .. }
                        | AnnouncementDto::FinalLap { .. }
                        | AnnouncementDto::TimeUp
                )
            })
            .collect()
    }

    fn out_and_danger(setup: &Setup) -> Vec<(usize, Option<usize>, bool)> {
        setup
            .session
            .snapshot()
            .standings
            .iter()
            .map(|s| (s.lane, s.knocked_out.map(|out| out.lap), s.in_danger))
            .collect()
    }

    #[test]
    fn a_knockout_race_puts_the_last_out_until_one_is_left() {
        let mut setup = knockout(3, &[0, 1, 2], KnockoutInterval::Laps(2));
        let coming = KnockoutDto {
            every: Mode::Laps { laps: 2 },
            section: 1,
            remaining: 3,
            laps_left: Some(2),
            in_ms: None,
        };
        // Shown before the start as it will begin.
        assert_eq!(setup.session.snapshot().knockout, Some(coming));
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().knockout, Some(coming));
        setup.take_result_changes_and_announcements();
        // The leader begins the last lap of the section: the last is warned.
        setup.pass(0, 3_000);
        assert_eq!(
            knockout_events(&mut setup),
            [AnnouncementDto::KnockoutWarning { lane: 2 }]
        );
        setup.pass(1, 3_200);
        assert_eq!(
            out_and_danger(&setup),
            [(0, None, false), (1, None, false), (2, None, true)]
        );
        setup.pass(0, 6_000);
        assert_eq!(
            knockout_events(&mut setup),
            [AnnouncementDto::KnockedOut { lane: 2 }]
        );
        // Its lane is without power at once; its passes no longer count.
        assert_eq!(cut(&setup), [2]);
        assert!(power(&setup));
        setup.pass(2, 6_500);
        assert_eq!(setup.laps(), [(0, 2), (1, 1), (2, 0)]);
        let pass = setup.session.run_result().unwrap().1.events;
        assert!(
            pass.iter()
                .any(|e| e.lane == Some(3) && e.pass == Some(PassStatus::KnockedOut)),
            "{pass:?}"
        );
        assert_eq!(setup.session.snapshot().knockout.unwrap().remaining, 2);

        setup.pass(1, 6_200 + 1_000);
        setup.pass(0, 9_000);
        assert_eq!(
            knockout_events(&mut setup),
            [AnnouncementDto::KnockoutWarning { lane: 1 }]
        );
        setup.pass(0, 12_000);
        let events = knockout_events(&mut setup);
        assert_eq!(events[0], AnnouncementDto::KnockedOut { lane: 1 });
        assert!(
            matches!(events[1..], [AnnouncementDto::RaceOver { .. }]),
            "{events:?}"
        );
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Over);
        assert_eq!(snapshot.knockout.unwrap().remaining, 1);
        assert!(cut(&setup).is_empty());

        let (saved, _) = results(&mut setup);
        let result = &saved[0];
        assert_eq!(result.ranking, slotpilot_store::ResultRanking::Knockout);
        assert_eq!(result.length, None, "it lasts until one is left");
        let order: Vec<_> = result
            .entries
            .iter()
            .map(|e| {
                (
                    e.lane,
                    e.knocked_out.map(|out| (out.lap, out.at_s, out.section)),
                )
            })
            .collect();
        assert_eq!(
            order,
            [
                (Some(1), None),
                (Some(2), Some((2, 12.0, 2))),
                (Some(3), Some((0, 6.0, 1))),
            ]
        );
        let kinds: Vec<_> = result
            .events
            .iter()
            .filter(|e| {
                matches!(
                    e.kind,
                    ResultEventKind::KnockoutWarning | ResultEventKind::KnockedOut
                )
            })
            .map(|e| (e.kind, e.lane))
            .collect();
        assert_eq!(
            kinds,
            [
                (ResultEventKind::KnockoutWarning, Some(3)),
                (ResultEventKind::KnockedOut, Some(3)),
                (ResultEventKind::KnockoutWarning, Some(2)),
                (ResultEventKind::KnockedOut, Some(2)),
            ]
        );
        assert_eq!(
            setup.session.snapshot().podium.unwrap().entries[0].lane,
            Some(0)
        );
    }

    #[test]
    fn a_lane_nobody_drives_takes_no_part_in_a_knockout_race() {
        let mut setup = knockout(3, &[0, 1], KnockoutInterval::Laps(2));
        assert_eq!(setup.session.snapshot().knockout.unwrap().remaining, 2);
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().knockout.unwrap().remaining, 2);
        setup.pass(0, 3_000);
        setup.pass(1, 3_500);
        setup.pass(0, 6_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        let (saved, _) = results(&mut setup);
        let lanes: Vec<_> = saved[0].entries.iter().map(|e| e.lane).collect();
        assert_eq!(lanes, [Some(1), Some(2)]);
    }

    #[test]
    fn a_knockout_by_time_waits_out_a_pause() {
        let mut setup = knockout(2, &[0, 1], KnockoutInterval::Time(Duration::from_secs(10)));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.take_result_changes_and_announcements();
        tick_at(&mut setup, 7_000);
        assert_eq!(
            knockout_events(&mut setup),
            [AnnouncementDto::KnockoutWarning { lane: 1 }]
        );
        setup.command_at(8_000, Command::Pause).unwrap();
        tick_at(&mut setup, 30_000);
        assert_eq!(
            setup.session.snapshot().knockout.unwrap().in_ms,
            Some(2_000)
        );
        setup.command_at(30_000, Command::Resume).unwrap();
        tick_at(&mut setup, 31_900);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        tick_at(&mut setup, 32_100);
        let events = knockout_events(&mut setup);
        assert_eq!(events[0], AnnouncementDto::KnockedOut { lane: 1 });
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    }

    #[test]
    fn a_recovered_knockout_race_keeps_its_knockouts() {
        let mut before = knockout(3, &[0, 1, 2], KnockoutInterval::Laps(2));
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 3_000);
        before.pass(1, 3_200);
        before.pass(0, 6_000);
        before.pass(2, 6_500);
        let shown = out_and_danger(&before);
        journal_of(&mut before, &mut journal);

        let mut after = knockout(3, &[0, 1, 2], KnockoutInterval::Laps(2));
        after.session.offer_recovery(journal, Some(7_000));
        after.session.recover().unwrap();
        assert_eq!(out_and_danger(&after), shown);
        after.command_at(500, Command::Resume).unwrap();
        assert_eq!(cut(&after), [2]);
        assert_eq!(after.laps(), [(0, 2), (1, 1), (2, 0)]);
    }

    /// A race in heats of drivers 1 to 4 on two lanes with a knock-out
    /// final `every` section, its heats driven: drivers 4 and 1 reach the
    /// final, on lanes 0 and 1.
    fn knockout_final(every: KnockoutInterval) -> Setup {
        let mut profile = race_profile("r", RaceMode::Laps(1));
        profile.rules.knockout = Some(slotpilot_core::KnockoutRules::new(every));
        profile.meeting = Some(MeetingFormat::HeatsAndFinal {
            seeding: GroupSeeding::Consecutive,
            heat_rotation: None,
            finalists: None,
            final_rotation: None,
        });
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
        setup
            .session
            .set_entrants([1, 2, 3, 4].into_iter().map(entrant).collect())
            .unwrap();
        setup.session.set_start_order(StartOrder::Manual).unwrap();
        // The heats end after their lap, as without knock-outs.
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(1, 4_000);
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(1, 12_500);
        setup.pass(0, 13_500);
        let snapshot = setup.session.snapshot();
        assert_eq!(plan(&snapshot)[2], [(0, 4), (1, 1)]);
        results(&mut setup);
        setup
    }

    #[test]
    fn a_knockout_final_ends_the_race_in_heats_at_its_last_knockout() {
        let mut setup = knockout_final(KnockoutInterval::Time(Duration::from_secs(5)));
        // The heats knock nobody out.
        assert!(setup.session.snapshot().knockout.is_none());
        setup.command_at(20_000, Command::Start).unwrap();
        assert!(setup.session.snapshot().knockout.is_some());
        setup.take_result_changes_and_announcements();
        setup.pass(1, 22_500);
        tick_at(&mut setup, 25_100);
        let events = setup.session.take_announcements();
        assert!(
            events.contains(&AnnouncementDto::KnockedOut { lane: 0 }),
            "{events:?}"
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, AnnouncementDto::MeetingOver { .. })),
            "{events:?}"
        );
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        let (saved, _) = results(&mut setup);
        let final_heat = saved.iter().find(|r| r.kind == ResultKind::Heat).unwrap();
        assert_eq!(final_heat.ranking, slotpilot_store::ResultRanking::Knockout);
        assert_eq!(final_heat.length, None);
        let order: Vec<_> = final_heat
            .entries
            .iter()
            .map(|e| (e.lane, e.knocked_out.map(|out| out.lap)))
            .collect();
        assert_eq!(order, [(Some(2), None), (Some(1), Some(0))]);
        let overall = saved
            .iter()
            .find(|r| r.kind == ResultKind::Meeting)
            .unwrap();
        assert_eq!(overall.ranking, slotpilot_store::ResultRanking::Distance);
        let winner = overall.entries[0].driver.as_ref().unwrap().id;
        assert_eq!(winner, 1);
    }

    #[test]
    fn a_knockout_due_in_a_pause_ends_the_final_once_resumed() {
        let mut setup = knockout_final(KnockoutInterval::Laps(2));
        setup.command_at(20_000, Command::Start).unwrap();
        setup.pass(1, 22_500);
        setup.command_at(23_000, Command::Pause).unwrap();
        let correction = CorrectionDto::AdjustLaps { laps: 1 };
        setup.session.correct(1, None, correction).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        setup.take_result_changes_and_announcements();
        setup.command_at(30_000, Command::Resume).unwrap();
        let events = setup.session.take_announcements();
        assert!(
            events.contains(&AnnouncementDto::KnockedOut { lane: 0 }),
            "{events:?}"
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, AnnouncementDto::MeetingOver { .. })),
            "{events:?}"
        );
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        let (saved, _) = results(&mut setup);
        assert_eq!(saved.len(), 2, "the final and the overall result");
    }

    #[test]
    fn a_recovered_race_leaves_the_finished_lane_off() {
        let mut before = off_at_finish(1, 2_000);
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(1, 4_000);
        before.at(8_000);
        assert_eq!(cut(&before), [1]);
        journal_of(&mut before, &mut journal);

        let mut after = off_at_finish(1, 2_000);
        after.session.offer_recovery(journal, Some(8_000));
        after.session.recover().unwrap();
        after.command_at(500, Command::Resume).unwrap();
        assert_eq!(cut(&after), [1]);
        assert!(power(&after));
    }

    #[test]
    fn a_lane_off_at_the_finish_is_not_logged_as_track_power() {
        let mut setup = off_at_finish(1, 0);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        tick_at(&mut setup, 5_000);
        let events = setup.session.run_result().unwrap().1.events;
        assert!(
            !events
                .iter()
                .any(|e| matches!(e.kind, ResultEventKind::PowerOff | ResultEventKind::PowerOn)),
            "{events:?}"
        );
    }

    #[test]
    fn without_a_relay_per_lane_no_lane_is_off_at_the_finish() {
        // A controller that only halts every car at once.
        let mut setup = off_at_finish(1, 0);
        setup.sim.configure(slotpilot_cc_sim::SimOptions {
            halts: true,
            ..Default::default()
        });
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        assert!(cut(&setup).is_empty());
        assert!(power(&setup));

        // Hardware with a relay on lane 0 only.
        let mut track = track_profile("a", 3);
        track.devices[0].connection = slotpilot_store::ControllerChoice::RpiGpio;
        track.lanes[0].power = Some(slotpilot_store::OutputPin {
            device: track.devices[0].id,
            output: 1,
            on: slotpilot_store::Level::High,
        });
        let mut profile = race_profile("r", RaceMode::Laps(1));
        profile.lane_off_at_finish = Some(Duration::ZERO);
        let mut setup = Setup::with(vec![track], vec![profile]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        assert!(cut(&setup).is_empty());
        setup.pass(0, 5_000);
        assert_eq!(cut(&setup), [0]);
    }

    #[test]
    fn a_planned_change_at_the_pit_waits_for_the_next_pit_stop() {
        let mut setup = changing(
            RaceMode::Time(Duration::from_secs(600)),
            DriverChangeSettings {
                plan: Some(ChangePlan {
                    every: Duration::from_secs(10),
                    warn: Duration::ZERO,
                }),
                procedure: ChangeProcedure::Pit,
                ..Default::default()
            },
        );
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.leave(0, 4_010);
        setup.session.take_announcements();
        tick_at(&mut setup, 10_000);
        let due: Vec<_> = setup
            .session
            .take_announcements()
            .into_iter()
            .filter(|a| matches!(a, AnnouncementDto::DriverChangeDue { lane: 0, driver, .. } if driver.id == 11))
            .collect();
        assert_eq!(due.len(), 1);
        assert_eq!(at_controller(&setup, 0), Some(1), "waits for the pit");
        assert_eq!(next_change(&setup, 0), Some((11, 0)));
        tick_at(&mut setup, 11_000);
        assert!(
            !setup
                .session
                .take_announcements()
                .iter()
                .any(|a| matches!(a, AnnouncementDto::DriverChangeDue { .. })),
            "said once"
        );
        setup.pass(0, 12_000);
        setup.leave(0, 13_500);
        assert_eq!(at_controller(&setup, 0), Some(11));
        assert_eq!(next_change(&setup, 0), Some((1, 10_000)));
    }

    #[test]
    fn a_stint_too_long_is_warned_of_once_per_stint() {
        let mut setup = changing(
            RaceMode::Time(Duration::from_secs(600)),
            DriverChangeSettings {
                max_stint: Some(ChangeRule {
                    limit: Duration::from_secs(5),
                    then: RuleBreach::Warn,
                }),
                ..Default::default()
            },
        );
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.session.take_announcements();
        tick_at(&mut setup, 5_000);
        assert_eq!(rule_breaches(&mut setup), []);
        tick_at(&mut setup, 5_100);
        assert_eq!(
            rule_breaches(&mut setup),
            [(0, ChangeRuleDto::MaxStint, Some(1))]
        );
        tick_at(&mut setup, 7_000);
        assert_eq!(rule_breaches(&mut setup), []);
        setup.at(8_000);
        setup.session.change_driver(0, 11).unwrap();
        tick_at(&mut setup, 13_100);
        assert_eq!(
            rule_breaches(&mut setup),
            [(0, ChangeRuleDto::MaxStint, Some(11))]
        );
    }

    #[test]
    fn a_penalty_for_a_stint_too_long_is_not_given_again_after_a_crash() {
        let changes = DriverChangeSettings {
            max_stint: Some(ChangeRule {
                limit: Duration::from_secs(5),
                then: RuleBreach::Penalty(Penalty::Time(Duration::from_secs(10))),
            }),
            ..Default::default()
        };
        let mode = RaceMode::Time(Duration::from_secs(600));
        let mut before = changing(mode, changes);
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 3_000);
        tick_at(&mut before, 5_100);
        assert_eq!(before.session.snapshot().penalties.len(), 1);
        before.take_result_changes_and_announcements();
        journal_of(&mut before, &mut journal);

        let mut after = changing(mode, changes);
        after.session.offer_recovery(journal, Some(6_000));
        after.session.recover().unwrap();
        after.command_at(7_000, Command::Resume).unwrap();
        tick_at(&mut after, 8_000);
        assert_eq!(after.session.snapshot().state, RaceStatus::Running);
        assert_eq!(after.session.snapshot().penalties.len(), 1);
    }

    #[test]
    fn a_team_done_is_held_to_its_changes_and_shares() {
        let mut setup = changing(
            RaceMode::Laps(3),
            DriverChangeSettings {
                min_changes: Some(ChangeRule {
                    limit: 2,
                    then: RuleBreach::Penalty(Penalty::Time(Duration::from_secs(10))),
                }),
                min_share: Some(ChangeRule {
                    limit: 50,
                    then: RuleBreach::Warn,
                }),
                ..Default::default()
            },
        );
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.at(5_000);
        setup.session.change_driver(0, 11).unwrap();
        setup.pass(0, 8_000);
        setup.session.take_announcements();
        setup.pass(0, 11_000);
        // Anna drove 5 s of 11 s.
        assert_eq!(
            rule_breaches(&mut setup),
            [(0, ChangeRuleDto::MinShare, Some(1))]
        );
        let penalties = setup.session.snapshot().penalties;
        assert_eq!(penalties.len(), 1);
        assert_eq!(penalties[0].source, PenaltySource::DriverChanges);
        setup.pass(1, 12_000);
        setup.pass(1, 14_000);
        setup.pass(1, 16_000);
        let (saved, _) = results(&mut setup);
        let events = &saved[0].events;
        assert!(
            events
                .iter()
                .any(|e| e.kind == ResultEventKind::TooFewChanges && e.lane == Some(1))
        );
        assert!(
            events
                .iter()
                .any(|e| e.kind == ResultEventKind::DrivingShareShort
                    && e.lane == Some(1)
                    && e.driver == Some(1))
        );
        assert!(
            events
                .iter()
                .any(|e| e.kind == ResultEventKind::DriverChange && e.driver == Some(11))
        );
        assert_eq!(saved[0].penalties[0].source, PenaltySource::DriverChanges);
        // The single driver is held to nothing.
        assert!(!events.iter().any(|e| e.lane == Some(2)
            && matches!(
                e.kind,
                ResultEventKind::TooFewChanges | ResultEventKind::DrivingShareShort
            )));
    }

    /// The team of `team(lane)` as an entrant of a race in heats.
    fn team_entrant(lane: usize) -> EntrantDto {
        let entry = team(lane);
        EntrantDto {
            driver: entry.driver.unwrap(),
            car: None,
            team: entry.team,
            drivers: entry.drivers,
        }
    }

    #[test]
    fn teams_change_lanes_between_sections_and_keep_a_standing_after_each() {
        let mut setup = meeting(2, 2, rotation(), &[]);
        setup
            .session
            .set_entrants(vec![team_entrant(0), team_entrant(1)])
            .unwrap();
        setup.command_at(0, Command::Start).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(lane_drivers(&snapshot), [Some(1), Some(2)]);
        assert_eq!(
            snapshot.track.lanes[0]
                .team
                .as_ref()
                .map(|t| t.name.clone()),
            Some("Team 0".into())
        );
        setup.pass(0, 3_000);
        setup.pass(1, 3_500);
        setup.at(4_000);
        setup.session.change_driver(0, 11).unwrap();
        assert_eq!(lane_drivers(&setup.session.snapshot()), [Some(11), Some(2)]);
        setup.pass(0, 5_000);
        setup.pass(1, 6_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
        // The next section: the teams swap lanes, each starter drives again.
        setup.command_at(10_000, Command::Start).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(lane_drivers(&snapshot), [Some(2), Some(1)]);
        setup.at(11_000);
        setup.session.change_driver(1, 11).unwrap();
        assert_eq!(
            setup.session.change_driver(0, 11),
            Err(SessionError::UnknownDriver)
        );
        setup.pass(0, 13_000);
        setup.pass(1, 13_500);
        setup.pass(0, 15_000);
        setup.pass(1, 16_000);
        let (saved, _) = results(&mut setup);
        let heat = |number: usize| {
            saved
                .iter()
                .find(|r| {
                    r.kind == ResultKind::Heat && r.heat.as_ref().map(|h| h.number) == Some(number)
                })
                .unwrap()
        };
        let first = heat(1);
        let team0 = first.entries.iter().find(|e| e.lane == Some(1)).unwrap();
        assert_eq!(
            team0.team.as_ref().map(|t| t.name.clone()),
            Some("Team 0".into())
        );
        assert_eq!(team0.lap_drivers, [1, 11]);
        assert_eq!(
            first
                .standings_after
                .iter()
                .map(|e| (e.team.as_ref().map(|t| t.name.clone()), e.laps))
                .collect::<Vec<_>>(),
            [(Some("Team 0".into()), 2), (Some("Team 1".into()), 2)]
        );
        let second = heat(2);
        let team0 = second.entries.iter().find(|e| e.lane == Some(2)).unwrap();
        assert_eq!(team0.lap_drivers, [11, 11]);
        assert_eq!(second.standings_after.len(), 2);
        assert!(second.standings_after.iter().all(|e| e.laps == 4));
        let overall = saved
            .iter()
            .find(|r| r.kind == ResultKind::Meeting)
            .unwrap();
        assert!(overall.entries.iter().all(|e| e.team.is_some()));
        assert!(overall.standings_after.is_empty());
    }

    #[test]
    fn a_heat_driven_again_keeps_none_of_the_changes_of_the_attempt_thrown_away() {
        let mut setup = meeting(2, 2, rotation(), &[]);
        setup
            .session
            .set_entrants(vec![team_entrant(0), team_entrant(1)])
            .unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(1, 3_500);
        setup.at(4_000);
        setup.session.change_driver(0, 11).unwrap();
        setup.pass(0, 5_000);
        setup.pass(1, 6_000);
        // The second heat: Team 0 on lane 2 changes, then it is thrown away.
        setup.command_at(10_000, Command::Start).unwrap();
        setup.at(11_000);
        setup.session.change_driver(1, 11).unwrap();
        setup.pass(1, 13_000);
        setup.command_at(14_000, Command::DiscardHeat).unwrap();
        setup.command_at(20_000, Command::Start).unwrap();
        assert_eq!(lane_drivers(&setup.session.snapshot()), [Some(2), Some(1)]);
        setup.pass(0, 23_000);
        setup.pass(1, 23_500);
        setup.pass(0, 25_000);
        setup.pass(1, 26_000);
        let (saved, _) = results(&mut setup);
        let team0 = |number: usize| {
            saved
                .iter()
                .rfind(|r| {
                    r.kind == ResultKind::Heat && r.heat.as_ref().map(|h| h.number) == Some(number)
                })
                .unwrap()
                .entries
                .iter()
                .find(|e| e.team.as_ref().map(|t| t.name.as_str()) == Some("Team 0"))
                .unwrap()
                .clone()
        };
        let first = team0(1);
        assert_eq!(first.lap_drivers, [1, 11]);
        assert_eq!(first.driver_changes.len(), 1);
        let second = team0(2);
        assert_eq!(second.lap_drivers, [1, 1]);
        assert_eq!(second.driver_changes, []);
    }

    #[test]
    fn the_plan_changes_drivers_in_every_heat_counting_from_its_start() {
        let mut profile = race_profile("r", RaceMode::Laps(2));
        profile.meeting = Some(rotation());
        profile.driver_changes.plan = Some(ChangePlan {
            every: Duration::from_secs(10),
            warn: Duration::from_secs(3),
        });
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
        setup
            .session
            .set_entrants(vec![team_entrant(0), team_entrant(1)])
            .unwrap();
        setup.session.set_start_order(StartOrder::Manual).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(next_change(&setup, 0), Some((11, 10_000)));
        setup.pass(0, 3_000);
        setup.pass(1, 3_500);
        tick_at(&mut setup, 10_000);
        assert_eq!(
            lane_drivers(&setup.session.snapshot()),
            [Some(11), Some(12)]
        );
        setup.pass(0, 12_000);
        setup.pass(1, 12_500);
        assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
        // The next heat begins with the starters and its own interval.
        setup.command_at(20_000, Command::Start).unwrap();
        assert_eq!(lane_drivers(&setup.session.snapshot()), [Some(2), Some(1)]);
        assert_eq!(next_change(&setup, 1), Some((11, 10_000)));
        tick_at(&mut setup, 29_000);
        assert_eq!(lane_drivers(&setup.session.snapshot()), [Some(2), Some(1)]);
        tick_at(&mut setup, 30_000);
        assert_eq!(
            lane_drivers(&setup.session.snapshot()),
            [Some(12), Some(11)]
        );
    }

    #[test]
    fn a_driver_is_on_one_entrant_only() {
        let mut setup = meeting(2, 2, rotation(), &[]);
        assert_eq!(
            setup
                .session
                .set_entrants(vec![team_entrant(0), entrant(11)]),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn a_driver_change_survives_a_crash() {
        let mut before = Setup::new(RaceMode::Laps(10));
        let mut journal = Vec::new();
        before.session.set_lane_entries(vec![team(0)]);
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        before.at(5_000);
        before.session.change_driver(0, 11).unwrap();
        before.pass(0, 8_000);
        before.take_result_changes_and_announcements();
        journal_of(&mut before, &mut journal);

        let mut after = Setup::new(RaceMode::Laps(10));
        after.session.offer_recovery(journal, Some(9_000));
        after.session.recover().unwrap();
        assert_eq!(
            after.session.snapshot().track.lanes[0]
                .driver
                .as_ref()
                .map(|d| d.id),
            Some(11)
        );
        // The replay announces nothing of it again.
        assert!(
            !after
                .session
                .take_announcements()
                .iter()
                .any(|a| matches!(a, AnnouncementDto::DriverChange { .. }))
        );
    }

    #[test]
    fn the_journal_follows_the_run_and_is_cleared_when_it_is_left() {
        let mut setup = Setup::new(RaceMode::Laps(5));
        let mut journal = Vec::new();
        setup.session.select_kind(SessionKind::Race).unwrap();
        journal_of(&mut setup, &mut journal);
        assert!(journal.is_empty());
        setup.command_at(100, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.leave(0, 4_200);
        journal_of(&mut setup, &mut journal);
        assert!(matches!(
            journal[0],
            JournalEntry::Begin {
                kind: SessionKind::Race,
                ..
            }
        ));
        assert!(matches!(journal[1], JournalEntry::Run { .. }));
        assert!(matches!(
            journal[2],
            JournalEntry::Command {
                command: Command::Start,
                at_ms: 100,
                ..
            }
        ));
        // Events of the main device name it too.
        let main = Some(setup.session.track().main_device().id);
        assert_eq!(
            journal[3],
            JournalEntry::Pass {
                lane: 0,
                at_ms: 4_000,
                device: main
            }
        );
        assert_eq!(
            journal[4],
            JournalEntry::Leave {
                lane: 0,
                at_ms: 4_200,
                device: main
            }
        );
        assert_eq!(setup.session.journal_clock(), Some(4_200));
        // A refused command is not recorded.
        assert!(setup.command_at(5_000, Command::EndRun).is_err());
        journal_of(&mut setup, &mut journal);
        assert_eq!(journal.len(), 5);
        setup.command_at(6_000, Command::Discard).unwrap();
        journal_of(&mut setup, &mut journal);
        assert!(journal.is_empty());
        assert_eq!(setup.session.journal_clock(), None);
    }

    /// `journal` as the version before the first and last names wrote it.
    fn with_one_name_per_driver(journal: &[JournalEntry]) -> Vec<JournalEntry> {
        fn forget(value: &mut serde_json::Value) {
            match value {
                serde_json::Value::Object(object) => {
                    object.remove("first_name");
                    object.remove("last_name");
                    object.values_mut().for_each(forget);
                }
                serde_json::Value::Array(items) => items.iter_mut().for_each(forget),
                _ => {}
            }
        }
        let old = |entry: &JournalEntry| {
            let mut value = serde_json::to_value(entry).unwrap();
            forget(&mut value);
            assert!(!value.to_string().contains("first_name"));
            serde_json::from_value(value).unwrap()
        };
        journal.iter().map(old).collect()
    }

    #[test]
    fn a_race_begun_with_one_name_per_driver_continues_with_the_names_split() {
        let crew = vec![
            DriverRef::named(1, "Anna Berg", "BER"),
            DriverRef::named(2, "Bea Lotte Maier", "MAI"),
        ];
        let mut team = roster::spontaneous_team(&crew);
        // As the earlier version had it said.
        team.spoken_name = Some("Anna Berg, Bea Lotte Maier".into());
        let mut before = Setup::new(RaceMode::Laps(10));
        let mut journal = Vec::new();
        before.session.set_lane_entries(vec![
            LaneEntry {
                driver: crew.first().cloned(),
                team: Some(team),
                drivers: crew,
                ..LaneEntry::default()
            },
            LaneEntry {
                driver: Some(DriverRef::named(3, "Cleo", "CLE")),
                ..LaneEntry::default()
            },
        ]);
        before.command_at(1_000, Command::Start).unwrap();
        before.pass(0, 5_000);
        journal_of(&mut before, &mut journal);

        let mut after = Setup::new(RaceMode::Laps(10));
        after
            .session
            .offer_recovery(with_one_name_per_driver(&journal), Some(6_000));
        after.session.recover().unwrap();
        assert_eq!(after.laps(), before.laps());
        let lanes = after.session.snapshot().track.lanes;
        let name = |driver: &DriverRef| (driver.first_name.clone(), driver.last_name.clone());
        let starter = lanes[0].driver.as_ref().unwrap();
        assert_eq!(name(starter), ("Anna".into(), Some("Berg".into())));
        assert_eq!(
            name(&lanes[0].drivers[1]),
            ("Bea Lotte".into(), Some("Maier".into()))
        );
        let team = lanes[0].team.as_ref().unwrap();
        assert_eq!(team.name, "Anna Berg / Bea Lotte Maier");
        assert_eq!(team.spoken_name.as_deref(), Some("Anna, Bea Lotte"));
        let cleo = lanes[1].driver.as_ref().unwrap();
        assert_eq!(name(cleo), ("Cleo".into(), None));
    }

    #[test]
    fn an_interrupted_race_continues_paused_where_it_stopped() {
        let mut before = Setup::new(RaceMode::Laps(10));
        let mut journal = Vec::new();
        before.session.set_lane_entries(vec![driver(0)]);
        before.command_at(1_000, Command::Start).unwrap();
        before.pass(0, 5_000);
        before.pass(1, 5_500);
        before.pass(0, 9_000);
        before.take_result_changes_and_announcements();
        journal_of(&mut before, &mut journal);
        let laps = before.laps();

        // The service starts again; the controller clock starts from 0.
        let mut after = Setup::new(RaceMode::Laps(10));
        after.at(300);
        after.session.offer_recovery(journal.clone(), Some(10_000));
        let offer = after.session.status_now().recovery.unwrap();
        assert_eq!(offer.kind, SessionKind::Race);
        assert_eq!(offer.elapsed_ms, 9_000);
        assert_eq!(after.session.snapshot().state, RaceStatus::Setup);

        after.session.recover().unwrap();
        let snapshot = after.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Paused);
        assert_eq!(after.session.status_now().recovery, None);
        assert_eq!(snapshot.elapsed_ms, 9_000);
        assert_eq!(after.laps(), laps);
        assert_eq!(snapshot.track.lanes[0].driver, driver(0).driver);
        // Nothing of the replay is announced or saved again; the pause is
        // announced and recorded.
        assert_eq!(
            after.session.take_announcements(),
            [AnnouncementDto::RacePaused]
        );
        assert!(after.session.take_result_changes().is_empty());
        let mut more = Vec::new();
        journal_of(&mut after, &mut more);
        assert!(matches!(
            more[..],
            [JournalEntry::Command {
                command: Command::Pause,
                at_ms: 10_000,
                ..
            }]
        ));

        // On the new clock, 300 ms is 10 s of race clock.
        after.command_at(1_300, Command::Resume).unwrap();
        after.pass(0, 4_300);
        let snapshot = after.session.snapshot();
        let lane = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
        assert_eq!(lane.laps, 3);
        assert_eq!(lane.last_lap_ms, Some(5_000));
    }

    #[test]
    fn an_interrupted_race_in_heats_keeps_its_run_and_saved_heats() {
        let mut before = meeting(2, 1, rotation(), &[1, 2, 3]);
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        before.pass(1, 5_000);
        before.command_at(10_000, Command::Start).unwrap();
        before.pass(0, 14_000);
        let (saved, _) = results(&mut before);
        assert_eq!(saved.len(), 1);
        journal_of(&mut before, &mut journal);
        let run = match &journal[1] {
            JournalEntry::Run { id, .. } => id.clone(),
            other => panic!("{other:?}"),
        };

        // Different drivers chosen meanwhile do not matter.
        let mut after = meeting(2, 1, rotation(), &[7, 8]);
        after.session.offer_recovery(journal, Some(14_500));
        after.session.recover().unwrap();
        assert_eq!(start_order(&after), [1, 2, 3]);
        assert!(results(&mut after).0.is_empty());
        after.command_at(100, Command::Resume).unwrap();
        after.pass(1, 1_000);
        let mut saved = Vec::new();
        for change in after.session.take_result_changes() {
            if let ResultChange::Save { run: id, result } = change {
                assert_eq!(id, run);
                saved.push(result.heat.unwrap().number);
            }
        }
        assert_eq!(saved, [2]);
    }

    #[test]
    fn a_race_over_in_the_journal_hands_its_result_over_in_case_it_was_lost() {
        let mut before = Setup::new(RaceMode::Laps(2));
        let mut journal = Vec::new();
        before.session.set_lane_entries(vec![driver(0)]);
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        before.pass(0, 7_900);
        before.command_at(9_000, Command::End).unwrap();
        // The service stopped after writing the journal, before the result.
        let (saved, _) = results(&mut before);
        assert_eq!(saved.len(), 1);
        let run = before.session.run_id().unwrap();
        journal_of(&mut before, &mut journal);

        let mut after = Setup::new(RaceMode::Laps(2));
        after.session.offer_recovery(journal, Some(9_000));
        assert_eq!(after.session.status_now().recovery, None);
        assert_eq!(after.session.take_journal_changes(), [JournalChange::Clear]);
        let rebuilt = rebuilt(&mut after);
        assert_eq!(rebuilt.len(), 1);
        assert_eq!(rebuilt[0].0, run);
        assert_eq!(rebuilt[0].1.kind, ResultKind::Race);
        assert_eq!(rebuilt[0].1.entries, saved[0].entries);
    }

    #[test]
    fn a_race_in_heats_continued_hands_over_the_heats_driven_once_each() {
        let mut before = meeting(2, 1, rotation(), &[1, 2, 3]);
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        before.pass(1, 5_000);
        before.command_at(10_000, Command::Start).unwrap();
        // A penalty for the first heat saves it again.
        before.at(12_000);
        let penalty = PenaltyDto::Time { time_ms: 1_000 };
        before
            .session
            .give_penalty(0, Some(0), penalty, None)
            .unwrap();
        before.pass(0, 14_000);
        let (saved, _) = results(&mut before);
        assert_eq!(saved.len(), 2);
        assert_eq!(saved[0].heat, saved[1].heat);
        journal_of(&mut before, &mut journal);

        let mut after = meeting(2, 1, rotation(), &[1, 2, 3]);
        after.session.offer_recovery(journal, Some(14_500));
        assert!(rebuilt(&mut after).is_empty());
        after.session.recover().unwrap();
        let rebuilt = rebuilt(&mut after);
        assert_eq!(rebuilt.len(), 1);
        // Made anew, it ends when it is made.
        let ended_at = saved[1].ended_at.clone();
        assert_eq!(
            RaceResult {
                ended_at,
                ..rebuilt[0].1.clone()
            },
            saved[1]
        );
    }

    #[test]
    fn a_result_not_saved_is_handed_over_again() {
        let mut setup = Setup::new(RaceMode::Laps(1));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.command_at(5_000, Command::End).unwrap();
        let run = setup.session.run_id().unwrap();
        let (saved, _) = results(&mut setup);
        assert_eq!(saved.len(), 1);
        assert_eq!(results(&mut setup), (vec![], vec![]));
        setup.session.result_not_saved("another run", None);
        assert_eq!(results(&mut setup), (vec![], vec![]));
        setup.session.result_not_saved(&run, None);
        assert_eq!(results(&mut setup).0, saved);
    }

    #[test]
    fn a_race_whose_heats_were_planned_otherwise_is_not_offered() {
        // A journal as written before it recorded the plan's version.
        let old_journal = |mut before: Setup| -> Vec<JournalEntry> {
            before.command_at(0, Command::Start).unwrap();
            before.pass(0, 4_000);
            let mut journal = Vec::new();
            journal_of(&mut before, &mut journal);
            journal
                .iter()
                .map(|entry| {
                    let mut json = serde_json::to_value(entry).unwrap();
                    json.as_object_mut().unwrap().remove("heat_plan");
                    serde_json::from_value(json).unwrap()
                })
                .collect()
        };
        let mut after = Setup::new(RaceMode::Laps(10));
        let journal = old_journal(meeting(2, 2, rotation(), &[1, 2, 3]));
        after.session.offer_recovery(journal, Some(5_000));
        assert_eq!(after.session.status_now().recovery, None);
        assert_eq!(after.session.take_journal_changes(), [JournalChange::Clear]);

        // Other races do not depend on the plan.
        let journal = old_journal(Setup::new(RaceMode::Laps(10)));
        after.session.offer_recovery(journal, Some(5_000));
        assert!(after.session.status_now().recovery.is_some());
    }

    /// A race in heats of three drivers on two lanes, with 20 % of fuel a
    /// lap and nobody refuelling: with full tanks in every heat nobody runs
    /// empty in the second one.
    fn thirsty_heats() -> Setup {
        let mut profile = fuel_profile();
        profile.id = "r".into();
        profile.meeting = Some(rotation());
        let fuel = profile.rules.fuel.as_mut().unwrap();
        fuel.consumption_per_lap = 20.0;
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
        setup
            .session
            .set_entrants([1, 2, 3].map(entrant).into())
            .unwrap();
        setup.session.set_start_order(StartOrder::Manual).unwrap();
        setup
    }

    /// Drives `laps` laps of 4 s on both lanes of the heat that began at
    /// `start`, without stopping.
    fn both_lap(setup: &mut Setup, start: u64, laps: u64) {
        for lap in 1..=laps {
            for lane in [0, 1] {
                let at = start + lap * 4_000 + lane as u64 * 100;
                setup.pass(lane, at);
                setup.leave(lane, at + 50);
            }
        }
    }

    fn percents(snapshot: &Snapshot) -> Vec<(usize, Option<u8>)> {
        let mut lanes: Vec<_> = snapshot
            .standings
            .iter()
            .map(|s| (s.lane, s.fuel.map(|fuel| fuel.percent)))
            .collect();
        lanes.sort_unstable();
        lanes
    }

    /// The tank shown for each driver of the next heat in the plan.
    fn planned_fuel(snapshot: &Snapshot) -> Vec<(i64, Option<u8>)> {
        let meeting = snapshot.meeting.as_ref().unwrap();
        let next = &meeting.heats[meeting.current_heat.unwrap()];
        next.seats
            .iter()
            .map(|seat| (seat.driver, seat.fuel.map(|fuel| fuel.percent)))
            .collect()
    }

    #[test]
    fn between_heats_the_next_drivers_see_the_fuel_they_start_with() {
        let mut setup = thirsty_heats();
        setup.command_at(0, Command::Start).unwrap();
        let first = plan(&setup.session.snapshot())[0].clone();
        assert!(
            planned_fuel(&setup.session.snapshot())
                .iter()
                .all(|(_, fuel)| fuel.is_none())
        );
        both_lap(&mut setup, 0, 3);
        setup.command_at(15_000, Command::EndRun).unwrap();
        let snapshot = setup.session.snapshot();
        // The last heat's result is on show, without tanks as ever.
        assert_eq!(percents(&snapshot), [(0, None), (1, None)]);
        let expected: Vec<(usize, i64, u8)> = plan(&snapshot)[1]
            .iter()
            .map(|&(lane, driver)| {
                let drove = first.iter().any(|&(_, d)| d == driver);
                (lane, driver, if drove { 40 } else { 100 })
            })
            .collect();
        assert!(expected.iter().any(|&(_, _, fuel)| fuel == 40));
        assert!(expected.iter().any(|&(_, _, fuel)| fuel == 100));
        let in_plan: Vec<_> = expected.iter().map(|&(_, d, f)| (d, Some(f))).collect();
        assert_eq!(planned_fuel(&snapshot), in_plan);
        let mut on_lanes: Vec<_> = expected.iter().map(|&(l, _, f)| (l, Some(f))).collect();
        on_lanes.sort_unstable();

        // From the start signal on, and again once the heat was discarded.
        setup.command_at(20_000, Command::Start).unwrap();
        assert_eq!(percents(&setup.session.snapshot()), on_lanes);
        both_lap(&mut setup, 20_000, 1);
        setup.command_at(30_000, Command::DiscardHeat).unwrap();
        assert_eq!(percents(&setup.session.snapshot()), on_lanes);
        assert_eq!(planned_fuel(&setup.session.snapshot()), in_plan);
        setup.command_at(40_000, Command::Start).unwrap();
        assert_eq!(percents(&setup.session.snapshot()), on_lanes);
    }

    #[test]
    fn each_heat_keeps_the_levels_its_drivers_had_from_the_fuel_carried() {
        let mut setup = thirsty_heats();
        setup.command_at(0, Command::Start).unwrap();
        both_lap(&mut setup, 0, 3);
        setup.command_at(15_000, Command::EndRun).unwrap();
        let (saved, _) = results(&mut setup);
        let first = &saved[0];
        assert_eq!(first.kind, ResultKind::Heat);
        assert_eq!(
            first
                .gauges
                .as_ref()
                .and_then(|g| g.fuel.as_ref())
                .map(|f| f.per_lap),
            Some(20.0)
        );
        for entry in &first.entries {
            let levels = entry.levels.as_ref().unwrap();
            assert_eq!(levels.start.fuel, Some(100.0));
            let fuel: Vec<_> = levels.laps.iter().map(|lap| lap.fuel).collect();
            assert_eq!(fuel, [Some(80.0), Some(60.0), Some(40.0)]);
        }
        let drove: Vec<i64> = first
            .entries
            .iter()
            .filter_map(|e| e.driver.as_ref().map(|d| d.id))
            .collect();
        setup.command_at(20_000, Command::Start).unwrap();
        both_lap(&mut setup, 20_000, 1);
        setup.command_at(30_000, Command::EndRun).unwrap();
        let (saved, _) = results(&mut setup);
        let second = saved.iter().find(|r| r.kind == ResultKind::Heat).unwrap();
        for entry in &second.entries {
            let carried = drove.contains(&entry.driver.as_ref().unwrap().id);
            let levels = entry.levels.as_ref().unwrap();
            let start = if carried { 40.0 } else { 100.0 };
            assert_eq!(levels.start.fuel, Some(start));
            assert_eq!(levels.laps[0].fuel, Some(start - 20.0));
        }
        // The overall result has none.
        if let Some(overall) = saved.iter().find(|r| r.kind == ResultKind::Meeting) {
            assert_eq!(overall.gauges, None);
            assert!(overall.entries.iter().all(|e| e.levels.is_none()));
        }
    }

    #[test]
    fn the_lights_call_up_the_next_heat_with_its_fuel() {
        let mut setup = thirsty_heats();
        setup.session.race_profile.start_lights = Some(lights(FalseStart::Report));
        setup.session.hold = || 0.0;
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 20_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        both_lap(&mut setup, 20_000, 3);
        setup.command_at(40_000, Command::EndRun).unwrap();
        setup.command_at(41_000, Command::Start).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
        let shown = percents(&snapshot);
        assert!(shown.iter().any(|(_, fuel)| *fuel == Some(40)), "{shown:?}");
        tick_at(&mut setup, 60_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(percents(&snapshot), shown);
    }

    #[test]
    fn a_car_standing_over_the_start_of_a_heat_did_not_refuel() {
        let mut setup = thirsty_heats();
        setup.command_at(0, Command::Start).unwrap();
        both_lap(&mut setup, 0, 3);
        // Both cars stop on the sensor and are moved only after the next
        // start, by then with another driver's tank.
        for lane in [0, 1] {
            setup.pass(lane, 16_000);
        }
        setup.command_at(16_100, Command::EndRun).unwrap();
        setup.command_at(20_000, Command::Start).unwrap();
        for lane in [0, 1] {
            setup.leave(lane, 20_500);
        }
        setup.command_at(30_000, Command::EndRun).unwrap();
        let (saved, _) = results(&mut setup);
        let refuelled = saved
            .iter()
            .flat_map(|result| &result.events)
            .filter(|event| event.kind == ResultEventKind::Refuel)
            .count();
        assert_eq!(refuelled, 0);
    }

    /// A race of 2 laps on four lanes, drivers on lanes 0 and 1 only.
    fn two_of_four_driven(kind: SessionKind) -> Setup {
        let mut setup = Setup::with(
            vec![track_profile("a", 4)],
            vec![race_profile("r", RaceMode::Laps(2))],
        );
        setup.session.select_kind(kind).unwrap();
        if kind == SessionKind::Mini {
            setup.session.set_mini(mini(2, None, false)).unwrap();
        }
        let empty = LaneEntry::default();
        setup
            .session
            .set_lane_entries(vec![driver(0), driver(1), empty.clone(), empty]);
        setup.command_at(0, Command::Start).unwrap();
        // A car without a driver drives along on lane 2.
        for (lane, at) in [(0, 4_000), (1, 4_500), (2, 4_700), (0, 8_000), (1, 8_500)] {
            setup.pass(lane, at);
        }
        setup
    }

    #[test]
    fn a_race_ends_once_every_lane_with_a_driver_has_finished() {
        for kind in [SessionKind::Race, SessionKind::Mini] {
            let setup = two_of_four_driven(kind);
            assert_eq!(setup.session.snapshot().state, RaceStatus::Over, "{kind:?}");
        }
    }

    #[test]
    fn a_car_on_a_lane_without_a_driver_never_leads() {
        let new = || {
            let mut profile = race_profile("r", RaceMode::Laps(3));
            profile.rules.finish_rule = FinishRule::AfterLeader;
            let mut setup = Setup::with(vec![track_profile("a", 3)], vec![profile]);
            setup
                .session
                .set_lane_entries(vec![driver(0), driver(1), LaneEntry::default()]);
            setup
        };
        let standings = |setup: &Setup| -> Vec<(usize, bool)> {
            let snapshot = setup.session.snapshot();
            snapshot
                .standings
                .iter()
                .map(|s| (s.lane, s.finished))
                .collect()
        };
        let mut setup = new();
        setup.command_at(0, Command::Start).unwrap();
        // A car without a driver drives ahead on lane 2, 3 laps by 6 s.
        for (lane, at) in [(2, 2_000), (2, 4_000), (0, 4_500), (1, 5_000), (2, 6_000)] {
            setup.pass(lane, at);
        }
        setup.pass(0, 9_000);
        assert_eq!(standings(&setup), [(0, false), (1, false), (2, false)]);
        // Begun by a version that let it lead, it is replayed so: its
        // finish made everyone finish at their next pass.
        let mut journal = Vec::new();
        journal_of(&mut setup, &mut journal);
        let mut after = new();
        after
            .session
            .offer_recovery(raced_by(&journal, 5), Some(9_000));
        after.session.recover().unwrap();
        assert_eq!(standings(&after), [(2, true), (0, true), (1, false)]);
    }

    #[test]
    fn a_race_begun_before_waits_for_every_lane_when_recovered() {
        let mut before = two_of_four_driven(SessionKind::Race);
        let mut journal = Vec::new();
        journal_of(&mut before, &mut journal);
        let old: Vec<JournalEntry> = journal
            .iter()
            .map(|entry| {
                let mut json = serde_json::to_value(entry).unwrap();
                if json["type"] == "begin" {
                    json["rules_version"] = 1.into();
                }
                serde_json::from_value(json).unwrap()
            })
            .collect();
        // As raced now, the run is over and nothing is left to continue.
        let mut now = Setup::with(
            vec![track_profile("a", 4)],
            vec![race_profile("r", RaceMode::Laps(2))],
        );
        now.session.offer_recovery(journal, Some(9_000));
        assert!(now.session.recover().is_err());
        // Begun by a version that waited for every lane, it goes on so.
        let mut then = Setup::with(
            vec![track_profile("a", 4)],
            vec![race_profile("r", RaceMode::Laps(2))],
        );
        then.session.offer_recovery(old, Some(9_000));
        then.session.recover().unwrap();
        assert_eq!(then.session.snapshot().state, RaceStatus::Paused);
    }

    /// A simultaneous qualifying of 2 laps on four lanes, drivers on lanes
    /// 0 and 1 only, both done.
    fn two_of_four_qualify() -> Setup {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.qualifying = QualifyingSettings {
            length: QualifyingLength::Laps(2),
            style: QualifyingStyle::Simultaneous,
        };
        let mut setup = Setup::with(vec![track_profile("a", 4)], vec![profile]);
        let empty = LaneEntry::default();
        setup
            .session
            .set_lane_entries(vec![driver(0), driver(1), empty.clone(), empty]);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        // A car without a driver drives along on lane 2.
        for (lane, at) in [(0, 4_000), (1, 4_500), (2, 4_700), (0, 8_000), (1, 8_500)] {
            setup.pass(lane, at);
        }
        setup
    }

    /// `journal` as a version wrote it whose rules were those of
    /// `version`.
    fn raced_by(journal: &[JournalEntry], version: u32) -> Vec<JournalEntry> {
        journal
            .iter()
            .map(|entry| {
                let mut json = serde_json::to_value(entry).unwrap();
                if json["type"] == "begin" {
                    json["rules_version"] = version.into();
                }
                serde_json::from_value(json).unwrap()
            })
            .collect()
    }

    #[test]
    fn a_simultaneous_qualifying_ends_once_every_lane_with_a_driver_has_finished() {
        let mut setup = two_of_four_qualify();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Over);
        let lanes: Vec<usize> = snapshot.standings.iter().map(|s| s.lane).collect();
        assert_eq!(lanes, [0, 1]);
        let (saved, _) = results(&mut setup);
        assert_eq!(saved[0].entries.len(), 2);
        // With no driver on any lane, every lane qualifies.
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.qualifying = QualifyingSettings {
            length: QualifyingLength::Laps(1),
            style: QualifyingStyle::Simultaneous,
        };
        let mut nobody = with_profile(profile);
        nobody.session.select_kind(SessionKind::Qualifying).unwrap();
        nobody.command_at(0, Command::Start).unwrap();
        nobody.pass(0, 4_000);
        assert_eq!(nobody.session.snapshot().state, RaceStatus::Running);
        nobody.pass(1, 4_500);
        assert_eq!(nobody.session.snapshot().state, RaceStatus::Over);
    }

    #[test]
    fn a_qualifying_begun_before_waits_for_every_lane_when_recovered() {
        let mut before = two_of_four_qualify();
        let mut journal = Vec::new();
        journal_of(&mut before, &mut journal);
        let old = raced_by(&journal, 2);
        let mut now = Setup::new(RaceMode::Laps(10));
        now.session.offer_recovery(journal, Some(9_000));
        assert!(
            now.session.recover().is_err(),
            "over, nothing to go on with"
        );
        let mut then = Setup::new(RaceMode::Laps(10));
        then.session.offer_recovery(old, Some(9_000));
        then.session.recover().unwrap();
        let snapshot = then.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Paused);
        assert_eq!(snapshot.standings.len(), 4);
    }

    /// `journal` as a version wrote it that filled every tank for each
    /// heat: neither its profile nor its first entry says anything of it.
    fn from_before_carried_fuel(journal: &[JournalEntry]) -> Vec<JournalEntry> {
        journal
            .iter()
            .map(|entry| {
                let mut json = serde_json::to_value(entry).unwrap();
                if json["type"] == "begin" {
                    json.as_object_mut().unwrap().remove("rules_version");
                    let mut race: serde_json::Value =
                        serde_json::from_str(json["race"].as_str().unwrap()).unwrap();
                    let fuel = race["fuel"].as_object_mut().unwrap();
                    assert!(fuel.remove("carry_between_heats").is_some());
                    json["race"] = race.to_string().into();
                }
                serde_json::from_value(json).unwrap()
            })
            .collect()
    }

    /// Runs a first heat of 3 laps and 4 laps of the second one, and gives
    /// the journal, and the laps and tanks shown then.
    fn second_heat_under_way(setup: &mut Setup) -> (Vec<JournalEntry>, Snapshot) {
        setup.command_at(0, Command::Start).unwrap();
        both_lap(setup, 0, 3);
        setup.command_at(15_000, Command::EndRun).unwrap();
        setup.command_at(20_000, Command::Start).unwrap();
        both_lap(setup, 20_000, 4);
        let mut journal = Vec::new();
        journal_of(setup, &mut journal);
        (journal, setup.session.snapshot())
    }

    #[test]
    fn an_interrupted_race_in_heats_keeps_the_fuel_carried() {
        let mut before = thirsty_heats();
        let (journal, shown) = second_heat_under_way(&mut before);
        // Two laps with the 40 % left; the others did not count.
        assert!(shown.standings.iter().any(|s| s.laps == 2));
        let mut after = thirsty_heats();
        after.session.offer_recovery(journal, Some(37_000));
        after.session.recover().unwrap();
        let recovered = after.session.snapshot();
        assert_eq!(laps_by_lane(&recovered), laps_by_lane(&shown));
        assert_eq!(percents(&recovered), percents(&shown));
    }

    #[test]
    fn a_race_begun_by_an_earlier_version_keeps_full_tanks_in_every_heat() {
        // As the earlier version raced it: every tank full at every start.
        let mut before = thirsty_heats();
        let fuel = before.session.race_profile.rules.fuel.as_mut().unwrap();
        fuel.carry_between_heats = false;
        let (journal, shown) = second_heat_under_way(&mut before);
        assert_eq!(percents(&shown), [(0, Some(20)), (1, Some(20))]);
        assert!(shown.standings.iter().all(|s| s.laps == 4));
        let journal = from_before_carried_fuel(&journal);

        let mut after = thirsty_heats();
        after.session.offer_recovery(journal.clone(), Some(37_000));
        after.session.recover().unwrap();
        let recovered = after.session.snapshot();
        assert_eq!(laps_by_lane(&recovered), laps_by_lane(&shown));
        assert_eq!(percents(&recovered), percents(&shown));

        // So does the third heat.
        after.command_at(100, Command::EndRun).unwrap();
        after.command_at(5_000, Command::Start).unwrap();
        let third = after.session.snapshot();
        assert_eq!(percents(&third), [(0, Some(100)), (1, Some(100))]);

        // Interrupted once more, it is still that version's race.
        let mut journal = journal;
        for change in after.session.take_journal_changes() {
            match change {
                JournalChange::Append(entry) => journal.push(*entry),
                JournalChange::Clear => panic!("the journal goes on"),
            }
        }
        let mut again = thirsty_heats();
        again.session.offer_recovery(journal, Some(60_000));
        again.session.recover().unwrap();
        assert_eq!(percents(&again.session.snapshot()), percents(&third));

        // A new race goes by the stored profile and the new rules.
        after.command_at(6_000, Command::Restart).unwrap();
        assert!(after.session.in_setup());
        after.command_at(10_000, Command::Start).unwrap();
        both_lap(&mut after, 10_000, 3);
        after.command_at(30_000, Command::EndRun).unwrap();
        let fuel = planned_fuel(&after.session.snapshot());
        assert!(fuel.iter().any(|(_, fuel)| *fuel == Some(40)), "{fuel:?}");
    }

    #[test]
    fn race_control_may_discard_an_interrupted_run() {
        let mut before = meeting(2, 1, rotation(), &[1, 2, 3]);
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        before.pass(1, 5_000);
        journal_of(&mut before, &mut journal);

        let mut after = Setup::new(RaceMode::Laps(5));
        after.session.offer_recovery(journal.clone(), None);
        after.session.discard_recovery().unwrap();
        assert_eq!(after.session.status_now().recovery, None);
        let (_, forgotten) = results(&mut after);
        assert_eq!(forgotten.len(), 1);
        assert_eq!(after.session.take_journal_changes(), [JournalChange::Clear]);
        assert_eq!(after.session.recover(), Err(SessionError::NotAllowed));

        // Starting something new also throws it away.
        let mut other = Setup::new(RaceMode::Laps(5));
        other.session.offer_recovery(journal, None);
        other.command_at(0, Command::Start).unwrap();
        assert_eq!(other.session.status_now().recovery, None);
        assert_eq!(results(&mut other).1.len(), 1);
    }

    #[test]
    fn a_run_that_was_over_is_not_offered() {
        let mut before = Setup::new(RaceMode::Laps(1));
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        before.pass(1, 4_500);
        journal_of(&mut before, &mut journal);
        assert!(!journal.is_empty());

        let mut after = Setup::new(RaceMode::Laps(1));
        after.session.offer_recovery(journal, None);
        assert_eq!(after.session.status_now().recovery, None);
        assert_eq!(after.session.take_journal_changes(), [JournalChange::Clear]);
    }

    #[test]
    fn an_interrupted_race_keeps_its_tanks() {
        let tank = |setup: &Setup| {
            let snapshot = setup.session.snapshot();
            let lane = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
            lane.fuel.unwrap()
        };
        let mut before = Setup::with(vec![track_profile("a", 2)], vec![fuel_profile()]);
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        // The car stops on the sensor and refuels from 5 s on.
        before.pass(0, 4_000);
        before.at(7_000);
        assert_eq!(tank(&before).percent, 75);
        journal_of(&mut before, &mut journal);

        let mut after = Setup::with(vec![track_profile("a", 2)], vec![fuel_profile()]);
        after.session.offer_recovery(journal, Some(7_000));
        after.session.recover().unwrap();
        assert_eq!(tank(&after).percent, 75);
        after.command_at(500, Command::Resume).unwrap();
        after.at(2_500);
        assert_eq!(tank(&after).percent, 85);
    }

    // --- Track power and chaos buttons ---------------------------------------

    fn power(setup: &Setup) -> bool {
        setup.session.snapshot().track_power
    }

    #[test]
    fn track_power_is_on_to_drive_and_off_when_stopped() {
        let mut setup = Setup::new(RaceMode::Laps(1));
        // In setup: cars can drive to the grid.
        assert!(power(&setup));
        setup.command_at(0, Command::Start).unwrap();
        assert!(power(&setup));
        setup.command_at(1_000, Command::Pause).unwrap();
        assert!(!power(&setup));
        setup.command_at(2_000, Command::Resume).unwrap();
        assert!(power(&setup));
        setup.pass(0, 5_000);
        setup.pass(1, 6_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        assert!(!power(&setup));
        setup.command_at(7_000, Command::BackToSetup).unwrap();
        assert!(power(&setup));
    }

    #[test]
    fn track_power_is_on_between_heats() {
        let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 5_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
        assert!(power(&setup));
    }

    #[test]
    fn track_power_stays_on_while_the_start_lights_count_down() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        assert!(power(&setup));
        // Called off, before a start: cars can drive to the grid again.
        setup.command_at(1_000, Command::Pause).unwrap();
        assert!(power(&setup));
        setup.command_at(2_000, Command::Start).unwrap();
        tick_at(&mut setup, 6_200);
        setup.command_at(7_000, Command::Pause).unwrap();
        assert!(!power(&setup));
        setup.command_at(10_000, Command::Resume).unwrap();
        assert!(power(&setup));
        // A false start calls the resume off: still paused, so no power.
        setup.pass(0, 11_000);
        assert!(!setup.session.counting_down());
        assert!(!power(&setup));
    }

    #[test]
    fn track_power_can_wait_for_the_start_lights_to_go_out() {
        let mut setup = with_late_power(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        assert!(!power(&setup));
        tick_at(&mut setup, 4_200);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert!(power(&setup));
        setup.command_at(5_000, Command::Pause).unwrap();
        setup.command_at(6_000, Command::Resume).unwrap();
        assert!(!power(&setup));
        tick_at(&mut setup, 10_200);
        assert!(power(&setup));
    }

    #[test]
    fn track_power_is_off_while_an_interrupted_run_is_offered() {
        let mut before = Setup::new(RaceMode::Laps(5));
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        journal_of(&mut before, &mut journal);
        let mut after = Setup::new(RaceMode::Laps(5));
        after.session.offer_recovery(journal, Some(1_000));
        assert!(after.session.status_now().recovery.is_some());
        assert!(!power(&after));
        after.session.discard_recovery().unwrap();
        assert!(power(&after));
    }

    fn chaos(setup: &mut Setup, lane: impl Into<Option<usize>>, millis: u64) {
        setup.at(millis);
        setup.sim.chaos(lane.into()).unwrap();
        let event = setup.events.try_recv().unwrap();
        setup.session.track_event(event);
    }

    #[test]
    fn a_chaos_button_pauses_and_names_its_lane() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.session.take_announcements();
        setup.session.take_journal_changes();
        chaos(&mut setup, 1, 3_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        let events = setup.session.take_announcements();
        assert!(
            events.contains(&AnnouncementDto::ChaosCalled { lane: Some(1) }),
            "{events:?}"
        );
        // Journaled as the pause it is.
        let journaled = setup.session.take_journal_changes();
        assert!(journaled.iter().any(|change| matches!(
            change,
            JournalChange::Append(entry) if matches!(**entry, JournalEntry::Command { command: Command::Pause, at_ms: 3_000, .. })
        )), "{journaled:?}");

        // Already paused: nothing more.
        chaos(&mut setup, 0, 4_000);
        assert_eq!(setup.session.take_announcements(), []);
        // Only race control resumes.
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    }

    /// A device group of `controller` alone, the main device.
    fn main_device(controller: Arc<dyn Controller>) -> DeviceGroup {
        DeviceGroup::single(crate::devices::stand_in(), controller)
    }

    /// A controller that tells the time and can do nothing else.
    struct Bare;

    impl Controller for Bare {
        fn now(&self) -> Timestamp {
            Timestamp::from_millis(0)
        }
    }

    #[test]
    fn the_track_power_and_chaos_buttons_show_if_the_controller_has_them() {
        let setup = Setup::new(RaceMode::Laps(10));
        let track = setup.session.snapshot().track;
        assert!(track.power_relays && track.chaos_buttons);
        let session = Session::new(
            main_device(Arc::new(Bare)),
            vec![track_profile("a", 2)],
            vec![race_profile("r", RaceMode::Laps(10))],
        )
        .unwrap();
        let track = session.snapshot().track;
        assert!(!track.power_relays && !track.chaos_buttons);
        // A controller that halts every car at once also stops the track.
        setup.sim.configure(slotpilot_cc_sim::SimOptions {
            halts: true,
            ..Default::default()
        });
        assert!(setup.session.snapshot().track.power_relays);
    }

    #[test]
    fn events_of_lanes_the_track_does_not_have_are_ignored() {
        // A digital controller reports cars the track profile has no lane
        // for, such as a pace car; the simulator here has eight lanes, the
        // track two.
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.session.take_announcements();
        setup.session.take_journal_changes();
        setup.pass(5, 3_000);
        setup.leave(5, 3_010);
        chaos(&mut setup, 7, 4_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert_eq!(setup.session.take_announcements(), []);
        assert_eq!(setup.session.take_journal_changes(), []);
        let (_, result) = setup.session.run_result().unwrap();
        assert!(
            result
                .events
                .iter()
                .all(|event| event.lane.is_none_or(|lane| lane <= 2)),
            "{:?}",
            result.events
        );
    }

    #[test]
    fn a_chaos_button_without_a_lane_pauses_too() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.session.take_announcements();
        chaos(&mut setup, None, 3_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        assert!(
            setup
                .session
                .take_announcements()
                .contains(&AnnouncementDto::ChaosCalled { lane: None })
        );
    }

    fn switch(setup: &mut Setup, lane: impl Into<Option<usize>>, on: bool, millis: u64) {
        setup.at(millis);
        setup.sim.chaos_switch(lane.into(), on).unwrap();
        let event = setup.events.try_recv().unwrap();
        setup.session.track_event(event);
        // As the service does, with every device ready.
        if setup.session.take_resume_due() {
            setup.session.command(Command::Resume).unwrap();
        }
    }

    #[test]
    fn chaos_switches_pause_until_the_last_is_off() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.session.take_announcements();
        switch(&mut setup, 1, true, 3_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Paused);
        assert_eq!(snapshot.chaos_switches, [Some(1)]);
        assert!(
            setup
                .session
                .take_announcements()
                .contains(&AnnouncementDto::ChaosCalled { lane: Some(1) })
        );
        switch(&mut setup, None, true, 3_500);
        // Race control cannot resume while one is on.
        setup.at(4_000);
        assert_eq!(
            setup.session.command(Command::Resume),
            Err(SessionError::ChaosSwitchOn)
        );
        switch(&mut setup, 1, false, 5_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        switch(&mut setup, None, false, 6_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.chaos_switches, []);
        let kinds: Vec<_> = setup
            .session
            .run_result()
            .unwrap()
            .1
            .events
            .iter()
            .map(|event| (event.kind, event.lane))
            .filter(|(kind, _)| {
                matches!(
                    kind,
                    ResultEventKind::Chaos | ResultEventKind::ChaosOff | ResultEventKind::Resume
                )
            })
            .collect();
        assert_eq!(
            kinds,
            [
                (ResultEventKind::Chaos, Some(2)),
                (ResultEventKind::ChaosOff, Some(2)),
                (ResultEventKind::ChaosOff, None),
                (ResultEventKind::Resume, None),
            ]
        );
    }

    #[test]
    fn switching_the_last_off_leaves_the_resume_to_the_service() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        for (on, millis) in [(true, 3_000), (false, 4_000)] {
            setup.at(millis);
            setup.sim.chaos_switch(Some(0), on).unwrap();
            let event = setup.events.try_recv().unwrap();
            setup.session.track_event(event);
        }
        // The service checks the devices first.
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        assert!(setup.session.take_resume_due());
        assert!(!setup.session.take_resume_due());
    }

    #[test]
    fn switching_off_resumes_only_a_pause_a_switch_made() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.command_at(2_000, Command::Pause).unwrap();
        switch(&mut setup, 0, true, 3_000);
        switch(&mut setup, 0, false, 4_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        // A button's pause, too, waits for race control.
        setup.command_at(5_000, Command::Resume).unwrap();
        chaos(&mut setup, 0, 6_000);
        switch(&mut setup, 1, true, 7_000);
        switch(&mut setup, 1, false, 8_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    }

    #[test]
    fn a_switch_on_in_setup_holds_the_start_and_the_power() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        switch(&mut setup, 0, true, 1_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Setup);
        assert!(!snapshot.track_power);
        assert_eq!(
            setup.command_at(2_000, Command::Start),
            Err(SessionError::ChaosSwitchOn)
        );
        switch(&mut setup, 0, false, 3_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Setup, "it does not start");
        assert!(snapshot.track_power);
        setup.command_at(4_000, Command::Start).unwrap();
    }

    #[test]
    fn switching_off_resumes_through_the_start_lights() {
        let mut setup = with_lights(FalseStart::Report);
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        switch(&mut setup, 0, true, 6_000);
        switch(&mut setup, 0, false, 7_000);
        // The countdown to resuming begins.
        assert_eq!(shown_lights(&setup), red(1));
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        tick_at(&mut setup, 11_200);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    }

    #[test]
    fn a_new_controller_reports_its_switches_again() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        switch(&mut setup, 0, true, 1_000);
        let (_sim, connection) = Simulator::new(2);
        let main = setup.session.track().main_device().id;
        setup.session.attach_device(main, connection.controller);
        assert_eq!(setup.session.snapshot().chaos_switches, []);
    }

    #[test]
    fn a_new_controller_continues_the_race_clock() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.at(5_000);
        // The new controller's clock began again, e.g. after reconnecting.
        let time = Arc::new(Mutex::new(Duration::from_millis(200)));
        let reader = time.clone();
        let (sim, connection) = Simulator::with_clock(8, Arc::new(move || *reader.lock().unwrap()));
        let main = setup.session.track().main_device().id;
        setup.session.attach_device(main, connection.controller);
        assert_eq!(setup.session.snapshot().elapsed_ms, 5_000);
        *time.lock().unwrap() = Duration::from_millis(1_200);
        assert_eq!(setup.session.snapshot().elapsed_ms, 6_000);
        sim.pass(0).unwrap();
        let event = connection.events.try_recv().unwrap();
        setup.session.track_event(event);
        // The pass is at 6 s on the race clock.
        let standing = &setup.session.snapshot().standings[0];
        assert_eq!(standing.last_lap_ms, Some(6_000));
    }

    #[test]
    fn a_lost_connection_pauses_the_run_and_is_announced() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.connection_lost();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        assert_eq!(setup.session.take_announcements(), []);
        setup.command_at(0, Command::Start).unwrap();
        setup.session.take_announcements();
        setup.at(3_000);
        setup.session.connection_lost();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        let events = setup.session.take_announcements();
        assert!(
            events.contains(&AnnouncementDto::ConnectionLost),
            "{events:?}"
        );
    }

    #[test]
    fn a_chaos_button_does_nothing_in_setup_or_after_the_end() {
        let mut setup = Setup::new(RaceMode::Laps(1));
        chaos(&mut setup, 0, 1_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        assert_eq!(setup.session.take_announcements(), []);
        setup.command_at(2_000, Command::Start).unwrap();
        setup.pass(0, 5_000);
        setup.pass(1, 6_000);
        setup.session.take_announcements();
        chaos(&mut setup, 0, 7_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        assert_eq!(setup.session.take_announcements(), []);
    }

    #[test]
    fn a_chaos_button_calls_the_start_lights_off() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        chaos(&mut setup, 0, 2_000);
        tick_at(&mut setup, 5_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        assert!(!setup.session.counting_down());
        assert!(
            setup
                .session
                .take_announcements()
                .contains(&AnnouncementDto::ChaosCalled { lane: Some(0) })
        );
    }

    // --- Start lights -------------------------------------------------------

    fn lights(false_start: FalseStart) -> StartLightSettings {
        StartLightSettings {
            race: Some(StartMode::F1),
            qualifying: Some(StartMode::F1),
            resume: Some(StartMode::F1),
            power: true,
            false_start,
            roll_out: Duration::from_secs(2),
        }
    }

    /// A two-lane session whose starts wait for the start lights; the
    /// lights go out 4.2 s after the countdown begins.
    fn with_lights(false_start: FalseStart) -> Setup {
        with_light_settings(lights(false_start))
    }

    /// `with_lights`, the track power coming only with the start.
    fn with_late_power(false_start: FalseStart) -> Setup {
        with_light_settings(StartLightSettings {
            power: false,
            ..lights(false_start)
        })
    }

    fn with_light_settings(lights: StartLightSettings) -> Setup {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.start_lights = Some(lights);
        let mut setup = with_profile(profile);
        setup.session.hold = || 0.0;
        setup
    }

    fn tick_at(setup: &mut Setup, millis: u64) {
        setup.at(millis);
        setup.session.tick();
    }

    fn shown_lights(setup: &Setup) -> Option<StartLightsDto> {
        setup.session.snapshot().start_lights
    }

    /// The lights of `mode` with nothing lit and not counting.
    fn dark(mode: StartModeDto) -> StartLightsDto {
        StartLightsDto {
            mode,
            counting: false,
            step: 0,
            red: 0,
            green: false,
            yellow: false,
            ambers: 0,
            false_starts: Vec::new(),
        }
    }

    /// Five-light start lights counting down with `red` reds on.
    fn red(red: u8) -> Option<StartLightsDto> {
        Some(StartLightsDto {
            counting: true,
            step: red,
            red,
            ..dark(StartModeDto::F1)
        })
    }

    /// The green of `mode` after the start.
    fn green_of(mode: StartModeDto) -> Option<StartLightsDto> {
        Some(StartLightsDto {
            green: true,
            ..dark(mode)
        })
    }

    /// The yellow of a pause, the run started in `mode`.
    fn yellow_of(mode: StartModeDto) -> Option<StartLightsDto> {
        Some(StartLightsDto {
            yellow: true,
            ..dark(mode)
        })
    }

    #[test]
    fn without_start_lights_a_race_starts_at_once() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert_eq!(shown_lights(&setup), None);
    }

    #[test]
    fn a_race_starts_when_the_lights_go_out() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(1_000, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        assert!(setup.session.counting_down());
        assert_eq!(shown_lights(&setup), red(1));
        tick_at(&mut setup, 5_000);
        assert_eq!(shown_lights(&setup), red(5));
        tick_at(&mut setup, 5_199);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        assert_eq!(setup.session.take_announcements(), []);

        tick_at(&mut setup, 6_200);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert!(!setup.session.counting_down());
        // The race began when the lights went out, at 5.2 s.
        assert_eq!(snapshot.elapsed_ms, 1_000);
        assert_eq!(snapshot.start_lights, green_of(StartModeDto::F1));
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::RaceStarted]
        );
        tick_at(&mut setup, 8_200);
        assert_eq!(shown_lights(&setup), None);
    }

    /// The names given to runs since the last look, by run.
    fn names(setup: &mut Setup) -> Vec<(String, String)> {
        setup
            .session
            .take_result_changes()
            .into_iter()
            .filter_map(|change| match change {
                ResultChange::Name { run, name } => Some((run, name)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_run_is_named_when_it_begins() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.name_next_run(Some("Club race".to_owned()));
        setup.command_at(0, Command::Start).unwrap();
        let run = setup.session.run_id().unwrap();
        assert_eq!(names(&mut setup), [(run.clone(), "Club race".to_owned())]);
        // Kept for a restart, which begins a new run of the same name.
        setup.command_at(1_000, Command::Restart).unwrap();
        setup.command_at(2_000, Command::Start).unwrap();
        let again = setup.session.run_id().unwrap();
        assert_ne!(again, run);
        assert_eq!(names(&mut setup), [(again, "Club race".to_owned())]);
    }

    #[test]
    fn the_name_of_the_next_run_is_shared_until_race_control_sets_up_the_next() {
        let mut setup = Setup::new(RaceMode::Laps(1));
        assert_eq!(setup.session.snapshot().next_run_name, None);
        setup.session.name_next_run(Some("Club race".to_owned()));
        assert_eq!(
            setup.session.snapshot().next_run_name.as_deref(),
            Some("Club race")
        );
        // Discarded, the run is started again under the same name.
        setup.command_at(0, Command::Start).unwrap();
        setup.command_at(500, Command::Discard).unwrap();
        names(&mut setup);
        setup.command_at(1_000, Command::Start).unwrap();
        let run = setup.session.run_id().unwrap();
        assert_eq!(names(&mut setup), [(run, "Club race".to_owned())]);
        assert_eq!(
            setup.session.snapshot().next_run_name.as_deref(),
            Some("Club race"),
            "shown while the run is under way"
        );
        setup.pass(0, 3_000);
        setup.pass(1, 3_500);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        assert_eq!(
            setup.session.snapshot().next_run_name.as_deref(),
            Some("Club race")
        );
        setup.command_at(5_000, Command::BackToSetup).unwrap();
        assert_eq!(setup.session.snapshot().next_run_name, None);
        setup.command_at(6_000, Command::Start).unwrap();
        assert_eq!(names(&mut setup), []);
    }

    #[test]
    fn the_next_heat_keeps_the_name_of_its_run() {
        let mut setup = meeting(2, 5, rotation(), &[1, 2, 3]);
        setup.session.name_next_run(Some("Club race".to_owned()));
        setup.command_at(0, Command::Start).unwrap();
        let run = setup.session.run_id().unwrap();
        assert_eq!(names(&mut setup), [(run.clone(), "Club race".to_owned())]);
        setup.command_at(6_000, Command::EndRun).unwrap();
        setup.session.name_next_run(Some("Final".to_owned()));
        setup.command_at(10_000, Command::Start).unwrap();
        assert_eq!(setup.session.run_id().unwrap(), run);
        assert_eq!(names(&mut setup), []);
    }

    #[test]
    fn a_run_is_named_when_the_lights_go_out() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.session.name_next_run(Some("Club race".to_owned()));
        setup.command_at(1_000, Command::Start).unwrap();
        assert_eq!(names(&mut setup), []);
        tick_at(&mut setup, 6_200);
        let run = setup.session.run_id().unwrap();
        assert_eq!(names(&mut setup), [(run, "Club race".to_owned())]);
    }

    #[test]
    fn a_pass_after_the_lights_went_out_counts_even_before_the_next_tick() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 6_000);
        assert_eq!(setup.laps(), [(0, 1), (1, 0)]);
        let best = setup.session.snapshot().standings[0].best_lap_ms;
        assert_eq!(best, Some(1_800));
    }

    #[test]
    fn nothing_changes_in_setup_while_the_lights_count_down() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        assert!(!setup.session.in_setup());
        assert_eq!(
            setup.session.select_kind(SessionKind::Practice),
            Err(SessionError::NotAllowed)
        );
        assert_eq!(
            setup.command_at(1_000, Command::Start),
            Err(SessionError::NotAllowed)
        );
        assert_eq!(
            setup.command_at(1_000, Command::Resume),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn a_pause_calls_the_countdown_off() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        setup.command_at(2_000, Command::Pause).unwrap();
        assert!(setup.session.in_setup());
        assert_eq!(shown_lights(&setup), None);
        tick_at(&mut setup, 10_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        // Race control starts again.
        setup.command_at(10_000, Command::Start).unwrap();
        tick_at(&mut setup, 14_200);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    }

    #[test]
    fn a_false_start_can_stop_the_countdown() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 2_500);
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::FalseStart {
                lane: 1,
                aborted: true
            }]
        );
        assert!(setup.session.in_setup());
        tick_at(&mut setup, 6_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        let mut journal = Vec::new();
        journal_of(&mut setup, &mut journal);
        assert!(journal.is_empty());
    }

    #[test]
    fn a_car_rolling_out_after_the_pause_makes_no_false_start() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        setup.command_at(10_000, Command::Pause).unwrap();
        setup.command_at(10_100, Command::Resume).unwrap();
        setup.session.take_announcements();
        setup.pass(1, 11_999);
        assert!(setup.session.counting_down());
        assert_eq!(setup.session.take_announcements(), []);
        // From 2 s after the pause on, a car that moves is early.
        setup.pass(0, 12_000);
        assert!(!setup.session.counting_down());
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::FalseStart {
                lane: 0,
                aborted: true
            }]
        );
    }

    #[test]
    fn the_race_profile_says_how_long_cars_may_roll_out() {
        for (roll_out, counting) in [(0, false), (1_900, false), (1_901, true)] {
            let mut setup = with_light_settings(StartLightSettings {
                roll_out: Duration::from_millis(roll_out),
                ..lights(FalseStart::Abort)
            });
            setup.command_at(0, Command::Start).unwrap();
            tick_at(&mut setup, 4_200);
            setup.command_at(10_000, Command::Pause).unwrap();
            setup.command_at(10_100, Command::Resume).unwrap();
            setup.pass(1, 11_900);
            assert_eq!(setup.session.counting_down(), counting, "{roll_out} ms");
        }
    }

    #[test]
    fn a_false_start_can_be_announced_while_the_start_goes_ahead() {
        let mut setup = with_lights(FalseStart::Report);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 2_500);
        setup.pass(1, 3_000);
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::FalseStart {
                lane: 1,
                aborted: false
            }]
        );
        tick_at(&mut setup, 4_200);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        // Passes before the start do not count.
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    }

    /// `with_lights`, on a controller with start lights of its own.
    fn with_own_lights(false_start: FalseStart) -> Setup {
        let setup = with_lights(false_start);
        setup.sim.configure(slotpilot_cc_sim::SimOptions {
            own_start_lights: true,
            ..Default::default()
        });
        setup
    }

    /// The controller reports `event` at `millis`.
    fn report(setup: &mut Setup, millis: u64, event: impl FnOnce(Timestamp) -> TrackEvent) {
        setup.at(millis);
        setup
            .session
            .track_event(event(Timestamp::from_millis(millis)));
    }

    #[test]
    fn a_controller_with_start_lights_of_its_own_says_when_they_go_out() {
        let mut setup = with_own_lights(FalseStart::Abort);
        setup.command_at(1_000, Command::Start).unwrap();
        assert!(setup.session.counting_down());
        assert_eq!(shown_lights(&setup), red(0));
        report(&mut setup, 1_000, |at| TrackEvent::StartLights {
            red: 1,
            at,
        });
        assert_eq!(shown_lights(&setup), red(1));
        report(&mut setup, 5_000, |at| TrackEvent::StartLights {
            red: 5,
            at,
        });
        // The service's own timing no longer counts.
        tick_at(&mut setup, 9_000);
        assert!(setup.session.counting_down());
        assert_eq!(shown_lights(&setup), red(5));
        // Lights out as the controller timed them, reported a bit later.
        setup.at(9_600);
        setup.session.track_event(TrackEvent::LightsOut {
            at: Timestamp::from_millis(9_500),
        });
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.elapsed_ms, 100);
        assert_eq!(snapshot.start_lights, green_of(StartModeDto::F1));
        tick_at(&mut setup, 12_500);
        assert_eq!(shown_lights(&setup), None);
    }

    #[test]
    fn a_controller_with_start_lights_of_its_own_judges_false_starts() {
        let mut setup = with_own_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        // A pass alone is no false start: the controller says.
        setup.pass(1, 2_500);
        assert!(setup.session.counting_down());
        assert_eq!(setup.session.take_announcements(), []);
        report(&mut setup, 2_500, |at| TrackEvent::FalseStart {
            lane: 1,
            at,
        });
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::FalseStart {
                lane: 1,
                aborted: true
            }]
        );
        assert!(setup.session.in_setup());
        // Lights out of a countdown called off change nothing.
        report(&mut setup, 4_500, |at| TrackEvent::LightsOut { at });
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    }

    #[test]
    fn the_journal_records_the_start_when_the_lights_go_out() {
        let mut setup = with_lights(FalseStart::Abort);
        let mut journal = Vec::new();
        setup.command_at(0, Command::Start).unwrap();
        journal_of(&mut setup, &mut journal);
        assert!(journal.is_empty());
        tick_at(&mut setup, 4_500);
        journal_of(&mut setup, &mut journal);
        assert!(matches!(journal[0], JournalEntry::Begin { .. }));
        assert!(journal.iter().any(|entry| matches!(
            entry,
            JournalEntry::Command {
                command: Command::Start,
                at_ms: 4_200,
                ..
            }
        )));
    }

    #[test]
    fn a_pause_shows_yellow_and_the_lights_count_down_to_resume() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        setup.command_at(10_000, Command::Pause).unwrap();
        assert_eq!(shown_lights(&setup), yellow_of(StartModeDto::F1));
        setup.command_at(20_000, Command::Resume).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        assert_eq!(shown_lights(&setup), red(1));
        tick_at(&mut setup, 24_200);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    }

    fn lamps(red: u8, green: bool, yellow: bool) -> Lights {
        Lights::f1(red, green, yellow)
    }

    /// `with_lights` with start lights on the controller; yellow flashes
    /// if `yellow_blinks`.
    fn with_wired_lights(yellow_blinks: bool) -> Setup {
        let mut setup = with_lights(FalseStart::Abort);
        setup.session.track.main_device_mut().start_lights = vec![f1_light(yellow_blinks)];
        setup
    }

    /// A five-light start light on the controller's outputs with one red and
    /// a yellow that flashes if `yellow_blinks`.
    fn f1_light(yellow_blinks: bool) -> StartLight {
        let out = |output| LampOutput {
            output,
            on: slotpilot_store::Level::High,
        };
        StartLight::Outputs {
            light_type: LightType::F1,
            red: vec![out(1)],
            green: None,
            yellow: Some(out(2)),
            ambers: Vec::new(),
            yellow_blinks,
        }
    }

    #[test]
    fn the_controller_lamps_follow_the_start_lights() {
        let mut setup = with_wired_lights(true);
        assert_eq!(setup.session.lamps(), Lights::default());
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.lamps(), lamps(1, false, false));
        setup.at(4_199);
        assert_eq!(setup.session.lamps(), lamps(5, false, false));
        // Green shows the moment the lights go out, even before the tick
        // that starts the race.
        setup.at(4_200);
        assert_eq!(setup.session.lamps(), lamps(0, true, false));
        tick_at(&mut setup, 4_300);
        assert_eq!(setup.session.lamps(), lamps(0, true, false));
        tick_at(&mut setup, 7_200);
        assert_eq!(setup.session.lamps(), Lights::default());
    }

    #[test]
    fn the_yellow_lamp_flashes_during_a_pause_unless_it_is_steady() {
        let mut setup = with_wired_lights(true);
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        setup.command_at(10_000, Command::Pause).unwrap();
        let yellow = |setup: &mut Setup, millis| {
            setup.at(millis);
            setup.session.lamps().f1.yellow
        };
        assert!(yellow(&mut setup, 10_000));
        // A traffic light shows its yellow too, a drag tree its ambers.
        let paused = setup.session.lamps();
        assert!(paused.traffic_light.yellow);
        assert_eq!(paused.drag_tree.ambers, 0b111);
        assert!(yellow(&mut setup, 10_499));
        assert!(!yellow(&mut setup, 10_500));
        assert_eq!(setup.session.lamps(), Lights::default());
        assert!(!yellow(&mut setup, 10_999));
        assert!(yellow(&mut setup, 11_000));

        let mut steady = with_wired_lights(false);
        steady.command_at(0, Command::Start).unwrap();
        tick_at(&mut steady, 4_200);
        steady.command_at(10_000, Command::Pause).unwrap();
        assert!(yellow(&mut steady, 10_500));
        steady.command_at(11_000, Command::Resume).unwrap();
        assert_eq!(steady.session.lamps(), lamps(1, false, false));
    }

    #[test]
    fn a_pause_during_the_countdown_to_resume_stays_paused() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        setup.command_at(10_000, Command::Pause).unwrap();
        setup.command_at(20_000, Command::Resume).unwrap();
        setup.command_at(21_000, Command::Pause).unwrap();
        tick_at(&mut setup, 30_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        assert!(shown_lights(&setup).unwrap().yellow);
        // Ending the race works during the countdown as well.
        setup.command_at(31_000, Command::Resume).unwrap();
        setup.command_at(32_000, Command::End).unwrap();
        assert!(!setup.session.counting_down());
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    }

    #[test]
    fn each_occasion_for_the_lights_is_chosen_on_its_own() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.start_lights = Some(StartLightSettings {
            race: Some(StartMode::F1),
            qualifying: None,
            resume: None,
            power: true,
            false_start: FalseStart::Abort,
            roll_out: Duration::from_secs(2),
        });
        let mut setup = with_profile(profile);
        setup.session.hold = || 0.0;
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        setup.command_at(1_000, Command::Discard).unwrap();

        setup.session.select_kind(SessionKind::Race).unwrap();
        setup.command_at(2_000, Command::Start).unwrap();
        assert!(setup.session.counting_down());
        tick_at(&mut setup, 6_200);
        setup.command_at(7_000, Command::Pause).unwrap();
        setup.command_at(8_000, Command::Resume).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    }

    /// `with_lights` whose race starts in `mode`.
    fn with_race_mode(mode: StartMode, false_start: FalseStart) -> Setup {
        with_light_settings(StartLightSettings {
            race: Some(mode),
            ..lights(false_start)
        })
    }

    /// The lights of `mode` counting down at `step` with `red` reds and
    /// the `ambers` on.
    fn counting(mode: StartModeDto, step: u8, red: u8, ambers: u8) -> Option<StartLightsDto> {
        Some(StartLightsDto {
            counting: true,
            step,
            red,
            ambers,
            ..dark(mode)
        })
    }

    #[test]
    fn the_f1_lights_show_their_mode_and_step() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(shown_lights(&setup), counting(StartModeDto::F1, 1, 1, 0));
        tick_at(&mut setup, 3_000);
        assert_eq!(shown_lights(&setup), counting(StartModeDto::F1, 4, 4, 0));
        tick_at(&mut setup, 4_199);
        assert_eq!(shown_lights(&setup), counting(StartModeDto::F1, 5, 5, 0));
        tick_at(&mut setup, 4_200);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert_eq!(shown_lights(&setup), green_of(StartModeDto::F1));
    }

    #[test]
    fn the_traffic_light_counts_three_steps_without_a_hold() {
        let mut setup = with_race_mode(StartMode::TrafficLight, FalseStart::Abort);
        setup.session.hold = || 1.0;
        let mode = StartModeDto::TrafficLight;
        setup.command_at(0, Command::Start).unwrap();
        assert!(setup.session.counting_down());
        // Red, then red and yellow (amber bit 0) twice.
        assert_eq!(shown_lights(&setup), counting(mode, 1, 1, 0));
        tick_at(&mut setup, 999);
        assert_eq!(shown_lights(&setup), counting(mode, 1, 1, 0));
        tick_at(&mut setup, 1_000);
        assert_eq!(shown_lights(&setup), counting(mode, 2, 1, 1));
        tick_at(&mut setup, 2_999);
        assert_eq!(shown_lights(&setup), counting(mode, 3, 1, 1));
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        tick_at(&mut setup, 3_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.start_lights, green_of(mode));
        tick_at(&mut setup, 6_000);
        assert_eq!(shown_lights(&setup), None);
    }

    #[test]
    fn the_drag_sportsman_lights_its_ambers_one_after_the_other() {
        let mut setup = with_race_mode(StartMode::DragSportsman, FalseStart::Abort);
        let mode = StartModeDto::DragSportsman;
        setup.command_at(0, Command::Start).unwrap();
        // Dark during the hold, 0.2 s here.
        assert_eq!(shown_lights(&setup), counting(mode, 0, 0, 0));
        tick_at(&mut setup, 200);
        assert_eq!(shown_lights(&setup), counting(mode, 1, 0, 0b001));
        tick_at(&mut setup, 700);
        assert_eq!(shown_lights(&setup), counting(mode, 2, 0, 0b010));
        tick_at(&mut setup, 1_699);
        assert_eq!(shown_lights(&setup), counting(mode, 3, 0, 0b100));
        tick_at(&mut setup, 1_700);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert_eq!(shown_lights(&setup), green_of(mode));
    }

    #[test]
    fn the_drag_pro_lights_all_ambers_then_green() {
        let mut setup = with_race_mode(StartMode::DragPro, FalseStart::Abort);
        // The hold comes from the same random source as the five-light start's.
        setup.session.hold = || 1.0;
        let mode = StartModeDto::DragPro;
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 2_999);
        assert_eq!(shown_lights(&setup), counting(mode, 0, 0, 0));
        tick_at(&mut setup, 3_000);
        assert_eq!(shown_lights(&setup), counting(mode, 1, 0, 0b111));
        tick_at(&mut setup, 3_399);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        tick_at(&mut setup, 3_400);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert_eq!(shown_lights(&setup), green_of(mode));
    }

    #[test]
    fn race_control_starts_at_once_with_green() {
        let mut setup = with_race_mode(StartMode::RaceControl, FalseStart::Abort);
        setup.command_at(1_000, Command::Start).unwrap();
        assert!(!setup.session.counting_down());
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.elapsed_ms, 0);
        assert_eq!(snapshot.start_lights, green_of(StartModeDto::RaceControl));
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::RaceStarted]
        );
        // No countdown, so no false start: the first pass is a lap.
        setup.pass(1, 3_000);
        assert_eq!(setup.laps(), [(1, 1), (0, 0)]);
        use ResultEventKind as K;
        assert_eq!(
            log_of(&setup)[..2],
            [(K::LightsOut, 0.0, None, None), (K::Start, 0.0, None, None)]
        );
        tick_at(&mut setup, 4_000);
        assert_eq!(shown_lights(&setup), None);
    }

    #[test]
    fn race_control_starts_at_once_on_a_controller_with_start_lights_of_its_own() {
        let mut setup = with_own_lights(FalseStart::Abort);
        setup.session.race_profile.start_lights = Some(StartLightSettings {
            race: Some(StartMode::RaceControl),
            ..lights(FalseStart::Abort)
        });
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    }

    #[test]
    fn a_controller_with_start_lights_of_its_own_counts_down_any_other_mode() {
        let mut setup = with_own_lights(FalseStart::Abort);
        setup.session.race_profile.start_lights = Some(StartLightSettings {
            race: Some(StartMode::TrafficLight),
            ..lights(FalseStart::Abort)
        });
        setup.command_at(0, Command::Start).unwrap();
        report(&mut setup, 1_000, |at| TrackEvent::StartLights {
            red: 2,
            at,
        });
        tick_at(&mut setup, 5_000);
        assert!(setup.session.counting_down());
        // Its reds show, as five-light start lights.
        assert_eq!(shown_lights(&setup), red(2));
        report(&mut setup, 6_000, |at| TrackEvent::LightsOut { at });
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    }

    #[test]
    fn a_le_mans_start_sends_the_drivers_off_and_cuts_the_power_until_green() {
        let mut setup = with_race_mode(StartMode::LeMans, FalseStart::Abort);
        let mode = StartModeDto::LeMans;
        assert!(power(&setup));
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::ToStartPositions]
        );
        // Dark and without power while the drivers get ready, although
        // the race profile keeps the power on during countdowns.
        assert_eq!(shown_lights(&setup), counting(mode, 0, 0, 0));
        assert!(!power(&setup));
        tick_at(&mut setup, 2_999);
        assert!(!power(&setup));
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        tick_at(&mut setup, 3_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.start_lights, green_of(mode));
        assert!(snapshot.track_power);
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::RaceStarted]
        );
    }

    #[test]
    fn a_le_mans_start_waits_a_random_three_to_eight_seconds() {
        let mut setup = with_race_mode(StartMode::LeMans, FalseStart::Abort);
        setup.session.hold = || 1.0;
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 7_999);
        assert!(setup.session.counting_down());
        tick_at(&mut setup, 8_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    }

    #[test]
    fn a_false_start_called_off_stays_red_for_three_seconds() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 2_500);
        assert!(!setup.session.counting_down());
        let shown = Some(StartLightsDto {
            false_starts: vec![1],
            ..dark(StartModeDto::F1)
        });
        assert_eq!(shown_lights(&setup), shown);
        tick_at(&mut setup, 5_499);
        assert_eq!(shown_lights(&setup), shown);
        tick_at(&mut setup, 5_500);
        assert_eq!(shown_lights(&setup), None);
    }

    #[test]
    fn a_false_start_on_a_drag_tree_lights_its_red() {
        let mut setup = with_race_mode(StartMode::DragPro, FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 100);
        assert_eq!(
            shown_lights(&setup),
            Some(StartLightsDto {
                red: 1,
                false_starts: vec![0],
                ..dark(StartModeDto::DragPro)
            })
        );
        // A new countdown begins without it.
        setup.command_at(1_000, Command::Start).unwrap();
        assert_eq!(
            shown_lights(&setup),
            counting(StartModeDto::DragPro, 0, 0, 0)
        );
    }

    #[test]
    fn a_reported_false_start_stays_red_until_three_seconds_after_the_start() {
        let mut setup = with_race_mode(StartMode::DragSportsman, FalseStart::Report);
        let mode = StartModeDto::DragSportsman;
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 100);
        assert_eq!(
            shown_lights(&setup),
            Some(StartLightsDto {
                red: 1,
                false_starts: vec![1],
                ..counting(mode, 0, 0, 0).unwrap()
            })
        );
        setup.pass(0, 600);
        assert_eq!(shown_lights(&setup).unwrap().false_starts, [1, 0]);
        tick_at(&mut setup, 1_700);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        let after = Some(StartLightsDto {
            red: 1,
            green: true,
            false_starts: vec![1, 0],
            ..dark(mode)
        });
        assert_eq!(shown_lights(&setup), after);
        tick_at(&mut setup, 4_699);
        assert_eq!(shown_lights(&setup), after);
        tick_at(&mut setup, 4_700);
        assert_eq!(shown_lights(&setup), None);
    }

    #[test]
    fn a_resume_counts_down_in_its_own_mode_and_the_pause_shows_the_start_mode() {
        let mut setup = with_light_settings(StartLightSettings {
            resume: Some(StartMode::TrafficLight),
            ..lights(FalseStart::Abort)
        });
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        setup.command_at(10_000, Command::Pause).unwrap();
        assert_eq!(shown_lights(&setup), yellow_of(StartModeDto::F1));
        setup.command_at(20_000, Command::Resume).unwrap();
        assert_eq!(
            shown_lights(&setup),
            counting(StartModeDto::TrafficLight, 1, 1, 0)
        );
        tick_at(&mut setup, 23_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert_eq!(shown_lights(&setup), green_of(StartModeDto::TrafficLight));
        // A pause shows the mode the run was started with again.
        setup.command_at(30_000, Command::Pause).unwrap();
        assert_eq!(shown_lights(&setup), yellow_of(StartModeDto::F1));
    }

    #[test]
    fn a_resume_by_race_control_goes_on_at_once() {
        let mut setup = with_light_settings(StartLightSettings {
            resume: Some(StartMode::RaceControl),
            ..lights(FalseStart::Abort)
        });
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        setup.command_at(10_000, Command::Pause).unwrap();
        setup.command_at(20_000, Command::Resume).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert_eq!(shown_lights(&setup), green_of(StartModeDto::RaceControl));
    }

    /// `with_wired_lights` (yellow steady) whose races start in `mode`.
    fn with_wired_mode(mode: StartMode, false_start: FalseStart) -> Setup {
        let mut setup = with_wired_lights(false);
        setup.session.race_profile.start_lights = Some(StartLightSettings {
            race: Some(mode),
            ..lights(false_start)
        });
        setup
    }

    /// A light's lamps: the `red` bits, the `yellow`, the `ambers` bits
    /// and the `green`.
    fn lit(red: u8, yellow: bool, ambers: u8, green: bool) -> Lamps {
        Lamps {
            red,
            yellow,
            ambers,
            green,
        }
    }

    const DARK: Lamps = Lamps {
        red: 0,
        yellow: false,
        ambers: 0,
        green: false,
    };

    /// The lamps of the five-light start lights, the traffic lights and the
    /// drag trees.
    fn by_type(setup: &Setup) -> (Lamps, Lamps, Lamps) {
        let lights = setup.session.lamps();
        (lights.f1, lights.traffic_light, lights.drag_tree)
    }

    #[test]
    fn a_light_of_another_type_stays_dark_in_a_countdown_but_shows_the_pause() {
        let mut setup = with_wired_lights(false);
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(by_type(&setup), (lit(0b1, false, 0, false), DARK, DARK));
        tick_at(&mut setup, 1_000);
        assert_eq!(by_type(&setup), (lit(0b11, false, 0, false), DARK, DARK));
        tick_at(&mut setup, 4_200);
        assert_eq!(by_type(&setup), (lit(0, false, 0, true), DARK, DARK));
        setup.command_at(10_000, Command::Pause).unwrap();
        assert_eq!(
            by_type(&setup),
            (
                lit(0, true, 0, false),
                lit(0, true, 0, false),
                lit(0, false, 0b111, false)
            )
        );
    }

    #[test]
    fn a_traffic_light_at_the_track_counts_down_a_traffic_light_start() {
        let mut setup = with_wired_mode(StartMode::TrafficLight, FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(by_type(&setup), (DARK, lit(1, false, 0, false), DARK));
        tick_at(&mut setup, 1_000);
        assert_eq!(by_type(&setup), (DARK, lit(1, true, 0, false), DARK));
        tick_at(&mut setup, 2_999);
        assert_eq!(by_type(&setup), (DARK, lit(1, true, 0, false), DARK));
        tick_at(&mut setup, 3_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert_eq!(by_type(&setup), (DARK, lit(0, false, 0, true), DARK));
        tick_at(&mut setup, 6_000);
        assert_eq!(by_type(&setup), (DARK, DARK, DARK));
        // A pause shows on every light, the drag tree with its ambers.
        setup.command_at(10_000, Command::Pause).unwrap();
        assert_eq!(
            by_type(&setup),
            (
                lit(0, true, 0, false),
                lit(0, true, 0, false),
                lit(0, false, 0b111, false)
            )
        );
    }

    #[test]
    fn a_drag_tree_at_the_track_counts_down_a_drag_start() {
        let mut setup = with_wired_mode(StartMode::DragSportsman, FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        // Dark during the hold, 0.2 s here.
        assert_eq!(by_type(&setup), (DARK, DARK, DARK));
        tick_at(&mut setup, 200);
        assert_eq!(by_type(&setup), (DARK, DARK, lit(0, false, 0b001, false)));
        tick_at(&mut setup, 700);
        assert_eq!(by_type(&setup), (DARK, DARK, lit(0, false, 0b010, false)));
        tick_at(&mut setup, 1_200);
        assert_eq!(by_type(&setup), (DARK, DARK, lit(0, false, 0b100, false)));
        tick_at(&mut setup, 1_700);
        assert_eq!(by_type(&setup), (DARK, DARK, lit(0, false, 0, true)));
    }

    #[test]
    fn a_false_start_called_off_lights_the_drag_trees_red_for_three_seconds() {
        let mut setup = with_wired_mode(StartMode::DragPro, FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 100);
        assert!(!setup.session.counting_down());
        assert_eq!(by_type(&setup), (DARK, DARK, lit(1, false, 0, false)));
        tick_at(&mut setup, 3_099);
        assert_eq!(by_type(&setup), (DARK, DARK, lit(1, false, 0, false)));
        tick_at(&mut setup, 3_100);
        assert_eq!(by_type(&setup), (DARK, DARK, DARK));
    }

    #[test]
    fn a_reported_false_start_lights_the_drag_trees_red_until_after_the_start() {
        let mut setup = with_wired_mode(StartMode::DragSportsman, FalseStart::Report);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 100);
        assert_eq!(by_type(&setup), (DARK, DARK, lit(1, false, 0, false)));
        tick_at(&mut setup, 200);
        assert_eq!(by_type(&setup), (DARK, DARK, lit(1, false, 0b001, false)));
        tick_at(&mut setup, 1_700);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert_eq!(by_type(&setup), (DARK, DARK, lit(1, false, 0, true)));
        tick_at(&mut setup, 4_699);
        assert_eq!(by_type(&setup), (DARK, DARK, lit(1, false, 0, true)));
        tick_at(&mut setup, 4_700);
        assert_eq!(by_type(&setup), (DARK, DARK, DARK));
    }

    #[test]
    fn race_control_and_le_mans_show_green_on_every_light() {
        let green = lit(0, false, 0, true);
        let mut race_control = with_wired_mode(StartMode::RaceControl, FalseStart::Abort);
        race_control.command_at(1_000, Command::Start).unwrap();
        assert_eq!(by_type(&race_control), (green, green, green));
        tick_at(&mut race_control, 4_000);
        assert_eq!(by_type(&race_control), (DARK, DARK, DARK));

        let mut le_mans = with_wired_mode(StartMode::LeMans, FalseStart::Abort);
        le_mans.command_at(0, Command::Start).unwrap();
        // Dark while the drivers get ready.
        assert_eq!(by_type(&le_mans), (DARK, DARK, DARK));
        tick_at(&mut le_mans, 3_000);
        assert_eq!(le_mans.session.snapshot().state, RaceStatus::Running);
        assert_eq!(by_type(&le_mans), (green, green, green));
    }

    #[test]
    fn a_controller_with_start_lights_of_its_own_shows_its_reds_on_f1_lights() {
        let mut setup = with_own_lights(FalseStart::Abort);
        setup.session.track.main_device_mut().start_lights = vec![f1_light(false)];
        setup.session.race_profile.start_lights = Some(StartLightSettings {
            race: Some(StartMode::TrafficLight),
            ..lights(FalseStart::Abort)
        });
        setup.command_at(0, Command::Start).unwrap();
        report(&mut setup, 1_000, |at| TrackEvent::StartLights {
            red: 2,
            at,
        });
        assert_eq!(by_type(&setup), (lit(0b11, false, 0, false), DARK, DARK));
        report(&mut setup, 2_000, |at| TrackEvent::LightsOut { at });
        assert_eq!(by_type(&setup), (lit(0, false, 0, true), DARK, DARK));
    }

    #[test]
    fn a_journal_with_start_lights_on_or_off_per_occasion_restores_them() {
        let mut before = with_lights(FalseStart::Abort);
        before.command_at(0, Command::Start).unwrap();
        tick_at(&mut before, 4_200);
        before.pass(1, 6_000);
        let mut journal = Vec::new();
        journal_of(&mut before, &mut journal);
        let Some(JournalEntry::Begin { race, .. }) = journal.first_mut() else {
            panic!("the journal begins the run");
        };
        // Journaled now, the occasions name their start mode; before start
        // modes, they were on or off.
        let mut file: serde_json::Value = serde_json::from_str(race).unwrap();
        assert_eq!(file["start_lights"]["race"], "f1");
        file["start_lights"]["race"] = true.into();
        file["start_lights"]["qualifying"] = false.into();
        file["start_lights"]["resume"] = true.into();
        *race = file.to_string();
        let mut after = with_profile(race_profile("r", RaceMode::Laps(10)));
        after.session.offer_recovery(journal, Some(7_000));
        after.session.recover().unwrap();
        let lights = after.session.profile().start_lights.unwrap();
        assert_eq!(
            (lights.race, lights.qualifying, lights.resume),
            (Some(StartMode::F1), None, Some(StartMode::F1))
        );
        assert_eq!(after.session.snapshot().standings[0].lane, 1);
    }

    #[test]
    fn practice_starts_without_lights() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        setup.command_at(1_000, Command::Pause).unwrap();
        assert_eq!(shown_lights(&setup), None);
        setup.command_at(2_000, Command::Resume).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    }

    #[test]
    fn qualifying_runs_wait_for_the_lights() {
        let mut setup = with_lights(FalseStart::Abort);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        assert!(setup.session.counting_down());
        tick_at(&mut setup, 4_200);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert_eq!(setup.session.snapshot().kind, SessionKind::Qualifying);
    }

    #[test]
    fn every_heat_waits_for_the_lights() {
        let mut setup = meeting(2, 1, rotation(), &[1, 2]);
        let mut profile = setup.session.race_profile.clone();
        profile.start_lights = Some(lights(FalseStart::Abort));
        setup
            .session
            .set_profiles(vec![track_profile("a", 2)], vec![profile])
            .unwrap();
        setup.session.hold = || 0.0;
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        setup.pass(0, 6_000);
        setup.pass(1, 6_100);
        assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
        setup.command_at(10_000, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
        assert!(setup.session.counting_down());
        tick_at(&mut setup, 14_200);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    }

    /// A race in heats of one lap for drivers 1 to 3 on two lanes, its
    /// starts waiting for the start lights.
    fn heats_with_lights() -> Setup {
        let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
        let mut profile = setup.session.race_profile.clone();
        profile.start_lights = Some(lights(FalseStart::Abort));
        profile.penalties.chaos = Some(Penalty::Time(Duration::from_secs(1)));
        setup
            .session
            .set_profiles(vec![track_profile("a", 2)], vec![profile])
            .unwrap();
        setup.session.hold = || 0.0;
        setup
    }

    /// `heats_with_lights` at 10 s, the first heat driven.
    fn between_heats_with_lights() -> Setup {
        let mut setup = heats_with_lights();
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        setup.pass(0, 6_000);
        setup.pass(1, 6_100);
        setup.at(10_000);
        setup
    }

    /// Asserts that the browsers see the second heat, nothing driven.
    fn assert_second_heat_up(setup: &Setup) {
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
        assert_eq!(snapshot.elapsed_ms, 0);
        assert_eq!(lane_drivers(&snapshot), [Some(3), Some(1)]);
        assert_eq!(laps_by_lane(&snapshot), [(0, 0), (1, 0)]);
        for standing in &snapshot.standings {
            assert_eq!(standing, &empty_standing(standing.lane));
        }
        assert_eq!(snapshot.podium, None);
        let meeting = snapshot.meeting.unwrap();
        assert_eq!(meeting.current_heat, Some(1));
        assert_eq!(meeting.shown_heat, Some(1));
    }

    #[test]
    fn the_countdown_to_a_heat_shows_its_drivers() {
        let mut setup = heats_with_lights();
        // The first heat's drivers show before the start.
        let first = [Some(1), Some(2)];
        assert_eq!(lane_drivers(&setup.session.snapshot()), first);
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(lane_drivers(&setup.session.snapshot()), first);

        // After a heat its result stays to be read.
        let mut setup = between_heats_with_lights();
        let snapshot = setup.session.snapshot();
        assert_eq!(lane_drivers(&snapshot), first);
        assert_eq!(laps_by_lane(&snapshot), [(0, 1), (1, 1)]);
        assert_eq!(snapshot.meeting.unwrap().shown_heat, Some(0));

        setup.command_at(10_000, Command::Start).unwrap();
        assert_second_heat_up(&setup);
        tick_at(&mut setup, 14_200);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(lane_drivers(&snapshot), [Some(3), Some(1)]);
        assert_eq!(snapshot.meeting.unwrap().shown_heat, Some(1));
        setup.pass(0, 17_000);
        setup.pass(1, 18_000);
        // Its result stays in turn.
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
        assert_eq!(lane_drivers(&snapshot), [Some(3), Some(1)]);
        assert_eq!(laps_by_lane(&snapshot), [(0, 1), (1, 1)]);
    }

    #[test]
    fn a_countdown_called_off_leaves_the_next_heat_on_show() {
        // By a pause, a false start and a chaos button.
        let aborts: [fn(&mut Setup); 3] = [
            |setup| setup.command_at(11_000, Command::Pause).unwrap(),
            |setup| setup.pass(0, 11_000),
            |setup| chaos(setup, 0, 11_000),
        ];
        for abort in aborts {
            let mut setup = between_heats_with_lights();
            setup.command_at(10_000, Command::Start).unwrap();
            abort(&mut setup);
            assert!(!setup.session.counting_down());
            assert_second_heat_up(&setup);

            // Also after a crash.
            let mut journal = Vec::new();
            journal_of(&mut setup, &mut journal);
            let mut after = heats_with_lights();
            after.session.offer_recovery(journal, Some(12_000));
            after.session.recover().unwrap();
            assert_second_heat_up(&after);

            setup.command_at(20_000, Command::Start).unwrap();
            assert_second_heat_up(&setup);
            tick_at(&mut setup, 24_200);
            assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        }

        // The race ended instead shows the last heat driven.
        let mut setup = between_heats_with_lights();
        setup.command_at(10_000, Command::Start).unwrap();
        setup.command_at(11_000, Command::End).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Over);
        assert_eq!(laps_by_lane(&snapshot), [(0, 1), (1, 1)]);
        assert_eq!(snapshot.meeting.unwrap().shown_heat, Some(0));
    }

    #[test]
    fn a_heat_thrown_away_stays_on_show_with_nothing_driven() {
        let mut setup = between_heats_with_lights();
        setup.command_at(10_000, Command::Start).unwrap();
        tick_at(&mut setup, 14_200);
        setup.pass(0, 17_000);
        setup.command_at(18_000, Command::DiscardHeat).unwrap();
        assert_second_heat_up(&setup);
        // Started at once, without start lights, as well.
        let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(1, 3_100);
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(0, 13_000);
        setup.command_at(14_000, Command::DiscardHeat).unwrap();
        assert_second_heat_up(&setup);
    }

    #[test]
    fn during_the_countdown_to_a_heat_the_log_stays_with_the_one_before() {
        let time = PenaltyDto::Time { time_ms: 1_000 };
        let mut setup = between_heats_with_lights();
        results(&mut setup);
        // Nothing called up: for the heat just driven.
        give(&mut setup, 10_000, 0, time);
        setup.command_at(10_000, Command::Start).unwrap();
        // A lane names the driver on show, who has not started; the heat
        // before only if it is named.
        assert_eq!(
            setup.session.give_penalty(0, None, time, None),
            Err(SessionError::NotAllowed)
        );
        assert_eq!(
            setup
                .session
                .correct(0, None, CorrectionDto::AdjustLaps { laps: 1 }),
            Err(SessionError::NotAllowed)
        );
        assert!(setup.session.give_penalty(0, Some(1), time, None).is_err());
        setup.session.give_penalty(1, Some(0), time, None).unwrap();
        let heats = |setup: &Setup| -> Vec<_> {
            let penalties = setup.session.snapshot().penalties;
            penalties.iter().map(|p| (p.heat, p.lane)).collect()
        };
        assert_eq!(heats(&setup), [(Some(0), 0), (Some(0), 1)]);
        // The run's result so far is still the first heat's.
        let (_, result) = setup.session.run_result().unwrap();
        assert_eq!(result.heat.unwrap().number, 1);
        let laps: Vec<_> = result.entries.iter().map(|e| e.laps).collect();
        assert_eq!(laps, [1, 1]);
        let given = |events: &[slotpilot_store::ResultEvent]| {
            let penalties = events.iter().filter(|e| e.penalty.is_some());
            penalties.map(|e| (e.at_s, e.lane)).collect::<Vec<_>>()
        };
        assert_eq!(given(&result.events), [(1.9, Some(1)), (1.9, Some(2))]);
        // With its own countdown, not the one to the second heat.
        let countdowns = result
            .events
            .iter()
            .filter(|e| e.kind == ResultEventKind::Countdown);
        assert_eq!(countdowns.count(), 1);

        // A chaos button that calls the start off costs the next heat's
        // driver time, not whoever drove there before.
        chaos(&mut setup, 0, 11_000);
        assert_eq!(heats(&setup).len(), 2);
        setup.command_at(20_000, Command::Start).unwrap();
        tick_at(&mut setup, 24_200);
        assert_eq!(heats(&setup)[2..], [(Some(1), 0)]);
        setup.pass(0, 27_000);
        setup.pass(1, 28_000);
        let (saved, _) = results(&mut setup);
        let last = saved
            .iter()
            .find(|r| r.heat.as_ref().is_some_and(|h| h.number == 2));
        let kinds: Vec<_> = last.unwrap().events.iter().map(|e| e.kind).collect();
        for kind in [
            ResultEventKind::Countdown,
            ResultEventKind::CountdownAborted,
        ] {
            assert!(kinds.contains(&kind), "{kinds:?}");
        }
    }

    #[test]
    fn the_countdown_to_a_qualifying_run_names_its_driver() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.start_lights = Some(lights(FalseStart::Abort));
        profile.qualifying = QualifyingSettings {
            length: QualifyingLength::Laps(1),
            style: QualifyingStyle::OneAtATime { lane: 0 },
        };
        let mut setup = with_profile(profile);
        setup.session.hold = || 0.0;
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        assert_eq!(setup.session.snapshot().qualifying.run, [0]);
        setup.pass(0, 8_000);
        // The next one from the end of the run on.
        assert_eq!(setup.session.snapshot().qualifying.run, [1]);
        setup.command_at(10_000, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().qualifying.run, [1]);
        assert_eq!(setup.session.snapshot().elapsed_ms, 0);
        setup.command_at(11_000, Command::Pause).unwrap();
        assert_eq!(setup.session.snapshot().qualifying.run, [1]);
    }

    #[test]
    fn a_start_that_cannot_happen_is_refused_before_the_countdown() {
        let mut setup = meeting(2, 2, rotation(), &[]);
        let mut profile = setup.session.race_profile.clone();
        profile.start_lights = Some(lights(FalseStart::Abort));
        setup
            .session
            .set_profiles(vec![track_profile("a", 2)], vec![profile])
            .unwrap();
        assert_eq!(
            setup.command_at(0, Command::Start),
            Err(SessionError::NoEntrants)
        );
        assert!(!setup.session.counting_down());
        let mut setup = with_lights(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        assert_eq!(
            setup.command_at(5_000, Command::Resume),
            Err(SessionError::NotAllowed)
        );
    }

    /// The race events as the analysis lists them, without the rest of
    /// the event log.
    fn race_events(result: &RaceResult) -> Vec<&slotpilot_store::ResultEvent> {
        use ResultEventKind as K;
        result
            .events
            .iter()
            .filter(|e| {
                !matches!(
                    e.kind,
                    K::Pass
                        | K::Start
                        | K::Resume
                        | K::End
                        | K::Discarded
                        | K::Restarted
                        | K::HeatDiscarded
                        | K::Countdown
                        | K::LightsOut
                        | K::CountdownAborted
                        | K::PowerOn
                        | K::PowerOff
                        | K::ConnectionRestored
                )
            })
            .collect()
    }

    fn event_kinds(result: &RaceResult) -> Vec<(ResultEventKind, usize, Option<usize>)> {
        race_events(result)
            .iter()
            .map(|e| (e.kind, e.lap, e.lane))
            .collect()
    }

    #[test]
    fn nothing_runs_in_setup_so_there_is_no_live_result() {
        let setup = Setup::new(RaceMode::Laps(5));
        assert!(setup.session.run_result().is_none());
    }

    #[test]
    fn the_run_under_way_is_a_result_with_its_race_events() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.set_lane_entries(vec![driver(0)]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 4_500);
        setup.pass(0, 7_900);
        chaos(&mut setup, 1, 9_000);
        setup.command_at(13_000, Command::Resume).unwrap();
        let (run, result) = setup.session.run_result().unwrap();
        assert_eq!(run.len(), 16);
        assert_eq!(result.kind, slotpilot_store::ResultKind::Race);
        let lane = result.entries.iter().find(|e| e.lane == Some(1)).unwrap();
        assert_eq!(lane.lap_times_s, [4.0, 3.9]);
        let events = event_kinds(&result);
        assert!(
            events.contains(&(ResultEventKind::FastestLap, 2, Some(1))),
            "{events:?}"
        );
        assert!(events.contains(&(ResultEventKind::Chaos, 3, Some(2))));
        let chaos = result
            .events
            .iter()
            .find(|e| e.kind == ResultEventKind::Chaos)
            .unwrap();
        assert_eq!(chaos.at_s, 9.0);
        assert_eq!(chaos.duration_s, Some(4.0));
    }

    #[test]
    fn practice_keeps_its_pauses() {
        let mut setup = with_profile(race_profile("r", RaceMode::Laps(2)));
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 5_000);
        setup.command_at(6_000, Command::Pause).unwrap();
        setup.command_at(8_500, Command::Resume).unwrap();
        let (_, result) = setup.session.run_result().unwrap();
        assert_eq!(result.kind, slotpilot_store::ResultKind::Practice);
        assert_eq!(event_kinds(&result), [(ResultEventKind::Pause, 2, None)]);
        assert_eq!(race_events(&result)[0].duration_s, Some(2.5));
    }

    #[test]
    fn saved_results_carry_the_race_events() {
        let mut setup = Setup::new(RaceMode::Laps(2));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.command_at(5_000, Command::Pause).unwrap();
        setup.command_at(6_000, Command::Resume).unwrap();
        setup.pass(0, 8_000);
        setup.command_at(9_000, Command::End).unwrap();
        let (saved, _) = results(&mut setup);
        let events = event_kinds(&saved[0]);
        assert!(
            events.contains(&(ResultEventKind::Pause, 2, None)),
            "{events:?}"
        );
        assert!(events.contains(&(ResultEventKind::Finished, 2, Some(1))));
    }

    #[test]
    fn a_refuelling_stop_is_a_race_event() {
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![fuel_profile()]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.leave(0, 4_010);
        setup.pass(0, 8_000);
        // A second of delay, then 10 % a second.
        setup.leave(0, 11_000);
        let (_, result) = setup.session.run_result().unwrap();
        let refuel = result
            .events
            .iter()
            .find(|e| e.kind == ResultEventKind::Refuel)
            .unwrap();
        assert_eq!((refuel.lap, refuel.lane), (2, Some(1)));
        assert_eq!(refuel.duration_s, Some(3.0));
        // A fuel warning, the pit stop and the refuelling.
        assert_eq!(race_events(&result).len(), 3, "{:?}", result.events);
    }

    #[test]
    fn a_recovered_run_has_its_race_events_again() {
        let mut before = Setup::new(RaceMode::Laps(10));
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        chaos(&mut before, None, 5_000);
        before.command_at(7_000, Command::Resume).unwrap();
        before.pass(0, 9_000);
        journal_of(&mut before, &mut journal);
        let (_, expected) = before.session.run_result().unwrap();

        let mut after = Setup::new(RaceMode::Laps(10));
        after.session.offer_recovery(journal, Some(10_000));
        after.session.recover().unwrap();
        let (_, result) = after.session.run_result().unwrap();
        assert_eq!(result.events[..expected.events.len()], expected.events[..]);
        assert_eq!(race_events(&result)[0].kind, ResultEventKind::Chaos);
        // The crash paused it.
        assert_eq!(
            race_events(&result).last().map(|e| e.kind),
            Some(ResultEventKind::Pause)
        );
    }

    fn mini(laps: usize, fuel_per_lap: Option<f64>, start_lights: bool) -> MiniRace {
        MiniRace {
            length: slotpilot_store::MiniLength::Laps { laps },
            fuel_per_lap,
            start_lights,
        }
    }

    #[test]
    fn a_mini_race_runs_on_its_own_settings_and_is_saved_as_one() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.set_mini(mini(2, Some(5.0), false)).unwrap();
        setup.session.select_kind(SessionKind::Mini).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.kind, SessionKind::Mini);
        assert_eq!(snapshot.mode, Mode::Laps { laps: 2 });
        assert!(snapshot.fuel);
        assert_eq!(setup.session.status_now().mini, mini(2, Some(5.0), false));
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().kind, SessionKind::Mini);
        setup.pass(0, 4_000);
        setup.pass(1, 4_500);
        setup.pass(0, 8_000);
        setup.pass(1, 9_000);
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        let (saved, _) = results(&mut setup);
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].kind, slotpilot_store::ResultKind::Race);
        assert!(saved[0].mini);
        assert_eq!(saved[0].race_profile.id, "");
        assert_eq!(saved[0].length, Some(ResultLength::Laps { laps: 2 }));
        // The race profile is still chosen for the next race.
        setup.session.command(Command::BackToSetup).unwrap();
        setup.session.select_kind(SessionKind::Race).unwrap();
        assert_eq!(setup.session.snapshot().mode, Mode::Laps { laps: 10 });
        assert_eq!(setup.session.snapshot().race_profile.id, "r");
    }

    #[test]
    fn a_mini_race_counts_down_only_with_its_start_lights() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.select_kind(SessionKind::Mini).unwrap();
        setup.session.set_mini(mini(3, None, true)).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        assert!(setup.session.counting_down());
    }

    #[test]
    fn mini_settings_change_only_in_setup_and_must_make_a_race() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        assert_eq!(
            setup.session.set_mini(mini(0, None, false)),
            Err(SessionError::Invalid)
        );
        setup.session.select_kind(SessionKind::Mini).unwrap();
        setup.session.set_mini(mini(3, None, false)).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.session.set_mini(mini(5, None, false)),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn mini_settings_are_kept_with_the_setup_choices() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.select_kind(SessionKind::Mini).unwrap();
        setup.session.set_mini(mini(4, Some(3.0), true)).unwrap();
        let choices = setup.session.setup_choices();
        let mut other = Setup::new(RaceMode::Laps(10));
        other.session.restore_choices(&choices, Vec::new()).unwrap();
        assert_eq!(other.session.snapshot().kind, SessionKind::Mini);
        assert_eq!(other.session.status_now().mini, mini(4, Some(3.0), true));
    }

    #[test]
    fn a_recovered_mini_race_goes_on_with_its_settings() {
        let mut before = Setup::new(RaceMode::Laps(10));
        let mut journal = Vec::new();
        before.session.select_kind(SessionKind::Mini).unwrap();
        before.session.set_mini(mini(3, None, false)).unwrap();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        journal_of(&mut before, &mut journal);

        let mut after = Setup::new(RaceMode::Laps(10));
        after.session.offer_recovery(journal, Some(5_000));
        assert_eq!(
            after.session.status_now().recovery.map(|r| r.kind),
            Some(SessionKind::Mini)
        );
        after.session.recover().unwrap();
        let snapshot = after.session.snapshot();
        assert_eq!(snapshot.kind, SessionKind::Mini);
        assert_eq!(snapshot.mode, Mode::Laps { laps: 3 });
        let (_, result) = after.session.run_result().unwrap();
        assert!(result.mini);
    }

    /// The track records announced since the last look, as (lane, ms).
    fn track_records(setup: &mut Setup) -> Vec<(usize, u64)> {
        setup
            .session
            .take_announcements()
            .into_iter()
            .filter_map(|event| match event {
                AnnouncementDto::TrackRecord { lane, time_ms } => Some((lane, time_ms)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_lap_faster_than_every_saved_one_is_a_track_record() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        assert_eq!(setup.session.wants_track_record(), Some("a"));
        setup.session.set_track_record("a", Some(4_000));
        assert_eq!(setup.session.wants_track_record(), None);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 4_100);
        // A first lap may be a record, but 4.000 only equals it.
        assert_eq!(track_records(&mut setup), []);
        setup.pass(1, 7_900);
        assert_eq!(track_records(&mut setup), [(1, 3_800)]);
        // Slower than the new record: none.
        setup.pass(0, 7_950);
        assert_eq!(track_records(&mut setup), []);
        setup.pass(0, 11_700);
        assert_eq!(track_records(&mut setup), [(0, 3_750)]);
        let (_, result) = setup.session.run_result().unwrap();
        let records: Vec<_> = result
            .events
            .iter()
            .filter(|e| e.kind == ResultEventKind::TrackRecord)
            .map(|e| (e.lane, e.time_s, e.lap))
            .collect();
        assert_eq!(records, [(Some(2), Some(3.8), 2), (Some(1), Some(3.75), 3)]);
    }

    #[test]
    fn no_track_record_without_a_saved_lap_or_on_another_track() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.set_track_record("a", None);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(0, 7_000);
        assert_eq!(track_records(&mut setup), []);

        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.set_track_record("elsewhere", Some(9_000));
        assert_eq!(setup.session.wants_track_record(), Some("a"));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(0, 7_000);
        assert_eq!(track_records(&mut setup), []);
    }

    #[test]
    fn a_saved_result_asks_for_the_track_record_again() {
        let mut setup = Setup::new(RaceMode::Laps(1));
        setup.session.set_track_record("a", Some(5_000));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(0, 8_000);
        setup.pass(1, 4_500);
        setup.pass(1, 9_000);
        assert_eq!(setup.session.wants_track_record(), None);
        let (saved, _) = results(&mut setup);
        assert_eq!(saved.len(), 1);
        assert_eq!(setup.session.wants_track_record(), Some("a"));
    }

    /// The heat's rows of the finish screen as (driver, laps).
    fn heat_podium_rows(setup: &Setup) -> Option<Vec<(i64, usize)>> {
        let podium = setup.session.snapshot().heat_podium?;
        Some(
            podium
                .entries
                .iter()
                .map(|e| (e.driver.as_ref().unwrap().id, e.laps))
                .collect(),
        )
    }

    #[test]
    fn each_heat_but_the_last_has_a_finish_screen_until_the_next_starts() {
        let mut setup = heats_with_lights();
        assert_eq!(heat_podium_rows(&setup), None);
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        setup.pass(1, 6_000);
        assert_eq!(heat_podium_rows(&setup), None, "driver 1 still races");
        setup.pass(0, 6_500);
        let snapshot = setup.session.snapshot();
        // No final result: the winner screen is for the whole race.
        assert_eq!(snapshot.podium, None);
        let podium = snapshot.heat_podium.unwrap();
        assert_eq!(podium.ranking, PodiumRanking::Race);
        let lanes: Vec<_> = podium.entries.iter().map(|e| e.lane).collect();
        assert_eq!(lanes, [Some(1), Some(0)]);
        assert_eq!(heat_podium_rows(&setup).unwrap(), [(2, 1), (1, 1)]);

        // Gone with the countdown, and not back once it is called off.
        setup.command_at(10_000, Command::Start).unwrap();
        assert_eq!(heat_podium_rows(&setup), None);
        setup.command_at(11_000, Command::Pause).unwrap();
        assert_second_heat_up(&setup);
        assert_eq!(heat_podium_rows(&setup), None);

        setup.command_at(12_000, Command::Start).unwrap();
        tick_at(&mut setup, 16_200);
        assert_eq!(heat_podium_rows(&setup), None);
        // A heat thrown away has no result.
        setup.command_at(17_000, Command::DiscardHeat).unwrap();
        assert_eq!(heat_podium_rows(&setup), None);
        setup.command_at(18_000, Command::Start).unwrap();
        tick_at(&mut setup, 22_200);
        setup.pass(0, 25_000);
        setup.pass(1, 26_000);
        assert_eq!(heat_podium_rows(&setup).unwrap(), [(3, 1), (1, 1)]);

        // After the last heat only the overall result.
        setup.command_at(30_000, Command::Start).unwrap();
        tick_at(&mut setup, 34_200);
        setup.pass(0, 37_000);
        setup.pass(1, 38_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Over);
        assert_eq!(snapshot.heat_podium, None);
        let podium = snapshot.podium.unwrap();
        assert_eq!(podium.entries.len(), 3);
        assert!(podium.entries.iter().all(|e| e.lane.is_none()));
    }

    fn overall_order(setup: &Setup) -> Vec<i64> {
        let snapshot = setup.session.snapshot();
        let meeting = snapshot.meeting.unwrap();
        meeting.standings.iter().map(|s| s.driver).collect()
    }

    #[test]
    fn laps_set_by_hand_alone_come_after_as_many_laps_driven_overall() {
        let mut setup = meeting(2, 2, rotation(), &[1, 2]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        setup.pass(1, 8_000);
        // Driver 1 on lane 0 completed no lap at any time.
        correct(&mut setup, 9_000, 0, CorrectionDto::AdjustLaps { laps: 2 });
        assert_eq!(overall_order(&setup), [2, 1]);
        // Begun by a version that took them as driven at no time, it is
        // replayed so.
        let mut journal = Vec::new();
        journal_of(&mut setup, &mut journal);
        let mut after = meeting(2, 2, rotation(), &[1, 2]);
        after
            .session
            .offer_recovery(raced_by(&journal, 3), Some(9_000));
        after.session.recover().unwrap();
        assert_eq!(overall_order(&after), [1, 2]);
    }

    #[test]
    fn laps_added_by_hand_come_after_as_many_laps_driven_overall() {
        let mut setup = meeting(2, 2, rotation(), &[1, 2]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(1, 4_000);
        setup.pass(1, 8_000);
        // The sensor missed the second pass of driver 1 on lane 0.
        correct(&mut setup, 9_000, 0, CorrectionDto::AdjustLaps { laps: 1 });
        assert_eq!(overall_order(&setup), [2, 1]);
        // Begun by a version that took them as completed at the last
        // pass, it is replayed so.
        let mut journal = Vec::new();
        journal_of(&mut setup, &mut journal);
        let mut after = meeting(2, 2, rotation(), &[1, 2]);
        after
            .session
            .offer_recovery(raced_by(&journal, 4), Some(9_000));
        after.session.recover().unwrap();
        assert_eq!(overall_order(&after), [1, 2]);
    }

    #[test]
    fn laps_added_by_hand_come_after_as_many_laps_driven_in_a_race() {
        let new = || {
            Setup::with(
                vec![track_profile("a", 3)],
                vec![race_profile("r", RaceMode::Laps(3))],
            )
        };
        let order = |setup: &Setup| -> Vec<usize> {
            let snapshot = setup.session.snapshot();
            snapshot.standings.iter().map(|s| s.lane).collect()
        };
        let mut setup = new();
        setup.command_at(0, Command::Start).unwrap();
        for (lane, at) in [(0, 4_000), (1, 5_000), (0, 8_000), (1, 10_000), (1, 15_000)] {
            setup.pass(lane, at);
        }
        // The sensor missed the last pass on lane 0.
        correct(&mut setup, 16_000, 0, CorrectionDto::AdjustLaps { laps: 1 });
        assert_eq!(order(&setup), [1, 0, 2]);
        // Begun by a version that took them as completed at the last
        // pass, it is replayed so.
        let mut journal = Vec::new();
        journal_of(&mut setup, &mut journal);
        let mut after = new();
        after
            .session
            .offer_recovery(raced_by(&journal, 4), Some(16_000));
        after.session.recover().unwrap();
        assert_eq!(order(&after), [0, 1, 2]);
    }

    #[test]
    fn the_finish_screen_of_a_heat_follows_penalties_and_corrections() {
        let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 3_000);
        setup.pass(0, 3_500);
        assert_eq!(heat_podium_rows(&setup).unwrap(), [(2, 1), (1, 1)]);
        give(&mut setup, 4_000, 1, PenaltyDto::Time { time_ms: 1_000 });
        assert_eq!(heat_podium_rows(&setup).unwrap(), [(1, 1), (2, 1)]);
        correct(&mut setup, 4_500, 1, CorrectionDto::AdjustLaps { laps: 2 });
        assert_eq!(heat_podium_rows(&setup).unwrap(), [(2, 3), (1, 1)]);
        give(&mut setup, 5_000, 1, PenaltyDto::Disqualified);
        let podium = setup.session.snapshot().heat_podium.unwrap();
        assert!(podium.entries[1].disqualified);
        assert_eq!(podium.entries[1].lane, Some(1));
        // As the heat is saved.
        let (saved, _) = results(&mut setup);
        let lanes: Vec<_> = saved[0].entries.iter().map(|e| e.lane).collect();
        assert_eq!(lanes, [Some(1), Some(2)]);

        // After a crash it is there again.
        let mut journal = Vec::new();
        journal_of(&mut setup, &mut journal);
        let mut after = meeting(2, 1, rotation(), &[1, 2, 3]);
        after.session.offer_recovery(journal, Some(5_000));
        after.session.recover().unwrap();
        assert_eq!(
            after.session.snapshot().heat_podium,
            setup.session.snapshot().heat_podium
        );
    }

    #[test]
    fn the_finish_screen_of_a_heat_names_a_record_of_that_heat_only() {
        let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
        setup.session.set_track_record("a", Some(4_000));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 3_000);
        setup.pass(0, 3_500);
        let podium = setup.session.snapshot().heat_podium.unwrap();
        assert_eq!(podium.track_record.unwrap().time_ms, 3_000);
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(0, 13_500);
        setup.pass(1, 14_000);
        let podium = setup.session.snapshot().heat_podium.unwrap();
        assert!(podium.track_record.is_none());
    }

    /// The podium's rows as (position, lane, driver id, laps, time in ms,
    /// best lap in ms).
    type PodiumRow = (
        usize,
        Option<usize>,
        Option<i64>,
        usize,
        Option<u64>,
        Option<u64>,
    );

    fn podium_rows(podium: &PodiumDto) -> Vec<PodiumRow> {
        podium
            .entries
            .iter()
            .map(|e| {
                (
                    e.position,
                    e.lane,
                    e.driver.as_ref().map(|d| d.id),
                    e.laps,
                    e.time_ms,
                    e.best_lap_ms,
                )
            })
            .collect()
    }

    #[test]
    fn a_race_shows_its_podium_once_it_is_over() {
        let mut setup = Setup::new(RaceMode::Laps(2));
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        assert!(setup.session.snapshot().podium.is_none());
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 4_500);
        setup.pass(1, 8_000);
        // Lane 1 is through, lane 0 still drives: no podium yet.
        assert!(setup.session.snapshot().podium.is_none());
        setup.pass(0, 9_500);

        let podium = setup.session.snapshot().podium.unwrap();
        assert_eq!(podium.ranking, PodiumRanking::Race);
        assert_eq!(
            podium_rows(&podium),
            [
                (1, Some(1), Some(2), 2, Some(8_000), Some(3_500)),
                (2, Some(0), Some(1), 2, Some(9_500), Some(4_000)),
            ]
        );
        assert_eq!(
            podium.entries[0].driver.as_ref().map(|d| d.name.as_str()),
            Some("Driver 1")
        );
        assert!(podium.track_record.is_none());

        // Back in setup it is gone.
        setup.command_at(10_000, Command::BackToSetup).unwrap();
        assert!(setup.session.snapshot().podium.is_none());
    }

    #[test]
    fn a_race_ended_by_race_control_shows_its_podium() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(0, 8_000);
        setup.command_at(9_000, Command::End).unwrap();
        let podium = setup.session.snapshot().podium.unwrap();
        // The empty lane drove nothing and has no driver: not classified.
        assert_eq!(
            podium_rows(&podium),
            [(1, Some(0), None, 2, Some(8_000), Some(4_000))]
        );
    }

    #[test]
    fn the_podium_names_the_melody_of_each_driver_or_team() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        let mut solo = driver(1);
        if let Some(driver) = &mut solo.driver {
            driver.melody = Some("/api/drivers/2/melody?v=1".into());
        }
        let mut crew = team(0);
        if let Some(team) = &mut crew.team {
            team.melody = Some("/api/teams/1/melody?v=1".into());
        }
        // The starting driver's own melody is not the team's.
        if let Some(driver) = &mut crew.driver {
            driver.melody = Some("/api/drivers/1/melody?v=1".into());
        }
        setup.session.set_lane_entries(vec![crew, solo]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 5_000);
        setup.command_at(9_000, Command::End).unwrap();
        let podium = setup.session.snapshot().podium.unwrap();
        let melodies: Vec<_> = podium
            .entries
            .iter()
            .map(|entry| entry.melody.as_deref())
            .collect();
        assert_eq!(
            melodies,
            [
                Some("/api/teams/1/melody?v=1"),
                Some("/api/drivers/2/melody?v=1")
            ]
        );
    }

    #[test]
    fn practice_has_no_podium() {
        let mut setup = Setup::new(RaceMode::Laps(2));
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.command_at(5_000, Command::End).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        assert!(setup.session.snapshot().podium.is_none());
    }

    #[test]
    fn a_qualifying_over_shows_its_pole() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 5_000);
        setup.pass(1, 4_000);
        assert!(setup.session.snapshot().podium.is_none());
        setup.command_at(6_000, Command::End).unwrap();

        let podium = setup.session.snapshot().podium.unwrap();
        assert_eq!(podium.ranking, PodiumRanking::Qualifying);
        let rows: Vec<_> = podium_rows(&podium)
            .into_iter()
            .map(|(position, lane, driver, _, _, best)| (position, lane, driver, best))
            .collect();
        assert_eq!(
            rows,
            [
                (1, Some(1), Some(2), Some(4_000)),
                (2, Some(0), Some(1), Some(5_000))
            ]
        );
    }

    #[test]
    fn a_race_in_heats_shows_its_overall_podium_only_at_the_end() {
        let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
        setup.session.set_track_record("a", Some(4_000));
        setup.command_at(0, Command::Start).unwrap();
        // Driver 2 on lane 1 beats the track record with 3.000.
        setup.pass(1, 3_000);
        setup.pass(0, 3_500);
        // Between heats: none.
        assert!(setup.session.snapshot().podium.is_none());
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(0, 13_000);
        setup.pass(1, 14_000);
        setup.command_at(20_000, Command::Start).unwrap();
        setup.pass(0, 23_000);
        setup.pass(1, 24_000);

        let podium = setup.session.snapshot().podium.unwrap();
        assert_eq!(podium.ranking, PodiumRanking::Race);
        // Driver 2 wins overall (as in
        // `the_end_of_the_last_heat_names_the_overall_winner`); the overall
        // result has no lanes.
        let first = &podium.entries[0];
        assert_eq!((first.position, first.lane), (1, None));
        assert_eq!(first.driver.as_ref().map(|d| d.id), Some(2));
        assert_eq!(podium.entries.len(), 3);
        let record = podium.track_record.unwrap();
        assert_eq!((record.time_ms, record.previous_ms), (3_000, 4_000));
        assert_eq!(record.lane, None);
        assert_eq!(record.driver.map(|d| d.id), Some(2));
    }

    /// A race of two laps whose track record before the run was 4.000,
    /// interrupted by a crash after lane 1 beat it with 3.900 and lane 0,
    /// finished, with 3.800, and
    /// continued in a service started anew, which looked the record up
    /// again from the saved results: the run's laps are not among them.
    fn recovered_after_track_records() -> (Setup, Setup) {
        let start = || {
            let mut setup = Setup::new(RaceMode::Laps(2));
            setup.session.set_lane_entries(vec![driver(0), driver(1)]);
            setup.session.set_track_record("a", Some(4_000));
            setup
        };
        let mut before = start();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        before.pass(1, 3_900);
        before.pass(0, 7_800);
        assert_eq!(track_records(&mut before), [(1, 3_900), (0, 3_800)]);
        let mut journal = Vec::new();
        journal_of(&mut before, &mut journal);
        let mut after = start();
        after.session.offer_recovery(journal, Some(8_000));
        after.session.recover().unwrap();
        (before, after)
    }

    fn logged_track_records(setup: &Setup) -> Vec<(Option<usize>, Option<f64>)> {
        let (_, result) = setup.session.run_result().unwrap();
        result
            .events
            .iter()
            .filter(|e| e.kind == ResultEventKind::TrackRecord)
            .map(|e| (e.lane, e.time_s))
            .collect()
    }

    #[test]
    fn a_recovered_run_keeps_the_track_record_it_beat() {
        let (before, mut after) = recovered_after_track_records();
        assert_eq!(logged_track_records(&after), logged_track_records(&before));
        // Race control ends it at once, without another lap.
        after.command_at(500, Command::End).unwrap();
        let record = after
            .session
            .snapshot()
            .podium
            .unwrap()
            .track_record
            .unwrap();
        assert_eq!((record.time_ms, record.previous_ms), (3_800, 4_000));
        assert_eq!(record.lane, Some(0));
        assert_eq!(record.driver.map(|d| d.id), Some(1));
        assert_eq!(
            logged_track_records(&after),
            [(Some(2), Some(3.9)), (Some(1), Some(3.8))]
        );
    }

    #[test]
    fn a_recovered_run_does_not_announce_its_track_record_again() {
        let (_, mut after) = recovered_after_track_records();
        after.command_at(500, Command::Resume).unwrap();
        after.pass(1, 4_500);
        assert_eq!(after.session.snapshot().state, RaceStatus::Over);
        assert_eq!(track_records(&mut after), []);
        assert_eq!(logged_track_records(&after).len(), 2);
        let record = after
            .session
            .snapshot()
            .podium
            .unwrap()
            .track_record
            .unwrap();
        assert_eq!((record.time_ms, record.previous_ms), (3_800, 4_000));
    }

    #[test]
    fn a_journal_without_the_track_record_replays_no_records() {
        let mut before = Setup::new(RaceMode::Laps(2));
        before.session.set_track_record("a", Some(4_000));
        before.command_at(0, Command::Start).unwrap();
        before.pass(1, 3_900);
        let mut journal = Vec::new();
        journal_of(&mut before, &mut journal);
        // As written before journals kept the record.
        let Some(JournalEntry::Begin {
            track_record_ms, ..
        }) = journal.first_mut()
        else {
            panic!("the journal begins the run");
        };
        assert_eq!(*track_record_ms, Some(4_000));
        *track_record_ms = None;
        let mut after = Setup::new(RaceMode::Laps(2));
        after.session.set_track_record("a", Some(3_000));
        after.session.offer_recovery(journal, Some(4_000));
        after.session.recover().unwrap();
        assert_eq!(logged_track_records(&after), []);
        assert_eq!(after.session.track_record_ms(), Some(3_000));
    }

    #[test]
    fn the_podium_names_a_track_record_of_the_run() {
        let mut setup = Setup::new(RaceMode::Laps(2));
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.session.set_track_record("a", Some(4_000));
        setup.command_at(0, Command::Start).unwrap();
        // Lane 1 beats 4.000 with 3.900, then lane 0 with 3.800.
        setup.pass(1, 3_900);
        setup.pass(0, 3_800);
        setup.pass(1, 8_000);
        setup.pass(0, 8_500);
        let podium = setup.session.snapshot().podium.unwrap();
        let record = podium.track_record.unwrap();
        assert_eq!((record.time_ms, record.previous_ms), (3_800, 4_000));
        assert_eq!(record.lane, Some(0));
        assert_eq!(record.driver.map(|d| d.id), Some(1));
        // Saving the result leaves it on show.
        results(&mut setup);
        assert!(
            setup
                .session
                .snapshot()
                .podium
                .unwrap()
                .track_record
                .is_some()
        );
    }

    #[test]
    fn a_race_in_heats_shows_the_heat_under_way_on_track_lanes() {
        let mut setup = meeting(2, 2, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        let (_, result) = setup.session.run_result().unwrap();
        assert_eq!(result.kind, slotpilot_store::ResultKind::Heat);
        assert_eq!(result.heat.map(|h| h.number), Some(1));
        let lane = result.entries.iter().find(|e| e.lap_times_s == [4.0]);
        assert_eq!(lane.and_then(|e| e.lane), Some(2));
        setup.pass(0, 4_500);
        setup.pass(1, 8_000);
        setup.pass(0, 9_000);
        // Between heats: the heat just driven.
        let (_, result) = setup.session.run_result().unwrap();
        assert_eq!(result.heat.map(|h| h.number), Some(1));
        assert!(
            event_kinds(&result).contains(&(ResultEventKind::Finished, 2, Some(2))),
            "{:?}",
            result.events
        );
    }

    /// The whole event log of the run under way: kind, race clock, lane
    /// and what became of a pass.
    fn log_of(setup: &Setup) -> Vec<(ResultEventKind, f64, Option<usize>, Option<PassStatus>)> {
        let (_, result) = setup.session.run_result().unwrap();
        result
            .events
            .iter()
            .map(|e| (e.kind, e.at_s, e.lane, e.pass))
            .collect()
    }

    /// A logged pass: race clock, lane, what became of it and its lap time.
    type LoggedPass = (f64, Option<usize>, Option<PassStatus>, Option<f64>);

    fn passes_of(setup: &Setup) -> Vec<LoggedPass> {
        let (_, result) = setup.session.run_result().unwrap();
        result
            .events
            .iter()
            .filter(|e| e.kind == ResultEventKind::Pass)
            .map(|e| (e.at_s, e.lane, e.pass, e.time_s))
            .collect()
    }

    #[test]
    fn every_pass_is_logged_with_what_became_of_it() {
        let mut setup = Setup::new(RaceMode::Laps(2));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        // A bouncing sensor.
        setup.pass(0, 4_100);
        setup.command_at(5_000, Command::Pause).unwrap();
        setup.pass(1, 5_500);
        setup.command_at(6_000, Command::Resume).unwrap();
        setup.pass(0, 8_000);
        setup.pass(0, 12_000);
        use PassStatus as P;
        assert_eq!(
            passes_of(&setup),
            [
                (4.0, Some(1), Some(P::Lap), Some(4.0)),
                (4.1, Some(1), Some(P::TooSoon), None),
                (5.5, Some(2), Some(P::Paused), None),
                (8.0, Some(1), Some(P::Finished), Some(4.0)),
                (12.0, Some(1), Some(P::AfterFinish), None),
            ]
        );
    }

    /// The notices of a bouncing sensor in the log: race clock, lane, lap.
    fn bounces_of(setup: &Setup) -> Vec<(f64, Option<usize>, usize)> {
        let (_, result) = setup.session.run_result().unwrap();
        result
            .events
            .iter()
            .filter(|e| e.kind == ResultEventKind::SensorBounce)
            .map(|e| (e.at_s, e.lane, e.lap))
            .collect()
    }

    #[test]
    fn a_bouncing_sensor_is_noticed_once_per_bout() {
        let mut setup = Setup::new(RaceMode::Laps(20));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 4_500);
        setup.session.take_announcements();
        setup.pass(0, 4_100);
        setup.pass(0, 4_200);
        assert_eq!(bounces_of(&setup), []);
        assert_eq!(setup.session.snapshot().sensor_bounce, Vec::<usize>::new());
        setup.pass(0, 4_300);
        assert_eq!(bounces_of(&setup), [(4.3, Some(1), 1)]);
        assert_eq!(setup.session.snapshot().sensor_bounce, [0]);
        // Race control only: nothing for the race views.
        assert_eq!(setup.session.take_announcements(), []);
        setup.pass(0, 4_400);
        assert_eq!(bounces_of(&setup).len(), 1);
        // Five calm laps end the bout.
        for (lap, at) in [8_000, 12_000, 16_000, 20_000].into_iter().enumerate() {
            setup.pass(0, at);
            assert_eq!(
                setup.session.snapshot().sensor_bounce,
                [0],
                "lap {}",
                lap + 2
            );
        }
        setup.pass(0, 24_000);
        assert_eq!(setup.session.snapshot().sensor_bounce, Vec::<usize>::new());
        for at in [24_100, 24_200, 24_300] {
            setup.pass(0, at);
        }
        assert_eq!(bounces_of(&setup), [(4.3, Some(1), 1), (24.3, Some(1), 6)]);
        assert_eq!(setup.session.snapshot().sensor_bounce, [0]);
    }

    #[test]
    fn the_race_profile_may_turn_the_bounce_notice_off() {
        let mut profile = race_profile("r", RaceMode::Laps(20));
        profile.sensor_bounce_notice = false;
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
        setup.command_at(0, Command::Start).unwrap();
        for at in [4_000, 4_100, 4_200, 4_300, 4_400] {
            setup.pass(0, at);
        }
        assert_eq!(bounces_of(&setup), []);
        assert_eq!(setup.session.snapshot().sensor_bounce, Vec::<usize>::new());
    }

    #[test]
    fn the_track_profile_says_when_a_sensor_bounces() {
        let mut track = track_profile("a", 2);
        track.sensor_bounce = slotpilot_core::BounceRule {
            rejections: 0,
            laps: 2,
        };
        let mut setup = Setup::with(vec![track], vec![race_profile("r", RaceMode::Laps(20))]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        setup.pass(1, 4_100);
        assert_eq!(bounces_of(&setup), [(4.1, Some(2), 1)]);
        assert_eq!(setup.session.snapshot().sensor_bounce, [1]);
        setup.pass(1, 8_000);
        setup.pass(1, 12_000);
        assert_eq!(setup.session.snapshot().sensor_bounce, Vec::<usize>::new());
    }

    #[test]
    fn bouncing_sensors_are_noticed_in_practice_qualifying_and_mini_races() {
        for kind in [
            SessionKind::Practice,
            SessionKind::Qualifying,
            SessionKind::Mini,
        ] {
            let mut setup = Setup::new(RaceMode::Laps(20));
            setup.session.select_kind(kind).unwrap();
            if kind == SessionKind::Mini {
                setup.session.set_mini(mini(10, None, false)).unwrap();
            }
            setup.command_at(0, Command::Start).unwrap();
            for at in [4_000, 4_100, 4_200, 4_300] {
                setup.pass(0, at);
            }
            assert_eq!(bounces_of(&setup).len(), 1, "{kind:?}");
            assert_eq!(setup.session.snapshot().sensor_bounce, [0], "{kind:?}");
        }
    }

    #[test]
    fn a_new_run_starts_without_the_notice() {
        let mut setup = Setup::new(RaceMode::Laps(20));
        setup.command_at(0, Command::Start).unwrap();
        for at in [4_000, 4_100, 4_200, 4_300] {
            setup.pass(0, at);
        }
        assert_eq!(setup.session.snapshot().sensor_bounce, [0]);
        setup.command_at(5_000, Command::Discard).unwrap();
        assert_eq!(setup.session.snapshot().sensor_bounce, Vec::<usize>::new());
        setup.command_at(6_000, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().sensor_bounce, Vec::<usize>::new());
        assert_eq!(bounces_of(&setup), []);
    }

    #[test]
    fn a_recovered_run_has_its_bounce_notice_again() {
        let mut before = Setup::new(RaceMode::Laps(20));
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        for at in [4_000, 4_100, 4_200, 4_300] {
            before.pass(0, at);
        }
        journal_of(&mut before, &mut journal);
        let expected = bounces_of(&before);
        assert_eq!(expected.len(), 1);

        let mut after = Setup::new(RaceMode::Laps(20));
        after.session.offer_recovery(journal, Some(4_300));
        after.session.recover().unwrap();
        assert_eq!(bounces_of(&after), expected);
        assert_eq!(after.session.snapshot().sensor_bounce, [0]);
    }

    #[test]
    fn a_lap_on_an_empty_tank_is_logged_as_not_counted_or_penalised() {
        let mut uncounted = fuel_profile();
        uncounted.id = "uncounted".into();
        let mut penalised = fuel_profile();
        penalised.id = "penalised".into();
        penalised.rules.fuel.as_mut().unwrap().empty_tank =
            slotpilot_core::EmptyTank::Penalty(Duration::from_secs(5));
        for (profile, fourth) in [
            (uncounted, PassStatus::EmptyTank),
            (penalised, PassStatus::Penalty),
        ] {
            let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
            setup.command_at(0, Command::Start).unwrap();
            for at in [4_000, 8_000, 12_000, 16_000] {
                setup.pass(0, at);
                setup.leave(0, at + 10);
            }
            let statuses: Vec<_> = passes_of(&setup).iter().map(|p| p.2).collect();
            let lap = Some(PassStatus::Lap);
            assert_eq!(statuses, [lap, lap, lap, Some(fourth)]);
        }
    }

    #[test]
    fn race_control_commands_and_the_track_power_are_logged() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.command_at(5_000, Command::Pause).unwrap();
        setup.command_at(7_000, Command::Resume).unwrap();
        setup.command_at(9_000, Command::End).unwrap();
        use ResultEventKind as K;
        assert_eq!(
            log_of(&setup),
            [
                (K::Start, 0.0, None, None),
                (K::Pause, 5.0, None, None),
                (K::PowerOff, 5.0, None, None),
                (K::Resume, 7.0, None, None),
                (K::PowerOn, 7.0, None, None),
                (K::End, 9.0, None, None),
                (K::PowerOff, 9.0, None, None),
            ]
        );
    }

    #[test]
    fn the_start_lights_are_logged_before_the_start() {
        let mut setup = with_late_power(FalseStart::Report);
        setup.command_at(1_000, Command::Start).unwrap();
        setup.pass(1, 3_000);
        tick_at(&mut setup, 5_200);
        use ResultEventKind as K;
        assert_eq!(
            log_of(&setup),
            [
                (K::Countdown, -4.2, None, None),
                (K::PowerOff, -4.2, None, None),
                (K::FalseStart, -2.2, Some(2), None),
                (K::LightsOut, 0.0, None, None),
                (K::Start, 0.0, None, None),
                (K::PowerOn, 0.0, None, None),
            ]
        );
    }

    #[test]
    fn a_countdown_called_off_and_a_run_thrown_away_come_before_the_next_start() {
        let mut setup = with_late_power(FalseStart::Abort);
        setup.command_at(0, Command::Start).unwrap();
        tick_at(&mut setup, 4_200);
        setup.command_at(5_000, Command::Discard).unwrap();
        setup.command_at(10_000, Command::Start).unwrap();
        chaos(&mut setup, None, 11_000);
        setup.command_at(20_000, Command::Start).unwrap();
        tick_at(&mut setup, 24_200);
        use ResultEventKind as K;
        assert_eq!(
            log_of(&setup),
            [
                (K::Discarded, -19.2, None, None),
                (K::Countdown, -14.2, None, None),
                (K::PowerOff, -14.2, None, None),
                (K::CountdownAborted, -13.2, None, None),
                (K::PowerOn, -13.2, None, None),
                (K::Chaos, -13.2, None, None),
                (K::Countdown, -4.2, None, None),
                (K::PowerOff, -4.2, None, None),
                (K::LightsOut, 0.0, None, None),
                (K::Start, 0.0, None, None),
                (K::PowerOn, 0.0, None, None),
            ]
        );
    }

    #[test]
    fn what_waited_for_a_start_is_forgotten_when_the_choices_change() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.command_at(1_000, Command::Discard).unwrap();
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(2_000, Command::Start).unwrap();
        assert_eq!(log_of(&setup), [(ResultEventKind::Start, 0.0, None, None)]);
    }

    #[test]
    fn a_heat_thrown_away_leaves_only_a_note_before_it_is_driven_again() {
        let mut setup = meeting(2, 2, rotation(), &[1, 2, 3]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 4_000);
        setup.command_at(5_000, Command::DiscardHeat).unwrap();
        // Driving back to the grid between heats is no part of any.
        setup.pass(1, 7_000);
        setup.command_at(8_000, Command::Start).unwrap();
        use ResultEventKind as K;
        assert_eq!(
            log_of(&setup),
            [
                (K::HeatDiscarded, -3.0, None, None),
                (K::Start, 0.0, None, None),
            ]
        );
    }

    /// A race in two heats on two lanes whose race clock does `clock` in a
    /// pause.
    fn heats_with_clock(clock: RaceClockOnPause) -> Setup {
        let mut profile = race_profile("r", RaceMode::Laps(1));
        profile.meeting = Some(rotation());
        profile.rules.pause.race_clock = clock;
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
        setup
            .session
            .set_entrants([1, 2].map(entrant).into())
            .unwrap();
        setup.session.set_start_order(StartOrder::Manual).unwrap();
        setup
    }

    /// The log of heat `heat`, from its saved result.
    fn heat_log(saved: &[RaceResult], heat: usize) -> Vec<(ResultEventKind, f64, Option<usize>)> {
        saved
            .iter()
            .filter(|result| result.kind == ResultKind::Heat)
            .nth(heat)
            .unwrap()
            .events
            .iter()
            .map(|e| (e.kind, e.at_s, e.lane))
            .collect()
    }

    #[test]
    fn the_pass_that_ends_a_heat_is_logged_at_the_time_of_its_race_clock() {
        use ResultEventKind as K;
        for (clock, end) in [
            (RaceClockOnPause::Runs, 9.0),
            (RaceClockOnPause::Stops, 6.0),
        ] {
            let mut setup = heats_with_clock(clock);
            let mut journal = Vec::new();
            setup.command_at(1_000, Command::Start).unwrap();
            setup.command_at(3_000, Command::Pause).unwrap();
            setup.command_at(6_000, Command::Resume).unwrap();
            setup.pass(1, 9_000);
            setup.pass(0, 10_000);
            // The browsers see no race clock between heats.
            assert_eq!(setup.session.snapshot().elapsed_ms, 0);
            let (saved, _) = results(&mut setup);
            let log = heat_log(&saved, 0);
            for kind in [K::Pass, K::Finished] {
                let times: Vec<_> = log.iter().filter(|e| e.0 == kind).collect();
                assert_eq!(times.last(), Some(&&(kind, end, Some(1))), "{log:?}");
                assert_eq!(times[0], &(kind, end - 1.0, Some(2)), "{log:?}");
            }

            let log = log_of(&setup);
            journal_of(&mut setup, &mut journal);
            let mut after = heats_with_clock(clock);
            after.session.offer_recovery(journal, Some(10_000));
            after.session.recover().unwrap();
            assert_eq!(log_of(&after), log);

            // The last heat ends the race.
            setup.command_at(20_000, Command::Start).unwrap();
            setup.pass(0, 23_000);
            setup.pass(1, 24_500);
            let log = log_of(&setup);
            assert!(log.contains(&(K::Finished, 4.5, Some(2), None)), "{log:?}");
        }
    }

    #[test]
    fn the_pass_that_ends_a_qualifying_run_is_logged_at_the_time_of_its_race_clock() {
        for (clock, end) in [
            (RaceClockOnPause::Runs, 9.0),
            (RaceClockOnPause::Stops, 6.0),
        ] {
            let mut profile = race_profile("r", RaceMode::Laps(10));
            profile.rules.pause.race_clock = clock;
            profile.qualifying = QualifyingSettings {
                length: QualifyingLength::Laps(1),
                style: QualifyingStyle::OneAtATime { lane: 0 },
            };
            let mut setup = with_profile(profile);
            setup.session.set_lane_entries(vec![driver(0), driver(1)]);
            setup.session.select_kind(SessionKind::Qualifying).unwrap();
            setup.command_at(1_000, Command::Start).unwrap();
            setup.command_at(3_000, Command::Pause).unwrap();
            setup.command_at(6_000, Command::Resume).unwrap();
            setup.pass(0, 10_000);
            assert_eq!(setup.session.snapshot().elapsed_ms, 0);
            setup.command_at(20_000, Command::Start).unwrap();
            setup.pass(0, 24_500);
            // By race clock, whichever run they belong to.
            let times: Vec<_> = passes_of(&setup).iter().map(|pass| pass.0).collect();
            assert_eq!(times, [4.5, end]);
        }
    }

    #[test]
    fn penalties_and_corrections_after_a_heat_are_logged_at_its_end() {
        let mut setup = heats_with_clock(RaceClockOnPause::Runs);
        setup.command_at(1_000, Command::Start).unwrap();
        setup.pass(1, 4_000);
        setup.pass(0, 5_000);
        give(&mut setup, 8_000, 0, PenaltyDto::Time { time_ms: 1_000 });
        correct(&mut setup, 9_000, 1, CorrectionDto::AdjustLaps { laps: 1 });
        // Also once the next heat is under way.
        setup.command_at(10_000, Command::Start).unwrap();
        setup.at(11_000);
        setup
            .session
            .give_penalty(1, Some(0), PenaltyDto::Time { time_ms: 1_000 }, None)
            .unwrap();
        setup.at(12_000);
        setup.session.revoke_penalty(Some(0), 0).unwrap();
        let (saved, _) = results(&mut setup);
        let heat = saved
            .iter()
            .rfind(|result| result.kind == ResultKind::Heat)
            .unwrap();
        use ResultEventKind as K;
        let late: Vec<_> = heat
            .events
            .iter()
            .filter(|e| matches!(e.kind, K::Penalty | K::PenaltyRevoked | K::Correction))
            .map(|e| (e.kind, e.at_s))
            .collect();
        assert_eq!(
            late,
            [
                (K::Penalty, 4.0),
                (K::Correction, 4.0),
                (K::Penalty, 4.0),
                (K::PenaltyRevoked, 4.0),
            ]
        );
        let given: Vec<_> = heat.penalties.iter().map(|p| p.at_s).collect();
        assert_eq!(given, [Some(4.0), Some(4.0)]);
        assert_eq!(heat.corrections[0].at_s, Some(4.0));
    }

    #[test]
    fn a_lost_and_restored_connection_is_logged() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.at(5_000);
        setup.session.connection_lost();
        let (_, connection) = Simulator::new(8);
        let main = setup.session.track().main_device().id;
        setup.session.attach_device(main, connection.controller);
        let kinds: Vec<_> = log_of(&setup).iter().map(|e| e.0).collect();
        use ResultEventKind as K;
        assert_eq!(
            kinds,
            [
                K::Start,
                K::ConnectionLost,
                K::PowerOff,
                K::ConnectionRestored
            ]
        );
    }

    /// A two-lane track of a main device and a second one, `relays`, that
    /// does `on_failure` when it fails; both connected, the second played
    /// by a simulator.
    fn two_devices(on_failure: OnFailure) -> (Setup, DeviceId, Simulator) {
        let mut track = track_profile("a", 2);
        let relays = DeviceId::new("relays").unwrap();
        track.devices.push(DeviceProfile {
            on_failure,
            ..DeviceProfile::new(
                relays,
                "Relay board",
                slotpilot_store::ControllerChoice::OsrpSerial {
                    port: "/dev/ttyUSB1".into(),
                },
            )
        });
        let mut setup = Setup::with(vec![track], vec![race_profile("r", RaceMode::Laps(10))]);
        let (sim, connection) = Simulator::new(2);
        assert!(setup.session.attach_device(relays, connection.controller));
        (setup, relays, sim)
    }

    fn named(id: DeviceId, name: &str) -> Option<slotpilot_store::ResultDevice> {
        Some(slotpilot_store::ResultDevice {
            id,
            name: name.into(),
        })
    }

    /// The logged events of `kind` with their lane and device.
    fn device_events(
        setup: &Setup,
        kind: ResultEventKind,
    ) -> Vec<(Option<usize>, Option<slotpilot_store::ResultDevice>)> {
        let (_, result) = setup.session.run_result().unwrap();
        result
            .events
            .iter()
            .filter(|e| e.kind == kind)
            .map(|e| (e.lane, e.device.clone()))
            .collect()
    }

    /// A chaos switch of `device` on `lane` switched at `millis`.
    fn device_switch(
        setup: &mut Setup,
        device: DeviceId,
        lane: impl Into<Option<usize>>,
        on: bool,
        millis: u64,
    ) {
        setup.at(millis);
        setup.session.device_event(
            &device,
            TrackEvent::ChaosSwitch {
                lane: lane.into(),
                on,
                at: Timestamp::from_millis(millis),
            },
        );
        // As the service does, with every device ready.
        if setup.session.take_resume_due() {
            setup.session.command(Command::Resume).unwrap();
        }
    }

    #[test]
    fn a_lost_warning_device_is_logged_without_a_pause() {
        let (mut setup, relays, _sim) = two_devices(OnFailure::Warn);
        let mut journal = Vec::new();
        setup.command_at(0, Command::Start).unwrap();
        setup.session.take_announcements();
        setup.at(3_000);
        setup
            .session
            .device_lost(&relays, Timestamp::from_millis(3_000));
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        assert_eq!(setup.session.take_announcements(), []);
        assert_eq!(
            device_events(&setup, ResultEventKind::ConnectionLost),
            [(None, named(relays, "Relay board"))]
        );
        journal_of(&mut setup, &mut journal);
        assert!(journal.contains(&JournalEntry::Logged {
            kind: ResultEventKind::ConnectionLost,
            lane: None,
            device: Some(relays),
            at_ms: 3_000,
            by: None,
        }));
    }

    #[test]
    fn a_lost_pausing_device_pauses_as_the_main_device_does() {
        let (mut setup, relays, _sim) = two_devices(OnFailure::Pause);
        let mut journal = Vec::new();
        setup.command_at(0, Command::Start).unwrap();
        setup.session.take_announcements();
        setup.at(3_000);
        setup
            .session
            .device_lost(&relays, Timestamp::from_millis(3_000));
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        assert!(
            setup
                .session
                .take_announcements()
                .contains(&AnnouncementDto::ConnectionLost)
        );
        journal_of(&mut setup, &mut journal);
        assert!(journal.contains(&JournalEntry::ConnectionLost {
            at_ms: 3_000,
            device: Some(relays),
        }));
        // Back again, the restored connection names it too.
        let (_sim, connection) = Simulator::new(2);
        setup.session.attach_device(relays, connection.controller);
        assert_eq!(
            device_events(&setup, ResultEventKind::ConnectionLost),
            [(None, named(relays, "Relay board"))]
        );
        assert_eq!(
            device_events(&setup, ResultEventKind::ConnectionRestored),
            [(None, named(relays, "Relay board"))]
        );
    }

    #[test]
    fn the_main_device_lost_pauses_whatever_its_profile_says() {
        let mut track = track_profile("a", 2);
        track.main_device_mut().on_failure = OnFailure::Warn;
        let mut setup = Setup::with(vec![track], vec![race_profile("r", RaceMode::Laps(10))]);
        setup.command_at(0, Command::Start).unwrap();
        setup.at(3_000);
        let main = setup.session.track().main_device().id;
        setup
            .session
            .device_lost(&main, Timestamp::from_millis(3_000));
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        assert_eq!(
            device_events(&setup, ResultEventKind::ConnectionLost),
            [(None, named(main, "Simulator"))]
        );
    }

    #[test]
    fn a_chaos_switch_stays_on_while_another_device_connects() {
        let (mut setup, relays, _sim) = two_devices(OnFailure::Pause);
        device_switch(&mut setup, relays, 1, true, 1_000);
        let main = setup.session.track().main_device().id;
        let (_main_sim, connection) = Simulator::new(2);
        setup.session.attach_device(main, connection.controller);
        assert_eq!(setup.session.snapshot().chaos_switches, [Some(1)]);
        assert_eq!(
            setup.command_at(2_000, Command::Start),
            Err(SessionError::ChaosSwitchOn)
        );
        // The same lane's switch of another device is a switch of its own.
        device_switch(&mut setup, main, 1, true, 2_500);
        device_switch(&mut setup, main, 1, false, 2_600);
        assert_eq!(setup.session.snapshot().chaos_switches, [Some(1)]);
        // Only the device itself reports it again as it connects.
        let (_sim, connection) = Simulator::new(2);
        setup.session.attach_device(relays, connection.controller);
        assert_eq!(setup.session.snapshot().chaos_switches, []);
        setup.command_at(3_000, Command::Start).unwrap();
    }

    #[test]
    fn a_lost_devices_chaos_switch_holds_the_start_until_it_returns() {
        let (mut setup, relays, _sim) = two_devices(OnFailure::Warn);
        device_switch(&mut setup, relays, None, true, 1_000);
        setup
            .session
            .device_lost(&relays, Timestamp::from_millis(1_500));
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.chaos_switches, [None]);
        assert!(!snapshot.track_power);
        assert_eq!(
            setup.command_at(2_000, Command::Start),
            Err(SessionError::ChaosSwitchOn)
        );
    }

    #[test]
    fn chaos_events_name_their_device() {
        let (mut setup, relays, _sim) = two_devices(OnFailure::Pause);
        setup.command_at(0, Command::Start).unwrap();
        device_switch(&mut setup, relays, 0, true, 1_000);
        device_switch(&mut setup, relays, 0, false, 2_000);
        assert_eq!(
            device_events(&setup, ResultEventKind::Chaos),
            [(Some(1), named(relays, "Relay board"))]
        );
        assert_eq!(
            device_events(&setup, ResultEventKind::ChaosOff),
            [(Some(1), named(relays, "Relay board"))]
        );
    }

    #[test]
    fn device_failures_and_chaos_are_logged_again_after_a_crash() {
        let (mut before, relays, _sim) = two_devices(OnFailure::Warn);
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        device_switch(&mut before, relays, 0, true, 1_000);
        device_switch(&mut before, relays, 0, false, 2_000);
        before
            .session
            .device_lost(&relays, Timestamp::from_millis(3_000));
        let (_sim, connection) = Simulator::new(2);
        before.at(4_000);
        before.session.attach_device(relays, connection.controller);
        before.at(5_000);
        before.session.connection_lost();
        before.take_result_changes_and_announcements();
        journal_of(&mut before, &mut journal);
        use ResultEventKind as K;
        let events = |setup: &Setup| {
            let (_, result) = setup.session.run_result().unwrap();
            // The track power switched off by a switch is logged after
            // its chaos live and before it on replay.
            result
                .events
                .iter()
                .filter(|e| !matches!(e.kind, K::PowerOn | K::PowerOff))
                .map(|e| (e.kind, e.at_s, e.device.clone()))
                .collect::<Vec<_>>()
        };
        let expected = events(&before);

        let (mut after, _, _sim) = two_devices(OnFailure::Warn);
        after.session.offer_recovery(journal, Some(5_000));
        after.session.recover().unwrap();
        assert_eq!(events(&after)[..expected.len()], expected[..]);
        let main = after.session.track().main_device().id;
        assert!(expected.contains(&(K::ConnectionLost, 5.0, named(main, "Simulator"))));
        assert!(expected.contains(&(K::ConnectionLost, 3.0, named(relays, "Relay board"))));
        assert!(expected.contains(&(K::ConnectionRestored, 4.0, named(relays, "Relay board"))));
        assert!(expected.contains(&(K::Chaos, 1.0, named(relays, "Relay board"))));
    }

    #[test]
    fn a_journal_written_before_devices_were_named_still_replays() {
        let mut before = Setup::new(RaceMode::Laps(10));
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        chaos(&mut before, 1, 1_000);
        before.command_at(2_000, Command::Resume).unwrap();
        before.pass(0, 2_500);
        before.at(3_000);
        before.session.connection_lost();
        journal_of(&mut before, &mut journal);
        // As a journal written before entries named their device.
        let old: Vec<JournalEntry> = journal
            .iter()
            .map(|entry| {
                let mut json = serde_json::to_value(entry).unwrap();
                json.as_object_mut().unwrap().remove("device");
                serde_json::from_value(json).unwrap()
            })
            .collect();
        assert_ne!(old, journal);

        let mut after = Setup::new(RaceMode::Laps(10));
        after.session.offer_recovery(old, Some(3_000));
        after.session.recover().unwrap();
        let kinds: Vec<_> = log_of(&after).iter().map(|e| e.0).collect();
        use ResultEventKind as K;
        assert!(kinds.contains(&K::Chaos) && kinds.contains(&K::ConnectionLost));
        assert!(
            device_events(&after, K::ConnectionLost)
                .iter()
                .all(|(_, device)| device.is_none())
        );
        assert_eq!(device_events(&after, K::Pass), [(Some(1), None)]);
    }

    #[test]
    fn a_recovered_run_has_the_same_event_log_again() {
        let mut before = with_lights(FalseStart::Report);
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        chaos(&mut before, 1, 1_000);
        before.command_at(2_000, Command::Start).unwrap();
        before.pass(0, 3_000);
        tick_at(&mut before, 6_200);
        before.pass(0, 10_000);
        before.pass(0, 10_200);
        before.command_at(11_000, Command::Pause).unwrap();
        before.command_at(12_000, Command::Resume).unwrap();
        tick_at(&mut before, 16_200);
        before.pass(1, 17_000);
        journal_of(&mut before, &mut journal);
        let expected = log_of(&before);

        let mut after = with_lights(FalseStart::Report);
        after.session.offer_recovery(journal, Some(17_000));
        after.session.recover().unwrap();
        let log = log_of(&after);
        assert_eq!(log[..expected.len()], expected[..]);
        use ResultEventKind as K;
        // The crash paused it.
        assert_eq!(
            log[expected.len()..],
            [
                (K::Pause, 10.8, None, None),
                (K::PowerOff, 10.8, None, None)
            ]
        );
    }

    #[test]
    fn an_empty_tank_is_announced_every_lap_but_logged_once_also_after_a_crash() {
        let mut penalised = fuel_profile();
        penalised.rules.fuel.as_mut().unwrap().empty_tank =
            slotpilot_core::EmptyTank::Penalty(Duration::from_secs(5));
        for (profile, kind) in [
            (fuel_profile(), SessionKind::Race),
            (penalised, SessionKind::Race),
            (fuel_profile(), SessionKind::Practice),
        ] {
            let setup = || {
                let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile.clone()]);
                setup.session.select_kind(kind).unwrap();
                setup
            };
            let mut before = setup();
            before.command_at(0, Command::Start).unwrap();
            let warnings = |setup: &mut Setup| {
                setup
                    .session
                    .take_announcements()
                    .iter()
                    .filter(|e| matches!(e, AnnouncementDto::FuelEmpty { lane: 0 }))
                    .count()
            };
            let lap = |setup: &mut Setup, at: u64, stood: u64| {
                setup.pass(0, at);
                setup.leave(0, at + stood);
                warnings(setup)
            };
            let heard: Vec<_> = [4_000, 8_000, 12_000, 16_000, 16_050, 20_000]
                .map(|at| lap(&mut before, at, 10))
                .into();
            assert_eq!(heard, [0, 0, 1, 1, 0, 1]);
            // Refuels to 20 %, and the next lap empties the tank again.
            assert_eq!(lap(&mut before, 24_000, 3_000), 1);
            assert_eq!(lap(&mut before, 30_000, 10), 1);
            assert_eq!(lap(&mut before, 34_000, 10), 1);
            let empty = |setup: &Setup| -> Vec<f64> {
                log_of(setup)
                    .into_iter()
                    .filter(|e| e.0 == ResultEventKind::FuelEmpty)
                    .map(|e| e.1)
                    .collect()
            };
            assert_eq!(empty(&before), [12.0, 30.0]);

            let mut journal = Vec::new();
            journal_of(&mut before, &mut journal);
            let expected = log_of(&before);
            let mut after = setup();
            after.session.offer_recovery(journal, Some(34_010));
            after.session.recover().unwrap();
            assert_eq!(log_of(&after)[..expected.len()], expected[..]);
            assert_eq!(empty(&after), [12.0, 30.0]);
        }
    }

    // --- Who gave the commands ----------------------------------------------

    fn giver(name: &str) -> Option<CommandGiver> {
        Some(CommandGiver {
            name: name.into(),
            token: false,
        })
    }

    impl Setup {
        /// `command` by `name` at `millis`, as the service passes it on.
        fn by(&mut self, name: &str, millis: u64, action: CommandAction, command: Command) {
            self.at(millis);
            self.session
                .given_by(giver(name), action, |session| session.command(command))
                .unwrap();
        }

        /// The commands taken since the last look: what was done by whom.
        fn commands(&mut self) -> Vec<(CommandAction, Option<String>)> {
            self.session
                .take_commands()
                .into_iter()
                .map(|command| (command.action, command.by.map(|by| by.name)))
                .collect()
        }
    }

    /// Who the events a command makes name, of the run's log.
    fn givers(setup: &Setup) -> Vec<(ResultEventKind, Option<String>)> {
        let (_, result) = setup.session.run_result().unwrap();
        result
            .events
            .into_iter()
            .filter(|event| event.kind.is_command() || event.by.is_some())
            .map(|event| (event.kind, event.by.map(|by| by.name)))
            .collect()
    }

    fn some(name: &str) -> Option<String> {
        Some(name.to_owned())
    }

    #[test]
    fn the_event_log_names_who_gave_each_command_also_after_a_crash() {
        use CommandAction as A;
        use ResultEventKind as K;
        let mut setup = with_lights(FalseStart::Report);
        let mut journal = Vec::new();
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        // Called off by another, then started again: the start names who
        // started the countdown, though the lights go out by themselves.
        setup.by("Anna", 0, A::Start, Command::Start);
        setup.by("Bea", 1_000, A::Pause, Command::Pause);
        setup.by("Anna", 2_000, A::Start, Command::Start);
        tick_at(&mut setup, 6_200);
        // A chaos button is no command.
        chaos(&mut setup, 1, 7_000);
        setup.by("Bea", 8_000, A::Resume, Command::Resume);
        tick_at(&mut setup, 12_200);
        setup
            .session
            .given_by(giver("Cleo"), A::GivePenalty, |session| {
                session.give_penalty(1, None, PenaltyDto::Time { time_ms: 2_000 }, None)
            })
            .unwrap();
        setup
            .session
            .given_by(giver("Anna"), A::RevokePenalty, |session| {
                session.revoke_penalty(None, 0)
            })
            .unwrap();
        // Without a login: chaos called in a race view.
        setup.at(13_000);
        setup
            .session
            .given_by(None, A::Chaos, |session| session.command(Command::Pause))
            .unwrap();
        let expected = vec![
            (K::Countdown, some("Anna")),
            (K::CountdownAborted, some("Bea")),
            (K::Countdown, some("Anna")),
            (K::Start, some("Anna")),
            (K::Countdown, some("Bea")),
            (K::Resume, some("Bea")),
            (K::Penalty, some("Cleo")),
            (K::PenaltyRevoked, some("Anna")),
            (K::Pause, None),
        ];
        assert_eq!(givers(&setup), expected);
        journal_of(&mut setup, &mut journal);

        let mut after = with_lights(FalseStart::Report);
        after.session.offer_recovery(journal, Some(13_000));
        after
            .session
            .given_by(giver("Dora"), A::RecoverRun, Session::recover)
            .unwrap();
        assert_eq!(givers(&after), expected);
        // Continuing it is the only command since the crash.
        assert_eq!(after.commands(), [(A::RecoverRun, some("Dora"))]);
    }

    #[test]
    fn the_pause_a_crash_made_names_nobody() {
        let mut before = Setup::new(RaceMode::Laps(10));
        let mut journal = Vec::new();
        before.by("Anna", 0, CommandAction::Start, Command::Start);
        journal_of(&mut before, &mut journal);
        let mut after = Setup::new(RaceMode::Laps(10));
        after.session.offer_recovery(journal, Some(5_000));
        after
            .session
            .given_by(giver("Bea"), CommandAction::RecoverRun, Session::recover)
            .unwrap();
        assert_eq!(
            givers(&after),
            [
                (ResultEventKind::Start, some("Anna")),
                (ResultEventKind::Pause, None)
            ]
        );
    }

    #[test]
    fn penalties_of_the_race_profile_name_nobody() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.start_lights = Some(lights(FalseStart::Report));
        profile.penalties.false_start = Some(Penalty::Laps(1));
        let mut setup = with_profile(profile);
        setup.session.hold = || 0.0;
        setup.by("Anna", 0, CommandAction::Start, Command::Start);
        setup.pass(1, 1_000);
        tick_at(&mut setup, 4_200);
        assert_eq!(
            givers(&setup),
            [
                (ResultEventKind::Countdown, some("Anna")),
                (ResultEventKind::Start, some("Anna")),
                (ResultEventKind::Penalty, None),
            ]
        );
        assert_eq!(setup.commands(), [(CommandAction::Start, some("Anna"))]);
    }

    #[test]
    fn only_commands_that_take_effect_are_kept_with_their_run() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        let refused = setup
            .session
            .given_by(giver("Anna"), CommandAction::Pause, |session| {
                session.command(Command::Pause)
            });
        assert_eq!(refused, Err(SessionError::NotAllowed));
        assert!(setup.commands().is_empty());
        setup.by("Anna", 0, CommandAction::Start, Command::Start);
        let run = setup.session.run_id();
        setup.by("Bea", 1_000, CommandAction::Discard, Command::Discard);
        let commands = setup.session.take_commands();
        // Both name the run, though it is gone after the second.
        for command in &commands {
            assert_eq!(command.run.id, run);
            assert!(command.run.started_at.is_some());
            assert_eq!(
                (command.run.kind, command.run.track.as_str()),
                (ResultKind::Race, "Track a")
            );
        }
        assert_eq!(commands.len(), 2);
        // What the tests or the service do without a giver is kept nowhere.
        setup.command_at(2_000, Command::Start).unwrap();
        assert!(setup.commands().is_empty());
    }

    #[test]
    fn penalties_and_corrections_are_kept_with_lane_driver_and_details() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.set_lane_entries(vec![driver(0), team(1)]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 1_000);
        setup.pass(0, 5_000);
        let mut give = |action, change: &dyn Fn(&mut Session) -> Result<(), SessionError>| {
            setup
                .session
                .given_by(giver("Anna"), action, change)
                .unwrap();
            setup.session.take_commands().remove(0)
        };
        let penalty = give(CommandAction::GivePenalty, &|session| {
            session.give_penalty(
                0,
                None,
                PenaltyDto::Laps { laps: 1 },
                Some(" Cutting ".into()),
            )
        });
        assert_eq!((penalty.lane, penalty.team), (Some(1), None));
        assert_eq!(penalty.driver, driver(0).driver.map(|d| d.name));
        let details = Some(CommandPenalty {
            penalty: ResultPenaltyKind::Laps { laps: 1 },
            name: Some("Cutting".into()),
        });
        assert_eq!(penalty.penalty, details);
        let revoked = give(CommandAction::RevokePenalty, &|session| {
            session.revoke_penalty(None, 0)
        });
        assert_eq!((revoked.lane, revoked.penalty), (Some(1), details));
        // A team goes by its name.
        let correction = give(CommandAction::Correct, &|session| {
            session.correct(1, None, CorrectionDto::AdjustLaps { laps: 2 })
        });
        assert_eq!((correction.lane, correction.driver), (Some(2), None));
        assert_eq!(correction.team, team(1).team.map(|team| team.name));
        assert_eq!(
            correction.correction,
            Some(ResultCorrectionKind::AdjustLaps { laps: 2 })
        );
        let change = give(CommandAction::ChangeDriver, &|session| {
            session.change_driver(1, 12)
        });
        assert_eq!(change.lane, Some(2));
        assert_eq!(change.team, team(1).team.map(|team| team.name));
        assert!(change.driver.is_some());
    }

    #[test]
    fn commands_in_a_race_in_heats_name_the_heat() {
        use CommandAction as A;
        let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
        setup.by("Anna", 0, A::Start, Command::Start);
        setup.pass(0, 4_000);
        setup.pass(1, 5_000);
        setup.by("Anna", 6_000, A::Start, Command::Start);
        setup.by("Anna", 7_000, A::DiscardHeat, Command::DiscardHeat);
        // For the heat driven before.
        setup
            .session
            .given_by(giver("Anna"), A::GivePenalty, |session| {
                session.give_penalty(0, Some(0), PenaltyDto::Time { time_ms: 1_000 }, None)
            })
            .unwrap();
        setup.by("Anna", 8_000, A::Discard, Command::Discard);
        let commands = setup.session.take_commands();
        let heats: Vec<_> = commands.iter().map(|c| (c.action, c.run.heat)).collect();
        assert_eq!(
            heats,
            [
                (A::Start, Some(1)),
                (A::Start, Some(2)),
                (A::DiscardHeat, Some(2)),
                (A::GivePenalty, Some(1)),
                (A::Discard, None),
            ]
        );
        assert!(commands.iter().all(|c| c.run.kind == ResultKind::Meeting));
        assert!(commands[3].driver.is_some());
    }

    #[test]
    fn throwing_an_interrupted_run_away_names_that_run() {
        let mut before = Setup::new(RaceMode::Laps(10));
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        journal_of(&mut before, &mut journal);
        let mut after = Setup::new(RaceMode::Laps(10));
        after.session.offer_recovery(journal, Some(5_000));
        after
            .session
            .given_by(
                giver("Anna"),
                CommandAction::DiscardRecovery,
                Session::discard_recovery,
            )
            .unwrap();
        let command = after.session.take_commands().remove(0);
        assert_eq!(command.run.id, before.session.run_id());
    }

    // --- Refuel points apart from start/finish ------------------------------

    /// A two-lane track whose lane 1 refuels in a zone and lane 2 nowhere.
    fn refuel_track() -> TrackProfile {
        let mut track = track_profile("a", 2);
        track.lanes[0].refuel = slotpilot_store::LaneRefuel::Zone {
            entry: None,
            exit: None,
        };
        track.lanes[1].refuel = slotpilot_store::LaneRefuel::Nowhere;
        track
    }

    impl Setup {
        /// The car on `lane` reaches its refuel point at `millis`.
        fn refuel_enter(&mut self, lane: usize, millis: u64) {
            self.at(millis);
            self.sim.refuel_enter(lane).unwrap();
            let event = self.events.try_recv().unwrap();
            self.session.track_event(event);
        }

        /// The car on `lane` leaves its refuel point at `millis`.
        fn refuel_exit(&mut self, lane: usize, millis: u64) {
            self.at(millis);
            self.sim.refuel_exit(lane).unwrap();
            let event = self.events.try_recv().unwrap();
            self.session.track_event(event);
        }

        fn tank(&self, lane: usize) -> FuelDto {
            let snapshot = self.session.snapshot();
            let standing = snapshot.standings.iter().find(|s| s.lane == lane);
            standing.and_then(|s| s.fuel).unwrap()
        }
    }

    #[test]
    fn the_snapshot_tells_where_each_lane_refuels() {
        let setup = Setup::with(vec![refuel_track()], vec![fuel_profile()]);
        let lanes = setup.session.snapshot().track.lanes;
        assert_eq!(lanes[0].refuel, RefuelDto::Zone);
        assert_eq!(lanes[1].refuel, RefuelDto::None);
        let setup = Setup::new(RaceMode::Laps(1));
        let lanes = setup.session.snapshot().track.lanes;
        assert_eq!(lanes[0].refuel, RefuelDto::StartFinish);
    }

    #[test]
    fn a_car_refuels_at_its_refuel_point_and_the_log_says_where() {
        let mut setup = Setup::with(vec![refuel_track()], vec![fuel_profile()]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000); // 55 % left
        setup.at(7_000);
        assert_eq!(setup.tank(0).percent, 55);
        setup.leave(0, 7_000);
        setup.refuel_enter(0, 8_000);
        setup.at(10_000);
        assert!(setup.tank(0).refuelling);
        assert_eq!(setup.tank(0).percent, 65);
        setup.refuel_exit(0, 11_000);
        assert_eq!(setup.tank(0).percent, 75);
        // Lane 2 refuels nowhere, not even on start/finish.
        setup.pass(1, 4_000);
        setup.at(9_000);
        assert_eq!(setup.tank(1).percent, 55);
        let (_, result) = setup.session.run_result().unwrap();
        let refuelling: Vec<_> = result
            .events
            .iter()
            .filter(|e| {
                matches!(
                    e.kind,
                    ResultEventKind::Refuel
                        | ResultEventKind::RefuelEnter
                        | ResultEventKind::RefuelExit
                )
            })
            .map(|e| (e.kind, e.lane, e.place))
            .collect();
        let zone = Some(slotpilot_store::RefuelPlace::Zone);
        assert_eq!(
            refuelling,
            [
                (ResultEventKind::RefuelEnter, Some(1), zone),
                (ResultEventKind::Refuel, Some(1), zone),
                (ResultEventKind::RefuelExit, Some(1), zone),
            ]
        );
    }

    #[test]
    fn a_stop_at_start_finish_says_so_in_the_log() {
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![fuel_profile()]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.leave(0, 7_000);
        // Ignored: the lane refuels at start/finish.
        setup.refuel_enter(0, 8_000);
        setup.at(12_000);
        let (_, result) = setup.session.run_result().unwrap();
        let places: Vec<_> = result
            .events
            .iter()
            .filter(|e| e.place.is_some())
            .map(|e| (e.kind, e.place))
            .collect();
        let start_finish = Some(slotpilot_store::RefuelPlace::StartFinish);
        assert_eq!(
            places,
            [
                (ResultEventKind::PitStop, start_finish),
                (ResultEventKind::Refuel, start_finish)
            ]
        );
    }

    #[test]
    fn an_interrupted_race_keeps_a_car_at_its_refuel_point() {
        let mut before = Setup::with(vec![refuel_track()], vec![fuel_profile()]);
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 4_000);
        before.leave(0, 4_010);
        before.refuel_enter(0, 5_000);
        before.at(8_000);
        assert_eq!(before.tank(0).percent, 75);
        journal_of(&mut before, &mut journal);
        assert!(journal.iter().any(|entry| matches!(
            entry,
            JournalEntry::RefuelEnter {
                lane: 0,
                at_ms: 5_000,
                ..
            }
        )));

        let mut after = Setup::with(vec![refuel_track()], vec![fuel_profile()]);
        after.session.offer_recovery(journal, Some(8_000));
        after.session.recover().unwrap();
        assert_eq!(after.tank(0).percent, 75);
        after.command_at(500, Command::Resume).unwrap();
        after.at(2_500);
        assert_eq!(after.tank(0).percent, 85);
        after.refuel_exit(0, 3_000);
        after.at(9_000);
        assert_eq!(after.tank(0).percent, 90);
    }

    // --- Sectors -------------------------------------------------------------

    #[test]
    fn sector_passes_are_logged_and_survive_a_crash() {
        let mut before = Setup::new(RaceMode::Laps(10));
        let mut journal = Vec::new();
        // Not logged in setup.
        before.at(500);
        before.sim.sector(0, 1).unwrap();
        let event = before.events.try_recv().unwrap();
        before.session.track_event(event);
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 2_000);
        before.at(3_200);
        before.sim.sector(0, 2).unwrap();
        let event = before.events.try_recv().unwrap();
        before.session.track_event(event);
        let sectors = |setup: &Setup| {
            let (_, result) = setup.session.run_result().unwrap();
            result
                .events
                .iter()
                .filter(|e| e.kind == ResultEventKind::Sector)
                .map(|e| (e.lane, e.sector, e.at_s, e.lap))
                .collect::<Vec<_>>()
        };
        assert_eq!(sectors(&before), [(Some(1), Some(2), 3.2, 1)]);
        journal_of(&mut before, &mut journal);
        assert!(journal.iter().any(|entry| matches!(
            entry,
            JournalEntry::Sector {
                lane: 0,
                sector: 2,
                at_ms: 3_200,
                ..
            }
        )));

        let mut after = Setup::new(RaceMode::Laps(10));
        after.session.offer_recovery(journal, Some(4_000));
        after.session.recover().unwrap();
        assert_eq!(sectors(&after), [(Some(1), Some(2), 3.2, 1)]);
    }

    /// A two-lane track: lane 1 with two timing points and a speed trap
    /// of sensors 50 cm apart, lane 2 with one timing point whose sector
    /// 2 (150 cm) is its trap.
    fn timed_track() -> TrackProfile {
        let mut track = track_profile("a", 2);
        track.lanes[0].timing_points = vec![slotpilot_store::TimingPoint::default(); 2];
        track.lanes[0].speed_trap = Some(slotpilot_store::SpeedTrap::Sensors {
            entry: None,
            exit: None,
            distance_cm: 50,
        });
        track.lanes[1].timing_points = vec![slotpilot_store::TimingPoint::default()];
        track.lanes[1].speed_trap = Some(slotpilot_store::SpeedTrap::Sector {
            sector: 2,
            length_cm: 150,
        });
        track
    }

    impl Setup {
        /// The car on `lane` passes timing point `point` at `millis`.
        fn sector(&mut self, lane: usize, point: usize, millis: u64) {
            self.at(millis);
            self.sim.sector(lane, point).unwrap();
            let event = self.events.try_recv().unwrap();
            self.session.track_event(event);
        }

        /// The car on `lane` goes through its speed trap in `took` ms,
        /// leaving it at `millis`.
        fn trap(&mut self, lane: usize, took: u64, millis: u64) {
            self.at(millis);
            self.sim
                .speed_trap(lane, Duration::from_millis(took))
                .unwrap();
            let event = self.events.try_recv().unwrap();
            self.session.track_event(event);
        }
    }

    fn timing_of(result: &RaceResult, lane: usize) -> Vec<slotpilot_store::ResultLapTiming> {
        result
            .entries
            .iter()
            .find(|entry| entry.lane == Some(lane))
            .map(|entry| entry.lap_timing.clone())
            .unwrap_or_default()
    }

    #[test]
    fn sector_times_and_top_speeds_go_into_the_result_and_survive_a_crash() {
        let mut before = Setup::with(
            vec![timed_track()],
            vec![race_profile("r", RaceMode::Laps(10))],
        );
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        // Lane 1: lap 2 from 2 s (the first lap counts at the first
        // pass), sectors of 1.5, 1.5 and 1.2 s; 4 m/s in the trap.
        before.pass(0, 2_000);
        before.sector(0, 1, 3_500);
        before.trap(0, 125, 4_000);
        before.sector(0, 2, 5_000);
        before.pass(0, 6_200);
        // Lane 2: sector 2 of 150 cm in 0.5 s, 3 m/s.
        before.pass(1, 2_000);
        before.sector(1, 1, 4_000);
        before.pass(1, 4_500);
        let check = |setup: &Setup| {
            let (_, result) = setup.session.run_result().unwrap();
            assert_eq!(
                timing_of(&result, 1),
                [slotpilot_store::ResultLapTiming {
                    lap: 2,
                    sectors_s: vec![Some(1.5), Some(1.5), Some(1.2)],
                    top_speed_m_s: Some(4.0),
                }]
            );
            assert_eq!(
                timing_of(&result, 2),
                [slotpilot_store::ResultLapTiming {
                    lap: 2,
                    sectors_s: vec![Some(2.0), Some(0.5)],
                    top_speed_m_s: Some(3.0),
                }]
            );
            let logged: Vec<_> = result
                .events
                .iter()
                .filter(|e| matches!(e.kind, ResultEventKind::SectorTime | ResultEventKind::Speed))
                .map(|e| (e.kind, e.lane, e.lap, e.sector, e.time_s, e.speed_m_s))
                .collect();
            assert_eq!(
                logged,
                [
                    (
                        ResultEventKind::SectorTime,
                        Some(1),
                        2,
                        Some(1),
                        Some(1.5),
                        None
                    ),
                    (ResultEventKind::Speed, Some(1), 2, None, None, Some(4.0)),
                    (
                        ResultEventKind::SectorTime,
                        Some(2),
                        2,
                        Some(1),
                        Some(2.0),
                        None
                    ),
                    (
                        ResultEventKind::SectorTime,
                        Some(2),
                        2,
                        Some(2),
                        Some(0.5),
                        None
                    ),
                    (ResultEventKind::Speed, Some(2), 2, None, None, Some(3.0)),
                    (
                        ResultEventKind::SectorTime,
                        Some(1),
                        2,
                        Some(2),
                        Some(1.5),
                        None
                    ),
                    (
                        ResultEventKind::SectorTime,
                        Some(1),
                        2,
                        Some(3),
                        Some(1.2),
                        None
                    ),
                ]
            );
        };
        check(&before);
        journal_of(&mut before, &mut journal);
        let mut after = Setup::with(
            vec![timed_track()],
            vec![race_profile("r", RaceMode::Laps(10))],
        );
        after.session.offer_recovery(journal, Some(7_000));
        after.session.recover().unwrap();
        check(&after);
    }

    #[test]
    fn no_sector_spans_a_pause() {
        let mut setup = Setup::with(
            vec![timed_track()],
            vec![race_profile("r", RaceMode::Laps(10))],
        );
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 2_000);
        setup.command_at(2_500, Command::Pause).unwrap();
        setup.command_at(3_000, Command::Resume).unwrap();
        setup.sector(0, 1, 3_500);
        setup.sector(0, 2, 5_000);
        let (_, result) = setup.session.run_result().unwrap();
        assert_eq!(
            timing_of(&result, 1),
            [slotpilot_store::ResultLapTiming {
                lap: 2,
                sectors_s: vec![None, Some(1.5)],
                top_speed_m_s: None,
            }]
        );
    }

    #[test]
    fn practice_standings_carry_the_lap_under_way_and_the_best_laps_sectors() {
        let mut setup = Setup::with(
            vec![timed_track()],
            vec![race_profile("r", RaceMode::Laps(10))],
        );
        setup.session.select_kind(SessionKind::Practice).unwrap();
        let own = |setup: &Setup| {
            let snapshot = setup.session.snapshot();
            let standing = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
            (standing.best_sectors_ms.clone(), standing.lap_clock.clone())
        };
        assert_eq!(own(&setup), (Vec::new(), None));
        setup.command_at(0, Command::Start).unwrap();
        setup.at(500);
        let clock = |running_ms, splits_ms: Vec<Option<u64>>, last_whole| {
            Some(LapClockDto {
                running_ms,
                splits_ms,
                last_whole,
            })
        };
        assert_eq!(own(&setup), (Vec::new(), clock(None, Vec::new(), false)));
        // The first pass ends the first lap, timed from the start, and
        // starts the first the ghost can time.
        setup.pass(0, 5_000);
        setup.sector(0, 1, 6_500);
        setup.at(7_000);
        assert_eq!(
            own(&setup),
            (
                Vec::new(),
                clock(Some(2_000), vec![Some(1_500), None], false)
            )
        );
        setup.sector(0, 2, 8_000);
        setup.pass(0, 9_200);
        setup.at(9_300);
        assert_eq!(
            own(&setup),
            (
                vec![Some(1_500), Some(1_500), Some(1_200)],
                clock(Some(100), vec![None, None], true)
            )
        );
        // A slower lap keeps the best lap's sectors.
        setup.sector(0, 1, 11_000);
        setup.pass(0, 14_000);
        assert_eq!(own(&setup).0, [Some(1_500), Some(1_500), Some(1_200)]);
        // A pause stops the lap under way; the lap over it is not whole.
        setup.command_at(14_500, Command::Pause).unwrap();
        assert_eq!(own(&setup).1, clock(None, Vec::new(), true));
        // A pass during the pause starts no lap the ghost could time.
        setup.pass(0, 14_800);
        setup.at(14_900);
        assert_eq!(own(&setup).1, clock(None, Vec::new(), true));
        setup.command_at(15_000, Command::Resume).unwrap();
        setup.pass(0, 19_000);
        setup.at(19_100);
        assert_eq!(own(&setup).1, clock(Some(100), vec![None, None], false));
    }

    #[test]
    fn a_faster_top_speed_of_the_run_is_announced_after_the_first() {
        let mut setup = Setup::with(
            vec![timed_track()],
            vec![race_profile("r", RaceMode::Laps(10))],
        );
        // Not while nothing runs.
        setup.trap(0, 100, 500);
        setup.command_at(1_000, Command::Start).unwrap();
        setup.take_result_changes_and_announcements();
        let speeds = |setup: &mut Setup| {
            setup
                .session
                .take_announcements()
                .into_iter()
                .filter(|a| matches!(a, AnnouncementDto::TopSpeed { .. }))
                .collect::<Vec<_>>()
        };
        setup.trap(0, 125, 2_000);
        assert_eq!(speeds(&mut setup), []);
        setup.trap(0, 125, 3_000);
        assert_eq!(speeds(&mut setup), []);
        setup.trap(0, 100, 4_000);
        assert_eq!(
            speeds(&mut setup),
            [AnnouncementDto::TopSpeed {
                lane: 0,
                speed_mm_s: 5_000,
                scale: None
            }]
        );
        let (_, result) = setup.session.run_result().unwrap();
        let top: Vec<_> = result
            .events
            .iter()
            .filter(|e| e.kind == ResultEventKind::TopSpeed)
            .map(|e| (e.lane, e.speed_m_s))
            .collect();
        assert_eq!(top, [(Some(1), Some(5.0))]);
        // Paused: not measured.
        setup.command_at(5_000, Command::Pause).unwrap();
        setup.trap(0, 50, 5_500);
        assert_eq!(speeds(&mut setup), []);
    }

    // --- Timing inputs on several devices -------------------------------------

    /// The timed track of a main device and a second one, `sectors`, whose
    /// timing points and refuel zone the tests pass; lane 2 refuels in a
    /// zone. Both connected, the second played by a simulator.
    fn timed_devices() -> (Setup, DeviceId, Simulator) {
        let mut track = timed_track();
        track.lanes[1].refuel = slotpilot_store::LaneRefuel::Zone {
            entry: None,
            exit: None,
        };
        let sectors = DeviceId::new("sectors").unwrap();
        track.devices.push(DeviceProfile::new(
            sectors,
            "Sector board",
            slotpilot_store::ControllerChoice::OsrpSerial {
                port: "/dev/ttyUSB1".into(),
            },
        ));
        let mut setup = Setup::with(vec![track], vec![race_profile("r", RaceMode::Laps(10))]);
        let (sim, connection) = Simulator::new(2);
        assert!(setup.session.attach_device(sectors, connection.controller));
        (setup, sectors, sim)
    }

    impl Setup {
        /// Device `device` reports `event`, its time on the race clock.
        fn reported_by(&mut self, device: DeviceId, event: TrackEvent) {
            self.session.device_event(&device, event);
        }

        /// The car on `lane` passes timing point `point` at `millis`, as
        /// device `device` reports it.
        fn device_sector(&mut self, device: DeviceId, lane: usize, point: usize, millis: u64) {
            self.reported_by(
                device,
                TrackEvent::Sector {
                    lane,
                    sector: point,
                    at: Timestamp::from_millis(millis),
                },
            );
        }
    }

    #[test]
    fn passes_name_their_device_and_a_recovered_run_logs_them_alike() {
        let (mut before, sectors, _sim) = timed_devices();
        let main = before.session.track().main_device().id;
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 2_000);
        before.at(3_500);
        before.device_sector(sectors, 0, 1, 3_500);
        before.trap(0, 125, 4_000);
        before.at(5_000);
        before.device_sector(sectors, 0, 2, 5_000);
        before.pass(0, 6_200);
        before.leave(0, 6_300);
        before.at(7_000);
        before.reported_by(
            sectors,
            TrackEvent::RefuelEnter {
                lane: 1,
                at: Timestamp::from_millis(7_000),
            },
        );
        before.at(7_500);
        before.reported_by(
            sectors,
            TrackEvent::RefuelExit {
                lane: 1,
                at: Timestamp::from_millis(7_500),
            },
        );
        use ResultEventKind as K;
        let simulator = named(main, "Simulator");
        let board = named(sectors, "Sector board");
        assert_eq!(
            device_events(&before, K::Pass),
            [(Some(1), simulator.clone()), (Some(1), simulator.clone())]
        );
        assert_eq!(
            device_events(&before, K::Sector),
            [(Some(1), board.clone()), (Some(1), board.clone())]
        );
        assert_eq!(device_events(&before, K::Speed), [(Some(1), simulator)]);
        assert_eq!(
            device_events(&before, K::RefuelEnter),
            [(Some(2), board.clone())]
        );
        assert_eq!(device_events(&before, K::RefuelExit), [(Some(2), board)]);
        // A sector time spans two timing points, perhaps of two devices.
        assert!(
            device_events(&before, K::SectorTime)
                .iter()
                .all(|(_, device)| device.is_none())
        );
        journal_of(&mut before, &mut journal);
        assert!(journal.contains(&JournalEntry::Pass {
            lane: 0,
            at_ms: 2_000,
            device: Some(main)
        }));
        assert!(journal.contains(&JournalEntry::Sector {
            lane: 0,
            sector: 1,
            at_ms: 3_500,
            device: Some(sectors)
        }));
        assert!(journal.contains(&JournalEntry::RefuelExit {
            lane: 1,
            at_ms: 7_500,
            device: Some(sectors)
        }));
        let (_, expected) = before.session.run_result().unwrap();

        let (mut after, _, _sim) = timed_devices();
        after.session.offer_recovery(journal, Some(7_500));
        after.session.recover().unwrap();
        let (_, result) = after.session.run_result().unwrap();
        assert_eq!(result.events[..expected.events.len()], expected.events[..]);
        assert_eq!(timing_of(&result, 1), timing_of(&expected, 1));
        assert_eq!(
            timing_of(&result, 1)[0].sectors_s,
            [Some(1.5), Some(1.5), Some(1.2)]
        );
    }

    #[test]
    fn a_timing_point_earlier_than_the_last_pass_is_ignored_and_logged() {
        let (mut before, sectors, _sim) = timed_devices();
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 2_000);
        before.at(3_500);
        before.device_sector(sectors, 0, 1, 3_500);
        before.pass(0, 6_000);
        // Point 2 at 5 s arrives after start/finish at 6 s.
        before.at(6_050);
        before.device_sector(sectors, 0, 2, 5_000);
        // Without it the lap since 6 s would get a last sector from 5 s.
        before.pass(0, 10_000);
        let logged = |setup: &Setup| {
            let (_, result) = setup.session.run_result().unwrap();
            result
                .events
                .iter()
                .filter(|e| matches!(e.kind, ResultEventKind::Sector))
                .map(|e| (e.at_s, e.sector, e.pass, e.device.clone()))
                .collect::<Vec<_>>()
        };
        let board = named(sectors, "Sector board");
        let expected = [
            (3.5, Some(1), None, board.clone()),
            (5.0, Some(2), Some(PassStatus::OutOfOrder), board),
        ];
        assert_eq!(logged(&before), expected);
        let check = |setup: &Setup| {
            let (_, result) = setup.session.run_result().unwrap();
            assert_eq!(
                timing_of(&result, 1),
                [slotpilot_store::ResultLapTiming {
                    lap: 2,
                    sectors_s: vec![Some(1.5)],
                    top_speed_m_s: None,
                }]
            );
        };
        check(&before);
        journal_of(&mut before, &mut journal);

        let (mut after, _, _sim) = timed_devices();
        after.session.offer_recovery(journal, Some(10_000));
        after.session.recover().unwrap();
        assert_eq!(logged(&after), expected);
        check(&after);
    }

    #[test]
    fn a_time_a_little_ahead_of_the_main_device_is_harmless() {
        let (mut before, sectors, _sim) = timed_devices();
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 2_000);
        // The main device's clock reads 3 s, the other device's time maps
        // to 3.2 s, e.g. as the main device ticks only every 250 ms.
        before.at(3_000);
        before.device_sector(sectors, 0, 1, 3_200);
        let snapshot = before.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.elapsed_ms, 3_000);
        before.sector(0, 2, 4_000);
        before.pass(0, 5_000);
        let check = |setup: &Setup| {
            let (_, result) = setup.session.run_result().unwrap();
            assert_eq!(
                timing_of(&result, 1),
                [slotpilot_store::ResultLapTiming {
                    lap: 2,
                    sectors_s: vec![Some(1.2), Some(0.8), Some(1.0)],
                    top_speed_m_s: None,
                }]
            );
        };
        check(&before);
        // A crash just after it: the journal is ahead of the clock saved.
        journal_of(&mut before, &mut journal);
        let journal: Vec<_> = journal
            .into_iter()
            .take_while(|entry| !matches!(entry, JournalEntry::Sector { sector: 2, .. }))
            .collect();
        let (mut after, _, _sim) = timed_devices();
        after.session.offer_recovery(journal, Some(3_000));
        after.session.recover().unwrap();
        let snapshot = after.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Paused);
        assert_eq!(snapshot.elapsed_ms, 3_200);
        // No sector spans the crash.
        after.command_at(500, Command::Resume).unwrap();
        after.sector(0, 2, 1_300);
        let (_, result) = after.session.run_result().unwrap();
        assert_eq!(timing_of(&result, 1)[0].sectors_s, [Some(1.2)]);
    }

    // --- Penalties -----------------------------------------------------------

    fn give(setup: &mut Setup, millis: u64, lane: usize, penalty: PenaltyDto) {
        setup.at(millis);
        setup
            .session
            .give_penalty(lane, None, penalty, None)
            .unwrap();
    }

    fn penalty_log(setup: &Setup) -> Vec<(ResultEventKind, Option<usize>, Option<usize>)> {
        let (_, result) = setup.session.run_result().unwrap();
        result
            .events
            .iter()
            .filter(|e| e.penalty.is_some())
            .map(|e| (e.kind, e.lane, e.penalty))
            .collect()
    }

    #[test]
    fn penalties_are_given_only_while_a_run_exists() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        assert_eq!(
            setup
                .session
                .give_penalty(0, None, PenaltyDto::Laps { laps: 1 }, None),
            Err(SessionError::NotAllowed)
        );
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup
                .session
                .give_penalty(0, None, PenaltyDto::Time { time_ms: 0 }, None),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn race_control_gives_and_takes_back_penalties() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(1, 3_200);
        setup.pass(0, 6_000);
        setup.take_result_changes_and_announcements();
        setup.at(6_500);
        setup
            .session
            .give_penalty(
                0,
                None,
                PenaltyDto::Laps { laps: 2 },
                Some("  Cutting ".into()),
            )
            .unwrap();
        give(&mut setup, 6_600, 1, PenaltyDto::Time { time_ms: 5_000 });
        let snapshot = setup.session.snapshot();
        let row = |lane: usize| snapshot.standings.iter().find(|s| s.lane == lane).unwrap();
        assert_eq!(row(0).laps_deducted, 2);
        assert_eq!(row(1).penalty_ms, 5_000);
        // Two laps less put lane 1 ahead.
        assert_eq!(snapshot.standings[0].lane, 1);
        assert_eq!(snapshot.penalties.len(), 2);
        assert_eq!(snapshot.penalties[0].name.as_deref(), Some("Cutting"));
        assert_eq!(snapshot.penalties[0].lap, 2);
        assert_eq!(
            setup.session.take_announcements(),
            [
                AnnouncementDto::Penalty {
                    lane: 0,
                    penalty: PenaltyDto::Laps { laps: 2 }
                },
                AnnouncementDto::LeadChange { lane: 1 },
                AnnouncementDto::Penalty {
                    lane: 1,
                    penalty: PenaltyDto::Time { time_ms: 5_000 }
                },
            ]
        );

        setup.at(7_000);
        setup.session.revoke_penalty(None, 0).unwrap();
        assert_eq!(
            setup.session.revoke_penalty(None, 0),
            Err(SessionError::NotAllowed)
        );
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.standings[0].lane, 0);
        assert_eq!(snapshot.penalties[0].status, ResultPenaltyStatus::Revoked);
        use ResultEventKind as K;
        assert_eq!(
            penalty_log(&setup),
            [
                (K::Penalty, Some(1), Some(0)),
                (K::Penalty, Some(2), Some(1)),
                (K::PenaltyRevoked, Some(1), Some(0)),
            ]
        );
    }

    #[test]
    fn a_stop_and_go_is_served_standing_at_start_finish() {
        let mut setup = Setup::new(RaceMode::Laps(20));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.leave(0, 3_100);
        give(&mut setup, 4_000, 0, PenaltyDto::StopAndGo);
        setup.take_result_changes_and_announcements();
        let due = setup.session.snapshot().standings[0].stop_and_go;
        assert_eq!(
            due,
            Some(StopAndGoDto {
                laps_left: 3,
                stand_ms: None
            })
        );
        setup.pass(0, 7_000);
        setup.at(9_000);
        assert_eq!(
            setup.session.snapshot().standings[0]
                .stop_and_go
                .unwrap()
                .stand_ms,
            Some(2_000)
        );
        setup.leave(0, 12_500);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.standings[0].stop_and_go, None);
        assert_eq!(snapshot.penalties[0].status, ResultPenaltyStatus::Served);
        assert!(
            setup
                .session
                .take_announcements()
                .contains(&AnnouncementDto::StopAndGoServed { lane: 0 })
        );
        use ResultEventKind as K;
        assert_eq!(
            penalty_log(&setup),
            [
                (K::Penalty, Some(1), Some(0)),
                (K::StopAndGoServed, Some(1), Some(0)),
            ]
        );
    }

    #[test]
    fn a_stop_and_go_not_served_in_time_is_replaced() {
        let mut setup = Setup::new(RaceMode::Laps(20));
        setup.command_at(0, Command::Start).unwrap();
        give(&mut setup, 1_000, 0, PenaltyDto::StopAndGo);
        for lap in 1..=4 {
            setup.pass(0, lap * 3_000);
            setup.leave(0, lap * 3_000 + 100);
        }
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.penalties[0].status, ResultPenaltyStatus::Replaced);
        assert_eq!(snapshot.standings[0].penalty_ms, 20_000);
        use ResultEventKind as K;
        assert_eq!(
            penalty_log(&setup),
            [
                (K::Penalty, Some(1), Some(0)),
                (K::StopAndGoReplaced, Some(1), Some(0)),
            ]
        );
    }

    #[test]
    fn a_disqualified_driver_counts_no_more_laps() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        give(&mut setup, 4_000, 0, PenaltyDto::Disqualified);
        setup.pass(0, 6_000);
        let snapshot = setup.session.snapshot();
        let row = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
        assert!(row.disqualified);
        assert_eq!(row.laps, 1);
        assert_eq!(snapshot.standings.last().unwrap().lane, 0);
        let passes = passes_of(&setup);
        assert_eq!(passes.last().unwrap().2, Some(PassStatus::Disqualified));
    }

    #[test]
    fn a_penalty_after_the_end_saves_the_result_again() {
        let mut setup = Setup::new(RaceMode::Laps(1));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(1, 3_500);
        let (saved, _) = results(&mut setup);
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].entries[0].lane, Some(1));
        give(&mut setup, 5_000, 0, PenaltyDto::Time { time_ms: 1_000 });
        let (saved, _) = results(&mut setup);
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].entries[0].lane, Some(2));
        assert_eq!(saved[0].penalties.len(), 1);
        assert_eq!(saved[0].penalties[0].lane, Some(1));
        assert_eq!(
            saved[0].penalties[0].driver, None,
            "nobody was put on the lane"
        );
        assert!(
            saved[0]
                .events
                .iter()
                .any(|e| e.kind == ResultEventKind::Penalty)
        );
    }

    #[test]
    fn a_lane_whose_laps_are_all_taken_off_stays_in_the_result() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 2_000);
        setup.pass(0, 5_000);
        give(&mut setup, 6_000, 0, PenaltyDto::Laps { laps: 2 });
        give(&mut setup, 6_100, 1, PenaltyDto::Disqualified);
        setup.command_at(7_000, Command::End).unwrap();
        let (saved, _) = results(&mut setup);
        let lanes: Vec<_> = saved[0]
            .entries
            .iter()
            .map(|e| (e.lane, e.laps, e.laps_deducted, e.disqualified))
            .collect();
        assert_eq!(lanes, [(Some(1), 0, 2, false), (Some(2), 0, 0, true)]);
    }

    #[test]
    fn qualifying_takes_laps_and_disqualification_only() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 2_000);
        setup.pass(0, 5_000);
        setup.pass(0, 9_000);
        setup.at(9_500);
        assert_eq!(
            setup
                .session
                .give_penalty(0, None, PenaltyDto::StopAndGo, None),
            Err(SessionError::NotAllowed)
        );
        give(&mut setup, 9_600, 0, PenaltyDto::Laps { laps: 1 });
        let snapshot = setup.session.snapshot();
        let row = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
        assert_eq!(row.laps_deducted, 1);
        // The 2 s lap is struck; the 3 s lap is the best left.
        assert_eq!(row.best_lap_ms, Some(3_000));
    }

    #[test]
    fn penalties_are_replayed_after_a_crash() {
        let mut before = Setup::new(RaceMode::Laps(20));
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 3_000);
        before.at(3_500);
        before
            .session
            .give_penalty(
                1,
                None,
                PenaltyDto::Time { time_ms: 2_000 },
                Some("Push".into()),
            )
            .unwrap();
        give(&mut before, 3_600, 0, PenaltyDto::Laps { laps: 1 });
        before.at(4_000);
        before.session.revoke_penalty(None, 1).unwrap();
        journal_of(&mut before, &mut journal);
        let expected = before.session.snapshot().penalties;

        let mut after = Setup::new(RaceMode::Laps(20));
        after.session.offer_recovery(journal, Some(4_000));
        after.session.recover().unwrap();
        let snapshot = after.session.snapshot();
        assert_eq!(snapshot.penalties, expected);
        let row = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
        assert_eq!((row.laps, row.laps_deducted), (1, 0));
        let row = snapshot.standings.iter().find(|s| s.lane == 1).unwrap();
        assert_eq!(row.penalty_ms, 2_000);
        // Only the pause the recovery makes; the penalties were announced
        // before the crash.
        assert_eq!(
            after.session.take_announcements(),
            [AnnouncementDto::RacePaused]
        );
    }

    #[test]
    fn a_false_start_can_cost_a_penalty_at_the_start() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.start_lights = Some(lights(FalseStart::Report));
        profile.penalties.false_start = Some(Penalty::Time(Duration::from_secs(10)));
        let mut setup = with_profile(profile);
        setup.session.hold = || 0.0;
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 1_000);
        setup.pass(1, 2_000);
        tick_at(&mut setup, 4_200);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.penalties.len(), 1, "once per lane");
        assert_eq!(snapshot.penalties[0].lane, 1);
        assert_eq!(snapshot.penalties[0].source, PenaltySource::FalseStart);
        let row = snapshot.standings.iter().find(|s| s.lane == 1).unwrap();
        assert_eq!(row.penalty_ms, 10_000);
    }

    #[test]
    fn false_starts_cost_nothing_by_default() {
        let mut setup = with_lights(FalseStart::Report);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 1_000);
        tick_at(&mut setup, 4_200);
        assert!(setup.session.snapshot().penalties.is_empty());
    }

    #[test]
    fn a_lanes_chaos_button_can_cost_a_penalty() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.penalties.chaos = Some(Penalty::StopAndGo);
        let mut setup = with_profile(profile);
        setup.command_at(0, Command::Start).unwrap();
        chaos(&mut setup, 1, 2_000);
        chaos(&mut setup, None, 2_500);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Paused);
        assert_eq!(snapshot.penalties.len(), 1);
        assert_eq!(snapshot.penalties[0].lane, 1);
        assert_eq!(snapshot.penalties[0].source, PenaltySource::Chaos);
        assert_eq!(snapshot.penalties[0].penalty, PenaltyDto::StopAndGo);
    }

    #[test]
    fn the_snapshot_lists_the_penalty_catalog() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.penalties.catalog = vec![slotpilot_store::NamedPenalty {
            name: "Pushing".into(),
            penalty: Penalty::Time(Duration::from_secs(5)),
        }];
        let setup = with_profile(profile);
        let rules = setup.session.status_now().penalty_rules;
        assert_eq!(rules.catalog[0].name, "Pushing");
        assert_eq!(
            rules.catalog[0].penalty,
            PenaltyDto::Time { time_ms: 5_000 }
        );
        assert_eq!(rules.stop_and_go.stand_ms, 5_000);
    }

    #[test]
    fn penalties_in_heats_are_by_track_lane_and_heat() {
        let mut setup = meeting(2, 1, rotation(), &[1, 2]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(1, 3_500);
        setup.take_result_changes_and_announcements();
        // After the heat, its penalty counts for that heat.
        give(&mut setup, 4_000, 0, PenaltyDto::Disqualified);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.penalties[0].heat, Some(0));
        assert_eq!(snapshot.penalties[0].lane, 0);
        let (saved, _) = results(&mut setup);
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].kind, ResultKind::Heat);
        assert!(saved[0].entries.last().unwrap().disqualified);
        setup.at(4_500);
        assert!(setup.session.revoke_penalty(None, 0).is_err());
        setup.session.revoke_penalty(Some(0), 0).unwrap();
    }
    fn correct(setup: &mut Setup, millis: u64, lane: usize, correction: CorrectionDto) {
        setup.at(millis);
        setup.session.correct(lane, None, correction).unwrap();
    }

    fn correction_log(setup: &Setup) -> Vec<(ResultEventKind, Option<usize>, Option<usize>)> {
        setup
            .session
            .run_result()
            .unwrap()
            .1
            .events
            .iter()
            .filter(|e| e.correction.is_some())
            .map(|e| (e.kind, e.lane, e.correction))
            .collect()
    }

    #[test]
    fn corrections_are_made_only_while_a_run_exists() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        let split = CorrectionDto::SplitLap { lap: 1 };
        assert_eq!(
            setup.session.correct(0, None, split),
            Err(SessionError::NotAllowed)
        );
        setup.command_at(0, Command::Start).unwrap();
        // No lap to split yet.
        assert_eq!(
            setup.session.correct(0, None, split),
            Err(SessionError::NotAllowed)
        );
        // Practice is not corrected.
        let mut practice = Setup::new(RaceMode::Laps(10));
        practice.session.select_kind(SessionKind::Practice).unwrap();
        practice.command_at(0, Command::Start).unwrap();
        practice.pass(0, 3_000);
        assert_eq!(
            practice
                .session
                .correct(0, None, CorrectionDto::AdjustLaps { laps: 1 }),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn laps_added_or_taken_off_by_hand_are_bounded() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        for laps in [10_001, -10_001, i64::MAX, i64::MIN] {
            assert_eq!(
                setup
                    .session
                    .correct(0, None, CorrectionDto::AdjustLaps { laps }),
                Err(SessionError::Invalid),
                "{laps}"
            );
        }
        setup
            .session
            .correct(0, None, CorrectionDto::AdjustLaps { laps: 10_000 })
            .unwrap();
    }

    #[test]
    fn a_standing_counts_its_timed_laps_apart_from_penalties_and_laps_added() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(0, 6_000);
        setup.pass(0, 9_500);
        give(&mut setup, 9_600, 0, PenaltyDto::Laps { laps: 1 });
        correct(&mut setup, 9_700, 0, CorrectionDto::AdjustLaps { laps: 3 });
        let snapshot = setup.session.snapshot();
        let row = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
        assert_eq!(row.laps, 5);
        assert_eq!(row.timed_laps, 3);
        assert_eq!(row.recent_laps_ms, [3_000, 3_000, 3_500]);
        let other = snapshot.standings.iter().find(|s| s.lane == 1).unwrap();
        assert_eq!((other.laps, other.timed_laps), (0, 0));
    }

    #[test]
    fn race_control_corrects_laps_and_takes_corrections_back() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(0, 9_000);
        setup.pass(1, 3_200);
        setup.pass(1, 6_200);
        setup.pass(1, 9_200);
        setup.take_result_changes_and_announcements();
        correct(&mut setup, 9_500, 0, CorrectionDto::SplitLap { lap: 2 });
        let snapshot = setup.session.snapshot();
        let row = |lane: usize| snapshot.standings.iter().find(|s| s.lane == lane).unwrap();
        assert_eq!(row(0).laps, 3);
        assert_eq!(row(0).recent_laps_ms, [3_000, 3_000, 3_000]);
        assert_eq!(snapshot.standings[0].lane, 0);
        assert_eq!(
            snapshot.corrections,
            [CorrectionEntryDto {
                id: 0,
                heat: None,
                lane: 0,
                correction: CorrectionDto::SplitLap { lap: 2 },
                revoked: false,
            }]
        );
        correct(&mut setup, 9_600, 1, CorrectionDto::AdjustLaps { laps: -1 });
        setup.at(9_700);
        assert_eq!(
            setup.session.revoke_correction(None, 5),
            Err(SessionError::NotAllowed)
        );
        setup.session.revoke_correction(None, 1).unwrap();
        let snapshot = setup.session.snapshot();
        assert!(snapshot.corrections[1].revoked);
        assert_eq!(
            snapshot
                .standings
                .iter()
                .find(|s| s.lane == 1)
                .unwrap()
                .laps,
            3
        );
        use ResultEventKind as K;
        assert_eq!(
            correction_log(&setup),
            [
                (K::Correction, Some(1), Some(0)),
                (K::Correction, Some(2), Some(1)),
                (K::CorrectionRevoked, Some(2), Some(1)),
            ]
        );
    }

    #[test]
    fn a_correction_after_the_end_saves_the_result_again() {
        let mut setup = Setup::new(RaceMode::Laps(2));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(0, 6_000);
        setup.pass(1, 3_500);
        setup.pass(1, 7_000);
        let (saved, _) = results(&mut setup);
        assert_eq!(saved.len(), 1);
        correct(
            &mut setup,
            8_000,
            1,
            CorrectionDto::SetLapTime {
                lap: 2,
                time_ms: 2_000,
            },
        );
        let (saved, _) = results(&mut setup);
        assert_eq!(saved.len(), 1);
        let first = &saved[0].entries[0];
        assert_eq!(first.lane, Some(2));
        assert_eq!(first.lap_times_s, [3.5, 2.0]);
        assert_eq!(saved[0].corrections.len(), 1);
        let correction = &saved[0].corrections[0];
        assert_eq!(correction.lane, Some(2));
        assert_eq!(
            correction.correction,
            ResultCorrectionKind::SetLapTime {
                lap: 2,
                time_ms: 2_000
            }
        );
        // The race clock stopped at the end.
        assert_eq!(correction.at_s, Some(7.0));
        assert!(
            saved[0]
                .events
                .iter()
                .any(|e| e.kind == ResultEventKind::Correction)
        );
    }

    fn pit_profile(pit_stops: slotpilot_store::PitStopSettings) -> RaceProfile {
        let mut profile = fuel_profile();
        profile.rules.mode = RaceMode::Laps(4);
        profile.pit_stops = pit_stops;
        profile
    }

    fn pit_stops(setup: &Setup, lane: usize) -> (usize, Option<usize>) {
        let snapshot = setup.session.snapshot();
        let standing = snapshot.standings.iter().find(|s| s.lane == lane).unwrap();
        (standing.pit_stops, standing.pit_stops_open)
    }

    #[test]
    fn a_long_enough_stand_at_the_refuel_point_is_a_pit_stop() {
        let mut setup = Setup::with(
            vec![track_profile("a", 2)],
            vec![pit_profile(Default::default())],
        );
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        // Driving through: no stop.
        setup.leave(0, 4_010);
        setup.take_result_changes_and_announcements();
        setup.pass(0, 8_000);
        setup.leave(0, 10_500);
        assert_eq!(pit_stops(&setup, 0), (1, None));
        assert_eq!(pit_stops(&setup, 1), (0, None));
        let announced: Vec<_> = setup
            .session
            .take_announcements()
            .into_iter()
            .filter(|a| matches!(a, AnnouncementDto::PitStop { .. }))
            .collect();
        assert_eq!(
            announced,
            [AnnouncementDto::PitStop {
                lane: 0,
                stood_ms: 2_500
            }]
        );
        let (_, result) = setup.session.run_result().unwrap();
        let stop = result
            .events
            .iter()
            .find(|e| e.kind == ResultEventKind::PitStop)
            .unwrap();
        assert_eq!((stop.lap, stop.at_s, stop.duration_s), (2, 8.0, Some(2.5)));
        let entry = &result.entries[0];
        assert_eq!(
            entry.pit_stops,
            [slotpilot_store::ResultPitStop {
                lap: 2,
                at_s: 8.0,
                stood_s: 2.5
            }]
        );
    }

    #[test]
    fn a_pit_stop_counts_from_entry_to_exit_of_a_refuel_zone() {
        let mut setup = Setup::with(vec![refuel_track()], vec![pit_profile(Default::default())]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.leave(0, 4_010);
        setup.refuel_enter(0, 5_000);
        // A pass inside the zone does not end the stop.
        setup.pass(0, 6_000);
        setup.leave(0, 6_010);
        setup.refuel_exit(0, 8_000);
        let (_, result) = setup.session.run_result().unwrap();
        assert_eq!(result.entries[0].pit_stops[0].stood_s, 3.0);
        assert_eq!(pit_stops(&setup, 0), (1, None));
        // Lane 2 refuels nowhere: its stops are over start/finish.
        setup.pass(1, 4_500);
        setup.pass(1, 9_000);
        setup.leave(1, 11_000);
        assert_eq!(pit_stops(&setup, 1), (1, None));
    }

    #[test]
    fn practice_counts_pit_stops_too_but_a_pause_ends_a_stand() {
        let mut setup = Setup::with(
            vec![track_profile("a", 2)],
            vec![pit_profile(Default::default())],
        );
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.leave(0, 6_000);
        assert_eq!(pit_stops(&setup, 0), (1, None));
        setup.pass(0, 8_000);
        setup.command_at(8_500, Command::Pause).unwrap();
        setup.command_at(9_000, Command::Resume).unwrap();
        setup.leave(0, 11_000);
        assert_eq!(pit_stops(&setup, 0), (1, None));
    }

    #[test]
    fn the_last_pit_stop_allowed_ends_the_refuelling() {
        let mut setup = Setup::with(
            vec![track_profile("a", 2)],
            vec![pit_profile(slotpilot_store::PitStopSettings {
                max: Some(slotpilot_store::PitLimit {
                    stops: 1,
                    then: slotpilot_store::PitExcess::NoRefuel,
                }),
                ..Default::default()
            })],
        );
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000); // 55 %
        setup.leave(0, 7_000); // 1 s of delay, 2 s of fuel: 75 %
        let fuel = |setup: &Setup| setup.session.snapshot().standings[0].fuel.unwrap().percent;
        assert_eq!(fuel(&setup), 75);
        setup.pass(0, 8_000); // 30 %
        setup.at(12_000);
        assert_eq!(fuel(&setup), 30);
        setup.leave(0, 12_000);
        assert_eq!(pit_stops(&setup, 0), (2, None));
        assert!(setup.session.snapshot().penalties.is_empty());
    }

    #[test]
    fn a_pit_stop_beyond_the_limit_may_cost_a_penalty() {
        let mut setup = Setup::with(
            vec![track_profile("a", 2)],
            vec![pit_profile(slotpilot_store::PitStopSettings {
                max: Some(slotpilot_store::PitLimit {
                    stops: 1,
                    then: slotpilot_store::PitExcess::Penalty(Penalty::Time(Duration::from_secs(
                        5,
                    ))),
                }),
                ..Default::default()
            })],
        );
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.leave(0, 6_000);
        assert!(setup.session.snapshot().penalties.is_empty());
        setup.pass(0, 8_000);
        setup.leave(0, 10_000);
        let penalties = setup.session.snapshot().penalties;
        assert_eq!(penalties.len(), 1);
        assert_eq!(penalties[0].lane, 0);
        assert_eq!(penalties[0].source, PenaltySource::PitStops);
    }

    fn mandatory_stops() -> RaceProfile {
        let mut profile = race_profile("pits", RaceMode::Laps(4));
        profile.pit_stops = slotpilot_store::PitStopSettings {
            min: Some(slotpilot_store::PitMinimum {
                stops: 2,
                penalty: Penalty::Time(Duration::from_secs(10)),
            }),
            ..Default::default()
        };
        profile
    }

    /// Lane 1 makes one pit stop and finishes four laps; lane 2 makes none
    /// and is still driving.
    fn drive_with_mandatory_stops(setup: &mut Setup) {
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 2_500);
        setup.leave(1, 2_510);
        for (index, at) in [3_000, 6_000, 9_000, 12_000, 15_000]
            .into_iter()
            .enumerate()
        {
            setup.pass(0, at);
            let stand = if index == 1 { 2_000 } else { 10 };
            setup.leave(0, at + stand);
        }
    }

    #[test]
    fn missing_mandatory_pit_stops_cost_a_penalty_each_at_the_finish() {
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![mandatory_stops()]);
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(pit_stops(&setup, 0), (0, Some(2)));
        setup.command_at(0, Command::Discard).unwrap();
        drive_with_mandatory_stops(&mut setup);
        // Lane 1 finished with one stop of two: one penalty, and nothing
        // open any more.
        assert_eq!(pit_stops(&setup, 0), (1, None));
        assert_eq!(pit_stops(&setup, 1), (0, Some(2)));
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.penalties.len(), 1);
        assert_eq!(snapshot.penalties[0].lane, 0);
        // Lane 2 is still driving; ending the race gives it two.
        setup.command_at(16_000, Command::End).unwrap();
        let snapshot = setup.session.snapshot();
        let lanes: Vec<_> = snapshot.penalties.iter().map(|p| p.lane).collect();
        assert_eq!(lanes, [0, 1, 1]);
        assert!(
            snapshot
                .penalties
                .iter()
                .all(|p| p.source == PenaltySource::PitStops)
        );
    }

    #[test]
    fn pit_stops_and_their_penalties_survive_a_crash_once() {
        let mut before = Setup::with(vec![track_profile("a", 2)], vec![mandatory_stops()]);
        let mut journal = Vec::new();
        drive_with_mandatory_stops(&mut before);
        journal_of(&mut before, &mut journal);
        let expected = before.session.snapshot();
        assert_eq!(expected.penalties.len(), 1);

        let mut after = Setup::with(vec![track_profile("a", 2)], vec![mandatory_stops()]);
        after.session.offer_recovery(journal, Some(15_500));
        after.session.recover().unwrap();
        let snapshot = after.session.snapshot();
        assert_eq!(snapshot.penalties, expected.penalties);
        assert_eq!(pit_stops(&after, 0), (1, None));
        assert_eq!(pit_stops(&after, 1), (0, Some(2)));
    }

    #[test]
    fn corrections_are_replayed_after_a_crash() {
        let mut before = Setup::new(RaceMode::Laps(20));
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        before.pass(0, 3_000);
        before.pass(0, 6_000);
        correct(&mut before, 6_500, 0, CorrectionDto::RemoveLap { lap: 2 });
        correct(&mut before, 6_600, 1, CorrectionDto::AdjustLaps { laps: 3 });
        before.at(6_700);
        before.session.revoke_correction(None, 1).unwrap();
        journal_of(&mut before, &mut journal);
        let expected = before.session.snapshot();

        let mut after = Setup::new(RaceMode::Laps(20));
        after.session.offer_recovery(journal, Some(6_700));
        after.session.recover().unwrap();
        let snapshot = after.session.snapshot();
        assert_eq!(snapshot.corrections, expected.corrections);
        assert_eq!(snapshot.standings, expected.standings);
        assert_eq!(correction_log(&after).len(), 3);
    }

    #[test]
    fn corrections_in_heats_and_qualifying() {
        let mut setup = meeting(2, 1, rotation(), &[1, 2]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(1, 3_500);
        setup.take_result_changes_and_announcements();
        correct(&mut setup, 4_000, 1, CorrectionDto::AdjustLaps { laps: 1 });
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.corrections[0].heat, Some(0));
        let (saved, _) = results(&mut setup);
        assert_eq!(saved[0].entries[0].lane, Some(2));
        assert_eq!(saved[0].corrections.len(), 1);

        let mut qualifying = Setup::new(RaceMode::Laps(10));
        qualifying
            .session
            .set_lane_entries(vec![driver(0), driver(1)]);
        qualifying
            .session
            .select_kind(SessionKind::Qualifying)
            .unwrap();
        qualifying.command_at(0, Command::Start).unwrap();
        qualifying.pass(0, 2_000);
        qualifying.pass(0, 8_000);
        correct(
            &mut qualifying,
            9_000,
            0,
            CorrectionDto::SplitLap { lap: 2 },
        );
        let snapshot = qualifying.session.snapshot();
        let row = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
        assert_eq!(row.laps, 3);
        assert_eq!(row.recent_laps_ms, [2_000, 3_000, 3_000]);
    }

    fn tire_profile(rain: Option<slotpilot_core::RandomRain>) -> RaceProfile {
        let mut profile = race_profile("tires", RaceMode::Laps(50));
        profile.rules.tires = Some(slotpilot_core::TireRules {
            wear_per_lap: 30.0,
            ..Default::default()
        });
        profile.rules.rain = Some(slotpilot_core::RainRules {
            random: rain,
            warning: Duration::from_secs(2),
            seed: 0,
        });
        profile
    }

    fn tires_of(setup: &Setup, lane: usize) -> Option<TiresDto> {
        let snapshot = setup.session.snapshot();
        snapshot.standings.iter().find(|s| s.lane == lane)?.tires
    }

    #[test]
    fn tires_wear_and_are_changed_in_the_rain_race_control_calls() {
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![tire_profile(None)]);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.tires.as_ref().map(|t| t.change_ms), Some(5_000));
        assert_eq!(snapshot.weather.map(|w| w.rain), Some(false));
        assert_eq!(
            setup.session.command(Command::Weather { rain: true }),
            Err(SessionError::NotAllowed)
        );
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            tires_of(&setup, 0).map(|t| (t.percent, t.rain)),
            Some((100, false))
        );
        for at in [4_000, 8_000] {
            setup.pass(0, at);
            setup.leave(0, at + 10);
        }
        assert_eq!(tires_of(&setup, 0).map(|t| t.percent), Some(40));
        setup
            .command_at(9_000, Command::Weather { rain: true })
            .unwrap();
        let snapshot = setup.session.snapshot();
        crate::openapi::assert_matches(
            serde_json::json!({"$ref": "#/components/schemas/Snapshot"}),
            &serde_json::to_value(&snapshot).unwrap(),
        );
        let weather = snapshot.weather.unwrap();
        assert_eq!(
            weather.coming,
            Some(WeatherComingDto {
                rain: true,
                in_ms: 2_000
            })
        );
        tick_at(&mut setup, 11_500);
        assert!(setup.session.snapshot().weather.unwrap().rain);
        setup.pass(0, 12_000);
        // Standing for the change time gives rain tires.
        tick_at(&mut setup, 14_000);
        assert_eq!(tires_of(&setup, 0).and_then(|t| t.changing_ms), Some(2_000));
        tick_at(&mut setup, 17_100);
        setup.leave(0, 17_500);
        let tires = tires_of(&setup, 0).unwrap();
        assert_eq!((tires.percent, tires.rain, tires.changes), (100, true, 1));
        let events = setup.session.take_announcements();
        for expected in [
            AnnouncementDto::TiresLow {
                lane: 0,
                percent: 10,
            },
            AnnouncementDto::TiresWorn { lane: 0 },
            AnnouncementDto::RainComing { in_ms: 2_000 },
            AnnouncementDto::RainStarted,
            AnnouncementDto::TiresChanged {
                lane: 0,
                rain: true,
            },
        ] {
            assert!(events.contains(&expected), "{expected:?} in {events:?}");
        }
        use ResultEventKind as K;
        let log: Vec<_> = log_of(&setup)
            .into_iter()
            .filter(|(kind, ..)| {
                matches!(
                    kind,
                    K::TiresLow | K::RainWarning | K::RainStart | K::TireChange | K::PitStop
                )
            })
            .map(|(kind, at, lane, _)| (kind, at, lane))
            .collect();
        assert_eq!(
            log,
            [
                (K::RainWarning, 9.0, None),
                (K::RainStart, 11.0, None),
                (K::TiresLow, 12.0, Some(1)),
                (K::PitStop, 12.0, Some(1)),
                (K::TireChange, 17.0, Some(1)),
            ]
        );
        let (_, result) = setup.session.run_result().unwrap();
        assert_eq!(
            result.rain,
            [slotpilot_store::ResultRain {
                from_s: 11.0,
                to_s: None
            }]
        );
        let value = serde_json::to_value(&result).unwrap();
        crate::openapi::assert_matches(
            serde_json::json!({"$ref": "#/components/schemas/RaceResult"}),
            &value,
        );
        let entry = result.entries.iter().find(|e| e.lane == Some(1)).unwrap();
        let tires = entry.tires.as_ref().unwrap();
        assert_eq!(tires.changes.len(), 1);
        assert_eq!(tires.changes[0].tires, slotpilot_store::TireKind::Rain);
        // Qualifying stays without them.
        setup.command_at(18_000, Command::Discard).unwrap();
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(19_000, Command::Start).unwrap();
        assert_eq!(tires_of(&setup, 0), None);
        assert_eq!(
            setup.session.command(Command::Weather { rain: true }),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn a_track_without_a_refuel_point_has_neither_tires_nor_rain() {
        let mut track = track_profile("a", 2);
        for lane in &mut track.lanes {
            lane.refuel = LaneRefuel::Nowhere;
        }
        let mut setup = Setup::with(vec![track], vec![tire_profile(None)]);
        let snapshot = setup.session.snapshot();
        assert_eq!((snapshot.tires, snapshot.weather), (None, None));
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(tires_of(&setup, 0), None);
        assert_eq!(
            setup.session.command(Command::Weather { rain: true }),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn a_recovered_run_has_the_same_rain_and_tires_again() {
        let random = slotpilot_core::RandomRain {
            every: Duration::from_secs(5),
            chance: 50.0,
            shortest: Duration::from_secs(3),
            longest: Duration::from_secs(9),
        };
        let setup = || {
            Setup::with(
                vec![track_profile("a", 2)],
                vec![tire_profile(Some(random))],
            )
        };
        let mut before = setup();
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        let mut at = 0;
        for lap in 1..=20 {
            at += 4_000;
            before.pass(0, at);
            // Every fourth lap a stop long enough for new tires.
            let stood = if lap % 4 == 0 { 5_500 } else { 10 };
            tick_at(&mut before, at + stood / 2);
            before.leave(0, at + stood);
            at += stood;
        }
        journal_of(&mut before, &mut journal);
        let expected = log_of(&before);
        use ResultEventKind as K;
        assert!(expected.iter().any(|(kind, ..)| *kind == K::RainStart));
        assert!(expected.iter().any(|(kind, ..)| *kind == K::TireChange));
        let tires = tires_of(&before, 0);

        let mut after = setup();
        after.session.offer_recovery(journal, Some(at));
        after.session.recover().unwrap();
        let log = log_of(&after);
        assert_eq!(log[..expected.len()], expected[..]);
        assert_eq!(tires_of(&after, 0), tires);
        let (_, first) = before.session.run_result().unwrap();
        let (_, again) = after.session.run_result().unwrap();
        assert_eq!(again.rain, first.rain);
        assert_eq!(again.entries[0].tires, first.entries[0].tires);
        assert!(first.entries[0].levels.is_some());
        assert_eq!(again.entries[0].levels, first.entries[0].levels);
        assert_eq!(again.gauges, first.gauges);
    }

    #[test]
    fn results_keep_what_the_fuel_and_tire_gauges_showed() {
        let mut profile = tire_profile(None);
        profile.rules.fuel = fuel_profile().rules.fuel;
        profile.rules.fuel.as_mut().unwrap().consumption_per_lap = 10.0;
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.leave(0, 4_010);
        // A stop: fuel from 9 s at 10 % a second, full at 11 s; new tires
        // after 5 s.
        setup.pass(0, 8_000);
        tick_at(&mut setup, 13_500);
        setup.leave(0, 14_000);
        setup.pass(0, 18_000);
        setup.leave(0, 18_010);
        let (_, result) = setup.session.run_result().unwrap();
        crate::openapi::assert_matches(
            serde_json::json!({"$ref": "#/components/schemas/RaceResult"}),
            &serde_json::to_value(&result).unwrap(),
        );
        let gauges = result.gauges.as_ref().expect("the gauges");
        let fuel = gauges.fuel.as_ref().unwrap();
        assert_eq!((fuel.per_lap, fuel.low_level), (10.0, 20.0));
        assert_eq!(fuel.reminders, [20, 10, 5]);
        let tires = gauges.tires.as_ref().unwrap();
        assert_eq!((tires.per_lap, tires.change_s), (30.0, 5.0));
        let entry = result.entries.iter().find(|e| e.lane == Some(1)).unwrap();
        let levels = entry.levels.as_ref().expect("the levels");
        assert_eq!(
            levels.start,
            slotpilot_store::ResultLevel {
                fuel: Some(100.0),
                tires: Some(100.0)
            }
        );
        let laps: Vec<_> = levels
            .laps
            .iter()
            .map(|lap| (lap.at_s, lap.fuel, lap.tires, lap.pace))
            .collect();
        assert_eq!(
            laps,
            [
                (4.0, Some(90.0), Some(70.0), None),
                (8.0, Some(80.0), Some(40.0), None),
                (18.0, Some(90.0), Some(70.0), None),
            ]
        );
        assert_eq!(
            levels.refuels,
            [slotpilot_store::ResultRefuel {
                from_s: 9.0,
                to_s: 11.0,
                from: 80.0,
                to: 100.0
            }]
        );
        assert_eq!(entry.tires.as_ref().unwrap().changes[0].at_s, 13.0);
        // A replay shows the gauges as the views did.
        let saved = slotpilot_store::SavedResult {
            id: slotpilot_store::ResultId(1),
            run: "run".into(),
            result,
            certificate: None,
            imported: false,
            name: None,
        };
        let replay = crate::replay::Replay::new(
            &saved,
            std::slice::from_ref(&saved),
            crate::replay::Known::default(),
        )
        .unwrap();
        let snapshot = replay.snapshot(10_000);
        let standing = snapshot.standings.iter().find(|s| s.lane == 0).unwrap();
        let fuel = standing.fuel.unwrap();
        assert_eq!((fuel.percent, fuel.refuelling), (90, true));
        assert_eq!(standing.tires.unwrap().changing_ms, Some(2_000));
    }

    fn style_profile() -> RaceProfile {
        let mut profile = race_profile("style", RaceMode::Laps(50));
        profile.rules.fuel = Some(slotpilot_core::FuelRules {
            consumption_per_lap: 10.0,
            reminders: Vec::new(),
            ..Default::default()
        });
        profile.rules.tires = Some(slotpilot_core::TireRules {
            wear_per_lap: 10.0,
            reminders: Vec::new(),
            ..Default::default()
        });
        profile.rules.driving_style = Some(slotpilot_core::DrivingStyle::default());
        profile
    }

    #[test]
    fn by_driving_style_the_views_see_the_last_lap_and_the_laps_left() {
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![style_profile()]);
        setup.command_at(0, Command::Start).unwrap();
        let standing = |setup: &Setup| {
            let snapshot = setup.session.snapshot();
            snapshot
                .standings
                .iter()
                .find(|s| s.lane == 0)
                .cloned()
                .unwrap()
        };
        assert_eq!(standing(&setup).fuel.unwrap().consumption, None);
        let mut at = 0;
        for lap in [4_000, 4_000, 4_800] {
            at += lap;
            setup.pass(0, at);
            setup.leave(0, at + 10);
        }
        let snapshot = setup.session.snapshot();
        crate::openapi::assert_matches(
            serde_json::json!({"$ref": "#/components/schemas/Snapshot"}),
            &serde_json::to_value(&snapshot).unwrap(),
        );
        let fuel = standing(&setup).fuel.unwrap();
        assert_eq!(fuel.percent, 68);
        // 10, 15 and 7 % judged: 68 % last about 6.4 laps.
        assert_eq!(
            fuel.consumption,
            Some(ConsumptionDto {
                last_lap_permille: 70,
                thirst: ThirstDto::Economical,
                laps_left: 7,
            })
        );
        assert_eq!(fuel.laps_left, 7);
        // Tires alike, the laps until they are worn below 20 %.
        let tires = standing(&setup).tires.unwrap();
        assert_eq!(tires.consumption.map(|c| c.laps_left), Some(5));
    }

    #[test]
    fn a_recovered_run_uses_fuel_by_driving_style_as_before() {
        let setup = || Setup::with(vec![track_profile("a", 2)], vec![style_profile()]);
        let mut before = setup();
        let mut journal = Vec::new();
        before.command_at(0, Command::Start).unwrap();
        let mut at = 0;
        for (lap, stood) in [(4_000, 10), (4_400, 1_500), (5_000, 10), (4_100, 10)] {
            at += lap;
            before.pass(0, at);
            before.leave(0, at + stood);
        }
        before.command_at(at + 1_000, Command::Pause).unwrap();
        before.command_at(at + 2_000, Command::Resume).unwrap();
        before.pass(0, at + 6_000);
        before.leave(0, at + 6_010);
        journal_of(&mut before, &mut journal);
        let standing = |setup: &Setup| {
            let snapshot = setup.session.snapshot();
            snapshot
                .standings
                .iter()
                .find(|s| s.lane == 0)
                .cloned()
                .unwrap()
        };
        let expected = standing(&before);
        assert!(expected.fuel.unwrap().consumption.is_some());

        let mut after = setup();
        after.session.offer_recovery(journal, Some(at + 6_010));
        after.session.recover().unwrap();
        let again = standing(&after);
        assert_eq!(again.fuel, expected.fuel);
        assert_eq!(again.tires, expected.tires);
    }

    // --- Reaction times -----------------------------------------------------

    /// The race profile `profile` with start lights whose occasions start
    /// in `race`, `qualifying` and `resume`.
    fn with_start_modes(
        mut profile: RaceProfile,
        race: Option<StartMode>,
        qualifying: Option<StartMode>,
        resume: Option<StartMode>,
    ) -> RaceProfile {
        profile.start_lights = Some(StartLightSettings {
            race,
            qualifying,
            resume,
            ..lights(FalseStart::Report)
        });
        profile
    }

    /// Two drivers about to race `laps` laps, started by race control at
    /// once (green when race control starts).
    fn started_by_race_control(laps: usize) -> Setup {
        let profile = with_start_modes(
            race_profile("r", RaceMode::Laps(laps)),
            Some(StartMode::RaceControl),
            None,
            None,
        );
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup
    }

    /// Each standing's lane, reaction, whether it is the best, and when.
    fn reactions(setup: &Setup) -> Vec<(usize, Option<u32>, bool, Option<u64>)> {
        let mut rows: Vec<_> = setup
            .session
            .snapshot()
            .standings
            .iter()
            .map(|s| (s.lane, s.reaction_ms, s.best_reaction, s.reaction_at_ms))
            .collect();
        rows.sort();
        rows
    }

    fn best_starts(setup: &mut Setup) -> Vec<AnnouncementDto> {
        setup
            .session
            .take_announcements()
            .into_iter()
            .filter(|event| matches!(event, AnnouncementDto::BestStart { .. }))
            .collect()
    }

    fn logged_reactions(setup: &Setup) -> Vec<(Option<usize>, Option<f64>, f64)> {
        let (_, result) = setup.session.run_result().unwrap();
        result
            .events
            .iter()
            .filter(|e| e.kind == ResultEventKind::Reaction)
            .map(|e| (e.lane, e.time_s, e.at_s))
            .collect()
    }

    #[test]
    fn the_reaction_runs_from_the_green_to_the_first_pass() {
        let mut setup = started_by_race_control(10);
        setup.command_at(1_000, Command::Start).unwrap();
        assert_eq!(
            reactions(&setup),
            [(0, None, false, None), (1, None, false, None)]
        );
        setup.pass(1, 1_300);
        setup.pass(1, 5_000);
        assert_eq!(
            reactions(&setup),
            [(0, None, false, None), (1, Some(300), true, Some(300))]
        );
        setup.pass(0, 1_450);
        assert_eq!(
            reactions(&setup),
            [
                (0, Some(450), false, Some(450)),
                (1, Some(300), true, Some(300))
            ]
        );
        assert_eq!(
            logged_reactions(&setup),
            [(Some(2), Some(0.3), 0.3), (Some(1), Some(0.45), 0.45)]
        );
    }

    #[test]
    fn the_reaction_counts_from_the_lights_going_out() {
        let mut setup = with_lights(FalseStart::Report);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.command_at(0, Command::Start).unwrap();
        // A false start before the lights go out at 4.2 s is no reaction.
        setup.pass(1, 2_500);
        tick_at(&mut setup, 4_200);
        setup.pass(1, 4_800);
        setup.pass(0, 4_550);
        assert_eq!(
            reactions(&setup),
            [
                (0, Some(350), true, Some(350)),
                (1, Some(600), false, Some(600))
            ]
        );
    }

    #[test]
    fn a_timing_point_ends_the_reaction_too() {
        let profile = with_start_modes(
            race_profile("r", RaceMode::Laps(10)),
            Some(StartMode::RaceControl),
            None,
            None,
        );
        let mut setup = Setup::with(vec![timed_track()], vec![profile]);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.command_at(0, Command::Start).unwrap();
        setup.sector(0, 1, 250);
        setup.pass(0, 2_000);
        assert_eq!(reactions(&setup)[0], (0, Some(250), true, Some(250)));
    }

    #[test]
    fn the_best_start_is_announced_once_everyone_reacted() {
        let mut setup = started_by_race_control(10);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 400);
        assert_eq!(best_starts(&mut setup), []);
        setup.pass(0, 380);
        assert_eq!(
            best_starts(&mut setup),
            [AnnouncementDto::BestStart {
                lane: 0,
                reaction_ms: 380
            }]
        );
        tick_at(&mut setup, 20_000);
        assert_eq!(best_starts(&mut setup), []);
    }

    #[test]
    fn the_best_start_is_announced_ten_seconds_after_the_green_at_the_latest() {
        let mut setup = started_by_race_control(10);
        setup.command_at(1_000, Command::Start).unwrap();
        setup.pass(1, 1_600);
        tick_at(&mut setup, 10_999);
        assert_eq!(best_starts(&mut setup), []);
        tick_at(&mut setup, 11_000);
        assert_eq!(
            best_starts(&mut setup),
            [AnnouncementDto::BestStart {
                lane: 1,
                reaction_ms: 600
            }]
        );
        setup.pass(0, 12_000);
        assert_eq!(best_starts(&mut setup), []);
    }

    #[test]
    fn of_a_tie_the_first_lane_has_the_best_start_and_both_show_it() {
        let mut setup = started_by_race_control(10);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 300);
        setup.pass(0, 300);
        assert_eq!(
            best_starts(&mut setup),
            [AnnouncementDto::BestStart {
                lane: 0,
                reaction_ms: 300
            }]
        );
        assert!(reactions(&setup).iter().all(|row| row.2));
    }

    #[test]
    fn nobody_reacts_without_a_start_mode_nor_on_a_resume() {
        let profile = with_start_modes(
            race_profile("r", RaceMode::Laps(10)),
            None,
            None,
            Some(StartMode::RaceControl),
        );
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 300);
        setup.command_at(5_000, Command::Pause).unwrap();
        setup.command_at(6_000, Command::Resume).unwrap();
        setup.pass(1, 6_300);
        tick_at(&mut setup, 20_000);
        assert!(reactions(&setup).iter().all(|row| row.1.is_none()));
        assert_eq!(best_starts(&mut setup), []);
        assert_eq!(logged_reactions(&setup), []);
    }

    #[test]
    fn a_pause_ends_the_reactions_of_the_start_and_a_resume_begins_none() {
        let profile = with_start_modes(
            race_profile("r", RaceMode::Laps(10)),
            Some(StartMode::RaceControl),
            None,
            Some(StartMode::RaceControl),
        );
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 300);
        setup.command_at(5_000, Command::Pause).unwrap();
        setup.command_at(6_000, Command::Resume).unwrap();
        setup.pass(1, 6_300);
        assert_eq!(
            reactions(&setup),
            [(0, Some(300), true, Some(300)), (1, None, false, None)]
        );
    }

    #[test]
    fn practice_has_no_reactions() {
        let profile = with_start_modes(
            race_profile("r", RaceMode::Laps(10)),
            Some(StartMode::RaceControl),
            Some(StartMode::RaceControl),
            Some(StartMode::RaceControl),
        );
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 300);
        setup.pass(1, 400);
        tick_at(&mut setup, 20_000);
        assert!(reactions(&setup).iter().all(|row| row.1.is_none()));
        assert_eq!(best_starts(&mut setup), []);
    }

    #[test]
    fn each_run_of_a_qualifying_one_at_a_time_has_its_own_start() {
        let mut profile = with_start_modes(
            race_profile("r", RaceMode::Laps(10)),
            None,
            Some(StartMode::RaceControl),
            None,
        );
        profile.qualifying = QualifyingSettings {
            length: QualifyingLength::Laps(1),
            style: QualifyingStyle::OneAtATime { lane: 0 },
        };
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();

        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        assert_eq!(
            best_starts(&mut setup),
            [AnnouncementDto::BestStart {
                lane: 0,
                reaction_ms: 4_000
            }]
        );
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(0, 13_500);
        assert_eq!(
            best_starts(&mut setup),
            [AnnouncementDto::BestStart {
                lane: 1,
                reaction_ms: 3_500
            }]
        );
        // Each driver by the lane whose driver they are; only the run under
        // way says when.
        assert_eq!(
            reactions(&setup),
            [
                (0, Some(4_000), false, None),
                (1, Some(3_500), true, Some(3_500))
            ]
        );
        let (saved, _) = results(&mut setup);
        let entries: Vec<_> = saved[0]
            .entries
            .iter()
            .map(|e| (e.driver.as_ref().unwrap().id, e.reaction_s))
            .collect();
        assert_eq!(entries, [(2, Some(3.5)), (1, Some(4.0))]);
    }

    #[test]
    fn a_race_in_heats_has_the_reactions_of_each_heat() {
        let mut profile = with_start_modes(
            race_profile("r", RaceMode::Laps(1)),
            Some(StartMode::RaceControl),
            None,
            None,
        );
        profile.meeting = Some(rotation());
        let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
        setup
            .session
            .set_entrants([1, 2, 3].map(entrant).to_vec())
            .unwrap();
        setup.session.set_start_order(StartOrder::Manual).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 3_000);
        setup.pass(0, 3_500);
        // The heat just driven stays on show with its reactions.
        assert_eq!(
            reactions(&setup),
            [
                (0, Some(3_500), false, Some(3_500)),
                (1, Some(3_000), true, Some(3_000))
            ]
        );
        setup.command_at(10_000, Command::Start).unwrap();
        assert_eq!(
            reactions(&setup),
            [(0, None, false, None), (1, None, false, None)]
        );
        setup.pass(0, 12_000);
        assert_eq!(reactions(&setup)[0], (0, Some(2_000), true, Some(2_000)));
        let (saved, _) = results(&mut setup);
        let first: Vec<_> = saved[0]
            .entries
            .iter()
            .map(|e| (e.lane, e.reaction_s))
            .collect();
        assert_eq!(first, [(Some(2), Some(3.0)), (Some(1), Some(3.5))]);
    }

    #[test]
    fn the_result_keeps_the_reactions() {
        let mut setup = started_by_race_control(1);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(1, 3_000);
        setup.pass(0, 3_200);
        let (saved, _) = results(&mut setup);
        let result = &saved[0];
        let entries: Vec<_> = result
            .entries
            .iter()
            .map(|e| (e.lane, e.reaction_s))
            .collect();
        assert_eq!(entries, [(Some(2), Some(3.0)), (Some(1), Some(3.2))]);
        let logged: Vec<_> = result
            .events
            .iter()
            .filter(|e| e.kind == ResultEventKind::Reaction)
            .map(|e| (e.lane, e.time_s))
            .collect();
        assert_eq!(logged, [(Some(2), Some(3.0)), (Some(1), Some(3.2))]);
        assert!(
            result
                .to_csv(&[])
                .lines()
                .next()
                .unwrap()
                .contains(",reaction_s,")
        );
        assert!(result.events_csv().contains(",reaction,2,"));
    }

    #[test]
    fn a_replay_of_the_journal_gives_the_same_reactions() {
        let mut before = started_by_race_control(10);
        before.command_at(1_000, Command::Start).unwrap();
        before.pass(1, 1_400);
        let mut journal = Vec::new();
        journal_of(&mut before, &mut journal);
        let mut after = started_by_race_control(10);
        after.session.offer_recovery(journal, Some(1_500));
        after.session.recover().unwrap();
        assert_eq!(reactions(&after), reactions(&before));
        assert_eq!(logged_reactions(&after), logged_reactions(&before));
        // The best start, due before the crash, is not announced after it.
        tick_at(&mut after, 30_000);
        assert_eq!(best_starts(&mut after), []);
    }

    /// A pursuit race of `laps` laps on two lanes, started by race control
    /// at once and resumed so too, for drivers 1 and 2.
    fn pursuit(laps: usize) -> Setup {
        pursuit_with(laps, |_| {})
    }

    /// `pursuit`, with the race profile changed by `change`.
    fn pursuit_with(laps: usize, change: impl FnOnce(&mut RaceProfile)) -> Setup {
        let mut profile = with_start_modes(
            race_profile("r", RaceMode::Laps(laps)),
            Some(StartMode::RaceControl),
            None,
            Some(StartMode::RaceControl),
        );
        profile.pursuit = Some(slotpilot_core::PursuitRules {
            order: slotpilot_core::PursuitOrder::Pursuit,
            max_gap: Duration::from_secs(30),
        });
        change(&mut profile);
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup
    }

    /// Drives a qualifying with everyone at once whose drivers set `best`
    /// (by lane) as their only lap, and goes back to setup for the race.
    fn qualify(setup: &mut Setup, best: &[u64]) {
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        for (lane, &millis) in best.iter().enumerate() {
            setup.pass(lane, millis);
        }
        setup.command_at(9_000, Command::End).unwrap();
        setup.command_at(9_000, Command::BackToSetup).unwrap();
        setup.session.select_kind(SessionKind::Race).unwrap();
        setup.take_result_changes_and_announcements();
    }

    /// Each lane's time left until its green.
    fn greens_in(setup: &Setup) -> Vec<Option<u32>> {
        let snapshot = setup.session.snapshot();
        snapshot.track.lanes.iter().map(|l| l.green_in_ms).collect()
    }

    fn lane_gos(setup: &mut Setup) -> Vec<AnnouncementDto> {
        setup
            .session
            .take_announcements()
            .into_iter()
            .filter(|event| matches!(event, AnnouncementDto::LaneGo { .. }))
            .collect()
    }

    /// The events of `kind` logged so far: lane (from 1) and race clock.
    fn logged(setup: &Setup, kind: ResultEventKind) -> Vec<(Option<usize>, f64)> {
        let (_, result) = setup.session.run_result().unwrap();
        result
            .events
            .iter()
            .filter(|e| e.kind == kind)
            .map(|e| (e.lane, e.at_s))
            .collect()
    }

    fn begin_gaps(journal: &[JournalEntry]) -> Vec<u64> {
        match journal.first() {
            Some(JournalEntry::Begin { start_gaps_ms, .. }) => start_gaps_ms.clone(),
            _ => panic!("no begin"),
        }
    }

    #[test]
    fn the_best_laps_of_a_qualifying_are_kept_with_the_setup_choices() {
        let mut setup = pursuit(10);
        qualify(&mut setup, &[4_000, 4_200]);
        let choices = setup.session.setup_choices();
        assert_eq!(
            choices.qualifying_best,
            BTreeMap::from([(1, 4_000), (2, 4_200)])
        );
        let json = serde_json::to_string(&choices).unwrap();
        assert!(
            json.contains(r#""qualifying_best":{"1":4000,"2":4200}"#),
            "{json}"
        );
        let mut after = pursuit(10);
        after
            .session
            .restore_choices(&serde_json::from_str(&json).unwrap(), Vec::new())
            .unwrap();
        assert_eq!(
            after.session.setup_choices().qualifying_best,
            choices.qualifying_best
        );
        // Choices kept before pursuit races have none.
        let old = r#"{"track":"a","race":"r","kind":"race","mini":{"length":{"kind":"laps","laps":10},"fuel_per_lap":null,"start_lights":true},"entrants":[],"order":"qualifying","draw":[],"qualifying_result":[1,2]}"#;
        let old: SetupChoices = serde_json::from_str(old).unwrap();
        assert!(old.qualifying_best.is_empty());
        assert_eq!(old.qualifying_result, Some(vec![1, 2]));
        assert!(
            !serde_json::to_string(&old)
                .unwrap()
                .contains("qualifying_best")
        );
    }

    #[test]
    fn a_pursuit_race_gives_each_lane_its_green_after_its_gap_from_the_qualifying() {
        let mut setup = pursuit(10);
        qualify(&mut setup, &[4_000, 4_200]);
        assert!(!setup.session.snapshot().pursuit_without_qualifying);
        let mut journal = Vec::new();
        setup.command_at(10_000, Command::Start).unwrap();
        journal_of(&mut setup, &mut journal);
        // 200 ms behind over 10 laps.
        assert_eq!(begin_gaps(&journal), [0, 2_000]);
        assert_eq!(greens_in(&setup), [None, Some(2_000)]);
        assert_eq!(setup.session.snapshot().power_cut, [1]);
        assert!(setup.session.snapshot().track_power);
        tick_at(&mut setup, 11_500);
        assert_eq!(greens_in(&setup), [None, Some(500)]);
        assert_eq!(lane_gos(&mut setup), []);
        tick_at(&mut setup, 12_050);
        assert_eq!(lane_gos(&mut setup), [AnnouncementDto::LaneGo { lane: 1 }]);
        assert_eq!(greens_in(&setup), [None, None]);
        assert!(setup.session.snapshot().power_cut.is_empty());
        // Logged at its green, once.
        tick_at(&mut setup, 13_000);
        assert_eq!(lane_gos(&mut setup), []);
        assert_eq!(logged(&setup, ResultEventKind::LaneGreen), [(Some(2), 2.0)]);
    }

    #[test]
    fn a_relay_shared_with_a_lane_that_has_its_green_is_on() {
        let profile = pursuit(10).session.races[0].clone();
        let mut setup = Setup::with(vec![sharing_a_relay(2)], vec![profile]);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        qualify(&mut setup, &[4_000, 4_200]);
        setup.command_at(10_000, Command::Start).unwrap();
        assert_eq!(greens_in(&setup), [None, Some(2_000)]);
        assert!(setup.session.snapshot().power_cut.is_empty());
        // A pass before its green is still no lap.
        setup.pass(1, 11_000);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    }

    #[test]
    fn a_pause_holds_the_greens_still_to_come() {
        let mut setup = pursuit(10);
        qualify(&mut setup, &[4_000, 4_200]);
        setup.command_at(10_000, Command::Start).unwrap();
        setup.command_at(11_000, Command::Pause).unwrap();
        tick_at(&mut setup, 30_000);
        assert_eq!(greens_in(&setup), [None, Some(1_000)]);
        assert_eq!(setup.session.snapshot().power_cut, [1]);
        assert_eq!(lane_gos(&mut setup), []);
        // Resumed through its start mode: green for the rest at once.
        setup.command_at(40_000, Command::Resume).unwrap();
        tick_at(&mut setup, 40_900);
        assert_eq!(greens_in(&setup), [None, Some(100)]);
        // A pass before it is no lap.
        setup.pass(1, 40_950);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
        tick_at(&mut setup, 41_000);
        assert_eq!(lane_gos(&mut setup), [AnnouncementDto::LaneGo { lane: 1 }]);
        // Lap 1 is timed from its green.
        setup.pass(1, 45_200);
        let snapshot = setup.session.snapshot();
        let lane_1 = snapshot.standings.iter().find(|s| s.lane == 1).unwrap();
        assert_eq!((lane_1.laps, lane_1.last_lap_ms), (1, Some(4_200)));
    }

    #[test]
    fn a_pass_before_the_own_green_after_the_first_is_a_reported_false_start_with_its_penalty() {
        let mut setup = pursuit_with(10, |profile| {
            profile.penalties.false_start = Some(Penalty::Time(Duration::from_secs(5)));
        });
        qualify(&mut setup, &[4_000, 4_200]);
        setup.command_at(10_000, Command::Start).unwrap();
        setup.take_result_changes_and_announcements();
        setup.pass(1, 11_000);
        setup.pass(1, 11_800);
        let said: Vec<_> = setup
            .session
            .take_announcements()
            .into_iter()
            .filter(|e| matches!(e, AnnouncementDto::FalseStart { .. }))
            .collect();
        assert_eq!(
            said,
            [AnnouncementDto::FalseStart {
                lane: 1,
                aborted: false
            }]
        );
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        let penalties: Vec<_> = snapshot
            .penalties
            .iter()
            .map(|p| (p.lane, p.penalty, p.source))
            .collect();
        assert_eq!(
            penalties,
            [(
                1,
                PenaltyDto::Time { time_ms: 5_000 },
                PenaltySource::FalseStart
            )]
        );
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
        assert_eq!(
            logged(&setup, ResultEventKind::FalseStart),
            [(Some(2), 1.0)]
        );
        let (_, result) = setup.session.run_result().unwrap();
        let passes: Vec<_> = result
            .events
            .iter()
            .filter(|e| e.kind == ResultEventKind::Pass)
            .map(|e| e.pass)
            .collect();
        assert_eq!(
            passes,
            [Some(PassStatus::BeforeGreen), Some(PassStatus::BeforeGreen)]
        );
        // After its green it drives as anyone.
        setup.pass(1, 12_400);
        assert_eq!(reactions(&setup)[1].1, Some(400));
    }

    #[test]
    fn before_the_first_green_the_false_start_rule_of_the_profile_applies() {
        let mut setup = pursuit_with(10, |profile| {
            profile.start_lights = Some(StartLightSettings {
                qualifying: None,
                resume: None,
                ..lights(FalseStart::Abort)
            });
        });
        setup.session.hold = || 0.0;
        qualify(&mut setup, &[4_000, 4_200]);
        setup.command_at(10_000, Command::Start).unwrap();
        assert!(setup.session.counting_down());
        setup.pass(1, 11_000);
        assert!(!setup.session.counting_down());
        assert!(setup.session.in_setup());
        assert!(
            setup
                .session
                .take_announcements()
                .contains(&AnnouncementDto::FalseStart {
                    lane: 1,
                    aborted: true
                })
        );
        // Started again, the first lane goes with the lights.
        setup.command_at(20_000, Command::Start).unwrap();
        tick_at(&mut setup, 24_200);
        assert_eq!(greens_in(&setup), [None, Some(2_000)]);
    }

    #[test]
    fn each_lane_reacts_from_its_own_green() {
        let mut setup = pursuit(10);
        qualify(&mut setup, &[4_000, 4_200]);
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(0, 10_400);
        tick_at(&mut setup, 12_000);
        assert_eq!(best_starts(&mut setup), [], "lane 1 has not reacted");
        setup.pass(1, 12_350);
        assert_eq!(
            reactions(&setup),
            [
                (0, Some(400), false, Some(400)),
                (1, Some(350), true, Some(2_350))
            ]
        );
        assert_eq!(
            best_starts(&mut setup),
            [AnnouncementDto::BestStart {
                lane: 1,
                reaction_ms: 350
            }]
        );
    }

    #[test]
    fn a_replay_of_the_journal_starts_the_lanes_alike() {
        let mut before = pursuit(10);
        qualify(&mut before, &[4_000, 4_200]);
        let mut journal = Vec::new();
        before.command_at(10_000, Command::Start).unwrap();
        before.pass(0, 10_300);
        before.command_at(11_000, Command::Pause).unwrap();
        before.command_at(15_000, Command::Resume).unwrap();
        before.pass(1, 15_500);
        tick_at(&mut before, 16_000);
        before.pass(1, 16_250);
        before.pass(0, 18_000);
        journal_of(&mut before, &mut journal);
        // A fresh session, without the qualifying: the gaps come from the
        // journal.
        let mut after = pursuit(10);
        after.session.offer_recovery(journal, Some(16_300));
        after.session.recover().unwrap();
        assert_eq!(reactions(&after), reactions(&before));
        assert_eq!(after.laps(), before.laps());
        for kind in [
            ResultEventKind::LaneGreen,
            ResultEventKind::FalseStart,
            ResultEventKind::Reaction,
        ] {
            assert_eq!(logged(&after, kind), logged(&before, kind), "{kind:?}");
        }
        assert_eq!(logged(&after, ResultEventKind::LaneGreen), [(Some(2), 6.0)]);
    }

    #[test]
    fn a_journal_begun_before_pursuit_races_starts_everyone_together() {
        let mut before = pursuit(10);
        qualify(&mut before, &[4_000, 4_200]);
        let mut journal = Vec::new();
        before.command_at(10_000, Command::Start).unwrap();
        journal_of(&mut before, &mut journal);
        let Some(JournalEntry::Begin { start_gaps_ms, .. }) = journal.first_mut() else {
            panic!("no begin");
        };
        start_gaps_ms.clear();
        let json = serde_json::to_string(&journal[0]).unwrap();
        assert!(!json.contains("start_gaps_ms"));
        journal[0] = serde_json::from_str(&json).unwrap();
        let mut after = pursuit(10);
        after.session.offer_recovery(journal, Some(10_500));
        after.session.recover().unwrap();
        assert_eq!(greens_in(&after), [None, None]);
        assert!(after.session.snapshot().power_cut.is_empty());
    }

    #[test]
    fn without_any_qualifying_everyone_starts_together_and_race_control_is_told() {
        let mut setup = pursuit(10);
        assert!(setup.session.snapshot().pursuit_without_qualifying);
        // Not for a qualifying under the same profile.
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        assert!(!setup.session.snapshot().pursuit_without_qualifying);
        setup.session.select_kind(SessionKind::Race).unwrap();
        let mut journal = Vec::new();
        setup.command_at(1_000, Command::Start).unwrap();
        journal_of(&mut setup, &mut journal);
        assert_eq!(begin_gaps(&journal), [0, 0]);
        assert!(!setup.session.snapshot().pursuit_without_qualifying);
        assert_eq!(greens_in(&setup), [None, None]);
        assert!(setup.session.snapshot().power_cut.is_empty());
        // Nor without a pursuit.
        let setup = started_by_race_control(10);
        assert!(!setup.session.snapshot().pursuit_without_qualifying);
    }

    /// The start gaps the snapshot previews: lane, gap and best lap in ms.
    fn previewed(setup: &Setup) -> Vec<(usize, u64, Option<u64>)> {
        setup
            .session
            .snapshot()
            .pursuit_preview
            .iter()
            .map(|gap| (gap.lane, gap.gap_ms, gap.best_ms))
            .collect()
    }

    #[test]
    fn race_control_sees_the_start_gaps_in_setup_and_the_start_uses_them() {
        let mut setup = pursuit(10);
        qualify(&mut setup, &[4_000, 4_200]);
        assert_eq!(
            previewed(&setup),
            [(0, 0, Some(4_000)), (1, 2_000, Some(4_200))]
        );
        let mut journal = Vec::new();
        setup.command_at(10_000, Command::Start).unwrap();
        journal_of(&mut setup, &mut journal);
        assert_eq!(begin_gaps(&journal), [0, 2_000]);
        // Under way the lanes count down instead.
        assert_eq!(previewed(&setup), []);
        assert_eq!(greens_in(&setup), [None, Some(2_000)]);
    }

    #[test]
    fn the_preview_of_the_start_gaps_is_what_the_start_uses() {
        type Change = fn(&mut RaceProfile);
        let handicap: Change = |profile| {
            profile.pursuit = Some(slotpilot_core::PursuitRules {
                order: slotpilot_core::PursuitOrder::Handicap,
                max_gap: Duration::from_secs(30),
            });
        };
        let capped: Change = |profile| {
            profile.pursuit = Some(slotpilot_core::PursuitRules {
                order: slotpilot_core::PursuitOrder::Pursuit,
                max_gap: Duration::from_millis(1_500),
            });
        };
        let unchanged: Change = |_| {};
        for (change, best, untimed) in [
            (unchanged, [4_000, 4_200], false),
            (unchanged, [4_300, 4_000], false),
            (handicap, [4_000, 4_200], false),
            (capped, [4_000, 4_200], false),
            (unchanged, [4_000, 4_200], true),
            (handicap, [4_000, 4_200], true),
        ] {
            let mut setup = pursuit_with(10, change);
            qualify(&mut setup, &best);
            if untimed {
                // A driver who did not drive the qualifying.
                setup.session.set_lane_entries(vec![driver(0), driver(5)]);
            }
            let preview = previewed(&setup);
            let mut journal = Vec::new();
            setup.command_at(10_000, Command::Start).unwrap();
            journal_of(&mut setup, &mut journal);
            let started = begin_gaps(&journal);
            let shown: Vec<u64> = (0..started.len())
                .map(|lane| {
                    preview
                        .iter()
                        .find(|gap| gap.0 == lane)
                        .map_or(0, |gap| gap.1)
                })
                .collect();
            assert_eq!(shown, started, "{best:?}, untimed {untimed}");
            assert_eq!(preview.len(), 2);
            assert_eq!(preview[1].2.is_none(), untimed);
        }
    }

    #[test]
    fn the_start_gaps_are_previewed_only_before_a_pursuit_race() {
        let mut setup = pursuit(10);
        // Without any qualifying everyone starts together.
        assert_eq!(previewed(&setup), [(0, 0, None), (1, 0, None)]);
        qualify(&mut setup, &[4_000, 4_200]);
        assert_eq!(previewed(&setup).len(), 2);
        // Not for a qualifying under the same profile.
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        assert_eq!(previewed(&setup), []);
        let json = serde_json::to_string(&setup.session.snapshot()).unwrap();
        assert!(!json.contains("pursuit_preview"), "{json}");
        // Not for lanes without a driver.
        setup.session.select_kind(SessionKind::Race).unwrap();
        setup.session.set_lane_entries(vec![driver(0)]);
        assert_eq!(previewed(&setup), [(0, 0, Some(4_000))]);
        // Nor without a pursuit.
        let mut plain = with_profile(race_profile("r", RaceMode::Laps(10)));
        plain.session.set_lane_entries(vec![driver(0), driver(1)]);
        assert_eq!(previewed(&plain), []);
    }

    #[test]
    fn the_result_of_a_pursuit_race_has_the_start_gaps_and_laps_without_them() {
        let mut setup = pursuit(2);
        qualify(&mut setup, &[4_000, 4_500]);
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(0, 14_000);
        setup.pass(0, 18_000);
        tick_at(&mut setup, 11_000);
        setup.pass(1, 15_500);
        setup.pass(1, 20_000);
        let (saved, _) = results(&mut setup);
        let entries: Vec<_> = saved[0]
            .entries
            .iter()
            .map(|e| (e.lane, e.time_s, e.best_lap_s, e.start_gap_s))
            .collect();
        assert_eq!(
            entries,
            [
                (Some(1), Some(8.0), Some(4.0), Some(0.0)),
                (Some(2), Some(10.0), Some(4.5), Some(1.0))
            ]
        );
        assert!(
            saved[0]
                .to_csv(&[])
                .lines()
                .next()
                .unwrap()
                .contains(",start_gap_s,")
        );
        // Any other race has none.
        let mut setup = started_by_race_control(1);
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 3_000);
        setup.pass(1, 3_200);
        let (saved, _) = results(&mut setup);
        assert!(saved[0].entries.iter().all(|e| e.start_gap_s.is_none()));
    }
}
