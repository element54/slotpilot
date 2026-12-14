//! Which of the service's logs are to be written: what the user chose in
//! the menu, kept in a file of the tray in the data folder, and how they
//! really are, as the service says.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use slotpilot_control::Log;

use crate::machine::State;

/// The file, next to what else the tray keeps in its folder.
const FILE: &str = "tray/settings.json";

/// Something for each log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerLog<T> {
    pub server: T,
    pub controller: T,
}

impl<T> PerLog<T> {
    pub fn of(&self, log: Log) -> &T {
        match log {
            Log::Server => &self.server,
            Log::Controller => &self.controller,
        }
    }

    fn of_mut(&mut self, log: Log) -> &mut T {
        match log {
            Log::Server => &mut self.server,
            Log::Controller => &mut self.controller,
        }
    }
}

/// Before anything was chosen.
pub const DEFAULT: PerLog<bool> = PerLog {
    server: true,
    controller: false,
};

/// How a log's entry in the menu looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub enabled: bool,
    pub on: bool,
}

#[derive(Debug)]
pub struct Logs {
    file: PathBuf,
    chosen: PerLog<bool>,
    /// What the service that runs said.
    told: PerLog<Option<bool>>,
}

fn key(log: Log) -> &'static str {
    match log {
        Log::Server => "server_log",
        Log::Controller => "controller_log",
    }
}

impl Logs {
    /// What was chosen before; the defaults for whatever cannot be read.
    pub fn load(data_dir: &Path) -> Logs {
        let file = data_dir.join(FILE);
        let settings = read(&file);
        let chosen = |log| match settings.get(key(log)) {
            Some(Value::Bool(on)) => *on,
            _ => *DEFAULT.of(log),
        };
        Logs {
            chosen: PerLog {
                server: chosen(Log::Server),
                controller: chosen(Log::Controller),
            },
            told: PerLog {
                server: None,
                controller: None,
            },
            file,
        }
    }

    /// What the service is to write from its start.
    pub fn chosen(&self) -> PerLog<bool> {
        self.chosen
    }

    /// Chooses; holds for this run of the tray even if it cannot be kept.
    pub fn choose(&mut self, log: Log, on: bool) -> std::io::Result<()> {
        *self.chosen.of_mut(log) = on;
        let mut settings = read(&self.file);
        for log in [Log::Server, Log::Controller] {
            settings.insert(key(log).to_owned(), Value::Bool(*self.chosen.of(log)));
        }
        write(&self.file, &settings)
    }

    /// The service says how a log is.
    pub fn told(&mut self, log: Log, on: bool) {
        *self.told.of_mut(log) = Some(on);
    }

    /// Another service starts or the one that ran has ended.
    pub fn forget_told(&mut self) {
        self.told = PerLog {
            server: None,
            controller: None,
        };
    }

    /// How the entry of a log looks: as the service says while there is
    /// one, else as it will be with the next start.
    pub fn entry(&self, log: Log, state: &State) -> Entry {
        let (chosen, told) = (*self.chosen.of(log), *self.told.of(log));
        match state {
            // Nobody knows what it writes.
            State::External => Entry {
                enabled: false,
                on: false,
            },
            // One that says nothing about its logs cannot switch them.
            State::Running { .. } => Entry {
                enabled: told.is_some(),
                on: told.unwrap_or(chosen),
            },
            State::Starting => Entry {
                enabled: true,
                on: told.unwrap_or(chosen),
            },
            State::Checking { .. } | State::Stopping { .. } | State::Stopped | State::Failed(_) => {
                Entry {
                    enabled: true,
                    on: chosen,
                }
            }
        }
    }
}

/// What is in the file, nothing if there is none or it is not understood.
fn read(file: &Path) -> Map<String, Value> {
    let text = match std::fs::read(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Map::new(),
        Err(error) => {
            tracing::warn!("cannot read {}: {error}", file.display());
            return Map::new();
        }
    };
    serde_json::from_slice(&text).unwrap_or_else(|error| {
        tracing::warn!("{} is not understood: {error}", file.display());
        Map::new()
    })
}

/// Replaces the file as a whole, so that it is never half written.
fn write(file: &Path, settings: &Map<String, Value>) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("json.new");
    let mut written = std::fs::File::create(&new)?;
    written.write_all(&serde_json::to_vec_pretty(settings)?)?;
    written.sync_all()?;
    drop(written);
    std::fs::rename(&new, file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Then;

    fn file_with(text: &[u8]) -> tempfile::TempDir {
        let data = tempfile::tempdir().unwrap();
        std::fs::create_dir(data.path().join("tray")).unwrap();
        std::fs::write(data.path().join(FILE), text).unwrap();
        data
    }

    fn running() -> State {
        State::Running {
            address: "0.0.0.0:8080".parse().unwrap(),
            busy: true,
        }
    }

    #[test]
    fn what_was_chosen_is_kept() {
        let data = tempfile::tempdir().unwrap();
        let mut logs = Logs::load(data.path());
        assert_eq!(logs.chosen(), DEFAULT);
        assert!(!data.path().join(FILE).exists());
        logs.choose(Log::Controller, true).unwrap();
        logs.choose(Log::Server, false).unwrap();
        let chosen = PerLog {
            server: false,
            controller: true,
        };
        assert_eq!(logs.chosen(), chosen);
        assert_eq!(Logs::load(data.path()).chosen(), chosen);
        let files = std::fs::read_dir(data.path().join("tray")).unwrap();
        assert_eq!(files.count(), 1);
    }

    #[test]
    fn what_is_not_understood_gives_the_defaults() {
        for text in [
            &b""[..],
            b"{\"server_log\": fal",
            b"[1]",
            b"\xff\xfe",
            b"{\"server_log\": \"off\", \"controller_log\": null}",
        ] {
            let data = file_with(text);
            let mut logs = Logs::load(data.path());
            assert_eq!(logs.chosen(), DEFAULT);
            // It can be chosen anew.
            logs.choose(Log::Controller, true).unwrap();
            assert!(Logs::load(data.path()).chosen().controller);
        }
        // Not even a file, and nothing a file could replace.
        let data = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(data.path().join(FILE).join("folder")).unwrap();
        let mut logs = Logs::load(data.path());
        assert_eq!(logs.chosen(), DEFAULT);
        assert!(logs.choose(Log::Controller, true).is_err());
        assert!(logs.chosen().controller);
    }

    #[test]
    fn settings_of_a_later_version_stay() {
        let data = file_with(b"{\"server_log\": false, \"colour\": \"red\"}");
        let mut logs = Logs::load(data.path());
        assert!(!logs.chosen().server);
        logs.choose(Log::Server, true).unwrap();
        let text = std::fs::read_to_string(data.path().join(FILE)).unwrap();
        assert!(text.contains("\"colour\": \"red\""), "{text}");
    }

    #[test]
    fn the_entries_show_what_the_service_says() {
        let data = tempfile::tempdir().unwrap();
        let mut logs = Logs::load(data.path());
        let entry = |logs: &Logs, state: &State| {
            let entry = logs.entry(Log::Server, state);
            (entry.enabled, entry.on)
        };
        assert_eq!(entry(&logs, &State::Starting), (true, true));
        // An earlier version says nothing.
        assert_eq!(entry(&logs, &running()), (false, true));
        // It could not open the file.
        logs.told(Log::Server, false);
        assert_eq!(entry(&logs, &State::Starting), (true, false));
        assert_eq!(entry(&logs, &running()), (true, false));
        // The next start tries again.
        let stopping = State::Stopping {
            then: Then::AsItSays,
            kill_at: None,
        };
        assert_eq!(entry(&logs, &stopping), (true, true));
        assert_eq!(entry(&logs, &State::Stopped), (true, true));
        assert_eq!(entry(&logs, &State::External), (false, false));
        logs.forget_told();
        assert_eq!(entry(&logs, &running()), (false, true));
    }
}
