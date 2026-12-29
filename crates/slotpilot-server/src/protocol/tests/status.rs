//! Tests of writing the status.

use slotpilot_store::{SpeechEntry, SpeechEntryKind, SpeechSettings};

use super::*;
use crate::speech_engine::{Engine, Voice};

/// A speech entry: a certain one of Piper for German only, any other for
/// every language.
fn speech_entry(id: &str, on: bool, kind: SpeechEntryKind) -> SpeechEntry {
    let german = matches!(kind, SpeechEntryKind::Piper { .. });
    SpeechEntry {
        id: id.into(),
        on,
        language: german.then(|| "de".into()),
        kind,
    }
}

#[test]
fn writes_the_status() {
    let status = Status {
        backup: Some(slotpilot_store::BackupNotice::Failed),
        devices: vec![
            DeviceDto {
                id: DeviceId::new("due").unwrap(),
                name: "Due".into(),
                kind: ControllerKind::CockpitXpDue,
                main: true,
                on_failure: OnFailure::Pause,
                state: DeviceState::Failed,
                interruption: None,
                error: Some(ControllerError::NoAnswer),
                detail: Some("the controller does not answer".into()),
                port: Some("/dev/ttyACM0".into()),
                box_number: None,
                address: None,
                uid: None,
                clock: DeviceClock::Main,
                timing_inputs: true,
                accuracy_ms: None,
                found_config: None,
                start_lights: Vec::new(),
                control_unit: None,
                power_bypassed: false,
            },
            DeviceDto {
                id: DeviceId::new("relays").unwrap(),
                name: "Relays".into(),
                kind: ControllerKind::OsrpTcp,
                main: false,
                on_failure: OnFailure::Warn,
                state: DeviceState::Connected,
                interruption: Some(InterruptionDto {
                    passes_follow: true,
                }),
                error: None,
                detail: None,
                port: None,
                box_number: None,
                address: Some("10.0.0.5:7350".into()),
                uid: None,
                clock: DeviceClock::Synced,
                timing_inputs: true,
                accuracy_ms: Some(2),
                found_config: Some(FoundConfig::Foreign),
                start_lights: vec![
                    DeviceStartLightDto {
                        light_type: LightTypeDto::TrafficLight,
                        lamps: vec![LampDto::Red1, LampDto::Green, LampDto::Yellow],
                    },
                    DeviceStartLightDto {
                        light_type: LightTypeDto::DragTree,
                        lamps: vec![LampDto::Amber1, LampDto::Amber2, LampDto::Amber3],
                    },
                ],
                control_unit: None,
                power_bypassed: false,
            },
        ],
        speech: SpeechDto::new(
            &SpeechSettings {
                entries: vec![
                    speech_entry(
                        "piper-de",
                        true,
                        SpeechEntryKind::Piper {
                            voice: Some("de_DE-thorsten-medium".into()),
                        },
                    ),
                    speech_entry("espeak-ng", false, SpeechEntryKind::EspeakNg),
                    speech_entry("browser", true, SpeechEntryKind::Browser),
                ],
                muted: ["lap_completed".to_owned()].into(),
                short: ["fastest_lap".to_owned()].into(),
                ..SpeechSettings::default()
            },
            &[Voice {
                id: "de_DE-thorsten-medium".into(),
                language: Some("de".into()),
                engine: Engine::Piper,
                model: None,
            }],
        ),
        recovery: Some(RecoveryDto {
            kind: SessionKind::Race,
            track: "Home".into(),
            race_profile: "10 laps".into(),
            started_at: "2026-12-11T10:00:00Z".into(),
            elapsed_ms: 61_000,
        }),
        mini: MiniRace::default(),
        setup_length: Some(SetupLengthDto {
            kind: SessionKind::Race,
            profile: slotpilot_store::RunLength::Laps { laps: 10 },
            changed: Some(slotpilot_store::RunLength::Laps { laps: 15 }),
        }),
        penalty_rules: PenaltyRulesDto {
            catalog: vec![NamedPenaltyDto {
                name: "Pushing".into(),
                penalty: PenaltyDto::Time { time_ms: 5_000 },
            }],
            stop_and_go: StopAndGoRulesDto {
                stand_ms: 5_000,
                within_laps: 3,
                replacement_ms: 20_000,
            },
        },
        profiles: ProfileLists {
            tracks: vec![ProfileRef {
                id: "home".into(),
                name: "Home".into(),
            }],
            races: vec![ProfileRef {
                id: "laps-10".into(),
                name: "10 laps".into(),
            }],
        },
        lap_log_failing: false,
        signups: SignupNotice {
            open: true,
            pending: 2,
            revision: 5,
        },
        appearance: AppearanceNotice {
            display: Some("slotpilot-neon".into()),
            interface: None,
            revision: 1_766_000_000_000,
        },
        views_revision: 1_766_000_000_007,
        presets_revision: 1_766_000_000_009,
        roster_revision: 1_766_000_000_011,
        control_unit: None,
        field: vec![FieldEntryDto {
            entrant: EntrantDto {
                driver: DriverRef::named(7, "Anna", "ANN"),
                car: None,
                team: None,
                drivers: Vec::new(),
            },
            lane: Some(1),
        }],
    };
    let value = serde_json::to_value(ServerMessage::Status(Box::new(status))).unwrap();
    assert_message(&value);
    assert_eq!(
        value,
        json!({
            "type": "status",
            "backup": "failed",
            "field": [{
                "driver": {"id": 7, "name": "Anna", "first_name": "Anna", "last_name": null,
                           "short_name": "ANN", "spoken_name": null, "photo": null,
                           "melody": null},
                "car": null, "team": null, "drivers": [], "lane": 1
            }],
            "lap_log_failing": false,
            "devices": [
                {
                    "id": "due",
                    "name": "Due",
                    "kind": "cockpitxp_arduino_due",
                    "main": true,
                    "on_failure": "pause",
                    "state": "failed",
                    "interruption": null,
                    "error": "no_answer",
                    "detail": "the controller does not answer",
                    "port": "/dev/ttyACM0",
                    "box_number": null,
                    "address": null,
                    "uid": null,
                    "clock": "main",
                    "timing_inputs": true,
                    "accuracy_ms": null,
                    "found_config": null,
                    "start_lights": [],
                    "control_unit": null
                },
                {
                    "id": "relays",
                    "name": "Relays",
                    "kind": "osrp_tcp",
                    "main": false,
                    "on_failure": "warn",
                    "state": "connected",
                    "interruption": {"passes_follow": true},
                    "error": null,
                    "detail": null,
                    "port": null,
                    "box_number": null,
                    "address": "10.0.0.5:7350",
                    "uid": null,
                    "clock": "synced",
                    "timing_inputs": true,
                    "accuracy_ms": 2,
                    "found_config": "foreign",
                    "start_lights": [
                        {"type": "traffic_light", "lamps": ["red_1", "green", "yellow"]},
                        {"type": "drag_tree", "lamps": ["amber_1", "amber_2", "amber_3"]}
                    ],
                    "control_unit": null
                }
            ],
            "speech": {
                "speak": true,
                "entries": [
                    {"id": "piper-de", "kind": "piper", "language": "de", "speaks": ["de"]},
                    {"id": "browser", "kind": "browser", "language": null, "speaks": null}
                ],
                "fallback_after_s": 5,
                "muted": ["lap_completed"],
                "short": ["fastest_lap"],
                "prepare": true,
                "output": "auto",
                "voices": {}
            },
            "recovery": {"kind": "race", "track": "Home", "race_profile": "10 laps",
                         "started_at": "2026-12-11T10:00:00Z", "elapsed_ms": 61000},
            "mini": {"length": {"kind": "laps", "laps": 10}, "fuel_per_lap": null, "start_lights": true},
            "setup_length": {"kind": "race", "profile": {"kind": "laps", "laps": 10},
                "changed": {"kind": "laps", "laps": 15}},
            "penalty_rules": {
                "catalog": [{"name": "Pushing", "penalty": {"kind": "time", "time_ms": 5000}}],
                "stop_and_go": {"stand_ms": 5000, "within_laps": 3, "replacement_ms": 20000},
            },
            "profiles": {
                "tracks": [{"id": "home", "name": "Home"}],
                "races": [{"id": "laps-10", "name": "10 laps"}],
            },
            "signups": {"open": true, "pending": 2, "revision": 5},
            "appearance": {"display": "slotpilot-neon", "interface": null,
                           "revision": 1_766_000_000_000u64},
            "views_revision": 1_766_000_000_007u64,
            "presets_revision": 1_766_000_000_009u64,
            "roster_revision": 1_766_000_000_011u64,
            "control_unit": null,
        })
    );
}
