//! Reads files as SlotPilot 0.1.0, the oldest version this one updates,
//! wrote them, so an update keeps them. `tests/data/v0.1.0/` is a data
//! folder of 0.1.0 (how it was made: `docs/development/testing.md`): the
//! default profiles and the full example track profile as its profile
//! writer saves them, a result (a sample with a penalty and a correction)
//! as exported, and a database (schema version 9) with users, drivers, a
//! car, a team, a lane, a preset, results, the command log and the setup
//! choices. That version had no state of extension packages, presets in
//! the menu or names of runs; they come with the migrations.
//!
//! `tests/data/v0.2.0/schema.sql` is the schema of a new database of 0.2.0
//! (schema version 12), as its `sqlite_master` holds it, and
//! `tests/data/v0.3.0/schema.sql` that of 0.3.0 (schema version 19).
//!
//! `tests/data/series-and-evenings.sql` fills a database of any of them
//! with series and race evenings as they kept them.
//!
//! `tests/data/before-start-modes/` holds a race profile with start lights
//! as the versions before start modes wrote it (0.1.0 included): an
//! occasion's lights on or off as a boolean.
//!
//! `tests/data/v0.2.0-rain/` holds race profiles with rain as 0.2.0 wrote
//! them: the change time and the penalty for the wrong tires in the tires
//! section, and rain without tires, which had no tires then.
//!
//! `tests/data/v0.3.0-rain/` holds race profiles with rain as 0.3.0 wrote
//! them: both in the rain section, and rain at random still on a grid of
//! the race clock, as in 0.2.0.

use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use slotpilot_core::TimeEnd;
use slotpilot_store::certificates::CertificateChoice;
use slotpilot_store::lap_log::UsualLaps;
use slotpilot_store::{
    Appearance, ButtonKind, CertificateDesign, CommandAction, Database, DeviceId, EveningId,
    EveningStatus, ExtensionKind, FalseStart, Item, Level, LightType, ProfileDir, RaceProfile,
    RaceResult, RecordLap, Role, SeriesId, SpeechEntryKind, SpeechSettings, StartLight, StartMode,
    StatisticsFilter, TrackButton, TrackProfile, Uuid, car_statistics, driver_statistics,
    pending_migrations, run_facts, track_record, track_records, write_update_backup,
};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/v0.1.0");
const SCHEMA_OF_0_2_0: &str = include_str!("data/v0.2.0/schema.sql");
const SCHEMA_OF_0_3_0: &str = include_str!("data/v0.3.0/schema.sql");
const SERIES_AND_EVENINGS: &str = include_str!("data/series-and-evenings.sql");
const BEFORE_START_MODES: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/before-start-modes");
const RAIN_OF_0_2_0: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/v0.2.0-rain");
const RAIN_OF_0_3_0: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/v0.3.0-rain");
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

/// The ids of `profiles` with their UUIDs, which every profile must have.
fn uuids_by_id<P>(
    profiles: &[P],
    of: impl Fn(&P) -> (&String, Option<Uuid>),
) -> Vec<(String, Uuid)> {
    let ids = profiles.iter().map(of);
    ids.map(|(id, uuid)| (id.clone(), uuid.expect("a UUID")))
        .collect()
}

#[test]
fn profiles_of_version_0_1_0_load_and_stay_as_they_are() {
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
    // Each file got a UUID; nothing else in it changed, not even what this
    // version would write in another form.
    for (folder, uuids) in [
        ("tracks", uuids_by_id(&profiles.tracks, |t| (&t.id, t.uuid))),
        ("races", uuids_by_id(&profiles.races, |r| (&r.id, r.uuid))),
    ] {
        for (id, uuid) in uuids {
            let name = format!("{folder}/{id}.json");
            let before = fs::read_to_string(Path::new(DATA).join(&name)).unwrap();
            let after = fs::read_to_string(root.path().join(&name)).unwrap();
            let line = format!("\"uuid\": \"{uuid}\",");
            let (added, kept): (Vec<_>, Vec<_>) =
                after.lines().partition(|text| text.trim() == line);
            assert_eq!(added.len(), 1, "{after}");
            assert_eq!(kept, before.lines().collect::<Vec<_>>());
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
fn a_time_race_of_version_0_1_0_still_finishes_the_lap() {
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
fn start_lights_of_version_0_1_0_are_f1_lights_written_as_they_were() {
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
    // Written again, its devices are byte for byte as they were but for the
    // Due's kind (its buttons move into the one list, see below).
    let written: Value = serde_json::from_str(&track.to_json()).unwrap();
    let mut file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        file["devices"][0]["connection"]["kind"],
        "legacy_arduino_due"
    );
    file["devices"][0]["connection"]["kind"] = "cockpitxp_arduino_due".into();
    assert_eq!(
        serde_json::to_string_pretty(&written["devices"]).unwrap(),
        serde_json::to_string_pretty(&file["devices"]).unwrap()
    );
}

#[test]
fn chaos_buttons_of_version_0_1_0_become_buttons() {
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
    // Written again, the file is the same but for the Due's kind and the
    // buttons, now in the one list, and matches the schema.
    let written: Value = serde_json::from_str(&track.to_json()).unwrap();
    assert!(validator(TRACK_SCHEMA).is_valid(&written));
    let mut expected: Value = serde_json::from_str(&text).unwrap();
    expected["devices"][0]["connection"]["kind"] = "cockpitxp_arduino_due".into();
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
fn rain_at_random_of_0_2_0_and_0_3_0_is_read_by_average_times() {
    let before = [1_500.0, 210.0, 120.0, 60.0];
    for (folder, name, warning_s, averages) in [
        (RAIN_OF_0_2_0, "rain-and-tires.json", 30.0, before),
        (RAIN_OF_0_2_0, "rain-only.json", 30.0, before),
        (RAIN_OF_0_3_0, "rain-and-tires.json", 30.0, before),
        (
            RAIN_OF_0_3_0,
            "rain-only.json",
            20.0,
            [800.0, 120.0, 60.0, 60.0],
        ),
    ] {
        let text = fs::read_to_string(Path::new(folder).join(name)).unwrap();
        let file: Value = serde_json::from_str(&text).unwrap();
        assert!(validator(RACE_SCHEMA).is_valid(&file), "{folder} {name}");
        let profile = RaceProfile::from_json("rain", &text).unwrap();
        // Written again, only the average times are there; the rest of the
        // rain and the tires stay.
        let written = profile.to_json();
        let again: Value = serde_json::from_str(&written).unwrap();
        assert!(validator(RACE_SCHEMA).is_valid(&again));
        let [dry, rain, shortest_rain, shortest_dry] = averages;
        assert_eq!(
            again["rain"]["random"],
            json!({
                "average_dry_s": dry,
                "average_rain_s": rain,
                "shortest_rain_s": shortest_rain,
                "shortest_dry_s": shortest_dry
            }),
            "{folder} {name}"
        );
        assert_eq!(again["rain"]["warning_s"], warning_s);
        if folder == RAIN_OF_0_3_0 {
            assert_eq!(again["tires"], file["tires"]);
            for kept in ["tire_change_s", "wrong_type_penalty_s"] {
                assert_eq!(again["rain"][kept], file["rain"][kept]);
            }
        }
        assert_eq!(RaceProfile::from_json("rain", &written), Ok(profile));
    }
}

#[test]
fn a_result_exported_by_version_0_1_0_reads() {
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
fn the_database_of_version_0_1_0_migrates_and_reads() {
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
    assert!(drivers.iter().all(|driver| driver.birth_date.is_none()));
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

    // What it had not used and what came later starts empty.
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

/// The laps of the results 0.1.0 saved come into the lap log: those its
/// results count, with the drivers still there.
#[test]
fn the_laps_of_version_0_1_0_are_taken_over() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("slotpilot.db");
    fs::copy(Path::new(DATA).join("slotpilot.db"), &path).unwrap();
    let db = Database::open(&path).unwrap();
    assert!(db.results_to_take_over().unwrap());
    let taken = db.take_over_results(1_000, |_| false).unwrap();
    assert_eq!((taken.results, taken.more), (2, false));
    let counted: usize = db
        .results()
        .unwrap()
        .iter()
        .flat_map(|saved| &saved.result.entries)
        .map(|entry| entry.laps)
        .sum();
    assert!(counted > 0);
    assert_eq!(db.lap_counts().unwrap()["counted"], counted as u64);
    drop(db);
    // Only once, also after the next start.
    let db = Database::open(&path).unwrap();
    assert!(!db.results_to_take_over().unwrap());
}

/// The best laps in the statistics and the records are those of the single
/// laps the results of 0.1.0 keep: 4.1 and 4.0 s of Anna on lane 2, 4.5 s
/// of nobody on lane 1, in the race and in the qualifying.
#[test]
fn the_results_of_version_0_1_0_give_the_same_best_laps() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("slotpilot.db");
    fs::copy(Path::new(DATA).join("slotpilot.db"), &path).unwrap();
    let db = Database::open(&path).unwrap();
    let results = db.results().unwrap();

    let all = StatisticsFilter::default();
    let runs = run_facts(
        &results,
        50,
        &UsualLaps::default(),
        &slotpilot_store::OwnTracks::default(),
    );
    let anna = driver_statistics(&runs, &all, 7, None).unwrap();
    let best: Vec<_> = anna
        .best_laps
        .iter()
        .map(|lap| (lap.track.id.as_str(), lap.time_s, lap.result))
        .collect();
    assert_eq!(best, [("home", 4.0, 1)]);
    let points: Vec<_> = anna
        .laps
        .iter()
        .map(|lap| (lap.result, lap.time_s))
        .collect();
    assert_eq!(points, [(1, 4.0), (2, 4.0)]);
    let car = car_statistics(&runs, &all, 3, None).unwrap();
    assert_eq!(car.best_laps[0].time_s, 4.0);

    let records = track_records(&results);
    assert_eq!(records.len(), 1);
    let home = &records[0];
    assert_eq!((home.fastest.time_s, home.fastest.result), (4.0, 1));
    let times = |laps: &[RecordLap]| -> Vec<_> {
        let laps = laps.iter();
        laps.map(|lap| (lap.lane, lap.time_s, lap.result)).collect()
    };
    assert_eq!(times(&home.drivers), [(Some(2), 4.0, 1)]);
    assert_eq!(times(&home.cars), [(Some(2), 4.0, 1)]);
    assert_eq!(times(&home.lanes), [(Some(2), 4.0, 1), (Some(1), 4.5, 1)]);
    assert_eq!(track_record(&results, "home"), Some(4.0));
}

/// Before the new version brings the database of 0.1.0 up to
/// date, it backs it up as it is.
#[test]
fn the_database_of_version_0_1_0_is_backed_up_before_it_migrates() {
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

/// The schema of the database at `path`, as `sqlite_master` holds it:
/// every table, index and other entry by kind and name, its SQL without
/// white space, which differs where a migration added columns.
fn schema_of(path: &Path) -> Vec<(String, String, String, Option<String>)> {
    let conn = rusqlite::Connection::open(path).unwrap();
    let rows = conn
        .prepare("SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name")
        .unwrap()
        .query_map([], |row| {
            let sql: Option<String> = row.get(3)?;
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                sql.map(|sql| sql.split_whitespace().collect()),
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert!(rows.len() > 40, "{rows:?}");
    rows
}

/// The schema of a new database of this version.
fn new_schema() -> Vec<(String, String, String, Option<String>)> {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("slotpilot.db");
    drop(Database::open(&path).unwrap());
    schema_of(&path)
}

/// A new database begins where 0.1.0 left off: the database of 0.1.0
/// brought up to date has the very schema of a new one.
#[test]
fn the_database_of_version_0_1_0_gets_the_schema_of_a_new_one() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("slotpilot.db");
    fs::copy(Path::new(DATA).join("slotpilot.db"), &path).unwrap();
    let version: i64 = rusqlite::Connection::open(&path)
        .unwrap()
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, 9);
    drop(Database::open(&path).unwrap());
    assert_eq!(schema_of(&path), new_schema());
}

/// A database of 0.2.0 gets the birth dates of drivers, who have none, and
/// the mark of guests, which nobody has, and
/// then has the very schema of a new one.
#[test]
fn the_database_of_version_0_2_0_gets_the_schema_of_a_new_one() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("slotpilot.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(SCHEMA_OF_0_2_0).unwrap();
    conn.execute_batch(
        "INSERT INTO settings (key, value) VALUES ('session_lifetime_s', '43200');
         INSERT INTO auto_backup_state (id, since) VALUES (1, 1797000000);
         INSERT INTO signup_desk (id) VALUES (1);
         INSERT INTO view_presets (slug, name, settings, in_menu)
             VALUES ('tv', 'TV', '{}', 1);
         INSERT INTO drivers (first_name, last_name, short_name)
             VALUES ('Jonas', 'Keller', 'JKE');
         PRAGMA user_version = 12;",
    )
    .unwrap();
    drop(conn);
    let pending = pending_migrations(&path).unwrap().unwrap();
    assert_eq!((pending.from, pending.to), (12, 26));
    let db = Database::open(&path).unwrap();
    assert!(db.presets().unwrap()[0].in_menu);
    let jonas = db.drivers().unwrap().remove(0);
    assert_eq!(jonas.name.full(), "Jonas Keller");
    assert_eq!(jonas.birth_date, None);
    assert!(!jonas.guest);
    drop(db);
    assert_eq!(schema_of(&path), new_schema());
    assert_eq!(pending_migrations(&path).unwrap(), None);
}

/// A database of 0.3.0 gets the schema of a new one too.
#[test]
fn the_database_of_version_0_3_0_gets_the_schema_of_a_new_one() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("slotpilot.db");
    write_installed(&path, "0.3.0");
    let pending = pending_migrations(&path).unwrap().unwrap();
    assert_eq!((pending.from, pending.to), (19, 26));
    drop(Database::open(&path).unwrap());
    assert_eq!(schema_of(&path), new_schema());
}

/// The database of version `version` at `path`, with series and evenings.
fn write_installed(path: &Path, version: &str) {
    let schema = match version {
        "0.1.0" => {
            fs::copy(Path::new(DATA).join("slotpilot.db"), path).unwrap();
            None
        }
        "0.2.0" => Some((SCHEMA_OF_0_2_0, 12)),
        "0.3.0" => Some((SCHEMA_OF_0_3_0, 19)),
        _ => panic!("no database of {version}"),
    };
    let conn = rusqlite::Connection::open(path).unwrap();
    if let Some((schema, version)) = schema {
        conn.execute_batch(schema).unwrap();
        conn.execute_batch(
            "INSERT INTO settings (key, value) VALUES ('session_lifetime_s', '43200');
             INSERT INTO auto_backup_state (id, since) VALUES (1, 1797000000);
             INSERT INTO signup_desk (id) VALUES (1);",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", version).unwrap();
    }
    conn.execute_batch(SERIES_AND_EVENINGS).unwrap();
}

/// The rows of `sql`, each as JSON.
fn rows_of(path: &Path, sql: &str) -> Vec<String> {
    let conn = rusqlite::Connection::open(path).unwrap();
    let mut statement = conn.prepare(sql).unwrap();
    let rows = statement.query_map([], |row| row.get(0)).unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

/// Series and race evenings of every version updated: the rounds, the
/// tables and the evenings driven stay as they were, the open evening goes
/// on, and every round is one evening.
#[test]
fn series_and_evenings_of_installed_versions_stay() {
    for version in ["0.1.0", "0.2.0", "0.3.0"] {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("slotpilot.db");
        write_installed(&path, version);
        let rounds = "SELECT json_array(id, series_id, name, date, track_id, race_result,
            qualifying_result) FROM series_rounds ORDER BY id";
        let driven = "SELECT json_array(id, name, started_at, finished_at, state)
            FROM evenings WHERE started_at IS NOT NULL ORDER BY id";
        let mut before = (rows_of(&path, rounds), rows_of(&path, driven));
        assert_eq!((before.0.len(), before.1.len()), (7, 6));
        // One without a name takes its evening's: both are called the same.
        before.0[4] = before.0[4].replace(r#"6,1,"""#, r#"6,1,"Third night""#);
        before.0[6] = before.0[6].replace(r#"8,3,"""#, r#"8,3,"Autumn night""#);

        let db = Database::open(&path).unwrap();
        assert_eq!(
            (rows_of(&path, rounds), rows_of(&path, driven)),
            before,
            "{version}"
        );
        let cup = db.series(SeriesId(1)).unwrap().unwrap();
        let order: Vec<_> = cup.rounds.iter().map(|round| round.id).collect();
        assert_eq!(order, [1, 6, 4, 3, 5]);
        let table = db.table_of(&cup).unwrap();
        let points: Vec<_> = table
            .rows
            .iter()
            .map(|row| {
                let cells: Vec<_> = row.cells.iter().map(|cell| cell.points).collect();
                (row.competitor.name.as_str(), row.total, cells)
            })
            .collect();
        assert_eq!(
            points,
            [
                ("Anna", 29, vec![Some(11), Some(10), None, Some(8), None]),
                ("Bert", 26, vec![Some(8), Some(8), None, Some(10), None]),
            ],
            "{version}"
        );
        assert!(cup.entrants.is_empty() && cup.plan.is_empty());

        // Each round is one evening: the one that drove for it, of two the
        // one whose race counts, else one that never began.
        let of_rounds: Vec<_> = (cup.rounds.iter())
            .map(|round| {
                let id = EveningId(round.evening.expect("an evening"));
                let evening = db.evening(id).unwrap().unwrap();
                assert_eq!(evening.day.round.as_ref().unwrap().round, round.id);
                (evening.has_begun().then_some(id.0), evening.status())
            })
            .collect();
        assert_eq!(
            of_rounds,
            [
                (Some(1), EveningStatus::Done),
                (Some(3), EveningStatus::Done),
                (None, EveningStatus::Planned),
                (None, EveningStatus::Done),
                (None, EveningStatus::Planned),
            ]
        );
        for alone in [2, 4] {
            let evening = db.evening(EveningId(alone)).unwrap().unwrap();
            assert_eq!(evening.day.round, None);
            assert_eq!(evening.status(), EveningStatus::Done);
        }
        // One whose race was assigned by hand is its round's too, and its
        // points stay.
        let autumn = db.series(SeriesId(3)).unwrap().unwrap();
        let round = &autumn.rounds[0];
        assert_eq!((autumn.rounds.len(), round.evening), (1, Some(6)));
        assert_eq!(round.name, "Autumn night");
        let totals: Vec<_> = (db.table_of(&autumn).unwrap().rows.iter())
            .map(|row| (row.competitor.name.clone(), row.total))
            .collect();
        assert_eq!(totals, [("Anna".to_owned(), 10), ("Bert".to_owned(), 8)]);
        // The last to drive first, then what is planned, then what is done.
        let shown: Vec<_> = db
            .all_evenings()
            .unwrap()
            .into_iter()
            .map(|evening| (evening.name, evening.day.date))
            .collect();
        let shown: Vec<_> = shown
            .iter()
            .map(|(name, date)| (name.as_str(), date.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Tonight", Some("2026-12-29")),
                ("Night race", Some("2026-12-31")),
                ("", None),
                ("Fourth night", Some("2026-11-21")),
                ("Third night", Some("2026-11-20")),
                ("", Some("2026-10-30")),
                ("Autumn night", Some("2026-10-15")),
                ("Second night", Some("2026-10-09")),
                ("Opening", Some("2026-10-02")),
                ("", Some("2026-01-05")),
            ],
            "{version}"
        );

        // The open evening goes on where it was.
        let mut open = db.open_evening().unwrap().unwrap();
        assert_eq!((open.id, open.current), (5, Some(1)));
        assert_eq!(open.run_saved("quali-5"), Some(1));
        db.save_evening(&open).unwrap();
        assert_eq!(db.open_evening().unwrap(), Some(open));

        // Ids of deleted ones do not come back.
        let new = db
            .plan_evenings(
                Some(SeriesId(1)),
                &[slotpilot_store::EveningInput::default()],
            )
            .unwrap();
        assert!(new[0].0 > 8 + 4, "{new:?}");
        let cup = db.series(SeriesId(1)).unwrap().unwrap();
        assert_eq!(cup.rounds.last().unwrap().id, 10);
        drop(db);
        let conn = rusqlite::Connection::open(&path).unwrap();
        let broken: i64 = conn
            .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(broken, 0);
    }
}

/// Everything an installed version kept that goes to another installation
/// gets a UUID with the update, once, and nothing says when it changed.
#[test]
fn whatever_installed_versions_kept_gets_a_uuid() {
    fn collect<I: Item>(db: &Database, ids: impl IntoIterator<Item = I>, uuids: &mut Vec<String>) {
        for id in ids {
            let uuid = db.uuid(id).unwrap().expect("every item has a UUID");
            assert_eq!(uuid.get_version_num(), 4);
            assert_eq!(
                db.item_of_uuid::<I>(uuid).unwrap().unwrap().number(),
                id.number()
            );
            assert_eq!(db.changed_at(id).unwrap(), None);
            uuids.push(uuid.to_string());
        }
    }
    let all = |db: &Database| {
        let mut uuids = Vec::new();
        collect(
            db,
            db.drivers().unwrap().iter().map(|driver| driver.id),
            &mut uuids,
        );
        collect(db, db.cars().unwrap().iter().map(|car| car.id), &mut uuids);
        collect(
            db,
            db.teams().unwrap().iter().map(|team| team.id),
            &mut uuids,
        );
        let series = db.series_list().unwrap();
        collect(
            db,
            series.iter().map(|series| SeriesId(series.id)),
            &mut uuids,
        );
        let evenings = db.all_evenings().unwrap();
        collect(
            db,
            evenings.iter().map(|evening| EveningId(evening.id)),
            &mut uuids,
        );
        collect(
            db,
            db.results().unwrap().iter().map(|saved| saved.id),
            &mut uuids,
        );
        uuids
    };
    for version in ["0.1.0", "0.2.0", "0.3.0"] {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("slotpilot.db");
        write_installed(&path, version);
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "INSERT INTO drivers (first_name, short_name) VALUES ('Cleo', 'CLE');
             INSERT INTO cars (name) VALUES ('Old 911');
             INSERT INTO teams (name, short_name) VALUES ('Old boys', 'OLD');",
        )
        .unwrap();
        drop(conn);
        let db = Database::open(&path).unwrap();
        let uuids = all(&db);
        assert!(uuids.len() > 15, "{version}: {}", uuids.len());
        let distinct: std::collections::HashSet<_> = uuids.iter().collect();
        assert_eq!(distinct.len(), uuids.len(), "{version}");
        drop(db);
        assert_eq!(all(&Database::open(&path).unwrap()), uuids, "{version}");
    }
}

/// The speech settings as 0.1.0 to 0.3.0 kept them are read as the table
/// that speaks as they did, without a change of the database; saved, they
/// are kept as the table.
#[test]
fn the_former_speech_settings_become_the_table() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("slotpilot.db");
    fs::copy(Path::new(DATA).join("slotpilot.db"), &path).unwrap();
    let mut db = Database::open(&path).unwrap();
    assert_eq!(db.speech_settings().unwrap(), SpeechSettings::default());

    for (output, speak, on) in [
        (
            "auto",
            true,
            "piper-de espeak-ng-en piper espeak-ng browser",
        ),
        ("server", true, "piper-de espeak-ng-en piper espeak-ng"),
        ("browser", true, "browser"),
        (
            "off",
            false,
            "piper-de espeak-ng-en piper espeak-ng browser",
        ),
    ] {
        let stored = json!({
            "output": output, "muted": ["penalty"], "short": ["finished"], "prepare": false,
            "voices": {"de": "de_DE-kerstin-low", "en": "espeak-ng"},
            "pronunciations": {"de": {"Chaos": "Kaos"}},
        });
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute(
                "INSERT INTO settings (key, value) VALUES ('speech', ?1)
                     ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                [stored.to_string()],
            )
            .unwrap();
        let settings = db.speech_settings().unwrap();
        let ids: Vec<_> = settings
            .entries
            .iter()
            .filter(|entry| entry.on)
            .map(|entry| entry.id.as_str())
            .collect();
        assert_eq!((settings.speak, ids.join(" ").as_str()), (speak, on));
        let kerstin = SpeechEntryKind::Piper {
            voice: Some("de_DE-kerstin-low".to_owned()),
        };
        assert!(settings.entries.iter().any(|entry| entry.kind == kerstin));
        assert_eq!(settings.fallback_after_s, 5);
        assert_eq!(settings.muted, ["penalty".to_owned()].into());
        assert_eq!(settings.short, ["finished".to_owned()].into());
        assert!(!settings.prepare);
        assert_eq!(settings.pronunciations["de"].len(), 1);

        db.set_speech_settings(&settings).unwrap();
        assert_eq!(db.speech_settings().unwrap(), settings);
    }
}

/// The pins of the devices 0.1.0 and 0.2.0 called legacy stay known, under
/// the ids the connectors give today.
#[test]
fn the_pins_of_the_devices_once_called_legacy_stay_known() {
    let folder = tempfile::tempdir().unwrap();
    let of_0_1_0 = folder.path().join("v0.1.0.db");
    fs::copy(Path::new(DATA).join("slotpilot.db"), &of_0_1_0).unwrap();
    let of_0_2_0 = folder.path().join("v0.2.0.db");
    let conn = rusqlite::Connection::open(&of_0_2_0).unwrap();
    conn.execute_batch(SCHEMA_OF_0_2_0).unwrap();
    conn.execute_batch("PRAGMA user_version = 12;").unwrap();
    drop(conn);
    for path in [of_0_1_0, of_0_2_0] {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            r#"INSERT INTO device_pins (device_id, pins, seen_at) VALUES
                ('legacy-due:/dev/legacy-due:0',
                 '[{"number":1,"label":"","input":true,"output":false}]', 100),
                ('legacy-usb-box:3',
                 '[{"number":2,"label":"","input":false,"output":true}]', 200),
                ('F00D', '[]', 300);
            INSERT INTO track_devices VALUES
                ('club', 'legacy-due:/dev/legacy-due:0'), ('home', 'F00D');
            INSERT INTO track_device_pins VALUES
                ('club', 'due', 'legacy-due:/dev/legacy-due:0'),
                ('club', 'relays', 'legacy-usb-box:3'),
                ('home', 'main', 'F00D');
            INSERT INTO settings (key, value) VALUES ('serial_port_devices',
                '[{"device_id":"legacy-due:COM3","names":["legacy-due:COM3"],"usb":null},
                  {"device_id":"F00D","names":["COM4"],"usb":null}]');"#,
        )
        .unwrap();
        drop(conn);

        let db = Database::open(&path).unwrap();
        let due = "cockpitxp-due:/dev/legacy-due:0";
        let known = db.device_pins(due).unwrap().unwrap();
        assert_eq!((known.pins[0].number, known.seen_at_s), (1, 100));
        let known = db.device_pins("cockpitxp-usb-box:3").unwrap().unwrap();
        assert_eq!((known.pins[0].number, known.seen_at_s), (2, 200));
        assert!(db.device_pins("F00D").unwrap().is_some());
        assert_eq!(db.device_pins("legacy-usb-box:3").unwrap(), None);
        assert_eq!(db.track_device("club").unwrap().as_deref(), Some(due));
        assert_eq!(db.track_device("home").unwrap().as_deref(), Some("F00D"));
        let of = |track: &str, device: &str| {
            db.track_profile_device(track, DeviceId::new(device).unwrap())
                .unwrap()
        };
        assert_eq!(of("club", "due").as_deref(), Some(due));
        assert_eq!(of("club", "relays").as_deref(), Some("cockpitxp-usb-box:3"));
        assert_eq!(of("home", "main").as_deref(), Some("F00D"));
        let ports = db.port_devices().unwrap();
        assert_eq!(ports[0].device_id, "cockpitxp-due:COM3");
        assert_eq!(ports[0].names, ["legacy-due:COM3"]);
        assert_eq!(ports[1].device_id, "F00D");
    }
}

/// The design of the certificates printed last, as 0.1.0
/// keeps it: the design's name in the `certificate_design` setting. Each
/// stays the design chosen, and the value stays as it was.
#[test]
fn the_certificate_design_version_0_1_0_kept_stays_chosen() {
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
