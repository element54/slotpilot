//! Tests of reading the commands of the browsers.

use super::*;

#[test]
fn reads_commands() {
    let message: ClientMessage = serde_json::from_value(json!({"type": "pause"})).unwrap();
    assert_eq!(message, ClientMessage::Pause);
    let message: ClientMessage =
        serde_json::from_value(json!({"type": "sim_pass", "lane": 1})).unwrap();
    assert_eq!(message, ClientMessage::SimPass { lane: 1 });
    let message: ClientMessage =
        serde_json::from_value(json!({"type": "sim_refuel_enter", "lane": 0})).unwrap();
    assert_eq!(message, ClientMessage::SimRefuelEnter { lane: 0 });
    let message: ClientMessage =
        serde_json::from_value(json!({"type": "sim_refuel_exit", "lane": 0})).unwrap();
    assert_eq!(message, ClientMessage::SimRefuelExit { lane: 0 });
    let message: ClientMessage =
        serde_json::from_value(json!({"type": "sim_sector", "lane": 1})).unwrap();
    assert_eq!(message, ClientMessage::SimSector { lane: 1 });
    let message: ClientMessage =
        serde_json::from_value(json!({"type": "select_race", "id": "laps-10"})).unwrap();
    assert_eq!(
        message,
        ClientMessage::SelectRace {
            id: "laps-10".into()
        }
    );
    let message: ClientMessage =
        serde_json::from_value(json!({"type": "reload_profiles"})).unwrap();
    assert_eq!(message, ClientMessage::ReloadProfiles);
    let message: ClientMessage =
        serde_json::from_value(json!({"type": "assign_lane", "lane": 1, "driver": 7, "car": null}))
            .unwrap();
    assert_eq!(
        message,
        ClientMessage::AssignLane {
            lane: 1,
            driver: Some(7),
            car: None,
            team: None,
            co_drivers: Vec::new(),
        }
    );
}

#[test]
fn reads_penalty_commands() {
    let message: ClientMessage = serde_json::from_value(json!({
        "type": "give_penalty",
        "lane": 1,
        "penalty": {"kind": "time", "time_ms": 5000},
        "name": "Pushing",
    }))
    .unwrap();
    assert_eq!(
        message,
        ClientMessage::GivePenalty {
            lane: 1,
            heat: None,
            penalty: PenaltyDto::Time { time_ms: 5_000 },
            name: Some("Pushing".into()),
        }
    );
    let message: ClientMessage = serde_json::from_value(json!({
        "type": "give_penalty",
        "lane": 0,
        "heat": 2,
        "penalty": {"kind": "stop_and_go"},
    }))
    .unwrap();
    assert_eq!(
        message,
        ClientMessage::GivePenalty {
            lane: 0,
            heat: Some(2),
            penalty: PenaltyDto::StopAndGo,
            name: None,
        }
    );
    let message: ClientMessage =
        serde_json::from_value(json!({"type": "revoke_penalty", "id": 3})).unwrap();
    assert_eq!(message, ClientMessage::RevokePenalty { heat: None, id: 3 });
}

#[test]
fn rejects_unknown_commands() {
    let message = serde_json::from_value::<ClientMessage>(json!({"type": "fly"}));
    assert!(message.is_err());
}

#[test]
fn reads_corrections() {
    let message: ClientMessage = serde_json::from_value(json!({
        "type": "correct",
        "lane": 1,
        "correction": {"kind": "adjust_laps", "laps": -2},
    }))
    .unwrap();
    assert_eq!(
        message,
        ClientMessage::Correct {
            lane: 1,
            heat: None,
            correction: CorrectionDto::AdjustLaps { laps: -2 },
        }
    );
    let message: ClientMessage =
        serde_json::from_value(json!({"type": "revoke_correction", "heat": 2, "id": 0})).unwrap();
    assert_eq!(
        message,
        ClientMessage::RevokeCorrection {
            heat: Some(2),
            id: 0
        }
    );
}

#[test]
fn reads_the_entrants_and_the_start_order() {
    let message: ClientMessage = serde_json::from_value(json!({
        "type": "set_entrants",
        "entrants": [{"driver": 7, "car": 3}, {"driver": 8, "car": null}],
    }))
    .unwrap();
    assert_eq!(
        message,
        ClientMessage::SetEntrants {
            entrants: vec![
                EntrantInput {
                    driver: 7,
                    car: Some(3),
                    team: None,
                    co_drivers: Vec::new()
                },
                EntrantInput {
                    driver: 8,
                    car: None,
                    team: None,
                    co_drivers: Vec::new()
                },
            ]
        }
    );
    let message: ClientMessage =
        serde_json::from_value(json!({"type": "set_start_order", "order": "qualifying"})).unwrap();
    assert_eq!(
        message,
        ClientMessage::SetStartOrder {
            order: StartOrder::Qualifying
        }
    );
    for (text, message) in [
        ("draw_start_order", ClientMessage::DrawStartOrder),
        ("discard_heat", ClientMessage::DiscardHeat),
        ("back_to_setup", ClientMessage::BackToSetup),
    ] {
        assert_eq!(
            serde_json::from_value::<ClientMessage>(json!({"type": text})).unwrap(),
            message
        );
    }
}

#[test]
fn reads_the_session_kind() {
    let message: ClientMessage =
        serde_json::from_value(json!({"type": "select_kind", "kind": "qualifying"})).unwrap();
    assert_eq!(
        message,
        ClientMessage::SelectKind {
            kind: SessionKind::Qualifying
        }
    );
    let message: ClientMessage = serde_json::from_value(json!({"type": "end_run"})).unwrap();
    assert_eq!(message, ClientMessage::EndRun);
}
