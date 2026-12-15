//! SlotPilot in the desktop's tray: starts the service `slotpilot-server`
//! as its own child process, shows how it runs, and ends it when it ends
//! itself, in whatever way (see `slotpilot-control` for how the two talk).
//!
//! `machine.rs` decides what happens, `menu.rs` what the menu shows, both
//! without I/O; `runtime.rs` runs them with the service (`child.rs`) and
//! the desktop (`desktop.rs`: `desktop_linux.rs` or `desktop_native.rs`).
//! One tray runs per user and data folder (`instance.rs`); a service that
//! runs already is found by `probe.rs` and left alone.

// No console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod autostart;
mod child;
mod cli;
mod desktop;
#[cfg(target_os = "linux")]
mod desktop_linux;
#[cfg(any(windows, target_os = "macos"))]
mod desktop_native;
mod icon;
mod instance;
mod lan;
mod logs;
mod machine;
mod menu;
mod probe;
mod runtime;
mod text;

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
compile_error!("the tray runs on Linux, Windows and macOS; use slotpilot-server elsewhere");

use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;

use slotpilot_control::place;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::autostart::Autostart;
use crate::cli::Task;
use crate::instance::{Instance, Wish, hand_over};
use crate::runtime::{Config, Msg, Runtime};

/// How many of the tray's daily log files are kept.
const KEEP_LOGS: usize = 30;

fn main() {
    let task = cli::parse(std::env::args().skip(1)).unwrap_or_else(|error| {
        eprintln!("error: {error}\n{}", cli::USAGE);
        std::process::exit(2);
    });
    match task {
        Task::Help => println!("{}", cli::USAGE),
        Task::Version => println!("slotpilot-tray {}", env!("CARGO_PKG_VERSION")),
        Task::Quit => quit(),
        Task::Run { autostart } => run(autostart),
    }
}

/// Ends with an error before the tray runs.
fn fail(message: &str) -> ! {
    tracing::error!("{message}");
    eprintln!("error: {message}");
    std::process::exit(1);
}

fn data_dir() -> PathBuf {
    place::data_dir()
        .unwrap_or_else(|| fail("no configuration folder found; set SLOTPILOT_DATA_DIR"))
}

/// Ends the tray that runs, if one does.
fn quit() {
    let data_dir = data_dir();
    // Nothing is made up for a tray that never ran.
    if !data_dir.is_dir() {
        return;
    }
    match Instance::claim(&data_dir) {
        Ok(Some(_)) => println!("slotpilot-tray is not running"),
        Ok(None) => match hand_over(&data_dir, Wish::Quit) {
            Ok(true) => {}
            Ok(false) => fail("slotpilot-tray goes on running"),
            Err(error) => fail(&format!("cannot reach the tray that runs: {error}")),
        },
        Err(error) => fail(&format!("cannot see whether slotpilot-tray runs: {error}")),
    }
}

/// Logs warnings to standard error and what happens to a file per day.
fn log_to(folder: &Path) {
    let own = Targets::new()
        .with_default(LevelFilter::WARN)
        .with_target("slotpilot", LevelFilter::INFO);
    let file = std::fs::create_dir_all(folder)
        .map_err(|error| error.to_string())
        .and_then(|()| {
            tracing_appender::rolling::Builder::new()
                .rotation(tracing_appender::rolling::Rotation::DAILY)
                .filename_prefix("tray")
                .filename_suffix("log")
                .max_log_files(KEEP_LOGS)
                .build(folder)
                .map_err(|error| error.to_string())
        });
    let (file, problem) = match file {
        Ok(file) => (Some(file), None),
        Err(error) => (None, Some(error)),
    };
    tracing_subscriber::registry()
        .with(file.map(|file| {
            tracing_subscriber::fmt::layer()
                .with_writer(std::sync::Mutex::new(file))
                .with_ansi(false)
                .with_filter(own)
        }))
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(std::io::stderr)
                .with_filter(LevelFilter::WARN),
        )
        .init();
    if let Some(problem) = problem {
        tracing::warn!("cannot log to {}: {problem}", folder.display());
    }
}

fn run(at_login: bool) {
    let data_dir = data_dir();
    let instance = match Instance::claim(&data_dir) {
        Ok(Some(instance)) => Some(instance),
        Ok(None) => {
            if !at_login && let Err(error) = hand_over(&data_dir, Wish::Open) {
                fail(&format!(
                    "slotpilot-tray runs already but does not answer: {error}"
                ));
            }
            return;
        }
        // Rather two than none, e.g. on a file system without locks.
        Err(error) => {
            eprintln!("cannot see whether slotpilot-tray runs already: {error}");
            None
        }
    };

    log_to(&runtime::log_dir(&data_dir));
    let exe = std::env::current_exe().ok();
    let config = Config {
        listen: place::listen_addr(std::env::var(place::ADDR_VAR).ok().as_deref())
            .unwrap_or_else(|error| fail(&error)),
        server: child::find_server(
            exe.as_deref().and_then(Path::parent),
            std::env::var_os("PATH").as_deref(),
        ),
        data_dir,
        args: Vec::new(),
        env: Vec::new(),
        texts: text::system_texts(),
    };
    tracing::info!(
        "slotpilot-tray {} with the service {:?}",
        env!("CARGO_PKG_VERSION"),
        config.server
    );
    let autostart = exe.and_then(autostart_of);
    if let Some(autostart) = &autostart {
        autostart.refresh();
    }

    let (sender, messages) = channel();
    if let Some(instance) = &instance {
        let sender = sender.clone();
        let listening = instance.listen(move |wish, waiting| {
            let _ = sender.send(Msg::Wished(wish, waiting));
        });
        if let Err(error) = listening {
            tracing::warn!("cannot hear other starts of the tray: {error}");
        }
    }
    #[cfg(unix)]
    quit_on_signals(sender.clone());

    #[cfg(target_os = "linux")]
    {
        desktop_linux::quit_at_logout(sender.clone());
        let desktop = desktop_linux::LinuxDesktop::new(sender.clone());
        Runtime::new(config, desktop, autostart, sender, messages).run();
        drop(instance);
    }
    #[cfg(any(windows, target_os = "macos"))]
    desktop_native::run(sender.clone(), move |desktop| {
        Runtime::new(config, desktop, autostart, sender, messages).run();
        drop(instance);
    })
}

/// Autostart of the program `exe`, if the system has a place for it.
fn autostart_of(exe: PathBuf) -> Option<Autostart> {
    #[cfg(target_os = "linux")]
    {
        let var = |name| std::env::var_os(name).map(PathBuf::from);
        let (image, dir) = (var("APPIMAGE"), var("APPDIR"));
        let program = autostart::lasting_program(&exe, image.as_deref(), dir.as_deref());
        Some(Autostart::new(program, &dirs::config_dir()?))
    }
    #[cfg(target_os = "macos")]
    {
        Some(Autostart::new(exe, &dirs::home_dir()?))
    }
    #[cfg(windows)]
    {
        Some(Autostart::new(exe))
    }
}

/// Ends the tray and its service in order on `SIGTERM`, `SIGINT` (Ctrl-C)
/// and `SIGHUP` (the terminal closed); a second one ends the tray at once,
/// and the service then ends by itself.
#[cfg(unix)]
fn quit_on_signals(sender: std::sync::mpsc::Sender<Msg>) {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    let mut signals = match signal_hook::iterator::Signals::new([SIGTERM, SIGINT, SIGHUP]) {
        Ok(signals) => signals,
        Err(error) => {
            tracing::warn!("cannot listen for signals: {error}");
            return;
        }
    };
    std::thread::spawn(move || {
        let mut asked = false;
        for signal in signals.forever() {
            tracing::info!("signal {signal}");
            if std::mem::replace(&mut asked, true) {
                std::process::exit(128 + signal);
            }
            let _ = sender.send(Msg::Input(machine::Input::MustQuit));
        }
    });
}
