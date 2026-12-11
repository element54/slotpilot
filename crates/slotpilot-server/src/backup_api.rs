//! Backup and restore of the whole data folder under `/api/backup`, for
//! administrators. `ui/src/lib/api.ts` mirrors it.
//!
//! `GET /api/backup` downloads one ZIP (see `slotpilot_store::backup`).
//! `POST /api/backup/restore` takes such a ZIP as the request body and
//! replaces database, profiles, photos and voices with it, only in setup.
//! The archive is checked completely before anything changes, and a backup
//! of what was there is written to `backups/` in the data folder first.
//! The restored database brings its own users and logins, so the browser
//! may have to log in again afterwards.

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use serde::Serialize;
use slotpilot_store::{BackupError, DbError, Limits, Role, utc_timestamp};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, same_origin_only, session_token};
use crate::app::{App, RestoreError};
use crate::auth::Auth;
use crate::openapi::NeedsLogin;

/// The largest archive accepted for a restore: 2 GiB, room for many voices.
pub const MAX_UPLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Clone)]
pub struct BackupState {
    pub auth: Auth,
    pub app: App,
    /// Held while a backup is written or one is restored, so neither reads
    /// the data folder while the other changes it.
    pub busy: Arc<Mutex<()>>,
    /// How much a restored archive may hold.
    pub limits: Limits,
    pub max_upload_bytes: u64,
}

impl BackupState {
    pub fn new(auth: Auth, app: App) -> Self {
        BackupState {
            auth,
            app,
            busy: Arc::default(),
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
    let token = session_token(headers);
    tokio::task::spawn_blocking(move || {
        state.auth.require_role(token.as_deref(), Role::Admin)?;
        work(&state)
    })
    .await
    .unwrap_or_else(|error| Err(internal(error)))
}

fn lock(busy: &Mutex<()>) -> std::sync::MutexGuard<'_, ()> {
    busy.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Download a backup
///
/// Everything in one ZIP file, named after when it was made: the
/// database, track and race profiles, driver photos and voices.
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
        let _busy = lock(&state.busy);
        let now = SystemTime::now();
        // Unnamed, so it goes away by itself once sent.
        let file = tempfile::tempfile_in(state.app.data_dir()).map_err(internal)?;
        let mut file = state.app.write_backup(file, now).map_err(internal)?;
        let length = file.seek(SeekFrom::End(0)).map_err(internal)?;
        file.rewind().map_err(internal)?;
        Ok((file, length, backup_name(now)))
    })
    .await?;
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
    Ok(response)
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
                                           made by a newer SlotPilot (`backup_too_new`)"),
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
        let _busy = lock(&state.busy);
        restore_file(state, file)
    })
    .await
    .map(Json)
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

    use axum::extract::Request;
    use axum::http::{Method, StatusCode};
    use serde_json::Value;
    use slotpilot_store::{Database, DriverInput, db};
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::api::SESSION_COOKIE;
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
            busy: Arc::default(),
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
            let mut request = Request::builder()
                .method(method)
                .uri(path)
                .header(header::HOST, "track.local:8080");
            if let Some(token) = token {
                request = request.header(header::COOKIE, format!("{SESSION_COOKIE}={token}"));
            }
            let response = self
                .service
                .clone()
                .oneshot(request.body(Body::from(body)).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let headers = response.headers().clone();
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec();
            Reply {
                status,
                headers,
                body,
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
            let input = DriverInput {
                name: name.to_owned(),
                short_name: name[..3].to_owned(),
                spoken_name: None,
            };
            self.db.lock().unwrap().create_driver(&input).unwrap();
        }

        fn drivers(&self) -> Vec<String> {
            let drivers = self.db.lock().unwrap().drivers().unwrap();
            drivers.into_iter().map(|d| d.name).collect()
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
        assert_eq!(reply.json()["error"], "invalid_backup");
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
        assert_eq!(reply.json()["error"], "backup_too_new");
    }

    #[tokio::test]
    async fn oversized_uploads_and_archives_are_refused() {
        let f = fixture_with(Limits::default(), 100);
        let reply = f.restore(vec![0; 1000]).await;
        assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(reply.json()["error"], "backup_too_large");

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
        assert_eq!(reply.json()["error"], "not_in_setup");
    }
}
