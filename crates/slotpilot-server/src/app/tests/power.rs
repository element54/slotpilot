//! Tests of the track power: switched as the race wants it, and relays
//! switched in setup to test the wiring.

use super::*;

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

/// A simulated track whose lanes 1 and 2 share the relay on output 3;
/// lane 3 has one of its own.
const SHARED_RELAY_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Shared relay",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "power": {"device": "sim", "output": 3, "on": "high"}},
            {"color": "#ef4444", "min_lap_s": 0.05,
             "power": {"device": "sim", "output": 3, "on": "high"}},
            {"color": "#22c55e", "min_lap_s": 0.05,
             "power": {"device": "sim", "output": 4, "on": "high"}}
        ]
    }"##;

#[test]
fn the_power_test_switches_every_lane_of_a_shared_relay() {
    let (app, _events, folder) = app();
    fs::write(folder.path().join("tracks/shared.json"), SHARED_RELAY_TRACK).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"shared"}"#, STAFF)
        .unwrap();
    assert_eq!(app.set_lane_power(1, false), Ok(()));
    assert_eq!(app.sim.power(), vec![false, false, true]);
    assert_eq!(app.diagnostics().power, vec![false, false, true]);
    assert_eq!(app.set_lane_power(2, false), Ok(()));
    assert_eq!(app.sim.power(), vec![false, false, false]);
    assert_eq!(app.set_lane_power(0, true), Ok(()));
    assert_eq!(app.sim.power(), vec![true, true, false]);
    assert_eq!(app.diagnostics().power, vec![true, true, false]);
}

/// A relay two lanes share stays on while one of them still drives, and
/// goes off once both have finished; the third lane drives on.
#[test]
fn a_shared_relay_goes_off_only_once_all_its_lanes_have_finished() {
    let (app, events, folder) = app();
    fs::write(folder.path().join("tracks/shared.json"), SHARED_RELAY_TRACK).unwrap();
    let mut profile = slotpilot_store::RaceProfile::from_json(
        "off",
        &fs::read_to_string(folder.path().join("races/laps-10.json")).unwrap(),
    )
    .unwrap();
    profile.rules.mode = slotpilot_core::RaceMode::Laps(1);
    profile.start_lights = None;
    profile.lane_off_at_finish = Some(Duration::from_millis(100));
    fs::write(folder.path().join("races/off.json"), profile.to_json()).unwrap();
    for message in [
        r#"{"type":"reload_profiles"}"#,
        r#"{"type":"select_track","id":"shared"}"#,
        r#"{"type":"select_race","id":"off"}"#,
        r#"{"type":"start"}"#,
    ] {
        app.handle(message, STAFF).unwrap();
    }
    std::thread::sleep(Duration::from_millis(80));
    let finish = |lane: usize| {
        // Where the cars start decides how many passes a lap takes.
        for _ in 0..2 {
            app.handle(&format!(r#"{{"type":"sim_pass","lane":{lane}}}"#), STAFF)
                .unwrap();
            app.main_event(events.try_recv().unwrap());
            std::thread::sleep(Duration::from_millis(80));
        }
    };
    let finished = |app: &App| {
        snapshot(app)["standings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["finished"] == true)
            .count()
    };
    // Lane 2 finishes while lane 1, on the same relay, still drives.
    finish(1);
    assert_eq!(finished(&app), 1);
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(10));
        app.tick();
    }
    assert_eq!(app.sim.power(), vec![true, true, true]);
    assert_eq!(snapshot(&app)["power_cut"], json!([]));
    // Once lane 1 has finished too, the relay goes off.
    finish(0);
    assert_eq!(finished(&app), 2);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while app.sim.power() != [false, false, true] {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
        app.tick();
    }
    let state = snapshot(&app);
    assert_eq!(state["state"], "running");
    assert_eq!(state["power_cut"], json!([0, 1]));
}
