//! Races on a Carrera Digital Control Unit, end to end through the
//! service with the fake Control Unit of `slotpilot-cc-carrera-cu` on its
//! cable: its start lights, its start key, false starts, pauses and what
//! the service leaves out with it.

use slotpilot_cc_carrera_cu::{self as cu, fake::FakeCu, fake::Settings};

use super::*;

/// Two lanes on a Control Unit on its cable at `COM9`, with `buttons`;
/// lane 1 has a check lane's timing point.
/// A track on a Control Unit. Its first pass starts the timing and is never
/// a lap, however long after the green lights the test sends it.
fn control_unit_track(buttons: Value) -> String {
    json!({
        "format": "slotpilot.track", "version": 2, "name": "Digital",
        "grid": "before_line",
        "devices": [{"id": "cu", "name": "Control Unit", "main": true,
                     "connection": {"kind": "carrera_cu_serial", "port": "COM9"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05, "timing_points": [{}]},
            {"color": "#ef4444", "min_lap_s": 0.05}
        ],
        "buttons": buttons,
    })
    .to_string()
}

/// An app on a track on the fake Control Unit `fake`, connected by the
/// thread of the main device's link (stopped by [`Running::stop`]).
struct Running {
    app: App,
    fake: FakeCu,
    thread: Option<std::thread::JoinHandle<()>>,
    _folder: TempDir,
}

impl Running {
    fn stop(mut self) {
        self.app.link().stop();
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

/// The app on a Control Unit whose start key does what `buttons` say,
/// connected and in setup; its countdown takes a step every 30 ms.
fn on_control_unit(buttons: Value) -> Running {
    let (app, _events, folder) = app();
    let fake = FakeCu::new(Settings {
        step: Duration::from_millis(30),
        ..Settings::default()
    });
    let opened = fake.clone();
    let opener: crate::connector::Opener = Box::new(move |device, _config| {
        let crate::connector::Device::CarreraCu(port) = device else {
            panic!("{device:?}");
        };
        cu::serial::start_at(port, opened.serial(), cu::Timing::default())
            .map(crate::connector::Opened::from)
            .map_err(crate::connector::Failure::from)
    });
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
    fs::write(
        folder.path().join("tracks/digital.json"),
        control_unit_track(buttons),
    )
    .unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"digital"}"#, STAFF)
        .unwrap();
    wait_for_status(&app, |s| s["devices"][0]["state"] == "connected");
    // The connection reads the Control Unit's status before a key pressed
    // at the track can tell.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !fake.state().received.iter().any(|frame| frame == b"?") {
        assert!(Instant::now() < deadline, "no status asked");
        std::thread::sleep(Duration::from_millis(2));
    }
    std::thread::sleep(Duration::from_millis(20));
    Running {
        app,
        fake,
        thread: Some(thread),
        _folder: folder,
    }
}

/// Waits until the fake Control Unit's start lights show `start`.
fn wait_for_lights(fake: &FakeCu, start: u8) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while fake.start() != start {
        assert!(
            Instant::now() < deadline,
            "the start lights show {}, not {start}",
            fake.start()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Waits until an announcement of `kind` was sent on `updates`.
fn wait_for_announcement(updates: &mut broadcast::Receiver<String>, kind: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match updates.try_recv() {
            Ok(text) => {
                let message: Value = serde_json::from_str(&text).unwrap();
                if message["type"] != "announcements" {
                    continue;
                }
                let events = message["events"].as_array().unwrap();
                if let Some(event) = events.iter().find(|event| event["kind"] == kind) {
                    return event.clone();
                }
            }
            Err(_) => {
                assert!(Instant::now() < deadline, "no {kind} announced");
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }
}

#[test]
fn a_race_counts_down_on_the_control_units_own_start_lights() {
    // The race profiles of the test have no start lights: the Control
    // Unit's count down all the same.
    let running = on_control_unit(json!([]));
    let app = &running.app;
    running.fake.hold_at(Some(6));
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    let counting = snapshot(app);
    assert_eq!(counting["state"], "setup");
    assert_eq!(counting["start_lights"]["counting"], true);
    assert_eq!(counting["start_lights"]["mode"], "f1");
    // Pressed twice: all reds, then the countdown.
    let lights = wait_for_snapshot(app, |s| s["start_lights"]["red"].as_u64() >= Some(3));
    assert_eq!(lights["start_lights"]["counting"], true);
    running.fake.hold_at(None);
    // Lights out at 7: the race runs.
    wait_for_snapshot(app, |s| s["state"] == "running");
    wait_for_lights(&running.fake, 0);
    running.fake.pass(1);
    std::thread::sleep(Duration::from_millis(80));
    running.fake.pass(1);
    wait_for_snapshot(app, |s| s["standings"][0]["laps"] == 1);
    running.stop();
}

#[test]
fn a_false_start_counts_down_again_without_a_penalty() {
    let running = on_control_unit(json!([]));
    let app = &running.app;
    let mut updates = app.subscribe();
    running.fake.hold_at(Some(3));
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_lights(&running.fake, 3);
    running.fake.false_start();
    wait_for_announcement(&mut updates, "false_start_restart");
    // Still counting: the Control Unit is pressed back to all reds and on
    // to a new countdown, which starts the race.
    assert_eq!(snapshot(app)["start_lights"]["counting"], true);
    running.fake.hold_at(None);
    let started = wait_for_snapshot(app, |s| s["state"] == "running");
    assert!(
        started["standings"]
            .as_array()
            .unwrap()
            .iter()
            .all(|standing| standing["penalty_ms"] == 0)
    );
    running.stop();
}

#[test]
fn a_pause_halts_every_car_and_a_resume_counts_down_on_the_control_unit() {
    let running = on_control_unit(json!([]));
    let app = &running.app;
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(app, |s| s["state"] == "running");
    app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
    // The Control Unit's start key: every car stops, all reds on.
    wait_for_lights(&running.fake, 1);
    running.fake.hold_at(Some(2));
    app.handle(r#"{"type":"resume"}"#, STAFF).unwrap();
    let resuming = snapshot(app);
    assert_eq!(resuming["state"], "paused");
    assert_eq!(resuming["start_lights"]["counting"], true);
    running.fake.hold_at(None);
    wait_for_snapshot(app, |s| s["state"] == "running");
    wait_for_lights(&running.fake, 0);
    running.stop();
}

#[test]
fn the_start_key_is_chaos_unless_the_track_profile_says_start() {
    // Chaos: in setup the Control Unit alone acts on it.
    let running = on_control_unit(json!([]));
    let app = &running.app;
    running.fake.press_start_key();
    wait_for_lights(&running.fake, 1);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(snapshot(app)["state"], "setup");
    assert_eq!(snapshot(app)["start_lights"], Value::Null);
    // Pressed again, the Control Unit counts down and lets the cars go.
    running.fake.press_start_key();
    wait_for_lights(&running.fake, 0);
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(app, |s| s["state"] == "running");
    // While the race runs it stops every car: a pause, called as chaos.
    let mut updates = app.subscribe();
    running.fake.press_start_key();
    let chaos = wait_for_announcement(&mut updates, "chaos_called");
    assert_eq!(chaos["lane"], Value::Null);
    wait_for_snapshot(app, |s| s["state"] == "paused");
    // Pressed again in the pause, the Control Unit counts down: the race
    // resumes when its lights go out.
    running.fake.hold_at(Some(2));
    running.fake.press_start_key();
    wait_for_snapshot(app, |s| s["start_lights"]["counting"] == true);
    running.fake.hold_at(None);
    wait_for_snapshot(app, |s| s["state"] == "running");
    running.stop();

    // Start: in setup it starts the race, counting down on the Control
    // Unit, which it brought to all reds.
    let running = on_control_unit(json!([{"device": "cu", "key": "start", "action": "start"}]));
    let app = &running.app;
    running.fake.press_start_key();
    wait_for_snapshot(app, |s| s["state"] == "running");
    let logged = app.roster().db().command_log(None, 10).unwrap().entries;
    let start = &logged.last().unwrap().command;
    assert_eq!(start.action, CommandAction::Start);
    assert_eq!(
        start.button.as_ref().map(|button| button.device.as_str()),
        Some("Control Unit")
    );
    // While it runs: a pause, by the key.
    running.fake.press_start_key();
    wait_for_snapshot(app, |s| s["state"] == "paused");
    running.stop();
}

#[test]
fn the_start_key_during_a_countdown_calls_it_off() {
    let running = on_control_unit(json!([]));
    let app = &running.app;
    running.fake.hold_at(Some(3));
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_lights(&running.fake, 3);
    running.fake.press_start_key();
    wait_for_snapshot(app, |s| {
        s["start_lights"].is_null() || s["start_lights"]["counting"] == false
    });
    assert_eq!(snapshot(app)["state"], "setup");
    // The Control Unit stays at all reds until race control starts again.
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(running.fake.start(), 1);
    running.fake.hold_at(None);
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(app, |s| s["state"] == "running");
    running.stop();
}

/// Sets the fake Control Unit's fuel switch (`mode` bits: 1 on, 2 real, 4
/// pit lane adapter) and waits until race control sees it and it counts,
/// once it stood for a moment: the next run keeps its fuel so, or the run
/// under way is told it changed.
fn switch_fuel(running: &Running, mode: u8) {
    running.fake.set_mode(mode);
    wait_for_status(&running.app, |s| {
        let cu = &s["devices"][0]["control_unit"];
        cu["pit_lane"] == (mode & 4 != 0) && (cu["fuel_mode"] == "off") == (mode & 3 == 0)
    });
    wait_for_status(&running.app, |s| {
        let run = &s["control_unit"];
        run["changed"] == true
            || (run["pit_lane"] == (mode & 4 != 0)
                && (run["fuel"] == "race_profile") == (mode & 3 == 0))
    });
}

#[test]
fn race_control_sees_the_control_units_state() {
    let running = on_control_unit(json!([]));
    switch_fuel(&running, 2 | 4);
    let status = status(&running.app);
    assert_eq!(
        status["devices"][0]["control_unit"],
        json!({"firmware": "5337", "lights": 0, "fuel_mode": "real", "pit_lane": true})
    );
    assert_eq!(
        status["control_unit"],
        json!({"fuel": "control_unit", "pit_lane": true, "changed": false})
    );
    running.stop();
}

#[test]
fn with_the_fuel_switch_off_the_race_profile_has_the_fuel() {
    let running = on_control_unit(json!([]));
    let app = &running.app;
    switch_fuel(&running, 4);
    assert_eq!(status(app)["control_unit"]["fuel"], "race_profile");
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(app, |s| s["state"] == "running");
    wait_for_lights(&running.fake, 0);
    for _ in 0..3 {
        running.fake.pass(1);
        std::thread::sleep(Duration::from_millis(80));
    }
    let snapshot = wait_for_snapshot(app, |s| s["standings"][0]["laps"] == 2);
    // The race profile's 2.5 % a lap.
    assert_eq!(snapshot["standings"][0]["fuel"]["percent"], 95);
    assert_eq!(snapshot["fuel"], true);
    running.stop();
}

#[test]
fn with_the_fuel_switch_on_the_control_unit_has_the_fuel_and_counts_pit_stops() {
    let running = on_control_unit(json!([]));
    let app = &running.app;
    switch_fuel(&running, 1 | 4);
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(app, |s| s["state"] == "running");
    wait_for_lights(&running.fake, 0);
    for _ in 0..3 {
        running.fake.pass(1);
        std::thread::sleep(Duration::from_millis(80));
    }
    // A step of 15 a lap, as the Control Unit counts it.
    let snapshot = wait_for_snapshot(app, |s| s["standings"][0]["fuel"]["percent"] == 80);
    assert_eq!(snapshot["fuel"], true);
    assert_eq!(snapshot["fuel_reminders"], json!([]));
    let fuel = &snapshot["standings"][0]["fuel"];
    assert_eq!(fuel["empty"], false);
    // 3 used over the 2 laps counted (the fake takes fuel at the first
    // pass too): 12 last 8 more.
    assert_eq!(fuel["laps_left"], 8);
    // Its pit lane is the refuel point: a stop long enough counts.
    assert_eq!(snapshot["track"]["lanes"][0]["refuel"], "sensor");
    running.fake.enter_pit(1);
    wait_for_snapshot(app, |s| s["standings"][0]["fuel"]["refuelling"] == true);
    running.fake.refuel(1, 15);
    std::thread::sleep(Duration::from_millis(1_100));
    running.fake.leave_pit(1);
    let snapshot = wait_for_snapshot(app, |s| s["standings"][0]["pit_stops"] == 1);
    assert_eq!(snapshot["standings"][0]["fuel"]["percent"], 100);
    // The switch changed during the run: the run keeps the Control
    // Unit's fuel, and race control is told.
    switch_fuel(&running, 4);
    let status = wait_for_status(app, |s| s["control_unit"]["changed"] == true);
    assert_eq!(status["control_unit"]["fuel"], "control_unit");
    running.stop();
}

#[test]
fn a_start_resets_the_timer_first_and_cars_without_a_driver_are_masked() {
    let running = on_control_unit(json!([]));
    let app = &running.app;
    let anna = add_driver(app, "Anna");
    app.handle(
        &json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null}).to_string(),
        STAFF,
    )
    .unwrap();
    assert_eq!(running.fake.state().mask, 0);
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(app, |s| s["state"] == "running");
    // The reset went out before the start key was pressed for the start.
    let received = running.fake.state().received.clone();
    let reset = received.iter().position(|frame| frame.starts_with(b"="));
    let pressed = received.iter().position(|frame| frame.starts_with(b"T"));
    assert!(reset.is_some() && reset < pressed, "{received:?}");
    // Lane 2 has no driver: the Control Unit ignores car 2, and cars 3 to
    // 6, which are no lanes of the track.
    let deadline = Instant::now() + Duration::from_secs(5);
    while running.fake.state().mask != 0b11_1110 {
        assert!(
            Instant::now() < deadline,
            "car 2 is not masked: {:?} {}",
            running
                .fake
                .state()
                .received
                .iter()
                .filter(|frame| frame.starts_with(b":"))
                .map(|frame| String::from_utf8_lossy(frame).into_owned())
                .collect::<Vec<_>>(),
            snapshot(app)["standings"]
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while running.fake.state().mask != 0 {
        assert!(Instant::now() < deadline, "every car counts in setup");
        std::thread::sleep(Duration::from_millis(5));
    }
    running.stop();
}

#[test]
fn a_check_lane_times_sectors() {
    let running = on_control_unit(json!([]));
    let app = &running.app;
    app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
        .unwrap();
    // Practice begins without a countdown, and the timer is reset only
    // then: a pass from before the reset would not count.
    let resets = || {
        let fake = running.fake.state();
        let frames = fake.received.iter();
        frames.filter(|frame| frame.starts_with(b"=")).count()
    };
    let before = resets();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while resets() == before {
        assert!(Instant::now() < deadline, "the timer is not reset");
        std::thread::sleep(Duration::from_millis(2));
    }
    for _ in 0..3 {
        running.fake.pass(1);
        std::thread::sleep(Duration::from_millis(60));
        running.fake.sector(1, 2);
        std::thread::sleep(Duration::from_millis(60));
    }
    // The lap under way is split at the check lane's timing point.
    wait_for_snapshot(app, |s| {
        let standing = &s["standings"][0];
        let splits = standing["lap_clock"]["splits_ms"].as_array();
        standing["laps"] == 2 && splits.is_some_and(|splits| splits.len() == 1)
    });
    running.stop();
}
