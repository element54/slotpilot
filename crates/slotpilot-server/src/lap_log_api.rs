//! The lap log over HTTP. `/api/settings/lap-log` holds what goes into it,
//! for administrators. `Api` in `ui/src/lib/api/client.ts` calls it (types
//! in `ui/src/lib/api/settings.ts`).

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_store::Role;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::openapi::NeedsLogin;

#[derive(Clone)]
pub struct LapLogState {
    pub auth: Auth,
    pub app: App,
}

pub fn router(state: LapLogState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<LapLogState> {
    OpenApiRouter::new().routes(routes!(settings, set_settings))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Runs `work` where it may block, for callers with at least `role`.
async fn with_app<T: Send + 'static>(
    state: &LapLogState,
    headers: &HeaderMap,
    role: Role,
    work: impl FnOnce(&App) -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    let LapLogState { auth, app } = state.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        auth.require_role(token.as_deref(), role)?;
        work(&app)
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

/// What goes into the lap log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct LapLogSettings {
    /// Whether laps driven while nothing is measured are counted: in setup,
    /// between runs or heats and after the end. They have no driver.
    count_free_driving: bool,
}

/// Read what goes into the lap log
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/settings/lap-log",
    tag = "settings",
    operation_id = "getLapLogSettings",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The settings", body = LapLogSettings),
        NeedsLogin,
    )
)]
async fn settings(
    State(state): State<LapLogState>,
    headers: HeaderMap,
) -> ApiResult<Json<LapLogSettings>> {
    with_app(&state, &headers, Role::Admin, |app| {
        let count_free_driving = app.free_driving_counts().map_err(internal)?;
        Ok(Json(LapLogSettings { count_free_driving }))
    })
    .await
}

/// Change what goes into the lap log
///
/// Applies to laps driven from now on; those in the log stay.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/settings/lap-log",
    tag = "settings",
    operation_id = "setLapLogSettings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = LapLogSettings,
    responses(
        (status = OK, description = "The settings as saved", body = LapLogSettings),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn set_settings(
    State(state): State<LapLogState>,
    headers: HeaderMap,
    body: Result<Json<LapLogSettings>, JsonRejection>,
) -> ApiResult<Json<LapLogSettings>> {
    let Json(body) = body?;
    with_app(&state, &headers, Role::Admin, move |app| {
        app.set_free_driving_counts(body.count_free_driving)
            .map_err(internal)?;
        Ok(Json(body))
    })
    .await
}
