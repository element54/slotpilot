//! Which entries of the speech table keep failing, for every display at
//! once, so the displays need not wait for them each time.
//!
//! Anyone on the network may ask for speech, also for texts no engine speaks
//! in time. So how requests go only makes an entry suspect: after three
//! failures in a row in a language. The service then finds out by itself
//! with a probe, a short fixed text (`Speech::probe`). If that fails too, the
//! entry is paused there for a minute, after which the next probe decides.
//! After a probe that went well the entry has a minute before the next one,
//! so requests cannot keep the service probing.
//!
//! Displays may break off every request before the entry's time is up, e.g.
//! when laps are shorter than that, and an engine that hangs would never
//! fail. So the time it worked for texts broken off adds up until it speaks,
//! and each time that makes up the entry's limit is a failure too.
//!
//! Only kept in memory, and forgotten when the settings or the voices
//! change (`speech_table.rs`).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde::Serialize;
use utoipa::ToSchema;

use crate::speech::Probed;

/// After how many failures in a row an entry is probed.
const FAILURES: u32 = 3;
/// How long it is paused after a probe that failed, and how long it is not
/// probed again after one that went well.
pub const PAUSE: Duration = Duration::from_secs(60);

/// How the entries do in each language, by entry and language.
#[derive(Debug)]
pub struct Health {
    pause: Duration,
    troubles: BTreeMap<(String, String), Trouble>,
}

#[derive(Debug, Default)]
struct Trouble {
    /// In a row, by requests.
    failures: u32,
    /// How long it worked for texts broken off, since the last failure that
    /// made up.
    broken_off: Duration,
    /// Its last probe failed.
    paused: bool,
    /// No probe before this.
    rests_until: Option<Instant>,
}

/// An entry that is paused in a language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PausedSpeechEntry)]
pub struct Paused {
    /// The entry's id.
    pub entry: String,
    pub language: String,
    /// How long until the service tries it again, rounded up; 0 while it
    /// does.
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

/// What a probe changed, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    None,
    /// The entry is paused from now on.
    Paused,
    /// It was paused and speaks again.
    SpeaksAgain,
}

/// A probe to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub entry: String,
    pub language: String,
    /// When; `None`: now.
    pub at: Option<Instant>,
}

impl Health {
    /// `pause` is [`PAUSE`], shorter in tests.
    pub fn new(pause: Duration) -> Self {
        Health {
            pause,
            troubles: BTreeMap::new(),
        }
    }

    /// Whether `entry` is not to be asked in `language`: from the probe that
    /// failed to the one that goes well.
    pub fn is_paused(&self, entry: &str, language: &str) -> bool {
        let key = (entry.to_owned(), language.to_owned());
        self.troubles.get(&key).is_some_and(|t| t.paused)
    }

    /// Notes how a request to `entry` went. While the entry is paused that
    /// changes nothing, also if it was asked in spite of it.
    pub fn note(&mut self, entry: &str, language: &str, verdict: Verdict) {
        let key = (entry.to_owned(), language.to_owned());
        if self.is_paused(entry, language) {
            return;
        }
        match verdict {
            Verdict::Spoke => {
                if let Some(trouble) = self.troubles.get_mut(&key) {
                    trouble.failures = 0;
                    trouble.broken_off = Duration::ZERO;
                }
            }
            Verdict::Failed => self.troubles.entry(key).or_default().fail(),
            Verdict::BrokenOff { worked, limit } => {
                let trouble = self.troubles.entry(key).or_default();
                trouble.broken_off += worked;
                if trouble.broken_off >= limit {
                    trouble.broken_off = Duration::ZERO;
                    trouble.fail();
                }
            }
            Verdict::Unknown => {}
        }
    }

    /// The probe to make next, if any.
    pub fn next_probe(&self) -> Option<Due> {
        self.troubles
            .iter()
            .filter(|(_, trouble)| trouble.paused || trouble.failures >= FAILURES)
            .min_by_key(|(_, trouble)| trouble.rests_until)
            .map(|((entry, language), trouble)| Due {
                entry: entry.clone(),
                language: language.clone(),
                at: trouble.rests_until,
            })
    }

    /// Notes what a probe of `entry` found out.
    pub fn probed(&mut self, entry: &str, language: &str, found: &Probed, now: Instant) -> Change {
        let key = (entry.to_owned(), language.to_owned());
        let trouble = self.troubles.entry(key).or_default();
        let was_paused = trouble.paused;
        *trouble = Trouble {
            paused: match found {
                Probed::Speaks => false,
                Probed::Fails(_) => true,
                Probed::Unknown => was_paused,
            },
            rests_until: Some(now + self.pause),
            ..Trouble::default()
        };
        match (was_paused, trouble.paused) {
            (false, true) => Change::Paused,
            (true, false) => Change::SpeaksAgain,
            _ => Change::None,
        }
    }

    /// The entries paused now, by entry and language.
    pub fn paused(&self, now: Instant) -> Vec<Paused> {
        let paused = self.troubles.iter().filter(|(_, trouble)| trouble.paused);
        paused
            .map(|((entry, language), trouble)| {
                let left = trouble
                    .rests_until
                    .map_or(Duration::ZERO, |until| until.saturating_duration_since(now));
                Paused {
                    entry: entry.clone(),
                    language: language.clone(),
                    seconds: left.as_millis().div_ceil(1000) as u64,
                }
            })
            .collect()
    }
}

impl Trouble {
    fn fail(&mut self) {
        self.failures = self.failures.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn health() -> Health {
        Health::new(PAUSE)
    }

    fn fail(health: &mut Health, language: &str, times: usize) {
        for _ in 0..times {
            health.note("piper", language, Verdict::Failed);
        }
    }

    /// The probe to make next: its language and when.
    fn due(health: &Health) -> Option<(String, Option<Instant>)> {
        let due = health.next_probe()?;
        assert_eq!(due.entry, "piper");
        Some((due.language, due.at))
    }

    fn probe(health: &mut Health, speaks: bool, now: Instant) -> Change {
        let found = if speaks {
            Probed::Speaks
        } else {
            Probed::Fails("too slow".to_owned())
        };
        health.probed("piper", "de", &found, now)
    }

    /// Piper paused in German since `now`.
    fn paused(now: Instant) -> Health {
        let mut health = health();
        fail(&mut health, "de", 3);
        assert_eq!(probe(&mut health, false, now), Change::Paused);
        health
    }

    #[test]
    fn the_third_failure_in_a_row_calls_for_a_probe_but_pauses_nothing() {
        let mut health = health();
        fail(&mut health, "de", 2);
        fail(&mut health, "en", 2);
        assert_eq!(due(&health), None);
        fail(&mut health, "de", 1);
        assert_eq!(due(&health), Some(("de".to_owned(), None)));
        fail(&mut health, "de", 100);
        assert!(!health.is_paused("piper", "de"));
        assert_eq!(health.paused(Instant::now()), []);
    }

    #[test]
    fn a_probe_that_fails_pauses_the_entry_in_its_language() {
        let now = Instant::now();
        let health = paused(now);
        assert!(health.is_paused("piper", "de"));
        assert!(!health.is_paused("piper", "en"));
        assert!(!health.is_paused("espeak-ng", "de"));
        let left = |seconds| Paused {
            entry: "piper".to_owned(),
            language: "de".to_owned(),
            seconds,
        };
        assert_eq!(health.paused(now), [left(60)]);
        assert_eq!(health.paused(now + SECOND / 2), [left(60)]);
        assert_eq!(health.paused(now + 59 * SECOND), [left(1)]);
        // It is paused until the next probe went well.
        assert_eq!(health.paused(now + 61 * SECOND), [left(0)]);
        assert!(health.is_paused("piper", "de"));
    }

    #[test]
    fn after_the_pause_a_probe_decides() {
        let now = Instant::now();
        let mut health = paused(now);
        assert_eq!(due(&health), Some(("de".to_owned(), Some(now + PAUSE))));
        // It fails again, which is not news.
        let later = now + PAUSE;
        assert_eq!(probe(&mut health, false, later), Change::None);
        assert_eq!(due(&health), Some(("de".to_owned(), Some(later + PAUSE))));
        // One that could not be made changes nothing.
        let unknown = health.probed("piper", "de", &Probed::Unknown, later);
        assert_eq!(unknown, Change::None);
        assert!(health.is_paused("piper", "de"));
        assert_eq!(probe(&mut health, true, later), Change::SpeaksAgain);
        assert!(!health.is_paused("piper", "de"));
        assert_eq!(due(&health), None);
    }

    #[test]
    fn requests_neither_end_a_pause_nor_make_it_longer() {
        let now = Instant::now();
        let mut health = paused(now);
        let before = due(&health);
        health.note("piper", "de", Verdict::Spoke);
        fail(&mut health, "de", 10);
        assert_eq!(due(&health), before);
        assert_eq!(probe(&mut health, true, now + PAUSE), Change::SpeaksAgain);
        assert_eq!(due(&health), None, "none of them is remembered");
    }

    #[test]
    fn requests_cannot_keep_the_service_probing() {
        let now = Instant::now();
        let mut health = health();
        fail(&mut health, "de", 3);
        assert_eq!(probe(&mut health, true, now), Change::None);
        assert_eq!(due(&health), None);
        fail(&mut health, "de", 100);
        assert_eq!(due(&health), Some(("de".to_owned(), Some(now + PAUSE))));
        // Another language does not wait for that.
        fail(&mut health, "en", 3);
        assert_eq!(due(&health), Some(("en".to_owned(), None)));
    }

    #[test]
    fn a_success_starts_the_count_again() {
        let mut health = health();
        for _ in 0..3 {
            fail(&mut health, "de", 2);
            // Another language does not help.
            health.note("piper", "en", Verdict::Spoke);
            health.note("piper", "de", Verdict::Spoke);
        }
        assert_eq!(due(&health), None);
        fail(&mut health, "de", 2);
        health.note("piper", "de", Verdict::Unknown);
        fail(&mut health, "de", 1);
        assert!(due(&health).is_some());
        // Nor is it probed any more once it spoke meanwhile.
        health.note("piper", "de", Verdict::Spoke);
        assert_eq!(due(&health), None);
    }

    fn break_off(health: &mut Health, worked: Duration) {
        let limit = 3 * SECOND;
        let verdict = Verdict::BrokenOff { worked, limit };
        health.note("piper", "de", verdict);
    }

    #[test]
    fn work_broken_off_adds_up_to_failures() {
        let mut health = health();
        // Two seconds each: every second text makes up the limit.
        for _ in 0..5 {
            break_off(&mut health, 2 * SECOND);
            assert_eq!(due(&health), None);
        }
        break_off(&mut health, 2 * SECOND);
        assert!(due(&health).is_some());
    }

    #[test]
    fn an_entry_that_speaks_is_never_probed_for_texts_broken_off() {
        let mut health = health();
        for _ in 0..20 {
            for _ in 0..5 {
                break_off(&mut health, 2 * SECOND);
            }
            assert_eq!(due(&health), None);
            health.note("piper", "de", Verdict::Spoke);
        }
        // Nor when the engine had not even begun.
        for _ in 0..100 {
            break_off(&mut health, Duration::ZERO);
        }
        assert_eq!(due(&health), None);
    }
}
