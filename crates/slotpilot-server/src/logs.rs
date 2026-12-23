//! The service's two logs in files as a whole: the log files
//! (`logging.rs`) and the controller log (`controller_log.rs`). Options
//! switch them on from the start; the program that started the service,
//! such as the tray, switches them while it runs (see `control.rs`).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use slotpilot_control::{Event, Log};

use crate::controller_log::{self, ControllerLog};
use crate::diagnostics_package::LogPlaces;
use crate::logging::FileLog;

/// How often it is looked whether a log could not be written.
const CHECK_EVERY: Duration = Duration::from_secs(1);
/// The folder of the tray's logs in the data folder.
const TRAY_LOGS: &str = "logs";
/// How often old controller logs are looked for.
const DELETE_EVERY: Duration = Duration::from_secs(60 * 60);

#[derive(Clone)]
pub struct Logs {
    pub files: FileLog,
    pub controller: ControllerLog,
    folders: Arc<Folders>,
}

/// Where the logs go.
#[derive(Debug, Default)]
pub struct Folders {
    /// Of the log files, as given with `--log-dir`.
    pub files: Option<PathBuf>,
    /// Of the controller log, as given with `--controller-log`.
    pub controller: Option<PathBuf>,
    /// Of both when switched on later, as the program that started the
    /// service says. Only in this one old controller logs are deleted: a
    /// folder given by hand holds the recordings someone wants to keep.
    pub switched: Option<PathBuf>,
}

impl Logs {
    /// Both off.
    pub fn new(files: FileLog, folders: Folders) -> Logs {
        Logs {
            files,
            controller: ControllerLog::default(),
            folders: Arc::new(folders),
        }
    }

    /// Switches on what the options ask for; what could not be.
    pub fn start(&self) -> Vec<(Log, String)> {
        let asked = [
            (Log::Server, &self.folders.files),
            (Log::Controller, &self.folders.controller),
        ];
        let failed = asked.into_iter().filter_map(|(log, folder)| {
            let error = self.open(log, folder.as_deref()?).err()?;
            Some((log, error))
        });
        failed.collect()
    }

    fn open(&self, log: Log, folder: &Path) -> Result<(), String> {
        match log {
            Log::Server => self.files.switch_on(folder),
            Log::Controller => self
                .controller
                .switch_on(folder, SystemTime::now())
                .map_err(|error| {
                    format!(
                        "cannot start the controller log in {}: {error}",
                        folder.display()
                    )
                }),
        }
    }

    /// Where logs are now, and may be from before, for the diagnostics
    /// package.
    pub fn places(&self, data_dir: &Path) -> LogPlaces {
        let folders = &self.folders;
        // The tray's, also for a service it did not start.
        let of_tray = folders
            .switched
            .clone()
            .unwrap_or_else(|| data_dir.join(TRAY_LOGS));
        let files = self.files.folder().or_else(|| folders.files.clone());
        LogPlaces {
            files: files.or_else(|| Some(of_tray.clone()).filter(|folder| folder.is_dir())),
            controller: self.controller.path(),
            controller_folders: folders
                .controller
                .iter()
                .chain([&of_tray])
                .cloned()
                .collect(),
            errors_folders: std::iter::once(&of_tray)
                .chain(&folders.files)
                .cloned()
                .collect(),
        }
    }

    fn is_on(&self, log: Log) -> bool {
        match log {
            Log::Server => self.files.folder().is_some(),
            Log::Controller => self.controller.is_on(),
        }
    }

    /// Switches a log and says how it is then.
    pub fn switch(&self, log: Log, on: bool) -> Event {
        if !on {
            tracing::info!("the {} is switched off", name(log));
            match log {
                Log::Server => self.files.switch_off(),
                Log::Controller => self.controller.switch_off(),
            }
            return self.event(log, None);
        }
        let own = match log {
            Log::Server => &self.folders.files,
            Log::Controller => &self.folders.controller,
        };
        let opened = match own.as_ref().or(self.folders.switched.as_ref()) {
            Some(folder) => self.open(log, folder),
            None => Err(format!("no folder for the {}", name(log))),
        };
        match &opened {
            Ok(()) => tracing::info!("the {} is switched on", name(log)),
            Err(error) => tracing::error!("{error}"),
        }
        self.event(log, opened.err())
    }

    /// How a log is.
    pub fn event(&self, log: Log, error: Option<String>) -> Event {
        Event::Log {
            log,
            on: self.is_on(log),
            error,
        }
    }

    /// Switches a log that cannot be written any more off, so that it is
    /// not taken for complete; what there is to say about it.
    fn check(&self) -> Vec<Event> {
        let failed = [
            (Log::Server, self.files.take_failure()),
            (Log::Controller, self.controller.take_failure()),
        ];
        let failed = failed.into_iter().filter_map(|(log, error)| {
            let error = error?;
            match log {
                Log::Server => self.files.switch_off(),
                Log::Controller => self.controller.switch_off(),
            }
            tracing::error!("the {} is switched off: {error}", name(log));
            Some(self.event(log, Some(error)))
        });
        failed.collect()
    }

    /// Looks after the logs for the program that switches them, on a
    /// thread of its own: `tell` hears when one cannot be written any
    /// more, and old controller logs are deleted.
    pub fn look_after(&self, tell: impl Fn(&Event) + Send + 'static) {
        let logs = self.clone();
        let spawned = std::thread::Builder::new()
            .name("logs".to_owned())
            .spawn(move || {
                let mut delete_at = Instant::now();
                loop {
                    if let Some(folder) = &logs.folders.switched
                        && delete_at <= Instant::now()
                    {
                        delete_at += DELETE_EVERY;
                        let in_use = logs.controller.path();
                        controller_log::delete_old(folder, SystemTime::now(), in_use.as_deref());
                    }
                    logs.check().iter().for_each(&tell);
                    std::thread::sleep(CHECK_EVERY);
                }
            });
        if let Err(error) = spawned {
            tracing::error!("cannot look after the logs: {error}");
        }
    }
}

fn name(log: Log) -> &'static str {
    match log {
        Log::Server => "server log",
        Log::Controller => "controller log",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn logs(folders: Folders) -> Logs {
        Logs::new(
            FileLog::new(crate::logging::file_filter(None).unwrap()),
            folders,
        )
    }

    fn event(log: Log, on: bool) -> Event {
        Event::Log {
            log,
            on,
            error: None,
        }
    }

    #[test]
    fn both_are_off_until_asked_for() {
        let _turn = crate::logging::blocking_tracing_turn();
        let folder = tempfile::tempdir().unwrap();
        let switched = folder.path().join("logs");
        let logs = logs(Folders {
            switched: Some(switched.clone()),
            ..Folders::default()
        });
        assert_eq!(logs.start(), []);
        for log in [Log::Server, Log::Controller] {
            assert_eq!(logs.event(log, None), event(log, false));
        }
        assert!(!switched.exists());
        for log in [Log::Server, Log::Controller] {
            assert_eq!(logs.switch(log, true), event(log, true));
            assert_eq!(logs.switch(log, true), event(log, true));
        }
        assert_eq!(logs.files.folder(), Some(switched.clone()));
        assert!(logs.controller.path().unwrap().starts_with(&switched));
        for log in [Log::Server, Log::Controller] {
            assert_eq!(logs.switch(log, false), event(log, false));
        }
    }

    #[test]
    fn the_places_of_logs_are_those_in_use_and_the_trays() {
        let _turn = crate::logging::blocking_tracing_turn();
        let data = tempfile::tempdir().unwrap();
        let own = data.path().join("own");
        let of_tray = data.path().join("logs");
        let given = logs(Folders {
            files: Some(own.clone()),
            controller: Some(own.clone()),
            switched: None,
        });
        assert_eq!(given.start(), []);
        let places = given.places(data.path());
        assert_eq!(places.files, Some(own.clone()));
        assert_eq!(places.controller, given.controller.path());
        assert_eq!(places.controller_folders, [own.clone(), of_tray.clone()]);
        assert_eq!(places.errors_folders, [of_tray.clone(), own]);

        let none = logs(Folders::default());
        assert_eq!(none.places(data.path()).files, None);
        assert_eq!(none.places(data.path()).controller, None);
        std::fs::create_dir(&of_tray).unwrap();
        assert_eq!(none.places(data.path()).files, Some(of_tray));
    }

    #[test]
    fn a_folder_given_for_a_log_is_used_again() {
        let _turn = crate::logging::blocking_tracing_turn();
        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join("own");
        let logs = logs(Folders {
            controller: Some(own.clone()),
            switched: Some(folder.path().join("logs")),
            ..Folders::default()
        });
        assert_eq!(logs.start(), []);
        assert!(logs.controller.path().unwrap().starts_with(&own));
        logs.switch(Log::Controller, false);
        logs.switch(Log::Controller, true);
        assert!(logs.controller.path().unwrap().starts_with(&own));
        assert_eq!(logs.files.folder(), None);
    }

    #[test]
    fn a_log_that_cannot_be_opened_says_why() {
        let _turn = crate::logging::blocking_tracing_turn();
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("file");
        std::fs::write(&file, "").unwrap();
        let blocked = logs(Folders {
            files: Some(file.clone()),
            controller: Some(file.clone()),
            switched: None,
        });
        let failed = blocked.start();
        assert_eq!(failed.len(), 2);
        for (log, error) in failed {
            assert!(error.contains(&file.display().to_string()), "{error}");
            let Event::Log {
                on: false,
                error: Some(again),
                ..
            } = blocked.switch(log, true)
            else {
                panic!("{log:?} is on");
            };
            assert_eq!(again, error);
        }
        // Once the obstacle is gone, it can be switched on.
        std::fs::remove_file(&file).unwrap();
        let on = blocked.switch(Log::Controller, true);
        assert_eq!(on, event(Log::Controller, true));

        let nowhere = logs(Folders::default());
        assert!(matches!(
            nowhere.switch(Log::Server, true),
            Event::Log {
                on: false,
                error: Some(_),
                ..
            }
        ));
    }
}
