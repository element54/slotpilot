//! Which entries of the speech table keep failing, for every display at
//! once: an entry that failed three times in a row in a language is paused
//! there for a minute, so the displays need not wait for it each time.
//! After that one text tries it; if that fails too, the next minute begins.
//!
//! Displays may break off every request before the entry's time is up, e.g.
//! when laps are shorter than that, and an engine that hangs would never
//! fail. So the time it worked for texts broken off adds up until it speaks,
//! and each time that makes up the entry's limit is a failure too. A try
//! broken off passes to the next text, so all tries after a pause together
//! have the limit once.
//!
//! Only kept in memory, and forgotten when the settings or the voices
//! change (`speech_table.rs`).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde::Serialize;
use utoipa::ToSchema;

/// After how many failures in a row an entry is paused.
const FAILURES: u32 = 3;
/// How long it is paused.
pub const PAUSE: Duration = Duration::from_secs(60);

/// How an entry does in each language, by entry and language; one that
/// never failed nor was broken off since it last spoke is not in it.
#[derive(Debug, Default)]
pub struct Health(BTreeMap<(String, String), Trouble>);

#[derive(Debug, Default)]
struct Trouble {
    failures: u32,
    /// How long it worked for texts broken off, since the last failure that
    /// made up or the pause began.
    broken_off: Duration,
    paused_until: Option<Instant>,
    /// The text that tries the entry after a pause.
    trying: Option<String>,
}

/// An entry that is paused in a language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PausedSpeechEntry)]
pub struct Paused {
    /// The entry's id.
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
    /// Broken off after the entry `worked` so long of the `limit` it has.
    BrokenOff {
        worked: Duration,
        limit: Duration,
    },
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
        let verdict = match verdict {
            Verdict::BrokenOff { worked, limit } if !worked.is_zero() => {
                let trouble = self.0.entry(key.clone()).or_default();
                trouble.broken_off += worked;
                if trouble.broken_off >= limit {
                    trouble.broken_off = Duration::ZERO;
                    Verdict::Failed
                } else {
                    Verdict::Unknown
                }
            }
            verdict => verdict,
        };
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
                // The tries after the pause have the whole limit.
                trouble.broken_off = Duration::ZERO;
                match trouble.paused_until.replace(now + PAUSE) {
                    None => Change::Paused,
                    Some(_) => Change::None,
                }
            }
            Verdict::BrokenOff { .. } | Verdict::Unknown => {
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

    const LIMIT: Duration = Duration::from_secs(3);

    fn break_off(health: &mut Health, text: &str, worked: Duration, now: Instant) -> Change {
        let limit = LIMIT;
        let verdict = Verdict::BrokenOff { worked, limit };
        health.note("piper", "de", text, verdict, now)
    }

    #[test]
    fn work_broken_off_adds_up_to_failures() {
        let now = Instant::now();
        let mut health = Health::default();
        // Two seconds each: every second text makes up the limit.
        for _ in 0..5 {
            let change = break_off(&mut health, "x", 2 * SECOND, now);
            assert_eq!(change, Change::None);
            assert!(health.admit("piper", "de", "x", now));
        }
        let change = break_off(&mut health, "x", 2 * SECOND, now);
        assert_eq!(change, Change::Paused);
        assert!(!health.admit("piper", "de", "x", now));
        assert!(health.admit("piper", "en", "x", now));
    }

    #[test]
    fn an_entry_that_speaks_is_never_paused_for_texts_broken_off() {
        let now = Instant::now();
        let mut health = Health::default();
        for _ in 0..20 {
            for _ in 0..5 {
                let change = break_off(&mut health, "x", 2 * SECOND, now);
                assert_eq!(change, Change::None);
            }
            health.note("piper", "de", "x", Verdict::Spoke, now);
        }
        // Nor when the engine had not even begun.
        for _ in 0..100 {
            break_off(&mut health, "x", Duration::ZERO, now);
        }
        assert!(health.0.is_empty());
    }

    #[test]
    fn tries_broken_off_have_the_limit_together() {
        let now = Instant::now();
        let mut health = Health::default();
        // What was broken off before the pause does not count after it.
        break_off(&mut health, "x", 2 * SECOND, now);
        for _ in 0..3 {
            fail(&mut health, "de", now);
        }
        let later = now + PAUSE;
        assert!(health.admit("piper", "de", "one", later));
        assert!(!health.admit("piper", "de", "two", later));
        break_off(&mut health, "one", 2 * SECOND, later);
        assert!(health.admit("piper", "de", "two", later), "the next tries");
        assert!(!health.admit("piper", "de", "three", later));
        // Together they had the limit: the next minute begins.
        break_off(&mut health, "two", 2 * SECOND, later);
        assert!(!health.admit("piper", "de", "three", later + 59 * SECOND));
        let later = later + PAUSE;
        assert!(health.admit("piper", "de", "three", later));
        let change = health.note("piper", "de", "three", Verdict::Spoke, later);
        assert_eq!(change, Change::SpeaksAgain);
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
