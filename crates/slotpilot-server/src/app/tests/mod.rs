//! Helpers the tests of the app share; the tests themselves are in the
//! submodules by topic.

use std::fs;

use serde_json::{Value, json};
use slotpilot_store::{CarInput, Database, DriverId, DriverInput, Melodies, Photos, SpeechOutput};
use tempfile::TempDir;

use super::commands::required_role;
use super::*;
use crate::protocol::DeviceState;
use slotpilot_store::ControllerKind;

mod backup;
mod bepfe;
mod commands;
mod control_unit;
mod data_import;
mod devices;
mod diagnostics;
mod entrants;
mod journal;
mod lap_log;
mod lights;
mod power;
mod profiles;
mod publish;
mod ready;
mod replay;
mod results;
mod settings;
mod simulator;
mod start_buttons;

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
                output_label: None,
                input: true,
                output: false,
                pull_up: true,
                pull_down: false,
            }],
            ..slotpilot_cc::ControllerInfo::default()
        }
    }
}

fn add_driver(app: &App, name: &str) -> i64 {
    let input = DriverInput::named(name, &name[..3]);
    app.roster().db().create_driver(&input).unwrap().id.0
}

/// A track on the Cockpit-XP controller: sensors on inputs 1 and 2, relays
/// on outputs 3 and 4, a chaos button on input 5 for lane 2.
const COCKPITXP_DUE_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Club track",
        "grid": "past_line",
        "devices": [{"id": "due", "name": "Due", "main": true,
                     "connection": {"kind": "cockpitxp_arduino_due", "port": "/dev/ttyACM0"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 1, "active": "low"},
             "power": {"device": "due", "output": 3, "on": "high"}},
            {"color": "#ef4444", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 2, "active": "low"},
             "power": {"device": "due", "output": 4, "on": "high"}}
        ],
        "buttons": [
            {"device": "due", "input": 5, "active": "low", "action": "chaos", "lane": 2}
        ]
    }"##;

fn choose_cockpitxp_due_track(app: &App, folder: &TempDir) {
    fs::write(folder.path().join("tracks/club.json"), COCKPITXP_DUE_TRACK).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"club"}"#, STAFF)
        .unwrap();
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

fn wait_for_cockpitxp_due(
    board: &Arc<Mutex<slotpilot_cc_cockpitxp::due::fake::FakeState>>,
    condition: impl Fn(&slotpilot_cc_cockpitxp::due::fake::FakeState) -> bool,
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

fn all_connected(status: &Value) -> bool {
    status["devices"]
        .as_array()
        .unwrap()
        .iter()
        .all(|device| device["state"] == "connected")
}

/// An app whose database is a file in `folder`, as in the service.
pub(crate) fn app_with_db_file(folder: &TempDir) -> (App, Arc<Mutex<Database>>) {
    let path = folder.path().join(db::FILE_NAME);
    let db = Arc::new(Mutex::new(Database::open(&path).unwrap()));
    let (app, _events) = app_on(folder, db.clone());
    (app, db)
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

fn choose(app: &App, display: Option<&str>, interface: Option<&str>) {
    let chosen = Appearance {
        display: display.map(str::to_owned),
        interface: interface.map(str::to_owned),
    };
    app.set_appearance(chosen, |_| Ok::<(), slotpilot_store::DbError>(()))
        .unwrap();
}

/// A simulated track whose lane 1 has a chaos switch.
const SWITCH_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Switch",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05},
            {"color": "#ef4444", "min_lap_s": 0.05}
        ],
        "buttons": [
            {"device": "sim", "input": 3, "active": "low", "kind": "switch", "action": "chaos",
             "lane": 1}
        ]
    }"##;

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

/// Adds a simulated track with three lanes and chooses it.
fn choose_three_lanes(app: &App, folder: &TempDir) {
    let lane = |color| json!({"color": color, "min_lap_s": 0.05});
    let track = json!({
        "format": "slotpilot.track", "version": 2, "name": "Three", "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}}],
        "lanes": [lane("#3b82f6"), lane("#ef4444"), lane("#22c55e")]
    });
    fs::write(folder.path().join("tracks/three.json"), track.to_string()).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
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
