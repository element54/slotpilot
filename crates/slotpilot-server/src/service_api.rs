//! The service page, for administrators: how the service runs (version,
//! since when, where it listens and keeps its data, its memory use), the
//! last lines of its log, the check for a new version (see
//! `update_check.rs`), and stopping or restarting it (see `shutdown.rs`).
//!
//! `GET /api/service`, `GET /api/service/log`, `GET /api/service/log.txt`,
//! `POST /api/service/update-check`, `POST /api/service/restart` and
//! `POST /api/service/stop`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware;
use axum::response::IntoResponse;
use serde::Serialize;
use slotpilot_store::{Role, utc_timestamp};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::auth::Auth;
use crate::logging::LogBuffer;
use crate::openapi::NeedsLogin;
use crate::shutdown::{Action, Shutdown};
use crate::update_check::{CheckError, UpdateCheck, UpdateChecker};

/// What does not change while the service runs.
#[derive(Clone)]
pub struct Started {
    pub at: SystemTime,
    pub instant: Instant,
    /// The address it listens on.
    pub address: String,
    pub data_dir: PathBuf,
}

/// The folder of the log files, while the service writes them.
pub type LogDir = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

#[derive(Clone)]
pub struct ServiceState {
    pub auth: Auth,
    pub updates: UpdateChecker,
    pub started: Arc<Started>,
    pub log_dir: LogDir,
    pub logs: LogBuffer,
    pub shutdown: Shutdown,
    /// Whether a run is under way or the start lights count down.
    pub busy: Arc<dyn Fn() -> bool + Send + Sync>,
    /// The memory the process holds, in bytes, if known.
    pub memory: Arc<dyn Fn() -> Option<u64> + Send + Sync>,
}

/// The resident set size of this process, where the system tells.
pub fn resident_memory() -> Option<u64> {
    memory_stats::memory_stats().map(|stats| stats.physical_mem as u64)
}

pub fn router(state: ServiceState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<ServiceState> {
    OpenApiRouter::new()
        .routes(routes!(status))
        .routes(routes!(log))
        .routes(routes!(log_text))
        .routes(routes!(update_check))
        .routes(routes!(restart))
        .routes(routes!(stop))
}

/// How the service runs.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ServiceStatus)]
struct StatusDto {
    /// The version of the service (SemVer).
    version: &'static str,
    /// The short id of the commit it was built from, if known.
    #[schema(required = true)]
    commit: Option<&'static str>,
    /// When it started, in UTC (RFC 3339).
    started_at: String,
    /// How long it has been running, in whole seconds.
    uptime_s: u64,
    /// The address it listens on, e.g. `0.0.0.0:8080`.
    address: String,
    /// The data folder: profiles, database, photos, voices.
    data_dir: String,
    /// The folder of the log files, while it logs to files (`--log-dir`,
    /// or as switched in the tray).
    #[schema(required = true)]
    log_dir: Option<String>,
    /// The operating system, e.g. `linux`, `windows`, `macos`.
    os: &'static str,
    /// The processor architecture, e.g. `x86_64`, `aarch64`.
    arch: &'static str,
    /// The memory the service holds (resident set size) in bytes, if the
    /// system tells.
    #[schema(required = true)]
    memory_bytes: Option<u64>,
    /// Whether a run is under way or the start lights count down, so that
    /// stopping would interrupt it.
    busy: bool,
    /// Whether a supervisor restarts the service (`SLOTPILOT_SUPERVISED=1`).
    supervised: bool,
}

/// A line of the service's log.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ServiceLogLine)]
struct LogLineDto {
    /// Counts up with every line logged since the start.
    seq: u64,
    text: String,
}

/// The last lines of the service's log, as the console shows them.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ServiceLog)]
struct LogDto {
    /// The oldest first; at most 200.
    lines: Vec<LogLineDto>,
}

/// Checks the caller is an administrator; the check may touch the
/// database, so it runs where it may block.
async fn as_admin(state: &ServiceState, headers: &HeaderMap) -> ApiResult<()> {
    let auth = state.auth.clone();
    let token = credential(headers);
    tokio::task::spawn_blocking(move || auth.require_role(token.as_deref(), Role::Admin))
        .await
        .map_err(|error| {
            tracing::error!("{error}");
            ApiError::Code(ErrorCode::Internal)
        })??;
    Ok(())
}

/// How the service runs
///
/// Version, commit, start time and uptime, address, data and log folders,
/// system, memory use, and whether a run is under way.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/service",
    tag = "service",
    operation_id = "getServiceStatus",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "How the service runs", body = StatusDto),
        NeedsLogin,
    )
)]
async fn status(
    State(state): State<ServiceState>,
    headers: HeaderMap,
) -> ApiResult<Json<StatusDto>> {
    as_admin(&state, &headers).await?;
    let about = crate::about_api::about_info();
    let started = &state.started;
    Ok(Json(StatusDto {
        version: about.version,
        commit: about.commit,
        started_at: utc_timestamp(started.at),
        uptime_s: started.instant.elapsed().as_secs(),
        address: started.address.clone(),
        data_dir: started.data_dir.display().to_string(),
        log_dir: (state.log_dir)().map(|dir| dir.display().to_string()),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        memory_bytes: (state.memory)(),
        busy: (state.busy)(),
        supervised: crate::shutdown::supervised(
            std::env::var(crate::shutdown::SUPERVISED_VAR)
                .ok()
                .as_deref(),
        ),
    }))
}

/// The last lines of the log
///
/// What the console showed last, at most 200 lines, at the console's level
/// (`-v`, `RUST_LOG`).
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/service/log",
    tag = "service",
    operation_id = "getServiceLog",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The lines", body = LogDto),
        NeedsLogin,
    )
)]
async fn log(State(state): State<ServiceState>, headers: HeaderMap) -> ApiResult<Json<LogDto>> {
    as_admin(&state, &headers).await?;
    let lines = state
        .logs
        .lines()
        .into_iter()
        .map(|line| LogLineDto {
            seq: line.seq,
            text: line.text,
        })
        .collect();
    Ok(Json(LogDto { lines }))
}

/// Download the last lines of the log
///
/// The same lines as `GET /api/service/log`, as a text file.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/service/log.txt",
    tag = "service",
    operation_id = "downloadServiceLog",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The lines, one per line", body = String,
         content_type = "text/plain"),
        NeedsLogin,
    )
)]
async fn log_text(
    State(state): State<ServiceState>,
    headers: HeaderMap,
) -> ApiResult<impl IntoResponse> {
    as_admin(&state, &headers).await?;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/plain; charset=utf-8"),
            ),
            (
                header::CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment; filename=\"slotpilot-log.txt\""),
            ),
        ],
        state.logs.text(),
    ))
}

impl From<CheckError> for ApiError {
    fn from(error: CheckError) -> Self {
        ApiError::Code(match error {
            CheckError::Unreachable => ErrorCode::UpdatesUnreachable,
            CheckError::Refused => ErrorCode::UpdatesRefused,
            CheckError::Unreadable => ErrorCode::UpdatesUnreadable,
        })
    }
}

/// Look for a new version
///
/// Asks GitHub for the finished versions of SlotPilot newer than the one
/// running, with their release notes and the packages for the system the
/// service runs on. Pre-releases are left out. The service asks only when
/// this is called, sends nothing about the installation, and downloads
/// and installs nothing; an answer is used again for 10 minutes.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/service/update-check",
    tag = "service",
    operation_id = "checkForUpdate",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The newer versions, none if this is the newest",
         body = UpdateCheck),
        (status = BAD_GATEWAY, description = "GitHub cannot be reached \
                                              (`updates_unreachable`), refuses \
                                              (`updates_refused`) or answered something \
                                              unexpected (`updates_unreadable`)"),
        NeedsLogin,
    )
)]
async fn update_check(
    State(state): State<ServiceState>,
    headers: HeaderMap,
) -> ApiResult<Json<UpdateCheck>> {
    as_admin(&state, &headers).await?;
    Ok(Json(state.updates.check().await?))
}

fn ask(state: &ServiceState, action: Action) -> ApiResult<StatusCode> {
    if !state.shutdown.request(action) {
        return Err(ApiError::Code(ErrorCode::ShuttingDown));
    }
    tracing::warn!("asked on the service page to {action:?}");
    Ok(StatusCode::ACCEPTED)
}

/// Restart the service
///
/// Answers at once, then shuts down gracefully (a run under way is
/// interrupted: it is offered for recovery after the restart) and starts
/// again: with `SLOTPILOT_SUPERVISED=1` it ends with exit code 75 and the
/// supervisor starts it; otherwise it starts itself again with the same
/// arguments. `GET /api/about` answers again once it is back.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/service/restart",
    tag = "service",
    operation_id = "restartService",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = ACCEPTED, description = "The service restarts"),
        (status = CONFLICT, description = "It stops or restarts already (`shutting_down`)"),
        NeedsLogin,
    )
)]
async fn restart(State(state): State<ServiceState>, headers: HeaderMap) -> ApiResult<StatusCode> {
    as_admin(&state, &headers).await?;
    ask(&state, Action::Restart)
}

/// Stop the service
///
/// Answers at once, then shuts down gracefully and ends (exit code 0). It
/// cannot be started again from the browser.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/service/stop",
    tag = "service",
    operation_id = "stopService",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = ACCEPTED, description = "The service stops"),
        (status = CONFLICT, description = "It stops or restarts already (`shutting_down`)"),
        NeedsLogin,
    )
)]
async fn stop(State(state): State<ServiceState>, headers: HeaderMap) -> ApiResult<StatusCode> {
    as_admin(&state, &headers).await?;
    ask(&state, Action::Stop)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use axum::Router;
    use axum::body::Body;
    use axum::http::Method;
    use serde_json::{Value, json};
    use slotpilot_store::Database;

    use super::*;
    use crate::test_support::{self, Login};
    use crate::update_check::tests::{FakeGithub, release};

    struct Fixture {
        service: Router,
        github: FakeGithub,
        shutdown: Shutdown,
        busy: Arc<AtomicBool>,
        log_dir: Arc<Mutex<Option<PathBuf>>>,
        admin: String,
        race_control: String,
        admin_token: String,
    }

    fn fixture() -> Fixture {
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let auth = Auth::shared(db);
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
            .unwrap();
        let race_control = auth
            .login("Bert", "bert-password", "127.0.0.1".parse().unwrap())
            .unwrap()
            .token;
        let admin_token = auth
            .create_token(Some(&admin), "Tray", Role::Admin, None)
            .unwrap()
            .secret;
        let logs = LogBuffer::default();
        logs.push("2026-12-13T10:00:00Z  WARN slotpilot_server: first");
        logs.push("2026-12-13T10:00:01Z ERROR slotpilot_server: second");
        let shutdown = Shutdown::default();
        let busy = Arc::new(AtomicBool::new(false));
        let log_dir = Arc::new(Mutex::new(None));
        let github = FakeGithub::start();
        let state = ServiceState {
            auth,
            updates: github.checker("0.2.0"),
            started: Arc::new(Started {
                at: SystemTime::now(),
                instant: Instant::now(),
                address: "0.0.0.0:8080".to_owned(),
                data_dir: PathBuf::from("/srv/slotpilot"),
            }),
            log_dir: {
                let log_dir = log_dir.clone();
                Arc::new(move || log_dir.lock().unwrap().clone())
            },
            logs,
            shutdown: shutdown.clone(),
            busy: {
                let busy = busy.clone();
                Arc::new(move || busy.load(Ordering::Relaxed))
            },
            memory: Arc::new(|| Some(42 << 20)),
        };
        Fixture {
            service: router(state).split_for_parts().0,
            github,
            shutdown,
            busy,
            log_dir,
            admin,
            race_control,
            admin_token,
        }
    }

    impl Fixture {
        async fn call<'a>(
            &self,
            method: Method,
            path: &str,
            login: impl Into<Login<'a>>,
        ) -> (StatusCode, Value) {
            test_support::call(&self.service, method, path, login, None).await
        }
    }

    #[tokio::test]
    async fn administrators_see_how_the_service_runs() {
        let f = fixture();
        let (status, body) = f
            .call(Method::GET, "/api/service", Some(f.admin.as_str()))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(body["address"], "0.0.0.0:8080");
        assert_eq!(
            body["data_dir"],
            PathBuf::from("/srv/slotpilot").display().to_string()
        );
        assert_eq!(body["log_dir"], Value::Null);
        assert_eq!(body["os"], std::env::consts::OS);
        assert_eq!(body["memory_bytes"], 42 << 20);
        assert_eq!(body["busy"], false);
        assert!(body["uptime_s"].as_u64().unwrap() < 5);
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/ServiceStatus"}),
            &body,
        );

        f.busy.store(true, Ordering::Relaxed);
        // Switched on meanwhile.
        *f.log_dir.lock().unwrap() = Some(PathBuf::from("/srv/logs"));
        let (_, body) = f
            .call(Method::GET, "/api/service", Login::Bearer(&f.admin_token))
            .await;
        assert_eq!(body["busy"], true);
        assert_eq!(
            body["log_dir"],
            PathBuf::from("/srv/logs").display().to_string()
        );
    }

    #[tokio::test]
    async fn the_last_log_lines_are_served_and_downloaded() {
        let f = fixture();
        let (status, body) = f
            .call(Method::GET, "/api/service/log", Some(f.admin.as_str()))
            .await;
        assert_eq!(status, StatusCode::OK);
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/ServiceLog"}), &body);
        let lines = body["lines"].as_array().unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines[1]["text"].as_str().unwrap().ends_with("second"));
        assert_eq!(
            lines[1]["seq"].as_u64().unwrap(),
            lines[0]["seq"].as_u64().unwrap() + 1
        );

        let request =
            test_support::request(Method::GET, "/api/service/log.txt", Some(f.admin.as_str()))
                .body(Body::empty())
                .unwrap();
        let reply = test_support::send(&f.service, request).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert!(
            reply.headers[header::CONTENT_DISPOSITION]
                .to_str()
                .unwrap()
                .starts_with("attachment")
        );
        let text = String::from_utf8(reply.bytes.to_vec()).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.ends_with("second\n"));
    }

    #[tokio::test]
    async fn a_restart_is_asked_for_once() {
        let f = fixture();
        let (status, body) = f
            .call(Method::POST, "/api/service/restart", Some(f.admin.as_str()))
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(body, Value::Null);
        assert_eq!(f.shutdown.asked(), Some(Action::Restart));
        let (status, body) = f
            .call(Method::POST, "/api/service/stop", Some(f.admin.as_str()))
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body, test_support::problem_named("shutting_down"));
        assert_eq!(f.shutdown.asked(), Some(Action::Restart));
    }

    #[tokio::test]
    async fn an_admin_token_may_stop_the_service() {
        let f = fixture();
        let (status, _) = f
            .call(
                Method::POST,
                "/api/service/stop",
                Login::Bearer(&f.admin_token),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert_eq!(f.shutdown.asked(), Some(Action::Stop));
    }

    #[tokio::test]
    async fn only_administrators_may_see_and_stop_it() {
        let f = fixture();
        for (method, path) in [
            (Method::GET, "/api/service"),
            (Method::GET, "/api/service/log"),
            (Method::GET, "/api/service/log.txt"),
            (Method::POST, "/api/service/update-check"),
            (Method::POST, "/api/service/restart"),
            (Method::POST, "/api/service/stop"),
        ] {
            let (status, body) = f.call(method.clone(), path, Login::None).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
            assert_eq!(body, test_support::problem_named("unauthorized"));
            let (status, body) = f.call(method, path, Some(f.race_control.as_str())).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
            assert_eq!(body, test_support::problem_named("forbidden"));
        }
        assert_eq!(f.shutdown.asked(), None);
        assert_eq!(f.github.asked(), 0);
    }

    #[tokio::test]
    async fn an_administrator_looks_for_a_new_version() {
        let f = fixture();
        // Nothing is asked by itself, nor by looking at the page.
        f.call(Method::GET, "/api/service", Some(f.admin.as_str()))
            .await;
        assert_eq!(f.github.asked(), 0);

        f.github
            .answers(200, &json!([release("0.3.0")]).to_string());
        let path = "/api/service/update-check";
        let (status, body) = f.call(Method::POST, path, Some(f.admin.as_str())).await;
        assert_eq!(status, StatusCode::OK);
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/UpdateCheck"}), &body);
        assert_eq!(body["current"], "0.2.0");
        assert_eq!(body["releases"][0]["version"], "0.3.0");
        assert_eq!(f.github.asked(), 1);
    }

    #[tokio::test]
    async fn a_failed_check_says_why() {
        for (status, answer, code) in [
            (403, "{}", "updates_refused"),
            (200, "<html>", "updates_unreadable"),
            // Hangs up without an answer.
            (0, "", "updates_unreachable"),
        ] {
            let f = fixture();
            f.github.answers(status, answer);
            let (status, body) = f
                .call(
                    Method::POST,
                    "/api/service/update-check",
                    Some(f.admin.as_str()),
                )
                .await;
            assert_eq!(status, StatusCode::BAD_GATEWAY);
            assert_eq!(body, test_support::problem_named(code));
        }
    }

    #[tokio::test]
    async fn a_page_of_another_site_cannot_stop_it() {
        let f = fixture();
        let request =
            test_support::request(Method::POST, "/api/service/stop", Some(f.admin.as_str()))
                .header(header::ORIGIN, "http://elsewhere.example")
                .body(Body::empty())
                .unwrap();
        let reply = test_support::send(&f.service, request).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
        assert_eq!(f.shutdown.asked(), None);
    }
}
