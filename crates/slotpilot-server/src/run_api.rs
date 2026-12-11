//! `GET /api/run`: the run under way (or just over) as a result so far,
//! with every lap time and its race events, for the log page. The
//! WebSocket snapshot carries only the last few laps; the page fetches this
//! whenever the snapshot shows a new lap. Everyone may read it, like the
//! race views. `ui/src/lib/api.ts` mirrors it.

use axum::Json;
use axum::extract::State;
use axum::middleware;
use serde::Serialize;
use slotpilot_store::RaceResult;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, same_origin_only};
use crate::app::App;
use crate::openapi::ResultFormat;

#[derive(Clone)]
pub struct RunState {
    pub app: App,
}

pub fn router(state: RunState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<RunState> {
    OpenApiRouter::new().routes(routes!(run))
}

/// The run under way, as a saved result is read, without an id.
#[derive(Debug, Serialize, ToSchema)]
struct LiveRun {
    /// The run's id; its results will carry it.
    run: String,
    /// The result so far, in the `slotpilot.result` format.
    #[schema(value_type = ResultFormat)]
    result: RaceResult,
}

/// The run under way
///
/// The run under way or just over (for a race in heats the heat on show)
/// as a result so far, with every lap time and its race events.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/run",
    tag = "run",
    operation_id = "getRun",
    extensions(("x-stability" = json!("stable"))),
    responses(
        (status = OK, description = "The run so far", body = LiveRun),
        (status = NOT_FOUND, description = "Nothing runs: setup (`no_run`)"),
    )
)]
async fn run(State(state): State<RunState>) -> ApiResult<Json<LiveRun>> {
    let app = state.app.clone();
    let found = tokio::task::spawn_blocking(move || app.run_result())
        .await
        .map_err(|error| {
            tracing::error!("{error}");
            ApiError::Code(ErrorCode::Internal)
        })?;
    let (run, result) = found.ok_or(ApiError::Code(ErrorCode::NoRun))?;
    Ok(Json(LiveRun { run, result }))
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::{StatusCode, header};
    use serde_json::{Value, json};
    use slotpilot_store::Role;
    use tower::ServiceExt;

    use super::*;
    use crate::app::tests::app;

    async fn get_run(service: &Router) -> (StatusCode, Value) {
        let request = Request::builder()
            .uri("/api/run")
            .header(header::HOST, "track.local:8080")
            .body(Body::empty())
            .unwrap();
        let response = service.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn everyone_reads_the_run_under_way_with_every_lap() {
        let (app, events, _folder) = app();
        let service = router(RunState { app: app.clone() }).split_for_parts().0;
        assert_eq!(
            get_run(&service).await,
            (StatusCode::NOT_FOUND, json!({"error": "no_run"}))
        );

        let staff = Some(Role::RaceControl);
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, staff)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, staff).unwrap();
        app.handle(r#"{"type":"sim_pass","lane":0}"#, staff)
            .unwrap();
        app.track_event(events.try_recv().unwrap());
        app.handle(r#"{"type":"pause"}"#, staff).unwrap();

        let (status, body) = get_run(&service).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["run"].as_str().map(str::len), Some(16));
        assert_eq!(body["result"]["format"], "slotpilot.result");
        assert_eq!(body["result"]["kind"], "practice");
        let kinds: Vec<&Value> = body["result"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| &event["kind"])
            .collect();
        assert_eq!(kinds, ["start", "pass", "pause", "power_off"]);
    }

    #[tokio::test]
    async fn the_run_matches_the_specification() {
        let (app, events, _folder) = app();
        let service = router(RunState { app: app.clone() }).split_for_parts().0;
        let staff = Some(Role::RaceControl);
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, staff)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, staff).unwrap();
        app.handle(r#"{"type":"sim_pass","lane":0}"#, staff)
            .unwrap();
        app.track_event(events.try_recv().unwrap());
        let (status, body) = get_run(&service).await;
        assert_eq!(status, StatusCode::OK);
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/LiveRun"}), &body);
    }
}
