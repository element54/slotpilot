//! The log: on the console warnings and errors always, more with `-v`, or
//! what `RUST_LOG` says; with `--log-dir` also in a file per day, as
//! detailed as `--log-level` says, which the program that started the
//! service can switch while it runs (see `control.rs`). The last [`LOG_LINES`] lines the console
//! shows are also kept in memory ([`LogBuffer`]) for the service page.

use std::collections::VecDeque;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock, RwLockWriteGuard};

use slotpilot_core::LockExt;

use tracing::Subscriber;
use tracing::level_filters::LevelFilter;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{Layer, Registry, reload};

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
/// [`KEEP_FILES`]. Every line is written at once. They are switched on and
/// off while the service runs; off, they cost nothing, since nothing is
/// logged for them.
#[derive(Clone)]
pub struct FileLog {
    inner: Arc<FileLogInner>,
}

struct FileLogInner {
    /// What the files get.
    targets: Targets,
    open: RwLock<Option<OpenFiles>>,
    /// The filter of the layer, which lets nothing through while it is
    /// off.
    filter: reload::Handle<Targets, Registry>,
    /// The filter for the layer, until [`FileLog::layer`] takes it.
    made: Mutex<Option<reload::Layer<Targets, Registry>>>,
    /// Why writing failed, until [`FileLog::take_failure`].
    failure: Mutex<Option<String>>,
}

struct OpenFiles {
    folder: PathBuf,
    appender: RollingFileAppender,
    /// Whether a failed write was told; it is told once.
    failed: AtomicBool,
}

impl FileLog {
    /// Files that get what `targets` lets through, once switched on.
    pub fn new(targets: Targets) -> FileLog {
        let (made, filter) = reload::Layer::new(Targets::new());
        FileLog {
            inner: Arc::new(FileLogInner {
                targets,
                open: RwLock::default(),
                filter,
                made: Mutex::new(Some(made)),
                failure: Mutex::default(),
            }),
        }
    }

    /// Opens today's file in `folder`, creating the folder if needed. Does
    /// nothing if the files are on.
    pub fn switch_on(&self, folder: &Path) -> Result<(), String> {
        if self.folder().is_some() {
            return Ok(());
        }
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
        *self.inner.failure.lock_or_recover() = None;
        *self.open_mut() = Some(OpenFiles {
            folder: folder.to_owned(),
            appender,
            failed: AtomicBool::new(false),
        });
        self.let_through(self.inner.targets.clone());
        Ok(())
    }

    /// Closes the file; nothing more is written.
    pub fn switch_off(&self) {
        self.let_through(Targets::new());
        *self.open_mut() = None;
        *self.inner.failure.lock_or_recover() = None;
    }

    /// The folder written to, while the files are on.
    pub fn folder(&self) -> Option<PathBuf> {
        let open = self.inner.open.read().unwrap_or_else(|e| e.into_inner());
        open.as_ref().map(|open| open.folder.clone())
    }

    /// Why the files cannot be written any more, once after it failed.
    pub fn take_failure(&self) -> Option<String> {
        self.inner.failure.lock_or_recover().take()
    }

    fn open_mut(&self) -> RwLockWriteGuard<'_, Option<OpenFiles>> {
        self.inner.open.write().unwrap_or_else(|e| e.into_inner())
    }

    fn let_through(&self, targets: Targets) {
        // Fails only without the layer, so if nothing is logged at all.
        let _ = self.inner.filter.reload(targets);
    }

    /// The layer that writes to the files; there is one.
    pub fn layer(&self) -> Option<Box<dyn Layer<Registry> + Send + Sync>> {
        let filter = self.inner.made.lock_or_recover().take()?;
        let layer = tracing_subscriber::fmt::layer()
            .with_writer(self.clone())
            .with_ansi(false)
            .with_filter(filter);
        Some(layer.boxed())
    }
}

/// Writes to the file that is open, if one is.
pub struct FileWriter(Arc<FileLogInner>);

impl Write for FileWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let open = self.0.open.read().unwrap_or_else(|e| e.into_inner());
        let Some(open) = open.as_ref() else {
            return Ok(bytes.len());
        };
        let written = open.appender.make_writer().write(bytes);
        if let Err(error) = &written
            && !open.failed.swap(true, Ordering::Relaxed)
        {
            // Not logged here, in the middle of logging.
            *self.0.failure.lock_or_recover() = Some(format!(
                "cannot write the log files in {}: {error}",
                open.folder.display()
            ));
        }
        written
    }

    fn flush(&mut self) -> std::io::Result<()> {
        // Every write goes to the file at once.
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for FileLog {
    type Writer = FileWriter;

    fn make_writer(&'a self) -> FileWriter {
        FileWriter(self.inner.clone())
    }
}

/// How many lines [`LogBuffer`] keeps.
pub const LOG_LINES: usize = 200;

/// A line of the log kept in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    /// Counts up with every line, so a reader sees which are new.
    pub seq: u64,
    /// The line as the console shows it, without colours.
    pub text: String,
}

#[derive(Default)]
struct Ring {
    lines: VecDeque<LogLine>,
    next: u64,
}

/// The last [`LOG_LINES`] lines of the log, in memory; shared by the layer
/// that writes them and the service page that reads them.
#[derive(Clone, Default)]
pub struct LogBuffer {
    ring: Arc<Mutex<Ring>>,
}

impl LogBuffer {
    /// The lines kept, the oldest first.
    pub fn lines(&self) -> Vec<LogLine> {
        self.ring.lock_or_recover().lines.iter().cloned().collect()
    }

    /// The lines kept as text, each ended by a line break.
    pub fn text(&self) -> String {
        self.lines()
            .into_iter()
            .flat_map(|line| [line.text, "\n".to_owned()])
            .collect()
    }

    pub(crate) fn push(&self, text: &str) {
        let mut ring = self.ring.lock_or_recover();
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            if ring.lines.len() == LOG_LINES {
                ring.lines.pop_front();
            }
            let seq = ring.next;
            ring.next += 1;
            ring.lines.push_back(LogLine {
                seq,
                text: line.trim_end().to_owned(),
            });
        }
    }

    /// The layer that keeps what `targets` lets through.
    pub fn layer<S>(&self, targets: Targets) -> Box<dyn Layer<S> + Send + Sync>
    where
        S: Subscriber + for<'a> LookupSpan<'a>,
    {
        tracing_subscriber::fmt::layer()
            .with_writer(self.clone())
            .with_ansi(false)
            .with_filter(targets)
            .boxed()
    }
}

/// Collects what is written for one event, kept when it is done.
pub struct BufferWriter {
    buffer: LogBuffer,
    bytes: Vec<u8>,
}

impl Write for BufferWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for BufferWriter {
    fn drop(&mut self) {
        self.buffer.push(&String::from_utf8_lossy(&self.bytes));
    }
}

impl<'a> MakeWriter<'a> for LogBuffer {
    type Writer = BufferWriter;

    fn make_writer(&'a self) -> BufferWriter {
        BufferWriter {
            buffer: self.clone(),
            bytes: Vec::new(),
        }
    }
}

/// Starts the log: on the console (stderr), and in the files of `files`
/// whenever they are on. Gives the buffer that keeps the last lines the
/// console shows.
pub fn init(verbosity: u8, files: Option<&FileLog>) -> LogBuffer {
    let rust_log = std::env::var("RUST_LOG").ok();
    let (targets, problem) = choose(verbosity, rust_log.as_deref());
    let buffer = LogBuffer::default();
    let console = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .with_filter(targets.clone());
    tracing_subscriber::registry()
        .with(files.and_then(FileLog::layer))
        .with(console)
        .with(buffer.layer(targets))
        .init();
    if let Some(problem) = problem {
        tracing::warn!("{problem}");
    }
    buffer
}

/// Tests that put up a subscriber of their own or switch a filter take
/// turns with this ([`tracing_turn`], [`blocking_tracing_turn`]):
/// `tracing` works out which levels and call sites are wanted for every
/// subscriber at once, and two such changes at the same time may leave the
/// older answer in place, so that a test's events go unlogged.
#[cfg(test)]
static TRACING_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Waits for the turn to put up a subscriber or switch a filter.
#[cfg(test)]
pub(crate) async fn tracing_turn() -> tokio::sync::MutexGuard<'static, ()> {
    quiet_elsewhere();
    TRACING_TURN.lock().await
}

/// [`tracing_turn`] outside the runtime.
#[cfg(test)]
pub(crate) fn blocking_tracing_turn() -> tokio::sync::MutexGuard<'static, ()> {
    quiet_elsewhere();
    TRACING_TURN.blocking_lock()
}

/// Puts up, once, a global subscriber that keeps nothing.
///
/// Without any global one, while a single test has a subscriber of its
/// own, `tracing` asks only the subscriber of the thread that reaches a
/// call site first whether it is wanted: a test on another thread, without
/// one, marks it never wanted for every thread, and the test with the
/// subscriber misses its events, e.g. the line of a client connecting when
/// several tests connect at once. With a global one besides, every
/// subscriber put up is asked, and putting up a test's own works out again
/// what every call site reached so far is wanted for.
#[cfg(test)]
fn quiet_elsewhere() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let quiet = tracing::subscriber::NoSubscriber::default();
        let _ = tracing::subscriber::set_global_default(quiet);
    });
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
        assert!(shows(&all, "slotpilot_cc_cockpitxp::shared", Level::TRACE));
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
        let _turn = blocking_tracing_turn();
        let folder = tempfile::tempdir().unwrap();
        let files = FileLog::new(file_filter(None).unwrap());
        files.switch_on(folder.path()).unwrap();
        let subscriber = tracing_subscriber::registry().with(files.layer());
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
    fn the_files_are_switched_while_the_service_logs() {
        let _turn = blocking_tracing_turn();
        let folder = tempfile::tempdir().unwrap();
        let logs = folder.path().join("logs");
        let files = FileLog::new(file_filter(None).unwrap());
        let subscriber = tracing_subscriber::registry().with(files.layer());
        let log = |n: u32| tracing::trace!(target: "slotpilot_server::test", "line {n}");
        let on = || tracing::enabled!(target: "slotpilot_server::test", Level::TRACE);
        tracing::subscriber::with_default(subscriber, || {
            log(1);
            // Off, it is not even put into words.
            assert!(!on());
            assert!(!logs.exists());
            assert_eq!(files.folder(), None);
            files.switch_on(&logs).unwrap();
            assert!(on());
            log(2);
            assert_eq!(files.folder().as_ref(), Some(&logs));
            files.switch_off();
            assert!(!on());
            log(3);
            assert_eq!(files.folder(), None);
            files.switch_on(&logs).unwrap();
            files.switch_on(&logs).unwrap();
            log(4);
        });
        let texts: Vec<String> = std::fs::read_dir(&logs)
            .unwrap()
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect();
        // The same day's file goes on.
        assert_eq!(texts.len(), 1);
        let lines: Vec<&str> = texts[0].lines().collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].ends_with("line 2") && lines[1].ends_with("line 4"));
    }

    #[test]
    fn files_that_cannot_be_opened_stay_off() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("file");
        std::fs::write(&file, "").unwrap();
        let files = FileLog::new(file_filter(None).unwrap());
        let error = files.switch_on(&file).unwrap_err();
        assert!(error.contains(&file.display().to_string()), "{error}");
        assert_eq!(files.folder(), None);
        assert_eq!(files.take_failure(), None);
    }

    #[test]
    fn the_buffer_keeps_the_last_lines_the_console_shows() {
        let _turn = blocking_tracing_turn();
        let buffer = LogBuffer::default();
        let subscriber = tracing_subscriber::registry().with(buffer.layer(filter(0)));
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(target: "slotpilot_server::test", "not on the console");
            for n in 0..LOG_LINES + 5 {
                tracing::warn!(target: "slotpilot_server::test", "line {n}");
            }
        });
        let lines = buffer.lines();
        assert_eq!(lines.len(), LOG_LINES);
        assert!(lines[0].text.ends_with("line 5"), "{}", lines[0].text);
        let last = &lines[LOG_LINES - 1];
        assert!(last.text.contains("WARN"), "{}", last.text);
        assert!(last.text.ends_with(&format!("line {}", LOG_LINES + 4)));
        // Numbered on, so a page sees which are new; no colour codes.
        assert_eq!(last.seq, lines[0].seq + LOG_LINES as u64 - 1);
        assert!(lines.iter().all(|line| !line.text.contains('\u{1b}')));
        assert!(
            lines
                .iter()
                .all(|line| !line.text.contains("not on the console"))
        );
    }

    #[test]
    fn a_message_of_several_lines_is_kept_line_by_line() {
        let _turn = blocking_tracing_turn();
        let buffer = LogBuffer::default();
        let subscriber = tracing_subscriber::registry().with(buffer.layer(filter(0)));
        tracing::subscriber::with_default(subscriber, || {
            tracing::error!(target: "slotpilot_server::test", "first\nsecond");
        });
        let texts: Vec<String> = buffer.lines().into_iter().map(|line| line.text).collect();
        assert_eq!(texts.len(), 2, "{texts:?}");
        assert!(texts[0].ends_with("first"));
        assert_eq!(texts[1], "second");
        assert_eq!(buffer.text(), format!("{}\n{}\n", texts[0], texts[1]));
    }

    #[test]
    fn an_unreadable_rust_log_falls_back_to_the_flags() {
        let (targets, problem) = choose(1, Some("slotpilot=loud"));
        assert_eq!(targets, filter(1));
        assert!(problem.unwrap().contains("slotpilot=loud"));
    }
}
