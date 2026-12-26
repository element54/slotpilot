//! Announcements prepared ahead, so a slow service machine need not
//! synthesize them during a run. The texts are made in the browser (race
//! control sends the announcements without times for the drivers on the
//! track, in every language of the UI); the service keeps the list in
//! `<data dir>/speech-prepared.json`, so it survives a restart, and speaks
//! them on a thread of its own into the cache's `prepared/` folder, one at a
//! time and only while no announcement waits. An announcement that comes
//! meanwhile stops the text being made, which is made up for later. Each is
//! spoken by the first entry of the speech table that a display would ask
//! for its language; if that is the browser, nothing is prepared in it.
//! Files no longer needed are deleted.
//!
//! Announcements that came too late in a run (`speech_late.rs`) are made
//! here too, before the rest of the list. They go to the ordinary cache with
//! its limit, unless they are on the list: what is not is deleted from
//! `prepared/`.
//!
//! Administrators can switch it all off (the speech settings' `prepare`);
//! then nothing more is prepared or deleted, and what was prepared is still
//! used.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use slotpilot_core::LockExt;
use slotpilot_store::{SpeechSettings, write_atomic};

use crate::speech::{Keep, SpeechError};
use crate::speech_engine::Voice;
use crate::speech_table::SpeechTable;

/// The file of the list in the data folder.
pub const PREPARED_LIST_FILE: &str = "speech-prepared.json";
/// The most texts prepared.
pub const MAX_PREPARED: usize = 2_000;
/// How often the prepared files are checked again without a change, e.g.
/// after the cache was cleared.
const RECHECK: Duration = Duration::from_secs(60);
/// How long to wait for announcements before preparing the next text.
const YIELD: Duration = Duration::from_millis(50);

/// A text to prepare; the speech table says who speaks it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PrepareItem {
    pub language: String,
    /// No longer looked at: the speech table says who speaks. Still taken,
    /// as earlier versions sent and kept it.
    #[serde(default)]
    pub voice: Option<String>,
    pub text: String,
}

/// How far the preparation got.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct PrepareStatus {
    pub enabled: bool,
    /// The texts on the list that the service is the first to speak.
    pub total: usize,
    /// Of those, the ones prepared.
    pub done: usize,
}

struct State {
    items: Vec<PrepareItem>,
    /// Counts the changes, so a pass under way stops for a newer one.
    generation: u64,
    total: usize,
    done: usize,
}

/// Prepares announcements ahead; cloned handles share one worker.
#[derive(Clone)]
pub struct Preparer {
    inner: Arc<Inner>,
}

struct Inner {
    table: SpeechTable,
    list_file: PathBuf,
    state: Mutex<State>,
    changed: Condvar,
}

impl Preparer {
    /// Without a worker; `pass` does the work. The list is read from
    /// `data_dir`.
    pub fn new(table: SpeechTable, data_dir: &Path) -> Self {
        let list_file = data_dir.join(PREPARED_LIST_FILE);
        let items = fs::read(&list_file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .map(distinct)
            .unwrap_or_default();
        Preparer {
            inner: Arc::new(Inner {
                table,
                list_file,
                state: Mutex::new(State {
                    items,
                    generation: 0,
                    total: 0,
                    done: 0,
                }),
                changed: Condvar::new(),
            }),
        }
    }

    /// With a worker thread that prepares whenever something changed.
    pub fn start(table: SpeechTable, data_dir: &Path) -> Self {
        let preparer = Self::new(table, data_dir);
        preparer.work(RECHECK);
        preparer
    }

    /// Starts the worker, which looks every `recheck` for changes nobody
    /// told it of.
    fn work(&self, recheck: Duration) {
        let inner = Arc::downgrade(&self.inner);
        self.inner.table.on_late(move || {
            if let Some(inner) = inner.upgrade() {
                // With the lock, so the worker is either waiting or yet to
                // look for late texts.
                let _state = inner.state.lock_or_recover();
                inner.changed.notify_all();
            }
        });
        let worker = self.clone();
        std::thread::Builder::new()
            .name("speech prepare".into())
            .spawn(move || {
                loop {
                    let generation = worker.inner.state.lock_or_recover().generation;
                    worker.pass();
                    let state = worker.inner.state.lock_or_recover();
                    if state.generation == generation && worker.inner.table.late_text().is_none() {
                        let _ = worker.inner.changed.wait_timeout(state, recheck);
                    }
                }
            })
            .expect("cannot start the speech preparation");
    }

    /// Prepares `items` from now on, in place of the list before; keeps
    /// the list for a restart. Returns whether it changed.
    pub fn set_items(&self, items: Vec<PrepareItem>) -> std::io::Result<bool> {
        let mut items = distinct(items);
        items.truncate(MAX_PREPARED);
        let mut state = self.inner.state.lock_or_recover();
        if state.items == items {
            return Ok(false);
        }
        let json = serde_json::to_vec(&items).expect("items serialize");
        write_atomic(&self.inner.list_file, &json)?;
        state.items = items;
        state.generation += 1;
        self.inner.changed.notify_all();
        Ok(true)
    }

    /// Checks the prepared files again soon, e.g. after the cache was
    /// cleared or the voices or the settings changed; without it, within a
    /// minute.
    pub fn wake(&self) {
        let mut state = self.inner.state.lock_or_recover();
        state.generation += 1;
        self.inner.changed.notify_all();
    }

    pub fn status(&self) -> PrepareStatus {
        let enabled = self.inner.table.settings().prepare;
        let state = self.inner.state.lock_or_recover();
        PrepareStatus {
            enabled,
            total: state.total,
            done: state.done,
        }
    }

    /// One round: deletes what is no longer wanted and prepares what is
    /// missing, first of all what came too late, stopping early if the list or the settings change.
    pub fn pass(&self) {
        let settings = self.inner.table.settings();
        let (items, generation) = {
            let state = self.inner.state.lock_or_recover();
            (state.items.clone(), state.generation)
        };
        if !settings.prepare {
            return;
        }
        let outdated = || self.outdated(generation, &settings);
        let speech = self.inner.table.speech();
        let dir = speech.prepared_dir();
        let mut voices: HashMap<&str, Option<Voice>> = HashMap::new();
        for item in &items {
            voices
                .entry(&item.language)
                .or_insert_with(|| self.inner.table.voice_to_prepare(&item.language));
        }
        let wanted: Vec<(&PrepareItem, &Voice, String, bool)> = items
            .iter()
            .filter_map(|item| {
                let voice = voices[item.language.as_str()].as_ref()?;
                let (name, exists) = speech.prepared_file(voice, &item.language, &item.text)?;
                Some((item, voice, name, exists))
            })
            .collect();
        let names: HashSet<&str> = wanted.iter().map(|(_, _, name, _)| name.as_str()).collect();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.filter_map(Result::ok) {
                let name = entry.file_name();
                if !names.contains(name.to_string_lossy().as_ref()) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        let total = wanted.len();
        let mut done = wanted.iter().filter(|(_, _, _, exists)| *exists).count();
        self.set_status(generation, total, done);
        self.make_late_texts(&names, &outdated);
        for (item, voice, _, _) in wanted.iter().filter(|(_, _, _, exists)| !*exists) {
            let result = loop {
                self.make_late_texts(&names, &outdated);
                // Announcements of a run come first.
                while !speech.idle() {
                    if outdated() {
                        return;
                    }
                    std::thread::sleep(YIELD);
                }
                if outdated() {
                    return;
                }
                let result =
                    speech.synthesize_as(voice, &item.language, &item.text, Keep::Prepared);
                // It gave way to an announcement: once more after that.
                if !matches!(result, Err(SpeechError::Interrupted)) {
                    break result;
                }
            };
            match result {
                Ok(_) => done += 1,
                Err(error) => tracing::debug!("cannot prepare “{}”: {error}", item.text),
            }
            self.set_status(generation, total, done);
        }
        if total > 0 {
            tracing::debug!("{done} of {total} announcements prepared");
        }
    }

    /// Makes the texts that came too late, for the next time; those whose
    /// file is among the `prepared` ones there. Stops early once `outdated`.
    fn make_late_texts(&self, prepared: &HashSet<&str>, outdated: &dyn Fn() -> bool) {
        let table = &self.inner.table;
        let speech = table.speech();
        while let Some(late) = table.late_text() {
            if outdated() {
                return;
            }
            if !speech.idle() {
                std::thread::sleep(YIELD);
                continue;
            }
            let (voice, language, text) = (&late.voice, &late.language, &late.text);
            let on_list = speech
                .prepared_file(voice, language, text)
                .is_some_and(|(name, _)| prepared.contains(name.as_str()));
            let keep = if on_list { Keep::Prepared } else { Keep::Later };
            let result = speech.synthesize_as(voice, language, text, keep);
            // It gave way to an announcement: once more after that.
            if matches!(result, Err(SpeechError::Interrupted)) {
                continue;
            }
            if let Err(error) = &result {
                // Never the text, which names drivers.
                tracing::debug!("cannot make up for a late announcement: {error}");
            }
            table.late_text_done(&late, result.is_ok());
        }
    }

    fn outdated(&self, generation: u64, settings: &SpeechSettings) -> bool {
        self.inner.state.lock_or_recover().generation != generation
            || self.inner.table.settings() != *settings
    }

    fn set_status(&self, generation: u64, total: usize, done: usize) {
        let mut state = self.inner.state.lock_or_recover();
        if state.generation == generation {
            state.total = total;
            state.done = done;
        }
    }
}

/// `items` without the voices they were once sent with, each text once.
fn distinct(mut items: Vec<PrepareItem>) -> Vec<PrepareItem> {
    for item in &mut items {
        item.voice = None;
    }
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.clone()));
    items
}

#[cfg(test)]
mod tests {
    use slotpilot_store::{SpeechEntry, SpeechEntryKind};

    use super::*;
    use crate::speech::tests::{FakeRunner, add_voice, say, speech, step_speech, until};
    use crate::speech::{FailureReason, PROBE_TEXT, Speech};
    use crate::speech_programs::Job;
    use crate::speech_table::Request;
    use crate::speech_table::tests::{ago, reason, request, table};

    fn item(language: &str, text: &str) -> PrepareItem {
        PrepareItem {
            language: language.into(),
            voice: None,
            text: text.into(),
        }
    }

    fn prepared_files(dir: &Path) -> usize {
        fs::read_dir(dir).map_or(0, |entries| entries.count())
    }

    #[test]
    fn the_list_is_prepared_and_kept_over_a_restart() {
        let (speech, jobs, folder) = speech(false, true);
        let preparer = Preparer::new(table(&speech).0, folder.path());
        let items = vec![
            item("de", "Start!"),
            item("de", "Max im Ziel"),
            item("de", "Start!"),
        ];
        assert!(preparer.set_items(items).unwrap());
        preparer.pass();
        assert_eq!(
            preparer.status(),
            PrepareStatus {
                enabled: true,
                total: 2,
                done: 2
            }
        );
        assert_eq!(jobs.lock().unwrap().len(), 2);
        assert_eq!(prepared_files(&speech.prepared_dir()), 2);
        // A display asking for it gets the prepared file.
        let path = say(&speech, "de", "Max im Ziel", Keep::Cache);
        assert!(path.starts_with(speech.prepared_dir()));
        assert_eq!(jobs.lock().unwrap().len(), 2);

        let again = Preparer::new(table(&speech).0, folder.path());
        again.pass();
        assert_eq!(again.status().done, 2);
        assert_eq!(jobs.lock().unwrap().len(), 2);
        assert!(
            !again
                .set_items(vec![item("de", "Start!"), item("de", "Max im Ziel")])
                .unwrap()
        );
    }

    #[test]
    fn what_is_no_longer_wanted_is_deleted() {
        let (speech, _, folder) = speech(false, true);
        let preparer = Preparer::new(table(&speech).0, folder.path());
        preparer
            .set_items(vec![item("de", "Anna im Ziel"), item("de", "Max im Ziel")])
            .unwrap();
        preparer.pass();
        preparer.set_items(vec![item("de", "Max im Ziel")]).unwrap();
        preparer.pass();
        assert_eq!(prepared_files(&speech.prepared_dir()), 1);
        assert_eq!(preparer.status().total, 1);
    }

    #[test]
    fn switched_off_nothing_more_is_prepared_but_the_files_stay() {
        let (speech, jobs, folder) = speech(false, true);
        let (table, settings) = table(&speech);
        let preparer = Preparer::new(table, folder.path());
        preparer.set_items(vec![item("de", "Start!")]).unwrap();
        preparer.pass();
        settings.lock_or_recover().prepare = false;
        preparer.set_items(vec![item("de", "Max im Ziel")]).unwrap();
        preparer.pass();
        assert!(!preparer.status().enabled);
        assert_eq!(jobs.lock().unwrap().len(), 1);
        // What was prepared stays and is still used.
        assert_eq!(prepared_files(&speech.prepared_dir()), 1);
        let path = say(&speech, "de", "Start!", Keep::Cache);
        assert!(path.starts_with(speech.prepared_dir()));
        assert_eq!(jobs.lock().unwrap().len(), 1);
    }

    #[test]
    fn languages_nobody_speaks_are_left_out() {
        let (speech, _, folder) = speech(false, false);
        let preparer = Preparer::new(table(&speech).0, folder.path());
        preparer.set_items(vec![item("de", "Start!")]).unwrap();
        preparer.pass();
        assert_eq!(preparer.status().total, 0);
    }

    #[test]
    fn a_preparation_that_gave_way_is_made_up_for() {
        let (speech, steps, folder) = step_speech(false, true);
        let preparer = Preparer::new(table(&speech).0, folder.path());
        preparer.set_items(vec![item("de", "Max im Ziel")]).unwrap();
        let pass = {
            let preparer = preparer.clone();
            std::thread::spawn(move || preparer.pass())
        };
        let preparing = steps.next();
        assert_eq!(preparing.job.stdin, "Max im Ziel");
        let announcement = {
            let speech = speech.clone();
            std::thread::spawn(move || say(&speech, "de", "Start!", Keep::Cache))
        };
        preparing.wait_until_stopped();
        let step = steps.next();
        assert_eq!(step.job.stdin, "Start!");
        assert_eq!(preparer.status().done, 0);
        step.succeed();
        announcement.join().unwrap();
        let again = steps.next();
        assert_eq!(again.job.stdin, "Max im Ziel");
        again.succeed();
        pass.join().unwrap();
        assert_eq!(preparer.status().done, 1);
        assert_eq!(prepared_files(&speech.prepared_dir()), 1);
    }

    #[test]
    fn a_cleared_cache_is_prepared_again() {
        let (speech, jobs, folder) = speech(false, true);
        let preparer = Preparer::new(table(&speech).0, folder.path());
        preparer.set_items(vec![item("de", "Start!")]).unwrap();
        preparer.pass();
        speech.forget_cache();
        preparer.pass();
        assert_eq!(jobs.lock().unwrap().len(), 2);
        assert_eq!(preparer.status().done, 1);
    }

    #[test]
    fn the_table_says_whose_voice_is_prepared() {
        let (speech, jobs, folder) = speech(true, true);
        add_voice(folder.path(), "de", "de_DE-a");
        let (table, settings) = table(&speech);
        let preparer = Preparer::new(table, folder.path());
        preparer
            .set_items(vec![item("de", "Start!"), item("en", "Go!")])
            .unwrap();
        let programs = || {
            let mut jobs = jobs.lock().unwrap();
            let mut programs: Vec<_> = jobs
                .drain(..)
                .map(|job| job.program.file_name().unwrap().to_owned())
                .collect();
            programs.sort();
            programs
        };
        preparer.pass();
        assert_eq!(programs(), ["espeak-ng", "piper"]);
        // Another order needs other files, without the list sent anew.
        settings.lock_or_recover().entries.swap(0, 1);
        preparer.pass();
        assert_eq!(programs(), ["espeak-ng"]);
        assert_eq!(prepared_files(&speech.prepared_dir()), 2);
        // A browser before the service leaves nothing to prepare.
        let browser = SpeechEntry {
            id: "browser-de".to_owned(),
            on: true,
            language: Some("de".to_owned()),
            kind: SpeechEntryKind::Browser,
        };
        settings.lock_or_recover().entries.insert(0, browser);
        preparer.pass();
        assert_eq!(preparer.status().total, 1);
        assert_eq!(prepared_files(&speech.prepared_dir()), 1);
        // Nor is there anything when nobody speaks.
        settings.lock_or_recover().speak = false;
        preparer.pass();
        assert_eq!(preparer.status().total, 0);
        assert!(programs().is_empty());
    }

    #[test]
    fn a_list_of_an_earlier_version_is_read_without_its_voices() {
        let (speech, _, folder) = speech(false, true);
        let list = r#"[{"language": "de", "voice": "de_DE-gone", "text": "Start!"},
                       {"language": "de", "voice": null, "text": "Start!"}]"#;
        fs::write(folder.path().join(PREPARED_LIST_FILE), list).unwrap();
        let preparer = Preparer::new(table(&speech).0, folder.path());
        preparer.pass();
        let status = preparer.status();
        assert_eq!((status.total, status.done), (1, 1));
        assert!(!preparer.set_items(vec![item("de", "Start!")]).unwrap());
    }

    #[test]
    fn settings_changed_meanwhile_end_a_pass() {
        let (speech, steps, folder) = step_speech(false, true);
        let (table, settings) = table(&speech);
        let preparer = Preparer::new(table, folder.path());
        preparer
            .set_items(vec![item("de", "one"), item("de", "two")])
            .unwrap();
        let pass = {
            let preparer = preparer.clone();
            std::thread::spawn(move || preparer.pass())
        };
        let first = steps.next();
        settings.lock_or_recover().prepare = false;
        first.succeed();
        pass.join().unwrap();
        assert!(steps.none_left());
        assert!(!preparer.status().enabled);
    }

    /// Asks eSpeak NG's entry for `text` when its time is up already, so
    /// its program never runs for this.
    fn too_late(table: &SpeechTable, text: &'static str, keep: Keep) {
        let answer = table.speak(&Request {
            keep,
            ..ago(120, request("espeak-ng", "de", text))
        });
        assert_eq!(reason(answer), FailureReason::Timeout);
    }

    /// The texts spoken; three too late in a row also call for a probe.
    fn spoken(jobs: &Mutex<Vec<Job>>) -> Vec<String> {
        let jobs = jobs.lock().unwrap();
        let texts = jobs.iter().map(|job| job.stdin.clone());
        texts.filter(|text| text != PROBE_TEXT).collect()
    }

    #[test]
    fn a_fixed_text_that_came_too_late_is_there_the_next_time() {
        let (speech, jobs, folder) = speech(true, true);
        add_voice(folder.path(), "de", "de_DE-a");
        let (table, _) = table(&speech);
        let preparer = Preparer::new(table.clone(), folder.path());
        too_late(&table, "Max leads", Keep::Cache);
        too_late(&table, "Max, 4,32", Keep::Once);
        assert!(spoken(&jobs).is_empty());
        preparer.pass();
        assert_eq!(spoken(&jobs), ["Max leads"]);
        // By the entry that was too late, though Piper comes first.
        assert_eq!(
            jobs.lock().unwrap()[0].program,
            Path::new("/usr/bin/espeak-ng")
        );
        // It is not on the list, so it is kept as any other speech, also
        // when the list is looked through again.
        assert_eq!(preparer.status().total, 0);
        assert_eq!(speech.cache_size().files, 1);
        preparer.pass();
        let next = ago(120, request("espeak-ng", "de", "Max leads"));
        assert!(table.speak(&next).unwrap().is_file());
        assert_eq!(spoken(&jobs).len(), 1);
    }

    #[test]
    fn late_texts_are_not_made_when_preparing_is_off() {
        let (speech, jobs, folder) = speech(false, true);
        let (table, settings) = table(&speech);
        let preparer = Preparer::new(table.clone(), folder.path());
        too_late(&table, "one", Keep::Cache);
        settings.lock_or_recover().prepare = false;
        too_late(&table, "two", Keep::Cache);
        assert_eq!(table.late_text(), None);
        preparer.pass();
        // Nor once it is on again.
        settings.lock_or_recover().prepare = true;
        preparer.pass();
        assert!(spoken(&jobs).is_empty());
    }

    #[test]
    fn late_texts_come_before_the_list_and_only_once() {
        let (speech, jobs, folder) = speech(false, true);
        let (table, _) = table(&speech);
        let preparer = Preparer::new(table.clone(), folder.path());
        let list = ["one", "two", "three"].map(|text| item("de", text));
        preparer.set_items(list.to_vec()).unwrap();
        too_late(&table, "three", Keep::Cache);
        too_late(&table, "other", Keep::Cache);
        preparer.pass();
        assert_eq!(spoken(&jobs), ["three", "other", "one", "two"]);
        assert_eq!(preparer.status().done, 3);
        assert_eq!(prepared_files(&speech.prepared_dir()), 3);
        assert_eq!(speech.cache_size().files, 1);
    }

    #[test]
    fn late_texts_keep_to_the_limit_of_the_cache() {
        let (speech, jobs, folder) = speech(false, true);
        let speech = speech.with_limits(8, 2);
        let (table, _) = table(&speech);
        for text in ["one", "two", "three"] {
            too_late(&table, text, Keep::Cache);
        }
        Preparer::new(table, folder.path()).pass();
        assert_eq!(spoken(&jobs).len(), 3);
        assert_eq!(speech.cache_size().files, 2);
    }

    #[test]
    fn a_paused_entry_gives_out_what_was_made_up_for() {
        let (speech, steps, folder) = step_speech(false, true);
        let (table, _) = table(&speech);
        for text in ["one", "two", "three"] {
            too_late(&table, text, Keep::Cache);
        }
        steps.next().fail();
        until(|| !table.paused().is_empty());
        let preparer = Preparer::new(table.clone(), folder.path());
        let pass = std::thread::spawn(move || preparer.pass());
        for _ in 0..3 {
            steps.next().succeed();
        }
        pass.join().unwrap();
        table.speak(&request("espeak-ng", "de", "one")).unwrap();
        // That it was made in the background does not end the pause.
        let new = table.speak(&request("espeak-ng", "de", "new"));
        assert_eq!(reason(new), FailureReason::Paused);
    }

    #[test]
    fn an_engine_that_fails_is_not_tried_with_every_late_text() {
        let folder = tempfile::tempdir().unwrap();
        let runner = FakeRunner {
            fail: true,
            ..FakeRunner::default()
        };
        let jobs = runner.jobs.clone();
        let espeak = Some("/usr/bin/espeak-ng".into());
        let speech = Speech::new(None, espeak, folder.path(), Box::new(runner));
        let (table, _) = table(&speech);
        for text in ["one", "two", "three"] {
            too_late(&table, text, Keep::Cache);
        }
        until(|| !table.paused().is_empty());
        let preparer = Preparer::new(table, folder.path());
        preparer.pass();
        preparer.pass();
        assert_eq!(spoken(&jobs), ["one"]);
    }

    #[test]
    fn a_late_text_gives_way_to_announcements() {
        let (speech, steps, folder) = step_speech(false, true);
        let (table, _) = table(&speech);
        let preparer = Preparer::new(table.clone(), folder.path());
        too_late(&table, "late", Keep::Cache);
        let pass = std::thread::spawn(move || preparer.pass());
        let making = steps.next();
        assert_eq!(making.job.stdin, "late");
        let announcement = {
            let speech = speech.clone();
            std::thread::spawn(move || say(&speech, "de", "now", Keep::Once))
        };
        making.wait_until_stopped();
        let step = steps.next();
        assert_eq!(step.job.stdin, "now");
        step.succeed();
        announcement.join().unwrap();
        let again = steps.next();
        assert_eq!(again.job.stdin, "late");
        again.succeed();
        pass.join().unwrap();
        assert_eq!(speech.cache_size().files, 1);
        assert_eq!(table.late_text(), None);
    }

    #[test]
    fn a_late_text_wakes_the_worker() {
        let (speech, jobs, folder) = speech(false, true);
        let (table, _) = table(&speech);
        let preparer = Preparer::new(table.clone(), folder.path());
        preparer.set_items(vec![item("de", "Start!")]).unwrap();
        // It would not look by itself while the test runs.
        preparer.work(Duration::from_secs(3600));
        until(|| preparer.status().done == 1);
        too_late(&table, "late", Keep::Cache);
        until(|| spoken(&jobs).len() == 2);
        until(|| table.late_text().is_none());
    }
}
