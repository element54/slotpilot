//! The announcements that came too late: nobody heard them, but the same
//! text may well be said again, so it is made in the background for the next
//! time (`speech_prepare.rs`), in the voice that was too late. Texts said
//! once, e.g. lap times, are not worth it.
//!
//! Each text is tried once. When that fails, the voice rests in that
//! language for a while, so an engine that is broken or hangs is not kept
//! busy with one text after the other.
//!
//! Only kept in memory, and forgotten when the settings or the voices
//! change (`speech_table.rs`).

use std::collections::VecDeque;
use std::time::Instant;

use crate::speech_engine::Voice;
use crate::speech_health::PAUSE;

/// The most texts that wait to be made; the oldest go first.
const MAX_LATE: usize = 50;

/// A text that came too late.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LateText {
    pub voice: Voice,
    pub language: String,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Late {
    /// The one waiting longest first.
    waiting: VecDeque<LateText>,
    /// The voices that failed lately, each in a language and until when.
    resting: Vec<(Voice, String, Instant)>,
}

impl Late {
    /// Has `text` made later, unless it waits already.
    pub fn add(&mut self, text: LateText) {
        if self.waiting.contains(&text) {
            return;
        }
        if self.waiting.len() == MAX_LATE {
            self.waiting.pop_front();
        }
        self.waiting.push_back(text);
    }

    /// The text to make now; it waits on until it is [`done`](Self::done).
    pub fn next(&self, now: Instant) -> Option<&LateText> {
        self.waiting.iter().find(|late| {
            !self.resting.iter().any(|(voice, language, until)| {
                now < *until && *voice == late.voice && *language == late.language
            })
        })
    }

    /// Takes `text` off, made or not.
    pub fn done(&mut self, text: &LateText, made: bool, now: Instant) {
        let Some(index) = self.waiting.iter().position(|late| late == text) else {
            return;
        };
        self.waiting.remove(index);
        self.resting.retain(|(_, _, until)| now < *until);
        if !made {
            self.resting
                .push((text.voice.clone(), text.language.clone(), now + PAUSE));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech_engine::Engine;

    fn late(voice: &str, language: &str, text: &str) -> LateText {
        LateText {
            voice: Voice {
                id: voice.to_owned(),
                language: None,
                engine: Engine::Piper,
                model: None,
            },
            language: language.to_owned(),
            text: text.to_owned(),
        }
    }

    /// The texts in the order they are made, if all goes well.
    fn all(mut texts: Late) -> Vec<String> {
        let now = Instant::now();
        let mut made = Vec::new();
        while let Some(next) = texts.next(now).cloned() {
            texts.done(&next, true, now);
            made.push(next.text);
        }
        made
    }

    #[test]
    fn a_text_waits_once() {
        let mut texts = Late::default();
        for text in ["one", "two", "one"] {
            texts.add(late("v", "de", text));
        }
        assert_eq!(all(texts), ["one", "two"]);
    }

    #[test]
    fn the_oldest_make_room() {
        let mut texts = Late::default();
        for n in 0..=MAX_LATE {
            texts.add(late("v", "de", &n.to_string()));
        }
        let made = all(texts);
        assert_eq!(made.len(), 50);
        assert_eq!(made[0], "1");
        assert_eq!(made[49], "50");
    }

    #[test]
    fn a_voice_that_failed_rests_in_that_language() {
        let mut texts = Late::default();
        let failed = late("v", "de", "one");
        for text in [
            failed.clone(),
            late("v", "de", "two"),
            late("v", "en", "three"),
            late("w", "de", "four"),
        ] {
            texts.add(text);
        }
        let now = Instant::now();
        texts.done(&failed, false, now);
        for text in ["three", "four"] {
            let next = texts.next(now).unwrap().clone();
            assert_eq!(next.text, text);
            texts.done(&next, true, now);
        }
        assert_eq!(texts.next(now), None);
        // The failed text is not tried again, the others are.
        let next = texts.next(now + PAUSE).unwrap().clone();
        assert_eq!(next.text, "two");
        texts.done(&next, true, now + PAUSE);
        assert_eq!(texts.next(now + PAUSE), None);
    }
}
