//! Reads files as the installed version (commit `a9736f8`) wrote them, so
//! an update keeps them. `tests/data/a9736f8/` holds what that version's
//! own code wrote: the default profiles and the full example track profile
//! as its profile writer saves them, a result (its test sample with a
//! penalty and a correction) as exported, and a database with users,
//! drivers, a car, a team, a lane, a preset, results and the command log.
//! That version had no race evenings, series, sign-ups or state of
//! extension packages; their tables come with the migrations.
//!
//! `tests/data/before-start-modes/` holds a race profile with start lights
//! as the versions before start modes wrote it (that of `a9736f8`
//! included): an occasion's lights on or off as a boolean.
//!
//! `tests/data/v0.2.0-rain/` holds race profiles with rain as 0.2.0 wrote
//! them: the change time and the penalty for the wrong tires in the tires
//! section, and rain without tires, which had no tires then.

use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;
use slotpilot_core::TimeEnd;
use slotpilot_store::certificates::CertificateChoice;
use slotpilot_store::{
    Appearance, ButtonKind, CertificateDesign, CommandAction, Database, DeviceId, ExtensionKind,
    FalseStart, Level, LightType, ProfileDir, RaceProfile, RaceResult, Role, StartLight, StartMode,
    TrackButton, TrackProfile, pending_migrations, write_update_backup,
};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/a9736f8");
const BEFORE_START_MODES: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/before-start-modes");
const RAIN_OF_0_2_0: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/v0.2.0-rain");
const RESULT_SCHEMA: &str = include_str!("../../../schemas/slotpilot.result.v1.schema.json");
const TRACK_SCHEMA: &str = include_str!("../../../schemas/slotpilot.track.v2.schema.json");
const RACE_SCHEMA: &str = include_str!("../../../schemas/slotpilot.race.v1.schema.json");

fn validator(schema: &str) -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(schema).expect("the schema is JSON");
    jsonschema::draft202012::new(&schema).expect("the schema is a valid JSON Schema")
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
    }
}

#[test]
fn profiles_of_the_installed_version_load_and_stay_as_they_are() {
    let root = tempfile::tempdir().unwrap();
    for folder in ["tracks", "races"] {
        copy_folder(&Path::new(DATA).join(folder), &root.path().join(folder));
    }
    let dir = ProfileDir::new(root.path());
    dir.create_defaults().unwrap();
    let profiles = dir.load();
    assert!(profiles.problems.is_empty(), "{:?}", profiles.problems);
    let mut tracks: Vec<_> = profiles
        .tracks
        .iter()
        .map(|track| track.id.as_str())
        .collect();
    tracks.sort_unstable();
    assert_eq!(tracks, ["club", "standard"]);
    let mut races: Vec<_> = profiles.races.iter().map(|race| race.id.as_str()).collect();
    races.sort_unstable();
    assert_eq!(races, ["laps-10", "laps-50", "time-5min"]);
    let (tracks, races) = (validator(TRACK_SCHEMA), validator(RACE_SCHEMA));
    for (folder, schema) in [("tracks", &tracks), ("races", &races)] {
        for entry in fs::read_dir(Path::new(DATA).join(folder)).unwrap() {
            let file: Value =
                serde_json::from_slice(&fs::read(entry.unwrap().path()).unwrap()).unwrap();
            assert!(schema.is_valid(&file), "{file}");
        }
    }
    // Written again by today's code, they read the same.
    for track in &profiles.tracks {
        dir.update_track(track).unwrap();
    }
    for race in &profiles.races {
        dir.update_race(race).unwrap();
    }
    let again = dir.load();
    assert_eq!(again.tracks, profiles.tracks);
    assert_eq!(again.races, profiles.races);
}

#[test]
fn a_time_race_of_the_installed_version_still_finishes_the_lap() {
    let path = Path::new(DATA).join("races/time-5min.json");
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains("time_end"));
    let race = RaceProfile::from_json("time-5min", &text).unwrap();
    assert_eq!(race.rules.time_end, TimeEnd::FinishLap);
    assert!(!race.rules.ends_with_metre_lap());
    // Written again, it still says nothing of it.
    assert!(!race.to_json().contains("time_end"));
}

#[test]
fn start_lights_of_the_installed_version_are_f1_lights_written_as_they_were() {
    // Its club track has a light on the main device's outputs and an LED
    // light, both without a type.
    let path = Path::new(DATA).join("tracks/club.json");
    let text = fs::read_to_string(&path).unwrap();
    let track = TrackProfile::from_json("club", &text).unwrap();
    let lights: Vec<&StartLight> = track
        .devices
        .iter()
        .flat_map(|device| &device.start_lights)
        .collect();
    assert!(matches!(
        lights[..],
        [StartLight::Outputs { .. }, StartLight::Leds(_)]
    ));
    for light in lights {
        assert_eq!(light.light_type(), LightType::F1);
        match light {
            StartLight::Outputs { ambers, .. } => assert!(ambers.is_empty()),
            StartLight::Leds(led) => assert!(led.ambers.is_empty()),
        }
    }
    // Written again, its devices are byte for byte as they were (only its
    // buttons move into the one list, see below).
    let written: Value = serde_json::from_str(&track.to_json()).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        serde_json::to_string_pretty(&written["devices"]).unwrap(),
        serde_json::to_string_pretty(&file["devices"]).unwrap()
    );
}

#[test]
fn chaos_buttons_of_the_installed_version_become_buttons() {
    // Its club track has a chaos button on lane 1, a chaos switch on lane
    // 2 and a chaos button of no lane on another device.
    let text = fs::read_to_string(Path::new(DATA).join("tracks/club.json")).unwrap();
    let track = TrackProfile::from_json("club", &text).unwrap();
    let due = DeviceId::new("due").unwrap();
    let relays = DeviceId::new("relays").unwrap();
    assert_eq!(
        track.buttons,
        [
            TrackButton::chaos(due, 9, Level::Low, Some(0)),
            TrackButton {
                kind: ButtonKind::Switch,
                ..TrackButton::chaos(due, 10, Level::Low, Some(1))
            },
            TrackButton::chaos(relays, 3, Level::Low, None),
        ]
    );
    // Written again, the file is the same but for the buttons, now in the
    // one list, and matches the schema.
    let written: Value = serde_json::from_str(&track.to_json()).unwrap();
    assert!(validator(TRACK_SCHEMA).is_valid(&written));
    let mut expected: Value = serde_json::from_str(&text).unwrap();
    let object = expected.as_object_mut().unwrap();
    object.remove("chaos_buttons");
    for lane in object["lanes"].as_array_mut().unwrap() {
        lane.as_object_mut().unwrap().remove("chaos_button");
    }
    expected["buttons"] = serde_json::json!([
        {"device": "due", "input": 9, "active": "low", "action": "chaos", "lane": 1},
        {"device": "due", "input": 10, "active": "low", "kind": "switch", "action": "chaos",
         "lane": 2},
        {"device": "relays", "input": 3, "active": "low", "action": "chaos"},
    ]);
    assert_eq!(written, expected);
    assert_eq!(TrackProfile::from_json("club", &track.to_json()), Ok(track));
}

#[test]
fn start_lights_on_or_off_per_occasion_are_f1_or_none() {
    let text = fs::read_to_string(Path::new(BEFORE_START_MODES).join("lights.json")).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert!(validator(RACE_SCHEMA).is_valid(&file));
    assert_eq!(file["start_lights"]["qualifying"], Value::Bool(false));
    let profile = RaceProfile::from_json("lights", &text).unwrap();
    let lights = profile.start_lights.unwrap();
    assert_eq!(
        (lights.race, lights.qualifying, lights.resume),
        (Some(StartMode::F1), None, Some(StartMode::F1))
    );
    assert!(!lights.power);
    assert_eq!(lights.false_start, FalseStart::Report);
    // Written again, the occasions name their start mode and read the same.
    let written = profile.to_json();
    let again: Value = serde_json::from_str(&written).unwrap();
    assert_eq!(again["start_lights"]["race"], "f1");
    assert_eq!(again["start_lights"]["qualifying"], Value::Bool(false));
    assert!(validator(RACE_SCHEMA).is_valid(&again));
    assert_eq!(RaceProfile::from_json("lights", &written), Ok(profile));
}

#[test]
fn rain_profiles_of_0_2_0_keep_their_tires() {
    let read = |name: &str| {
        let text = fs::read_to_string(Path::new(RAIN_OF_0_2_0).join(name)).unwrap();
        let file: Value = serde_json::from_str(&text).unwrap();
        assert!(validator(RACE_SCHEMA).is_valid(&file), "{name}");
        RaceProfile::from_json("rain", &text).unwrap()
    };
    // Tires and rain: the change time and penalty of the tires section.
    let profile = read("rain-and-tires.json");
    let tires = profile.rules.tires.clone().unwrap();
    assert!(tires.wear);
    assert_eq!(tires.change_time, Duration::from_millis(7_500));
    assert_eq!(tires.wrong_type_penalty, Duration::from_secs(2));
    assert_eq!(tires.wear_per_lap, 2.0);
    assert!(profile.rules.rain.is_some());
    // Written again, they are in the rain section and read the same.
    let written = profile.to_json();
    let again: Value = serde_json::from_str(&written).unwrap();
    assert!(validator(RACE_SCHEMA).is_valid(&again));
    assert_eq!(again["rain"]["tire_change_s"], 7.5);
    assert_eq!(again["rain"]["wrong_type_penalty_s"], 2.0);
    assert_eq!(RaceProfile::from_json("rain", &written), Ok(profile));
    // Rain alone now gives every lane a tire type, without wear.
    let profile = read("rain-only.json");
    let tires = profile.rules.tires.clone().unwrap();
    assert!(!tires.wear);
    assert_eq!(tires.change_time, Duration::from_secs(5));
    assert_eq!(tires.wrong_type_penalty, Duration::from_secs(1));
    let written = profile.to_json();
    let again: Value = serde_json::from_str(&written).unwrap();
    assert!(validator(RACE_SCHEMA).is_valid(&again));
    assert_eq!(again.get("tires"), None);
    assert_eq!(RaceProfile::from_json("rain", &written), Ok(profile));
}

#[test]
fn a_result_exported_by_the_installed_version_reads() {
    let json = fs::read_to_string(Path::new(DATA).join("result.json")).unwrap();
    let file: Value = serde_json::from_str(&json).unwrap();
    assert!(validator(RESULT_SCHEMA).is_valid(&file));
    let result: RaceResult = serde_json::from_str(&json).unwrap();
    assert_eq!(result.entries.len(), 2);
    // Saved before reaction times were kept.
    assert!(
        result
            .entries
            .iter()
            .all(|entry| entry.reaction_s.is_none())
    );
    assert!(!result.to_csv(&[]).contains("reaction_s"));
    // Saved before pursuit races.
    assert!(
        result
            .entries
            .iter()
            .all(|entry| entry.start_gap_s.is_none())
    );
    assert!(!result.to_csv(&[]).contains("start_gap_s"));
    assert_eq!(result.penalties.len(), 1);
    assert_eq!(result.corrections.len(), 1);
    let written: Value = serde_json::from_str(&result.to_json()).unwrap();
    assert_eq!(
        serde_json::from_value::<RaceResult>(written).unwrap(),
        result
    );
}

#[test]
fn the_database_of_the_installed_version_migrates_and_reads() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("slotpilot.db");
    fs::copy(Path::new(DATA).join("slotpilot.db"), &path).unwrap();
    let db = Database::open(&path).unwrap();

    let anna = db.user_by_name("anna").unwrap().unwrap();
    assert_eq!((anna.name.as_str(), anna.role), ("Anna", Role::Admin));
    assert_eq!(db.users().unwrap().len(), 2);

    let drivers = db.drivers().unwrap();
    let names: Vec<_> = drivers.iter().map(|driver| driver.name.full()).collect();
    assert_eq!(names, ["Anna Lena Schmidt", "Bert"]);
    assert_eq!(drivers[0].name.last.as_deref(), Some("Schmidt"));
    assert_eq!(drivers[0].spoken_name.as_deref(), Some("Anna Schmitt"));
    assert_eq!(drivers[1].name.last, None);
    let cars = db.cars().unwrap();
    assert_eq!(cars.len(), 1);
    assert_eq!(cars[0].scale, Some(32));
    let teams = db.teams().unwrap();
    assert_eq!(teams[0].members, [drivers[0].id, drivers[1].id]);
    let lanes = db.lane_assignments().unwrap();
    assert_eq!(lanes[0].team, Some(teams[0].id));
    assert_eq!(lanes[0].co_drivers, [drivers[1].id]);
    assert_eq!(db.presets().unwrap()[0].name, "TV");

    let results = db.results().unwrap();
    assert_eq!(results.len(), 2);
    let exported = fs::read_to_string(Path::new(DATA).join("result.json")).unwrap();
    let exported: RaceResult = serde_json::from_str(&exported).unwrap();
    let saved = results.iter().find(|saved| saved.run == "run-1").unwrap();
    assert_eq!(saved.result, exported);

    let log = db.command_log(None, 10).unwrap();
    let actions: Vec<_> = log
        .entries
        .iter()
        .map(|entry| entry.command.action)
        .collect();
    assert_eq!(
        actions,
        [
            CommandAction::Correct,
            CommandAction::GivePenalty,
            CommandAction::End,
            CommandAction::Chaos,
            CommandAction::Start,
        ]
    );
    assert_eq!(log.entries[1].command.run.result, Some(saved.id.0));
    assert_eq!(db.command_log_days().unwrap(), Some(30));

    // What came later starts empty.
    assert_eq!(db.open_evening().unwrap(), None);
    assert!(db.series_list().unwrap().is_empty());
    assert_eq!(db.pending_signups().unwrap(), 0);
    // Nothing is kept of extension packages: a layout is on.
    assert!(db.extension_states().unwrap().is_empty());
    assert!(
        db.extension_enabled("club-tv", ExtensionKind::Layout)
            .unwrap()
    );
    // No theme was chosen: both areas look as they did.
    assert_eq!(db.appearance().unwrap(), Appearance::default());
    // No certificate was printed: the classic design is offered first.
    assert_eq!(
        db.certificate_choice().unwrap(),
        CertificateChoice::Builtin(CertificateDesign::Classic)
    );
    drop(db);
    // And opens again as it is now.
    let db = Database::open(&path).unwrap();
    assert_eq!(db.drivers().unwrap().len(), 2);
}

/// Before the new version brings the installed version's database up to
/// date, it backs it up as it is.
#[test]
fn the_database_of_the_installed_version_is_backed_up_before_it_migrates() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("slotpilot.db");
    fs::copy(Path::new(DATA).join("slotpilot.db"), &path).unwrap();
    let before = fs::read(&path).unwrap();
    let pending = pending_migrations(&path)
        .unwrap()
        .expect("migrations pending");
    assert!(pending.from > 0 && pending.from < pending.to);
    let written =
        write_update_backup(folder.path(), "9.9.9", std::time::SystemTime::now()).unwrap();
    assert_eq!(written.folder, folder.path().join("backups"));
    assert!(written.folder.join(&written.name).is_file());
    assert_eq!(
        fs::read(&path).unwrap(),
        before,
        "the database is as it was"
    );
    drop(Database::open(&path).unwrap());
    assert_eq!(pending_migrations(&path).unwrap(), None);
}

/// The design of the certificates printed last, as the installed version
/// keeps it: the design's name in the `certificate_design` setting. Each
/// stays the design chosen, and the value stays as it was.
#[test]
fn the_certificate_design_the_installed_version_kept_stays_chosen() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("slotpilot.db");
    fs::copy(Path::new(DATA).join("slotpilot.db"), &path).unwrap();
    let keep = |name: &str| {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('certificate_design', ?1)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [name],
        )
        .unwrap();
    };
    let kept = || -> String {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.query_row(
            "SELECT value FROM settings WHERE key = 'certificate_design'",
            [],
            |row| row.get(0),
        )
        .unwrap()
    };
    for (name, design) in CertificateDesign::NAMES
        .into_iter()
        .zip(CertificateDesign::ALL)
    {
        keep(name);
        let db = Database::open(&path).unwrap();
        assert_eq!(
            db.certificate_choice().unwrap(),
            CertificateChoice::Builtin(design)
        );
        drop(db);
        assert_eq!(kept(), name);
    }
}
