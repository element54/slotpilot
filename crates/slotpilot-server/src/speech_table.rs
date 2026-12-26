//! The speech table at work: finds who speaks for an entry of the speech
//! settings and has it speak within the time set there.
//!
//! A display goes through the table itself, as only it knows whether its
//! browser speaks, and asks for one entry at a time ([`SpeechTable::speak`]).
//! The service counts how the entries do, for all displays together
//! (`speech_health.rs`): one that is paused still gives out what was spoken
//! before, but makes nothing new. What came too late is made in the
//! background for the next time (`speech_late.rs`).

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use slotpilot_core::LockExt;
use slotpilot_store::{SpeechEntryKind, SpeechSettings};

use crate::speech::{Failure, FailureReason, Keep, Speech, SpeechError, checked};
use crate::speech_engine::Voice;
use crate::speech_health::{Change, Health, Paused, Verdict};
use crate::speech_late::{Late, LateText};
use crate::speech_queue::{Caller, Patience};
use crate::speech_voices::{entry_voice, own_voice};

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
    /// Told when a text came too late.
    on_late: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

/// How the entries did.
struct Record {
    basis: Basis,
    health: Health,
    late: Late,
}

impl Record {
    fn new(basis: Basis) -> Self {
        Record {
            basis,
            health: Health::default(),
            late: Late::default(),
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
                record: Mutex::new(Record::new(basis)),
                on_late: OnceLock::new(),
            }),
        }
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
            *record = Record::new(basis);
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
        let voice = own_voice(entry, entries, language, &self.speech().voices())
            .cloned()
            .ok_or(SpeechError::Unavailable)?;
        if let Some(path) = self.speech().finished(&voice, language, text, keep)? {
            return Ok(path);
        }
        let admitted = last
            || self
                .record()
                .health
                .admit(&entry.id, language, text, Instant::now());
        if !admitted {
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
        let verdict = match &result {
            Ok(spoken) if spoken.reports => Verdict::Spoke,
            Err(SpeechError::Failed(failure)) if failure.reports => Verdict::Failed,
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
            let change = match &result {
                // Those who still wait will tell.
                Err(SpeechError::Gone { others: true, .. }) => Change::None,
                _ => record
                    .health
                    .note(&entry.id, language, text, verdict, Instant::now()),
            };
            if make_later {
                record.late.add(LateText {
                    voice: voice.clone(),
                    language: language.to_owned(),
                    text: text.clone(),
                });
            }
            drop(record);
            if make_later && let Some(listener) = self.inner.on_late.get() {
                listener();
            }
            // Never the text, which names drivers.
            match (change, &result) {
                (Change::Paused, Err(error)) => {
                    tracing::warn!("speech entry {} ({language}) paused: {error}", entry.id);
                }
                (Change::SpeaksAgain, _) => {
                    tracing::info!("speech entry {} ({language}) speaks again", entry.id);
                }
                _ => {}
            }
        }
        result.map(|spoken| spoken.path)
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
    use crate::speech::tests::{Steps, add_voice, step_speech, until};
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

    /// Two German voices and an English one of Piper, and eSpeak NG.
    fn fixture() -> Fixture {
        let (speech, steps, folder) = step_speech(true, true);
        add_voice(folder.path(), "de", "de_DE-a");
        add_voice(folder.path(), "de", "de_DE-b");
        add_voice(folder.path(), "en", "en_GB-a");
        let (table, settings) = table(&speech);
        Fixture {
            table,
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

        /// Pauses `piper` in German.
        fn pause(&self) {
            for text in ["one", "two", "three"] {
                assert_eq!(self.paused(), []);
                self.fail("de", text);
            }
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
        assert_eq!(f.paused(), []);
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
        assert_eq!(f.paused(), []);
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
        assert_eq!(f.paused(), []);
        f.fail("de", "two");
        assert_eq!(f.paused(), []);
        f.fail("de", "three");
        assert_eq!(f.paused().len(), 1);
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
        assert_eq!(f.paused(), []);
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
        assert_eq!(f.paused(), [], "no failure");
        assert_eq!(f.table.late_text(), None, "not late");
        f.fail("de", "three");
        assert_eq!(f.paused().len(), 1, "no success");
    }

    /// Notes a pause of `piper` in German that has just ended.
    fn pause_is_over(f: &Fixture) {
        let past = Instant::now().checked_sub(Duration::from_secs(61));
        let past = past.expect("the computer runs longer than that");
        for _ in 0..3 {
            let mut record = f.table.record();
            let health = &mut record.health;
            health.note("piper", "de", "x", Verdict::Failed, past);
        }
        assert_eq!(f.paused(), []);
    }

    /// Breaks off one text after the other, each before its time is up,
    /// until `piper` is paused in German.
    fn break_off_until_paused(f: &Fixture) {
        let begun = Instant::now();
        while f.paused().is_empty() {
            assert!(begun.elapsed() < Duration::from_secs(60), "never paused");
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
            let step = f.steps.next();
            std::thread::sleep(Duration::from_millis(50));
            caller.leave();
            assert_gone(answer);
            step.wait_until_stopped();
        }
        assert!(begun.elapsed() >= Duration::from_secs(1), "paused too soon");
        // The next one is told at once.
        let next = f.table.speak(&request("piper", "de", "next"));
        assert_eq!(reason(next), FailureReason::Paused);
        assert!(f.steps.none_left());
    }

    #[test]
    fn an_engine_that_hangs_is_paused_though_every_request_is_broken_off() {
        let f = fixture();
        f.settings.lock_or_recover().fallback_after_s = 1;
        break_off_until_paused(&f);
    }

    #[test]
    fn tries_broken_off_after_a_pause_lead_to_the_next_one() {
        let f = fixture();
        f.settings.lock_or_recover().fallback_after_s = 1;
        pause_is_over(&f);
        break_off_until_paused(&f);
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
            assert_eq!(f.paused(), []);
            f.speak(request("piper", "de", text));
        }
    }

    #[test]
    fn a_caller_who_goes_leaves_the_try_after_a_pause_to_the_next() {
        let f = fixture();
        pause_is_over(&f);
        go(&f, "one");
        // The next text tries, for two displays; one of them goes.
        let (caller, answer) = calling(&f, "two");
        let step = f.steps.next();
        let stays = f.asking(request("piper", "de", "two"));
        until(|| f.table.speech().announcements(Engine::Piper) == 2);
        caller.leave();
        assert_gone(answer);
        let other = f.table.speak(&request("piper", "de", "three"));
        assert_eq!(reason(other), FailureReason::Paused);
        step.succeed();
        stays.join().unwrap().unwrap();
        assert_eq!(f.paused(), []);
        f.speak(request("piper", "de", "three"));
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
        assert_eq!(f.paused(), []);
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
        assert_eq!(f.paused(), []);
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
