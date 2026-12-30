//! Taking over the package of a series another installation wrote, over
//! HTTP, under `/api/series-packages`, for race control and only in setup:
//! upload it, say who is who, see what it changes, and import it.
//!
//! What a package may hold and what becomes of it is up to
//! [`slotpilot_store::series_package`]; this module holds the uploads and
//! turns both into answers.

#[cfg(test)]
mod tests;

use std::io::Write;
use std::ops::Deref;
use std::path::Path as FilePath;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axum::Json;
use axum::body::Body;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::Response;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use slotpilot_store::series_package::answers::{
    PackageChoices, PackageContent, PackageDone, PackagePreview,
};
use slotpilot_store::series_package::read::{ReadPackage, ReadPackageError};
use slotpilot_store::series_package::{MAX_PACKAGE_BYTES, TakeOverError};
use slotpilot_store::{Role, utc_timestamp};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::{App, ImportFailure};
use crate::auth::Auth;
use crate::openapi::NeedsLogin;
use crate::roster_api::{melody_response, photo_response};
use crate::series_api::is_result;
use crate::uploads::{KEPT_FOR, Upload, Uploads};

/// Below the data folder.
const FOLDER: &str = "series-uploads";

/// The package in the folder of its upload.
const FILE: &str = "package.zip";

/// The packages uploaded.
#[derive(Clone)]
pub struct PackageUploads {
    uploads: Uploads<ReadPackage>,
    most_bytes: u64,
}

impl PackageUploads {
    /// Uploads below `data_dir`.
    pub fn new(data_dir: &FilePath) -> Self {
        Self::with(data_dir, MAX_PACKAGE_BYTES, KEPT_FOR)
    }

    fn with(data_dir: &FilePath, most_bytes: u64, kept_for: Duration) -> Self {
        Self {
            uploads: Uploads::new(data_dir.join(FOLDER), kept_for),
            most_bytes,
        }
    }
}

impl Deref for PackageUploads {
    type Target = Uploads<ReadPackage>;

    fn deref(&self) -> &Self::Target {
        &self.uploads
    }
}

#[derive(Clone)]
pub struct SeriesPackageState {
    pub auth: Auth,
    pub app: App,
    pub uploads: PackageUploads,
}

pub fn router(state: SeriesPackageState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<SeriesPackageState> {
    OpenApiRouter::new()
        .routes(routes!(create))
        .routes(routes!(upload, delete_upload))
        .routes(routes!(photo))
        .routes(routes!(melody))
        .routes(routes!(preview))
        .routes(routes!(import))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Runs `work` where it may block, after checking for race control.
async fn race_control<T: Send + 'static>(
    state: &SeriesPackageState,
    headers: &HeaderMap,
    work: impl FnOnce(&SeriesPackageState) -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    let state = state.clone();
    let token = credential(headers);
    tokio::task::spawn_blocking(move || {
        state
            .auth
            .require_role(token.as_deref(), Role::RaceControl)?;
        work(&state)
    })
    .await
    .unwrap_or_else(|error| Err(internal(error)))
}

/// As [`race_control`], and refused while anything is under way: reading a
/// large package and trying it out keep the computer busy.
async fn in_setup<T: Send + 'static>(
    state: &SeriesPackageState,
    headers: &HeaderMap,
    work: impl FnOnce(&SeriesPackageState) -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    race_control(state, headers, |state| {
        if !state.app.waits_in_setup() {
            return Err(ApiError::Code(ErrorCode::NotInSetup));
        }
        work(state)
    })
    .await
}

fn unreadable(error: ReadPackageError) -> ApiError {
    let detail = error.to_string();
    match error {
        ReadPackageError::Invalid { fault, file, .. } => {
            let problem = ApiError::Code(ErrorCode::InvalidSeriesPackage)
                .with_detail(detail)
                .with_reason(fault.as_str());
            match file {
                Some(file) => problem.with_file(file),
                None => problem,
            }
        }
        ReadPackageError::TooNew => ApiError::Code(ErrorCode::SeriesPackageTooNew),
        ReadPackageError::TooLarge => ApiError::Code(ErrorCode::SeriesPackageTooLarge),
        ReadPackageError::Io(error) => internal(error),
    }
}

fn failure(error: ImportFailure<TakeOverError>) -> ApiError {
    let error = match error {
        ImportFailure::NotInSetup => return ApiError::Code(ErrorCode::NotInSetup),
        ImportFailure::Running => return ApiError::Code(ErrorCode::ImportRunning),
        ImportFailure::Backup(error) => {
            tracing::error!("no backup before taking over a package: {error}");
            return ApiError::Code(ErrorCode::BackupFailed);
        }
        ImportFailure::Import(error) => error,
    };
    match error {
        TakeOverError::Choice(error) => ApiError::Code(ErrorCode::InvalidSeriesPackageChoice)
            .with_detail(error.to_string())
            .with_reason(error.fault.as_str())
            .with_field(error.uuid.to_string()),
        TakeOverError::UnderWay => ApiError::Code(ErrorCode::SeriesUnderWay),
        TakeOverError::Outdated => ApiError::Code(ErrorCode::SeriesPackageOutdated),
        TakeOverError::Read(error) => unreadable(error),
        error => internal(error),
    }
}

/// A package uploaded, kept until it was not used for an hour.
#[derive(Debug, Serialize, ToSchema)]
struct SeriesPackageUpload {
    id: String,
    /// When it is deleted unless it is used again, in UTC.
    expires_at: String,
    content: PackageContent,
}

fn upload_dto(
    state: &SeriesPackageState,
    upload: &Upload<ReadPackage>,
) -> ApiResult<Json<SeriesPackageUpload>> {
    let db = state.app.roster().db();
    let content = db.package_content(upload).map_err(internal)?;
    Ok(Json(SeriesPackageUpload {
        id: upload.id.clone(),
        expires_at: utc_timestamp(state.uploads.expires_at(upload)),
        content,
    }))
}

fn upload_of(state: &SeriesPackageState, id: &str) -> ApiResult<Arc<Upload<ReadPackage>>> {
    state
        .uploads
        .get(id)
        .ok_or(ApiError::Code(ErrorCode::UnknownUpload))
}

/// Upload the package of a series
///
/// The request body is the ZIP file `POST /api/series/{id}/package` of
/// another installation gave (at most 2 GiB, also unpacked). It is checked
/// and kept for an hour after it was last used; nothing is taken over yet.
/// The answer names every driver, car and team of it that is not known here
/// yet, with a suggestion who or what it is.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/series-packages",
    tag = "series-packages",
    operation_id = "uploadSeriesPackage",
    extensions(("x-stability" = json!("experimental"))),
    request_body(description = "The package", content(("application/zip"))),
    responses(
        (status = CREATED, description = "What it holds", body = SeriesPackageUpload),
        (status = BAD_REQUEST, description = "The upload broke off (`bad_request`), or it is not \
                                              the package of a series or a damaged one \
                                              (`invalid_series_package`)"),
        (status = CONFLICT, description = "A newer SlotPilot wrote it, so this one has to be \
                                           updated first (`series_package_too_new`), or not in \
                                           setup (`not_in_setup`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than a package may be \
                                                    (`series_package_too_large`)"),
        NeedsLogin,
    )
)]
async fn create(
    State(state): State<SeriesPackageState>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<(StatusCode, Json<SeriesPackageUpload>)> {
    let most = state.uploads.most_bytes;
    let announced = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<u64>().ok());
    // Refuse early, before a large file is read.
    let (dir, mut file) = in_setup(&state, &headers, move |state| {
        if announced.is_some_and(|length| length > most) {
            return Err(ApiError::Code(ErrorCode::SeriesPackageTooLarge));
        }
        let dir = state.uploads.folder().map_err(internal)?;
        let file = std::fs::File::create_new(dir.path().join(FILE)).map_err(internal)?;
        Ok((dir, file))
    })
    .await?;
    let mut stream = body.into_data_stream();
    let mut received: u64 = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| ApiError::Code(ErrorCode::BadRequest))?;
        received += chunk.len() as u64;
        if received > most {
            return Err(ApiError::Code(ErrorCode::SeriesPackageTooLarge));
        }
        // Small writes to a local file: fine on this thread.
        file.write_all(&chunk).map_err(internal)?;
    }
    drop(file);
    in_setup(&state, &headers, move |state| {
        let package = ReadPackage::open(&dir.path().join(FILE), &is_result).map_err(unreadable)?;
        let upload = state.uploads.keep(dir, package);
        Ok((StatusCode::CREATED, upload_dto(state, &upload)?))
    })
    .await
}

/// Read an uploaded package
///
/// As the upload answered it, with who and what is known here now.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/series-packages/{id}",
    tag = "series-packages",
    operation_id = "getSeriesPackage",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The upload's id")),
    responses(
        (status = OK, description = "What it holds", body = SeriesPackageUpload),
        (status = NOT_FOUND, description = "No such upload any more (`unknown_upload`)"),
        NeedsLogin,
    )
)]
async fn upload(
    State(state): State<SeriesPackageState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<SeriesPackageUpload>> {
    race_control(&state, &headers, move |state| {
        upload_dto(state, &*upload_of(state, &id)?)
    })
    .await
}

/// Delete an uploaded package
///
/// What was imported from it stays.
///
/// Role: race control.
#[utoipa::path(
    delete,
    path = "/api/series-packages/{id}",
    tag = "series-packages",
    operation_id = "deleteSeriesPackage",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The upload's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted"),
        (status = NOT_FOUND, description = "No such upload any more (`unknown_upload`)"),
        NeedsLogin,
    )
)]
async fn delete_upload(
    State(state): State<SeriesPackageState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    race_control(&state, &headers, move |state| {
        if state.uploads.delete(&id) {
            Ok(StatusCode::NO_CONTENT)
        } else {
            Err(ApiError::Code(ErrorCode::UnknownUpload))
        }
    })
    .await
}

/// A photo in a package
///
/// Of a driver or car, as `photo` names it, e.g. to show both of a
/// conflict.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/series-packages/{id}/photos/{file}",
    tag = "series-packages",
    operation_id = "getSeriesPackagePhoto",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = String, Path, description = "The upload's id"),
        ("file" = String, Path, description = "The photo's file"),
    ),
    responses(
        (status = OK, description = "The photo; an SVG image with a `Content-Security-Policy` \
                                       that keeps it from running or loading anything",
         content(("image/jpeg"), ("image/png"), ("image/webp"), ("image/svg+xml"))),
        (status = NOT_FOUND, description = "No such upload any more, or no such photo in it \
                                            (`unknown_upload`)"),
        NeedsLogin,
    )
)]
async fn photo(
    State(state): State<SeriesPackageState>,
    headers: HeaderMap,
    Path((id, file)): Path<(String, String)>,
) -> ApiResult<Response> {
    let photo = race_control(&state, &headers, move |state| {
        upload_of(state, &id)?.photo(&file).map_err(internal)
    })
    .await?;
    Ok(personal(photo_response(
        Ok(Ok(photo)),
        ErrorCode::UnknownUpload,
    )))
}

/// A winner melody in a package
///
/// Of a driver or team, as a difference names it.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/series-packages/{id}/melodies/{file}",
    tag = "series-packages",
    operation_id = "getSeriesPackageMelody",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("id" = String, Path, description = "The upload's id"),
        ("file" = String, Path, description = "The melody's file"),
    ),
    responses(
        (status = OK, description = "The sound file",
         content(("audio/mpeg"), ("audio/ogg"), ("audio/wav"))),
        (status = NOT_FOUND, description = "No such upload any more, or no such melody in it \
                                            (`unknown_upload`)"),
        NeedsLogin,
    )
)]
async fn melody(
    State(state): State<SeriesPackageState>,
    headers: HeaderMap,
    Path((id, file)): Path<(String, String)>,
) -> ApiResult<Response> {
    let melody = race_control(&state, &headers, move |state| {
        upload_of(state, &id)?.melody(&file).map_err(internal)
    })
    .await?;
    Ok(personal(melody_response(
        Ok(Ok(melody)),
        ErrorCode::UnknownUpload,
    )))
}

/// `response` for nobody but whoever asked, as it is only for a login.
fn personal(mut response: Response) -> Response {
    let private = HeaderValue::from_static("private, no-store");
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, private);
    response
}

/// See what importing a package would change
///
/// Tries it out with the choices sent; nothing is changed. A choice for
/// every driver, car and team that is `open` has to be among them.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/series-packages/{id}/preview",
    tag = "series-packages",
    operation_id = "previewSeriesPackage",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The upload's id")),
    request_body = PackageChoices,
    responses(
        (status = OK, description = "What it would change", body = PackagePreview),
        (status = BAD_REQUEST, description = "Not JSON of this form (`bad_request`), or the \
                                              choices do not go together \
                                              (`invalid_series_package_choice`)"),
        (status = NOT_FOUND, description = "No such upload any more (`unknown_upload`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`), or a race day of the \
                                           series is under way (`series_under_way`)"),
        NeedsLogin,
    )
)]
async fn preview(
    State(state): State<SeriesPackageState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Json<PackageChoices>, JsonRejection>,
) -> ApiResult<Json<PackagePreview>> {
    let Json(choices) = body?;
    in_setup(&state, &headers, move |state| {
        let upload = upload_of(state, &id)?;
        let preview = state.app.preview_series_package(&upload, &choices);
        preview.map(Json).map_err(failure)
    })
    .await
}

/// What to import, as a preview showed it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct SeriesPackageOrder {
    /// The `state` of the preview.
    state: String,
    /// The choices of the preview.
    #[serde(default)]
    choices: PackageChoices,
}

/// What an import did.
#[derive(Debug, Serialize, ToSchema)]
struct SeriesPackageImported {
    /// The name of the backup made before.
    backup: String,
    #[serde(flatten)]
    done: PackageDone,
}

/// Import a package
///
/// Takes over what the preview showed, all of it or nothing, after a backup
/// as before an import of data. The upload stays until it expires.
///
/// Role: race control.
#[utoipa::path(
    post,
    path = "/api/series-packages/{id}/import",
    tag = "series-packages",
    operation_id = "importSeriesPackage",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The upload's id")),
    request_body = SeriesPackageOrder,
    responses(
        (status = OK, description = "What it did", body = SeriesPackageImported),
        (status = BAD_REQUEST, description = "Not JSON of this form (`bad_request`), or the \
                                              choices do not go together \
                                              (`invalid_series_package_choice`)"),
        (status = NOT_FOUND, description = "No such upload any more (`unknown_upload`)"),
        (status = CONFLICT, description = "Something here or the choices are not as in the \
                                           preview (`series_package_outdated`), not in setup \
                                           (`not_in_setup`), a race day of the series is under \
                                           way (`series_under_way`), or an import runs \
                                           (`import_running`)"),
        (status = INTERNAL_SERVER_ERROR, description = "Nothing was changed: no backup could be \
                                                        made (`backup_failed`)"),
        NeedsLogin,
    )
)]
async fn import(
    State(state): State<SeriesPackageState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Result<Json<SeriesPackageOrder>, JsonRejection>,
) -> ApiResult<Json<SeriesPackageImported>> {
    let Json(order) = body?;
    in_setup(&state, &headers, move |state| {
        let upload = upload_of(state, &id)?;
        let now = SystemTime::now();
        let done = (state.app)
            .take_over_series_package(&upload, &order.choices, &order.state, now)
            .map_err(failure)?;
        let (backup, done) = done;
        Ok(Json(SeriesPackageImported { backup, done }))
    })
    .await
}
