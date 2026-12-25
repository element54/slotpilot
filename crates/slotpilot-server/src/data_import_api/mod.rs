//! Taking over the data of another race program over HTTP, under
//! `/api/data-imports`, for administrators and only in setup: upload its
//! files, see what is in them, choose, try the choice out, import it, and
//! take an import back.
//!
//! What can be read is up to `slotpilot-import`, what becomes of it to
//! `slotpilot_store::data_import`; this module holds the uploads
//! ([`ImportUploads`]) and turns both into answers.

pub mod uploads;
mod zone;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Seek, Write};
use std::time::SystemTime;

use axum::Json;
use axum::body::Body;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use slotpilot_import::{
    DataKind, FORMATS, Format, Hint, ImportError, Input, InputUse, Model, NotTakenKind,
    Role as NameRole, RunKind, TrackKind, WarningKind,
};
use slotpilot_store::data_import::{
    Choice, ChoiceProblem, DataImportError, ImportHead, ImportKind, NameTarget, Report, Status,
    TrackTarget, track_is_clear,
};
use slotpilot_store::{Role, unix_seconds, utc_timestamp};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

pub use self::uploads::{ImportUploads, Upload};
use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::{App, ImportFailure};
use crate::auth::{Auth, Caller};
use crate::openapi::NeedsLogin;

#[derive(Clone)]
pub struct DataImportState {
    pub auth: Auth,
    pub app: App,
    pub uploads: ImportUploads,
}

pub fn router(state: DataImportState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<DataImportState> {
    OpenApiRouter::new()
        .routes(routes!(imports))
        .routes(routes!(formats))
        .routes(routes!(progress))
        .routes(routes!(create_upload))
        .routes(routes!(upload, delete_upload))
        .routes(routes!(add_file))
        .routes(routes!(content))
        .routes(routes!(preview))
        .routes(routes!(import))
        .routes(routes!(preview_undo, undo))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Runs `work` where it may block, after checking for an administrator.
async fn admin<T: Send + 'static>(
    state: &DataImportState,
    headers: &HeaderMap,
    work: impl FnOnce(&DataImportState, Caller) -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    let state = state.clone();
    let token = credential(headers);
    tokio::task::spawn_blocking(move || {
        let caller = state.auth.require_role(token.as_deref(), Role::Admin)?;
        work(&state, caller)
    })
    .await
    .unwrap_or_else(|error| Err(internal(error)))
}

/// As [`admin`], and refused while anything is under way: reading a large
/// source and trying it out keep the computer and the database busy.
async fn in_setup<T: Send + 'static>(
    state: &DataImportState,
    headers: &HeaderMap,
    work: impl FnOnce(&DataImportState, Caller) -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    admin(state, headers, |state, caller| {
        if !state.app.waits_in_setup() {
            return Err(ApiError::Code(ErrorCode::NotInSetup));
        }
        work(state, caller)
    })
    .await
}

fn source_problem(error: ImportError) -> ApiError {
    let detail = error.to_string();
    let (reason, file) = match error {
        ImportError::UnknownFormat => return ApiError::Code(ErrorCode::UnknownImportFormat),
        ImportError::TooLarge { .. } => {
            return ApiError::Code(ErrorCode::ImportTooLarge).with_detail(detail);
        }
        ImportError::Io(error) => return internal(error),
        ImportError::FilesMissing => ("files_missing", None),
        ImportError::SeveralCopies => ("several_copies", None),
        ImportError::BadArchive { .. } => ("bad_archive", None),
        ImportError::StillInUse { file } => ("still_in_use", Some(file)),
        ImportError::Encrypted { file } => ("encrypted", Some(file)),
        ImportError::Damaged { file, .. } => ("damaged", Some(file)),
    };
    let problem = ApiError::Code(ErrorCode::InvalidImportSource)
        .with_detail(detail)
        .with_reason(reason);
    match file {
        Some(file) => problem.with_file(file),
        None => problem,
    }
}

fn import_problem(error: DataImportError) -> ApiError {
    match error {
        DataImportError::UnknownImport => ApiError::Code(ErrorCode::UnknownImport),
        DataImportError::Choice(problem) => {
            let reason = match problem {
                ChoiceProblem::NoDay => "no_day",
                ChoiceProblem::UnknownKey => "unknown_key",
                ChoiceProblem::NameCircle => "name_circle",
                ChoiceProblem::UnknownDriver => "unknown_driver",
                ChoiceProblem::UnknownTeam => "unknown_team",
                ChoiceProblem::UnknownTrack => "unknown_track",
                ChoiceProblem::TrackNotClear => "track_not_clear",
                ChoiceProblem::Records => "records",
            };
            ApiError::Code(ErrorCode::InvalidImportChoice).with_reason(reason)
        }
        error @ DataImportError::Damaged { .. } => {
            tracing::error!("a data import or its undo changed nothing: {error}");
            ApiError::Code(ErrorCode::ImportRecordsDamaged)
        }
        other => internal(other),
    }
}

fn failure(error: ImportFailure) -> ApiError {
    match error {
        ImportFailure::NotInSetup => ApiError::Code(ErrorCode::NotInSetup),
        ImportFailure::Running => ApiError::Code(ErrorCode::ImportRunning),
        ImportFailure::Backup(error) => {
            tracing::error!("no backup before a data import: {error}");
            ApiError::Code(ErrorCode::BackupFailed)
        }
        ImportFailure::Import(error) => import_problem(error),
    }
}

/// A source format, as it describes itself.
#[derive(Debug, Serialize, ToSchema)]
struct ImportFormat {
    /// Stays the same for ever.
    id: &'static str,
    /// Of the other program; the same in every language.
    name: &'static str,
    /// Whether only older versions of the other program wrote it: whoever
    /// has a newer one may have both formats, and imports twice.
    older_versions: bool,
    /// The folder of the other program the files are in.
    folder: &'static str,
    /// Any of them is enough; without the others something is missing.
    files: Vec<ImportFormatFile>,
    /// Whether single names, tracks and races can be chosen, not only
    /// kinds of data and the period.
    preview: bool,
    /// What can be chosen.
    delivers: Vec<ImportKind>,
}

#[derive(Debug, Serialize, ToSchema)]
struct ImportFormatFile {
    /// Upper and lower case do not matter.
    name: &'static str,
    /// Another file needed with it.
    #[schema(required = true)]
    with: Option<&'static str>,
}

impl From<&'static Format> for ImportFormat {
    fn from(format: &'static Format) -> Self {
        let kind = |kind: &DataKind| match kind {
            DataKind::Names => ImportKind::Names,
            DataKind::Cars => ImportKind::Cars,
            DataKind::Tracks => ImportKind::Tracks,
            DataKind::Templates => ImportKind::Templates,
            DataKind::PointsTables => ImportKind::PointsTables,
            DataKind::Races => ImportKind::Races,
            DataKind::Laps => ImportKind::Laps,
            DataKind::Groups => ImportKind::Series,
        };
        let file = |file: &slotpilot_import::NeededFile| ImportFormatFile {
            name: file.name,
            with: file.with,
        };
        Self {
            id: format.id,
            name: format.name,
            older_versions: format.older_versions,
            folder: format.folder,
            files: format.files.iter().map(file).collect(),
            preview: format.preview,
            delivers: format.delivers.iter().map(kind).collect(),
        }
    }
}

/// The source formats
///
/// The data of which other race programs can be imported, as each format
/// describes itself.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/data-imports/formats",
    tag = "data-imports",
    operation_id = "getImportFormats",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The formats", body = [ImportFormat]),
        NeedsLogin,
    )
)]
async fn formats(
    State(state): State<DataImportState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<ImportFormat>>> {
    admin(&state, &headers, |_, _| {
        Ok(Json(FORMATS.iter().map(ImportFormat::from).collect()))
    })
    .await
}

/// Files uploaded for a data import.
#[derive(Debug, Serialize, ToSchema)]
struct ImportUpload {
    id: String,
    /// When its files are deleted unless they are used again, in UTC.
    expires_at: String,
    /// The formats the files fit: none, one or several. With several, each
    /// is an import of its own.
    fits: Vec<ImportFit>,
}

#[derive(Debug, Serialize, ToSchema)]
struct ImportFit {
    /// The id of the format.
    format: &'static str,
    /// Files of the format not uploaded: what they hold is missing.
    missing: Vec<&'static str>,
}

fn upload_dto(state: &DataImportState, upload: &Upload) -> ImportUpload {
    let fits = upload.fits().into_iter().map(|fit| ImportFit {
        format: fit.format.id,
        missing: fit.missing,
    });
    ImportUpload {
        id: upload.id.clone(),
        expires_at: utc_timestamp(state.uploads.expires_at(upload)),
        fits: fits.collect(),
    }
}

fn upload_of(state: &DataImportState, id: &str) -> ApiResult<std::sync::Arc<Upload>> {
    state
        .uploads
        .get(id)
        .ok_or(ApiError::Code(ErrorCode::UnknownUpload))
}

/// Begin an upload
///
/// Makes room for the files of another race program. They are deleted an
/// hour after they were last used; at most 4 uploads are kept at once.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/data-imports/uploads",
    tag = "data-imports",
    operation_id = "createImportUpload",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = CREATED, description = "The upload, still empty", body = ImportUpload),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`)"),
        NeedsLogin,
    )
)]
async fn create_upload(
    State(state): State<DataImportState>,
    headers: HeaderMap,
) -> ApiResult<(StatusCode, Json<ImportUpload>)> {
    in_setup(&state, &headers, |state, _| {
        let upload = state.uploads.create().map_err(internal)?;
        Ok((StatusCode::CREATED, Json(upload_dto(state, &upload))))
    })
    .await
}

/// Read an upload
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/data-imports/uploads/{id}",
    tag = "data-imports",
    operation_id = "getImportUpload",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The upload's id")),
    responses(
        (status = OK, description = "The upload", body = ImportUpload),
        (status = NOT_FOUND, description = "No such upload any more (`unknown_upload`)"),
        NeedsLogin,
    )
)]
async fn upload(
    State(state): State<DataImportState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<ImportUpload>> {
    admin(&state, &headers, move |state, _| {
        let upload = upload_of(state, &id)?;
        Ok(Json(upload_dto(state, &upload)))
    })
    .await
}

/// Delete an upload
///
/// With its files. What was imported from it stays.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/data-imports/uploads/{id}",
    tag = "data-imports",
    operation_id = "deleteImportUpload",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The upload's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No such upload any more (`unknown_upload`)"),
        NeedsLogin,
    )
)]
async fn delete_upload(
    State(state): State<DataImportState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    admin(&state, &headers, move |state, _| {
        if state.uploads.delete(&id) {
            Ok(StatusCode::NO_CONTENT)
        } else {
            Err(ApiError::Code(ErrorCode::UnknownUpload))
        }
    })
    .await
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct FileQuery {
    /// The file's name, with the folders before it, if a whole folder is
    /// uploaded.
    name: String,
}

/// Add a file to an upload
///
/// The request body is the file: one of those a format names, or a ZIP
/// archive (`.zip`) with them. Files no format names are not kept. At most
/// 512 MiB a file and 1 GiB in all, unpacked.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/data-imports/uploads/{id}/files",
    tag = "data-imports",
    operation_id = "addImportFile",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The upload's id"), FileQuery),
    request_body(description = "The file", content(("application/octet-stream"))),
    responses(
        (status = OK, description = "The upload with it", body = ImportUpload),
        (status = BAD_REQUEST, description = "The upload broke off or has no name \
                                              (`bad_request`), or the archive cannot be read \
                                              (`invalid_import_source`)"),
        (status = NOT_FOUND, description = "No such upload any more (`unknown_upload`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger, or more files, than the service \
                                                    accepts (`import_too_large`)"),
        NeedsLogin,
    )
)]
async fn add_file(
    State(state): State<DataImportState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    query: Result<Query<FileQuery>, QueryRejection>,
    body: Body,
) -> ApiResult<Json<ImportUpload>> {
    let Query(FileQuery { name }) = query.map_err(|_| ApiError::Code(ErrorCode::BadRequest))?;
    let is_zip = name.to_lowercase().ends_with(".zip");
    let limits = state.uploads.limits;
    let most = if is_zip {
        limits.total_bytes
    } else {
        limits.file_bytes
    };
    // Refuse early, before a large file is read.
    let (upload, mut file) = in_setup(&state, &headers, move |state, _| {
        let upload = upload_of(state, &id)?;
        let file = upload.receiver().map_err(internal)?;
        Ok((upload, file))
    })
    .await?;
    let mut stream = body.into_data_stream();
    let mut received: u64 = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| ApiError::Code(ErrorCode::BadRequest))?;
        received += chunk.len() as u64;
        if received > most {
            return Err(ApiError::Code(ErrorCode::ImportTooLarge));
        }
        // Small writes to a local file: fine on this thread.
        file.write_all(&chunk).map_err(internal)?;
    }
    admin(&state, &headers, move |state, _| {
        file.rewind().map_err(internal)?;
        if is_zip {
            upload.add_zip(file).map_err(source_problem)?;
        } else {
            upload.add(&name, file).map_err(source_problem)?;
        }
        Ok(Json(upload_dto(state, &upload)))
    })
    .await
}

/// What an upload holds, read with one format.
#[derive(Debug, Serialize, ToSchema)]
struct ImportContent {
    /// The time zone of this computer, by which the local times of the
    /// source are read.
    zone: String,
    /// The day of its first race or lap, `YYYY-MM-DD`.
    #[schema(required = true)]
    first_day: Option<String>,
    #[schema(required = true)]
    last_day: Option<String>,
    names: Vec<ImportName>,
    tracks: Vec<ImportTrack>,
    /// What it holds that no import takes.
    not_taken: Vec<ImportNotTaken>,
    /// What could not be read or matched, or looks odd.
    warnings: Vec<ImportWarning>,
}

/// A name in the source: a driver, a team or a stand-in for nobody.
#[derive(Debug, Serialize, ToSchema)]
struct ImportName {
    /// The same in every import; names it in a choice.
    key: String,
    name: String,
    /// The full name, if the source has one.
    #[schema(required = true)]
    full_name: Option<String>,
    /// Whether the source lists it, not only its results or laps.
    listed: bool,
    starts: u32,
    laps: u32,
    /// The first and the last day it drove, `YYYY-MM-DD`.
    #[schema(required = true)]
    first_day: Option<String>,
    #[schema(required = true)]
    last_day: Option<String>,
    /// What it looks like, and why.
    looks_like: NameRole,
    hints: Vec<Hint>,
    /// What it becomes unless the choice says otherwise.
    proposal: NameTarget,
    /// Whether the proposal is known, by an earlier import or as the same
    /// name is there; else it is a guess by what it looks like.
    known: bool,
}

/// A track of the source.
#[derive(Debug, Serialize, ToSchema)]
struct ImportTrack {
    key: String,
    name: String,
    listed: bool,
    #[schema(required = true)]
    kind: Option<TrackKind>,
    /// Of a digital track the number of cars.
    #[schema(required = true)]
    lanes: Option<u32>,
    #[schema(required = true)]
    lap_length_mm: Option<u32>,
    #[schema(required = true)]
    min_lap_ms: Option<u32>,
    races: u32,
    /// Laps without a race.
    laps: u32,
    /// Whether enough is known of it to make a track profile.
    clear: bool,
    /// Its wiring, in words of the other program, to do again here by hand.
    inputs: Vec<ImportInput>,
    outputs: Vec<ImportOutput>,
    /// What it becomes unless the choice says otherwise.
    proposal: TrackTarget,
}

#[derive(Debug, Serialize, ToSchema)]
struct ImportInput {
    number: u32,
    #[schema(required = true)]
    lane: Option<u32>,
    inverted: bool,
    /// `other` if it is not clear.
    used_for: ImportInputUse,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum ImportInputUse {
    StartFinish,
    PitEntry,
    PitExit,
    Other,
}

#[derive(Debug, Serialize, ToSchema)]
struct ImportOutput {
    number: u32,
    #[schema(required = true)]
    lane: Option<u32>,
    inverted: bool,
    /// What the other program calls its use, a number of its own.
    code: u32,
}

#[derive(Debug, Serialize, ToSchema)]
struct ImportNotTaken {
    what: NotTakenKind,
    count: u32,
}

#[derive(Debug, Serialize, ToSchema)]
struct ImportWarning {
    what: WarningKind,
    /// The file, table or track it is about, if one.
    #[schema(required = true)]
    place: Option<String>,
    count: u32,
}

fn input_dto(input: &Input) -> ImportInput {
    ImportInput {
        number: input.number,
        lane: input.lane,
        inverted: input.inverted,
        used_for: match input.use_ {
            InputUse::StartFinish => ImportInputUse::StartFinish,
            InputUse::PitEntry => ImportInputUse::PitEntry,
            InputUse::PitExit => ImportInputUse::PitExit,
            InputUse::Other => ImportInputUse::Other,
        },
    }
}

fn content_dto(state: &DataImportState, model: &Model) -> ApiResult<ImportContent> {
    let profiles = state.app.profile_dir().load().tracks;
    let db = state.app.roster().db();
    let drivers = db.drivers().map_err(internal)?;
    let teams = db.teams().map_err(internal)?;
    let names = model.names.iter().map(|name| {
        let proposal = db.propose_name(name, model, &drivers, &teams)?;
        Ok(ImportName {
            key: name.key.to_string(),
            name: name.name.clone(),
            full_name: name.full_name.clone(),
            listed: name.listed,
            starts: name.starts,
            laps: name.laps,
            first_day: name.days.map(|(first, _)| first.to_string()),
            last_day: name.days.map(|(_, last)| last.to_string()),
            looks_like: name.suggestion.role,
            hints: name.suggestion.hints.clone(),
            proposal: proposal.target,
            known: proposal.known,
        })
    });
    let names: Result<_, slotpilot_store::DbError> = names.collect();
    let tracks = model.tracks.iter().map(|track| {
        Ok(ImportTrack {
            key: track.key.to_string(),
            name: track.name.clone(),
            listed: track.listed,
            kind: track.kind,
            lanes: track.lanes,
            lap_length_mm: track.lap_length_mm,
            min_lap_ms: track.min_lap_ms,
            races: track.races,
            laps: track.laps,
            clear: track_is_clear(track),
            inputs: track.inputs.iter().map(input_dto).collect(),
            outputs: (track.outputs.iter())
                .map(|output| ImportOutput {
                    number: output.number,
                    lane: output.lane,
                    inverted: output.inverted,
                    code: output.code,
                })
                .collect(),
            proposal: db.propose_track(track, &profiles)?,
        })
    });
    let tracks: Result<_, slotpilot_store::DbError> = tracks.collect();
    let of_races = model.races.iter().map(|race| race.started_at.date());
    let of_laps = (model.sessions.iter()).filter_map(|session| Some(session.started_at?.date()));
    let days: BTreeSet<_> = of_races.chain(of_laps).collect();
    let not_taken = model.not_taken.iter().map(|left| ImportNotTaken {
        what: left.what,
        count: left.count,
    });
    let warnings = model.warnings.iter().map(|warning| ImportWarning {
        what: warning.what,
        place: warning.place.clone(),
        count: warning.count,
    });
    Ok(ImportContent {
        zone: zone::zone_name(&db).map_err(internal)?,
        first_day: days.first().map(ToString::to_string),
        last_day: days.last().map(ToString::to_string),
        names: names.map_err(internal)?,
        tracks: tracks.map_err(internal)?,
        not_taken: not_taken.collect(),
        warnings: warnings.collect(),
    })
}

/// What an upload holds
///
/// Read with one format: the names and tracks to map with what is proposed
/// for each, what no import takes, and warnings. What a choice would bring
/// says `POST …/preview`.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/data-imports/uploads/{id}/formats/{format}",
    tag = "data-imports",
    operation_id = "getImportContent",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = String, Path, description = "The upload's id"),
        ("format" = String, Path, description = "The format's id"),
    ),
    responses(
        (status = OK, description = "What it holds", body = ImportContent),
        (status = BAD_REQUEST, description = "The files cannot be read as this format \
                                              (`invalid_import_source`)"),
        (status = NOT_FOUND, description = "No such upload any more (`unknown_upload`) or no \
                                            such format (`unknown_import_format`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`)"),
        (status = PAYLOAD_TOO_LARGE, description = "More rows than the service accepts \
                                                    (`import_too_large`)"),
        NeedsLogin,
    )
)]
async fn content(
    State(state): State<DataImportState>,
    headers: HeaderMap,
    Path((id, format)): Path<(String, String)>,
) -> ApiResult<Json<ImportContent>> {
    in_setup(&state, &headers, move |state, _| {
        let model = upload_of(state, &id)?
            .model(&format)
            .map_err(source_problem)?;
        content_dto(state, &model).map(Json)
    })
    .await
}

/// What to import of an upload.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct ImportOrder {
    /// The id of the format to read it with.
    format: String,
    choice: Choice,
}

/// What a choice would bring.
#[derive(Debug, Serialize, ToSchema)]
struct DataImportPreview {
    report: Report,
    /// The races the kinds, the period and the drivers of the choice leave,
    /// also those it takes out one by one; by their start.
    races: Vec<ImportRace>,
    /// The keys of the names that occur in what the choice takes: only
    /// these need mapping.
    names: BTreeSet<String>,
}

/// A race of the source.
#[derive(Debug, Serialize, ToSchema)]
struct ImportRace {
    /// The same in every import; names it in a choice.
    key: String,
    /// Local time, as the source has it, `YYYY-MM-DDTHH:MM:SS`.
    started_at: String,
    #[schema(required = true)]
    track: Option<String>,
    /// What it holds: a race can hold its practice and qualifying too.
    kinds: BTreeSet<RunKind>,
    /// Whoever drove in it, by place.
    names: Vec<String>,
    laps: u32,
    /// Whether some entry has its laps one by one.
    with_laps: bool,
    status: Status,
}

fn preview_of(
    state: &DataImportState,
    model: &Model,
    choice: Choice,
) -> ApiResult<DataImportPreview> {
    // What the races taken out would become is asked apart.
    let all = (!choice.without.is_empty()).then(|| Choice {
        without: BTreeSet::new(),
        ..choice.clone()
    });
    let choices: Vec<_> = std::iter::once(&choice).chain(&all).collect();
    let tried = state.app.preview_data_import(model, &choices);
    let mut tried = tried.map_err(failure)?.into_iter();
    let applied = tried.next().ok_or_else(|| internal("nothing tried out"))?;
    let mut statuses: BTreeMap<String, Status> = applied.races;
    for (race, status) in tried.flat_map(|all| all.races) {
        statuses.entry(race).or_insert(status);
    }
    let mut races: Vec<_> = model
        .races
        .iter()
        .filter_map(|race| Some((race, *statuses.get(race.key.as_str())?)))
        .collect();
    races.sort_by_key(|(race, _)| race.started_at);
    let races = races.into_iter().map(|(race, status)| {
        let mut entries: Vec<_> = race.entries.iter().collect();
        entries.sort_by_key(|entry| {
            let place = entry.place.unwrap_or(u32::MAX);
            (std::cmp::Reverse(entry.kind), place)
        });
        let mut names = Vec::new();
        for name in entries.iter().filter_map(|entry| entry.name.as_ref()) {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        ImportRace {
            key: race.key.to_string(),
            started_at: race.started_at.to_string(),
            track: race.track.clone(),
            kinds: race.entries.iter().map(|entry| entry.kind).collect(),
            names,
            laps: race.entries.iter().map(|entry| entry.laps).sum(),
            with_laps: race.entries.iter().any(|entry| entry.stint.is_some()),
            status,
        }
    });
    Ok(DataImportPreview {
        report: applied.report,
        races: races.collect(),
        names: applied.names,
    })
}

/// Try a choice out
///
/// Says what importing it would do, by doing it and taking it back at
/// once: how much of each kind is new, completed or there already, the
/// races one by one, the names that need mapping, and what does not fit.
/// Names and tracks the choice does not map become what is proposed.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/data-imports/uploads/{id}/preview",
    tag = "data-imports",
    operation_id = "previewImport",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The upload's id")),
    request_body = ImportOrder,
    responses(
        (status = OK, description = "What it would do", body = DataImportPreview),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), the files \
                                              cannot be read as this format \
                                              (`invalid_import_source`), or the choice does \
                                              not go together (`invalid_import_choice`)"),
        (status = NOT_FOUND, description = "No such upload any more (`unknown_upload`) or no \
                                            such format (`unknown_import_format`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`)"),
        (status = PAYLOAD_TOO_LARGE, description = "More rows than the service accepts \
                                                    (`import_too_large`)"),
        (status = INTERNAL_SERVER_ERROR, description = "What an earlier import brought cannot \
                                                        be read (`import_records_damaged`)"),
        NeedsLogin,
    )
)]
async fn preview(
    State(state): State<DataImportState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Json<ImportOrder>, JsonRejection>,
) -> ApiResult<Json<DataImportPreview>> {
    let Json(order) = body?;
    in_setup(&state, &headers, move |state, _| {
        let model = upload_of(state, &id)?
            .model(&order.format)
            .map_err(source_problem)?;
        preview_of(state, &model, order.choice).map(Json)
    })
    .await
}

/// An import made just now.
#[derive(Debug, Serialize, ToSchema)]
struct ImportDone {
    /// Its number: results name it (`data_import`), and it is taken back
    /// by it.
    import: i64,
    report: Report,
}

/// Import a choice
///
/// Makes a backup first, then brings in all of the choice or nothing.
/// Answers once it is done; `GET /api/data-imports/progress` follows it.
/// Meanwhile nothing starts (`import_running`). What is there already is
/// recognised and completed, never doubled; what was changed here stays.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/data-imports/uploads/{id}/import",
    tag = "data-imports",
    operation_id = "importData",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The upload's id")),
    request_body = ImportOrder,
    responses(
        (status = OK, description = "Imported", body = ImportDone),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), the files \
                                              cannot be read as this format \
                                              (`invalid_import_source`), or the choice does \
                                              not go together (`invalid_import_choice`)"),
        (status = NOT_FOUND, description = "No such upload any more (`unknown_upload`) or no \
                                            such format (`unknown_import_format`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`), or another import \
                                           runs (`import_running`)"),
        (status = PAYLOAD_TOO_LARGE, description = "More rows than the service accepts \
                                                    (`import_too_large`)"),
        (status = INTERNAL_SERVER_ERROR, description = "Nothing was changed: no backup could be \
                                                        made (`backup_failed`), or what an \
                                                        earlier import brought cannot be read \
                                                        (`import_records_damaged`)"),
        NeedsLogin,
    )
)]
async fn import(
    State(state): State<DataImportState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Json<ImportOrder>, JsonRejection>,
) -> ApiResult<Json<ImportDone>> {
    let Json(order) = body?;
    in_setup(&state, &headers, move |state, caller| {
        let model = upload_of(state, &id)?
            .model(&order.format)
            .map_err(source_problem)?;
        let now = SystemTime::now();
        let head = ImportHead {
            format: order.format,
            made_at: unix_seconds(now) * 1_000,
            made_by: caller.giver().map(|giver| giver.name),
            zone: zone::zone_name(&state.app.roster().db()).map_err(internal)?,
            backup: None,
        };
        let applied = state
            .app
            .import_data(&model, &order.choice, head, now)
            .map_err(failure)?;
        tracing::info!("data import {} made", applied.import);
        Ok(Json(ImportDone {
            import: applied.import,
            report: applied.report,
        }))
    })
    .await
}

/// How far an import or taking one back is.
#[derive(Debug, Serialize, ToSchema)]
struct ImportProgressDto {
    running: bool,
    /// Results and practice sessions dealt with.
    done: usize,
    /// Of how many; 0 while the backup is made and the choice prepared.
    total: usize,
}

/// How far the import is
///
/// Of an import under way, or of taking one back. Only numbers, so it
/// needs no login: checking one would wait for the database, which the
/// import keeps busy.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/data-imports/progress",
    tag = "data-imports",
    operation_id = "getImportProgress",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "How far it is", body = ImportProgressDto))
)]
async fn progress(State(state): State<DataImportState>) -> Json<ImportProgressDto> {
    let (running, done, total) = state.app.import_progress();
    Json(ImportProgressDto {
        running,
        done,
        total,
    })
}

/// An import made and not taken back.
#[derive(Debug, Serialize, ToSchema)]
struct DataImport {
    id: i64,
    /// The id of the format, and its name.
    format: String,
    format_name: String,
    /// In UTC.
    made_at: String,
    /// The user or API token that made it.
    #[schema(required = true)]
    made_by: Option<String>,
    /// The time zone the times were read by.
    zone: String,
    /// The backup made before, as `GET /api/backup/auto` lists it.
    #[schema(required = true)]
    backup: Option<String>,
    kinds: BTreeSet<ImportKind>,
    /// The period chosen, if one, by day.
    #[schema(required = true)]
    from: Option<String>,
    #[schema(required = true)]
    to: Option<String>,
    /// What it did then.
    report: Report,
}

/// The imports made
///
/// Newest first, without those taken back.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/data-imports",
    tag = "data-imports",
    operation_id = "getDataImports",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The imports", body = [DataImport]),
        NeedsLogin,
    )
)]
async fn imports(
    State(state): State<DataImportState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<DataImport>>> {
    admin(&state, &headers, |state, _| {
        let imports = state.app.roster().db().imports().map_err(internal)?;
        let dto = imports.into_iter().map(|import| {
            let format = slotpilot_import::format(&import.head.format);
            let made_at = u64::try_from(import.head.made_at).unwrap_or(0);
            let made_at = SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(made_at);
            DataImport {
                id: import.id,
                format_name: format.map_or(import.head.format.clone(), |f| f.name.to_owned()),
                format: import.head.format,
                made_at: utc_timestamp(made_at),
                made_by: import.head.made_by,
                zone: import.head.zone,
                backup: import.head.backup,
                kinds: import.choice.kinds,
                from: import.choice.from,
                to: import.choice.to,
                report: import.report,
            }
        });
        Ok(Json(dto.collect()))
    })
    .await
}

/// What taking an import back would do
///
/// `removed` counts what goes, `completed` what goes back to what another
/// import has of it; `changed` are races removed that were corrected
/// or penalised here or are in a round of another series, which loses its
/// result, and overall results of race days, which `removed` does not
/// count. `kept` names what stays, as something else
/// uses it by now or it was changed.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/data-imports/{id}/undo",
    tag = "data-imports",
    operation_id = "previewImportUndo",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The import's number")),
    responses(
        (status = OK, description = "What it would do", body = Report),
        (status = NOT_FOUND, description = "No such import (`unknown_import`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`)"),
        (status = INTERNAL_SERVER_ERROR, description = "What an earlier import brought cannot \
                                                        be read (`import_records_damaged`)"),
        NeedsLogin,
    )
)]
async fn preview_undo(
    State(state): State<DataImportState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<Report>> {
    in_setup(&state, &headers, move |state, _| {
        let report = state.app.preview_import_undo(id).map_err(failure)?;
        Ok(Json(report))
    })
    .await
}

/// Take an import back
///
/// Makes a backup first, then takes back all the import alone made or
/// completed, or nothing. Imports can be taken back in any order. Answers
/// as the preview does.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/data-imports/{id}/undo",
    tag = "data-imports",
    operation_id = "undoImport",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = i64, Path, description = "The import's number")),
    responses(
        (status = OK, description = "What it did", body = Report),
        (status = NOT_FOUND, description = "No such import (`unknown_import`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`), or an import runs \
                                           (`import_running`)"),
        (status = INTERNAL_SERVER_ERROR, description = "Nothing was changed: no backup could be \
                                                        made (`backup_failed`), or what an \
                                                        earlier import brought cannot be read \
                                                        (`import_records_damaged`)"),
        NeedsLogin,
    )
)]
async fn undo(
    State(state): State<DataImportState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<Report>> {
    in_setup(&state, &headers, move |state, _| {
        let report = state
            .app
            .undo_data_import(id, SystemTime::now())
            .map_err(failure)?;
        tracing::info!("data import {id} taken back");
        Ok(Json(report))
    })
    .await
}
