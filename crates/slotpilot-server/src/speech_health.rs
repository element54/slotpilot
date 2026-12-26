//! Which entries of the speech table keep failing, for every display at
//! once: an entry that failed three times in a row in a language is paused
//! there for a minute, so the displays need not wait for it each time.
//! After that one text tries it; if that fails too, the next minute begins.
//!
//! Only kept in memory, and forgotten when the settings or the voices
//! change (`speech_table.rs`).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// After how many failures in a row an entry is paused.
const FAILURES: u32 = 3;
/// How long it is paused.
pub const PAUSE: Duration = Duration::from_secs(60);

/// How an entry does in each language, by entry and language; one that
/// never failed since it last spoke is not in it.
#[derive(Debug, Default)]
pub struct Health(BTreeMap<(String, String), Trouble>);

#[derive(Debug, Default)]
struct Trouble {
    failures: u32,
    paused_until: Option<Instant>,
    /// The text that tries the entry after a pause.
    trying: Option<String>,
}

/// An entry that is paused in a language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paused {
    pub entry: String,
    pub language: String,
    /// How long it still is, rounded up.
    pub seconds: u64,
}

/// What a request learnt of the entry, if it is the one to tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Spoke,
    Failed,
    /// Others tell, or the entry had no chance to show.
    Unknown,
}

/// What a verdict changed, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    None,
    /// The entry is paused from now on.
    Paused,
    /// It was paused and speaks again.
    SpeaksAgain,
}

impl Health {
    /// Whether `entry` may be asked to speak `text` in `language`: not while
    /// it is paused. After the pause it may for one text (which several
    /// displays may ask for) until the [`Verdict`] on that comes in.
    pub fn admit(&mut self, entry: &str, language: &str, text: &str, now: Instant) -> bool {
        let Some(trouble) = self.0.get_mut(&(entry.to_owned(), language.to_owned())) else {
            return true;
        };
        match trouble.paused_until {
            None => true,
            Some(_) if trouble.trying.as_deref() == Some(text) => true,
            Some(until) if now < until => false,
            Some(_) => {
                // Paused on for all others meanwhile.
                trouble.paused_until = Some(now + PAUSE);
                trouble.trying = Some(text.to_owned());
                true
            }
        }
    }

    /// Notes how `entry` did with `text`, also if it was asked in spite of a
    /// pause.
    pub fn note(
        &mut self,
        entry: &str,
        language: &str,
        text: &str,
        verdict: Verdict,
        now: Instant,
    ) -> Change {
        let key = (entry.to_owned(), language.to_owned());
        match verdict {
            Verdict::Spoke => match self.0.remove(&key) {
                Some(trouble) if trouble.paused_until.is_some() => Change::SpeaksAgain,
                _ => Change::None,
            },
            Verdict::Failed => {
                let trouble = self.0.entry(key).or_default();
                trouble.failures = trouble.failures.saturating_add(1);
                trouble.trying = None;
                if trouble.failures < FAILURES {
                    return Change::None;
                }
                match trouble.paused_until.replace(now + PAUSE) {
                    None => Change::Paused,
                    Some(_) => Change::None,
                }
            }
            Verdict::Unknown => {
                // The next text may try.
                if let Some(trouble) = self.0.get_mut(&key)
                    && trouble.trying.as_deref() == Some(text)
                {
                    trouble.trying = None;
                    trouble.paused_until = Some(now);
                }
                Change::None
            }
        }
    }

    /// The entries paused now, by entry and language.
    pub fn paused(&self, now: Instant) -> Vec<Paused> {
        let paused = |((entry, language), trouble): (&(String, String), &Trouble)| {
            let left = trouble.paused_until?.checked_duration_since(now)?;
            (!left.is_zero()).then(|| Paused {
                entry: entry.clone(),
                language: language.clone(),
                seconds: left.as_millis().div_ceil(1000) as u64,
            })
        };
        self.0.iter().filter_map(paused).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn fail(health: &mut Health, language: &str, now: Instant) -> Change {
        health.note("piper", language, "x", Verdict::Failed, now)
    }

    /// Piper paused in German since `now`.
    fn paused(now: Instant) -> Health {
        let mut health = Health::default();
        assert_eq!(fail(&mut health, "de", now), Change::None);
        assert_eq!(fail(&mut health, "de", now), Change::None);
        assert!(health.admit("piper", "de", "x", now));
        assert_eq!(fail(&mut health, "de", now), Change::Paused);
        health
    }

    #[test]
    fn the_third_failure_pauses_an_entry_in_its_language() {
        let now = Instant::now();
        let mut health = paused(now);
        assert!(!health.admit("piper", "de", "x", now + 59 * SECOND));
        assert!(health.admit("piper", "en", "x", now));
        assert!(health.admit("espeak-ng", "de", "x", now));
        let left = |seconds| Paused {
            entry: "piper".to_owned(),
            language: "de".to_owned(),
            seconds,
        };
        assert_eq!(health.paused(now), [left(60)]);
        assert_eq!(health.paused(now + SECOND / 2), [left(60)]);
        assert_eq!(health.paused(now + 59 * SECOND), [left(1)]);
        assert_eq!(health.paused(now + 60 * SECOND), []);
    }

    #[test]
    fn a_success_starts_the_count_again() {
        let now = Instant::now();
        let mut health = Health::default();
        for _ in 0..3 {
            fail(&mut health, "de", now);
            fail(&mut health, "de", now);
            // Another language does not help.
            health.note("piper", "en", "x", Verdict::Spoke, now);
            let change = health.note("piper", "de", "x", Verdict::Spoke, now);
            assert_eq!(change, Change::None);
        }
        assert!(health.admit("piper", "de", "x", now));
    }

    #[test]
    fn after_the_pause_one_text_tries() {
        let now = Instant::now();
        let mut health = paused(now);
        let later = now + 60 * SECOND;
        assert!(health.admit("piper", "de", "one", later));
        assert!(!health.admit("piper", "de", "two", later));
        assert!(health.admit("piper", "de", "one", later), "another display");
        // It fails: the next minute begins, which is not news.
        let change = health.note("piper", "de", "one", Verdict::Failed, later);
        assert_eq!(change, Change::None);
        assert!(!health.admit("piper", "de", "one", later + 59 * SECOND));
        // It speaks: all is well again.
        let later = later + 60 * SECOND;
        assert!(health.admit("piper", "de", "two", later));
        let change = health.note("piper", "de", "two", Verdict::Spoke, later);
        assert_eq!(change, Change::SpeaksAgain);
        assert!(health.admit("piper", "de", "one", later));
        assert_eq!(fail(&mut health, "de", later), Change::None);
    }

    #[test]
    fn a_try_that_shows_nothing_leaves_it_to_the_next() {
        let now = Instant::now();
        let mut health = paused(now);
        let later = now + 60 * SECOND;
        assert!(health.admit("piper", "de", "one", later));
        // One that was not the try changes nothing.
        health.note("piper", "de", "two", Verdict::Unknown, later);
        assert!(!health.admit("piper", "de", "two", later));
        health.note("piper", "de", "one", Verdict::Unknown, later);
        assert!(health.admit("piper", "de", "two", later));
        assert!(!health.admit("piper", "de", "one", later));
    }

    #[test]
    fn an_entry_asked_in_spite_of_its_pause_may_end_it() {
        let now = Instant::now();
        let mut health = paused(now);
        let change = health.note("piper", "de", "last", Verdict::Spoke, now);
        assert_eq!(change, Change::SpeaksAgain);
        assert!(health.admit("piper", "de", "x", now));
    }
}
