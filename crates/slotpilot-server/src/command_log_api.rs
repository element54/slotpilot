//! The log of race control's commands over HTTP: `GET /api/command-log`
//! reads it, newest first, for race control and administrators;
//! `/api/settings/command-log` holds how long its entries are kept, for
//! administrators. Entries cannot be changed or deleted one by one.
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/users.ts`).

use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_core::LockExt;
use slotpilot_store::{CommandLogPage, Database, Role};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::auth::Auth;
use crate::command_log;
use crate::openapi::NeedsLogin;

/// How many entries are given unless asked otherwise, and at most.
const DEFAULT_LIMIT: usize = 100;
const MAX_LIMIT: usize = 500;

/// The longest time entries are kept, in days, short of forever.
pub(crate) const MAX_KEEP_DAYS: u32 = 3650;

#[derive(Clone)]
pub struct CommandLogState {
    pub auth: Auth,
    pub db: Arc<Mutex<Database>>,
}

pub fn router(state: CommandLogState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<CommandLogState> {
    OpenApiRouter::new()
        .routes(routes!(command_log))
        .routes(routes!(settings, set_settings))
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Runs `work` on the database where it may block, for callers with at
/// least `role`.
async fn with_db<T: Send + 'static>(
    state: &CommandLogState,
    headers: &HeaderMap,
    role: Role,
    work: impl FnOnce(&mut Database) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let CommandLogState { auth, db } = state.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        auth.require_role(token.as_deref(), role)?;
        let mut db = db.lock_or_recover();
        work(&mut db)
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

#[derive(Debug, Deserialize)]
struct PageQuery {
    before: Option<i64>,
    limit: Option<usize>,
}

/// Read the log of commands
///
/// Who gave which of race control's commands when: starting, pausing and
/// ending runs, throwing them away, chaos, penalties and corrections,
/// during a run and in saved results, and deleting results; each with the
/// run it was about. Only commands that took effect. Entries outlive the
/// run, result and user they name. Newest first, in pages: `older` of one
/// page is `before` of the next.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/command-log",
    tag = "race",
    operation_id = "listCommandLog",
    extensions(("x-stability" = json!("experimental"))),
    params(
        ("before" = Option<i64>, Query, description = "Only entries before the one with this id"),
        ("limit" = Option<usize>, Query, description = "How many entries at most, 100 unless \
                                                        given, no more than 500"),
    ),
    responses(
        (status = OK, description = "The entries", body = CommandLogPage),
        (status = BAD_REQUEST, description = "A parameter that is no number (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn command_log(
    State(state): State<CommandLogState>,
    headers: HeaderMap,
    Query(page): Query<PageQuery>,
) -> ApiResult<Json<CommandLogPage>> {
    let limit = page.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    with_db(&state, &headers, Role::RaceControl, move |db| {
        Ok(Json(db.command_log(page.before, limit).map_err(internal)?))
    })
    .await
}

/// How long the log of commands is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct CommandLogSettings {
    /// Entries are removed after this many days, 1 to 3650; `null`: never.
    #[schema(required = true, minimum = 1, maximum = 3650)]
    keep_days: Option<u32>,
}

/// Read how long the log of commands is kept
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/settings/command-log",
    tag = "settings",
    operation_id = "getCommandLogSettings",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The settings", body = CommandLogSettings),
        NeedsLogin,
    )
)]
async fn settings(
    State(state): State<CommandLogState>,
    headers: HeaderMap,
) -> ApiResult<Json<CommandLogSettings>> {
    with_db(&state, &headers, Role::Admin, |db| {
        let keep_days = db.command_log_days().map_err(internal)?;
        Ok(Json(CommandLogSettings { keep_days }))
    })
    .await
}

/// Change how long the log of commands is kept
///
/// Entries older than that are removed at once, and later ones once they
/// are.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/settings/command-log",
    tag = "settings",
    operation_id = "setCommandLogSettings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = CommandLogSettings,
    responses(
        (status = OK, description = "The settings as saved", body = CommandLogSettings),
        (status = BAD_REQUEST, description = "Not the expected JSON, or days out of range \
                                              (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn set_settings(
    State(state): State<CommandLogState>,
    headers: HeaderMap,
    body: Result<Json<CommandLogSettings>, JsonRejection>,
) -> ApiResult<Json<CommandLogSettings>> {
    let Json(body) = body?;
    if body
        .keep_days
        .is_some_and(|days| !(1..=MAX_KEEP_DAYS).contains(&days))
    {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    }
    with_db(&state, &headers, Role::Admin, move |db| {
        db.set_command_log_days(body.keep_days).map_err(internal)?;
        command_log::expire(db);
        Ok(Json(body))
    })
    .await
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};
    use slotpilot_store::{CommandAction, CommandGiver, CommandRun, LoggedCommand, ResultKind};

    use super::*;
    use crate::test_support;

    struct Fixture {
        service: Router,
        db: Arc<Mutex<Database>>,
        admin: String,
        race_control: String,
    }

    fn fixture() -> Fixture {
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let auth = Auth::shared(db.clone());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        auth.create_user(Some(&admin), "Rita", "rita-password", Role::RaceControl)
            .unwrap();
        let race_control = auth
            .login("Rita", "rita-password", [127, 0, 0, 1].into())
            .unwrap()
            .token;
        Fixture {
            service: router(CommandLogState {
                auth,
                db: db.clone(),
            })
            .split_for_parts()
            .0,
            db,
            admin,
            race_control,
        }
    }

    impl Fixture {
        async fn call(
            &self,
            method: Method,
            path: &str,
            token: Option<&str>,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            test_support::call(&self.service, method, path, token, body).await
        }

        fn log(&self, at: i64) -> i64 {
            let command = LoggedCommand {
                by: Some(CommandGiver {
                    name: "Rita".into(),
                    token: false,
                }),
                action: CommandAction::Start,
                run: CommandRun {
                    id: None,
                    result: None,
                    kind: ResultKind::Race,
                    mini: false,
                    heat: None,
                    started_at: None,
                    track: "Home".into(),
                    race_profile: "2 laps".into(),
                    name: None,
                },
                lane: None,
                driver: None,
                team: None,
                penalty: None,
                correction: None,
                button: None,
                not_ready: Vec::new(),
            };
            self.db.lock().unwrap().log_command(at, &command).unwrap()
        }
    }

    fn ids(page: &Value) -> Vec<i64> {
        page["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["id"].as_i64().unwrap())
            .collect()
    }

    #[tokio::test]
    async fn race_control_reads_the_log_in_pages() {
        let f = fixture();
        let logged: Vec<i64> = (0..3).map(|at| f.log(at)).collect();
        let path = "/api/command-log";
        let (status, _) = f.call(Method::GET, path, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        for token in [&f.race_control, &f.admin] {
            let (status, page) = f.call(Method::GET, path, Some(token), None).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(ids(&page), [logged[2], logged[1], logged[0]]);
            assert_eq!(page["older"], Value::Null);
            assert_eq!(page["entries"][0]["command"]["by"], json!({"name": "Rita"}));
        }
        let token = Some(f.race_control.as_str());
        let (_, page) = f
            .call(Method::GET, "/api/command-log?limit=2", token, None)
            .await;
        assert_eq!(ids(&page), [logged[2], logged[1]]);
        let next = format!("/api/command-log?limit=2&before={}", page["older"]);
        let (_, page) = f.call(Method::GET, &next, token, None).await;
        assert_eq!(ids(&page), [logged[0]]);
    }

    #[tokio::test]
    async fn administrators_set_how_long_entries_are_kept() {
        let f = fixture();
        f.log(0);
        let recent = f.log(command_log::now());
        let path = "/api/settings/command-log";
        let admin = Some(f.admin.as_str());
        let (status, _) = f.call(Method::GET, path, Some(&f.race_control), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (_, settings) = f.call(Method::GET, path, admin, None).await;
        assert_eq!(settings, json!({"keep_days": null}));
        for days in [json!(0), json!(3651), json!(-1), json!("long")] {
            let body = Some(json!({"keep_days": days}));
            let (status, _) = f.call(Method::PUT, path, admin, body).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{days}");
        }
        let body = Some(json!({"keep_days": 30}));
        let (status, _) = f
            .call(Method::PUT, path, Some(&f.race_control), body.clone())
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, settings) = f.call(Method::PUT, path, admin, body).await;
        assert_eq!(
            (status, settings),
            (StatusCode::OK, json!({"keep_days": 30}))
        );
        // What was older went at once.
        let (_, page) = f.call(Method::GET, "/api/command-log", admin, None).await;
        assert_eq!(ids(&page), [recent]);
    }

    #[tokio::test]
    async fn answers_match_the_specification() {
        let f = fixture();
        f.log(0);
        let spec = crate::openapi::specification();
        for path in ["/api/command-log", "/api/settings/command-log"] {
            let (status, body) = f.call(Method::GET, path, Some(&f.admin), None).await;
            assert_eq!(status, StatusCode::OK);
            let schema = &spec["paths"][path]["get"]["responses"]["200"]["content"]["application/json"]
                ["schema"];
            crate::openapi::assert_matches(schema.clone(), &body);
        }
    }
}
