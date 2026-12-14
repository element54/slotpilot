//! How Piper is told to pronounce words it reads wrong: a list per language
//! of words and how to write them so that they sound right, e.g. "Chaos" as
//! "Kaos" in German. Administrators keep it in the speech settings; only
//! what is spoken changes, never a text shown.

use std::collections::BTreeMap;

/// `text` with every word (or phrase) of `words` written as it maps to.
///
/// Only whole words count, in upper or lower case. Where several match, the
/// longest wins, and what was put in is not looked at again.
pub fn pronounced(text: &str, words: &BTreeMap<String, String>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let words: Vec<(Vec<char>, &str)> = words
        .iter()
        .map(|(word, spoken)| (word.chars().collect(), spoken.as_str()))
        .collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < chars.len() {
        let found = words
            .iter()
            .filter(|(word, _)| stands_at(&chars, at, word))
            .max_by_key(|(word, _)| word.len());
        if let Some((word, spoken)) = found {
            out.push_str(spoken);
            at += word.len();
        } else {
            out.push(chars[at]);
            at += 1;
        }
    }
    out
}

/// Whether `word` stands in `text` from `at` on, not as a part of a longer
/// word.
fn stands_at(text: &[char], at: usize, word: &[char]) -> bool {
    let end = at + word.len();
    if word.is_empty() || end > text.len() {
        return false;
    }
    let joined = |left: usize| text[left].is_alphanumeric() && text[left + 1].is_alphanumeric();
    text[at..end]
        .iter()
        .zip(word)
        .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
        && !(at > 0 && joined(at - 1))
        && !(end < text.len() && joined(end - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|&(word, spoken)| (word.to_owned(), spoken.to_owned()))
            .collect()
    }

    #[test]
    fn whole_words_are_replaced_in_any_case() {
        let words = words(&[("Chaos", "Kaos")]);
        assert_eq!(pronounced("Chaos!", &words), "Kaos!");
        assert_eq!(pronounced("Chaos: Anna", &words), "Kaos: Anna");
        assert_eq!(pronounced("CHAOS, chaos", &words), "Kaos, Kaos");
        assert_eq!(pronounced("Chaos-Taster", &words), "Kaos-Taster");
        assert_eq!(
            pronounced("Chaostaster Megachaos", &words),
            "Chaostaster Megachaos"
        );
    }

    #[test]
    fn the_longest_match_wins_and_is_not_replaced_again() {
        let words = words(&[
            ("Pole", "Pohl"),
            ("Pole-Position", "Pohl Posischen"),
            ("Pohl", "x"),
            ("Über uns", "y"),
        ]);
        assert_eq!(
            pronounced("Pole-Position: Anna. Auf Pole", &words),
            "Pohl Posischen: Anna. Auf Pohl"
        );
        assert_eq!(pronounced("über uns", &words), "y");
    }

    #[test]
    fn without_a_match_the_text_stays() {
        assert_eq!(pronounced("Start!", &words(&[])), "Start!");
        assert_eq!(pronounced("", &words(&[("a", "b")])), "");
        assert_eq!(pronounced("Start", &words(&[("", "b")])), "Start");
    }
}
