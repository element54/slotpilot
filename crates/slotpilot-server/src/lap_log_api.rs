//! The lap log over HTTP: `/api/laps` reads it for race control, by
//! filters, in pages, as totals and as CSV, and administrators delete
//! periods from it; `/api/settings/lap-log` holds what goes into it, for
//! administrators. Reading goes in steps that let go of the database in
//! between, so a race under way never waits for a long log. `Api` in
//! `ui/src/lib/api/client.ts` calls it (types in `ui/src/lib/api/laps.ts`
//! and `settings.ts`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::body::Body;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use slotpilot_core::LockExt;
use slotpilot_store::csv::csv_row;
use slotpilot_store::lap_log::{
    EarlyPasses, LAPS_CSV_COLUMNS, LapCursor, LapDriver, LapFilter, LapKind, LapOrigin, LapProfile,
    LapState, LapTotals, LapsDeleted, LoggedLap, PassesCounted, TrackLane, utc_millis,
};
use slotpilot_store::{Database, Role};
use utoipa::{IntoParams, ToSchema};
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
    pub db: Arc<Mutex<Database>>,
}

pub fn router(state: LapLogState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<LapLogState> {
    OpenApiRouter::new()
        .routes(routes!(laps, delete_laps))
        .routes(routes!(totals))
        .routes(routes!(tracks))
        .routes(routes!(passes))
        .routes(routes!(export))
        .routes(routes!(deletion))
        .routes(routes!(settings, set_settings))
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
    let LapLogState { auth, app, .. } = state.clone();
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

/// Lap counts of one page unless asked otherwise, and at most.
const DEFAULT_LIMIT: usize = 100;
const MAX_LIMIT: usize = 500;

/// How many laps the export reads at once.
const EXPORT_LAPS: usize = 1_000;

/// A sensor that reports a car twice does so within this time.
const BOUNCE_MS: i64 = 500;
/// So many passes at least say that something is wrong with a lane.
const SUSPICIOUS_PASSES: i64 = 5;
/// So many laps at most per suspicious pass.
const LAPS_PER_BOUNCE: i64 = 50;

/// Which laps are meant: those that fit everything given.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct FilterQuery {
    /// Only laps ended at or after this instant, in UTC (RFC 3339 with
    /// `Z`, e.g. `2026-01-01T00:00:00Z`).
    #[serde(default)]
    from: Option<String>,
    /// Only laps ended before this instant, in UTC.
    #[serde(default)]
    to: Option<String>,
    /// Only laps on the track profile of this id.
    #[serde(default)]
    track: Option<String>,
    /// Only laps on this track lane, counting from 1.
    #[serde(default)]
    lane: Option<i64>,
    /// Only laps of the driver of this id, or `unknown`: laps nobody is
    /// known to have driven.
    #[serde(default)]
    driver: Option<String>,
    /// Only laps with the car of this id.
    #[serde(default)]
    car: Option<i64>,
    /// Only laps driven in this.
    #[serde(default)]
    kind: Option<LapKind>,
    /// Only laps this became of.
    #[serde(default)]
    state: Option<LapState>,
    /// Only laps that come from there.
    #[serde(default)]
    origin: Option<LapOrigin>,
}

fn bad_request<T>(_: T) -> ApiError {
    ApiError::Code(ErrorCode::BadRequest)
}

/// `text`, an instant in UTC, in Unix milliseconds.
fn instant(text: &str) -> ApiResult<i64> {
    utc_millis(text).ok_or(ApiError::Code(ErrorCode::BadRequest))
}

fn filter_of(query: Result<Query<FilterQuery>, QueryRejection>) -> ApiResult<LapFilter> {
    let Query(query) = query.map_err(bad_request)?;
    let given = |text: Option<String>| text.filter(|text| !text.is_empty());
    let time = |text| given(text).as_deref().map(instant).transpose();
    Ok(LapFilter {
        from: time(query.from)?,
        to: time(query.to)?,
        track: given(query.track),
        lane: query.lane,
        driver: match given(query.driver).as_deref() {
            None => None,
            Some("unknown") => Some(LapDriver::Unknown),
            Some(id) => Some(LapDriver::Id(id.parse().map_err(bad_request)?)),
        },
        car: query.car,
        kind: query.kind,
        state: query.state,
        origin: query.origin,
    })
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct PageQuery {
    /// Only laps before this place: `older` of the page before.
    before: Option<String>,
    /// How many laps at most, 100 unless given, no more than 500.
    limit: Option<usize>,
}

/// A page of the lap log.
#[derive(Debug, Serialize, ToSchema)]
struct LapsPage {
    /// Newest first.
    laps: Vec<LoggedLap>,
    /// `before` of the next page; `null` if this is the last.
    #[schema(required = true)]
    older: Option<String>,
}

/// Read the lap log
///
/// Every lap driven on the track, newest first, in pages: laps of results,
/// of runs thrown away and laps driven without a run; not those of the
/// simulator. What is not known of a lap is `null`: a lap driven without a
/// run never has a driver.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/laps",
    tag = "laps",
    operation_id = "listLaps",
    extensions(("x-stability" = json!("experimental"))),
    params(FilterQuery, PageQuery),
    responses(
        (status = OK, description = "The laps", body = LapsPage),
        (status = BAD_REQUEST, description = "A filter or place that is none (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn laps(
    State(state): State<LapLogState>,
    headers: HeaderMap,
    query: Result<Query<FilterQuery>, QueryRejection>,
    page: Result<Query<PageQuery>, QueryRejection>,
) -> ApiResult<Json<LapsPage>> {
    let filter = filter_of(query);
    let page = page.map_err(bad_request);
    let db = state.db.clone();
    with_app(&state, &headers, Role::RaceControl, move |_| {
        let (filter, Query(page)) = (filter?, page?);
        let limit = page.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
        let before = page.before.filter(|before| !before.is_empty());
        let mut older = match before {
            Some(before) => Some(before.parse::<LapCursor>().map_err(bad_request)?),
            None => None,
        };
        let mut laps = Vec::new();
        loop {
            let read = db
                .lock_or_recover()
                .read_laps(&filter, older, limit - laps.len())
                .map_err(internal)?;
            laps.extend(read.laps);
            older = read.older;
            if older.is_none() || laps.len() >= limit {
                break;
            }
        }
        Ok(Json(LapsPage {
            laps,
            older: older.map(|older| older.to_string()),
        }))
    })
    .await
}

/// The laps of `filter` by track lane, read in steps.
fn totals_by_lane(
    db: &Mutex<Database>,
    filter: &LapFilter,
) -> ApiResult<BTreeMap<TrackLane, LapTotals>> {
    let (mut lanes, mut before) = (BTreeMap::new(), None);
    loop {
        before = db
            .lock_or_recover()
            .add_lap_totals(filter, before, &mut lanes)
            .map_err(internal)?;
        if before.is_none() {
            return Ok(lanes);
        }
    }
}

/// The totals of laps.
#[derive(Debug, Serialize, ToSchema)]
struct LapsSummary {
    totals: LapTotals,
    /// Those of laps deleted from the log, which `totals` leaves out: of
    /// the days (of the service's time zone) the period touches. `null`
    /// with a filter these no longer tell: by driver, car, state or origin.
    #[schema(required = true)]
    deleted: Option<LapTotals>,
}

/// Read the totals of the lap log
///
/// How many laps fit the filter, how long they took and how far they went.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/laps/totals",
    tag = "laps",
    operation_id = "getLapTotals",
    extensions(("x-stability" = json!("experimental"))),
    params(FilterQuery),
    responses(
        (status = OK, description = "The totals", body = LapsSummary),
        (status = BAD_REQUEST, description = "A filter that is none (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn totals(
    State(state): State<LapLogState>,
    headers: HeaderMap,
    query: Result<Query<FilterQuery>, QueryRejection>,
) -> ApiResult<Json<LapsSummary>> {
    let filter = filter_of(query);
    let db = state.db.clone();
    with_app(&state, &headers, Role::RaceControl, move |_| {
        let filter = filter?;
        let mut totals = LapTotals::default();
        for lane in totals_by_lane(&db, &filter)?.into_values() {
            totals += lane;
        }
        let deleted = db
            .lock_or_recover()
            .deleted_lap_totals(&filter)
            .map_err(internal)?;
        Ok(Json(LapsSummary { totals, deleted }))
    })
    .await
}

/// List the tracks of the lap log
///
/// The track profiles laps were driven on, also those deleted since.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/laps/tracks",
    tag = "laps",
    operation_id = "listLapTracks",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The tracks", body = Vec<LapProfile>),
        NeedsLogin,
    )
)]
async fn tracks(
    State(state): State<LapLogState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<LapProfile>>> {
    let db = state.db.clone();
    with_app(&state, &headers, Role::RaceControl, move |_| {
        let tracks = db.lock_or_recover().lap_tracks();
        Ok(Json(tracks.map_err(internal)?))
    })
    .await
}

/// Download the lap log as CSV
///
/// One row per lap, newest first, with everything `GET /api/laps` tells of
/// it; what is not known is empty. Laps known only by their number are one
/// row with it in `laps`.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/laps/export.csv",
    tag = "laps",
    operation_id = "exportLapsCsv",
    extensions(("x-stability" = json!("experimental"))),
    params(FilterQuery),
    responses(
        (status = OK, description = "The file, to download", content_type = "text/csv",
         body = String,
         headers(("Content-Disposition" = String, description = "The file name"))),
        (status = BAD_REQUEST, description = "A filter that is none (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn export(
    State(state): State<LapLogState>,
    headers: HeaderMap,
    query: Result<Query<FilterQuery>, QueryRejection>,
) -> ApiResult<Response> {
    let filter = filter_of(query);
    let filter = with_app(&state, &headers, Role::RaceControl, |_| filter).await?;
    // Read as fast as the browser takes it, a step at a time.
    let header = csv_row(&LAPS_CSV_COLUMNS.map(str::to_owned));
    let begin = (Some(None), Some(header));
    let chunks = futures_util::stream::unfold(begin, move |(next, header)| {
        let (db, filter) = (state.db.clone(), filter.clone());
        async move {
            if let Some(header) = header {
                return Some((Ok(header), (next, None)));
            }
            let before: Option<LapCursor> = next?;
            let read = tokio::task::spawn_blocking(move || {
                let read = db
                    .lock_or_recover()
                    .read_laps(&filter, before, EXPORT_LAPS)?;
                let rows: String = read.laps.iter().map(LoggedLap::csv_row).collect();
                Ok::<_, slotpilot_store::DbError>((rows, read.older))
            })
            .await
            .map_err(std::io::Error::other)
            .and_then(|read| read.map_err(std::io::Error::other));
            Some(match read {
                Ok((rows, older)) => (Ok(rows), (older.map(Some), None)),
                Err(error) => {
                    // The download breaks off, so nobody takes it for whole.
                    tracing::error!("cannot export the lap log: {error}");
                    (Err(error), (None, None))
                }
            })
        }
    });
    let mut response = Body::from_stream(chunks).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"slotpilot-laps.csv\""),
    );
    Ok(response)
}

/// Passes of one reason.
#[derive(Debug, PartialEq, Serialize, ToSchema)]
struct PassesOfReason {
    /// Why they did not count, as the race events of a result name it, or
    /// `removed` for laps race control struck.
    reason: String,
    passes: i64,
}

/// What may be wrong with a lane.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum LaneHint {
    /// Its sensor reports cars twice.
    BouncingSensor,
    /// Its minimum lap time is longer than laps driven on it.
    LongMinLapTime,
}

/// The passes on a track lane that did not count.
#[derive(Debug, Serialize, ToSchema)]
struct LanePasses {
    /// The id of the track profile.
    #[schema(required = true)]
    track: Option<String>,
    /// The track lane, counting from 1.
    #[schema(required = true)]
    lane: Option<i64>,
    /// The laps driven on it, to compare.
    laps: i64,
    /// Most first.
    reasons: Vec<PassesOfReason>,
    hints: Vec<LaneHint>,
    /// The lane's minimum lap time as the track profile has it now; `null`
    /// if there is none any more.
    #[schema(required = true)]
    min_lap_ms: Option<u64>,
}

/// Read the passes that did not count
///
/// How many passes at start/finish made no lap, by track lane and reason,
/// with hints which lanes may have a sensor that reports cars twice or too
/// long a minimum lap time. Only the period, track, lane, kind and origin
/// of the filter matter.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/laps/passes",
    tag = "laps",
    operation_id = "listUncountedPasses",
    extensions(("x-stability" = json!("experimental"))),
    params(FilterQuery),
    responses(
        (status = OK, description = "The passes by track lane", body = Vec<LanePasses>),
        (status = BAD_REQUEST, description = "A filter that is none (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn passes(
    State(state): State<LapLogState>,
    headers: HeaderMap,
    query: Result<Query<FilterQuery>, QueryRejection>,
) -> ApiResult<Json<Vec<LanePasses>>> {
    let filter = filter_of(query);
    let db = state.db.clone();
    with_app(&state, &headers, Role::RaceControl, move |app| {
        let filter = LapFilter {
            driver: None,
            car: None,
            state: None,
            ..filter?
        };
        let (passes, early) = {
            let db = db.lock_or_recover();
            let passes = db.uncounted_passes(&filter).map_err(internal)?;
            (passes, db.early_passes(&filter).map_err(internal)?)
        };
        let laps = totals_by_lane(&db, &filter)?;
        let tracks = app.profile_dir().load().tracks;
        let min_lap = |(track, lane): &TrackLane| {
            let track = tracks.iter().find(|profile| profile.id == *track)?;
            let lane = track.lanes.get(usize::try_from(lane - 1).ok()?)?;
            u64::try_from(lane.min_lap.as_millis()).ok()
        };
        let mut lanes: BTreeMap<TrackLane, Vec<PassesOfReason>> = BTreeMap::new();
        for PassesCounted {
            lane,
            reason,
            passes,
        } in passes
        {
            let reasons = lanes.entry(lane).or_default();
            reasons.push(PassesOfReason { reason, passes });
        }
        let lanes = lanes.into_iter().map(|(lane, reasons)| {
            let laps = laps.get(&lane).map_or(0, |totals| totals.laps);
            let min_lap_ms = min_lap(&lane);
            LanePasses {
                laps,
                reasons,
                hints: hints(&lane, laps, min_lap_ms, &early),
                min_lap_ms,
                track: Some(lane.0).filter(|track| !track.is_empty()),
                lane: Some(lane.1).filter(|&lane| lane > 0),
            }
        });
        Ok(Json(lanes.collect()))
    })
    .await
}

/// What the passes that came too soon (`early`, of any lane) say of
/// `lane`, on which `laps` were driven.
fn hints(
    lane: &TrackLane,
    laps: i64,
    min_lap_ms: Option<u64>,
    early: &[EarlyPasses],
) -> Vec<LaneHint> {
    let count = |fits: &dyn Fn(&EarlyPasses) -> bool| -> i64 {
        early
            .iter()
            .filter(|early| early.lane == *lane && fits(early))
            .map(|early| early.passes)
            .sum()
    };
    let mut hints = Vec::new();
    let bounced = count(&|early| early.gap_ms < BOUNCE_MS);
    if bounced >= SUSPICIOUS_PASSES && bounced * LAPS_PER_BOUNCE >= laps {
        hints.push(LaneHint::BouncingSensor);
    }
    // Not those without a run, when cars are placed by hand.
    if let Some(min_lap) = min_lap_ms.and_then(|ms| i64::try_from(ms).ok())
        && count(&|early| !early.free && early.gap_ms * 2 >= min_lap && early.gap_ms >= BOUNCE_MS)
            >= SUSPICIOUS_PASSES
    {
        hints.push(LaneHint::LongMinLapTime);
    }
    hints
}

/// The period to delete.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct PeriodQuery {
    /// From this instant on, in UTC (RFC 3339 with `Z`).
    from: String,
    /// To before this instant, in UTC.
    to: String,
}

fn period_of(query: Result<Query<PeriodQuery>, QueryRejection>) -> ApiResult<(i64, i64)> {
    let Query(query) = query.map_err(bad_request)?;
    let (from, to) = (instant(&query.from)?, instant(&query.to)?);
    if from >= to {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    }
    Ok((from, to))
}

/// Count what deleting a period would take
///
/// What `DELETE /api/laps` with the same period would delete now.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/laps/deletion",
    tag = "laps",
    operation_id = "previewLapDeletion",
    extensions(("x-stability" = json!("experimental"))),
    params(PeriodQuery),
    responses(
        (status = OK, description = "What would go", body = LapsDeleted),
        (status = BAD_REQUEST, description = "Not a period (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn deletion(
    State(state): State<LapLogState>,
    headers: HeaderMap,
    query: Result<Query<PeriodQuery>, QueryRejection>,
) -> ApiResult<Json<LapsDeleted>> {
    let period = period_of(query);
    let db = state.db.clone();
    with_app(&state, &headers, Role::Admin, move |_| {
        let (from, to) = period?;
        let deleted = db.lock_or_recover().laps_to_delete(from, to);
        Ok(Json(deleted.map_err(internal)?))
    })
    .await
}

/// Delete the laps of a period
///
/// For good, with the passes that did not count. A run goes as a whole if
/// it began in the period, a lap driven without a run if it ended in it;
/// the run under way stays. Results, records and statistics stay as they
/// are, and so do the totals of the deleted laps by day, track and lane.
/// Nothing brings the laps back, not even correcting a result of a run
/// they were of, but restoring a backup made before.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/laps",
    tag = "laps",
    operation_id = "deleteLaps",
    extensions(("x-stability" = json!("experimental"))),
    params(PeriodQuery),
    responses(
        (status = OK, description = "What was deleted", body = LapsDeleted),
        (status = BAD_REQUEST, description = "Not a period (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn delete_laps(
    State(state): State<LapLogState>,
    headers: HeaderMap,
    query: Result<Query<PeriodQuery>, QueryRejection>,
) -> ApiResult<Json<LapsDeleted>> {
    let period = period_of(query);
    with_app(&state, &headers, Role::Admin, move |app| {
        let (from, to) = period?;
        Ok(Json(app.delete_laps(from, to).map_err(internal)?))
    })
    .await
}

#[cfg(test)]
mod tests;
