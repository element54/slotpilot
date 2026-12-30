use axum::Router;
use axum::body::Body;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use slotpilot_store::lap_log::{FreeLap, FreeLaps};
use slotpilot_store::{Database, ResultId, SeriesId, SeriesInput};
use tempfile::TempDir;

use super::*;
use crate::app::App;
use crate::app::tests::app_on;
use crate::auth::Auth;
use crate::lap_log_api::{self, LapLogState};
use crate::statistics_api;
use crate::statistics_api::tests::race;
use crate::test_support;

struct Fixture {
    service: Router,
    db: Arc<Mutex<Database>>,
    app: App,
    state: ActivityState,
    admin: String,
    _folder: TempDir,
}

/// The activity, the statistics and the lap log of one database, with laps
/// at most `min_age` old.
fn fixture(min_age: Duration) -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, _events) = app_on(&folder, db.clone());
    let auth = Auth::shared(db.clone());
    let admin = auth.setup("Anna", "anna-password").unwrap().token;
    let statistics = StatisticsState::new(db.clone(), app.own_tracks().clone());
    let lengths = app.clone();
    let mut state =
        ActivityState::new(statistics.clone(), Arc::new(move || lengths.lane_lengths()));
    state.min_age = min_age;
    let service = router(state.clone())
        .merge(statistics_api::router(statistics))
        .merge(lap_log_api::router(LapLogState {
            auth,
            app: app.clone(),
            db: db.clone(),
        }));
    Fixture {
        service: service.split_for_parts().0,
        db,
        app,
        state,
        admin,
        _folder: folder,
    }
}

impl Fixture {
    async fn get(&self, path: &str) -> (StatusCode, Value) {
        let request = test_support::request(Method::GET, path, Some(self.admin.as_str()))
            .body(Body::empty())
            .unwrap();
        let reply = test_support::send(&self.service, request).await;
        let body = serde_json::from_slice(&reply.bytes).unwrap_or(Value::Null);
        (reply.status, body)
    }

    async fn activity(&self, query: &str) -> Value {
        let (status, body) = self.get(&format!("/api/statistics/activity?{query}")).await;
        assert_eq!(status, StatusCode::OK, "{query}: {body}");
        body
    }

    /// Saves a race of Anna before Ben, six laps each, with its laps.
    fn save(&self, run: &str, started_at: &str) -> ResultId {
        let db = self.db.lock().unwrap();
        let id = db.save_result(run, &race(started_at)).unwrap();
        while db.take_over_results(1_000, |_| false).unwrap().more {}
        id
    }

    /// A lap without a run on lane 1.
    fn free_lap(&self) {
        let lap = FreeLap {
            lane: 1,
            ended_ms: 1_772_388_000_000,
            time_ms: 6_000,
            device: None,
        };
        let free = FreeLaps {
            track: ("home".into(), "Home".into()),
            laps: vec![lap],
            ..FreeLaps::default()
        };
        self.db.lock().unwrap().log_free_laps(&free).unwrap();
    }
}

#[tokio::test]
async fn everyone_reads_how_much_went_on() {
    let f = fixture(Duration::ZERO);
    let request = test_support::request(Method::GET, "/api/statistics/activity", None)
        .body(Body::empty())
        .unwrap();
    let reply = test_support::send(&f.service, request).await;
    assert_eq!(reply.status, StatusCode::OK);

    f.save("first", "2026-03-01T18:00:00Z");
    f.save("second", "2026-04-01T18:00:00Z");
    f.free_lap();
    let all = f.activity("").await;
    let no_length = json!({"mm": null, "approximate": false, "laps_without": 25});
    assert_eq!(
        all["totals"],
        json!({"laps": 25, "distance": no_length, "races": 2, "race_days": 2, "drivers": 2})
    );
    assert_eq!(all["days"], json!({"first": null, "last": null}));
    assert_eq!(all["before"], Value::Null);
    assert_eq!(
        all["course"],
        json!({"unit": "month", "points": [
            {"period": "2026-03", "training": 0, "races": 12, "free": 1},
            {"period": "2026-04", "training": 0, "races": 12, "free": 0},
        ]})
    );
    assert_eq!(all["most_laps"][0]["driver"]["name"], "Anna");
    assert_eq!(all["most_laps"][1]["place"], 1);
    assert_eq!(all["most_race_days"][0]["race_days"], 2);
    assert_eq!(
        all["winning_streaks"][0]["streak"],
        json!({"wins": 2, "wins_in_team": 0, "first": "2026-03-01", "last": "2026-04-01",
               "running": true})
    );
    assert_eq!(all["most_starters"]["starters"], 2);
    // 25.8 s after 24.7 s.
    assert_eq!(all["closest_finish"]["gap_s"], 1.1);
    crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Activity"}), &all);
}

#[tokio::test]
async fn it_takes_the_filter_of_the_statistics() {
    let f = fixture(Duration::ZERO);
    let first = f.save("first", "2010-03-01T18:00:00Z");
    f.save("second", "2010-04-01T18:00:00Z");
    f.free_lap();
    let series = {
        let db = f.db.lock().unwrap();
        let series = db
            .create_series(&SeriesInput {
                name: "Cup".to_owned(),
                scheme: slotpilot_store::PointsScheme::f1(),
                ..SeriesInput::default()
            })
            .unwrap();
        db.assign_result(SeriesId(series.id), None, first).unwrap();
        series.id
    };
    let laps = |body: &Value| body["totals"]["laps"].clone();
    let april = f
        .activity("from=2010-03-15T00:00:00Z&to=2010-04-15T00:00:00Z&track=home")
        .await;
    assert_eq!(laps(&april), 12);
    assert_eq!(april["before"]["totals"]["races"], 1);
    assert_eq!(laps(&f.activity("track=other").await), 0);
    assert_eq!(laps(&f.activity(&format!("series={series}")).await), 12);
    assert_eq!(laps(&f.activity("series=999").await), 0);
    let year = f.activity("period=last_year").await;
    assert!(year["days"]["first"].as_str().unwrap().ends_with("-01-01"));
    assert!(year["days"]["last"].as_str().unwrap().ends_with("-12-31"));
    assert_eq!(year["before"]["totals"]["races"], 0);
    for wrong in [
        "from=yesterday",
        "period=x",
        "period=this_year&from=2026-01-01T00:00:00Z",
    ] {
        let (status, body) = f.get(&format!("/api/statistics/activity?{wrong}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        assert_eq!(body, test_support::problem_named("bad_request"));
    }
}

#[tokio::test]
async fn it_says_the_same_as_the_lap_log_and_the_statistics() {
    let f = fixture(Duration::ZERO);
    f.save("first", "2026-03-01T18:00:00Z");
    let gone = f.save("second", "2026-03-02T18:00:00Z");
    f.db.lock().unwrap().delete_result(gone).unwrap();
    f.save("third", "2026-04-01T18:00:00Z");
    let march = "from=2026-03-01T00:00:00Z&to=2026-03-03T00:00:00Z";
    for (from, to) in [(0, 1), (0, i64::MAX)] {
        for query in ["", march] {
            let activity = f.activity(query).await;
            let (_, log) = f.get(&format!("/api/laps/totals?{query}")).await;
            let kept = log["totals"]["laps"].as_i64().unwrap();
            let deleted = log["deleted"]["laps"].as_i64().unwrap();
            assert_eq!(activity["totals"]["laps"], kept + deleted, "{query}");
            let (_, statistics) = f.get(&format!("/api/statistics?{query}")).await;
            let drivers = statistics["drivers"].as_array().unwrap();
            assert_eq!(activity["totals"]["drivers"], drivers.len());
            for (own, known) in activity["most_laps"]
                .as_array()
                .unwrap()
                .iter()
                .zip(drivers)
            {
                assert_eq!(own["driver"], known["driver"]);
                assert_eq!(own["laps"], known["figures"]["laps"]);
            }
        }
        let db = f.db.lock().unwrap();
        while db.delete_laps(from, to, 1_000).unwrap().is_some() {}
    }
}

#[tokio::test]
async fn lanes_measured_now_count_for_laps_driven_before() {
    let f = fixture(Duration::from_secs(3_600));
    let mut track = f.app.profile_dir().load().tracks.remove(0);
    let mut result = race("2026-03-01T18:00:00Z");
    result.track.id.clone_from(&track.id);
    {
        let db = f.db.lock().unwrap();
        db.save_result("run", &result).unwrap();
        db.take_over_results(1_000, |_| false).unwrap();
    }
    let distance = async || f.activity("").await["totals"]["distance"].clone();
    assert_eq!(distance().await["mm"], Value::Null);
    track.lanes[0].length_cm = Some(1_200);
    track.lanes[1].length_cm = Some(1_300);
    f.app.profile_dir().update_track(&track).unwrap();
    assert_eq!(
        distance().await,
        json!({"mm": 6 * 12_000 + 6 * 13_000, "approximate": false, "laps_without": 0})
    );
}

#[test]
fn a_changed_log_alone_waits_for_its_time_and_a_changed_result_does_not() {
    let f = fixture(Duration::from_secs(3_600));
    f.save("first", "2026-03-01T18:00:00Z");
    // The other tests of the process move the stamp of the results too:
    // then it is rightly put together anew.
    let stamp = || f.db.lock().unwrap().results_stamp();
    let before = stamp();
    let first = f.state.source().unwrap();
    f.free_lap();
    let later = f.state.source().unwrap();
    if stamp() == before {
        assert!(Arc::ptr_eq(&first, &later));
    }
    f.save("second", "2026-04-01T18:00:00Z");
    let changed = f.state.source().unwrap();
    assert!(!Arc::ptr_eq(&first, &changed));

    let at_once = ActivityState {
        min_age: Duration::ZERO,
        ..f.state.clone()
    };
    let before = at_once.source().unwrap();
    f.free_lap();
    assert!(!Arc::ptr_eq(&before, &at_once.source().unwrap()));
}
