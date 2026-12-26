//! The speech table at work: finds who speaks for an entry of the speech
//! settings and has it speak within the time set there.
//!
//! A display goes through the table itself, as only it knows whether its
//! browser speaks, and asks for one entry at a time ([`SpeechTable::speak`]).
//! The service counts how the entries do, for all displays together, and
//! probes those that keep failing (`speech_health.rs`): one that is paused
//! still gives out what was spoken before, but makes nothing new. What came
//! too late is made in the
//! background for the next time (`speech_late.rs`).

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use slotpilot_core::LockExt;
use slotpilot_store::{SpeechEntryKind, SpeechSettings};

use crate::speech::{Failure, FailureReason, Keep, Probed, Speech, SpeechError, checked};
use crate::speech_engine::Voice;
use crate::speech_health::{Change, Health, PAUSE, Paused, Verdict};
use crate::speech_late::{Late, LateText};
use crate::speech_queue::{Caller, Patience};
use crate::speech_voices::{entry_voice, known_languages, own_voice};

/// How long the last entry a display can ask may take, in seconds: nobody
/// would speak in its place.
pub const LAST_ENTRY_S: u32 = 15;

/// What a display asks an entry to speak.
#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub entry: &'a str,
    pub language: &'a str,
    pub text: &'a str,
    pub keep: Keep,
    /// The display has nobody to ask after this entry.
    pub last: bool,
    /// When the request came in.
    pub asked: Instant,
    /// Who asks, if it may go before the answer.
    pub caller: Option<&'a Caller>,
}

/// The speech entries of the settings and who speaks for them; cloned
/// handles share how the entries do.
#[derive(Clone)]
pub struct SpeechTable {
    inner: Arc<Inner>,
}

struct Inner {
    speech: Speech,
    settings: Box<dyn Fn() -> SpeechSettings + Send + Sync>,
    record: Mutex<Record>,
    /// Another probe is due.
    probe_due: Condvar,
    /// How long an entry is paused.
    pause: Duration,
    /// Told when a text came too late.
    on_late: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

/// How the entries did.
struct Record {
    basis: Basis,
    health: Health,
    late: Late,
    /// The thread that probes is there ([`SpeechTable::probe_while_due`]).
    probing: bool,
}

impl Record {
    fn new(basis: Basis, pause: Duration) -> Self {
        Record {
            basis,
            health: Health::new(pause),
            late: Late::default(),
            probing: false,
        }
    }
}

/// What a [`Record`] belongs to: with other settings or voices it starts
/// again.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Basis {
    settings: SpeechSettings,
    voices: u64,
}

impl SpeechTable {
    /// `settings` gives the speech settings as they are now.
    pub fn new(
        speech: Speech,
        settings: impl Fn() -> SpeechSettings + Send + Sync + 'static,
    ) -> Self {
        let basis = Basis {
            settings: settings(),
            voices: speech.voices_revision(),
        };
        SpeechTable {
            inner: Arc::new(Inner {
                speech,
                settings: Box::new(settings),
                record: Mutex::new(Record::new(basis, PAUSE)),
                probe_due: Condvar::new(),
                pause: PAUSE,
                on_late: OnceLock::new(),
            }),
        }
    }

    #[cfg(test)]
    pub fn with_pause(mut self, pause: Duration) -> Self {
        let inner = Arc::get_mut(&mut self.inner).expect("not in use yet");
        inner.pause = pause;
        inner.record.get_mut().unwrap().health = Health::new(pause);
        self
    }

    pub fn speech(&self) -> &Speech {
        &self.inner.speech
    }

    pub fn settings(&self) -> SpeechSettings {
        (self.inner.settings)()
    }

    fn basis(&self) -> Basis {
        Basis {
            settings: self.settings(),
            voices: self.speech().voices_revision(),
        }
    }

    /// How the entries do under the settings and voices of now.
    fn record(&self) -> MutexGuard<'_, Record> {
        let mut record = self.inner.record.lock_or_recover();
        let basis = self.basis();
        if record.basis != basis {
            *record = Record {
                probing: record.probing,
                ..Record::new(basis, self.inner.pause)
            };
        }
        record
    }

    /// Calls `listener` from now on when a text came too late and waits to
    /// be made ([`late_text`](Self::late_text)); only the first listener
    /// given counts.
    pub fn on_late(&self, listener: impl Fn() + Send + Sync + 'static) {
        let _ = self.inner.on_late.set(Box::new(listener));
    }

    /// The text to make now for the next time, if any; the same one until
    /// it is [`late_text_done`](Self::late_text_done).
    pub fn late_text(&self) -> Option<LateText> {
        self.record().late.next(Instant::now()).cloned()
    }

    /// Notes that `text` was tried, whether or not it was `made`.
    pub fn late_text_done(&self, text: &LateText, made: bool) {
        self.record().late.done(text, made, Instant::now());
    }

    /// The WAV file in which an entry says a text. Blocks until it is there
    /// or the time for the entry is up.
    pub fn speak(&self, request: &Request) -> Result<PathBuf, SpeechError> {
        let Request {
            language,
            keep,
            last,
            caller,
            ..
        } = *request;
        let text = &checked(language, request.text)?;
        let basis = self.basis();
        let entry = basis
            .settings
            .entries
            .iter()
            .find(|entry| entry.id == request.entry)
            .filter(|entry| entry.on && entry.kind != SpeechEntryKind::Browser)
            .ok_or(SpeechError::UnknownEntry)?;
        let entries = &basis.settings.entries;
        let voices = self.speech().voices();
        let voice = own_voice(entry, entries, language, &voices)
            .cloned()
            .ok_or(SpeechError::Unavailable)?;
        if let Some(path) = self.speech().finished(&voice, language, text, keep)? {
            return Ok(path);
        }
        if !last && self.record().health.is_paused(&entry.id, language) {
            return Err(SpeechError::Failed(Failure {
                reason: FailureReason::Paused,
                message: "paused after errors".to_owned(),
                reports: false,
            }));
        }
        let mut seconds = basis.settings.fallback_after_s;
        if last {
            seconds = seconds.max(LAST_ENTRY_S);
        }
        let limit = Duration::from_secs(seconds.into());
        let patience = Patience::InAll {
            asked: request.asked,
            limit,
        };
        let result = self
            .speech()
            .synthesize_voice(&voice, language, text, keep, patience, caller);
        let in_time = Duration::from_secs(basis.settings.fallback_after_s.into());
        let verdict = match &result {
            // The last one may have taken longer than another has.
            Ok(spoken) if spoken.reports && spoken.took <= in_time => Verdict::Spoke,
            Err(SpeechError::Failed(failure)) if failure.reports => Verdict::Failed,
            // Those who still wait will tell.
            Err(SpeechError::Gone { others: true, .. }) => Verdict::Unknown,
            Err(SpeechError::Gone { worked, .. }) => Verdict::BrokenOff {
                worked: *worked,
                limit,
            },
            _ => Verdict::Unknown,
        };
        let too_late = matches!(
            &result,
            Err(SpeechError::Failed(failure)) if failure.reason == FailureReason::Timeout
        );
        // Also if only others before it took the time.
        let make_later = too_late && keep == Keep::Cache && basis.settings.prepare;
        let mut record = self.record();
        // How it did under other settings says nothing about these.
        if record.basis == basis {
            // Anyone may ask in any language: only those that somebody may
            // hear are kept count of.
            if known_languages(entries, &voices).contains(language) {
                record.health.note(&entry.id, language, verdict);
            }
            if make_later {
                record.late.add(LateText {
                    voice: voice.clone(),
                    language: language.to_owned(),
                    text: text.clone(),
                });
            }
            self.probe_if_due(record);
            if make_later && let Some(listener) = self.inner.on_late.get() {
                listener();
            }
        }
        result.map(|spoken| spoken.path)
    }

    /// Has the thread that probes look at `record`, if a probe is due now or
    /// later.
    fn probe_if_due(&self, mut record: MutexGuard<Record>) {
        if record.health.next_probe().is_none() {
            return;
        }
        if record.probing {
            self.inner.probe_due.notify_all();
            return;
        }
        let table = self.clone();
        let thread = std::thread::Builder::new().name("speech probe".into());
        match thread.spawn(move || table.probe_while_due()) {
            Ok(_) => record.probing = true,
            Err(error) => tracing::warn!("cannot probe the speech entries: {error}"),
        }
    }

    /// Makes one probe after the other when it is due, until none is.
    fn probe_while_due(&self) {
        let mut record = self.record();
        loop {
            let Some(due) = record.health.next_probe() else {
                record.probing = false;
                return;
            };
            let wait = due
                .at
                .map(|at| at.saturating_duration_since(Instant::now()))
                .unwrap_or_default();
            if !wait.is_zero() {
                let waited = self.inner.probe_due.wait_timeout(record, wait);
                drop(waited.unwrap_or_else(PoisonError::into_inner));
                // The settings may have changed.
                record = self.record();
                continue;
            }
            let basis = record.basis.clone();
            drop(record);
            let found = self.probe(&basis.settings, &due.entry, &due.language);
            record = self.record();
            // What it found under other settings says nothing about these.
            if record.basis != basis {
                continue;
            }
            let (entry, language) = (&due.entry, &due.language);
            let change = record
                .health
                .probed(entry, language, &found, Instant::now());
            match (change, found) {
                (Change::Paused, Probed::Fails(why)) => {
                    tracing::warn!("speech entry {entry} ({language}) paused: {why}");
                }
                (Change::SpeaksAgain, _) => {
                    tracing::info!("speech entry {entry} ({language}) speaks again");
                }
                (_, found) => tracing::debug!("speech entry {entry} ({language}): {found:?}"),
            }
        }
    }

    /// Finds out whether the entry with this `id` speaks `language` in its
    /// time.
    fn probe(&self, settings: &SpeechSettings, id: &str, language: &str) -> Probed {
        let entries = &settings.entries;
        let voices = self.speech().voices();
        let voice = entries
            .iter()
            .find(|entry| entry.id == id)
            .and_then(|entry| own_voice(entry, entries, language, &voices));
        let limit = Duration::from_secs(settings.fallback_after_s.into());
        match voice {
            Some(voice) => self.speech().probe(voice, language, limit),
            None => Probed::Unknown,
        }
    }

    /// The WAV file that says `text` for one who names no entry: in the
    /// voice of the id `voice` if that can, without one in the voice of the
    /// first entry of the service that can, else in the language's default.
    /// Waits as long as it takes unless `caller` goes, and counts for no
    /// entry.
    pub fn speak_in(
        &self,
        language: &str,
        voice: Option<&str>,
        text: &str,
        keep: Keep,
        caller: Option<&Caller>,
    ) -> Result<PathBuf, SpeechError> {
        let text = checked(language, text)?;
        let entries = match voice {
            Some(_) => Vec::new(),
            None => self.settings().entries,
        };
        let voices = self.speech().voices();
        let voice = entries
            .iter()
            .filter(|entry| entry.on)
            .find_map(|entry| entry_voice(entry, language, &voices).cloned())
            .or_else(|| self.speech().choose(language, voice))
            .ok_or(SpeechError::Unavailable)?;
        let speech = self.speech();
        speech
            .synthesize_voice(
                &voice,
                language,
                &text,
                keep,
                speech.usual_patience(),
                caller,
            )
            .map(|spoken| spoken.path)
    }

    /// The voice to prepare announcements in `language` with: that of the
    /// first entry a display asks. `None` if nobody speaks, or the browser
    /// comes first.
    pub fn voice_to_prepare(&self, language: &str) -> Option<Voice> {
        let settings = self.settings();
        let voices = self.speech().voices();
        let mut entries = settings.entries.iter().filter(|entry| {
            settings.speak && entry.on && entry.language.as_deref().is_none_or(|l| l == language)
        });
        entries
            .find_map(|entry| match entry.kind {
                SpeechEntryKind::Browser => Some(None),
                _ => entry_voice(entry, language, &voices).cloned().map(Some),
            })
            .flatten()
    }

    /// The entries paused now.
    pub fn paused(&self) -> Vec<Paused> {
        self.record().health.paused(Instant::now())
    }
}

#[cfg(test)]
pub mod tests {
    use std::fs;
    use std::thread::{JoinHandle, spawn};

    use slotpilot_store::SpeechEntry;
    use slotpilot_store::speech_entries::default_entries;

    use super::*;
    use crate::speech::PROBE_TEXT;
    use crate::speech::tests::{Step, Steps, add_voice, step_speech, until};
    use crate::speech_engine::Engine;

    /// A table on settings that the test changes. Its entries have a minute,
    /// so only a test that wants it runs out of time.
    pub fn table(speech: &Speech) -> (SpeechTable, Arc<Mutex<SpeechSettings>>) {
        let settings = Arc::new(Mutex::new(SpeechSettings {
            fallback_after_s: 60,
            ..SpeechSettings::default()
        }));
        let source = settings.clone();
        let table = SpeechTable::new(speech.clone(), move || source.lock_or_recover().clone());
        (table, settings)
    }

    fn entry(id: &str, language: Option<&str>, kind: SpeechEntryKind) -> SpeechEntry {
        SpeechEntry {
            id: id.to_owned(),
            on: true,
            language: language.map(str::to_owned),
            kind,
        }
    }

    fn piper(voice: Option<&str>) -> SpeechEntryKind {
        SpeechEntryKind::Piper {
            voice: voice.map(str::to_owned),
        }
    }

    struct Fixture {
        table: SpeechTable,
        settings: Arc<Mutex<SpeechSettings>>,
        steps: Steps,
        folder: tempfile::TempDir,
    }

    /// Two German voices and an English one of Piper, and eSpeak NG. No
    /// pause ends during a test.
    fn fixture() -> Fixture {
        fixture_with(Duration::from_secs(3600))
    }

    /// [`fixture`] with pauses this long.
    fn fixture_with(pause: Duration) -> Fixture {
        let (speech, steps, folder) = step_speech(true, true);
        add_voice(folder.path(), "de", "de_DE-a");
        add_voice(folder.path(), "de", "de_DE-b");
        add_voice(folder.path(), "en", "en_GB-a");
        let (table, settings) = table(&speech);
        Fixture {
            table: table.with_pause(pause),
            settings,
            steps,
            folder,
        }
    }

    type Answer = Result<PathBuf, SpeechError>;

    pub fn request<'a>(entry: &'a str, language: &'a str, text: &'a str) -> Request<'a> {
        Request {
            entry,
            language,
            text,
            keep: Keep::Cache,
            last: false,
            asked: Instant::now(),
            caller: None,
        }
    }

    pub fn reason(answer: Answer) -> FailureReason {
        match answer {
            Err(SpeechError::Failed(failure)) => failure.reason,
            other => panic!("not failed: {other:?}"),
        }
    }

    impl Fixture {
        /// Asks on a thread of its own.
        fn asking(&self, request: Request<'static>) -> JoinHandle<Answer> {
            let table = self.table.clone();
            spawn(move || table.speak(&request))
        }

        fn fail(&self, language: &'static str, text: &'static str) {
            let asked = self.asking(request("piper", language, text));
            self.steps.next().fail();
            assert_eq!(reason(asked.join().unwrap()), FailureReason::Error);
        }

        fn speak(&self, request: Request<'static>) -> PathBuf {
            let asked = self.asking(request);
            self.steps.next().succeed();
            asked.join().unwrap().unwrap()
        }

        fn paused(&self) -> Vec<(String, String)> {
            let paused = self.table.paused().into_iter();
            paused.map(|p| (p.entry, p.language)).collect()
        }

        /// The next run, which is a probe of `piper`.
        fn probe(&self) -> Step {
            let step = self.steps.next();
            assert_eq!(step.job.stdin, PROBE_TEXT);
            step
        }

        /// Whether a probe is to be made now.
        fn is_due(&self) -> bool {
            let due = self.table.record().health.next_probe();
            due.is_some_and(|due| due.at.is_none_or(|at| at <= Instant::now()))
        }

        /// Whether the last probe is done and no other due.
        fn rests(&self) -> bool {
            self.table.record().health.next_probe().is_none()
        }

        /// Has `piper` fail in German until a probe is due, which begins.
        fn fail_until_probed(&self) {
            for text in ["one", "two", "three"] {
                assert_eq!(self.paused(), []);
                assert!(!self.is_due());
                self.fail("de", text);
            }
        }

        /// Pauses `piper` in German.
        fn pause(&self) {
            self.fail_until_probed();
            self.probe().fail();
            until(|| !self.paused().is_empty());
            assert_eq!(self.paused(), [("piper".to_owned(), "de".to_owned())]);
        }
    }

    /// The program and model of the run `asked` needs.
    fn run_of(f: &Fixture, entry: &'static str, language: &'static str) -> String {
        let asked = f.asking(request(entry, language, "Start"));
        let step = f.steps.next();
        let run = format!("{} {:?}", step.job.program.display(), step.job.args);
        step.succeed();
        asked.join().unwrap().unwrap();
        run
    }

    #[test]
    fn an_entry_speaks_with_its_own_voice_or_not_at_all() {
        let f = fixture();
        f.settings.lock_or_recover().entries = vec![
            entry("b", Some("de"), piper(Some("de_DE-b"))),
            entry("gone", Some("de"), piper(Some("gone"))),
            entry("any", None, piper(None)),
            entry("espeak", Some("en"), SpeechEntryKind::EspeakNg),
            entry("browser", None, SpeechEntryKind::Browser),
            SpeechEntry {
                on: false,
                ..entry("off", None, SpeechEntryKind::EspeakNg)
            },
        ];
        assert!(run_of(&f, "b", "de").contains("de_DE-b.onnx"));
        assert!(run_of(&f, "any", "de").contains("de_DE-a.onnx"));
        assert!(run_of(&f, "any", "en").contains("en_GB-a.onnx"));
        assert!(run_of(&f, "espeak", "en").contains("espeak-ng"));
        for (id, language) in [("b", "en"), ("gone", "de"), ("any", "fr"), ("espeak", "de")] {
            let answer = f.table.speak(&request(id, language, "Start"));
            assert!(matches!(answer, Err(SpeechError::Unavailable)), "{id}");
        }
        for id in ["browser", "off", "never"] {
            let answer = f.table.speak(&request(id, "de", "Start"));
            assert!(matches!(answer, Err(SpeechError::UnknownEntry)), "{id}");
        }
        let answer = f.table.speak(&request("any", "Deutsch", "Start"));
        assert!(matches!(answer, Err(SpeechError::BadLanguage)));
        assert!(f.steps.none_left());
    }

    #[test]
    fn an_entry_with_the_voice_of_one_before_it_is_not_asked_for_it() {
        let f = fixture();
        let chosen = entry("piper-de", Some("de"), piper(Some("de_DE-a")));
        f.settings.lock_or_recover().entries = vec![chosen, entry("piper", None, piper(None))];
        let answer = f.table.speak(&request("piper", "de", "Start"));
        assert!(matches!(answer, Err(SpeechError::Unavailable)));
        assert!(f.steps.none_left());
        assert!(run_of(&f, "piper-de", "de").contains("de_DE-a.onnx"));
        assert!(run_of(&f, "piper", "en").contains("en_GB-a.onnx"));
        // Once the voice chosen is missing, the other entry is needed.
        let voices = f.folder.path().join("voices/de");
        fs::remove_file(voices.join("de_DE-a.onnx")).unwrap();
        assert!(run_of(&f, "piper", "de").contains("de_DE-b.onnx"));
    }

    #[test]
    fn a_paused_entry_gives_out_only_what_is_there() {
        let f = fixture();
        let there = f.speak(request("piper", "de", "there"));
        f.pause();
        let paused = f.table.speak(&request("piper", "de", "new"));
        assert_eq!(reason(paused), FailureReason::Paused);
        let again = f.table.speak(&request("piper", "de", "there")).unwrap();
        assert_eq!(again, there);
        // Which says nothing about how it does now.
        assert_eq!(f.paused().len(), 1);
        assert!(f.steps.none_left());
        // Another language and another entry go on.
        f.speak(request("piper", "en", "new"));
        f.speak(request("espeak-ng", "de", "new"));
        assert_eq!(f.paused().len(), 1);
    }

    #[test]
    fn the_last_entry_is_asked_in_spite_of_its_pause() {
        let f = fixture();
        f.pause();
        f.speak(Request {
            last: true,
            ..request("piper", "de", "new")
        });
        // Only a probe ends the pause: this one had more time than others.
        assert_eq!(f.paused().len(), 1);
    }

    #[test]
    fn a_success_between_failures_keeps_an_entry_going() {
        let f = fixture();
        for text in ["one", "two"] {
            f.fail("de", text);
        }
        f.speak(request("piper", "de", "three"));
        for text in ["four", "five"] {
            f.fail("de", text);
        }
        f.fail("en", "one");
        assert!(!f.is_due());
    }

    #[test]
    fn displays_that_share_a_run_count_its_failure_once() {
        let f = fixture();
        let asked: Vec<_> = (0..4)
            .map(|_| f.asking(request("piper", "de", "same")))
            .collect();
        until(|| f.table.speech().announcements(Engine::Piper) == 4);
        f.steps.next().fail();
        for asked in asked {
            assert_eq!(reason(asked.join().unwrap()), FailureReason::Error);
        }
        f.fail("de", "two");
        assert!(!f.is_due());
        f.fail("de", "three");
        f.probe();
    }

    /// `request` as if it had come in so many seconds ago.
    pub fn ago(seconds: u64, request: Request<'static>) -> Request<'static> {
        let asked = request.asked.checked_sub(Duration::from_secs(seconds));
        Request {
            asked: asked.expect("the computer runs longer than that"),
            ..request
        }
    }

    #[test]
    fn an_entry_has_the_seconds_set_and_the_last_one_longer() {
        let f = fixture();
        f.settings.lock_or_recover().fallback_after_s = 1;
        let late = f.table.speak(&ago(2, request("piper", "de", "late")));
        assert_eq!(reason(late), FailureReason::Timeout);
        // As old, but nobody comes after it.
        let last = Request {
            last: true,
            ..ago(2, request("piper", "de", "last"))
        };
        let asked = f.asking(last);
        loop {
            let step = f.steps.next();
            // The late one may just have begun.
            if step.job.stdin == "last" {
                step.succeed();
                break;
            }
        }
        asked.join().unwrap().unwrap();
        // The last one has no more than its time either.
        let last = Request {
            last: true,
            ..ago(u64::from(LAST_ENTRY_S), request("piper", "de", "later"))
        };
        assert_eq!(reason(f.table.speak(&last)), FailureReason::Timeout);
    }

    #[test]
    fn time_lost_behind_others_counts_against_no_entry() {
        let f = fixture();
        let first = f.asking(request("piper", "de", "first"));
        let running = f.steps.next();
        f.settings.lock_or_recover().fallback_after_s = 1;
        for text in ["one", "two", "three", "four"] {
            let answer = f.table.speak(&ago(2, request("piper", "de", text)));
            assert_eq!(reason(answer), FailureReason::Timeout);
        }
        assert!(!f.is_due());
        running.succeed();
        first.join().unwrap().unwrap();
    }

    /// Asks `piper` in German on a thread of its own for a caller who may go.
    fn calling(f: &Fixture, text: &'static str) -> (Arc<Caller>, JoinHandle<Answer>) {
        let caller = Arc::new(Caller::default());
        let (table, asking) = (f.table.clone(), caller.clone());
        let answer = spawn(move || {
            table.speak(&Request {
                caller: Some(&asking),
                ..request("piper", "de", text)
            })
        });
        (caller, answer)
    }

    fn assert_gone(answer: JoinHandle<Answer>) {
        let answer = answer.join().unwrap();
        assert!(matches!(answer, Err(SpeechError::Gone { .. })));
    }

    /// Has `piper` in German go away while it speaks `text`.
    fn go(f: &Fixture, text: &'static str) {
        let (caller, answer) = calling(f, text);
        let step = f.steps.next();
        caller.leave();
        assert_gone(answer);
        step.wait_until_stopped();
    }

    #[test]
    fn a_caller_who_goes_is_neither_a_failure_nor_a_success() {
        let f = fixture();
        for text in ["one", "two"] {
            f.fail("de", text);
        }
        go(&f, "gone");
        assert!(!f.is_due(), "no failure");
        assert_eq!(f.table.late_text(), None, "not late");
        f.fail("de", "three");
        // No success either.
        f.probe();
    }

    /// Asks for one lap time after the other, each broken off long before the
    /// second it has, while the engine hangs, until `enough`.
    fn break_off_laps(f: &Fixture, enough: impl Fn() -> bool) {
        let begun = Instant::now();
        let mut hanging = Vec::new();
        while !enough() {
            assert!(begun.elapsed() < Duration::from_secs(60), "never enough");
            let caller = Arc::new(Caller::default());
            let (table, asking) = (f.table.clone(), caller.clone());
            let answer = spawn(move || {
                table.speak(&Request {
                    caller: Some(&asking),
                    // However slow the test is, its time is never up.
                    asked: Instant::now() + Duration::from_secs(3600),
                    ..request("piper", "de", "lap")
                })
            });
            std::thread::sleep(Duration::from_millis(50));
            caller.leave();
            answer.join().unwrap().unwrap_err();
            // A run whose step is dropped would fail instead of hang.
            hanging.extend(std::iter::from_fn(|| f.steps.begun()));
        }
    }

    #[test]
    fn an_engine_that_hangs_is_paused_though_every_request_is_broken_off() {
        let f = fixture();
        f.settings.lock_or_recover().fallback_after_s = 1;
        let begun = Instant::now();
        break_off_laps(&f, || !f.paused().is_empty());
        assert!(begun.elapsed() >= Duration::from_secs(1), "paused too soon");
        // The next one is told at once.
        let next = f.table.speak(&request("piper", "de", "next"));
        assert_eq!(reason(next), FailureReason::Paused);
    }

    #[test]
    fn requests_that_fail_do_not_pause_an_entry_that_speaks() {
        let f = fixture();
        for text in ["long one", "long two", "long three"] {
            f.fail("de", text);
        }
        let probe = f.probe();
        // It does not hold up the announcements: it gives way to them, once.
        let lap = f.asking(request("piper", "de", "lap"));
        probe.wait_until_stopped();
        let step = f.steps.next();
        assert_eq!(step.job.stdin, "lap");
        step.succeed();
        lap.join().unwrap().unwrap();
        f.probe().succeed();
        until(|| f.rests());
        for text in ["four", "five", "six", "seven"] {
            f.fail("de", text);
        }
        // No other probe follows so soon, and nothing is paused.
        assert!(!f.is_due());
        assert!(f.steps.none_left());
        assert_eq!(f.paused(), []);
        f.speak(request("piper", "de", "next lap"));
    }

    #[test]
    fn a_probe_leaves_nothing_in_the_cache_and_runs_each_time() {
        let f = fixture_with(Duration::from_millis(1));
        let files = f.table.speech().cache_size().files;
        for _ in 0..3 {
            for text in ["one", "two", "three"] {
                f.fail("de", text);
            }
            f.probe().succeed();
            until(|| f.table.speech().idle());
            until(|| f.rests());
        }
        assert_eq!(f.table.speech().cache_size().files, files);
    }

    #[test]
    fn after_a_pause_probes_try_until_one_speaks() {
        let f = fixture_with(Duration::from_millis(1));
        f.fail_until_probed();
        for _ in 0..3 {
            f.probe().fail();
            // Paused until a probe speaks, however long that takes: no
            // announcement is lost for trying.
            until(|| !f.paused().is_empty());
        }
        let probe = f.probe();
        assert_eq!(f.table.paused()[0].seconds, 0);
        let lap = f.table.speak(&request("piper", "de", "lap"));
        assert_eq!(reason(lap), FailureReason::Paused);
        probe.succeed();
        until(|| f.paused().is_empty());
        f.speak(request("piper", "de", "lap"));
        assert!(f.steps.none_left());
    }

    #[test]
    fn an_entry_too_slow_for_its_time_is_paused_though_it_speaks_as_the_last() {
        let f = fixture();
        f.settings.lock_or_recover().fallback_after_s = 1;
        let failed = |text| {
            let asked = f.asking(request("piper", "de", text));
            f.steps.next().wait_until_stopped();
            assert_eq!(reason(asked.join().unwrap()), FailureReason::Timeout);
        };
        failed("one");
        failed("two");
        // Longer than others have, so it is no success.
        let last = f.asking(Request {
            last: true,
            ..request("piper", "de", "last")
        });
        let step = f.steps.next();
        std::thread::sleep(Duration::from_millis(1100));
        step.succeed();
        last.join().unwrap().unwrap();
        failed("three");
        f.probe().wait_until_stopped();
        until(|| f.paused().len() == 1);
    }

    #[test]
    fn a_language_nobody_hears_is_not_kept_count_of() {
        let f = fixture();
        for text in ["one", "two", "three"] {
            let asked = f.asking(request("espeak-ng", "xx", text));
            f.steps.next().fail();
            asked.join().unwrap().unwrap_err();
        }
        assert!(!f.is_due());
    }

    #[test]
    fn what_a_probe_finds_under_other_settings_does_not_count() {
        let f = fixture();
        f.fail_until_probed();
        let probe = f.probe();
        f.settings.lock_or_recover().fallback_after_s = 50;
        assert_eq!(f.paused(), []);
        probe.fail();
        until(|| !f.table.record().probing);
        assert_eq!(f.paused(), []);
        f.pause();
    }

    #[test]
    fn an_engine_that_speaks_between_break_offs_is_not_paused() {
        let f = fixture();
        for text in ["one", "two", "three", "four", "five"] {
            // It has nearly failed three times when it is broken off.
            for text in ["x", "y"] {
                f.fail("de", text);
            }
            for _ in 0..5 {
                go(&f, "lap");
            }
            assert!(!f.is_due());
            f.speak(request("piper", "de", text));
        }
    }

    #[test]
    fn a_caller_who_names_no_entry_may_go_too() {
        let f = fixture();
        let caller = Arc::new(Caller::default());
        let (table, asking) = (f.table.clone(), caller.clone());
        let answer = spawn(move || table.speak_in("de", None, "one", Keep::Cache, Some(&asking)));
        let step = f.steps.next();
        caller.leave();
        assert_gone(answer);
        step.wait_until_stopped();
    }

    #[test]
    fn other_settings_or_voices_end_every_pause() {
        let f = fixture();
        f.pause();
        f.settings.lock_or_recover().fallback_after_s = 50;
        assert_eq!(f.paused(), []);
        f.pause();
        f.table.speech().forget_cache();
        assert_eq!(f.paused(), []);
        // A failure from before the change does not count.
        for text in ["one", "two"] {
            f.fail("de", text);
        }
        let asked = f.asking(request("piper", "de", "three"));
        let step = f.steps.next();
        f.settings.lock_or_recover().fallback_after_s = 60;
        step.fail();
        asked.join().unwrap().unwrap_err();
        f.fail("de", "one");
        f.fail("de", "two");
        assert!(!f.is_due());
    }

    #[test]
    fn who_names_no_entry_gets_the_first_that_speaks_and_counts_for_none() {
        let f = fixture();
        let speak = |language: &'static str, voice: Option<&'static str>, text: &'static str| {
            let table = f.table.clone();
            let asked = spawn(move || table.speak_in(language, voice, text, Keep::Cache, None));
            let step = f.steps.next();
            let run = format!("{} {:?}", step.job.program.display(), step.job.args);
            (run, step, asked)
        };
        let said = |language, voice, text| {
            let (run, step, asked) = speak(language, voice, text);
            step.succeed();
            asked.join().unwrap().unwrap();
            run
        };
        assert!(said("de", None, "one").contains("de_DE-a.onnx"));
        f.settings.lock_or_recover().entries = vec![
            entry("browser", None, SpeechEntryKind::Browser),
            entry("gone", Some("de"), piper(Some("gone"))),
            entry("b", Some("de"), piper(Some("de_DE-b"))),
        ];
        assert!(said("de", None, "one").contains("de_DE-b.onnx"));
        // The voice named, however the table is.
        assert!(said("de", Some("de_DE-a"), "two").contains("de_DE-a.onnx"));
        assert!(said("de", Some("espeak-ng"), "two").contains("espeak-ng"));
        // No entry speaks English: the default does.
        assert!(said("en", None, "one").contains("en_GB-a.onnx"));
        for text in ["x", "y", "z"] {
            let (_, step, asked) = speak("de", None, text);
            step.fail();
            assert_eq!(reason(asked.join().unwrap()), FailureReason::Error);
        }
        assert!(!f.is_due());
    }

    #[test]
    fn announcements_are_prepared_for_the_first_entry_that_speaks() {
        let f = fixture();
        let set = |entries: Vec<SpeechEntry>| f.settings.lock_or_recover().entries = entries;
        let voice = |language: &str| f.table.voice_to_prepare(language).map(|voice| voice.id);
        assert_eq!(voice("de").as_deref(), Some("de_DE-a"));
        assert_eq!(voice("fr").as_deref(), Some("espeak-ng"));
        set(vec![
            entry("gone", Some("de"), piper(Some("gone"))),
            entry("browser", Some("en"), SpeechEntryKind::Browser),
            entry("b", Some("de"), piper(Some("de_DE-b"))),
            entry("any", None, piper(None)),
        ]);
        assert_eq!(voice("de").as_deref(), Some("de_DE-b"));
        assert_eq!(voice("en"), None, "the browser speaks first");
        assert_eq!(voice("fr"), None, "nobody speaks it");
        set(default_entries());
        f.settings.lock_or_recover().speak = false;
        assert_eq!(voice("de"), None);
        fs::remove_dir_all(f.folder.path().join("voices")).unwrap();
        f.settings.lock_or_recover().speak = true;
        assert_eq!(voice("de").as_deref(), Some("espeak-ng"));
    }
}
