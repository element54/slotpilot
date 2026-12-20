//! Shared service state: the session, the simulator, the link to the
//! track controller and the channel that carries snapshots to every
//! connected browser.
//!
//! This file holds [`App`] and the few methods everything needs; the
//! other methods live in the submodules by topic.

use std::collections::VecDeque;
use std::fs;
use std::io::{Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use slotpilot_cc::{Controller, Drive, Lights, TrackEvent};
use slotpilot_cc_adalight::Lamp;
use slotpilot_cc_sim::{SIMULATOR_LANES, SimError, Simulator};
use slotpilot_core::LockExt;
use slotpilot_store::{
    Appearance, AtomicFile, BACKUPS_FOLDER, BackupError, BackupNotice, CarId, CommandAction,
    CommandGiver, Content, Database, DatabaseCopy, DevicePin, DriverId, Extensions, Invalid,
    LaneAssignment, LoggedCommand, OnFailure, ProfileDir, Profiles, RecordError, ResultKind, Role,
    SpeechSettings, StagedRestore, TeamId, checked_run_name, db, utc_timestamp,
};
use tokio::sync::broadcast::{self, error::RecvError};

use crate::auth::Caller;
use crate::command_log;
use crate::connector::{Link, LinkStatus, Links, Target};
use crate::journal::{JournalBacklog, JournalChange, JournalEntry};
use crate::latency::{self, DisplayLatency, Latency, Measurement};
use serde::Serialize;

use crate::devices::{DeviceEvent, DeviceGroup, DeviceId, device_list, has_timing_inputs};
use crate::plugin_log::PluginLogs;
use crate::profile_api::track_logo_url;
use crate::protocol::{
    AppearanceNotice, CarRef, ClientMessage, ControllerError, DeviceClock, DeviceDto, DeviceState,
    EntrantInput, ErrorCode, LampDto, PodiumSeriesDto, ProfileRef, RaceStatus, ReplayScope,
    SeriesChoice, ServerMessage, SignupNotice, Snapshot, SpeechDto, Status,
};
use crate::replay::{Known, KnownLane, Replay, ReplayChange, ReplayPlayer, people_of};
use crate::roster::{EntrantError, Roster};
use crate::sample;
use crate::session::{Command, ResultChange, Session, SessionError, SetupChoices};

mod backup;
mod commands;
mod devices;
mod diagnostics;
mod entrants;
mod events;
mod journal;
mod profiles;
mod publish;
mod replay;
mod results;
mod settings;

pub use self::backup::RestoreError;
pub use self::diagnostics::{
    Diagnostics, IoDto, KnownPinsDto, LampTestError, PinNameDto, PowerTestError,
};
pub use self::profiles::{Chosen, report_problems};
pub(crate) use self::publish::to_json;
pub use self::publish::{Feed, error_json, heartbeat_json};

use self::devices::wanted_drive;

#[derive(Clone)]
pub struct App {
    session: Arc<Mutex<Session>>,
    /// Held through a whole [`publish`](Self::publish), and while a new
    /// browser's first status and snapshot are made, so the journal, the
    /// results and the messages to the browsers follow the session's
    /// changes in the order they happened. Taken before every other lock,
    /// never while holding one.
    publishing: Arc<Mutex<()>>,
    sim: Simulator,
    /// Which devices of the track are wanted and how their connections
    /// stand.
    links: Links,
    profile_dir: Arc<ProfileDir>,
    roster: Roster,
    updates: broadcast::Sender<String>,
    /// Whether profile files changed while something ran; the session gets
    /// them at the next return to setup.
    profiles_changed: Arc<AtomicBool>,
    /// A firmware update of the OSRP device runs: nothing starts meanwhile.
    firmware_updating: Arc<AtomicBool>,
    /// When the race clock was last written to the journal.
    clock_written: Arc<Mutex<Option<Instant>>>,
    /// The journal changes a failed write left, written first the next
    /// time.
    journal_backlog: Arc<Mutex<JournalBacklog>>,
    /// The setup choices last written to the database.
    choices_written: Arc<Mutex<Option<SetupChoices>>>,
    /// The track power last switched, per lane.
    power_switched: Arc<Mutex<Option<Vec<bool>>>>,
    /// What the controller was last told of the cars.
    drive_switched: Arc<Mutex<Option<Drive>>>,
    /// The start lights last shown on the controller's lamps.
    lights_switched: Arc<Mutex<Option<Lights>>>,
    /// Relays switched by an administrator in setup to test the wiring;
    /// the race takes the power back once it leaves setup.
    power_test: Arc<Mutex<Option<Vec<bool>>>>,
    /// How long passes take to show in the browsers.
    latency: Arc<Mutex<Latency>>,
    /// The timing point each lane's simulated car passed last since
    /// start/finish (0: none yet).
    sim_points: Arc<Mutex<Vec<usize>>>,
    /// What the displays speak, as administrators set it; kept in the
    /// database.
    speech: Arc<Mutex<SpeechSettings>>,
    /// The status last sent to every browser, as JSON; sent again only
    /// when it changes.
    status_sent: Arc<Mutex<Option<String>>>,
    /// Held while a backup is written or one is restored, so neither reads
    /// the data folder while the other changes it.
    backup_busy: Arc<Mutex<()>>,
    /// A race ended since the last automatic backup that worked.
    race_ended: Arc<AtomicBool>,
    /// What race control is told about automatic backups.
    backup_notice: Arc<Mutex<Option<BackupNotice>>>,
    /// Guests signing themselves up, as the status tells race control.
    signup_notice: Arc<Mutex<SignupNotice>>,
    /// What the sign-up's QR codes carried when last read, the key of an
    /// opening and the Wi-Fi, to tell when `SignupNotice::revision` moves.
    signup_codes: Arc<Mutex<Option<SignupCodesSeen>>>,
    /// The extension packages of the data folder, with what was checked
    /// of them: one for the whole service.
    extensions: Extensions,
    /// The theme chosen per area as the status tells every page, with
    /// the revision of the look. Held while the choice is changed.
    appearance: Arc<Mutex<AppearanceNotice>>,
    /// The revision of the race views of packages, as the status tells
    /// every display ([`App::views_changed`]).
    views_revision: Arc<AtomicU64>,
    /// The revision of the presets of race views, as the status tells
    /// every page ([`App::presets_changed`]).
    presets_revision: Arc<AtomicU64>,
    /// The log of each plugin (`plugin_log.rs`).
    plugin_logs: PluginLogs,
    /// The series table last worked out for the winner screen: of which
    /// run, at which results stamp.
    podium_series: Arc<Mutex<Option<KeptSeries>>>,
    /// The race evening open, if any, and its section set up last.
    pub(crate) evening: Arc<Mutex<crate::evening::EveningRuntime>>,
    /// The replay race control plays on every display, if any.
    replay: Arc<Mutex<Option<ReplayPlayer>>>,
}

/// A series table for the winner screen: the run, the results stamp it
/// was worked out at, and the table (none if the run counts for no
/// series).
type KeptSeries = (String, u64, Option<PodiumSeriesDto>);

/// Who sends a command: what their login lets them do, and the name the
/// logs keep.
#[derive(Debug, Clone, Default)]
pub struct Sender {
    /// `None`: not logged in.
    role: Option<Role>,
    giver: Option<CommandGiver>,
}

impl Sender {
    /// The sender of a request from `caller`; `None`: without a login.
    pub fn of(caller: Option<&Caller>) -> Self {
        Self {
            role: caller.map(Caller::role),
            giver: caller.and_then(Caller::giver),
        }
    }
}

/// Nobody by name, for tests that only need a role.
#[cfg(test)]
impl From<Option<Role>> for Sender {
    fn from(role: Option<Role>) -> Self {
        Self { role, giver: None }
    }
}

/// The first revision of the look: the time of the start in milliseconds
/// since 1970, so that it differs from the last run's.
/// What the sign-up's QR codes carry: the key of the opening (`None` while
/// closed) and the Wi-Fi.
type SignupCodesSeen = (Option<String>, Option<slotpilot_store::Wifi>);

fn first_revision(now: SystemTime) -> u64 {
    now.duration_since(SystemTime::UNIX_EPOCH)
        .map(|since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX / 2))
        .unwrap_or_default()
}

impl App {
    pub fn new(session: Session, sim: Simulator, profile_dir: ProfileDir, roster: Roster) -> Self {
        let (updates, _) = broadcast::channel(64);
        let extensions = Extensions::new(profile_dir.root());
        let app = Self {
            session: Arc::new(Mutex::new(session)),
            publishing: Arc::default(),
            sim,
            links: Links::default(),
            profile_dir: Arc::new(profile_dir),
            roster,
            updates,
            profiles_changed: Arc::default(),
            firmware_updating: Arc::default(),
            clock_written: Arc::default(),
            journal_backlog: Arc::default(),
            choices_written: Arc::default(),
            power_switched: Arc::default(),
            drive_switched: Arc::default(),
            latency: Arc::default(),
            sim_points: Arc::new(Mutex::new(vec![0; SIMULATOR_LANES])),
            lights_switched: Arc::default(),
            power_test: Arc::default(),
            speech: Arc::default(),
            status_sent: Arc::default(),
            backup_busy: Arc::default(),
            race_ended: Arc::default(),
            backup_notice: Arc::default(),
            signup_notice: Arc::new(Mutex::new(SignupNotice {
                revision: first_revision(SystemTime::now()),
                ..SignupNotice::default()
            })),
            signup_codes: Arc::default(),
            extensions,
            appearance: Arc::new(Mutex::new(AppearanceNotice {
                revision: first_revision(SystemTime::now()),
                ..AppearanceNotice::default()
            })),
            views_revision: Arc::new(AtomicU64::new(first_revision(SystemTime::now()))),
            presets_revision: Arc::new(AtomicU64::new(first_revision(SystemTime::now()))),
            plugin_logs: PluginLogs::default(),
            podium_series: Arc::default(),
            evening: Arc::default(),
            replay: Arc::default(),
        };
        app.read_track_logos(&mut app.session());
        app.load_speech_settings();
        app.load_appearance();
        app.restore_choices();
        app.refresh_lanes();
        app.find_interrupted_run();
        app.load_evening();
        app
    }

    pub(crate) fn session(&self) -> MutexGuard<'_, Session> {
        // A panic while holding the lock leaves the session usable; keep going.
        self.session.lock_or_recover()
    }

    /// Whether no run is under way and no start lights count down (an
    /// interrupted run may be offered), so a Bluetooth scan may run.
    pub fn in_setup(&self) -> bool {
        self.session().in_setup()
    }

    /// Whether the session waits in setup, with no run under way, no
    /// start lights counting down and no interrupted run offered.
    pub fn waits_in_setup(&self) -> bool {
        self.session().waits_in_setup()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;

    use serde_json::{Value, json};
    use slotpilot_store::{
        CarInput, Database, DriverId, DriverInput, LaneAssignment, Melodies, Photos, SpeechOutput,
    };
    use tempfile::TempDir;

    use super::commands::required_role;
    use super::*;
    use crate::protocol::DeviceState;
    use slotpilot_store::ControllerKind;

    /// Race control: may do everything on the WebSocket.
    const STAFF: Option<Role> = Some(Role::RaceControl);

    /// An app on a fresh profile folder with the default profiles and an
    /// empty database.
    pub(crate) fn app() -> (App, std::sync::mpsc::Receiver<TrackEvent>, TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, events) = app_on(&folder, db);
        (app, events, folder)
    }

    /// An app on `folder` and `db`, as the service starts on them, but with
    /// the start lights of the default race profiles it creates switched
    /// off, so that a start starts at once; race profiles the folder has
    /// already stay as they are.
    pub(crate) fn app_on(
        folder: &TempDir,
        db: Arc<Mutex<Database>>,
    ) -> (App, std::sync::mpsc::Receiver<TrackEvent>) {
        let profile_dir = ProfileDir::new(folder.path());
        let new_races = !folder.path().join("races").exists();
        profile_dir.create_defaults().unwrap();
        if new_races {
            for mut race in profile_dir.load().races {
                race.start_lights = None;
                profile_dir.update_race(&race).unwrap();
            }
        }
        let profiles = profile_dir.load();
        let (sim, connection) = Simulator::new(SIMULATOR_LANES);
        let devices = DeviceGroup::single(crate::devices::stand_in(), connection.controller);
        let session = Session::new(devices, profiles.tracks, profiles.races).unwrap();
        let roster = Roster::new(db, Photos::new(folder.path()), Melodies::new(folder.path()));
        (
            App::new(session, sim, profile_dir, roster),
            connection.events,
        )
    }

    /// The id of the chosen track's main device.
    fn main_id(app: &App) -> DeviceId {
        app.session().track().main_device().id
    }

    /// A controller that names its pins, as an OSRP device does.
    struct NamedPins;

    impl Controller for NamedPins {
        fn now(&self) -> slotpilot_core::Timestamp {
            slotpilot_core::Timestamp::from_millis(0)
        }

        fn info(&self) -> slotpilot_cc::ControllerInfo {
            slotpilot_cc::ControllerInfo {
                device_id: Some("F00D".into()),
                pins: vec![slotpilot_cc::PinName {
                    number: 4,
                    label: "DI1".into(),
                    input: true,
                    output: false,
                    pull_up: true,
                    pull_down: false,
                }],
                ..slotpilot_cc::ControllerInfo::default()
            }
        }
    }

    #[test]
    fn the_pins_of_a_device_are_known_after_it_connected() {
        let (app, _events, _folder) = app();
        assert_eq!(app.known_pins(Some("standard"), None), None);
        app.attach(&main_id(&app), Arc::new(NamedPins));
        let by_track = app.known_pins(Some("standard"), None).unwrap();
        assert_eq!(by_track.device_id, "F00D");
        assert_eq!(by_track.pins[0].label, "DI1");
        assert_eq!(app.known_pins(None, Some("F00D")), Some(by_track.clone()));
        assert_eq!(app.known_pins(None, Some("BEEF")), None);
        // So is the device of the track profile's device.
        let main = main_id(&app);
        assert_eq!(
            app.known_pins(Some("standard"), Some(main.as_str())),
            Some(by_track.clone())
        );
        // The simulator names none and changes nothing.
        app.attach(&main, Simulator::new(2).1.controller);
        assert!(app.known_pins(Some("standard"), None).is_some());
    }

    #[test]
    fn the_pins_of_a_legacy_controller_are_known_after_it_connected() {
        use slotpilot_cc_legacy::{due, usbbox};
        use slotpilot_cc_wiring::WiringConfig;
        let (app, _events, _folder) = app();
        // A USB box with 12 inputs and 4 outputs, box number 3.
        let (fake, state) = usbbox::fake::FakeBox::new();
        {
            let mut state = state.lock().unwrap();
            state.kind = 11;
            state.box_number = 3;
        }
        let timing = usbbox::Timing {
            idle_poll: std::time::Duration::from_millis(1),
            max_missed: 3,
        };
        let usb_box = usbbox::start(fake, WiringConfig::new(vec![]), timing).unwrap();
        app.attach(&main_id(&app), usb_box.controller.clone());
        let known = app.known_pins(Some("standard"), None).unwrap();
        assert_eq!(known.device_id, "legacy-usb-box:3");
        assert_eq!(known.pins.len(), 12);
        let outputs: Vec<u8> = known
            .pins
            .iter()
            .filter(|pin| pin.output)
            .map(|pin| pin.number)
            .collect();
        assert_eq!(outputs, [1, 2, 3, 4]);
        assert!(
            known
                .pins
                .iter()
                .all(|pin| pin.input && pin.label.is_empty())
        );
        assert_eq!(app.known_pins(None, Some("legacy-usb-box:3")), Some(known));
        // The Arduino Due with 47 inputs, by its port; the track now uses it.
        let (board, state) = due::fake::FakeBoard::new();
        state.lock().unwrap().board = [0x0E, 0x0E];
        let legacy = due::start_at(
            "/dev/ttyACM0",
            board,
            WiringConfig::new(vec![]),
            due::Timing::default(),
        )
        .unwrap();
        app.attach(&main_id(&app), legacy.controller.clone());
        let known = app.known_pins(Some("standard"), None).unwrap();
        assert_eq!(known.device_id, "legacy-due:/dev/ttyACM0");
        assert_eq!(known.pins.len(), 47);
        assert!(known.pins.iter().all(|pin| pin.input && !pin.output));
    }

    #[test]
    fn diagnostics_carry_the_names_of_the_pins() {
        let (app, _events, _folder) = app();
        app.attach(&main_id(&app), Arc::new(NamedPins));
        let info = app.diagnostics().devices[0].info.clone().unwrap();
        assert_eq!(info.device_id.as_deref(), Some("F00D"));
        assert_eq!(info.pins[0].label, "DI1");
    }

    fn add_driver(app: &App, name: &str) -> i64 {
        let input = DriverInput::named(name, &name[..3]);
        app.roster().db().create_driver(&input).unwrap().id.0
    }

    /// A track on the legacy controller: sensors on inputs 1 and 2, relays
    /// on outputs 3 and 4, a chaos button on input 5 for lane 2.
    const LEGACY_DUE_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Club track",
        "grid": "past_line",
        "devices": [{"id": "due", "name": "Due", "main": true,
                     "connection": {"kind": "legacy_arduino_due", "port": "/dev/ttyACM0"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 1, "active": "low"},
             "power": {"device": "due", "output": 3, "on": "high"}},
            {"color": "#ef4444", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 2, "active": "low"},
             "power": {"device": "due", "output": 4, "on": "high"},
             "chaos_button": {"device": "due", "input": 5, "active": "low"}}
        ]
    }"##;

    fn choose_legacy_due_track(app: &App, folder: &TempDir) {
        fs::write(folder.path().join("tracks/club.json"), LEGACY_DUE_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"club"}"#, STAFF)
            .unwrap();
    }

    #[test]
    fn a_track_on_the_legacy_due_needs_it_connected() {
        let (app, _events, folder) = app();
        assert_eq!(status(&app)["devices"][0]["kind"], "simulator");
        choose_legacy_due_track(&app, &folder);
        assert_eq!(
            status(&app)["devices"],
            json!([{
                "id": "due",
                "name": "Due",
                "kind": "legacy_arduino_due",
                "main": true,
                "on_failure": "pause",
                "state": "connecting",
                "error": null,
                "detail": null,
                "port": "/dev/ttyACM0",
                "box_number": null,
                "address": null,
                "uid": null,
                "clock": "main",
                "timing_inputs": true,
                "accuracy_ms": null,
                "found_config": null,
                "start_lights": []
            }])
        );
        assert_eq!(
            app.handle(r#"{"type":"start"}"#, STAFF),
            Err(ErrorCode::NotConnected)
        );
        assert_eq!(
            app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF),
            Err(ErrorCode::NotSimulated)
        );
        app.handle(r#"{"type":"select_track","id":"standard"}"#, STAFF)
            .unwrap();
        assert_eq!(status(&app)["devices"][0]["kind"], "simulator");
    }

    /// Waits until the status meets `condition`.
    fn wait_for_status(app: &App, condition: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let status = status(app);
            if condition(&status) {
                return status;
            }
            assert!(Instant::now() < deadline, "not in time: {status}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Waits until the snapshot meets `condition`.
    fn wait_for_snapshot(app: &App, condition: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let snapshot = snapshot(app);
            if condition(&snapshot) {
                return snapshot;
            }
            assert!(Instant::now() < deadline, "not in time: {snapshot}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn wait_for_legacy_due(
        board: &Arc<Mutex<slotpilot_cc_legacy::due::fake::FakeState>>,
        condition: impl Fn(&slotpilot_cc_legacy::due::fake::FakeState) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !condition(&board.lock().unwrap()) {
            assert!(
                Instant::now() < deadline,
                "the board did not get there: {:?}",
                board.lock().unwrap().outputs
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// A car passes on `lane`'s sensor (inputs 1 and 2) a while after the
    /// last event, and leaves it.
    fn fake_pass(board: &Arc<Mutex<slotpilot_cc_legacy::due::fake::FakeState>>, lane: u32) {
        use slotpilot_cc_legacy::due::fake::IDLE;
        let mut board = board.lock().unwrap();
        board.now += 200;
        board.event(IDLE & !(1 << lane));
        board.now += 20;
        board.event(IDLE);
    }

    #[test]
    fn a_race_runs_on_the_legacy_due_and_survives_a_lost_connection() {
        let (app, _events, folder) = app();
        let (opener, boards) = crate::connector::tests::fake_legacy_due_opener();
        let (sim, simulator) = Simulator::new(SIMULATOR_LANES);
        let thread_app = app.clone();
        let thread = std::thread::spawn(move || {
            crate::connector::run(
                &thread_app.link(),
                &thread_app,
                &sim,
                &simulator.into(),
                opener,
                Duration::from_millis(50),
            );
        });

        choose_legacy_due_track(&app, &folder);
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, |s| s["devices"][0]["state"] == "connected");
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        // Power on while the race runs.
        wait_for_legacy_due(&board, |b| b.outputs.last() == Some(&0b1100));
        fake_pass(&board, 0);
        wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 1);

        // Unplugged: the race pauses and race control sees why.
        let mut updates = app.subscribe();
        board.lock().unwrap().unplugged = true;
        wait_for_snapshot(&app, |s| s["state"] == "paused");
        let controller = &status(&app)["devices"][0];
        assert_eq!(controller["state"], "failed");
        assert_eq!(controller["error"], "lost");
        // The snapshot polled may be ahead of the messages sent out.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match updates.try_recv() {
                Ok(message) if message.contains(r#""kind":"connection_lost""#) => break,
                Ok(_) => {}
                Err(_) => {
                    assert!(
                        Instant::now() < deadline,
                        "the lost connection is announced"
                    );
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        }

        // Plugged in again: a new board, whose clock began again. The power
        // stays off until race control resumes.
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, |s| s["devices"][0]["state"] == "connected");
        wait_for_legacy_due(&board, |b| b.outputs.last() == Some(&0));
        app.handle(r#"{"type":"resume"}"#, STAFF).unwrap();
        wait_for_legacy_due(&board, |b| b.outputs.last() == Some(&0b1100));
        fake_pass(&board, 0);
        let snapshot = wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 2);
        // The lap goes on from the race clock, not from the new board's.
        let lap = snapshot["standings"][0]["last_lap_ms"].as_u64().unwrap();
        assert!((200..5_000).contains(&lap), "lap of {lap} ms");

        app.link().stop();
        thread.join().unwrap();
    }

    /// A track on three legacy controllers: the main one with the
    /// sensors and lane 1's relay (output 3), "relays" (pausing the race
    /// when it fails) with lane 2's relay (output 4), and "lights" (only
    /// warning) with a start light's red lamps on outputs 1 to 5.
    const THREE_DUES_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Three devices",
        "grid": "past_line",
        "devices": [
            {"id": "due", "name": "Due", "main": true,
             "connection": {"kind": "legacy_arduino_due", "port": "/dev/ttyACM0"}},
            {"id": "relays", "name": "Relays",
             "connection": {"kind": "legacy_arduino_due", "port": "/dev/ttyACM1"}},
            {"id": "lights", "name": "Lights", "on_failure": "warn",
             "connection": {"kind": "legacy_arduino_due", "port": "/dev/ttyACM2"},
             "start_lights": [{"kind": "outputs",
                               "red": [{"output": 1, "on": "high"}, {"output": 2, "on": "high"},
                                       {"output": 3, "on": "high"}, {"output": 4, "on": "high"},
                                       {"output": 5, "on": "high"}]}]}
        ],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 1, "active": "low"},
             "power": {"device": "due", "output": 3, "on": "high"}},
            {"color": "#ef4444", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 2, "active": "low"},
             "power": {"device": "relays", "output": 4, "on": "high"}}
        ]
    }"##;

    type Board = Arc<Mutex<slotpilot_cc_legacy::due::fake::FakeState>>;

    /// `app` with a thread per device as the service has, each opening
    /// fake legacy controllers, whose ports and states come out of the
    /// channel.
    fn spawn_fake_dues(app: &App) -> std::sync::mpsc::Receiver<(String, Board)> {
        let (sender, boards) = std::sync::mpsc::channel();
        let thread_app = app.clone();
        app.links().spawn_with(move |_id, link| {
            let (app, link) = (thread_app.clone(), link.clone());
            let open = crate::connector::tests::fake_legacy_due_opener_to(sender.clone());
            std::thread::spawn(move || {
                let (sim, simulator) = Simulator::new(SIMULATOR_LANES);
                crate::connector::run(
                    &link,
                    &app,
                    &sim,
                    &simulator.into(),
                    open,
                    Duration::from_millis(50),
                );
            });
        });
        boards
    }

    /// The boards of `count` devices, by port.
    fn boards_by_port(
        boards: &std::sync::mpsc::Receiver<(String, Board)>,
        count: usize,
    ) -> std::collections::HashMap<String, Board> {
        (0..count)
            .map(|_| boards.recv_timeout(Duration::from_secs(5)).unwrap())
            .collect()
    }

    fn choose_three_dues_track(app: &App, folder: &TempDir) {
        fs::write(folder.path().join("tracks/three.json"), THREE_DUES_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
            .unwrap();
    }

    fn all_connected(status: &Value) -> bool {
        status["devices"]
            .as_array()
            .unwrap()
            .iter()
            .all(|device| device["state"] == "connected")
    }

    #[test]
    fn every_device_of_the_track_is_connected_and_switched() {
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        choose_three_dues_track(&app, &folder);
        let board = boards_by_port(&boards, 3);
        let status = wait_for_status(&app, all_connected);
        let ids: Vec<&str> = status["devices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|device| device["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["due", "relays", "lights"]);
        let diagnostics = app.diagnostics();
        assert!(
            diagnostics
                .devices
                .iter()
                .all(|device| device.clock_ms.is_some() && device.io.is_some())
        );

        // The start lights count down on the lights' device.
        let races = folder.path().join("races");
        fs::write(
            races.join("lights.json"),
            r#"{"format": "slotpilot.race", "version": 1, "name": "Lights",
                "mode": {"kind": "laps", "laps": 10}, "finish": "each_driver",
                "pause": {"running_lap": "continue", "race_clock": "runs"},
                "start_lights": {}}"#,
        )
        .unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_race","id":"lights"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        wait_for_legacy_due(&board["/dev/ttyACM2"], |b| {
            b.outputs.last().is_some_and(|mask| mask & 1 != 0)
        });
        app.handle(r#"{"type":"chaos"}"#, STAFF).unwrap();
        wait_for_legacy_due(&board["/dev/ttyACM2"], |b| b.outputs.last() == Some(&0));
        app.handle(r#"{"type":"select_race","id":"laps-10"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        // Each lane gets power from the device that has its relay.
        wait_for_legacy_due(&board["/dev/ttyACM0"], |b| b.outputs.last() == Some(&0b100));
        wait_for_legacy_due(&board["/dev/ttyACM1"], |b| {
            b.outputs.last() == Some(&0b1000)
        });
        fake_pass(&board["/dev/ttyACM0"], 0);
        wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 1);
        app.links().stop();
    }

    #[test]
    fn a_device_that_warns_does_not_pause_the_race_but_one_that_pauses_does() {
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        choose_three_dues_track(&app, &folder);
        let board = boards_by_port(&boards, 3);
        wait_for_status(&app, all_connected);
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        wait_for_snapshot(&app, |s| s["state"] == "running");

        board["/dev/ttyACM2"].lock().unwrap().unplugged = true;
        wait_for_status(&app, |s| s["devices"][2]["state"] == "failed");
        assert_eq!(snapshot(&app)["state"], "running");

        board["/dev/ttyACM1"].lock().unwrap().unplugged = true;
        wait_for_snapshot(&app, |s| s["state"] == "paused");
        assert_eq!(status(&app)["devices"][1]["error"], "lost");
        app.links().stop();
    }

    #[test]
    fn a_connector_test_takes_only_the_device_it_tests() {
        use crate::connector_test::{ConnectorTest, TestSpec, TestTiming};
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        choose_three_dues_track(&app, &folder);
        boards_by_port(&boards, 3);
        wait_for_status(&app, all_connected);
        let test = ConnectorTest::new(
            app.links().clone(),
            crate::connector_test::tests::fake_legacy_due_test_opener(),
            TestTiming::default(),
        );
        let states = |status: &Value| -> Vec<String> {
            status["devices"]
                .as_array()
                .unwrap()
                .iter()
                .map(|device| device["state"].as_str().unwrap().to_owned())
                .collect()
        };
        let spec = |port: &str| TestSpec::Hardware {
            device: crate::connector::Device::LegacyDue(port.into()),
        };

        // The relays' device pauses the race when it fails, so nothing
        // starts while it is tested.
        test.start(spec("/dev/ttyACM1"), false, None).unwrap();
        let status = wait_for_status(&app, |s| s["devices"][1]["state"] == "testing");
        assert_eq!(states(&status), ["connected", "testing", "connected"]);
        assert_eq!(
            app.handle(r#"{"type":"start"}"#, STAFF),
            Err(ErrorCode::NotConnected)
        );
        test.stop().unwrap();
        wait_for_status(&app, all_connected);

        // The lights' device only warns: the race may start without it.
        test.start(spec("/dev/ttyACM2"), false, None).unwrap();
        let status = wait_for_status(&app, |s| s["devices"][2]["state"] == "testing");
        assert_eq!(states(&status), ["connected", "connected", "testing"]);
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        test.stop().unwrap();

        // A simulator of its own takes no device.
        test.start(
            TestSpec::Simulator {
                lanes: 2,
                options: slotpilot_cc_sim::SimOptions::default(),
            },
            false,
            None,
        )
        .unwrap();
        assert_eq!(
            states(&wait_for_status(&app, all_connected)),
            ["connected"; 3]
        );
        test.stop().unwrap();
        app.links().stop();
    }

    #[test]
    fn a_device_renamed_by_another_track_stays_connected() {
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        choose_three_dues_track(&app, &folder);
        boards_by_port(&boards, 3);
        wait_for_status(&app, all_connected);
        // The same controllers, the relays as "power" and without the
        // lights.
        let renamed = THREE_DUES_TRACK
            .replace("\"Three devices\"", "\"Renamed\"")
            .replace("\"relays\"", "\"power\"")
            .replace(
                r#"{"id": "lights", "name": "Lights", "on_failure": "warn",
             "connection": {"kind": "legacy_arduino_due", "port": "/dev/ttyACM2"},
             "start_lights": [{"kind": "outputs",
                               "red": [{"output": 1, "on": "high"}, {"output": 2, "on": "high"},
                                       {"output": 3, "on": "high"}, {"output": 4, "on": "high"},
                                       {"output": 5, "on": "high"}]}]}"#,
                "",
            )
            .replace(
                r#""port": "/dev/ttyACM1"}},"#,
                r#""port": "/dev/ttyACM1"}}"#,
            );
        fs::write(folder.path().join("tracks/renamed.json"), renamed).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"renamed"}"#, STAFF)
            .unwrap();
        let status = wait_for_status(&app, |s| s["devices"].as_array().unwrap().len() == 2);
        assert_eq!(status["devices"][1]["id"], "power");
        assert!(all_connected(&status));
        // Neither is opened again.
        assert!(boards.recv_timeout(Duration::from_millis(300)).is_err());
        app.links().stop();
    }

    /// `track`, then the same devices with `from` named `to`, chosen and
    /// connected without any of them opened again.
    fn renamed_track(
        track: &str,
        (from, to): (&str, &str),
        before: impl FnOnce(&App, &std::collections::HashMap<String, Board>),
    ) -> (App, TempDir, std::collections::HashMap<String, Board>) {
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        let renamed = track
            .replace("\"Three devices\"", "\"Renamed\"")
            .replace(&format!("\"{from}\""), &format!("\"{to}\""));
        fs::write(folder.path().join("tracks/three.json"), track).unwrap();
        fs::write(folder.path().join("tracks/renamed.json"), renamed).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
            .unwrap();
        let board = boards_by_port(&boards, 3);
        wait_for_status(&app, all_connected);
        before(&app, &board);
        app.handle(r#"{"type":"select_track","id":"renamed"}"#, STAFF)
            .unwrap();
        assert!(boards.recv_timeout(Duration::from_millis(100)).is_err());
        (app, folder, board)
    }

    #[test]
    fn a_renamed_device_that_warns_still_does_not_pause_the_race() {
        let (app, _folder, board) = renamed_track(THREE_DUES_TRACK, ("lights", "lamps"), |_, _| {});
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        board["/dev/ttyACM2"].lock().unwrap().unplugged = true;
        wait_for_status(&app, |s| s["devices"][2]["state"] == "failed");
        // Time for the loss to reach the race.
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(snapshot(&app)["state"], "running");
        app.links().stop();
    }

    #[test]
    fn passes_of_a_renamed_device_stay_on_the_main_devices_clock() {
        // Lane 2's sensor is on the relays' device, whose clock is far
        // ahead of the main device's from the start: one that jumped while
        // connected could leave the matching a sample from before.
        let track = THREE_DUES_TRACK
            .replace(
                r#""sensor": {"device": "due", "input": 2"#,
                r#""sensor": {"device": "relays", "input": 2"#,
            )
            .replace("/dev/ttyACM1", "/dev/ttyACM1-ahead");
        assert_ne!(track, THREE_DUES_TRACK);
        let (app, _folder, board) = renamed_track(&track, ("relays", "power"), |_, _| {});
        let deadline = Instant::now() + Duration::from_secs(20);
        while app.handle(r#"{"type":"start"}"#, STAFF).is_err() {
            assert!(Instant::now() < deadline, "not ready: {}", status(&app));
            app.sync_clocks();
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(200));
        fake_pass(&board["/dev/ttyACM1-ahead"], 1);
        let snapshot = wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 1);
        assert_eq!(snapshot["standings"][0]["lane"], 1);
        let lap = snapshot["standings"][0]["last_lap_ms"].as_u64().unwrap();
        assert!(lap < 10_000, "lap of {lap} ms");
        app.links().stop();
    }

    #[test]
    fn switching_the_last_chaos_switch_off_resumes_only_when_race_control_could() {
        use slotpilot_cc_legacy::due::fake::IDLE;
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        // A switch on the relays' device; the main device stays lost.
        let track = THREE_DUES_TRACK
            .replacen(
                r#""lanes": ["#,
                r#""chaos_buttons": [{"device": "relays", "input": 7, "active": "low",
                                      "kind": "switch"}],
        "lanes": ["#,
                1,
            )
            .replace("/dev/ttyACM0", "/dev/ttyACM0-once");
        fs::write(folder.path().join("tracks/three.json"), track).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
            .unwrap();
        let board = boards_by_port(&boards, 3);
        wait_for_status(&app, all_connected);
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        wait_for_snapshot(&app, |s| s["state"] == "running");
        let switch = |on: bool| {
            let inputs = if on { IDLE & !(1 << 6) } else { IDLE };
            board["/dev/ttyACM1"].lock().unwrap().event(inputs);
        };
        switch(true);
        wait_for_snapshot(&app, |s| s["state"] == "paused");
        switch(false);
        wait_for_snapshot(&app, |s| s["state"] == "running");

        // The main device is lost during the switch's pause.
        switch(true);
        wait_for_snapshot(&app, |s| s["state"] == "paused");
        board["/dev/ttyACM0-once"].lock().unwrap().unplugged = true;
        wait_for_status(&app, |s| s["devices"][0]["state"] == "failed");
        switch(false);
        wait_for_snapshot(&app, |s| s["chaos_switches"] == json!([]));
        // Time for a resume to reach the race.
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(snapshot(&app)["state"], "paused");
        assert_eq!(
            app.handle(r#"{"type":"resume"}"#, STAFF),
            Err(ErrorCode::NotConnected)
        );
        app.links().stop();
    }

    #[test]
    fn switching_the_last_chaos_switch_off_resumes_no_race_during_a_firmware_update() {
        let (app, events, folder) = app();
        fs::write(folder.path().join("tracks/switch.json"), SWITCH_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"switch"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"sim_chaos","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        assert_eq!(snapshot(&app)["state"], "paused");
        app.firmware_updating().store(true, Ordering::SeqCst);
        app.handle(r#"{"type":"sim_chaos","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        let shown = snapshot(&app);
        assert_eq!(shown["chaos_switches"], json!([]));
        assert_eq!(shown["state"], "paused");
        app.firmware_updating().store(false, Ordering::SeqCst);
        app.handle(r#"{"type":"resume"}"#, STAFF).unwrap();
    }

    #[test]
    fn a_chaos_switch_on_while_its_device_is_renamed_can_be_switched_off() {
        use slotpilot_cc_legacy::due::fake::IDLE;
        let track = THREE_DUES_TRACK.replacen(
            r#""lanes": ["#,
            r#""chaos_buttons": [{"device": "relays", "input": 7, "active": "low",
                                  "kind": "switch"}],
        "lanes": ["#,
            1,
        );
        assert_ne!(track, THREE_DUES_TRACK);
        let (app, _folder, board) = renamed_track(&track, ("relays", "power"), |app, board| {
            board["/dev/ttyACM1"]
                .lock()
                .unwrap()
                .event(IDLE & !(1 << 6));
            wait_for_snapshot(app, |s| s["chaos_switches"] == json!([null]));
        });
        assert_eq!(snapshot(&app)["chaos_switches"], json!([null]));
        board["/dev/ttyACM1"].lock().unwrap().event(IDLE);
        wait_for_snapshot(&app, |s| s["chaos_switches"] == json!([]));
        app.links().stop();
    }

    #[test]
    fn start_waits_for_the_main_and_pausing_devices_but_not_for_one_that_warns() {
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        // Nothing answers where the relays should be.
        let track = THREE_DUES_TRACK.replace("/dev/ttyACM1", "missing");
        fs::write(folder.path().join("tracks/three.json"), track).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
            .unwrap();
        boards_by_port(&boards, 2);
        wait_for_status(&app, |s| {
            s["devices"][0]["state"] == "connected"
                && s["devices"][1]["state"] == "failed"
                && s["devices"][2]["state"] == "connected"
        });
        assert_eq!(
            app.handle(r#"{"type":"start"}"#, STAFF),
            Err(ErrorCode::NotConnected)
        );
        // Relays are switched for a test only where their device is there.
        assert_eq!(app.set_lane_power(0, false), Ok(()));
        assert_eq!(
            app.set_lane_power(1, false),
            Err(PowerTestError::NotConnected)
        );

        // Nothing answers where the lights should be: a run starts all the
        // same.
        let track = THREE_DUES_TRACK.replace("/dev/ttyACM2", "missing");
        fs::write(folder.path().join("tracks/three.json"), track).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        boards_by_port(&boards, 1);
        wait_for_status(&app, |s| {
            s["devices"][1]["state"] == "connected" && s["devices"][2]["state"] == "failed"
        });
        assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
        app.links().stop();
    }

    #[test]
    fn start_waits_for_a_device_refused_for_its_wiring() {
        let (app, _events, folder) = app();
        // The lights' board has too few outputs for its lamps.
        let track = THREE_DUES_TRACK.replacen("/dev/ttyACM2", "/dev/small", 1);
        fs::write(folder.path().join("tracks/three.json"), track).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
            .unwrap();
        let boards = spawn_fake_dues(&app);
        boards_by_port(&boards, 3);
        let status = wait_for_status(&app, |s| {
            s["devices"][0]["state"] == "connected"
                && s["devices"][1]["state"] == "connected"
                && s["devices"][2]["state"] == "failed"
        });
        assert_eq!(status["devices"][2]["error"], "wiring");
        assert_eq!(
            app.handle(r#"{"type":"start"}"#, STAFF),
            Err(ErrorCode::NotConnected)
        );
        app.links().stop();
    }

    #[test]
    fn start_waits_until_devices_with_timing_inputs_are_synced() {
        let (app, _events, folder) = app();
        // Lane 2's sensor is on the relays' board.
        let track = THREE_DUES_TRACK.replacen(
            r#""sensor": {"device": "due", "input": 2"#,
            r#""sensor": {"device": "relays", "input": 2"#,
            1,
        );
        fs::write(folder.path().join("tracks/three.json"), track).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
            .unwrap();
        let boards = spawn_fake_dues(&app);
        boards_by_port(&boards, 3);
        let connected = wait_for_status(&app, all_connected);
        assert_eq!(connected["devices"][1]["timing_inputs"], true);
        assert_eq!(connected["devices"][1]["clock"], "syncing");
        assert_eq!(
            app.handle(r#"{"type":"start"}"#, STAFF),
            Err(ErrorCode::NotConnected)
        );
        // The lights' device has no timing inputs, so its clock does not
        // hold the start.
        assert_eq!(connected["devices"][2]["timing_inputs"], false);
        let deadline = Instant::now() + Duration::from_secs(10);
        while status(&app)["devices"][1]["clock"] != "synced" {
            assert!(Instant::now() < deadline, "not synced: {}", status(&app));
            app.sync_clocks();
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(status(&app)["devices"][1]["accuracy_ms"].as_u64().is_some());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.links().stop();
    }

    #[test]
    fn race_events_follow_the_snapshot_to_every_browser() {
        let (app, _events, _folder) = app();
        let mut updates = app.subscribe();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        let first: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(first["type"], "snapshot");
        let second: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(
            second,
            json!({"type": "announcements", "events": [{"kind": "race_started"}]})
        );
        // Nothing new happened: only the snapshot.
        app.tick();
        let third: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(third["type"], "snapshot");
        assert!(updates.try_recv().is_err());
    }

    #[test]
    fn passes_send_no_probe_until_an_administrator_switches_measuring_on() {
        let (app, _events, _folder) = app();
        assert!(!app.diagnostics().latency_on);
        let mut updates = app.subscribe();
        let at = app.session().devices().now();
        app.main_event(TrackEvent::Pass { lane: 1, at });
        let first: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(first["type"], "snapshot");
        assert!(updates.try_recv().is_err());

        // Switched off again, answers to the probes sent meanwhile no
        // longer count.
        app.set_latency(true);
        assert!(app.diagnostics().latency_on);
        app.main_event(TrackEvent::Pass { lane: 1, at });
        let _snapshot = updates.try_recv().unwrap();
        let probe: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        app.set_latency(false);
        let ack = json!({"type": "probe_ack", "id": probe["id"], "display": "tv"}).to_string();
        app.handle(&ack, None).unwrap();
        assert!(app.diagnostics().latency.is_empty());
        assert!(!app.diagnostics().latency_on);
    }

    #[test]
    fn a_pass_is_followed_by_a_probe_that_browsers_answer() {
        let (app, _events, _folder) = app();
        app.set_latency(true);
        let mut updates = app.subscribe();
        let at = app.session().devices().now();
        app.main_event(TrackEvent::Pass { lane: 1, at });
        let first: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(first["type"], "snapshot");
        let probe: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(probe["type"], "probe");
        let id = probe["id"].as_u64().unwrap();
        // Other changes send no probe.
        app.tick();
        let _snapshot = updates.try_recv().unwrap();
        assert!(updates.try_recv().is_err());

        // Any browser answers, also without a login.
        let ack = json!({"type": "probe_ack", "id": id, "display": "tv"}).to_string();
        app.handle(&ack, None).unwrap();
        let latency = app.diagnostics().latency;
        assert_eq!(latency.len(), 1);
        assert_eq!(latency[0].display, "tv");
        assert_eq!(latency[0].count, 1);
        assert_eq!(latency[0].last.lane, 1);
        // An unknown probe changes nothing and is no error.
        let unknown = json!({"type": "probe_ack", "id": id + 7, "display": "tv"}).to_string();
        app.handle(&unknown, None).unwrap();
        assert_eq!(app.diagnostics().latency[0].count, 1);

        app.clear_latency();
        assert!(app.diagnostics().latency.is_empty());
    }

    /// The messages sent so far that are replays, as JSON.
    fn replays(updates: &mut broadcast::Receiver<String>) -> Vec<Value> {
        std::iter::from_fn(|| updates.try_recv().ok())
            .map(|text| serde_json::from_str::<Value>(&text).unwrap())
            .filter(|message| message["type"] == "replay")
            .collect()
    }

    #[test]
    fn race_control_replays_a_saved_run_on_every_display_until_a_run_starts() {
        let (app, _events, _folder) = app();
        app.handle(r#"{"type":"start","name":"Club race"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
            .unwrap();
        // A replay waits until no run is under way.
        let id = {
            app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
            app.roster().db().results().unwrap()[0].id.0
        };
        let start = json!({"type": "replay_start", "result": id}).to_string();
        assert_eq!(app.handle(&start, None), Err(ErrorCode::Unauthorized));
        assert_eq!(
            app.handle(r#"{"type":"replay_start","result":999}"#, STAFF),
            Err(ErrorCode::UnknownResult)
        );
        assert_eq!(
            app.handle(r#"{"type":"replay_control","speed":2}"#, STAFF),
            Err(ErrorCode::NotAllowed)
        );
        let mut updates = app.subscribe();
        app.handle(&start, STAFF).unwrap();
        let sent = replays(&mut updates);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["replay"]["result"], id);
        assert_eq!(sent[0]["replay"]["scope"], "all");
        assert_eq!(sent[0]["replay"]["name"], "Club race");
        assert_eq!(sent[0]["replay"]["snapshot"]["kind"], "race");
        // A display connecting now gets it too.
        assert_eq!(app.feed().pending.len(), 3);
        app.handle(r#"{"type":"replay_control","speed":3}"#, STAFF)
            .expect_err("1, 2, 4 or 8");
        app.handle(
            r#"{"type":"replay_control","speed":8,"paused":true}"#,
            STAFF,
        )
        .unwrap();
        let sent = replays(&mut updates);
        assert_eq!(sent[0]["replay"]["speed"], 8);
        assert_eq!(sent[0]["replay"]["paused"], true);
        // Back to setup keeps it; the start ends it at once.
        app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
        assert!(app.replay.lock_or_recover().is_some());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        let sent = replays(&mut updates);
        assert_eq!(sent.last().unwrap()["replay"], Value::Null);
        assert!(app.replay.lock_or_recover().is_none());
        // Not while a run is under way.
        assert_eq!(app.handle(&start, STAFF), Err(ErrorCode::NotAllowed));
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        app.handle(&start, STAFF).unwrap();
        app.handle(r#"{"type":"replay_stop"}"#, STAFF).unwrap();
        assert_eq!(replays(&mut updates).last().unwrap()["replay"], Value::Null);
    }

    #[test]
    fn a_start_names_its_run() {
        let (app, _events, _folder) = app();
        let db = || app.roster().db();
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        let long = format!(r#"{{"type":"start","name":"{}"}}"#, "x".repeat(61));
        assert_eq!(app.handle(&long, STAFF), Err(ErrorCode::Invalid));
        assert!(app.in_setup());
        app.handle(r#"{"type":"start","name":"  Club practice "}"#, STAFF)
            .unwrap();
        let run = app.run_id().unwrap();
        assert_eq!(
            db().run_name(&run).unwrap().as_deref(),
            Some("Club practice")
        );
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let results = db().results().unwrap();
        assert_eq!(results[0].name.as_deref(), Some("Club practice"));
        // Discarded, the run takes its name along.
        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        assert_eq!(db().run_name(&run).unwrap(), None);
        // A start without a name names nothing once the name of the next
        // run is taken away.
        app.handle(r#"{"type":"name_next_run","name":""}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start","name":"  "}"#, STAFF)
            .unwrap();
        let next = app.run_id().unwrap();
        assert_ne!(next, run);
        assert_eq!(db().run_name(&next).unwrap(), None);
    }

    #[test]
    fn the_name_of_the_next_run_is_shared_with_every_display() {
        let (app, _events, _folder) = app();
        let db = || app.roster().db();
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        let name = r#"{"type":"name_next_run","name":"  Club practice "}"#;
        assert_eq!(app.handle(name, None), Err(ErrorCode::Unauthorized));
        let long = format!(r#"{{"type":"name_next_run","name":"{}"}}"#, "x".repeat(61));
        assert_eq!(app.handle(&long, STAFF), Err(ErrorCode::Invalid));
        assert_eq!(snapshot(&app).get("next_run_name"), None);
        let mut updates = app.subscribe();
        app.handle(name, STAFF).unwrap();
        let sent: Vec<Value> = std::iter::from_fn(|| updates.try_recv().ok())
            .map(|text| serde_json::from_str::<Value>(&text).unwrap())
            .filter(|message| message["type"] == "snapshot")
            .collect();
        assert_eq!(sent.last().unwrap()["next_run_name"], "Club practice");

        // A start without a name of its own, as the buttons over a race
        // view give it, names the run with it.
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        let run = app.run_id().unwrap();
        assert_eq!(
            db().run_name(&run).unwrap().as_deref(),
            Some("Club practice")
        );
        assert_eq!(snapshot(&app)["next_run_name"], "Club practice");
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
        assert_eq!(snapshot(&app).get("next_run_name"), None);

        // A start's own name wins and becomes the name of the next run.
        app.handle(r#"{"type":"name_next_run","name":"Warm-up"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start","name":"Final"}"#, STAFF)
            .unwrap();
        let run = app.run_id().unwrap();
        assert_eq!(db().run_name(&run).unwrap().as_deref(), Some("Final"));
        assert_eq!(snapshot(&app)["next_run_name"], "Final");
        // One refused keeps the name as it was.
        assert_eq!(
            app.handle(r#"{"type":"start","name":"Other"}"#, STAFF),
            Err(ErrorCode::NotAllowed)
        );
        assert_eq!(snapshot(&app)["next_run_name"], "Final");
        // Taken away with nothing in it, also while a run is under way.
        app.handle(r#"{"type":"name_next_run"}"#, STAFF).unwrap();
        assert_eq!(snapshot(&app).get("next_run_name"), None);
        assert_eq!(db().run_name(&run).unwrap().as_deref(), Some("Final"));
    }

    #[test]
    fn the_name_of_the_next_run_survives_a_restart_of_the_service() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        app.handle(r#"{"type":"name_next_run","name":"Club race"}"#, STAFF)
            .unwrap();
        drop(app);
        let (app, _events) = app_on(&folder, db.clone());
        assert_eq!(snapshot(&app)["next_run_name"], "Club race");
        app.handle(r#"{"type":"name_next_run","name":""}"#, STAFF)
            .unwrap();
        drop(app);
        let (app, _events) = app_on(&folder, db);
        assert_eq!(snapshot(&app).get("next_run_name"), None);
    }

    #[test]
    fn finished_runs_are_saved_and_discarded_ones_deleted() {
        let (app, _events, _folder) = app();
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let results = app.roster().db().results().unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(
            results[0].result.kind,
            slotpilot_store::ResultKind::Practice
        );
        // Discarding the ended practice throws its result away.
        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        assert!(app.roster().db().results().unwrap().is_empty());
    }

    #[test]
    fn the_session_learns_the_track_record_from_the_saved_results() {
        let (app, _events, _folder) = app();
        app.publish();
        assert_eq!(app.session().wants_track_record(), None);
        assert_eq!(app.session().track_record_ms(), None);
        // A practice on the chosen track, saved as it ends, with laps.
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let mut saved = app.roster().db().results().unwrap().remove(0);
        saved.result.entries.push(slotpilot_store::ResultEntry {
            reaction_s: None,
            start_gap_s: None,
            levels: None,
            shared_place: None,
            knocked_out: None,
            tires: None,
            position: 1,
            lane: Some(1),
            driver: None,
            car: None,
            laps: 2,
            time_s: None,
            best_lap_s: Some(3.456),
            penalty_s: 0.0,
            finished: false,
            heats: None,
            lap_times_s: vec![4.0, 3.456],
            timed_laps: Vec::new(),
            laps_deducted: 0,
            disqualified: false,
            lap_timing: Vec::new(),
            scale: None,
            pit_stops: Vec::new(),
            team: None,
            drivers: Vec::new(),
            driver_changes: Vec::new(),
            lap_drivers: Vec::new(),
        });
        app.roster()
            .db()
            .update_result(saved.id, &saved.result)
            .unwrap();
        // The session asks again after a result was saved or another track
        // was chosen.
        app.session().set_track_record("elsewhere", None);
        app.publish();
        assert_eq!(app.session().track_record_ms(), Some(3_456));
    }

    #[test]
    fn a_race_saved_goes_to_the_series_chosen_and_shows_its_table() {
        use slotpilot_store::{PointsScheme, RoundInput, SeriesId, SeriesInput};
        let (app, events, _folder) = app();
        let anna = add_driver(&app, "Anna");
        let (series, round) = {
            let db = app.roster().db();
            let series = db
                .create_series(&SeriesInput {
                    name: "Cup".to_owned(),
                    scheme: PointsScheme::f1(),
                    ..SeriesInput::default()
                })
                .unwrap();
            let round = db
                .add_round(SeriesId(series.id), &RoundInput::default())
                .unwrap();
            (series.id, round.0)
        };
        app.set_series_choice(Some(SeriesChoice {
            series,
            round: Some(round),
        }));
        assert_eq!(
            snapshot(&app)["series_choice"],
            json!({"series": series, "round": round})
        );
        let assign = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
        app.handle(&assign.to_string(), STAFF).unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        for lane in [0, 0] {
            let pass = json!({"type": "sim_pass", "lane": lane});
            app.handle(&pass.to_string(), STAFF).unwrap();
            app.main_event(events.try_recv().unwrap());
        }
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let last = snapshot(&app);
        assert_eq!(last["state"], "over");
        let table = &last["podium"]["series"];
        assert_eq!(table["name"], "Cup");
        assert_eq!(table["kind"], "drivers");
        assert_eq!(table["round_number"], 1);
        assert_eq!(table["rows"][0]["name"], "Anna");
        assert_eq!(table["rows"][0]["points"], 25);
        assert_eq!(table["rows"][0]["gained"], 25);
        // The round chosen has its race: the next result goes to the next.
        assert_eq!(
            last["series_choice"],
            json!({"series": series, "round": null})
        );
        assert_eq!(app.series_choice().unwrap().round, None);
        let rounds = app
            .roster()
            .db()
            .series(SeriesId(series))
            .unwrap()
            .unwrap()
            .rounds;
        assert!(rounds[0].race.is_some());
    }

    #[test]
    fn the_messages_match_the_specification() {
        let (app, events, _folder) = app();
        let mut updates = app.subscribe();
        let anna = add_driver(&app, "Anna");
        let assign = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
        app.handle(&assign.to_string(), STAFF).unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        for lane in [0, 1, 0, 1] {
            let pass = json!({"type": "sim_pass", "lane": lane});
            app.handle(&pass.to_string(), STAFF).unwrap();
            app.main_event(events.try_recv().unwrap());
        }
        let penalty = json!({"type": "give_penalty", "lane": 0, "name": "Pushing",
                             "penalty": {"kind": "time", "time_ms": 5000}});
        app.handle(&penalty.to_string(), STAFF).unwrap();
        let correction = json!({"type": "correct", "lane": 1,
                                "correction": {"kind": "adjust_laps", "laps": 1}});
        app.handle(&correction.to_string(), STAFF).unwrap();
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();

        let mut messages: Vec<Value> = std::iter::from_fn(|| updates.try_recv().ok())
            .map(|text| serde_json::from_str(&text).unwrap())
            .collect();
        messages.push(snapshot(&app));
        messages.push(status(&app));
        messages.push(serde_json::from_str(&error_json(ErrorCode::NotAllowed)).unwrap());
        let last = messages
            .iter()
            .rev()
            .find(|m| m["type"] == "snapshot")
            .unwrap();
        assert_eq!(last["state"], "over");
        assert!(last["podium"].is_object(), "{last}");
        assert!(messages.iter().any(|m| m["type"] == "announcements"));
        let schema = json!({"$ref": "#/components/schemas/ServerMessage"});
        for message in &messages {
            crate::openapi::assert_matches(schema.clone(), message);
        }
    }

    #[test]
    fn changes_from_many_threads_reach_the_journal_and_the_browsers_in_order() {
        let (app, _events, _folder) = app();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        let mut updates = app.subscribe();
        let watcher = std::thread::spawn(move || {
            // The penalties each snapshot shows: never fewer than before.
            let mut shown = Vec::new();
            loop {
                match updates.blocking_recv() {
                    Ok(text) => {
                        let message: Value = serde_json::from_str(&text).unwrap();
                        if message["type"] == "snapshot" {
                            shown.push(message["penalties"].as_array().unwrap().len());
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return shown,
                }
            }
        });
        let threads: Vec<_> = (0..6)
            .map(|thread| {
                let app = app.clone();
                std::thread::spawn(move || {
                    for n in 0..20 {
                        let penalty = json!({"type": "give_penalty", "lane": thread % 2,
                            "name": format!("{thread}-{n}"),
                            "penalty": {"kind": "time", "time_ms": 1000}});
                        app.handle(&penalty.to_string(), STAFF).unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        // In the order the session gave them.
        let given: Vec<String> = snapshot(&app)["penalties"]
            .as_array()
            .unwrap()
            .iter()
            .map(|penalty| penalty["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(given.len(), 120);
        let journaled: Vec<String> = app
            .roster()
            .db()
            .journal()
            .unwrap()
            .iter()
            .map(|entry| serde_json::from_str::<Value>(entry).unwrap())
            .filter(|entry| entry["type"] == "penalty")
            .map(|entry| entry["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(journaled, given);
        drop(app);
        let shown = watcher.join().unwrap();
        assert!(
            shown.is_sorted(),
            "a snapshot showed fewer penalties than one before it: {shown:?}"
        );
        assert_eq!(shown.last(), Some(&120));
    }

    #[test]
    fn a_race_survives_a_restart_of_the_service() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, events) = app_on(&folder, db.clone());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"sim_pass","lane":1}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        app.tick();
        assert!(db.lock().unwrap().journal().unwrap().len() >= 4);
        assert!(db.lock().unwrap().journal_clock().unwrap().is_some());
        drop(app);

        let (app, _events) = app_on(&folder, db.clone());
        let offer = &status(&app)["recovery"];
        assert_eq!(offer["kind"], "race");
        assert_eq!(
            app.handle(r#"{"type":"recover_run"}"#, None),
            Err(ErrorCode::Unauthorized)
        );
        app.handle(r#"{"type":"recover_run"}"#, STAFF).unwrap();
        assert_eq!(snapshot(&app)["state"], "paused");
        assert_eq!(status(&app)["recovery"], Value::Null);
        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        assert!(db.lock().unwrap().journal().unwrap().is_empty());

        // Nothing to continue: no question.
        let (app, _events) = app_on(&folder, db);
        assert_eq!(status(&app)["recovery"], Value::Null);
    }

    #[test]
    fn a_result_lost_after_the_journal_was_written_is_saved_on_the_next_start() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, events) = app_on(&folder, db.clone());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"sim_pass","lane":1}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let saved = db.lock().unwrap().results().unwrap();
        assert_eq!(saved.len(), 1);
        drop(app);

        // Saved before the service stopped: kept as it is.
        let (app, _events) = app_on(&folder, db.clone());
        assert_eq!(status(&app)["recovery"], Value::Null);
        let results = db.lock().unwrap().results().unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, saved[0].id);
        drop(app);

        // As if the service had stopped between the journal and the result.
        let (app, events) = app_on(&folder, db.clone());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let run = app.run_id().unwrap();
        let lost = db
            .lock()
            .unwrap()
            .run_results(&run)
            .unwrap()
            .remove(0)
            .result;
        db.lock().unwrap().delete_run(&run).unwrap();
        drop(app);

        let (app, _events) = app_on(&folder, db.clone());
        assert_eq!(status(&app)["recovery"], Value::Null);
        let results = db.lock().unwrap().run_results(&run).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].result.entries, lost.entries);
        assert!(db.lock().unwrap().journal().unwrap().is_empty());
        assert_eq!(db.lock().unwrap().results().unwrap().len(), 2);
        drop(app);
    }

    #[test]
    fn a_penalty_lost_after_the_journal_was_written_is_saved_on_the_next_start() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, events) = app_on(&folder, db.clone());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let run = app.run_id().unwrap();
        let unpenalized = db.lock().unwrap().run_results(&run).unwrap().remove(0);
        // A penalty after the end saves the result again.
        let penalty = json!({"type": "give_penalty", "lane": 0, "name": "Pushing",
                             "penalty": {"kind": "time", "time_ms": 5000}});
        app.handle(&penalty.to_string(), STAFF).unwrap();
        let penalized = db.lock().unwrap().run_results(&run).unwrap().remove(0);
        assert_eq!(penalized.result.penalties.len(), 1);
        // As if the service had stopped between the journal and the result.
        db.lock()
            .unwrap()
            .update_result(unpenalized.id, &unpenalized.result)
            .unwrap();
        drop(app);

        let (app, _events) = app_on(&folder, db.clone());
        let results = db.lock().unwrap().run_results(&run).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, unpenalized.id);
        let penalty = |result: &slotpilot_store::RaceResult| {
            let penalty = &result.penalties[0];
            (penalty.id, penalty.penalty, penalty.name.clone())
        };
        assert_eq!(results[0].result.penalties.len(), 1);
        assert_eq!(penalty(&results[0].result), penalty(&penalized.result));
        drop(app);
    }

    /// An app whose database is a file in `folder`, as in the service.
    pub(crate) fn app_with_db_file(folder: &TempDir) -> (App, Arc<Mutex<Database>>) {
        let path = folder.path().join(db::FILE_NAME);
        let db = Arc::new(Mutex::new(Database::open(&path).unwrap()));
        let (app, _events) = app_on(folder, db.clone());
        (app, db)
    }

    fn driver_names(db: &Mutex<Database>) -> Vec<String> {
        let drivers = db.lock().unwrap().drivers().unwrap();
        drivers
            .into_iter()
            .map(|driver| driver.name.full())
            .collect()
    }

    pub(crate) fn stage(folder: &TempDir, zip: Vec<u8>) -> StagedRestore {
        slotpilot_store::stage_restore(
            folder.path(),
            std::io::Cursor::new(zip),
            &slotpilot_store::Limits::default(),
        )
        .unwrap()
    }

    pub(crate) fn backup(app: &App) -> Vec<u8> {
        app.write_backup(std::io::Cursor::new(Vec::new()), SystemTime::now())
            .unwrap()
            .into_inner()
    }

    #[test]
    fn the_status_tells_of_changed_presets_and_of_a_restore() {
        let folder = tempfile::tempdir().unwrap();
        let (app, _db) = app_with_db_file(&folder);
        let first = app.presets_revision();
        assert_eq!(status(&app)["presets_revision"], json!(first));
        app.presets_changed();
        let changed = app.presets_revision();
        assert_ne!(changed, first);
        assert_eq!(status(&app)["presets_revision"], json!(changed));
        let saved = backup(&app);
        app.restore(stage(&folder, saved), SystemTime::now())
            .unwrap();
        assert_ne!(app.presets_revision(), changed);
        assert_eq!(
            status(&app)["presets_revision"],
            json!(app.presets_revision())
        );
    }

    #[test]
    fn a_backup_is_restored_in_setup_and_the_service_goes_on_with_it() {
        let folder = tempfile::tempdir().unwrap();
        let (app, db) = app_with_db_file(&folder);
        let anna = add_driver(&app, "Anna");
        let message = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
        app.handle(&message.to_string(), STAFF).unwrap();
        let first_race = race_names(&app)[0].clone();
        let zip = backup(&app);

        add_driver(&app, "Bert");
        let message = json!({"type": "assign_lane", "lane": 0, "driver": null, "car": null});
        app.handle(&message.to_string(), STAFF).unwrap();
        let chosen = snapshot(&app)["race_profile"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        rename_race(&app, &chosen, "Renamed");
        fs::create_dir_all(folder.path().join("speech-cache")).unwrap();

        let staged = stage(&folder, zip);
        let mut updates = app.subscribe();
        let safety = app.restore(staged, SystemTime::now()).unwrap();

        assert_eq!(driver_names(&db), ["Anna"]);
        assert!(
            updates.try_recv().is_ok(),
            "the browsers see the restored data"
        );
        let state = snapshot(&app);
        assert_eq!(state["track"]["lanes"][0]["driver"]["name"], "Anna");
        assert!(race_names(&app).contains(&first_race));
        assert!(!race_names(&app).contains(&"Renamed".to_owned()));
        assert!(!folder.path().join("speech-cache").exists());

        // The safety backup holds what was there before.
        assert!(safety.starts_with("backups"));
        let other = tempfile::tempdir().unwrap();
        let before = slotpilot_store::stage_restore(
            other.path(),
            fs::File::open(folder.path().join(&safety)).unwrap(),
            &slotpilot_store::Limits::default(),
        )
        .unwrap();
        before.apply(other.path()).unwrap();
        let old = Database::open(&other.path().join(db::FILE_NAME)).unwrap();
        assert_eq!(old.drivers().unwrap().len(), 2);
    }

    fn choose(app: &App, display: Option<&str>, interface: Option<&str>) {
        let chosen = Appearance {
            display: display.map(str::to_owned),
            interface: interface.map(str::to_owned),
        };
        app.set_appearance(chosen, |_| Ok::<(), slotpilot_store::DbError>(()))
            .unwrap();
    }

    #[test]
    fn a_restored_backup_brings_its_theme_choice_and_a_new_revision() {
        let folder = tempfile::tempdir().unwrap();
        let (app, _db) = app_with_db_file(&folder);
        choose(&app, Some("slotpilot-neon"), None);
        let zip = backup(&app);
        choose(&app, Some("slotpilot-scanner"), Some("slotpilot-neon"));
        let before = status(&app)["appearance"].clone();
        assert_eq!(before["display"], "slotpilot-scanner");

        let mut updates = app.subscribe();
        app.restore(stage(&folder, zip), SystemTime::now()).unwrap();
        let after = status(&app)["appearance"].clone();
        assert_eq!(after["display"], "slotpilot-neon");
        assert_eq!(after["interface"], Value::Null);
        assert_ne!(after["revision"], before["revision"]);
        let told = sent_status(&mut updates).expect("the browsers hear of it");
        assert_eq!(told["appearance"], after);
    }

    /// The last status sent to every browser since the last call.
    fn sent_status(updates: &mut broadcast::Receiver<String>) -> Option<Value> {
        std::iter::from_fn(|| updates.try_recv().ok())
            .map(|text| serde_json::from_str::<Value>(&text).unwrap())
            .filter(|message| message["type"] == "status")
            .last()
    }

    #[test]
    fn the_revision_starts_at_the_start_and_changes_with_each_change_of_the_look() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_millis(1_766_000_000_123);
        assert_eq!(first_revision(start), 1_766_000_000_123);
        let (app, _events, _folder) = app();
        let first = app.appearance().revision;
        app.themes_changed();
        let second = app.appearance().revision;
        assert_ne!(second, first);
        choose(&app, Some("club/colours"), Some("club/night"));
        app.package_deleted("other").unwrap();
        app.package_deleted("clu").unwrap();
        assert_eq!(app.appearance().display.as_deref(), Some("club/colours"));
        let third = app.appearance().revision;
        app.package_deleted("club").unwrap();
        let notice = app.appearance();
        assert_eq!((notice.display, notice.interface), (None, None));
        assert_ne!(notice.revision, third);
        assert_eq!(
            app.roster().db().appearance().unwrap(),
            Appearance::default()
        );
    }

    #[test]
    fn a_backup_is_not_restored_while_something_runs() {
        let folder = tempfile::tempdir().unwrap();
        let (app, db) = app_with_db_file(&folder);
        let zip = backup(&app);
        add_driver(&app, "Bert");
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        let staged = stage(&folder, zip);
        assert!(matches!(
            app.restore(staged, SystemTime::now()),
            Err(RestoreError::NotInSetup)
        ));
        assert_eq!(driver_names(&db), ["Bert"]);
        assert!(!folder.path().join(BACKUPS_FOLDER).exists());
    }

    #[test]
    fn safety_backups_made_in_the_same_second_get_their_own_names() {
        let folder = tempfile::tempdir().unwrap();
        let (app, _db) = app_with_db_file(&folder);
        let now = SystemTime::now();
        let first = app.restore(stage(&folder, backup(&app)), now).unwrap();
        let second = app.restore(stage(&folder, backup(&app)), now).unwrap();
        assert_ne!(first, second);
        assert!(folder.path().join(first).is_file());
        assert!(folder.path().join(second).is_file());
    }

    #[test]
    fn setup_choices_survive_a_restart_of_the_service() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        choose_heats(&app, &folder);
        let anna = add_driver(&app, "Anna");
        let bert = add_driver(&app, "Bert");
        let carl = add_driver(&app, "Carl");
        let set = json!({"type": "set_entrants", "entrants": [
            {"driver": carl, "car": null},
            {"driver": anna, "car": null},
            {"driver": bert, "car": null},
        ]});
        app.handle(&set.to_string(), STAFF).unwrap();
        app.handle(r#"{"type":"set_start_order","order":"manual"}"#, STAFF)
            .unwrap();
        drop(app);

        // Bert was deleted while the service was down.
        let photos = Photos::new(folder.path());
        db.lock()
            .unwrap()
            .delete_driver(DriverId(bert), &photos)
            .unwrap();
        let (app, _events) = app_on(&folder, db.clone());
        let state = snapshot(&app);
        assert_eq!(state["race_profile"]["id"], "heats");
        assert_eq!(state["meeting"]["order"], "manual");
        assert_eq!(entrant_names(&app), ["Carl", "Anna"]);

        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        drop(app);
        let (app, _events) = app_on(&folder, db);
        assert_eq!(snapshot(&app)["kind"], "practice");
    }

    #[test]
    fn a_mini_race_is_set_up_by_race_control_and_survives_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        let set = json!({"type": "set_mini", "mini": {
            "length": {"kind": "time", "duration_s": 120},
            "fuel_per_lap": 4,
            "start_lights": false,
        }});
        assert_eq!(
            app.handle(&set.to_string(), None),
            Err(ErrorCode::Unauthorized)
        );
        app.handle(&set.to_string(), STAFF).unwrap();
        app.handle(r#"{"type":"select_kind","kind":"mini"}"#, STAFF)
            .unwrap();
        let zero = json!({"type": "set_mini", "mini": {"length": {"kind": "laps", "laps": 0}}});
        assert_eq!(
            app.handle(&zero.to_string(), STAFF),
            Err(ErrorCode::Invalid)
        );
        drop(app);

        let (app, _events) = app_on(&folder, db);
        let state = snapshot(&app);
        assert_eq!(state["kind"], "mini");
        assert_eq!(
            state["mode"],
            json!({"kind": "time", "duration_ms": 120_000})
        );
        assert_eq!(state["fuel"], true);
        assert_eq!(status(&app)["mini"]["fuel_per_lap"], 4.0);
    }

    #[test]
    fn speech_settings_reach_every_browser_and_survive_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        assert_eq!(
            status(&app)["speech"],
            json!({"output": "auto", "muted": [], "short": [], "prepare": true, "voices": {}})
        );
        let mut updates = app.subscribe();
        let settings = SpeechSettings {
            output: SpeechOutput::Server,
            muted: ["fastest_lap".to_owned()].into(),
            short: ["finished".to_owned()].into(),
            prepare: false,
            voices: [("de".to_owned(), "espeak-ng".to_owned())].into(),
            ..SpeechSettings::default()
        };
        app.set_speech_settings(settings.clone()).unwrap();
        assert_eq!(app.speech_settings(), settings);
        let sent: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(sent["type"], "status");
        assert_eq!(
            sent["speech"],
            json!({"output": "server", "muted": ["fastest_lap"], "short": ["finished"], "prepare": false,
                   "voices": {"de": "espeak-ng"}})
        );
        drop(app);
        let (app, _events) = app_on(&folder, db);
        assert_eq!(app.speech_settings(), settings);
        assert_eq!(status(&app)["speech"]["output"], "server");
    }

    #[test]
    fn the_track_power_is_switched_when_it_changes() {
        let (app, events, _folder) = app();
        let lanes = snapshot(&app)["track"]["lanes"].as_array().unwrap().len();
        assert_eq!(app.sim.power(), vec![true; lanes]);
        assert_eq!(app.sim.drive(), Some(Drive::Free));
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(app.sim.power(), vec![true; lanes]);
        assert_eq!(app.sim.drive(), Some(Drive::Free));

        // A chaos button stops the track.
        app.handle(r#"{"type":"sim_chaos","lane":1}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        let state = snapshot(&app);
        assert_eq!(state["state"], "paused");
        assert_eq!(state["track_power"], false);
        assert_eq!(app.sim.power(), vec![false; lanes]);
        assert_eq!(app.sim.drive(), Some(Drive::Halted));
        app.handle(r#"{"type":"resume"}"#, STAFF).unwrap();
        assert_eq!(app.sim.drive(), Some(Drive::Free));
        assert_eq!(
            app.handle(r#"{"type":"sim_chaos","lane":0}"#, None),
            Err(ErrorCode::Unauthorized)
        );
    }

    #[test]
    fn a_simulated_chaos_switch_toggles() {
        let (app, events, folder) = app();
        fs::write(folder.path().join("tracks/switch.json"), SWITCH_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"switch"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"sim_chaos","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        let state = snapshot(&app);
        assert_eq!(state["state"], "paused");
        assert_eq!(state["chaos_switches"], json!([0]));
        assert_eq!(
            app.handle(r#"{"type":"resume"}"#, STAFF),
            Err(ErrorCode::ChaosSwitchOn)
        );
        app.handle(r#"{"type":"sim_chaos","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        let state = snapshot(&app);
        assert_eq!(state["state"], "running");
        assert_eq!(state["chaos_switches"], json!([]));
        // Lane 2's chaos input is a button.
        app.handle(r#"{"type":"sim_chaos","lane":1}"#, STAFF)
            .unwrap();
        assert!(matches!(
            events.try_recv().unwrap(),
            TrackEvent::Chaos { lane: Some(1), .. }
        ));
    }

    #[test]
    fn simulated_timing_points_come_in_turn_with_the_speed_trap() {
        let (app, events, folder) = app();
        fs::write(folder.path().join("tracks/timed.json"), TIMED_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"timed"}"#, STAFF)
            .unwrap();
        let sent = || {
            app.handle(r#"{"type":"sim_sector","lane":0}"#, STAFF)
                .unwrap();
            let mut got = Vec::new();
            while let Ok(event) = events.try_recv() {
                got.push(match event {
                    TrackEvent::Sector { sector, .. } => format!("point {sector}"),
                    TrackEvent::SpeedTrap { entered, at, .. } => {
                        // Within 60 to 140 ms, less right after the
                        // clock began.
                        let took = at.since(entered).unwrap().as_millis();
                        assert!(took < 140, "{took}");
                        "trap".to_owned()
                    }
                    other => format!("{other:?}"),
                });
            }
            got
        };
        assert_eq!(sent(), ["point 1", "trap"]);
        assert_eq!(sent(), ["point 2", "trap"]);
        assert_eq!(sent(), ["point 1", "trap"]);
        // A pass at start/finish begins again with timing point 1.
        app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
            .unwrap();
        while events.try_recv().is_ok() {}
        assert_eq!(sent(), ["point 1", "trap"]);
        // Lane 2 has neither.
        app.handle(r#"{"type":"sim_sector","lane":1}"#, STAFF)
            .unwrap();
        assert!(events.try_recv().is_err());
        assert_eq!(
            app.handle(r#"{"type":"sim_sector","lane":2}"#, STAFF),
            Err(ErrorCode::UnknownLane)
        );
        assert_eq!(
            app.handle(r#"{"type":"sim_sector","lane":0}"#, None),
            Err(ErrorCode::Unauthorized)
        );
    }

    /// A simulated track whose lane 1 has two timing points and a speed
    /// trap of sensors.
    const TIMED_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Timed",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05, "timing_points": [{}, {}],
             "speed_trap": {"kind": "sensors", "distance_cm": 40}},
            {"color": "#ef4444", "min_lap_s": 0.05}
        ]
    }"##;

    /// A simulated track whose lane 1 has a chaos switch.
    const SWITCH_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Switch",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "chaos_button": {"device": "sim", "input": 3, "active": "low", "kind": "switch"}},
            {"color": "#ef4444", "min_lap_s": 0.05}
        ]
    }"##;

    /// A simulated track with a relay on lane 1 only.
    const RELAY_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Relays",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "power": {"device": "sim", "output": 3, "on": "high"}},
            {"color": "#ef4444", "min_lap_s": 0.05}
        ]
    }"##;

    #[test]
    fn admins_switch_relays_in_setup_to_test_the_wiring() {
        let (app, _events, folder) = app();
        fs::write(folder.path().join("tracks/relays.json"), RELAY_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"relays"}"#, STAFF)
            .unwrap();
        assert!(app.diagnostics().can_switch);
        assert_eq!(app.set_lane_power(0, false), Ok(()));
        assert_eq!(app.sim.power(), vec![false, true]);
        assert_eq!(app.diagnostics().power, vec![false, true]);
        assert_eq!(app.set_lane_power(1, false), Err(PowerTestError::NoRelay));
        assert_eq!(
            app.set_lane_power(2, false),
            Err(PowerTestError::UnknownLane)
        );
        // Other changes in setup leave the relay as it was switched.
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        assert_eq!(app.sim.power(), vec![false, true]);
        // The start hands the power back to the race.
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(app.sim.power(), vec![true, true]);
        assert!(!app.diagnostics().can_switch);
        assert_eq!(
            app.set_lane_power(0, false),
            Err(PowerTestError::NotInSetup)
        );
    }

    /// The relay goes off as time passes, without another track event, and
    /// comes back with the setup.
    #[test]
    fn the_relay_of_a_finished_lane_goes_off_as_time_passes() {
        let (app, events, folder) = app();
        fs::write(folder.path().join("tracks/relays.json"), RELAY_TRACK).unwrap();
        let mut profile = slotpilot_store::RaceProfile::from_json(
            "off",
            &fs::read_to_string(folder.path().join("races/laps-10.json")).unwrap(),
        )
        .unwrap();
        profile.rules.mode = slotpilot_core::RaceMode::Laps(1);
        profile.start_lights = None;
        profile.lane_off_at_finish = Some(Duration::from_millis(200));
        fs::write(folder.path().join("races/off.json"), profile.to_json()).unwrap();
        for message in [
            r#"{"type":"reload_profiles"}"#,
            r#"{"type":"select_track","id":"relays"}"#,
            r#"{"type":"select_race","id":"off"}"#,
            r#"{"type":"start"}"#,
        ] {
            app.handle(message, STAFF).unwrap();
        }
        std::thread::sleep(Duration::from_millis(80));
        // Where the cars start decides how many passes a lap takes.
        for _ in 0..2 {
            app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
                .unwrap();
            app.main_event(events.try_recv().unwrap());
            std::thread::sleep(Duration::from_millis(80));
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while app.sim.power() != [false, true] {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
            app.tick();
        }
        let state = snapshot(&app);
        assert_eq!(state["state"], "running");
        assert_eq!(state["track_power"], true);
        assert_eq!(state["power_cut"], json!([0]));
        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        assert_eq!(app.sim.power(), vec![true, true]);
    }

    type LedBoard = Arc<Mutex<slotpilot_cc_adalight::fake::FakeState>>;

    /// `app` on a simulated track with an LED light on a fake board, whose
    /// state comes out of the channel each time it is opened.
    fn app_with_led_light(
        change: impl FnOnce(String) -> String,
    ) -> (App, TempDir, std::sync::mpsc::Receiver<LedBoard>) {
        let (app, _events, folder) = app();
        let (sender, boards) = std::sync::mpsc::channel();
        let thread_app = app.clone();
        app.links().spawn_with(move |_id, link| {
            let (app, link) = (thread_app.clone(), link.clone());
            let open = crate::connector::tests::fake_led_opener(sender.clone());
            std::thread::spawn(move || {
                let (sim, simulator) = Simulator::new(SIMULATOR_LANES);
                crate::connector::run(
                    &link,
                    &app,
                    &sim,
                    &simulator.into(),
                    open,
                    Duration::from_millis(50),
                );
            });
        });
        let track = change(crate::connector::tests::led_track().to_json());
        fs::write(folder.path().join("tracks/leds.json"), track).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"leds"}"#, STAFF)
            .unwrap();
        (app, folder, boards)
    }

    fn led_id() -> DeviceId {
        DeviceId::new("leds").unwrap()
    }

    /// Waits until the board's LEDs, in the order they are wired, show
    /// `colors`: `r`, `g`, `y` or `.`.
    fn wait_for_leds(app: &App, board: &LedBoard, colors: &str) {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            app.switch_lights();
            let shown: String =
                board
                    .lock()
                    .unwrap()
                    .frames
                    .last()
                    .map_or_else(String::new, |frame| {
                        frame
                            .iter()
                            .map(|led| match led {
                                [0, 0, 0] => '.',
                                [_, 0, 0] => 'r',
                                [0, _, 0] => 'g',
                                _ => 'y',
                            })
                            .collect()
                    });
            if shown == colors {
                return;
            }
            assert!(Instant::now() < until, "{shown} instead of {colors}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn an_led_light_follows_the_start_and_needs_no_clock() {
        // Even one that pauses the race does not wait for a clock.
        let (app, _folder, boards) = app_with_led_light(|track| {
            let pausing = track.replace("\"on_failure\": \"warn\"", "\"on_failure\": \"pause\"");
            assert_ne!(pausing, track);
            pausing
        });
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        let status = wait_for_status(&app, all_connected);
        assert_eq!(status["devices"][1]["kind"], "adalight");
        assert_eq!(status["devices"][1]["clock"], "none");
        assert_eq!(status["devices"][1]["port"], "COM7");
        assert_eq!(status["devices"][0]["start_lights"], json!([]));
        assert_eq!(
            status["devices"][1]["start_lights"],
            json!([{"type": "f1", "lamps": ["red_1", "red_2", "green", "yellow"]}])
        );
        let device = &app.diagnostics().devices[1];
        assert_eq!((device.clock_ms, device.test_lamp), (None, None));
        let info = device.info.as_ref().unwrap();
        assert_eq!(info.firmware.as_deref(), Some("WLED 0.15.0"));
        wait_for_leds(&app, &board, "......");
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        wait_for_snapshot(&app, |s| s["state"] == "running");
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.links().stop();
    }

    #[test]
    fn the_lamps_of_an_led_light_are_tested_in_setup_only() {
        let (app, _folder, boards) = app_with_led_light(|track| track);
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, all_connected);
        assert!(app.diagnostics().can_test_lamps);
        let lamp = || app.diagnostics().devices[1].test_lamp;
        for (test, colors) in [
            (Some(LampDto::Red1), "...r.."),
            (Some(LampDto::Red2), "....r."),
            (Some(LampDto::Red3), "......"),
            (Some(LampDto::Green), "..gg.."),
            (Some(LampDto::Yellow), "y....."),
            (None, "......"),
        ] {
            assert_eq!(app.test_lamp(&led_id(), test), Ok(()));
            wait_for_leds(&app, &board, colors);
            assert_eq!(lamp(), test);
        }
        // Other changes in setup leave the lamp lit.
        app.test_lamp(&led_id(), Some(LampDto::Green)).unwrap();
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        assert_eq!(lamp(), Some(LampDto::Green));
        assert_eq!(
            app.test_lamp(&DeviceId::new("sim").unwrap(), None),
            Err(LampTestError::Unsupported)
        );
        // The start hands the lights back to the race.
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(lamp(), None);
        assert!(!app.diagnostics().can_test_lamps);
        assert_eq!(
            app.test_lamp(&led_id(), Some(LampDto::Green)),
            Err(LampTestError::NotInSetup)
        );
        app.links().stop();
    }

    #[test]
    fn the_ambers_of_a_drag_tree_are_tested_one_by_one() {
        // A drag tree: its one red is the first, three ambers, a green.
        let (app, _folder, boards) = app_with_led_light(|track| {
            let mut track: serde_json::Value = serde_json::from_str(&track).unwrap();
            let light = &mut track["devices"][1]["start_lights"][0];
            light["type"] = json!("drag_tree");
            light["red"] = json!([[1]]);
            light["ambers"] = json!([[2], [3], [5]]);
            light["green"] = json!([4]);
            light.as_object_mut().unwrap().remove("yellow");
            track.to_string()
        });
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, all_connected);
        // Wired: 6 5 4, then 1 2 3.
        for (test, colors) in [
            (Some(LampDto::Red1), "...r.."),
            (Some(LampDto::Amber1), "....y."),
            (Some(LampDto::Amber2), ".....y"),
            (Some(LampDto::Amber3), ".y...."),
            (Some(LampDto::Green), "..g..."),
            (Some(LampDto::Yellow), "......"),
        ] {
            assert_eq!(app.test_lamp(&led_id(), test), Ok(()));
            wait_for_leds(&app, &board, colors);
            assert_eq!(app.diagnostics().devices[1].test_lamp, test);
        }
        let json = serde_json::to_value([LampDto::Amber1, LampDto::Amber3]).unwrap();
        assert_eq!(json, json!(["amber_1", "amber_3"]));
        app.links().stop();
    }

    #[test]
    fn an_unplugged_led_light_that_only_warns_leaves_the_race_running() {
        let (app, _folder, boards) = app_with_led_light(|track| track);
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, all_connected);
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        wait_for_snapshot(&app, |s| s["state"] == "running");
        board.lock().unwrap().unplugged = true;
        // It is found out with the next picture, and opened again.
        boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, all_connected);
        assert_eq!(snapshot(&app)["state"], "running");
        app.links().stop();
    }

    #[test]
    fn diagnostics_show_the_track_the_controller_and_its_clock() {
        let (app, _events, _folder) = app();
        let diagnostics = app.diagnostics();
        assert_eq!(diagnostics.track.id, "standard");
        let [main] = &diagnostics.devices[..] else {
            panic!("one device: {:?}", diagnostics.devices);
        };
        assert_eq!(main.device.kind, ControllerKind::Simulator);
        assert_eq!(main.device.state, DeviceState::Connected);
        assert!(main.clock_ms.is_some());
        assert!(main.info.is_some());
        // The simulator has no inputs or outputs, the track no relays.
        assert_eq!(main.io, None);
        assert_eq!(diagnostics.power, vec![true, true]);
        assert!(!diagnostics.can_switch);
    }

    /// A simulated track with a second device that nothing is wired to.
    const TWO_DEVICES_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Two devices",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}},
                    {"id": "relays", "name": "Relays", "on_failure": "warn",
                     "connection": {"kind": "osrp_tcp", "host": "10.0.0.5"}}],
        "lanes": [{"color": "#3b82f6", "min_lap_s": 0.05},
                  {"color": "#ef4444", "min_lap_s": 0.05}]
    }"##;

    #[test]
    fn further_devices_of_the_track_are_listed_with_their_connections() {
        let (app, _events, folder) = app();
        fs::write(folder.path().join("tracks/two.json"), TWO_DEVICES_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"two"}"#, STAFF)
            .unwrap();
        let devices = &status(&app)["devices"];
        assert_eq!(devices[0]["id"], "sim");
        assert_eq!(devices[0]["state"], "connected");
        assert_eq!(
            devices[1],
            json!({
                "id": "relays", "name": "Relays", "kind": "osrp_tcp", "main": false,
                "on_failure": "warn", "state": "connecting", "error": null, "detail": null,
                "port": null, "box_number": null, "address": "10.0.0.5:7350", "uid": null,
                "clock": "syncing", "timing_inputs": false, "accuracy_ms": null,
                "found_config": null, "start_lights": []
            })
        );
        // A device that only warns when it fails does not hold the start.
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();

        let diagnostics = app.diagnostics();
        let [main, relays] = &diagnostics.devices[..] else {
            panic!("two devices: {:?}", diagnostics.devices);
        };
        assert!(main.device.main && main.clock_ms.is_some() && main.info.is_some());
        assert_eq!(relays.device.state, DeviceState::Connecting);
        assert_eq!(
            (relays.clock_ms, &relays.io, &relays.info),
            (None, &None, &None)
        );
    }

    #[test]
    fn diagnostics_show_the_inputs_and_outputs_of_the_legacy_due() {
        let (app, _events, folder) = app();
        let (opener, boards) = crate::connector::tests::fake_legacy_due_opener();
        let (sim, simulator) = Simulator::new(SIMULATOR_LANES);
        let thread_app = app.clone();
        let thread = std::thread::spawn(move || {
            crate::connector::run(
                &thread_app.link(),
                &thread_app,
                &sim,
                &simulator.into(),
                opener,
                Duration::from_millis(50),
            );
        });
        choose_legacy_due_track(&app, &folder);
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, |s| s["devices"][0]["state"] == "connected");
        board.lock().unwrap().inputs = slotpilot_cc_legacy::due::fake::IDLE & !0b10;
        assert_eq!(app.set_lane_power(1, false), Ok(()));
        wait_for_legacy_due(&board, |b| b.outputs.last() == Some(&0b0100));
        let deadline = Instant::now() + Duration::from_secs(5);
        let io = loop {
            let io = app.diagnostics().devices[0].io.clone().unwrap();
            if !io.inputs[1] && !io.outputs[3] {
                break io;
            }
            assert!(Instant::now() < deadline, "inputs not shown: {io:?}");
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!((io.inputs.len(), io.outputs.len()), (32, 15));
        assert_eq!(io.outputs[..4], [false, false, true, false]);
        app.link().stop();
        thread.join().unwrap();
    }

    #[test]
    fn everyone_may_call_chaos_but_only_race_control_resumes() {
        let (app, _events, _folder) = app();
        let chaos = r#"{"type":"chaos"}"#;
        assert_eq!(app.handle(chaos, None), Err(ErrorCode::NotAllowed));
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(app.handle(chaos, None), Ok(()));
        assert_eq!(snapshot(&app)["state"], "paused");
        let resume = r#"{"type":"resume"}"#;
        assert_eq!(app.handle(resume, None), Err(ErrorCode::Unauthorized));
        assert_eq!(app.handle(resume, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["state"], "running");
        assert_eq!(
            app.handle(r#"{"type":"pause"}"#, None),
            Err(ErrorCode::Unauthorized)
        );
    }

    #[test]
    fn race_control_chooses_practice_or_qualifying() {
        let (app, _events, _folder) = app();
        let message = r#"{"type":"select_kind","kind":"practice"}"#;
        assert_eq!(app.handle(message, None), Err(ErrorCode::Unauthorized));
        assert_eq!(app.handle(message, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["kind"], "practice");
        app.handle(r#"{"type":"select_kind","kind":"qualifying"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(app.handle(r#"{"type":"end_run"}"#, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["state"], "over");
    }

    #[test]
    fn race_control_assigns_drivers_and_cars_to_lanes() {
        let (app, _events, _folder) = app();
        let anna = add_driver(&app, "Anna");
        let car = app
            .roster()
            .db()
            .create_car(&CarInput {
                name: "BMW M4".into(),
                ..CarInput::default()
            })
            .unwrap()
            .id
            .0;
        let mut updates = app.subscribe();
        let message = json!({"type": "assign_lane", "lane": 1, "driver": anna, "car": car});
        assert_eq!(app.handle(&message.to_string(), STAFF), Ok(()));
        assert!(updates.try_recv().is_ok());
        let lane = snapshot(&app)["track"]["lanes"][1].clone();
        assert_eq!(lane["driver"]["name"], "Anna");
        assert_eq!(lane["car"]["name"], "BMW M4");

        // Clearing the lane again.
        let message = json!({"type": "assign_lane", "lane": 1, "driver": null, "car": null});
        assert_eq!(app.handle(&message.to_string(), STAFF), Ok(()));
        assert_eq!(snapshot(&app)["track"]["lanes"][1]["driver"], Value::Null);
    }

    /// Adds a race profile driven in heats and chooses it.
    fn choose_heats(app: &App, folder: &TempDir) {
        let mut profile = slotpilot_store::RaceProfile::from_json(
            "heats",
            &fs::read_to_string(folder.path().join("races/laps-10.json")).unwrap(),
        )
        .unwrap();
        profile.name = "Heats".into();
        profile.meeting = Some(slotpilot_core::MeetingFormat::Rotation {
            rotation: slotpilot_core::LaneRotation::Sequential,
        });
        fs::write(folder.path().join("races/heats.json"), profile.to_json()).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_race","id":"heats"}"#, STAFF)
            .unwrap();
    }

    fn entrant_names(app: &App) -> Vec<String> {
        snapshot(app)["meeting"]["entrants"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["driver"]["name"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn race_control_chooses_the_drivers_of_a_race_in_heats() {
        let (app, _events, folder) = app();
        assert_eq!(snapshot(&app)["meeting"], Value::Null);
        choose_heats(&app, &folder);
        let anna = add_driver(&app, "Anna");
        let bert = add_driver(&app, "Bert");
        let carl = add_driver(&app, "Carl");
        let set = json!({"type": "set_entrants", "entrants": [
            {"driver": carl, "car": null},
            {"driver": anna, "car": null},
            {"driver": bert, "car": null},
        ]})
        .to_string();
        assert_eq!(app.handle(&set, None), Err(ErrorCode::Unauthorized));
        assert_eq!(app.handle(&set, STAFF), Ok(()));
        let manual = r#"{"type":"set_start_order","order":"manual"}"#;
        assert_eq!(app.handle(manual, STAFF), Ok(()));
        assert_eq!(entrant_names(&app), ["Carl", "Anna", "Bert"]);
        assert_eq!(snapshot(&app)["meeting"]["order"], "manual");
        assert_eq!(app.handle(r#"{"type":"draw_start_order"}"#, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["meeting"]["order"], "random");
        assert_eq!(entrant_names(&app).len(), 3);

        let unknown = json!({"type": "set_entrants", "entrants": [{"driver": 99, "car": null}]});
        assert_eq!(
            app.handle(&unknown.to_string(), STAFF),
            Err(ErrorCode::UnknownDriver)
        );
        let unknown = json!({"type": "set_entrants", "entrants": [{"driver": anna, "car": 99}]});
        assert_eq!(
            app.handle(&unknown.to_string(), STAFF),
            Err(ErrorCode::UnknownCar)
        );

        // Renamed and deleted drivers show up at the next refresh.
        app.roster()
            .db()
            .update_driver(DriverId(anna), &DriverInput::named("Anna Berg", "BER"))
            .unwrap();
        app.roster()
            .db()
            .delete_driver(DriverId(bert), app.roster().photos())
            .unwrap();
        app.refresh_lanes();
        let mut names = entrant_names(&app);
        names.sort();
        assert_eq!(names, ["Anna Berg", "Carl"]);

        assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["meeting"]["current_heat"], 0);
        assert_eq!(app.handle(r#"{"type":"discard_heat"}"#, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["state"], "between_runs");
        assert_eq!(app.handle(&set, STAFF), Err(ErrorCode::NotAllowed));
    }

    #[test]
    fn a_race_in_heats_without_drivers_is_refused() {
        let (app, _events, folder) = app();
        choose_heats(&app, &folder);
        assert_eq!(
            app.handle(r#"{"type":"start"}"#, STAFF),
            Err(ErrorCode::NoEntrants)
        );
    }

    #[test]
    fn assigning_unknown_drivers_cars_or_lanes_is_refused() {
        let (app, _events, _folder) = app();
        let assign = |lane: usize, driver: Option<i64>, car: Option<i64>| {
            let message =
                json!({"type": "assign_lane", "lane": lane, "driver": driver, "car": car});
            app.handle(&message.to_string(), STAFF)
        };
        assert_eq!(assign(0, Some(9), None), Err(ErrorCode::UnknownDriver));
        assert_eq!(assign(0, None, Some(9)), Err(ErrorCode::UnknownCar));
        assert_eq!(
            assign(slotpilot_store::MAX_LANES, None, None),
            Err(ErrorCode::UnknownLane)
        );
    }

    #[test]
    fn lanes_are_assigned_only_before_the_start_and_by_race_control() {
        let (app, _events, _folder) = app();
        let anna = add_driver(&app, "Anna");
        let message = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
        assert_eq!(
            app.handle(&message.to_string(), None),
            Err(ErrorCode::Unauthorized)
        );
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(
            app.handle(&message.to_string(), STAFF),
            Err(ErrorCode::NotAllowed)
        );
    }

    #[test]
    fn the_snapshot_shows_assignments_made_before_the_service_started() {
        let (app, _events, _folder) = app();
        let anna = add_driver(&app, "Anna");
        app.roster()
            .db()
            .set_lane_assignment(0, &LaneAssignment::single(Some(DriverId(anna)), None))
            .unwrap();
        // Changes made outside the WebSocket show up after a refresh.
        assert_eq!(snapshot(&app)["track"]["lanes"][0]["driver"], Value::Null);
        app.refresh_lanes();
        assert_eq!(
            snapshot(&app)["track"]["lanes"][0]["driver"]["name"],
            "Anna"
        );
    }

    pub(crate) fn status(app: &App) -> Value {
        let status: Value = serde_json::from_str(&app.status_json()).unwrap();
        assert_eq!(status["type"], "status");
        status
    }

    pub(crate) fn snapshot(app: &App) -> Value {
        let snapshot: Value = serde_json::from_str(&app.snapshot_json()).unwrap();
        assert_eq!(snapshot["type"], "snapshot");
        snapshot
    }

    /// The kinds of the messages sent to every browser since the last
    /// call.
    fn sent(updates: &mut broadcast::Receiver<String>) -> Vec<String> {
        std::iter::from_fn(|| updates.try_recv().ok())
            .map(|text| {
                let message: Value = serde_json::from_str(&text).unwrap();
                message["type"].as_str().unwrap().to_owned()
            })
            .collect()
    }

    async fn next(feed: &mut Feed) -> Value {
        serde_json::from_str(&feed.next().await.unwrap()).unwrap()
    }

    #[tokio::test]
    async fn a_browser_gets_the_status_and_then_the_snapshot() {
        let (app, _events, _folder) = app();
        let mut feed = app.feed();
        let status = next(&mut feed).await;
        assert_eq!(status["type"], "status");
        assert_eq!(status["devices"][0]["kind"], "simulator");
        assert_eq!(status["speech"]["output"], "auto");
        assert_eq!(status["recovery"], Value::Null);
        assert_eq!(status["mini"]["length"]["kind"], "laps");
        assert!(status["penalty_rules"]["catalog"].is_array());
        assert_eq!(status["profiles"]["tracks"][0]["id"], "standard");
        let snapshot = next(&mut feed).await;
        assert_eq!(snapshot["type"], "snapshot");
        // What the status carries is no part of the snapshot.
        for field in [
            "speech",
            "controller",
            "recovery",
            "mini",
            "penalty_rules",
            "profiles",
        ] {
            assert!(snapshot.get(field).is_none(), "{field} in {snapshot}");
        }
        assert!(feed.updates.try_recv().is_err());
    }

    #[test]
    fn the_status_is_sent_again_only_when_it_changes() {
        let (app, _events, folder) = app();
        let mut updates = app.subscribe();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(sent(&mut updates), ["snapshot", "announcements"]);
        app.tick();
        app.tick();
        assert_eq!(sent(&mut updates), ["snapshot", "snapshot"]);

        // The controller's connection.
        app.link().suspend(true);
        app.tick();
        assert_eq!(sent(&mut updates), ["status", "snapshot"]);
        assert_eq!(status(&app)["devices"][0]["state"], "testing");
        app.link().suspend(false);
        app.tick();
        assert_eq!(sent(&mut updates), ["status", "snapshot"]);
        app.tick();
        assert_eq!(sent(&mut updates), ["snapshot"]);

        // The speech settings.
        let settings = SpeechSettings {
            output: SpeechOutput::Browser,
            ..app.speech_settings()
        };
        app.set_speech_settings(settings.clone()).unwrap();
        assert_eq!(sent(&mut updates), ["status", "snapshot"]);
        app.set_speech_settings(settings).unwrap();
        assert_eq!(sent(&mut updates), ["snapshot"]);

        // The profile lists, back in setup.
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        sent(&mut updates);
        fs::copy(
            folder.path().join("races/laps-10.json"),
            folder.path().join("races/copy.json"),
        )
        .unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        assert_eq!(sent(&mut updates), ["status", "snapshot"]);
        let races = &status(&app)["profiles"]["races"];
        assert!(races.as_array().unwrap().iter().any(|r| r["id"] == "copy"));

        // The mini race's settings.
        let mini = json!({"type": "set_mini", "mini": {"length": {"kind": "laps", "laps": 3}}});
        app.handle(&mini.to_string(), STAFF).unwrap();
        assert_eq!(sent(&mut updates), ["status", "snapshot"]);
        assert_eq!(status(&app)["mini"]["length"]["laps"], 3);
    }

    #[tokio::test]
    async fn a_browser_that_missed_messages_gets_the_status_again() {
        let (app, _events, _folder) = app();
        let mut feed = app.feed();
        assert_eq!(next(&mut feed).await["type"], "status");
        assert_eq!(next(&mut feed).await["type"], "snapshot");
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        // More than the channel holds for a browser that does not read.
        for _ in 0..100 {
            app.tick();
        }
        let status = next(&mut feed).await;
        assert_eq!(status["type"], "status");
        assert!(feed.missed() > 30, "{}", feed.missed());
        let snapshot = next(&mut feed).await;
        assert_eq!(snapshot["type"], "snapshot");
        assert_eq!(snapshot["state"], "running");
        // And whether a replay plays on every display, which ended meanwhile.
        let replay = next(&mut feed).await;
        assert_eq!(replay["type"], "replay");
        assert_eq!(replay["replay"], Value::Null);
        // Then what is sent from now on, not the messages still queued.
        assert!(feed.updates.try_recv().is_err());
        app.tick();
        assert_eq!(next(&mut feed).await["type"], "snapshot");
        assert!(feed.updates.try_recv().is_err());
    }

    #[test]
    fn commands_change_the_race_and_are_published() {
        let (app, _events, _folder) = app();
        let mut updates = app.subscribe();
        assert_eq!(snapshot(&app)["state"], "setup");
        assert!(!app.is_live());
        assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["state"], "running");
        assert!(app.is_live());
        let published: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(published["state"], "running");
    }

    #[test]
    fn the_start_lights_count_down_live() {
        let folder = tempfile::tempdir().unwrap();
        let races = folder.path().join("races");
        std::fs::create_dir(&races).unwrap();
        std::fs::write(
            races.join("lights.json"),
            r#"{"format": "slotpilot.race", "version": 1, "name": "Lights",
                "mode": {"kind": "laps", "laps": 10}, "finish": "each_driver",
                "pause": {"running_lap": "continue", "race_clock": "runs"},
                "start_lights": {}}"#,
        )
        .unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db);
        assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
        let counting = snapshot(&app);
        assert_eq!(counting["state"], "setup");
        assert_eq!(counting["start_lights"]["red"], 1);
        assert_eq!(app.sim.drive(), Some(Drive::Countdown));
        assert!(app.is_live());
        // Anyone's chaos calls the countdown off.
        assert_eq!(app.handle(r#"{"type":"chaos"}"#, None), Ok(()));
        assert!(!app.is_live());
        assert_eq!(snapshot(&app)["start_lights"], Value::Null);
    }

    #[test]
    fn the_start_lights_show_on_the_controller_lamps() {
        let folder = tempfile::tempdir().unwrap();
        for kind in ["races", "tracks"] {
            std::fs::create_dir(folder.path().join(kind)).unwrap();
        }
        std::fs::write(
            folder.path().join("races/lights.json"),
            r#"{"format": "slotpilot.race", "version": 1, "name": "Lights",
                "mode": {"kind": "laps", "laps": 10}, "finish": "each_driver",
                "pause": {"running_lap": "continue", "race_clock": "runs"},
                "start_lights": {}}"#,
        )
        .unwrap();
        std::fs::write(
            folder.path().join("tracks/lamps.json"),
            r##"{"format": "slotpilot.track", "version": 2, "name": "Lamps",
                "grid": "past_line",
                "devices": [{"id": "sim", "name": "Simulator", "main": true,
                             "connection": {"kind": "simulator"},
                             "start_lights": [{"kind": "outputs",
                                               "red": [{"output": 1, "on": "high"}]}]}],
                "lanes": [{"color": "#3b82f6", "min_lap_s": 0.05}]}"##,
        )
        .unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db);
        assert_eq!(app.sim.lights(), Lights::default());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(app.sim.lights(), Lights::f1(1, false, false));
        // Chaos calls the countdown off: the lamps go out.
        app.handle(r#"{"type":"chaos"}"#, None).unwrap();
        assert_eq!(app.sim.lights(), Lights::default());
    }

    #[test]
    fn refused_commands_report_not_allowed() {
        let (app, _events, _folder) = app();
        assert_eq!(
            app.handle(r#"{"type":"pause"}"#, STAFF),
            Err(ErrorCode::NotAllowed)
        );
    }

    #[test]
    fn unreadable_messages_report_bad_message() {
        let (app, _events, _folder) = app();
        assert_eq!(app.handle("not json", STAFF), Err(ErrorCode::BadMessage));
        assert_eq!(
            app.handle(r#"{"type":"fly"}"#, STAFF),
            Err(ErrorCode::BadMessage)
        );
    }

    #[test]
    fn simulated_passes_go_to_the_simulator() {
        let (app, events, _folder) = app();
        assert_eq!(app.handle(r#"{"type":"sim_pass","lane":1}"#, STAFF), Ok(()));
        assert!(matches!(
            events.try_recv(),
            Ok(TrackEvent::Pass { lane: 1, .. })
        ));
        assert_eq!(
            app.handle(r#"{"type":"sim_pass","lane":8}"#, STAFF),
            Err(ErrorCode::UnknownLane)
        );
        assert_eq!(
            app.handle(r#"{"type":"sim_leave","lane":1}"#, STAFF),
            Ok(())
        );
        assert!(matches!(
            events.try_recv(),
            Ok(TrackEvent::Leave { lane: 1, .. })
        ));
        assert_eq!(
            app.handle(r#"{"type":"sim_leave","lane":0}"#, None),
            Err(ErrorCode::Unauthorized)
        );
        assert_eq!(
            app.handle(r#"{"type":"sim_refuel_enter","lane":1}"#, STAFF),
            Ok(())
        );
        assert!(matches!(
            events.try_recv(),
            Ok(TrackEvent::RefuelEnter { lane: 1, .. })
        ));
        assert_eq!(
            app.handle(r#"{"type":"sim_refuel_exit","lane":1}"#, STAFF),
            Ok(())
        );
        assert!(matches!(
            events.try_recv(),
            Ok(TrackEvent::RefuelExit { lane: 1, .. })
        ));
        assert_eq!(
            app.handle(r#"{"type":"sim_refuel_enter","lane":0}"#, None),
            Err(ErrorCode::Unauthorized)
        );
    }

    #[test]
    fn profiles_are_chosen_by_message_and_published() {
        let (app, _events, _folder) = app();
        let mut updates = app.subscribe();
        assert_eq!(
            app.handle(r#"{"type":"select_race","id":"time-5min"}"#, STAFF),
            Ok(())
        );
        assert_eq!(snapshot(&app)["race_profile"]["id"], "time-5min");
        assert!(updates.try_recv().is_ok());
        assert_eq!(
            app.handle(r#"{"type":"select_track","id":"nope"}"#, STAFF),
            Err(ErrorCode::UnknownProfile)
        );
    }

    #[test]
    fn reloading_reads_the_profile_files_again() {
        let (app, _events, folder) = app();
        let mut extra = slotpilot_store::RaceProfile::from_json(
            "x",
            &fs::read_to_string(folder.path().join("races/laps-10.json")).unwrap(),
        )
        .unwrap();
        extra.name = "3 laps".into();
        extra.rules.mode = slotpilot_core::RaceMode::Laps(3);
        fs::write(folder.path().join("races/laps-3.json"), extra.to_json()).unwrap();
        fs::write(folder.path().join("races/broken.json"), "{").unwrap();

        assert_eq!(app.handle(r#"{"type":"reload_profiles"}"#, STAFF), Ok(()));
        let races = status(&app)["profiles"]["races"].clone();
        assert!(
            races
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == "laps-3")
        );
    }

    fn rename_race(app: &App, id: &str, name: &str) -> Chosen {
        app.change_profiles(|dir, chosen| {
            let mut profile = dir.load().races.into_iter().find(|r| r.id == id).unwrap();
            profile.name = name.into();
            dir.update_race(&profile).map(|_| chosen.clone())
        })
        .unwrap()
    }

    fn race_names(app: &App) -> Vec<String> {
        status(app)["profiles"]["races"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["name"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn changed_profiles_reach_the_browsers_at_once_in_setup() {
        let (app, _events, _folder) = app();
        let mut updates = app.subscribe();
        let chosen = rename_race(&app, "laps-10", "Ten laps");
        assert_eq!(
            chosen,
            Chosen {
                track: "standard".into(),
                race: "laps-10".into()
            }
        );
        assert!(updates.try_recv().is_ok());
        assert!(race_names(&app).contains(&"Ten laps".to_owned()));
        assert_eq!(snapshot(&app)["race_profile"]["name"], "Ten laps");
    }

    #[test]
    fn profiles_changed_during_a_race_apply_back_in_setup() {
        let (app, _events, _folder) = app();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        rename_race(&app, "laps-10", "Ten laps");
        assert_eq!(snapshot(&app)["race_profile"]["name"], "10 laps");
        assert!(!race_names(&app).contains(&"Ten laps".to_owned()));
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        assert!(!race_names(&app).contains(&"Ten laps".to_owned()));

        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        assert!(race_names(&app).contains(&"Ten laps".to_owned()));
        assert_eq!(snapshot(&app)["race_profile"]["name"], "Ten laps");
    }

    #[test]
    fn failed_profile_changes_change_nothing() {
        let (app, _events, _folder) = app();
        let mut updates = app.subscribe();
        let result: Result<(), &str> = app.change_profiles(|_, _| Err("refused"));
        assert_eq!(result, Err("refused"));
        assert!(updates.try_recv().is_err());
    }

    #[test]
    fn reloading_during_a_race_is_refused() {
        let (app, _events, _folder) = app();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(
            app.handle(r#"{"type":"reload_profiles"}"#, STAFF),
            Err(ErrorCode::NotAllowed)
        );
    }

    #[test]
    fn changes_need_a_login_with_race_control_or_admin() {
        let (app, events, _folder) = app();
        let changes = [
            r#"{"type":"start"}"#,
            r#"{"type":"sim_pass","lane":0}"#,
            r#"{"type":"select_race","id":"time-5min"}"#,
            r#"{"type":"select_track","id":"x"}"#,
            r#"{"type":"reload_profiles"}"#,
        ];
        for change in changes {
            assert_eq!(app.handle(change, None), Err(ErrorCode::Unauthorized));
        }
        assert_eq!(snapshot(&app)["state"], "setup");
        assert_eq!(snapshot(&app)["race_profile"]["id"], "laps-10");
        assert!(events.try_recv().is_err());

        assert_eq!(app.handle(r#"{"type":"start"}"#, Some(Role::Admin)), Ok(()));
        assert_eq!(app.handle(r#"{"type":"pause"}"#, STAFF), Ok(()));
    }

    #[test]
    fn unreadable_messages_are_reported_before_the_login_is_checked() {
        let (app, _events, _folder) = app();
        assert_eq!(app.handle("not json", None), Err(ErrorCode::BadMessage));
    }

    #[test]
    fn errors_are_written_as_json() {
        let error: Value = serde_json::from_str(&error_json(ErrorCode::UnknownLane)).unwrap();
        assert_eq!(error, json!({"type": "error", "code": "unknown_lane"}));
    }

    /// One message of each kind the WebSocket and `POST /api/commands`
    /// take.
    fn one_of_each_command() -> Vec<Value> {
        vec![
            json!({"type": "start"}),
            json!({"type": "name_next_run", "name": "Club race"}),
            json!({"type": "pause"}),
            json!({"type": "resume"}),
            json!({"type": "chaos"}),
            json!({"type": "end"}),
            json!({"type": "end_run"}),
            json!({"type": "discard_heat"}),
            json!({"type": "back_to_setup"}),
            json!({"type": "select_kind", "kind": "race"}),
            json!({"type": "set_mini", "mini": {"length": {"kind": "laps", "laps": 5}}}),
            json!({"type": "discard"}),
            json!({"type": "restart"}),
            json!({"type": "recover_run"}),
            json!({"type": "discard_recovery"}),
            json!({"type": "sim_pass", "lane": 0}),
            json!({"type": "sim_leave", "lane": 0}),
            json!({"type": "sim_refuel_enter", "lane": 0}),
            json!({"type": "sim_refuel_exit", "lane": 0}),
            json!({"type": "sim_sector", "lane": 0}),
            json!({"type": "sim_chaos"}),
            json!({"type": "probe_ack", "id": 1, "display": "tv"}),
            json!({"type": "select_track", "id": "x"}),
            json!({"type": "select_race", "id": "x"}),
            json!({"type": "reload_profiles"}),
            json!({"type": "assign_lane", "lane": 0, "driver": null, "car": null}),
            json!({"type": "change_driver", "lane": 0, "driver": 1}),
            json!({"type": "weather", "rain": true}),
            json!({"type": "set_entrants", "entrants": []}),
            json!({"type": "set_start_order", "order": "manual"}),
            json!({"type": "draw_start_order"}),
            json!({"type": "give_penalty", "lane": 0, "penalty": {"kind": "stop_and_go"}}),
            json!({"type": "revoke_penalty", "id": 0}),
            json!({"type": "correct", "lane": 0, "correction": {"kind": "adjust_laps", "laps": 1}}),
            json!({"type": "revoke_correction", "id": 0}),
            json!({"type": "replay_start", "result": 1}),
            json!({"type": "replay_control", "speed": 2, "paused": false, "at_ms": 0}),
            json!({"type": "replay_stop"}),
        ]
    }

    /// Each command of the API specification's `Command` says the role
    /// `required_role` asks for.
    #[test]
    fn every_command_says_the_role_it_needs() {
        let spec = crate::openapi::specification();
        let described: std::collections::BTreeMap<String, String> =
            spec["components"]["schemas"]["Command"]["oneOf"]
                .as_array()
                .unwrap()
                .iter()
                .map(|variant| {
                    (
                        variant["properties"]["type"]["enum"][0]
                            .as_str()
                            .unwrap()
                            .to_owned(),
                        variant["description"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                    )
                })
                .collect();
        let samples = one_of_each_command();
        let sampled: std::collections::BTreeSet<String> = samples
            .iter()
            .map(|sample| sample["type"].as_str().unwrap().to_owned())
            .collect();
        assert!(
            described.keys().eq(sampled.iter()),
            "add one of each command to one_of_each_command"
        );
        for sample in samples {
            crate::openapi::assert_matches(
                json!({"$ref": "#/components/schemas/Command"}),
                &sample,
            );
            let kind = sample["type"].as_str().unwrap().to_owned();
            let message: ClientMessage = serde_json::from_value(sample).unwrap();
            let role = match required_role(&message) {
                None => "Role: none.",
                Some(Role::RaceControl) => "Role: race control.",
                Some(Role::Admin) => "Role: administrator.",
            };
            assert!(
                described[&kind].ends_with(role),
                "{kind}: end its comment with \"{role}\": {}",
                described[&kind]
            );
        }
    }
}
