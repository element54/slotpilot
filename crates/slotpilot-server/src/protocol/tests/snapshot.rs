//! Tests of writing the snapshot, with meetings and what it names.

use super::*;

#[test]
fn a_car_of_an_older_journal_has_no_image() {
    let car: CarRef = serde_json::from_value(json!({"id": 3, "name": "GT3"})).unwrap();
    assert_eq!((car.scale, car.photo), (None, None));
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
                    driver_unknown: false,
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
                    driver_unknown: false,
                },
            ],
            power_relays: true,
            chaos_buttons: false,
            shared_chaos: Vec::new(),
            marks_per_lap: Some(120),
        },
        race_profile: ProfileRef {
            id: "laps-10".into(),
            name: "10 laps".into(),
        },
        mode: Mode::Laps { laps: 10 },
        fuel: true,
        fuel_reminders: vec![20, 10],
        elapsed_ms: 8_100,
        race_clock_running: true,
        track_record_ms: Some(3_950),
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
                laps_off_pace: Vec::new(),
                best_lap_number: Some(1),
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
                metre_lap: None,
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
                laps_off_pace: Vec::new(),
                best_lap_number: None,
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
                metre_lap: None,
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
        ready: None,
        drivers_without_lane: Vec::new(),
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
                metre_lap: None,
                driver_unknown: false,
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
    let mut value = serde_json::to_value(ServerMessage::Snapshot(Box::new(snapshot))).unwrap();
    assert_message(&value);
    // Apart: `json!` takes no more fields at once.
    let record = value.as_object_mut().unwrap().remove("track_record_ms");
    assert_eq!(record, Some(json!(3950)));
    let running = value.as_object_mut().unwrap().remove("race_clock_running");
    assert_eq!(running, Some(json!(true)));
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
            ], "power_relays": true, "chaos_buttons": false, "marks_per_lap": 120},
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
                 "best_lap_number": 1,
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
            metre_laps: None,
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
