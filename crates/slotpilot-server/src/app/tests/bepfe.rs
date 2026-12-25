//! Races on a Bepfe-Impulselektronik, end to end through the service with
//! the fake box of `slotpilot-cc-bepfe`: passes, track power, its start
//! light, and a box that is lost.

use super::*;
use crate::connector::tests::{BepfeBox, bepfe_track, fake_bepfe_opener};

type Boxes = std::sync::mpsc::Receiver<BepfeBox>;

/// The app with `track` (its JSON) chosen on fake boxes, whose states come
/// out of the channel each time one is opened.
fn app_with_boxes(track: &str) -> (App, TempDir, Boxes) {
    let (app, _events, folder) = app();
    let (sender, boxes) = std::sync::mpsc::channel();
    let thread_app = app.clone();
    app.links().spawn_with(move |_id, link| {
        let (app, link) = (thread_app.clone(), link.clone());
        let open = fake_bepfe_opener(sender.clone());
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
    fs::write(folder.path().join("tracks/bepfe.json"), track).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"bepfe"}"#, STAFF)
        .unwrap();
    (app, folder, boxes)
}

/// The app on the box as its main device, connected.
fn on_the_box() -> (App, TempDir, Boxes, BepfeBox) {
    let (app, folder, boxes) = app_with_boxes(&bepfe_track().to_json());
    let state = boxes.recv_timeout(Duration::from_secs(10)).unwrap();
    wait_for_status(&app, all_connected);
    (app, folder, boxes, state)
}

/// Waits until `condition` holds for the box; the race and its start lights
/// go on meanwhile as in the running service.
fn wait_for_box(
    app: &App,
    state: &BepfeBox,
    what: &str,
    condition: impl Fn(&slotpilot_cc_bepfe::fake::FakeState) -> bool,
) {
    let until = Instant::now() + Duration::from_secs(20);
    while !condition(&state.lock().unwrap()) {
        assert!(Instant::now() < until, "{what}: {}", snapshot(app));
        app.tick();
        app.switch_lights();
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_race_on_the_box_counts_passes_and_switches_the_power() {
    let (app, _folder, _boxes, state) = on_the_box();
    // Every relay went off first, though it had some on before.
    assert_eq!(state.lock().unwrap().switched.first(), Some(&0));
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(&app, |s| s["state"] == "running");
    wait_for_box(&app, &state, "power for both lanes", |s| {
        s.relays_on == 0b11
    });
    for laps in 1..=2 {
        // Longer than the shortest lap, by the clock of the box.
        std::thread::sleep(Duration::from_millis(80));
        state.lock().unwrap().pass(2);
        wait_for_snapshot(&app, |s| {
            let standings = s["standings"].as_array().unwrap();
            standings
                .iter()
                .any(|standing| standing["lane"] == 1 && standing["laps"] == laps)
        });
    }
    // Chaos takes the power from every lane.
    app.handle(r#"{"type":"chaos"}"#, None).unwrap();
    wait_for_snapshot(&app, |s| s["state"] == "paused");
    wait_for_box(&app, &state, "no power in the pause", |s| s.relays_on == 0);
    app.handle(r#"{"type":"resume"}"#, STAFF).unwrap();
    wait_for_box(&app, &state, "power again", |s| s.relays_on == 0b11);
    app.links().stop();
}

/// Goes on with the countdown until the race runs.
fn wait_for_the_start(app: &App) {
    let until = Instant::now() + Duration::from_secs(20);
    while snapshot(app)["state"] != "running" {
        assert!(Instant::now() < until, "{}", snapshot(app));
        app.tick();
        app.switch_lights();
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A race profile with the start mode `mode`.
fn choose_race_with_lights(app: &App, folder: &TempDir, mode: &str) {
    let race = json!({
        "format": "slotpilot.race", "version": 1, "name": "Lights",
        "mode": {"kind": "laps", "laps": 3}, "finish": "after_leader",
        "pause": {"running_lap": "restart", "race_clock": "stops"},
        "start_lights": {"race": mode},
    });
    fs::write(folder.path().join("races/lights.json"), race.to_string()).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_race","id":"lights"}"#, STAFF)
        .unwrap();
}

#[test]
fn the_five_light_start_shows_on_the_start_light_of_the_box() {
    let (app, folder, _boxes, state) = on_the_box();
    choose_race_with_lights(&app, &folder, "f1");
    wait_for_box(&app, &state, "dark in setup", |s| {
        s.lights.last() == Some(&0)
    });
    state.lock().unwrap().lights.clear();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    // Its fourth and last red stays on for the fifth; then all go out.
    wait_for_box(&app, &state, "all red, then out", |s| {
        s.lights.contains(&4) && s.lights.last() == Some(&0)
    });
    let shown = state.lock().unwrap().lights.clone();
    let reds = &shown[..shown.len() - 1];
    assert!(reds.is_sorted() && reds.last() == Some(&4), "{shown:?}");
    wait_for_the_start(&app);
    app.links().stop();
}

#[test]
fn a_start_mode_the_light_of_the_box_cannot_show_leaves_it_dark() {
    let (app, folder, _boxes, state) = on_the_box();
    choose_race_with_lights(&app, &folder, "traffic_light");
    wait_for_box(&app, &state, "dark in setup", |s| {
        s.lights.last() == Some(&0)
    });
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_the_start(&app);
    assert!(state.lock().unwrap().lights.iter().all(|&red| red == 0));
    app.links().stop();
}

#[test]
fn a_box_lost_pauses_the_race_and_is_connected_again() {
    let (app, _folder, boxes, state) = on_the_box();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(&app, |s| s["state"] == "running");
    state.lock().unwrap().unplugged = true;
    wait_for_snapshot(&app, |s| s["state"] == "paused");
    let again = boxes.recv_timeout(Duration::from_secs(10)).unwrap();
    wait_for_status(&app, all_connected);
    app.handle(r#"{"type":"resume"}"#, STAFF).unwrap();
    wait_for_box(&app, &again, "power again", |s| s.relays_on == 0b11);
    app.links().stop();
}

#[test]
fn as_a_second_device_its_passes_count_as_they_arrive() {
    // The simulator is the main device; lane 2 is on the box.
    let mut track: Value = serde_json::from_str(&bepfe_track().to_json()).unwrap();
    track["devices"][0].as_object_mut().unwrap().remove("main");
    let devices = track["devices"].as_array_mut().unwrap();
    devices.insert(
        0,
        json!({"id": "sim", "name": "Sim", "main": true, "connection": {"kind": "simulator"}}),
    );
    let (app, _folder, boxes) = app_with_boxes(&track.to_string());
    let state = boxes.recv_timeout(Duration::from_secs(10)).unwrap();
    // Its clock is not matched: it gives no samples to match it by.
    let until = Instant::now() + Duration::from_secs(30);
    let status = loop {
        app.sync_clocks();
        let status = status(&app);
        if status["devices"][1]["clock"] == "unsynced" {
            break status;
        }
        assert!(Instant::now() < until, "{status}");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(all_connected(&status));
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(&app, |s| s["state"] == "running");
    std::thread::sleep(Duration::from_millis(80));
    // Its stamp says long ago: it counts from now.
    {
        let mut state = state.lock().unwrap();
        let now = state.now();
        state.pass_at(2, now - 30_000);
    }
    wait_for_snapshot(&app, |s| {
        s["standings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|standing| standing["laps"] == 1)
    });
    app.links().stop();
}

#[test]
fn a_track_with_another_device_on_the_boxs_port_is_refused() {
    for kind in ["bepfe", "cockpitxp_arduino_due", "osrp_serial"] {
        let mut track: Value = serde_json::from_str(&bepfe_track().to_json()).unwrap();
        track["devices"].as_array_mut().unwrap().push(
            json!({"id": "other", "name": "Other", "connection": {"kind": kind, "port": "com9"}}),
        );
        let refused = slotpilot_store::TrackProfile::from_json("bepfe", &track.to_string());
        assert!(refused.is_err(), "{kind}");
    }
}

#[test]
fn the_status_says_while_the_box_cannot_take_the_power() {
    let (app, _folder, boxes, state) = on_the_box();
    let bypassed = |status: &Value| status["devices"][0]["power_bypassed"] == true;
    // Left out while all is well.
    let device = status(&app)["devices"][0].clone();
    assert!(device.get("power_bypassed").is_none(), "{device}");
    // The service asks once a second.
    let until = |wanted: bool| {
        let until = Instant::now() + Duration::from_secs(20);
        while bypassed(&status(&app)) != wanted {
            assert!(Instant::now() < until, "not {wanted}: {}", status(&app));
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let mut updates = app.subscribe();
    state.lock().unwrap().bridge = 1;
    until(true);
    // Browsers are told at once.
    let told = Instant::now() + Duration::from_secs(5);
    while !std::iter::from_fn(|| updates.try_recv().ok()).any(|m| m.contains("power_bypassed")) {
        assert!(Instant::now() < told, "no status sent");
        std::thread::sleep(Duration::from_millis(5));
    }
    state.lock().unwrap().bridge = 0;
    until(false);
    // Nothing is known of a box that is gone.
    state.lock().unwrap().bridge = 1;
    until(true);
    state.lock().unwrap().unplugged = true;
    until(false);
    drop(boxes);
    app.links().stop();
}
