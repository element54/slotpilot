//! The HTTP API for saved results under `/api/results`. Everyone may list,
//! read and export them (as JSON or CSV, and the event log of the run as
//! CSV of its own), e.g. on a phone; race control and administrators may
//! delete them, give and take back penalties in them and correct their
//! laps, which classifies them again (penalties and corrections of the run
//! still under way go through race control instead). `GET /api/records`
//! gives the lap records worked out from them, also for everyone.
//! `ui/src/lib/api.ts` mirrors it.

use std::sync::{Arc, Mutex};

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete as delete_route, get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use slotpilot_store::{
    Database, PenaltyTarget, RaceResult, ResultCorrectionError, ResultCorrectionKind, ResultDriver,
    ResultHeat, ResultId, ResultKind, ResultLength, ResultPenaltyError, ResultPenaltyKind,
    ResultProfile, SavedResult, TrackRecords, track_records,
};

use crate::api::{ApiError, ApiResult, ErrorCode, same_origin_only, session_token};
use crate::auth::Auth;

#[derive(Clone)]
pub struct ResultState {
    pub auth: Auth,
    pub db: Arc<Mutex<Database>>,
    /// The id of the run the session holds, if any: its results change
    /// through race control, not here.
    pub run_under_way: Arc<dyn Fn() -> Option<String> + Send + Sync>,
}

pub fn router(state: ResultState) -> Router {
    Router::new()
        .route("/api/results", get(results))
        .route("/api/records", get(records))
        .route("/api/results/{id}", get(result).delete(delete))
        .route("/api/results/{id}/export.json", get(export_json))
        .route("/api/results/{id}/export.csv", get(export_csv))
        .route("/api/results/{id}/events.csv", get(events_csv))
        .route("/api/results/{id}/timing.csv", get(timing_csv))
        .route("/api/results/{id}/penalties", post(give_penalty))
        .route(
            "/api/results/{id}/penalties/{penalty}",
            delete_route(revoke_penalty),
        )
        .route("/api/results/{id}/corrections", post(correct))
        .route(
            "/api/results/{id}/corrections/{correction}",
            delete_route(revoke_correction),
        )
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// A result as the list shows it.
#[derive(Debug, Serialize)]
struct Summary {
    id: i64,
    /// Results of the same run share it, e.g. the heats of a race in heats.
    run: String,
    kind: ResultKind,
    heat: Option<ResultHeat>,
    started_at: String,
    ended_at: String,
    track: ResultProfile,
    race_profile: ResultProfile,
    /// A mini race, set up without a race profile.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    mini: bool,
    length: Option<ResultLength>,
    /// The driver in first place, if any.
    winner: Option<ResultDriver>,
    /// How many entries the result has.
    entries: usize,
}

impl From<SavedResult> for Summary {
    fn from(saved: SavedResult) -> Self {
        let result = saved.result;
        Summary {
            id: saved.id.0,
            run: saved.run,
            kind: result.kind,
            heat: result.heat,
            started_at: result.started_at,
            ended_at: result.ended_at,
            track: result.track,
            race_profile: result.race_profile,
            mini: result.mini,
            length: result.length,
            winner: result
                .entries
                .first()
                .and_then(|entry| entry.driver.clone()),
            entries: result.entries.len(),
        }
    }
}

/// One result with its id and run.
#[derive(Debug, Serialize)]
struct Detail {
    id: i64,
    run: String,
    result: RaceResult,
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Runs `work` on the database where it may block, after checking the
/// login if `staff_only`.
async fn with_db<T: Send + 'static>(
    state: &ResultState,
    headers: &HeaderMap,
    staff_only: bool,
    work: impl FnOnce(&Database) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let auth = state.auth.clone();
    let db = state.db.clone();
    let token = session_token(headers);
    let result = tokio::task::spawn_blocking(move || {
        if staff_only {
            auth.require(token.as_deref())?;
        }
        let db = db.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        work(&db)
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

/// Reads result `id`, or the error for an unknown one.
fn find(db: &Database, id: i64) -> Result<SavedResult, ApiError> {
    db.result(ResultId(id))
        .map_err(internal)?
        .ok_or(ApiError::Code(ErrorCode::UnknownResult))
}

async fn results(
    State(state): State<ResultState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<Summary>>> {
    with_db(&state, &headers, false, |db| {
        let results = db.results().map_err(internal)?;
        Ok(Json(results.into_iter().map(Summary::from).collect()))
    })
    .await
}

/// The lap records of every track profile, by its name.
async fn records(
    State(state): State<ResultState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<TrackRecords>>> {
    with_db(&state, &headers, false, |db| {
        let results = db.results().map_err(internal)?;
        Ok(Json(track_records(&results)))
    })
    .await
}

async fn result(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<Detail>> {
    with_db(&state, &headers, false, move |db| {
        let saved = find(db, id)?;
        Ok(Json(Detail {
            id: saved.id.0,
            run: saved.run,
            result: saved.result,
        }))
    })
    .await
}

/// A file to download, named after the result: `slotpilot-result-<id>`
/// and `suffix`, e.g. `.csv`.
fn download(id: i64, suffix: &str, content_type: &'static str, body: String) -> Response {
    let disposition = format!("attachment; filename=\"slotpilot-result-{id}{suffix}\"");
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

async fn export_json(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    with_db(&state, &headers, false, move |db| {
        let json = find(db, id)?.result.to_json();
        Ok(download(id, ".json", "application/json", json))
    })
    .await
}

async fn export_csv(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    with_db(&state, &headers, false, move |db| {
        let csv = find(db, id)?.result.to_csv();
        Ok(download(id, ".csv", "text/csv; charset=utf-8", csv))
    })
    .await
}

async fn events_csv(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    with_db(&state, &headers, false, move |db| {
        let csv = find(db, id)?.result.events_csv();
        Ok(download(id, "-events.csv", "text/csv; charset=utf-8", csv))
    })
    .await
}

async fn timing_csv(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    with_db(&state, &headers, false, move |db| {
        let csv = find(db, id)?.result.timing_csv();
        Ok(download(id, "-timing.csv", "text/csv; charset=utf-8", csv))
    })
    .await
}

/// A penalty to give in a saved result.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GivePenalty {
    /// The entry: its lane (from 1; none in the overall result of a race
    /// in heats) and driver.
    #[serde(default)]
    lane: Option<usize>,
    #[serde(default)]
    driver: Option<i64>,
    penalty: ResultPenaltyKind,
    #[serde(default)]
    name: Option<String>,
}

fn penalty_error(error: ResultPenaltyError) -> ApiError {
    ApiError::Code(match error {
        ResultPenaltyError::NoPenalties | ResultPenaltyError::NotAllowed => {
            ErrorCode::PenaltyNotAllowed
        }
        ResultPenaltyError::UnknownEntry => ErrorCode::UnknownEntry,
        ResultPenaltyError::UnknownPenalty => ErrorCode::UnknownPenalty,
        ResultPenaltyError::Revoked => ErrorCode::PenaltyRevoked,
    })
}

/// Changes result `id` with `change` and saves it, for race control:
/// never a result of the run the session holds.
async fn change_result(
    state: &ResultState,
    headers: &HeaderMap,
    id: i64,
    change: impl FnOnce(&mut RaceResult) -> Result<(), ApiError> + Send + 'static,
) -> ApiResult<Json<Detail>> {
    let run_under_way = state.run_under_way.clone();
    with_db(state, headers, true, move |db| {
        let mut saved = find(db, id)?;
        // The session is asked before the database is used, so the locks
        // are never taken the other way round.
        if run_under_way().as_deref() == Some(saved.run.as_str()) {
            return Err(ApiError::Code(ErrorCode::RunUnderWay));
        }
        change(&mut saved.result)?;
        db.update_result(saved.id, &saved.result)
            .map_err(internal)?;
        Ok(Json(Detail {
            id: saved.id.0,
            run: saved.run,
            result: saved.result,
        }))
    })
    .await
}

async fn give_penalty(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<GivePenalty>, JsonRejection>,
) -> ApiResult<Json<Detail>> {
    let Ok(Json(body)) = body else {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    };
    let nothing = match body.penalty {
        ResultPenaltyKind::Time { time_s } => !(time_s > 0.0 && time_s.is_finite()),
        ResultPenaltyKind::StopAndGo { replacement_s } => {
            !(replacement_s >= 0.0 && replacement_s.is_finite())
        }
        ResultPenaltyKind::Laps { laps } => laps == 0,
        ResultPenaltyKind::Disqualified {} => false,
    };
    if nothing {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    }
    let name = body
        .name
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    let target = PenaltyTarget {
        lane: body.lane,
        driver: body.driver,
    };
    change_result(&state, &headers, id, move |result| {
        result
            .give_penalty(target, body.penalty, name)
            .map(drop)
            .map_err(penalty_error)
    })
    .await
}

async fn revoke_penalty(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path((id, penalty)): Path<(i64, usize)>,
) -> ApiResult<Json<Detail>> {
    change_result(&state, &headers, id, move |result| {
        result.revoke_penalty(penalty).map_err(penalty_error)
    })
    .await
}

/// A correction to make in a saved result.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MakeCorrection {
    /// The entry: its lane (from 1) and driver.
    #[serde(default)]
    lane: Option<usize>,
    #[serde(default)]
    driver: Option<i64>,
    correction: ResultCorrectionKind,
}

fn correction_error(error: ResultCorrectionError) -> ApiError {
    ApiError::Code(match error {
        ResultCorrectionError::NoCorrections => ErrorCode::CorrectionNotAllowed,
        ResultCorrectionError::UnknownEntry => ErrorCode::UnknownEntry,
        ResultCorrectionError::NoSuchLap => ErrorCode::NoSuchLap,
        ResultCorrectionError::InvalidTime => ErrorCode::InvalidLapTime,
        ResultCorrectionError::InvalidLaps => ErrorCode::InvalidLaps,
        ResultCorrectionError::UnknownCorrection => ErrorCode::UnknownCorrection,
        ResultCorrectionError::NotLatest => ErrorCode::NotLatestCorrection,
    })
}

async fn correct(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<MakeCorrection>, JsonRejection>,
) -> ApiResult<Json<Detail>> {
    let Ok(Json(body)) = body else {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    };
    if let ResultCorrectionKind::SetLapTime { time_s, .. } = body.correction
        && !time_s.is_finite()
    {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    }
    let target = PenaltyTarget {
        lane: body.lane,
        driver: body.driver,
    };
    change_result(&state, &headers, id, move |result| {
        result
            .correct(target, body.correction)
            .map(drop)
            .map_err(correction_error)
    })
    .await
}

async fn revoke_correction(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path((id, correction)): Path<(i64, usize)>,
) -> ApiResult<Json<Detail>> {
    change_result(&state, &headers, id, move |result| {
        result
            .revoke_correction(correction)
            .map_err(correction_error)
    })
    .await
}

async fn delete(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    with_db(&state, &headers, true, move |db| {
        if db.delete_result(ResultId(id)).map_err(internal)? {
            Ok(StatusCode::NO_CONTENT)
        } else {
            Err(ApiError::Code(ErrorCode::UnknownResult))
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::Method;
    use serde_json::{Value, json};
    use slotpilot_store::{
        RESULT_FORMAT, RESULT_VERSION, ResultCar, ResultEntry, ResultKind, ResultProfile,
    };
    use tower::ServiceExt;

    use super::*;
    use crate::api::SESSION_COOKIE;

    struct Fixture {
        service: Router,
        token: String,
        db: Arc<Mutex<Database>>,
    }

    fn fixture() -> Fixture {
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let auth = Auth::shared(db.clone());
        let token = auth.setup("Anna", "anna-password").unwrap().token;
        Fixture {
            service: router(ResultState {
                auth,
                db: db.clone(),
                run_under_way: Arc::new(|| Some("live".to_owned())),
            }),
            token,
            db,
        }
    }

    struct Reply {
        status: StatusCode,
        headers: HeaderMap,
        body: String,
    }

    impl Reply {
        fn json(&self) -> Value {
            serde_json::from_str(&self.body).unwrap()
        }
    }

    impl Fixture {
        async fn call(&self, method: Method, path: &str, logged_in: bool) -> Reply {
            self.send(method, path, logged_in, None).await
        }

        async fn post(&self, path: &str, logged_in: bool, body: Value) -> Reply {
            self.send(Method::POST, path, logged_in, Some(body)).await
        }

        async fn send(
            &self,
            method: Method,
            path: &str,
            logged_in: bool,
            body: Option<Value>,
        ) -> Reply {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::HOST, "track.local:8080");
            if logged_in {
                request =
                    request.header(header::COOKIE, format!("{SESSION_COOKIE}={}", self.token));
            }
            let body = match body {
                Some(body) => {
                    request = request.header(header::CONTENT_TYPE, "application/json");
                    Body::from(body.to_string())
                }
                None => Body::empty(),
            };
            let response = self
                .service
                .clone()
                .oneshot(request.body(body).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let headers = response.headers().clone();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            Reply {
                status,
                headers,
                body: String::from_utf8(bytes.to_vec()).unwrap(),
            }
        }

        fn save(&self, run: &str) -> i64 {
            let db = self.db.lock().unwrap();
            db.save_result(run, &sample()).unwrap().0
        }
    }

    fn sample() -> RaceResult {
        RaceResult {
            format: RESULT_FORMAT.to_owned(),
            version: RESULT_VERSION,
            kind: ResultKind::Race,
            heat: None,
            started_at: "2026-12-06T14:00:00Z".to_owned(),
            ended_at: "2026-12-06T14:05:00Z".to_owned(),
            track: ResultProfile {
                id: "home".to_owned(),
                name: "Home".to_owned(),
            },
            race_profile: ResultProfile {
                id: "laps-2".to_owned(),
                name: "2 laps".to_owned(),
            },
            mini: false,
            length: Some(ResultLength::Laps { laps: 2 }),
            entries: vec![ResultEntry {
                position: 1,
                lane: Some(1),
                driver: Some(ResultDriver {
                    id: 7,
                    name: "Anna".to_owned(),
                    short_name: "ANN".to_owned(),
                }),
                car: Some(ResultCar {
                    id: 3,
                    name: "GT3".to_owned(),
                }),
                laps: 2,
                time_s: Some(8.1),
                best_lap_s: Some(4.0),
                penalty_s: 0.0,
                finished: true,
                heats: None,
                lap_times_s: vec![4.1, 4.0],
                timed_laps: Vec::new(),
                lap_timing: Vec::new(),
                scale: None,
                pit_stops: Vec::new(),
                disqualified: false,
                laps_deducted: 0,
                team: None,
                drivers: Vec::new(),
                driver_changes: Vec::new(),
                lap_drivers: Vec::new(),
            }],
            events: Vec::new(),
            penalties: Vec::new(),
            corrections: Vec::new(),
            standings_after: Vec::new(),
        }
    }

    #[tokio::test]
    async fn everyone_reads_the_records_until_their_result_is_deleted() {
        let f = fixture();
        let reply = f.call(Method::GET, "/api/records", false).await;
        assert_eq!((reply.status, reply.json()), (StatusCode::OK, json!([])));
        let id = f.save("run-a");
        let reply = f.call(Method::GET, "/api/records", false).await;
        let records = reply.json();
        assert_eq!(records[0]["track"], json!({"id": "home", "name": "Home"}));
        assert_eq!(records[0]["fastest"]["time_s"], 4.0);
        assert_eq!(records[0]["fastest"]["lap"], 2);
        assert_eq!(records[0]["fastest"]["result"], id);
        assert_eq!(records[0]["drivers"][0]["driver"]["name"], "Anna");
        assert_eq!(records[0]["cars"][0]["car"]["name"], "GT3");
        assert_eq!(records[0]["lanes"][0]["lane"], 1);
        f.call(Method::DELETE, &format!("/api/results/{id}"), true)
            .await;
        let reply = f.call(Method::GET, "/api/records", false).await;
        assert_eq!(reply.json(), json!([]));
    }

    #[tokio::test]
    async fn everyone_lists_and_reads_results() {
        let f = fixture();
        let first = f.save("run-a");
        let second = f.save("run-b");
        let reply = f.call(Method::GET, "/api/results", false).await;
        assert_eq!(reply.status, StatusCode::OK);
        let list = reply.json();
        assert_eq!(list[0]["id"], second);
        assert_eq!(list[1]["id"], first);
        assert_eq!(list[0]["run"], "run-b");
        assert_eq!(list[0]["kind"], "race");
        assert_eq!(list[0]["winner"]["name"], "Anna");
        assert_eq!(list[0]["entries"], 1);
        assert_eq!(list[0]["length"], json!({"kind": "laps", "laps": 2}));

        let reply = f
            .call(Method::GET, &format!("/api/results/{first}"), false)
            .await;
        assert_eq!(
            reply.json()["result"]["entries"][0]["lap_times_s"],
            json!([4.1, 4.0])
        );
        let reply = f.call(Method::GET, "/api/results/99", false).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json(), json!({"error": "unknown_result"}));
    }

    #[tokio::test]
    async fn results_download_as_json_and_csv() {
        let f = fixture();
        let id = f.save("run");
        let reply = f
            .call(
                Method::GET,
                &format!("/api/results/{id}/export.json"),
                false,
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.headers[header::CONTENT_TYPE], "application/json");
        assert_eq!(
            reply.headers[header::CONTENT_DISPOSITION],
            format!("attachment; filename=\"slotpilot-result-{id}.json\"")
        );
        assert_eq!(reply.json()["format"], "slotpilot.result");

        let reply = f
            .call(Method::GET, &format!("/api/results/{id}/export.csv"), false)
            .await;
        assert_eq!(
            reply.headers[header::CONTENT_TYPE],
            "text/csv; charset=utf-8"
        );
        assert!(reply.body.starts_with("position,lane,driver"));
        assert!(reply.body.contains("1,1,Anna,ANN,GT3,2,8.100"));
        let reply = f
            .call(Method::GET, "/api/results/5/export.csv", false)
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn the_event_log_downloads_as_csv() {
        let f = fixture();
        let id = f.save("run");
        let reply = f
            .call(Method::GET, &format!("/api/results/{id}/events.csv"), false)
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(
            reply.headers[header::CONTENT_TYPE],
            "text/csv; charset=utf-8"
        );
        assert_eq!(
            reply.headers[header::CONTENT_DISPOSITION],
            format!("attachment; filename=\"slotpilot-result-{id}-events.csv\"")
        );
        assert!(reply.body.starts_with("at_s,kind,lane,driver,lap,pass"));
        let reply = f
            .call(Method::GET, &format!("/api/results/{id}/timing.csv"), false)
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert!(reply.body.starts_with("position,lane,driver,lap,"));
        let reply = f
            .call(Method::GET, "/api/results/5/events.csv", false)
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn only_race_control_deletes_results() {
        let f = fixture();
        let id = f.save("run");
        let path = format!("/api/results/{id}");
        let reply = f.call(Method::DELETE, &path, false).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let reply = f.call(Method::DELETE, &path, true).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        let reply = f.call(Method::DELETE, &path, true).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(
            f.call(Method::GET, "/api/results", false).await.json(),
            json!([])
        );
    }

    #[tokio::test]
    async fn race_control_gives_and_takes_back_penalties_in_saved_results() {
        let f = fixture();
        let id = f.save("run");
        let path = format!("/api/results/{id}/penalties");
        let give = json!({
            "lane": 1, "driver": 7, "name": "Pushing",
            "penalty": {"kind": "time", "time_s": 5.0},
        });
        let reply = f.post(&path, false, give.clone()).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let reply = f.post(&path, true, give).await;
        assert_eq!(reply.status, StatusCode::OK);
        let detail = reply.json();
        assert_eq!(detail["result"]["entries"][0]["penalty_s"], json!(5.0));
        assert_eq!(detail["result"]["penalties"][0]["name"], json!("Pushing"));
        // Saved, not only answered.
        let saved = f
            .call(Method::GET, &format!("/api/results/{id}"), false)
            .await;
        assert_eq!(saved.json()["result"]["penalties"][0]["id"], json!(0));

        let revoke = format!("{path}/0");
        let reply = f.call(Method::DELETE, &revoke, false).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let reply = f.call(Method::DELETE, &revoke, true).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(
            reply.json()["result"]["entries"][0]["penalty_s"],
            json!(0.0)
        );
        let reply = f.call(Method::DELETE, &revoke, true).await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(reply.json(), json!({"error": "penalty_revoked"}));
        let reply = f.call(Method::DELETE, &format!("{path}/9"), true).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json(), json!({"error": "unknown_penalty"}));
    }

    #[tokio::test]
    async fn penalties_need_an_entry_and_an_allowed_kind() {
        let f = fixture();
        let id = f.save("run");
        let path = format!("/api/results/{id}/penalties");
        let reply = f
            .post(
                &path,
                true,
                json!({"lane": 2, "driver": 7, "penalty": {"kind": "disqualified"}}),
            )
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json(), json!({"error": "unknown_entry"}));
        let reply = f
            .post(
                &path,
                true,
                json!({"lane": 1, "driver": 7, "penalty": {"kind": "fly"}}),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        let reply = f
            .post(
                &path,
                true,
                json!({"lane": 1, "driver": 7, "penalty": {"kind": "laps", "laps": 0}}),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        let reply = f
            .post(
                "/api/results/99/penalties",
                true,
                json!({"lane": 1, "driver": 7, "penalty": {"kind": "disqualified"}}),
            )
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn race_control_corrects_laps_in_saved_results() {
        let f = fixture();
        let id = f.save("run");
        let path = format!("/api/results/{id}/corrections");
        let split = json!({
            "lane": 1, "driver": 7,
            "correction": {"kind": "split_lap", "lap": 2},
        });
        let reply = f.post(&path, false, split.clone()).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let reply = f.post(&path, true, split).await;
        assert_eq!(reply.status, StatusCode::OK);
        let detail = reply.json();
        assert_eq!(detail["result"]["entries"][0]["laps"], json!(3));
        assert_eq!(
            detail["result"]["entries"][0]["lap_times_s"],
            json!([4.1, 2.0, 2.0])
        );
        assert_eq!(
            detail["result"]["corrections"][0]["correction"]["kind"],
            json!("split_lap")
        );
        let reply = f
            .post(
                &path,
                true,
                json!({"lane": 1, "driver": 7, "correction": {"kind": "remove_lap", "lap": 9}}),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(reply.json(), json!({"error": "no_such_lap"}));
        let reply = f
            .post(
                &path,
                true,
                json!({"lane": 1, "driver": 7, "correction": {"kind": "split"}}),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);

        let revoke = format!("{path}/0");
        let reply = f.call(Method::DELETE, &revoke, false).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let reply = f.call(Method::DELETE, &revoke, true).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json()["result"]["entries"][0]["laps"], json!(2));
        let reply = f.call(Method::DELETE, &revoke, true).await;
        assert_eq!(reply.json(), json!({"error": "not_latest_correction"}));
        let reply = f.call(Method::DELETE, &format!("{path}/9"), true).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json(), json!({"error": "unknown_correction"}));
    }

    #[tokio::test]
    async fn penalties_of_the_run_under_way_go_through_race_control() {
        let f = fixture();
        let id = f.save("live");
        let reply = f
            .post(
                &format!("/api/results/{id}/penalties"),
                true,
                json!({"lane": 1, "driver": 7, "penalty": {"kind": "disqualified"}}),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(reply.json(), json!({"error": "run_under_way"}));
    }
}
