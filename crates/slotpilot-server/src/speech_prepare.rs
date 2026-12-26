//! Announcements prepared ahead, so a slow service machine need not
//! synthesize them during a run. The texts are made in the browser (race
//! control sends the announcements without times for the drivers on the
//! track, in every language of the UI); the service keeps the list in
//! `<data dir>/speech-prepared.json`, so it survives a restart, and speaks
//! them on a thread of its own into the cache's `prepared/` folder, one at a
//! time and only while no announcement waits. An announcement that comes
//! meanwhile stops the text being made, which is made up for later. Files no longer on the list
//! are deleted. Administrators can switch it off (the speech settings'
//! `prepare`); then nothing more is prepared or deleted, and what was
//! prepared is still used.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use slotpilot_core::LockExt;
use slotpilot_store::write_atomic;

use crate::speech::{Keep, Speech, SpeechError};

/// The file of the list in the data folder.
pub const PREPARED_LIST_FILE: &str = "speech-prepared.json";
/// The most texts prepared.
pub const MAX_PREPARED: usize = 2_000;
/// How often the prepared files are checked again without a change, e.g.
/// after the cache was cleared.
const RECHECK: Duration = Duration::from_secs(60);
/// How long to wait for announcements before preparing the next text.
const YIELD: Duration = Duration::from_millis(50);

/// A text to prepare, in the voice a display would ask for (`None`: the
/// language's default).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PrepareItem {
    pub language: String,
    #[serde(default)]
    pub voice: Option<String>,
    pub text: String,
}

/// How far the preparation got.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct PrepareStatus {
    pub enabled: bool,
    /// The texts on the list that an engine can speak.
    pub total: usize,
    /// Of those, the ones prepared.
    pub done: usize,
}

struct State {
    items: Vec<PrepareItem>,
    enabled: bool,
    /// Counts the changes, so a pass under way stops for a newer one.
    generation: u64,
    status: PrepareStatus,
}

/// Prepares announcements ahead; cloned handles share one worker.
#[derive(Clone)]
pub struct Preparer {
    inner: Arc<Inner>,
}

struct Inner {
    speech: Speech,
    list_file: PathBuf,
    state: Mutex<State>,
    changed: Condvar,
}

impl Preparer {
    /// Without a worker; `pass` does the work. The list is read from
    /// `data_dir`.
    pub fn new(speech: Speech, data_dir: &Path, enabled: bool) -> Self {
        let list_file = data_dir.join(PREPARED_LIST_FILE);
        let items = fs::read(&list_file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Preparer {
            inner: Arc::new(Inner {
                speech,
                list_file,
                state: Mutex::new(State {
                    items,
                    enabled,
                    generation: 0,
                    status: PrepareStatus {
                        enabled,
                        ..PrepareStatus::default()
                    },
                }),
                changed: Condvar::new(),
            }),
        }
    }

    /// With a worker thread that prepares whenever something changed.
    pub fn start(speech: Speech, data_dir: &Path, enabled: bool) -> Self {
        let preparer = Self::new(speech, data_dir, enabled);
        let worker = preparer.clone();
        std::thread::Builder::new()
            .name("speech prepare".into())
            .spawn(move || {
                loop {
                    let generation = worker.inner.state.lock_or_recover().generation;
                    worker.pass();
                    let state = worker.inner.state.lock_or_recover();
                    if state.generation == generation {
                        let _ = worker.inner.changed.wait_timeout(state, RECHECK);
                    }
                }
            })
            .expect("cannot start the speech preparation");
        preparer
    }

    /// Prepares `items` from now on, in place of the list before; keeps
    /// the list for a restart. Returns whether it changed.
    pub fn set_items(&self, mut items: Vec<PrepareItem>) -> std::io::Result<bool> {
        let mut seen = HashSet::new();
        items.retain(|item| seen.insert(item.clone()));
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

    /// Switches the preparation on or off; off keeps what was prepared.
    pub fn set_enabled(&self, enabled: bool) {
        let mut state = self.inner.state.lock_or_recover();
        if state.enabled != enabled {
            state.enabled = enabled;
            state.status.enabled = enabled;
            state.generation += 1;
            self.inner.changed.notify_all();
        }
    }

    /// Checks the prepared files again soon, e.g. after the cache was
    /// cleared or voices changed.
    pub fn wake(&self) {
        let mut state = self.inner.state.lock_or_recover();
        state.generation += 1;
        self.inner.changed.notify_all();
    }

    pub fn status(&self) -> PrepareStatus {
        self.inner.state.lock_or_recover().status
    }

    /// One round: deletes what is no longer wanted and prepares what is
    /// missing, stopping early if the list or the switch changes.
    pub fn pass(&self) {
        let (items, enabled, generation) = {
            let state = self.inner.state.lock_or_recover();
            (state.items.clone(), state.enabled, state.generation)
        };
        if !enabled {
            return;
        }
        let speech = &self.inner.speech;
        let dir = speech.prepared_dir();
        let wanted: Vec<(&PrepareItem, String, bool)> = items
            .iter()
            .filter_map(|item| {
                let (name, exists) =
                    speech.prepared_file(&item.language, item.voice.as_deref(), &item.text)?;
                Some((item, name, exists))
            })
            .collect();
        let names: HashSet<&str> = wanted.iter().map(|(_, name, _)| name.as_str()).collect();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.filter_map(Result::ok) {
                let name = entry.file_name();
                if !names.contains(name.to_string_lossy().as_ref()) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        let total = wanted.len();
        let mut done = wanted.iter().filter(|(_, _, exists)| *exists).count();
        self.set_status(generation, total, done);
        for (item, _, _) in wanted.iter().filter(|(_, _, exists)| !*exists) {
            let result = loop {
                // Announcements of a run come first.
                while !speech.idle() {
                    if self.outdated(generation) {
                        return;
                    }
                    std::thread::sleep(YIELD);
                }
                if self.outdated(generation) {
                    return;
                }
                let result = speech.synthesize_as(
                    &item.language,
                    item.voice.as_deref(),
                    &item.text,
                    Keep::Prepared,
                );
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

    fn outdated(&self, generation: u64) -> bool {
        self.inner.state.lock_or_recover().generation != generation
    }

    fn set_status(&self, generation: u64, total: usize, done: usize) {
        let mut state = self.inner.state.lock_or_recover();
        if state.generation == generation {
            state.status.total = total;
            state.status.done = done;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::tests::{speech, step_speech};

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
        let preparer = Preparer::new(speech.clone(), folder.path(), true);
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
        let path = speech
            .synthesize_as("de", None, "Max im Ziel", Keep::Cache)
            .unwrap();
        assert!(path.starts_with(speech.prepared_dir()));
        assert_eq!(jobs.lock().unwrap().len(), 2);

        let again = Preparer::new(speech, folder.path(), true);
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
        let preparer = Preparer::new(speech.clone(), folder.path(), true);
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
        let preparer = Preparer::new(speech.clone(), folder.path(), true);
        preparer.set_items(vec![item("de", "Start!")]).unwrap();
        preparer.pass();
        preparer.set_enabled(false);
        preparer.set_items(vec![item("de", "Max im Ziel")]).unwrap();
        preparer.pass();
        assert!(!preparer.status().enabled);
        assert_eq!(jobs.lock().unwrap().len(), 1);
        // What was prepared stays and is still used.
        assert_eq!(prepared_files(&speech.prepared_dir()), 1);
        let path = speech
            .synthesize_as("de", None, "Start!", Keep::Cache)
            .unwrap();
        assert!(path.starts_with(speech.prepared_dir()));
        assert_eq!(jobs.lock().unwrap().len(), 1);
    }

    #[test]
    fn languages_nobody_speaks_are_left_out() {
        let (speech, _, folder) = speech(false, false);
        let preparer = Preparer::new(speech, folder.path(), true);
        preparer.set_items(vec![item("de", "Start!")]).unwrap();
        preparer.pass();
        assert_eq!(preparer.status().total, 0);
    }

    #[test]
    fn a_preparation_that_gave_way_is_made_up_for() {
        let (speech, steps, folder) = step_speech(false, true);
        let preparer = Preparer::new(speech.clone(), folder.path(), true);
        preparer.set_items(vec![item("de", "Max im Ziel")]).unwrap();
        let pass = {
            let preparer = preparer.clone();
            std::thread::spawn(move || preparer.pass())
        };
        let preparing = steps.next();
        assert_eq!(preparing.job.stdin, "Max im Ziel");
        let announcement = {
            let speech = speech.clone();
            std::thread::spawn(move || speech.synthesize_as("de", None, "Start!", Keep::Cache))
        };
        preparing.wait_until_stopped();
        let step = steps.next();
        assert_eq!(step.job.stdin, "Start!");
        assert_eq!(preparer.status().done, 0);
        step.succeed();
        announcement.join().unwrap().unwrap();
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
        let preparer = Preparer::new(speech.clone(), folder.path(), true);
        preparer.set_items(vec![item("de", "Start!")]).unwrap();
        preparer.pass();
        speech.forget_cache();
        preparer.pass();
        assert_eq!(jobs.lock().unwrap().len(), 2);
        assert_eq!(preparer.status().done, 1);
    }
}
