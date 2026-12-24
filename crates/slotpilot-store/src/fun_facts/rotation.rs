//! Which fact and which quiz question are on: others each round of the
//! slide show, none again until all had their turn.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::Found;

/// A kind shown waits so many facts, if there are others.
const KINDS_WAIT: usize = 3;

/// What a round of the slide show wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted {
    pub fact: bool,
    pub quiz: bool,
}

/// What a round of the slide show has: a fact, and another one, of another
/// kind, to ask for ([`Found::quiz`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Round<'a> {
    pub fact: Option<&'a Found>,
    pub quiz: Option<&'a Found>,
}

/// The facts and questions shown so far, the same for all displays.
#[derive(Debug, Default)]
pub struct FactRotation {
    /// When the round began.
    since: Option<Instant>,
    facts: Turns,
    quizzes: Turns,
}

impl FactRotation {
    /// What to show at `now`: what is on, or the next of `found` (in the
    /// order of the day) once it was on for `hold`, which is told whether a
    /// fact and a question are. Displays that ask at about the same time
    /// get the same, and each display that asks every `hold` or a little
    /// later gets them all in turn.
    pub fn turn<'a>(
        &mut self,
        found: &'a [Found],
        now: Instant,
        hold: impl Fn(Wanted) -> Duration,
        wanted: Wanted,
    ) -> Round<'a> {
        let on = Wanted {
            fact: self.facts.current.is_some(),
            quiz: self.quizzes.current.is_some(),
        };
        let goes_on = |since: Instant| now.saturating_duration_since(since) < hold(on);
        let goes_on = (on.fact || on.quiz) && self.since.is_some_and(goes_on);
        if !goes_on {
            self.since = Some(now);
            self.facts.over();
            self.quizzes.over();
        }
        // The question on must not get its answer from a new fact.
        let asked = self.quizzes.on(found).map(|found| found.kind);
        let fact = wanted.fact.then(|| {
            let mut facts = found.iter().filter(|found| Some(found.kind) != asked);
            self.facts.turn(&mut facts)
        });
        let fact = fact.flatten();
        let quiz = wanted.quiz.then(|| {
            let mut asked = (found.iter())
                .filter(|found| found.quiz.is_some())
                .filter(|found| fact.is_none_or(|fact| fact.kind != found.kind));
            self.quizzes.turn(&mut asked)
        });
        let quiz = quiz.flatten();
        if fact.is_none() {
            self.facts.over();
        }
        if quiz.is_none() {
            self.quizzes.over();
        }
        Round { fact, quiz }
    }
}

/// The turns of the facts, or of the questions.
#[derive(Debug, Default)]
struct Turns {
    /// The ids of those that had their turn.
    shown: HashSet<String>,
    /// The kinds shown last, the newest at the end.
    kinds: Vec<&'static str>,
    /// The one on.
    current: Option<String>,
    /// The one on before.
    last: Option<String>,
}

impl Turns {
    /// The turn of the one on is over.
    fn over(&mut self) {
        if let Some(id) = self.current.take() {
            self.last = Some(id);
        }
    }

    fn on<'a>(&self, found: &'a [Found]) -> Option<&'a Found> {
        let id = self.current.as_ref()?;
        found.iter().find(|found| found.id == *id)
    }

    /// The one on, if it is still among `found`, else the next of them.
    fn turn<'a>(&mut self, found: &mut dyn Iterator<Item = &'a Found>) -> Option<&'a Found> {
        let found: Vec<&Found> = found.collect();
        if let Some(id) = &self.current
            && let Some(on) = found.iter().find(|found| found.id == *id)
        {
            return Some(on);
        }
        self.over();
        if found.iter().all(|found| self.shown.contains(&found.id)) {
            for found in &found {
                self.shown.remove(&found.id);
            }
        }
        let waiting = || {
            found.iter().copied().filter(|next| {
                // Not twice in a row, unless it is the only one.
                !self.shown.contains(&next.id)
                    && (found.len() == 1 || self.last.as_ref() != Some(&next.id))
            })
        };
        let next = waiting()
            .find(|found| !self.kinds.contains(&found.kind))
            .or_else(|| {
                // The kind shown longest ago.
                waiting()
                    .min_by_key(|found| self.kinds.iter().rposition(|kind| *kind == found.kind))
            })
            .or_else(|| found.first().copied())?;
        self.shown.insert(next.id.clone());
        self.kinds.push(next.kind);
        if self.kinds.len() > KINDS_WAIT {
            self.kinds.remove(0);
        }
        self.current = Some(next.id.clone());
        Some(next)
    }
}
