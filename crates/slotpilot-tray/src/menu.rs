//! What the tray menu shows, from the state. The systems' menus
//! (`desktop_linux.rs`, `desktop_native.rs`) only draw it.

use std::net::SocketAddr;

use slotpilot_control::Log;
use slotpilot_control::lan::Reach;

use crate::logs::{self, PerLog};
use crate::machine::{Problem, Request, State, Then};
use crate::text::Texts;

/// What a click on an entry does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Status,
    Open,
    Lan,
    Logs,
    Data,
    /// Switches a log of the service.
    Log(Log),
    Autostart,
    /// Restarts the service, or starts it while there is none.
    Restart,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub item: Item,
    pub label: String,
    pub enabled: bool,
    /// For an entry that is on or off.
    pub checked: Option<bool>,
}

/// Always the same entries in the same groups; only their texts and whether
/// they can be clicked change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    pub tooltip: String,
    /// A separator goes between the groups.
    pub groups: Vec<Vec<Entry>>,
}

impl Menu {
    #[cfg(any(test, windows, target_os = "macos"))]
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.groups.iter().flatten()
    }
}

/// What the menu depends on.
pub struct View<'a> {
    pub state: &'a State,
    /// Where the service is set to listen.
    pub listen: SocketAddr,
    pub reach: &'a Reach,
    pub logs: PerLog<logs::Entry>,
    /// `None` if it cannot be changed here.
    pub autostart: Option<bool>,
}

/// What the state is called.
pub fn status(state: &State, listen: SocketAddr, texts: &Texts) -> String {
    match state {
        State::Checking { .. } | State::Starting => texts.starting.to_owned(),
        State::External => texts.external.to_owned(),
        State::Running { busy: false, .. } => texts.running.to_owned(),
        State::Running { busy: true, .. } => texts.running_busy.to_owned(),
        State::Stopping {
            then: Then::Restart,
            ..
        } => texts.restarting.to_owned(),
        State::Stopping { .. } => texts.stopping.to_owned(),
        State::Stopped => texts.stopped.to_owned(),
        State::Failed(problem) => problem_text(problem, listen, texts),
    }
}

/// What a problem is called.
pub fn problem_text(problem: &Problem, listen: SocketAddr, texts: &Texts) -> String {
    match problem {
        Problem::AddressInUse => texts
            .address_in_use
            .replace("{address}", &listen.to_string()),
        Problem::ServerMissing => texts.server_missing.to_owned(),
        Problem::CannotStart(_) => texts.cannot_start.to_owned(),
        Problem::Crashed(_) => texts.crashed.to_owned(),
    }
}

pub fn menu(view: &View, texts: &Texts) -> Menu {
    let status = status(view.state, view.listen, texts);
    let answers = matches!(view.state, State::Running { .. } | State::External);
    let entry = |item, label: &str, enabled| Entry {
        item,
        label: label.to_owned(),
        enabled,
        checked: None,
    };
    let (lan, reachable) = match view.reach {
        Reach::At(address) => (texts.lan.replace("{address}", address), true),
        Reach::NoNetwork => (texts.lan_none.to_owned(), false),
        Reach::LocalOnly => (texts.lan_local_only.to_owned(), false),
    };
    let log = |log, label| {
        let logs::Entry { enabled, on } = *view.logs.of(log);
        Entry {
            checked: Some(on),
            ..entry(Item::Log(log), label, enabled)
        }
    };
    let down = matches!(view.state, State::Stopped | State::Failed(_));
    Menu {
        tooltip: format!("SlotPilot – {status}"),
        groups: vec![
            vec![entry(Item::Status, &status, false)],
            vec![
                entry(Item::Open, texts.open, answers),
                entry(Item::Lan, &lan, answers && reachable),
            ],
            vec![
                // Another service's log is elsewhere, if it has one.
                entry(Item::Logs, texts.logs, view.state != &State::External),
                entry(Item::Data, texts.data, true),
            ],
            vec![
                log(Log::Server, texts.server_log),
                log(Log::Controller, texts.controller_log),
            ],
            vec![Entry {
                checked: Some(view.autostart.unwrap_or(false)),
                ..entry(Item::Autostart, texts.autostart, view.autostart.is_some())
            }],
            vec![
                entry(
                    Item::Restart,
                    if down { texts.start } else { texts.restart },
                    down || matches!(view.state, State::Running { .. }),
                ),
                entry(Item::Quit, texts.quit, true),
            ],
        ],
    }
}

/// What a click on [`Item::Restart`] asks for in `state`.
pub fn restart_or_start(state: &State) -> Request {
    match state {
        State::Stopped | State::Failed(_) => Request::Start,
        _ => Request::Restart,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{ENGLISH, GERMAN};

    /// As at first: the log files on, the controller log off.
    const LOGS: PerLog<logs::Entry> = PerLog {
        server: logs::Entry {
            enabled: true,
            on: true,
        },
        controller: logs::Entry {
            enabled: true,
            on: false,
        },
    };

    fn made(state: &State) -> Menu {
        menu(
            &View {
                state,
                listen: "0.0.0.0:8080".parse().unwrap(),
                reach: &Reach::At("http://192.168.1.20:8080".into()),
                logs: LOGS,
                autostart: Some(false),
            },
            &ENGLISH,
        )
    }

    fn entry(menu: &Menu, item: Item) -> Entry {
        menu.entries().find(|e| e.item == item).unwrap().clone()
    }

    fn enabled(menu: &Menu) -> Vec<Item> {
        menu.entries()
            .filter(|entry| entry.enabled)
            .map(|entry| entry.item)
            .collect()
    }

    fn running(busy: bool) -> State {
        State::Running {
            address: "0.0.0.0:8080".parse().unwrap(),
            busy,
        }
    }

    #[test]
    fn everything_but_the_status_works_while_the_service_runs() {
        let menu = made(&running(false));
        assert_eq!(
            enabled(&menu),
            [
                Item::Open,
                Item::Lan,
                Item::Logs,
                Item::Data,
                Item::Log(Log::Server),
                Item::Log(Log::Controller),
                Item::Autostart,
                Item::Restart,
                Item::Quit
            ]
        );
        assert_eq!(entry(&menu, Item::Status).label, "The service is running");
        assert_eq!(
            entry(&menu, Item::Lan).label,
            "Address for phones: http://192.168.1.20:8080"
        );
        assert_eq!(entry(&menu, Item::Restart).label, "Restart");
        assert_eq!(menu.tooltip, "SlotPilot – The service is running");
        assert!(
            entry(&made(&running(true)), Item::Status)
                .label
                .contains("run is under way")
        );
    }

    #[test]
    fn a_service_started_elsewhere_cannot_be_restarted() {
        let menu = made(&State::External);
        assert!(entry(&menu, Item::Open).enabled);
        assert!(!entry(&menu, Item::Restart).enabled);
        assert!(!entry(&menu, Item::Logs).enabled);
        assert!(entry(&menu, Item::Quit).enabled);
    }

    #[test]
    fn a_service_that_is_down_can_be_started() {
        for state in [State::Stopped, State::Failed(Problem::AddressInUse)] {
            let menu = made(&state);
            let start = entry(&menu, Item::Restart);
            assert!(start.enabled);
            assert_eq!(start.label, "Start the service");
            assert!(!entry(&menu, Item::Open).enabled);
            assert!(!entry(&menu, Item::Lan).enabled);
            assert_eq!(restart_or_start(&state), Request::Start);
        }
        assert_eq!(restart_or_start(&running(true)), Request::Restart);
    }

    #[test]
    fn the_status_says_what_is_wrong() {
        let listen = "0.0.0.0:8080".parse().unwrap();
        let state = State::Failed(Problem::AddressInUse);
        assert_eq!(
            status(&state, listen, &GERMAN),
            "Ein anderes Programm belegt die Adresse 0.0.0.0:8080"
        );
    }

    #[test]
    fn the_logs_show_whether_they_are_on_and_can_be_switched() {
        let menu = made(&running(true));
        let server = entry(&menu, Item::Log(Log::Server));
        assert_eq!((server.enabled, server.checked), (true, Some(true)));
        assert_eq!(server.label, "Server log");
        let controller = entry(&menu, Item::Log(Log::Controller));
        assert_eq!(controller.checked, Some(false));
        assert_eq!(controller.label, "Connector log");

        let disabled = logs::Entry {
            enabled: false,
            on: false,
        };
        let menu = super::menu(
            &View {
                state: &State::External,
                listen: "127.0.0.1:8080".parse().unwrap(),
                reach: &Reach::LocalOnly,
                logs: PerLog {
                    server: disabled,
                    controller: disabled,
                },
                autostart: None,
            },
            &GERMAN,
        );
        for log in [Log::Server, Log::Controller] {
            let entry = entry(&menu, Item::Log(log));
            assert_eq!((entry.enabled, entry.checked), (false, Some(false)));
        }
    }

    #[test]
    fn autostart_shows_whether_it_is_on() {
        let view = |autostart| {
            let menu = menu(
                &View {
                    state: &State::Stopped,
                    listen: "127.0.0.1:8080".parse().unwrap(),
                    reach: &Reach::LocalOnly,
                    logs: LOGS,
                    autostart,
                },
                &ENGLISH,
            );
            let entry = entry(&menu, Item::Autostart);
            (entry.enabled, entry.checked)
        };
        assert_eq!(view(Some(true)), (true, Some(true)));
        assert_eq!(view(Some(false)), (true, Some(false)));
        assert_eq!(view(None), (false, Some(false)));
    }
}
