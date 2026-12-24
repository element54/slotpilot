//! The sample race: a short race built into the service, for previews of
//! the race views without a race of one's own.
//!
//! It is a `slotpilot.result` file (`assets/sample-result.json`), driven once
//! on the simulator by the test `the_sample_race_is_driven_on_the_simulator`
//! (`UPDATE_SAMPLE=1` writes it anew): four lanes with fuel, five-light start
//! lights, a pause, a penalty and a refuelling stop, with invented names. A
//! display plays it for itself as result 0 (`/ws?replay=0`), which no saved
//! result has. It is replayed like an imported result: nothing is looked up
//! in the database or the track profiles, so its lanes have the replay's own
//! colours and no track logo. Its scenes, the moments worth showing, are
//! worked out from its replay.

use std::sync::{Arc, OnceLock};

use serde::Serialize;
use slotpilot_store::{RaceResult, ResultId, SavedResult};
use utoipa::ToSchema;

use crate::protocol::{RaceStatus, Snapshot};
use crate::replay::{Known, Replay};

/// The result id of the sample race: only a display's own replay knows it.
pub const SAMPLE_RESULT: i64 = 0;

/// The sample race as a `slotpilot.result` file.
const SAMPLE_JSON: &str = include_str!("../assets/sample-result.json");

/// How finely the replay is searched for the scenes, in ms.
const SCAN_MS: u64 = 100;
/// How long before its first driver finishes the race is shown racing.
const RACING_BEFORE_FINISH_MS: u64 = 1_500;
/// How long after the run's end the winner screen is shown.
const FINISHED_AFTER_MS: u64 = 2_000;
/// How many red lights the start lights scene shows.
const SCENE_REDS: u8 = 3;

/// A moment of the sample race worth showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PreviewSceneKind)]
pub enum SceneKind {
    /// The start lights count down: three reds on.
    StartLights,
    /// Every lane races, a little before the first driver finishes.
    Racing,
    /// The race is paused.
    Paused,
    /// The race is over: the winner screen with its podium.
    Finished,
}

/// A scene of the sample race and where its replay shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PreviewScene)]
pub struct Scene {
    pub scene: SceneKind,
    /// Where the replay shows it, in ms from its beginning.
    pub at_ms: u64,
}

/// The sample race, its replay built once.
struct Sample {
    replay: Arc<Replay>,
    scenes: Vec<Scene>,
}

fn sample() -> &'static Sample {
    static SAMPLE: OnceLock<Sample> = OnceLock::new();
    SAMPLE.get_or_init(|| {
        let result: RaceResult =
            serde_json::from_str(SAMPLE_JSON).expect("the sample race is a result file");
        let saved = SavedResult {
            id: ResultId(SAMPLE_RESULT),
            run: "sample".to_owned(),
            result,
            certificate: None,
            imported: true,
            past: None,
            name: None,
        };
        let replay = Replay::new(&saved, std::slice::from_ref(&saved), Known::default())
            .expect("the sample race is a race");
        let scenes = scenes_of(&replay);
        Sample {
            replay: Arc::new(replay),
            scenes,
        }
    })
}

/// The replay of the sample race.
pub fn replay() -> Arc<Replay> {
    sample().replay.clone()
}

/// The scenes of the sample race, in the order its replay shows them.
pub fn scenes() -> Vec<Scene> {
    sample().scenes.clone()
}

/// The scenes `replay` shows, in order; a scene it lacks is left out.
fn scenes_of(replay: &Replay) -> Vec<Scene> {
    let moments: Vec<(u64, Snapshot)> = (0..=replay.length_ms() / SCAN_MS)
        .map(|step| step * SCAN_MS)
        .map(|at| (at, replay.snapshot(at)))
        .collect();
    let first = |wanted: &dyn Fn(&Snapshot) -> bool| {
        moments
            .iter()
            .find(|(_, snapshot)| wanted(snapshot))
            .map(|(at, _)| *at)
    };
    let start_lights = first(&|snapshot| {
        snapshot
            .start_lights
            .as_ref()
            .is_some_and(|lights| lights.counting && lights.red >= SCENE_REDS)
    });
    let paused = first(&|snapshot| snapshot.state == RaceStatus::Paused).map(|begin| {
        let end = moments
            .iter()
            .find(|(at, snapshot)| *at > begin && snapshot.state != RaceStatus::Paused)
            .map_or(replay.length_ms(), |(at, _)| *at);
        round_down(begin + (end - begin) / 2)
    });
    let racing =
        first(&|snapshot| snapshot.standings.iter().any(|s| s.finished)).and_then(|finish| {
            let before = finish.saturating_sub(RACING_BEFORE_FINISH_MS);
            moments
                .iter()
                .rev()
                .find(|(at, snapshot)| *at <= before && snapshot.state == RaceStatus::Running)
                .map(|(at, _)| *at)
        });
    let finished =
        first(&|snapshot| snapshot.state == RaceStatus::Over && snapshot.podium.is_some())
            .map(|over| (over + FINISHED_AFTER_MS).min(replay.length_ms()));
    let mut scenes: Vec<Scene> = [
        (SceneKind::StartLights, start_lights),
        (SceneKind::Racing, racing),
        (SceneKind::Paused, paused),
        (SceneKind::Finished, finished),
    ]
    .into_iter()
    .filter_map(|(scene, at_ms)| {
        Some(Scene {
            scene,
            at_ms: at_ms?,
        })
    })
    .collect();
    scenes.sort_by_key(|scene| scene.at_ms);
    scenes
}

fn round_down(at_ms: u64) -> u64 {
    at_ms / SCAN_MS * SCAN_MS
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Mutex;
    use std::time::Duration;

    use serde_json::{Value, json};
    use slotpilot_cc_sim::{SIMULATOR_LANES, Simulator};
    use slotpilot_core::{FuelRules, LockExt, RaceMode};
    use slotpilot_store::{
        CarInput, Database, DriverInput, Melodies, Photos, ProfileDir, ResultKind, Role,
    };

    use super::*;
    use crate::app::App;
    use crate::devices::DeviceGroup;
    use crate::protocol::ReplayScope;
    use crate::replay::{ReplayChange, ReplayPlayer};
    use crate::roster::Roster;
    use crate::session::Session;

    /// Where the sample race is kept, from the crate's folder.
    const SAMPLE_FILE: &str = "assets/sample-result.json";

    /// The lane colours of a replay without a track profile, as
    /// `replay.rs` has them.
    const REPLAY_COLORS: [&str; 4] = ["#3b82f6", "#ef4444", "#22c55e", "#eab308"];

    /// The drivers of the sample race, invented, lane by lane.
    const DRIVERS: [(&str, &str, &str); 4] = [
        ("Tilda", "Brenner", "BRE"),
        ("Jonas", "Vale", "VAL"),
        ("Rosa", "Quint", "QUI"),
        ("Emil", "Hartwig", "HAR"),
    ];
    /// Their cars, named after their kind and lane colour.
    const CARS: [&str; 4] = [
        "Blue Coupé",
        "Red Roadster",
        "Green Prototype",
        "Yellow Speedster",
    ];
    /// The lap time of each car, in ms, before a little wobble.
    const LAP_MS: [u64; 4] = [4_000, 4_150, 4_300, 4_450];
    /// How many laps the sample race has.
    const LAPS: usize = 8;

    /// How far the clock moves at each step of the drive, in ms.
    const STEP_MS: u64 = 10;

    /// Drives the sample race on the simulator, its clock moved by hand,
    /// and gives its result as exported: lane 1 gets a time penalty, lane
    /// 3 refuels at its fourth pass, and race control pauses the race for
    /// a few seconds.
    fn drive() -> RaceResult {
        let folder = tempfile::tempdir().unwrap();
        let profile_dir = ProfileDir::new(folder.path());
        profile_dir.create_defaults().unwrap();
        let defaults = profile_dir.load();
        let mut track = defaults.tracks[0].clone();
        track.id = "sample".to_owned();
        track.name = "Sample track".to_owned();
        track.lanes = REPLAY_COLORS
            .iter()
            .map(|color| slotpilot_store::LaneProfile {
                color: (*color).to_owned(),
                ..track.lanes[0].clone()
            })
            .collect();
        profile_dir.create_track(&track).unwrap();
        let mut race = defaults
            .races
            .iter()
            .find(|race| race.id == "laps-10")
            .unwrap()
            .clone();
        race.id = "sample".to_owned();
        race.name = "Sample race".to_owned();
        race.rules.mode = RaceMode::Laps(LAPS);
        race.rules.fuel = Some(FuelRules {
            consumption_per_lap: 11.0,
            ..FuelRules::default()
        });
        profile_dir.create_race(&race).unwrap();
        let profiles = profile_dir.load();

        let time = Arc::new(Mutex::new(Duration::ZERO));
        let reader = time.clone();
        let (sim, connection) =
            Simulator::with_clock(SIMULATOR_LANES, Arc::new(move || *reader.lock_or_recover()));
        let devices = DeviceGroup::single(crate::devices::stand_in(), connection.controller);
        let session = Session::new(devices, profiles.tracks, profiles.races).unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let roster = Roster::new(db, Photos::new(folder.path()), Melodies::new(folder.path()));
        let app = App::new(session, sim.clone(), profile_dir, roster);
        let events = connection.events;
        let staff = Some(Role::RaceControl);
        let command = |message: Value| app.handle(&message.to_string(), staff).unwrap();
        let deliver = || {
            while let Ok(event) = events.try_recv() {
                app.main_event(event);
            }
        };

        command(json!({"type": "select_track", "id": "sample"}));
        command(json!({"type": "select_kind", "kind": "race"}));
        command(json!({"type": "select_race", "id": "sample"}));
        for (lane, ((first, last, short), car)) in DRIVERS.iter().zip(CARS).enumerate() {
            let (driver, car) = {
                let db = app.roster().db();
                let driver = db
                    .create_driver(&DriverInput {
                        first_name: (*first).to_owned(),
                        last_name: Some((*last).to_owned()),
                        short_name: (*short).to_owned(),
                        spoken_name: None,
                        birth_date: None,
                        guest: None,
                    })
                    .unwrap();
                let car = db
                    .create_car(&CarInput {
                        name: car.to_owned(),
                        scale: Some(32),
                        ..CarInput::default()
                    })
                    .unwrap();
                (driver.id.0, car.id.0)
            };
            command(json!({"type": "assign_lane", "lane": lane, "driver": driver, "car": car}));
        }

        let mut now = 0;
        let at = |ms: u64| *time.lock_or_recover() = Duration::from_millis(ms);
        command(json!({"type": "start"}));
        // The start lights count down until they go out.
        let lights_out = loop {
            now += STEP_MS;
            at(now);
            app.tick();
            let snapshot = app.session().snapshot();
            let out = snapshot
                .start_lights
                .as_ref()
                .is_none_or(|lights| !lights.counting);
            if snapshot.state == RaceStatus::Running && out {
                break now;
            }
            assert!(now < 30_000, "the start lights never went out");
        };

        let penalty_at = lights_out + 6_000;
        let pause_at = lights_out + 13_000;
        let resume_at = pause_at + 4_500;
        // A seeded wobble of the lap times, up to ±250 ms.
        let mut seed: u64 = 7;
        let mut wobble = move || {
            seed = seed * 16_807 % 2_147_483_647;
            (seed % 501) as i64 - 250
        };
        // The grid is past the line: the first pass ends lap 1.
        let mut next: Vec<u64> = (0..4)
            .map(|lane| lights_out + LAP_MS[lane] + 300 + lane as u64 * 120)
            .collect();
        let mut passes = [0; 4];
        let mut leave_at: [Option<u64>; 4] = [None; 4];
        loop {
            now += STEP_MS;
            at(now);
            if now == penalty_at {
                command(json!({"type": "give_penalty", "lane": 0, "name": "Pushing",
                               "penalty": {"kind": "time", "time_ms": 5_000}}));
            }
            if now == pause_at {
                command(json!({"type": "pause"}));
                for time in &mut next {
                    *time += resume_at - pause_at;
                }
            }
            if now == resume_at {
                command(json!({"type": "resume"}));
            }
            let paused = (pause_at..resume_at).contains(&now);
            let finished: Vec<bool> = {
                let snapshot = app.session().snapshot();
                (0..4)
                    .map(|lane| {
                        snapshot
                            .standings
                            .iter()
                            .any(|standing| standing.lane == lane && standing.finished)
                    })
                    .collect()
            };
            for lane in 0..4 {
                if leave_at[lane].is_some_and(|leave| now >= leave) {
                    leave_at[lane] = None;
                    sim.leave(lane).unwrap();
                    deliver();
                }
                if paused || finished[lane] || leave_at[lane].is_some() || now < next[lane] {
                    continue;
                }
                passes[lane] += 1;
                sim.pass(lane).unwrap();
                deliver();
                let lap = LAP_MS[lane].saturating_add_signed(wobble());
                if lane == 2 && passes[lane] == 4 {
                    // Stands on the sensor to refuel.
                    leave_at[lane] = Some(now + 3_500);
                    next[lane] = now + 3_500 + lap;
                } else {
                    sim.leave(lane).unwrap();
                    deliver();
                    next[lane] = now + lap;
                }
            }
            app.tick();
            if app.session().snapshot().state == RaceStatus::Over {
                break;
            }
            assert!(now < lights_out + 120_000, "the race never ended");
        }
        app.tick();
        let mut result = app
            .roster()
            .db()
            .results()
            .unwrap()
            .into_iter()
            .find(|saved| saved.result.kind == ResultKind::Race)
            .expect("the race was saved")
            .result;
        // Written when the file was made: a fixed evening instead.
        let seconds = now / 1_000;
        result.started_at = "2026-06-13T18:00:00Z".to_owned();
        result.ended_at = format!("2026-06-13T18:{:02}:{:02}Z", seconds / 60, seconds % 60);
        result
    }

    /// The result file's schema.
    fn validator() -> jsonschema::Validator {
        let schema: Value = serde_json::from_str(include_str!(
            "../../../schemas/slotpilot.result.v1.schema.json"
        ))
        .unwrap();
        jsonschema::draft202012::new(&schema).unwrap()
    }

    /// Whether `result` has all the sample race shows.
    fn assert_fit(result: &RaceResult) {
        assert_eq!(result.kind, ResultKind::Race);
        assert_eq!(result.entries.len(), 4);
        assert!(result.entries.iter().all(|entry| entry.finished));
        assert!(result.gauges.is_some(), "the fuel gauges are kept");
        let kinds: Vec<_> = result.events.iter().map(|event| event.kind).collect();
        for wanted in [
            slotpilot_store::ResultEventKind::Countdown,
            slotpilot_store::ResultEventKind::Pause,
            slotpilot_store::ResultEventKind::Resume,
            slotpilot_store::ResultEventKind::Refuel,
        ] {
            assert!(kinds.contains(&wanted), "{wanted:?} missing");
        }
        assert_eq!(result.penalties.len(), 1);
    }

    #[test]
    fn the_sample_race_is_driven_on_the_simulator() {
        let result = drive();
        assert_fit(&result);
        let json = result.to_json();
        assert!(validator().is_valid(&serde_json::from_str(&json).unwrap()));
        if std::env::var_os("UPDATE_SAMPLE").is_some() {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SAMPLE_FILE);
            std::fs::write(path, json).unwrap();
        }
    }

    #[test]
    fn the_sample_race_is_a_valid_result_file() {
        let file: Value = serde_json::from_str(SAMPLE_JSON).unwrap();
        let errors: Vec<String> = validator()
            .iter_errors(&file)
            .map(|error| format!("{error} at {}", error.instance_path()))
            .collect();
        assert!(errors.is_empty(), "{errors:#?}");
        assert_fit(&serde_json::from_value(file).unwrap());
    }

    #[test]
    fn the_sample_race_is_result_zero_and_names_nobody_from_the_database() {
        let replay = replay();
        assert_eq!(replay.result(), SAMPLE_RESULT);
        let racing = scenes()
            .into_iter()
            .find(|scene| scene.scene == SceneKind::Racing)
            .unwrap();
        let snapshot = replay.snapshot(racing.at_ms);
        let colors: Vec<&str> = snapshot
            .track
            .lanes
            .iter()
            .map(|lane| lane.color.as_str())
            .collect();
        assert_eq!(colors, REPLAY_COLORS);
        assert_eq!(snapshot.track.logo, None);
        for lane in &snapshot.track.lanes {
            let driver = lane.driver.as_ref().unwrap();
            assert_eq!(driver.photo, None);
            assert!(
                DRIVERS
                    .iter()
                    .any(|(first, last, _)| { driver.name == format!("{first} {last}") })
            );
        }
    }

    #[test]
    fn each_scene_shows_what_it_is_named_after() {
        let replay = replay();
        let scenes = scenes();
        let kinds: Vec<SceneKind> = scenes.iter().map(|scene| scene.scene).collect();
        assert_eq!(
            kinds,
            [
                SceneKind::StartLights,
                SceneKind::Paused,
                SceneKind::Racing,
                SceneKind::Finished
            ]
        );
        for Scene { scene, at_ms } in scenes {
            assert_eq!(at_ms % SCAN_MS, 0, "{scene:?}");
            let snapshot = replay.snapshot(at_ms);
            match scene {
                SceneKind::StartLights => {
                    let lights = snapshot.start_lights.unwrap();
                    assert!(lights.counting);
                    assert_eq!(lights.red, SCENE_REDS);
                    assert!(!lights.green);
                    assert_eq!(snapshot.state, RaceStatus::Setup);
                }
                SceneKind::Racing => {
                    assert_eq!(snapshot.state, RaceStatus::Running);
                    assert_eq!(snapshot.standings.len(), 4);
                    assert!(snapshot.standings.iter().all(|s| s.laps > 1 && !s.finished));
                    assert!(snapshot.standings.iter().all(|s| s.fuel.is_some()));
                    let penalised: Vec<(usize, u64)> = snapshot
                        .standings
                        .iter()
                        .filter(|s| s.penalty_ms > 0)
                        .map(|s| (s.lane, s.penalty_ms))
                        .collect();
                    assert_eq!(penalised, [(0, 5_000)]);
                }
                SceneKind::Paused => {
                    assert_eq!(snapshot.state, RaceStatus::Paused);
                    assert!(snapshot.start_lights.unwrap().yellow);
                    assert!(snapshot.standings.iter().all(|s| s.laps >= 1));
                }
                SceneKind::Finished => {
                    assert_eq!(snapshot.state, RaceStatus::Over);
                    let podium = snapshot.podium.unwrap();
                    assert_eq!(podium.entries.len(), 4);
                }
            }
        }
    }

    #[test]
    fn a_display_plays_the_sample_for_itself() {
        let replay = replay();
        let scene = scenes()[1];
        let mut player = ReplayPlayer::new(replay, std::time::Instant::now());
        player
            .change(
                ReplayChange {
                    speed: None,
                    paused: Some(true),
                    at_ms: Some(scene.at_ms),
                },
                std::time::Instant::now(),
            )
            .unwrap();
        let dto = player.dto(ReplayScope::Own, Vec::new());
        assert_eq!(dto.result, SAMPLE_RESULT);
        assert_eq!(dto.at_ms, scene.at_ms);
        assert!(dto.paused);
        assert!(dto.snapshot.pursuit_preview.is_empty());
    }
}
