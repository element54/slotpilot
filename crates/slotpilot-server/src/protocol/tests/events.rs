//! Tests of writing race events.

use super::*;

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
