//! Local SlotPilot service: web server, live data and race control.
//!
//! Serves the UI built into the binary, or from the folder
//! `SLOTPILOT_UI_DIR` if set (see `ui.rs`), the user handbook under
//! `/docs`, built in or from `SLOTPILOT_DOCS_DIR` (see `docs.rs`), and
//! live race data over the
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
//! Ctrl-C, `SIGTERM`, `SIGHUP` and the service page stop it gracefully;
//! the service page also restarts it (see `shutdown.rs`). A program that
//! starts the service can control it through its standard input (see
//! `control.rs`).

mod about_api;
mod activity_api;
mod api;
mod app;
mod assets;
mod auth;
mod auto_backup;
mod backup_api;
mod browser;
mod bytes;
mod carrera_cu;
mod certificate_api;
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
mod data_import_api;
mod describe;
mod devices;
mod diag_api;
mod diagnostics_package;
mod display_address;
mod docs;
mod evening;
mod evening_api;
mod extension_api;
mod firmware;
mod fun_facts;
mod https;
mod journal;
mod json_errors;
mod keep_awake;
mod lap_log_api;
mod lap_timing;
mod latency;
mod layout_api;
#[cfg(test)]
mod limits;
mod live;
mod logging;
mod logs;
mod openapi;
mod osrp_ble;
mod osrp_devices;
mod osrp_net;
mod pit_stops;
mod plugin_api;
mod plugin_log;
mod podium;
mod port_devices;
mod preset_api;
mod preview_api;
mod print_api;
mod profile_api;
mod pronunciation;
mod protocol;
mod qr;
mod qualifiers;
mod reaction_times;
mod replay;
mod result_api;
mod results;
mod roster;
mod roster_api;
mod run_api;
mod run_log;
mod sample;
mod series_api;
mod series_package_api;
mod service_api;
mod session;
mod shutdown;
mod signup_api;
mod slideshow_api;
mod speech;
mod speech_api;
mod speech_engine;
mod speech_health;
mod speech_late;
mod speech_prepare;
mod speech_programs;
mod speech_queue;
mod speech_settings_api;
mod speech_table;
mod speech_voices;
mod statistics_api;
mod temporary_files;
#[cfg(test)]
mod test_support;
mod theme_api;
mod token_api;
mod ui;
mod update_check;
mod uploads;
mod views_api;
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
use slotpilot_cc_sim::{SIMULATOR_LANES, Simulator};
use slotpilot_store::series_package::finish_pending_files;
use slotpilot_store::{Database, Melodies, Photos, ProfileDir, db};
use utoipa_axum::router::OpenApiRouter;

use crate::activity_api::ActivityState;
use crate::app::{App, report_problems};
use crate::auth::{Auth, AuthError};
use crate::backup_api::BackupState;
use crate::browser::BrowserState;
use crate::certificate_api::CertificateState;
use crate::cli::Command;
use crate::command_api::CommandState;
use crate::command_log_api::CommandLogState;
use crate::connector_test::{ConnectorTest, TestTiming};
use crate::control::say;
use crate::data_import_api::{DataImportState, ImportUploads};
use crate::devices::DeviceGroup;
use crate::diag_api::DiagState;
use crate::display_address::DisplayAddressState;
use crate::evening_api::EveningState;
use crate::extension_api::ExtensionState;
use crate::fun_facts::FunFactsState;
use crate::lap_log_api::LapLogState;
use crate::layout_api::LayoutState;
use crate::logs::Logs;
use crate::plugin_api::PluginState;
use crate::preset_api::PresetState;
use crate::print_api::PrintState;
use crate::profile_api::ProfileState;
use crate::result_api::{GhostCache, ResultState};
use crate::roster::Roster;
use crate::roster_api::RosterState;
use crate::run_api::RunState;
use crate::series_api::SeriesState;
use crate::series_package_api::{PackageUploads, SeriesPackageState};
use crate::session::Session;
use crate::slideshow_api::SlideshowState;
use crate::speech::Speech;
use crate::speech_prepare::Preparer;
use crate::speech_settings_api::SpeechSettingsState;
use crate::speech_table::SpeechTable;
use crate::statistics_api::StatisticsState;
use crate::theme_api::ThemeState;
use crate::views_api::ViewsState;
use crate::voice_api::VoiceState;
use crate::voice_install::VoiceInstaller;

/// How often the network is looked at for a change of the address
/// displays reach the service at, which the tray is told.
const DISPLAY_ADDRESS_INTERVAL: Duration = Duration::from_secs(10);
/// How often a running race is sent to the browsers, for the race clock.
const LIVE_INTERVAL: Duration = Duration::from_millis(100);
/// How often the start lights on the controller are brought up to date, so
/// that they go out within milliseconds of the start.
const LIGHTS_INTERVAL: Duration = Duration::from_millis(10);
/// How often the devices' clocks are matched with their newest clock
/// samples, also in setup, so they are matched before the start.
const SYNC_INTERVAL: Duration = Duration::from_millis(250);

/// How often laps of the run under way are written to the lap log: a crash
/// costs at most these there, and none once the run goes on.
const LAP_LOG_INTERVAL: Duration = Duration::from_secs(2);
/// How often uploaded files no longer used are looked for.
const UPLOADS_INTERVAL: Duration = Duration::from_secs(300);

/// How often to look whether the sign-up closed by itself.
const SIGNUP_INTERVAL: Duration = Duration::from_secs(15);

/// How often the folder of the Piper voices is looked through for voices put
/// there or removed by hand.
const VOICES_INTERVAL: Duration = Duration::from_secs(30);

/// How often expired entries of the log of commands are removed.
const EXPIRE_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// How long a shutdown waits for the answers under way and for the
/// controller to close.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(5);
/// How long a shutdown waits for a speech program it stops, which takes
/// some milliseconds.
const SPEECH_STOP_WAIT: Duration = Duration::from_secs(1);

/// How long a stop or restart waits, once the server and the controllers
/// are done, for jobs still running on threads for blocking work (a backup
/// to a slow USB stick, say); what still runs then ends with the process.
/// With both waits above it stays within what the tray waits.
const BLOCKING_WAIT: Duration = Duration::from_secs(3);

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

/// Completes a restore that a crash cut off, and removes what restores and
/// backups cut off left behind; before anything opens the data folder.
fn recover_restore(data_dir: &std::path::Path) {
    match slotpilot_store::recover_restore(data_dir) {
        Ok(recovered) => {
            if recovered.completed {
                tracing::warn!("completed the restore of a backup that was cut off");
            }
            if !recovered.removed.is_empty() {
                tracing::info!(
                    "removed what backups and restores left behind: {}",
                    recovered.removed.join(", ")
                );
            }
        }
        Err(error) => fail(format!(
            "cannot complete the restore of a backup that was cut off in {}: {error}",
            data_dir.display()
        )),
    }
}

/// Opens the database in the data folder, creating both if needed. A
/// database of an older version is backed up first, unless
/// `skip_update_backup`; the service ends if that fails.
fn open_database(data_dir: &std::path::Path, skip_update_backup: bool) -> Database {
    if let Err(error) = std::fs::create_dir_all(data_dir) {
        fail(format!("cannot create {}: {error}", data_dir.display()));
    }
    if let Err(message) =
        auto_backup::before_update(data_dir, skip_update_backup, std::time::SystemTime::now())
    {
        fail(message);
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
            reset_password(&name, cli.skip_update_backup);
        }
        Command::Serve => {
            let shutdown = shutdown::Shutdown::default();
            if cli.control {
                control::tell_events();
            }
            let targets = logging::file_filter(cli.log_level.as_deref())
                .unwrap_or_else(|message| cannot_log(&message));
            let logs = Logs::new(
                logging::FileLog::new(targets),
                logs::Folders {
                    files: cli.log_dir,
                    controller: cli.controller_log,
                    switched: std::env::var_os(slotpilot_control::LOG_DIR_VAR)
                        .filter(|_| cli.control)
                        .map(PathBuf::from),
                },
            );
            let failed = logs.start();
            // A program that can switch the logs is told, and the service
            // runs without them.
            if !cli.control
                && let Some((_, message)) = failed.first()
            {
                cannot_log(message);
            }
            let console = logging::init(cli.verbosity, Some(&logs.files));
            for (_, message) in &failed {
                tracing::error!("{message}");
            }
            // Always shown, so that they can be found later.
            if let Some(folder) = logs.files.folder() {
                say(format_args!("log files: {}", folder.display()));
            }
            if let Some(path) = logs.controller.path() {
                say(format_args!("controller log: {}", path.display()));
            }
            if cli.control {
                control::start(&shutdown, &logs, failed);
            }
            let _safe = SafePins;
            let action = serve(
                shutdown,
                !cli.no_browser,
                cli.skip_update_backup,
                console,
                logs,
            );
            end(action);
        }
    }
}

/// Gives a user a new random password and prints it.
fn reset_password(name: &str, skip_update_backup: bool) {
    let mut db = open_database(&data_dir(), skip_update_backup);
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

/// Ends before the service runs, as a log asked for cannot be written.
fn cannot_log(message: &str) -> ! {
    eprintln!("error: {message}");
    control::report_failure(FailureReason::Other, message);
    std::process::exit(1);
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
/// down gracefully and says which was asked for. Jobs on threads for
/// blocking work are waited for at most [`BLOCKING_WAIT`].
fn serve(
    shutdown: shutdown::Shutdown,
    open_browser: bool,
    skip_update_backup: bool,
    console: logging::LogBuffer,
    logs: Logs,
) -> shutdown::Action {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|error| fail(format!("cannot start the runtime: {error}")));
    let action = runtime.block_on(run(
        shutdown,
        open_browser,
        skip_update_backup,
        console,
        logs,
    ));
    let since = std::time::Instant::now();
    runtime.shutdown_timeout(BLOCKING_WAIT);
    if since.elapsed() >= BLOCKING_WAIT {
        tracing::warn!(
            "a job (a backup, say) still ran {} s after the shutdown: it ends unfinished",
            BLOCKING_WAIT.as_secs()
        );
    }
    action
}

/// The service on the runtime of [`serve`].
async fn run(
    shutdown: shutdown::Shutdown,
    open_browser: bool,
    skip_update_backup: bool,
    console: logging::LogBuffer,
    logs: Logs,
) -> shutdown::Action {
    let started_at = std::time::SystemTime::now();
    let started_instant = std::time::Instant::now();
    shutdown.on_signals();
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
    let ui = assets::choose(
        std::env::var_os("SLOTPILOT_UI_DIR").map(PathBuf::from),
        assets::has_index::<ui::BuiltUi>(),
    );
    match &ui {
        assets::Source::Dir(dir) if !dir.join("index.html").is_file() => {
            tracing::warn!("no UI in {}", dir.display());
        }
        assets::Source::Missing => tracing::warn!("{}", ui::MISSING_TEXT.trim_end()),
        _ => {}
    }
    tracing::info!("ui: {}", ui.describe(ui::BUILD));
    let docs = assets::choose(
        std::env::var_os("SLOTPILOT_DOCS_DIR").map(PathBuf::from),
        assets::has_index::<docs::BuiltDocs>(),
    );
    match &docs {
        assets::Source::Dir(dir) if !dir.join("index.html").is_file() => {
            tracing::warn!("no handbook in {}", dir.display());
        }
        assets::Source::Missing => tracing::warn!("{}", docs::MISSING_TEXT.trim_end()),
        _ => {}
    }
    tracing::info!("handbook: {}", docs.describe(docs::BUILD));

    let data_dir = data_dir();
    recover_restore(&data_dir);
    let db = Arc::new(Mutex::new(open_database(&data_dir, skip_update_backup)));
    let auth = Auth::shared(db.clone());
    let roster = Roster::new(db.clone(), Photos::new(&data_dir), Melodies::new(&data_dir));
    let speech = Speech::detect(&data_dir);
    tracing::info!("speech: {}", speech.describe());
    let profile_dir = ProfileDir::new(data_dir);
    let removed = profile_dir.remove_left_behind();
    if !removed.is_empty() {
        tracing::info!(
            "removed what making the default profiles left behind: {}",
            removed.join(", ")
        );
    }
    // Before anything reads them.
    match finish_pending_files(&roster.db(), &profile_dir) {
        Ok(0) => {}
        Ok(count) => tracing::info!("put {count} files of a package taken over in their place"),
        Err(error) => tracing::error!("cannot put the files of a package in place: {error}"),
    }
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
    let left = app.extensions().remove_left_behind();
    if !left.restored.is_empty() || !left.removed.is_empty() {
        tracing::info!(
            "extensions: put back {:?}, removed what was left behind: {:?}",
            left.restored,
            left.removed
        );
    }
    // Last, once all that was cut off is completed, and before anything
    // here writes.
    temporary_files::clear(app.data_dir());
    speech.pronounce_by({
        let app = app.clone();
        move || app.speech_settings().pronunciations
    });
    let speech_table = SpeechTable::new(speech.clone(), {
        let app = app.clone();
        move || app.speech_settings()
    });
    // Which entries have a voice, for the status. A voice installed or
    // deleted shows at once, one put into the folder by hand within a while.
    app.follow_voices({
        let speech = speech.clone();
        move || speech.voices()
    });
    speech.on_voices_changed({
        let app = app.clone();
        move || app.refresh_voices()
    });
    // Announcements without times, prepared ahead in the background.
    let preparer = Preparer::start(speech_table.clone(), app.data_dir());

    // OSRP devices on the network, looked for once one is wanted.
    let osrp_network = connector::OsrpNetwork::default();
    // OSRP devices over Bluetooth LE: the radio is opened once one is
    // wanted, and scans for them never run while a run is under way.
    let osrp_bluetooth = connector::OsrpBluetooth::default();
    osrp_bluetooth.set_scan_allowed({
        let app = app.clone();
        std::sync::Arc::new(move || app.in_setup())
    });

    // Control Units over Bluetooth LE, likewise.
    let cu_bluetooth = connector::CuBluetooth::default();
    cu_bluetooth.set_scan_allowed({
        let app = app.clone();
        std::sync::Arc::new(move || app.in_setup())
    });

    // Each device the chosen track names is opened, and its blocking event
    // channel read, on a thread of its own.
    let simulator = Arc::new(connector::SimulatorConnection::from(connection));
    let link_app = app.clone();
    let link_network = osrp_network.clone();
    let link_bluetooth = osrp_bluetooth.clone();
    let link_cu_bluetooth = cu_bluetooth.clone();
    // The threads, to wait for at the shutdown.
    let controller_threads: Arc<Mutex<Vec<std::thread::JoinHandle<()>>>> = Arc::default();
    let threads = controller_threads.clone();
    let controller_log = logs.controller.clone();
    app.links().spawn_with(move |id, link| {
        let (app, sim, simulator, link) = (
            link_app.clone(),
            sim.clone(),
            simulator.clone(),
            link.clone(),
        );
        let log = controller_log.for_device(link.name());
        let open = connector::hardware_opener(
            log,
            link_network.clone(),
            link_bluetooth.clone(),
            link_cu_bluetooth.clone(),
        );
        let spawned = std::thread::Builder::new()
            .name(format!("controller-{id}"))
            .spawn(move || connector::run(&link, &app, &sim, &simulator, open, connector::RETRY));
        match spawned {
            Ok(thread) => threads.lock_or_recover().push(thread),
            Err(error) => tracing::error!("cannot start the thread of device {id}: {error}"),
        }
    });

    // The clocks below lock the session and write the database, so each
    // step runs on a thread for blocking work: a long wait for the
    // database (a backup, statistics) then holds up no WebSocket or answer.
    let live_app = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(LIVE_INTERVAL);
        // A tick held up (the session or database locked) is not made up
        // for by a burst of snapshots afterwards.
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let app = live_app.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if app.is_live() {
                    app.tick();
                }
                app.tick_replay();
            })
            .await;
        }
    });

    let lights_app = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(LIGHTS_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let app = lights_app.clone();
            let _ = tokio::task::spawn_blocking(move || app.switch_lights()).await;
        }
    });

    let sync_app = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(SYNC_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let app = sync_app.clone();
            let _ = tokio::task::spawn_blocking(move || app.sync_clocks()).await;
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

    let laps_app = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(LAP_LOG_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let app = laps_app.clone();
            let _ = tokio::task::spawn_blocking(move || app.tend_lap_log()).await;
        }
    });

    let signup_app = app.clone();
    tokio::spawn(async move {
        // The desk closes by itself; the status follows within this time.
        let mut interval = tokio::time::interval(SIGNUP_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let app = signup_app.clone();
            let _ = tokio::task::spawn_blocking(move || app.refresh_signups()).await;
        }
    });

    let voices_app = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(VOICES_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let app = voices_app.clone();
            let _ = tokio::task::spawn_blocking(move || app.refresh_voices()).await;
        }
    });

    let backup_app = app.clone();
    tokio::spawn(async move {
        // The first time at once, so a backup missed while the computer was
        // off is made at the start.
        let mut interval = tokio::time::interval(auto_backup::CHECK_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let app = backup_app.clone();
            let _ = tokio::task::spawn_blocking(move || {
                auto_backup::check(&app, std::time::SystemTime::now())
            })
            .await;
        }
    });

    let import_uploads = ImportUploads::new(app.data_dir());
    let series_packages = PackageUploads::new(app.data_dir());
    let expiring = (import_uploads.clone(), series_packages.clone());
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(UPLOADS_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let (imports, packages) = expiring.clone();
            let _ = tokio::task::spawn_blocking(move || {
                imports.expire();
                packages.expire();
            })
            .await;
        }
    });

    // Where displays and phones reach the service, worked out anew each
    // time: the network may change while it runs.
    let reach_now: display_address::ReachNow =
        Arc::new(move || slotpilot_control::lan::reach(addr));
    // Administrators changed the address for displays.
    let display_changed = Arc::new(tokio::sync::Notify::new());

    // The routes described in the API specification, which is made from
    // them.
    // The facts of the saved results, shared by the statistics and the
    // slide show's highlights.
    let statistics = StatisticsState::new(db.clone(), app.own_tracks().clone());
    // The laps summed up, shared by the activity and the fun facts.
    let activity = ActivityState::new(statistics.clone(), {
        let app = app.clone();
        Arc::new(move || app.lane_lengths())
    });
    let controllers = controller_api::ControllerState::new(
        auth.clone(),
        app.clone(),
        std::sync::Arc::new(osrp_devices::HardwareReach {
            network: osrp_network.clone(),
            bluetooth: osrp_bluetooth.clone(),
        }),
    );
    let found_devices = controllers.found_devices.clone();
    let described = OpenApiRouter::new()
        .merge(about_api::router())
        .merge(api::router(auth.clone()))
        .merge(token_api::router(auth.clone()))
        .merge(result_api::router(ResultState {
            auth: auth.clone(),
            db: db.clone(),
            tracks: app.own_tracks().clone(),
            run_under_way: {
                let app = app.clone();
                Arc::new(move || app.run_id())
            },
            track_logo: {
                let app = app.clone();
                Arc::new(move |own, foreign| app.track_logo(own, foreign))
            },
            replays: {
                let app = app.clone();
                Arc::new(move |id| app.replay_of(id))
            },
            ghosts: GhostCache::default(),
            extensions: app.extensions().clone(),
            race_catalog: {
                let app = app.clone();
                Arc::new(move |id| {
                    let races = app.profile_dir().load().races;
                    races
                        .into_iter()
                        .find(|race| race.id == id)
                        .map(|race| {
                            race.penalties
                                .catalog
                                .into_iter()
                                .map(|named| named.name)
                                .collect()
                        })
                        .unwrap_or_default()
                })
            },
        }))
        .merge(statistics_api::router(statistics.clone()))
        .merge(activity_api::router(activity.clone()))
        .merge(slideshow_api::router(SlideshowState {
            auth: auth.clone(),
            app: app.clone(),
            statistics: statistics.clone(),
            fun_facts: FunFactsState::new(activity, {
                let app = app.clone();
                Arc::new(move || app.car_scale())
            }),
        }))
        .merge(signup_api::router(signup_api::SignupApiState::new(
            auth.clone(),
            app.clone(),
        )))
        .merge(series_api::router(SeriesState {
            auth: auth.clone(),
            app: app.clone(),
        }))
        .merge(evening_api::router(EveningState {
            auth: auth.clone(),
            app: app.clone(),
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
        .merge(lap_log_api::router(LapLogState {
            auth: auth.clone(),
            app: app.clone(),
            db: db.clone(),
        }))
        .merge(roster_api::router(RosterState {
            auth: auth.clone(),
            app: app.clone(),
            statistics: statistics.clone(),
        }))
        .merge(profile_api::router(ProfileState {
            auth: auth.clone(),
            app: app.clone(),
        }))
        .merge(print_api::router(PrintState {
            auth: auth.clone(),
            app: app.clone(),
        }))
        .merge(preset_api::router(PresetState {
            auth: auth.clone(),
            db: db.clone(),
            changed: {
                let app = app.clone();
                Arc::new(move || app.presets_changed())
            },
        }))
        .merge(speech_settings_api::router(SpeechSettingsState {
            auth: auth.clone(),
            app: app.clone(),
            table: speech_table.clone(),
            preparer: preparer.clone(),
        }))
        .merge(voice_api::router(VoiceState {
            auth: auth.clone(),
            installer: VoiceInstaller::detect(speech.clone()),
            preparer: preparer.clone(),
        }))
        .merge(speech_api::router(speech_table))
        .merge(qr::router())
        .merge(preview_api::router())
        .merge(cors::router(auth.clone()))
        .merge(browser::router(BrowserState {
            auth: auth.clone(),
            db: db.clone(),
        }))
        .merge(display_address::router(DisplayAddressState {
            auth: auth.clone(),
            db: db.clone(),
            reach: reach_now.clone(),
            changed: {
                let changed = display_changed.clone();
                Arc::new(move || changed.notify_one())
            },
        }))
        .merge(backup_api::router(BackupState::new(
            auth.clone(),
            app.clone(),
        )))
        .merge(data_import_api::router(DataImportState {
            auth: auth.clone(),
            app: app.clone(),
            uploads: import_uploads.clone(),
        }))
        .merge(series_package_api::router(SeriesPackageState {
            auth: auth.clone(),
            app: app.clone(),
            uploads: series_packages.clone(),
        }))
        .merge(extension_api::router(ExtensionState::new(
            auth.clone(),
            app.clone(),
        )))
        .merge(theme_api::router(ThemeState {
            auth: auth.clone(),
            app: app.clone(),
        }))
        .merge(certificate_api::router(CertificateState {
            auth: auth.clone(),
            app: app.clone(),
        }))
        .merge(layout_api::router(LayoutState {
            auth: auth.clone(),
            app: app.clone(),
        }))
        .merge(views_api::router(ViewsState { app: app.clone() }))
        .merge(plugin_api::router(PluginState {
            auth: auth.clone(),
            app: app.clone(),
        }))
        .merge(controller_api::router(controllers))
        .merge(diag_api::router(DiagState {
            auth: auth.clone(),
            app: app.clone(),
            test: ConnectorTest::new(
                app.links().clone(),
                connector_test::hardware_test_opener(
                    osrp_network.clone(),
                    osrp_bluetooth.clone(),
                    cu_bluetooth.clone(),
                ),
                TestTiming::default(),
            )
            .describing(describe::hardware_describer(
                logs.controller.clone(),
                osrp_network.clone(),
                osrp_bluetooth.clone(),
            ))
            .beside(found_devices)
            .on_connected({
                let app = app.clone();
                std::sync::Arc::new(
                    move |device: &connector::Device, info: &slotpilot_cc::ControllerInfo| {
                        app.remember_tested(device, info)
                    },
                )
            }),
            osrp: osrp_network.clone(),
            bluetooth: osrp_bluetooth,
            cu_bluetooth: cu_bluetooth.clone(),
        }))
        .merge(service_api::router(service_api::ServiceState {
            auth: auth.clone(),
            updates: update_check::UpdateChecker::new(),
            started: Arc::new(service_api::Started {
                at: started_at,
                instant: started_instant,
                address: addr.to_string(),
                data_dir: app.data_dir().to_owned(),
            }),
            log_dir: {
                let files = logs.files.clone();
                Arc::new(move || files.folder())
            },
            logs: console,
            shutdown: shutdown.clone(),
            busy: {
                let app = app.clone();
                Arc::new(move || !app.in_setup())
            },
            memory: Arc::new(service_api::resident_memory),
            facts: {
                let app = app.clone();
                Arc::new(move || {
                    Ok(diagnostics_package::Facts {
                        start_options: diagnostics_package::start_options(),
                        logs: logs.places(app.data_dir()),
                        ..app.package_facts()?
                    })
                })
            },
            packing: Arc::default(),
        }));
    let http = Router::new()
        .merge(openapi::serve(described))
        .merge(docs::router::<docs::BuiltDocs>(docs))
        .merge(ui::router::<ui::BuiltUi>(ui));
    let cors_auth = auth.clone();
    // The WebSocket upgrade stays out of the compression (and of CORS, which
    // does not apply to it).
    let router = live::router(app.clone(), auth, live::Timing::default()).merge(
        compression::compressed(cors::cross_origins(json_errors::json(http), cors_auth)),
    );
    // Always shown, so that whoever started it knows where to open it.
    say(format_args!(
        "slotpilot {} listening on http://{addr}",
        env!("CARGO_PKG_VERSION")
    ));
    // Before `Listening`, so that the tray shows it from the start.
    let display = display_address::current(&db, &reach_now)
        .inspect_err(|error| tracing::warn!("cannot read the address for displays: {error}"))
        .ok();
    if let Some(reach) = &display {
        control::report(&Event::DisplayAddress {
            reach: reach.clone(),
        });
    }
    tokio::spawn(display_address::follow(
        db.clone(),
        reach_now,
        display_changed,
        DISPLAY_ADDRESS_INTERVAL,
        display,
        |reach| control::report(&Event::DisplayAddress { reach }),
    ));
    control::report(&Event::Listening {
        address: addr,
        version: env!("CARGO_PKG_VERSION").to_owned(),
    });
    let busy_app = app.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(control::BUSY_INTERVAL);
        let mut told = None;
        // While a run is under way, the computer does not go to sleep.
        let awake = keep_awake::KeepAwake::start();
        loop {
            interval.tick().await;
            let busy = !busy_app.in_setup();
            if told.replace(busy) != Some(busy) {
                control::report(&Event::Busy { busy });
                awake.set(busy);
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
            let action = shutdown.requested().await;
            control::report(&shutdown::stopping(action));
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
    // A speech program at work would outlive the service.
    speech.close(SPEECH_STOP_WAIT);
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
    app.write_laps();
    if finished() {
        for thread in controller_threads.lock_or_recover().drain(..) {
            let _ = thread.join();
        }
    } else {
        tracing::warn!("a controller connection did not close in time");
    }
    action
}
