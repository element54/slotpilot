//! `POST /api/commands`: race control's commands over HTTP, for programs
//! that do not keep a WebSocket open. It takes the same JSON message as the
//! WebSocket (`ClientMessage`, the component `Command`) and runs it through
//! `App::command` with the caller's login, its role and name; a refused command
//! answers with the WebSocket's error code as the API's problem
//! (`refusal`). The UI keeps sending its commands over the WebSocket.

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use slotpilot_store::Role;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::{App, Sender};
use crate::auth::{Auth, Caller};
use crate::protocol::{self, ClientMessage};

#[derive(Clone)]
pub struct CommandState {
    pub auth: Auth,
    pub app: App,
}

pub fn router(state: CommandState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<CommandState> {
    OpenApiRouter::new().routes(routes!(run_command))
}

/// Whoever sent the request: the user of its session cookie or its API
/// token; without a valid login anyone while race control is open to
/// everyone, else `None`.
fn caller(auth: &Auth, headers: &HeaderMap) -> ApiResult<Option<Caller>> {
    let token = credential(headers);
    Ok(auth.caller_or_anyone(token.as_deref())?)
}

/// The role a refusal is judged by: none without a login, also while race
/// control is open to everyone (so what needs more answers `unauthorized`,
/// as the other endpoints do).
fn login_role(caller: Option<&Caller>) -> Option<Role> {
    caller
        .filter(|caller| !matches!(caller, Caller::Anyone))
        .map(Caller::role)
}

/// The API's error code for a command the WebSocket would refuse with
/// `code`, sent by a user with `role`: the code of the same name, but
/// `bad_request` for an unreadable message, and for a role too low
/// `unauthorized` without a login, else `forbidden`.
fn refusal(code: protocol::ErrorCode, role: Option<Role>) -> ErrorCode {
    use protocol::ErrorCode as Ws;
    match code {
        Ws::BadMessage => ErrorCode::BadRequest,
        Ws::Unauthorized if role.is_none() => ErrorCode::Unauthorized,
        Ws::Unauthorized => ErrorCode::Forbidden,
        Ws::NotAllowed => ErrorCode::NotAllowed,
        Ws::UnknownLane => ErrorCode::UnknownLane,
        Ws::UnknownProfile => ErrorCode::UnknownProfile,
        Ws::NoProfiles => ErrorCode::NoProfiles,
        Ws::UnknownDriver => ErrorCode::UnknownDriver,
        Ws::UnknownCar => ErrorCode::UnknownCar,
        Ws::UnknownTeam => ErrorCode::UnknownTeam,
        Ws::DriverTwice => ErrorCode::DriverTwice,
        Ws::NoEntrants => ErrorCode::NoEntrants,
        Ws::DriversWithoutLane => ErrorCode::DriversWithoutLane,
        Ws::NotConnected => ErrorCode::NotConnected,
        Ws::NotSimulated => ErrorCode::NotSimulated,
        Ws::ChaosSwitchOn => ErrorCode::ChaosSwitchOn,
        Ws::NotReady => ErrorCode::NotReady,
        Ws::Invalid => ErrorCode::Invalid,
        Ws::MarkTooLarge => ErrorCode::MarkTooLarge,
        Ws::UpdateRunning => ErrorCode::UpdateRunning,
        Ws::ImportRunning => ErrorCode::ImportRunning,
        Ws::UnknownResult => ErrorCode::UnknownResult,
        Ws::NothingToReplay => ErrorCode::NothingToReplay,
        // Only the WebSocket knows what was held up on the way.
        Ws::TooLate => ErrorCode::NotAllowed,
    }
}

/// Run a command
///
/// Runs one command as the WebSocket takes it (`Command`): starting,
/// pausing and resuming, setting up the next run, penalties, lap
/// corrections, the simulator and the rest of race control. Each command
/// needs the role its description names: `chaos` none, every other race
/// control. `probe_ack` belongs to the WebSocket and is refused. The
/// race's new state reaches every browser over the WebSocket, as after a
/// command sent there.
///
/// Role: race control. Only `chaos` needs no login.
#[utoipa::path(
    post,
    path = "/api/commands",
    tag = "race",
    operation_id = "runCommand",
    extensions(("x-stability" = json!("experimental"))),
    request_body = ClientMessage,
    responses(
        (status = NO_CONTENT, description = "Done"),
        (status = BAD_REQUEST, description = "No command the service can read: not JSON, an \
                                              unknown `type` or a field missing \
                                              (`bad_request`); `probe_ack`, which only the \
                                              WebSocket takes (`websocket_only`); a driver \
                                              twice on a lane or in the field (`driver_twice`); settings that \
                                              make no valid race, e.g. a mini race of 0 laps \
                                              (`invalid`); a metre lap that is no mark of \
                                              the track (`mark_too_large`)"),
        (status = UNAUTHORIZED, description = "The command needs race control and no valid \
                                               login came with it (`unauthorized`)"),
        (status = FORBIDDEN, description = "The login's role may not give the command, or the \
                                            request came from a page of another site \
                                            (`forbidden`)"),
        (status = NOT_FOUND, description = "No such lane or standings row (`unknown_lane`), \
                                            profile (`unknown_profile`), driver \
                                            (`unknown_driver`), car (`unknown_car`), team \
                                            (`unknown_team`) or saved result to replay \
                                            (`unknown_result`)"),
        (status = CONFLICT, description = "The command does not fit the state of the race now \
                                           (`not_allowed`), e.g. chaos while nothing runs; \
                                           nothing starts or resumes while the controller is \
                                           not connected (`not_connected`) or a chaos switch \
                                           is on (`chaos_switch_on`) or a firmware update \
                                           of the controller runs (`update_running`) or data is \
                                           being imported (`import_running`); a race \
                                           whose race profile starts only once everyone is \
                                           ready starts with someone not ready only \
                                           `anyway` (`not_ready`); \
                                           simulated passes and \
                                           buttons need the simulator as the controller \
                                           (`not_simulated`); a race in heats needs drivers \
                                           (`no_entrants`); a race without heats, a mini \
                                           race and qualifying start only once everyone in \
                                           the field has a lane (`drivers_without_lane`); \
                                           the profile folder has no usable \
                                           profiles (`no_profiles`); the saved result to \
                                           replay has no heats saved to play \
                                           (`nothing_to_replay`)"),
    )
)]
async fn run_command(
    State(state): State<CommandState>,
    headers: HeaderMap,
    body: Result<Json<ClientMessage>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(message) = body?;
    if matches!(message, ClientMessage::ProbeAck { .. }) {
        return Err(ApiError::Code(ErrorCode::WebsocketOnly));
    }
    let outcome = tokio::task::spawn_blocking(move || {
        let caller = caller(&state.auth, &headers)?;
        state
            .app
            .command(message, Sender::of(caller.as_ref()))
            .map_err(|code| ApiError::Code(refusal(code, login_role(caller.as_ref()))))
    })
    .await;
    match outcome {
        Ok(result) => result.map(|()| StatusCode::NO_CONTENT),
        Err(error) => {
            tracing::error!("{error}");
            Err(ApiError::Code(ErrorCode::Internal))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::Router;
    use axum::body::Body;

    use axum::http::{Method, header};
    use serde_json::{Value, json};
    use slotpilot_store::Database;
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::api::PROBLEM_JSON;
    use crate::test_support::{self, Login};

    use crate::app::tests::{app_on, snapshot};

    struct Fixture {
        app: App,
        service: Router,
        /// An administrator's login.
        token: String,
        /// An API token of race control.
        bot: String,
        _folder: TempDir,
    }

    fn fixture() -> Fixture {
        fixture_on(Database::open_in_memory().unwrap())
    }

    fn fixture_on(db: Database) -> Fixture {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(db));
        let (app, _events) = app_on(&folder, db.clone());
        let auth = Auth::shared(db);
        let token = auth.setup("Anna", "anna-password").unwrap().token;
        let bot = auth
            .create_token(Some(&token), "Bot", Role::RaceControl, None)
            .unwrap()
            .secret;
        Fixture {
            service: router(CommandState {
                auth,
                app: app.clone(),
            })
            .split_for_parts()
            .0,
            app,
            token,
            bot,
            _folder: folder,
        }
    }

    impl Fixture {
        /// Sends `body` as it is, with the login `token` if any.
        async fn send(&self, token: Option<&str>, body: &str) -> (StatusCode, Value) {
            let request = test_support::request(Method::POST, "/api/commands", token)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_owned()))
                .unwrap();
            let reply = test_support::send(&self.service, request).await;
            (reply.status, reply.json())
        }

        /// Sends `command` logged in as an administrator.
        async fn run(&self, command: Value) -> (StatusCode, Value) {
            self.send(Some(&self.token), &command.to_string()).await
        }

        /// Sends `command` without a login.
        async fn run_anonymously(&self, command: Value) -> (StatusCode, Value) {
            self.send(None, &command.to_string()).await
        }

        fn state(&self) -> Value {
            snapshot(&self.app)["state"].clone()
        }
    }

    const DONE: (StatusCode, Value) = (StatusCode::NO_CONTENT, Value::Null);

    #[tokio::test]
    async fn a_program_runs_commands_with_an_api_token_from_anywhere() {
        let f = fixture();
        let send = |token: &str| {
            let request =
                test_support::request(Method::POST, "/api/commands", Login::Bearer(token))
                    .header(header::ORIGIN, "http://overlay.example")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"type": "start"}"#))
                    .unwrap();
            f.service.clone().oneshot(request)
        };
        assert_eq!(send(&f.bot).await.unwrap().status(), StatusCode::NO_CONTENT);
        assert_eq!(f.state(), "running");
        let unknown = format!("sp_{}", "0".repeat(64));
        assert_eq!(
            send(&unknown).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }

    fn refused(status: StatusCode, code: &str) -> (StatusCode, Value) {
        (status, test_support::problem_named(code))
    }

    #[tokio::test]
    async fn race_control_starts_and_pauses_the_race() {
        let f = fixture();
        assert_eq!(
            f.run(json!({"type": "select_kind", "kind": "practice"}))
                .await,
            DONE
        );
        assert_eq!(snapshot(&f.app)["kind"], "practice");
        assert_eq!(f.run(json!({"type": "start"})).await, DONE);
        assert_eq!(f.state(), "running");
        assert_eq!(f.run(json!({"type": "pause"})).await, DONE);
        assert_eq!(f.state(), "paused");
        assert_eq!(f.run(json!({"type": "resume"})).await, DONE);
        assert_eq!(f.state(), "running");
    }

    #[tokio::test]
    async fn race_control_names_the_next_run() {
        let f = fixture();
        let name = json!({"type": "name_next_run", "name": "Club race"});
        assert_eq!(
            f.run_anonymously(name.clone()).await,
            refused(StatusCode::UNAUTHORIZED, "unauthorized")
        );
        assert_eq!(f.run(name).await, DONE);
        assert_eq!(snapshot(&f.app)["next_run_name"], "Club race");
        assert_eq!(f.run(json!({"type": "start"})).await, DONE);
        let run = f.app.run_id().unwrap();
        assert_eq!(
            f.app.roster().db().run_name(&run).unwrap().as_deref(),
            Some("Club race")
        );
    }

    #[tokio::test]
    async fn what_changes_a_run_is_logged_with_who_did_it() {
        let f = fixture();
        // A setup choice and what is refused are not.
        f.run(json!({"type": "select_kind", "kind": "practice"}))
            .await;
        f.run(json!({"type": "pause"})).await;
        assert_eq!(f.run(json!({"type": "start"})).await, DONE);
        assert_eq!(f.run_anonymously(json!({"type": "chaos"})).await, DONE);
        let discard = json!({"type": "discard"}).to_string();
        let request = test_support::request(Method::POST, "/api/commands", Login::Bearer(&f.bot))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(discard))
            .unwrap();
        let response = f.service.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let page = f.app.roster().db().command_log(None, 10).unwrap();
        let logged: Vec<_> = page
            .entries
            .iter()
            .map(|entry| {
                let command = serde_json::to_value(&entry.command).unwrap();
                (command["action"].clone(), command["by"].clone())
            })
            .collect();
        assert_eq!(
            logged,
            [
                (json!("discard"), json!({"name": "Bot", "token": true})),
                (json!("chaos"), json!(null)),
                (json!("start"), json!({"name": "Anna"})),
            ]
        );
    }

    #[tokio::test]
    async fn a_log_that_cannot_be_written_stops_no_command() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("slotpilot.db");
        let f = fixture_on(Database::open(&path).unwrap());
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute("DROP TABLE command_log", [])
            .unwrap();
        assert_eq!(f.run(json!({"type": "start"})).await, DONE);
        assert_eq!(f.state(), "running");
    }

    #[tokio::test]
    async fn commands_of_race_control_need_a_login() {
        let f = fixture();
        assert_eq!(
            f.run_anonymously(json!({"type": "start"})).await,
            refused(StatusCode::UNAUTHORIZED, "unauthorized")
        );
        assert_eq!(
            f.send(Some("no-such-session"), r#"{"type": "start"}"#)
                .await,
            refused(StatusCode::UNAUTHORIZED, "unauthorized")
        );
        assert_eq!(f.state(), "setup");
    }

    #[tokio::test]
    async fn race_control_open_to_everyone_takes_commands_without_a_login() {
        let f = fixture();
        f.app.roster().db().set_open_race_control(true).unwrap();
        assert_eq!(f.run_anonymously(json!({"type": "start"})).await, DONE);
        assert_eq!(f.run_anonymously(json!({"type": "pause"})).await, DONE);
        // A login that is no longer valid is the same as none.
        assert_eq!(
            f.send(Some("no-such-session"), r#"{"type": "resume"}"#)
                .await,
            DONE
        );
        assert_eq!(f.state(), "running");
        // A login keeps its own name in the log.
        assert_eq!(f.run(json!({"type": "pause"})).await, DONE);
        let page = f.app.roster().db().command_log(None, 10).unwrap();
        let givers: Vec<_> = page
            .entries
            .iter()
            .map(|entry| serde_json::to_value(&entry.command.by).unwrap())
            .collect();
        assert_eq!(
            givers,
            [
                json!({"name": "Anna"}),
                json!(null),
                json!(null),
                json!(null)
            ]
        );

        // Pages of other sites still may not.
        let request = test_support::request(Method::POST, "/api/commands", None)
            .header(header::ORIGIN, "http://elsewhere.example")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"type": "resume"}"#))
            .unwrap();
        let reply = test_support::send(&f.service, request).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);

        f.app.roster().db().set_open_race_control(false).unwrap();
        assert_eq!(
            f.run_anonymously(json!({"type": "resume"})).await,
            refused(StatusCode::UNAUTHORIZED, "unauthorized")
        );
    }

    #[test]
    fn a_login_whose_role_is_too_low_is_forbidden() {
        // Every role a login has may give every command today; a command
        // that needs more answers `forbidden` to a login and
        // `unauthorized` without one.
        let ws = protocol::ErrorCode::Unauthorized;
        assert_eq!(refusal(ws, None), ErrorCode::Unauthorized);
        assert_eq!(refusal(ws, Some(Role::RaceControl)), ErrorCode::Forbidden);
    }

    #[tokio::test]
    async fn anyone_calls_chaos_while_something_runs() {
        let f = fixture();
        assert_eq!(
            f.run_anonymously(json!({"type": "chaos"})).await,
            refused(StatusCode::CONFLICT, "not_allowed")
        );
        assert_eq!(f.run(json!({"type": "start"})).await, DONE);
        assert_eq!(f.run_anonymously(json!({"type": "chaos"})).await, DONE);
        assert_eq!(f.state(), "paused");
        assert_eq!(
            f.run_anonymously(json!({"type": "resume"})).await,
            refused(StatusCode::UNAUTHORIZED, "unauthorized")
        );
    }

    #[tokio::test]
    async fn a_command_that_does_not_fit_the_state_is_refused() {
        let f = fixture();
        assert_eq!(
            f.run(json!({"type": "pause"})).await,
            refused(StatusCode::CONFLICT, "not_allowed")
        );
        assert_eq!(
            f.run(json!({"type": "sim_pass", "lane": 99})).await,
            refused(StatusCode::NOT_FOUND, "unknown_lane")
        );
        assert_eq!(
            f.run(json!({"type": "select_track", "id": "nowhere"}))
                .await,
            refused(StatusCode::NOT_FOUND, "unknown_profile")
        );
        assert_eq!(
            f.run(json!({"type": "set_mini", "mini": {"length": {"kind": "laps", "laps": 0}}}))
                .await,
            refused(StatusCode::BAD_REQUEST, "invalid")
        );
        assert_eq!(f.state(), "setup");
    }

    #[tokio::test]
    async fn what_is_no_command_is_a_bad_request() {
        let f = fixture();
        for body in [
            "not json",
            r#"{"type": "take_off"}"#,
            r#"{"type": "sim_pass"}"#,
            r#"{"kind": "start"}"#,
        ] {
            assert_eq!(
                f.send(Some(&f.token), body).await,
                refused(StatusCode::BAD_REQUEST, "bad_request"),
                "{body}"
            );
        }
    }

    #[tokio::test]
    async fn probe_acks_go_over_the_websocket_only() {
        let f = fixture();
        let ack = json!({"type": "probe_ack", "id": 1, "display": "tv"});
        assert_eq!(
            f.run_anonymously(ack.clone()).await,
            refused(StatusCode::BAD_REQUEST, "websocket_only")
        );
        assert_eq!(
            f.run(ack).await,
            refused(StatusCode::BAD_REQUEST, "websocket_only")
        );
    }

    #[tokio::test]
    async fn pages_of_other_sites_may_not_give_commands() {
        let f = fixture();
        let request = test_support::request(Method::POST, "/api/commands", Login::None)
            .header(header::ORIGIN, "http://elsewhere.example")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"type": "chaos"}"#))
            .unwrap();
        let response = f.service.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    /// Every code of the WebSocket's errors, so that a new one must be
    /// mapped and described here.
    fn every_websocket_code() -> Vec<protocol::ErrorCode> {
        use protocol::ErrorCode as Ws;
        let all = vec![
            Ws::BadMessage,
            Ws::NotAllowed,
            Ws::UnknownLane,
            Ws::UnknownProfile,
            Ws::NoProfiles,
            Ws::Unauthorized,
            Ws::UnknownDriver,
            Ws::UnknownCar,
            Ws::UnknownTeam,
            Ws::DriverTwice,
            Ws::NoEntrants,
            Ws::DriversWithoutLane,
            Ws::NotConnected,
            Ws::NotSimulated,
            Ws::ChaosSwitchOn,
            Ws::NotReady,
            Ws::Invalid,
            Ws::MarkTooLarge,
            Ws::UpdateRunning,
            Ws::ImportRunning,
            Ws::UnknownResult,
            Ws::NothingToReplay,
        ];
        for code in &all {
            match code {
                Ws::BadMessage
                | Ws::NotAllowed
                | Ws::UnknownLane
                | Ws::UnknownProfile
                | Ws::NoProfiles
                | Ws::Unauthorized
                | Ws::UnknownDriver
                | Ws::UnknownCar
                | Ws::UnknownTeam
                | Ws::DriverTwice
                | Ws::NoEntrants
                | Ws::DriversWithoutLane
                | Ws::NotConnected
                | Ws::NotSimulated
                | Ws::ChaosSwitchOn
                | Ws::NotReady
                | Ws::Invalid
                | Ws::MarkTooLarge
                | Ws::UpdateRunning
                | Ws::ImportRunning
                | Ws::UnknownResult
                | Ws::NothingToReplay => {}
                // Never over HTTP, so not described there.
                Ws::TooLate => {}
            }
        }
        all
    }

    /// Each refusal keeps the WebSocket's code (but `bad_message` and the
    /// role), and the specification names it at its status.
    #[test]
    fn every_refusal_keeps_its_code_and_is_described() {
        let spec = crate::openapi::specification();
        let responses = &spec["paths"]["/api/commands"]["post"]["responses"];
        let mut codes = vec![ErrorCode::WebsocketOnly, ErrorCode::Forbidden];
        for ws in every_websocket_code() {
            let code = refusal(ws, None);
            let name = serde_json::to_value(ws).unwrap();
            if !matches!(ws, protocol::ErrorCode::BadMessage) {
                assert_eq!(code.name(), name.as_str().unwrap());
            }
            codes.push(code);
        }
        for code in codes {
            let status = code.status().as_u16().to_string();
            let listed = &responses[&status]["content"][PROBLEM_JSON]["schema"]["allOf"][1]["properties"]
                ["type"]["enum"];
            assert!(
                listed
                    .as_array()
                    .is_some_and(|listed| listed.contains(&json!(code.type_url()))),
                "name `{}` in the {status} answer of POST /api/commands",
                code.name()
            );
        }
    }

    #[tokio::test]
    async fn refusals_match_the_specification() {
        let f = fixture();
        let spec = crate::openapi::specification();
        let responses = &spec["paths"]["/api/commands"]["post"]["responses"];
        for command in [
            json!({"type": "pause"}),
            json!({"type": "probe_ack", "id": 1, "display": "tv"}),
            json!({"type": "select_track", "id": "nowhere"}),
        ] {
            let (status, body) = f.run(command).await;
            let schema = &responses[status.as_str()]["content"][PROBLEM_JSON]["schema"];
            crate::openapi::assert_matches(schema.clone(), &body);
        }
        let (status, body) = f.run_anonymously(json!({"type": "start"})).await;
        let schema = &responses[status.as_str()]["content"][PROBLEM_JSON]["schema"];
        crate::openapi::assert_matches(schema.clone(), &body);
    }
}
