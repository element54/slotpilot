//! Which voice speaks for an entry of the speech table, worked out from the
//! table and the voices at hand alone: for a request (`speech_table.rs`) and
//! for the status, which tells the displays whom they need not ask.

use std::collections::BTreeSet;

use slotpilot_store::{SpeechEntry, SpeechEntryKind};

use crate::speech_engine::{Engine, Voice};

/// The languages a display can have, those of the UI (`languages` in
/// `ui/src/lib/i18n.ts`).
pub const DISPLAY_LANGUAGES: [&str; 2] = ["de", "en"];

/// The one of `voices` that speaks for `entry` in `language`; `None` if none
/// can, or the browser does. A missing voice is not replaced by another: the
/// next entry is there for that.
pub fn entry_voice<'a>(
    entry: &SpeechEntry,
    language: &str,
    voices: &'a [Voice],
) -> Option<&'a Voice> {
    if entry.language.as_deref().is_some_and(|own| own != language) {
        return None;
    }
    let (engine, id) = match &entry.kind {
        SpeechEntryKind::Piper { voice } => (Engine::Piper, voice.as_deref()),
        SpeechEntryKind::EspeakNg => (Engine::EspeakNg, None),
        SpeechEntryKind::Browser => return None,
    };
    voices.iter().find(|voice| {
        voice.engine == engine && voice.speaks(language) && id.is_none_or(|id| id == voice.id)
    })
}

/// The voice that `entry` of the table `entries` adds in `language`:
/// [`entry_voice`], unless an entry before it that is on speaks with the very
/// same one. Whoever comes to `entry` has just seen that voice fail, and
/// would wait for it a second time.
pub fn own_voice<'a>(
    entry: &SpeechEntry,
    entries: &[SpeechEntry],
    language: &str,
    voices: &'a [Voice],
) -> Option<&'a Voice> {
    let voice = entry_voice(entry, language, voices)?;
    let taken = entries
        .iter()
        .take_while(|other| other.id != entry.id)
        .any(|other| other.on && entry_voice(other, language, voices) == Some(voice));
    (!taken).then_some(voice)
}

/// The languages worth looking at for `entries`: those a display can have
/// and those that an entry or a voice is for. An engine that speaks every
/// language has no list of its own.
pub fn known_languages(entries: &[SpeechEntry], voices: &[Voice]) -> BTreeSet<String> {
    let of_entries = entries.iter().filter_map(|entry| entry.language.clone());
    let of_voices = voices.iter().filter_map(|voice| voice.language.clone());
    let of_displays = DISPLAY_LANGUAGES.map(str::to_owned);
    of_displays
        .into_iter()
        .chain(of_entries)
        .chain(of_voices)
        .collect()
}

/// The [`known_languages`] that `entry` of the table `entries` has a voice of
/// its own for ([`own_voice`]), sorted; `None` for the browser, as only the
/// display knows.
pub fn speaks(
    entry: &SpeechEntry,
    entries: &[SpeechEntry],
    voices: &[Voice],
) -> Option<Vec<String>> {
    if entry.kind == SpeechEntryKind::Browser {
        return None;
    }
    let languages = known_languages(entries, voices).into_iter();
    let speaks = |language: &String| own_voice(entry, entries, language, voices).is_some();
    Some(languages.filter(speaks).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, language: Option<&str>, kind: SpeechEntryKind) -> SpeechEntry {
        SpeechEntry {
            id: id.to_owned(),
            on: true,
            language: language.map(str::to_owned),
            kind,
        }
    }

    fn piper(id: &str, language: Option<&str>, voice: Option<&str>) -> SpeechEntry {
        let voice = voice.map(str::to_owned);
        entry(id, language, SpeechEntryKind::Piper { voice })
    }

    fn voice(id: &str, language: Option<&str>) -> Voice {
        Voice {
            id: id.to_owned(),
            language: language.map(str::to_owned),
            engine: match language {
                Some(_) => Engine::Piper,
                None => Engine::EspeakNg,
            },
            model: None,
        }
    }

    /// What each entry of a table speaks.
    fn all(entries: &[SpeechEntry], voices: &[Voice]) -> Vec<Option<Vec<String>>> {
        let speaks = |entry| speaks(entry, entries, voices);
        entries.iter().map(speaks).collect()
    }

    fn list(languages: &[&str]) -> Option<Vec<String>> {
        Some(languages.iter().map(|&code| code.to_owned()).collect())
    }

    #[test]
    fn an_entry_speaks_the_languages_it_has_a_voice_for() {
        let table = [
            piper("b", Some("de"), Some("b")),
            piper("gone", Some("de"), Some("gone")),
            piper("any", None, None),
            entry("ng", None, SpeechEntryKind::EspeakNg),
            entry("ng-it", Some("it"), SpeechEntryKind::EspeakNg),
            entry("browser", None, SpeechEntryKind::Browser),
        ];
        let voices = [
            voice("a", Some("de")),
            voice("b", Some("de")),
            voice("c", Some("fr")),
            voice("ng", None),
        ];
        let spoken = all(&table, &voices);
        assert_eq!(spoken[0], list(&["de"]));
        assert_eq!(spoken[1], list(&[]));
        assert_eq!(spoken[2], list(&["de", "fr"]));
        assert_eq!(spoken[3], list(&["de", "en", "fr", "it"]));
        // eSpeak NG speaks Italian already.
        assert_eq!(spoken[4], list(&[]));
        assert_eq!(spoken[5], None);
        assert_eq!(all(&table, &[])[3], list(&[]));
    }

    #[test]
    fn a_voice_counts_for_the_first_entry_that_is_on_only() {
        // As an installation with one voice chosen is updated.
        let mut table = [
            piper("piper-de", Some("de"), Some("a")),
            piper("piper", None, None),
        ];
        let voices = [
            voice("a", Some("de")),
            voice("b", Some("de")),
            voice("c", Some("en")),
        ];
        assert_eq!(all(&table, &voices), [list(&["de"]), list(&["en"])]);
        // Without the voice chosen the other entry has another one.
        assert_eq!(all(&table, &voices[1..]), [list(&[]), list(&["de", "en"])]);
        table[0].on = false;
        assert_eq!(all(&table, &voices)[1], list(&["de", "en"]));
        table[0] = piper("piper-de", Some("de"), Some("b"));
        assert_eq!(all(&table, &voices), [list(&["de"]), list(&["de", "en"])]);
        table.swap(0, 1);
        table[1] = piper("piper-de", Some("de"), Some("a"));
        assert_eq!(all(&table, &voices), [list(&["de", "en"]), list(&[])]);
    }

    #[test]
    fn the_languages_of_the_displays_are_those_of_the_ui() {
        let source = include_str!("../../../ui/src/lib/i18n.ts");
        let list = DISPLAY_LANGUAGES.map(|code| format!("'{code}'")).join(", ");
        let line = format!("export const languages = [{list}] as const;");
        assert!(source.contains(&line), "not in i18n.ts: {line}");
    }
}
