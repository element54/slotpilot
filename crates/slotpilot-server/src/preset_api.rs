//! The JSON HTTP API for presets of race views under `/api/presets`.
//! Race control and administrators list, create, change and delete them;
//! `GET /api/presets/{slug}` is public, because a display opens a preset
//! by link or QR code without a login. `ui/src/lib/api.ts` mirrors it.

use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use slotpilot_store::{Database, Invalid, Preset, PresetInput, RecordError};

use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, same_origin_only, session_token};
use crate::auth::Auth;
use crate::openapi::NeedsLogin;

#[derive(Clone)]
pub struct PresetState {
    pub auth: Auth,
    pub db: Arc<Mutex<Database>>,
}

pub fn router(state: PresetState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<PresetState> {
    OpenApiRouter::new()
        .routes(routes!(presets, create))
        .routes(routes!(preset, update, delete))
}

/// A JSON object with any members, as a preset's settings are, described
/// as `description` (`schema_with` drops the field's doc comment).
fn any_object(description: &str) -> utoipa::openapi::Object {
    utoipa::openapi::ObjectBuilder::new()
        .schema_type(utoipa::openapi::Type::Object)
        .additional_properties(Some(
            utoipa::openapi::schema::AdditionalProperties::FreeForm(true),
        ))
        .description(Some(description))
        .build()
}

fn preset_settings() -> utoipa::openapi::Object {
    any_object(
        "What the view shows (lanes, design, theme, language, sound, …), as the browser UI \
         keeps it; the service stores it as it is.",
    )
}

fn preset_input_settings() -> utoipa::openapi::Object {
    any_object("What the view shows, as the browser UI keeps it; at most 8 KiB as JSON.")
}

/// A preset of a race view, as the browsers see it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Preset)]
struct PresetDto {
    /// Made from the first name; stays when the preset is renamed, so
    /// links and QR codes keep working.
    slug: String,
    name: String,
    /// What the view shows (lanes, design, theme, language, sound, …), as
    /// the browser UI keeps it; the service stores it as it is.
    #[schema(schema_with = preset_settings)]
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

/// A preset to create, or a preset's new name and settings.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = PresetInput)]
struct PresetBody {
    /// Not empty, at most 60 characters.
    name: String,
    /// What the view shows, as the browser UI keeps it; at most 8 KiB as
    /// JSON.
    #[schema(schema_with = preset_input_settings)]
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
    tracing::error!("{error}");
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

/// List presets
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/presets",
    tag = "presets",
    operation_id = "listPresets",
    extensions(("x-stability" = json!("stable"))),
    responses((status = OK, description = "Every preset", body = Vec<PresetDto>), NeedsLogin)
)]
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

/// Read a preset
///
/// For everyone: displays open presets by link or QR code without a login.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/presets/{slug}",
    tag = "presets",
    operation_id = "getPreset",
    extensions(("x-stability" = json!("stable"))),
    params(("slug" = String, Path, description = "The preset's slug")),
    responses(
        (status = OK, description = "The preset", body = PresetDto),
        (status = NOT_FOUND, description = "No such preset (`unknown_preset`)"),
    )
)]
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

/// Create a preset
///
/// Its slug is made from its name.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/presets",
    tag = "presets",
    operation_id = "createPreset",
    extensions(("x-stability" = json!("stable"))),
    request_body = PresetBody,
    responses(
        (status = CREATED, description = "The new preset", body = PresetDto),
        (status = BAD_REQUEST, description = "Not the expected JSON or settings too large \
                                              (`bad_request`), an empty name (`empty_name`) or \
                                              a name too long (`name_too_long`)"),
        NeedsLogin,
    )
)]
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

/// Change a preset
///
/// Its slug stays.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/presets/{slug}",
    tag = "presets",
    operation_id = "updatePreset",
    extensions(("x-stability" = json!("stable"))),
    params(("slug" = String, Path, description = "The preset's slug")),
    request_body = PresetBody,
    responses(
        (status = OK, description = "The preset as changed", body = PresetDto),
        (status = BAD_REQUEST, description = "Not the expected JSON or settings too large \
                                              (`bad_request`), an empty name (`empty_name`) or \
                                              a name too long (`name_too_long`)"),
        (status = NOT_FOUND, description = "No such preset (`unknown_preset`)"),
        NeedsLogin,
    )
)]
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

/// Delete a preset
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/presets/{slug}",
    tag = "presets",
    operation_id = "deletePreset",
    extensions(("x-stability" = json!("stable"))),
    params(("slug" = String, Path, description = "The preset's slug")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No such preset (`unknown_preset`)"),
        NeedsLogin,
    )
)]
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
    use axum::Router;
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
            service: router(PresetState { auth, db }).split_for_parts().0,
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
    async fn answers_match_the_specification() {
        use crate::openapi::assert_matches;
        let f = fixture();
        assert_matches(json!({"$ref": "#/components/schemas/PresetInput"}), &tv());
        let (_, created) = f.call(Method::POST, "/api/presets", true, Some(tv())).await;
        assert_matches(json!({"$ref": "#/components/schemas/Preset"}), &created);
        let (_, list) = f.call(Method::GET, "/api/presets", true, None).await;
        assert_matches(
            json!({"type": "array", "items": {"$ref": "#/components/schemas/Preset"}}),
            &list,
        );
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
