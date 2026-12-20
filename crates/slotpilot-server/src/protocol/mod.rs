//! Messages exchanged with the browsers over the WebSocket, as JSON.
//!
//! The messages and what they carry live in the submodules by topic;
//! this file re-exports them all.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use slotpilot_core::{LightType, RaceSpread, StartMode};
use slotpilot_store::{
    ControllerKind, DeviceId, DriverName, MeetingFormatFile, MiniRace, OnFailure, PenaltySource,
    ResultPenaltyStatus, SeriesKind, SpeechOutput,
};
use utoipa::ToSchema;

mod commands;
mod devices;
mod events;
mod fuel;
mod meeting;
mod messages;
mod penalties;
mod podium;
mod refs;
mod snapshot;
mod standings;
mod start_lights;
mod status;
mod track;

pub use self::commands::*;
pub use self::devices::*;
pub use self::events::*;
pub use self::fuel::*;
pub use self::meeting::*;
pub use self::messages::*;
pub use self::penalties::*;
pub use self::podium::*;
pub use self::refs::*;
pub use self::snapshot::*;
pub use self::standings::*;
pub use self::start_lights::*;
pub use self::status::*;
pub use self::track::*;

use self::standings::is_false;

#[cfg(test)]
mod tests {
    use serde_json::json;
    use slotpilot_store::{GroupSeedingFile, LaneRotationFile};

    use super::*;

    /// Fails unless `value` is a message of the service as the
    /// specification describes it.
    fn assert_message(value: &serde_json::Value) {
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/ServerMessage"}),
            value,
        );
    }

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
        let message: ClientMessage = serde_json::from_value(
            json!({"type": "assign_lane", "lane": 1, "driver": 7, "car": null}),
        )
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
    fn a_car_of_an_older_journal_has_no_image() {
        let car: CarRef = serde_json::from_value(json!({"id": 3, "name": "GT3"})).unwrap();
        assert_eq!((car.scale, car.photo), (None, None));
    }

    #[test]
    fn rejects_unknown_commands() {
        let message = serde_json::from_value::<ClientMessage>(json!({"type": "fly"}));
        assert!(message.is_err());
    }

    #[test]
    fn writes_snapshots() {
        let snapshot = Snapshot {
            tires: None,
            weather: None,
            knockout: Some(KnockoutDto {
                every: Mode::Laps { laps: 5 },
                section: 2,
                remaining: 3,
                laps_left: Some(1),
                in_ms: None,
            }),
            kind: SessionKind::Race,
            state: RaceStatus::Running,
            track: TrackDto {
                id: "home".into(),
                name: "Home".into(),
                logo: Some("/api/tracks/home/logo?v=1".into()),
                lanes: vec![
                    LaneDto {
                        name: Some("Left".into()),
                        color: "#3b82f6".into(),
                        driver: Some(DriverRef {
                            spoken_name: Some("Anna".into()),
                            ..DriverRef::named(7, "Anna Berg", "ANN")
                        }),
                        car: Some(CarRef {
                            id: 3,
                            name: "GT3".into(),
                            scale: Some(24),
                            photo: Some("/api/cars/3/photo?v=1".into()),
                        }),
                        refuel: RefuelDto::StartFinish,
                        length_cm: Some(1235),
                        scale: Some(32),
                        team: Some(TeamRef {
                            id: Some(4),
                            name: "Racers".into(),
                            short_name: "RAC".into(),
                            spoken_name: None,
                            melody: Some("/api/teams/4/melody?v=1".into()),
                        }),
                        drivers: vec![DriverRef::named(8, "Bea", "BEA")],
                        green_in_ms: None,
                    },
                    LaneDto {
                        name: None,
                        color: "#ef4444".into(),
                        driver: None,
                        car: None,
                        refuel: RefuelDto::Zone,
                        length_cm: None,
                        scale: None,
                        team: None,
                        drivers: Vec::new(),
                        green_in_ms: Some(2_500),
                    },
                ],
                power_relays: true,
                chaos_buttons: false,
            },
            race_profile: ProfileRef {
                id: "laps-10".into(),
                name: "10 laps".into(),
            },
            mode: Mode::Laps { laps: 10 },
            fuel: true,
            fuel_reminders: vec![20, 10],
            elapsed_ms: 8_100,
            standings: vec![
                StandingDto {
                    tires: None,
                    lane: 0,
                    laps: 2,
                    last_lap_ms: Some(4_100),
                    best_lap_ms: Some(4_000),
                    finished: false,
                    gap: None,
                    fuel: Some(FuelDto {
                        percent: 64,
                        refuelling: true,
                        low: false,
                        empty: false,
                        laps_left: 7,
                        low_level: 20,
                        consumption: None,
                    }),
                    penalty_ms: 0,
                    recent_laps_ms: vec![4_000, 4_100],
                    timed_laps: 2,
                    previous_best_lap_ms: Some(4_000),
                    disqualified: false,
                    laps_deducted: 0,
                    stop_and_go: None,
                    pit_stops: 0,
                    pit_stops_open: None,
                    next_change: None,
                    consistency: None,
                    knocked_out: None,
                    in_danger: false,
                    best_sectors_ms: vec![Some(1_500), None, Some(1_200)],
                    lap_clock: Some(LapClockDto {
                        running_ms: Some(2_300),
                        splits_ms: vec![Some(1_400), None],
                        last_whole: true,
                    }),
                    reaction_ms: Some(312),
                    best_reaction: true,
                    reaction_at_ms: Some(312),
                },
                StandingDto {
                    tires: None,
                    lane: 1,
                    laps: 1,
                    last_lap_ms: Some(4_500),
                    best_lap_ms: Some(4_500),
                    finished: false,
                    gap: Some(GapDto::Laps { laps: 1 }),
                    fuel: None,
                    penalty_ms: 2_000,
                    recent_laps_ms: vec![4_500],
                    timed_laps: 2,
                    previous_best_lap_ms: None,
                    disqualified: false,
                    laps_deducted: 1,
                    stop_and_go: Some(StopAndGoDto {
                        laps_left: 2,
                        stand_ms: Some(1_500),
                    }),
                    pit_stops: 2,
                    pit_stops_open: Some(1),
                    next_change: Some(NextChangeDto {
                        driver: DriverRef::named(4, "Bea", "BEA"),
                        in_ms: 42_000,
                    }),
                    consistency: Some(ConsistencyDto {
                        spread_ms: Some(2_085),
                        laps: 3,
                        rated: false,
                        last_off_mean_ms: Some(-40),
                    }),
                    knocked_out: Some(KnockedOutDto {
                        lap: 1,
                        at_ms: 5_000,
                    }),
                    in_danger: true,
                    best_sectors_ms: Vec::new(),
                    lap_clock: None,
                    reaction_ms: Some(480),
                    best_reaction: false,
                    reaction_at_ms: None,
                },
            ],
            practice: PracticeDto {
                ranking: RankingDto::BestLap,
                time_limit_ms: None,
            },
            qualifying: QualifyingDto {
                length: Mode::Time {
                    duration_ms: 120_000,
                },
                lane: Some(0),
                run: vec![1],
            },
            meeting: None,
            start_lights: Some(StartLightsDto {
                mode: StartModeDto::F1,
                counting: true,
                step: 3,
                red: 3,
                green: false,
                yellow: false,
                ambers: 0,
                false_starts: vec![1],
            }),
            track_power: false,
            power_cut: vec![1],
            pursuit_without_qualifying: true,
            pursuit_preview: vec![PursuitGapDto {
                lane: 0,
                gap_ms: 2_500,
                best_ms: None,
            }],
            penalties: vec![
                PenaltyEntryDto {
                    id: 0,
                    heat: None,
                    lane: 1,
                    penalty: PenaltyDto::Laps { laps: 1 },
                    status: ResultPenaltyStatus::Active,
                    lap: 1,
                    name: Some("Cutting".into()),
                    source: PenaltySource::RaceControl,
                },
                PenaltyEntryDto {
                    id: 1,
                    heat: None,
                    lane: 1,
                    penalty: PenaltyDto::StopAndGo,
                    status: ResultPenaltyStatus::Pending,
                    lap: 1,
                    name: None,
                    source: PenaltySource::Chaos,
                },
            ],
            chaos_switches: vec![Some(1), None],
            sensor_bounce: vec![0],
            corrections: vec![CorrectionEntryDto {
                id: 0,
                heat: None,
                lane: 1,
                correction: CorrectionDto::SetLapTime {
                    lap: 2,
                    time_ms: 4_250,
                },
                revoked: false,
            }],
            podium: Some(PodiumDto {
                ranking: PodiumRanking::Race,
                entries: vec![PodiumEntryDto {
                    position: 1,
                    lane: Some(1),
                    driver: None,
                    team: Some("Racers".into()),
                    melody: Some("/api/teams/4/melody?v=1".into()),
                    car: None,
                    laps: 40,
                    time_ms: Some(245_312),
                    best_lap_ms: Some(5_874),
                    disqualified: false,
                }],
                track_record: Some(RecordBeatenDto {
                    lane: Some(1),
                    driver: None,
                    time_ms: 5_874,
                    previous_ms: 5_902,
                }),
                series: None,
            }),
            heat_podium: Some(PodiumDto {
                ranking: PodiumRanking::Race,
                entries: Vec::new(),
                track_record: None,
                series: None,
            }),
            series_choice: None,
            next_run_name: None,
            evening: None,
        };
        let value = serde_json::to_value(ServerMessage::Snapshot(Box::new(snapshot))).unwrap();
        assert_message(&value);
        assert_eq!(
            value,
            json!({
                "type": "snapshot",
                "kind": "race",
                "state": "running",
                "track": {"id": "home", "name": "Home", "logo": "/api/tracks/home/logo?v=1", "lanes": [
                    {"name": "Left", "color": "#3b82f6",
                     "driver": {"id": 7, "name": "Anna Berg", "first_name": "Anna",
                                "last_name": "Berg", "short_name": "ANN",
                                "spoken_name": "Anna", "photo": null,
                                 "melody": null},
                     "car": {"id": 3, "name": "GT3", "scale": 24, "photo": "/api/cars/3/photo?v=1"},
                     "refuel": "start_finish", "length_cm": 1235, "scale": 32,
                     "team": {"id": 4, "name": "Racers", "short_name": "RAC",
                              "spoken_name": null, "melody": "/api/teams/4/melody?v=1"},
                     "drivers": [{"id": 8, "name": "Bea", "first_name": "Bea", "last_name": null, "short_name": "BEA",
                                  "spoken_name": null, "photo": null, "melody": null}]},
                    {"name": null, "color": "#ef4444", "driver": null, "car": null,
                     "refuel": "zone", "length_cm": null, "scale": null,
                     "team": null, "drivers": [], "green_in_ms": 2500},
                ], "power_relays": true, "chaos_buttons": false},
                "race_profile": {"id": "laps-10", "name": "10 laps"},
                "mode": {"kind": "laps", "laps": 10},
                "fuel": true,
                "fuel_reminders": [20, 10],
                "knockout": {"every": {"kind": "laps", "laps": 5}, "section": 2,
                             "remaining": 3, "laps_left": 1, "in_ms": null},
                "elapsed_ms": 8100,
                "standings": [
                    {"lane": 0, "laps": 2, "last_lap_ms": 4100, "best_lap_ms": 4000,
                     "finished": false, "gap": null,
                     "fuel": {"percent": 64, "refuelling": true, "low": false, "empty": false,
                              "laps_left": 7, "low_level": 20},
                     "penalty_ms": 0, "recent_laps_ms": [4000, 4100], "timed_laps": 2,
                     "previous_best_lap_ms": 4000, "laps_deducted": 0, "disqualified": false,
                     "stop_and_go": null, "pit_stops": 0, "pit_stops_open": null,
                     "next_change": null, "best_sectors_ms": [1500, null, 1200],
                     "lap_clock": {"running_ms": 2300, "splits_ms": [1400, null],
                                   "last_whole": true},
                     "reaction_ms": 312, "best_reaction": true, "reaction_at_ms": 312},
                    {"lane": 1, "laps": 1, "last_lap_ms": 4500, "best_lap_ms": 4500,
                     "finished": false, "gap": {"kind": "laps", "laps": 1},
                     "fuel": null, "penalty_ms": 2000, "recent_laps_ms": [4500], "timed_laps": 2,
                     "previous_best_lap_ms": null, "laps_deducted": 1, "disqualified": false,
                     "stop_and_go": {"laps_left": 2, "stand_ms": 1500},
                     "pit_stops": 2, "pit_stops_open": 1,
                     "next_change": {"driver": {"id": 4, "name": "Bea", "first_name": "Bea",
                                                "last_name": null, "short_name": "BEA",
                                                "spoken_name": null, "photo": null,
                                                 "melody": null},
                                     "in_ms": 42000},
                     "consistency": {"spread_ms": 2085, "laps": 3, "rated": false,
                                     "last_off_mean_ms": -40},
                     "knocked_out": {"lap": 1, "at_ms": 5000}, "in_danger": true,
                     "reaction_ms": 480},
                ],
                "practice": {"ranking": "best_lap", "time_limit_ms": null},
                "qualifying": {
                    "length": {"kind": "time", "duration_ms": 120000},
                    "lane": 0,
                    "run": [1],
                },
                "meeting": null,
                "start_lights": {
                    "mode": "f1", "counting": true, "step": 3, "red": 3, "green": false,
                    "yellow": false, "ambers": 0, "false_starts": [1]
                },
                "track_power": false,
                "power_cut": [1],
                "pursuit_without_qualifying": true,
                "pursuit_preview": [{"lane": 0, "gap_ms": 2500, "best_ms": null}],
                "penalties": [
                    {"id": 0, "heat": null, "lane": 1, "penalty": {"kind": "laps", "laps": 1},
                     "status": "active", "lap": 1, "name": "Cutting", "source": "race_control"},
                    {"id": 1, "heat": null, "lane": 1, "penalty": {"kind": "stop_and_go"},
                     "status": "pending", "lap": 1, "name": null, "source": "chaos"},
                ],
                "chaos_switches": [1, null],
                "sensor_bounce": [0],
                "corrections": [
                    {"id": 0, "heat": null, "lane": 1,
                     "correction": {"kind": "set_lap_time", "lap": 2, "time_ms": 4250},
                     "revoked": false},
                ],
                "podium": {
                    "ranking": "race",
                    "entries": [{"position": 1, "car": null, "lane": 1, "driver": null, "team": "Racers",
                                  "melody": "/api/teams/4/melody?v=1",
                                 "laps": 40,
                                 "time_ms": 245312, "best_lap_ms": 5874, "disqualified": false}],
                    "track_record": {"lane": 1, "driver": null, "time_ms": 5874,
                                     "previous_ms": 5902},
                },
                "heat_podium": {"ranking": "race", "entries": [], "track_record": null},
            })
        );
    }

    #[test]
    fn writes_the_status() {
        let status = Status {
            backup: Some(slotpilot_store::BackupNotice::Failed),
            devices: vec![
                DeviceDto {
                    id: DeviceId::new("due").unwrap(),
                    name: "Due".into(),
                    kind: ControllerKind::LegacyDue,
                    main: true,
                    on_failure: OnFailure::Pause,
                    state: DeviceState::Failed,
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
                },
                DeviceDto {
                    id: DeviceId::new("relays").unwrap(),
                    name: "Relays".into(),
                    kind: ControllerKind::OsrpTcp,
                    main: false,
                    on_failure: OnFailure::Warn,
                    state: DeviceState::Connected,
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
                },
            ],
            speech: SpeechDto {
                output: SpeechOutput::Auto,
                muted: vec!["lap_completed".into()],
                short: vec!["fastest_lap".into()],
                prepare: true,
                voices: [("de".to_owned(), "de_DE-thorsten-medium".to_owned())].into(),
            },
            recovery: Some(RecoveryDto {
                kind: SessionKind::Race,
                track: "Home".into(),
                race_profile: "10 laps".into(),
                started_at: "2026-12-11T10:00:00Z".into(),
                elapsed_ms: 61_000,
            }),
            mini: MiniRace::default(),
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
        };
        let value = serde_json::to_value(ServerMessage::Status(Box::new(status))).unwrap();
        assert_message(&value);
        assert_eq!(
            value,
            json!({
                "type": "status",
                "backup": "failed",
                "devices": [
                    {
                        "id": "due",
                        "name": "Due",
                        "kind": "legacy_arduino_due",
                        "main": true,
                        "on_failure": "pause",
                        "state": "failed",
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
                        "start_lights": []
                    },
                    {
                        "id": "relays",
                        "name": "Relays",
                        "kind": "osrp_tcp",
                        "main": false,
                        "on_failure": "warn",
                        "state": "connected",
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
                        ]
                    }
                ],
                "speech": {
                    "output": "auto",
                    "muted": ["lap_completed"],
                    "short": ["fastest_lap"],
                    "prepare": true,
                    "voices": {"de": "de_DE-thorsten-medium"}
                },
                "recovery": {"kind": "race", "track": "Home", "race_profile": "10 laps",
                             "started_at": "2026-12-11T10:00:00Z", "elapsed_ms": 61000},
                "mini": {"length": {"kind": "laps", "laps": 10}, "fuel_per_lap": null, "start_lights": true},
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
            })
        );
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
            serde_json::from_value(json!({"type": "revoke_correction", "heat": 2, "id": 0}))
                .unwrap();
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
            serde_json::from_value(json!({"type": "set_start_order", "order": "qualifying"}))
                .unwrap();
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
    fn writes_meetings() {
        let meeting = MeetingDto {
            format: MeetingFormatFile::HeatsAndFinal {
                seeding: GroupSeedingFile::Spread,
                heat_rotation: None,
                finalists: Some(2),
                final_rotation: Some(LaneRotationFile::Alternating),
            },
            order: StartOrder::Manual,
            qualifying_result: false,
            entrants: vec![EntrantDto {
                driver: DriverRef::named(7, "Anna", "ANN"),
                car: None,
                team: None,
                drivers: Vec::new(),
            }],
            heats: vec![HeatDto {
                round: RoundDto::Heats,
                seats: vec![SeatDto {
                    tires: None,
                    lane: 1,
                    driver: 7,
                    fuel: None,
                }],
                driven: true,
            }],
            current_heat: Some(1),
            shown_heat: Some(0),
            standings: vec![MeetingStandingDto {
                driver: 7,
                laps: 3,
                time_ms: 12_000,
                best_lap_ms: Some(3_900),
                finalist: false,
                heats: 1,
                consistency: None,
                place: None,
            }],
            rounds: vec![RoundStandingsDto {
                round: RoundDto::Final,
                standings: vec![],
            }],
            bracket: None,
        };
        let value = serde_json::to_value(&meeting).unwrap();
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Meeting"}), &value);
        assert_eq!(
            value,
            json!({
                "format": {"format": "heats_and_final", "seeding": "spread",
                           "finalists": 2,
                           "final_rotation": "alternating"},
                "order": "manual",
                "qualifying_result": false,
                "entrants": [{"driver": {"id": 7, "name": "Anna", "first_name": "Anna",
                                         "last_name": null, "short_name": "ANN", "spoken_name": null,
                                         "photo": null, "melody": null}, "car": null, "team": null,
                              "drivers": []}],
                "heats": [{"round": "heats", "seats": [{"lane": 1, "driver": 7, "fuel": null}],
                           "driven": true}],
                "current_heat": 1,
                "shown_heat": 0,
                "standings": [{"driver": 7, "laps": 3, "time_ms": 12000,
                               "best_lap_ms": 3900, "finalist": false, "heats": 1}],
                "rounds": [{"round": "final", "standings": []}],
            })
        );
        assert_eq!(
            serde_json::to_value(MeetingFormatFile::Rotation {
                rotation: LaneRotationFile::Sequential
            })
            .unwrap(),
            json!({"format": "rotation", "rotation": "sequential"})
        );
    }

    #[test]
    fn writes_announcements() {
        let value = serde_json::to_value(ServerMessage::Announcements {
            events: vec![
                AnnouncementDto::FastestLap {
                    lane: 1,
                    time_ms: 1_705,
                },
                AnnouncementDto::RaceOver { winner: None },
                AnnouncementDto::HeatOver { heat: 2 },
                AnnouncementDto::FalseStart {
                    lane: 0,
                    aborted: true,
                },
                AnnouncementDto::MeetingOver {
                    winner: Some(DriverRef {
                        spoken_name: Some("Anna".into()),
                        ..DriverRef::named(3, "Anna Berg", "ANN")
                    }),
                },
                AnnouncementDto::QualifyingRunOver {
                    lane: 1,
                    position: 3,
                },
                AnnouncementDto::BestStart {
                    lane: 0,
                    reaction_ms: 312,
                },
                AnnouncementDto::LaneGo { lane: 1 },
            ],
        })
        .unwrap();
        assert_message(&value);
        assert_eq!(
            value,
            json!({"type": "announcements", "events": [
                {"kind": "fastest_lap", "lane": 1, "time_ms": 1705},
                {"kind": "race_over", "winner": null},
                {"kind": "heat_over", "heat": 2},
                {"kind": "false_start", "lane": 0, "aborted": true},
                {"kind": "meeting_over", "winner": {"id": 3, "name": "Anna Berg",
                    "first_name": "Anna", "last_name": "Berg", "short_name": "ANN", "spoken_name": "Anna", "photo": null,
                     "melody": null}},
                {"kind": "qualifying_run_over", "lane": 1, "position": 3},
                {"kind": "best_start", "lane": 0, "reaction_ms": 312},
                {"kind": "lane_go", "lane": 1},
            ]})
        );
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
}
