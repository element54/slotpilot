//! What the service sends the browsers ([`ServerMessage`]), its error
//! codes, and the replay on every display.

use super::*;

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
    /// A driver is listed twice in a team, on a lane or in the field.
    DriverTwice,
    /// A race in heats needs at least one driver.
    NoEntrants,
    /// More drivers are in the field than have a lane, and the chosen kind
    /// is driven once, by those on the lanes: nothing starts until everyone
    /// has a lane or a race in heats is chosen.
    DriversWithoutLane,
    /// The track controller is not connected, so nothing can start.
    NotConnected,
    /// The simulator is not the track's controller.
    NotSimulated,
    /// A chaos switch is on: nothing starts or resumes until it is off.
    ChaosSwitchOn,
    /// The race profile starts only once every lane with a driver is
    /// ready, and some are not: start with `anyway` to start all the same.
    NotReady,
    /// The settings do not make a valid race, e.g. a mini race of 0 laps.
    Invalid,
    /// A metre lap entered is no mark of the track: with the track
    /// profile's `marks_per_lap` the largest is one less.
    MarkTooLarge,
    /// A firmware update of the controller runs: nothing starts or resumes
    /// until it is over.
    UpdateRunning,
    /// Data of another race program or the package of a series is being
    /// imported, or an import taken back: nothing starts until it is over.
    ImportRunning,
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
