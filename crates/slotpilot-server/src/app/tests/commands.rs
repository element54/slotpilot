//! Tests of the commands of the browsers: who may send which, and what
//! they answer.

use super::*;

#[test]
fn everyone_may_call_chaos_but_only_race_control_resumes() {
    let (app, _events, _folder) = app();
    let chaos = r#"{"type":"chaos"}"#;
    assert_eq!(app.handle(chaos, None), Err(ErrorCode::NotAllowed));
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    assert_eq!(app.handle(chaos, None), Ok(()));
    assert_eq!(snapshot(&app)["state"], "paused");
    let resume = r#"{"type":"resume"}"#;
    assert_eq!(app.handle(resume, None), Err(ErrorCode::Unauthorized));
    assert_eq!(app.handle(resume, STAFF), Ok(()));
    assert_eq!(snapshot(&app)["state"], "running");
    assert_eq!(
        app.handle(r#"{"type":"pause"}"#, None),
        Err(ErrorCode::Unauthorized)
    );
}

#[test]
fn race_control_chooses_practice_or_qualifying() {
    let (app, _events, _folder) = app();
    let message = r#"{"type":"select_kind","kind":"practice"}"#;
    assert_eq!(app.handle(message, None), Err(ErrorCode::Unauthorized));
    assert_eq!(app.handle(message, STAFF), Ok(()));
    assert_eq!(snapshot(&app)["kind"], "practice");
    app.handle(r#"{"type":"select_kind","kind":"qualifying"}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    assert_eq!(app.handle(r#"{"type":"end_run"}"#, STAFF), Ok(()));
    assert_eq!(snapshot(&app)["state"], "over");
}

#[test]
fn commands_change_the_race_and_are_published() {
    let (app, _events, _folder) = app();
    let mut updates = app.subscribe();
    assert_eq!(snapshot(&app)["state"], "setup");
    assert!(!app.is_live());
    assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
    assert_eq!(snapshot(&app)["state"], "running");
    assert!(app.is_live());
    let published: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
    assert_eq!(published["state"], "running");
}

#[test]
fn refused_commands_report_not_allowed() {
    let (app, _events, _folder) = app();
    assert_eq!(
        app.handle(r#"{"type":"pause"}"#, STAFF),
        Err(ErrorCode::NotAllowed)
    );
}

#[test]
fn unreadable_messages_report_bad_message() {
    let (app, _events, _folder) = app();
    assert_eq!(app.handle("not json", STAFF), Err(ErrorCode::BadMessage));
    assert_eq!(
        app.handle(r#"{"type":"fly"}"#, STAFF),
        Err(ErrorCode::BadMessage)
    );
}

#[test]
fn changes_need_a_login_with_race_control_or_admin() {
    let (app, events, _folder) = app();
    let changes = [
        r#"{"type":"start"}"#,
        r#"{"type":"sim_pass","lane":0}"#,
        r#"{"type":"select_race","id":"time-5min"}"#,
        r#"{"type":"select_track","id":"x"}"#,
        r#"{"type":"reload_profiles"}"#,
    ];
    for change in changes {
        assert_eq!(app.handle(change, None), Err(ErrorCode::Unauthorized));
    }
    assert_eq!(snapshot(&app)["state"], "setup");
    assert_eq!(snapshot(&app)["race_profile"]["id"], "laps-10");
    assert!(events.try_recv().is_err());

    assert_eq!(app.handle(r#"{"type":"start"}"#, Some(Role::Admin)), Ok(()));
    assert_eq!(app.handle(r#"{"type":"pause"}"#, STAFF), Ok(()));
}

#[test]
fn unreadable_messages_are_reported_before_the_login_is_checked() {
    let (app, _events, _folder) = app();
    assert_eq!(app.handle("not json", None), Err(ErrorCode::BadMessage));
}

#[test]
fn errors_are_written_as_json() {
    let error: Value = serde_json::from_str(&error_json(ErrorCode::UnknownLane)).unwrap();
    assert_eq!(error, json!({"type": "error", "code": "unknown_lane"}));
}

/// One message of each kind the WebSocket and `POST /api/commands`
/// take.
fn one_of_each_command() -> Vec<Value> {
    vec![
        json!({"type": "start"}),
        json!({"type": "name_next_run", "name": "Club race"}),
        json!({"type": "pause"}),
        json!({"type": "resume"}),
        json!({"type": "chaos"}),
        json!({"type": "end", "metre_laps": [{"driver": 1, "marks": 12}]}),
        json!({"type": "end_run"}),
        json!({"type": "discard_heat"}),
        json!({"type": "back_to_setup"}),
        json!({"type": "select_kind", "kind": "race"}),
        json!({"type": "set_mini", "mini": {"length": {"kind": "laps", "laps": 5}}}),
        json!({"type": "discard"}),
        json!({"type": "restart"}),
        json!({"type": "recover_run"}),
        json!({"type": "discard_recovery"}),
        json!({"type": "sim_pass", "lane": 0}),
        json!({"type": "sim_leave", "lane": 0}),
        json!({"type": "sim_refuel_enter", "lane": 0}),
        json!({"type": "sim_refuel_exit", "lane": 0}),
        json!({"type": "sim_sector", "lane": 0}),
        json!({"type": "sim_start_button", "button": 0}),
        json!({"type": "sim_chaos"}),
        json!({"type": "sim_ready", "lane": 0}),
        json!({"type": "set_ready", "lane": 0, "ready": true}),
        json!({"type": "probe_ack", "id": 1, "display": "tv"}),
        json!({"type": "select_track", "id": "x"}),
        json!({"type": "select_race", "id": "x"}),
        json!({"type": "set_length", "kind": "race", "length": {"kind": "laps", "laps": 15}}),
        json!({"type": "reload_profiles"}),
        json!({"type": "assign_lane", "lane": 0, "driver": null, "car": null}),
        json!({"type": "change_driver", "lane": 0, "driver": 1}),
        json!({"type": "weather", "rain": true}),
        json!({"type": "set_entrants", "entrants": []}),
        json!({"type": "add_entrants", "entrants": []}),
        json!({"type": "remove_entrant", "driver": 1}),
        json!({"type": "move_entrant", "driver": 1, "to": 0}),
        json!({"type": "place_entrant", "driver": 1, "lane": null}),
        json!({"type": "set_start_order", "order": "manual"}),
        json!({"type": "draw_start_order"}),
        json!({"type": "draw_qualifying_order"}),
        json!({"type": "set_qualifying_order", "drivers": [2, 1]}),
        json!({"type": "give_penalty", "lane": 0, "penalty": {"kind": "stop_and_go"}}),
        json!({"type": "revoke_penalty", "id": 0}),
        json!({"type": "correct", "lane": 0, "correction": {"kind": "adjust_laps", "laps": 1}}),
        json!({"type": "revoke_correction", "id": 0}),
        json!({"type": "enter_metre_laps", "marks": [12, null]}),
        json!({"type": "note_positions", "heat": 0, "marks": [null, 47]}),
        json!({"type": "replay_start", "result": 1}),
        json!({"type": "replay_control", "speed": 2, "paused": false, "at_ms": 0}),
        json!({"type": "replay_stop"}),
    ]
}

/// Each command of the API specification's `Command` says the role
/// `required_role` asks for.
#[test]
fn every_command_says_the_role_it_needs() {
    let spec = crate::openapi::specification();
    let described: std::collections::BTreeMap<String, String> =
        spec["components"]["schemas"]["Command"]["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .map(|variant| {
                (
                    variant["properties"]["type"]["enum"][0]
                        .as_str()
                        .unwrap()
                        .to_owned(),
                    variant["description"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                )
            })
            .collect();
    let samples = one_of_each_command();
    let sampled: std::collections::BTreeSet<String> = samples
        .iter()
        .map(|sample| sample["type"].as_str().unwrap().to_owned())
        .collect();
    assert!(
        described.keys().eq(sampled.iter()),
        "add one of each command to one_of_each_command"
    );
    for sample in samples {
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Command"}), &sample);
        let kind = sample["type"].as_str().unwrap().to_owned();
        let message: ClientMessage = serde_json::from_value(sample).unwrap();
        let role = match required_role(&message) {
            None => "Role: none.",
            Some(Role::RaceControl) => "Role: race control.",
            Some(Role::Admin) => "Role: administrator.",
        };
        assert!(
            described[&kind].ends_with(role),
            "{kind}: end its comment with \"{role}\": {}",
            described[&kind]
        );
    }
}
