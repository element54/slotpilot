//! Commands from the browsers ([`ClientMessage`]) and what they carry.

pub use slotpilot_store::EntrantInput;

use super::*;

// Each variant's comment ends with the role it needs, as `required_role`
// in `app/commands.rs` says; a test in `app/tests/commands.rs` keeps
// them in step.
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
        /// Start even though not every lane is ready, where the race
        /// profile starts only once everyone is (`start_when_ready`): the
        /// start is refused with `not_ready` without it, and the log of
        /// commands keeps the lanes not ready with it. Ignored otherwise.
        #[serde(default)]
        anyway: bool,
    },
    /// Mark `lane` (counting from 0) ready to start the race or the next
    /// heat, as its ready button at the track would (`ready` true), or
    /// waiting again (false). Only while the snapshot's `ready` asks that
    /// lane.
    ///
    /// Role: race control.
    SetReady { lane: usize, ready: bool },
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
    End {
        /// In a race ending with the metre lap: the metre laps still
        /// missing, how far each car got on the last lap driven, in marks
        /// along the track. In a race in heats by `driver`, those of the
        /// meeting's `open_metre_laps`; in a race of one run by `lane`,
        /// those of the snapshot's `open_metre_lap_lanes`. Whoever of them
        /// is missing gets 0; those of others do not count. A mark that is
        /// not below the track's `marks_per_lap`, where it has them, is
        /// refused (`mark_too_large`), a driver not in the race, a lane the
        /// track does not have, and an entry by the other of the two as
        /// `invalid`, and the race goes on. Left out, nobody gets a metre
        /// lap by the end; in any other run it must be left out
        /// (`not_allowed`).
        #[serde(default)]
        #[schema(nullable = false)]
        metre_laps: Option<Vec<DriverMetreLapDto>>,
    },
    /// End the current qualifying run or heat early; its laps count. A heat
    /// ending with the metre lap that is the last one of a driver in it
    /// waits for the metre laps then (`state` `metre_laps`), as after its
    /// time, and is not ended again (`not_allowed`).
    ///
    /// Role: race control.
    EndRun,
    /// Drop the heat under way without a result; it is driven again next.
    /// Likewise the run under way of a qualifying of several, whose other
    /// runs stay.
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
    /// Simulate start button `button` of the simulator held long enough
    /// (counting the track profile's start buttons on the simulator from
    /// 0; without one there, a button of the simulator's own): it starts
    /// or resumes as a start button at the track does. Only with the
    /// simulator.
    ///
    /// Role: race control.
    SimStartButton {
        #[serde(default)]
        button: usize,
    },
    /// Simulate a press of the ready button of `lane` (counting from 0):
    /// the lane is ready, or, pressed again, waits again. Only with the
    /// simulator.
    ///
    /// Role: race control.
    SimReady { lane: usize },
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
    /// Change the length of `kind` (not `mini`) for the next runs in
    /// place of the chosen race profile's, as the status's `setup_length`
    /// shows it: the race's laps or duration (per heat in a race in heats;
    /// not of a knock-out race of one run), practice's time limit (only
    /// where it has one) or qualifying's laps or duration; `null`: the
    /// profile's again. It must be of the profile's kind (laps or time)
    /// and a length (laps from 1, a duration above 0, counted to the
    /// millisecond), else `invalid`; only in setup, else `not_allowed`, so
    /// a race in heats keeps the length it began with. It holds until
    /// another race profile is chosen; the profile's file stays as it is.
    ///
    /// Role: race control.
    SetLength {
        kind: SessionKind,
        #[schema(required = true)]
        length: Option<RunLength>,
    },
    /// Read the profile files again.
    ///
    /// Role: race control.
    ReloadProfiles,
    /// Put a driver and a car on `lane` of the chosen track (counting from
    /// 0) for the next runs. A team drives with `team` (a saved one) or
    /// `co_drivers` (the other drivers, in the order offered; also without
    /// a saved team); `driver` starts. Whoever is put on a lane is in the
    /// field: a driver who is in it already moves there and changes places
    /// with who has the lane, a new one comes in for who has it. `null`
    /// leaves the lane without a driver: who had it leaves the field, or
    /// waits without a lane if others wait already.
    ///
    /// Like `set_entrants`, `add_entrants`, `remove_entrant`,
    /// `move_entrant` and `place_entrant` also while a practice is driven
    /// or paused, until its time is up: whoever gets a lane then drives
    /// there from their next pass at start/finish on, the lap under way
    /// counts for nobody, and whoever makes way or leaves a lane waits. No
    /// lane is given to anyone who is not named.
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
    /// Who drives, each with a car, in the order race control chose: the
    /// field, one list for every kind of run (the status's `field`).
    /// Replaces the whole list. Who was in it keeps their lane; the others
    /// get the lanes that are free (during practice they wait, see
    /// `assign_lane`).
    ///
    /// Role: race control.
    SetEntrants { entrants: Vec<EntrantInput> },
    /// Add drivers or teams at the end of the field, on the lanes that are
    /// free unless others wait without one already; during practice they
    /// wait (see `assign_lane`). Drivers who are in it
    /// already stay as they are; a team with one of them is refused
    /// (`driver_twice`).
    ///
    /// Role: race control.
    AddEntrants { entrants: Vec<EntrantInput> },
    /// Take driver `driver`, or the team they start for, out of the field.
    /// Their lane goes to the first who waits without one; during practice
    /// it stays free, and what they drove stays in the result.
    ///
    /// Role: race control.
    RemoveEntrant { driver: i64 },
    /// Put driver `driver`, or the team they start for, at place `to` of
    /// the field (counting from 0; the last beyond its end). Lanes stay as
    /// they are.
    ///
    /// Role: race control.
    MoveEntrant { driver: i64, to: usize },
    /// Give driver `driver` of the field, or the team they start for,
    /// `lane` of the chosen track (counting from 0), changing places with
    /// who has it; `null`: they wait without a lane. During practice they
    /// drive there from then on (see `assign_lane`).
    ///
    /// Role: race control.
    PlaceEntrant {
        driver: i64,
        #[schema(required = true)]
        lane: Option<usize>,
    },
    /// How the start order of a race in heats is decided.
    ///
    /// Role: race control.
    SetStartOrder { order: StartOrder },
    /// Draw a new random start order.
    ///
    /// Role: race control.
    DrawStartOrder,
    /// Draw anew in which order the drivers of a qualifying take turns, and
    /// so its groups and their lanes: with more drivers than lanes, or when
    /// everyone drives on every lane (`qualifying.plan` of the snapshot);
    /// else, and outside setup, refused as `not_allowed`.
    ///
    /// Role: race control.
    DrawQualifyingOrder,
    /// Set that order by hand: the ids of everyone who qualifies, each
    /// once, else refused as `invalid`. The groups follow from it, as even
    /// as possible: the first drivers are the first group, each on the
    /// lanes in turn. So two drivers who change places in it change their
    /// groups and lanes.
    ///
    /// Role: race control.
    SetQualifyingOrder { drivers: Vec<i64> },
    /// Give a penalty to the driver of standings row `lane` (in qualifying,
    /// the participant); in a race in heats in heat `heat` (counting from
    /// 0), or in a qualifying whose drivers take turns (`qualifying.plan`)
    /// in run `heat`, else the one on show. `name` is the catalog entry it came from
    /// or what it is for, if any: at most 60 characters, unless the race
    /// profile's catalog has it, else refused as `invalid`.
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
    /// Take back penalty `id`, of heat (or run) `heat` as the penalty has
    /// it.
    ///
    /// Role: race control.
    RevokePenalty {
        #[serde(default)]
        heat: Option<usize>,
        id: usize,
    },
    /// Correct the laps of standings row `lane` (in qualifying, the
    /// participant); in a race in heats in heat `heat`, or in a qualifying
    /// whose drivers take turns in run `heat`, else the one on show.
    ///
    /// Role: race control.
    Correct {
        lane: usize,
        #[serde(default)]
        heat: Option<usize>,
        correction: CorrectionDto,
    },
    /// Take back correction `id`, of heat (or run) `heat` as the correction
    /// has it; only the latest of its lane.
    ///
    /// Role: race control.
    RevokeCorrection {
        #[serde(default)]
        heat: Option<usize>,
        id: usize,
    },
    /// Enter the metre laps once the time of a race (or heat) ending with
    /// the metre lap ran out (`state` `metre_laps`): for each track lane
    /// from 0, how far its car got on its last lap, in marks along the
    /// track, or `null` where nothing is given, as for a lane left out.
    /// More lanes than the track has are refused, and so is a mark that is
    /// not below the track's `marks_per_lap`, where it has them
    /// (`mark_too_large`). The race or heat is over then and its result
    /// stands; the metre laps cannot be changed afterwards.
    ///
    /// In a race in heats only a driver's last heat of the distance has a
    /// metre lap (the seat's `metre_lap` is `owed`), 0 if nothing is given.
    /// For the others (`position`) it notes where the car goes on from in
    /// its driver's next heat, which counts for nothing; `note_positions`
    /// notes or corrects that later.
    ///
    /// Role: race control.
    EnterMetreLaps { marks: Vec<Option<u32>> },
    /// Note or correct where the cars stood after heat `heat` (an index
    /// into the meeting's `heats`), which is driven, in a race in heats
    /// ending with the metre lap: for each track lane from 0 the mark
    /// along the track, `null` to take a note back; lanes left out keep
    /// theirs. Only for drivers with another heat of the distance to come
    /// (the seat's `metre_lap` is `position`): the metre lap of the others
    /// stands as entered. It is where the car starts its driver's next
    /// heat and never counts. Possible until the race is over; refused as
    /// `enter_metre_laps` refuses its marks.
    ///
    /// Role: race control.
    NotePositions {
        heat: usize,
        marks: Vec<Option<u32>>,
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

/// How far a car got on the last lap driven: of a driver in a race in
/// heats, of a lane in a race of one run, where a lane may have no driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = DriverMetreLap)]
pub struct DriverMetreLapDto {
    /// In a race in heats the driver's id, as in the meeting's `entrants`
    /// (of a team, the one it goes by there).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub driver: Option<i64>,
    /// In a race of one run the track lane, counting from 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub lane: Option<usize>,
    /// In marks along the track.
    pub marks: u32,
}
