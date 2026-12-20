//! The private channel to the program that started the service, such as the
//! desktop tray (`slotpilot-control` says what goes over it). With
//! `--control-stdin` the service takes commands from standard input, ends
//! gracefully when that is closed (the other program ended, however) and
//! tells its state on standard output. It also switches the logs, which
//! touches neither a run nor the connections to the controllers.

use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use slotpilot_control::{Command, Event, FailureReason, Log};

use crate::logs::Logs;
use crate::shutdown::{Action, Shutdown};

/// Whether a program listens for events.
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// How long a shutdown asked for here may take before the service ends
/// without waiting any longer: more than the waits of an orderly one
/// together, less than the tray waits before it kills the service.
const DEADLINE: Duration = Duration::from_secs(15);

/// How often a change of [`Event::Busy`] is looked for.
pub const BUSY_INTERVAL: Duration = Duration::from_millis(250);

/// Prints a line. Unlike `println!` it does not panic when whoever read
/// standard output is gone, so a shutdown then still goes its orderly way.
pub fn say(line: impl std::fmt::Display) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// Tells the program that started the service, if it listens.
pub fn report(event: &Event) {
    if ACTIVE.load(Ordering::Relaxed) {
        say(event.line());
    }
}

/// Tells why the service ends with an error.
pub fn report_failure(reason: FailureReason, message: &str) {
    report(&Event::Failed {
        reason,
        message: message.to_owned(),
    });
}

/// Begins to tell events.
pub fn tell_events() {
    ACTIVE.store(true, Ordering::Relaxed);
}

/// Tells how the logs are, `failed` being those that could not be opened,
/// and begins to take commands from standard input.
pub fn start(shutdown: &Shutdown, logs: &Logs, mut failed: Vec<(Log, String)>) {
    for log in [Log::Server, Log::Controller] {
        let error = failed.iter().position(|(of, _)| *of == log);
        report(&logs.event(log, error.map(|index| failed.swap_remove(index).1)));
    }
    logs.look_after(report);
    let (shutdown, logs) = (shutdown.clone(), logs.clone());
    let reader = std::thread::Builder::new()
        .name("control".to_owned())
        .spawn(move || {
            obey(std::io::stdin().lock(), &shutdown, |log, on| {
                report(&logs.switch(log, on));
            });
            std::thread::sleep(DEADLINE);
            tracing::error!("the shutdown takes too long: ending at once");
            slotpilot_cc_rpigpio::make_safe();
            std::process::exit(1);
        });
    if let Err(error) = reader {
        crate::fail(format!("cannot read commands: {error}"));
    }
}

/// Asks for the first stop or restart in `input`, its end meaning a stop;
/// then reads no further. `switch` switches the logs before that.
fn obey(input: impl BufRead, shutdown: &Shutdown, switch: impl Fn(Log, bool)) {
    for line in input.lines().map_while(Result::ok) {
        let action = match Command::parse(&line) {
            Some(Command::Stop) => Action::Stop,
            Some(Command::Restart) => Action::Restart,
            Some(Command::Log { log, on }) => {
                switch(log, on);
                continue;
            }
            None => {
                tracing::warn!("not a command: {line}");
                continue;
            }
        };
        tracing::info!("asked by the program that started the service to {action:?}");
        shutdown.request(action);
        return;
    }
    tracing::info!("the program that started the service is gone");
    shutdown.request(Action::Stop);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(input: &str) -> Option<Action> {
        let shutdown = Shutdown::default();
        obey(input.as_bytes(), &shutdown, |_, _| {});
        shutdown.asked()
    }

    #[test]
    fn logs_are_switched_until_the_end() {
        let shutdown = Shutdown::default();
        let switched = std::cell::RefCell::new(Vec::new());
        let input = "log controller on\nlog server off\nlog\nstop\nlog server on\n";
        obey(input.as_bytes(), &shutdown, |log, on| {
            assert_eq!(shutdown.asked(), None);
            switched.borrow_mut().push((log, on));
        });
        assert_eq!(
            switched.into_inner(),
            [(Log::Controller, true), (Log::Server, false)]
        );
        assert_eq!(shutdown.asked(), Some(Action::Stop));
    }

    #[test]
    fn commands_ask_for_a_shutdown() {
        assert_eq!(asked("stop\n"), Some(Action::Stop));
        assert_eq!(asked("restart\n"), Some(Action::Restart));
        assert_eq!(asked("jump\nrestart\nstop\n"), Some(Action::Restart));
    }

    #[test]
    fn a_command_after_a_shutdown_asked_for_elsewhere_ends_the_reading() {
        let shutdown = Shutdown::default();
        assert!(shutdown.request(Action::Restart));
        // Told by the tray after the service page asked: the first counts,
        // and the time limit begins as the reading ends.
        obey("stop\nlog server on\n".as_bytes(), &shutdown, |_, _| {
            panic!("read on")
        });
        assert_eq!(shutdown.asked(), Some(Action::Restart));
    }

    #[test]
    fn the_end_of_the_input_is_a_stop() {
        assert_eq!(asked(""), Some(Action::Stop));
        assert_eq!(asked("jump\n"), Some(Action::Stop));
    }
}
