//! Helpers the tests of the session share; the tests themselves are in
//! the submodules by topic.

use std::sync::Mutex;

use slotpilot_cc_sim::Simulator;
use slotpilot_core::{
    FinishRule, GroupSeeding, LaneRotation, MeetingFormat, PauseRules, QualifyingLength,
    RaceClockOnPause, RaceRules, RunningLapOnPause,
};
use slotpilot_store::{
    DeviceProfile, Grid, LampOutput, LaneProfile, LaneRotationFile, MeetingFormatFile, OnFailure,
    PracticeSettings, QualifyingSettings, QualifyingStyle, StartLightSettings,
};

use super::*;
use crate::protocol::EntrantInput;
use crate::protocol::{
    AnnouncementDto, CarRef, DriverRef, EntrantDto, PracticeDto, RankingDto, RoundDto, SessionKind,
    StartModeDto, StartOrder,
};
use slotpilot_store::ChangeRule;
use slotpilot_store::ResultEventKind;

mod after_the_race;
mod brackets;
mod changes;
mod commands;
mod control_unit;
mod devices;
mod event_log;
mod events;
mod field;
mod free_driving;
mod heats;
mod knockout;
mod lap_notes;
mod lengths;
mod metre_laps;
mod penalties;
mod pits;
mod podium;
mod power;
mod practice_lanes;
mod pursuit;
mod qualifying;
mod qualifying_groups;
mod reactions;
mod ready;
mod recovery;
mod result;
mod runs;
mod setup;
mod shared_chaos;
mod snapshot;
mod start_buttons;
mod start_lights;
mod timing;
mod turns_random;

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
            interruption: None,
            found_config: None,
            control_unit: None,
            power_bypassed: false,
        };
        let speech = SpeechDto::new(&slotpilot_store::SpeechSettings::default(), &[]);
        self.status(&[(self.track.main_device().id, link)], speech)
    }
}

fn track_profile(id: &str, lanes: usize) -> TrackProfile {
    TrackProfile {
        id: id.into(),
        uuid: None,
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
        buttons: Vec::new(),
        keys: Vec::new(),
        start_button_hold: slotpilot_store::DEFAULT_START_BUTTON_HOLD,
        sensor_bounce: Default::default(),
        marks_per_lap: None,
    }
}

fn race_profile(id: &str, mode: RaceMode) -> RaceProfile {
    RaceProfile {
        id: id.into(),
        uuid: None,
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
            time_end: Default::default(),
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
        start_when_ready: false,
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

/// Two drivers about to qualify.
fn qualifying(length: QualifyingLength, style: QualifyingStyle) -> Setup {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.qualifying = QualifyingSettings { length, style };
    let mut setup = with_profile(profile);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup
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
        let (sim, connection) = Simulator::with_clock(8, Arc::new(move || *reader.lock().unwrap()));
        let mut session = Session::new(main_device(connection.controller), tracks, races).unwrap();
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
            ResultChange::Forget { run, .. } => forgotten.push(run),
            ResultChange::SaveIfMissing { .. }
            | ResultChange::ForgetHeat { .. }
            | ResultChange::Name { .. } => {}
        }
    }
    (saved, forgotten)
}

/// The replay of `result` on a track of `lanes` lanes.
fn replay_of(result: RaceResult, lanes: usize) -> crate::replay::Replay {
    let saved = slotpilot_store::SavedResult {
        id: slotpilot_store::ResultId(1),
        run: "run".into(),
        result,
        certificate: None,
        imported: false,
        past: None,
        name: None,
    };
    let lane = crate::replay::KnownLane {
        name: None,
        color: "#3b82f6".into(),
        length_cm: None,
    };
    let known = crate::replay::Known {
        lanes: vec![lane; lanes],
        ..Default::default()
    };
    crate::replay::Replay::new(&saved, std::slice::from_ref(&saved), known).unwrap()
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

fn cut(setup: &Setup) -> Vec<usize> {
    setup.session.snapshot().power_cut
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

fn power(setup: &Setup) -> bool {
    setup.session.snapshot().track_power
}

fn chaos(setup: &mut Setup, lanes: impl Into<Lanes>, millis: u64) {
    setup.at(millis);
    setup.sim.chaos(lanes).unwrap();
    let event = setup.events.try_recv().unwrap();
    setup.session.track_event(event);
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
        false_start_rows: Vec::new(),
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

fn mini(laps: usize, fuel_per_lap: Option<f64>, start_lights: bool) -> MiniRace {
    MiniRace {
        length: slotpilot_store::MiniLength::Laps { laps },
        fuel_per_lap,
        start_lights,
    }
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

fn give(setup: &mut Setup, millis: u64, lane: usize, penalty: PenaltyDto) {
    setup.at(millis);
    setup
        .session
        .give_penalty(lane, None, penalty, None)
        .unwrap();
}

fn correct(setup: &mut Setup, millis: u64, lane: usize, correction: CorrectionDto) {
    setup.at(millis);
    setup.session.correct(lane, None, correction).unwrap();
}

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
