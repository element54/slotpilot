//! The queue of one speech engine: has it speak one text at a time, apart
//! from the other engines, so a slow or hanging one holds up nobody else.
//! How the engine speaks is its own affair ([`Utterance`]).
//!
//! - Requests for the same text share one run, and also its failure.
//! - Every request waits as long as its [`Patience`] lasts. The engine is
//!   stopped once nobody waits for it any more, so a request that gave up
//!   takes nothing from one with more patience. One whose [`Caller`] has gone
//!   gives up at once.
//! - Announcements come before speech prepared ahead: they stop a
//!   preparation under way, unless it makes the very text they need. The
//!   preparation is told ([`SpeechError::Interrupted`]) and tries again.
//! - A probe ([`Keep::Probe`]) gives way like a preparation, unless it is
//!   firm: then it comes next and is not stopped by others.
//!
//! The engine works on a thread of the queue's own, which lives while there
//! is work. It also waits for the end of what was stopped and removes what
//! that had written.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use slotpilot_core::LockExt;

use crate::speech::{Failure, FailureReason, Keep, SpeechError, Spoken, prune};
use crate::speech_engine::{Engine, Stop, Utterance};

/// How long a request waits for its speech.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Patience {
    /// As long as others are before it, then so long for the engine.
    Engine(Duration),
    /// So long in all since it was asked, waiting behind others included.
    InAll { asked: Instant, limit: Duration },
    /// So long for its turn, then so long for the engine.
    Turn { wait: Duration, limit: Duration },
}

impl Patience {
    /// Whether the request is for an entry of the speech table, which is
    /// judged by how the run goes.
    fn judges(self) -> bool {
        match self {
            Patience::InAll { .. } | Patience::Turn { .. } => true,
            Patience::Engine(_) => false,
        }
    }
}

/// Who asked for speech and may go before it is there, e.g. a display that
/// closes its connection.
#[derive(Default)]
pub struct Caller(Mutex<Presence>);

#[derive(Default)]
struct Presence {
    gone: bool,
    /// Where its request waits.
    queue: Option<Arc<Queue>>,
}

impl Caller {
    /// Takes its request out of the queue, or keeps it from getting there.
    pub fn leave(&self) {
        let queue = {
            let mut presence = self.0.lock_or_recover();
            presence.gone = true;
            presence.queue.take()
        };
        if let Some(queue) = queue {
            // With the lock, the request has either not looked yet whether
            // its caller is there or waits already.
            let _state = queue.state.lock_or_recover();
            queue.changed.notify_all();
        }
    }

    fn is_gone(&self) -> bool {
        self.0.lock_or_recover().gone
    }

    fn waits_in(&self, queue: &Arc<Queue>) {
        self.0.lock_or_recover().queue = Some(queue.clone());
    }
}

/// The files engines write now, for all of them: they share the folders.
#[derive(Default)]
pub struct Parts(Mutex<HashSet<PathBuf>>);

/// A file in [`Parts`] while it lives.
struct Part<'a>(&'a Parts, &'a Path);

impl Parts {
    fn begin<'a>(&'a self, path: &'a Path) -> Part<'a> {
        self.0.lock_or_recover().insert(path.to_owned());
        Part(self, path)
    }

    /// Deletes `path` unless it is being written.
    pub fn delete_left_behind(&self, path: &Path) {
        // Held meanwhile, so nobody begins it.
        let written = self.0.lock_or_recover();
        if !written.contains(path) {
            let _ = fs::remove_file(path);
        }
    }
}

impl Drop for Part<'_> {
    fn drop(&mut self) {
        self.0.0.lock_or_recover().remove(self.1);
    }
}

/// A synthesis asked of an engine.
#[derive(Clone)]
pub struct Order {
    pub engine: Engine,
    pub utterance: Utterance,
    /// The file the engine writes, which becomes `path` once complete.
    pub part: PathBuf,
    pub parts: Arc<Parts>,
    pub path: PathBuf,
    /// Where the same speech is if it was prepared ahead.
    pub prepared: PathBuf,
    pub keep: Keep,
    /// How many files the folder of `path` keeps.
    pub limit: Option<usize>,
}

impl Order {
    /// The finished speech, if it is there already; a probe is to run the
    /// engine and has none.
    pub fn finished(&self) -> Option<PathBuf> {
        if self.keep.is_probe() {
            return None;
        }
        [&self.path, &self.prepared]
            .into_iter()
            .find(|path| path.is_file())
            .cloned()
    }

    /// Runs the engine; leaves the whole file or none, and of a probe
    /// nothing.
    fn make(&self, stop: &Stop) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let part = &self.part;
        let _writing = self.parts.begin(part);
        let result = catch_unwind(AssertUnwindSafe(|| self.utterance.speak(part, stop)))
            .unwrap_or_else(|_| Err(io::Error::other("the engine panicked")))
            .and_then(|()| match fs::metadata(part) {
                Ok(meta) if meta.len() > 0 && self.keep.is_probe() => fs::remove_file(part),
                Ok(meta) if meta.len() > 0 => fs::rename(part, &self.path),
                _ => Err(io::Error::other("the engine wrote no audio")),
            });
        if result.is_err() {
            let _ = fs::remove_file(part);
        } else if let (Some(limit), Some(dir)) = (self.limit, self.path.parent()) {
            prune(dir, limit, &self.parts);
        }
        result
    }
}

/// How a run ended, for everybody who waited for it.
#[derive(Debug, Clone)]
enum Outcome {
    /// It was there when its turn came.
    Found(PathBuf),
    /// Made now, with how long the engine took.
    Made(PathBuf, Duration),
    Failed(String),
    /// Stopped for an announcement.
    Interrupted,
}

/// A text waiting for the engine, being spoken or just done.
struct Run {
    id: u64,
    order: Order,
    stop: Arc<Stop>,
    started: Option<Instant>,
    /// Since when announcements for an entry have waited for it.
    needed: Option<Instant>,
    /// Others were before it when it was asked for, or came before it since.
    behind: bool,
    /// The announcements waiting for it.
    announcements: usize,
    /// Those of them that are for an entry of the speech table
    /// ([`Patience::judges`]).
    judging: usize,
    /// The preparations and probes waiting for it.
    preparations: usize,
    outcome: Option<Outcome>,
    /// Somebody was told how it went ([`Spoken::reports`]).
    reported: bool,
}

impl Run {
    fn waiters(&mut self, keep: Keep) -> &mut usize {
        if keep.is_announcement() {
            &mut self.announcements
        } else {
            &mut self.preparations
        }
    }

    /// Whether a request is one to learn how the entry does.
    fn judged_by(keep: Keep, patience: Patience) -> bool {
        (keep.is_announcement() || keep.is_probe()) && patience.judges()
    }

    fn deserted(&self) -> bool {
        self.announcements == 0 && self.preparations == 0
    }

    /// An announcement waits for it.
    fn urgent(&self) -> bool {
        self.outcome.is_none() && self.announcements > 0
    }

    /// A probe that waits no longer for the announcements.
    fn firm(&self) -> bool {
        self.outcome.is_none() && self.order.keep == (Keep::Probe { firm: true })
    }

    /// How long the engine has worked for the entry whose announcements wait
    /// for it, if nobody was told yet how it did.
    fn worked(&self, now: Instant) -> Duration {
        match (self.started, self.needed) {
            (Some(started), Some(needed)) if !self.reported && self.outcome.is_none() => {
                now.saturating_duration_since(started.max(needed))
            }
            _ => Duration::ZERO,
        }
    }

    /// Whether `order` is served by this run as well.
    fn serves(&self, order: &Order) -> bool {
        let same = self.order.path == order.path
            || (order.keep.is_announcement() && self.order.path == order.prepared);
        same && self.outcome.is_none() && !self.stop.is_set()
    }

    /// Whether to tell this request how the run went: the first for an entry
    /// that learns it. Others would keep it to
    /// themselves.
    fn report(&mut self, judges: bool) -> bool {
        judges && !std::mem::replace(&mut self.reported, true)
    }
}

#[derive(Default)]
struct State {
    /// In the order they were asked for.
    runs: Vec<Run>,
    next_id: u64,
    /// The run the engine works on.
    running: Option<u64>,
    /// The queue's thread is there.
    working: bool,
    /// While above 0 no run begins.
    holds: usize,
}

impl State {
    fn run(&mut self, id: u64) -> &mut Run {
        self.runs
            .iter_mut()
            .find(|run| run.id == id)
            .expect("a run stays while someone waits for it")
    }

    fn announcements(&self) -> usize {
        self.runs.iter().map(|run| run.announcements).sum()
    }

    /// Adds a request to the run that serves it, a new one if there is none.
    fn join(&mut self, order: Order, judges: bool) -> u64 {
        let keep = order.keep;
        let id = match self.runs.iter().find(|run| run.serves(&order)) {
            Some(run) => run.id,
            None => {
                self.next_id += 1;
                let firm = order.keep == (Keep::Probe { firm: true });
                if firm {
                    // It comes before them.
                    let waiting = self.runs.iter_mut().filter(|run| run.started.is_none());
                    waiting.for_each(|run| run.behind = true);
                }
                self.runs.push(Run {
                    id: self.next_id,
                    order,
                    stop: Arc::default(),
                    started: None,
                    needed: None,
                    behind: !firm && self.runs.iter().any(|run| run.urgent() || run.firm()),
                    announcements: 0,
                    judging: 0,
                    preparations: 0,
                    outcome: None,
                    reported: false,
                });
                self.next_id
            }
        };
        let run = self.run(id);
        if judges {
            if run.judging == 0 {
                run.needed = Some(Instant::now());
            }
            run.judging += 1;
        }
        *run.waiters(keep) += 1;
        self.give_way();
        id
    }

    /// Takes a request away again; a run nobody waits for is stopped.
    fn leave(&mut self, id: u64, keep: Keep, judges: bool) {
        let running = self.running == Some(id);
        let run = self.run(id);
        *run.waiters(keep) -= 1;
        run.judging -= usize::from(judges);
        if run.deserted() {
            if running {
                run.stop.set();
            } else {
                self.runs.retain(|run| run.id != id);
            }
        }
        self.give_way();
    }

    /// Stops a preparation under way if an announcement or a firm probe
    /// waits behind it.
    fn give_way(&mut self) {
        let Some(running) = self.running else {
            return;
        };
        if self
            .runs
            .iter()
            .any(|run| run.id != running && (run.urgent() || run.firm()))
        {
            let run = self.run(running);
            if run.announcements == 0 && !run.firm() {
                run.stop.set();
            }
        }
    }

    /// The run whose turn it is: a firm probe, then announcements.
    fn next(&mut self) -> Option<&mut Run> {
        let index = self
            .runs
            .iter()
            .position(Run::firm)
            .or_else(|| self.runs.iter().position(Run::urgent))
            .or_else(|| self.runs.iter().position(|run| run.outcome.is_none()))?;
        Some(&mut self.runs[index])
    }

    /// Ends the run `id`.
    fn finish(&mut self, id: u64, outcome: Outcome) {
        self.run(id).outcome = Some(outcome);
        self.runs
            .retain(|run| run.outcome.is_none() || !run.deserted());
    }
}

#[derive(Default)]
pub struct Queue {
    state: Mutex<State>,
    /// Anything in the state changed.
    changed: Condvar,
}

/// Keeps the engine from running while it lives.
pub struct Hold<'a>(&'a Queue);

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        self.0.state.lock_or_recover().holds -= 1;
        self.0.changed.notify_all();
    }
}

impl Queue {
    pub fn new() -> Arc<Self> {
        Arc::default()
    }

    /// The announcements waiting for speech, the one being made included.
    pub fn announcements(&self) -> usize {
        self.state.lock_or_recover().announcements()
    }

    /// How many of the runs not begun yet had others before them.
    #[cfg(test)]
    pub fn behind(&self) -> usize {
        let state = self.state.lock_or_recover();
        let runs = state.runs.iter();
        runs.filter(|run| run.started.is_none() && run.behind)
            .count()
    }

    /// The runs not done yet.
    #[cfg(test)]
    pub fn waiting(&self) -> usize {
        let state = self.state.lock_or_recover();
        let runs = state.runs.iter();
        runs.filter(|run| run.outcome.is_none()).count()
    }

    #[cfg(test)]
    pub fn is_held(&self) -> bool {
        self.state.lock_or_recover().holds > 0
    }

    /// Waits for the run under way and lets none begin while the result
    /// lives.
    pub fn hold(&self) -> Hold<'_> {
        let mut state = self.state.lock_or_recover();
        state.holds += 1;
        let hold = Hold(self);
        while state.running.is_some() {
            state = self.wait(state);
        }
        drop(state);
        hold
    }

    /// Stops the run under way and lets none begin any more; waits for its
    /// end until `until`.
    pub fn close(&self, until: Instant) {
        let mut state = self.state.lock_or_recover();
        state.holds += 1;
        while let Some(running) = state.running {
            state.run(running).stop.set();
            let now = Instant::now();
            if now >= until {
                return;
            }
            state = self
                .changed
                .wait_timeout(state, until - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Has `order` made and waits for it. Refused as busy when
    /// `max_announcements` wait already; preparations are not counted. Ends
    /// early once `caller` has gone.
    pub fn make(
        self: &Arc<Self>,
        order: Order,
        patience: Patience,
        caller: Option<&Caller>,
        max_announcements: usize,
    ) -> Result<Spoken, SpeechError> {
        let asked = Instant::now();
        let keep = order.keep;
        let judges = Run::judged_by(keep, patience);
        let gone = || caller.is_some_and(Caller::is_gone);
        if let Some(caller) = caller {
            caller.waits_in(self);
        }
        let mut state = self.state.lock_or_recover();
        if gone() {
            let mut runs = state.runs.iter();
            let others = runs.any(|run| run.judging > 0 && run.serves(&order));
            let worked = Duration::ZERO;
            return Err(SpeechError::Gone { others, worked });
        }
        if keep.is_announcement() && state.announcements() >= max_announcements {
            return Err(SpeechError::Busy);
        }
        let id = state.join(order, judges);
        if !state.working {
            state.working = true;
            let queue = self.clone();
            let thread = std::thread::Builder::new().name("speech".into());
            if let Err(error) = thread.spawn(move || queue.work()) {
                state.working = false;
                state.leave(id, keep, judges);
                return Err(SpeechError::Failed(error.into()));
            }
        }
        loop {
            let run = state.run(id);
            if gone() {
                let others = run.judging > usize::from(judges);
                let worked = if others || !judges {
                    Duration::ZERO
                } else {
                    run.worked(Instant::now())
                };
                state.leave(id, keep, judges);
                return Err(SpeechError::Gone { others, worked });
            }
            // The outcome before the time: this thread may wake up late.
            if let Some(outcome) = run.outcome.clone() {
                let result = match outcome {
                    Outcome::Found(path) => Ok(Spoken::there(path)),
                    Outcome::Made(path, took) => Ok(Spoken {
                        path,
                        took,
                        reports: run.report(judges),
                    }),
                    Outcome::Failed(message) => Err(SpeechError::Failed(Failure {
                        reason: FailureReason::Error,
                        message,
                        reports: run.report(judges),
                    })),
                    Outcome::Interrupted => Err(SpeechError::Interrupted),
                };
                state.leave(id, keep, judges);
                return result;
            }
            let deadline = match patience {
                Patience::Engine(limit) => run.started.map(|started| started.max(asked) + limit),
                Patience::InAll { asked, limit } => Some(asked + limit),
                Patience::Turn { wait, limit } => Some(match run.started {
                    Some(started) => started + limit,
                    None => asked + wait,
                }),
            };
            let now = Instant::now();
            state = match deadline {
                None => self.wait(state),
                Some(deadline) if now < deadline => {
                    self.changed
                        .wait_timeout(state, deadline - now)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                Some(_) => {
                    // The engine is to blame only if it had all the time.
                    let had_all = match patience {
                        Patience::Engine(_) => true,
                        Patience::Turn { .. } => run.started.is_some(),
                        Patience::InAll { limit, .. } => {
                            !run.behind || run.started.is_some_and(|started| now >= started + limit)
                        }
                    };
                    let failure = Failure {
                        reason: FailureReason::Timeout,
                        message: format!("{} took too long", run.order.engine),
                        reports: had_all && run.report(judges),
                    };
                    state.leave(id, keep, judges);
                    return Err(SpeechError::Failed(failure));
                }
            };
        }
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.changed
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The queue's thread: one run after the other until none is left.
    fn work(&self) {
        let mut state = self.state.lock_or_recover();
        loop {
            while state.holds > 0 {
                state = self.wait(state);
            }
            let Some(run) = state.next() else {
                state.working = false;
                return;
            };
            let begun = Instant::now();
            run.started = Some(begun);
            let (id, order, stop) = (run.id, run.order.clone(), run.stop.clone());
            state.running = Some(id);
            drop(state);
            self.changed.notify_all();

            let outcome = match order.finished() {
                // Made since it was asked for.
                Some(path) => Outcome::Found(path),
                None => match order.make(&stop) {
                    Ok(()) => Outcome::Made(order.path, begun.elapsed()),
                    // Whoever still waits for a stopped run is a
                    // preparation.
                    Err(_) if stop.is_set() => Outcome::Interrupted,
                    Err(error) => Outcome::Failed(error.to_string()),
                },
            };

            state = self.state.lock_or_recover();
            state.running = None;
            state.finish(id, outcome);
            self.changed.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread::{JoinHandle, spawn};

    use tempfile::TempDir;

    use super::*;
    use crate::speech::tests::{Steps, add_voice, step_speech, until};
    use crate::speech::{CACHE_FOLDER, Speech};
    use crate::speech_programs::{ESPEAK_VOICE, Job, Runner};

    /// Longer than any test takes.
    const LONG: Duration = Duration::from_secs(600);

    /// The patience of a request for an entry, longer than any test takes.
    fn long() -> Patience {
        Patience::InAll {
            asked: Instant::now(),
            limit: LONG,
        }
    }

    fn soon() -> Patience {
        Patience::InAll {
            asked: Instant::now(),
            limit: Duration::from_millis(50),
        }
    }

    type Answer = Result<Spoken, SpeechError>;

    fn ask(speech: &Speech, voice: &str, text: &str, keep: Keep, patience: Patience) -> Answer {
        let voice = speech.choose("de", Some(voice)).unwrap();
        speech.synthesize_voice(&voice, "de", text, keep, patience, None)
    }

    /// Asks on a thread of its own for a caller who may go.
    fn calling(
        speech: &Speech,
        text: &'static str,
        keep: Keep,
    ) -> (Arc<Caller>, JoinHandle<Answer>) {
        let caller = Arc::new(Caller::default());
        let (speech, asking) = (speech.clone(), caller.clone());
        let answer = spawn(move || {
            let voice = speech.choose("de", Some(PIPER)).unwrap();
            speech.synthesize_voice(&voice, "de", text, keep, long(), Some(&asking))
        });
        (caller, answer)
    }

    /// Whether others wait for the text of a caller who has gone, and how
    /// long the engine worked for it.
    fn gone(answer: JoinHandle<Answer>) -> (bool, Duration) {
        match answer.join().unwrap() {
            Err(SpeechError::Gone { others, worked }) => (others, worked),
            other => panic!("not gone: {other:?}"),
        }
    }

    /// Asks on a thread of its own.
    fn asking(
        speech: &Speech,
        voice: &'static str,
        text: &'static str,
        keep: Keep,
        patience: Patience,
    ) -> JoinHandle<Answer> {
        let speech = speech.clone();
        spawn(move || ask(&speech, voice, text, keep, patience))
    }

    const PIPER: &str = "de_DE-a";

    fn both() -> (Speech, Steps, TempDir) {
        let (speech, steps, folder) = step_speech(true, true);
        add_voice(folder.path(), "de", PIPER);
        (speech, steps, folder)
    }

    fn failure(answer: Answer) -> Failure {
        match answer {
            Err(SpeechError::Failed(failure)) => failure,
            other => panic!("not failed: {other:?}"),
        }
    }

    /// The files in `dir` and its folders.
    fn files(dir: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                found.extend(files(&entry.path()));
            } else {
                found.push(entry.path());
            }
        }
        found
    }

    #[test]
    fn espeak_ng_speaks_while_piper_hangs() {
        let (speech, steps, _folder) = both();
        let piper = asking(&speech, PIPER, "one", Keep::Cache, long());
        let hanging = steps.next();
        let espeak = asking(&speech, ESPEAK_VOICE, "one", Keep::Cache, long());
        let step = steps.next();
        assert_eq!(step.job.program, Path::new("/usr/bin/espeak-ng"));
        step.succeed();
        assert!(espeak.join().unwrap().unwrap().reports);
        assert!(!piper.is_finished());
        hanging.succeed();
        piper.join().unwrap().unwrap();
    }

    #[test]
    fn a_program_that_takes_too_long_is_stopped_and_leaves_nothing() {
        let (speech, steps, folder) = both();
        let limit = Patience::Engine(Duration::from_millis(50));
        let late = asking(&speech, PIPER, "late", Keep::Cache, limit);
        let hanging = steps.next();
        let failure = failure(late.join().unwrap());
        assert_eq!(failure.reason, FailureReason::Timeout);
        hanging.wait_until_stopped();
        // The engine is free again.
        let next = asking(&speech, PIPER, "next", Keep::Cache, long());
        steps.next().succeed();
        let path = next.join().unwrap().unwrap().path;
        assert_eq!(files(&folder.path().join(CACHE_FOLDER)), [path]);
    }

    #[test]
    fn an_engine_with_nothing_else_to_do_is_to_blame_for_a_late_answer() {
        let (speech, _steps, _folder) = both();
        let failure = failure(ask(&speech, PIPER, "late", Keep::Once, soon()));
        assert_eq!(failure.reason, FailureReason::Timeout);
        assert!(failure.reports);
    }

    #[test]
    fn waiting_behind_others_counts_for_the_limit_but_not_against_the_engine() {
        let (speech, steps, _folder) = both();
        let first = asking(&speech, PIPER, "first", Keep::Cache, long());
        let running = steps.next();
        let failure = failure(ask(&speech, PIPER, "second", Keep::Cache, soon()));
        assert_eq!(failure.reason, FailureReason::Timeout);
        assert!(!failure.reports);
        running.succeed();
        first.join().unwrap().unwrap();
        // The text given up is not spoken any more.
        let third = asking(&speech, PIPER, "third", Keep::Cache, long());
        let step = steps.next();
        assert_eq!(step.job.stdin, "third");
        step.succeed();
        third.join().unwrap().unwrap();
    }

    #[test]
    fn who_gives_up_leaves_the_run_to_those_with_more_patience() {
        let (speech, steps, _folder) = both();
        let patient = asking(&speech, PIPER, "same", Keep::Cache, long());
        let running = steps.next();
        assert!(failure(ask(&speech, PIPER, "same", Keep::Cache, soon())).reports);
        running.succeed();
        // Each run is reported once.
        assert!(!patient.join().unwrap().unwrap().reports);
    }

    /// The patience of a request that names no entry.
    const NAMELESS: Patience = Patience::Engine(LONG);

    #[test]
    fn who_names_no_entry_leaves_the_report_to_one_who_does() {
        let (speech, steps, _folder) = both();
        for (text, speaks) in [("one", true), ("two", false)] {
            let nameless: Vec<_> = (0..3)
                .map(|_| asking(&speech, PIPER, text, Keep::Once, NAMELESS))
                .collect();
            let running = steps.next();
            until(|| speech.announcements(Engine::Piper) == 3);
            let named = asking(&speech, PIPER, text, Keep::Once, long());
            until(|| speech.announcements(Engine::Piper) == 4);
            if speaks {
                running.succeed();
            } else {
                running.fail();
            }
            let reports = |asked: JoinHandle<Answer>| match asked.join().unwrap() {
                Ok(spoken) => spoken.reports,
                Err(SpeechError::Failed(failure)) => failure.reports,
                Err(other) => panic!("{other:?}"),
            };
            assert!(nameless.into_iter().all(|asked| !reports(asked)), "{text}");
            assert!(reports(named), "{text}");
        }
    }

    #[test]
    fn work_counts_though_one_who_names_no_entry_waits_on() {
        let (speech, steps, _folder) = both();
        let nameless = asking(&speech, PIPER, "same", Keep::Cache, NAMELESS);
        let running = steps.next();
        // Were this counted, it would show below.
        std::thread::sleep(Duration::from_millis(100));
        let needed = Instant::now();
        let (caller, answer) = calling(&speech, "same", Keep::Cache);
        until(|| speech.announcements(Engine::Piper) == 2);
        caller.leave();
        let (others, worked) = gone(answer);
        assert!(!others && !worked.is_zero() && worked <= needed.elapsed());
        assert!(!running.stop.is_set());
        running.succeed();
        assert!(!nameless.join().unwrap().unwrap().reports);
    }

    #[test]
    fn a_caller_who_goes_stops_the_engine_for_the_next_text() {
        let (speech, steps, folder) = both();
        let (first, first_answer) = calling(&speech, "first", Keep::Once);
        let running = steps.next();
        let (second, second_answer) = calling(&speech, "second", Keep::Once);
        until(|| speech.announcements(Engine::Piper) == 2);
        let third = asking(&speech, PIPER, "third", Keep::Once, long());
        until(|| speech.announcements(Engine::Piper) == 3);
        // One who waits leaves the queue, and the engine goes on.
        second.leave();
        assert_eq!(gone(second_answer), (false, Duration::ZERO));
        assert_eq!(speech.announcements(Engine::Piper), 2);
        assert!(!running.stop.is_set());
        first.leave();
        let (others, worked) = gone(first_answer);
        assert!(!others && !worked.is_zero());
        running.wait_until_stopped();
        let step = steps.next();
        assert_eq!(step.job.stdin, "third");
        step.succeed();
        let path = third.join().unwrap().unwrap().path;
        assert_eq!(files(&folder.path().join(CACHE_FOLDER)), [path]);
        assert!(steps.none_left());
    }

    #[test]
    fn a_caller_who_goes_leaves_the_run_to_the_others() {
        let (speech, steps, _folder) = both();
        let (caller, answer) = calling(&speech, "same", Keep::Cache);
        let running = steps.next();
        let stays = asking(&speech, PIPER, "same", Keep::Cache, long());
        until(|| speech.announcements(Engine::Piper) == 2);
        caller.leave();
        assert_eq!(gone(answer), (true, Duration::ZERO));
        assert!(!running.stop.is_set());
        running.succeed();
        assert!(stays.join().unwrap().unwrap().reports);
        assert!(steps.none_left());
    }

    #[test]
    fn callers_who_all_go_count_the_work_once() {
        let (speech, steps, _folder) = both();
        let begun = Instant::now();
        let (first, first_answer) = calling(&speech, "same", Keep::Cache);
        let running = steps.next();
        let (second, second_answer) = calling(&speech, "same", Keep::Cache);
        until(|| speech.announcements(Engine::Piper) == 2);
        first.leave();
        assert_eq!(gone(first_answer), (true, Duration::ZERO));
        second.leave();
        let (others, worked) = gone(second_answer);
        assert!(!others && !worked.is_zero() && worked <= begun.elapsed());
        running.wait_until_stopped();
    }

    #[test]
    fn work_that_was_reported_does_not_count_again() {
        let (speech, steps, _folder) = both();
        let (caller, answer) = calling(&speech, "same", Keep::Cache);
        let _running = steps.next();
        assert!(failure(ask(&speech, PIPER, "same", Keep::Cache, soon())).reports);
        caller.leave();
        assert_eq!(gone(answer), (false, Duration::ZERO));
    }

    #[test]
    fn work_for_a_preparation_does_not_count() {
        let (speech, steps, _folder) = both();
        let ahead = asking(&speech, PIPER, "same", Keep::Prepared, long());
        let preparing = steps.next();
        // Were this counted, it would show below.
        std::thread::sleep(Duration::from_millis(100));
        let needed = Instant::now();
        let (caller, answer) = calling(&speech, "same", Keep::Cache);
        until(|| speech.announcements(Engine::Piper) == 1);
        caller.leave();
        let (others, worked) = gone(answer);
        assert!(!others && worked <= needed.elapsed());
        preparing.succeed();
        ahead.join().unwrap().unwrap();
    }

    #[test]
    fn a_caller_gone_before_its_turn_to_ask_disturbs_nobody() {
        let (speech, steps, _folder) = both();
        let ahead = asking(&speech, PIPER, "ahead", Keep::Prepared, long());
        let preparing = steps.next();
        let caller = Caller::default();
        caller.leave();
        let voice = speech.choose("de", Some(PIPER)).unwrap();
        for text in ["ahead", "other"] {
            let answer =
                speech.synthesize_voice(&voice, "de", text, Keep::Cache, long(), Some(&caller));
            assert!(matches!(
                answer,
                Err(SpeechError::Gone { others: false, .. })
            ));
        }
        assert!(!preparing.stop.is_set());
        preparing.succeed();
        ahead.join().unwrap().unwrap();
        assert!(steps.none_left());
    }

    #[test]
    fn who_waits_for_the_same_text_shares_its_failure() {
        let (speech, steps, folder) = both();
        let first = asking(&speech, PIPER, "same", Keep::Cache, long());
        let running = steps.next();
        let second = asking(&speech, PIPER, "same", Keep::Cache, long());
        until(|| speech.announcements(Engine::Piper) == 2);
        running.fail();
        let failures = [first, second].map(|asked| failure(asked.join().unwrap()));
        for failure in &failures {
            assert_eq!(failure.reason, FailureReason::Error);
        }
        assert_eq!(failures.iter().filter(|f| f.reports).count(), 1);
        assert!(files(&folder.path().join(CACHE_FOLDER)).is_empty());
        // Asked again later, it is tried again: the only other run.
        let again = asking(&speech, PIPER, "same", Keep::Cache, long());
        steps.next().succeed();
        assert!(again.join().unwrap().unwrap().reports);
        assert!(steps.none_left());
        // From the cache there is nothing to report.
        assert!(
            !ask(&speech, PIPER, "same", Keep::Cache, long())
                .unwrap()
                .reports
        );
    }

    #[test]
    fn an_announcement_stops_a_preparation() {
        let (speech, steps, folder) = both();
        let ahead = asking(&speech, PIPER, "ahead", Keep::Prepared, long());
        let preparing = steps.next();
        let now = asking(&speech, PIPER, "now", Keep::Once, long());
        preparing.wait_until_stopped();
        assert!(matches!(
            ahead.join().unwrap(),
            Err(SpeechError::Interrupted)
        ));
        let step = steps.next();
        assert_eq!(step.job.stdin, "now");
        step.succeed();
        let path = now.join().unwrap().unwrap().path;
        assert_eq!(files(&folder.path().join(CACHE_FOLDER)), [path]);
    }

    /// Probes Piper on a thread of its own, waiting for its turn as long as
    /// it takes.
    fn probing(speech: &Speech, firm: bool) -> JoinHandle<Answer> {
        let patience = Patience::Turn {
            wait: LONG,
            limit: LONG,
        };
        asking(speech, PIPER, "probe", Keep::Probe { firm }, patience)
    }

    #[test]
    fn a_probe_runs_the_engine_each_time_and_leaves_no_file() {
        let (speech, steps, folder) = both();
        for firm in [false, true, false] {
            let probe = probing(&speech, firm);
            steps.next().succeed();
            assert!(probe.join().unwrap().unwrap().reports);
        }
        assert!(files(&folder.path().join(CACHE_FOLDER)).is_empty());
        assert!(speech.idle());
    }

    #[test]
    fn a_probe_gives_way_to_announcements_unless_it_is_firm() {
        let (speech, steps, _folder) = both();
        let probe = probing(&speech, false);
        let running = steps.next();
        let first = asking(&speech, PIPER, "first", Keep::Once, long());
        running.wait_until_stopped();
        assert!(matches!(
            probe.join().unwrap(),
            Err(SpeechError::Interrupted)
        ));
        let running = steps.next();
        assert_eq!(running.job.stdin, "first");
        let second = asking(&speech, PIPER, "second", Keep::Once, long());
        until(|| speech.announcements(Engine::Piper) == 2);
        // It does not stop an announcement, but comes before the next one.
        let probe = probing(&speech, true);
        until(|| speech.waiting(Engine::Piper) == 3);
        assert!(!running.stop.is_set());
        running.succeed();
        first.join().unwrap().unwrap();
        let running = steps.next();
        assert_eq!(running.job.stdin, "probe");
        let third = asking(&speech, PIPER, "third", Keep::Once, long());
        until(|| speech.announcements(Engine::Piper) == 2);
        assert!(!running.stop.is_set());
        running.succeed();
        assert!(probe.join().unwrap().unwrap().reports);
        for (asked, text) in [(second, "second"), (third, "third")] {
            let step = steps.next();
            assert_eq!(step.job.stdin, text);
            step.succeed();
            asked.join().unwrap().unwrap();
        }
    }

    #[test]
    fn a_firm_probe_stops_a_preparation() {
        let (speech, steps, _folder) = both();
        let ahead = asking(&speech, PIPER, "ahead", Keep::Prepared, long());
        let preparing = steps.next();
        let probe = probing(&speech, true);
        preparing.wait_until_stopped();
        assert!(matches!(
            ahead.join().unwrap(),
            Err(SpeechError::Interrupted)
        ));
        steps.next().succeed();
        probe.join().unwrap().unwrap();
    }

    #[test]
    fn a_probe_counts_the_time_of_the_engine_only() {
        let (speech, steps, _folder) = both();
        let short = Duration::from_millis(50);
        let first = asking(&speech, PIPER, "first", Keep::Once, long());
        let running = steps.next();
        // It had no turn, so it says nothing of the engine.
        let patience = Patience::Turn {
            wait: short,
            limit: LONG,
        };
        let answer = ask(
            &speech,
            PIPER,
            "probe",
            Keep::Probe { firm: false },
            patience,
        );
        assert!(!failure(answer).reports);
        let patience = Patience::Turn {
            wait: LONG,
            limit: short,
        };
        let probe = asking(
            &speech,
            PIPER,
            "probe",
            Keep::Probe { firm: true },
            patience,
        );
        until(|| speech.waiting(Engine::Piper) == 2);
        std::thread::sleep(2 * short);
        assert!(!probe.is_finished());
        running.succeed();
        first.join().unwrap().unwrap();
        // The engine hangs.
        steps.next().wait_until_stopped();
        let failure = failure(probe.join().unwrap());
        assert_eq!(failure.reason, FailureReason::Timeout);
        assert!(failure.reports);
    }

    #[test]
    fn time_lost_to_a_probe_does_not_count_against_the_engine() {
        let (speech, steps, _folder) = both();
        let probe = probing(&speech, true);
        let probed = steps.next();
        assert!(!failure(ask(&speech, PIPER, "while", Keep::Once, soon())).reports);
        probed.succeed();
        probe.join().unwrap().unwrap();
    }

    #[test]
    fn a_preparation_of_the_text_needed_is_waited_for() {
        let (speech, steps, _folder) = both();
        let ahead = asking(&speech, PIPER, "same", Keep::Prepared, long());
        let preparing = steps.next();
        let now = asking(&speech, PIPER, "same", Keep::Cache, long());
        until(|| speech.announcements(Engine::Piper) == 1);
        // Nor does another announcement stop it now.
        let other = asking(&speech, PIPER, "other", Keep::Cache, long());
        until(|| speech.announcements(Engine::Piper) == 2);
        assert!(!preparing.stop.is_set());
        preparing.succeed();
        let ahead = ahead.join().unwrap().unwrap();
        let now = now.join().unwrap().unwrap();
        assert_eq!(ahead.path, now.path);
        assert!(now.path.starts_with(speech.prepared_dir()));
        // A preparation has nothing to report, an announcement does.
        assert!(!ahead.reports && now.reports);
        let step = steps.next();
        assert_eq!(step.job.stdin, "other");
        step.succeed();
        other.join().unwrap().unwrap();
        assert!(steps.none_left());
    }

    #[test]
    fn a_preparation_gives_way_once_nobody_needs_its_text_now() {
        let (speech, steps, _folder) = both();
        let ahead = asking(&speech, PIPER, "same", Keep::Prepared, long());
        let preparing = steps.next();
        let needed = asking(&speech, PIPER, "same", Keep::Cache, soon());
        until(|| speech.announcements(Engine::Piper) == 1 || needed.is_finished());
        let other = asking(&speech, PIPER, "other", Keep::Cache, long());
        preparing.wait_until_stopped();
        assert!(matches!(
            ahead.join().unwrap(),
            Err(SpeechError::Interrupted)
        ));
        assert!(failure(needed.join().unwrap()).reports);
        let step = steps.next();
        assert_eq!(step.job.stdin, "other");
        step.succeed();
        other.join().unwrap().unwrap();
    }

    #[test]
    fn a_preparation_takes_no_place_from_the_announcements() {
        let (speech, steps, _folder) = both();
        let speech = speech.with_limits(1, 10);
        let ahead = asking(&speech, PIPER, "same", Keep::Prepared, long());
        let preparing = steps.next();
        assert!(speech.idle());
        let now = asking(&speech, PIPER, "same", Keep::Cache, long());
        until(|| !speech.idle());
        assert!(matches!(
            ask(&speech, PIPER, "more", Keep::Cache, long()),
            Err(SpeechError::Busy)
        ));
        // The other engine has places of its own.
        let espeak = asking(&speech, ESPEAK_VOICE, "more", Keep::Cache, long());
        steps.next().succeed();
        espeak.join().unwrap().unwrap();
        preparing.succeed();
        ahead.join().unwrap().unwrap();
        now.join().unwrap().unwrap();
        assert!(speech.idle());
    }

    #[test]
    fn clearing_the_cache_waits_for_both_engines() {
        let (speech, steps, folder) = both();
        let cache = folder.path().join(CACHE_FOLDER);
        let piper = asking(&speech, PIPER, "one", Keep::Cache, long());
        let piper_step = steps.next();
        let espeak = asking(&speech, ESPEAK_VOICE, "one", Keep::Cache, long());
        let espeak_step = steps.next();
        let clearing = {
            let speech = speech.clone();
            spawn(move || speech.forget_cache())
        };
        until(|| speech.held(Engine::Piper));
        assert!(cache.is_dir());
        piper_step.succeed();
        piper.join().unwrap().unwrap();
        // Past Piper, it waits for eSpeak NG.
        until(|| speech.held(Engine::EspeakNg));
        assert!(cache.is_dir() && !clearing.is_finished());
        espeak_step.succeed();
        espeak.join().unwrap().unwrap();
        clearing.join().unwrap();
        assert!(!cache.exists());
        // Both speak again.
        for voice in [PIPER, ESPEAK_VOICE] {
            let asked = asking(&speech, voice, "one", Keep::Cache, long());
            steps.next().succeed();
            asked.join().unwrap().unwrap();
        }
    }

    #[test]
    fn files_left_behind_are_removed_but_none_being_written() {
        let (speech, steps, folder) = both();
        let cache = folder.path().join(CACHE_FOLDER);
        let piper = asking(&speech, PIPER, "one", Keep::Cache, long());
        let hanging = steps.next();
        // The service was ended while an engine wrote it.
        let left = cache.join("left.part");
        fs::write(&left, "RI").unwrap();
        let other = cache.join("other.txt");
        fs::write(&other, "").unwrap();
        let espeak = asking(&speech, ESPEAK_VOICE, "one", Keep::Cache, long());
        steps.next().succeed();
        let spoken = espeak.join().unwrap().unwrap().path;
        let mut there = files(&cache);
        there.sort();
        let mut expected = [spoken, other, hanging.job.output.clone()];
        expected.sort();
        assert_eq!(there, expected);
        hanging.succeed();
        piper.join().unwrap().unwrap();
    }

    #[test]
    fn closing_stops_every_engine_and_lets_none_begin() {
        let (speech, steps, _folder) = both();
        let running: Vec<_> = [PIPER, ESPEAK_VOICE]
            .map(|voice| {
                let asked = asking(&speech, voice, "one", Keep::Cache, long());
                (asked, steps.next())
            })
            .into();
        speech.close(LONG);
        for (asked, step) in running {
            assert!(step.stop.is_set());
            step.wait_until_stopped();
            assert!(asked.join().unwrap().is_err());
        }
        let after = ask(&speech, PIPER, "two", Keep::Cache, soon());
        assert_eq!(failure(after).reason, FailureReason::Timeout);
        assert!(steps.none_left());
    }

    #[test]
    fn a_panic_while_running_an_engine_does_not_block_it() {
        struct Panicking;
        impl Runner for Panicking {
            fn run(&self, _job: &Job, _stop: &Stop) -> io::Result<()> {
                panic!("on purpose");
            }
        }
        let folder = tempfile::tempdir().unwrap();
        let espeak = Some(PathBuf::from("/usr/bin/espeak-ng"));
        let speech = Speech::new(None, espeak, folder.path(), Box::new(Panicking));
        for _ in 0..2 {
            let failure = failure(ask(&speech, ESPEAK_VOICE, "x", Keep::Cache, long()));
            assert_eq!(failure.reason, FailureReason::Error);
        }
    }
}
