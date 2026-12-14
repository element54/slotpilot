//! Offline speech output: turns the text of an announcement into a WAV file
//! that the browsers of the displays play. Nothing is played on the service
//! machine.
//!
//! Two engines, run as child processes (never through a shell):
//!
//! - **Piper**, if its program is found (`SLOTPILOT_PIPER`, else `piper` in
//!   the `PATH`) and at least one voice is installed for the language: a
//!   voice is a model `<name>.onnx` with its `<name>.onnx.json` in
//!   `<data dir>/voices/<language>/`. The first voice by file name is the
//!   language's default.
//! - **eSpeak NG** (`SLOTPILOT_ESPEAK`, else `espeak-ng` in the `PATH`) for
//!   every language without a Piper voice; its voice is the language code.
//!
//! Programs missing from the `PATH` are also looked for where installers
//! put them (the eSpeak NG folder in `Program Files` on Windows, Homebrew
//! on macOS).
//!
//! Piper gets words it reads wrong written as they sound (`pronunciation.rs`);
//! eSpeak NG gets the text as it is.
//!
//! Results are cached in `<data dir>/speech-cache/`, named by a hash of
//! engine, voice, language and text, and served from there; the cache
//! survives a restart and keeps the files asked for most lately. Speech
//! that is said once (a lap time) goes to `once/` in it instead, which
//! keeps only the newest few, so displays asking for the same at the same
//! time still share one synthesis. The endpoint is
//! public and the service may run on a Raspberry Pi, so texts are short and
//! only one synthesis runs at a time, with few others waiting.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;
use sha2::{Digest, Sha256};
use slotpilot_core::LockExt;

use crate::bytes::hex;
use crate::pronunciation::pronounced;

/// The longest text spoken, in characters.
pub const MAX_TEXT_CHARS: usize = 200;
/// Syntheses running or waiting at most; more are refused as busy.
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
/// The folder of speech prepared ahead, in the cache folder.
pub const PREPARED_FOLDER: &str = "prepared";
/// The folder of the Piper voices in the data folder.
pub const VOICES_FOLDER: &str = "voices";
/// The folder of the cached speech in the data folder.
pub const CACHE_FOLDER: &str = "speech-cache";
/// The id of the eSpeak NG voice, which speaks every language.
pub const ESPEAK_VOICE: &str = "espeak-ng";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub enum Engine {
    #[serde(rename = "piper")]
    Piper,
    #[serde(rename = "espeak-ng")]
    EspeakNg,
}

impl Engine {
    fn name(self) -> &'static str {
        match self {
            Engine::Piper => "piper",
            Engine::EspeakNg => "espeak-ng",
        }
    }
}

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
}

/// How much the cache holds, apart from speech said once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct CacheSize {
    pub files: u64,
    pub bytes: u64,
}

/// A voice that can speak.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Voice {
    pub id: String,
    /// The language it speaks; `None`: every language.
    #[schema(required = true)]
    pub language: Option<String>,
    pub engine: Engine,
    /// The Piper model file.
    #[serde(skip)]
    pub model: Option<PathBuf>,
}

/// Why no speech came out.
#[derive(Debug)]
pub enum SpeechError {
    /// The language is not a language code such as `de`.
    BadLanguage,
    /// Nothing to say.
    EmptyText,
    TooLong,
    /// No engine can speak this language.
    Unavailable,
    /// Too many syntheses wait already.
    Busy,
    /// The engine failed or took too long.
    Failed(io::Error),
}

impl fmt::Display for SpeechError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpeechError::BadLanguage => write!(f, "not a language code"),
            SpeechError::EmptyText => write!(f, "nothing to say"),
            SpeechError::TooLong => write!(f, "the text is too long"),
            SpeechError::Unavailable => write!(f, "no speech engine for this language"),
            SpeechError::Busy => write!(f, "too many announcements waiting"),
            SpeechError::Failed(error) => write!(f, "speech synthesis failed: {error}"),
        }
    }
}

/// One run of an engine: the program, its arguments, the text it reads
/// from standard input and the WAV file it writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub stdin: String,
    pub output: PathBuf,
}

/// Runs engine programs; replaced in tests.
pub trait Runner: Send + Sync {
    fn run(&self, job: &Job, timeout: Duration) -> io::Result<()>;
}

/// Runs the program as a child process, without a shell.
pub struct ProcessRunner;

impl Runner for ProcessRunner {
    fn run(&self, job: &Job, timeout: Duration) -> io::Result<()> {
        let mut child = Command::new(&job.program)
            .args(&job.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            // A program that exits early closes the pipe; its exit status
            // tells what went wrong.
            let _ = stdin.write_all(job.stdin.as_bytes());
            let _ = stdin.write_all(b"\n");
        }
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = child.try_wait()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(io::Error::other(format!(
                        "{} ended with {status}",
                        job.program.display()
                    )))
                };
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("{} took too long", job.program.display()),
                ));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// The file of program `name` in one of the folders of `path` (a `PATH`
/// value), if any.
pub fn find_program(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    let file_name = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    std::env::split_paths(path?)
        .map(|folder| folder.join(&file_name))
        .find(|candidate| candidate.is_file())
}

/// A program named by the environment variable `variable`, else found in
/// the `PATH`.
fn locate(variable: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(variable).filter(|value| !value.is_empty()) {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
        tracing::warn!("{variable} names {}, which is not a file", path.display());
        return None;
    }
    find_program(name, std::env::var_os("PATH").as_deref()).or_else(|| {
        let folders = fallback_folders(
            std::env::consts::OS,
            std::env::var_os("ProgramFiles").map(PathBuf::from),
        );
        find_program(name, std::env::join_paths(folders).ok().as_deref())
    })
}

/// Where installers put the programs when the `PATH` of the service does
/// not name them: the eSpeak NG installer on Windows, Homebrew on macOS
/// (a service started outside a terminal gets a short `PATH`).
/// `program_files` is the Windows `ProgramFiles` folder.
fn fallback_folders(os: &str, program_files: Option<PathBuf>) -> Vec<PathBuf> {
    match os {
        "windows" => program_files
            .map(|folder| vec![folder.join("eSpeak NG")])
            .unwrap_or_default(),
        "macos" => vec!["/opt/homebrew/bin".into(), "/usr/local/bin".into()],
        _ => Vec::new(),
    }
}

/// Whether `code` looks like a language code: 2 or 3 lower-case letters.
pub fn is_language(code: &str) -> bool {
    (2..=3).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_lowercase())
}

/// The text as spoken: control characters and runs of whitespace become
/// one space; at most [`MAX_TEXT_CHARS`] characters.
pub fn clean_text(text: &str) -> Result<String, SpeechError> {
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

/// The name of the cached file of a synthesis.
pub fn cache_key(engine: Engine, voice: &str, language: &str, text: &str) -> String {
    let mut hash = Sha256::new();
    for part in [engine.name(), voice, language, text] {
        hash.update(part.as_bytes());
        // A separator that no part contains, so parts cannot run together.
        hash.update([0]);
    }
    hex(&hash.finalize())
}

/// Gives the words Piper pronounces otherwise, by language, as they are set
/// now.
type Pronunciations = Box<dyn Fn() -> BTreeMap<String, BTreeMap<String, String>> + Send + Sync>;

/// Speech synthesis with a cache, shared by all requests.
#[derive(Clone)]
pub struct Speech {
    inner: Arc<Inner>,
}

struct Inner {
    piper: Option<PathBuf>,
    espeak: Option<PathBuf>,
    voices_dir: PathBuf,
    cache_dir: PathBuf,
    runner: Box<dyn Runner>,
    pronunciations: OnceLock<Pronunciations>,
    /// Held while an engine runs: one synthesis at a time.
    engine_lock: Mutex<()>,
    /// Syntheses running or waiting.
    pending: AtomicUsize,
    max_pending: usize,
    max_cache_files: usize,
    max_once_files: usize,
    timeout: Duration,
}

/// Counts a synthesis as pending while it lives.
struct Pending<'a>(&'a AtomicUsize);

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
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
        Self {
            inner: Arc::new(Inner {
                piper,
                espeak,
                voices_dir: data_dir.join(VOICES_FOLDER),
                cache_dir: data_dir.join(CACHE_FOLDER),
                runner,
                pronunciations: OnceLock::new(),
                engine_lock: Mutex::new(()),
                pending: AtomicUsize::new(0),
                max_pending: MAX_PENDING,
                max_cache_files: MAX_CACHE_FILES,
                max_once_files: MAX_ONCE_FILES,
                timeout: SYNTHESIS_TIMEOUT,
            }),
        }
    }

    #[cfg(test)]
    fn with_limits(self, max_pending: usize, max_cache_files: usize) -> Self {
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

    /// Asks `source` from now on how Piper pronounces words; only the first
    /// source given counts.
    pub fn pronounce_by(
        &self,
        source: impl Fn() -> BTreeMap<String, BTreeMap<String, String>> + Send + Sync + 'static,
    ) {
        let _ = self.inner.pronunciations.set(Box::new(source));
    }

    /// `text` as it is given to `voice`: for Piper with the words written as
    /// they are to be pronounced.
    fn written_for(&self, voice: &Voice, language: &str, text: String) -> String {
        match (voice.engine, self.inner.pronunciations.get()) {
            (Engine::Piper, Some(source)) => match source().get(language) {
                Some(words) => pronounced(&text, words),
                None => text,
            },
            _ => text,
        }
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
    /// for a synthesis under way.
    pub fn forget_cache(&self) {
        let _engine = self.inner.engine_lock.lock_or_recover();
        match fs::remove_dir_all(&self.inner.cache_dir) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => tracing::warn!("cannot clear the speech cache: {error}"),
        }
    }

    /// Whether Piper and eSpeak NG were found.
    pub fn engines(&self) -> (bool, bool) {
        (self.inner.piper.is_some(), self.inner.espeak.is_some())
    }

    /// A line for the start-up log: which engines speak.
    pub fn describe(&self) -> String {
        let piper_voices = self
            .voices()
            .iter()
            .filter(|voice| voice.engine == Engine::Piper)
            .count();
        let piper = match &self.inner.piper {
            Some(path) => format!("Piper ({}, {piper_voices} voices)", path.display()),
            None => "no Piper".to_owned(),
        };
        let espeak = match &self.inner.espeak {
            Some(path) => format!("eSpeak NG ({})", path.display()),
            None => "no eSpeak NG".to_owned(),
        };
        format!(
            "{piper}, {espeak}; voices in {}",
            self.inner.voices_dir.display()
        )
    }

    /// Every voice that can speak now: the Piper voices by language and
    /// file name, then eSpeak NG. Read anew each time, so a voice added to
    /// the folder is found without a restart.
    pub fn voices(&self) -> Vec<Voice> {
        let mut voices = Vec::new();
        if self.inner.piper.is_some() {
            voices.extend(piper_voices(&self.inner.voices_dir));
        }
        if self.inner.espeak.is_some() {
            voices.push(Voice {
                id: ESPEAK_VOICE.to_owned(),
                language: None,
                engine: Engine::EspeakNg,
                model: None,
            });
        }
        voices
    }

    /// The voice that speaks `language`: `requested` if it can, else the
    /// language's default.
    pub fn choose(&self, language: &str, requested: Option<&str>) -> Option<Voice> {
        let mut usable = self
            .voices()
            .into_iter()
            .filter(|voice| voice.language.as_deref().is_none_or(|l| l == language))
            .peekable();
        let first = usable.peek().cloned();
        usable
            .find(|voice| Some(voice.id.as_str()) == requested)
            .or(first)
    }

    /// How the engine of `voice` is run to speak `text` in `language` into
    /// `output`.
    pub fn job(&self, voice: &Voice, language: &str, text: &str, output: &Path) -> Option<Job> {
        let (program, args) = match voice.engine {
            Engine::Piper => (
                self.inner.piper.clone()?,
                vec![
                    OsString::from("--model"),
                    voice.model.clone()?.into_os_string(),
                    OsString::from("--output_file"),
                    output.as_os_str().to_owned(),
                ],
            ),
            Engine::EspeakNg => (
                self.inner.espeak.clone()?,
                vec![
                    OsString::from("-v"),
                    OsString::from(language),
                    OsString::from("-w"),
                    output.as_os_str().to_owned(),
                    OsString::from("--stdin"),
                ],
            ),
        };
        Some(Job {
            program,
            args,
            stdin: text.to_owned(),
            output: output.to_owned(),
        })
    }

    /// The WAV file that says `text` in `language`, from the cache or made
    /// now and cached. Blocks while an engine runs.
    #[cfg(test)]
    pub fn synthesize(
        &self,
        language: &str,
        voice: Option<&str>,
        text: &str,
    ) -> Result<PathBuf, SpeechError> {
        self.synthesize_as(language, voice, text, Keep::Cache)
    }

    /// As `synthesize`, kept as `keep` says.
    pub fn synthesize_as(
        &self,
        language: &str,
        voice: Option<&str>,
        text: &str,
        keep: Keep,
    ) -> Result<PathBuf, SpeechError> {
        if !is_language(language) {
            return Err(SpeechError::BadLanguage);
        }
        let text = clean_text(text)?;
        let voice = self
            .choose(language, voice)
            .ok_or(SpeechError::Unavailable)?;
        let text = self.written_for(&voice, language, text);
        let inner = &self.inner;
        let key = cache_key(voice.engine, &voice.id, language, &text);
        let (dir, limit) = match keep {
            Keep::Cache => (inner.cache_dir.clone(), Some(inner.max_cache_files)),
            Keep::Once => (
                inner.cache_dir.join(ONCE_FOLDER),
                Some(inner.max_once_files),
            ),
            Keep::Prepared => (inner.cache_dir.join(PREPARED_FOLDER), None),
        };
        let path = dir.join(format!("{key}.wav"));
        if path.is_file() {
            touch(&path);
            return Ok(path);
        }
        let prepared = self.prepared_path(&key);
        if prepared.is_file() {
            return Ok(prepared);
        }

        if inner.pending.fetch_add(1, Ordering::SeqCst) >= inner.max_pending {
            inner.pending.fetch_sub(1, Ordering::SeqCst);
            return Err(SpeechError::Busy);
        }
        let _pending = Pending(&inner.pending);
        let _engine = inner.engine_lock.lock_or_recover();
        // Someone else may have asked for the same text meanwhile.
        if path.is_file() {
            return Ok(path);
        }
        if prepared.is_file() {
            return Ok(prepared);
        }
        fs::create_dir_all(&dir).map_err(SpeechError::Failed)?;
        let part = dir.join(format!("{key}.part"));
        let job = self
            .job(&voice, language, &text, &part)
            .ok_or(SpeechError::Unavailable)?;
        let result =
            inner
                .runner
                .run(&job, inner.timeout)
                .and_then(|()| match fs::metadata(&part) {
                    Ok(meta) if meta.len() > 0 => fs::rename(&part, &path),
                    _ => Err(io::Error::other("the engine wrote no audio")),
                });
        if let Err(error) = result {
            let _ = fs::remove_file(&part);
            return Err(SpeechError::Failed(error));
        }
        if let Some(limit) = limit {
            prune(&dir, limit);
        }
        Ok(path)
    }

    /// Where speech prepared ahead with cache key `key` is.
    fn prepared_path(&self, key: &str) -> PathBuf {
        self.inner
            .cache_dir
            .join(PREPARED_FOLDER)
            .join(format!("{key}.wav"))
    }

    /// The file name that `text` in `language` would have when prepared,
    /// and whether it is there; `None` if no engine speaks the language.
    pub fn prepared_file(
        &self,
        language: &str,
        voice: Option<&str>,
        text: &str,
    ) -> Option<(String, bool)> {
        if !is_language(language) {
            return None;
        }
        let text = clean_text(text).ok()?;
        let voice = self.choose(language, voice)?;
        let text = self.written_for(&voice, language, text);
        let key = cache_key(voice.engine, &voice.id, language, &text);
        let exists = self.prepared_path(&key).is_file();
        Some((format!("{key}.wav"), exists))
    }

    /// Whether no announcement waits to be spoken, so work done ahead may
    /// run.
    pub fn idle(&self) -> bool {
        self.inner.pending.load(Ordering::SeqCst) == 0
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
/// ago first.
fn prune(dir: &Path, limit: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension() == Some(OsStr::new("wav")))
        .filter_map(|entry| {
            let modified = entry.metadata().and_then(|m| m.modified()).ok()?;
            Some((modified, entry.path()))
        })
        .collect();
    if files.len() <= limit {
        return;
    }
    files.sort();
    let excess = files.len() - limit;
    for (_, path) in files.into_iter().take(excess) {
        let _ = fs::remove_file(path);
    }
}

/// The Piper voices in `voices_dir`: `<language>/<name>.onnx` files that
/// have their `<name>.onnx.json`, sorted by language and name.
pub(crate) fn piper_voices(voices_dir: &Path) -> Vec<Voice> {
    let sorted_entries = |dir: &Path| -> Vec<PathBuf> {
        let mut paths: Vec<_> = fs::read_dir(dir)
            .map(|entries| entries.filter_map(Result::ok).map(|e| e.path()).collect())
            .unwrap_or_default();
        paths.sort();
        paths
    };
    let mut voices = Vec::new();
    for language_dir in sorted_entries(voices_dir) {
        let Some(language) = language_dir.file_name().and_then(OsStr::to_str) else {
            continue;
        };
        if !is_language(language) || !language_dir.is_dir() {
            continue;
        }
        for model in sorted_entries(&language_dir) {
            let Some(name) = model.file_name().and_then(OsStr::to_str) else {
                continue;
            };
            let Some(id) = name.strip_suffix(".onnx") else {
                continue;
            };
            let config = language_dir.join(format!("{name}.json"));
            if id.is_empty() || !model.is_file() || !config.is_file() {
                continue;
            }
            voices.push(Voice {
                id: id.to_owned(),
                language: Some(language.to_owned()),
                engine: Engine::Piper,
                model: Some(model.clone()),
            });
        }
    }
    voices
}

#[cfg(test)]
pub mod tests {
    use std::sync::mpsc;

    use tempfile::TempDir;

    use super::*;

    /// A runner that writes a fake WAV file and records every job.
    #[derive(Default)]
    pub struct FakeRunner {
        pub jobs: Arc<Mutex<Vec<Job>>>,
        /// Fails every run.
        pub fail: bool,
    }

    impl Runner for FakeRunner {
        fn run(&self, job: &Job, _timeout: Duration) -> io::Result<()> {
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
        fn run(&self, job: &Job, _timeout: Duration) -> io::Result<()> {
            self.1.send(()).unwrap();
            self.0.lock().unwrap().recv().unwrap();
            fs::write(&job.output, "RIFF")
        }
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
    fn programs_are_found_in_the_path() {
        let folder = tempfile::tempdir().unwrap();
        let bin = folder.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let name = if cfg!(windows) { "piper.exe" } else { "piper" };
        fs::write(bin.join(name), "").unwrap();
        let path = std::env::join_paths([folder.path().join("empty"), bin.clone()]).unwrap();
        assert_eq!(find_program("piper", Some(&path)), Some(bin.join(name)));
        assert_eq!(find_program("espeak-ng", Some(&path)), None);
        assert_eq!(find_program("piper", None), None);
    }

    #[test]
    fn installers_folders_are_searched_where_the_path_may_miss_them() {
        assert_eq!(
            fallback_folders("windows", Some(PathBuf::from(r"C:\Program Files"))),
            [PathBuf::from(r"C:\Program Files").join("eSpeak NG")]
        );
        assert!(fallback_folders("windows", None).is_empty());
        assert_eq!(
            fallback_folders("macos", None),
            [
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from("/usr/local/bin")
            ]
        );
        assert!(fallback_folders("linux", None).is_empty());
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
    fn engines_get_the_voice_and_the_output_file_and_read_the_text() {
        let (speech, _, folder) = speech(true, true);
        add_voice(folder.path(), "de", "de_DE-a");
        let output = Path::new("/cache/x.part");
        let piper = speech.choose("de", None).unwrap();
        let job = speech.job(&piper, "de", "Start!", output).unwrap();
        assert_eq!(job.program, Path::new("/opt/piper/piper"));
        let model = folder.path().join("voices").join("de").join("de_DE-a.onnx");
        assert_eq!(
            job.args,
            [
                OsStr::new("--model"),
                model.as_os_str(),
                OsStr::new("--output_file"),
                output.as_os_str()
            ]
        );
        assert_eq!(job.stdin, "Start!");

        let espeak = speech.choose("en", None).unwrap();
        let job = speech.job(&espeak, "en", "-v x", output).unwrap();
        assert_eq!(job.program, Path::new("/usr/bin/espeak-ng"));
        assert_eq!(
            job.args,
            ["-v", "en", "-w", "/cache/x.part", "--stdin"]
                .map(OsString::from)
                .to_vec()
        );
        // The text never becomes an argument.
        assert_eq!(job.stdin, "-v x");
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
    fn language_codes_are_short_and_lower_case() {
        for good in ["de", "en", "fil"] {
            assert!(is_language(good), "{good}");
        }
        for bad in ["", "d", "DE", "de-DE", "../x", "deut"] {
            assert!(!is_language(bad), "{bad}");
        }
    }

    #[test]
    fn the_cache_key_depends_on_every_part() {
        let key = cache_key(Engine::Piper, "v", "de", "Start");
        assert_eq!(key.len(), 64);
        assert!(key.bytes().all(|b| b.is_ascii_hexdigit()));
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
            once.push(speech.synthesize_as("de", None, text, Keep::Once).unwrap());
            std::thread::sleep(Duration::from_millis(20));
        }
        // Several displays ask for the same at once: made only once.
        let again = speech
            .synthesize_as("de", None, "Max, 4,34", Keep::Once)
            .unwrap();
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
        speech
            .synthesize_as("de", None, "Max, 4,32", Keep::Once)
            .unwrap();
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
        let (name, _) = speech.prepared_file("de", None, "Chaos!").unwrap();
        assert_eq!(after.file_name().unwrap().to_str(), Some(name.as_str()));
    }

    #[test]
    fn a_program_that_takes_too_long_is_stopped() {
        let Some(sleep) = find_program("sleep", std::env::var_os("PATH").as_deref()) else {
            eprintln!("skipped: no `sleep` program");
            return;
        };
        let job = Job {
            program: sleep,
            args: vec!["5".into()],
            stdin: String::new(),
            output: PathBuf::from("unused"),
        };
        let started = Instant::now();
        let error = ProcessRunner
            .run(&job, Duration::from_millis(100))
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(4));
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
}
