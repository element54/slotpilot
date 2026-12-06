//! The JSON HTTP API for presets of race views under `/api/presets`.
//! Race control and administrators list, create, change and delete them;
//! `GET /api/presets/{slug}` is public, because a display opens a preset
//! by link or QR code without a login. `ui/src/lib/api.ts` mirrors it.

use std::sync::{Arc, Mutex};

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use slotpilot_store::{Database, Invalid, Preset, PresetInput, RecordError};

use crate::api::{ApiError, ApiResult, ErrorCode, same_origin_only, session_token};
use crate::auth::Auth;

#[derive(Clone)]
pub struct PresetState {
    pub auth: Auth,
    pub db: Arc<Mutex<Database>>,
}

pub fn router(state: PresetState) -> Router {
    Router::new()
        .route("/api/presets", get(presets).post(create))
        .route(
            "/api/presets/{slug}",
            get(preset).put(update).delete(delete),
        )
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// A preset, as the browsers see it. `settings` belong to the UI.
#[derive(Debug, Serialize)]
struct PresetDto {
    slug: String,
    name: String,
    settings: Map<String, Value>,
}

impl From<Preset> for PresetDto {
    fn from(preset: Preset) -> Self {
        PresetDto {
            slug: preset.slug,
            name: preset.name,
            settings: preset.settings,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PresetBody {
    name: String,
    settings: Map<String, Value>,
}

impl From<PresetBody> for PresetInput {
    fn from(body: PresetBody) -> Self {
        PresetInput {
            name: body.name,
            settings: body.settings,
        }
    }
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    eprintln!("error: {error}");
    ApiError::Code(ErrorCode::Internal)
}

fn record_error(error: RecordError) -> ApiError {
    match error {
        RecordError::NotFound => ApiError::Code(ErrorCode::UnknownPreset),
        RecordError::Invalid(Invalid::EmptyName) => ApiError::Code(ErrorCode::EmptyName),
        RecordError::Invalid(Invalid::NameTooLong) => ApiError::Code(ErrorCode::NameTooLong),
        RecordError::Invalid(_) => ApiError::Code(ErrorCode::BadRequest),
        error => internal(error),
    }
}

/// Runs `work` on the database where it may block, after checking the
/// login if `staff_only`: race control and administrators manage presets.
async fn with_db<T: Send + 'static>(
    state: &PresetState,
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

async fn presets(
    State(state): State<PresetState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<PresetDto>>> {
    with_db(&state, &headers, true, |db| {
        let presets = db.presets().map_err(internal)?;
        Ok(Json(presets.into_iter().map(PresetDto::from).collect()))
    })
    .await
}

/// One preset, for everyone: displays open presets without a login.
async fn preset(
    State(state): State<PresetState>,
    headers: HeaderMap,
    Path(slug): Path<String>,
) -> ApiResult<Json<PresetDto>> {
    with_db(&state, &headers, false, move |db| {
        let preset = db.preset(&slug).map_err(internal)?;
        let preset = preset.ok_or(ApiError::Code(ErrorCode::UnknownPreset))?;
        Ok(Json(preset.into()))
    })
    .await
}

async fn create(
    State(state): State<PresetState>,
    headers: HeaderMap,
    body: Result<Json<PresetBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<PresetDto>)> {
    let Json(body) = body?;
    with_db(&state, &headers, true, move |db| {
        let preset = db.create_preset(&body.into()).map_err(record_error)?;
        Ok((StatusCode::CREATED, Json(preset.into())))
    })
    .await
}

async fn update(
    State(state): State<PresetState>,
    headers: HeaderMap,
    Path(slug): Path<String>,
    body: Result<Json<PresetBody>, JsonRejection>,
) -> ApiResult<Json<PresetDto>> {
    let Json(body) = body?;
    with_db(&state, &headers, true, move |db| {
        let preset = db
            .update_preset(&slug, &body.into())
            .map_err(record_error)?;
        Ok(Json(preset.into()))
    })
    .await
}

async fn delete(
    State(state): State<PresetState>,
    headers: HeaderMap,
    Path(slug): Path<String>,
) -> ApiResult<StatusCode> {
    with_db(&state, &headers, true, move |db| {
        db.delete_preset(&slug).map_err(record_error)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::{Method, header};
    use serde_json::json;
    use tower::ServiceExt;

    use super::*;
    use crate::api::SESSION_COOKIE;

    struct Fixture {
        service: Router,
        token: String,
    }

    fn fixture() -> Fixture {
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let auth = Auth::shared(db.clone());
        let token = auth.setup("Anna", "anna-password").unwrap().token;
        Fixture {
            service: router(PresetState { auth, db }),
            token,
        }
    }

    impl Fixture {
        async fn call(
            &self,
            method: Method,
            path: &str,
            logged_in: bool,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::HOST, "track.local:8080")
                .header(header::CONTENT_TYPE, "application/json");
            if logged_in {
                request =
                    request.header(header::COOKIE, format!("{SESSION_COOKIE}={}", self.token));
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
            let value = if bytes.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&bytes).unwrap()
            };
            (status, value)
        }
    }

    fn tv() -> Value {
        json!({"name": "TV", "settings": {"design": "tv", "lanes": null, "sound": true}})
    }

    #[tokio::test]
    async fn presets_are_created_listed_changed_and_deleted() {
        let f = fixture();
        let (status, created) = f.call(Method::POST, "/api/presets", true, Some(tv())).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(
            created,
            json!({"slug": "tv", "name": "TV",
                   "settings": {"design": "tv", "lanes": null, "sound": true}})
        );

        let changed = json!({"name": "Big TV", "settings": {"design": "tower"}});
        let (status, updated) = f
            .call(Method::PUT, "/api/presets/tv", true, Some(changed))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(updated["slug"], "tv");
        assert_eq!(updated["settings"], json!({"design": "tower"}));

        let (_, list) = f.call(Method::GET, "/api/presets", true, None).await;
        assert_eq!(list.as_array().unwrap().len(), 1);

        let (status, _) = f.call(Method::DELETE, "/api/presets/tv", true, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, body) = f.call(Method::DELETE, "/api/presets/tv", true, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, json!({"error": "unknown_preset"}));
    }

    #[tokio::test]
    async fn displays_open_a_preset_without_a_login() {
        let f = fixture();
        f.call(Method::POST, "/api/presets", true, Some(tv())).await;
        let (status, preset) = f.call(Method::GET, "/api/presets/tv", false, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(preset["name"], "TV");
        let (status, body) = f.call(Method::GET, "/api/presets/nope", false, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, json!({"error": "unknown_preset"}));
    }

    #[tokio::test]
    async fn managing_presets_needs_a_login() {
        let f = fixture();
        for (method, path, body) in [
            (Method::GET, "/api/presets", None),
            (Method::POST, "/api/presets", Some(tv())),
            (Method::PUT, "/api/presets/tv", Some(tv())),
            (Method::DELETE, "/api/presets/tv", None),
        ] {
            let (status, body) = f.call(method.clone(), path, false, body).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
            assert_eq!(body, json!({"error": "unauthorized"}));
        }
    }

    #[tokio::test]
    async fn invalid_presets_are_refused_with_a_reason() {
        let f = fixture();
        let cases = [
            (json!({"name": " ", "settings": {}}), "empty_name"),
            (
                json!({"name": "x".repeat(61), "settings": {}}),
                "name_too_long",
            ),
            (json!({"name": "TV", "settings": [1, 2]}), "bad_request"),
            (json!({"name": "TV"}), "bad_request"),
            (
                json!({"name": "TV", "settings": {}, "extra": 1}),
                "bad_request",
            ),
            (
                json!({"name": "TV", "settings": {"x": "y".repeat(9000)}}),
                "bad_request",
            ),
        ];
        for (body, code) in cases {
            let (status, reply) = f
                .call(Method::POST, "/api/presets", true, Some(body.clone()))
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
            assert_eq!(reply, json!({"error": code}), "{body}");
        }
    }
}
