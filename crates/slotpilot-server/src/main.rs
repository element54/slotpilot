//! Local SlotPilot service: web server, live data and race control.
//!
//! Serves the UI built into the binary, or from the folder
//! `SLOTPILOT_UI_DIR` if set (see `ui.rs`), and live race data over the
//! WebSocket at `/ws`, on `SLOTPILOT_ADDR` (default
//! `0.0.0.0:8080`, reachable from the local network). Track and race
//! profiles are JSON files in `SLOTPILOT_DATA_DIR` (default: the system's
//! configuration folder, e.g. `~/.config/slotpilot`), next to the
//! database `slotpilot.db` with the users. Announcements are spoken with
//! Piper (`SLOTPILOT_PIPER`, voices in `voices/<language>/` of the data
//! folder) or eSpeak NG (`SLOTPILOT_ESPEAK`), found in the `PATH` if not
//! set; see `speech.rs`.
//!
//! `slotpilot-server reset-password <username>` gives a user a new random
//! password without starting the service. `--controller-log <folder>`
//! writes everything said with the track controller to a new file there
//! (see `controller_log.rs`); `-v` logs more on the console, `--log-dir`
//! also to a file per day (see `logging.rs`). Once it listens, it opens a
//! browser as the browser settings say, unless `--no-browser` is given
//! (see `browser.rs`).

mod about_api;
mod api;
mod app;
mod auth;
mod backup_api;
mod browser;
mod cli;
mod command_api;
mod compression;
mod connector;
mod connector_test;
mod controller_log;
mod cors;
mod crews;
mod diag_api;
mod journal;
mod json_errors;
mod lap_timing;
mod latency;
mod logging;
mod openapi;
mod osrp_net;
mod pit_stops;
mod podium;
mod preset_api;
mod profile_api;
mod protocol;
mod qr;
mod result_api;
mod results;
mod roster;
mod roster_api;
mod run_api;
mod run_log;
mod session;
mod speech;
mod speech_api;
mod speech_prepare;
mod speech_settings_api;
mod ui;
mod voice_api;
mod voice_install;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::get;
use slotpilot_cc_sim::Simulator;
use slotpilot_store::profile::MAX_LANES;
use slotpilot_store::{Database, Photos, ProfileDir, db};
use tokio::sync::broadcast::error::RecvError;
use utoipa_axum::router::OpenApiRouter;

use crate::api::{same_origin, session_token};
use crate::app::{App, error_json, report_problems};
use crate::auth::{Auth, AuthError};
use crate::backup_api::BackupState;
use crate::browser::BrowserState;
use crate::cli::Command;
use crate::command_api::CommandState;
use crate::connector_test::{ConnectorTest, TestTiming};
use crate::controller_log::ControllerLog;
use crate::diag_api::DiagState;
use crate::preset_api::PresetState;
use crate::profile_api::ProfileState;
use crate::result_api::ResultState;
use crate::roster::Roster;
use crate::roster_api::RosterState;
use crate::run_api::RunState;
use crate::session::Session;
use crate::speech::Speech;
use crate::speech_prepare::Preparer;
use crate::speech_settings_api::SpeechSettingsState;
use crate::ui::UiSource;
use crate::voice_api::VoiceState;
use crate::voice_install::VoiceInstaller;

const DEFAULT_ADDR: &str = "0.0.0.0:8080";
/// How often a running race is sent to the browsers, for the race clock.
const LIVE_INTERVAL: Duration = Duration::from_millis(100);
/// How often the start lights on the controller are brought up to date, so
/// that they go out within milliseconds of the start.
const LIGHTS_INTERVAL: Duration = Duration::from_millis(10);

/// Where the profiles live: `SLOTPILOT_DATA_DIR`, else the system's
/// configuration folder.
fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("SLOTPILOT_DATA_DIR") {
        return dir.into();
    }
    let name = if cfg!(target_os = "linux") {
        "slotpilot"
    } else {
        "SlotPilot"
    };
    dirs::config_dir()
        .expect("no configuration folder found; set SLOTPILOT_DATA_DIR")
        .join(name)
}

fn fail(message: String) -> ! {
    tracing::error!("{message}");
    std::process::exit(1);
}

/// Opens the database in the data folder, creating both if needed.
fn open_database(data_dir: &std::path::Path) -> Database {
    if let Err(error) = std::fs::create_dir_all(data_dir) {
        fail(format!("cannot create {}: {error}", data_dir.display()));
    }
    let path = data_dir.join(db::FILE_NAME);
    Database::open(&path)
        .unwrap_or_else(|error| fail(format!("cannot open {}: {error}", path.display())))
}

fn main() {
    let cli = match cli::parse(std::env::args().skip(1)) {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!("error: {message}\n{}", cli::USAGE);
            std::process::exit(2);
        }
    };
    match cli.command {
        Command::Help => println!("{}", cli::USAGE),
        Command::ResetPassword { name } => {
            logging::init(cli.verbosity, None);
            reset_password(&name);
        }
        Command::Serve => {
            let file = cli.log_dir.as_deref().map(|folder| {
                logging::file_filter(cli.log_level.as_deref())
                    .and_then(|targets| logging::FileLog::open(folder, targets))
                    .unwrap_or_else(|message| {
                        eprintln!("error: {message}");
                        std::process::exit(1);
                    })
            });
            logging::init(cli.verbosity, file);
            if let Some(folder) = &cli.log_dir {
                // Always shown, so that it can be found later.
                println!("log files: {}", folder.display());
            }
            serve(cli.controller_log, !cli.no_browser);
        }
    }
}

/// Gives a user a new random password and prints it.
fn reset_password(name: &str) {
    let mut db = open_database(&data_dir());
    match auth::reset_password(&mut db, name) {
        Ok((user, password)) => {
            println!("New password for {}: {password}", user.name);
            println!("All sessions of this user have ended.");
        }
        Err(AuthError::UnknownUser) => {
            let names: Vec<_> = db
                .users()
                .unwrap_or_default()
                .into_iter()
                .map(|user| user.name)
                .collect();
            if names.is_empty() {
                fail(format!(
                    "no user named {name}; there are no users yet: open the UI to create the first administrator"
                ));
            }
            fail(format!("no user named {name}; users: {}", names.join(", ")));
        }
        Err(error) => fail(format!("cannot reset the password: {error:?}")),
    }
}

/// Shared state of the WebSocket route.
#[derive(Clone)]
struct Service {
    app: App,
    auth: Auth,
}

/// Starts the controller log in `folder`, if one is wanted.
fn controller_log(folder: Option<PathBuf>) -> Option<ControllerLog> {
    let folder = folder?;
    match ControllerLog::create(&folder, std::time::SystemTime::now()) {
        Ok(log) => {
            // Always shown, so that it can be found after the race.
            println!("controller log: {}", log.path().display());
            Some(log)
        }
        Err(error) => fail(format!(
            "cannot start the controller log in {}: {error}",
            folder.display()
        )),
    }
}

#[tokio::main]
async fn serve(controller_log_folder: Option<PathBuf>, open_browser: bool) {
    let controller_log = controller_log(controller_log_folder);
    let addr: SocketAddr = std::env::var("SLOTPILOT_ADDR")
        .unwrap_or_else(|_| DEFAULT_ADDR.to_owned())
        .parse()
        .expect("SLOTPILOT_ADDR is a socket address such as 0.0.0.0:8080");
    let ui = ui::choose(
        std::env::var_os("SLOTPILOT_UI_DIR").map(PathBuf::from),
        ui::has_app::<ui::BuiltUi>(),
    );
    match &ui {
        UiSource::Dir(dir) if !dir.join("index.html").is_file() => {
            tracing::warn!("no UI in {}", dir.display());
        }
        UiSource::Missing => tracing::warn!("{}", ui::MISSING_TEXT.trim_end()),
        _ => {}
    }
    tracing::info!("ui: {}", ui.describe());

    let data_dir = data_dir();
    let db = Arc::new(Mutex::new(open_database(&data_dir)));
    let auth = Auth::shared(db.clone());
    let roster = Roster::new(db.clone(), Photos::new(&data_dir));
    let speech = Speech::detect(&data_dir);
    tracing::info!("speech: {}", speech.describe());
    let profile_dir = ProfileDir::new(data_dir);
    if let Err(error) = profile_dir.create_defaults() {
        fail(format!(
            "cannot create profiles in {}: {error}",
            profile_dir.root().display()
        ));
    }
    let profiles = profile_dir.load();
    report_problems(&profiles);
    tracing::info!("profiles: {}", profile_dir.root().display());

    // The simulator offers every lane a track can have; the race ignores
    // lanes its track does not have. It is the controller until the one
    // the chosen track names is connected.
    let (sim, connection) = Simulator::new(MAX_LANES);
    let session = Session::new(
        connection.controller.clone(),
        profiles.tracks,
        profiles.races,
    )
    .unwrap_or_else(|_| {
        fail(format!(
            "no usable track and race profile in {}",
            profile_dir.root().display()
        ))
    });
    let app = App::new(session, sim.clone(), profile_dir, roster);
    // Announcements without times, prepared ahead in the background.
    let preparer = Preparer::start(
        speech.clone(),
        app.data_dir(),
        app.speech_settings().prepare,
    );

    // OSRP devices on the network, looked for once one is wanted.
    let osrp_network = connector::OsrpNetwork::default();

    // The controller the chosen track names is opened, and its blocking
    // event channel read, on a thread of its own.
    let link_app = app.clone();
    let link_network = osrp_network.clone();
    std::thread::Builder::new()
        .name("controller".into())
        .spawn(move || {
            connector::run(
                link_app.link(),
                &link_app,
                &sim,
                &connection,
                connector::hardware_opener(controller_log, link_network),
                connector::RETRY,
            );
        })
        .expect("the controller thread starts");

    let live_app = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(LIVE_INTERVAL);
        loop {
            interval.tick().await;
            if live_app.is_live() {
                live_app.tick();
            }
        }
    });

    let lights_app = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(LIGHTS_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            lights_app.switch_lights();
        }
    });

    // The routes described in the API specification, which is made from
    // them.
    let described = OpenApiRouter::new()
        .merge(about_api::router())
        .merge(api::router(auth.clone()))
        .merge(result_api::router(ResultState {
            auth: auth.clone(),
            db: db.clone(),
            run_under_way: {
                let app = app.clone();
                Arc::new(move || app.run_id())
            },
        }))
        .merge(run_api::router(RunState { app: app.clone() }))
        .merge(command_api::router(CommandState {
            auth: auth.clone(),
            app: app.clone(),
        }))
        .merge(roster_api::router(RosterState {
            auth: auth.clone(),
            app: app.clone(),
        }))
        .merge(profile_api::router(ProfileState {
            auth: auth.clone(),
            app: app.clone(),
        }))
        .merge(preset_api::router(PresetState {
            auth: auth.clone(),
            db: db.clone(),
        }))
        .merge(speech_settings_api::router(SpeechSettingsState {
            auth: auth.clone(),
            app: app.clone(),
            speech: speech.clone(),
            preparer: preparer.clone(),
        }))
        .merge(voice_api::router(VoiceState {
            auth: auth.clone(),
            app: app.clone(),
            installer: VoiceInstaller::detect(speech.clone()),
            preparer: preparer.clone(),
        }))
        .merge(speech_api::router(speech))
        .merge(qr::router())
        .merge(browser::router(BrowserState {
            auth: auth.clone(),
            db: db.clone(),
        }))
        .merge(backup_api::router(BackupState::new(
            auth.clone(),
            app.clone(),
        )))
        .merge(diag_api::router(DiagState {
            auth: auth.clone(),
            app: app.clone(),
            test: ConnectorTest::new(
                app.link().clone(),
                connector_test::hardware_test_opener(osrp_network.clone()),
                TestTiming::default(),
            )
            .on_connected({
                let app = app.clone();
                std::sync::Arc::new(move |info: &slotpilot_cc::ControllerInfo| {
                    app.remember_pins(info, None)
                })
            }),
            osrp: osrp_network.clone(),
        }));
    let http = Router::new()
        .merge(openapi::serve(described))
        .merge(ui.router::<ui::BuiltUi>());
    // The WebSocket upgrade stays out of the compression (and of CORS, which
    // does not apply to it).
    let router = Router::new()
        .route("/ws", get(websocket))
        .with_state(Service {
            app: app.clone(),
            auth,
        })
        .merge(compression::compressed(cors::public(json_errors::json(
            http,
        ))));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|error| panic!("cannot listen on {addr}: {error}"));
    // Always shown, so that whoever started it knows where to open it.
    println!(
        "slotpilot {} listening on http://{addr}",
        env!("CARGO_PKG_VERSION")
    );
    if open_browser {
        browser::open_at_start(addr, &db);
    }
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service).await.expect("server runs");
}

async fn websocket(
    upgrade: WebSocketUpgrade,
    headers: HeaderMap,
    State(service): State<Service>,
) -> Response {
    // Every browser gets the snapshots. Changes need the login that came
    // with the upgrade, and only from pages of this service.
    let token = same_origin(&headers)
        .then(|| session_token(&headers))
        .flatten();
    upgrade.on_upgrade(move |socket| client(socket, service, token))
}

/// Serves one browser: sends every snapshot and handles its messages.
/// `token` is the browser's session, checked again for every message.
async fn client(mut socket: WebSocket, service: Service, token: Option<String>) {
    let Service { app, auth } = service;
    tracing::debug!("a browser connected");
    serve_client(&mut socket, &app, &auth, token.as_deref()).await;
    tracing::debug!("a browser disconnected");
}

async fn serve_client(socket: &mut WebSocket, app: &App, auth: &Auth, token: Option<&str>) {
    let mut updates = app.subscribe();
    if socket
        .send(Message::Text(app.snapshot_json().into()))
        .await
        .is_err()
    {
        return;
    }
    loop {
        tokio::select! {
            update = updates.recv() => match update {
                Ok(json) => {
                    if socket.send(Message::Text(json.into())).await.is_err() {
                        break;
                    }
                }
                // Missed snapshots don't matter: the next one is complete.
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    let role = match auth.user(token) {
                        Ok(user) => user.map(|user| user.role),
                        Err(error) => {
                            tracing::error!("cannot check the login: {error:?}");
                            None
                        }
                    };
                    if let Err(code) = app.handle(&text, role)
                        && socket.send(Message::Text(error_json(code).into())).await.is_err()
                    {
                        break;
                    }
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
        }
    }
}
