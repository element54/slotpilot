use axum::Router;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use slotpilot_store::lap_log::{
    DriveHead, FreeLap, FreeLaps, LapBatch, LapNotes, PassReason, UncountedPass,
};
use tempfile::TempDir;

use super::*;
use crate::app::tests::app_on;
use crate::test_support::{self, Login, Reply};

struct Fixture {
    service: Router,
    db: Arc<Mutex<Database>>,
    admin: String,
    race_control: String,
    /// An API token with race control's role.
    token: String,
    _folder: TempDir,
}

/// 2026-12-20, noon in UTC.
const BEGUN: i64 = 1_797_768_000_000;

fn fixture() -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, _events) = app_on(&folder, db.clone());
    let auth = Auth::shared(db.clone());
    let admin = auth.setup("Anna", "anna-password").unwrap().token;
    auth.create_user(Some(&admin), "Rita", "rita-password", Role::RaceControl)
        .unwrap();
    let race_control = auth
        .login("Rita", "rita-password", [127, 0, 0, 1].into())
        .unwrap()
        .token;
    let created = auth.create_token(Some(&admin), "Board", Role::RaceControl, None);
    let service = router(LapLogState {
        auth,
        app,
        db: db.clone(),
    });
    Fixture {
        service: service.split_for_parts().0,
        db,
        admin,
        race_control,
        token: created.unwrap().secret,
        _folder: folder,
    }
}

fn early(lane: usize, at_ms: i64, gap_ms: u64) -> UncountedPass {
    UncountedPass {
        entry: None,
        lane: Some(lane),
        at_ms: Some(at_ms),
        clock_ms: None,
        reason: PassReason::TooSoon,
        device: None,
        gap_ms: Some(gap_ms),
    }
}

impl Fixture {
    /// `laps` laps of free driving on lane 1, one every 5 s.
    fn drive(&self, laps: i64) {
        let free = FreeLaps {
            track: ("home".into(), "Home".into()),
            lane_lengths_mm: vec![Some(12_000)],
            laps: (1..=laps)
                .map(|lap| FreeLap {
                    lane: 1,
                    ended_ms: BEGUN + lap * 5_000,
                    time_ms: 5_000,
                    device: Some("main".into()),
                })
                .collect(),
            passes: Vec::new(),
        };
        self.db.lock().unwrap().log_free_laps(&free).unwrap();
    }

    async fn call(&self, method: Method, path: &str, token: Option<&str>) -> (StatusCode, Value) {
        test_support::call(&self.service, method, path, token, None).await
    }

    async fn get(&self, path: &str) -> Value {
        let (status, body) = self.call(Method::GET, path, Some(&self.race_control)).await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        body
    }

    async fn file(&self, path: &str) -> Reply {
        let request = test_support::request(Method::GET, path, Some(self.race_control.as_str()));
        test_support::send(&self.service, request.body(Body::empty()).unwrap()).await
    }
}

#[tokio::test]
async fn race_control_reads_what_others_may_not() {
    let f = fixture();
    f.drive(1);
    let period = "from=2026-01-01T00:00:00Z&to=2027-01-01T00:00:00Z";
    for path in [
        "/api/laps",
        "/api/laps/totals",
        "/api/laps/tracks",
        "/api/laps/passes",
    ] {
        let (status, _) = f.call(Method::GET, path, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
        f.get(path).await;
        let login = Login::Bearer(&f.token);
        let (status, _) = test_support::call(&f.service, Method::GET, path, login, None).await;
        assert_eq!(status, StatusCode::OK, "{path}");
    }
    let (status, _) = f.call(Method::GET, "/api/laps/export.csv", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    for (method, path) in [
        (Method::GET, format!("/api/laps/deletion?{period}")),
        (Method::DELETE, format!("/api/laps?{period}")),
        (Method::GET, "/api/settings/lap-log".into()),
    ] {
        let (status, _) = f.call(method.clone(), &path, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
        let (status, _) = f.call(method.clone(), &path, Some(&f.race_control)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        let (status, _) = f.call(method, &path, Some(&f.admin)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
    }
}

#[tokio::test]
async fn laps_come_in_pages_with_their_totals_and_as_csv() {
    let f = fixture();
    f.drive(250);
    let first = f.get("/api/laps").await;
    assert_eq!(first["laps"].as_array().unwrap().len(), 100);
    let lap = &first["laps"][0];
    assert_eq!(lap["ended_at"], "2026-12-20T12:20:50.000Z");
    assert_eq!(
        (&lap["driver"], &lap["kind"], &lap["state"]),
        (&Value::Null, &json!("free"), &json!("free"))
    );
    let mut ended = vec![];
    let mut older = json!("");
    while let Some(before) = older.as_str() {
        let page = f.get(&format!("/api/laps?limit=70&before={before}")).await;
        for lap in page["laps"].as_array().unwrap() {
            ended.push(lap["ended_at"].as_str().unwrap().to_owned());
        }
        older = page["older"].clone();
    }
    assert_eq!(ended.len(), 250);
    assert!(ended.is_sorted_by(|a, b| a > b));

    let filter = "from=2026-12-20T12:00:00Z&to=2026-12-20T12:01:00Z&driver=unknown&lane=1";
    let some = f.get(&format!("/api/laps?{filter}")).await;
    assert_eq!(some["laps"].as_array().unwrap().len(), 11);
    assert_eq!(some["older"], Value::Null);
    let totals = f.get(&format!("/api/laps/totals?{filter}")).await;
    assert_eq!(
        totals,
        json!({
            "totals": {"laps": 11, "counted": 0, "time_ms": 55_000,
                       "distance_mm": 132_000, "without_length": 0},
            "deleted": null,
        })
    );
    let tracks = f.get("/api/laps/tracks").await;
    assert_eq!(tracks, json!([{"id": "home", "name": "Home"}]));

    let file = f.file("/api/laps/export.csv?track=home").await;
    assert_eq!(
        file.headers[header::CONTENT_TYPE],
        "text/csv; charset=utf-8"
    );
    let csv = String::from_utf8(file.bytes.to_vec()).unwrap();
    let lines: Vec<_> = csv.lines().collect();
    assert_eq!(lines.len(), 251);
    assert_eq!(lines[0], LAPS_CSV_COLUMNS.join(","));
    assert!(lines[1].starts_with("2026-12-20T12:20:50.000Z,true,free,free,measured,"));

    for wrong in [
        "/api/laps?from=yesterday",
        "/api/laps?lane=first",
        "/api/laps?driver=Anna",
        "/api/laps?kind=parade",
        "/api/laps?before=5",
        "/api/laps/export.csv?state=lost",
        "/api/laps/totals?origin=heard",
    ] {
        let (status, body) = f.call(Method::GET, wrong, Some(&f.race_control)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        assert_eq!(test_support::code_of(&body), "bad_request", "{wrong}");
    }
}

#[tokio::test]
async fn an_administrator_deletes_a_period_and_the_totals_stay() {
    let f = fixture();
    f.drive(250);
    let admin = Some(f.admin.as_str());
    let period = "from=2026-12-20T12:10:00Z&to=2026-12-21T00:00:00Z";
    let gone = json!({"laps": 131, "passes": 0, "runs": 0});
    let (_, preview) = f
        .call(Method::GET, &format!("/api/laps/deletion?{period}"), admin)
        .await;
    assert_eq!(preview, gone);
    assert_eq!(f.get("/api/laps/totals").await["totals"]["laps"], 250);
    for wrong in [
        "/api/laps",
        "/api/laps?from=2026-12-20T12:10:00Z",
        "/api/laps?from=2026-12-21T00:00:00Z&to=2026-12-20T00:00:00Z",
    ] {
        let (status, _) = f.call(Method::DELETE, wrong, admin).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
    }
    let path = format!("/api/laps?{period}");
    let (status, deleted) = f.call(Method::DELETE, &path, admin).await;
    assert_eq!((status, deleted), (StatusCode::OK, gone));
    let totals = f.get("/api/laps/totals").await;
    assert_eq!(totals["totals"]["laps"], 119);
    assert_eq!(totals["deleted"]["laps"], 131);
    assert_eq!(totals["deleted"]["distance_mm"], 131 * 12_000);
}

#[test]
fn hints_name_a_bouncing_sensor_and_a_long_minimum_lap_time() {
    let lane = ("home".to_owned(), 1);
    let early = |free, gap_ms, passes| EarlyPasses {
        lane: lane.clone(),
        free,
        gap_ms,
        passes,
    };
    let of = |laps, early: &[EarlyPasses]| hints(&lane, laps, Some(3_000), early);
    use LaneHint::{BouncingSensor, LongMinLapTime};
    assert_eq!(of(10, &[early(false, 100, 4)]), []);
    assert_eq!(of(10, &[early(false, 100, 5)]), [BouncingSensor]);
    assert_eq!(of(1_000, &[early(false, 100, 5)]), [], "rare");
    assert_eq!(of(1_000, &[early(true, 100, 20)]), [BouncingSensor]);
    let laps_cut = [early(false, 1_500, 3), early(false, 2_900, 2)];
    assert_eq!(of(1_000, &laps_cut), [LongMinLapTime]);
    assert_eq!(of(1_000, &[early(true, 2_900, 50)]), [], "placed by hand");
    assert_eq!(of(1_000, &[early(false, 1_400, 50)]), []);
    assert_eq!(hints(&lane, 10, None, &laps_cut), []);
    let other = ("home".to_owned(), 2);
    assert_eq!(hints(&other, 10, Some(3_000), &laps_cut), []);
}

#[tokio::test]
async fn passes_that_did_not_count_come_by_lane_with_hints() {
    let f = fixture();
    f.drive(3);
    let passes = (0..6).map(|pass| early(1, BEGUN + pass * 1_000, 100));
    let batch = LapBatch {
        run: "run".into(),
        head: DriveHead {
            heat: None,
            kind: "race",
            started_ms: Some(BEGUN),
            track: ("home".into(), "Home".into()),
            race_profile: ("sprint".into(), "Sprint".into()),
        },
        first: true,
        notes: LapNotes {
            passes: passes.collect(),
            ..LapNotes::default()
        },
    };
    f.db.lock().unwrap().log_laps(&batch).unwrap();
    let lanes = f.get("/api/laps/passes").await;
    assert_eq!(
        lanes,
        json!([{
            "track": "home",
            "lane": 1,
            "laps": 3,
            "reasons": [{"reason": "too_soon", "passes": 6}],
            "hints": ["bouncing_sensor"],
            "min_lap_ms": null,
        }])
    );
    assert_eq!(f.get("/api/laps/passes?kind=free").await, json!([]));
}

#[tokio::test]
async fn an_administrator_says_whether_free_driving_counts() {
    let f = fixture();
    let path = "/api/settings/lap-log";
    let admin = Some(f.admin.as_str());
    let (_, settings) = f.call(Method::GET, path, admin).await;
    assert_eq!(settings, json!({"count_free_driving": true}));
    let off = json!({"count_free_driving": false});
    let put = |body| test_support::call(&f.service, Method::PUT, path, admin, Some(body));
    assert_eq!(put(off.clone()).await, (StatusCode::OK, off.clone()));
    let (_, settings) = f.call(Method::GET, path, admin).await;
    assert_eq!(settings, off);
    assert_eq!(put(json!({})).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn answers_match_the_specification() {
    let f = fixture();
    f.drive(2);
    let spec = crate::openapi::specification();
    for path in [
        "/api/laps",
        "/api/laps/totals",
        "/api/laps/tracks",
        "/api/laps/passes",
        "/api/settings/lap-log",
    ] {
        let (status, body) = f.call(Method::GET, path, Some(&f.admin)).await;
        assert_eq!(status, StatusCode::OK);
        let schema = &spec["paths"][path]["get"]["responses"]["200"]["content"]["application/json"]
            ["schema"];
        crate::openapi::assert_matches(schema.clone(), &body);
    }
}
