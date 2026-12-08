//! The log: on the console warnings and errors always, more with `-v`, or
//! what `RUST_LOG` says; with `--log-dir` also in a file per day, as
//! detailed as `--log-level` says.

use std::io::IsTerminal;
use std::path::Path;
use std::str::FromStr;

use tracing::Subscriber;
use tracing::level_filters::LevelFilter;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;

/// The prefix of the targets of SlotPilot's own crates.
const OWN: &str = "slotpilot";
/// How many daily files are kept; older ones are deleted.
pub const KEEP_FILES: usize = 30;

/// What is logged for the number of `-v`: the service's own crates one
/// level more than the libraries it uses, whose details are rarely wanted.
pub fn filter(verbosity: u8) -> Targets {
    let (own, others) = match verbosity {
        0 => (LevelFilter::WARN, LevelFilter::WARN),
        1 => (LevelFilter::INFO, LevelFilter::WARN),
        2 => (LevelFilter::DEBUG, LevelFilter::INFO),
        _ => (LevelFilter::TRACE, LevelFilter::TRACE),
    };
    Targets::new().with_default(others).with_target(OWN, own)
}

/// The filter `RUST_LOG` asks for, if set and readable, e.g.
/// `slotpilot_server=debug,warn`; else the one for `verbosity`. The error
/// says why `RUST_LOG` was not used.
pub fn choose(verbosity: u8, rust_log: Option<&str>) -> (Targets, Option<String>) {
    match rust_log.map(str::trim).filter(|value| !value.is_empty()) {
        None => (filter(verbosity), None),
        Some(value) => match Targets::from_str(value) {
            Ok(targets) => (targets, None),
            Err(error) => (
                filter(verbosity),
                Some(format!("RUST_LOG ignored ({value}): {error}")),
            ),
        },
    }
}

/// What the log file gets: `level` as `--log-level` gave it (a level such
/// as `debug`, or targets such as `info,slotpilot=debug`), or without it
/// everything of SlotPilot and what the libraries say at info.
pub fn file_filter(level: Option<&str>) -> Result<Targets, String> {
    match level {
        None => Ok(Targets::new()
            .with_default(LevelFilter::INFO)
            .with_target(OWN, LevelFilter::TRACE)),
        Some(level) => {
            let level = level.trim();
            let invalid = |error: &dyn std::fmt::Display| {
                format!("--log-level {level} is not a level: {error}")
            };
            // A single word is a level, not a target: catches typos.
            if !level.contains(['=', ',']) {
                let level = LevelFilter::from_str(level).map_err(|error| invalid(&error))?;
                return Ok(Targets::new().with_default(level));
            }
            Targets::from_str(level).map_err(|error| invalid(&error))
        }
    }
}

/// The log files: one per day in a folder, the oldest deleted beyond
/// [`KEEP_FILES`]. Every line is written at once.
pub struct FileLog {
    appender: RollingFileAppender,
    targets: Targets,
}

impl FileLog {
    /// Opens today's file in `folder`, creating the folder if needed.
    pub fn open(folder: &Path, targets: Targets) -> Result<FileLog, String> {
        // Created first: the appender complains while it looks for old
        // files to delete in a folder that does not exist yet.
        std::fs::create_dir_all(folder)
            .map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
        let appender = RollingFileAppender::builder()
            .rotation(Rotation::DAILY)
            .filename_prefix("slotpilot")
            .filename_suffix("log")
            .max_log_files(KEEP_FILES)
            .build(folder)
            .map_err(|error| format!("cannot log to {}: {error}", folder.display()))?;
        Ok(FileLog { appender, targets })
    }

    /// The layer that writes to the files.
    pub fn layer<S>(self) -> Box<dyn Layer<S> + Send + Sync>
    where
        S: Subscriber + for<'a> LookupSpan<'a>,
    {
        tracing_subscriber::fmt::layer()
            .with_writer(self.appender)
            .with_ansi(false)
            .with_filter(self.targets)
            .boxed()
    }
}

/// Starts the log: on the console (stderr), and in `file` if given.
pub fn init(verbosity: u8, file: Option<FileLog>) {
    let rust_log = std::env::var("RUST_LOG").ok();
    let (targets, problem) = choose(verbosity, rust_log.as_deref());
    let console = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .with_filter(targets);
    tracing_subscriber::registry()
        .with(console)
        .with(file.map(FileLog::layer))
        .init();
    if let Some(problem) = problem {
        tracing::warn!("{problem}");
    }
}

#[cfg(test)]
mod tests {
    use tracing::Level;

    use super::*;

    fn shows(targets: &Targets, target: &str, level: Level) -> bool {
        targets.would_enable(target, &level)
    }

    #[test]
    fn warnings_and_errors_are_always_shown() {
        let quiet = filter(0);
        for target in ["slotpilot_server::app", "slotpilot_store", "hyper"] {
            assert!(shows(&quiet, target, Level::ERROR));
            assert!(shows(&quiet, target, Level::WARN));
            assert!(!shows(&quiet, target, Level::INFO));
        }
    }

    #[test]
    fn each_v_shows_more_of_slotpilot_than_of_the_libraries() {
        let one = filter(1);
        assert!(shows(&one, "slotpilot_server::connector", Level::INFO));
        assert!(!shows(&one, "slotpilot_server", Level::DEBUG));
        assert!(!shows(&one, "hyper", Level::INFO));

        let two = filter(2);
        assert!(shows(&two, "slotpilot_store::backup", Level::DEBUG));
        assert!(!shows(&two, "slotpilot_store", Level::TRACE));
        assert!(shows(&two, "hyper", Level::INFO));
        assert!(!shows(&two, "hyper", Level::DEBUG));

        let three = filter(3);
        assert!(shows(&three, "slotpilot_server", Level::TRACE));
        assert!(shows(&three, "hyper", Level::TRACE));
        assert_eq!(filter(9), three);
    }

    #[test]
    fn rust_log_overrides_the_flags() {
        let (targets, problem) = choose(0, Some("slotpilot_server=debug"));
        assert!(problem.is_none());
        assert!(shows(&targets, "slotpilot_server::app", Level::DEBUG));

        let (targets, problem) = choose(1, Some("  "));
        assert!(problem.is_none());
        assert_eq!(targets, filter(1));
    }

    #[test]
    fn the_file_gets_everything_of_slotpilot_unless_told_otherwise() {
        let all = file_filter(None).unwrap();
        assert!(shows(&all, "slotpilot_cc_legacy::shared", Level::TRACE));
        assert!(shows(&all, "hyper", Level::INFO));
        assert!(!shows(&all, "hyper", Level::DEBUG));

        let info = file_filter(Some("info")).unwrap();
        assert!(shows(&info, "slotpilot_server", Level::INFO));
        assert!(!shows(&info, "slotpilot_server", Level::DEBUG));
        let targets = file_filter(Some("warn,slotpilot_server=debug")).unwrap();
        assert!(shows(&targets, "slotpilot_server::app", Level::DEBUG));
        assert!(file_filter(Some("loud")).is_err());
    }

    #[test]
    fn the_file_is_one_per_day_in_the_folder() {
        let folder = tempfile::tempdir().unwrap();
        let file = FileLog::open(folder.path(), file_filter(None).unwrap()).unwrap();
        let subscriber = tracing_subscriber::registry().with(file.layer());
        tracing::subscriber::with_default(subscriber, || {
            tracing::trace!(target: "slotpilot_server::test", "written to the file");
            tracing::debug!(target: "hyper", "left out");
        });
        let names: Vec<String> = std::fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(names[0].starts_with("slotpilot.") && names[0].ends_with(".log"));
        let text = std::fs::read_to_string(folder.path().join(&names[0])).unwrap();
        assert!(text.contains("written to the file"), "{text}");
        assert!(!text.contains("left out"), "{text}");
        // No colour codes in a file.
        assert!(!text.contains('\u{1b}'), "{text}");
    }

    #[test]
    fn an_unreadable_rust_log_falls_back_to_the_flags() {
        let (targets, problem) = choose(1, Some("slotpilot=loud"));
        assert_eq!(targets, filter(1));
        assert!(problem.unwrap().contains("slotpilot=loud"));
    }
}
