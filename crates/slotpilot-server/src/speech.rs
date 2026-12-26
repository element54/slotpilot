//! Offline speech output: turns the text of an announcement into a WAV file
//! that the browsers of the displays play. Nothing is played on the service
//! machine.
//!
//! Two engines (`speech_programs.rs`), which a third would join by the same
//! interface (`speech_engine.rs`). Which of them speaks an announcement is
//! up to the speech table (`speech_table.rs`):
//!
//! - **Piper**, if its program is found (`SLOTPILOT_PIPER`, else `piper` in
//!   the `PATH`), for every language with a voice installed: a voice is a
//!   model `<name>.onnx` with its `<name>.onnx.json` in
//!   `<data dir>/voices/<language>/`. The first voice by file name is the
//!   language's default.
//! - **eSpeak NG**, if its program is found (`SLOTPILOT_ESPEAK`, else
//!   `espeak-ng` in the `PATH`), for every language; its voice is the
//!   language code.
//!
//! Programs missing from the `PATH` are also looked for where installers
//! put them (the eSpeak NG folder in `Program Files` on Windows, Homebrew
//! on macOS).
//!
//! Each engine gets the text as it is shown and writes it for itself as it
//! needs it: Piper gets words it reads wrong written as they sound
//! (`pronunciation.rs`).
//!
//! Results are cached in `<data dir>/speech-cache/`, named by a hash of
//! engine, voice, language and the text as the engine wrote it, and served
//! from there; the cache
//! survives a restart and keeps the files asked for most lately. Speech
//! that is said once (a lap time) goes to `once/` in it instead, which
//! keeps only the newest few, so displays asking for the same at the same
//! time still share one synthesis. The endpoint is
//! public and the service may run on a Raspberry Pi, so texts are short and
//! each engine makes one at a time, with few others waiting
//! (`speech_queue.rs`).

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use sha2::{Digest, Sha256};
use slotpilot_core::LockExt;
use slotpilot_store::speech_entries::is_speech_language;

use crate::bytes::hex;
use crate::speech_engine::{Engine, SpeechEngine, Utterance, Voice};
use crate::speech_programs::{EspeakNg, Piper, ProcessRunner, Pronunciations, Runner, locate};
use crate::speech_queue::{Caller, Order, Parts, Patience, Queue};

/// The longest text spoken, in characters.
pub const MAX_TEXT_CHARS: usize = 200;
/// Announcements an engine speaks or has waiting at most; more are refused
/// as busy.
const MAX_PENDING: usize = 8;
/// How long one synthesis may take before the engine is stopped. Piper on a
/// Raspberry Pi loads its model first, which takes a few seconds.
const SYNTHESIS_TIMEOUT: Duration = Duration::from_secs(30);
/// How many files the cache keeps; the oldest go first.
const MAX_CACHE_FILES: usize = 2_000;
/// How many files of speech said once are kept.
const MAX_ONCE_FILES: usize = 50;
/// The folder of speech said once, in the cache folder.
const ONCE_FOLDER: &str = "once";
/// The folder a probe is written to, in the cache folder.
const PROBE_FOLDER: &str = "probe";
/// What a probe says, about as long as a lap time with a name. Digits are
/// read in every language.
pub const PROBE_TEXT: &str = "SlotPilot: 1, 2, 3, 4, 5";
/// How long a firm probe waits for its turn: longer than the run before it
/// can take.
const PROBE_TURN: Duration = Duration::from_secs(60);
/// The folder of speech prepared ahead, in the cache folder.
pub const PREPARED_FOLDER: &str = "prepared";
/// The folder of the Piper voices in the data folder.
pub const VOICES_FOLDER: &str = "voices";
/// The folder of the cached speech in the data folder.
pub const CACHE_FOLDER: &str = "speech-cache";

/// Where a synthesis is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// In the cache, for the next time.
    Cache,
    /// Only for a short while: it is said once, e.g. a lap time.
    Once,
    /// Prepared ahead for the drivers on the track; kept until it is no
    /// longer wanted, apart from the cache's limit.
    Prepared,
    /// In the cache like [`Keep::Cache`], but made in the background: it
    /// came too late, and may be said again.
    Later,
    /// Not at all: the service finds out whether the engine speaks
    /// ([`Speech::probe`]). A `firm` one no longer gives way to
    /// announcements.
    Probe { firm: bool },
}

impl Keep {
    /// Whether somebody waits to hear it. If not, it gives way to those.
    pub fn is_announcement(self) -> bool {
        match self {
            Keep::Cache | Keep::Once => true,
            Keep::Prepared | Keep::Later | Keep::Probe { .. } => false,
        }
    }

    pub fn is_probe(self) -> bool {
        matches!(self, Keep::Probe { .. })
    }
}

/// How much the cache holds, apart from speech said once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct CacheSize {
    pub files: u64,
    pub bytes: u64,
}

/// Why no speech came out.
#[derive(Debug)]
pub enum SpeechError {
    /// The language is not a language code such as `de`.
    BadLanguage,
    /// Nothing to say.
    EmptyText,
    TooLong,
    /// No engine can speak this language, or not the one asked.
    Unavailable,
    /// The speech table has no entry of the service with that id switched
    /// on.
    UnknownEntry,
    /// Too many announcements wait already.
    Busy,
    /// Speech prepared ahead gave way to an announcement; to be tried again.
    /// Announcements never get this.
    Interrupted,
    /// Whoever asked has gone.
    Gone {
        /// Others who ask an entry still wait for the same text.
        others: bool,
        /// How long the engine worked for the announcements of this text
        /// that nobody waits for any more; told once, and nothing if
        /// somebody was told already how the engine did.
        worked: Duration,
    },
    /// The engine failed or took too long.
    Failed(Failure),
}

/// Speech that is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spoken {
    pub path: PathBuf,
    /// How long the engine took; nothing for speech that was there already.
    pub took: Duration,
    /// Whether this request is the one to tell how the engine did: of all
    /// the announcements for an entry that share a run of the engine, the
    /// first to learn how it went. Never for speech that was there already.
    pub reports: bool,
}

impl Spoken {
    /// Speech that was there already.
    pub fn there(path: PathBuf) -> Self {
        Spoken {
            path,
            took: Duration::ZERO,
            reports: false,
        }
    }
}

/// What a probe found out ([`Speech::probe`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probed {
    /// The engine spoke within its time.
    Speaks,
    /// It failed or took too long, as the message says.
    Fails(String),
    /// It could not be tried.
    Unknown,
}

/// Why an engine did not speak.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub reason: FailureReason,
    pub message: String,
    /// As [`Spoken::reports`]; not either if the time was up while others
    /// were before it, which is not the engine's fault.
    pub reports: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureReason {
    /// Not done in time.
    Timeout,
    /// The engine failed.
    Error,
    /// It failed so often lately that it was not asked.
    Paused,
}

impl FailureReason {
    /// Its name in the API.
    pub fn name(self) -> &'static str {
        match self {
            FailureReason::Timeout => "timeout",
            FailureReason::Error => "error",
            FailureReason::Paused => "paused",
        }
    }
}

/// A failure around the engine, nothing it is to blame for.
impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Failure {
            reason: FailureReason::Error,
            message: error.to_string(),
            reports: false,
        }
    }
}

impl fmt::Display for SpeechError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpeechError::BadLanguage => write!(f, "not a language code"),
            SpeechError::EmptyText => write!(f, "nothing to say"),
            SpeechError::TooLong => write!(f, "the text is too long"),
            SpeechError::Unavailable => write!(f, "no speech engine for this language"),
            SpeechError::UnknownEntry => write!(f, "no such speech entry"),
            SpeechError::Busy => write!(f, "too many announcements waiting"),
            SpeechError::Interrupted => write!(f, "an announcement came first"),
            SpeechError::Gone { .. } => write!(f, "given up before it was spoken"),
            SpeechError::Failed(failure) => {
                write!(f, "speech synthesis failed: {}", failure.message)
            }
        }
    }
}

/// The text as spoken: control characters and runs of whitespace become
/// one space; at most [`MAX_TEXT_CHARS`] characters.
fn clean_text(text: &str) -> Result<String, SpeechError> {
    let cleaned = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.is_empty() {
        return Err(SpeechError::EmptyText);
    }
    if cleaned.chars().count() > MAX_TEXT_CHARS {
        return Err(SpeechError::TooLong);
    }
    Ok(cleaned)
}

/// The text as spoken, if `language` is a language code and there is
/// something to say.
pub fn checked(language: &str, text: &str) -> Result<String, SpeechError> {
    if !is_speech_language(language) {
        return Err(SpeechError::BadLanguage);
    }
    clean_text(text)
}

/// The name of the cached file of a synthesis; `written` is
/// [`Utterance::written`].
fn cache_key(engine: Engine, voice: &str, language: &str, written: &str) -> String {
    let mut hash = Sha256::new();
    for part in [engine.name(), voice, language, written] {
        hash.update(part.as_bytes());
        // A separator that no part contains, so parts cannot run together.
        hash.update([0]);
    }
    hex(&hash.finalize())
}

/// Speech synthesis with a cache, shared by all requests.
#[derive(Clone)]
pub struct Speech {
    inner: Arc<Inner>,
}

struct Inner {
    /// In the order of preference.
    engines: Vec<Slot>,
    voices_dir: PathBuf,
    cache_dir: PathBuf,
    /// Piper's.
    pronunciations: Arc<OnceLock<Pronunciations>>,
    /// The files being written.
    parts: Arc<Parts>,
    /// Held while the cache is cleared.
    clearing: Mutex<()>,
    /// Counts how often the cache was cleared.
    voices_revision: AtomicU64,
    /// Told after that.
    on_voices_changed: OnceLock<Box<dyn Fn() + Send + Sync>>,
    max_pending: usize,
    max_cache_files: usize,
    max_once_files: usize,
    timeout: Duration,
}

/// An engine with its own queue: a slow one does not hold up the others.
struct Slot {
    engine: Box<dyn SpeechEngine>,
    queue: Arc<Queue>,
}

impl Speech {
    /// Speech with the engines installed on this machine, voices and cache
    /// in `data_dir`.
    pub fn detect(data_dir: &Path) -> Self {
        Self::new(
            locate("SLOTPILOT_PIPER", "piper"),
            locate("SLOTPILOT_ESPEAK", "espeak-ng"),
            data_dir,
            Box::new(ProcessRunner),
        )
    }

    pub fn new(
        piper: Option<PathBuf>,
        espeak: Option<PathBuf>,
        data_dir: &Path,
        runner: Box<dyn Runner>,
    ) -> Self {
        let runner: Arc<dyn Runner> = Arc::from(runner);
        let pronunciations = Arc::default();
        let piper = Piper {
            program: piper,
            voices_dir: data_dir.join(VOICES_FOLDER),
            pronunciations: Arc::clone(&pronunciations),
            runner: runner.clone(),
        };
        let espeak = EspeakNg {
            program: espeak,
            runner,
        };
        Self::with_engines(
            vec![Box::new(piper), Box::new(espeak)],
            pronunciations,
            data_dir,
        )
    }

    /// With `engines`, the one to prefer first.
    fn with_engines(
        engines: Vec<Box<dyn SpeechEngine>>,
        pronunciations: Arc<OnceLock<Pronunciations>>,
        data_dir: &Path,
    ) -> Self {
        let engines = engines
            .into_iter()
            .map(|engine| Slot {
                engine,
                queue: Queue::new(),
            })
            .collect();
        Self {
            inner: Arc::new(Inner {
                engines,
                voices_dir: data_dir.join(VOICES_FOLDER),
                cache_dir: data_dir.join(CACHE_FOLDER),
                pronunciations,
                parts: Arc::default(),
                clearing: Mutex::new(()),
                voices_revision: AtomicU64::new(0),
                on_voices_changed: OnceLock::new(),
                max_pending: MAX_PENDING,
                max_cache_files: MAX_CACHE_FILES,
                max_once_files: MAX_ONCE_FILES,
                timeout: SYNTHESIS_TIMEOUT,
            }),
        }
    }

    #[cfg(test)]
    pub fn with_limits(self, max_pending: usize, max_cache_files: usize) -> Self {
        let inner = Arc::into_inner(self.inner).expect("not shared yet");
        Self {
            inner: Arc::new(Inner {
                max_pending,
                max_cache_files,
                ..inner
            }),
        }
    }

    #[cfg(test)]
    fn with_once_limit(self, max_once_files: usize) -> Self {
        let inner = Arc::into_inner(self.inner).expect("not shared yet");
        Self {
            inner: Arc::new(Inner {
                max_once_files,
                ..inner
            }),
        }
    }

    fn slot(&self, engine: Engine) -> Option<&Slot> {
        let mut engines = self.inner.engines.iter();
        engines.find(|slot| slot.engine.engine() == engine)
    }

    /// Asks `source` from now on how Piper pronounces words; only the first
    /// source given counts.
    pub fn pronounce_by(
        &self,
        source: impl Fn() -> BTreeMap<String, BTreeMap<String, String>> + Send + Sync + 'static,
    ) {
        let _ = self.inner.pronunciations.set(Box::new(source));
    }

    /// How much the cache holds, apart from speech said once.
    pub fn cache_size(&self) -> CacheSize {
        let Ok(entries) = fs::read_dir(&self.inner.cache_dir) else {
            return CacheSize::default();
        };
        entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension() == Some(OsStr::new("wav")))
            .filter_map(|entry| entry.metadata().ok())
            .fold(CacheSize::default(), |size, meta| CacheSize {
                files: size.files + 1,
                bytes: size.bytes + meta.len(),
            })
    }

    /// The folder of the Piper voices.
    pub fn voices_dir(&self) -> &Path {
        &self.inner.voices_dir
    }

    /// Throws the cached speech away, e.g. once a voice was installed or
    /// removed: a voice of the same name may speak differently now. Waits
    /// for the syntheses under way; none begins meanwhile.
    pub fn forget_cache(&self) {
        {
            let _clearing = self.inner.clearing.lock_or_recover();
            let engines = self.inner.engines.iter();
            let _holds: Vec<_> = engines.map(|slot| slot.queue.hold()).collect();
            match fs::remove_dir_all(&self.inner.cache_dir) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => tracing::warn!("cannot clear the speech cache: {error}"),
            }
            self.inner.voices_revision.fetch_add(1, Ordering::SeqCst);
        }
        if let Some(listener) = self.inner.on_voices_changed.get() {
            listener();
        }
    }

    /// Calls `listener` from now on when the voices may be others
    /// ([`forget_cache`](Self::forget_cache)); only the first listener given
    /// counts.
    pub fn on_voices_changed(&self, listener: impl Fn() + Send + Sync + 'static) {
        let _ = self.inner.on_voices_changed.set(Box::new(listener));
    }

    /// Stops the engines at work for good, waiting for their end at most
    /// `limit`: the service ends, and what they run would go on without it.
    pub fn close(&self, limit: Duration) {
        let until = Instant::now() + limit;
        for slot in &self.inner.engines {
            slot.queue.close(until);
        }
    }

    /// Changes whenever a voice was installed or removed, and when the cache
    /// was cleared otherwise ([`forget_cache`](Self::forget_cache)).
    pub fn voices_revision(&self) -> u64 {
        self.inner.voices_revision.load(Ordering::SeqCst)
    }

    /// Whether Piper and eSpeak NG were found.
    pub fn engines(&self) -> (bool, bool) {
        let ready = |engine| self.slot(engine).is_some_and(|slot| slot.engine.ready());
        (ready(Engine::Piper), ready(Engine::EspeakNg))
    }

    /// A line for the start-up log: which engines speak.
    pub fn describe(&self) -> String {
        let engines = self.inner.engines.iter();
        let engines: Vec<_> = engines.map(|slot| slot.engine.describe()).collect();
        format!(
            "{}; voices in {}",
            engines.join(", "),
            self.inner.voices_dir.display()
        )
    }

    /// Every voice that can speak now, those of the engine to prefer first:
    /// the Piper voices by language and file name, then eSpeak NG.
    pub fn voices(&self) -> Vec<Voice> {
        let engines = self.inner.engines.iter();
        engines.flat_map(|slot| slot.engine.voices()).collect()
    }

    /// The voice that speaks `language`: `requested` if it can, else the
    /// language's default.
    pub fn choose(&self, language: &str, requested: Option<&str>) -> Option<Voice> {
        let mut usable = self
            .voices()
            .into_iter()
            .filter(|voice| voice.speaks(language))
            .peekable();
        let first = usable.peek().cloned();
        usable
            .find(|voice| Some(voice.id.as_str()) == requested)
            .or(first)
    }

    /// The WAV file that says `text` in `language`, by the voice
    /// [`choose`](Self::choose) finds, from the cache or made now and
    /// cached. Blocks while an engine runs.
    #[cfg(test)]
    pub fn synthesize(
        &self,
        language: &str,
        voice: Option<&str>,
        text: &str,
    ) -> Result<PathBuf, SpeechError> {
        let text = checked(language, text)?;
        let voice = self
            .choose(language, voice)
            .ok_or(SpeechError::Unavailable)?;
        self.synthesize_as(&voice, language, &text, Keep::Cache)
    }

    /// `text` in `language` spoken by just this `voice`, kept as `keep`
    /// says, with the [`usual_patience`](Self::usual_patience).
    pub fn synthesize_as(
        &self,
        voice: &Voice,
        language: &str,
        text: &str,
        keep: Keep,
    ) -> Result<PathBuf, SpeechError> {
        self.synthesize_voice(voice, language, text, keep, self.usual_patience(), None)
            .map(|spoken| spoken.path)
    }

    /// Waits for its turn however long that takes, then for the engine up to
    /// its usual limit.
    pub fn usual_patience(&self) -> Patience {
        Patience::Engine(self.inner.timeout)
    }

    /// As [`synthesize_as`](Self::synthesize_as), waiting no longer than
    /// `patience`, nor once `caller` has gone.
    pub fn synthesize_voice(
        &self,
        voice: &Voice,
        language: &str,
        text: &str,
        keep: Keep,
        patience: Patience,
        caller: Option<&Caller>,
    ) -> Result<Spoken, SpeechError> {
        if let Some(path) = self.finished(voice, language, text, keep)? {
            return Ok(Spoken::there(path));
        }
        let order = self.order(voice, language, text, keep)?;
        self.slot(voice.engine)
            .ok_or(SpeechError::Unavailable)?
            .queue
            .make(order, patience, caller, self.inner.max_pending)
    }

    /// Finds out whether `voice` speaks `language` within `limit`, by having
    /// the engine say [`PROBE_TEXT`]. Only the time of the engine counts.
    ///
    /// It first waits up to `limit` for a moment without announcements, and
    /// gives way to one that comes meanwhile. After that it takes its turn
    /// before those that wait and is not stopped by them: laps may follow
    /// each other so fast that there never is such a moment.
    pub fn probe(&self, voice: &Voice, language: &str, limit: Duration) -> Probed {
        for firm in [false, true] {
            let wait = if firm { PROBE_TURN } else { limit };
            let patience = Patience::Turn { wait, limit };
            let keep = Keep::Probe { firm };
            match self.synthesize_voice(voice, language, PROBE_TEXT, keep, patience, None) {
                Ok(_) => return Probed::Speaks,
                Err(SpeechError::Failed(failure)) if failure.reports => {
                    return Probed::Fails(failure.message);
                }
                Err(SpeechError::Failed(_) | SpeechError::Interrupted) => {}
                Err(_) => return Probed::Unknown,
            }
        }
        Probed::Unknown
    }

    /// The speech if it is there already; then it is kept longer.
    pub fn finished(
        &self,
        voice: &Voice,
        language: &str,
        text: &str,
        keep: Keep,
    ) -> Result<Option<PathBuf>, SpeechError> {
        let order = self.order(voice, language, text, keep)?;
        let path = order.finished();
        if path.as_ref() == Some(&order.path) {
            touch(&order.path);
        }
        Ok(path)
    }

    /// What the engine of `voice` has to do to speak `text`, and where the
    /// speech is once done ([`Order::finished`]).
    fn order(
        &self,
        voice: &Voice,
        language: &str,
        text: &str,
        keep: Keep,
    ) -> Result<Order, SpeechError> {
        let text = checked(language, text)?;
        let (utterance, key) = self
            .utterance(voice, language, &text)
            .ok_or(SpeechError::Unavailable)?;
        let inner = &self.inner;
        let (dir, limit) = match keep {
            Keep::Cache | Keep::Later => (inner.cache_dir.clone(), Some(inner.max_cache_files)),
            Keep::Once => (
                inner.cache_dir.join(ONCE_FOLDER),
                Some(inner.max_once_files),
            ),
            Keep::Prepared => (self.prepared_dir(), None),
            Keep::Probe { .. } => (inner.cache_dir.join(PROBE_FOLDER), None),
        };
        Ok(Order {
            engine: voice.engine,
            utterance,
            part: dir.join(format!("{key}.part")),
            parts: inner.parts.clone(),
            path: dir.join(format!("{key}.wav")),
            prepared: self.prepared_path(&key),
            keep,
            limit,
        })
    }

    /// `text` for the engine of `voice`, with the key of the cached file.
    fn utterance(&self, voice: &Voice, language: &str, text: &str) -> Option<(Utterance, String)> {
        let engine = &self.slot(voice.engine)?.engine;
        let utterance = engine.utterance(voice, language, text)?;
        let key = cache_key(voice.engine, &voice.id, language, &utterance.written);
        Some((utterance, key))
    }

    /// Where speech prepared ahead with cache key `key` is.
    fn prepared_path(&self, key: &str) -> PathBuf {
        self.inner
            .cache_dir
            .join(PREPARED_FOLDER)
            .join(format!("{key}.wav"))
    }

    /// The file name that `text` in `language` by `voice` would have when
    /// prepared, and whether it is there; `None` if it cannot be spoken.
    pub fn prepared_file(
        &self,
        voice: &Voice,
        language: &str,
        text: &str,
    ) -> Option<(String, bool)> {
        let text = checked(language, text).ok()?;
        let (_, key) = self.utterance(voice, language, &text)?;
        let exists = self.prepared_path(&key).is_file();
        Some((format!("{key}.wav"), exists))
    }

    /// Whether no announcement waits to be spoken, so work done ahead may
    /// run.
    pub fn idle(&self) -> bool {
        let mut engines = self.inner.engines.iter();
        engines.all(|slot| slot.queue.announcements() == 0)
    }

    /// The announcements waiting for `engine`.
    #[cfg(test)]
    pub fn announcements(&self, engine: Engine) -> usize {
        self.slot(engine).unwrap().queue.announcements()
    }

    /// The runs `engine` has not done yet, of any kind.
    #[cfg(test)]
    pub fn waiting(&self, engine: Engine) -> usize {
        self.slot(engine).unwrap().queue.waiting()
    }

    /// Whether `engine` is kept from beginning anything.
    #[cfg(test)]
    pub fn held(&self, engine: Engine) -> bool {
        self.slot(engine).unwrap().queue.is_held()
    }

    /// The folder of speech prepared ahead.
    pub fn prepared_dir(&self) -> PathBuf {
        self.inner.cache_dir.join(PREPARED_FOLDER)
    }
}

/// Marks a cached file as asked for now, so the cache keeps it longer.
fn touch(path: &Path) {
    let _ = File::options()
        .append(true)
        .open(path)
        .and_then(|file| file.set_modified(SystemTime::now()));
}

/// Deletes the WAV files in `dir` beyond `limit`, those asked for longest
/// ago first, and what an engine left half-written when the service ended.
pub(crate) fn prune(dir: &Path, limit: usize, parts: &Parts) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.extension() == Some(OsStr::new("part")) {
            parts.delete_left_behind(&path);
        } else if path.extension() == Some(OsStr::new("wav"))
            && let Ok(modified) = entry.metadata().and_then(|meta| meta.modified())
        {
            files.push((modified, path));
        }
    }
    if files.len() <= limit {
        return;
    }
    files.sort();
    let excess = files.len() - limit;
    for (_, path) in files.into_iter().take(excess) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
pub mod tests {
    use std::sync::mpsc;

    use tempfile::TempDir;

    use super::*;
    use crate::speech_engine::Stop;
    use crate::speech_programs::{ESPEAK_VOICE, Job, find_program};

    /// A runner that writes a fake WAV file and records every job.
    #[derive(Default)]
    pub struct FakeRunner {
        pub jobs: Arc<Mutex<Vec<Job>>>,
        /// Fails every run.
        pub fail: bool,
    }

    impl Runner for FakeRunner {
        fn run(&self, job: &Job, _stop: &Stop) -> io::Result<()> {
            self.jobs.lock().unwrap().push(job.clone());
            if self.fail {
                return Err(io::Error::other("fake failure"));
            }
            fs::write(&job.output, format!("RIFF {}", job.stdin))
        }
    }

    /// A runner that waits for a signal before it writes.
    struct BlockingRunner(Mutex<mpsc::Receiver<()>>, mpsc::Sender<()>);

    impl Runner for BlockingRunner {
        fn run(&self, job: &Job, _stop: &Stop) -> io::Result<()> {
            self.1.send(()).unwrap();
            self.0.lock().unwrap().recv().unwrap();
            fs::write(&job.output, "RIFF")
        }
    }

    /// Waits until `condition` holds.
    pub fn until(condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(60);
        while !condition() {
            assert!(Instant::now() < deadline, "waited too long");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// One run of a [`step_speech`], which goes on as long as the test
    /// wants. Dropped, it fails.
    pub struct Step {
        pub job: Job,
        pub stop: Arc<Stop>,
        /// Whether to succeed.
        end: mpsc::Sender<bool>,
        /// Closed once the run is over.
        over: mpsc::Receiver<()>,
    }

    impl Step {
        pub fn succeed(self) {
            self.end.send(true).unwrap();
        }

        pub fn fail(self) {
            self.end.send(false).unwrap();
        }

        pub fn wait_until_stopped(&self) {
            let over = self.over.recv_timeout(Duration::from_secs(60));
            assert_eq!(over, Err(mpsc::RecvTimeoutError::Disconnected));
            assert!(self.stop.is_set());
        }
    }

    /// The runs of a [`step_speech`] as they begin.
    pub struct Steps(mpsc::Receiver<Step>);

    impl Steps {
        pub fn next(&self) -> Step {
            self.0
                .recv_timeout(Duration::from_secs(60))
                .expect("an engine runs")
        }

        /// The next run if one has begun already.
        pub fn begun(&self) -> Option<Step> {
            self.0.try_recv().ok()
        }

        /// Whether every run that began was taken.
        pub fn none_left(&self) -> bool {
            self.0.try_recv().is_err()
        }
    }

    /// Hands every run to the test. Unless it succeeds it leaves a file
    /// written in part, as a program that is stopped does.
    struct StepRunner(Mutex<mpsc::Sender<Step>>);

    impl Runner for StepRunner {
        fn run(&self, job: &Job, stop: &Stop) -> io::Result<()> {
            fs::write(&job.output, "RI").unwrap();
            let (end, ended) = mpsc::channel();
            let (_running, over) = mpsc::channel();
            let seen = Arc::new(Stop::default());
            let step = Step {
                job: job.clone(),
                stop: seen.clone(),
                end,
                over,
            };
            let _ = self.0.lock_or_recover().send(step);
            loop {
                if stop.is_set() {
                    seen.set();
                    return Err(io::ErrorKind::Interrupted.into());
                }
                match ended.recv_timeout(Duration::from_millis(2)) {
                    Ok(true) => return fs::write(&job.output, format!("RIFF {}", job.stdin)),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    _ => return Err(io::Error::other("fake failure")),
                }
            }
        }
    }

    /// Speech with fake engines whose runs the test ends one by one.
    pub fn step_speech(piper: bool, espeak: bool) -> (Speech, Steps, TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let (sender, steps) = mpsc::channel();
        let speech = Speech::new(
            piper.then(|| PathBuf::from("/opt/piper/piper")),
            espeak.then(|| PathBuf::from("/usr/bin/espeak-ng")),
            folder.path(),
            Box::new(StepRunner(Mutex::new(sender))),
        );
        (speech, Steps(steps), folder)
    }

    /// `text` in `language` said by its default voice and kept as `keep`
    /// says.
    pub fn say(speech: &Speech, language: &str, text: &str, keep: Keep) -> PathBuf {
        let voice = speech.choose(language, None).unwrap();
        speech.synthesize_as(&voice, language, text, keep).unwrap()
    }

    pub fn add_voice(data_dir: &Path, language: &str, name: &str) {
        let dir = data_dir.join(VOICES_FOLDER).join(language);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{name}.onnx")), "model").unwrap();
        fs::write(dir.join(format!("{name}.onnx.json")), "{}").unwrap();
    }

    /// Speech with fake engines at made-up paths.
    pub fn speech(piper: bool, espeak: bool) -> (Speech, Arc<Mutex<Vec<Job>>>, TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let runner = FakeRunner::default();
        let jobs = runner.jobs.clone();
        let speech = Speech::new(
            piper.then(|| PathBuf::from("/opt/piper/piper")),
            espeak.then(|| PathBuf::from("/usr/bin/espeak-ng")),
            folder.path(),
            Box::new(runner),
        );
        (speech, jobs, folder)
    }

    fn ids(voices: &[Voice]) -> Vec<&str> {
        voices.iter().map(|voice| voice.id.as_str()).collect()
    }

    #[test]
    fn piper_voices_need_a_model_and_its_config_in_a_language_folder() {
        let (speech, _, folder) = speech(true, false);
        add_voice(folder.path(), "de", "de_DE-thorsten-medium");
        add_voice(folder.path(), "de", "de_DE-eva_k-x_low");
        add_voice(folder.path(), "en", "en_GB-alan-low");
        add_voice(folder.path(), "German", "ignored");
        let lonely = folder.path().join(VOICES_FOLDER).join("de");
        fs::write(lonely.join("no-config.onnx"), "model").unwrap();
        let voices = speech.voices();
        assert_eq!(
            ids(&voices),
            [
                "de_DE-eva_k-x_low",
                "de_DE-thorsten-medium",
                "en_GB-alan-low"
            ]
        );
        assert_eq!(voices[0].language.as_deref(), Some("de"));
        assert_eq!(
            voices[0].model.as_deref(),
            Some(lonely.join("de_DE-eva_k-x_low.onnx").as_path())
        );
    }

    #[test]
    fn piper_voices_count_only_with_piper_and_espeak_speaks_every_language() {
        let (speech, _, folder) = speech(false, true);
        add_voice(folder.path(), "de", "de_DE-thorsten-medium");
        let voices = speech.voices();
        assert_eq!(ids(&voices), [ESPEAK_VOICE]);
        assert_eq!(voices[0].language, None);
        assert_eq!(voices[0].engine, Engine::EspeakNg);

        let (speech, _, _folder) = super::tests::speech(false, false);
        assert!(speech.voices().is_empty());
    }

    #[test]
    fn the_voice_is_chosen_per_language_with_espeak_as_fallback() {
        let (speech, _, folder) = speech(true, true);
        add_voice(folder.path(), "de", "de_DE-b");
        add_voice(folder.path(), "de", "de_DE-a");
        let chosen = |language: &str, voice: Option<&str>| {
            speech.choose(language, voice).map(|voice| voice.id)
        };
        // The first by name is the default.
        assert_eq!(chosen("de", None).as_deref(), Some("de_DE-a"));
        assert_eq!(chosen("de", Some("de_DE-b")).as_deref(), Some("de_DE-b"));
        assert_eq!(
            chosen("de", Some(ESPEAK_VOICE)).as_deref(),
            Some(ESPEAK_VOICE)
        );
        // A voice that is gone, or of another language, falls back.
        assert_eq!(chosen("de", Some("removed")).as_deref(), Some("de_DE-a"));
        assert_eq!(chosen("en", Some("de_DE-b")).as_deref(), Some(ESPEAK_VOICE));
        assert_eq!(chosen("en", None).as_deref(), Some(ESPEAK_VOICE));

        let (speech, _, folder) = super::tests::speech(true, false);
        add_voice(folder.path(), "de", "de_DE-a");
        assert_eq!(speech.choose("en", None), None);
    }

    #[test]
    fn texts_are_cleaned_and_limited() {
        assert_eq!(
            clean_text("  Start!\n\tGo\u{7}go ").unwrap(),
            "Start! Go go"
        );
        assert!(matches!(clean_text(" \n "), Err(SpeechError::EmptyText)));
        assert!(clean_text(&"ä".repeat(MAX_TEXT_CHARS)).is_ok());
        assert!(matches!(
            clean_text(&"ä".repeat(MAX_TEXT_CHARS + 1)),
            Err(SpeechError::TooLong)
        ));
    }

    #[test]
    fn the_cache_key_depends_on_every_part() {
        let key = cache_key(Engine::Piper, "v", "de", "Start");
        // As it always was, so the files of earlier versions stay valid.
        assert_eq!(
            key,
            "04e10faf4a01aec887a86cb5072555d2b2108ac68f7b93326f0f77fe13358c94"
        );
        assert_eq!(key, cache_key(Engine::Piper, "v", "de", "Start"));
        for other in [
            cache_key(Engine::EspeakNg, "v", "de", "Start"),
            cache_key(Engine::Piper, "w", "de", "Start"),
            cache_key(Engine::Piper, "v", "en", "Start"),
            cache_key(Engine::Piper, "v", "de", "Start!"),
            cache_key(Engine::Piper, "vd", "e", "Start"),
        ] {
            assert_ne!(key, other);
        }
    }

    #[test]
    fn a_synthesis_is_cached_and_served_again() {
        let (speech, jobs, folder) = speech(false, true);
        let first = speech.synthesize("de", None, " Start! ").unwrap();
        assert!(first.starts_with(folder.path().join(CACHE_FOLDER)));
        assert_eq!(fs::read_to_string(&first).unwrap(), "RIFF Start!");
        let again = speech.synthesize("de", None, "Start!").unwrap();
        assert_eq!(first, again);
        assert_eq!(jobs.lock().unwrap().len(), 1);
        speech.synthesize("en", None, "Start!").unwrap();
        assert_eq!(jobs.lock().unwrap().len(), 2);
    }

    #[test]
    fn bad_requests_never_run_an_engine() {
        let (speech, jobs, _folder) = speech(false, true);
        assert!(matches!(
            speech.synthesize("../de", None, "x"),
            Err(SpeechError::BadLanguage)
        ));
        assert!(matches!(
            speech.synthesize("de", None, ""),
            Err(SpeechError::EmptyText)
        ));
        assert!(matches!(
            speech.synthesize("de", None, &"x".repeat(MAX_TEXT_CHARS + 1)),
            Err(SpeechError::TooLong)
        ));
        assert!(jobs.lock().unwrap().is_empty());

        let (speech, _, _folder) = super::tests::speech(false, false);
        assert!(matches!(
            speech.synthesize("de", None, "x"),
            Err(SpeechError::Unavailable)
        ));
    }

    #[test]
    fn a_failed_synthesis_leaves_nothing_in_the_cache() {
        let folder = tempfile::tempdir().unwrap();
        let runner = FakeRunner {
            fail: true,
            ..FakeRunner::default()
        };
        let speech = Speech::new(
            None,
            Some("/usr/bin/espeak-ng".into()),
            folder.path(),
            Box::new(runner),
        );
        assert!(matches!(
            speech.synthesize("de", None, "Start"),
            Err(SpeechError::Failed(_))
        ));
        let left = fs::read_dir(folder.path().join(CACHE_FOLDER))
            .unwrap()
            .count();
        assert_eq!(left, 0);
    }

    #[test]
    fn too_many_waiting_syntheses_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let (release, wait) = mpsc::channel();
        let (started, running) = mpsc::channel();
        let speech = Speech::new(
            None,
            Some("/usr/bin/espeak-ng".into()),
            folder.path(),
            Box::new(BlockingRunner(Mutex::new(wait), started)),
        )
        .with_limits(1, MAX_CACHE_FILES);
        let first = {
            let speech = speech.clone();
            std::thread::spawn(move || speech.synthesize("de", None, "one").map(|_| ()))
        };
        running.recv().unwrap();
        assert!(matches!(
            speech.synthesize("de", None, "two"),
            Err(SpeechError::Busy)
        ));
        release.send(()).unwrap();
        first.join().unwrap().unwrap();
        // Free again once the first is done.
        let speech_two = speech.clone();
        let second = std::thread::spawn(move || speech_two.synthesize("de", None, "two"));
        running.recv().unwrap();
        release.send(()).unwrap();
        assert!(second.join().unwrap().is_ok());
    }

    #[test]
    fn the_cache_keeps_the_newest_files() {
        let (speech, _, folder) = speech(false, true);
        let speech = speech.with_limits(MAX_PENDING, 2);
        let first = speech.synthesize("de", None, "one").unwrap();
        // Distinct modification times on coarse file systems.
        std::thread::sleep(Duration::from_millis(20));
        let second = speech.synthesize("de", None, "two").unwrap();
        std::thread::sleep(Duration::from_millis(20));
        let third = speech.synthesize("de", None, "three").unwrap();
        assert!(!first.exists());
        assert!(second.exists() && third.exists());
        let count = fs::read_dir(folder.path().join(CACHE_FOLDER))
            .unwrap()
            .count();
        assert_eq!(count, 2);
    }

    #[test]
    fn the_cache_keeps_what_was_asked_for_lately() {
        let (speech, _, _folder) = speech(false, true);
        let speech = speech.with_limits(MAX_PENDING, 2);
        let first = speech.synthesize("de", None, "one").unwrap();
        let second = speech.synthesize("de", None, "two").unwrap();
        let long_ago = SystemTime::now() - Duration::from_secs(3_600);
        for path in [&first, &second] {
            File::options()
                .append(true)
                .open(path)
                .unwrap()
                .set_modified(long_ago)
                .unwrap();
        }
        std::thread::sleep(Duration::from_millis(20));
        // Asking for "one" again keeps it; "two" goes first.
        speech.synthesize("de", None, "one").unwrap();
        let third = speech.synthesize("de", None, "three").unwrap();
        assert!(first.exists() && third.exists());
        assert!(!second.exists());
    }

    #[test]
    fn speech_said_once_stays_out_of_the_cache() {
        let (speech, jobs, folder) = speech(false, true);
        let speech = speech.with_limits(MAX_PENDING, 2).with_once_limit(2);
        speech.synthesize("de", None, "Start!").unwrap();
        let mut once = Vec::new();
        for text in ["Max, 4,32", "Max, 4,33", "Max, 4,34"] {
            once.push(say(&speech, "de", text, Keep::Once));
            std::thread::sleep(Duration::from_millis(20));
        }
        // Several displays ask for the same at once: made only once.
        let again = say(&speech, "de", "Max, 4,34", Keep::Once);
        assert_eq!(again, once[2]);
        assert_eq!(jobs.lock().unwrap().len(), 4);
        // Only the newest few are kept, apart from the cache.
        assert!(!once[0].exists());
        assert!(once[1].exists() && once[2].exists());
        let cached = fs::read_dir(folder.path().join(CACHE_FOLDER))
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension() == Some(OsStr::new("wav")))
            .count();
        assert_eq!(cached, 1);
    }

    #[test]
    fn the_cache_tells_its_size_and_is_cleared() {
        let (speech, _, _folder) = speech(false, true);
        assert_eq!(speech.cache_size(), CacheSize::default());
        speech.synthesize("de", None, "Start!").unwrap();
        say(&speech, "de", "Max, 4,32", Keep::Once);
        let size = speech.cache_size();
        assert_eq!(size.files, 1);
        assert_eq!(size.bytes, "RIFF Start!".len() as u64);
        speech.forget_cache();
        assert_eq!(speech.cache_size(), CacheSize::default());
    }

    #[test]
    fn only_piper_gets_words_as_they_are_pronounced() {
        let (speech, jobs, folder) = speech(true, true);
        add_voice(folder.path(), "de", "de_DE-thorsten-medium");
        let words = Arc::new(Mutex::new(BTreeMap::new()));
        let source = words.clone();
        speech.pronounce_by(move || source.lock_or_recover().clone());
        let before = speech.synthesize("de", None, "Chaos!").unwrap();
        words.lock_or_recover().insert(
            "de".to_owned(),
            [("Chaos".to_owned(), "Kaos".to_owned())].into(),
        );
        // What was cached before is not used for it any more.
        let after = speech.synthesize("de", None, "Chaos!").unwrap();
        assert_ne!(before, after);
        speech
            .synthesize("de", Some(ESPEAK_VOICE), "Chaos!")
            .unwrap();
        speech.synthesize("en", None, "Chaos!").unwrap();
        let said: Vec<_> = jobs
            .lock_or_recover()
            .iter()
            .map(|job| job.stdin.clone())
            .collect();
        assert_eq!(said, ["Chaos!", "Kaos!", "Chaos!", "Chaos!"]);
        // Prepared under the name it is looked up by.
        let voice = speech.choose("de", None).unwrap();
        let (name, _) = speech.prepared_file(&voice, "de", "Chaos!").unwrap();
        assert_eq!(after.file_name().unwrap().to_str(), Some(name.as_str()));
    }

    /// An engine that is no program: a server that keeps running, which is
    /// handed each text and shouts it.
    struct Shouter {
        server: mpsc::Sender<(String, mpsc::Sender<Vec<u8>>)>,
        mark: Arc<Mutex<&'static str>>,
    }

    impl SpeechEngine for Shouter {
        fn engine(&self) -> Engine {
            Engine::EspeakNg
        }

        fn ready(&self) -> bool {
            true
        }

        fn voices(&self) -> Vec<Voice> {
            vec![Voice {
                id: "shouter".to_owned(),
                language: Some("de".to_owned()),
                engine: Engine::EspeakNg,
                model: None,
            }]
        }

        fn utterance(&self, _voice: &Voice, _language: &str, text: &str) -> Option<Utterance> {
            let written = text.to_uppercase() + *self.mark.lock_or_recover();
            let (server, said) = (self.server.clone(), written.clone());
            Some(Utterance::new(written, move |output, stop| {
                let (sender, answer) = mpsc::channel();
                server.send((said.clone(), sender)).unwrap();
                loop {
                    match answer.recv_timeout(Duration::from_millis(2)) {
                        Ok(wav) => return fs::write(output, wav),
                        Err(_) if stop.is_set() => return Err(io::ErrorKind::Interrupted.into()),
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(error) => return Err(io::Error::other(error)),
                    }
                }
            }))
        }

        fn describe(&self) -> String {
            "a shouter".to_owned()
        }
    }

    #[test]
    fn an_engine_need_not_be_a_program() {
        let folder = tempfile::tempdir().unwrap();
        let (server, asked) = mpsc::channel::<(String, mpsc::Sender<Vec<u8>>)>();
        let mark = Arc::new(Mutex::new("!"));
        let shouter = Shouter {
            server,
            mark: mark.clone(),
        };
        let speech = Speech::with_engines(vec![Box::new(shouter)], Arc::default(), folder.path());
        assert_eq!(ids(&speech.voices()), ["shouter"]);
        assert_eq!(speech.choose("en", None), None);
        let serving = std::thread::spawn(move || {
            let mut unanswered = Vec::new();
            let mut said = Vec::new();
            for (text, answer) in asked {
                if text.starts_with("SLOW") {
                    unanswered.push(answer);
                } else {
                    answer.send(format!("RIFF {text}").into_bytes()).unwrap();
                }
                said.push(text);
            }
            said
        });

        let read = |path: PathBuf| fs::read_to_string(path).unwrap();
        let start = || read(speech.synthesize("de", None, "Start").unwrap());
        assert_eq!(start(), "RIFF START!");
        assert_eq!(start(), "RIFF START!");
        // Written another way, it is not taken from the cache.
        *mark.lock_or_recover() = "?";
        assert_eq!(start(), "RIFF START?");

        let voice = speech.choose("de", None).unwrap();
        let patience = Patience::Engine(Duration::from_millis(50));
        let late = speech.synthesize_voice(&voice, "de", "slow", Keep::Cache, patience, None);
        assert!(matches!(late, Err(SpeechError::Failed(_))));
        // It was stopped and speaks again.
        let next = speech.synthesize("de", None, "next").unwrap();
        assert_eq!(read(next), "RIFF NEXT?");

        drop(speech);
        // Asked once for each, the cached one included.
        until(|| serving.is_finished());
        assert_eq!(
            serving.join().unwrap(),
            ["START!", "START?", "SLOW?", "NEXT?"]
        );
    }

    /// Runs the real eSpeak NG if it is installed; skipped otherwise.
    #[test]
    fn espeak_ng_speaks_a_wav_file() {
        let Some(espeak) = find_program("espeak-ng", std::env::var_os("PATH").as_deref()) else {
            eprintln!("skipped: espeak-ng is not installed");
            return;
        };
        let folder = tempfile::tempdir().unwrap();
        let speech = Speech::new(None, Some(espeak), folder.path(), Box::new(ProcessRunner));
        let path = speech
            .synthesize("de", None, "Schnellste Runde: Anna, 4,32")
            .unwrap();
        let bytes = fs::read(path).unwrap();
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
    }

    /// Runs the real Piper with a voice from `SLOTPILOT_TEST_PIPER_VOICES`
    /// (a voices folder with `de/`); run with `--ignored`.
    #[test]
    #[ignore = "needs Piper and a German voice"]
    fn piper_speaks_a_wav_file() {
        let piper = locate("SLOTPILOT_PIPER", "piper").expect("Piper is installed");
        let voices = std::env::var_os("SLOTPILOT_TEST_PIPER_VOICES").expect("a voices folder");
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path();
        #[cfg(unix)]
        std::os::unix::fs::symlink(voices, data.join(VOICES_FOLDER)).unwrap();
        #[cfg(not(unix))]
        let _ = voices;
        let speech = Speech::new(Some(piper), None, data, Box::new(ProcessRunner));
        let path = speech.synthesize("de", None, "Start!").unwrap();
        assert_eq!(&fs::read(path).unwrap()[..4], b"RIFF");
    }

    #[test]
    fn a_firm_probe_puts_those_that_wait_behind_it() {
        let (speech, steps, folder) = step_speech(true, false);
        add_voice(folder.path(), "de", "de_DE-a");
        let voice = speech.voices().remove(0);
        let asking = |text: &'static str, keep| {
            let (speech, voice) = (speech.clone(), voice.clone());
            std::thread::spawn(move || speech.synthesize_as(&voice, "de", text, keep))
        };
        let queue = &speech.slot(Engine::Piper).unwrap().queue;
        let held = queue.hold();
        let lap = asking("lap", Keep::Once);
        until(|| queue.waiting() == 1);
        assert_eq!(queue.behind(), 0);
        let probe = asking("probe", Keep::Probe { firm: true });
        until(|| queue.waiting() == 2);
        assert_eq!(queue.behind(), 1);
        drop(held);
        for (asked, text) in [(probe, "probe"), (lap, "lap")] {
            let step = steps.next();
            assert_eq!(step.job.stdin, text);
            step.succeed();
            asked.join().unwrap().unwrap();
        }
    }
}
