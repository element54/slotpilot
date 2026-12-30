//! The HTTP API for race series under `/api/series`: everyone may read the
//! series, their tables (worked out from the results assigned whenever
//! asked) and their exports; race control and administrators create,
//! change, close and delete series, keep who drives in them and what,
//! plan rounds, assign results to them,
//! keep points schemes as templates, import results of another
//! installation into a series and make the package that takes a series to
//! another one. What changes the series of the race evening
//! under way shows in the snapshot. `Api` in `ui/src/lib/api/client.ts`
//! calls it (types in
//! `ui/src/lib/api/series.ts`).

use std::collections::HashMap;
use std::io::{Seek, SeekFrom};
use std::sync::OnceLock;
use std::time::SystemTime;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use slotpilot_store::record::SHORT_NAME_CHARS;
use slotpilot_store::series_package::PackageError;
use slotpilot_store::{
    BUILTIN_SCHEMES, BirthDate, Database, Driver, DriverInput, DriverName, ForeignDriver,
    ImportMap, PointsScheme, RaceResult, ResultDriver, ResultId, ResultKind, ResultProfile, Role,
    RoundId, RoundInput, RoundSlot, SchemeId, SchemeTemplate, Series, SeriesError, SeriesFile,
    SeriesId, SeriesInput, SeriesTable, TemplateSection, fits, foreign_drivers,
    foreign_result_fits, localize, run_name_slug, same_name, series_csv, show_needed_years,
    utc_timestamp,
};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{
    ApiError, ApiResult, ErrorCode, credential, large_bodies, login_check, same_origin_only,
};
use crate::app::App;
use crate::auth::Auth;
use crate::backup_api::zip_response;
use crate::bytes::{hex, random_bytes};
use crate::evening_api::{check_entrants, plan_error};
use crate::openapi::{NeedsLogin, ResultFormat};
use crate::protocol::{EntrantInput, PodiumSeriesDto, PodiumSeriesRowDto};

/// The largest result file taken for an import.
pub const MAX_IMPORT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone)]
pub struct SeriesState {
    pub auth: Auth,
    pub app: App,
}

pub fn router(state: SeriesState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .layer(login_check(state.auth.clone()))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<SeriesState> {
    OpenApiRouter::new()
        .routes(routes!(list, create))
        .routes(routes!(schemes, create_scheme))
        .routes(routes!(update_scheme, delete_scheme))
        .routes(routes!(detail, update, delete))
        .routes(routes!(close))
        .routes(routes!(set_entrants))
        .routes(routes!(set_plan))
        .routes(routes!(add_round))
        .routes(routes!(update_round, delete_round))
        .routes(routes!(assign))
        .routes(routes!(unassign))
        .routes(routes!(export_json))
        .routes(routes!(export_csv))
        .routes(routes!(package))
        .routes(large_bodies(
            routes!(import_preview),
            Role::RaceControl,
            MAX_IMPORT_BYTES,
        ))
        .routes(large_bodies(
            routes!(import),
            Role::RaceControl,
            MAX_IMPORT_BYTES,
        ))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

pub(crate) fn series_error(error: SeriesError) -> ApiError {
    ApiError::Code(match error {
        SeriesError::UnknownSeries => ErrorCode::UnknownSeries,
        SeriesError::UnknownRound => ErrorCode::UnknownRound,
        SeriesError::UnknownScheme => ErrorCode::UnknownScheme,
        SeriesError::UnknownResult => ErrorCode::UnknownResult,
        SeriesError::EmptyName => ErrorCode::EmptyName,
        SeriesError::NameTooLong => ErrorCode::NameTooLong,
        SeriesError::InvalidScheme => ErrorCode::InvalidScheme,
        SeriesError::InvalidDropResults | SeriesError::InvalidDate => ErrorCode::InvalidSeries,
        SeriesError::Closed => ErrorCode::SeriesClosed,
        SeriesError::NotCountable => ErrorCode::NotCountable,
        SeriesError::WrongEntrants => ErrorCode::WrongEntrants,
        SeriesError::Db(error) => return internal(error),
    })
}

/// Runs `work` where it may block, after checking the login if
/// `staff_only` (race control and administrators); a change is shown to
/// every browser (the winner screen's table, the evening under way).
async fn with_app<T: Send + 'static>(
    state: &SeriesState,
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
        let result = work(&app)?;
        if staff_only {
            app.evening_changed();
        }
        Ok(result)
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

/// A result assigned to a round, as the series page shows it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SeriesResult)]
struct SeriesResultDto {
    id: i64,
    /// The name race control gave its run, if any.
    #[schema(required = true)]
    name: Option<String>,
    kind: ResultKind,
    /// When the run began, in UTC.
    started_at: String,
    track: ResultProfile,
    /// Imported from another installation.
    imported: bool,
}

/// A series with its table.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SeriesDetail)]
struct SeriesDetailDto {
    series: Series,
    table: SeriesTable,
    /// The results assigned to its rounds.
    results: Vec<SeriesResultDto>,
}

fn find(db: &Database, id: i64) -> Result<Series, ApiError> {
    db.series(SeriesId(id))
        .map_err(internal)?
        .ok_or(ApiError::Code(ErrorCode::UnknownSeries))
}

fn detail_of(db: &Database, series: Series) -> Result<SeriesDetailDto, ApiError> {
    let mut results = Vec::new();
    let mut documents = HashMap::new();
    for id in db.series_result_ids(&series) {
        if let Some(saved) = db.result(ResultId(id)).map_err(internal)? {
            results.push(SeriesResultDto {
                id,
                name: saved.name.clone(),
                kind: saved.result.kind,
                started_at: saved.result.started_at.clone(),
                track: saved.result.track.clone().into(),
                imported: saved.imported,
            });
            documents.insert(id, saved.result);
        }
    }
    let table = slotpilot_store::series_table(&series, &documents);
    Ok(SeriesDetailDto {
        series,
        table,
        results,
    })
}

/// List the series
///
/// Every series with its rounds, open ones first.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/series",
    tag = "series",
    operation_id = "listSeries",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "Every series", body = Vec<Series>))
)]
async fn list(
    State(state): State<SeriesState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<Series>>> {
    with_app(&state, &headers, false, |app| {
        app.roster().db().series_list().map(Json).map_err(internal)
    })
    .await
}

/// Create a series
///
/// The points scheme is the series' own from now on.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/series",
    tag = "series",
    operation_id = "createSeries",
    extensions(("x-stability" = json!("experimental"))),
    request_body = SeriesInput,
    responses(
        (status = CREATED, description = "The new series", body = Series),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an empty \
                                              name (`empty_name`), one too long \
                                              (`name_too_long`), a points scheme of too many \
                                              places or points (`invalid_scheme`), or too many \
                                              dropped results (`invalid_series`)"),
        NeedsLogin,
    )
)]
async fn create(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    body: Result<Json<SeriesInput>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<Series>)> {
    let Json(input) = body?;
    with_app(&state, &headers, true, move |app| {
        let series = app
            .roster()
            .db()
            .create_series(&input)
            .map_err(series_error)?;
        Ok((StatusCode::CREATED, Json(series)))
    })
    .await
}

/// Read a series with its table
///
/// The table is worked out from the results assigned as they are now.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/series/{id}",
    tag = "series",
    operation_id = "getSeries",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    responses(
        (status = OK, description = "The series", body = SeriesDetailDto),
        (status = NOT_FOUND, description = "No such series (`unknown_series`)"),
    )
)]
async fn detail(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<SeriesDetailDto>> {
    with_app(&state, &headers, false, move |app| {
        let db = app.roster().db();
        let series = find(&db, id)?;
        detail_of(&db, series).map(Json)
    })
    .await
}

/// Change a series
///
/// Name, kind, points scheme, dropped results and tie-break; the table
/// follows at once.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/series/{id}",
    tag = "series",
    operation_id = "updateSeries",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    request_body = SeriesInput,
    responses(
        (status = OK, description = "The series as changed", body = Series),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an empty \
                                              name (`empty_name`), one too long \
                                              (`name_too_long`), a points scheme of too many \
                                              places or points (`invalid_scheme`), or too many \
                                              dropped results (`invalid_series`)"),
        (status = NOT_FOUND, description = "No such series (`unknown_series`)"),
        (status = CONFLICT, description = "The series is closed (`series_closed`), or somebody in \
                                           its field, or in that of a planned evening of it, \
                                           could not count in one of that kind \
                                           (`wrong_entrants`)"),
        NeedsLogin,
    )
)]
async fn update(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<SeriesInput>, JsonRejection>,
) -> ApiResult<Json<Series>> {
    let Json(input) = body?;
    with_app(&state, &headers, true, move |app| {
        let db = app.roster().db();
        db.update_series(SeriesId(id), &input)
            .map(Json)
            .map_err(series_error)
    })
    .await
}

/// Delete a series
///
/// With its rounds; the results stay.
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/series/{id}",
    tag = "series",
    operation_id = "deleteSeries",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No such series (`unknown_series`)"),
        NeedsLogin,
    )
)]
async fn delete(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    with_app(&state, &headers, true, move |app| {
        app.roster()
            .db()
            .delete_series(SeriesId(id))
            .map_err(series_error)?;
        app.forget_unused_tracks();
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = SeriesClosedBody)]
struct ClosedBody {
    /// Closed: read only, offered nowhere to assign results.
    closed: bool,
}

/// Close or open a series
///
/// A closed series is read only and is offered nowhere to assign results;
/// it may be opened again.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/series/{id}/closed",
    tag = "series",
    operation_id = "closeSeries",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    request_body = ClosedBody,
    responses(
        (status = OK, description = "The series", body = Series),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such series (`unknown_series`)"),
        NeedsLogin,
    )
)]
async fn close(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<ClosedBody>, JsonRejection>,
) -> ApiResult<Json<Series>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        let series = app
            .roster()
            .db()
            .set_series_closed(SeriesId(id), body.closed)
            .map_err(series_error)?;
        Ok(Json(series))
    })
    .await
}

/// Who drives in a series.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = SeriesEntrants)]
struct EntrantsBody {
    entrants: Vec<EntrantInput>,
}

/// Set the regular drivers of a series
///
/// With their cars, or the saved teams of a series of teams. Its evenings
/// not begun have them too, unless they have their own.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/series/{id}/entrants",
    tag = "series",
    operation_id = "setSeriesEntrants",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    request_body = EntrantsBody,
    responses(
        (status = OK, description = "The series as changed", body = Series),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or a \
                                              driver or a team twice (`driver_twice`)"),
        (status = NOT_FOUND, description = "No such series (`unknown_series`), driver \
                                            (`unknown_driver`), car (`unknown_car`) or team \
                                            (`unknown_team`)"),
        (status = CONFLICT, description = "The series is closed (`series_closed`); or a team in \
                                           a series of drivers, or one not saved or a single \
                                           driver in a series of teams (`wrong_entrants`)"),
        NeedsLogin,
    )
)]
async fn set_entrants(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<EntrantsBody>, JsonRejection>,
) -> ApiResult<Json<Series>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        check_entrants(app, &body.entrants)?;
        let db = app.roster().db();
        db.set_series_entrants(SeriesId(id), &body.entrants)
            .map_err(plan_error)?;
        Ok(Json(find(&db, id)?))
    })
    .await
}

/// What every evening of a series drives.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = SeriesPlan)]
struct PlanBody {
    /// At most 40 sections; empty: no plan.
    plan: Vec<TemplateSection>,
}

/// Set the plan of a series
///
/// The sections of a template, for example, as a copy: a template changed
/// later changes no series. Its evenings not begun have it too, unless they
/// have their own.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/series/{id}/plan",
    tag = "series",
    operation_id = "setSeriesPlan",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    request_body = PlanBody,
    responses(
        (status = OK, description = "The series as changed", body = Series),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or more \
                                              than 40 sections or one without a race profile \
                                              (`invalid_evening`)"),
        (status = NOT_FOUND, description = "No such series (`unknown_series`)"),
        (status = CONFLICT, description = "The series is closed (`series_closed`)"),
        NeedsLogin,
    )
)]
async fn set_plan(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<PlanBody>, JsonRejection>,
) -> ApiResult<Json<Series>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        let db = app.roster().db();
        db.set_series_plan(SeriesId(id), &body.plan)
            .map_err(plan_error)?;
        Ok(Json(find(&db, id)?))
    })
    .await
}

/// Plan a round
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/series/{id}/rounds",
    tag = "series",
    operation_id = "addSeriesRound",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    request_body = RoundInput,
    responses(
        (status = CREATED, description = "The series with the round", body = Series),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), a name \
                                              too long (`name_too_long`), or a date that is \
                                              not `YYYY-MM-DD` (`invalid_series`)"),
        (status = NOT_FOUND, description = "No such series (`unknown_series`)"),
        (status = CONFLICT, description = "The series is closed (`series_closed`)"),
        NeedsLogin,
    )
)]
async fn add_round(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<RoundInput>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<Series>)> {
    let Json(input) = body?;
    with_app(&state, &headers, true, move |app| {
        let db = app.roster().db();
        db.add_round(SeriesId(id), &input).map_err(series_error)?;
        Ok((StatusCode::CREATED, Json(find(&db, id)?)))
    })
    .await
}

/// The error for a round that is not of series `series`.
fn check_round(db: &Database, series: i64, round: i64) -> Result<(), ApiError> {
    if find(db, series)?.rounds.iter().any(|r| r.id == round) {
        Ok(())
    } else {
        Err(ApiError::Code(ErrorCode::UnknownRound))
    }
}

/// Change a round
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/series/{id}/rounds/{round}",
    tag = "series",
    operation_id = "updateSeriesRound",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = i64, Path, description = "The series' id"),
        ("round" = i64, Path, description = "The round's id"),
    ),
    request_body = RoundInput,
    responses(
        (status = OK, description = "The series as changed", body = Series),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), a name \
                                              too long (`name_too_long`), or a date that is \
                                              not `YYYY-MM-DD` (`invalid_series`)"),
        (status = NOT_FOUND, description = "No such series (`unknown_series`) or round \
                                            (`unknown_round`)"),
        (status = CONFLICT, description = "The series is closed (`series_closed`)"),
        NeedsLogin,
    )
)]
async fn update_round(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path((id, round)): Path<(i64, i64)>,
    body: Result<Json<RoundInput>, JsonRejection>,
) -> ApiResult<Json<Series>> {
    let Json(input) = body?;
    with_app(&state, &headers, true, move |app| {
        let db = app.roster().db();
        check_round(&db, id, round)?;
        db.update_round(RoundId(round), &input)
            .map_err(series_error)?;
        Ok(Json(find(&db, id)?))
    })
    .await
}

/// Delete a round
///
/// Its results stay saved.
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/series/{id}/rounds/{round}",
    tag = "series",
    operation_id = "deleteSeriesRound",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = i64, Path, description = "The series' id"),
        ("round" = i64, Path, description = "The round's id"),
    ),
    responses(
        (status = OK, description = "The series without the round", body = Series),
        (status = NOT_FOUND, description = "No such series (`unknown_series`) or round \
                                            (`unknown_round`)"),
        (status = CONFLICT, description = "The series is closed (`series_closed`)"),
        NeedsLogin,
    )
)]
async fn delete_round(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path((id, round)): Path<(i64, i64)>,
) -> ApiResult<Json<Series>> {
    with_app(&state, &headers, true, move |app| {
        let series = {
            let db = app.roster().db();
            check_round(&db, id, round)?;
            db.delete_round(RoundId(round)).map_err(series_error)?;
            find(&db, id)?
        };
        app.forget_unused_tracks();
        Ok(Json(series))
    })
    .await
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = SeriesAssignBody)]
struct AssignBody {
    /// The saved result's id.
    result: i64,
    /// The round's id; missing or `null`: the first round without a race,
    /// neither cancelled nor under way, else a new one.
    #[serde(default)]
    round: Option<i64>,
}

/// Assign a result to a round
///
/// A race, or the overall result of a race in heats, becomes the round's
/// race result (replacing one it had), a qualifying its qualifying (for
/// the pole). A result assigned to another round of the series moves. A
/// driver series takes only runs without teams, a team series only runs
/// of saved teams.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/series/{id}/assign",
    tag = "series",
    operation_id = "assignSeriesResult",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    request_body = AssignBody,
    responses(
        (status = OK, description = "The series with the result", body = Series),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such series (`unknown_series`), round \
                                            (`unknown_round`) or result (`unknown_result`)"),
        (status = CONFLICT, description = "The series is closed (`series_closed`), the result \
                                           counts for no series (`not_countable`: practice, a \
                                           heat, a mini race) or its entrants do not fit the \
                                           series (`wrong_entrants`)"),
        NeedsLogin,
    )
)]
async fn assign(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<AssignBody>, JsonRejection>,
) -> ApiResult<Json<Series>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        app.assign_to_series(SeriesId(id), body.round.map(RoundId), ResultId(body.result))
            .map_err(series_error)?;
        Ok(Json(find(&app.roster().db(), id)?))
    })
    .await
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = SeriesUnassignBody)]
struct UnassignBody {
    /// The saved result's id.
    result: i64,
}

/// Take a result out of a series
///
/// Its round stays, open again.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/series/{id}/unassign",
    tag = "series",
    operation_id = "unassignSeriesResult",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    request_body = UnassignBody,
    responses(
        (status = OK, description = "The series without the result", body = Series),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such series (`unknown_series`)"),
        (status = CONFLICT, description = "The series is closed (`series_closed`)"),
        NeedsLogin,
    )
)]
async fn unassign(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<UnassignBody>, JsonRejection>,
) -> ApiResult<Json<Series>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        let db = app.roster().db();
        db.unassign_result(SeriesId(id), ResultId(body.result))
            .map_err(series_error)?;
        Ok(Json(find(&db, id)?))
    })
    .await
}

/// A file to download, named after the series.
fn download(id: i64, suffix: &str, content_type: &'static str, body: String) -> Response {
    let disposition = format!("attachment; filename=\"slotpilot-series-{id}{suffix}\"");
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

/// Download a series' table as JSON
///
/// The series' rules, rounds and table as a `slotpilot.series` file
/// (`schemas/slotpilot.series.v1.schema.json`).
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/series/{id}/export.json",
    tag = "series",
    operation_id = "exportSeriesJson",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    responses(
        (status = OK, description = "The file, to download", content_type = "application/json",
         body = String,
         headers(("Content-Disposition" = String, description = "The file name"))),
        (status = NOT_FOUND, description = "No such series (`unknown_series`)"),
    )
)]
async fn export_json(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    with_app(&state, &headers, false, move |app| {
        let db = app.roster().db();
        let series = find(&db, id)?;
        let table = db.table_of(&series).map_err(internal)?;
        let file = SeriesFile::new(&series, &table, utc_timestamp(SystemTime::now()));
        Ok(download(id, ".json", "application/json", file.to_json()))
    })
    .await
}

/// Download a series' table as CSV
///
/// One row per competitor, one column per round; a dropped result in
/// parentheses, a round missed `-`, a disqualification `DSQ`.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/series/{id}/export.csv",
    tag = "series",
    operation_id = "exportSeriesCsv",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    responses(
        (status = OK, description = "The file, to download", content_type = "text/csv",
         body = String,
         headers(("Content-Disposition" = String, description = "The file name"))),
        (status = NOT_FOUND, description = "No such series (`unknown_series`)"),
    )
)]
async fn export_csv(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    with_app(&state, &headers, false, move |app| {
        let db = app.roster().db();
        let series = find(&db, id)?;
        let table = db.table_of(&series).map_err(internal)?;
        Ok(download(
            id,
            ".csv",
            "text/csv; charset=utf-8",
            series_csv(&series, &table),
        ))
    })
    .await
}

/// Make the package of a series
///
/// One ZIP file (`schemas/slotpilot.series-package.v1.schema.json`) that takes
/// the series to another SlotPilot: with its race days, the drivers, cars
/// and teams they name, every result of their runs, the tracks and the race
/// profiles. It holds personal data: names, photos, melodies and birth
/// dates.
///
/// The service notes what state of everything went out, so that a later
/// exchange tells which side changed it since; hence `POST`.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/series/{id}/package",
    tag = "series",
    operation_id = "makeSeriesPackage",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    responses(
        (status = OK, description = "The package, to download", content(("application/zip")),
         headers(("Content-Disposition" = String, description = "The file name"))),
        (status = NOT_FOUND, description = "No such series (`unknown_series`)"),
        (status = CONFLICT, description = "One of its race days is under way \
                                           (`series_under_way`), or it has more than a \
                                           package may hold (`series_too_large`)"),
        NeedsLogin,
    )
)]
async fn package(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let (file, length, name) = with_app(&state, &headers, true, move |app| {
        let now = SystemTime::now();
        let name = package_name(&find(&app.roster().db(), id)?.name, now);
        // Unnamed, so it goes away by itself once sent.
        let file = tempfile::tempfile_in(app.data_dir()).map_err(internal)?;
        let mut file = app
            .write_series_package(SeriesId(id), file, now)
            .map_err(package_error)?;
        let length = file.seek(SeekFrom::End(0)).map_err(internal)?;
        file.rewind().map_err(internal)?;
        Ok((file, length, name))
    })
    .await?;
    Ok(zip_response(file, length, &name))
}

/// The file name of the package of the series `name`, e.g.
/// `slotpilot-series-winter-cup-2026-12-30.zip`.
fn package_name(name: &str, now: SystemTime) -> String {
    let slug = Some(run_name_slug(name)).filter(|slug| !slug.is_empty());
    let slug = slug.map(|slug| format!("{slug}-")).unwrap_or_default();
    let day = &utc_timestamp(now)[..10];
    format!("slotpilot-series-{slug}{day}.zip")
}

fn package_error(error: PackageError) -> ApiError {
    ApiError::Code(match error {
        PackageError::UnknownSeries => ErrorCode::UnknownSeries,
        PackageError::UnderWay => ErrorCode::SeriesUnderWay,
        PackageError::TooLarge => ErrorCode::SeriesTooLarge,
        error => return internal(error),
    })
}

/// A points scheme built in.
#[derive(Debug, Serialize, ToSchema)]
struct BuiltinScheme {
    /// `f1`, `linear` or `club`.
    name: String,
    scheme: PointsScheme,
}

/// The points schemes to start a series from.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PointsSchemes)]
struct SchemesDto {
    builtin: Vec<BuiltinScheme>,
    saved: Vec<SchemeTemplate>,
}

/// List the points schemes
///
/// Those built in and those saved as templates.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/series/schemes",
    tag = "series",
    operation_id = "listPointsSchemes",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The points schemes", body = SchemesDto))
)]
async fn schemes(
    State(state): State<SeriesState>,
    headers: HeaderMap,
) -> ApiResult<Json<SchemesDto>> {
    with_app(&state, &headers, false, |app| {
        let saved = app.roster().db().scheme_templates().map_err(internal)?;
        let builtin = BUILTIN_SCHEMES
            .iter()
            .filter_map(|name| {
                PointsScheme::builtin(name).map(|scheme| BuiltinScheme {
                    name: (*name).to_owned(),
                    scheme,
                })
            })
            .collect();
        Ok(Json(SchemesDto { builtin, saved }))
    })
    .await
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = PointsSchemeBody)]
struct SchemeBody {
    name: String,
    scheme: PointsScheme,
}

/// Save a points scheme as a template
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/series/schemes",
    tag = "series",
    operation_id = "createPointsScheme",
    extensions(("x-stability" = json!("experimental"))),
    request_body = SchemeBody,
    responses(
        (status = CREATED, description = "The template", body = SchemeTemplate),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an empty \
                                              name (`empty_name`), one too long \
                                              (`name_too_long`), or too many places or points \
                                              (`invalid_scheme`)"),
        NeedsLogin,
    )
)]
async fn create_scheme(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    body: Result<Json<SchemeBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<SchemeTemplate>)> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        let template = app
            .roster()
            .db()
            .create_scheme_template(&body.name, &body.scheme)
            .map_err(series_error)?;
        Ok((StatusCode::CREATED, Json(template)))
    })
    .await
}

/// Change a points scheme template
///
/// Series made from it keep their own copy.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/series/schemes/{id}",
    tag = "series",
    operation_id = "updatePointsScheme",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The template's id")),
    request_body = SchemeBody,
    responses(
        (status = OK, description = "The template as changed", body = SchemeTemplate),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an empty \
                                              name (`empty_name`), one too long \
                                              (`name_too_long`), or too many places or points \
                                              (`invalid_scheme`)"),
        (status = NOT_FOUND, description = "No such template (`unknown_scheme`)"),
        NeedsLogin,
    )
)]
async fn update_scheme(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<SchemeBody>, JsonRejection>,
) -> ApiResult<Json<SchemeTemplate>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        app.roster()
            .db()
            .update_scheme_template(SchemeId(id), &body.name, &body.scheme)
            .map(Json)
            .map_err(series_error)
    })
    .await
}

/// Delete a points scheme template
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/series/schemes/{id}",
    tag = "series",
    operation_id = "deletePointsScheme",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The template's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No such template (`unknown_scheme`)"),
        NeedsLogin,
    )
)]
async fn delete_scheme(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    with_app(&state, &headers, true, move |app| {
        app.roster()
            .db()
            .delete_scheme_template(SchemeId(id))
            .map_err(series_error)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// A driver of an imported file, and who they are here.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ImportDriver)]
struct ImportDriverDto {
    /// The driver's id in the file, only to tell the file's drivers apart.
    key: i64,
    name: String,
    short_name: String,
    /// The year of birth the file gives, if its run had several drivers of
    /// the name; missing otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    birth_year: Option<i32>,
    /// The driver here of the same name (ignoring case and extra spaces),
    /// if it is certain who they are.
    #[schema(required = true)]
    driver: Option<i64>,
    /// Every driver here of the same name. Not empty while `driver` is
    /// `null`: race control has to say who it is, one of them or a new
    /// driver, for the import guesses nobody.
    same_name: Vec<i64>,
}

/// Who a driver of an imported file is here.
struct LocalMatch<'a> {
    /// The driver here, if it is certain.
    certain: Option<&'a Driver>,
    /// Every driver here of the same name.
    same_name: Vec<&'a Driver>,
}

/// Matches `foreign`, one of the file's drivers `all`, by the whole name:
/// certain only if one driver here has it, no other of the file does, and
/// the years of birth do not say otherwise.
fn match_local<'a>(
    foreign: &ForeignDriver,
    all: &[ForeignDriver],
    known: &'a [Driver],
) -> LocalMatch<'a> {
    let same: Vec<&Driver> = known
        .iter()
        .filter(|local| same_name(&local.name.full(), &foreign.name))
        .collect();
    let once = all
        .iter()
        .filter(|other| same_name(&other.name, &foreign.name))
        .count()
        == 1;
    let certain = match same.as_slice() {
        [local] if once => {
            let year = local.birth_date.as_ref().map(BirthDate::year);
            let other =
                foreign.birth_year.is_some() && year.is_some() && foreign.birth_year != year;
            (!other).then_some(*local)
        }
        _ => None,
    };
    LocalMatch {
        certain,
        same_name: same,
    }
}

/// What an imported file holds.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ImportPreview)]
struct ImportPreviewDto {
    /// The name of its run, as the file gives it, if any.
    #[schema(required = true)]
    name: Option<String>,
    kind: ResultKind,
    /// Where it goes in a round.
    slot: RoundSlot,
    /// When the run began, in UTC.
    started_at: String,
    /// The track, as the other installation named it.
    track: ResultProfile,
    drivers: Vec<ImportDriverDto>,
}

/// Whether `file` is a result file by its JSON Schema.
pub(crate) fn is_result(file: &serde_json::Value) -> bool {
    result_validator().is_valid(file)
}

/// The JSON Schema of result files, compiled once.
fn result_validator() -> &'static jsonschema::Validator {
    static VALIDATOR: OnceLock<jsonschema::Validator> = OnceLock::new();
    VALIDATOR.get_or_init(|| {
        let schema: serde_json::Value = serde_json::from_str(include_str!(
            "../../../schemas/slotpilot.result.v1.schema.json"
        ))
        .expect("the result schema is JSON");
        jsonschema::draft202012::new(&schema).expect("the result schema is valid")
    })
}

/// The result of an imported file and the name of its run, if it is a
/// result file that may go to series `series`.
fn read_file(
    series: &Series,
    file: &serde_json::Value,
) -> Result<(RaceResult, Option<String>), ApiError> {
    let invalid = || ApiError::Code(ErrorCode::InvalidResultFile);
    if !is_result(file) {
        return Err(invalid());
    }
    let (result, name) = RaceResult::from_file(file).map_err(|_| invalid())?;
    if !foreign_result_fits(&result) {
        return Err(invalid());
    }
    if series.closed {
        return Err(ApiError::Code(ErrorCode::SeriesClosed));
    }
    if RoundSlot::of(&result).is_none() {
        return Err(ApiError::Code(ErrorCode::NotCountable));
    }
    if !fits(series.kind, &result) {
        return Err(ApiError::Code(ErrorCode::WrongEntrants));
    }
    Ok((result, name))
}

/// Check a result file to import
///
/// Reads a `slotpilot.result` file of another installation and tells who
/// its drivers are here, as the import would match them: by the whole
/// name, ignoring case and extra spaces. Several drivers of one name, here
/// or in the file, are never told apart by guessing. Nothing is saved.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/series/{id}/import/preview",
    tag = "series",
    operation_id = "previewSeriesImport",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    request_body = ResultFormat,
    responses(
        (status = OK, description = "What the file holds", body = ImportPreviewDto),
        (status = BAD_REQUEST, description = "Not JSON (`bad_request`), or no valid result \
                                              file (`invalid_result_file`)"),
        (status = NOT_FOUND, description = "No such series (`unknown_series`)"),
        (status = CONFLICT, description = "The series is closed (`series_closed`), the result \
                                           counts for no series (`not_countable`) or its \
                                           entrants do not fit the series (`wrong_entrants`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than 16 MiB (`too_large`)"),
        NeedsLogin,
    )
)]
async fn import_preview(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<serde_json::Value>, JsonRejection>,
) -> ApiResult<Json<ImportPreviewDto>> {
    let Json(file) = body?;
    with_app(&state, &headers, true, move |app| {
        let db = app.roster().db();
        let series = find(&db, id)?;
        let (result, name) = read_file(&series, &file)?;
        let known = db.drivers().map_err(internal)?;
        let foreign = foreign_drivers(&result);
        let drivers = foreign
            .iter()
            .map(|driver| {
                let local = match_local(driver, &foreign, &known);
                ImportDriverDto {
                    key: driver.key,
                    name: driver.name.clone(),
                    short_name: driver.short_name.clone(),
                    birth_year: driver.birth_year,
                    driver: local.certain.map(|local| local.id.0),
                    same_name: local.same_name.iter().map(|local| local.id.0).collect(),
                }
            })
            .collect();
        Ok(Json(ImportPreviewDto {
            name,
            kind: result.kind,
            slot: RoundSlot::of(&result).expect("checked"),
            started_at: result.started_at,
            track: result.track.into(),
            drivers,
        }))
    })
    .await
}

/// Who a driver of the file is here.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ImportDriverChoice)]
struct DriverChoice {
    /// The driver's id in the file.
    key: i64,
    /// The driver here; `null`: a new driver of the file's name.
    #[serde(default)]
    driver: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = SeriesImportBody)]
struct ImportBody {
    /// The `slotpilot.result` file.
    #[schema(value_type = ResultFormat)]
    file: serde_json::Value,
    /// Who the drivers of the file are here; a driver not listed is the
    /// driver of the same name here, else a new one. One who may be
    /// several here, by the preview, has to be listed.
    #[serde(default)]
    drivers: Vec<DriverChoice>,
    /// The round; missing or `null`: the first round without a race,
    /// neither cancelled nor under way, else a new one.
    #[serde(default)]
    round: Option<i64>,
}

/// What an import made.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SeriesImported)]
struct ImportedDto {
    /// The saved result's id.
    result: i64,
    /// The round it went to.
    round: i64,
    /// Drivers made for it.
    created: usize,
}

/// A short name for a new driver: the file's, else from the name.
fn short_name_for(name: &str, short_name: &str) -> String {
    let short = short_name.trim().to_uppercase();
    if short.chars().count() == SHORT_NAME_CHARS && !short.chars().any(char::is_whitespace) {
        return short;
    }
    let mut made: String = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(SHORT_NAME_CHARS)
        .collect::<String>()
        .to_uppercase();
    while made.chars().count() < SHORT_NAME_CHARS {
        made.push('X');
    }
    made
}

/// Import a result of another installation into a series
///
/// Saves a `slotpilot.result` file of another installation as a result
/// here (listed with the others, counted in the statistics with its best
/// laps under a track of its own, never in the records) and assigns it to
/// a round. Every id of the file is replaced: drivers as `drivers` says
/// (else by the whole name, else a new driver; where the name leaves open
/// who it is, the import is refused), saved teams and cars by
/// name (a team not known here counts as put together for the run, a car
/// not known here is left out).
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/series/{id}/import",
    tag = "series",
    operation_id = "importSeriesResult",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The series' id")),
    request_body = ImportBody,
    responses(
        (status = CREATED, description = "Imported", body = ImportedDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or no \
                                              valid result file (`invalid_result_file`)"),
        (status = NOT_FOUND, description = "No such series (`unknown_series`), round \
                                            (`unknown_round`) or driver (`unknown_driver`)"),
        (status = CONFLICT, description = "The series is closed (`series_closed`), the result \
                                           counts for no series (`not_countable`), its \
                                           entrants do not fit the series (`wrong_entrants`) \
                                           or it is open who a driver not listed is \
                                           (`ambiguous_driver`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than 16 MiB (`too_large`)"),
        NeedsLogin,
    )
)]
async fn import(
    State(state): State<SeriesState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<ImportBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<ImportedDto>)> {
    let Json(body) = body?;
    let reply = with_app(&state, &headers, true, move |app| {
        let db = app.roster().db();
        let series = find(&db, id)?;
        let (result, name) = read_file(&series, &body.file)?;
        if let Some(round) = body.round {
            check_round(&db, id, round)?;
        }
        let known = db.drivers().map_err(internal)?;
        // Check every choice before anything is made.
        for choice in &body.drivers {
            if let Some(driver) = choice.driver
                && !known.iter().any(|local| local.id.0 == driver)
            {
                return Err(ApiError::Code(ErrorCode::UnknownDriver));
            }
        }
        // Each driver of the file: one known here, else a new one, checked
        // before anything is made.
        let mut planned = Vec::new();
        let all = foreign_drivers(&result);
        for foreign in &all {
            let chosen = body.drivers.iter().find(|choice| choice.key == foreign.key);
            let local = match chosen {
                Some(choice) => choice
                    .driver
                    .and_then(|driver| known.iter().find(|local| local.id.0 == driver)),
                None => {
                    let local = match_local(foreign, &all, &known);
                    if local.certain.is_none() && !local.same_name.is_empty() {
                        return Err(ApiError::Code(ErrorCode::AmbiguousDriver));
                    }
                    local.certain
                }
            };
            let driver = match local {
                Some(local) => Ok(local.clone()),
                None => {
                    let name = DriverName::split(&foreign.name);
                    let input = DriverInput {
                        first_name: name.first,
                        last_name: name.last,
                        short_name: short_name_for(&foreign.name, &foreign.short_name),
                        spoken_name: None,
                        birth_date: None,
                        guest: None,
                    };
                    if !input.is_valid() {
                        return Err(ApiError::Code(ErrorCode::InvalidResultFile));
                    }
                    Err(input)
                }
            };
            planned.push((foreign, driver));
        }
        let teams = db.teams().map_err(internal)?;
        let cars = db.cars().map_err(internal)?;
        // The new drivers, the result and its round all or nothing: a
        // refusal found out on the way leaves no driver behind.
        let (saved, round, created) = db.atomically(|db| {
            let mut created = 0;
            let mut drivers: HashMap<i64, ResultDriver> = HashMap::new();
            for (foreign, driver) in planned {
                let local = match driver {
                    Ok(local) => local,
                    Err(input) => {
                        created += 1;
                        db.create_driver(&input)
                            .map_err(|_| ApiError::Code(ErrorCode::InvalidResultFile))?
                    }
                };
                drivers.insert(
                    foreign.key,
                    ResultDriver {
                        id: local.id.0,
                        name: local.name.full(),
                        short_name: local.short_name.clone(),
                        birth_year: local
                            .birth_date
                            .as_ref()
                            .map(BirthDate::year)
                            .or(foreign.birth_year),
                    },
                );
            }
            show_needed_years(drivers.values_mut());
            let team = |name: &str| {
                teams
                    .iter()
                    .find(|team| same_name(&team.name, name))
                    .map(|team| team.id.0)
            };
            let car = |name: &str| {
                cars.iter()
                    .find(|car| same_name(&car.name, name))
                    .map(|car| car.id.0)
            };
            let result = localize(
                result,
                &ImportMap {
                    drivers: &drivers,
                    team: &team,
                    car: &car,
                },
            );
            if !fits(series.kind, &result) {
                // Teams not known here are no saved teams.
                return Err(ApiError::Code(ErrorCode::WrongEntrants));
            }
            let run = format!("import-{}", hex(&random_bytes::<8>()));
            let saved = db.save_imported_result(&run, &result).map_err(internal)?;
            if name.is_some() {
                db.set_run_name(&run, name.as_deref())
                    .map_err(|_| ApiError::Code(ErrorCode::InvalidResultFile))?;
            }
            let round = db
                .assign_result(SeriesId(id), body.round.map(RoundId), saved)
                .map_err(series_error)?;
            Ok((saved, round, created))
        })?;
        Ok((
            StatusCode::CREATED,
            Json(ImportedDto {
                result: saved.0,
                round: round.0,
                created,
            }),
        ))
    })
    .await?;
    if reply.1.created > 0 {
        let app = state.app.clone();
        tokio::task::spawn_blocking(move || app.roster_changed())
            .await
            .map_err(internal)?;
    }
    Ok(reply)
}

/// The table of the series the race of `run` counts for, after it, for
/// the winner screen; `None` unless it was assigned to a series.
pub(crate) fn podium_series(db: &Database, run: &str) -> Option<PodiumSeriesDto> {
    let saved = db.run_results(run).ok()?;
    let assignment = saved
        .iter()
        .filter(|saved| RoundSlot::of(&saved.result) == Some(RoundSlot::Race))
        .flat_map(|saved| db.assignments(saved.id).unwrap_or_default())
        .find(|assignment| assignment.slot == RoundSlot::Race)?;
    let series = db.series(SeriesId(assignment.series)).ok()??;
    let index = series
        .rounds
        .iter()
        .position(|round| round.id == assignment.round)?;
    let table = db.table_of(&series).ok()?;
    Some(PodiumSeriesDto {
        series: series.id,
        name: series.name.clone(),
        kind: series.kind,
        round_number: index + 1,
        round_name: assignment.round_name,
        rows: table
            .rows
            .iter()
            .map(|row| {
                let cell = &row.cells[index];
                PodiumSeriesRowDto {
                    place: row.place,
                    id: row.competitor.id,
                    name: row.competitor.name.clone(),
                    short_name: row.competitor.short_name.clone(),
                    birth_year: row.competitor.birth_year,
                    points: row.total,
                    gained: cell.points.filter(|_| !cell.missed),
                }
            })
            .collect(),
    })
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
        service: Router,
        app: App,
        token: String,
        _folder: TempDir,
    }

    fn fixture() -> Fixture {
        let (app, _events, folder) = app();
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let token = auth.setup("Anna", "anna-password").unwrap().token;
        let (service, _) = router(SeriesState {
            auth,
            app: app.clone(),
        })
        .split_for_parts();
        Fixture {
            service,
            app,
            token,
            _folder: folder,
        }
    }

    impl Fixture {
        async fn send(
            &self,
            method: Method,
            path: &str,
            logged_in: bool,
            body: Option<Value>,
        ) -> (StatusCode, Value, HeaderMap) {
            let request =
                test_support::request(method, path, logged_in.then_some(self.token.as_str()))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
                    .unwrap();
            let reply = test_support::send(&self.service, request).await;
            let json = serde_json::from_slice(&reply.bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&reply.bytes).into()));
            (reply.status, json, reply.headers)
        }

        async fn call(
            &self,
            method: Method,
            path: &str,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            let (status, json, _) = self.send(method, path, true, body).await;
            (status, json)
        }

        fn save(&self, result: &RaceResult) -> i64 {
            let db = self.app.roster().db();
            let run = format!("run-{}", db.results().unwrap().len());
            db.save_result(&run, result).unwrap().0
        }
    }

    fn schema(name: &str) -> Value {
        json!({"$ref": format!("#/components/schemas/{name}")})
    }

    fn race(names: &[(i64, &str)]) -> RaceResult {
        let mut result: RaceResult = serde_json::from_value(json!({
            "format": "slotpilot.result",
            "version": 1,
            "kind": "race",
            "heat": null,
            "started_at": "2026-12-06T18:00:00Z",
            "ended_at": "2026-12-06T18:05:00Z",
            "track": {"id": "home", "name": "Home"},
            "race_profile": {"id": "laps", "name": "Laps"},
            "length": {"kind": "laps", "laps": 2},
            "entries": [],
            "events": []
        }))
        .unwrap();
        result.entries = names
            .iter()
            .enumerate()
            .map(|(index, (id, name))| {
                serde_json::from_value(json!({
                    "position": index + 1,
                    "lane": index + 1,
                    "driver": {"id": id, "name": name, "short_name": name[..3].to_uppercase()},
                    "car": {"id": 99, "name": "Elsewhere GT"},
                    "laps": 2,
                    "time_s": 8.0 + index as f64,
                    "best_lap_s": 4.0 + index as f64,
                    "penalty_s": 0.0,
                    "finished": true,
                    "heats": null,
                    "lap_times_s": [4.0, 4.0]
                }))
                .unwrap()
            })
            .collect();
        result
    }

    fn cup() -> Value {
        json!({"name": "Cup", "kind": "drivers", "scheme": {"points": [10, 8, 6]},
               "drop_results": 0, "tie_break": "places"})
    }

    #[tokio::test]
    async fn imports_are_refused_before_their_body_is_read() {
        let f = fixture();
        for path in ["/api/series/1/import/preview", "/api/series/1/import"] {
            test_support::assert_refused_unread(
                &f.service,
                Method::POST,
                path,
                test_support::Login::None,
                "application/json",
                ErrorCode::Unauthorized,
            )
            .await;
        }
    }

    #[tokio::test]
    async fn series_are_managed_by_race_control_and_read_by_everyone() {
        let f = fixture();
        let (status, _, _) = f
            .send(Method::POST, "/api/series", false, Some(cup()))
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, series) = f.call(Method::POST, "/api/series", Some(cup())).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_matches(schema("Series"), &series);
        let id = series["id"].as_i64().unwrap();
        let (status, series) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/rounds"),
                Some(json!({"name": "Opening", "date": "2026-12-06", "track": "home"})),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let round = series["rounds"][0]["id"].as_i64().unwrap();
        let (status, body) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/rounds"),
                Some(json!({"date": "6.12.2026"})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, test_support::problem_named("invalid_series"));
        let result = f.save(&race(&[(1, "Anna"), (2, "Bert")]));
        let (status, series) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/assign"),
                Some(json!({"result": result, "round": round})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{series}");
        assert_eq!(series["rounds"][0]["race"], result);
        let (status, detail, _) = f
            .send(Method::GET, &format!("/api/series/{id}"), false, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_matches(schema("SeriesDetail"), &detail);
        assert_eq!(detail["table"]["rows"][0]["total"], 10);
        assert_eq!(detail["results"][0]["imported"], false);
        let (_, list, _) = f.send(Method::GET, "/api/series", false, None).await;
        assert_matches(json!({"type": "array", "items": schema("Series")}), &list);
        let (status, csv, headers) = f
            .send(
                Method::GET,
                &format!("/api/series/{id}/export.csv"),
                false,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            csv,
            "place,name,short_name,total,Opening\n1,Anna,ANN,10,10\n2,Bert,BER,8,8\n"
        );
        assert!(
            headers[header::CONTENT_DISPOSITION]
                .to_str()
                .unwrap()
                .contains("slotpilot-series-")
        );
        let (_, file, _) = f
            .send(
                Method::GET,
                &format!("/api/series/{id}/export.json"),
                false,
                None,
            )
            .await;
        assert_eq!(file["format"], "slotpilot.series");
        // Closed: read only.
        let (_, closed) = f
            .call(
                Method::PUT,
                &format!("/api/series/{id}/closed"),
                Some(json!({"closed": true})),
            )
            .await;
        assert_eq!(closed["closed"], true);
        let (status, body) = f
            .call(Method::PUT, &format!("/api/series/{id}"), Some(cup()))
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body, test_support::problem_named("series_closed"));
        let (status, _) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/unassign"),
                Some(json!({"result": result})),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        f.call(
            Method::PUT,
            &format!("/api/series/{id}/closed"),
            Some(json!({"closed": false})),
        )
        .await;
        let (status, series) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/unassign"),
                Some(json!({"result": result})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(series["rounds"][0]["race"], Value::Null);
        let (status, _) = f
            .call(
                Method::DELETE,
                &format!("/api/series/{id}/rounds/{round}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = f
            .call(Method::DELETE, &format!("/api/series/{id}"), None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, body, _) = f
            .send(Method::GET, &format!("/api/series/{id}"), false, None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, test_support::problem_named("unknown_series"));
    }

    #[tokio::test]
    async fn a_series_keeps_its_drivers_and_its_plan() {
        let f = fixture();
        let (_, series) = f.call(Method::POST, "/api/series", Some(cup())).await;
        let id = series["id"].as_i64().unwrap();
        assert_eq!(
            (&series["entrants"], &series["plan"]),
            (&json!([]), &json!([]))
        );
        let anna = {
            let db = f.app.roster().db();
            db.create_driver(&DriverInput::named("Anna", "ANN"))
                .unwrap()
                .id
                .0
        };
        let put = async |what: &str, body: Value| {
            let path = format!("/api/series/{id}/{what}");
            f.call(Method::PUT, &path, Some(body)).await
        };
        let anna = json!({"driver": anna, "car": null});
        let body = json!({"entrants": [anna]});
        assert_matches(schema("SeriesEntrants"), &body);
        let (status, series) = put("entrants", body).await;
        assert_eq!(status, StatusCode::OK, "{series}");
        assert_matches(schema("Series"), &series);
        assert_eq!(series["entrants"][0]["driver"], anna["driver"]);
        let body = json!({"plan": [{"kind": "race", "race_profile": "laps-10"}]});
        assert_matches(schema("SeriesPlan"), &body);
        let (status, series) = put("plan", body).await;
        assert_eq!(status, StatusCode::OK, "{series}");
        assert_eq!(series["plan"][0]["race_profile"], "laps-10");
        for (what, body, status, code) in [
            (
                "entrants",
                json!({"entrants": [anna, anna]}),
                400,
                "driver_twice",
            ),
            (
                "entrants",
                json!({"entrants": [{"driver": 999, "car": null}]}),
                404,
                "unknown_driver",
            ),
            (
                "entrants",
                json!({"entrants": [{"driver": anna["driver"], "car": null, "team": 999}]}),
                404,
                "unknown_team",
            ),
            (
                "plan",
                json!({"plan": [{"kind": "race", "race_profile": " "}]}),
                400,
                "invalid_evening",
            ),
        ] {
            let (refused, error) = put(what, body).await;
            assert_eq!(test_support::code_of(&error), code);
            assert_eq!(refused.as_u16(), status, "{code}");
        }
        // A single driver cannot count in a series of teams.
        let mut teams = cup();
        teams["kind"] = json!("teams");
        let path = format!("/api/series/{id}");
        let (status, error) = f.call(Method::PUT, &path, Some(teams)).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&error), "wrong_entrants");
        let closed = json!({"closed": true});
        put("closed", closed).await;
        for (what, body) in [
            ("entrants", json!({"entrants": []})),
            ("plan", json!({"plan": []})),
        ] {
            let (status, error) = put(what, body).await;
            assert_eq!(status, StatusCode::CONFLICT);
            assert_eq!(test_support::code_of(&error), "series_closed");
        }
    }

    #[tokio::test]
    async fn schemes_are_built_in_or_saved() {
        let f = fixture();
        let (_, schemes, _) = f
            .send(Method::GET, "/api/series/schemes", false, None)
            .await;
        assert_matches(schema("PointsSchemes"), &schemes);
        assert_eq!(schemes["builtin"][0]["name"], "f1");
        assert_eq!(schemes["builtin"][1]["scheme"]["linear"], true);
        let (status, saved) = f
            .call(
                Method::POST,
                "/api/series/schemes",
                Some(json!({"name": "Ours", "scheme": {"points": [3, 2, 1], "pole": 1}})),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_matches(schema("SchemeTemplate"), &saved);
        let id = saved["id"].as_i64().unwrap();
        let (status, _) = f
            .call(
                Method::PUT,
                &format!("/api/series/schemes/{id}"),
                Some(json!({"name": "Ours", "scheme": {"points": [100001]}})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (status, _) = f
            .call(Method::DELETE, &format!("/api/series/schemes/{id}"), None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, body) = f
            .call(Method::DELETE, &format!("/api/series/schemes/{id}"), None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, test_support::problem_named("unknown_scheme"));
    }

    #[tokio::test]
    async fn a_result_file_with_more_entries_than_a_run_has_is_refused() {
        let f = fixture();
        let (_, series) = f.call(Method::POST, "/api/series", Some(cup())).await;
        let id = series["id"].as_i64().unwrap();
        let file = |count: usize| {
            let names: Vec<(i64, String)> = (1..=count)
                .map(|n| (n as i64, format!("Driver {n}")))
                .collect();
            let names: Vec<(i64, &str)> = names.iter().map(|(id, n)| (*id, n.as_str())).collect();
            let mut file = serde_json::to_value(race(&names)).unwrap();
            for (index, entry) in file["entries"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .enumerate()
            {
                entry["lane"] = json!(index % slotpilot_store::MAX_LANES + 1);
            }
            file
        };
        let path = format!("/api/series/{id}/import/preview");
        let (status, body) = f
            .call(
                Method::POST,
                &path,
                Some(file(slotpilot_store::MAX_RESULT_ENTRIES)),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let (status, body) = f
            .call(
                Method::POST,
                &path,
                Some(file(slotpilot_store::MAX_RESULT_ENTRIES + 1)),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, test_support::problem_named("invalid_result_file"));
    }

    #[tokio::test]
    async fn a_result_file_with_numbers_no_run_gives_is_refused() {
        let f = fixture();
        let (_, series) = f.call(Method::POST, "/api/series", Some(cup())).await;
        let id = series["id"].as_i64().unwrap();
        let file = |field: &str, value: Value| {
            let mut file = serde_json::to_value(race(&[(51, "Anna"), (52, "Ben")])).unwrap();
            file["kind"] = json!("qualifying");
            file["entries"][0]["runs"] = json!([
                {"run": 1, "lane": 1, "laps": 1, "timed_laps": 0},
                {"run": 2, "lane": 1, "laps": 1, "timed_laps": 0}
            ]);
            file["entries"][0]["runs"][1][field] = value;
            file
        };
        let imported = |path: &str, file: Value| match path {
            "import" => json!({"file": file}),
            _ => file,
        };
        for path in ["import/preview", "import"] {
            let call = format!("/api/series/{id}/{path}");
            for (field, far) in [
                ("run", json!(10_000_000_000_000_u64)),
                ("lane", json!(17)),
                ("laps", json!(u64::MAX)),
                ("timed_laps", json!(u64::MAX)),
            ] {
                let body = imported(path, file(field, far));
                let (status, body) = f.call(Method::POST, &call, Some(body)).await;
                assert_eq!(status, StatusCode::BAD_REQUEST, "{path} {field}");
                assert_eq!(
                    body,
                    test_support::problem_named("invalid_result_file"),
                    "{path} {field}"
                );
            }
            let body = imported(path, file("run", json!(3)));
            let (status, body) = f.call(Method::POST, &call, Some(body)).await;
            assert!(status.is_success(), "{path}: {body}");
        }
    }

    #[tokio::test]
    async fn a_result_file_with_a_track_that_cannot_be_is_refused() {
        let f = fixture();
        let (_, series) = f.call(Method::POST, "/api/series", Some(cup())).await;
        let path = format!("/api/series/{}/import/preview", series["id"]);
        let answer = async |track: Value| {
            let mut file = serde_json::to_value(race(&[(1, "Anna")])).unwrap();
            for (key, value) in track.as_object().unwrap() {
                file["track"][key] = value.clone();
            }
            f.call(Method::POST, &path, Some(file)).await
        };
        let lane = json!({"color": "#ef4444", "name": "Inside", "length_cm": 1240});
        let uuid = slotpilot_store::new_uuid().to_string();
        let (status, body) = answer(json!({"uuid": uuid, "lanes": [lane, lane]})).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let most = slotpilot_store::MAX_LANES;
        for odd in [
            json!({"uuid": "mine"}),
            json!({"lanes": vec![lane.clone(); most + 1]}),
            json!({"lanes": [{"color": "red"}]}),
            json!({"lanes": [{"color": "#ef4444", "length_cm": 0}]}),
            json!({"lanes": [{"color": "#ef4444", "name": "x".repeat(61)}]}),
        ] {
            let (status, body) = answer(odd.clone()).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{odd}");
            assert_eq!(body, test_support::problem_named("invalid_result_file"));
        }
    }

    #[tokio::test]
    async fn results_of_another_installation_are_imported() {
        let f = fixture();
        let (_, series) = f.call(Method::POST, "/api/series", Some(cup())).await;
        let id = series["id"].as_i64().unwrap();
        let anna = f
            .app
            .roster()
            .db()
            .create_driver(&DriverInput {
                first_name: "Anna".to_owned(),
                last_name: Some("Berg".to_owned()),
                short_name: "ANN".to_owned(),
                spoken_name: None,
                birth_date: None,
                guest: None,
            })
            .unwrap();
        let file = serde_json::to_value(race(&[(51, "anna  BERG"), (52, "Cleo Neu")])).unwrap();
        let (status, preview) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/import/preview"),
                Some(file.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{preview}");
        assert_matches(schema("ImportPreview"), &preview);
        assert_eq!(preview["slot"], "race");
        assert_eq!(preview["drivers"][0]["driver"], anna.id.0);
        assert_eq!(preview["drivers"][1]["driver"], Value::Null);
        let (status, body) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/import/preview"),
                Some(json!({"format": "slotpilot.result", "version": 2})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, test_support::problem_named("invalid_result_file"));
        // Places beyond its entries, which the schema cannot tell.
        let mut far = file.clone();
        far["entries"][1]["shared_place"] = json!({"from": 1, "to": 9_007_199_254_740_991_u64});
        for path in ["import/preview", "import"] {
            let body = if path == "import" {
                json!({"file": far})
            } else {
                far.clone()
            };
            let (status, body) = f
                .call(
                    Method::POST,
                    &format!("/api/series/{id}/{path}"),
                    Some(body),
                )
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
            assert_eq!(
                body,
                test_support::problem_named("invalid_result_file"),
                "{path}"
            );
        }
        let (status, body) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/import"),
                Some(json!({"file": file, "drivers": [{"key": 52, "driver": 12345}]})),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, test_support::problem_named("unknown_driver"));
        let (status, imported) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/import"),
                Some(json!({"file": file})),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{imported}");
        assert_matches(schema("SeriesImported"), &imported);
        assert_eq!(imported["created"], 1);
        let db = f.app.roster().db();
        let saved = db
            .result(ResultId(imported["result"].as_i64().unwrap()))
            .unwrap()
            .unwrap();
        assert!(saved.imported);
        let first = saved.result.entries[0].driver.as_ref().unwrap();
        assert_eq!((first.id, first.name.as_str()), (anna.id.0, "Anna Berg"));
        assert_eq!(saved.result.entries[0].car, None, "a car not known here");
        let cleo = db
            .drivers()
            .unwrap()
            .into_iter()
            .find(|driver| driver.name.full() == "Cleo Neu")
            .unwrap();
        assert_eq!(
            saved.result.entries[1].driver.as_ref().unwrap().id,
            cleo.id.0
        );
        assert_eq!(cleo.short_name, "CLE");
        let series = db.series(SeriesId(id)).unwrap().unwrap();
        assert_eq!(series.rounds[0].race, Some(saved.id.0));
        assert_eq!(
            series.rounds[0].track, None,
            "a foreign track is no track here"
        );
        assert!(slotpilot_store::track_records(&db.results().unwrap()).is_empty());
        assert_eq!(saved.name, None);
    }

    #[tokio::test]
    async fn an_imported_file_names_its_run() {
        let f = fixture();
        let (_, series) = f.call(Method::POST, "/api/series", Some(cup())).await;
        let id = series["id"].as_i64().unwrap();
        let mut file = serde_json::to_value(race(&[(51, "Anna Berg")])).unwrap();
        file["name"] = json!("Club race December");
        let (status, preview) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/import/preview"),
                Some(file.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{preview}");
        assert_matches(schema("ImportPreview"), &preview);
        assert_eq!(preview["name"], "Club race December");
        let (status, imported) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/import"),
                Some(json!({"file": file})),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{imported}");
        let result = imported["result"].as_i64().unwrap();
        let saved = f
            .app
            .roster()
            .db()
            .result(ResultId(result))
            .unwrap()
            .unwrap();
        assert_eq!(saved.name.as_deref(), Some("Club race December"));
        let (_, detail) = f
            .call(Method::GET, &format!("/api/series/{id}"), None)
            .await;
        assert_matches(schema("SeriesDetail"), &detail);
        assert_eq!(detail["results"][0]["name"], "Club race December");
        // A name too long is no valid file.
        file["name"] = json!("x".repeat(61));
        let (status, body) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/import/preview"),
                Some(file),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, test_support::problem_named("invalid_result_file"));
    }

    #[tokio::test]
    async fn a_refused_import_makes_no_drivers() {
        let f = fixture();
        let (_, series) = f.call(Method::POST, "/api/series", Some(cup())).await;
        let id = series["id"].as_i64().unwrap();
        // The second new driver has no name to save.
        let file = serde_json::to_value(race(&[(51, "Cleo Neu"), (52, "   ")])).unwrap();
        let (status, body) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/import"),
                Some(json!({"file": file})),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(f.app.roster().db().drivers().unwrap().is_empty());
        // A team not known here does not fit a series of teams, which is
        // found out once the drivers are matched.
        let mut teams = cup();
        teams["kind"] = json!("teams");
        let (_, series) = f.call(Method::POST, "/api/series", Some(teams)).await;
        let id = series["id"].as_i64().unwrap();
        let mut result = race(&[(51, "Cleo Neu")]);
        result.entries[0].team = Some(slotpilot_store::ResultTeam {
            id: Some(7),
            name: "Elsewhere".to_owned(),
            short_name: "ELS".to_owned(),
        });
        let file = serde_json::to_value(result).unwrap();
        let (status, body) = f
            .call(
                Method::POST,
                &format!("/api/series/{id}/import"),
                Some(json!({"file": file})),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(body, test_support::problem_named("wrong_entrants"));
        let db = f.app.roster().db();
        assert!(db.drivers().unwrap().is_empty());
        assert!(db.results().unwrap().is_empty());
    }

    #[test]
    fn short_names_come_from_the_file_or_the_name() {
        assert_eq!(short_name_for("Anna Berg", "abe"), "ABE");
        assert_eq!(short_name_for("Jo", "too long"), "JOX");
        assert_eq!(short_name_for("Émile Zola", ""), "ÉMI");
    }

    #[tokio::test]
    async fn an_import_never_guesses_between_drivers_of_the_same_name() {
        let f = fixture();
        let (_, series) = f.call(Method::POST, "/api/series", Some(cup())).await;
        let id = series["id"].as_i64().unwrap();
        let jonas = |date: Option<&str>| {
            let db = f.app.roster().db();
            db.create_driver(&DriverInput {
                birth_date: Some(date.map(str::to_owned)),
                ..DriverInput::named("Jonas Keller", "JKE")
            })
            .unwrap()
            .id
            .0
        };
        let preview = async |file: &Value| {
            let path = format!("/api/series/{id}/import/preview");
            let (status, body) = f.call(Method::POST, &path, Some(file.clone())).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            assert_matches(schema("ImportPreview"), &body);
            body["drivers"].clone()
        };
        let import = async |body: Value| {
            let path = format!("/api/series/{id}/import");
            f.call(Method::POST, &path, Some(body)).await
        };
        let old = jonas(Some("1987-05-03"));
        let one = serde_json::to_value(race(&[(51, "jonas keller"), (52, "Cleo Neu")])).unwrap();
        let two = serde_json::to_value(race(&[(51, "Jonas Keller"), (52, "Jonas Keller")]));
        let two = two.unwrap();
        // One here and one in the file: certain.
        assert_eq!(preview(&one).await[0]["driver"], old);
        // A year that says otherwise, or two of the name in the file.
        let mut other = one.clone();
        other["entries"][0]["driver"]["birth_year"] = json!(2001);
        for file in [&other, &two] {
            let drivers = preview(file).await;
            assert_eq!(drivers[0]["driver"], Value::Null);
            assert_eq!(drivers[0]["same_name"], json!([old]));
            let (status, body) = import(json!({"file": file})).await;
            assert_eq!(status, StatusCode::CONFLICT);
            assert_eq!(body, test_support::problem_named("ambiguous_driver"));
        }
        // Several here.
        let young = jonas(None);
        assert_eq!(preview(&one).await[0]["same_name"], json!([old, young]));
        let (status, _) = import(json!({"file": one})).await;
        assert_eq!(status, StatusCode::CONFLICT);
        let choices = json!([{"key": 51, "driver": young}, {"key": 52, "driver": old}]);
        let (status, body) = import(json!({"file": two, "drivers": choices})).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        let saved = f
            .app
            .roster()
            .db()
            .result(ResultId(body["result"].as_i64().unwrap()))
            .unwrap()
            .unwrap()
            .result;
        let shown: Vec<_> = saved
            .entries
            .iter()
            .map(|entry| entry.driver.as_ref().unwrap().shown_name())
            .collect();
        assert_eq!(shown, ["Jonas Keller", "Jonas Keller (1987)"]);
    }

    /// The package holds birth dates: race control only, and what is half
    /// driven stays here.
    #[tokio::test]
    async fn race_control_downloads_the_package_of_a_series() {
        use slotpilot_store::EveningInput;
        let f = fixture();
        let (_, made) = f.call(Method::POST, "/api/series", Some(cup())).await;
        let id = made["id"].as_i64().unwrap();
        let path = format!("/api/series/{id}/package");
        let (status, _, _) = f.send(Method::POST, &path, false, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, body) = f.call(Method::POST, "/api/series/999/package", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, test_support::problem_named("unknown_series"));

        let request = test_support::request(Method::POST, &path, Some(f.token.as_str()));
        let request = request.body(Body::empty()).unwrap();
        let reply = test_support::send(&f.service, request).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.headers[header::CONTENT_TYPE], "application/zip");
        let length = reply.bytes.len().to_string();
        assert_eq!(reply.headers[header::CONTENT_LENGTH], length.as_str());
        let name = reply.headers[header::CONTENT_DISPOSITION].to_str().unwrap();
        assert!(name.contains("filename=\"slotpilot-series-"), "{name}");
        assert!(reply.bytes.starts_with(b"PK"));
        let has = |text: &[u8]| reply.bytes.windows(text.len()).any(|part| part == text);
        assert!(has(b"package.json"));

        let day = f.app.roster().db().plan_evenings(
            Some(SeriesId(id)),
            &[EveningInput {
                plan: Some(vec![TemplateSection {
                    kind: slotpilot_store::SectionKind::Practice,
                    race_profile: f.app.session().chosen_profiles().1.to_owned(),
                }]),
                ..EveningInput::default()
            }],
        );
        let there = crate::evening::Attendance::default();
        f.app.begin_evening(day.unwrap()[0].0, there).unwrap();
        let (status, body) = f.call(Method::POST, &path, None).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(body, test_support::problem_named("series_under_way"));
    }

    #[test]
    fn a_package_is_named_after_its_series_and_the_day() {
        let day = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_798_625_000);
        assert_eq!(
            package_name("Winter-Cup für Ä", day),
            "slotpilot-series-winter-cup-fuer-ae-2026-12-30.zip"
        );
        assert_eq!(package_name("杯", day), "slotpilot-series-2026-12-30.zip");
    }
}
