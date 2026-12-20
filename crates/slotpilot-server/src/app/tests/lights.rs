//! Tests of the start lights on the controller's lamps and on LED start
//! lights, and of their lamps tested in setup.

use super::*;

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
        let shown: String = board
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
fn a_command_refused_during_the_countdown_still_shows_it_called_off() {
    let folder = tempfile::tempdir().unwrap();
    let races = folder.path().join("races");
    std::fs::create_dir(&races).unwrap();
    std::fs::write(
        races.join("lights.json"),
        r#"{"format": "slotpilot.race", "version": 1, "name": "Lights",
                "mode": {"kind": "laps", "laps": 10}, "finish": "each_driver",
                "pause": {"running_lap": "continue", "race_clock": "runs"},
                "start_lights": {"race": "race_control", "resume": "f1"}}"#,
    )
    .unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, _events) = app_on(&folder, db);
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"resume"}"#, STAFF).unwrap();
    assert_eq!(snapshot(&app)["start_lights"]["counting"], true);
    let mut updates = app.subscribe();
    // Any command but a start calls the countdown off, also one refused,
    // and every browser sees that.
    assert_eq!(
        app.handle(r#"{"type":"back_to_setup"}"#, STAFF),
        Err(ErrorCode::NotAllowed)
    );
    let shown: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
    assert_eq!(shown["type"], "snapshot");
    assert_eq!(shown["state"], "paused");
    assert_eq!(shown["start_lights"]["counting"], false);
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
