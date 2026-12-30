//! Piper voices that administrators install and remove in the browser:
//! downloaded by the service from the Piper voice catalogue on the
//! internet, or uploaded from the browser as a model with its config.
//!
//! The catalogue is `voices.json` of the Piper voice repository
//! (`SLOTPILOT_VOICES_URL` names another base address); it lists each
//! voice's files with size and MD5 digest. A download fetches the model
//! and its config one after the other into hidden temporary files in
//! `voices/<language>/` ([`AtomicFile`]), checks size and digest, and only
//! then gives them their names, so a voice appears whole or not at all. One download runs
//! at a time, on a thread of its own; the browser asks how far it got.
//!
//! Nothing here runs unless an administrator asks: the service stays
//! usable offline.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use md5::{Digest, Md5};
use serde::Serialize;
use serde_json::Value;
use slotpilot_core::LockExt;

use slotpilot_store::speech_entries::is_speech_language;
use slotpilot_store::{AtomicFile, TemporaryFiles};

use crate::bytes::hex;
use crate::speech::Speech;
use crate::speech_programs::piper_voices;

/// Where the catalogue and the voices are, unless `SLOTPILOT_VOICES_URL`
/// says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://huggingface.co/rhasspy/piper-voices/resolve/main/";
/// The catalogue file below the base address.
const CATALOG_FILE: &str = "voices.json";
/// The largest catalogue read.
const MAX_CATALOG_BYTES: u64 = 16 * 1024 * 1024;
/// How long a catalogue read is used before it is read again.
const CATALOG_KEPT: Duration = Duration::from_secs(60 * 60);
/// The largest model accepted, downloaded or uploaded.
pub const MAX_MODEL_BYTES: u64 = 512 * 1024 * 1024;
/// The largest config accepted.
pub const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
/// The longest voice id.
const MAX_ID_CHARS: usize = 100;
/// How the name of a model being uploaded begins, in the voices folder.
const UPLOAD_PREFIX: &str = ".upload-";

/// Reads a file from the internet; replaced in tests.
pub trait Fetch: Send + Sync {
    /// The body at `url`, or why it cannot be read.
    fn get(&self, url: &str) -> Result<Box<dyn Read + Send>, String>;
}

/// Fetches over HTTPS with ureq: rustls with ring's cryptography and
/// Mozilla's roots, the proxy of the environment if one is set.
pub struct HttpFetch(ureq::Agent);

impl HttpFetch {
    pub fn new() -> Self {
        let agent = ureq::Agent::config_builder()
            .tls_config(crate::https::tls())
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .user_agent(concat!("SlotPilot/", env!("CARGO_PKG_VERSION")))
            .build()
            .new_agent();
        HttpFetch(agent)
    }
}

impl Default for HttpFetch {
    fn default() -> Self {
        Self::new()
    }
}

impl Fetch for HttpFetch {
    fn get(&self, url: &str) -> Result<Box<dyn Read + Send>, String> {
        let response = self.0.get(url).call().map_err(|error| error.to_string())?;
        Ok(Box::new(response.into_body().into_reader()))
    }
}

/// A file of a voice in the catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CatalogFile {
    /// Below the base address, e.g. `de/de_DE/thorsten/medium/…onnx`.
    path: String,
    size: u64,
    /// MD5 digest, lower-case hex.
    md5: String,
}

/// A voice of the catalogue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct CatalogVoice {
    /// The model's name without `.onnx`, e.g. `de_DE-thorsten-medium`.
    pub id: String,
    /// The language code, the folder it goes to, e.g. `de`.
    pub language: String,
    /// Language and region, e.g. `de_DE`.
    pub locale: String,
    /// The speaker's or data set's name, e.g. `thorsten`.
    pub name: String,
    /// `x_low`, `low`, `medium` or `high`.
    pub quality: String,
    pub speakers: u64,
    /// Model and config together.
    pub size_bytes: u64,
    #[serde(skip)]
    model: CatalogFile,
    #[serde(skip)]
    config: CatalogFile,
}

/// A Piper voice in the voices folder, whether or not Piper is installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct InstalledVoice {
    pub id: String,
    pub language: String,
    /// Model and config together.
    pub size_bytes: u64,
}

/// How a download goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DownloadState {
    Running,
    Done,
    Failed,
}

/// Why a download failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DownloadError {
    /// The server could not be reached or refused the file.
    Network,
    /// The file is not what the catalogue says: size or digest differ.
    Checksum,
    /// It could not be written to the voices folder.
    Write,
}

/// The download under way or the last one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct DownloadStatus {
    pub id: String,
    pub language: String,
    pub state: DownloadState,
    pub done_bytes: u64,
    pub total_bytes: u64,
    #[schema(required = true)]
    pub error: Option<DownloadError>,
    /// The words of the failure, for finding the cause.
    #[schema(required = true)]
    pub detail: Option<String>,
}

/// Why a voice was not installed or removed.
#[derive(Debug)]
pub enum InstallError {
    /// The catalogue cannot be read; the words of the failure.
    CatalogUnavailable(String),
    /// No such voice in the catalogue, or none installed.
    UnknownVoice,
    /// A voice of this name is installed already.
    VoiceExists,
    /// A download runs already.
    DownloadRunning,
    /// The uploaded files are no Piper voice.
    InvalidVoice,
    /// The model or config is larger than accepted.
    TooLarge,
    Io(io::Error),
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InstallError::CatalogUnavailable(detail) => {
                write!(f, "the voice catalogue cannot be read: {detail}")
            }
            InstallError::UnknownVoice => write!(f, "no such voice"),
            InstallError::VoiceExists => write!(f, "the voice is installed already"),
            InstallError::DownloadRunning => write!(f, "a download runs already"),
            InstallError::InvalidVoice => write!(f, "not a Piper voice"),
            InstallError::TooLarge => write!(f, "the voice is too large"),
            InstallError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl From<io::Error> for InstallError {
    fn from(error: io::Error) -> Self {
        InstallError::Io(error)
    }
}

/// Whether `id` may name a voice and its files: letters, digits, `_`,
/// `-` and `.`, starting with a letter or digit.
pub fn is_voice_id(id: &str) -> bool {
    let mut chars = id.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && id.len() <= MAX_ID_CHARS
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Whether `path` is a safe relative path below the base address.
fn is_catalog_path(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    })
}

/// The voices of a catalogue (`voices.json`), by language and id. Entries
/// that do not make sense are left out.
pub fn parse_catalog(json: &str) -> Result<Vec<CatalogVoice>, String> {
    let catalog: Value = serde_json::from_str(json).map_err(|error| error.to_string())?;
    let entries = catalog.as_object().ok_or("the catalogue is no object")?;
    let mut voices: Vec<CatalogVoice> = entries.values().filter_map(catalog_voice).collect();
    voices.sort_by(|a, b| (&a.language, &a.id).cmp(&(&b.language, &b.id)));
    Ok(voices)
}

fn catalog_voice(entry: &Value) -> Option<CatalogVoice> {
    let id = entry.get("key")?.as_str()?;
    let language = entry.pointer("/language/family")?.as_str()?;
    if !is_voice_id(id) || !is_speech_language(language) {
        return None;
    }
    let file = |suffix: &str| -> Option<CatalogFile> {
        let name = format!("{id}{suffix}");
        let (path, info) = entry
            .get("files")?
            .as_object()?
            .iter()
            .find(|(path, _)| path.rsplit('/').next() == Some(name.as_str()))?;
        let md5 = info.get("md5_digest")?.as_str()?.to_ascii_lowercase();
        let ok =
            is_catalog_path(path) && md5.len() == 32 && md5.bytes().all(|b| b.is_ascii_hexdigit());
        ok.then(|| CatalogFile {
            path: path.clone(),
            size: info.get("size_bytes").and_then(Value::as_u64).unwrap_or(0),
            md5,
        })
    };
    let model = file(".onnx")?;
    let config = file(".onnx.json")?;
    if model.size > MAX_MODEL_BYTES || config.size > MAX_CONFIG_BYTES {
        return None;
    }
    let text = |pointer: &str| {
        entry
            .pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Some(CatalogVoice {
        id: id.to_owned(),
        language: language.to_owned(),
        locale: text("/language/code"),
        name: text("/name"),
        quality: text("/quality"),
        speakers: entry
            .get("num_speakers")
            .and_then(Value::as_u64)
            .unwrap_or(1),
        size_bytes: model.size + config.size,
        model,
        config,
    })
}

/// The language a Piper config says its voice speaks: `language.family`,
/// else the language of its eSpeak voice, e.g. `en` of `en-us`.
pub fn config_language(config: &[u8]) -> Option<String> {
    let config: Value = serde_json::from_slice(config).ok()?;
    config.get("audio")?.as_object()?;
    let language = config
        .pointer("/language/family")
        .and_then(Value::as_str)
        .or_else(|| {
            config
                .pointer("/espeak/voice")
                .and_then(Value::as_str)
                .and_then(|voice| voice.split(['-', '_']).next())
        })?
        .to_ascii_lowercase();
    is_speech_language(&language).then_some(language)
}

/// The download under way or the last one, shared with its thread.
struct Download {
    id: String,
    language: String,
    total_bytes: u64,
    done_bytes: AtomicU64,
    outcome: Mutex<Option<Result<(), (DownloadError, String)>>>,
}

impl Download {
    fn status(&self) -> DownloadStatus {
        let outcome = self.outcome.lock_or_recover().clone();
        let (state, error, detail) = match outcome {
            None => (DownloadState::Running, None, None),
            Some(Ok(())) => (DownloadState::Done, None, None),
            Some(Err((error, detail))) => (DownloadState::Failed, Some(error), Some(detail)),
        };
        DownloadStatus {
            id: self.id.clone(),
            language: self.language.clone(),
            state,
            done_bytes: self.done_bytes.load(Ordering::Relaxed),
            total_bytes: self.total_bytes,
            error,
            detail,
        }
    }

    fn running(&self) -> bool {
        self.outcome.lock_or_recover().is_none()
    }
}

/// Installs and removes Piper voices.
#[derive(Clone)]
pub struct VoiceInstaller {
    inner: Arc<Inner>,
}

struct Inner {
    fetch: Box<dyn Fetch>,
    base_url: String,
    speech: Speech,
    catalog: Mutex<Option<(Instant, Arc<Vec<CatalogVoice>>)>>,
    download: Mutex<Option<Arc<Download>>>,
}

impl VoiceInstaller {
    /// Fetching from `base_url` (ending in `/`) into the voices folder of
    /// `speech`.
    pub fn new(speech: Speech, fetch: Box<dyn Fetch>, base_url: impl Into<String>) -> Self {
        let mut base_url = base_url.into();
        if !base_url.ends_with('/') {
            base_url.push('/');
        }
        VoiceInstaller {
            inner: Arc::new(Inner {
                fetch,
                base_url,
                speech,
                catalog: Mutex::default(),
                download: Mutex::default(),
            }),
        }
    }

    /// From the official catalogue, or the one `SLOTPILOT_VOICES_URL` names.
    pub fn detect(speech: Speech) -> Self {
        let base = std::env::var("SLOTPILOT_VOICES_URL")
            .ok()
            .filter(|url| !url.is_empty())
            .unwrap_or_else(|| DEFAULT_BASE_URL.to_owned());
        Self::new(speech, Box::new(HttpFetch::new()), base)
    }

    fn voices_dir(&self) -> &Path {
        self.inner.speech.voices_dir()
    }

    /// The voices of the catalogue; read anew after an hour. Blocks.
    pub fn catalog(&self) -> Result<Arc<Vec<CatalogVoice>>, InstallError> {
        let mut kept = self.inner.catalog.lock_or_recover();
        if let Some((read, voices)) = kept.as_ref()
            && read.elapsed() < CATALOG_KEPT
        {
            return Ok(voices.clone());
        }
        let url = format!("{}{CATALOG_FILE}", self.inner.base_url);
        let reader = self
            .inner
            .fetch
            .get(&url)
            .map_err(InstallError::CatalogUnavailable)?;
        let mut json = String::new();
        reader
            .take(MAX_CATALOG_BYTES)
            .read_to_string(&mut json)
            .map_err(|error| InstallError::CatalogUnavailable(error.to_string()))?;
        let voices = Arc::new(parse_catalog(&json).map_err(InstallError::CatalogUnavailable)?);
        *kept = Some((Instant::now(), voices.clone()));
        Ok(voices)
    }

    /// The Piper voices in the voices folder.
    pub fn installed(&self) -> Vec<InstalledVoice> {
        piper_voices(self.voices_dir())
            .into_iter()
            .filter_map(|voice| {
                let model = voice.model?;
                let size = |path: &Path| fs::metadata(path).map_or(0, |m| m.len());
                Some(InstalledVoice {
                    size_bytes: size(&model) + size(&config_of(&model)),
                    id: voice.id,
                    language: voice.language?,
                })
            })
            .collect()
    }

    fn is_installed(&self, id: &str) -> bool {
        self.installed().iter().any(|voice| voice.id == id)
    }

    /// The download under way or the last one, if any.
    pub fn download_status(&self) -> Option<DownloadStatus> {
        self.inner
            .download
            .lock_or_recover()
            .as_ref()
            .map(|download| download.status())
    }

    /// Starts downloading voice `id` of the catalogue on a thread of its
    /// own. Blocks while the catalogue is read.
    pub fn start_download(&self, id: &str) -> Result<DownloadStatus, InstallError> {
        let voice = self
            .catalog()?
            .iter()
            .find(|voice| voice.id == id)
            .cloned()
            .ok_or(InstallError::UnknownVoice)?;
        let download = {
            let mut current = self.inner.download.lock_or_recover();
            if current.as_ref().is_some_and(|download| download.running()) {
                return Err(InstallError::DownloadRunning);
            }
            if self.is_installed(id) {
                return Err(InstallError::VoiceExists);
            }
            let download = Arc::new(Download {
                id: voice.id.clone(),
                language: voice.language.clone(),
                total_bytes: voice.size_bytes,
                done_bytes: AtomicU64::new(0),
                outcome: Mutex::new(None),
            });
            *current = Some(download.clone());
            download
        };
        let installer = self.clone();
        let thread = download.clone();
        std::thread::Builder::new()
            .name("voice download".into())
            .spawn(move || {
                let outcome = installer.download(&voice, &thread);
                match &outcome {
                    Ok(()) => tracing::info!("voice {} downloaded", voice.id),
                    Err((_, detail)) => {
                        tracing::warn!("voice {} not downloaded: {detail}", voice.id)
                    }
                }
                *thread.outcome.lock_or_recover() = Some(outcome);
            })
            .map_err(InstallError::Io)?;
        Ok(download.status())
    }

    /// Downloads the config, then the model, and installs both.
    fn download(
        &self,
        voice: &CatalogVoice,
        progress: &Download,
    ) -> Result<(), (DownloadError, String)> {
        let write = |error: io::Error| (DownloadError::Write, error.to_string());
        let folder = self.voices_dir().join(&voice.language);
        let model_path = model_of(&folder, &voice.id);
        let mut config = AtomicFile::beside(&config_of(&model_path)).map_err(write)?;
        let mut model = AtomicFile::beside(&model_path).map_err(write)?;
        self.fetch_file(&voice.config, &mut config, progress)?;
        self.fetch_file(&voice.model, &mut model, progress)?;
        self.place(&folder, &voice.id, model, config).map_err(write)
    }

    /// Fetches `file` into `out`, checking size and digest on the way.
    fn fetch_file(
        &self,
        file: &CatalogFile,
        out: &mut AtomicFile,
        progress: &Download,
    ) -> Result<(), (DownloadError, String)> {
        let url = format!("{}{}", self.inner.base_url, file.path);
        let mut reader = self
            .inner
            .fetch
            .get(&url)
            .map_err(|detail| (DownloadError::Network, detail))?;
        let write = |error: io::Error| (DownloadError::Write, error.to_string());
        let mut digest = Md5::new();
        let mut received: u64 = 0;
        let mut buffer = vec![0; 64 * 1024];
        loop {
            let read = reader
                .read(&mut buffer)
                .map_err(|error| (DownloadError::Network, error.to_string()))?;
            if read == 0 {
                break;
            }
            received += read as u64;
            if received > file.size {
                return Err((
                    DownloadError::Checksum,
                    format!("{} is larger than the catalogue says", file.path),
                ));
            }
            digest.update(&buffer[..read]);
            out.write_all(&buffer[..read]).map_err(write)?;
            progress
                .done_bytes
                .fetch_add(read as u64, Ordering::Relaxed);
        }
        let hex = hex(&digest.finalize());
        if received != file.size || hex != file.md5 {
            return Err((
                DownloadError::Checksum,
                format!("{} does not match the catalogue", file.path),
            ));
        }
        Ok(())
    }

    /// Gives the files of voice `id` their names, the config first so the
    /// model never shows without it, and forgets cached speech.
    fn place(
        &self,
        folder: &Path,
        id: &str,
        model: AtomicFile,
        config: AtomicFile,
    ) -> io::Result<()> {
        let model_path = model_of(folder, id);
        let config_path = config_of(&model_path);
        config.commit(&config_path)?;
        if let Err(error) = model.commit(&model_path) {
            let _ = fs::remove_file(&config_path);
            return Err(error);
        }
        self.inner.speech.forget_cache();
        Ok(())
    }

    /// A new temporary file in the voices folder for an uploaded model, so
    /// it can be renamed into place.
    pub fn upload_file(&self) -> io::Result<AtomicFile> {
        AtomicFile::create_in(self.voices_dir(), UPLOAD_PREFIX)
    }

    /// Installs an uploaded voice: the model in `model` (from
    /// `upload_file`), sent as `file_name`, with its `config`.
    pub fn install_upload(
        &self,
        model: AtomicFile,
        file_name: &str,
        config: &[u8],
    ) -> Result<InstalledVoice, InstallError> {
        let id = Path::new(file_name)
            .file_name()
            .and_then(OsStr::to_str)
            .and_then(|name| name.strip_suffix(".onnx"))
            .filter(|id| is_voice_id(id))
            .ok_or(InstallError::InvalidVoice)?;
        let language = config_language(config).ok_or(InstallError::InvalidVoice)?;
        let model_size = model.file().metadata()?.len();
        if model_size == 0 {
            return Err(InstallError::InvalidVoice);
        }
        if model_size > MAX_MODEL_BYTES || config.len() as u64 > MAX_CONFIG_BYTES {
            return Err(InstallError::TooLarge);
        }
        if self
            .inner
            .download
            .lock_or_recover()
            .as_ref()
            .is_some_and(|download| download.running() && download.id == id)
        {
            return Err(InstallError::DownloadRunning);
        }
        if self.is_installed(id) {
            return Err(InstallError::VoiceExists);
        }
        let folder = self.voices_dir().join(&language);
        let mut config_file = AtomicFile::beside(&config_of(&model_of(&folder, id)))?;
        config_file.write_all(config)?;
        self.place(&folder, id, model, config_file)?;
        tracing::info!("voice {id} uploaded for language {language}");
        Ok(InstalledVoice {
            id: id.to_owned(),
            language,
            size_bytes: model_size + config.len() as u64,
        })
    }

    /// Removes the installed voice `id`, model and config.
    pub fn delete(&self, id: &str) -> Result<(), InstallError> {
        let models: Vec<PathBuf> = piper_voices(self.voices_dir())
            .into_iter()
            .filter(|voice| voice.id == id)
            .filter_map(|voice| voice.model)
            .collect();
        if models.is_empty() {
            return Err(InstallError::UnknownVoice);
        }
        for model in models {
            fs::remove_file(&model)?;
            let _ = fs::remove_file(config_of(&model));
        }
        self.inner.speech.forget_cache();
        tracing::info!("voice {id} removed");
        Ok(())
    }
}

/// Removes what downloads and uploads cut off left behind in the voices
/// folder `voices_dir` and its folders per language.
pub fn remove_temporary(voices_dir: &Path, files: &mut TemporaryFiles) {
    files.remove_in(voices_dir, &[UPLOAD_PREFIX], |_| false);
    // None yet, or one that cannot be read, which the line above said.
    let Ok(entries) = fs::read_dir(voices_dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_str().is_some_and(is_speech_language) {
            files.remove_in(&entry.path(), &[], |name| {
                name.strip_suffix(".json")
                    .unwrap_or(name)
                    .strip_suffix(".onnx")
                    .is_some_and(is_voice_id)
            });
        }
    }
}

/// The model file of the voice `id` in the folder of its language.
fn model_of(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("{id}.onnx"))
}

/// The config file of a model: `<name>.onnx.json`.
fn config_of(model: &Path) -> PathBuf {
    let mut name = model.as_os_str().to_owned();
    name.push(".json");
    PathBuf::from(name)
}

#[cfg(test)]
pub mod tests {
    use std::collections::HashMap;
    use std::sync::mpsc;

    use serde_json::json;
    use tempfile::TempDir;

    use super::*;
    use crate::speech::tests::{add_voice, speech};
    use crate::speech::{CACHE_FOLDER, VOICES_FOLDER};

    pub const BASE: &str = "https://voices.example/";

    /// Serves files from memory; a missing one fails. A file named in
    /// `gate` waits for a signal before it is served.
    #[derive(Default)]
    pub struct FakeFetch {
        pub files: Mutex<HashMap<String, Vec<u8>>>,
        pub asked: Mutex<Vec<String>>,
        pub gate: Mutex<Option<(String, mpsc::Receiver<()>)>>,
    }

    impl Fetch for Arc<FakeFetch> {
        fn get(&self, url: &str) -> Result<Box<dyn Read + Send>, String> {
            self.asked.lock_or_recover().push(url.to_owned());
            let gate = self.gate.lock_or_recover().take();
            if let Some((name, receiver)) = gate {
                if url.ends_with(&name) {
                    receiver.recv().unwrap();
                } else {
                    *self.gate.lock_or_recover() = Some((name, receiver));
                }
            }
            let body = self
                .files
                .lock_or_recover()
                .get(url)
                .cloned()
                .ok_or_else(|| format!("404 for {url}"))?;
            Ok(Box::new(io::Cursor::new(body)))
        }
    }

    pub const MODEL: &[u8] = b"onnx model bytes";
    pub const CONFIG: &[u8] = br#"{"audio": {"sample_rate": 22050}, "espeak": {"voice": "de"}}"#;

    fn md5_of(bytes: &[u8]) -> String {
        hex(&Md5::digest(bytes))
    }

    fn entry(id: &str, family: &str, model: &[u8], config: &[u8]) -> Value {
        let dir = format!("{family}/{id}");
        json!({
            "key": id,
            "name": "thorsten",
            "language": {"code": "de_DE", "family": family},
            "quality": "medium",
            "num_speakers": 1,
            "files": {
                format!("{dir}/{id}.onnx"): {"size_bytes": model.len(), "md5_digest": md5_of(model)},
                format!("{dir}/{id}.onnx.json"): {"size_bytes": config.len(), "md5_digest": md5_of(config)},
                format!("{dir}/MODEL_CARD"): {"size_bytes": 10, "md5_digest": md5_of(b"card")},
            },
        })
    }

    /// A catalogue with one German voice whose files are served.
    pub fn fake_fetch() -> Arc<FakeFetch> {
        let fetch = Arc::new(FakeFetch::default());
        let id = "de_DE-thorsten-medium";
        let catalog = json!({ id: entry(id, "de", MODEL, CONFIG) });
        let mut files = fetch.files.lock_or_recover();
        files.insert(
            format!("{BASE}voices.json"),
            catalog.to_string().into_bytes(),
        );
        files.insert(format!("{BASE}de/{id}/{id}.onnx"), MODEL.to_vec());
        files.insert(format!("{BASE}de/{id}/{id}.onnx.json"), CONFIG.to_vec());
        drop(files);
        fetch
    }

    pub fn installer(fetch: Arc<FakeFetch>) -> (VoiceInstaller, TempDir) {
        let (speech, _, folder) = speech(true, true);
        (VoiceInstaller::new(speech, Box::new(fetch), BASE), folder)
    }

    fn wait_until_done(installer: &VoiceInstaller) -> DownloadStatus {
        for _ in 0..500 {
            let status = installer.download_status().unwrap();
            if status.state != DownloadState::Running {
                return status;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the download did not end");
    }

    #[test]
    fn the_catalogue_lists_sensible_voices_by_language() {
        let catalog = json!({
            "en_GB-alan-low": entry("en_GB-alan-low", "en", b"m", b"c"),
            "de_DE-thorsten-medium": entry("de_DE-thorsten-medium", "de", MODEL, CONFIG),
            "bad-path": {
                "key": "bad-path", "language": {"family": "de"},
                "files": {
                    "../bad-path.onnx": {"size_bytes": 1, "md5_digest": md5_of(b"x")},
                    "x/bad-path.onnx.json": {"size_bytes": 1, "md5_digest": md5_of(b"x")},
                },
            },
            "no-config": {
                "key": "no-config", "language": {"family": "de"},
                "files": {"x/no-config.onnx": {"size_bytes": 1, "md5_digest": md5_of(b"x")}},
            },
            "German": entry("de_DE-x", "German", b"m", b"c"),
        });
        let voices = parse_catalog(&catalog.to_string()).unwrap();
        let ids: Vec<_> = voices.iter().map(|voice| voice.id.as_str()).collect();
        assert_eq!(ids, ["de_DE-thorsten-medium", "en_GB-alan-low"]);
        let voice = &voices[0];
        assert_eq!(voice.language, "de");
        assert_eq!(voice.locale, "de_DE");
        assert_eq!(voice.name, "thorsten");
        assert_eq!(voice.quality, "medium");
        assert_eq!(voice.speakers, 1);
        assert_eq!(voice.size_bytes, (MODEL.len() + CONFIG.len()) as u64);
        assert!(parse_catalog("[]").is_err());
        assert!(parse_catalog("not json").is_err());
    }

    #[test]
    fn the_catalogue_is_read_once_and_kept() {
        let fetch = fake_fetch();
        let (installer, _folder) = installer(fetch.clone());
        assert_eq!(installer.catalog().unwrap().len(), 1);
        assert_eq!(installer.catalog().unwrap().len(), 1);
        assert_eq!(fetch.asked.lock_or_recover().len(), 1);
    }

    #[test]
    fn an_unreachable_catalogue_says_why() {
        let (installer, _folder) = installer(Arc::new(FakeFetch::default()));
        match installer.catalog() {
            Err(InstallError::CatalogUnavailable(detail)) => assert!(detail.contains("404")),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_downloaded_voice_is_installed_whole() {
        let (installer, folder) = installer(fake_fetch());
        let cache = folder.path().join(CACHE_FOLDER);
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("old.wav"), "RIFF").unwrap();
        let status = installer.start_download("de_DE-thorsten-medium").unwrap();
        assert_eq!(status.total_bytes, (MODEL.len() + CONFIG.len()) as u64);
        let status = wait_until_done(&installer);
        assert_eq!(status.state, DownloadState::Done, "{status:?}");
        assert_eq!(status.done_bytes, status.total_bytes);
        let dir = folder.path().join(VOICES_FOLDER).join("de");
        assert_eq!(
            fs::read(dir.join("de_DE-thorsten-medium.onnx")).unwrap(),
            MODEL
        );
        assert_eq!(
            fs::read(dir.join("de_DE-thorsten-medium.onnx.json")).unwrap(),
            CONFIG
        );
        assert_eq!(
            installer.installed(),
            [InstalledVoice {
                id: "de_DE-thorsten-medium".into(),
                language: "de".into(),
                size_bytes: status.total_bytes,
            }]
        );
        // Cached speech of a voice of the same name may be another's.
        assert!(!cache.join("old.wav").exists());
        assert!(matches!(
            installer.start_download("de_DE-thorsten-medium"),
            Err(InstallError::VoiceExists)
        ));
    }

    #[test]
    fn a_damaged_download_leaves_nothing_behind() {
        let fetch = fake_fetch();
        let id = "de_DE-thorsten-medium";
        fetch
            .files
            .lock_or_recover()
            .insert(format!("{BASE}de/{id}/{id}.onnx"), b"other bytes!".to_vec());
        let (installer, folder) = installer(fetch);
        installer.start_download(id).unwrap();
        let status = wait_until_done(&installer);
        assert_eq!(status.state, DownloadState::Failed);
        assert_eq!(status.error, Some(DownloadError::Checksum));
        let dir = folder.path().join(VOICES_FOLDER).join("de");
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
        assert!(installer.installed().is_empty());
    }

    #[test]
    fn a_missing_file_fails_as_network() {
        let fetch = fake_fetch();
        let id = "de_DE-thorsten-medium";
        fetch
            .files
            .lock_or_recover()
            .remove(&format!("{BASE}de/{id}/{id}.onnx"));
        let (installer, _folder) = installer(fetch);
        installer.start_download(id).unwrap();
        let status = wait_until_done(&installer);
        assert_eq!(status.error, Some(DownloadError::Network));
        assert!(status.detail.unwrap().contains("404"));
    }

    #[test]
    fn one_download_runs_at_a_time_and_only_of_the_catalogue() {
        let fetch = fake_fetch();
        let (installer, _folder) = installer(fetch.clone());
        assert!(matches!(
            installer.start_download("xx_XX-nobody-low"),
            Err(InstallError::UnknownVoice)
        ));
        let (release, gate) = mpsc::channel();
        *fetch.gate.lock_or_recover() = Some((".onnx.json".into(), gate));
        installer.start_download("de_DE-thorsten-medium").unwrap();
        assert!(matches!(
            installer.start_download("de_DE-thorsten-medium"),
            Err(InstallError::DownloadRunning)
        ));
        release.send(()).unwrap();
        assert_eq!(wait_until_done(&installer).state, DownloadState::Done);
    }

    fn upload(installer: &VoiceInstaller, bytes: &[u8]) -> AtomicFile {
        let mut file = installer.upload_file().unwrap();
        file.write_all(bytes).unwrap();
        file
    }

    #[test]
    fn an_uploaded_voice_goes_to_the_language_of_its_config() {
        let (installer, folder) = installer(fake_fetch());
        let config =
            br#"{"audio": {}, "language": {"family": "en"}, "espeak": {"voice": "en-us"}}"#;
        let model = upload(&installer, MODEL);
        let voice = installer
            .install_upload(model, "en_US-amy-low.onnx", config)
            .unwrap();
        assert_eq!(voice.language, "en");
        let dir = folder.path().join(VOICES_FOLDER).join("en");
        assert_eq!(fs::read(dir.join("en_US-amy-low.onnx")).unwrap(), MODEL);
        assert_eq!(installer.installed().len(), 1);
        // No upload file is left over.
        let left: Vec<_> = fs::read_dir(folder.path().join(VOICES_FOLDER))
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_file())
            .collect();
        assert!(left.is_empty(), "{left:?}");

        let again = upload(&installer, MODEL);
        assert!(matches!(
            installer.install_upload(again, "en_US-amy-low.onnx", config),
            Err(InstallError::VoiceExists)
        ));
    }

    #[test]
    fn an_upload_must_be_a_piper_voice() {
        let (installer, _folder) = installer(fake_fetch());
        for (name, model, config) in [
            ("voice.zip", MODEL, CONFIG),
            (".onnx", MODEL, CONFIG),
            ("ok.onnx", MODEL, b"not json".as_slice()),
            (
                "ok.onnx",
                MODEL,
                br#"{"espeak": {"voice": "de"}}"#.as_slice(),
            ),
            ("ok.onnx", MODEL, br#"{"audio": {}}"#.as_slice()),
            ("ok.onnx", b"".as_slice(), CONFIG),
        ] {
            let file = upload(&installer, model);
            let result = installer.install_upload(file, name, config);
            assert!(
                matches!(result, Err(InstallError::InvalidVoice)),
                "{name}: {result:?}"
            );
        }
        // A path in the file name counts by its last part.
        let file = upload(&installer, MODEL);
        let voice = installer
            .install_upload(file, "C:/models/de_DE-x-low.onnx", CONFIG)
            .unwrap();
        assert_eq!(voice.id, "de_DE-x-low");
    }

    #[test]
    fn the_language_comes_from_the_config() {
        assert_eq!(config_language(CONFIG).as_deref(), Some("de"));
        assert_eq!(
            config_language(br#"{"audio": {}, "espeak": {"voice": "pt-br"}}"#).as_deref(),
            Some("pt")
        );
        assert_eq!(
            config_language(
                br#"{"audio": {}, "language": {"family": "fr"}, "espeak": {"voice": "de"}}"#
            )
            .as_deref(),
            Some("fr")
        );
        assert_eq!(
            config_language(br#"{"audio": {}, "espeak": {"voice": "German"}}"#),
            None
        );
    }

    #[test]
    fn an_installed_voice_is_removed_with_its_config() {
        let (installer, folder) = installer(fake_fetch());
        add_voice(folder.path(), "de", "de_DE-a");
        add_voice(folder.path(), "de", "de_DE-b");
        installer.delete("de_DE-a").unwrap();
        let ids: Vec<_> = installer.installed().into_iter().map(|v| v.id).collect();
        assert_eq!(ids, ["de_DE-b"]);
        let dir = folder.path().join(VOICES_FOLDER).join("de");
        assert!(!dir.join("de_DE-a.onnx.json").exists());
        assert!(matches!(
            installer.delete("de_DE-a"),
            Err(InstallError::UnknownVoice)
        ));
        assert!(matches!(
            installer.delete("../de/de_DE-b"),
            Err(InstallError::UnknownVoice)
        ));
    }

    #[test]
    fn installed_voices_are_listed_also_without_piper() {
        let (speech, _, folder) = speech(false, true);
        add_voice(folder.path(), "de", "de_DE-a");
        let installer = VoiceInstaller::new(speech, Box::new(fake_fetch()), BASE);
        assert_eq!(installer.installed().len(), 1);
    }

    #[test]
    fn voice_ids_are_plain_names() {
        for id in ["de_DE-thorsten-medium", "en_US-libritts_r-medium", "a.b"] {
            assert!(is_voice_id(id), "{id}");
        }
        for id in ["", ".hidden", "a/b", "a\\b", "ä", "-x"] {
            assert!(!is_voice_id(id), "{id}");
        }
    }
}
