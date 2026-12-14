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
//!
//! Ctrl-C, `SIGTERM` and the service page stop it gracefully; the service
//! page also restarts it (see `shutdown.rs`). A program that starts the
//! service can control it through its standard input (see `control.rs`).

mod about_api;
mod api;
mod app;
mod auth;
mod backup_api;
mod browser;
mod bytes;
mod cli;
mod clock_sync;
mod command_api;
mod command_log;
mod command_log_api;
mod compression;
mod connector;
mod connector_test;
mod control;
mod controller_api;
mod controller_log;
mod cors;
mod crews;
mod devices;
mod diag_api;
mod firmware;
mod journal;
mod json_errors;
mod lap_timing;
mod latency;
mod logging;
mod openapi;
mod osrp_ble;
mod osrp_devices;
mod osrp_net;
mod pit_stops;
mod podium;
mod preset_api;
mod profile_api;
mod pronunciation;
mod protocol;
mod qr;
mod result_api;
mod results;
mod roster;
mod roster_api;
mod run_api;
mod run_log;
mod service_api;
mod session;
mod shutdown;
mod speech;
mod speech_api;
mod speech_prepare;
mod speech_settings_api;
#[cfg(test)]
mod test_support;
mod token_api;
mod ui;
mod voice_api;
mod voice_install;

use std::future::IntoFuture;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use slotpilot_control::{Event, FailureReason, place};
use slotpilot_core::LockExt;
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::get;
use slotpilot_cc_sim::{SIMULATOR_LANES, Simulator};
use slotpilot_store::{Database, Photos, ProfileDir, db};
use utoipa_axum::router::OpenApiRouter;

use crate::api::websocket_credential;
use crate::app::{App, Sender, error_json, report_problems};
use crate::auth::{Auth, AuthError};
use crate::backup_api::BackupState;
use crate::browser::BrowserState;
use crate::cli::Command;
use crate::command_api::CommandState;
use crate::command_log_api::CommandLogState;
use crate::connector_test::{ConnectorTest, TestTiming};
use crate::control::say;
use crate::controller_log::ControllerLog;
use crate::devices::DeviceGroup;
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

/// How often a running race is sent to the browsers, for the race clock.
const LIVE_INTERVAL: Duration = Duration::from_millis(100);
/// How often the start lights on the controller are brought up to date, so
/// that they go out within milliseconds of the start.
const LIGHTS_INTERVAL: Duration = Duration::from_millis(10);
/// How often the devices' clocks are matched with their newest clock
/// samples, also in setup, so they are matched before the start.
const SYNC_INTERVAL: Duration = Duration::from_millis(250);

/// How often expired entries of the log of commands are removed.
const EXPIRE_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// How long a shutdown waits for the answers under way and for the
/// controller to close.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(5);

/// Where the profiles live: `SLOTPILOT_DATA_DIR`, else the system's
/// configuration folder.
fn data_dir() -> PathBuf {
    place::data_dir()
        .unwrap_or_else(|| fail("no configuration folder found; set SLOTPILOT_DATA_DIR".to_owned()))
}

/// Switches off the machine's own pins when dropped, so also when the
/// service panics: they keep their levels past the process.
struct SafePins;

impl Drop for SafePins {
    fn drop(&mut self) {
        slotpilot_cc_rpigpio::make_safe();
    }
}

fn fail(message: String) -> ! {
    fail_because(FailureReason::Other, message)
}

/// Ends the service with an error, telling a program that started it why.
fn fail_because(reason: FailureReason, message: String) -> ! {
    tracing::error!("{message}");
    control::report_failure(reason, &message);
    slotpilot_cc_rpigpio::make_safe();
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
            let shutdown = shutdown::Shutdown::default();
            if cli.control {
                control::start(&shutdown);
            }
            let file = cli.log_dir.as_deref().map(|folder| {
                logging::file_filter(cli.log_level.as_deref())
                    .and_then(|targets| logging::FileLog::open(folder, targets))
                    .unwrap_or_else(|message| {
                        eprintln!("error: {message}");
                        control::report_failure(FailureReason::Other, &message);
                        std::process::exit(1);
                    })
            });
            let logs = logging::init(cli.verbosity, file);
            if let Some(folder) = &cli.log_dir {
                // Always shown, so that it can be found later.
                say(format_args!("log files: {}", folder.display()));
            }
            let _safe = SafePins;
            let action = serve(
                shutdown,
                cli.controller_log,
                !cli.no_browser,
                logs,
                cli.log_dir,
            );
            end(action);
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
            say(format_args!("controller log: {}", log.path().display()));
            Some(log)
        }
        Err(error) => fail(format!(
            "cannot start the controller log in {}: {error}",
            folder.display()
        )),
    }
}

/// Ends the process after the service shut down for `action`: a restart
/// is left to a supervisor, else the service starts itself again.
fn end(action: shutdown::Action) -> ! {
    let supervised = shutdown::supervised(std::env::var(shutdown::SUPERVISED_VAR).ok().as_deref());
    let exit = shutdown::plan(action, supervised, cfg!(unix));
    match exit {
        shutdown::Exit::Code(shutdown::EXIT_RESTART) => say(format_args!(
            "restarting: exit code {} for the supervisor",
            shutdown::EXIT_RESTART
        )),
        shutdown::Exit::Code(_) => say("stopped"),
        shutdown::Exit::Exec | shutdown::Exit::Spawn => say("restarting…"),
    }
    let error = shutdown::perform(exit, std::env::args_os().skip(1).collect());
    fail(format!("cannot restart: {error}"));
}

/// Runs the service until it is asked to stop or restart, then shuts it
/// down gracefully and says which was asked for.
#[tokio::main]
async fn serve(
    shutdown: shutdown::Shutdown,
    controller_log_folder: Option<PathBuf>,
    open_browser: bool,
    logs: logging::LogBuffer,
    log_dir: Option<PathBuf>,
) -> shutdown::Action {
    let started_at = std::time::SystemTime::now();
    let started_instant = std::time::Instant::now();
    shutdown.on_signals();
    let controller_log = controller_log(controller_log_folder);
    let addr = place::listen_addr(std::env::var(place::ADDR_VAR).ok().as_deref())
        .unwrap_or_else(|error| fail(error));
    // Bound early: a copy that restarts this one waits here until the old
    // listener is closed.
    let listener = shutdown::bind_retrying(addr, shutdown::BIND_RETRY)
        .await
        .unwrap_or_else(|error| {
            let reason = match error.kind() {
                std::io::ErrorKind::AddrInUse => FailureReason::AddressInUse,
                _ => FailureReason::Other,
            };
            fail_because(reason, format!("cannot listen on {addr}: {error}"))
        });
    let addr = listener.local_addr().unwrap_or(addr);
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

    // The simulator offers its lanes (a track it runs has no more); the
    // race ignores lanes its track does not have. It is the controller
    // until the one the chosen track names is connected.
    let (sim, connection) = Simulator::new(SIMULATOR_LANES);
    let session = Session::new(
        DeviceGroup::single(devices::stand_in(), connection.controller.clone()),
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
    speech.pronounce_by({
        let app = app.clone();
        move || app.speech_settings().pronunciations
    });
    // Announcements without times, prepared ahead in the background.
    let preparer = Preparer::start(
        speech.clone(),
        app.data_dir(),
        app.speech_settings().prepare,
    );

    // OSRP devices on the network, looked for once one is wanted.
    let osrp_network = connector::OsrpNetwork::default();
    // OSRP devices over Bluetooth LE: the radio is opened once one is
    // wanted, and scans for them never run while a run is under way.
    let osrp_bluetooth = connector::OsrpBluetooth::default();
    osrp_bluetooth.set_scan_allowed({
        let app = app.clone();
        std::sync::Arc::new(move || app.in_setup())
    });

    // Each device the chosen track names is opened, and its blocking event
    // channel read, on a thread of its own.
    let simulator = Arc::new(connector::SimulatorConnection::from(connection));
    let link_app = app.clone();
    let link_network = osrp_network.clone();
    let link_bluetooth = osrp_bluetooth.clone();
    // The threads, to wait for at the shutdown.
    let controller_threads: Arc<Mutex<Vec<std::thread::JoinHandle<()>>>> = Arc::default();
    let threads = controller_threads.clone();
    app.links().spawn_with(move |id, link| {
        let (app, sim, simulator, link) = (
            link_app.clone(),
            sim.clone(),
            simulator.clone(),
            link.clone(),
        );
        let log = controller_log
            .as_ref()
            .map(|log| log.for_device(link.name()));
        let open = connector::hardware_opener(log, link_network.clone(), link_bluetooth.clone());
        let spawned = std::thread::Builder::new()
            .name(format!("controller-{id}"))
            .spawn(move || connector::run(&link, &app, &sim, &simulator, open, connector::RETRY));
        match spawned {
            Ok(thread) => threads.lock_or_recover().push(thread),
            Err(error) => tracing::error!("cannot start the thread of device {id}: {error}"),
        }
    });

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

    let sync_app = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(SYNC_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            sync_app.sync_clocks();
        }
    });

    let log_app = app.clone();
    tokio::spawn(async move {
        // The first time at once, at the start of the service.
        let mut interval = tokio::time::interval(EXPIRE_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let app = log_app.clone();
            let _ = tokio::task::spawn_blocking(move || app.expire_command_log()).await;
        }
    });

    // The routes described in the API specification, which is made from
    // them.
    let described = OpenApiRouter::new()
        .merge(about_api::router())
        .merge(api::router(auth.clone()))
        .merge(token_api::router(auth.clone()))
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
        .merge(command_log_api::router(CommandLogState {
            auth: auth.clone(),
            db: db.clone(),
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
        .merge(cors::router(auth.clone()))
        .merge(browser::router(BrowserState {
            auth: auth.clone(),
            db: db.clone(),
        }))
        .merge(backup_api::router(BackupState::new(
            auth.clone(),
            app.clone(),
        )))
        .merge(controller_api::router(
            controller_api::ControllerState::new(
                auth.clone(),
                app.clone(),
                db.clone(),
                std::sync::Arc::new(osrp_devices::HardwareReach {
                    network: osrp_network.clone(),
                    bluetooth: osrp_bluetooth.clone(),
                }),
            ),
        ))
        .merge(diag_api::router(DiagState {
            auth: auth.clone(),
            app: app.clone(),
            test: ConnectorTest::new(
                app.links().clone(),
                connector_test::hardware_test_opener(osrp_network.clone(), osrp_bluetooth.clone()),
                TestTiming::default(),
            )
            .on_connected({
                let app = app.clone();
                std::sync::Arc::new(move |info: &slotpilot_cc::ControllerInfo| {
                    app.remember_pins(info, None)
                })
            }),
            osrp: osrp_network.clone(),
            bluetooth: osrp_bluetooth,
        }))
        .merge(service_api::router(service_api::ServiceState {
            auth: auth.clone(),
            started: Arc::new(service_api::Started {
                at: started_at,
                instant: started_instant,
                address: addr.to_string(),
                data_dir: app.data_dir().to_owned(),
                log_dir,
            }),
            logs,
            shutdown: shutdown.clone(),
            busy: {
                let app = app.clone();
                Arc::new(move || !app.in_setup())
            },
            memory: Arc::new(service_api::resident_memory),
        }));
    let http = Router::new()
        .merge(openapi::serve(described))
        .merge(ui.router::<ui::BuiltUi>());
    let cors_auth = auth.clone();
    // The WebSocket upgrade stays out of the compression (and of CORS, which
    // does not apply to it).
    let router = Router::new()
        .route("/ws", get(websocket))
        .with_state(Service {
            app: app.clone(),
            auth,
        })
        .merge(compression::compressed(cors::cross_origins(
            json_errors::json(http),
            cors_auth,
        )));
    // Always shown, so that whoever started it knows where to open it.
    say(format_args!(
        "slotpilot {} listening on http://{addr}",
        env!("CARGO_PKG_VERSION")
    ));
    control::report(&Event::Listening {
        address: addr,
        version: env!("CARGO_PKG_VERSION").to_owned(),
    });
    let busy_app = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(control::BUSY_INTERVAL);
        let mut told = None;
        loop {
            interval.tick().await;
            let busy = !busy_app.in_setup();
            if told.replace(busy) != Some(busy) {
                control::report(&Event::Busy { busy });
            }
        }
    });
    if open_browser {
        browser::open_at_start(addr, &db);
    }
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    let server = axum::serve(listener, service).with_graceful_shutdown({
        let shutdown = shutdown.clone();
        async move {
            shutdown.requested().await;
            control::report(&Event::Stopping);
        }
    });
    // Boxed, so that it (and the listener in it) can be dropped early.
    let mut server = Box::pin(server.into_future());
    tokio::select! {
        result = &mut server => {
            if let Err(error) = result {
                fail(format!("the server failed: {error}"));
            }
        }
        _ = shutdown.requested() => {
            // Answers under way go out; connections that stay open (the
            // WebSockets) are not waited for long.
            if tokio::time::timeout(SHUTDOWN_WAIT, &mut server).await.is_err() {
                tracing::debug!("connections still open at the shutdown");
            }
        }
    }
    // The listener closes here, so the port is free for the next copy.
    drop(server);
    let action = shutdown.asked().unwrap_or(shutdown::Action::Stop);
    tracing::info!("shutting down: {action:?}");
    // Each device is closed (an OSRP device gets `BYE`) by the thread
    // that keeps its connection, once its link is stopped.
    app.links().stop();
    let finished = || {
        controller_threads
            .lock_or_recover()
            .iter()
            .all(std::thread::JoinHandle::is_finished)
    };
    let until = std::time::Instant::now() + SHUTDOWN_WAIT;
    while !finished() && std::time::Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    if finished() {
        for thread in controller_threads.lock_or_recover().drain(..) {
            let _ = thread.join();
        }
    } else {
        tracing::warn!("a controller connection did not close in time");
    }
    action
}

async fn websocket(
    upgrade: WebSocketUpgrade,
    headers: HeaderMap,
    State(service): State<Service>,
) -> Response {
    // Every browser gets the snapshots. Changes need the login that came
    // with the upgrade: an API token from any program, the login cookie
    // only from pages of this service.
    let token = websocket_credential(&headers);
    upgrade.on_upgrade(move |socket| client(socket, service, token))
}

/// Serves one browser: sends it the status, every snapshot and the other
/// messages for all browsers, and handles its messages.
/// `token` is the browser's session or the program's API token, checked
/// again for every message (so a revoked token counts no more).
async fn client(mut socket: WebSocket, service: Service, token: Option<String>) {
    let Service { app, auth } = service;
    tracing::debug!("a browser connected");
    serve_client(&mut socket, &app, &auth, token.as_deref()).await;
    tracing::debug!("a browser disconnected");
}

async fn serve_client(socket: &mut WebSocket, app: &App, auth: &Auth, token: Option<&str>) {
    let mut feed = app.feed();
    loop {
        tokio::select! {
            update = feed.next() => match update {
                Some(json) => {
                    if socket.send(Message::Text(json.into())).await.is_err() {
                        break;
                    }
                }
                None => break,
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    let caller = match auth.caller(token) {
                        Ok(caller) => caller,
                        Err(error) => {
                            tracing::error!("cannot check the login: {error:?}");
                            None
                        }
                    };
                    if let Err(code) = app.handle(&text, Sender::of(caller.as_ref()))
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use futures_util::{SinkExt, StreamExt};
    use serde_json::Value;
    use slotpilot_store::Role;
    use tokio_tungstenite::tungstenite::Message as WsMessage;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;

    use super::*;
    use crate::app::tests::{app_on, snapshot};

    type Client = tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >;

    /// The WebSocket of a service on a free port, with the administrator
    /// Anna's login and an API token of race control.
    struct Fixture {
        app: App,
        auth: Auth,
        addr: SocketAddr,
        admin: String,
        bot: String,
        _folder: tempfile::TempDir,
    }

    async fn fixture() -> Fixture {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        let auth = Auth::shared(db);
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        let bot = auth
            .create_token(Some(&admin), "Bot", Role::RaceControl, None)
            .unwrap()
            .secret;
        let router = Router::new()
            .route("/ws", get(websocket))
            .with_state(Service {
                app: app.clone(),
                auth: auth.clone(),
            });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await });
        Fixture {
            app,
            auth,
            addr,
            admin,
            bot,
            _folder: folder,
        }
    }

    impl Fixture {
        /// Opens the WebSocket with the given headers on the upgrade.
        async fn connect(&self, headers: &[(&'static str, String)]) -> Client {
            let mut request = format!("ws://{}/ws", self.addr)
                .into_client_request()
                .unwrap();
            for (name, value) in headers {
                request.headers_mut().insert(*name, value.parse().unwrap());
            }
            let (client, _) = tokio_tungstenite::connect_async(request).await.unwrap();
            client
        }

        fn state(&self) -> Value {
            snapshot(&self.app)["state"].clone()
        }
    }

    /// Sends `command` and waits until a snapshot shows the race in
    /// `state` (`None`), or returns the code of the error the service
    /// answered.
    async fn command(client: &mut Client, command: &str, state: &str) -> Option<String> {
        client
            .send(WsMessage::Text(command.to_owned().into()))
            .await
            .unwrap();
        // The service answers an error to the sender only; a command it
        // took shows in a snapshot.
        let wait = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(Ok(message)) = client.next().await {
                let WsMessage::Text(text) = message else {
                    continue;
                };
                let message: Value = serde_json::from_str(&text).unwrap();
                match message["type"].as_str() {
                    Some("error") => return Some(message["code"].as_str().unwrap().to_owned()),
                    Some("snapshot") if message["state"] == state => return None,
                    _ => {}
                }
            }
            panic!("the WebSocket closed");
        });
        wait.await.expect("an answer within 5 s")
    }

    fn bearer(token: &str) -> (&'static str, String) {
        ("authorization", format!("Bearer {token}"))
    }

    const FOREIGN: (&str, &str) = ("origin", "http://overlay.example");

    #[tokio::test]
    async fn a_program_sends_commands_with_an_api_token_from_anywhere() {
        let f = fixture().await;
        let mut client = f
            .connect(&[bearer(&f.bot), (FOREIGN.0, FOREIGN.1.to_owned())])
            .await;
        assert_eq!(
            command(&mut client, r#"{"type": "start"}"#, "running").await,
            None
        );
        assert_eq!(f.state(), "running");

        // Revoked, the token counts no more from the next command on.
        let id = f.auth.tokens(Some(&f.admin)).unwrap()[0].id;
        f.auth.revoke_token(Some(&f.admin), id).unwrap();
        assert_eq!(
            command(&mut client, r#"{"type": "pause"}"#, "paused")
                .await
                .as_deref(),
            Some("unauthorized")
        );
        assert_eq!(f.state(), "running");
    }

    #[tokio::test]
    async fn the_cookie_counts_only_from_pages_of_the_service() {
        let f = fixture().await;
        let cookie = ("cookie", format!("{}={}", api::SESSION_COOKIE, f.admin));
        let mut foreign = f
            .connect(&[cookie.clone(), (FOREIGN.0, FOREIGN.1.to_owned())])
            .await;
        assert_eq!(
            command(&mut foreign, r#"{"type": "start"}"#, "running")
                .await
                .as_deref(),
            Some("unauthorized")
        );
        let own = ("origin", format!("http://{}", f.addr));
        let mut client = f.connect(&[cookie, own]).await;
        assert_eq!(
            command(&mut client, r#"{"type": "start"}"#, "running").await,
            None
        );
    }
}
