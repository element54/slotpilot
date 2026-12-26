//! What a speech engine of the service has to do ([`SpeechEngine`]). The
//! rest is done once for all of them: the cache (`speech.rs`), the queue
//! with its time limits (`speech_queue.rs`), and speech prepared ahead
//! (`speech_prepare.rs`).
//!
//! An engine may run a program for each text, as Piper and eSpeak NG do
//! (`speech_programs.rs`), ask a server over HTTP or keep a process
//! running: nothing outside it knows.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub enum Engine {
    #[serde(rename = "piper")]
    Piper,
    #[serde(rename = "espeak-ng")]
    EspeakNg,
}

impl Engine {
    /// Its name in the cache keys, which never changes.
    pub fn name(self) -> &'static str {
        match self {
            Engine::Piper => "piper",
            Engine::EspeakNg => "espeak-ng",
        }
    }
}

impl fmt::Display for Engine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Engine::Piper => "Piper",
            Engine::EspeakNg => "eSpeak NG",
        })
    }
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

impl Voice {
    pub fn speaks(&self, language: &str) -> bool {
        self.language.as_deref().is_none_or(|own| own == language)
    }
}

/// Tells an engine at work to stop, because its time is up or an
/// announcement needs it.
#[derive(Debug, Default)]
pub struct Stop(AtomicBool);

impl Stop {
    pub fn set(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

type Speak = dyn Fn(&Path, &Stop) -> io::Result<()> + Send + Sync;

/// A text an engine is ready to speak.
#[derive(Clone)]
pub struct Utterance {
    /// The text as the engine writes it for itself, e.g. with words spelled
    /// as they sound. It is a part of the cache key, so it has to hold
    /// everything the engine makes of the text and its settings: speech
    /// written otherwise is never taken from the cache.
    pub written: String,
    speak: Arc<Speak>,
}

impl Utterance {
    /// `speak` writes a WAV file to the path it is given and returns once
    /// it is complete. It looks at [`Stop`] every few milliseconds, and once
    /// that is set ends with an error, leaving nothing at work.
    pub fn new(
        written: String,
        speak: impl Fn(&Path, &Stop) -> io::Result<()> + Send + Sync + 'static,
    ) -> Self {
        Self {
            written,
            speak: Arc::new(speak),
        }
    }

    pub fn speak(&self, output: &Path, stop: &Stop) -> io::Result<()> {
        (self.speak)(output, stop)
    }
}

/// A speech engine of the service.
pub trait SpeechEngine: Send + Sync {
    fn engine(&self) -> Engine;

    /// Whether it can be used at all, e.g. its program was found.
    fn ready(&self) -> bool;

    /// The voices that can speak now, the default of each language first;
    /// none unless it is ready. Asked anew for every announcement, so it
    /// must be quick.
    fn voices(&self) -> Vec<Voice>;

    /// `text`, as it is shown, to be spoken in `language` by `voice`, one of
    /// its own. How it is written for the engine is up to the engine alone.
    /// Quick too: the work is done by [`Utterance::speak`]. `None` if it
    /// cannot speak now.
    fn utterance(&self, voice: &Voice, language: &str, text: &str) -> Option<Utterance>;

    /// Itself for the start-up log.
    fn describe(&self) -> String;
}
