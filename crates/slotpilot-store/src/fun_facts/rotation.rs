//! Which fact of the day is on: another one each round of the slide show,
//! none again until all had their turn.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::Found;

/// A kind shown waits so many facts, if there are others.
const KINDS_WAIT: usize = 3;

/// The facts shown so far, the same for all displays.
#[derive(Debug, Default)]
pub struct FactRotation {
    /// The ids of the facts that had their turn.
    shown: HashSet<String>,
    /// The kinds shown last, the newest at the end.
    kinds: Vec<&'static str>,
    /// The fact on, and since when.
    current: Option<(String, Instant)>,
}

impl FactRotation {
    /// The fact to show at `now`: the one on, or the next of `facts` (in
    /// the order of the day) once it was on for `hold`. Displays that ask
    /// at about the same time get the same one, and each display that asks
    /// every `hold` or a little later gets them all in turn.
    pub fn turn<'a>(
        &mut self,
        facts: &'a [Found],
        now: Instant,
        hold: Duration,
    ) -> Option<&'a Found> {
        if let Some((id, since)) = &self.current
            && let Some(on) = facts.iter().find(|found| found.id == *id)
            && now.saturating_duration_since(*since) < hold
        {
            return Some(on);
        }
        if facts.iter().all(|found| self.shown.contains(&found.id)) {
            self.shown.clear();
        }
        let last = self.current.take().map(|(id, _)| id);
        let waiting = || {
            facts.iter().filter(|found| {
                // Not twice in a row, unless it is the only one.
                !self.shown.contains(&found.id)
                    && (facts.len() == 1 || last.as_ref() != Some(&found.id))
            })
        };
        let next = waiting()
            .find(|found| !self.kinds.contains(&found.kind))
            .or_else(|| {
                // The kind shown longest ago.
                waiting()
                    .min_by_key(|found| self.kinds.iter().rposition(|kind| *kind == found.kind))
            })?;
        self.shown.insert(next.id.clone());
        self.kinds.push(next.kind);
        if self.kinds.len() > KINDS_WAIT {
            self.kinds.remove(0);
        }
        self.current = Some((next.id.clone(), now));
        Some(next)
    }
}
