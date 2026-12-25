//! Tests of the ready buttons through the service: presses of the
//! simulator, race control marking lanes, the start buttons held back and
//! race control starting all the same, and what the log of commands keeps.

use slotpilot_core::Timestamp;
use slotpilot_store::{CommandButton, LoggedCommand, StartRefusal};

use super::*;

/// The two lanes of the simulator, each with a ready button on it (inputs
/// 6 and 7), and a start button on input 4.
const READY_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Ready",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05},
            {"color": "#ef4444", "min_lap_s": 0.05}
        ],
        "buttons": [
            {"device": "sim", "input": 4, "active": "low", "action": "start"},
            {"device": "sim", "input": 6, "active": "low", "action": "ready", "lane": 1},
            {"device": "sim", "input": 7, "active": "low", "action": "ready", "lane": 2}
        ]
    }"##;

/// The ready track with drivers on both lanes and a race profile that
/// starts by button only once both are ready.
fn ready_app() -> (App, std::sync::mpsc::Receiver<TrackEvent>, TempDir) {
    let (app, events, folder) = app();
    fs::write(folder.path().join("tracks/ready.json"), READY_TRACK).unwrap();
    let mut profile = slotpilot_store::RaceProfile::from_json(
        "ready",
        &fs::read_to_string(folder.path().join("races/laps-10.json")).unwrap(),
    )
    .unwrap();
    profile.name = "Ready".into();
    profile.start_when_ready = true;
    fs::write(folder.path().join("races/ready.json"), profile.to_json()).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"ready"}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"select_race","id":"ready"}"#, STAFF)
        .unwrap();
    for (lane, name) in ["Anna", "Bert"].into_iter().enumerate() {
        let driver = add_driver(&app, name);
        let assign = json!({"type": "assign_lane", "lane": lane, "driver": driver, "car": null});
        app.handle(&assign.to_string(), STAFF).unwrap();
    }
    (app, events, folder)
}

/// The simulator's ready button of `lane` pressed.
fn press_ready(app: &App, events: &std::sync::mpsc::Receiver<TrackEvent>, lane: usize) {
    app.handle(
        &json!({"type": "sim_ready", "lane": lane}).to_string(),
        STAFF,
    )
    .unwrap();
    app.main_event(events.try_recv().unwrap());
}

fn press_start(app: &App) {
    app.main_event(TrackEvent::StartButton {
        button: 0,
        at: Timestamp::from_millis(0),
    });
}

/// The log of commands, oldest first.
fn logged(app: &App) -> Vec<LoggedCommand> {
    let page = app.roster().db().command_log(None, 100).unwrap();
    page.entries
        .into_iter()
        .rev()
        .map(|entry| entry.command)
        .collect()
}

fn announced(updates: &mut broadcast::Receiver<String>) -> Vec<Value> {
    std::iter::from_fn(|| updates.try_recv().ok())
        .map(|text| serde_json::from_str::<Value>(&text).unwrap())
        .filter(|message| message["type"] == "announcements")
        .flat_map(|message| message["events"].as_array().unwrap().clone())
        .collect()
}

#[test]
fn the_start_button_waits_until_both_drivers_pressed_their_ready_buttons() {
    let (app, events, _folder) = ready_app();
    assert_eq!(
        snapshot(&app)["ready"],
        json!({"lanes": [0, 1], "ready": [], "required": true})
    );
    let mut updates = app.subscribe();
    press_start(&app);
    assert_eq!(snapshot(&app)["state"], "setup");
    assert_eq!(
        announced(&mut updates),
        [json!({"kind": "start_refused", "reason": "not_ready"})]
    );
    assert_eq!(
        logged(&app).pop().unwrap().button,
        Some(CommandButton {
            device: "Simulator".into(),
            input: Some(4),
            refused: Some(StartRefusal::NotReady),
        })
    );
    press_ready(&app, &events, 0);
    press_ready(&app, &events, 1);
    assert_eq!(snapshot(&app)["ready"]["ready"], json!([0, 1]));
    assert_eq!(announced(&mut updates), [json!({"kind": "all_ready"})]);
    press_start(&app);
    let shown = snapshot(&app);
    assert_eq!(shown["state"], "running");
    assert!(shown.get("ready").is_none());
    let start = logged(&app).pop().unwrap();
    assert_eq!(start.action, CommandAction::Start);
    assert!(start.not_ready.is_empty());
}

#[test]
fn race_control_starts_without_everyone_ready_only_anyway() {
    let (app, events, _folder) = ready_app();
    press_ready(&app, &events, 1);
    assert_eq!(
        app.handle(r#"{"type":"start"}"#, STAFF),
        Err(ErrorCode::NotReady)
    );
    assert_eq!(snapshot(&app)["state"], "setup");
    app.handle(r#"{"type":"start","anyway":true}"#, STAFF)
        .unwrap();
    assert_eq!(snapshot(&app)["state"], "running");
    let start = logged(&app).pop().unwrap();
    assert_eq!(start.action, CommandAction::Start);
    assert_eq!(start.not_ready, [1]);
}

#[test]
fn race_control_marks_lanes_ready_and_waiting_and_the_log_keeps_it() {
    let (app, _events, _folder) = ready_app();
    app.handle(r#"{"type":"set_ready","lane":0,"ready":true}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"set_ready","lane":1,"ready":true}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"set_ready","lane":1,"ready":false}"#, STAFF)
        .unwrap();
    assert_eq!(snapshot(&app)["ready"]["ready"], json!([0]));
    let log = logged(&app);
    let marks: Vec<(CommandAction, Option<usize>, Option<String>)> = log
        .iter()
        .map(|command| (command.action, command.lane, command.driver.clone()))
        .collect();
    assert_eq!(
        marks,
        [
            (CommandAction::MarkReady, Some(1), Some("Anna".into())),
            (CommandAction::MarkReady, Some(2), Some("Bert".into())),
            (CommandAction::MarkWaiting, Some(2), Some("Bert".into())),
        ]
    );
    assert_eq!(
        app.handle(r#"{"type":"set_ready","lane":5,"ready":true}"#, STAFF),
        Err(ErrorCode::UnknownLane)
    );
    assert_eq!(
        app.handle(r#"{"type":"set_ready","lane":0,"ready":true}"#, None),
        Err(ErrorCode::Unauthorized)
    );
    app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
        .unwrap();
    assert_eq!(
        app.handle(r#"{"type":"set_ready","lane":0,"ready":true}"#, STAFF),
        Err(ErrorCode::NotAllowed)
    );
}

#[test]
fn a_new_driver_on_a_lane_waits_again() {
    let (app, events, _folder) = ready_app();
    press_ready(&app, &events, 0);
    press_ready(&app, &events, 1);
    let cleo = add_driver(&app, "Cleo");
    let assign = json!({"type": "assign_lane", "lane": 1, "driver": cleo, "car": null});
    app.handle(&assign.to_string(), STAFF).unwrap();
    assert_eq!(snapshot(&app)["ready"]["ready"], json!([0]));
}

#[test]
fn a_ready_button_is_simulated_only_with_the_simulator() {
    let (app, _events, folder) = app();
    choose_cockpitxp_due_track(&app, &folder);
    assert_eq!(
        app.handle(r#"{"type":"sim_ready","lane":0}"#, STAFF),
        Err(ErrorCode::NotSimulated)
    );
}
