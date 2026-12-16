//! What the SlotPilot service and the program that starts and watches it
//! (the desktop tray) agree on: the private channel between the two
//! ([`Command`] and [`Event`]), how a restart is left to the supervisor,
//! where the service listens and keeps its data, at which address other
//! devices on the network reach it, and how both open a page in the
//! browser.
//!
//! The channel is the service's standard input and output. Started with
//! [`CONTROL_FLAG`], the service reads a [`Command`] per line from standard
//! input and takes its end as [`Command::Stop`], so it also stops when the
//! program that started it is gone, however that ended. It writes an
//! [`Event`] per line to standard output, each behind [`EVENT_PREFIX`],
//! which tells them apart from what else is printed there. Only the program
//! that started the service holds the channel, so it needs no login.

pub mod lan;
pub mod open;
pub mod place;

use serde::{Deserialize, Serialize};

/// The option that makes the service use the channel. Not in its usage
/// text, since it is of no use to people.
pub const CONTROL_FLAG: &str = "--control-stdin";

/// The environment variable that says, with `1`, that a supervisor restarts
/// the service.
pub const SUPERVISED_VAR: &str = "SLOTPILOT_SUPERVISED";

/// The exit code that asks the supervisor to start the service again.
pub const EXIT_RESTART: i32 = 75;

/// What every line with an [`Event`] starts with.
pub const EVENT_PREFIX: &str = "slotpilot-control: ";

/// The environment variable with the folder for the logs switched on with
/// [`Command::Log`]. The supervisor sets it, not people: the service
/// deletes the old controller logs in it.
pub const LOG_DIR_VAR: &str = "SLOTPILOT_CONTROL_LOG_DIR";

/// A log that is switched while the service runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Log {
    /// The service's log files (`--log-dir`).
    Server,
    /// Everything said with the track controllers (`--controller-log`).
    Controller,
}

/// What the supervisor tells the service, a line each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// End gracefully, exit code 0.
    Stop,
    /// End gracefully and be started again, exit code [`EXIT_RESTART`].
    Restart,
    /// Switch a log on or off; answered with [`Event::Log`].
    Log { log: Log, on: bool },
}

impl Command {
    /// The line for this command, without its line break.
    pub fn line(self) -> &'static str {
        match self {
            Command::Stop => "stop",
            Command::Restart => "restart",
            Command::Log { log, on } => match (log, on) {
                (Log::Server, true) => "log server on",
                (Log::Server, false) => "log server off",
                (Log::Controller, true) => "log controller on",
                (Log::Controller, false) => "log controller off",
            },
        }
    }

    /// Every command there is.
    fn all() -> impl Iterator<Item = Command> {
        let logs = [Log::Server, Log::Controller]
            .into_iter()
            .flat_map(|log| [true, false].map(|on| Command::Log { log, on }));
        [Command::Stop, Command::Restart].into_iter().chain(logs)
    }

    /// The command in a line, if there is one.
    pub fn parse(line: &str) -> Option<Command> {
        Command::all().find(|command| command.line() == line.trim())
    }
}

/// Why the service could not start or go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureReason {
    /// Another program listens on the address.
    AddressInUse,
    /// Anything else; the message says what.
    Other,
}

/// What the service tells the supervisor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// It listens and answers.
    Listening {
        /// The address it listens on, e.g. `0.0.0.0:8080`.
        address: std::net::SocketAddr,
        version: String,
    },
    /// Whether a run is under way or the start lights count down, so that
    /// stopping would interrupt it. Sent once after `Listening`, then on
    /// every change.
    Busy { busy: bool },
    /// Whether a log is written. Sent for each before `Listening`, as the
    /// answer to [`Command::Log`], and when one cannot be written any more.
    Log {
        log: Log,
        on: bool,
        /// Why it is not written although it should be, in English.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    /// Where displays and phones reach the service: the address
    /// administrators fixed, else the one it works out from where it
    /// listens and the network. Sent before `Listening`, then whenever it
    /// changes. A supervisor that hears none (an older service) works it
    /// out itself.
    DisplayAddress { reach: lan::Reach },
    /// It shuts down, whoever asked for it.
    Stopping {
        /// It is to be started again: ended with [`EXIT_RESTART`] for a
        /// supervisor, which starts it again also when it hangs or fails on
        /// its way out. Written only when true, so a stop's line is as it
        /// always was; earlier supervisors ignore it and read a stop, and
        /// an earlier service's line, without it, reads as a stop.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        restart: bool,
    },
    /// It ends because of an error.
    Failed {
        reason: FailureReason,
        /// In English, as in the log.
        message: String,
    },
}

impl Event {
    /// The line for this event, without its line break.
    pub fn line(&self) -> String {
        let json = serde_json::to_string(self).expect("an event is plain JSON");
        format!("{EVENT_PREFIX}{json}")
    }

    /// The event in a line; `None` for anything else the service prints and
    /// for events this version does not know.
    pub fn parse(line: &str) -> Option<Event> {
        serde_json::from_str(line.trim_end().strip_prefix(EVENT_PREFIX)?).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_words_on_a_line() {
        assert_eq!(Command::all().count(), 6);
        for command in Command::all() {
            assert_eq!(Command::parse(command.line()), Some(command));
        }
        let on = Command::Log {
            log: Log::Controller,
            on: true,
        };
        assert_eq!(on.line(), "log controller on");
        assert_eq!(Command::parse("log everything on"), None);
        assert_eq!(Command::parse("stop\r\n"), Some(Command::Stop));
        assert_eq!(Command::parse(""), None);
        assert_eq!(Command::parse("stop now"), None);
    }

    #[test]
    fn events_are_json_behind_a_prefix() {
        let listening = Event::Listening {
            address: "0.0.0.0:8080".parse().unwrap(),
            version: "0.1.0".into(),
        };
        assert_eq!(
            listening.line(),
            r#"slotpilot-control: {"event":"listening","address":"0.0.0.0:8080","version":"0.1.0"}"#
        );
        for event in [
            listening,
            Event::Busy { busy: true },
            Event::Log {
                log: Log::Server,
                on: true,
                error: None,
            },
            Event::Log {
                log: Log::Controller,
                on: false,
                error: Some("disk full".into()),
            },
            Event::DisplayAddress {
                reach: lan::Reach::At("http://slotpilot.local:8080".into()),
            },
            Event::DisplayAddress {
                reach: lan::Reach::LocalOnly,
            },
            Event::Stopping { restart: false },
            Event::Stopping { restart: true },
            Event::Failed {
                reason: FailureReason::AddressInUse,
                message: "line one\nline two".into(),
            },
        ] {
            let line = event.line();
            assert!(!line.contains('\n'), "{line}");
            assert_eq!(Event::parse(&format!("{line}\r\n")), Some(event));
        }
    }

    #[test]
    fn the_display_address_is_an_address_or_why_there_is_none() {
        let at = Event::DisplayAddress {
            reach: lan::Reach::At("http://192.168.1.20:8080".into()),
        };
        assert_eq!(
            at.line(),
            r#"slotpilot-control: {"event":"display_address","reach":{"at":"http://192.168.1.20:8080"}}"#
        );
        let none = Event::DisplayAddress {
            reach: lan::Reach::NoNetwork,
        };
        assert_eq!(
            none.line(),
            r#"slotpilot-control: {"event":"display_address","reach":"no_network"}"#
        );
    }

    /// `Event` as services and trays read and wrote it before `Stopping`
    /// told a restart apart.
    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(tag = "event", rename_all = "snake_case")]
    enum EarlierEvent {
        Busy { busy: bool },
        Stopping,
    }

    #[test]
    fn stopping_says_a_restart_so_that_earlier_versions_still_read_it() {
        let stop = Event::Stopping { restart: false };
        assert_eq!(stop.line(), r#"slotpilot-control: {"event":"stopping"}"#);
        let restart = Event::Stopping { restart: true };
        assert_eq!(
            restart.line(),
            r#"slotpilot-control: {"event":"stopping","restart":true}"#
        );
        // An earlier tray reads both as the stop it knows.
        for event in [stop, restart] {
            let json = event.line();
            let json = json.strip_prefix(EVENT_PREFIX).unwrap();
            let earlier: EarlierEvent = serde_json::from_str(json).unwrap();
            assert_eq!(earlier, EarlierEvent::Stopping);
        }
        // An earlier service's stop is read as a stop.
        let earlier = serde_json::to_string(&EarlierEvent::Stopping).unwrap();
        assert_eq!(
            Event::parse(&format!("{EVENT_PREFIX}{earlier}")),
            Some(Event::Stopping { restart: false })
        );
    }

    #[test]
    fn other_output_is_no_event() {
        assert_eq!(Event::parse("slotpilot 0.1.0 listening"), None);
        assert_eq!(Event::parse(r#"{"event":"stopping"}"#), None);
        assert_eq!(
            Event::parse(r#"slotpilot-control: {"event":"of a later version"}"#),
            None
        );
    }
}
