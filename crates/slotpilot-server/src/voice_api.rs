//! Piper voices installed and removed by administrators, under
//! `/api/settings/speech/` (see `voice_install.rs`).
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/speech.ts`).
//!
//! - `GET catalog`: the voices of the Piper catalogue on the internet
//!   (`catalog_unavailable` if it cannot be read).
//! - `GET installed`: the Piper voices in the voices folder and the
//!   download under way or the last one.
//! - `POST voices/{id}/download`: starts downloading a voice of the
//!   catalogue (`voice_exists`, `download_running`, `unknown_voice`).
//! - `POST voices/upload`: installs a voice uploaded as `multipart/form-data`
//!   with the fields `model` (the `.onnx` file, named as it is) and
//!   `config` (its `.onnx.json`).
//! - `DELETE voices/{id}`: removes a voice; the entries of the speech table
//!   that name it stay and are skipped.

use std::io::Write;

use axum::Json;
use axum::extract::multipart::MultipartError;
use axum::extract::{Multipart, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::Serialize;
use slotpilot_store::Role;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{
    ApiError, ApiResult, ErrorCode, credential, large_bodies, login_check, same_origin_only,
};
use crate::auth::Auth;
use crate::openapi::NeedsLogin;
use crate::speech_prepare::Preparer;
use crate::voice_install::{
    CatalogVoice, DownloadStatus, InstallError, InstalledVoice, MAX_CONFIG_BYTES, MAX_MODEL_BYTES,
    VoiceInstaller,
};

#[derive(Clone)]
pub struct VoiceState {
    pub auth: Auth,
    pub installer: VoiceInstaller,
    /// Prepares announcements again once voices changed.
    pub preparer: Preparer,
}

pub fn router(state: VoiceState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .layer(login_check(state.auth.clone()))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<VoiceState> {
    let upload_limit = (MAX_MODEL_BYTES + MAX_CONFIG_BYTES + 64 * 1024) as usize;
    OpenApiRouter::new()
        .routes(routes!(catalog))
        .routes(routes!(installed))
        .routes(routes!(start_download))
        .routes(large_bodies(routes!(upload), Role::Admin, upload_limit))
        .routes(routes!(remove))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

fn install_error(error: InstallError) -> ApiError {
    let code = match error {
        InstallError::CatalogUnavailable(detail) => {
            tracing::warn!("the voice catalogue cannot be read: {detail}");
            ErrorCode::CatalogUnavailable
        }
        InstallError::UnknownVoice => ErrorCode::UnknownVoice,
        InstallError::VoiceExists => ErrorCode::VoiceExists,
        InstallError::DownloadRunning => ErrorCode::DownloadRunning,
        InstallError::InvalidVoice => ErrorCode::InvalidVoice,
        InstallError::TooLarge => ErrorCode::VoiceTooLarge,
        InstallError::Io(error) => return internal(error),
    };
    ApiError::Code(code)
}

/// Runs `work` where it may block, for administrators only.
async fn as_admin<T: Send + 'static>(
    state: &VoiceState,
    headers: &HeaderMap,
    work: impl FnOnce(&VoiceState) -> Result<T, ApiError> + Send + 'static,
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

/// The voices of the Piper catalogue.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = VoiceCatalog)]
struct CatalogDto {
    voices: Vec<CatalogVoice>,
}

/// The Piper voice catalogue
///
/// The voices of the official Piper voice collection on the internet,
/// read by the service (kept an hour).
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/settings/speech/catalog",
    tag = "settings",
    operation_id = "getVoiceCatalog",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The catalogue", body = CatalogDto),
        (status = BAD_GATEWAY, description = "The catalogue cannot be read \
                                              (`catalog_unavailable`)"),
        NeedsLogin,
    )
)]
async fn catalog(
    State(state): State<VoiceState>,
    headers: HeaderMap,
) -> ApiResult<Json<CatalogDto>> {
    as_admin(&state, &headers, |state| {
        let voices = state.installer.catalog().map_err(install_error)?;
        Ok(Json(CatalogDto {
            voices: voices.as_ref().clone(),
        }))
    })
    .await
}

/// The Piper voices installed, and the download under way or the last
/// one.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = InstalledVoices)]
struct InstalledDto {
    voices: Vec<InstalledVoice>,
    #[schema(required = true)]
    download: Option<DownloadStatus>,
}

/// The Piper voices installed
///
/// The voices in the voices folder (whether or not Piper is installed),
/// and the download under way or the last one.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/settings/speech/installed",
    tag = "settings",
    operation_id = "listInstalledVoices",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The voices", body = InstalledDto), NeedsLogin)
)]
async fn installed(
    State(state): State<VoiceState>,
    headers: HeaderMap,
) -> ApiResult<Json<InstalledDto>> {
    as_admin(&state, &headers, |state| {
        // The download first: once it is said to be done, its voice is
        // among those listed after.
        let download = state.installer.download_status();
        Ok(Json(InstalledDto {
            voices: state.installer.installed(),
            download,
        }))
    })
    .await
}

/// Download a voice of the catalogue
///
/// Starts the download; `installed` tells how it goes. The service checks
/// size and digest before it installs the voice.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/settings/speech/voices/{id}/download",
    tag = "settings",
    operation_id = "downloadVoice",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The voice's id in the catalogue")),
    responses(
        (status = ACCEPTED, description = "The download started", body = DownloadStatus),
        (status = NOT_FOUND, description = "No such voice in the catalogue (`unknown_voice`)"),
        (status = CONFLICT, description = "Installed already (`voice_exists`), or a download \
                                           runs (`download_running`)"),
        (status = BAD_GATEWAY, description = "The catalogue cannot be read \
                                              (`catalog_unavailable`)"),
        NeedsLogin,
    )
)]
async fn start_download(
    State(state): State<VoiceState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<(StatusCode, Json<DownloadStatus>)> {
    as_admin(&state, &headers, move |state| {
        let status = state.installer.start_download(&id).map_err(install_error)?;
        Ok((StatusCode::ACCEPTED, Json(status)))
    })
    .await
}

/// A Piper voice to upload, for the specification only.
#[derive(ToSchema)]
#[allow(dead_code)]
struct VoiceUpload {
    /// The model, a `.onnx` file named as the voice is.
    #[schema(value_type = String, format = Binary)]
    model: Vec<u8>,
    /// Its config, the `.onnx.json` file.
    #[schema(value_type = String, format = Binary)]
    config: Vec<u8>,
}

/// A form that cannot be read: too large for the body limit, or no form.
fn bad_form(error: MultipartError) -> ApiError {
    ApiError::Code(if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        ErrorCode::VoiceTooLarge
    } else {
        ErrorCode::BadRequest
    })
}

/// Install an uploaded voice
///
/// A Piper voice as `multipart/form-data`: the model (`.onnx`, named as
/// it is) and its config (`.onnx.json`); the language comes from the
/// config.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/settings/speech/voices/upload",
    tag = "settings",
    operation_id = "uploadVoice",
    extensions(("x-stability" = json!("experimental"))),
    request_body(content = VoiceUpload, content_type = "multipart/form-data"),
    responses(
        (status = CREATED, description = "The voice installed", body = InstalledVoice),
        (status = BAD_REQUEST, description = "Not the expected form (`bad_request`), or no \
                                              Piper voice (`invalid_voice`)"),
        (status = CONFLICT, description = "A voice of this name is installed \
                                           (`voice_exists`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than the service accepts: 512 MiB \
                                                    for the model, 1 MiB for the config \
                                                    (`voice_too_large`)"),
        NeedsLogin,
    )
)]
async fn upload(
    State(state): State<VoiceState>,
    headers: HeaderMap,
    mut form: Multipart,
) -> ApiResult<(StatusCode, Json<InstalledVoice>)> {
    // Refuse early, before a large upload is read.
    as_admin(&state, &headers, |_| Ok(())).await?;
    let mut model = None;
    let mut config: Option<Vec<u8>> = None;
    while let Some(mut field) = form.next_field().await.map_err(bad_form)? {
        match field.name() {
            Some("model") => {
                let name = field.file_name().unwrap_or_default().to_owned();
                let installer = state.installer.clone();
                let mut file = tokio::task::spawn_blocking(move || installer.upload_file())
                    .await
                    .map_err(internal)?
                    .map_err(internal)?;
                let mut received: u64 = 0;
                while let Some(chunk) = field.chunk().await.map_err(bad_form)? {
                    received += chunk.len() as u64;
                    if received > MAX_MODEL_BYTES {
                        return Err(ApiError::Code(ErrorCode::VoiceTooLarge));
                    }
                    // Small writes to a local file: fine on this thread.
                    file.write_all(&chunk).map_err(internal)?;
                }
                model = Some((file, name));
            }
            Some("config") => {
                let mut bytes = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(bad_form)? {
                    bytes.extend_from_slice(&chunk);
                    if bytes.len() as u64 > MAX_CONFIG_BYTES {
                        return Err(ApiError::Code(ErrorCode::VoiceTooLarge));
                    }
                }
                config = Some(bytes);
            }
            _ => return Err(ApiError::Code(ErrorCode::BadRequest)),
        }
    }
    let (Some((file, name)), Some(config)) = (model, config) else {
        return Err(ApiError::Code(ErrorCode::InvalidVoice));
    };
    as_admin(&state, &headers, move |state| {
        let voice = state
            .installer
            .install_upload(file, &name, &config)
            .map_err(install_error)?;
        state.preparer.wake();
        Ok((StatusCode::CREATED, Json(voice)))
    })
    .await
}

/// Remove a voice
///
/// The entries of the speech table that name it stay: the next entry speaks
/// until the voice is installed again.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/settings/speech/voices/{id}",
    tag = "settings",
    operation_id = "deleteVoice",
    extensions(("x-stability" = json!("experimental"))),
    params(("id" = String, Path, description = "The voice's id")),
    responses(
        (status = NO_CONTENT, description = "Removed"),
        (status = NOT_FOUND, description = "No such voice installed (`unknown_voice`)"),
        NeedsLogin,
    )
)]
async fn remove(
    State(state): State<VoiceState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    as_admin(&state, &headers, move |state| {
        state.installer.delete(&id).map_err(install_error)?;
        state.preparer.wake();
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use std::sync::Arc;
    use std::time::Duration;

    use axum::body::Body;

    use axum::http::{Method, header};
    use serde_json::{Value, json};
    use slotpilot_store::{Database, SpeechEntry, SpeechEntryKind, SpeechSettings};
    use tempfile::TempDir;

    use super::*;
    use crate::test_support;

    /// The routes as the service serves them.
    fn router(state: VoiceState) -> Router {
        super::router(state).split_for_parts().0
    }

    use crate::app::App;
    use crate::app::tests::app;
    use crate::speech::tests::{add_voice, speech};
    use crate::speech_table::tests::table;
    use crate::voice_install::tests::{BASE, CONFIG, FakeFetch, MODEL, fake_fetch};

    struct Fixture {
        service: Router,
        app: App,
        admin: String,
        race_control: String,
        voices_dir: TempDir,
        _app_folder: TempDir,
    }

    fn fixture_with(fetch: Arc<FakeFetch>) -> Fixture {
        let (app, _events, app_folder) = app();
        let (speech, _jobs, voices_dir) = speech(true, true);
        let preparer = Preparer::new(table(&speech).0, voices_dir.path());
        let installer = VoiceInstaller::new(speech, Box::new(fetch), BASE);
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
            .unwrap();
        let race_control = auth
            .login("Bert", "bert-password", "127.0.0.1".parse().unwrap())
            .unwrap()
            .token;
        Fixture {
            service: router(VoiceState {
                auth,
                installer,
                preparer,
            }),
            app,
            admin,
            race_control,
            voices_dir,
            _app_folder: app_folder,
        }
    }

    fn fixture() -> Fixture {
        fixture_with(fake_fetch())
    }

    impl Fixture {
        async fn send(
            &self,
            method: Method,
            uri: &str,
            token: Option<&str>,
            content_type: &str,
            body: Body,
        ) -> (StatusCode, Value) {
            let request = test_support::request(method, uri, token)
                .header(header::CONTENT_TYPE, content_type)
                .body(body)
                .unwrap();
            let reply = test_support::send(&self.service, request).await;
            (reply.status, reply.json())
        }

        async fn call(
            &self,
            method: Method,
            uri: &str,
            token: Option<&str>,
        ) -> (StatusCode, Value) {
            self.send(method, uri, token, "application/json", Body::empty())
                .await
        }

        async fn upload(
            &self,
            token: Option<&str>,
            parts: &[(&str, &str, &[u8])],
        ) -> (StatusCode, Value) {
            let boundary = "slotpilot-test-boundary";
            let mut body = Vec::new();
            for (field, file, bytes) in parts {
                body.extend_from_slice(
                    format!(
                        "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{file}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(bytes);
                body.extend_from_slice(b"\r\n");
            }
            body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
            self.send(
                Method::POST,
                "/api/settings/speech/voices/upload",
                token,
                &format!("multipart/form-data; boundary={boundary}"),
                Body::from(body),
            )
            .await
        }
    }

    #[tokio::test]
    async fn an_upload_is_refused_before_its_body_is_read() {
        let f = fixture();
        let form = "multipart/form-data; boundary=slotpilot-test-boundary";
        let path = "/api/settings/speech/voices/upload";
        let none = test_support::Login::None;
        test_support::assert_refused_unread(
            &f.service,
            Method::POST,
            path,
            none,
            form,
            ErrorCode::Unauthorized,
        )
        .await;
        let race_control = test_support::Login::Cookie(&f.race_control);
        test_support::assert_refused_unread(
            &f.service,
            Method::POST,
            path,
            race_control,
            form,
            ErrorCode::Forbidden,
        )
        .await;
    }

    #[tokio::test]
    async fn admins_download_a_voice_of_the_catalogue() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (status, body) = f
            .call(Method::GET, "/api/settings/speech/catalog", admin)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["voices"][0]["id"], "de_DE-thorsten-medium");
        assert_eq!(body["voices"][0]["language"], "de");
        assert_eq!(
            body["voices"][0]["size_bytes"],
            (MODEL.len() + CONFIG.len()) as u64
        );

        let uri = "/api/settings/speech/voices/de_DE-thorsten-medium/download";
        let (status, body) = f.call(Method::POST, uri, admin).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(body["id"], "de_DE-thorsten-medium");
        let mut installed = Value::Null;
        for _ in 0..500 {
            (_, installed) = f
                .call(Method::GET, "/api/settings/speech/installed", admin)
                .await;
            if installed["download"]["state"] != "running" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(installed["download"]["state"], "done");
        assert_eq!(installed["voices"][0]["id"], "de_DE-thorsten-medium");

        let (status, body) = f.call(Method::POST, uri, admin).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body, test_support::problem_named("voice_exists"));
        let unknown = "/api/settings/speech/voices/xx-none/download";
        let (status, body) = f.call(Method::POST, unknown, admin).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, test_support::problem_named("unknown_voice"));
    }

    #[tokio::test]
    async fn an_unreachable_catalogue_is_reported() {
        let f = fixture_with(Arc::new(FakeFetch::default()));
        let admin = Some(f.admin.as_str());
        let (status, body) = f
            .call(Method::GET, "/api/settings/speech/catalog", admin)
            .await;
        assert_eq!(status, StatusCode::BAD_GATEWAY);
        assert_eq!(body, test_support::problem_named("catalog_unavailable"));
    }

    #[tokio::test]
    async fn admins_upload_a_voice_with_its_config() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (status, body) = f
            .upload(
                admin,
                &[
                    ("model", "de_DE-eigen-low.onnx", MODEL),
                    ("config", "de_DE-eigen-low.onnx.json", CONFIG),
                ],
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        assert_eq!(body["id"], "de_DE-eigen-low");
        assert_eq!(body["language"], "de");
        let model = f.voices_dir.path().join("voices/de/de_DE-eigen-low.onnx");
        assert_eq!(std::fs::read(model).unwrap(), MODEL);

        let (status, body) = f
            .upload(admin, &[("model", "de_DE-other-low.onnx", MODEL)])
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, test_support::problem_named("invalid_voice"));
        let (status, _) = f
            .upload(admin, &[("photo", "x.jpg", b"jpeg".as_slice())])
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_removed_voice_leaves_its_entry_in_the_table() {
        let f = fixture();
        add_voice(f.voices_dir.path(), "de", "de_DE-a");
        let mut settings = SpeechSettings::default();
        settings.entries.insert(
            0,
            SpeechEntry {
                id: "piper-de".to_owned(),
                on: true,
                language: Some("de".to_owned()),
                kind: SpeechEntryKind::Piper {
                    voice: Some("de_DE-a".to_owned()),
                },
            },
        );
        f.app.set_speech_settings(settings.clone()).unwrap();
        let admin = Some(f.admin.as_str());
        let uri = "/api/settings/speech/voices/de_DE-a";
        let (status, _) = f.call(Method::DELETE, uri, admin).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(f.app.speech_settings(), settings);
        let (status, body) = f.call(Method::DELETE, uri, admin).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, test_support::problem_named("unknown_voice"));
    }

    #[tokio::test]
    async fn only_administrators_manage_voices() {
        let f = fixture();
        add_voice(f.voices_dir.path(), "de", "de_DE-a");
        let race_control = Some(f.race_control.as_str());
        for (method, uri) in [
            (Method::GET, "/api/settings/speech/catalog"),
            (Method::GET, "/api/settings/speech/installed"),
            (
                Method::POST,
                "/api/settings/speech/voices/de_DE-thorsten-medium/download",
            ),
            (Method::DELETE, "/api/settings/speech/voices/de_DE-a"),
        ] {
            let (status, _) = f.call(method.clone(), uri, race_control).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
            let (status, _) = f.call(method.clone(), uri, None).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
        }
        let (status, _) = f
            .upload(
                race_control,
                &[
                    ("model", "x.onnx", MODEL),
                    ("config", "x.onnx.json", CONFIG),
                ],
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(f.voices_dir.path().join("voices/de/de_DE-a.onnx").exists());
    }

    #[tokio::test]
    async fn answers_match_the_specification() {
        use crate::openapi::assert_matches;
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (_, catalog) = f
            .call(Method::GET, "/api/settings/speech/catalog", admin)
            .await;
        assert_matches(
            json!({"$ref": "#/components/schemas/VoiceCatalog"}),
            &catalog,
        );
        let uri = "/api/settings/speech/voices/de_DE-thorsten-medium/download";
        let (_, status) = f.call(Method::POST, uri, admin).await;
        assert_matches(
            json!({"$ref": "#/components/schemas/DownloadStatus"}),
            &status,
        );
        let (_, installed) = f
            .call(Method::GET, "/api/settings/speech/installed", admin)
            .await;
        assert_matches(
            json!({"$ref": "#/components/schemas/InstalledVoices"}),
            &installed,
        );
    }
}
