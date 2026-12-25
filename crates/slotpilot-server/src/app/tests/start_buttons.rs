//! Tests of the start buttons at the track: what a press starts, the
//! locks it shares with race control, and what it tells when it cannot.

use slotpilot_core::Timestamp;
use slotpilot_store::{CommandButton, LoggedCommand, StartRefusal};

use super::*;

/// The two lanes of the simulator with two start buttons on it, inputs 4
/// and 5, and a chaos switch on input 3 for lane 1.
const BUTTONS_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Buttons",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05},
            {"color": "#ef4444", "min_lap_s": 0.05}
        ],
        "buttons": [
            {"device": "sim", "input": 3, "active": "low", "kind": "switch", "action": "chaos",
             "lane": 1},
            {"device": "sim", "input": 4, "active": "low", "action": "start"},
            {"device": "sim", "input": 5, "active": "low", "action": "start"}
        ]
    }"##;

fn buttons_app() -> (App, std::sync::mpsc::Receiver<TrackEvent>, TempDir) {
    let (app, events, folder) = app();
    fs::write(folder.path().join("tracks/buttons.json"), BUTTONS_TRACK).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"buttons"}"#, STAFF)
        .unwrap();
    (app, events, folder)
}

/// Start button `button` of the main device fires.
fn press(app: &App, button: usize) {
    app.main_event(TrackEvent::StartButton {
        button,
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

fn on_input(input: u8, refused: Option<StartRefusal>) -> Option<CommandButton> {
    Some(CommandButton {
        device: "Simulator".into(),
        input: Some(input),
        refused,
    })
}

/// The kinds and reasons of the announcements sent.
fn announced(updates: &mut broadcast::Receiver<String>) -> Vec<Value> {
    std::iter::from_fn(|| updates.try_recv().ok())
        .map(|text| serde_json::from_str::<Value>(&text).unwrap())
        .filter(|message| message["type"] == "announcements")
        .flat_map(|message| message["events"].as_array().unwrap().clone())
        .collect()
}

#[test]
fn a_start_button_starts_resumes_and_leaves_a_run_alone_as_race_control_would() {
    let (app, _events, _folder) = buttons_app();
    press(&app, 1);
    assert_eq!(snapshot(&app)["state"], "running");
    let log = logged(&app);
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].action, CommandAction::Start);
    assert_eq!(log[0].by, None);
    assert_eq!(log[0].button, on_input(5, None));

    // Nothing while it runs, without a word.
    let mut updates = app.subscribe();
    press(&app, 0);
    assert_eq!(snapshot(&app)["state"], "running");
    assert_eq!(logged(&app).len(), 1);
    assert_eq!(announced(&mut updates), Vec::<Value>::new());

    app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
    press(&app, 0);
    assert_eq!(snapshot(&app)["state"], "running");
    let log = logged(&app);
    assert_eq!(log[2].action, CommandAction::Resume);
    assert_eq!(log[2].button, on_input(4, None));
}

#[test]
fn a_start_button_starts_a_race_in_heats_once_set_up_and_its_next_heat() {
    let (app, _events, folder) = buttons_app();
    choose_heats(&app, &folder);
    press(&app, 0);
    assert_eq!(snapshot(&app)["state"], "setup");
    let refused = logged(&app).pop().unwrap();
    assert_eq!(refused.button, on_input(4, Some(StartRefusal::NoEntrants)));
    for name in ["Anna", "Bert", "Cleo"] {
        add_driver(&app, name);
    }
    let ids: Vec<i64> = app
        .roster()
        .db()
        .drivers()
        .unwrap()
        .iter()
        .map(|driver| driver.id.0)
        .collect();
    let entrants: Vec<Value> = ids.iter().map(|id| json!({"driver": id})).collect();
    app.handle(
        &json!({"type": "set_entrants", "entrants": entrants}).to_string(),
        STAFF,
    )
    .unwrap();
    press(&app, 0);
    assert_eq!(snapshot(&app)["state"], "running");
    app.handle(r#"{"type":"end_run"}"#, STAFF).unwrap();
    assert_eq!(snapshot(&app)["state"], "between_runs");
    press(&app, 0);
    let shown = snapshot(&app);
    assert_eq!(shown["state"], "running");
    assert_eq!(shown["meeting"]["current_heat"], 1);
}

#[test]
fn a_start_button_restarts_nothing_and_says_why() {
    let (app, _events, _folder) = buttons_app();
    press(&app, 0);
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    assert_eq!(snapshot(&app)["state"], "over");
    let mut updates = app.subscribe();
    press(&app, 0);
    assert_eq!(snapshot(&app)["state"], "over");
    assert_eq!(
        announced(&mut updates),
        [json!({"kind": "start_refused", "reason": "run_over"})]
    );
    let refused = logged(&app).pop().unwrap();
    assert_eq!(refused.action, CommandAction::Start);
    assert_eq!(refused.button, on_input(4, Some(StartRefusal::RunOver)));
}

#[test]
fn a_start_button_waits_for_the_firmware_update_and_the_chaos_switches() {
    let (app, events, _folder) = buttons_app();
    let mut updates = app.subscribe();
    app.firmware_updating().store(true, Ordering::SeqCst);
    press(&app, 0);
    app.firmware_updating().store(false, Ordering::SeqCst);
    assert_eq!(snapshot(&app)["state"], "setup");
    // The chaos switch of lane 1 on.
    app.handle(r#"{"type":"sim_chaos","lane":0}"#, STAFF)
        .unwrap();
    app.main_event(events.try_recv().unwrap());
    press(&app, 0);
    assert_eq!(snapshot(&app)["state"], "setup");
    assert_eq!(
        announced(&mut updates),
        [
            json!({"kind": "start_refused", "reason": "update_running"}),
            json!({"kind": "start_refused", "reason": "chaos_switch_on"}),
        ]
    );
    let reasons: Vec<_> = logged(&app)
        .iter()
        .map(|command| command.button.clone().unwrap().refused)
        .collect();
    assert_eq!(
        reasons,
        [
            Some(StartRefusal::UpdateRunning),
            Some(StartRefusal::ChaosSwitchOn)
        ]
    );
}

#[test]
fn a_start_button_starts_nothing_while_a_device_is_missing() {
    let (app, _events, folder) = app();
    let track = COCKPITXP_DUE_TRACK.replacen(
        r#""buttons": ["#,
        r#""buttons": [{"device": "due", "input": 9, "active": "low", "action": "start"},"#,
        1,
    );
    assert_ne!(track, COCKPITXP_DUE_TRACK);
    fs::write(folder.path().join("tracks/club.json"), track).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"club"}"#, STAFF)
        .unwrap();
    let due = DeviceId::new("due").unwrap();
    app.track_event(DeviceEvent {
        device: &due,
        event: TrackEvent::StartButton {
            button: 0,
            at: Timestamp::from_millis(0),
        },
    });
    assert_eq!(snapshot(&app)["state"], "setup");
    let refused = logged(&app).pop().unwrap();
    assert_eq!(
        refused.button,
        Some(CommandButton {
            device: "Due".into(),
            input: Some(9),
            refused: Some(StartRefusal::NotConnected),
        })
    );
    app.links().stop();
}

#[test]
fn a_button_the_track_profile_does_not_have_does_nothing() {
    let (app, _events, folder) = app();
    let track = COCKPITXP_DUE_TRACK.replacen(
        r#""buttons": ["#,
        r#""buttons": [{"device": "due", "input": 9, "active": "low", "action": "start"},"#,
        1,
    );
    assert_ne!(track, COCKPITXP_DUE_TRACK);
    fs::write(folder.path().join("tracks/club.json"), track).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"club"}"#, STAFF)
        .unwrap();
    let due = DeviceId::new("due").unwrap();
    app.track_event(DeviceEvent {
        device: &due,
        event: TrackEvent::StartButton {
            button: 1,
            at: Timestamp::from_millis(0),
        },
    });
    assert!(logged(&app).is_empty());
    app.links().stop();
}

#[test]
fn the_simulator_plays_a_start_button_also_without_one_in_the_track_profile() {
    let (app, events, _folder) = app();
    app.handle(r#"{"type":"sim_start_button"}"#, STAFF).unwrap();
    app.main_event(events.try_recv().unwrap());
    assert_eq!(snapshot(&app)["state"], "running");
    let button = logged(&app)[0].button.clone().unwrap();
    assert_eq!((button.device.as_str(), button.input), ("Simulator", None));
}

#[test]
fn the_simulator_presses_its_start_buttons_for_race_control() {
    let (app, events, _folder) = buttons_app();
    let message = r#"{"type":"sim_start_button","button":1}"#;
    assert_eq!(app.handle(message, None), Err(ErrorCode::Unauthorized));
    app.handle(message, STAFF).unwrap();
    app.main_event(events.try_recv().unwrap());
    assert_eq!(snapshot(&app)["state"], "running");
    assert_eq!(logged(&app)[0].button, on_input(5, None));
}

#[test]
fn only_the_simulator_presses_start_buttons_by_command() {
    let (app, _events, folder) = app();
    choose_cockpitxp_due_track(&app, &folder);
    assert_eq!(
        app.handle(r#"{"type":"sim_start_button"}"#, STAFF),
        Err(ErrorCode::NotSimulated)
    );
    app.links().stop();
}
