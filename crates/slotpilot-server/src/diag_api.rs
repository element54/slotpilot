//! The JSON HTTP API under `/api/diagnostics` for the administrators'
//! pages that test the wiring: the inputs and outputs of the controller
//! the chosen track profile names, and its relays switched by hand in
//! setup. `ui/src/lib/api.ts` mirrors it.

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::middleware;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use slotpilot_store::Role;

use crate::api::{ApiError, ApiResult, ErrorCode, same_origin_only, session_token};
use crate::app::{App, Diagnostics, PowerTestError};
use crate::auth::Auth;

#[derive(Clone)]
pub struct DiagState {
    pub auth: Auth,
    pub app: App,
}

pub fn router(state: DiagState) -> Router {
    Router::new()
        .route("/api/diagnostics/track", get(track))
        .route("/api/diagnostics/track/power", post(power))
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// Runs `work` where it may block, after checking that an administrator
/// is logged in.
async fn admin<T: Send + 'static>(
    state: &DiagState,
    headers: &HeaderMap,
    work: impl FnOnce(&App) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let auth = state.auth.clone();
    let app = state.app.clone();
    let token = session_token(headers);
    let result = tokio::task::spawn_blocking(move || {
        auth.require_role(token.as_deref(), Role::Admin)?;
        work(&app)
    })
    .await;
    result.unwrap_or_else(|error| {
        eprintln!("error: {error}");
        Err(ApiError::Code(ErrorCode::Internal))
    })
}

/// The chosen track, its controller and the levels of its inputs and
/// outputs.
async fn track(State(state): State<DiagState>, headers: HeaderMap) -> ApiResult<Json<Diagnostics>> {
    admin(&state, &headers, |app| Ok(Json(app.diagnostics()))).await
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PowerBody {
    /// Counting from 0.
    lane: usize,
    on: bool,
}

/// Switches the relay of a lane, in setup only.
async fn power(
    State(state): State<DiagState>,
    headers: HeaderMap,
    body: Result<Json<PowerBody>, JsonRejection>,
) -> ApiResult<Json<Diagnostics>> {
    let Json(body) = body?;
    admin(&state, &headers, move |app| {
        app.set_lane_power(body.lane, body.on).map_err(|error| {
            ApiError::Code(match error {
                PowerTestError::NotInSetup => ErrorCode::NotInSetup,
                PowerTestError::NotConnected => ErrorCode::NotConnected,
                PowerTestError::UnknownLane => ErrorCode::UnknownLane,
                PowerTestError::NoRelay => ErrorCode::NoRelay,
            })
        })?;
        Ok(Json(app.diagnostics()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};

    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::{Method, StatusCode, header};
    use serde_json::{Value, json};
    use slotpilot_store::Database;
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::api::SESSION_COOKIE;
    use crate::app::tests::app;

    struct Fixture {
        service: Router,
        admin: String,
        race_control: String,
        _folder: TempDir,
    }

    fn fixture() -> Fixture {
        let (app, _events, folder) = app();
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
            .unwrap();
        let race_control = auth
            .login("Bert", "bert-password", IpAddr::V4(Ipv4Addr::LOCALHOST))
            .unwrap()
            .token;
        Fixture {
            service: router(DiagState { auth, app }),
            admin,
            race_control,
            _folder: folder,
        }
    }

    impl Fixture {
        async fn send(
            &self,
            token: Option<&str>,
            method: Method,
            path: &str,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::HOST, "track.local:8080")
                .header(header::CONTENT_TYPE, "application/json");
            if let Some(token) = token {
                request = request.header(header::COOKIE, format!("{SESSION_COOKIE}={token}"));
            }
            let body = body.map_or_else(Body::empty, |body| Body::from(body.to_string()));
            let response = self
                .service
                .clone()
                .oneshot(request.body(body).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            let json = if bytes.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&bytes).unwrap()
            };
            (status, json)
        }
    }

    #[tokio::test]
    async fn administrators_see_the_track_and_its_controller() {
        let f = fixture();
        let (status, json) = f
            .send(Some(&f.admin), Method::GET, "/api/diagnostics/track", None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["track"]["id"], "standard");
        assert_eq!(json["controller"]["kind"], "simulator");
        assert_eq!(json["io"], Value::Null);
        assert_eq!(json["power"], json!([true, true]));
        assert_eq!(json["can_switch"], false);
        assert!(json["clock_ms"].is_u64());
    }

    #[tokio::test]
    async fn only_administrators_test_the_wiring() {
        let f = fixture();
        for (token, expected) in [
            (None, StatusCode::UNAUTHORIZED),
            (Some(f.race_control.as_str()), StatusCode::FORBIDDEN),
        ] {
            let (status, _) = f
                .send(token, Method::GET, "/api/diagnostics/track", None)
                .await;
            assert_eq!(status, expected);
            let body = json!({"lane": 0, "on": false});
            let (status, _) = f
                .send(
                    token,
                    Method::POST,
                    "/api/diagnostics/track/power",
                    Some(body),
                )
                .await;
            assert_eq!(status, expected);
        }
    }

    #[tokio::test]
    async fn a_lane_without_relay_cannot_be_switched() {
        let f = fixture();
        let (status, json) = f
            .send(
                Some(&f.admin),
                Method::POST,
                "/api/diagnostics/track/power",
                Some(json!({"lane": 0, "on": false})),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(json["error"], "no_relay");
        let (status, json) = f
            .send(
                Some(&f.admin),
                Method::POST,
                "/api/diagnostics/track/power",
                Some(json!({"lane": 7, "on": false})),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(json["error"], "unknown_lane");
    }
}
