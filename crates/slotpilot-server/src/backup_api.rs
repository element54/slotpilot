//! Backup and restore of the whole data folder under `/api/backup`, for
//! administrators. `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/service.ts`).
//!
//! `GET /api/backup` downloads one ZIP (see `slotpilot_store::backup`).
//! `POST /api/backup/restore` takes such a ZIP as the request body and
//! replaces database, profiles, photos and voices with it, only in setup.
//! The archive is checked completely before anything changes, and a backup
//! of what was there is written to `backups/` in the data folder first.
//! The restored database brings its own users and logins, so the browser
//! may have to log in again afterwards.
//!
//! Automatic backups (see `auto_backup.rs`): `GET`/`PUT /api/backup/auto`
//! give and set their settings with what they did and the backups there
//! are, `POST /api/backup/auto/run` makes one at once, and
//! `/api/backup/files/{name}` downloads (`GET`) or restores (`POST …/restore`)
//! one of the service's own backup files: an automatic one in the folder
//! set, or one made before a restore in `backups/` of the data folder.

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::time::SystemTime;

use axum::Json;
use axum::body::Body;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use serde::Serialize;
use slotpilot_store::{
    AutoBackupSettings, BACKUPS_FOLDER, BackupDone, BackupError, BackupFailure, BackupFile,
    BackupFileKind, BackupNotice, DbError, Limits, Role, SettingsProblem, backup_files,
    order_backup_files, utc_timestamp,
};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::{App, RestoreError};
use crate::auth::Auth;
use crate::auto_backup;
use crate::openapi::NeedsLogin;

/// The largest archive accepted for a restore: 2 GiB, room for many voices.
pub const MAX_UPLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Clone)]
pub struct BackupState {
    pub auth: Auth,
    pub app: App,
    /// How much a restored archive may hold.
    pub limits: Limits,
    pub max_upload_bytes: u64,
}

impl BackupState {
    pub fn new(auth: Auth, app: App) -> Self {
        BackupState {
            auth,
            app,
            limits: Limits::default(),
            max_upload_bytes: MAX_UPLOAD_BYTES,
        }
    }
}

pub fn router(state: BackupState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<BackupState> {
    OpenApiRouter::new()
        .routes(routes!(download))
        .routes(routes!(restore))
        .routes(routes!(auto_overview, set_auto_settings))
        .routes(routes!(run_auto))
        .routes(routes!(download_file))
        .routes(routes!(restore_file_named))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Runs `work` where it may block, after checking for an administrator.
async fn admin<T: Send + 'static>(
    state: &BackupState,
    headers: &HeaderMap,
    work: impl FnOnce(&BackupState) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let state = state.clone();
    let token = credential(headers);
    tokio::task::spawn_blocking(move || {
        state.auth.require_role(token.as_deref(), Role::Admin)?;
        work(&state)
    })
    .await
    .unwrap_or_else(|error| Err(internal(error)))
}

/// Download a backup
///
/// Everything in one ZIP file, named after when it was made: the
/// database, track and race profiles, driver photos, car images and voices.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/backup",
    tag = "backup",
    operation_id = "downloadBackup",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The backup", content(("application/zip")),
         headers(("Content-Disposition" = String, description = "The file name"))),
        NeedsLogin,
    )
)]
async fn download(State(state): State<BackupState>, headers: HeaderMap) -> ApiResult<Response> {
    let (file, length, name) = admin(&state, &headers, |state| {
        let _busy = state.app.backup_lock();
        let now = SystemTime::now();
        // Unnamed, so it goes away by itself once sent.
        let file = tempfile::tempfile_in(state.app.data_dir()).map_err(internal)?;
        let mut file = state.app.write_backup(file, now).map_err(internal)?;
        let length = file.seek(SeekFrom::End(0)).map_err(internal)?;
        file.rewind().map_err(internal)?;
        Ok((file, length, backup_name(now)))
    })
    .await?;
    Ok(zip_response(file, length, &name))
}

/// The file name of a backup made at `now`, e.g.
/// `slotpilot-backup-20261206T183000Z.zip`.
fn backup_name(now: SystemTime) -> String {
    let stamp: String = utc_timestamp(now)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    format!("slotpilot-backup-{stamp}.zip")
}

/// What a restore reports.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = BackupRestored)]
struct Restored {
    /// Where the backup of what was there before is, in the data folder.
    safety_backup: String,
    /// When the restored backup was made, and by which SlotPilot.
    created_at: String,
    app_version: String,
}

/// Restore a backup
///
/// The request body is a backup ZIP as `GET /api/backup` makes it, at most
/// 2 GiB; only in setup. The archive is checked completely before
/// anything changes, and what was there goes to a backup in the data
/// folder first. The restored database brings its own users and logins,
/// so the browser may have to log in again.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/backup/restore",
    tag = "backup",
    operation_id = "restoreBackup",
    extensions(("x-stability" = json!("experimental"))),
    request_body(description = "The backup", content(("application/zip"))),
    responses(
        (status = OK, description = "Restored", body = Restored),
        (status = BAD_REQUEST, description = "The upload broke off (`bad_request`), or the \
                                              file is no SlotPilot backup or a broken one \
                                              (`invalid_backup`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`), or the backup was \
                                           made by a newer SlotPilot (`backup_too_new`) or \
                                           one before 0.1.0 (`backup_too_old`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than the service accepts \
                                                    (`backup_too_large`)"),
        NeedsLogin,
    )
)]
async fn restore(
    State(state): State<BackupState>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Json<Restored>> {
    // Refuse early, before a large upload is read.
    admin(&state, &headers, |state| {
        if state.app.waits_in_setup() {
            Ok(())
        } else {
            Err(ApiError::Code(ErrorCode::NotInSetup))
        }
    })
    .await?;
    let data_dir = state.app.data_dir().to_path_buf();
    let mut file = tokio::task::spawn_blocking(move || tempfile::tempfile_in(data_dir))
        .await
        .map_err(internal)?
        .map_err(internal)?;
    let mut stream = body.into_data_stream();
    let mut received: u64 = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| ApiError::Code(ErrorCode::BadRequest))?;
        received += chunk.len() as u64;
        if received > state.max_upload_bytes {
            return Err(ApiError::Code(ErrorCode::BackupTooLarge));
        }
        // Small writes to a local file: fine on this thread.
        file.write_all(&chunk).map_err(internal)?;
    }
    admin(&state, &headers, move |state| {
        let _busy = state.app.backup_lock();
        restore_file(state, file)
    })
    .await
    .map(Json)
}

/// Automatic backups as the backup page shows them.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = AutoBackupOverview)]
struct Overview {
    settings: AutoBackupSettings,
    /// The folder automatic backups go to, as the service sees it.
    folder: String,
    /// Whether that folder is there now.
    folder_available: bool,
    /// The last automatic backup that worked.
    #[schema(required = true)]
    last_success: Option<BackupDone>,
    /// The last automatic backup that failed.
    #[schema(required = true)]
    last_failure: Option<BackupFailure>,
    /// What race control is told, if anything.
    #[schema(required = true)]
    notice: Option<BackupNotice>,
    /// The service's own backups, newest first by name, those named later
    /// than the newest backup last: the automatic ones and those made
    /// before an update in the folder, those made before a restore or a data
    /// import in the data folder.
    files: Vec<BackupFile>,
}

fn overview(app: &App) -> Result<Overview, ApiError> {
    let Some((settings, state)) = auto_backup::read(app) else {
        return Err(ApiError::Code(ErrorCode::Internal));
    };
    let now = SystemTime::now();
    let (folder, _) = auto_backup::folder(app.data_dir(), &settings);
    let mut files = backup_files(&folder, BackupFileKind::Auto).unwrap_or_else(|error| {
        tracing::warn!("cannot list the backups in {}: {error}", folder.display());
        Vec::new()
    });
    files.extend(backup_files(&folder, BackupFileKind::BeforeUpdate).unwrap_or_default());
    let safety = app.data_dir().join(BACKUPS_FOLDER);
    files.extend(backup_files(&safety, BackupFileKind::Safety).unwrap_or_default());
    files.extend(backup_files(&safety, BackupFileKind::BeforeImport).unwrap_or_default());
    order_backup_files(
        &mut files,
        state.last_success.as_ref().map(|done| done.file.as_str()),
        now,
    );
    Ok(Overview {
        notice: slotpilot_store::auto_backup::notice(
            &settings,
            &state,
            slotpilot_store::unix_seconds(now),
        ),
        folder: folder.to_string_lossy().into_owned(),
        folder_available: folder.is_dir(),
        settings,
        last_success: state.last_success,
        last_failure: state.last_failure,
        files,
    })
}

/// Automatic backups
///
/// Their settings, the folder they go to, the last that worked and the
/// last that failed, and the service's own backup files.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/backup/auto",
    tag = "backup",
    operation_id = "getAutoBackups",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "Automatic backups", body = Overview),
        NeedsLogin,
    )
)]
async fn auto_overview(
    State(state): State<BackupState>,
    headers: HeaderMap,
) -> ApiResult<Json<Overview>> {
    admin(&state, &headers, |state| overview(&state.app))
        .await
        .map(Json)
}

/// Change the settings of automatic backups
///
/// When (off, daily or weekly at a local time; also after each race that
/// ended), with or without the voices, into which folder (an absolute
/// path, or `null` for `backups/` in the data folder) and how many are
/// kept. Answers as `GET /api/backup/auto` does.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/backup/auto",
    tag = "backup",
    operation_id = "setAutoBackupSettings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = AutoBackupSettings,
    responses(
        (status = OK, description = "Automatic backups", body = Overview),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or a time \
                                              that is not `HH:MM`, fewer than 1 or more than \
                                              1000 to keep, or a folder that is not an \
                                              absolute path (`invalid_backup_settings`)"),
        NeedsLogin,
    )
)]
async fn set_auto_settings(
    State(state): State<BackupState>,
    headers: HeaderMap,
    body: Result<Json<AutoBackupSettings>, JsonRejection>,
) -> ApiResult<Json<Overview>> {
    let Json(settings) = body?;
    admin(&state, &headers, move |state| {
        let settings = settings
            .checked()
            .map_err(|_: SettingsProblem| ApiError::Code(ErrorCode::InvalidBackupSettings))?;
        state
            .app
            .roster()
            .db()
            .set_auto_backup_settings(&settings)
            .map_err(internal)?;
        auto_backup::refresh_notice(&state.app, SystemTime::now());
        overview(&state.app)
    })
    .await
    .map(Json)
}

/// Make an automatic backup now
///
/// As the settings say, whatever the schedule; not while a run is under
/// way. Whether it worked shows in the answer, as `GET /api/backup/auto`
/// gives it.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/backup/auto/run",
    tag = "backup",
    operation_id = "runAutoBackup",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "Automatic backups", body = Overview),
        (status = CONFLICT, description = "A run is under way (`not_in_setup`)"),
        NeedsLogin,
    )
)]
async fn run_auto(
    State(state): State<BackupState>,
    headers: HeaderMap,
) -> ApiResult<Json<Overview>> {
    admin(&state, &headers, |state| {
        let app = &state.app;
        {
            let _busy = app.backup_lock();
            if app.is_live() {
                return Err(ApiError::Code(ErrorCode::NotInSetup));
            }
            let Some((settings, _)) = auto_backup::read(app) else {
                return Err(ApiError::Code(ErrorCode::Internal));
            };
            let _ = auto_backup::run(app, &settings, SystemTime::now());
        }
        auto_backup::refresh_notice(app, SystemTime::now());
        overview(app)
    })
    .await
    .map(Json)
}

/// Where the service's own backup file `name` is, if there is one.
fn backup_file(app: &App, name: &str) -> Result<std::path::PathBuf, ApiError> {
    let unknown = || ApiError::Code(ErrorCode::UnknownBackup);
    let folder = match BackupFileKind::of(name).ok_or_else(unknown)? {
        BackupFileKind::Auto | BackupFileKind::BeforeUpdate => {
            let (settings, _) = auto_backup::read(app).ok_or_else(unknown)?;
            auto_backup::folder(app.data_dir(), &settings).0
        }
        BackupFileKind::Safety | BackupFileKind::BeforeImport => {
            app.data_dir().join(BACKUPS_FOLDER)
        }
    };
    let path = folder.join(name);
    if path.is_file() {
        Ok(path)
    } else {
        Err(unknown())
    }
}

/// Download a backup file of the service
///
/// An automatic backup, or one made before an update, a restore or a data
/// import, by its
/// name as `GET /api/backup/auto` lists it.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/backup/files/{name}",
    tag = "backup",
    operation_id = "downloadBackupFile",
    extensions(("x-stability" = json!("experimental"))),
    params(("name" = String, Path, description = "The file's name")),
    responses(
        (status = OK, description = "The backup", content(("application/zip")),
         headers(("Content-Disposition" = String, description = "The file name"))),
        (status = NOT_FOUND, description = "No such backup file (`unknown_backup`)"),
        NeedsLogin,
    )
)]
async fn download_file(
    State(state): State<BackupState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> ApiResult<Response> {
    let (file, length, name) = admin(&state, &headers, move |state| {
        let path = backup_file(&state.app, &name)?;
        let file = File::open(&path).map_err(|_| ApiError::Code(ErrorCode::UnknownBackup))?;
        let length = file.metadata().map_err(internal)?.len();
        Ok((file, length, name))
    })
    .await?;
    Ok(zip_response(file, length, &name))
}

/// Restore a backup file of the service
///
/// As `POST /api/backup/restore` does with an upload, from an automatic
/// backup or one made before an update, a restore or a data import, by its
/// name as
/// `GET /api/backup/auto` lists it; only in setup.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/backup/files/{name}/restore",
    tag = "backup",
    operation_id = "restoreBackupFile",
    extensions(("x-stability" = json!("experimental"))),
    params(("name" = String, Path, description = "The file's name")),
    responses(
        (status = OK, description = "Restored", body = Restored),
        (status = BAD_REQUEST, description = "The file is no SlotPilot backup or a broken one \
                                              (`invalid_backup`)"),
        (status = NOT_FOUND, description = "No such backup file (`unknown_backup`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`), or the backup was \
                                           made by a newer SlotPilot (`backup_too_new`) or \
                                           one before 0.1.0 (`backup_too_old`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than the service accepts \
                                                    (`backup_too_large`)"),
        NeedsLogin,
    )
)]
async fn restore_file_named(
    State(state): State<BackupState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> ApiResult<Json<Restored>> {
    admin(&state, &headers, move |state| {
        if !state.app.waits_in_setup() {
            return Err(ApiError::Code(ErrorCode::NotInSetup));
        }
        let _busy = state.app.backup_lock();
        let path = backup_file(&state.app, &name)?;
        let file = File::open(&path).map_err(|_| ApiError::Code(ErrorCode::UnknownBackup))?;
        restore_file(state, file)
    })
    .await
    .map(Json)
}

/// A ZIP file to download as `name`.
/// The answer with the ZIP file `file` of `length` bytes, to be saved as
/// `name`.
pub(crate) fn zip_response(file: File, length: u64, name: &str) -> Response {
    let stream = tokio_util::io::ReaderStream::new(tokio::fs::File::from_std(file));
    let mut response = Body::from_stream(stream).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    if let Ok(value) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

fn restore_file(state: &BackupState, mut file: File) -> Result<Restored, ApiError> {
    file.rewind().map_err(internal)?;
    let app = &state.app;
    let staged = slotpilot_store::stage_restore(app.data_dir(), file, &state.limits)
        .map_err(backup_error)?;
    let manifest = staged.manifest.clone();
    let safety = app
        .restore(staged, SystemTime::now())
        .map_err(|error| match error {
            RestoreError::NotInSetup => ApiError::Code(ErrorCode::NotInSetup),
            RestoreError::Backup(error) => backup_error(error),
        })?;
    auto_backup::refresh_notice(app, SystemTime::now());
    tracing::info!(
        "restored a backup made {} by SlotPilot {}; the data before is in {}",
        manifest.created_at,
        manifest.app_version,
        safety.display()
    );
    Ok(Restored {
        safety_backup: safety.to_string_lossy().replace('\\', "/"),
        created_at: manifest.created_at,
        app_version: manifest.app_version,
    })
}

/// Why an archive was refused, as the browser sees it.
fn backup_error(error: BackupError) -> ApiError {
    let code = match error {
        BackupError::TooLarge => ErrorCode::BackupTooLarge,
        BackupError::UnsupportedVersion(_) | BackupError::Database(DbError::TooNew { .. }) => {
            ErrorCode::BackupTooNew
        }
        BackupError::Database(DbError::TooOld { .. }) => ErrorCode::BackupTooOld,
        BackupError::Io(error) => return internal(error),
        error => {
            tracing::warn!("backup refused: {error}");
            ErrorCode::InvalidBackup
        }
    };
    ApiError::Code(code)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use std::io::Cursor;
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::{Arc, Mutex};

    use axum::http::{Method, StatusCode};
    use serde_json::Value;
    use slotpilot_store::{Database, DriverInput, db};
    use tempfile::TempDir;

    use super::*;
    use crate::test_support;

    use crate::app::tests::{app_on, snapshot};

    struct Fixture {
        service: Router,
        app: App,
        db: Arc<Mutex<Database>>,
        admin: String,
        race_control: String,
        folder: TempDir,
    }

    fn fixture_with(limits: Limits, max_upload_bytes: u64) -> Fixture {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(db::FILE_NAME);
        let db = Arc::new(Mutex::new(Database::open(&path).unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        let auth = Auth::shared(db.clone());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
            .unwrap();
        let race_control = auth
            .login("Bert", "bert-password", IpAddr::V4(Ipv4Addr::LOCALHOST))
            .unwrap()
            .token;
        let service = router(BackupState {
            auth,
            app: app.clone(),
            limits,
            max_upload_bytes,
        })
        .split_for_parts()
        .0;
        Fixture {
            service,
            app,
            db,
            admin,
            race_control,
            folder,
        }
    }

    fn fixture() -> Fixture {
        fixture_with(Limits::default(), MAX_UPLOAD_BYTES)
    }

    struct Reply {
        status: StatusCode,
        headers: HeaderMap,
        body: Vec<u8>,
    }

    impl Reply {
        fn json(&self) -> Value {
            serde_json::from_slice(&self.body).unwrap()
        }
    }

    impl Fixture {
        async fn call(
            &self,
            method: Method,
            path: &str,
            token: Option<&str>,
            body: Vec<u8>,
        ) -> Reply {
            let request = test_support::request(method, path, token)
                .body(Body::from(body))
                .unwrap();
            let reply = test_support::send(&self.service, request).await;
            Reply {
                status: reply.status,
                headers: reply.headers,
                body: reply.bytes.to_vec(),
            }
        }

        async fn backup(&self) -> Vec<u8> {
            let reply = self
                .call(Method::GET, "/api/backup", Some(&self.admin), Vec::new())
                .await;
            assert_eq!(reply.status, StatusCode::OK);
            reply.body
        }

        async fn restore(&self, zip: Vec<u8>) -> Reply {
            self.call(Method::POST, "/api/backup/restore", Some(&self.admin), zip)
                .await
        }

        fn add_driver(&self, name: &str) {
            let input = DriverInput::named(name, &name[..3]);
            self.db.lock().unwrap().create_driver(&input).unwrap();
        }

        fn drivers(&self) -> Vec<String> {
            let drivers = self.db.lock().unwrap().drivers().unwrap();
            drivers.into_iter().map(|d| d.name.full()).collect()
        }
    }

    #[tokio::test]
    async fn administrators_download_a_backup_as_a_zip() {
        let f = fixture();
        let reply = f
            .call(Method::GET, "/api/backup", Some(&f.admin), Vec::new())
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.headers[header::CONTENT_TYPE], "application/zip");
        let disposition = reply.headers[header::CONTENT_DISPOSITION].to_str().unwrap();
        assert!(disposition.starts_with("attachment; filename=\"slotpilot-backup-"));
        assert!(disposition.ends_with(".zip\""));
        assert_eq!(
            reply.headers[header::CONTENT_LENGTH],
            reply.body.len().to_string().as_str()
        );
        assert!(reply.body.starts_with(b"PK"));
    }

    #[tokio::test]
    async fn only_administrators_back_up_and_restore() {
        let f = fixture();
        let zip = f.backup().await;
        for (token, status) in [
            (None, StatusCode::UNAUTHORIZED),
            (Some(f.race_control.as_str()), StatusCode::FORBIDDEN),
        ] {
            let reply = f.call(Method::GET, "/api/backup", token, Vec::new()).await;
            assert_eq!(reply.status, status);
            let reply = f
                .call(Method::POST, "/api/backup/restore", token, zip.clone())
                .await;
            assert_eq!(reply.status, status);
        }
    }

    #[tokio::test]
    async fn the_restore_report_matches_the_specification() {
        let f = fixture();
        let zip = f.backup().await;
        let reply = f.restore(zip).await;
        assert_eq!(reply.status, StatusCode::OK);
        crate::openapi::assert_matches(
            serde_json::json!({"$ref": "#/components/schemas/BackupRestored"}),
            &reply.json(),
        );
    }

    #[tokio::test]
    async fn a_backup_is_restored_and_a_safety_backup_kept() {
        let f = fixture();
        f.add_driver("Anna");
        let zip = f.backup().await;
        f.add_driver("Bert");
        let reply = f.restore(zip).await;
        assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.json());
        let json = reply.json();
        let safety = json["safety_backup"].as_str().unwrap();
        assert!(safety.starts_with("backups/before-restore-"), "{safety}");
        assert!(f.folder.path().join(safety).is_file());
        assert_eq!(json["app_version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(f.drivers(), ["Anna"]);
        // The admin's login was in the backup: still logged in.
        let reply = f
            .call(Method::GET, "/api/backup", Some(&f.admin), Vec::new())
            .await;
        assert_eq!(reply.status, StatusCode::OK);
    }

    #[tokio::test]
    async fn logins_missing_from_the_backup_end_with_the_restore() {
        let f = fixture();
        let zip = {
            // A backup of another data folder, without these users.
            let other = fixture();
            other.backup().await
        };
        assert_eq!(f.restore(zip).await.status, StatusCode::OK);
        let reply = f
            .call(Method::GET, "/api/backup", Some(&f.admin), Vec::new())
            .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn broken_archives_change_nothing() {
        let f = fixture();
        f.add_driver("Anna");
        let reply = f.restore(b"not a zip".to_vec()).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(test_support::code_of(&reply.json()), "invalid_backup");
        assert_eq!(f.drivers(), ["Anna"]);
        assert!(!f.folder.path().join("backups").exists());
    }

    #[tokio::test]
    async fn backups_of_a_newer_format_are_refused() {
        let f = fixture();
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("manifest.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(br#"{"format": "slotpilot.backup", "version": 9}"#)
            .unwrap();
        let zip = zip.finish().unwrap().into_inner();
        let reply = f.restore(zip).await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&reply.json()), "backup_too_new");
    }

    #[tokio::test]
    async fn backups_of_a_version_before_0_1_0_are_refused() {
        let f = fixture();
        f.add_driver("Anna");
        let current = f.backup().await;
        // The same backup with a database of schema version 3.
        let old_db = tempfile::tempdir().unwrap();
        let old_db = old_db.path().join("old.db");
        rusqlite::Connection::open(&old_db)
            .unwrap()
            .execute_batch("CREATE TABLE drivers (name TEXT); PRAGMA user_version = 3;")
            .unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(current)).unwrap();
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).unwrap();
            let name = entry.name().unwrap().into_owned();
            zip.start_file(&name, zip::write::SimpleFileOptions::default())
                .unwrap();
            if name == "slotpilot.db" {
                zip.write_all(&std::fs::read(&old_db).unwrap()).unwrap();
            } else {
                std::io::copy(&mut entry, &mut zip).unwrap();
            }
        }
        let zip = zip.finish().unwrap().into_inner();
        let reply = f.restore(zip).await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&reply.json()), "backup_too_old");
        assert_eq!(f.drivers(), ["Anna"]);
    }

    #[tokio::test]
    async fn oversized_uploads_and_archives_are_refused() {
        let f = fixture_with(Limits::default(), 100);
        let reply = f.restore(vec![0; 1000]).await;
        assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(test_support::code_of(&reply.json()), "backup_too_large");

        let f = fixture_with(
            Limits {
                max_entries: 10_000,
                max_total_bytes: 10,
            },
            MAX_UPLOAD_BYTES,
        );
        let zip = f.backup().await;
        let reply = f.restore(zip).await;
        assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn restoring_needs_setup() {
        let f = fixture();
        let zip = f.backup().await;
        f.app
            .handle(r#"{"type":"start"}"#, Some(Role::RaceControl))
            .unwrap();
        assert_eq!(snapshot(&f.app)["state"], "running");
        let reply = f.restore(zip).await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&reply.json()), "not_in_setup");
    }

    async fn auto(f: &Fixture) -> Value {
        let reply = f
            .call(Method::GET, "/api/backup/auto", Some(&f.admin), Vec::new())
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        reply.json()
    }

    async fn set_auto(f: &Fixture, settings: Value) -> Reply {
        let request =
            test_support::request(Method::PUT, "/api/backup/auto", Some(f.admin.as_str()))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(settings.to_string()))
                .unwrap();
        let reply = test_support::send(&f.service, request).await;
        Reply {
            status: reply.status,
            headers: reply.headers,
            body: reply.bytes.to_vec(),
        }
    }

    fn settings_json(target: Option<&str>) -> Value {
        serde_json::json!({
            "schedule": "weekly",
            "weekday": "sunday",
            "time": "22:30",
            "after_race": true,
            "voices": true,
            "target": target,
            "keep": 3,
        })
    }

    #[tokio::test]
    async fn automatic_backups_are_daily_at_three_into_the_data_folder_at_first() {
        let f = fixture();
        let json = auto(&f).await;
        crate::openapi::assert_matches(
            serde_json::json!({"$ref": "#/components/schemas/AutoBackupOverview"}),
            &json,
        );
        assert_eq!(json["settings"]["schedule"], "daily");
        assert_eq!(json["settings"]["time"], "03:00");
        assert_eq!(json["settings"]["voices"], false);
        assert_eq!(json["settings"]["keep"], 10);
        assert_eq!(json["settings"]["target"], Value::Null);
        let folder = f.folder.path().join("backups");
        assert_eq!(json["folder"], folder.to_string_lossy().as_ref());
        assert_eq!(json["folder_available"], false);
        assert_eq!(json["last_success"], Value::Null);
        assert_eq!(json["files"], serde_json::json!([]));
    }

    #[tokio::test]
    async fn administrators_set_automatic_backups() {
        let f = fixture();
        let stick = f.folder.path().join("stick");
        let target = stick.to_string_lossy().into_owned();
        let reply = set_auto(&f, settings_json(Some(&target))).await;
        assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.json());
        let json = reply.json();
        assert_eq!(json["settings"], settings_json(Some(&target)));
        assert_eq!(json["folder"], target.as_str());
        assert_eq!(auto(&f).await["settings"], settings_json(Some(&target)));
        for wrong in [
            serde_json::json!({"time": "3 Uhr"}),
            serde_json::json!({"keep": 0}),
            serde_json::json!({"target": "relative/folder"}),
        ] {
            let mut settings = settings_json(None);
            settings
                .as_object_mut()
                .unwrap()
                .extend(wrong.as_object().unwrap().clone());
            let reply = set_auto(&f, settings).await;
            assert_eq!(reply.status, StatusCode::BAD_REQUEST);
            assert_eq!(
                test_support::code_of(&reply.json()),
                "invalid_backup_settings"
            );
        }
        let reply = f
            .call(
                Method::GET,
                "/api/backup/auto",
                Some(&f.race_control),
                Vec::new(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn a_backup_made_at_once_is_listed_downloaded_and_restored() {
        let f = fixture();
        f.add_driver("Anna");
        let reply = f
            .call(
                Method::POST,
                "/api/backup/auto/run",
                Some(&f.admin),
                Vec::new(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        let json = reply.json();
        let name = json["last_success"]["file"].as_str().unwrap().to_owned();
        assert!(name.starts_with("slotpilot-auto-"), "{name}");
        assert_eq!(json["folder_available"], true);
        assert_eq!(json["files"][0]["name"], name.as_str());
        assert_eq!(json["files"][0]["kind"], "auto");

        let reply = f
            .call(
                Method::GET,
                &format!("/api/backup/files/{name}"),
                Some(&f.admin),
                Vec::new(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert!(reply.body.starts_with(b"PK"));
        let disposition = reply.headers[header::CONTENT_DISPOSITION].to_str().unwrap();
        assert!(disposition.contains(&name));

        f.add_driver("Bert");
        let reply = f
            .call(
                Method::POST,
                &format!("/api/backup/files/{name}/restore"),
                Some(&f.admin),
                Vec::new(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.json());
        assert_eq!(f.drivers(), ["Anna"]);
        // The backup made before the restore is listed too.
        let files = auto(&f).await["files"].clone();
        let kinds: Vec<&str> = files
            .as_array()
            .unwrap()
            .iter()
            .map(|file| file["kind"].as_str().unwrap())
            .collect();
        assert!(kinds.contains(&"safety"), "{kinds:?}");
    }

    #[tokio::test]
    async fn a_backup_made_before_an_update_is_listed_downloaded_and_restored() {
        let f = fixture();
        // It goes where the automatic backups go.
        let stick = tempfile::tempdir().unwrap();
        let reply = set_auto(&f, settings_json(Some(&stick.path().to_string_lossy()))).await;
        assert_eq!(reply.status, StatusCode::OK);
        f.add_driver("Anna");
        let reply = f
            .call(
                Method::POST,
                "/api/backup/auto/run",
                Some(&f.admin),
                Vec::new(),
            )
            .await;
        let json = reply.json();
        let made = json["last_success"]["file"].as_str().unwrap();
        let name = "slotpilot-before-update-20261214T030000Z.zip";
        std::fs::rename(stick.path().join(made), stick.path().join(name)).unwrap();

        let files = auto(&f).await["files"].clone();
        assert_eq!(files[0]["name"], name);
        assert_eq!(files[0]["kind"], "before_update");
        let reply = f
            .call(
                Method::GET,
                &format!("/api/backup/files/{name}"),
                Some(&f.admin),
                Vec::new(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert!(reply.body.starts_with(b"PK"));

        f.add_driver("Bert");
        let reply = f
            .call(
                Method::POST,
                &format!("/api/backup/files/{name}/restore"),
                Some(&f.admin),
                Vec::new(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.json());
        assert_eq!(f.drivers(), ["Anna"]);
    }

    #[tokio::test]
    async fn backups_named_by_a_clock_that_was_ahead_are_listed_last() {
        let f = fixture();
        let backups = f.folder.path().join(BACKUPS_FOLDER);
        std::fs::create_dir_all(&backups).unwrap();
        for name in [
            "slotpilot-auto-20991231T030000Z.zip",
            "slotpilot-auto-20200101T030000Z.zip",
            "before-restore-20200102T030000Z.zip",
        ] {
            std::fs::write(backups.join(name), b"x").unwrap();
        }
        let reply = f
            .call(
                Method::POST,
                "/api/backup/auto/run",
                Some(&f.admin),
                Vec::new(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        let json = reply.json();
        let made = json["last_success"]["file"].as_str().unwrap().to_owned();
        let files: Vec<(String, bool)> = auto(&f).await["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|file| {
                (
                    file["name"].as_str().unwrap().to_owned(),
                    file["named_later"].as_bool().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            files,
            [
                (made, false),
                ("before-restore-20200102T030000Z.zip".to_owned(), false),
                ("slotpilot-auto-20200101T030000Z.zip".to_owned(), false),
                ("slotpilot-auto-20991231T030000Z.zip".to_owned(), true),
            ]
        );
    }

    #[tokio::test]
    async fn only_the_services_own_backup_files_are_given() {
        let f = fixture();
        std::fs::write(f.folder.path().join("slotpilot.db.copy"), b"x").unwrap();
        for name in [
            "slotpilot-auto-20261214T030000Z.zip",
            "notes.txt",
            "..%2Fslotpilot.db",
            "slotpilot-backup-20261214T030000Z.zip",
        ] {
            let reply = f
                .call(
                    Method::GET,
                    &format!("/api/backup/files/{name}"),
                    Some(&f.admin),
                    Vec::new(),
                )
                .await;
            assert_eq!(reply.status, StatusCode::NOT_FOUND, "{name}");
            assert_eq!(test_support::code_of(&reply.json()), "unknown_backup");
        }
        let reply = f
            .call(
                Method::GET,
                "/api/backup/files/slotpilot-auto-20261214T030000Z.zip",
                Some(&f.race_control),
                Vec::new(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn no_backup_is_made_at_once_while_a_run_is_under_way() {
        let f = fixture();
        f.app
            .handle(r#"{"type":"start"}"#, Some(Role::RaceControl))
            .unwrap();
        let reply = f
            .call(
                Method::POST,
                "/api/backup/auto/run",
                Some(&f.admin),
                Vec::new(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&reply.json()), "not_in_setup");
    }

    #[tokio::test]
    async fn a_failed_backup_is_shown_with_why() {
        let f = fixture();
        let stick = f.folder.path().join("stick");
        let reply = set_auto(&f, settings_json(Some(&stick.to_string_lossy()))).await;
        assert_eq!(reply.status, StatusCode::OK);
        let reply = f
            .call(
                Method::POST,
                "/api/backup/auto/run",
                Some(&f.admin),
                Vec::new(),
            )
            .await;
        let json = reply.json();
        assert_eq!(json["last_failure"]["kind"], "target_missing");
        assert_eq!(json["notice"], "failed");
        assert_eq!(json["folder_available"], false);
        crate::openapi::assert_matches(
            serde_json::json!({"$ref": "#/components/schemas/AutoBackupOverview"}),
            &json,
        );
    }
}
