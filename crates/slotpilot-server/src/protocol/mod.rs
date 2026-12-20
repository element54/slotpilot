//! Messages exchanged with the browsers over the WebSocket, as JSON.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use slotpilot_core::{LightType, RaceSpread, StartMode};
use slotpilot_store::{
    ControllerKind, DeviceId, DriverName, MeetingFormatFile, MiniRace, OnFailure, PenaltySource,
    ResultPenaltyStatus, SeriesKind, SpeechOutput,
};
use utoipa::ToSchema;

// Each variant's comment ends with the role it needs, as `required_role`
// in `app.rs` says; a test there keeps them in step.
/// A command to the service, as a browser sends it over the WebSocket and
/// `POST /api/commands` takes it; each says which role it needs.
#[derive(Debug, Clone, PartialEq, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
#[schema(as = Command)]
pub enum ClientMessage {
    /// Start the chosen kind; in qualifying between runs, the next run; in
    /// a race in heats between heats, the next heat.
    ///
    /// Role: race control.
    Start {
        /// The name of the run it begins, e.g. "Club race December", which
        /// all its results share (at most 60 characters, trimmed). Given, it
        /// also becomes the name of the next run (`name_next_run`, kept if
        /// the start is refused); empty or left out, the run gets the name
        /// of the next run, if race control set one. Ignored where no new
        /// run begins (the next run of qualifying, the next heat).
        #[serde(default)]
        #[schema(nullable = false)]
        name: Option<String>,
    },
    /// Name the next run, e.g. "Club race December", for race control on
    /// every display: each start that gives no name of its own names the
    /// run it begins with it (at most 60 characters, trimmed; empty or left
    /// out: none). It stays for a restart or a run discarded and is emptied
    /// by `back_to_setup`; the snapshot shows it as `next_run_name`. It
    /// changes nothing of a run under way, so it may be given at any time.
    ///
    /// Role: race control.
    NameNextRun {
        #[serde(default)]
        #[schema(nullable = false)]
        name: Option<String>,
    },
    /// Pause what runs: every lane stops.
    ///
    /// Role: race control.
    Pause,
    /// Resume what was paused, after the start lights if the race profile
    /// has them.
    ///
    /// Role: race control.
    Resume,
    /// Stop all lanes at once, e.g. after a crash on the track: pauses what
    /// runs. Anyone may call it, also without a login; resuming is for race
    /// control.
    ///
    /// Role: none.
    Chaos,
    /// End the race, practice or qualifying with a result.
    ///
    /// Role: race control.
    End,
    /// End the current qualifying run or heat early; its laps count.
    ///
    /// Role: race control.
    EndRun,
    /// Drop the heat under way without a result; it is driven again next.
    ///
    /// Role: race control.
    DiscardHeat,
    /// Leave a race that is over and set up the next one.
    ///
    /// Role: race control.
    BackToSetup,
    /// Choose practice, qualifying, race or mini race for the next start.
    ///
    /// Role: race control.
    SelectKind { kind: SessionKind },
    /// Set up the mini race: a race without a race profile.
    ///
    /// Role: race control.
    SetMini { mini: MiniRace },
    /// Throw the race away without a result and go back to setup.
    ///
    /// Role: race control.
    Discard,
    /// Begin the same race from scratch.
    ///
    /// Role: race control.
    Restart,
    /// Continue the run interrupted by a crash, paused where it stopped.
    ///
    /// Role: race control.
    RecoverRun,
    /// Throw the run interrupted by a crash away.
    ///
    /// Role: race control.
    DiscardRecovery,
    /// Simulate a car reaching start/finish on `lane` (counting from 0).
    /// Only with the simulator. The car stays on the sensor, e.g. to
    /// refuel, until `sim_leave`.
    ///
    /// Role: race control.
    SimPass { lane: usize },
    /// Simulate the car on `lane` leaving the start/finish sensor. Only
    /// with the simulator.
    ///
    /// Role: race control.
    SimLeave { lane: usize },
    /// Simulate the car on `lane` reaching its refuel point apart from
    /// start/finish: it stands over its refuel sensor, or passed the entry
    /// of its refuel zone. Only with the simulator; ignored on lanes that
    /// refuel elsewhere.
    ///
    /// Role: race control.
    SimRefuelEnter { lane: usize },
    /// Simulate the car on `lane` leaving its refuel point. Only with the
    /// simulator.
    ///
    /// Role: race control.
    SimRefuelExit { lane: usize },
    /// Simulate the car on `lane` passing its next timing point, in turn
    /// from timing point 1 after each pass at start/finish, and going
    /// through its speed trap of sensors, if it has them. Only with the
    /// simulator.
    ///
    /// Role: race control.
    SimSector { lane: usize },
    /// Simulate a chaos button: the one of `lane`, or, without `lane`, one
    /// that belongs to no lane. Only with the simulator.
    ///
    /// Role: race control.
    SimChaos {
        #[serde(default)]
        lane: Option<usize>,
    },
    /// The browser drew the snapshot before the `probe` with `id`;
    /// `display` names what it shows: the view and its lanes. Only over the
    /// WebSocket: `POST /api/commands` refuses it.
    ///
    /// Role: none.
    ProbeAck { id: u64, display: String },
    /// Choose the track profile for the next race.
    ///
    /// Role: race control.
    SelectTrack { id: String },
    /// Choose the race profile for the next race.
    ///
    /// Role: race control.
    SelectRace { id: String },
    /// Read the profile files again.
    ///
    /// Role: race control.
    ReloadProfiles,
    /// Put a driver and a car on `lane` (counting from 0) for the next
    /// races; `null` leaves the lane without one. A team drives with `team`
    /// (a saved one) or `co_drivers` (the other drivers, in the order
    /// offered; also without a saved team); `driver` starts.
    ///
    /// Role: race control.
    AssignLane {
        lane: usize,
        driver: Option<i64>,
        car: Option<i64>,
        #[serde(default)]
        team: Option<i64>,
        #[serde(default)]
        co_drivers: Vec<i64>,
    },
    /// Hand the car of a team on `lane` (counting from 0) to `driver`, one
    /// of the lane's drivers, during a run.
    ///
    /// Role: race control.
    ChangeDriver { lane: usize, driver: i64 },
    /// Call rain (`rain` true) or dry weather during practice or a race
    /// whose race profile has rain; it comes after the race profile's
    /// warning time and lasts until called off. Calling what it is now
    /// calls off a change coming.
    ///
    /// Role: race control.
    Weather { rain: bool },
    /// Who drives in a race with more drivers than lanes, each with a car,
    /// in the order race control chose. Replaces the whole list.
    ///
    /// Role: race control.
    SetEntrants { entrants: Vec<EntrantInput> },
    /// How the start order of such a race is decided.
    ///
    /// Role: race control.
    SetStartOrder { order: StartOrder },
    /// Draw a new random start order.
    ///
    /// Role: race control.
    DrawStartOrder,
    /// Give a penalty to the driver of standings row `lane` (in qualifying,
    /// the participant); in a race in heats in heat `heat` (counting from
    /// 0), else the heat on show. `name` is the catalog entry it came from,
    /// if any.
    ///
    /// Role: race control.
    GivePenalty {
        lane: usize,
        #[serde(default)]
        heat: Option<usize>,
        penalty: PenaltyDto,
        #[serde(default)]
        name: Option<String>,
    },
    /// Take back penalty `id`, of heat `heat` in a race in heats.
    ///
    /// Role: race control.
    RevokePenalty {
        #[serde(default)]
        heat: Option<usize>,
        id: usize,
    },
    /// Correct the laps of standings row `lane` (in qualifying, the
    /// participant); in a race in heats in heat `heat`, else the heat on
    /// show.
    ///
    /// Role: race control.
    Correct {
        lane: usize,
        #[serde(default)]
        heat: Option<usize>,
        correction: CorrectionDto,
    },
    /// Take back correction `id`, of heat `heat` in a race in heats; only
    /// the latest of its lane.
    ///
    /// Role: race control.
    RevokeCorrection {
        #[serde(default)]
        heat: Option<usize>,
        id: usize,
    },
    /// Play saved result `result` on every race view from its beginning at
    /// 1×, while no run is under way (setup, or a run over; no start lights
    /// counting down). Starting a run or the start lights end it at once.
    ///
    /// Role: race control.
    ReplayStart { result: i64 },
    /// Steer the replay on every display: speed (1, 2, 4 or 8), pause, and
    /// where it stands in ms; what is left out stays. Over a WebSocket
    /// opened with `?replay=`, it steers that display's own replay, for
    /// which no login is needed.
    ///
    /// Role: race control.
    ReplayControl {
        #[serde(default)]
        speed: Option<u32>,
        #[serde(default)]
        paused: Option<bool>,
        #[serde(default)]
        at_ms: Option<u64>,
    },
    /// End the replay on every display; the views show the race again.
    ///
    /// Role: race control.
    ReplayStop,
}

/// A correction of a lane's laps; laps count from 1 as the corrected laps
/// stand, times in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = Correction)]
pub enum CorrectionDto {
    /// The lap held a pass the sensor missed: it becomes two laps.
    SplitLap { lap: usize },
    /// The lap was no lap: its time goes into the next.
    RemoveLap { lap: usize },
    /// The lap took `time_ms`; the next lap gets the difference.
    SetLapTime { lap: usize, time_ms: u64 },
    /// Laps added (taken off, if negative) without times; at most 10000
    /// at once, else refused as `invalid`.
    AdjustLaps {
        #[schema(minimum = -10_000, maximum = 10_000)]
        laps: i64,
    },
}

/// A correction made in the run under way or just over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CorrectionEntry)]
pub struct CorrectionEntryDto {
    pub id: usize,
    /// The heat, counting from 0, in a race in heats.
    #[schema(required = true)]
    pub heat: Option<usize>,
    /// The standings row it is for: the lane, in qualifying the
    /// participant.
    pub lane: usize,
    pub correction: CorrectionDto,
    /// Taken back; it has no effect.
    pub revoked: bool,
}

/// A penalty; times in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = Penalty)]
pub enum PenaltyDto {
    /// Added to the driver's total time.
    Time {
        time_ms: u64,
    },
    /// Taken off the driver's laps; in qualifying, the best laps struck.
    Laps {
        laps: usize,
    },
    /// Stand still at the lane's refuel point, or over start/finish.
    StopAndGo,
    Disqualified,
}

/// A rule of driver changes in the race profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ChangeRule)]
pub enum ChangeRuleDto {
    /// Too few changes.
    MinChanges,
    /// A driver too long at a stretch.
    MaxStint,
    /// A driver drove too little of the team's time.
    MinShare,
}

/// A penalty given in the run under way or just over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PenaltyEntry)]
pub struct PenaltyEntryDto {
    pub id: usize,
    /// The heat, counting from 0, in a race in heats.
    #[schema(required = true)]
    pub heat: Option<usize>,
    /// The standings row it is for: the lane, in qualifying the
    /// participant.
    pub lane: usize,
    pub penalty: PenaltyDto,
    pub status: ResultPenaltyStatus,
    /// The driver's laps when it was given.
    pub lap: usize,
    #[schema(required = true)]
    pub name: Option<String>,
    pub source: PenaltySource,
}

/// The penalties of the chosen race profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PenaltyRules)]
pub struct PenaltyRulesDto {
    pub catalog: Vec<NamedPenaltyDto>,
    pub stop_and_go: StopAndGoRulesDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = NamedPenalty)]
pub struct NamedPenaltyDto {
    pub name: String,
    pub penalty: PenaltyDto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = StopAndGoRules)]
pub struct StopAndGoRulesDto {
    pub stand_ms: u64,
    pub within_laps: usize,
    pub replacement_ms: u64,
}

/// A stop-and-go a driver still has to serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = StopAndGo)]
pub struct StopAndGoDto {
    /// Laps the driver may still complete before it is replaced; 0: it
    /// must be served on the lap under way.
    pub laps_left: usize,
    /// How long the car has stood still for it so far; `None` while it
    /// does not stand there.
    #[schema(required = true)]
    pub stand_ms: Option<u64>,
}

/// A driver and their car, by id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct EntrantInput {
    /// The driver, or the one of a team who starts.
    pub driver: i64,
    pub car: Option<i64>,
    /// A saved team entering, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<i64>,
    /// The other drivers of a team.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub co_drivers: Vec<i64>,
}

/// How the start order of a race in heats is decided.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StartOrder {
    /// Drawn at random; race control may draw again.
    #[default]
    Random,
    /// The order race control chose.
    Manual,
    /// The result of the last qualifying; drivers not in it go last, in
    /// the order race control chose.
    Qualifying,
}

/// A message of the service over the WebSocket `/ws`, told apart by
/// `type`.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// The race as it stands, to every client: after every change, and
    /// ten times a second while a run is live or the start lights count
    /// down.
    Snapshot(Box<Snapshot>),
    /// What changes rarely, to every client: on connecting, whenever it
    /// changes, and again after messages the client missed. Comes before
    /// the snapshot it belongs to.
    Status(Box<Status>),
    /// What just happened in the race, for announcements; in order. Sent
    /// to every client after the snapshot that shows it.
    Announcements { events: Vec<AnnouncementDto> },
    /// A saved run played back on the race views: to every client ten
    /// times a second while race control plays one on every display (and
    /// on connecting), `null` once it ends; on a WebSocket opened with
    /// `?replay=<result id>`, that display's own replay instead of the
    /// race. The replay's race events come in its own `events`;
    /// `announcements` stay about the race.
    Replay {
        #[schema(required = true)]
        replay: Option<Box<ReplayDto>>,
    },
    /// Follows a snapshot with a pass while administrators measure how
    /// long passes take to show: browsers answer with `probe_ack` once they
    /// drew it.
    Probe { id: u64 },
    /// Every two seconds, whatever else is sent: a client that hears
    /// nothing at all for several seconds has lost its connection, even if
    /// it was never told, and should connect anew.
    Heartbeat,
    /// A command of this client was refused; only to the client that
    /// sent it.
    Error { code: ErrorCode },
}

/// Why a command over the WebSocket was refused, as the message `error`
/// says; `POST /api/commands` answers the HTTP error code of the same name
/// instead (`bad_message` there is `bad_request`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = WsErrorCode)]
pub enum ErrorCode {
    /// The message could not be read.
    BadMessage,
    /// The command does not fit the current race state.
    NotAllowed,
    /// The lane does not exist.
    UnknownLane,
    /// No profile with that identifier.
    UnknownProfile,
    /// The profile folder has no usable track or race profile.
    NoProfiles,
    /// The message changes something and needs a login with a role that
    /// may do it; the WebSocket was opened without one, or it has expired.
    Unauthorized,
    /// No driver with that id.
    UnknownDriver,
    /// No car with that id.
    UnknownCar,
    /// No team with that id.
    UnknownTeam,
    /// A driver is listed twice in a team or on a lane.
    DriverTwice,
    /// A race in heats needs at least one driver.
    NoEntrants,
    /// The track controller is not connected, so nothing can start.
    NotConnected,
    /// The simulator is not the track's controller.
    NotSimulated,
    /// A chaos switch is on: nothing starts or resumes until it is off.
    ChaosSwitchOn,
    /// The settings do not make a valid race, e.g. a mini race of 0 laps.
    Invalid,
    /// A firmware update of the controller runs: nothing starts or resumes
    /// until it is over.
    UpdateRunning,
    /// The command was held up on the way for seconds, as the WiFi
    /// stalled, so it was not run; give it again if it still fits. Only to
    /// clients that named themselves with `display`, and never for `chaos`.
    TooLate,
    /// No saved result with that id.
    UnknownResult,
    /// The saved result has nothing to play back: an overall result of a
    /// race in heats whose heats are not saved (imported, or deleted).
    NothingToReplay,
}

/// Who a replay plays for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReplayScope {
    /// Every display: race control started it and steers it.
    All,
    /// This display alone, opened with `?replay=<result id>`.
    Own,
}

/// A saved run played back on the race views, and what they show of it
/// now.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = Replay)]
pub struct ReplayDto {
    /// The saved result played back; 0 for the sample race, which only a
    /// display replays for itself (`GET /api/preview/sample`).
    pub result: i64,
    /// The name race control gave the run played back, if any.
    #[schema(required = true)]
    pub name: Option<String>,
    pub scope: ReplayScope,
    /// Where the replay stands, in ms from its beginning.
    pub at_ms: u64,
    /// How long it lasts with its end screens, in ms.
    pub length_ms: u64,
    /// How many times faster than the run: 1, 2, 4 or 8. Displays speak
    /// and play tones only at 1.
    pub speed: u32,
    pub paused: bool,
    /// Where each run begins, in ms: one, or each heat of a race in heats.
    pub parts: Vec<u64>,
    /// What the race views show at `at_ms`, as during a run, the weather,
    /// the start lights and (for results that keep their levels) fuel and
    /// tires included.
    #[schema(no_recursion)]
    pub snapshot: Box<Snapshot>,
    /// The race events of the replay since its last message, as
    /// `announcements` has them for the race (which keeps to the race);
    /// empty on connecting, and over a jump, which says nothing of what it
    /// skips.
    pub events: Vec<AnnouncementDto>,
}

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
    /// the last heat and outside a race in heats.
    #[schema(required = true)]
    pub heat_podium: Option<PodiumDto>,
    /// The series and round race control chose in setup: a race, the
    /// overall result of a race in heats or a qualifying saved goes there.
    /// Left out without one.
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
    /// The race evening under way, if one is open: its plan and where it
    /// stands, for race control and the race views between sections.
    /// Left out without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub evening: Option<EveningDto>,
}

/// The race evening under way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = SnapshotEvening)]
pub struct EveningDto {
    pub id: i64,
    pub name: String,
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

/// Which series and round the results saved go to, as race control chose
/// in setup.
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

/// The table of a series after the run on the winner screen, best first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PodiumSeries)]
pub struct PodiumSeriesDto {
    /// The series' id.
    pub series: i64,
    pub name: String,
    /// Whom it ranks, and so whose ids the rows' `id` are: drivers' or
    /// saved teams'.
    pub kind: SeriesKind,
    /// The round the run counts for, counting from 1, and its name (may
    /// be empty).
    pub round_number: usize,
    pub round_name: String,
    pub rows: Vec<PodiumSeriesRowDto>,
}

/// A row of the series' table on the winner screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PodiumSeriesRow)]
pub struct PodiumSeriesRowDto {
    pub place: usize,
    /// The driver's or saved team's id.
    pub id: i64,
    pub name: String,
    pub short_name: String,
    /// The points now.
    pub points: u32,
    /// The points of this round; `None` if the competitor did not drive it.
    #[schema(required = true)]
    pub gained: Option<u32>,
}

/// What changes rarely, as the message `status`: sent to every client on
/// connecting, whenever something in it changes, and again to a client
/// that missed messages.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Status {
    /// Whether race control should hear of the automatic backups: the
    /// last one failed, or the last that worked is over a week old.
    #[schema(required = true)]
    pub backup: Option<slotpilot_store::BackupNotice>,
    /// What the displays speak, as administrators set it.
    pub speech: SpeechDto,
    /// The devices of the chosen track profile, in its order, and how the
    /// connection to each stands.
    pub devices: Vec<DeviceDto>,
    /// A run interrupted by a crash of the service, found on its start;
    /// race control continues it (paused) or discards it.
    #[schema(required = true)]
    pub recovery: Option<RecoveryDto>,
    /// How a mini race is set up, kept while other kinds are chosen.
    pub mini: MiniRace,
    /// The penalty catalog and stop-and-go rules of what is chosen: the
    /// race profile, or a mini race's defaults.
    pub penalty_rules: PenaltyRulesDto,
    /// The profiles to choose from in setup.
    pub profiles: ProfileLists,
    /// Guests signing themselves up: whether the desk is open and how
    /// many sign-ups wait for race control.
    pub signups: SignupNotice,
    /// The theme chosen per area, and the revision of the look: every
    /// page loads `GET /api/appearance` again when it changes.
    pub appearance: AppearanceNotice,
    /// The revision of the race views of packages: every display loads
    /// `GET /api/views` again when it changes. It changes whenever they
    /// change through the service: a layout made, changed, switched on or
    /// off, a package uploaded or deleted, a backup restored. It starts
    /// anew at each start of the service, so compare it for being
    /// different, not larger.
    pub views_revision: u64,
    /// The revision of the presets of race views: every page with the menu
    /// loads `GET /api/presets` again when it changes, for the presets
    /// shown there. It changes whenever a preset is made, changed or
    /// deleted, and when a backup is restored. It starts anew at each
    /// start of the service, so compare it for being different, not
    /// larger.
    pub presets_revision: u64,
}

/// The theme chosen per area, as the status tells every page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct AppearanceNotice {
    /// The id of the theme chosen for the race views and what covers
    /// them; `null`: the standard. As chosen: whether the theme is there
    /// and usable, `GET /api/appearance` says.
    #[schema(required = true)]
    pub display: Option<String>,
    /// The id of the theme chosen for every other page; `null`: the
    /// standard.
    #[schema(required = true)]
    pub interface: Option<String>,
    /// Changes whenever the look changes through the service: a theme
    /// chosen, uploaded, changed or deleted, a backup restored. It starts
    /// anew at each start of the service, so compare it for being
    /// different, not larger.
    pub revision: u64,
}

/// Guests signing themselves up, as race control's notice shows it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct SignupNotice {
    /// Whether guests may sign up now.
    pub open: bool,
    /// How many sign-ups wait to be accepted, merged or rejected.
    pub pending: usize,
    /// Changes whenever what the sign-up's QR codes carry changes (an
    /// opening with a new key, the Wi-Fi, the closing), so displays read
    /// them again (`GET /api/signup/codes`); only compared, never counted.
    pub revision: u64,
}

/// The classification of a run that is over, as the winner screen shows
/// it, or of a heat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Podium)]
pub struct PodiumDto {
    /// `qualifying`: ranked by best lap, the first on pole;
    /// `consistency`: a consistency race, placed by the spread of the lap
    /// times, so there is no gap to the winner.
    pub ranking: PodiumRanking,
    /// In classification order.
    pub entries: Vec<PodiumEntryDto>,
    /// The track record, if a lap of the run beat it.
    #[schema(required = true)]
    pub track_record: Option<RecordBeatenDto>,
    /// The table of the series the run was assigned to, after it; left
    /// out unless it counts for a series.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub series: Option<PodiumSeriesDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PodiumRanking {
    Race,
    Qualifying,
    Consistency,
}

/// One driver of a classification; times in ms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PodiumEntry)]
pub struct PodiumEntryDto {
    /// Counting from 1.
    pub position: usize,
    /// Counting from 0; `None` in the overall result of a race in heats.
    #[schema(required = true)]
    pub lane: Option<usize>,
    #[schema(required = true)]
    pub driver: Option<DriverRef>,
    /// The team's name, if a team drove; `driver` then started.
    #[schema(required = true)]
    pub team: Option<String>,
    /// Where the winner melody of the entry is served: the team's if a
    /// team drove (none for a team without one, never the starting
    /// driver's), else the driver's; `None` without one. Race views play
    /// it instead of the fanfare when the entry wins.
    #[schema(required = true)]
    pub melody: Option<String>,
    /// The car driven, with its image.
    #[schema(required = true)]
    pub car: Option<CarRef>,
    pub laps: usize,
    /// When the last counted lap was completed, penalties included; the
    /// heats added up in a race in heats. `None` before the first lap and
    /// in qualifying.
    #[schema(required = true)]
    pub time_ms: Option<u64>,
    #[schema(required = true)]
    pub best_lap_ms: Option<u64>,
    pub disqualified: bool,
}

/// A track record beaten in a run: the fastest lap of the run and the
/// record it beat; times in ms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = RecordBeaten)]
pub struct RecordBeatenDto {
    /// Counting from 0; `None` in a race in heats.
    #[schema(required = true)]
    pub lane: Option<usize>,
    #[schema(required = true)]
    pub driver: Option<DriverRef>,
    pub time_ms: u64,
    /// The record before the run.
    pub previous_ms: u64,
}

/// The speech output of every display: who speaks, the race events none
/// speaks, and the voice of the service for each language (a language
/// left out has the default voice). Signal tones do not depend on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Speech)]
pub struct SpeechDto {
    pub output: SpeechOutput,
    pub muted: Vec<String>,
    /// The race events spoken in their short form, without times,
    /// positions or numbers.
    pub short: Vec<String>,
    /// Whether race control sends the announcements to prepare ahead.
    pub prepare: bool,
    pub voices: BTreeMap<String, String>,
}

/// A device of the chosen track profile and how the connection to it
/// stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct DeviceDto {
    /// The id the track profile gives it.
    pub id: DeviceId,
    /// As the track profile names it.
    pub name: String,
    pub kind: ControllerKind,
    /// Whether it is the main device, whose clock times the race.
    pub main: bool,
    /// What its failure during a race does; without effect on the main
    /// device, whose failure always pauses the race.
    pub on_failure: OnFailure,
    pub state: DeviceState,
    /// Why it is not connected, if it failed.
    #[schema(required = true)]
    pub error: Option<ControllerError>,
    /// The system's own words about the failure, for finding the cause.
    #[schema(required = true)]
    pub detail: Option<String>,
    /// The serial port of a controller that has one.
    #[schema(required = true)]
    pub port: Option<String>,
    /// The box number of a USB box: the one the track profile names, or
    /// the one found once connected.
    #[schema(required = true)]
    pub box_number: Option<u8>,
    /// The network address of a device on the network: the one the track
    /// profile names, or the one found once connected.
    #[schema(required = true)]
    pub address: Option<String>,
    /// The uid of a device the track profile names by it.
    #[schema(required = true)]
    pub uid: Option<String>,
    /// How its clock is matched to the main device's.
    pub clock: DeviceClock,
    /// Whether it has timing inputs (start/finish, refuel, timing point or
    /// speed trap sensors), whose times depend on its clock.
    pub timing_inputs: bool,
    /// How closely its times are put on the main device's clock, in ms
    /// (plus or minus), once its clock is matched: its own error and the
    /// main device's added; `None` for the main device and for a device
    /// whose clock is not matched.
    #[schema(required = true)]
    pub accuracy_ms: Option<u32>,
    /// What an OSRP device held when the service connected to it, if it
    /// was not the configuration the track profile gives it: another
    /// program's, or SlotPilot's for another wiring. The service set up
    /// its own; the device may be wired for something else.
    #[schema(required = true)]
    pub found_config: Option<FoundConfig>,
    /// The start lights the track profile gives it, in its order, each
    /// with its type and the lamps wired; empty if it has none. A light
    /// shows only the start modes of its type, and green for race control
    /// and a Le Mans start, and only with the lamps they need wired.
    pub start_lights: Vec<DeviceStartLightDto>,
}

/// A configuration an OSRP device held that was not the one the track
/// profile gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FoundConfig {
    /// Not SlotPilot's: another program's.
    Foreign,
    /// SlotPilot's, but for another wiring, e.g. of another track profile
    /// or another service.
    OtherWiring,
}

/// How a device's clock is matched to the main device's, whose clock
/// times the race.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeviceClock {
    /// It is the main device.
    Main,
    /// Its times are put on the main device's clock.
    Synced,
    /// Its clock is being matched (a few seconds after it connects, or
    /// while it is not connected); its events count as of when they
    /// arrive until then.
    Syncing,
    /// Its clock cannot be matched, as it (or the main device) gives no
    /// clock samples: its events count as of when they arrive.
    Unsynced,
    /// It has none and reports no events: an LED start light.
    None,
}

/// How the connection to a device stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeviceState {
    Connecting,
    Connected,
    /// It failed and is tried again every few seconds.
    Failed,
    /// An administrator tests a connector, which may need the port; the
    /// service connects again when the test is over.
    Testing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ControllerError {
    /// The serial port cannot be opened, e.g. it does not exist or is busy.
    Port,
    /// No USB box with the wanted box number is plugged in.
    NotFound,
    /// Several USB boxes are plugged in and the track profile names none.
    SeveralBoxes,
    /// The service may not open the device, e.g. on Linux a serial port
    /// while its user is not in the port's group, or a USB box without a
    /// udev rule.
    Access,
    /// Reading or writing the port failed.
    Io,
    /// The controller does not answer.
    NoAnswer,
    /// The controller reports a board this service does not know.
    UnknownBoard,
    /// The wiring in the track profile does not fit the controller.
    Wiring,
    /// The connection broke.
    Lost,
    /// No TCP connection to the device could be made.
    Unreachable,
    /// No device with the uid asked for announces itself on the network.
    NotAnnounced,
    /// Another device answered than the one asked for.
    WrongDevice,
    /// Bluetooth is not available: no adapter, switched off, or the
    /// service may not use it.
    BluetoothUnavailable,
    /// The device refused the encrypted Bluetooth LE connection: it is not
    /// paired with this computer in the operating system, or its bond was
    /// cleared at the device.
    NotPaired,
    /// No device with the uid asked for answered over Bluetooth LE: out of
    /// range, switched off, or (while a run is under way, when the service
    /// does not scan) not where it was last.
    NotInRange,
    /// The OSRP device runs a firmware of an older OSRP: it has to be
    /// updated over USB first.
    OldFirmware,
    /// The service does not run on a Raspberry Pi, or its system shows no
    /// GPIO pins.
    GpioMissing,
    /// The service may not open the device file of the GPIO pins, e.g. its
    /// user is not in the group `gpio`.
    GpioAccess,
    /// Another program or a driver uses a GPIO pin of the wiring; the
    /// detail names it.
    GpioInUse,
}

/// Which start lights are on, as the start lights of `mode` show them.
/// `counting` says whether they count down; `red > 0` no longer does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = StartLights)]
pub struct StartLightsDto {
    /// The start mode shown: of the countdown, of the start it led to
    /// while green shows and false starts stay red, and during a pause
    /// the one the run was started with. `f1` while a controller with
    /// start lights of its own counts down, whose reds are shown.
    pub mode: StartModeDto,
    /// Whether the lights count down to a start or resume.
    pub counting: bool,
    /// The countdown steps reached, one tone each: the reds on (`f1`, 1
    /// to 5), the traffic light's step (1 to 3), the drag sportsman's
    /// amber lit (1 to 3), 1 once the drag pro's ambers are on. 0 while
    /// dark (a drag hold, a Le Mans start getting ready) and when not
    /// counting.
    pub step: u8,
    /// The red lamps on in the light of `mode`: `f1` 0 to 5 (above 0 only
    /// during a countdown); the traffic light's one during its
    /// countdown; the drag tree's one while a false start shows.
    pub red: u8,
    /// Green, for 3 s from the start.
    pub green: bool,
    /// A pause: every light shows its yellow (a drag tree its three
    /// ambers).
    pub yellow: bool,
    /// The ambers on during a countdown, bit `n` for the `n`th amber from
    /// the top: the traffic light's yellow is bit 0, the drag tree's
    /// three are bits 0 to 2.
    pub ambers: u8,
    /// The track lanes (from 0) whose false start shows red: during the
    /// countdown, until 3 s after the start it went ahead with, or 3 s
    /// after it was called off.
    pub false_starts: Vec<usize>,
}

/// How a start is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = StartMode)]
pub enum StartModeDto {
    /// Five reds one per second, a random hold, lights out.
    F1,
    /// Red, red and yellow twice, one second each, then green.
    TrafficLight,
    /// A random hold, the three ambers one after the other, then green.
    DragSportsman,
    /// A random hold, the three ambers together, then green.
    DragPro,
    /// Green at once, when race control starts.
    RaceControl,
    /// A random time to get ready, dark and without track power, then
    /// green.
    LeMans,
}

impl From<StartMode> for StartModeDto {
    fn from(mode: StartMode) -> Self {
        match mode {
            StartMode::F1 => StartModeDto::F1,
            StartMode::TrafficLight => StartModeDto::TrafficLight,
            StartMode::DragSportsman => StartModeDto::DragSportsman,
            StartMode::DragPro => StartModeDto::DragPro,
            StartMode::RaceControl => StartModeDto::RaceControl,
            StartMode::LeMans => StartModeDto::LeMans,
        }
    }
}

/// The type of a start light at the track, which decides the start
/// modes it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = LightType)]
pub enum LightTypeDto {
    /// Up to five reds, a yellow and a green: the five-light start.
    F1,
    /// A red, a yellow and a green: the traffic light start.
    TrafficLight,
    /// A red, three ambers and a green: both drag starts.
    DragTree,
}

impl From<LightType> for LightTypeDto {
    fn from(light_type: LightType) -> Self {
        match light_type {
            LightType::F1 => LightTypeDto::F1,
            LightType::TrafficLight => LightTypeDto::TrafficLight,
            LightType::DragTree => LightTypeDto::DragTree,
        }
    }
}

/// A lamp of a start light by its place: `red_1` to `red_5` (the one red
/// of a traffic light or a drag tree is `red_1`), `green`, `yellow` and a
/// drag tree's ambers `amber_1` to `amber_3`, from the top. The status
/// lists a light's wired lamps with it; the lamp test lights one alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = Lamp)]
pub enum LampDto {
    #[serde(rename = "red_1")]
    Red1,
    #[serde(rename = "red_2")]
    Red2,
    #[serde(rename = "red_3")]
    Red3,
    #[serde(rename = "red_4")]
    Red4,
    #[serde(rename = "red_5")]
    Red5,
    Green,
    Yellow,
    #[serde(rename = "amber_1")]
    Amber1,
    #[serde(rename = "amber_2")]
    Amber2,
    #[serde(rename = "amber_3")]
    Amber3,
}

impl LampDto {
    /// The reds in the order they come on.
    pub const REDS: [LampDto; 5] = [
        LampDto::Red1,
        LampDto::Red2,
        LampDto::Red3,
        LampDto::Red4,
        LampDto::Red5,
    ];
    /// A drag tree's ambers, from the top.
    pub const AMBERS: [LampDto; 3] = [LampDto::Amber1, LampDto::Amber2, LampDto::Amber3];
}

/// A start light the track profile gives a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = DeviceStartLight)]
pub struct DeviceStartLightDto {
    /// Its type, which decides the start modes it may show.
    #[serde(rename = "type")]
    pub light_type: LightTypeDto,
    /// The lamps it has wired (outputs, or LEDs with cells), in the order
    /// `red_1` to `red_5`, `green`, `yellow`, `amber_1` to `amber_3`; a
    /// lamp of its type that is missing is not wired, so it cannot show
    /// what needs it.
    pub lamps: Vec<LampDto>,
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

/// A race with more drivers than lanes, driven in heats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Meeting)]
pub struct MeetingDto {
    pub format: MeetingFormatFile,
    pub order: StartOrder,
    /// Whether a qualifying result exists to take the start order from.
    pub qualifying_result: bool,
    /// Who drives: in setup in start order, during the race in the order
    /// it was started with.
    pub entrants: Vec<EntrantDto>,
    /// The heats planned so far, in driving order; in setup, the plan for
    /// the current start order. The final is added once the heats are
    /// over.
    pub heats: Vec<HeatDto>,
    /// The heat under way, or the next to start; `None` in setup and once
    /// the race is over.
    #[schema(required = true)]
    pub current_heat: Option<usize>,
    /// The heat `track.lanes` and `standings` show, which penalties and
    /// corrections go to that name no heat: the one under way; between
    /// heats and once the race is over the last one driven. From the
    /// moment the start lights count down to the next heat it is that one,
    /// also if they were called off or the heat was discarded; it takes no
    /// penalties or corrections until it starts. `None` in setup, where
    /// the lanes show the first heat.
    #[schema(required = true)]
    pub shown_heat: Option<usize>,
    /// The result so far, best first. Finalists come first, by the final.
    pub standings: Vec<MeetingStandingDto>,
    /// The figures of each round alone, best first: the heats, and the
    /// final once it is planned.
    pub rounds: Vec<RoundStandingsDto>,
    /// In a tournament bracket, the bracket as it stands (in setup as it
    /// would begin); missing in any other format.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub bracket: Option<BracketDto>,
}

/// A tournament bracket as it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Bracket)]
pub struct BracketDto {
    /// How many rounds it has, the final's included.
    pub rounds: usize,
    /// Every duel, round by round from the top of the bracket, the match
    /// for third place last.
    pub duels: Vec<DuelDto>,
    /// The track lane (counting from 0) the bracket leaves unused, with an
    /// odd number of lanes: the last. Without power while the bracket is
    /// under way, if it has a relay of its own.
    #[schema(required = true)]
    pub unused_lane: Option<usize>,
    /// Whether the unused lane is switched off while the bracket is under
    /// way: it has a relay of its own.
    pub unused_lane_off: bool,
}

/// A duel of a tournament bracket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = BracketDuel)]
pub struct DuelDto {
    /// Counting from 0; the last round is the final's.
    pub round: usize,
    /// The match for third place.
    pub third_place: bool,
    /// Both sides; the first begins its first run on the first lane of
    /// the duel's pair.
    pub sides: Vec<DuelSideDto>,
    /// The heats (indices into `heats`) of its two runs, once planned;
    /// empty for a duel won without a race.
    pub heats: Vec<usize>,
    /// Which of `sides` won, once decided.
    #[schema(required = true)]
    pub winner: Option<usize>,
}

/// Who is on one side of a duel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = BracketDuelSide)]
pub enum DuelSideDto {
    /// A driver (or team), by the driver's id as in `entrants`, with the
    /// figures of the duel's runs so far.
    Entrant {
        driver: i64,
        /// Counting from 1.
        seed: usize,
        /// Laps of both runs added up, but a run disqualified in.
        laps: usize,
        /// The race clocks of the last laps of both runs added up, in ms.
        time_ms: u64,
        /// Disqualified in a run, which loses the duel.
        disqualified: bool,
    },
    /// Nobody: a bye.
    Bye,
    /// Not known until a duel before it is decided.
    Open,
}

/// A driver with their car.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = Entrant)]
pub struct EntrantDto {
    /// The driver, or the one of a team who starts each heat; entrants go
    /// by this driver's id.
    pub driver: DriverRef,
    #[schema(required = true)]
    pub car: Option<CarRef>,
    /// The team, if a team enters.
    #[schema(required = true)]
    pub team: Option<TeamRef>,
    /// Every driver of a team, the starter first; empty for one driver.
    pub drivers: Vec<DriverRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = Round)]
pub enum RoundDto {
    Heats,
    Final,
    /// A heat of a duel of a tournament bracket.
    Bracket,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Heat)]
pub struct HeatDto {
    pub round: RoundDto,
    /// Who drives on which lane; lanes left empty have no seat.
    pub seats: Vec<SeatDto>,
    /// Whether the heat has been driven.
    pub driven: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Seat)]
pub struct SeatDto {
    pub lane: usize,
    /// The driver's id, as in `entrants`.
    pub driver: i64,
    /// Between heats, for the next heat: the tank the driver will start it
    /// with, if the race profile has drivers take their fuel from heat to
    /// heat; else `None`.
    #[schema(required = true)]
    pub fuel: Option<FuelDto>,
    /// The same for the tires, if the race profile has drivers take them
    /// from heat to heat; missing otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub tires: Option<TiresDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = MeetingStanding)]
pub struct MeetingStandingDto {
    pub driver: i64,
    /// Completed laps, added up over the heats.
    pub laps: usize,
    /// When the last lap of each heat was completed, added up, in ms.
    pub time_ms: u64,
    #[schema(required = true)]
    pub best_lap_ms: Option<u64>,
    /// Whether the driver drives or drove the final.
    pub finalist: bool,
    /// How many heats the driver has driven.
    pub heats: usize,
    /// How evenly the driver laps over the heats counted; only in a
    /// consistency race, which places by it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub consistency: Option<ConsistencyDto>,
    /// In a tournament bracket, the place, shared by everyone out in the
    /// same round; missing in any other format.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub place: Option<PlaceDto>,
}

/// A place from `from` to `to` (both counting from 1 and included), shared
/// when they differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = SharedPlace)]
pub struct PlaceDto {
    pub from: usize,
    pub to: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = RoundStandings)]
pub struct RoundStandingsDto {
    pub round: RoundDto,
    pub standings: Vec<MeetingStandingDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Track)]
pub struct TrackDto {
    pub id: String,
    pub name: String,
    /// Where the track's logo is served, with a version so browsers reload
    /// a new one; `None` without a logo.
    #[schema(required = true)]
    pub logo: Option<String>,
    pub lanes: Vec<LaneDto>,
    /// Whether the controller can switch the track power, as it says
    /// (`Features`), so it is worth showing; the simulator can.
    pub power_relays: bool,
    /// Whether the controller has chaos buttons, as it says; the simulator
    /// has.
    pub chaos_buttons: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Lane)]
pub struct LaneDto {
    /// `None`: the UI shows the lane number in its language.
    #[schema(required = true)]
    pub name: Option<String>,
    /// `#rrggbb`.
    pub color: String,
    /// Who drives on this lane, if race control has assigned someone; with
    /// a team, the driver at the controller.
    #[schema(required = true)]
    pub driver: Option<DriverRef>,
    #[schema(required = true)]
    pub car: Option<CarRef>,
    /// The team on this lane, if a team drives.
    #[schema(required = true)]
    pub team: Option<TeamRef>,
    /// Every driver of the team, in the order offered; empty for a single
    /// driver.
    pub drivers: Vec<DriverRef>,
    /// Where the car refuels in a race with fuel.
    pub refuel: RefuelDto,
    /// The length of one lap on this lane in centimetres, if the track
    /// profile gives it.
    #[schema(required = true)]
    pub length_cm: Option<u32>,
    /// The scale of the car on this lane as the denominator of 1:n, for
    /// speeds scaled up: the race profile's, else the car's own, if any.
    #[schema(required = true)]
    pub scale: Option<u32>,
    /// In a pursuit race under way, the running time left until the lane
    /// gets its own green, in ms; it stands still in a pause. Missing once
    /// the lane is green, for a lane that starts with the first green and
    /// in any other run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub green_in_ms: Option<u32>,
}

/// Where the car of a lane refuels, from the track profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = Refuel)]
pub enum RefuelDto {
    /// Standing over the start/finish sensor.
    StartFinish,
    /// Standing over a refuel sensor of its own.
    Sensor,
    /// In a refuel zone, between its entry and exit sensor.
    Zone,
    /// The lane does not refuel.
    None,
}

/// A driver as race views show them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(from = "JournaledDriver")]
pub struct DriverRef {
    pub id: i64,
    /// The name on one line: "First Last".
    pub name: String,
    pub first_name: String,
    #[schema(required = true)]
    pub last_name: Option<String>,
    /// Three characters, for narrow views.
    pub short_name: String,
    /// What announcements call the driver; `None`: the first name. They
    /// never say the last name.
    #[schema(required = true)]
    pub spoken_name: Option<String>,
    /// Where the photo is served, with a version so browsers reload a new
    /// one; `None` without a photo.
    #[schema(required = true)]
    pub photo: Option<String>,
    /// Where the winner melody is served, versioned as the photo; `None`
    /// without one.
    #[schema(required = true)]
    pub melody: Option<String>,
}

impl DriverRef {
    /// A driver of whom only the name on one line is known, without a
    /// photo; the name is split as [`DriverName::split`] does.
    pub fn named(id: i64, name: &str, short_name: &str) -> Self {
        let name = DriverName::split(name);
        DriverRef {
            id,
            name: name.full(),
            first_name: name.first,
            last_name: name.last,
            short_name: short_name.to_owned(),
            spoken_name: None,
            photo: None,
            melody: None,
        }
    }

    /// What announcements call the driver.
    pub fn spoken(&self) -> &str {
        self.spoken_name.as_deref().unwrap_or(&self.first_name)
    }
}

/// A driver as the journal holds them. Journals of earlier versions have
/// only `name`, which is split.
#[derive(Deserialize)]
struct JournaledDriver {
    id: i64,
    name: String,
    #[serde(default)]
    first_name: Option<String>,
    #[serde(default)]
    last_name: Option<String>,
    short_name: String,
    spoken_name: Option<String>,
    photo: Option<String>,
    #[serde(default)]
    melody: Option<String>,
}

impl From<JournaledDriver> for DriverRef {
    fn from(driver: JournaledDriver) -> Self {
        let name = match &driver.first_name {
            Some(first) => DriverName::new(first, driver.last_name.as_deref()),
            None => DriverName::split(&driver.name),
        };
        DriverRef {
            id: driver.id,
            name: name.full(),
            first_name: name.first,
            last_name: name.last,
            short_name: driver.short_name,
            spoken_name: driver.spoken_name,
            photo: driver.photo,
            melody: driver.melody,
        }
    }
}

/// A car as race views show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct CarRef {
    pub id: i64,
    pub name: String,
    /// The car's own scale as the denominator of 1:n, if it has one.
    #[serde(default)]
    #[schema(required = true)]
    pub scale: Option<u32>,
    /// Where the car's image is served, with a version so browsers reload
    /// a new one; `None` without an image.
    #[serde(default)]
    #[schema(required = true)]
    pub photo: Option<String>,
}

/// The driver and car assigned to a lane. With a team, `driver` is the
/// one at the controller (in setup, the one who starts).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneEntry {
    pub driver: Option<DriverRef>,
    pub car: Option<CarRef>,
    /// The team on the lane, saved or put together for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<TeamRef>,
    /// Every driver of the team, in the order offered; empty for a single
    /// driver.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drivers: Vec<DriverRef>,
}

/// A team as race views show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct TeamRef {
    /// The saved team; `None` for drivers put together for the lane only.
    #[schema(required = true)]
    pub id: Option<i64>,
    pub name: String,
    /// Three characters, for narrow views.
    pub short_name: String,
    /// How announcements say the name; `None`: as written.
    #[schema(required = true)]
    pub spoken_name: Option<String>,
    /// Where a saved team's winner melody is served, versioned as a
    /// driver's photo; `None` without one, and always for drivers put
    /// together for the lane only.
    #[serde(default)]
    #[schema(required = true)]
    pub melody: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ProfileRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ProfileLists {
    pub tracks: Vec<ProfileRef>,
    pub races: Vec<ProfileRef>,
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
    pub run: Vec<usize>,
}

/// An event in a race worth announcing. `lane` counts from 0; times are
/// milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = Announcement)]
pub enum AnnouncementDto {
    /// A car passed start/finish while the start lights were red;
    /// `aborted`: the countdown stopped, else the start goes ahead.
    FalseStart {
        lane: usize,
        aborted: bool,
    },
    RaceStarted,
    RaceRestarted,
    /// A Le Mans start counts down: the drivers go to their start
    /// positions, away from their controllers, until the green.
    ToStartPositions,
    /// A chaos button paused the race: the one of `lane`, or one without
    /// a lane (`None`), e.g. a marshal's.
    ChaosCalled {
        #[schema(required = true)]
        lane: Option<usize>,
    },
    /// The connection to the track controller broke, which paused the
    /// race.
    ConnectionLost,
    RacePaused,
    RaceResumed,
    RaceDiscarded,
    TimeUp,
    RaceOver {
        #[schema(required = true)]
        winner: Option<usize>,
    },
    /// A heat of a race in heats is over; `heat` counts from 1.
    HeatOver {
        heat: usize,
    },
    /// A heat was dropped without a result and is driven again.
    HeatDiscarded {
        heat: usize,
    },
    /// A race in heats is over; `winner` leads the overall standings.
    MeetingOver {
        #[schema(required = true)]
        winner: Option<DriverRef>,
    },
    LapCompleted {
        lane: usize,
        lap: usize,
        time_ms: u64,
    },
    PersonalBest {
        lane: usize,
        time_ms: u64,
    },
    FastestLap {
        lane: usize,
        time_ms: u64,
    },
    /// The fastest lap ever driven on the track profile, of all saved
    /// runs, beaten by the driver of `lane`.
    TrackRecord {
        lane: usize,
        time_ms: u64,
    },
    /// The driver of `lane` went faster through their speed trap than
    /// anyone before in the run (in the heat), at `speed_mm_s` (the
    /// model's own speed). The first speed only sets the mark.
    TopSpeed {
        lane: usize,
        speed_mm_s: u32,
        /// The scale of the car (the race profile's, else the car's), to
        /// scale the speed up; `None` if unknown.
        #[schema(required = true)]
        scale: Option<u32>,
    },
    /// The car of `lane` made a pit stop: it stood `stood_ms` at its
    /// refuel point.
    PitStop {
        lane: usize,
        stood_ms: u64,
    },
    /// The team car of `lane` went to `driver`, by race control or as
    /// planned.
    DriverChange {
        lane: usize,
        driver: DriverRef,
    },
    /// The planned change of the team car of `lane` to `driver` is due;
    /// it is made at the car's next pit stop.
    DriverChangeDue {
        lane: usize,
        team: TeamRef,
        driver: DriverRef,
    },
    /// The team on `lane` broke `rule` (of the driver `driver`, if about
    /// one); race control decides.
    DriverChangeRule {
        lane: usize,
        rule: ChangeRuleDto,
        #[schema(required = true)]
        driver: Option<DriverRef>,
    },
    /// The plan hands the team car of `lane` to `driver` in `in_s`
    /// seconds.
    DriverChangeSoon {
        lane: usize,
        team: TeamRef,
        driver: DriverRef,
        in_s: u64,
    },
    LeadChange {
        lane: usize,
    },
    FinalLap {
        lane: usize,
    },
    Finished {
        lane: usize,
        position: usize,
    },
    /// The tank of `lane` dropped to `percent`, one of the race profile's
    /// reminder levels.
    FuelLow {
        lane: usize,
        percent: u8,
    },
    FuelEmpty {
        lane: usize,
    },
    /// The tires of `lane` wore down to `percent`, one of the race
    /// profile's reminder levels.
    TiresLow {
        lane: usize,
        percent: u8,
    },
    /// The tires of `lane` wore below the race profile's worn level.
    TiresWorn {
        lane: usize,
    },
    /// The car of `lane` got new tires: rain tires (`rain`) or slicks.
    TiresChanged {
        lane: usize,
        rain: bool,
    },
    /// Rain begins in `in_ms`.
    RainComing {
        in_ms: u64,
    },
    /// Rain ends in `in_ms`.
    RainEnding {
        in_ms: u64,
    },
    /// Rain began.
    RainStarted,
    /// Rain ended.
    RainStopped,
    /// In a knock-out race the section ends soon, and the driver of
    /// `lane` is last.
    KnockoutWarning {
        lane: usize,
    },
    /// In a knock-out race the driver of `lane` is out: their lane loses
    /// power.
    KnockedOut {
        lane: usize,
    },
    /// The driver of `lane` got `penalty`.
    Penalty {
        lane: usize,
        penalty: PenaltyDto,
    },
    /// The driver of `lane` served a stop-and-go.
    StopAndGoServed {
        lane: usize,
    },
    /// In a qualifying one at a time, the run of the driver of `lane` is
    /// over; they stand in this position (from 1) for now.
    QualifyingRunOver {
        lane: usize,
        position: usize,
    },
    /// The best start of a start through a start mode: the driver of
    /// `lane` reacted fastest, in `reaction_ms` from the green to their
    /// first pass at start/finish or a timing point. Once per start, as
    /// soon as every driver taking part reacted, at the latest 10 s after
    /// the (last) green; of drivers on exactly the same time, the one on
    /// the first track lane. In qualifying `lane` is the lane whose driver
    /// it is.
    BestStart {
        lane: usize,
        reaction_ms: u32,
    },
    /// In a pursuit race, `lane` got its own green, after its start gap:
    /// its track power comes on and its passes count. Not for the lanes
    /// that start with the first green.
    LaneGo {
        lane: usize,
    },
}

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
    /// In practice and qualifying: the sector times of the best lap
    /// (`best_lap_ms`) in ms, by sector (sector 1 first, the last ending
    /// at start/finish), `null` for a sector not timed. Missing when it
    /// timed none, and in other runs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub best_sectors_ms: Vec<Option<u64>>,
    /// In practice and qualifying, once a run has begun: the driver's lap
    /// under way as timed, for the race views' ghost. Missing otherwise.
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

/// A driver's lap under way, timed from its pass at start/finish, for the
/// race views' ghost, which drives a reference lap against it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = LapClock)]
pub struct LapClockDto {
    /// How long the lap under way has run at this snapshot, in ms; `null`
    /// when none is timed: before the first pass at start/finish, while
    /// the run does not run (a pause), and after a pause or a start until
    /// the next pass.
    #[schema(required = true)]
    pub running_ms: Option<u64>,
    /// By timing point of the lane (point 1 first): the time from the
    /// lap's start to the car's pass there, in ms; `null` for a point not
    /// passed (yet). Empty when no lap is timed or the lane has no timing
    /// points.
    pub splits_ms: Vec<Option<u64>>,
    /// The driver's last counted lap (`last_lap_ms`) was timed whole: from
    /// a pass at start/finish to the next, without a pause or a start
    /// between; only then does it compare with the ghost.
    pub last_whole: bool,
}

fn is_false(value: &bool) -> bool {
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

/// A tank as the race views show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Fuel)]
pub struct FuelDto {
    /// Percent of a full tank, rounded up: 0 only when empty.
    pub percent: u8,
    /// Fuel is flowing in right now.
    pub refuelling: bool,
    /// At or below the race profile's low level, but not empty.
    pub low: bool,
    pub empty: bool,
    /// How many more laps count with this fuel, the lap that empties the
    /// tank included; by driving style an estimate from the last laps.
    pub laps_left: u32,
    /// The race profile's low level, in whole percent.
    pub low_level: u8,
    /// By driving style, once a lap was driven; missing otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub consumption: Option<ConsumptionDto>,
}

/// Fuel or tire wear by driving style: what the last lap used and how
/// long it lasts at the pace of the last laps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Consumption)]
pub struct ConsumptionDto {
    /// What the last lap used, in tenths of a percent of a full tank (of
    /// new tires).
    pub last_lap_permille: u32,
    /// The last lap against the normal amount.
    pub thirst: ThirstDto,
    /// About how many more laps the fuel lasts (the lap that empties the
    /// tank included), or the tires are driven on before they are worn,
    /// at the average of the last laps without a pit stop or a pause.
    pub laps_left: u32,
}

/// A lap against the normal amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = Thirst)]
pub enum ThirstDto {
    /// Less than the normal amount.
    Economical,
    Normal,
    /// More than the normal amount.
    Thirsty,
}

/// Tires as the race views show them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Tires)]
pub struct TiresDto {
    /// Percent of new tires, rounded up: 0 only when worn down entirely.
    pub percent: u8,
    /// Rain tires; else slicks.
    pub rain: bool,
    /// Below the race profile's worn level.
    pub worn: bool,
    /// The car stands for a change: how long so far, in ms, until the
    /// tires are changed; `null` otherwise.
    #[schema(required = true)]
    pub changing_ms: Option<u64>,
    /// How often the tires were changed in the run (the heat).
    pub changes: u32,
    /// By driving style, once a lap was driven; missing otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub consumption: Option<ConsumptionDto>,
}

/// The race profile's tire rules, as the race views need them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TireRules)]
pub struct TireRulesDto {
    /// The levels (percent) at which drivers are reminded to change tires.
    pub reminders: Vec<u8>,
    /// Below this level (whole percent) tires are worn.
    pub worn_level: u8,
    /// How long a car stands at its refuel point to change tires, in ms.
    pub change_ms: u64,
}

/// The weather of the run (the heat) under way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Weather)]
pub struct WeatherDto {
    /// It rains.
    pub rain: bool,
    /// A change coming: rain or dry weather, and in how long; `null`
    /// while nothing is coming.
    #[schema(required = true)]
    pub coming: Option<WeatherComingDto>,
}

/// A change of weather coming.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = WeatherComing)]
pub struct WeatherComingDto {
    /// Rain comes; else dry weather.
    pub rain: bool,
    /// In how long on the race clock, in ms.
    pub in_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = Gap)]
pub enum GapDto {
    Laps { laps: usize },
    Time { ms: u64 },
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use slotpilot_store::{GroupSeedingFile, LaneRotationFile};

    use super::*;

    /// Fails unless `value` is a message of the service as the
    /// specification describes it.
    fn assert_message(value: &serde_json::Value) {
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/ServerMessage"}),
            value,
        );
    }

    #[test]
    fn the_messages_are_components_of_the_specification() {
        let spec = crate::openapi::specification();
        let schemas = &spec["components"]["schemas"];
        for name in [
            "ServerMessage",
            "Snapshot",
            "Announcement",
            "WsErrorCode",
            "Track",
            "Lane",
            "Standing",
            "Meeting",
            "Podium",
            "Speech",
            "Recovery",
            "PenaltyRules",
            "ProfileLists",
            "DeviceDto",
            "MiniRace",
            "Status",
        ] {
            assert!(schemas[name].is_object(), "{name} is no component");
        }
        let kinds: Vec<&str> = schemas["ServerMessage"]["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .map(|variant| {
                let tagged = variant["allOf"]
                    .as_array()
                    .map_or(variant, |parts| parts.last().unwrap());
                tagged["properties"]["type"]["enum"][0].as_str().unwrap()
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "snapshot",
                "status",
                "announcements",
                "replay",
                "probe",
                "heartbeat",
                "error"
            ]
        );
    }

    #[test]
    fn reads_commands() {
        let message: ClientMessage = serde_json::from_value(json!({"type": "pause"})).unwrap();
        assert_eq!(message, ClientMessage::Pause);
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "sim_pass", "lane": 1})).unwrap();
        assert_eq!(message, ClientMessage::SimPass { lane: 1 });
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "sim_refuel_enter", "lane": 0})).unwrap();
        assert_eq!(message, ClientMessage::SimRefuelEnter { lane: 0 });
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "sim_refuel_exit", "lane": 0})).unwrap();
        assert_eq!(message, ClientMessage::SimRefuelExit { lane: 0 });
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "sim_sector", "lane": 1})).unwrap();
        assert_eq!(message, ClientMessage::SimSector { lane: 1 });
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "select_race", "id": "laps-10"})).unwrap();
        assert_eq!(
            message,
            ClientMessage::SelectRace {
                id: "laps-10".into()
            }
        );
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "reload_profiles"})).unwrap();
        assert_eq!(message, ClientMessage::ReloadProfiles);
        let message: ClientMessage = serde_json::from_value(
            json!({"type": "assign_lane", "lane": 1, "driver": 7, "car": null}),
        )
        .unwrap();
        assert_eq!(
            message,
            ClientMessage::AssignLane {
                lane: 1,
                driver: Some(7),
                car: None,
                team: None,
                co_drivers: Vec::new(),
            }
        );
    }

    #[test]
    fn reads_penalty_commands() {
        let message: ClientMessage = serde_json::from_value(json!({
            "type": "give_penalty",
            "lane": 1,
            "penalty": {"kind": "time", "time_ms": 5000},
            "name": "Pushing",
        }))
        .unwrap();
        assert_eq!(
            message,
            ClientMessage::GivePenalty {
                lane: 1,
                heat: None,
                penalty: PenaltyDto::Time { time_ms: 5_000 },
                name: Some("Pushing".into()),
            }
        );
        let message: ClientMessage = serde_json::from_value(json!({
            "type": "give_penalty",
            "lane": 0,
            "heat": 2,
            "penalty": {"kind": "stop_and_go"},
        }))
        .unwrap();
        assert_eq!(
            message,
            ClientMessage::GivePenalty {
                lane: 0,
                heat: Some(2),
                penalty: PenaltyDto::StopAndGo,
                name: None,
            }
        );
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "revoke_penalty", "id": 3})).unwrap();
        assert_eq!(message, ClientMessage::RevokePenalty { heat: None, id: 3 });
    }

    #[test]
    fn a_car_of_an_older_journal_has_no_image() {
        let car: CarRef = serde_json::from_value(json!({"id": 3, "name": "GT3"})).unwrap();
        assert_eq!((car.scale, car.photo), (None, None));
    }

    #[test]
    fn rejects_unknown_commands() {
        let message = serde_json::from_value::<ClientMessage>(json!({"type": "fly"}));
        assert!(message.is_err());
    }

    #[test]
    fn writes_snapshots() {
        let snapshot = Snapshot {
            tires: None,
            weather: None,
            knockout: Some(KnockoutDto {
                every: Mode::Laps { laps: 5 },
                section: 2,
                remaining: 3,
                laps_left: Some(1),
                in_ms: None,
            }),
            kind: SessionKind::Race,
            state: RaceStatus::Running,
            track: TrackDto {
                id: "home".into(),
                name: "Home".into(),
                logo: Some("/api/tracks/home/logo?v=1".into()),
                lanes: vec![
                    LaneDto {
                        name: Some("Left".into()),
                        color: "#3b82f6".into(),
                        driver: Some(DriverRef {
                            spoken_name: Some("Anna".into()),
                            ..DriverRef::named(7, "Anna Berg", "ANN")
                        }),
                        car: Some(CarRef {
                            id: 3,
                            name: "GT3".into(),
                            scale: Some(24),
                            photo: Some("/api/cars/3/photo?v=1".into()),
                        }),
                        refuel: RefuelDto::StartFinish,
                        length_cm: Some(1235),
                        scale: Some(32),
                        team: Some(TeamRef {
                            id: Some(4),
                            name: "Racers".into(),
                            short_name: "RAC".into(),
                            spoken_name: None,
                            melody: Some("/api/teams/4/melody?v=1".into()),
                        }),
                        drivers: vec![DriverRef::named(8, "Bea", "BEA")],
                        green_in_ms: None,
                    },
                    LaneDto {
                        name: None,
                        color: "#ef4444".into(),
                        driver: None,
                        car: None,
                        refuel: RefuelDto::Zone,
                        length_cm: None,
                        scale: None,
                        team: None,
                        drivers: Vec::new(),
                        green_in_ms: Some(2_500),
                    },
                ],
                power_relays: true,
                chaos_buttons: false,
            },
            race_profile: ProfileRef {
                id: "laps-10".into(),
                name: "10 laps".into(),
            },
            mode: Mode::Laps { laps: 10 },
            fuel: true,
            fuel_reminders: vec![20, 10],
            elapsed_ms: 8_100,
            standings: vec![
                StandingDto {
                    tires: None,
                    lane: 0,
                    laps: 2,
                    last_lap_ms: Some(4_100),
                    best_lap_ms: Some(4_000),
                    finished: false,
                    gap: None,
                    fuel: Some(FuelDto {
                        percent: 64,
                        refuelling: true,
                        low: false,
                        empty: false,
                        laps_left: 7,
                        low_level: 20,
                        consumption: None,
                    }),
                    penalty_ms: 0,
                    recent_laps_ms: vec![4_000, 4_100],
                    timed_laps: 2,
                    previous_best_lap_ms: Some(4_000),
                    disqualified: false,
                    laps_deducted: 0,
                    stop_and_go: None,
                    pit_stops: 0,
                    pit_stops_open: None,
                    next_change: None,
                    consistency: None,
                    knocked_out: None,
                    in_danger: false,
                    best_sectors_ms: vec![Some(1_500), None, Some(1_200)],
                    lap_clock: Some(LapClockDto {
                        running_ms: Some(2_300),
                        splits_ms: vec![Some(1_400), None],
                        last_whole: true,
                    }),
                    reaction_ms: Some(312),
                    best_reaction: true,
                    reaction_at_ms: Some(312),
                },
                StandingDto {
                    tires: None,
                    lane: 1,
                    laps: 1,
                    last_lap_ms: Some(4_500),
                    best_lap_ms: Some(4_500),
                    finished: false,
                    gap: Some(GapDto::Laps { laps: 1 }),
                    fuel: None,
                    penalty_ms: 2_000,
                    recent_laps_ms: vec![4_500],
                    timed_laps: 2,
                    previous_best_lap_ms: None,
                    disqualified: false,
                    laps_deducted: 1,
                    stop_and_go: Some(StopAndGoDto {
                        laps_left: 2,
                        stand_ms: Some(1_500),
                    }),
                    pit_stops: 2,
                    pit_stops_open: Some(1),
                    next_change: Some(NextChangeDto {
                        driver: DriverRef::named(4, "Bea", "BEA"),
                        in_ms: 42_000,
                    }),
                    consistency: Some(ConsistencyDto {
                        spread_ms: Some(2_085),
                        laps: 3,
                        rated: false,
                        last_off_mean_ms: Some(-40),
                    }),
                    knocked_out: Some(KnockedOutDto {
                        lap: 1,
                        at_ms: 5_000,
                    }),
                    in_danger: true,
                    best_sectors_ms: Vec::new(),
                    lap_clock: None,
                    reaction_ms: Some(480),
                    best_reaction: false,
                    reaction_at_ms: None,
                },
            ],
            practice: PracticeDto {
                ranking: RankingDto::BestLap,
                time_limit_ms: None,
            },
            qualifying: QualifyingDto {
                length: Mode::Time {
                    duration_ms: 120_000,
                },
                lane: Some(0),
                run: vec![1],
            },
            meeting: None,
            start_lights: Some(StartLightsDto {
                mode: StartModeDto::F1,
                counting: true,
                step: 3,
                red: 3,
                green: false,
                yellow: false,
                ambers: 0,
                false_starts: vec![1],
            }),
            track_power: false,
            power_cut: vec![1],
            pursuit_without_qualifying: true,
            pursuit_preview: vec![PursuitGapDto {
                lane: 0,
                gap_ms: 2_500,
                best_ms: None,
            }],
            penalties: vec![
                PenaltyEntryDto {
                    id: 0,
                    heat: None,
                    lane: 1,
                    penalty: PenaltyDto::Laps { laps: 1 },
                    status: ResultPenaltyStatus::Active,
                    lap: 1,
                    name: Some("Cutting".into()),
                    source: PenaltySource::RaceControl,
                },
                PenaltyEntryDto {
                    id: 1,
                    heat: None,
                    lane: 1,
                    penalty: PenaltyDto::StopAndGo,
                    status: ResultPenaltyStatus::Pending,
                    lap: 1,
                    name: None,
                    source: PenaltySource::Chaos,
                },
            ],
            chaos_switches: vec![Some(1), None],
            sensor_bounce: vec![0],
            corrections: vec![CorrectionEntryDto {
                id: 0,
                heat: None,
                lane: 1,
                correction: CorrectionDto::SetLapTime {
                    lap: 2,
                    time_ms: 4_250,
                },
                revoked: false,
            }],
            podium: Some(PodiumDto {
                ranking: PodiumRanking::Race,
                entries: vec![PodiumEntryDto {
                    position: 1,
                    lane: Some(1),
                    driver: None,
                    team: Some("Racers".into()),
                    melody: Some("/api/teams/4/melody?v=1".into()),
                    car: None,
                    laps: 40,
                    time_ms: Some(245_312),
                    best_lap_ms: Some(5_874),
                    disqualified: false,
                }],
                track_record: Some(RecordBeatenDto {
                    lane: Some(1),
                    driver: None,
                    time_ms: 5_874,
                    previous_ms: 5_902,
                }),
                series: None,
            }),
            heat_podium: Some(PodiumDto {
                ranking: PodiumRanking::Race,
                entries: Vec::new(),
                track_record: None,
                series: None,
            }),
            series_choice: None,
            next_run_name: None,
            evening: None,
        };
        let value = serde_json::to_value(ServerMessage::Snapshot(Box::new(snapshot))).unwrap();
        assert_message(&value);
        assert_eq!(
            value,
            json!({
                "type": "snapshot",
                "kind": "race",
                "state": "running",
                "track": {"id": "home", "name": "Home", "logo": "/api/tracks/home/logo?v=1", "lanes": [
                    {"name": "Left", "color": "#3b82f6",
                     "driver": {"id": 7, "name": "Anna Berg", "first_name": "Anna",
                                "last_name": "Berg", "short_name": "ANN",
                                "spoken_name": "Anna", "photo": null,
                                 "melody": null},
                     "car": {"id": 3, "name": "GT3", "scale": 24, "photo": "/api/cars/3/photo?v=1"},
                     "refuel": "start_finish", "length_cm": 1235, "scale": 32,
                     "team": {"id": 4, "name": "Racers", "short_name": "RAC",
                              "spoken_name": null, "melody": "/api/teams/4/melody?v=1"},
                     "drivers": [{"id": 8, "name": "Bea", "first_name": "Bea", "last_name": null, "short_name": "BEA",
                                  "spoken_name": null, "photo": null, "melody": null}]},
                    {"name": null, "color": "#ef4444", "driver": null, "car": null,
                     "refuel": "zone", "length_cm": null, "scale": null,
                     "team": null, "drivers": [], "green_in_ms": 2500},
                ], "power_relays": true, "chaos_buttons": false},
                "race_profile": {"id": "laps-10", "name": "10 laps"},
                "mode": {"kind": "laps", "laps": 10},
                "fuel": true,
                "fuel_reminders": [20, 10],
                "knockout": {"every": {"kind": "laps", "laps": 5}, "section": 2,
                             "remaining": 3, "laps_left": 1, "in_ms": null},
                "elapsed_ms": 8100,
                "standings": [
                    {"lane": 0, "laps": 2, "last_lap_ms": 4100, "best_lap_ms": 4000,
                     "finished": false, "gap": null,
                     "fuel": {"percent": 64, "refuelling": true, "low": false, "empty": false,
                              "laps_left": 7, "low_level": 20},
                     "penalty_ms": 0, "recent_laps_ms": [4000, 4100], "timed_laps": 2,
                     "previous_best_lap_ms": 4000, "laps_deducted": 0, "disqualified": false,
                     "stop_and_go": null, "pit_stops": 0, "pit_stops_open": null,
                     "next_change": null, "best_sectors_ms": [1500, null, 1200],
                     "lap_clock": {"running_ms": 2300, "splits_ms": [1400, null],
                                   "last_whole": true},
                     "reaction_ms": 312, "best_reaction": true, "reaction_at_ms": 312},
                    {"lane": 1, "laps": 1, "last_lap_ms": 4500, "best_lap_ms": 4500,
                     "finished": false, "gap": {"kind": "laps", "laps": 1},
                     "fuel": null, "penalty_ms": 2000, "recent_laps_ms": [4500], "timed_laps": 2,
                     "previous_best_lap_ms": null, "laps_deducted": 1, "disqualified": false,
                     "stop_and_go": {"laps_left": 2, "stand_ms": 1500},
                     "pit_stops": 2, "pit_stops_open": 1,
                     "next_change": {"driver": {"id": 4, "name": "Bea", "first_name": "Bea",
                                                "last_name": null, "short_name": "BEA",
                                                "spoken_name": null, "photo": null,
                                                 "melody": null},
                                     "in_ms": 42000},
                     "consistency": {"spread_ms": 2085, "laps": 3, "rated": false,
                                     "last_off_mean_ms": -40},
                     "knocked_out": {"lap": 1, "at_ms": 5000}, "in_danger": true,
                     "reaction_ms": 480},
                ],
                "practice": {"ranking": "best_lap", "time_limit_ms": null},
                "qualifying": {
                    "length": {"kind": "time", "duration_ms": 120000},
                    "lane": 0,
                    "run": [1],
                },
                "meeting": null,
                "start_lights": {
                    "mode": "f1", "counting": true, "step": 3, "red": 3, "green": false,
                    "yellow": false, "ambers": 0, "false_starts": [1]
                },
                "track_power": false,
                "power_cut": [1],
                "pursuit_without_qualifying": true,
                "pursuit_preview": [{"lane": 0, "gap_ms": 2500, "best_ms": null}],
                "penalties": [
                    {"id": 0, "heat": null, "lane": 1, "penalty": {"kind": "laps", "laps": 1},
                     "status": "active", "lap": 1, "name": "Cutting", "source": "race_control"},
                    {"id": 1, "heat": null, "lane": 1, "penalty": {"kind": "stop_and_go"},
                     "status": "pending", "lap": 1, "name": null, "source": "chaos"},
                ],
                "chaos_switches": [1, null],
                "sensor_bounce": [0],
                "corrections": [
                    {"id": 0, "heat": null, "lane": 1,
                     "correction": {"kind": "set_lap_time", "lap": 2, "time_ms": 4250},
                     "revoked": false},
                ],
                "podium": {
                    "ranking": "race",
                    "entries": [{"position": 1, "car": null, "lane": 1, "driver": null, "team": "Racers",
                                  "melody": "/api/teams/4/melody?v=1",
                                 "laps": 40,
                                 "time_ms": 245312, "best_lap_ms": 5874, "disqualified": false}],
                    "track_record": {"lane": 1, "driver": null, "time_ms": 5874,
                                     "previous_ms": 5902},
                },
                "heat_podium": {"ranking": "race", "entries": [], "track_record": null},
            })
        );
    }

    #[test]
    fn writes_the_status() {
        let status = Status {
            backup: Some(slotpilot_store::BackupNotice::Failed),
            devices: vec![
                DeviceDto {
                    id: DeviceId::new("due").unwrap(),
                    name: "Due".into(),
                    kind: ControllerKind::LegacyDue,
                    main: true,
                    on_failure: OnFailure::Pause,
                    state: DeviceState::Failed,
                    error: Some(ControllerError::NoAnswer),
                    detail: Some("the controller does not answer".into()),
                    port: Some("/dev/ttyACM0".into()),
                    box_number: None,
                    address: None,
                    uid: None,
                    clock: DeviceClock::Main,
                    timing_inputs: true,
                    accuracy_ms: None,
                    found_config: None,
                    start_lights: Vec::new(),
                },
                DeviceDto {
                    id: DeviceId::new("relays").unwrap(),
                    name: "Relays".into(),
                    kind: ControllerKind::OsrpTcp,
                    main: false,
                    on_failure: OnFailure::Warn,
                    state: DeviceState::Connected,
                    error: None,
                    detail: None,
                    port: None,
                    box_number: None,
                    address: Some("10.0.0.5:7350".into()),
                    uid: None,
                    clock: DeviceClock::Synced,
                    timing_inputs: true,
                    accuracy_ms: Some(2),
                    found_config: Some(FoundConfig::Foreign),
                    start_lights: vec![
                        DeviceStartLightDto {
                            light_type: LightTypeDto::TrafficLight,
                            lamps: vec![LampDto::Red1, LampDto::Green, LampDto::Yellow],
                        },
                        DeviceStartLightDto {
                            light_type: LightTypeDto::DragTree,
                            lamps: vec![LampDto::Amber1, LampDto::Amber2, LampDto::Amber3],
                        },
                    ],
                },
            ],
            speech: SpeechDto {
                output: SpeechOutput::Auto,
                muted: vec!["lap_completed".into()],
                short: vec!["fastest_lap".into()],
                prepare: true,
                voices: [("de".to_owned(), "de_DE-thorsten-medium".to_owned())].into(),
            },
            recovery: Some(RecoveryDto {
                kind: SessionKind::Race,
                track: "Home".into(),
                race_profile: "10 laps".into(),
                started_at: "2026-12-11T10:00:00Z".into(),
                elapsed_ms: 61_000,
            }),
            mini: MiniRace::default(),
            penalty_rules: PenaltyRulesDto {
                catalog: vec![NamedPenaltyDto {
                    name: "Pushing".into(),
                    penalty: PenaltyDto::Time { time_ms: 5_000 },
                }],
                stop_and_go: StopAndGoRulesDto {
                    stand_ms: 5_000,
                    within_laps: 3,
                    replacement_ms: 20_000,
                },
            },
            profiles: ProfileLists {
                tracks: vec![ProfileRef {
                    id: "home".into(),
                    name: "Home".into(),
                }],
                races: vec![ProfileRef {
                    id: "laps-10".into(),
                    name: "10 laps".into(),
                }],
            },
            signups: SignupNotice {
                open: true,
                pending: 2,
                revision: 5,
            },
            appearance: AppearanceNotice {
                display: Some("slotpilot-neon".into()),
                interface: None,
                revision: 1_766_000_000_000,
            },
            views_revision: 1_766_000_000_007,
            presets_revision: 1_766_000_000_009,
        };
        let value = serde_json::to_value(ServerMessage::Status(Box::new(status))).unwrap();
        assert_message(&value);
        assert_eq!(
            value,
            json!({
                "type": "status",
                "backup": "failed",
                "devices": [
                    {
                        "id": "due",
                        "name": "Due",
                        "kind": "legacy_arduino_due",
                        "main": true,
                        "on_failure": "pause",
                        "state": "failed",
                        "error": "no_answer",
                        "detail": "the controller does not answer",
                        "port": "/dev/ttyACM0",
                        "box_number": null,
                        "address": null,
                        "uid": null,
                        "clock": "main",
                        "timing_inputs": true,
                        "accuracy_ms": null,
                        "found_config": null,
                        "start_lights": []
                    },
                    {
                        "id": "relays",
                        "name": "Relays",
                        "kind": "osrp_tcp",
                        "main": false,
                        "on_failure": "warn",
                        "state": "connected",
                        "error": null,
                        "detail": null,
                        "port": null,
                        "box_number": null,
                        "address": "10.0.0.5:7350",
                        "uid": null,
                        "clock": "synced",
                        "timing_inputs": true,
                        "accuracy_ms": 2,
                        "found_config": "foreign",
                        "start_lights": [
                            {"type": "traffic_light", "lamps": ["red_1", "green", "yellow"]},
                            {"type": "drag_tree", "lamps": ["amber_1", "amber_2", "amber_3"]}
                        ]
                    }
                ],
                "speech": {
                    "output": "auto",
                    "muted": ["lap_completed"],
                    "short": ["fastest_lap"],
                    "prepare": true,
                    "voices": {"de": "de_DE-thorsten-medium"}
                },
                "recovery": {"kind": "race", "track": "Home", "race_profile": "10 laps",
                             "started_at": "2026-12-11T10:00:00Z", "elapsed_ms": 61000},
                "mini": {"length": {"kind": "laps", "laps": 10}, "fuel_per_lap": null, "start_lights": true},
                "penalty_rules": {
                    "catalog": [{"name": "Pushing", "penalty": {"kind": "time", "time_ms": 5000}}],
                    "stop_and_go": {"stand_ms": 5000, "within_laps": 3, "replacement_ms": 20000},
                },
                "profiles": {
                    "tracks": [{"id": "home", "name": "Home"}],
                    "races": [{"id": "laps-10", "name": "10 laps"}],
                },
                "signups": {"open": true, "pending": 2, "revision": 5},
                "appearance": {"display": "slotpilot-neon", "interface": null,
                               "revision": 1_766_000_000_000u64},
                "views_revision": 1_766_000_000_007u64,
                "presets_revision": 1_766_000_000_009u64,
            })
        );
    }

    #[test]
    fn reads_corrections() {
        let message: ClientMessage = serde_json::from_value(json!({
            "type": "correct",
            "lane": 1,
            "correction": {"kind": "adjust_laps", "laps": -2},
        }))
        .unwrap();
        assert_eq!(
            message,
            ClientMessage::Correct {
                lane: 1,
                heat: None,
                correction: CorrectionDto::AdjustLaps { laps: -2 },
            }
        );
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "revoke_correction", "heat": 2, "id": 0}))
                .unwrap();
        assert_eq!(
            message,
            ClientMessage::RevokeCorrection {
                heat: Some(2),
                id: 0
            }
        );
    }

    #[test]
    fn reads_the_entrants_and_the_start_order() {
        let message: ClientMessage = serde_json::from_value(json!({
            "type": "set_entrants",
            "entrants": [{"driver": 7, "car": 3}, {"driver": 8, "car": null}],
        }))
        .unwrap();
        assert_eq!(
            message,
            ClientMessage::SetEntrants {
                entrants: vec![
                    EntrantInput {
                        driver: 7,
                        car: Some(3),
                        team: None,
                        co_drivers: Vec::new()
                    },
                    EntrantInput {
                        driver: 8,
                        car: None,
                        team: None,
                        co_drivers: Vec::new()
                    },
                ]
            }
        );
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "set_start_order", "order": "qualifying"}))
                .unwrap();
        assert_eq!(
            message,
            ClientMessage::SetStartOrder {
                order: StartOrder::Qualifying
            }
        );
        for (text, message) in [
            ("draw_start_order", ClientMessage::DrawStartOrder),
            ("discard_heat", ClientMessage::DiscardHeat),
            ("back_to_setup", ClientMessage::BackToSetup),
        ] {
            assert_eq!(
                serde_json::from_value::<ClientMessage>(json!({"type": text})).unwrap(),
                message
            );
        }
    }

    #[test]
    fn writes_meetings() {
        let meeting = MeetingDto {
            format: MeetingFormatFile::HeatsAndFinal {
                seeding: GroupSeedingFile::Spread,
                heat_rotation: None,
                finalists: Some(2),
                final_rotation: Some(LaneRotationFile::Alternating),
            },
            order: StartOrder::Manual,
            qualifying_result: false,
            entrants: vec![EntrantDto {
                driver: DriverRef::named(7, "Anna", "ANN"),
                car: None,
                team: None,
                drivers: Vec::new(),
            }],
            heats: vec![HeatDto {
                round: RoundDto::Heats,
                seats: vec![SeatDto {
                    tires: None,
                    lane: 1,
                    driver: 7,
                    fuel: None,
                }],
                driven: true,
            }],
            current_heat: Some(1),
            shown_heat: Some(0),
            standings: vec![MeetingStandingDto {
                driver: 7,
                laps: 3,
                time_ms: 12_000,
                best_lap_ms: Some(3_900),
                finalist: false,
                heats: 1,
                consistency: None,
                place: None,
            }],
            rounds: vec![RoundStandingsDto {
                round: RoundDto::Final,
                standings: vec![],
            }],
            bracket: None,
        };
        let value = serde_json::to_value(&meeting).unwrap();
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Meeting"}), &value);
        assert_eq!(
            value,
            json!({
                "format": {"format": "heats_and_final", "seeding": "spread",
                           "finalists": 2,
                           "final_rotation": "alternating"},
                "order": "manual",
                "qualifying_result": false,
                "entrants": [{"driver": {"id": 7, "name": "Anna", "first_name": "Anna",
                                         "last_name": null, "short_name": "ANN", "spoken_name": null,
                                         "photo": null, "melody": null}, "car": null, "team": null,
                              "drivers": []}],
                "heats": [{"round": "heats", "seats": [{"lane": 1, "driver": 7, "fuel": null}],
                           "driven": true}],
                "current_heat": 1,
                "shown_heat": 0,
                "standings": [{"driver": 7, "laps": 3, "time_ms": 12000,
                               "best_lap_ms": 3900, "finalist": false, "heats": 1}],
                "rounds": [{"round": "final", "standings": []}],
            })
        );
        assert_eq!(
            serde_json::to_value(MeetingFormatFile::Rotation {
                rotation: LaneRotationFile::Sequential
            })
            .unwrap(),
            json!({"format": "rotation", "rotation": "sequential"})
        );
    }

    #[test]
    fn writes_announcements() {
        let value = serde_json::to_value(ServerMessage::Announcements {
            events: vec![
                AnnouncementDto::FastestLap {
                    lane: 1,
                    time_ms: 1_705,
                },
                AnnouncementDto::RaceOver { winner: None },
                AnnouncementDto::HeatOver { heat: 2 },
                AnnouncementDto::FalseStart {
                    lane: 0,
                    aborted: true,
                },
                AnnouncementDto::MeetingOver {
                    winner: Some(DriverRef {
                        spoken_name: Some("Anna".into()),
                        ..DriverRef::named(3, "Anna Berg", "ANN")
                    }),
                },
                AnnouncementDto::QualifyingRunOver {
                    lane: 1,
                    position: 3,
                },
                AnnouncementDto::BestStart {
                    lane: 0,
                    reaction_ms: 312,
                },
                AnnouncementDto::LaneGo { lane: 1 },
            ],
        })
        .unwrap();
        assert_message(&value);
        assert_eq!(
            value,
            json!({"type": "announcements", "events": [
                {"kind": "fastest_lap", "lane": 1, "time_ms": 1705},
                {"kind": "race_over", "winner": null},
                {"kind": "heat_over", "heat": 2},
                {"kind": "false_start", "lane": 0, "aborted": true},
                {"kind": "meeting_over", "winner": {"id": 3, "name": "Anna Berg",
                    "first_name": "Anna", "last_name": "Berg", "short_name": "ANN", "spoken_name": "Anna", "photo": null,
                     "melody": null}},
                {"kind": "qualifying_run_over", "lane": 1, "position": 3},
                {"kind": "best_start", "lane": 0, "reaction_ms": 312},
                {"kind": "lane_go", "lane": 1},
            ]})
        );
    }

    #[test]
    fn reads_the_session_kind() {
        let message: ClientMessage =
            serde_json::from_value(json!({"type": "select_kind", "kind": "qualifying"})).unwrap();
        assert_eq!(
            message,
            ClientMessage::SelectKind {
                kind: SessionKind::Qualifying
            }
        );
        let message: ClientMessage = serde_json::from_value(json!({"type": "end_run"})).unwrap();
        assert_eq!(message, ClientMessage::EndRun);
    }

    #[test]
    fn writes_probes() {
        let value = serde_json::to_value(ServerMessage::Probe { id: 7 }).unwrap();
        assert_message(&value);
        assert_eq!(value, json!({"type": "probe", "id": 7}));
    }

    #[test]
    fn writes_heartbeats() {
        let value = serde_json::to_value(ServerMessage::Heartbeat).unwrap();
        assert_message(&value);
        assert_eq!(value, json!({"type": "heartbeat"}));
    }

    #[test]
    fn writes_errors() {
        let value = serde_json::to_value(ServerMessage::Error {
            code: ErrorCode::NotAllowed,
        })
        .unwrap();
        assert_message(&value);
        assert_eq!(value, json!({"type": "error", "code": "not_allowed"}));
        let value = serde_json::to_value(ServerMessage::Error {
            code: ErrorCode::Unauthorized,
        })
        .unwrap();
        assert_eq!(value, json!({"type": "error", "code": "unauthorized"}));
    }
}
