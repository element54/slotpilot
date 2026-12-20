//! Tests of the messages as a whole: that the specification describes
//! them, and the small ones.

use super::*;

#[test]
fn the_messages_are_components_of_the_specification() {
    let spec = crate::openapi::specification();
    let schemas = &spec["components"]["schemas"];
    for name in [
        "ServerMessage",
        "Snapshot",
        "Announcement",
        "WsErrorCode",
        "Track",
        "Lane",
        "Standing",
        "Meeting",
        "Podium",
        "Speech",
        "Recovery",
        "PenaltyRules",
        "ProfileLists",
        "DeviceDto",
        "MiniRace",
        "Status",
    ] {
        assert!(schemas[name].is_object(), "{name} is no component");
    }
    let kinds: Vec<&str> = schemas["ServerMessage"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|variant| {
            let tagged = variant["allOf"]
                .as_array()
                .map_or(variant, |parts| parts.last().unwrap());
            tagged["properties"]["type"]["enum"][0].as_str().unwrap()
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "snapshot",
            "status",
            "announcements",
            "replay",
            "probe",
            "heartbeat",
            "error"
        ]
    );
}

#[test]
fn writes_probes() {
    let value = serde_json::to_value(ServerMessage::Probe { id: 7 }).unwrap();
    assert_message(&value);
    assert_eq!(value, json!({"type": "probe", "id": 7}));
}

#[test]
fn writes_heartbeats() {
    let value = serde_json::to_value(ServerMessage::Heartbeat).unwrap();
    assert_message(&value);
    assert_eq!(value, json!({"type": "heartbeat"}));
}

#[test]
fn writes_errors() {
    let value = serde_json::to_value(ServerMessage::Error {
        code: ErrorCode::NotAllowed,
    })
    .unwrap();
    assert_message(&value);
    assert_eq!(value, json!({"type": "error", "code": "not_allowed"}));
    let value = serde_json::to_value(ServerMessage::Error {
        code: ErrorCode::Unauthorized,
    })
    .unwrap();
    assert_eq!(value, json!({"type": "error", "code": "unauthorized"}));
}
