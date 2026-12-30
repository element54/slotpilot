//! The HTTP API for race evenings under `/api/evenings`: everyone may read
//! the templates, the evenings with their overview (worked out from the
//! results of their runs whenever asked) and the exports; race control and
//! administrators keep templates, plan evenings, alone or as rounds of a
//! series, several at once, change, cancel and delete them, begin an evening
//! in setup, skip and repeat its sections, finish it and open it again. The
//! evening under way is shown in the snapshot's `evening`. `Api` in
//! `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/evenings.ts`).

use std::time::SystemTime;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use slotpilot_store::{
    Database, Evening, EveningError, EveningFile, EveningId, EveningInput, EveningOverview,
    EveningStatus, EveningTemplate, EveningTemplateId, EveningTemplateInput, PlanError,
    SeriesError, SeriesId, TemplateSection, evening_csv, utc_timestamp,
};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::evening::{Attendance, BeginError, EveningAction};
use crate::openapi::NeedsLogin;
use crate::protocol::EntrantInput;
use crate::roster::EntrantError;
use crate::series_api::series_error;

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
        .routes(routes!(plan))
        .routes(routes!(detail, update, delete))
        .routes(routes!(cancel))
        .routes(routes!(assign_series))
        .routes(routes!(begin))
        .routes(routes!(reopen))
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

pub(crate) fn plan_error(error: PlanError) -> ApiError {
    match error {
        PlanError::Evening(error) => evening_error(error),
        PlanError::Series(SeriesError::InvalidDate) => ApiError::Code(ErrorCode::InvalidEvening),
        PlanError::Series(error) => series_error(error),
        // Who does not exist was found before.
        PlanError::InvalidEntrants => ApiError::Code(ErrorCode::DriverTwice),
        PlanError::UnknownTrack => ApiError::Code(ErrorCode::UnknownTrack),
        PlanError::NotPlanned => ApiError::Code(ErrorCode::EveningNotPlanned),
        PlanError::DrivenElsewhere => ApiError::Code(ErrorCode::EveningDrivenElsewhere),
    }
}

fn entrant_error(error: EntrantError) -> ApiError {
    ApiError::Code(match error {
        EntrantError::UnknownDriver => ErrorCode::UnknownDriver,
        EntrantError::UnknownCar => ErrorCode::UnknownCar,
        EntrantError::UnknownTeam => ErrorCode::UnknownTeam,
        EntrantError::Db(error) => return internal(error),
    })
}

fn begin_error(error: BeginError) -> ApiError {
    ApiError::Code(match error {
        BeginError::NotInSetup => ErrorCode::NotInSetup,
        BeginError::UnknownTrack => ErrorCode::UnknownTrack,
        BeginError::UnknownRaceProfile => ErrorCode::UnknownRaceProfile,
        BeginError::DriverTwice => ErrorCode::DriverTwice,
        BeginError::Entrants(error) => return entrant_error(error),
        BeginError::Plan(error) => return plan_error(error),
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

fn find(db: &Database, id: i64) -> Result<Evening, ApiError> {
    db.evening(EveningId(id))
        .map_err(internal)?
        .ok_or(ApiError::Code(ErrorCode::UnknownEvening))
}

/// Evening `id`, begun: one that never did has nothing to download.
fn find_begun(db: &Database, id: i64) -> Result<Evening, ApiError> {
    let evening = find(db, id)?;
    if evening.has_begun() {
        Ok(evening)
    } else {
        Err(ApiError::Code(ErrorCode::NotAllowed))
    }
}

/// Refuses drivers, cars and teams that do not exist, saying which it was;
/// the store only knows whether all of it is valid.
pub(crate) fn check_entrants(app: &App, entrants: &[EntrantInput]) -> Result<(), ApiError> {
    app.roster()
        .entrants(entrants, false)
        .map(drop)
        .map_err(entrant_error)
}

/// A race evening: a race day with its plan, of its own or a round of a
/// series.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = RaceDay)]
struct DayDto {
    #[serde(flatten)]
    evening: Evening,
    /// Where it stands as a whole.
    status: EveningStatus,
    /// What it is called: its name, else that of its series with the
    /// round's number.
    title: String,
}

impl From<Evening> for DayDto {
    fn from(evening: Evening) -> Self {
        DayDto {
            status: evening.status(),
            title: evening.title(),
            evening,
        }
    }
}

/// An evening with its overview.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = EveningDetail)]
struct EveningDetailDto {
    evening: DayDto,
    overview: EveningOverview,
    /// Where the logo of the evening's track is served, versioned, also for
    /// a track of another installation; `null` without one or without a
    /// track.
    #[schema(required = true)]
    track_logo: Option<String>,
}

/// List the evenings
///
/// Every evening, also those planned: the one under way first, then those
/// planned, the next first and those without a date last, then those done or
/// cancelled, the newest first (`status`).
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/evenings",
    tag = "evenings",
    operation_id = "listEvenings",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "Every evening", body = Vec<DayDto>))
)]
async fn list(
    State(state): State<EveningState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<DayDto>>> {
    with_app(&state, &headers, false, |app| {
        let evenings = app.roster().db().all_evenings().map_err(internal)?;
        Ok(Json(evenings.into_iter().map(DayDto::from).collect()))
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
/// One of no series, from a template, whose sections the evening copies, on
/// the track and with the drivers chosen in setup; its first section is set
/// up at once. Only in setup and while no other evening is open. An evening
/// planned before begins with `POST /api/evenings/{id}/begin`.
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
        (status = CREATED, description = "The evening begun", body = DayDto),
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
) -> ApiResult<(StatusCode, Json<DayDto>)> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        let evening = app
            .start_evening(EveningTemplateId(body.template), body.name)
            .map_err(|error| match error {
                // The code this call always had for it.
                BeginError::UnknownRaceProfile => ApiError::Code(ErrorCode::UnknownProfile),
                error => begin_error(error),
            })?;
        Ok((StatusCode::CREATED, Json(evening.into())))
    })
    .await
}

/// Evenings to plan at once.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = EveningPlanning)]
struct PlanBody {
    /// The series' id, whose rounds they become; missing or `null`: each
    /// of its own, then with a name.
    #[serde(default)]
    series: Option<i64>,
    /// 1 to 100 evenings.
    evenings: Vec<EveningInput>,
}

/// Plan race evenings
///
/// One or several at once, all or none, each a race day of its own or a
/// round of an open series. Whoever and whatever is not given is that of
/// the series, also when it changes later, until the evening begins. A
/// track or race profile is not looked up before the evening begins.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/evenings/plan",
    tag = "evenings",
    operation_id = "planEvenings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = PlanBody,
    responses(
        (status = CREATED, description = "The evenings, in the same order", body = Vec<DayDto>),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), an evening \
                                              of no series without a name (`empty_name`), a \
                                              name too long (`name_too_long`), a driver or a \
                                              team twice (`driver_twice`), none or more than \
                                              100 evenings, more than 40 sections, or a date \
                                              that is not `YYYY-MM-DD` (`invalid_evening`)"),
        (status = NOT_FOUND, description = "No such series (`unknown_series`), driver \
                                            (`unknown_driver`), car (`unknown_car`), team \
                                            (`unknown_team`) or foreign track \
                                            (`unknown_track`)"),
        (status = CONFLICT, description = "The series is closed (`series_closed`), or a team is \
                                           in the field of one of drivers, or the other way \
                                           round (`wrong_entrants`)"),
        NeedsLogin,
    )
)]
async fn plan(
    State(state): State<EveningState>,
    headers: HeaderMap,
    body: Result<Json<PlanBody>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<Vec<DayDto>>)> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        for input in &body.evenings {
            check_entrants(app, input.entrants.as_deref().unwrap_or_default())?;
        }
        let planned = app.change_days(|db| {
            let ids = db.plan_evenings(body.series.map(SeriesId), &body.evenings)?;
            let read = |id| Ok(db.evening(id)?.ok_or(EveningError::UnknownEvening)?);
            ids.into_iter().map(read).collect::<Result<Vec<_>, _>>()
        });
        let planned = planned.map_err(plan_error)?;
        let planned = planned.into_iter().map(DayDto::from).collect();
        Ok((StatusCode::CREATED, Json(planned)))
    })
    .await
}

/// Change a race evening
///
/// Its name, date and track at any time, whole (what is missing is taken
/// away); who drives and the plan until it begins: missing or `null` they
/// are those of the series. For one that began, both must be missing: who
/// drives at the one under way is who is in the field in setup.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/evenings/{id}",
    tag = "evenings",
    operation_id = "updateEvening",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The evening's id")),
    request_body = EveningInput,
    responses(
        (status = OK, description = "The evening as changed", body = DayDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), no name \
                                              though it is of no series (`empty_name`), a name \
                                              too long (`name_too_long`), a driver or a team \
                                              twice (`driver_twice`), more than 40 sections, or \
                                              a date that is not `YYYY-MM-DD` \
                                              (`invalid_evening`)"),
        (status = NOT_FOUND, description = "No such evening (`unknown_evening`), driver \
                                            (`unknown_driver`), car (`unknown_car`), team \
                                            (`unknown_team`) or foreign track \
                                            (`unknown_track`)"),
        (status = CONFLICT, description = "It began, so who drives and the plan stay \
                                           (`evening_not_planned`); its series is closed \
                                           (`series_closed`), or a team is in the field of one \
                                           of drivers, or the other way round \
                                           (`wrong_entrants`)"),
        NeedsLogin,
    )
)]
async fn update(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<EveningInput>, JsonRejection>,
) -> ApiResult<Json<DayDto>> {
    let Json(input) = body?;
    with_app(&state, &headers, true, move |app| {
        check_entrants(app, input.entrants.as_deref().unwrap_or_default())?;
        let changed = app.change_days(|db| db.update_day(EveningId(id), &input));
        Ok(Json(changed.map_err(plan_error)?.into()))
    })
    .await
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = EveningCancelled)]
struct CancelBody {
    cancelled: bool,
}

/// Cancel a planned race evening, or let it take place after all
///
/// It stays in the list and keeps its round in its series, which nobody
/// gets points for. A race result assigned to that round by choice brings
/// it back.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/evenings/{id}/cancelled",
    tag = "evenings",
    operation_id = "cancelEvening",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The evening's id")),
    request_body = CancelBody,
    responses(
        (status = OK, description = "The evening as changed", body = DayDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such evening (`unknown_evening`)"),
        (status = CONFLICT, description = "It began or its race was driven \
                                           (`evening_not_planned`), or its series is closed \
                                           (`series_closed`)"),
        NeedsLogin,
    )
)]
async fn cancel(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<CancelBody>, JsonRejection>,
) -> ApiResult<Json<DayDto>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        let changed = app.change_days(|db| {
            db.set_evening_cancelled(EveningId(id), body.cancelled)?;
            Ok(db
                .evening(EveningId(id))?
                .ok_or(EveningError::UnknownEvening)?)
        });
        Ok(Json(changed.map_err(plan_error)?.into()))
    })
    .await
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = EveningSeriesBody)]
struct SeriesBody {
    /// The series' id; `null`: of no series any more.
    #[schema(required = true)]
    #[serde(deserialize_with = "Option::deserialize")]
    series: Option<i64>,
    /// What the evening is then, whole, as `PUT /api/evenings/{id}` takes
    /// it; missing or `null`: with all it had.
    #[serde(default)]
    evening: Option<EveningInput>,
}

/// Put a race evening into a series, or take it out
///
/// Into an open series as a new round, with its name, date, track, drivers
/// and plan; one that was driven brings its final race and the qualifying
/// before it. One of another series leaves that one. Taken out, it stays
/// with all it had, of its own, and its round goes: the results stay saved,
/// but count for the series no more.
///
/// With `evening` it is changed in the same step, all or nothing. The
/// drivers and the plan it had before need not fit the series then.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/evenings/{id}/series",
    tag = "evenings",
    operation_id = "assignEveningSeries",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The evening's id")),
    request_body = SeriesBody,
    responses(
        (status = OK, description = "The evening as changed", body = DayDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or \
                                              `evening` is refused as when it is changed \
                                              (`empty_name`, `name_too_long`, \
                                              `driver_twice`, `invalid_evening`)"),
        (status = NOT_FOUND, description = "No such evening (`unknown_evening`), series \
                                            (`unknown_series`), driver (`unknown_driver`), car \
                                            (`unknown_car`) or team (`unknown_team`)"),
        (status = CONFLICT, description = "The series, or the one it leaves, is closed \
                                           (`series_closed`); its drivers or its race do not \
                                           fit the series (`wrong_entrants`); it never began \
                                           and only stands for a race assigned to its round, or \
                                           it began, so who drives and the plan stay \
                                           (`evening_not_planned`)"),
        NeedsLogin,
    )
)]
async fn assign_series(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<SeriesBody>, JsonRejection>,
) -> ApiResult<Json<DayDto>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        let entrants = body
            .evening
            .as_ref()
            .and_then(|new| new.entrants.as_deref());
        check_entrants(app, entrants.unwrap_or_default())?;
        let changed = app.change_days(|db| match (body.series.map(SeriesId), &body.evening) {
            (series, Some(input)) => db.move_day(EveningId(id), series, input),
            (Some(series), None) => db.put_in_series(EveningId(id), series, None),
            (None, None) => db.take_out_of_series(EveningId(id)),
        });
        Ok(Json(changed.map_err(plan_error)?.into()))
    })
    .await
}

/// Who is there, where and what is driven, as checked when a race evening
/// begins.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = EveningBegin)]
struct BeginBody {
    /// The track profile's id; missing or `null`: as planned, or the one
    /// chosen in setup if none is.
    #[serde(default)]
    track: Option<String>,
    /// Who is there, regular drivers and guests, with their cars; missing
    /// or `null`: as planned, or who is chosen in setup if nobody is.
    #[serde(default)]
    entrants: Option<Vec<EntrantInput>>,
    /// What to drive; missing or `null`: as planned.
    #[serde(default)]
    plan: Option<Vec<TemplateSection>>,
}

/// Begin a planned race evening
///
/// Sets up its track, who is there and its first section, and nothing
/// starts by itself. All or nothing: refused, neither the evening nor what
/// is chosen in setup changes. Who is there and where is of this evening
/// only, not of its series. Who is added to or taken out of the field later
/// is, or is not, at this evening from then on. Only in setup and while no
/// other evening is open.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/evenings/{id}/begin",
    tag = "evenings",
    operation_id = "beginEvening",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The evening's id")),
    request_body = BeginBody,
    responses(
        (status = OK, description = "The evening begun", body = DayDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), a driver \
                                              or a team twice (`driver_twice`), nothing to \
                                              drive or more than 40 sections \
                                              (`invalid_evening`)"),
        (status = NOT_FOUND, description = "No such evening (`unknown_evening`), track profile \
                                            (`unknown_track`), race profile \
                                            (`unknown_race_profile`), driver \
                                            (`unknown_driver`), car (`unknown_car`) or team \
                                            (`unknown_team`)"),
        (status = CONFLICT, description = "Another evening is open (`evening_open`); a run is \
                                           under way or offered for recovery (`not_in_setup`); \
                                           this evening began, was driven or was cancelled \
                                           (`evening_not_planned`); its series is closed \
                                           (`series_closed`), or one of drivers and a team is \
                                           there, or the other way round (`wrong_entrants`)"),
        NeedsLogin,
    )
)]
async fn begin(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<BeginBody>, JsonRejection>,
) -> ApiResult<Json<DayDto>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        let there = Attendance {
            track: body.track,
            entrants: body.entrants,
            plan: body.plan,
        };
        let evening = app.begin_evening(id, there).map_err(begin_error)?;
        Ok(Json(evening.into()))
    })
    .await
}

#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = EveningReopen)]
struct ReopenBody {
    /// The section to repeat next, counting from 0; missing or `null`: the
    /// first still to drive, if any.
    #[serde(default)]
    section: Option<usize>,
}

/// Open a race evening again
///
/// One that closed, to repeat a section (the new result then counts in
/// place of the old one, also in its series) or to drive those left. Its
/// track and its drivers are set up again. With nothing left to drive it
/// stays open until a section is repeated or it is finished. Only in setup
/// and while no other evening is open.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/evenings/{id}/reopen",
    tag = "evenings",
    operation_id = "reopenEvening",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The evening's id")),
    request_body = ReopenBody,
    responses(
        (status = OK, description = "The evening as it stands now", body = DayDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such evening (`unknown_evening`) or section \
                                            (`unknown_section`)"),
        (status = CONFLICT, description = "An evening is open (`evening_open`); a run is under \
                                           way or offered for recovery (`not_in_setup`); its \
                                           series is closed (`series_closed`); it was driven on \
                                           a track of another installation \
                                           (`evening_driven_elsewhere`); it never began, or the \
                                           section is still to drive (`not_allowed`)"),
        NeedsLogin,
    )
)]
async fn reopen(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<ReopenBody>, JsonRejection>,
) -> ApiResult<Json<DayDto>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        let evening = app.reopen_evening(id, body.section).map_err(begin_error)?;
        Ok(Json(evening.into()))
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
        let day = &evening.day;
        let foreign = day.foreign_track.as_ref().map(|track| track.uuid);
        let track_logo = app.track_logo(day.track.as_deref(), foreign);
        Ok(Json(EveningDetailDto {
            evening: evening.into(),
            overview,
            track_logo,
        }))
    })
    .await
}

/// Delete a race evening
///
/// Planned or driven, with its round in its series: its results stay saved,
/// but count for the series no more.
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
                                           (`evening_run_under_way`), or its series is closed \
                                           (`series_closed`)"),
        NeedsLogin,
    )
)]
async fn delete(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    with_app(&state, &headers, true, move |app| {
        let deleted = app.change_days(|db| db.delete_day(EveningId(id)));
        deleted.map_err(plan_error)?;
        app.forget_unused_tracks();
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
        (status = OK, description = "The evening as it stands now", body = DayDto),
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
) -> ApiResult<Json<DayDto>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        app.change_evening(id, EveningAction::Skip(body.section))
            .map(|evening| Json(evening.into()))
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
        (status = OK, description = "The evening as it stands now", body = DayDto),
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
) -> ApiResult<Json<DayDto>> {
    let Json(body) = body?;
    with_app(&state, &headers, true, move |app| {
        app.change_evening(id, EveningAction::Repeat(body.section))
            .map(|evening| Json(evening.into()))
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
        (status = OK, description = "The evening finished", body = DayDto),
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
) -> ApiResult<Json<DayDto>> {
    with_app(&state, &headers, true, move |app| {
        app.change_evening(id, EveningAction::Finish)
            .map(|evening| Json(evening.into()))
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
        (status = CONFLICT, description = "It has not begun (`not_allowed`)"),
    )
)]
async fn export_json(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    with_app(&state, &headers, false, move |app| {
        let db = app.roster().db();
        let evening = find_begun(&db, id)?;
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
        (status = CONFLICT, description = "It has not begun (`not_allowed`)"),
    )
)]
async fn export_csv(
    State(state): State<EveningState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    with_app(&state, &headers, false, move |app| {
        let db = app.roster().db();
        let evening = find_begun(&db, id)?;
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

    /// A race day on a track of another installation: the API says its name,
    /// and a client that does not know the field leaves it.
    #[tokio::test]
    async fn a_race_day_on_a_foreign_track_says_its_name() {
        use slotpilot_store::uuids::new_uuid;
        let f = fixture();
        let uuid = new_uuid();
        let track = slotpilot_store::ForeignTrack {
            uuid,
            name: "Over there".to_owned(),
            lanes: Vec::new(),
            as_of: None,
        };
        f.app.roster().db().keep_foreign_track(&track).unwrap();
        let foreign = json!({"uuid": uuid.to_string(), "name": "Over there"});

        let day = |uuid: &str| json!({"evenings": [{"name": "Away", "foreign_track": uuid}]});
        let plan = "/api/evenings/plan";
        let other = Some(day(&new_uuid().to_string()));
        let (status, refused) = f.call(Method::POST, plan, true, other).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
        assert_eq!(test_support::code_of(&refused), "unknown_track");
        let known = Some(day(&uuid.to_string()));
        let (status, planned) = f.call(Method::POST, plan, true, known).await;
        assert_eq!(status, StatusCode::CREATED, "{planned}");
        assert_eq!(planned[0]["day"]["foreign_track"], foreign);
        assert_eq!(planned[0]["day"]["track"], Value::Null);
        assert_matches(
            json!({"type": "array", "items": schema("Evening")}),
            &planned,
        );

        let path = format!("/api/evenings/{}", planned[0]["id"]);
        let logo = || f.call(Method::GET, &path, false, None);
        assert_eq!(logo().await.1["track_logo"], Value::Null);
        let logos = f.app.roster().photos().foreign_tracks();
        let owner = slotpilot_store::ForeignTrackLogo(uuid);
        logos.save(owner, crate::roster::tests::PNG).unwrap();
        let shown = logo().await.1["track_logo"].as_str().unwrap().to_owned();
        assert_eq!(Some(shown), f.app.track_logo(None, Some(uuid)));

        let change = |body: Value| f.call(Method::PUT, &path, true, Some(body));
        let (_, changed) = change(json!({"name": "Renamed", "track": null})).await;
        assert_eq!(changed["day"]["foreign_track"], foreign);
        let (_, changed) = change(json!({"name": "Renamed", "track": "standard"})).await;
        assert_eq!(changed["day"]["track"], "standard");
        assert_eq!(changed["day"].get("foreign_track"), None);
        // The last day on it is gone, and so is what was known of it.
        f.app.forget_unused_tracks();
        assert_eq!(f.app.roster().db().foreign_tracks().unwrap(), []);
    }

    /// Several evenings of a series planned at once, changed, cancelled,
    /// taken out and deleted, with the codes of what is refused.
    #[tokio::test]
    async fn evenings_are_planned_and_changed() {
        let f = fixture();
        let (anna, bert, series, teams) = {
            let db = f.app.roster().db();
            let driver = |name: &str| {
                let input = slotpilot_store::DriverInput::named(name, &name[..3]);
                db.create_driver(&input).unwrap().id.0
            };
            let series = |name: &str, kind| {
                let input = slotpilot_store::SeriesInput {
                    name: name.to_owned(),
                    kind,
                    ..Default::default()
                };
                db.create_series(&input).unwrap().id
            };
            let cup = series("Cup", slotpilot_store::SeriesKind::Drivers);
            let teams = series("Teams", slotpilot_store::SeriesKind::Teams);
            (driver("Anna"), driver("Bert"), cup, teams)
        };
        let call = async |method: Method, path: &str, body: Value| {
            let path = format!("/api/evenings/{path}");
            f.call(method, &path, true, Some(body)).await
        };
        let alone = |driver: i64| json!({"driver": driver, "car": null});
        let body = json!({"series": series, "evenings": [
            {"date": "2027-02-05"},
            {"name": "Opening", "date": "2027-01-08", "track": "standard",
             "entrants": [alone(anna)],
             "plan": [{"kind": "race", "race_profile": "laps-10"}]},
            {},
        ]});
        assert_matches(schema("EveningPlanning"), &body);
        let (status, _) = f
            .call(
                Method::POST,
                "/api/evenings/plan",
                false,
                Some(body.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, planned) = call(Method::POST, "plan", body).await;
        assert_eq!(status, StatusCode::CREATED, "{planned}");
        let days = json!({"type": "array", "items": schema("RaceDay")});
        assert_matches(days.clone(), &planned);
        let id = |index: usize| planned[index]["id"].as_i64().unwrap();
        assert_eq!(planned[1]["name"], "Opening");
        assert_eq!(planned[1]["day"]["own_entrants"], true);
        assert_eq!(planned[0]["title"], "Cup 2", "by date");

        // Everyone sees them, the next first and one without a date last.
        let (status, list) = f.call(Method::GET, "/api/evenings", false, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_matches(days, &list);
        let shown: Vec<_> = list.as_array().unwrap().iter().collect();
        let shown: Vec<_> = shown
            .iter()
            .map(|day| day["id"].as_i64().unwrap())
            .collect();
        assert_eq!(shown, [id(1), id(0), id(2)]);
        assert_eq!(list[1]["title"], "Cup 2");
        assert_eq!(list[0]["status"], "planned");
        assert_eq!(list[0]["started_at"], Value::Null);
        let path = format!("/api/evenings/{}", id(1));
        let (status, detail) = f.call(Method::GET, &path, false, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_matches(schema("EveningDetail"), &detail);

        // Changed whole: what is missing is that of the series again.
        let one = id(1).to_string();
        let body = json!({"date": "2027-01-09"});
        assert_matches(schema("EveningInput"), &body);
        let (status, changed) = call(Method::PUT, &one, body).await;
        assert_eq!(status, StatusCode::OK, "{changed}");
        assert_eq!(changed["day"]["date"], "2027-01-09");
        assert_eq!(changed["day"]["own_entrants"], false);
        assert_eq!(changed["title"], "Cup 1");

        // Cancelled and not.
        let cancelled = format!("{one}/cancelled");
        for (cancel, status) in [(true, "cancelled"), (false, "planned")] {
            let (_, day) = call(Method::PUT, &cancelled, json!({"cancelled": cancel})).await;
            assert_eq!(day["status"], status);
        }

        // Out of the series and into it again.
        let of = format!("{one}/series");
        let (status, day) = call(Method::PUT, &of, json!({"series": null})).await;
        assert_eq!(status, StatusCode::OK, "{day}");
        assert_eq!(
            (&day["name"], &day["day"]["round"]),
            (&json!("Cup 1"), &Value::Null)
        );
        let (status, _) = call(Method::PUT, &of, json!({})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "said, not left out");
        let (_, own) = call(
            Method::PUT,
            &one,
            json!({"name": "Ours", "entrants": [alone(bert)]}),
        )
        .await;
        assert_eq!(own["name"], "Ours");
        let (status, day) = call(Method::PUT, &of, json!({"series": series})).await;
        assert_eq!(status, StatusCode::OK, "{day}");
        assert_eq!(day["day"]["round"]["series"], series);
        assert_eq!(day["day"]["entrants"][0]["driver"], bert);

        // In one step with what it is then, or not at all.
        let body = json!({"series": teams, "evening": {"name": "Ours", "entrants": [alone(bert)]}});
        assert_matches(schema("EveningSeriesBody"), &body);
        let (status, _) = call(Method::PUT, &of, body).await;
        assert_eq!(status, StatusCode::CONFLICT);
        let unknown = json!({"series": teams, "evening": {"entrants": [alone(999)]}});
        let (status, _) = call(Method::PUT, &of, unknown).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (_, still) = f.call(Method::GET, &path, false, None).await;
        assert_eq!(still["evening"], day);
        for series in [teams, series] {
            let body = json!({"series": series, "evening": {"date": "2027-01-10"}});
            let (status, day) = call(Method::PUT, &of, body).await;
            assert_eq!(status, StatusCode::OK, "{day}");
            assert_eq!(day["day"]["round"]["series"], series);
            assert_eq!(day["day"]["date"], "2027-01-10");
            assert_eq!(day["day"]["own_entrants"], false);
        }
        let body = json!({"entrants": [alone(bert)]});
        assert_eq!(call(Method::PUT, &one, body).await.0, StatusCode::OK);

        let planning = |evening: Value| json!({"series": series, "evenings": [evening]});
        for (method, path, body, status, code) in [
            (
                Method::PUT,
                of.as_str(),
                json!({"series": teams}),
                409,
                "wrong_entrants",
            ),
            (
                Method::PUT,
                of.as_str(),
                json!({"series": 999}),
                404,
                "unknown_series",
            ),
            (
                Method::PUT,
                "999",
                json!({"name": "x"}),
                404,
                "unknown_evening",
            ),
            (
                Method::POST,
                "plan",
                json!({"evenings": [{"name": " "}]}),
                400,
                "empty_name",
            ),
            (
                Method::POST,
                "plan",
                json!({"series": 999, "evenings": [{}]}),
                404,
                "unknown_series",
            ),
            (
                Method::POST,
                "plan",
                json!({"evenings": []}),
                400,
                "invalid_evening",
            ),
            (
                Method::POST,
                "plan",
                planning(json!({"date": "8.1.2027"})),
                400,
                "invalid_evening",
            ),
            (
                Method::POST,
                "plan",
                planning(json!({"entrants": [alone(999)]})),
                404,
                "unknown_driver",
            ),
            (
                Method::POST,
                "plan",
                planning(json!({"entrants": [alone(anna), alone(anna)]})),
                400,
                "driver_twice",
            ),
            (Method::POST, "999/begin", json!({}), 404, "unknown_evening"),
            (
                Method::POST,
                &format!("{one}/finish"),
                json!(null),
                409,
                "not_allowed",
            ),
            (
                Method::POST,
                &format!("{one}/reopen"),
                json!({}),
                409,
                "not_allowed",
            ),
        ] {
            let (refused, error) = call(method, path, body.clone()).await;
            assert_eq!(test_support::code_of(&error), code, "{path} {body}");
            assert_eq!(refused.as_u16(), status, "{path} {body}");
        }
        let path = format!("/api/evenings/{one}/export.json");
        let (status, error) = f.call(Method::GET, &path, false, None).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&error), "not_allowed");
        let (_, list) = f.call(Method::GET, "/api/evenings", false, None).await;
        assert_eq!(list.as_array().unwrap().len(), 3, "nothing half planned");

        // Begun, who drives and what stay as they are.
        let own = json!({"name": "Ours", "track": "standard",
                         "plan": [{"kind": "race", "race_profile": "laps-10"}]});
        call(Method::PUT, &one, own.clone()).await;
        let (status, begun) = call(
            Method::POST,
            &format!("{one}/begin"),
            json!({"entrants": [alone(anna)]}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{begun}");
        let (status, error) = call(Method::PUT, &one, own).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&error), "evening_not_planned");
        let (status, error) = call(Method::PUT, &cancelled, json!({"cancelled": true})).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&error), "evening_not_planned");
        // Another name shows at once.
        let (status, _) = call(Method::PUT, &one, json!({"name": "Finale"})).await;
        assert_eq!(status, StatusCode::OK);
        let shown = crate::app::tests::snapshot(&f.app);
        assert_eq!(shown["evening"]["name"], "Finale");

        // Deleted with its round, and gone from the screens.
        let (status, _) = call(Method::DELETE, &one, json!(null)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let shown = crate::app::tests::snapshot(&f.app);
        assert_eq!(shown.get("evening"), None);
        let held = f
            .app
            .roster()
            .db()
            .series(SeriesId(series))
            .unwrap()
            .unwrap();
        assert_eq!(held.rounds.len(), 2);
    }

    /// Beginning, closing and opening again over the API, with the codes of
    /// what is refused.
    #[tokio::test]
    async fn a_planned_evening_begins_with_who_is_there() {
        let f = fixture();
        let (anna, id, other) = {
            let db = f.app.roster().db();
            let anna = slotpilot_store::DriverInput::named("Anna", "ANN");
            let anna = db.create_driver(&anna).unwrap().id.0;
            let race = |profile: &str| TemplateSection {
                kind: slotpilot_store::SectionKind::Race,
                race_profile: profile.to_owned(),
            };
            let day = |name: &str, profile: &str| slotpilot_store::EveningInput {
                name: name.to_owned(),
                track: Some("standard".to_owned()),
                plan: Some(vec![race(profile)]),
                ..Default::default()
            };
            let days = [day("Friday", "laps-10"), day("Saturday", "gone")];
            let days = db.plan_evenings(None, &days).unwrap();
            (anna, days[0].0, days[1].0)
        };
        let post = async |id: i64, what: &str, body: Value| {
            let path = format!("/api/evenings/{id}/{what}");
            f.call(Method::POST, &path, true, Some(body)).await
        };
        let there = json!([{"driver": anna, "car": null}]);
        assert_matches(
            schema("EveningBegin"),
            &json!({"track": "standard", "entrants": there, "plan": null}),
        );
        let path = format!("/api/evenings/{id}/begin");
        let (status, _) = f.call(Method::POST, &path, false, Some(json!({}))).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        for (id, body, status, code) in [
            (999, json!({}), 404, "unknown_evening"),
            (other, json!({}), 404, "unknown_race_profile"),
            (id, json!({"track": "gone"}), 404, "unknown_track"),
            (
                id,
                json!({"entrants": [{"driver": 999, "car": null}]}),
                404,
                "unknown_driver",
            ),
            (
                id,
                json!({"entrants": [there[0], there[0]]}),
                400,
                "driver_twice",
            ),
            (id, json!({"plan": []}), 400, "invalid_evening"),
        ] {
            let (refused, error) = post(id, "begin", body).await;
            assert_eq!(test_support::code_of(&error), code);
            assert_eq!(refused.as_u16(), status, "{code}");
        }
        let (status, begun) = post(id, "begin", json!({"entrants": there})).await;
        assert_eq!(status, StatusCode::OK, "{begun}");
        assert_matches(schema("RaceDay"), &begun);
        assert_eq!(begun["status"], "under_way");
        assert_eq!(begun["day"]["entrants"][0]["driver"], anna);
        let (status, error) = post(id, "begin", json!({})).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&error), "evening_not_planned");
        let (status, error) = post(id, "reopen", json!({})).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&error), "evening_open");

        let (_, finished) = post(id, "finish", Value::Null).await;
        assert_eq!(finished["status"], "done");
        let (status, error) = post(id, "reopen", json!({"section": 4})).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(test_support::code_of(&error), "unknown_section");
        let (status, again) = post(id, "reopen", json!({})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(again["status"], "under_way");
        let (_, detail) = f
            .call(Method::GET, &format!("/api/evenings/{id}"), false, None)
            .await;
        assert_matches(schema("EveningDetail"), &detail);
        assert_eq!(detail["evening"]["status"], "under_way");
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
        assert_matches(schema("RaceDay"), &evening);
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
        assert_matches(json!({"type": "array", "items": schema("RaceDay")}), &list);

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
