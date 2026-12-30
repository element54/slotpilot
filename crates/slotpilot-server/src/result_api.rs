//! The HTTP API for saved results under `/api/results`. Everyone may list,
//! read and export them (as JSON or CSV, and the event log of the run as
//! CSV of its own), e.g. on a phone; race control and administrators may
//! delete them, give and take back penalties in them and correct their
//! laps, which classifies them again (penalties and corrections of the run
//! still under way go through race control instead). `GET /api/records`
//! gives the lap records worked out from them, also for everyone, and
//! `GET /api/records/ghosts` the laps the race views' ghost drives against.
//! Race control names runs under `PUT /api/runs/{run}/name`; every result
//! of a run carries its name. `Api` in `ui/src/lib/api/client.ts` calls it
//! (types in `ui/src/lib/api/results.ts`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use slotpilot_core::{LockExt, MAX_PENALTY_LAPS, MAX_PENALTY_NAME_CHARS};
use slotpilot_store::certificates::CertificateChoice;
use slotpilot_store::uuids::Uuid;
use slotpilot_store::{
    Assignment, CertificateTexts, CommandGiver, Database, EntryConsistency, Extensions, GhostLaps,
    Invalid, NotWorkedOut, OUTLIER_PERCENTS, OverallAfter, OwnTracks, PenaltyTarget, RaceResult,
    RecordError, ResultCorrectionError, ResultCorrectionKind, ResultDriver, ResultEntry,
    ResultHeat, ResultId, ResultKind, ResultLength, ResultPenaltyError, ResultPenaltyKind,
    ResultProfile, Role, RunEvening, SavedResult, SharedTracks, TrackRecords, ghost_laps,
    run_name_slug, titled_csv, track_records,
};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::auth::Auth;
use crate::command_log::{self, ResultChange};
use crate::openapi::{NeedsLogin, ResultFormat};
use crate::protocol::{self, Snapshot};
use crate::replay::Replay;

#[derive(Clone)]
pub struct ResultState {
    pub auth: Auth,
    pub db: Arc<Mutex<Database>>,
    /// The track profiles, to find the one a result belongs to.
    pub tracks: SharedTracks,
    /// The id of the run the session holds, if any: its results change
    /// through race control, not here.
    pub run_under_way: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    /// Where the logo of a track is served: of the track profile with the
    /// id, else of the track of another installation with the UUID.
    pub track_logo: TrackLogoAddress,
    /// The replay of a saved result, as the race views play it.
    pub replays: Arc<dyn Fn(i64) -> Result<Replay, protocol::ErrorCode> + Send + Sync>,
    /// The ghosts' laps of every track, kept until the saved results
    /// change.
    pub ghosts: GhostCache,
    /// The extension packages (the app's): the certificate designs of
    /// one's own the certificate settings may name.
    pub extensions: Extensions,
    pub race_catalog: RaceCatalog,
}

/// The names of the penalty catalog of race profile `id` as it is now;
/// none if it is gone.
pub type RaceCatalog = Arc<dyn Fn(&str) -> Vec<String> + Send + Sync>;

/// Where the logo of a track is served ([`crate::app::App::track_logo`]).
pub type TrackLogoAddress = Arc<dyn Fn(Option<&str>, Option<Uuid>) -> Option<String> + Send + Sync>;

/// The laps to drive against of every track, with the results stamp they
/// were worked out at.
pub type GhostCache = Arc<Mutex<Option<(u64, Arc<BTreeMap<String, GhostLaps>>)>>>;

pub fn router(state: ResultState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<ResultState> {
    OpenApiRouter::new()
        .routes(routes!(results))
        .routes(routes!(records))
        .routes(routes!(ghosts))
        .routes(routes!(result, delete))
        .routes(routes!(export_json))
        .routes(routes!(export_csv))
        .routes(routes!(events_csv))
        .routes(routes!(timing_csv))
        .routes(routes!(replay))
        .routes(routes!(give_penalty))
        .routes(routes!(revoke_penalty))
        .routes(routes!(correct))
        .routes(routes!(revoke_correction))
        .routes(routes!(set_certificate, forget_certificate))
        .routes(routes!(certificate_settings, set_certificate_settings))
        .routes(routes!(result_settings, set_result_settings))
        .routes(routes!(set_run_name))
}

/// A result as the list shows it.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ResultSummary)]
struct Summary {
    /// The result's id.
    id: i64,
    /// Results of the same run share it, e.g. the heats of a race in heats.
    run: String,
    /// The name race control gave the run, if any; `null`: the UI titles
    /// the result by its kind.
    #[schema(required = true)]
    name: Option<String>,
    kind: ResultKind,
    /// Which heat it is, for a heat of a race in heats.
    #[schema(required = true)]
    heat: Option<ResultHeat>,
    /// When the run began, in UTC (RFC 3339).
    started_at: String,
    /// When it ended, in UTC (RFC 3339).
    ended_at: String,
    track: ResultProfile,
    race_profile: ResultProfile,
    /// A mini race, set up without a race profile.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(default = false)]
    mini: bool,
    /// How long the run was meant to last.
    #[schema(required = true)]
    length: Option<ResultLength>,
    /// The driver in first place, if any.
    #[schema(required = true)]
    winner: Option<ResultDriver>,
    /// The team in first place, if teams drove; of a result
    /// another race program had its drivers may be unknown, so that
    /// `winner` is `null`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    winner_team: Option<String>,
    /// How many entries the result has.
    entries: usize,
    /// Imported from another installation (into a series).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(default = false)]
    imported: bool,
    /// The data import that brought it from another race program: the
    /// track's own past, saved later than it was driven.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    data_import: Option<i64>,
}

impl From<SavedResult> for Summary {
    fn from(saved: SavedResult) -> Self {
        let result = saved.result;
        Summary {
            id: saved.id.0,
            run: saved.run,
            name: saved.name,
            kind: result.kind,
            heat: result.heat,
            started_at: result.started_at,
            ended_at: result.ended_at,
            track: result.track.into(),
            race_profile: result.race_profile,
            mini: result.mini,
            length: result.length,
            winner: result
                .entries
                .first()
                .and_then(|entry| entry.driver.clone()),
            winner_team: result
                .entries
                .first()
                .and_then(ResultEntry::shown_team_name),
            entries: result.entries.len(),
            imported: saved.imported,
            data_import: saved.past.map(|past| past.import),
        }
    }
}

/// One result with its id and run.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SavedResult)]
struct Detail {
    /// The result's id.
    id: i64,
    /// Results of the same run share it, e.g. the heats of a race in heats.
    run: String,
    /// The name race control gave the run, if any.
    #[schema(required = true)]
    name: Option<String>,
    /// The result, in the `slotpilot.result` format.
    #[schema(value_type = ResultFormat)]
    result: RaceResult,
    /// The texts on its certificates, as race control set them; `null`
    /// until then, when the UI fills them in from the result.
    #[schema(required = true)]
    certificate: Option<CertificateTexts>,
    /// How evenly each entry lapped, in the order of the result's entries:
    /// worked out when asked, with the threshold for outliers set now (the
    /// overall result of a race in heats from the laps of its heats).
    consistency: Vec<EntryConsistency>,
    /// Imported from another installation (into a series): it counts for
    /// no records.
    imported: bool,
    /// The id of the track profile here that it was driven on, also if
    /// that is deleted since; `null` for a track of another installation,
    /// whatever its id.
    #[schema(required = true)]
    own_track: Option<String>,
    /// Where the logo of the track it was driven on is served, versioned,
    /// also for a track of another installation; `null` without one.
    #[schema(required = true)]
    track_logo: Option<String>,
    /// The data import that brought it from another race program; `null`
    /// for a result measured here.
    #[schema(required = true)]
    data_import: Option<i64>,
    /// Whether its laps count for the records of its track: always for a
    /// result measured here, never for one from another installation, for
    /// one a data import brought as chosen there.
    counts_for_records: bool,
    /// The rounds of series it is assigned to.
    series: Vec<Assignment>,
    /// The race evening whose section counts its run (for a race in
    /// heats also of its heats), if any.
    #[schema(required = true)]
    evening: Option<RunEvening>,
    /// After a penalty or a correction in a heat of a race in heats, given
    /// or taken back: what became of the overall result of the race.
    /// `null` in any other answer and if there is no overall result.
    #[schema(required = true)]
    overall: Option<OverallAnswer>,
}

/// What became of the overall result of a race in heats when one of its
/// heats was changed.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = OverallAfterChange)]
struct OverallAnswer {
    /// The id of the overall result.
    id: i64,
    /// Whether it was worked out anew from the heats, with the standings
    /// after each heat. If not, it is as it was before the change.
    worked_out: bool,
    /// Why it was not; `null` if it was.
    #[schema(required = true)]
    reason: Option<OverallKept>,
}

/// Why an overall result was not worked out anew.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum OverallKept {
    /// Not all heats of the race are saved here.
    HeatsMissing,
    /// The saved heats do not give the overall result there was, e.g. of
    /// an older version with other rules.
    DoesNotFit,
}

impl From<OverallAfter> for OverallAnswer {
    fn from(after: OverallAfter) -> Self {
        match after {
            OverallAfter::WorkedOut(id) => Self {
                id: id.0,
                worked_out: true,
                reason: None,
            },
            OverallAfter::Kept(id, why) => Self {
                id: id.0,
                worked_out: false,
                reason: Some(match why {
                    NotWorkedOut::HeatsMissing => OverallKept::HeatsMissing,
                    NotWorkedOut::DoesNotFit => OverallKept::DoesNotFit,
                }),
            },
        }
    }
}

/// `saved` as answered, with the consistency rating of its entries and its
/// track among `own`, whose logo `track_logo` knows.
fn detail(
    db: &Database,
    own: &OwnTracks,
    track_logo: &TrackLogoAddress,
    mut saved: SavedResult,
) -> Result<Detail, ApiError> {
    own.place(&mut saved);
    let own_track = own.track_of(&saved).map(str::to_owned);
    let track_logo = track_logo(own_track.as_deref(), saved.result.track.uuid);
    let consistency = rate(db, &saved)?;
    let counts_for_records = saved.counts_for_records();
    let series = db.assignments(saved.id).map_err(internal)?;
    let evening = db.evening_of_run(&saved.run).map_err(internal)?;
    Ok(Detail {
        id: saved.id.0,
        run: saved.run,
        name: saved.name,
        result: saved.result,
        certificate: saved.certificate,
        consistency,
        imported: saved.imported,
        own_track,
        track_logo,
        data_import: saved.past.map(|past| past.import),
        counts_for_records,
        series,
        evening,
        overall: None,
    })
}

/// The consistency rating of `saved`'s entries with the threshold for
/// outliers set now; the overall result of a race in heats rates the
/// heats of its run.
fn rate(db: &Database, saved: &SavedResult) -> Result<Vec<EntryConsistency>, ApiError> {
    let percent = db.consistency_outlier_percent().map_err(internal)?;
    let heats: Vec<RaceResult> = if saved.result.kind == ResultKind::Meeting {
        db.run_results(&saved.run)
            .map_err(internal)?
            .into_iter()
            .map(|saved| saved.result)
            .collect()
    } else {
        Vec::new()
    };
    Ok(saved.result.consistency(percent, &heats))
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
    with_giver(state, headers, staff_only, |db, _| work(db)).await
}

/// As [`with_db`], with the name of who does it for the logs if
/// `staff_only`.
async fn with_giver<T: Send + 'static>(
    state: &ResultState,
    headers: &HeaderMap,
    staff_only: bool,
    work: impl FnOnce(&Database, Option<CommandGiver>) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let auth = state.auth.clone();
    let db = state.db.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        let giver = if staff_only {
            auth.require(token.as_deref())?.giver()
        } else {
            None
        };
        let db = db.lock_or_recover();
        work(&db, giver)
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

/// As [`find`], with its track as it is here now, for a download.
fn find_placed(db: &Database, own: &OwnTracks, id: i64) -> Result<SavedResult, ApiError> {
    let mut saved = find(db, id)?;
    own.place(&mut saved);
    Ok(saved)
}

/// List saved results
///
/// Newest first, each as the list shows it.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/results",
    tag = "results",
    operation_id = "listResults",
    extensions(("x-stability" = json!("stable"))),
    responses((status = OK, description = "Every saved result", body = Vec<Summary>))
)]
async fn results(
    State(state): State<ResultState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<Summary>>> {
    let tracks = state.tracks.clone();
    with_db(&state, &headers, false, move |db| {
        let results = tracks.now().placed(db.results().map_err(internal)?);
        Ok(Json(results.into_iter().map(Summary::from).collect()))
    })
    .await
}

/// Lap records
///
/// The records of every track profile with laps in the saved results, by
/// its name: the track record and the best lap of each driver, car and
/// lane, the best time of each sector and the highest top speeds.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/records",
    tag = "records",
    operation_id = "listRecords",
    extensions(("x-stability" = json!("stable"))),
    responses((
        status = OK,
        description = "The records of every track profile",
        body = Vec<TrackRecords>
    ))
)]
async fn records(
    State(state): State<ResultState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<TrackRecords>>> {
    let tracks = state.tracks.clone();
    with_db(&state, &headers, false, move |db| {
        let results = tracks.now().placed(db.results().map_err(internal)?);
        Ok(Json(track_records(&results)))
    })
    .await
}

/// Which track's ghosts.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
struct GhostQuery {
    /// The track profile's id.
    track: String,
}

/// Laps to drive against
///
/// The laps the ghost of the race views drives against on a track
/// profile, counted as the records count them: the track record and the
/// best lap of each driver, each with its sector times where timing
/// points timed it. Empty for a track without saved laps.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/records/ghosts",
    tag = "records",
    operation_id = "getGhostLaps",
    extensions(("x-stability" = json!("experimental"))),
    params(GhostQuery),
    responses(
        (status = OK, description = "The laps to drive against", body = GhostLaps),
        (status = BAD_REQUEST, description = "No track given (`bad_request`)"),
    )
)]
async fn ghosts(
    State(state): State<ResultState>,
    headers: HeaderMap,
    query: Result<Query<GhostQuery>, QueryRejection>,
) -> ApiResult<Json<GhostLaps>> {
    let Ok(Query(GhostQuery { track })) = query else {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    };
    let kept = state.ghosts.clone();
    let tracks = state.tracks.clone();
    with_db(&state, &headers, false, move |db| {
        let stamp = db.results_stamp();
        let laps = match kept.lock_or_recover().as_ref() {
            Some((at, laps)) if *at == stamp => Some(laps.clone()),
            _ => None,
        };
        let laps = match laps {
            Some(laps) => laps,
            None => {
                let results = tracks.now().placed(db.results().map_err(internal)?);
                let laps = Arc::new(ghost_laps(&results));
                *kept.lock_or_recover() = Some((stamp, laps.clone()));
                laps
            }
        };
        Ok(Json(laps.get(&track).cloned().unwrap_or_default()))
    })
    .await
}

/// Read a saved result
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/results/{id}",
    tag = "results",
    operation_id = "getResult",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The result's id")),
    responses(
        (status = OK, description = "The result", body = Detail),
        (status = NOT_FOUND, description = "No such result (`unknown_result`)"),
    )
)]
async fn result(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<Detail>> {
    let own = state.tracks.now();
    let logo = state.track_logo.clone();
    with_db(&state, &headers, false, move |db| {
        Ok(Json(detail(db, &own, &logo, find(db, id)?)?))
    })
    .await
}

/// Where to look into a replay.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
struct ReplayAt {
    /// Where in the replay, in ms from its beginning; 0 if left out,
    /// its end if beyond.
    at_ms: Option<u64>,
}

/// A moment of a saved run's replay.
#[derive(Debug, Serialize, ToSchema)]
struct ReplayFrame {
    /// The name race control gave the run, if any.
    #[schema(required = true)]
    name: Option<String>,
    /// How long the replay lasts with its end screens, in ms.
    length_ms: u64,
    /// Where each run begins, in ms: one, or each heat of a race in heats.
    parts: Vec<u64>,
    /// What the race views show then, as the WebSocket's `replay` has it.
    snapshot: Snapshot,
}

/// Look into the replay of a saved result
///
/// What the race views show at a moment of the replay of a saved result:
/// the run as it was driven, worked out from the result (its laps at their
/// passes, pauses, penalties), the result as saved once the run is over,
/// with the winner screen; the overall result of a race in heats plays its
/// heats one after another. Race control plays a replay on every display
/// with the command `replay_start`; a display plays one for itself over
/// the WebSocket opened with `?replay=<id>`.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/results/{id}/replay",
    tag = "results",
    operation_id = "getResultReplay",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The result's id"), ReplayAt),
    responses(
        (status = OK, description = "The replay at that moment", body = ReplayFrame),
        (status = BAD_REQUEST, description = "`at_ms` is not a whole number (`bad_request`)"),
        (status = NOT_FOUND, description = "No such result (`unknown_result`)"),
        (status = CONFLICT, description = "An overall result whose heats are not saved: nothing to play back (`nothing_to_replay`)"),
    )
)]
async fn replay(
    State(state): State<ResultState>,
    Path(id): Path<i64>,
    axum::extract::Query(at): axum::extract::Query<ReplayAt>,
) -> ApiResult<Json<ReplayFrame>> {
    let replays = state.replays.clone();
    let built = tokio::task::spawn_blocking(move || replays(id))
        .await
        .map_err(internal)?;
    let replay = built.map_err(|code| match code {
        protocol::ErrorCode::UnknownResult => ApiError::Code(ErrorCode::UnknownResult),
        protocol::ErrorCode::NothingToReplay => ApiError::Code(ErrorCode::NothingToReplay),
        _ => ApiError::Code(ErrorCode::Internal),
    })?;
    Ok(Json(ReplayFrame {
        name: replay.name().map(str::to_owned),
        length_ms: replay.length_ms(),
        parts: replay.part_starts(),
        snapshot: replay.snapshot(at.at_ms.unwrap_or(0)),
    }))
}

/// A file to download, named after the result: `slotpilot-result-<id>`,
/// the name of its run made fit for a file name if it has one, and
/// `suffix`, e.g. `.csv`.
fn download(
    saved: &SavedResult,
    suffix: &str,
    content_type: &'static str,
    body: String,
) -> Response {
    let id = saved.id.0;
    let slug = saved.name.as_deref().map(run_name_slug).unwrap_or_default();
    let named = if slug.is_empty() {
        String::new()
    } else {
        format!("-{slug}")
    };
    let disposition = format!("attachment; filename=\"slotpilot-result-{id}{named}{suffix}\"");
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

/// Download a result as JSON
///
/// The result as a `slotpilot.result` file, with the name of its run if
/// it has one (`name`). The file name is `slotpilot-result-<id>.json`, the
/// name of the run made fit for a file name before `.json` if it has one
/// (e.g. `slotpilot-result-12-club-race.json`).
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/results/{id}/export.json",
    tag = "results",
    operation_id = "exportResultJson",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The result's id")),
    responses(
        (status = OK, description = "The file, to download", content_type = "application/json",
         body = ResultFormat,
         headers(("Content-Disposition" = String, description = "The file name"))),
        (status = NOT_FOUND, description = "No such result (`unknown_result`)"),
    )
)]
async fn export_json(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let own = state.tracks.now();
    with_db(&state, &headers, false, move |db| {
        let saved = find_placed(db, &own, id)?;
        let json = saved.result.to_file_json(saved.name.as_deref());
        Ok(download(&saved, ".json", "application/json", json))
    })
    .await
}

/// Download a result as CSV
///
/// One row per entry, after a header row; a run with a name begins with
/// a title row of the name alone. Named as the JSON file is.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/results/{id}/export.csv",
    tag = "results",
    operation_id = "exportResultCsv",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The result's id")),
    responses(
        (status = OK, description = "The file, to download", content_type = "text/csv",
         body = String,
         headers(("Content-Disposition" = String, description = "The file name"))),
        (status = NOT_FOUND, description = "No such result (`unknown_result`)"),
    )
)]
async fn export_csv(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    let own = state.tracks.now();
    with_db(&state, &headers, false, move |db| {
        let saved = find_placed(db, &own, id)?;
        let csv = saved.result.to_csv(&rate(db, &saved)?);
        let csv = titled_csv(saved.name.as_deref(), csv);
        Ok(download(&saved, ".csv", "text/csv; charset=utf-8", csv))
    })
    .await
}

/// Download the event log of a result as CSV
///
/// One row per event of the run; a title row with the name of the run
/// first if it has one. Named as the JSON file is, with `-events`.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/results/{id}/events.csv",
    tag = "results",
    operation_id = "exportResultEventsCsv",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The result's id")),
    responses(
        (status = OK, description = "The file, to download", content_type = "text/csv",
         body = String,
         headers(("Content-Disposition" = String, description = "The file name"))),
        (status = NOT_FOUND, description = "No such result (`unknown_result`)"),
    )
)]
async fn events_csv(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    with_db(&state, &headers, false, move |db| {
        let saved = find(db, id)?;
        let csv = titled_csv(saved.name.as_deref(), saved.result.events_csv());
        Ok(download(
            &saved,
            "-events.csv",
            "text/csv; charset=utf-8",
            csv,
        ))
    })
    .await
}

/// Download the sector times and top speeds of a result as CSV
///
/// One row per lap; a title row with the name of the run first if it has
/// one. Named as the JSON file is, with `-timing`.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/results/{id}/timing.csv",
    tag = "results",
    operation_id = "exportResultTimingCsv",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The result's id")),
    responses(
        (status = OK, description = "The file, to download", content_type = "text/csv",
         body = String,
         headers(("Content-Disposition" = String, description = "The file name"))),
        (status = NOT_FOUND, description = "No such result (`unknown_result`)"),
    )
)]
async fn timing_csv(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Response> {
    with_db(&state, &headers, false, move |db| {
        let saved = find(db, id)?;
        let csv = titled_csv(saved.name.as_deref(), saved.result.timing_csv());
        Ok(download(
            &saved,
            "-timing.csv",
            "text/csv; charset=utf-8",
            csv,
        ))
    })
    .await
}

/// A penalty to give in a saved result.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct GivePenalty {
    /// The entry: its lane (from 1; none in the overall result of a race
    /// in heats) and driver.
    #[serde(default)]
    lane: Option<usize>,
    #[serde(default)]
    driver: Option<i64>,
    /// What it takes: a time above 0, laps above 0, a stop-and-go with a
    /// replacement time above 0 (times in milliseconds), or
    /// disqualification.
    penalty: ResultPenaltyKind,
    /// Which of the entry's runs, counting from 1, in a qualifying of
    /// several; missing: the last. Laps are struck within it.
    #[serde(default)]
    #[schema(minimum = 1)]
    run: Option<usize>,
    /// What it is for, e.g. the name of the catalog entry; at most 60
    /// characters, unless the catalog of the result's race profile has
    /// it.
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

/// Changes result `id` with `change`, which says what it did, and saves
/// it, with what follows from it in the other results of its run, for race
/// control: never a result of the run the session holds. The
/// result's event log names who did it, and the log of commands keeps
/// it.
async fn change_result(
    state: &ResultState,
    headers: &HeaderMap,
    id: i64,
    change: impl FnOnce(&mut RaceResult) -> Result<ResultChange, ApiError> + Send + 'static,
) -> ApiResult<Json<Detail>> {
    let run_under_way = state.run_under_way.clone();
    let own = state.tracks.now();
    let logo = state.track_logo.clone();
    with_giver(state, headers, true, move |db, giver| {
        let mut saved = find(db, id)?;
        // The session is asked before the database is used, so the locks
        // are never taken the other way round.
        if run_under_way().as_deref() == Some(saved.run.as_str()) {
            return Err(ApiError::Code(ErrorCode::RunUnderWay));
        }
        let logged = saved.result.events.len();
        let done = change(&mut saved.result)?;
        for event in &mut saved.result.events[logged..] {
            event.by = giver.clone();
        }
        let overall = db
            .save_changed_result(saved.id, &saved.result)
            .map_err(internal)?;
        command_log::write(db, &command_log::on_result(&saved, done, giver));
        Ok(Json(Detail {
            overall: overall.map(Into::into),
            ..detail(db, &own, &logo, find(db, id)?)?
        }))
    })
    .await
}

/// Give a penalty in a saved result
///
/// Classifies the result again. Not for the run still under way: race
/// control gives those over the WebSocket.
///
/// In a heat of a race in heats the overall result is worked out anew as
/// well; `overall` says so.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/results/{id}/penalties",
    tag = "results",
    operation_id = "giveResultPenalty",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The result's id")),
    request_body = GivePenalty,
    responses(
        (status = OK, description = "The result with the penalty", body = Detail),
        (status = BAD_REQUEST, description = "Not the expected JSON, a penalty of nothing, \
                                              more than 10000 laps at once, or a name too long \
                                              (`bad_request`)"),
        (status = NOT_FOUND, description = "No such result (`unknown_result`) or entry \
                                            (`unknown_entry`)"),
        (status = CONFLICT, description = "The result takes no such penalty \
                                           (`penalty_not_allowed`), or belongs to the run \
                                           under way (`run_under_way`)"),
        NeedsLogin,
    )
)]
async fn give_penalty(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<GivePenalty>, JsonRejection>,
) -> ApiResult<Json<Detail>> {
    let Ok(Json(body)) = body else {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    };
    let too_many_laps = matches!(
        body.penalty,
        ResultPenaltyKind::Laps { laps } if laps > MAX_PENALTY_LAPS
    );
    if body.penalty.is_nothing() || too_many_laps {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    }
    let name = body
        .name
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    let target = PenaltyTarget {
        lane: body.lane,
        driver: body.driver,
        run: body.run,
    };
    let race_catalog = state.race_catalog.clone();
    let own = state.tracks.now();
    change_result(&state, &headers, id, move |result| {
        let race = &result.race_profile.id;
        let race = own.race_of(race).unwrap_or(race);
        // A longer name from a race profile written before the limit.
        if name.as_deref().is_some_and(|name| {
            name.chars().count() > MAX_PENALTY_NAME_CHARS
                && !race_catalog(race).iter().any(|named| named == name)
        }) {
            return Err(ApiError::Code(ErrorCode::BadRequest));
        }
        result
            .give_penalty(target, body.penalty, name)
            .map(|id| ResultChange::Penalty { id, revoked: false })
            .map_err(penalty_error)
    })
    .await
}

/// Take back a penalty in a saved result
///
/// Classifies the result again; the penalty keeps its id, marked as taken
/// back.
///
/// In a heat of a race in heats the overall result is worked out anew as
/// well; `overall` says so.
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/results/{id}/penalties/{penalty}",
    tag = "results",
    operation_id = "revokeResultPenalty",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = i64, Path, description = "The result's id"),
        ("penalty" = usize, Path, description = "The penalty's id in the result"),
    ),
    responses(
        (status = OK, description = "The result without the penalty", body = Detail),
        (status = NOT_FOUND, description = "No such result (`unknown_result`) or penalty \
                                            (`unknown_penalty`)"),
        (status = CONFLICT, description = "Taken back already (`penalty_revoked`), the result \
                                           has no penalties (`penalty_not_allowed`), or it \
                                           belongs to the run under way (`run_under_way`)"),
        NeedsLogin,
    )
)]
async fn revoke_penalty(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path((id, penalty)): Path<(i64, usize)>,
) -> ApiResult<Json<Detail>> {
    change_result(&state, &headers, id, move |result| {
        result
            .revoke_penalty(penalty)
            .map(|()| ResultChange::Penalty {
                id: penalty,
                revoked: true,
            })
            .map_err(penalty_error)
    })
    .await
}

/// A correction to make in a saved result.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct MakeCorrection {
    /// The entry: its lane (from 1) and driver.
    #[serde(default)]
    lane: Option<usize>,
    #[serde(default)]
    driver: Option<i64>,
    /// Which of the entry's runs, counting from 1, in a qualifying of
    /// several; missing: the last. Laps count within it.
    #[serde(default)]
    #[schema(minimum = 1)]
    run: Option<usize>,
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

/// Correct laps in a saved result
///
/// Applies the corrections in force again and classifies the result
/// again. Not for the run still under way.
///
/// In a heat of a race in heats the overall result is worked out anew as
/// well; `overall` says so.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/results/{id}/corrections",
    tag = "results",
    operation_id = "correctResult",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The result's id")),
    request_body = MakeCorrection,
    responses(
        (status = OK, description = "The corrected result", body = Detail),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such result (`unknown_result`) or entry \
                                            (`unknown_entry`)"),
        (status = CONFLICT, description = "The result takes no corrections \
                                           (`correction_not_allowed`), no such lap \
                                           (`no_such_lap`), a lap time out of range \
                                           (`invalid_lap_time`), laps that cannot be added or \
                                           taken off (`invalid_laps`), or the result belongs to \
                                           the run under way (`run_under_way`)"),
        NeedsLogin,
    )
)]
async fn correct(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<MakeCorrection>, JsonRejection>,
) -> ApiResult<Json<Detail>> {
    let Ok(Json(body)) = body else {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    };
    let target = PenaltyTarget {
        lane: body.lane,
        driver: body.driver,
        run: body.run,
    };
    change_result(&state, &headers, id, move |result| {
        result
            .correct(target, body.correction)
            .map(|id| ResultChange::Correction { id, revoked: false })
            .map_err(correction_error)
    })
    .await
}

/// Take back a correction in a saved result
///
/// Only the latest correction of an entry still in force.
///
/// In a heat of a race in heats the overall result is worked out anew as
/// well; `overall` says so.
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/results/{id}/corrections/{correction}",
    tag = "results",
    operation_id = "revokeResultCorrection",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = i64, Path, description = "The result's id"),
        ("correction" = usize, Path, description = "The correction's id in the result"),
    ),
    responses(
        (status = OK, description = "The result without the correction", body = Detail),
        (status = NOT_FOUND, description = "No such result (`unknown_result`) or correction \
                                            (`unknown_correction`)"),
        (status = CONFLICT, description = "Not the entry's latest correction in force \
                                           (`not_latest_correction`), the result takes no \
                                           corrections (`correction_not_allowed`), or it \
                                           belongs to the run under way (`run_under_way`)"),
        NeedsLogin,
    )
)]
async fn revoke_correction(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path((id, correction)): Path<(i64, usize)>,
) -> ApiResult<Json<Detail>> {
    change_result(&state, &headers, id, move |result| {
        result
            .revoke_correction(correction)
            .map(|()| ResultChange::Correction {
                id: correction,
                revoked: true,
            })
            .map_err(correction_error)
    })
    .await
}

/// Set the texts on a result's certificates
///
/// Event, place, date and the line under the signature, kept with the
/// result so that certificates printed again look the same. Outer spaces
/// are removed; each text may be empty and has at most 200 characters.
/// Also for the run under way: the texts are not part of the result's
/// document.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/results/{id}/certificate",
    tag = "results",
    operation_id = "setResultCertificate",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The result's id")),
    request_body = CertificateTexts,
    responses(
        (status = OK, description = "The result with the texts", body = Detail),
        (status = BAD_REQUEST, description = "Not the expected JSON, or a text over 200 \
                                              characters (`bad_request`)"),
        (status = NOT_FOUND, description = "No such result (`unknown_result`)"),
        NeedsLogin,
    )
)]
async fn set_certificate(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<CertificateTexts>, JsonRejection>,
) -> ApiResult<Json<Detail>> {
    let Ok(Json(body)) = body else {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    };
    let texts = body.trimmed();
    if !texts.fits() {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    }
    let own = state.tracks.now();
    let logo = state.track_logo.clone();
    with_db(&state, &headers, true, move |db| {
        if !db
            .set_result_certificate(ResultId(id), Some(&texts))
            .map_err(internal)?
        {
            return Err(ApiError::Code(ErrorCode::UnknownResult));
        }
        Ok(Json(detail(db, &own, &logo, find(db, id)?)?))
    })
    .await
}

/// Forget the texts on a result's certificates
///
/// The certificates show the texts filled in from the result again.
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/results/{id}/certificate",
    tag = "results",
    operation_id = "forgetResultCertificate",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The result's id")),
    responses(
        (status = OK, description = "The result without texts", body = Detail),
        (status = NOT_FOUND, description = "No such result (`unknown_result`)"),
        NeedsLogin,
    )
)]
async fn forget_certificate(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<Detail>> {
    let own = state.tracks.now();
    let logo = state.track_logo.clone();
    with_db(&state, &headers, true, move |db| {
        if !db
            .set_result_certificate(ResultId(id), None)
            .map_err(internal)?
        {
            return Err(ApiError::Code(ErrorCode::UnknownResult));
        }
        Ok(Json(detail(db, &own, &logo, find(db, id)?)?))
    })
    .await
}

/// How certificates are printed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct CertificateSettings {
    /// The design chosen last, offered first: the name of a design built
    /// into the UI (`classic`, `motorsport`, `minimal`, `retro`, `kids`)
    /// or the id of a certificate design of a package, `<package>/<part>`
    /// (`GET /api/certificate-designs`).
    #[schema(pattern = "^[a-z0-9][a-z0-9-]{0,39}(/[a-z0-9][a-z0-9-]{0,39})?$")]
    design: String,
}

/// The design that applies with `choice`: a design of one's own that is
/// gone or has a problem gives the classic one.
fn applying(
    choice: CertificateChoice,
    extensions: &Extensions,
) -> Result<CertificateChoice, ApiError> {
    if let CertificateChoice::Own(id) = &choice {
        let usable = extensions
            .certificate_design(id)
            .map_err(internal)?
            .is_some_and(|entry| entry.problem.is_none());
        if !usable {
            return Ok(CertificateChoice::default());
        }
    }
    Ok(choice)
}

/// Read the certificate settings
///
/// For everyone: anyone may print certificates. `design` is the design
/// that applies: a design of one's own chosen that is gone or has a
/// problem gives `classic` (the choice stays kept until the next).
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/settings/certificates",
    tag = "settings",
    operation_id = "getCertificateSettings",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The settings", body = CertificateSettings))
)]
async fn certificate_settings(
    State(state): State<ResultState>,
    headers: HeaderMap,
) -> ApiResult<Json<CertificateSettings>> {
    let extensions = state.extensions.clone();
    let chosen = with_db(&state, &headers, false, |db| {
        db.certificate_choice().map_err(internal)
    })
    .await?;
    // The packages are read without holding the database.
    let applying = tokio::task::spawn_blocking(move || applying(chosen, &extensions))
        .await
        .unwrap_or_else(|error| Err(internal(error)))?;
    Ok(Json(CertificateSettings {
        design: applying.as_setting().to_owned(),
    }))
}

/// Change the certificate settings
///
/// The print view sends the design chosen, so it is offered first next
/// time: a design built in by its name, or a design of one's own without
/// a problem by its id.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/settings/certificates",
    tag = "settings",
    operation_id = "setCertificateSettings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = CertificateSettings,
    responses(
        (status = OK, description = "The settings now", body = CertificateSettings),
        (status = BAD_REQUEST, description = "Not the expected JSON, e.g. a design that is \
                                              neither a name nor an id (`bad_request`)"),
        (status = NOT_FOUND, description = "No design of one's own with that id \
                                            (`unknown_certificate_design`)"),
        (status = CONFLICT, description = "The design has a problem \
                                           (`certificate_design_unusable`, with `reason`)"),
        NeedsLogin,
    )
)]
async fn set_certificate_settings(
    State(state): State<ResultState>,
    headers: HeaderMap,
    body: Result<Json<CertificateSettings>, JsonRejection>,
) -> ApiResult<Json<CertificateSettings>> {
    let Ok(Json(body)) = body else {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    };
    let db = state.db.clone();
    let auth = state.auth.clone();
    let extensions = state.extensions.clone();
    let token = credential(&headers);
    let result = tokio::task::spawn_blocking(move || {
        auth.require(token.as_deref())?;
        let choice = CertificateChoice::parse(&body.design).ok_or_else(|| {
            ApiError::Code(ErrorCode::BadRequest).with_detail(format!(
                "{:?} is neither a design built in nor the id of one of one's own",
                body.design
            ))
        })?;
        if let CertificateChoice::Own(id) = &choice {
            crate::certificate_api::usable_design(&extensions, id)?;
        }
        db.lock_or_recover()
            .set_certificate_choice(&choice)
            .map_err(internal)?;
        Ok(Json(CertificateSettings {
            design: choice.as_setting().to_owned(),
        }))
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

/// How saved results are worked out when shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct ResultSettings {
    /// The consistency rating leaves out laps more than this many percent
    /// slower than the driver's median, 1 to 1000; 50 unless set. It
    /// applies to every result, also those saved before.
    #[schema(minimum = 1, maximum = 1000)]
    outlier_percent: u32,
}

/// Runs `work` on the database where it may block, for administrators.
async fn with_admin<T: Send + 'static>(
    state: &ResultState,
    headers: &HeaderMap,
    work: impl FnOnce(&mut Database) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let db = state.db.clone();
    let auth = state.auth.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        auth.require_role(token.as_deref(), Role::Admin)?;
        let mut db = db.lock_or_recover();
        work(&mut db)
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

/// Read how saved results are worked out
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/settings/results",
    tag = "settings",
    operation_id = "getResultSettings",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The settings", body = ResultSettings),
        NeedsLogin,
    )
)]
async fn result_settings(
    State(state): State<ResultState>,
    headers: HeaderMap,
) -> ApiResult<Json<ResultSettings>> {
    with_admin(&state, &headers, |db| {
        let outlier_percent = db.consistency_outlier_percent().map_err(internal)?;
        Ok(Json(ResultSettings { outlier_percent }))
    })
    .await
}

/// Change how saved results are worked out
///
/// Applies to every result the next time it is shown or exported.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/settings/results",
    tag = "settings",
    operation_id = "setResultSettings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = ResultSettings,
    responses(
        (status = OK, description = "The settings as saved", body = ResultSettings),
        (status = BAD_REQUEST, description = "Not the expected JSON, or a threshold out of \
                                              range (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn set_result_settings(
    State(state): State<ResultState>,
    headers: HeaderMap,
    body: Result<Json<ResultSettings>, JsonRejection>,
) -> ApiResult<Json<ResultSettings>> {
    let Json(body) = body?;
    if !OUTLIER_PERCENTS.contains(&body.outlier_percent) {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    }
    with_admin(&state, &headers, move |db| {
        db.set_consistency_outlier_percent(body.outlier_percent)
            .map_err(internal)?;
        Ok(Json(body))
    })
    .await
}

/// Delete a saved result
///
/// Its laps leave the records. The last result of a run takes the name of
/// the run along, unless the run is still under way.
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/results/{id}",
    tag = "results",
    operation_id = "deleteResult",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The result's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No such result (`unknown_result`)"),
        NeedsLogin,
    )
)]
async fn delete(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let under_way = state.run_under_way.clone();
    with_giver(&state, &headers, true, move |db, giver| {
        // One that cannot be read can still be deleted.
        let saved = db.result(ResultId(id)).map_err(internal)?;
        if !db.delete_result(ResultId(id)).map_err(internal)? {
            return Err(ApiError::Code(ErrorCode::UnknownResult));
        }
        // The run under way keeps its name for the results to come.
        if let Some(saved) = &saved
            && let Some(name) = &saved.name
            && under_way().as_deref() == Some(saved.run.as_str())
        {
            db.set_run_name(&saved.run, Some(name))
                .map_err(|error| internal(format!("{error:?}")))?;
        }
        if let Some(saved) = saved {
            let deleted = command_log::on_result(&saved, ResultChange::Deleted, giver);
            command_log::write(db, &deleted);
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The name to give a run.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = RunNameBody)]
struct RunNameBody {
    /// At most 60 characters, trimmed; empty or `null` takes the name
    /// away.
    #[schema(required = true)]
    name: Option<String>,
}

/// A run and its name.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = RunName)]
struct RunName {
    /// The run's id, as its results carry it (`run`).
    run: String,
    /// The name kept; `null`: none.
    #[schema(required = true)]
    name: Option<String>,
}

/// Name a run
///
/// Gives a run (every result of it: the heats of a race in heats and its
/// overall result) a name, e.g. "Club race December", or takes it away
/// (empty or `null`). The run has a result saved, or is the run under way.
/// The results, their exports and the replays carry the name; the start
/// command names a run as it begins.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/runs/{run}/name",
    tag = "results",
    operation_id = "setRunName",
    extensions(("x-stability" = json!("experimental"))),
    params(("run" = String, Path, description = "The run's id, as its results carry it")),
    request_body = RunNameBody,
    responses(
        (status = OK, description = "The name kept", body = RunName),
        (status = BAD_REQUEST, description = "No body of a name (`bad_request`); a name too \
                                              long (`name_too_long`)"),
        (status = NOT_FOUND, description = "No result of the run is saved and it is not \
                                            the run under way (`unknown_result`)"),
        NeedsLogin,
    )
)]
async fn set_run_name(
    State(state): State<ResultState>,
    headers: HeaderMap,
    Path(run): Path<String>,
    body: Result<Json<RunNameBody>, JsonRejection>,
) -> ApiResult<Json<RunName>> {
    let Json(RunNameBody { name }) = body?;
    let under_way = state.run_under_way.clone();
    with_db(&state, &headers, true, move |db| {
        let known = db.run_has_results(&run).map_err(internal)?
            || under_way().as_deref() == Some(run.as_str());
        if !known {
            return Err(ApiError::Code(ErrorCode::UnknownResult));
        }
        let name = db
            .set_run_name(&run, name.as_deref())
            .map_err(|error| match error {
                RecordError::Invalid(Invalid::NameTooLong) => {
                    ApiError::Code(ErrorCode::NameTooLong)
                }
                RecordError::Invalid(_) => ApiError::Code(ErrorCode::BadRequest),
                other => internal(format!("{other:?}")),
            })?;
        Ok(Json(RunName { run, name }))
    })
    .await
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;

    use axum::http::Method;
    use serde_json::{Value, json};
    use slotpilot_store::{
        RESULT_FORMAT, RESULT_VERSION, ResultCar, ResultEntry, ResultKind, ResultProfile,
        ResultTrack,
    };

    use super::*;
    use crate::test_support;

    struct Fixture {
        service: Router,
        token: String,
        db: Arc<Mutex<Database>>,
        tracks: SharedTracks,
        _folder: tempfile::TempDir,
    }

    fn fixture() -> Fixture {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let auth = Auth::shared(db.clone());
        let token = auth.setup("Anna", "anna-password").unwrap().token;
        let tracks = SharedTracks::default();
        Fixture {
            service: router(ResultState {
                auth,
                db: db.clone(),
                tracks: tracks.clone(),
                run_under_way: Arc::new(|| Some("live".to_owned())),
                track_logo: Arc::new(|_, _| None),
                replays: {
                    let db = db.clone();
                    Arc::new(move |id| {
                        let db = db.lock_or_recover();
                        let saved = db
                            .result(ResultId(id))
                            .unwrap()
                            .ok_or(protocol::ErrorCode::UnknownResult)?;
                        let run = db.run_results(&saved.run).unwrap();
                        Replay::new(&saved, &run, Default::default())
                            .ok_or(protocol::ErrorCode::NothingToReplay)
                    })
                },
                ghosts: GhostCache::default(),
                extensions: Extensions::new(folder.path()),
                race_catalog: Arc::new(|id| {
                    if id == "laps-2" {
                        vec!["o".repeat(MAX_PENALTY_NAME_CHARS + 5)]
                    } else {
                        Vec::new()
                    }
                }),
            })
            .split_for_parts()
            .0,
            token,
            db,
            tracks,
            _folder: folder,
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
            let request =
                test_support::request(method, path, logged_in.then_some(self.token.as_str()));
            let request = match body {
                Some(body) => request
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body.to_string())),
                None => request.body(Body::empty()),
            }
            .unwrap();
            let reply = test_support::send(&self.service, request).await;
            Reply {
                status: reply.status,
                headers: reply.headers,
                body: String::from_utf8(reply.bytes.to_vec()).unwrap(),
            }
        }

        fn save(&self, run: &str) -> i64 {
            let db = self.db.lock().unwrap();
            db.save_result(run, &sample()).unwrap().0
        }
    }

    fn sample() -> RaceResult {
        RaceResult {
            gauges: None,
            metre_lap_end: false,
            marks_per_lap: None,
            bracket: None,
            rain: Vec::new(),
            format: RESULT_FORMAT.to_owned(),
            version: RESULT_VERSION,
            kind: ResultKind::Race,
            heat: None,
            started_at: "2026-12-06T14:00:00Z".to_owned(),
            ended_at: "2026-12-06T14:05:00Z".to_owned(),
            track: ResultTrack::named("home", "Home"),
            race_profile: ResultProfile {
                id: "laps-2".to_owned(),
                name: "2 laps".to_owned(),
            },
            mini: false,
            length: Some(ResultLength::Laps { laps: 2 }),
            entries: vec![ResultEntry {
                runs: Vec::new(),
                reaction_s: None,
                start_gap_s: None,
                metre_lap: None,
                levels: None,
                shared_place: None,
                knocked_out: None,
                tires: None,
                position: 1,
                lane: Some(1),
                driver: Some(ResultDriver {
                    id: 7,
                    name: "Anna".to_owned(),
                    short_name: "ANN".to_owned(),
                    birth_year: None,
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
                seed: None,
                lap_times_s: vec![4.1, 4.0],
                timed_laps: Vec::new(),
                laps_off_pace: Vec::new(),
                lap_timing: Vec::new(),
                scale: None,
                pit_stops: Vec::new(),
                disqualified: false,
                named_best_lap_s: None,
                untimed_laps: 0,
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
            ranking: Default::default(),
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
    async fn everyone_reads_the_ghosts_laps_kept_until_the_results_change() {
        let f = fixture();
        let path = "/api/records/ghosts?track=home";
        let reply = f.call(Method::GET, path, false).await;
        assert_eq!(
            (reply.status, reply.json()),
            (StatusCode::OK, json!({"record": null, "drivers": []}))
        );
        let id = f.save("run-a");
        let ghosts = f.call(Method::GET, path, false).await.json();
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/GhostLaps"}), &ghosts);
        assert_eq!(ghosts["record"]["time_ms"], 4_000);
        assert_eq!(ghosts["record"]["result"], id);
        assert_eq!(ghosts["drivers"][0]["driver"]["name"], "Anna");
        let other = f
            .call(Method::GET, "/api/records/ghosts?track=club", false)
            .await;
        assert_eq!(other.json(), json!({"record": null, "drivers": []}));
        f.call(Method::DELETE, &format!("/api/results/{id}"), true)
            .await;
        let reply = f.call(Method::GET, path, false).await;
        assert_eq!(reply.json(), json!({"record": null, "drivers": []}));
        let reply = f.call(Method::GET, "/api/records/ghosts", false).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn the_sample_race_is_no_saved_result() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = crate::app::tests::app_on(&folder, db.clone());
        let saved = db
            .lock()
            .unwrap()
            .save_result("run-a", &sample())
            .unwrap()
            .0;
        assert!(saved > crate::sample::SAMPLE_RESULT);
        // Wired as the service does.
        let service = router(ResultState {
            auth: Auth::shared(db.clone()),
            db: db.clone(),
            tracks: app.own_tracks().clone(),
            run_under_way: Arc::new(|| None),
            track_logo: {
                let app = app.clone();
                Arc::new(move |own, foreign| app.track_logo(own, foreign))
            },
            replays: {
                let app = app.clone();
                Arc::new(move |id| app.replay_of(id))
            },
            ghosts: GhostCache::default(),
            extensions: app.extensions().clone(),
            race_catalog: Arc::new(|_| Vec::new()),
        })
        .split_for_parts()
        .0;
        let request = test_support::request(Method::GET, "/api/results/0/replay", None);
        let reply = test_support::send(&service, request.body(Body::empty()).unwrap()).await;
        test_support::assert_problem(&reply, ErrorCode::UnknownResult);
        let (status, list) =
            test_support::call(&service, Method::GET, "/api/results", None, None).await;
        assert_eq!(status, StatusCode::OK);
        let ids: Vec<&Value> = list.as_array().unwrap().iter().map(|r| &r["id"]).collect();
        assert_eq!(ids, [&json!(saved)]);
        // Only a display's own replay knows it.
        assert_eq!(app.own_replay(0).unwrap().result(), 0);
        let start = json!({"type": "replay_start", "result": 0});
        let staff = Some(slotpilot_store::Role::RaceControl);
        assert_eq!(
            app.command(serde_json::from_value(start).unwrap(), staff),
            Err(protocol::ErrorCode::UnknownResult)
        );
    }

    #[tokio::test]
    async fn an_overall_result_without_its_heats_has_nothing_to_replay() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = crate::app::tests::app_on(&folder, db.clone());
        // Imported from a series, or its heats deleted one by one.
        let mut overall = sample();
        overall.kind = ResultKind::Meeting;
        overall.entries[0].lane = None;
        let id = db
            .lock()
            .unwrap()
            .save_result("import-a", &overall)
            .unwrap()
            .0;
        let service = router(ResultState {
            auth: Auth::shared(db.clone()),
            db: db.clone(),
            tracks: app.own_tracks().clone(),
            run_under_way: Arc::new(|| None),
            track_logo: {
                let app = app.clone();
                Arc::new(move |own, foreign| app.track_logo(own, foreign))
            },
            replays: {
                let app = app.clone();
                Arc::new(move |id| app.replay_of(id))
            },
            ghosts: GhostCache::default(),
            extensions: app.extensions().clone(),
            race_catalog: Arc::new(|_| Vec::new()),
        })
        .split_for_parts()
        .0;
        let path = format!("/api/results/{id}/replay");
        let request = test_support::request(Method::GET, &path, None);
        let reply = test_support::send(&service, request.body(Body::empty()).unwrap()).await;
        test_support::assert_problem(&reply, ErrorCode::NothingToReplay);
        assert_eq!(
            app.own_replay(id).err(),
            Some(protocol::ErrorCode::NothingToReplay)
        );
        // Race control is refused, and displays still connect.
        let start = json!({"type": "replay_start", "result": id});
        let staff = Some(slotpilot_store::Role::RaceControl);
        assert_eq!(
            app.command(serde_json::from_value(start).unwrap(), staff),
            Err(protocol::ErrorCode::NothingToReplay)
        );
        assert_eq!(app.replay_json(), r#"{"type":"replay","replay":null}"#);
        let _ = app.feed();
    }

    /// Its logo is that of the package it came with: in the result, in its
    /// replay and at its own address.
    #[tokio::test]
    async fn a_result_of_a_foreign_track_has_the_logo_of_that_track() {
        use crate::roster::tests::PNG;
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = crate::app::tests::app_on(&folder, db.clone());
        let uuid = slotpilot_store::new_uuid();
        let mut result = sample();
        // The id says nothing here, though a profile has it.
        result.track.id = "standard".to_owned();
        result.track.uuid = Some(uuid);
        let save = |result: &RaceResult| {
            let db = db.lock().unwrap();
            db.save_imported_result("theirs", result).unwrap().0
        };
        let id = save(&result);
        let logo = || app.track_logo(None, Some(uuid));
        assert_eq!(logo(), None);
        let logos = app.roster().photos().foreign_tracks();
        logos
            .save(slotpilot_store::ForeignTrackLogo(uuid), PNG)
            .unwrap();
        let address = logo().unwrap();
        assert!(address.starts_with(&format!("/api/foreign-tracks/{uuid}/logo?v=")));

        let service = router(ResultState {
            auth: Auth::shared(db.clone()),
            db: db.clone(),
            tracks: app.own_tracks().clone(),
            run_under_way: Arc::new(|| None),
            track_logo: {
                let app = app.clone();
                Arc::new(move |own, foreign| app.track_logo(own, foreign))
            },
            replays: Arc::new(|_| Err(protocol::ErrorCode::UnknownResult)),
            ghosts: GhostCache::default(),
            extensions: app.extensions().clone(),
            race_catalog: Arc::new(|_| Vec::new()),
        })
        .merge(crate::profile_api::router(
            crate::profile_api::ProfileState {
                auth: Auth::shared(db.clone()),
                app: app.clone(),
            },
        ))
        .split_for_parts()
        .0;
        let get = async |path: &str| {
            let request = test_support::request(Method::GET, path, None);
            test_support::send(&service, request.body(Body::empty()).unwrap()).await
        };
        let detail = get(&format!("/api/results/{id}")).await.json();
        assert_eq!(detail["own_track"], Value::Null);
        assert_eq!(detail["track_logo"], address);
        let replay = app.replay_of(id).unwrap();
        assert_eq!(replay.snapshot(0).track.logo, Some(address.clone()));
        assert_eq!(get(&address).await.status, StatusCode::OK);
        let other = slotpilot_store::new_uuid();
        for uuid in [other.to_string(), "..%2Fstandard".to_owned()] {
            let reply = get(&format!("/api/foreign-tracks/{uuid}/logo")).await;
            test_support::assert_problem(&reply, ErrorCode::UnknownTrack);
        }
    }

    #[tokio::test]
    async fn a_result_is_given_with_the_track_here_it_was_driven_on() {
        let f = fixture();
        let uuid = slotpilot_store::new_uuid();
        let json = include_str!("../../../schemas/examples/track.v2.minimal.json");
        let mut profile = slotpilot_store::TrackProfile::from_json("home-2", json).unwrap();
        profile.uuid = Some(uuid);
        f.tracks
            .set(slotpilot_store::OwnTracks::of(std::slice::from_ref(
                &profile,
            )));
        let mut result = sample();
        result.track.uuid = Some(uuid);
        let save = |imported: bool, result: &RaceResult| {
            let db = f.db.lock().unwrap();
            if imported {
                db.save_imported_result("theirs", result).unwrap().0
            } else {
                db.save_result("ours", result).unwrap().0
            }
        };
        let get = async |path: String| f.call(Method::GET, &path, false).await;
        // The profile has another id than when it was driven.
        for imported in [false, true] {
            let id = save(imported, &result);
            let detail = get(format!("/api/results/{id}")).await.json();
            assert_eq!(detail["own_track"], "home-2", "{imported}");
            assert_eq!(detail["result"]["track"]["id"], "home-2", "{imported}");
            let file = get(format!("/api/results/{id}/export.json")).await.json();
            assert_eq!(file["track"]["id"], "home-2");
            assert_eq!(file["track"]["uuid"], uuid.to_string());
            let csv = get(format!("/api/results/{id}/export.csv")).await.body;
            assert!(csv.contains(&format!(",Home,{uuid},")), "{csv}");
        }
        // Without its UUID one from elsewhere is on no track here.
        result.track.uuid = None;
        let id = save(true, &result);
        let detail = get(format!("/api/results/{id}")).await.json();
        assert_eq!(detail["own_track"], Value::Null);
        assert_eq!(
            detail["result"]["track"],
            json!({"id": "home", "name": "Home"})
        );
        let records = get("/api/records".to_owned()).await.json();
        let tracks: Vec<&Value> = (records.as_array().unwrap().iter())
            .map(|records| &records["track"]["id"])
            .collect();
        assert_eq!(tracks, [&json!("home-2")]);
        // What is stored stays as it was saved.
        let stored = f.db.lock().unwrap().results().unwrap();
        assert!(stored.iter().all(|saved| saved.result.track.id == "home"));
    }

    #[tokio::test]
    async fn answers_match_the_specification() {
        let f = fixture();
        let id = f.save("run-a");
        let list = f.call(Method::GET, "/api/results", false).await.json();
        crate::openapi::assert_matches(
            json!({"type": "array", "items": {"$ref": "#/components/schemas/ResultSummary"}}),
            &list,
        );
        let path = format!("/api/results/{id}");
        let detail = f.call(Method::GET, &path, false).await.json();
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/SavedResult"}),
            &detail,
        );
        let path = format!("/api/results/{id}/replay?at_ms=1500");
        let reply = f.call(Method::GET, &path, false).await;
        assert_eq!(reply.status, StatusCode::OK);
        let frame = reply.json();
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/ReplayFrame"}), &frame);
        assert_eq!(frame["snapshot"]["elapsed_ms"], 1500);
        let reply = f.call(Method::GET, "/api/results/999/replay", false).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        let records = f.call(Method::GET, "/api/records", false).await.json();
        assert!(!records.as_array().unwrap().is_empty());
        crate::openapi::assert_matches(
            json!({"type": "array", "items": {"$ref": "#/components/schemas/TrackRecords"}}),
            &records,
        );
        // A result that breaks its format does not.
        let mut broken = detail.clone();
        broken["result"]["entries"][0]["lap_times_s"] = json!("fast");
        let checked = std::panic::catch_unwind(|| {
            crate::openapi::assert_matches(
                json!({"$ref": "#/components/schemas/SavedResult"}),
                &broken,
            )
        });
        assert!(checked.is_err());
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
        assert_eq!(reply.json(), test_support::problem_named("unknown_result"));
    }

    /// A race of one entry, driver 7, with these laps.
    fn with_laps(laps: &[f64]) -> RaceResult {
        let mut result = sample();
        result.entries[0].lap_times_s = laps.to_vec();
        result.entries[0].laps = laps.len();
        result.entries[0].time_s = Some(laps.iter().sum());
        result
    }

    #[tokio::test]
    async fn results_are_rated_for_consistency_with_the_threshold_set() {
        let f = fixture();
        let laps = [6.0, 4.0, 4.2, 4.0, 4.2, 4.0, 4.2, 6.5];
        let id = {
            let db = f.db.lock().unwrap();
            db.save_result("run", &with_laps(&laps)).unwrap().0
        };
        let path = format!("/api/results/{id}");
        let detail = f.call(Method::GET, &path, false).await.json();
        assert_eq!(
            detail["consistency"],
            json!([{"spread_s": 0.1, "counted": 6, "left_out": 2, "race_spread_s": null}])
        );
        let csv = f
            .call(Method::GET, &format!("{path}/export.csv"), false)
            .await
            .body;
        assert!(
            csv.contains(",consistency_s,consistency_left_out,track,track_uuid,lap_1,"),
            "{csv}"
        );
        assert!(csv.contains(",0.100,2,Home,,6.000,"), "{csv}");

        let settings = "/api/settings/results";
        let reply = f.call(Method::GET, settings, true).await;
        assert_eq!(reply.json(), json!({"outlier_percent": 50}));
        let reply = f
            .send(
                Method::PUT,
                settings,
                true,
                Some(json!({"outlier_percent": 60})),
            )
            .await;
        assert_eq!(
            (reply.status, reply.json()),
            (StatusCode::OK, json!({"outlier_percent": 60}))
        );
        let detail = f.call(Method::GET, &path, false).await.json();
        assert_eq!(detail["consistency"][0]["counted"], 7);
        for wrong in [
            json!({"outlier_percent": 0}),
            json!({"outlier_percent": 1001}),
            json!({}),
        ] {
            let reply = f.send(Method::PUT, settings, true, Some(wrong)).await;
            assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        }
        for method in [Method::GET, Method::PUT] {
            let body = Some(json!({"outlier_percent": 70}));
            let reply = f.send(method, settings, false, body).await;
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        }
        let reply = f.call(Method::GET, settings, true).await;
        assert_eq!(reply.json(), json!({"outlier_percent": 60}));
    }

    #[tokio::test]
    async fn the_overall_result_of_a_race_in_heats_is_rated_by_its_heats() {
        let f = fixture();
        let id = {
            let db = f.db.lock().unwrap();
            for number in 1..=2 {
                let mut heat = with_laps(&[6.0, 4.0, 4.2, 4.0]);
                heat.kind = ResultKind::Heat;
                heat.heat = Some(ResultHeat {
                    number,
                    round: slotpilot_store::ResultRound::Heats,
                });
                db.save_result("meeting", &heat).unwrap();
            }
            // Another run's heat does not count.
            let mut other = with_laps(&[6.0, 9.0, 9.0, 9.0]);
            other.kind = ResultKind::Heat;
            db.save_result("other", &other).unwrap();
            let mut overall = with_laps(&[]);
            overall.kind = ResultKind::Meeting;
            overall.entries[0].lane = None;
            db.save_result("meeting", &overall).unwrap().0
        };
        let detail = f
            .call(Method::GET, &format!("/api/results/{id}"), false)
            .await
            .json();
        assert_eq!(detail["consistency"][0]["counted"], 6);
        assert_eq!(detail["consistency"][0]["left_out"], 2);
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

    fn named(f: &Fixture, run: &str, name: &str) {
        f.db.lock().unwrap().set_run_name(run, Some(name)).unwrap();
    }

    #[tokio::test]
    async fn results_carry_the_name_of_their_run() {
        let f = fixture();
        let first = f.save("run-a");
        let second = f.save("run-a");
        let other = f.save("run-b");
        named(&f, "run-a", "Club race");
        let list = f.call(Method::GET, "/api/results", false).await.json();
        assert_eq!(list[0]["id"], other);
        assert_eq!(list[0]["name"], Value::Null);
        assert_eq!(list[1]["name"], "Club race");
        assert_eq!(list[2]["name"], "Club race");
        crate::openapi::assert_matches(
            json!({"type": "array", "items": {"$ref": "#/components/schemas/ResultSummary"}}),
            &list,
        );
        let detail = f
            .call(Method::GET, &format!("/api/results/{first}"), false)
            .await
            .json();
        assert_eq!(detail["name"], "Club race");
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/SavedResult"}),
            &detail,
        );
        let frame = f
            .call(Method::GET, &format!("/api/results/{second}/replay"), false)
            .await
            .json();
        assert_eq!(frame["name"], "Club race");
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/ReplayFrame"}), &frame);
        let records = f.call(Method::GET, "/api/records", false).await.json();
        assert_eq!(records[0]["fastest"]["name"], "Club race");
    }

    #[tokio::test]
    async fn results_of_a_run_an_evening_counts_link_to_the_evening() {
        use slotpilot_store::{Evening, EveningSection, SectionKind, SectionStatus};
        let f = fixture();
        let heat = f.save("race");
        let overall = f.save("race");
        let other = f.save("elsewhere");
        let evening = {
            let db = f.db.lock().unwrap();
            let mut evening = Evening::new(
                "Club night",
                "2026-12-16T18:00:00Z".to_owned(),
                vec![EveningSection {
                    kind: SectionKind::Race,
                    race_profile: "laps".to_owned(),
                    profile_name: "Laps".to_owned(),
                    status: SectionStatus::Pending,
                    run: None,
                }],
            );
            db.create_evening(&mut evening).unwrap();
            assert!(evening.run_began("race", Some(SectionKind::Race)));
            evening.run_saved("race");
            db.save_evening(&evening).unwrap();
            evening.id
        };
        for id in [heat, overall] {
            let detail = f
                .call(Method::GET, &format!("/api/results/{id}"), false)
                .await
                .json();
            assert_eq!(
                detail["evening"],
                json!({"id": evening, "name": "Club night", "section": 0})
            );
            crate::openapi::assert_matches(
                json!({"$ref": "#/components/schemas/SavedResult"}),
                &detail,
            );
        }
        let detail = f
            .call(Method::GET, &format!("/api/results/{other}"), false)
            .await
            .json();
        assert_eq!(detail["evening"], Value::Null);
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/SavedResult"}),
            &detail,
        );
    }

    #[tokio::test]
    async fn race_control_names_and_renames_a_run() {
        let f = fixture();
        let id = f.save("run-a");
        let path = "/api/runs/run-a/name";
        let body = json!({"name": "  Club race "});
        let reply = f.send(Method::PUT, path, false, Some(body.clone())).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let reply = f.send(Method::PUT, path, true, Some(body)).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json(), json!({"run": "run-a", "name": "Club race"}));
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/RunName"}),
            &reply.json(),
        );
        let detail = f
            .call(Method::GET, &format!("/api/results/{id}"), false)
            .await
            .json();
        assert_eq!(detail["name"], "Club race");
        // Empty or null takes it away.
        for name in [json!(""), json!(null)] {
            named(&f, "run-a", "Again");
            let reply = f
                .send(Method::PUT, path, true, Some(json!({ "name": name })))
                .await;
            assert_eq!(reply.status, StatusCode::OK);
            assert_eq!(reply.json(), json!({"run": "run-a", "name": null}));
            assert_eq!(f.db.lock().unwrap().run_name("run-a").unwrap(), None);
        }
        // The run under way has no result yet.
        let reply = f
            .send(
                Method::PUT,
                "/api/runs/live/name",
                true,
                Some(json!({"name": "Live"})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(
            f.db.lock().unwrap().run_name("live").unwrap().as_deref(),
            Some("Live")
        );
    }

    #[tokio::test]
    async fn a_run_name_needs_a_run_and_a_short_name() {
        let f = fixture();
        f.save("run-a");
        let reply = f
            .send(
                Method::PUT,
                "/api/runs/nothing/name",
                true,
                Some(json!({"name": "x"})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json(), test_support::problem_named("unknown_result"));
        let long = "x".repeat(slotpilot_store::MAX_RUN_NAME_CHARS + 1);
        let reply = f
            .send(
                Method::PUT,
                "/api/runs/run-a/name",
                true,
                Some(json!({ "name": long })),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(reply.json(), test_support::problem_named("name_too_long"));
        let reply = f
            .send(
                Method::PUT,
                "/api/runs/run-a/name",
                true,
                Some(json!({"title": "x"})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn named_exports_carry_the_name() {
        let f = fixture();
        let id = f.save("run");
        named(&f, "run", "Club race, December");
        let reply = f
            .call(
                Method::GET,
                &format!("/api/results/{id}/export.json"),
                false,
            )
            .await;
        assert_eq!(
            reply.headers[header::CONTENT_DISPOSITION],
            format!("attachment; filename=\"slotpilot-result-{id}-club-race-december.json\"")
        );
        assert_eq!(reply.json()["name"], "Club race, December");
        for (file, header_row) in [
            ("export.csv", "position,lane,driver"),
            ("events.csv", "at_s,kind,lane,driver"),
            ("timing.csv", "position,lane,driver,lap,"),
        ] {
            let reply = f
                .call(Method::GET, &format!("/api/results/{id}/{file}"), false)
                .await;
            assert_eq!(reply.status, StatusCode::OK);
            let suffix = file.strip_prefix("export").unwrap_or(file);
            let suffix = if suffix.starts_with('.') {
                suffix.to_owned()
            } else {
                format!("-{suffix}")
            };
            assert_eq!(
                reply.headers[header::CONTENT_DISPOSITION],
                format!(
                    "attachment; filename=\"slotpilot-result-{id}-club-race-december{suffix}\""
                )
            );
            let (title, rest) = reply.body.split_once("\r\n").unwrap();
            assert_eq!(title, "\"Club race, December\"");
            assert!(rest.starts_with(header_row), "{file}: {rest}");
        }
        // A name of nothing a file name can hold leaves the id alone.
        named(&f, "run", "***");
        let reply = f
            .call(Method::GET, &format!("/api/results/{id}/export.csv"), false)
            .await;
        assert_eq!(
            reply.headers[header::CONTENT_DISPOSITION],
            format!("attachment; filename=\"slotpilot-result-{id}.csv\"")
        );
    }

    #[tokio::test]
    async fn deleting_the_last_result_of_a_run_takes_its_name_but_not_of_the_run_under_way() {
        let f = fixture();
        let old = f.save("run-a");
        let live = f.save("live");
        named(&f, "run-a", "Old");
        named(&f, "live", "Live");
        for id in [old, live] {
            let reply = f
                .call(Method::DELETE, &format!("/api/results/{id}"), true)
                .await;
            assert_eq!(reply.status, StatusCode::NO_CONTENT);
        }
        let db = f.db.lock().unwrap();
        assert_eq!(db.run_name("run-a").unwrap(), None);
        assert_eq!(db.run_name("live").unwrap().as_deref(), Some("Live"));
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
            "penalty": {"kind": "time", "time_ms": 5_000},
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
        assert_eq!(reply.json(), test_support::problem_named("penalty_revoked"));
        let reply = f.call(Method::DELETE, &format!("{path}/9"), true).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json(), test_support::problem_named("unknown_penalty"));
    }

    /// A race in heats of one driver: two heats and what they give.
    fn save_heats(f: &Fixture) -> [i64; 3] {
        let heat = |number| RaceResult {
            kind: ResultKind::Heat,
            heat: Some(ResultHeat {
                number,
                round: slotpilot_store::ResultRound::Heats,
            }),
            ..sample()
        };
        let mut overall = RaceResult {
            kind: ResultKind::Meeting,
            ..sample()
        };
        let entry = &mut overall.entries[0];
        (entry.lane, entry.heats) = (None, Some(2));
        (entry.laps, entry.time_s) = (4, Some(16.2));
        entry.lap_times_s = Vec::new();
        let db = f.db.lock().unwrap();
        [heat(1), heat(2), overall].map(|result| db.save_result("heats", &result).unwrap().0)
    }

    #[tokio::test]
    async fn a_change_to_a_heat_says_what_became_of_the_overall_result() {
        let f = fixture();
        let [first, second, overall] = save_heats(&f);
        let penalty = json!({
            "lane": 1, "driver": 7, "penalty": {"kind": "time", "time_ms": 5_000},
        });
        let path = format!("/api/results/{first}/penalties");
        let reply = f.post(&path, true, penalty.clone()).await.json();
        let worked_out = json!({"id": overall, "worked_out": true, "reason": null});
        assert_eq!(reply["overall"], worked_out);
        let path = format!("/api/results/{overall}");
        let read = f.call(Method::GET, &path, false).await.json();
        assert_eq!(read["overall"], Value::Null, "said once");
        assert_eq!(read["result"]["entries"][0]["time_s"], 21.2);
        assert_eq!(read["result"]["entries"][0]["penalty_s"], 5.0);

        let path = format!("/api/results/{first}/penalties/0");
        let reply = f.call(Method::DELETE, &path, true).await.json();
        assert_eq!(reply["overall"], worked_out);

        // Without the other heat nobody knows.
        let path = format!("/api/results/{second}");
        let gone = f.call(Method::DELETE, &path, true).await;
        assert_eq!(gone.status, StatusCode::NO_CONTENT);
        let path = format!("/api/results/{first}/corrections");
        let correction = json!({
            "lane": 1, "driver": 7, "correction": {"kind": "adjust_laps", "laps": 1},
        });
        let reply = f.post(&path, true, correction).await.json();
        assert_eq!(reply["result"]["entries"][0]["laps"], 3);
        assert_eq!(
            reply["overall"],
            json!({"id": overall, "worked_out": false, "reason": "heats_missing"})
        );

        // Nothing to say of a race of its own.
        let id = f.save("run");
        let path = format!("/api/results/{id}/penalties");
        let reply = f.post(&path, true, penalty).await.json();
        assert_eq!(reply["overall"], Value::Null);
    }

    #[tokio::test]
    async fn changes_to_saved_results_are_logged_with_who_made_them() {
        let f = fixture();
        let id = f.save("run-a");
        let path = format!("/api/results/{id}");
        let penalty = json!({"lane": 1, "driver": 7, "name": "Cutting",
                             "penalty": {"kind": "time", "time_ms": 5000}});
        let correction = json!({"lane": 1, "driver": 7,
                                "correction": {"kind": "adjust_laps", "laps": 1}});
        f.post(&format!("{path}/penalties"), true, penalty).await;
        f.call(Method::DELETE, &format!("{path}/penalties/0"), true)
            .await;
        // Refused: taken back already.
        f.call(Method::DELETE, &format!("{path}/penalties/0"), true)
            .await;
        f.post(&format!("{path}/corrections"), true, correction)
            .await;
        f.call(Method::DELETE, &format!("{path}/corrections/0"), true)
            .await;
        // The result's own event log names them.
        let reply = f.call(Method::GET, &path, false).await.json();
        let events = reply["result"]["events"].as_array().unwrap();
        assert_eq!(events.len(), 4);
        for event in events {
            assert_eq!(event["by"], json!({"name": "Anna"}));
        }
        f.call(Method::DELETE, &path, true).await;
        f.call(Method::DELETE, &path, true).await;
        // The log of commands outlives the result.
        let page = f.db.lock().unwrap().command_log(None, 10).unwrap();
        let commands: Vec<Value> = page
            .entries
            .iter()
            .rev()
            .map(|entry| serde_json::to_value(&entry.command).unwrap())
            .collect();
        let actions: Vec<_> = commands
            .iter()
            .map(|command| command["action"].as_str().unwrap())
            .collect();
        assert_eq!(
            actions,
            [
                "give_penalty",
                "revoke_penalty",
                "correct",
                "revoke_correction",
                "delete_result"
            ]
        );
        for command in &commands {
            assert_eq!(command["by"], json!({"name": "Anna"}));
            assert_eq!(command["run"]["id"], "run-a");
            assert_eq!(command["run"]["result"], id);
            assert_eq!(command["run"]["track"], "Home");
        }
        for command in &commands[..4] {
            assert_eq!(
                (&command["lane"], &command["driver"]),
                (&json!(1), &json!("Anna"))
            );
        }
        assert_eq!(
            commands[1]["penalty"],
            json!({"penalty": {"kind": "time", "time_ms": 5000}, "name": "Cutting"})
        );
        assert_eq!(
            commands[2]["correction"],
            json!({"kind": "adjust_laps", "laps": 1})
        );
    }

    #[tokio::test]
    async fn a_penalty_name_is_bounded_unless_the_race_profiles_catalog_has_it() {
        let f = fixture();
        let id = f.save("run");
        let path = format!("/api/results/{id}/penalties");
        let give = |name: String| {
            json!({
                "lane": 1, "driver": 7, "name": name,
                "penalty": {"kind": "time", "time_ms": 1_000},
            })
        };
        let too_long = "ü".repeat(MAX_PENALTY_NAME_CHARS + 1);
        let reply = f.post(&path, true, give(too_long)).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(reply.json(), test_support::problem_named("bad_request"));
        let fits = "ü".repeat(MAX_PENALTY_NAME_CHARS);
        let reply = f.post(&path, true, give(format!(" {fits} "))).await;
        assert_eq!(reply.status, StatusCode::OK);
        // A longer name of the result's race profile's catalog, from a
        // file written before the limit.
        let old = "o".repeat(MAX_PENALTY_NAME_CHARS + 5);
        let reply = f.post(&path, true, give(old.clone())).await;
        assert_eq!(reply.status, StatusCode::OK);
        let penalties = reply.json()["result"]["penalties"].clone();
        assert_eq!(penalties[0]["name"], json!(fits));
        assert_eq!(penalties[1]["name"], json!(old));
        // Of a result taken over, whose race profile has its UUID as id.
        let uuid = slotpilot_store::new_uuid();
        let folder = tempfile::tempdir().unwrap();
        let files = slotpilot_store::ProfileDir::new(folder.path());
        files.create_defaults().unwrap();
        let race = slotpilot_store::RaceProfile {
            id: "laps-2".to_owned(),
            uuid: Some(uuid),
            ..files.load().races.remove(0)
        };
        let own = slotpilot_store::OwnTracks::of(&[]);
        f.tracks.set(own.with_races(&[race], Default::default()));
        let mut result = sample();
        result.race_profile.id = uuid.to_string();
        let id = {
            let db = f.db.lock().unwrap();
            db.save_imported_result("theirs", &result).unwrap()
        };
        let path = format!("/api/results/{}/penalties", id.0);
        let reply = f.post(&path, true, give(old)).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json()["result"]["race_profile"]["id"], "laps-2");
        let stored = f.db.lock().unwrap().result(id).unwrap().unwrap();
        assert_eq!(stored.result.race_profile.id, uuid.to_string());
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
        assert_eq!(reply.json(), test_support::problem_named("unknown_entry"));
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
        // At most as many laps at once as race control takes off in a run.
        let reply = f
            .post(
                &path,
                true,
                json!({"lane": 1, "driver": 7, "penalty": {"kind": "laps", "laps": 10_001}}),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        // The result schema takes a replacement only above 0, like the
        // race profile's `replacement_s`.
        let zero = json!({"kind": "stop_and_go", "replacement_ms": 0});
        let reply = f
            .post(
                &path,
                true,
                json!({"lane": 1, "driver": 7, "penalty": zero}),
            )
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        let saved = f
            .call(Method::GET, &format!("/api/results/{id}"), false)
            .await;
        // Nothing given: the result keeps no penalties.
        assert_eq!(saved.json()["result"]["penalties"], Value::Null);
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
        assert_eq!(reply.json(), test_support::problem_named("no_such_lap"));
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
        assert_eq!(
            reply.json(),
            test_support::problem_named("not_latest_correction")
        );
        let reply = f.call(Method::DELETE, &format!("{path}/9"), true).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(
            reply.json(),
            test_support::problem_named("unknown_correction")
        );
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
        assert_eq!(reply.json(), test_support::problem_named("run_under_way"));
    }
    #[tokio::test]
    async fn race_control_keeps_certificate_texts_with_a_result() {
        let f = fixture();
        let id = f.save("run");
        let path = format!("/api/results/{id}/certificate");
        let detail = f
            .call(Method::GET, &format!("/api/results/{id}"), false)
            .await
            .json();
        assert_eq!(detail["certificate"], Value::Null);

        let texts = json!({
            "event": "  Club race ", "location": "Home", "date": "11 December 2026",
            "signature": "Race control",
        });
        let reply = f.send(Method::PUT, &path, false, Some(texts.clone())).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let reply = f.send(Method::PUT, &path, true, Some(texts)).await;
        assert_eq!(reply.status, StatusCode::OK);
        let answered = reply.json();
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/SavedResult"}),
            &answered,
        );
        assert_eq!(answered["certificate"]["event"], "Club race");
        // Saved, not only answered.
        let saved = f
            .call(Method::GET, &format!("/api/results/{id}"), false)
            .await
            .json();
        assert_eq!(saved["certificate"], answered["certificate"]);
        assert_eq!(saved["result"], answered["result"]);

        let reply = f.call(Method::DELETE, &path, false).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let reply = f.call(Method::DELETE, &path, true).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json()["certificate"], Value::Null);
    }

    #[tokio::test]
    async fn certificate_texts_need_a_result_and_short_texts() {
        let f = fixture();
        let id = f.save("live");
        let texts =
            |event: String| json!({"event": event, "location": "", "date": "", "signature": ""});
        let reply = f
            .send(
                Method::PUT,
                "/api/results/99/certificate",
                true,
                Some(texts("x".to_owned())),
            )
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json(), test_support::problem_named("unknown_result"));
        let reply = f
            .call(Method::DELETE, "/api/results/99/certificate", true)
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);

        let path = format!("/api/results/{id}/certificate");
        let reply = f
            .send(Method::PUT, &path, true, Some(texts("x".repeat(201))))
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        let reply = f
            .send(Method::PUT, &path, true, Some(json!({"event": "x"})))
            .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        // Also for the run under way: the texts are not in its document.
        let reply = f
            .send(Method::PUT, &path, true, Some(texts("x".repeat(200))))
            .await;
        assert_eq!(reply.status, StatusCode::OK);
    }

    #[tokio::test]
    async fn everyone_reads_the_certificate_design_and_race_control_changes_it() {
        let f = fixture();
        let path = "/api/settings/certificates";
        let reply = f.call(Method::GET, path, false).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json(), json!({"design": "classic"}));
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/CertificateSettings"}),
            &reply.json(),
        );

        let retro = json!({"design": "retro"});
        let reply = f.send(Method::PUT, path, false, Some(retro.clone())).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        let reply = f.send(Method::PUT, path, true, Some(retro.clone())).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json(), retro);
        assert_eq!(f.call(Method::GET, path, false).await.json(), retro);

        // Neither a name nor an id (a package's id alone is none); an id of
        // a design nobody has.
        for design in ["Baroque!", "", "-retro", "baroque", "club/"] {
            let reply = f
                .send(Method::PUT, path, true, Some(json!({"design": design})))
                .await;
            assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{design:?}");
            assert_eq!(test_support::code_of(&reply.json()), "bad_request");
        }
        let reply = f
            .send(
                Method::PUT,
                path,
                true,
                Some(json!({"design": "club/baroque"})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(
            test_support::code_of(&reply.json()),
            "unknown_certificate_design"
        );
        assert_eq!(f.call(Method::GET, path, false).await.json(), retro);
    }
}
