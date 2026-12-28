//! Tests of the simulated track: passes, chaos switches, timing points
//! and speed traps sent to the simulator.

use super::*;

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
        TrackEvent::Chaos { lanes, .. } if lanes == 1.into()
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
