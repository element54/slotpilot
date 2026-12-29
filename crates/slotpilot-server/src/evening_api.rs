//! The HTTP API for race evenings under `/api/evenings`: everyone may read
//! the templates, the evenings with their overview (worked out from the
//! results of their runs whenever asked) and the exports; race control and
//! administrators keep templates, begin an evening in setup, skip and
//! repeat its sections, finish and delete it. The evening under way is
//! shown in the snapshot's `evening`. `Api` in `ui/src/lib/api/client.ts` calls
//! it (types in `ui/src/lib/api/evenings.ts`).

use std::time::SystemTime;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use slotpilot_store::{
    Database, Evening, EveningError, EveningFile, EveningId, EveningOverview, EveningTemplate,
    EveningTemplateId, EveningTemplateInput, evening_csv, utc_timestamp,
};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::evening::{EveningAction, StartError};
use crate::openapi::NeedsLogin;

#[derive(Clone)]
pub struct EveningState {
    pub auth: Auth,
    pub app: App,
}

pub fn router(state: EveningState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<EveningState> {
    OpenApiRouter::new()
        .routes(routes!(list, start))
        .routes(routes!(templates, create_template))
        .routes(routes!(update_template, delete_template))
        .routes(routes!(detail, delete))
        .routes(routes!(skip))
        .routes(routes!(repeat))
        .routes(routes!(finish))
        .routes(routes!(export_json))
        .routes(routes!(export_csv))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

fn evening_error(error: EveningError) -> ApiError {
    ApiError::Code(match error {
        EveningError::UnknownEvening => ErrorCode::UnknownEvening,
        EveningError::UnknownTemplate => ErrorCode::UnknownEveningTemplate,
        EveningError::UnknownSection => ErrorCode::UnknownSection,
        EveningError::EmptyName => ErrorCode::EmptyName,
        EveningError::NameTooLong => ErrorCode::NameTooLong,
        EveningError::InvalidSections => ErrorCode::InvalidEvening,
        EveningError::Finished => ErrorCode::EveningFinished,
        EveningError::AlreadyOpen => ErrorCode::EveningOpen,
        EveningError::RunUnderWay => ErrorCode::EveningRunUnderWay,
        EveningError::NotAllowed => ErrorCode::NotAllowed,
        EveningError::Db(error) => return internal(error),
    })
}

/// Runs `work` where it may block, after checking the login if
/// `staff_only` (race control and administrators).
async fn with_app<T: Send + 'static>(
    state: &EveningState,
    headers: &HeaderMap,
    staff_only: bool,
    work: impl FnOnce(&App) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let auth = state.auth.clone();
    let app = state.app.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        if staff_only {
            auth.require(token.as_deref())?;
        }
        work(&app)
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

/// Evening `id`, begun: of those planned the API does not tell yet.
fn find(db: &Database, id: i64) -> Result<Evening, ApiError> {
    db.evening(EveningId(id))
        .map_err(internal)?
        .filter(Evening::has_begun)
        .ok_or(ApiError::Code(ErrorCode::UnknownEvening))
}

/// An evening with its overview.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = EveningDetail)]
struct EveningDetailDto {
    evening: Evening,
    overview: EveningOverview,
}

/// List the evenings
///
/// Every evening, the open one first, then the newest first.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/evenings",
    tag = "evenings",
    operation_id = "listEvenings",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "Every evening", body = Vec<Evening>))
)]
async fn list(
    State(state): State<EveningState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<Evening>>> {
    with_app(&state, &headers, false, |app| {
        app.roster().db().evenings().map(Json).map_err(internal)
    })
    .await
}

/// What race control gives to begin an evening.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = EveningStart)]
struct StartBody {
    /// The template's id.
    template: i64,
    /// The evening's name; the template's if missing or empty.
    #[serde(default)]
    name: Option<String>,
}

/// Begin a race evening
///
/// From a template, whose sections the evening copies; its first section
/// is set up at once. Only in setup and while no other evening is open.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/evenings",
    tag = "evenings",
    operation_id = "startEvening",
    extensions(("x-stability" = json!("experimental"))),
    request_body = StartBody,
    responses(
        (status = CREATED, description = "The evening begun", body = Evening),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), a name too \
                                              long (`name_too_long`)"),
        (status = NOT_FOUND, description = "No such template (`unknown_evening_template`), or a \
                                            race profile of it is missing (`unknown_profile`)"),
        (status = CONFLICT, description = "Another evening is open (`evening_open`), or a run is \
                                           under way or offered for recovery (`not_in_setup`)"),
        NeedsLogin,
    )
)]
async fn start(
    State(state): State<EveningState>,
    headers: HeaderMap,
    body: Result<Json<StartBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<Evening>)> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        let evening = app
            .start_evening(EveningTemplateId(body.template), body.name)
            .map_err(|error| match error {
                StartError::NotInSetup => ApiError::Code(ErrorCode::NotInSetup),
                StartError::UnknownProfile => ApiError::Code(ErrorCode::UnknownProfile),
                StartError::Evening(error) => evening_error(error),
            })?;
        Ok((StatusCode::CREATED, Json(evening)))
    })
    .await
}

/// List the evening templates
///
/// By name.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/evenings/templates",
    tag = "evenings",
    operation_id = "listEveningTemplates",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "Every template", body = Vec<EveningTemplate>))
)]
async fn templates(
    State(state): State<EveningState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<EveningTemplate>>> {
    with_app(&state, &headers, false, |app| {
        app.roster()
            .db()
            .evening_templates()
            .map(Json)
            .map_err(internal)
    })
    .await
}

/// Save an evening template
///
/// A name and the sections in order, each practice, qualifying or race
/// under a race profile.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/evenings/templates",
    tag = "evenings",
    operation_id = "createEveningTemplate",
    extensions(("x-stability" = json!("experimental"))),
    request_body = EveningTemplateInput,
    responses(
        (status = CREATED, description = "The template", body = EveningTemplate),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an empty \
                                              name (`empty_name`), one too long \
                                              (`name_too_long`), no sections, more than 40 or \
                                              one without a race profile (`invalid_evening`)"),
        NeedsLogin,
    )
)]
async fn create_template(
    State(state): State<EveningState>,
    headers: HeaderMap,
    body: Result<Json<EveningTemplateInput>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<EveningTemplate>)> {
    let Json(input) = body?;
    with_app(&state, &headers, true, move |app| {
        let template = app
            .roster()
            .db()
            .create_evening_template(&input)
            .map_err(evening_error)?;
        Ok((StatusCode::CREATED, Json(template)))
    })
    .await
}

/// Change an evening template
///
/// Evenings begun from it stay as they are.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/evenings/templates/{id}",
    tag = "evenings",
    operation_id = "updateEveningTemplate",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The template's id")),
    request_body = EveningTemplateInput,
    responses(
        (status = OK, description = "The template as changed", body = EveningTemplate),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an empty \
                                              name (`empty_name`), one too long \
                                              (`name_too_long`), no sections, more than 40 or \
                                              one without a race profile (`invalid_evening`)"),
        (status = NOT_FOUND, description = "No such template (`unknown_evening_template`)"),
        NeedsLogin,
    )
)]
async fn update_template(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<EveningTemplateInput>, JsonRejection>,
) -> ApiResult<Json<EveningTemplate>> {
    let Json(input) = body?;
    with_app(&state, &headers, true, move |app| {
        app.roster()
            .db()
            .update_evening_template(EveningTemplateId(id), &input)
            .map(Json)
            .map_err(evening_error)
    })
    .await
}

/// Delete an evening template
///
/// Evenings begun from it stay.
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/evenings/templates/{id}",
    tag = "evenings",
    operation_id = "deleteEveningTemplate",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The template's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No such template (`unknown_evening_template`)"),
        NeedsLogin,
    )
)]
async fn delete_template(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    with_app(&state, &headers, true, move |app| {
        app.roster()
            .db()
            .delete_evening_template(EveningTemplateId(id))
            .map_err(evening_error)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Read an evening with its overview
///
/// The overview is worked out from the results of its sections as they
/// are now: one row per driver or team with the place in the final race
/// and what they got in each section, the pole and the fastest lap of the
/// evening.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/evenings/{id}",
    tag = "evenings",
    operation_id = "getEvening",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The evening's id")),
    responses(
        (status = OK, description = "The evening", body = EveningDetailDto),
        (status = NOT_FOUND, description = "No such evening (`unknown_evening`)"),
    )
)]
async fn detail(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<EveningDetailDto>> {
    with_app(&state, &headers, false, move |app| {
        let db = app.roster().db();
        let evening = find(&db, id)?;
        let overview = db.evening_overview(&evening).map_err(internal)?;
        Ok(Json(EveningDetailDto { evening, overview }))
    })
    .await
}

/// Delete an evening
///
/// The results of its runs stay. Not the open evening while a run of it
/// is under way.
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/evenings/{id}",
    tag = "evenings",
    operation_id = "deleteEvening",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The evening's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No such evening (`unknown_evening`)"),
        (status = CONFLICT, description = "A run of the evening is under way \
                                           (`evening_run_under_way`)"),
        NeedsLogin,
    )
)]
async fn delete(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    with_app(&state, &headers, true, move |app| {
        app.delete_evening(id).map_err(evening_error)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Which section of an evening.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = EveningSectionChoice)]
struct SectionBody {
    /// The section's index, counting from 0.
    section: usize,
}

/// Skip a section of the open evening
///
/// A section still to drive, or the one being repeated, which then keeps
/// its result; not the one whose run is under way.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/evenings/{id}/skip",
    tag = "evenings",
    operation_id = "skipEveningSection",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The evening's id")),
    request_body = SectionBody,
    responses(
        (status = OK, description = "The evening as it stands now", body = Evening),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such evening (`unknown_evening`) or section \
                                            (`unknown_section`)"),
        (status = CONFLICT, description = "The evening is finished (`evening_finished`), the \
                                           section's run is under way \
                                           (`evening_run_under_way`), or it is done or skipped \
                                           (`not_allowed`)"),
        NeedsLogin,
    )
)]
async fn skip(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<SectionBody>, JsonRejection>,
) -> ApiResult<Json<Evening>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        app.change_evening(id, EveningAction::Skip(body.section))
            .map(Json)
            .map_err(evening_error)
    })
    .await
}

/// Repeat a section of the open evening
///
/// A section done or skipped becomes the next to drive; the result of a
/// section done counts until the new one replaces it. Not while a run of
/// the evening is under way.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/evenings/{id}/repeat",
    tag = "evenings",
    operation_id = "repeatEveningSection",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The evening's id")),
    request_body = SectionBody,
    responses(
        (status = OK, description = "The evening as it stands now", body = Evening),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such evening (`unknown_evening`) or section \
                                            (`unknown_section`)"),
        (status = CONFLICT, description = "The evening is finished (`evening_finished`), a run \
                                           of it is under way (`evening_run_under_way`), or the \
                                           section is still to drive (`not_allowed`)"),
        NeedsLogin,
    )
)]
async fn repeat(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<SectionBody>, JsonRejection>,
) -> ApiResult<Json<Evening>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        app.change_evening(id, EveningAction::Repeat(body.section))
            .map(Json)
            .map_err(evening_error)
    })
    .await
}

/// Finish the open evening
///
/// Also with sections left, which the overview shows as missing; its last
/// race driven is then the final. Not while a run of it is under way.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/evenings/{id}/finish",
    tag = "evenings",
    operation_id = "finishEvening",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The evening's id")),
    responses(
        (status = OK, description = "The evening finished", body = Evening),
        (status = NOT_FOUND, description = "No such evening (`unknown_evening`)"),
        (status = CONFLICT, description = "The evening is finished already \
                                           (`evening_finished`), or a run of it is under way \
                                           (`evening_run_under_way`)"),
        NeedsLogin,
    )
)]
async fn finish(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<Evening>> {
    with_app(&state, &headers, true, move |app| {
        app.change_evening(id, EveningAction::Finish)
            .map(Json)
            .map_err(evening_error)
    })
    .await
}

/// A file to download, named after the evening.
fn download(id: i64, suffix: &str, content_type: &'static str, body: String) -> Response {
    let disposition = format!("attachment; filename=\"slotpilot-evening-{id}{suffix}\"");
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

/// Download an evening's overview as JSON
///
/// The sections and the overview as a `slotpilot.evening` file
/// (`schemas/slotpilot.evening.v1.schema.json`).
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/evenings/{id}/export.json",
    tag = "evenings",
    operation_id = "exportEveningJson",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The evening's id")),
    responses(
        (status = OK, description = "The file, to download", content_type = "application/json",
         body = String,
         headers(("Content-Disposition" = String, description = "The file name"))),
        (status = NOT_FOUND, description = "No such evening (`unknown_evening`)"),
    )
)]
async fn export_json(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    with_app(&state, &headers, false, move |app| {
        let db = app.roster().db();
        let evening = find(&db, id)?;
        let overview = db.evening_overview(&evening).map_err(internal)?;
        let file = EveningFile::new(&evening, &overview, utc_timestamp(SystemTime::now()));
        Ok(download(id, ".json", "application/json", file.to_json()))
    })
    .await
}

/// Download an evening's overview as CSV
///
/// One row per driver or team: the place in the final race, pole, best
/// lap, fastest lap, then a column per section driven.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/evenings/{id}/export.csv",
    tag = "evenings",
    operation_id = "exportEveningCsv",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The evening's id")),
    responses(
        (status = OK, description = "The file, to download", content_type = "text/csv",
         body = String,
         headers(("Content-Disposition" = String, description = "The file name"))),
        (status = NOT_FOUND, description = "No such evening (`unknown_evening`)"),
    )
)]
async fn export_csv(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    with_app(&state, &headers, false, move |app| {
        let db = app.roster().db();
        let evening = find(&db, id)?;
        let overview = db.evening_overview(&evening).map_err(internal)?;
        Ok(download(
            id,
            ".csv",
            "text/csv; charset=utf-8",
            evening_csv(&overview),
        ))
    })
    .await
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::http::Method;
    use serde_json::{Value, json};
    use tempfile::TempDir;

    use super::*;
    use crate::app::tests::app;
    use crate::openapi::assert_matches;
    use crate::test_support;

    struct Fixture {
        app: App,
        service: Router,
        token: String,
        _folder: TempDir,
    }

    fn fixture() -> Fixture {
        let (app, _events, folder) = app();
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let token = auth.setup("Anna", "anna-password").unwrap().token;
        let (service, _) = router(EveningState {
            auth,
            app: app.clone(),
        })
        .split_for_parts();
        Fixture {
            app,
            service,
            token,
            _folder: folder,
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
            let request =
                test_support::request(method, path, logged_in.then_some(self.token.as_str()))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                    .unwrap();
            let reply = test_support::send(&self.service, request).await;
            let json = serde_json::from_slice(&reply.bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&reply.bytes).into()));
            (reply.status, json)
        }
    }

    fn schema(name: &str) -> Value {
        json!({"$ref": format!("#/components/schemas/{name}")})
    }

    #[tokio::test]
    async fn an_evening_only_planned_is_not_told_of() {
        let f = fixture();
        let input = slotpilot_store::EveningInput {
            name: "Next week".to_owned(),
            ..Default::default()
        };
        let id = {
            let db = f.app.roster().db();
            db.plan_evenings(None, &[input]).unwrap()[0]
        };
        let (_, list) = f.call(Method::GET, "/api/evenings", false, None).await;
        assert_eq!(list, json!([]));
        let path = format!("/api/evenings/{}", id.0);
        for (method, path) in [
            (Method::GET, path.clone()),
            (Method::GET, format!("{path}/export.json")),
            (Method::POST, format!("{path}/finish")),
            (Method::DELETE, path.clone()),
        ] {
            let (status, error) = f.call(method, &path, true, None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
            assert_eq!(test_support::code_of(&error), "unknown_evening");
        }
        let db = f.app.roster().db();
        assert!(db.evening(id).unwrap().is_some());
    }

    #[tokio::test]
    async fn evenings_are_kept_begun_driven_and_read() {
        let f = fixture();
        let input = json!({
            "name": "Club night",
            "sections": [
                {"kind": "qualifying", "race_profile": "laps-10"},
                {"kind": "race", "race_profile": "laps-50"}
            ]
        });
        let (status, _) = f
            .call(
                Method::POST,
                "/api/evenings/templates",
                false,
                Some(input.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, template) = f
            .call(Method::POST, "/api/evenings/templates", true, Some(input))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_matches(schema("EveningTemplate"), &template);
        let (status, list) = f
            .call(Method::GET, "/api/evenings/templates", false, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(list.as_array().unwrap().len(), 1);
        let (status, error) = f
            .call(
                Method::POST,
                "/api/evenings/templates",
                true,
                Some(json!({"name": "Empty", "sections": []})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(test_support::code_of(&error), "invalid_evening");
        let missing = json!({"name": "x", "sections": [{"kind": "race", "race_profile": "gone"}]});
        let (_, gone) = f
            .call(Method::POST, "/api/evenings/templates", true, Some(missing))
            .await;
        let (status, error) = f
            .call(
                Method::POST,
                "/api/evenings",
                true,
                Some(json!({"template": gone["id"]})),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(test_support::code_of(&error), "unknown_profile");

        let (status, evening) = f
            .call(
                Method::POST,
                "/api/evenings",
                true,
                Some(json!({"template": template["id"], "name": "Friday"})),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_matches(schema("Evening"), &evening);
        assert_eq!(evening["name"], "Friday");
        let id = evening["id"].as_i64().unwrap();
        let (status, error) = f
            .call(
                Method::POST,
                "/api/evenings",
                true,
                Some(json!({"template": template["id"]})),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&error), "evening_open");

        let (status, skipped) = f
            .call(
                Method::POST,
                &format!("/api/evenings/{id}/skip"),
                true,
                Some(json!({"section": 0})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(skipped["current"], 1);
        let (status, error) = f
            .call(
                Method::POST,
                &format!("/api/evenings/{id}/skip"),
                true,
                Some(json!({"section": 9})),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(test_support::code_of(&error), "unknown_section");

        let (status, detail) = f
            .call(Method::GET, &format!("/api/evenings/{id}"), false, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_matches(schema("EveningDetail"), &detail);
        assert_eq!(detail["overview"]["sections"][0]["status"], "skipped");

        let (status, finished) = f
            .call(
                Method::POST,
                &format!("/api/evenings/{id}/finish"),
                true,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert!(finished["finished_at"].is_string());
        let (status, error) = f
            .call(
                Method::POST,
                &format!("/api/evenings/{id}/finish"),
                true,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&error), "evening_finished");

        let (status, csv) = f
            .call(
                Method::GET,
                &format!("/api/evenings/{id}/export.csv"),
                false,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert!(csv.as_str().unwrap().starts_with("place,name"));
        let (status, file) = f
            .call(
                Method::GET,
                &format!("/api/evenings/{id}/export.json"),
                false,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(file["format"], "slotpilot.evening");
        let (status, list) = f.call(Method::GET, "/api/evenings", false, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_matches(json!({"type": "array", "items": schema("Evening")}), &list);

        let (status, _) = f
            .call(Method::DELETE, &format!("/api/evenings/{id}"), true, None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, error) = f
            .call(Method::GET, &format!("/api/evenings/{id}"), false, None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(test_support::code_of(&error), "unknown_evening");
        let template_id = template["id"].as_i64().unwrap();
        let (status, _) = f
            .call(
                Method::DELETE,
                &format!("/api/evenings/templates/{template_id}"),
                true,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
}
