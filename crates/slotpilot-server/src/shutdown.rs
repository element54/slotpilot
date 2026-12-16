//! Stopping and restarting the service. Both go the same graceful way,
//! whether an administrator asked on the service page, Ctrl-C was pressed
//! or the system asked the service to end (`SIGTERM`, or `SIGHUP` when its
//! terminal closed): it stops taking
//! connections, lets the answers under way go out, closes the controller
//! connections (an OSRP device gets `BYE`) and only then ends.
//!
//! A restart is left to a supervisor if there is one: with
//! `SLOTPILOT_SUPERVISED=1` (a tray program, systemd, …) the service ends
//! with [`EXIT_RESTART`] and the supervisor starts it again. Otherwise it
//! starts itself again with the same arguments: on Unix it replaces itself
//! (`exec`, same process id, so it also works under systemd without that
//! variable), on Windows it starts a new copy and ends. The new copy finds
//! the port free, since the old listener is closed first and binding tries
//! again for a few seconds ([`bind_retrying`]).

use std::ffi::OsString;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use tokio::sync::watch;

use slotpilot_control::Event;
pub use slotpilot_control::{EXIT_RESTART, SUPERVISED_VAR};

/// How long binding the address is tried again while it is still taken.
pub const BIND_RETRY: Duration = Duration::from_secs(5);

/// What the service does once it has shut down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Stop,
    Restart,
}

/// How the process ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// Ends with this code.
    Code(i32),
    /// Replaces itself with a new copy, same arguments (Unix).
    Exec,
    /// Starts a new copy with the same arguments, then ends (Windows).
    Spawn,
}

/// Whether `value` of [`SUPERVISED_VAR`] says a supervisor restarts the
/// service.
pub fn supervised(value: Option<&str>) -> bool {
    value.is_some_and(|value| value.trim() == "1")
}

/// How to end for `action`: a stop always ends; a restart ends with
/// [`EXIT_RESTART`] for a supervisor, else replaces itself where the
/// system can (`unix`), else starts a new copy.
pub fn plan(action: Action, supervised: bool, unix: bool) -> Exit {
    match action {
        Action::Stop => Exit::Code(0),
        Action::Restart if supervised => Exit::Code(EXIT_RESTART),
        Action::Restart if unix => Exit::Exec,
        Action::Restart => Exit::Spawn,
    }
}

/// What the supervisor is told when the shutdown for `action` begins: a
/// restart says so, so that a supervisor starts the service again even if
/// it hangs on its way out and has to be killed.
pub fn stopping(action: Action) -> Event {
    Event::Stopping {
        restart: action == Action::Restart,
    }
}

/// Asked for once, by the service page or a signal; shared by everything
/// that may ask and the server that waits for it.
#[derive(Clone)]
pub struct Shutdown {
    sender: watch::Sender<Option<Action>>,
}

impl Default for Shutdown {
    fn default() -> Self {
        Shutdown {
            sender: watch::Sender::new(None),
        }
    }
}

impl Shutdown {
    /// Asks for `action`; `false` if a stop or restart was asked for
    /// already (the first one counts).
    pub fn request(&self, action: Action) -> bool {
        self.sender.send_if_modified(|asked| {
            if asked.is_some() {
                return false;
            }
            *asked = Some(action);
            true
        })
    }

    /// What was asked for, if anything.
    pub fn asked(&self) -> Option<Action> {
        *self.sender.borrow()
    }

    /// Waits until something is asked for.
    pub async fn requested(&self) -> Action {
        let mut receiver = self.sender.subscribe();
        loop {
            if let Some(action) = *receiver.borrow_and_update() {
                return action;
            }
            if receiver.changed().await.is_err() {
                // Never: this handle holds the sender.
                std::future::pending::<()>().await;
            }
        }
    }

    /// Asks for a stop on Ctrl-C, `SIGTERM` or `SIGHUP`; a second one ends
    /// at once.
    pub fn on_signals(&self) {
        let shutdown = self.clone();
        tokio::spawn(async move {
            let mut asked = false;
            loop {
                terminated().await;
                if asked {
                    tracing::warn!("asked again to stop: ending at once");
                    slotpilot_cc_rpigpio::make_safe();
                    std::process::exit(130);
                }
                asked = true;
                crate::control::say("stopping…");
                shutdown.request(Action::Stop);
            }
        });
    }
}

/// Waits for Ctrl-C, on Unix also for `SIGTERM` and `SIGHUP` (the
/// terminal it runs in closed, which would otherwise end it at once,
/// without `BYE` to its devices), on Windows also for the console closing,
/// a logout or a shutdown (which leave a few seconds).
async fn terminated() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match (
            signal(SignalKind::terminate()),
            signal(SignalKind::hangup()),
        ) {
            (Ok(mut term), Ok(mut hangup)) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                    _ = hangup.recv() => {}
                }
                return;
            }
            (Err(error), _) | (_, Err(error)) => {
                tracing::warn!("cannot listen for SIGTERM and SIGHUP: {error}");
            }
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_close, ctrl_logoff, ctrl_shutdown};
        match (ctrl_close(), ctrl_logoff(), ctrl_shutdown()) {
            (Ok(mut close), Ok(mut logoff), Ok(mut shutdown)) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = close.recv() => {}
                    _ = logoff.recv() => {}
                    _ = shutdown.recv() => {}
                }
                return;
            }
            _ => tracing::warn!("cannot listen for the end of the Windows session"),
        }
    }
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// Binds `addr`, trying again for up to `wait` while it is still taken
/// (e.g. by the copy this one restarts).
pub async fn bind_retrying(
    addr: SocketAddr,
    wait: Duration,
) -> std::io::Result<tokio::net::TcpListener> {
    let until = Instant::now() + wait;
    loop {
        match tokio::net::TcpListener::bind(addr).await {
            Err(error)
                if error.kind() == std::io::ErrorKind::AddrInUse && Instant::now() < until =>
            {
                tracing::debug!("{addr} still taken; trying again");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            result => return result,
        }
    }
}

/// Ends the process as `exit` says, starting it again with `args` (without
/// the program) where it says so. Returns only if that failed.
pub fn perform(exit: Exit, args: Vec<OsString>) -> std::io::Error {
    // The machine's own pins keep their levels past the process; normally
    // their connection is closed by now.
    slotpilot_cc_rpigpio::make_safe();
    match exit {
        Exit::Code(code) => std::process::exit(code),
        Exit::Exec => exec(args),
        Exit::Spawn => match std::env::current_exe()
            .and_then(|program| std::process::Command::new(program).args(args).spawn())
        {
            Ok(_) => std::process::exit(0),
            Err(error) => error,
        },
    }
}

#[cfg(unix)]
fn exec(args: Vec<OsString>) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    match std::env::current_exe() {
        Ok(program) => std::process::Command::new(program).args(args).exec(),
        Err(error) => error,
    }
}

#[cfg(not(unix))]
fn exec(_args: Vec<OsString>) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Unsupported, "exec needs Unix")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_supervisor_hears_whether_it_is_a_restart() {
        assert_eq!(stopping(Action::Restart), Event::Stopping { restart: true });
        assert_eq!(stopping(Action::Stop), Event::Stopping { restart: false });
    }

    #[test]
    fn a_supervisor_restarts_the_service_if_there_is_one() {
        assert_eq!(plan(Action::Restart, true, true), Exit::Code(EXIT_RESTART));
        assert_eq!(plan(Action::Restart, true, false), Exit::Code(75));
        assert_eq!(plan(Action::Restart, false, true), Exit::Exec);
        assert_eq!(plan(Action::Restart, false, false), Exit::Spawn);
    }

    #[test]
    fn a_stop_always_ends() {
        for (supervised, unix) in [(true, true), (true, false), (false, true), (false, false)] {
            assert_eq!(plan(Action::Stop, supervised, unix), Exit::Code(0));
        }
    }

    #[test]
    fn only_1_means_supervised() {
        assert!(supervised(Some("1")));
        assert!(supervised(Some(" 1\n")));
        assert!(!supervised(None));
        assert!(!supervised(Some("")));
        assert!(!supervised(Some("0")));
        assert!(!supervised(Some("yes")));
    }

    #[tokio::test]
    async fn the_first_request_counts() {
        let shutdown = Shutdown::default();
        assert_eq!(shutdown.asked(), None);
        let waiting = tokio::spawn({
            let shutdown = shutdown.clone();
            async move { shutdown.requested().await }
        });
        assert!(shutdown.request(Action::Restart));
        assert!(!shutdown.request(Action::Stop));
        assert_eq!(shutdown.asked(), Some(Action::Restart));
        assert_eq!(waiting.await.unwrap(), Action::Restart);
        // Asked before waiting: no wait.
        assert_eq!(shutdown.requested().await, Action::Restart);
    }

    #[tokio::test]
    async fn binding_waits_until_the_address_is_free() {
        let taken = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = taken.local_addr().unwrap();
        let release = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            drop(taken);
        });
        let listener = bind_retrying(addr, Duration::from_secs(5)).await.unwrap();
        assert_eq!(listener.local_addr().unwrap(), addr);
        release.await.unwrap();
    }

    #[tokio::test]
    async fn binding_gives_up_after_a_while() {
        let taken = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = taken.local_addr().unwrap();
        let started = Instant::now();
        let error = bind_retrying(addr, Duration::from_millis(300))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AddrInUse);
        assert!(started.elapsed() >= Duration::from_millis(300));
    }
}
