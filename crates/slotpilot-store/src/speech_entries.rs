//! Who speaks the announcements, as a table: entries in the order they are
//! preferred ([`SpeechEntry`]), of which a display takes the first that can
//! speak its language, and the next one if that fails or takes too long.
//!
//! The former settings said it with one choice ([`SpeechOutput`]) and a
//! voice per language. [`from_former`] gives the table that speaks as they
//! did, [`former_output`] and [`former_voices`] what a table is in their
//! terms.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::settings::SpeechOutput;

/// The most entries the table may have.
pub const MAX_SPEECH_ENTRIES: usize = 32;
/// The longest id of an entry, in characters.
pub const MAX_SPEECH_ENTRY_ID_CHARS: usize = 40;
/// How long an entry may take to speak before the next one does, in whole
/// seconds.
pub const FALLBACK_AFTER_S: std::ops::RangeInclusive<u32> = 1..=15;
/// How long an entry may take unless set otherwise.
pub const DEFAULT_FALLBACK_AFTER_S: u32 = 3;

/// What the former settings called eSpeak NG among the voices.
const FORMER_ESPEAK_VOICE: &str = "espeak-ng";

/// One of those who may speak the announcements; its place in the table is
/// its rank.
///
/// As JSON: `{"id": "piper-de", "on": true, "language": "de", "kind":
/// "piper", "voice": "de_DE-kerstin-medium"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SpeechEntry {
    /// Names the entry in the table, and stays when it is changed or moved:
    /// 1 to 40 lower-case letters, digits and `-`.
    pub id: String,
    /// Whether it speaks at all.
    pub on: bool,
    /// The only language it speaks, by its code; `null` for every language
    /// it can.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub language: Option<String>,
    #[serde(flatten)]
    pub kind: SpeechEntryKind,
}

/// What speaks, with the settings of its kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum SpeechEntryKind {
    /// Piper on the service's computer.
    Piper {
        /// The id of the voice; `null` for the first one installed for the
        /// language, by file name.
        #[cfg_attr(feature = "openapi", schema(required = true))]
        voice: Option<String>,
    },
    /// eSpeak NG on the service's computer.
    EspeakNg,
    /// The display's browser, with its own voices (which may be online
    /// ones).
    Browser,
}

/// Why a table of entries is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeechEntriesProblem {
    /// More than [`MAX_SPEECH_ENTRIES`].
    TooMany,
    /// An id that is empty, longer than [`MAX_SPEECH_ENTRY_ID_CHARS`] or
    /// has other characters than lower-case letters, digits and `-`.
    Id,
    /// An id twice.
    IdTwice,
    /// Not a language code.
    Language,
    /// A certain Piper voice for every language, though it speaks only one.
    VoiceWithoutLanguage,
    /// Two entries of the same kind, language and voice.
    EntryTwice,
    /// A time outside [`FALLBACK_AFTER_S`].
    FallbackAfter,
}

/// Whether `code` looks like the code of a language to speak, e.g. `de`.
pub fn is_speech_language(code: &str) -> bool {
    (2..=3).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_lowercase())
}

fn is_entry_id(id: &str) -> bool {
    (1..=MAX_SPEECH_ENTRY_ID_CHARS).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Checks a table and the seconds after which its next entry speaks. An
/// empty table is fine: nobody speaks. Whether the voices exist is not
/// checked here.
pub fn check_entries(
    entries: &[SpeechEntry],
    fallback_after_s: u32,
) -> Result<(), SpeechEntriesProblem> {
    if entries.len() > MAX_SPEECH_ENTRIES {
        return Err(SpeechEntriesProblem::TooMany);
    }
    let mut ids = BTreeSet::new();
    for (index, entry) in entries.iter().enumerate() {
        if !is_entry_id(&entry.id) {
            return Err(SpeechEntriesProblem::Id);
        }
        if !ids.insert(&entry.id) {
            return Err(SpeechEntriesProblem::IdTwice);
        }
        match (&entry.language, &entry.kind) {
            (Some(language), _) if !is_speech_language(language) => {
                return Err(SpeechEntriesProblem::Language);
            }
            (None, SpeechEntryKind::Piper { voice: Some(_) }) => {
                return Err(SpeechEntriesProblem::VoiceWithoutLanguage);
            }
            _ => {}
        }
        if entries[..index]
            .iter()
            .any(|other| other.kind == entry.kind && other.language == entry.language)
        {
            return Err(SpeechEntriesProblem::EntryTwice);
        }
    }
    if !FALLBACK_AFTER_S.contains(&fallback_after_s) {
        return Err(SpeechEntriesProblem::FallbackAfter);
    }
    Ok(())
}

/// An entry that is on, for every language.
fn for_all(id: &str, kind: SpeechEntryKind) -> SpeechEntry {
    SpeechEntry {
        id: id.to_owned(),
        on: true,
        language: None,
        kind,
    }
}

/// The entries of the service that speak every language they can.
fn service_entries() -> [SpeechEntry; 2] {
    [
        for_all("piper", SpeechEntryKind::Piper { voice: None }),
        for_all("espeak-ng", SpeechEntryKind::EspeakNg),
    ]
}

fn browser_entry() -> SpeechEntry {
    for_all("browser", SpeechEntryKind::Browser)
}

/// The table of a new installation: Piper, eSpeak NG and the browser, each
/// for every language.
pub fn default_entries() -> Vec<SpeechEntry> {
    let mut entries = service_entries().to_vec();
    entries.push(browser_entry());
    entries
}

/// Whether announcements are spoken, and the table that speaks them as the
/// former settings did: `output` said who, `voices` which voice of the
/// service spoke a language (a Piper voice's id or `espeak-ng`).
///
/// The voices chosen come first. Piper for every language follows, as the
/// service took the first voice installed for a language without a choice,
/// or if the voice chosen was missing. Where only the browser spoke, the
/// service's entries are kept below it, off. Something that is no language
/// code was never spoken and is left out. So are the voices of more
/// languages than the table has places for, which the entries for every
/// language still speak.
pub fn from_former(
    output: SpeechOutput,
    voices: &BTreeMap<String, String>,
) -> (bool, Vec<SpeechEntry>) {
    let mut entries: Vec<SpeechEntry> = voices
        .iter()
        .filter(|(language, _)| is_speech_language(language))
        .take(MAX_SPEECH_ENTRIES - default_entries().len())
        .map(|(language, voice)| {
            let (name, kind) = if voice == FORMER_ESPEAK_VOICE {
                ("espeak-ng", SpeechEntryKind::EspeakNg)
            } else {
                let voice = Some(voice.clone());
                ("piper", SpeechEntryKind::Piper { voice })
            };
            SpeechEntry {
                id: format!("{name}-{language}"),
                on: true,
                language: Some(language.clone()),
                kind,
            }
        })
        .chain(service_entries())
        .collect();
    match output {
        SpeechOutput::Auto | SpeechOutput::Off => entries.push(browser_entry()),
        SpeechOutput::Server => {}
        SpeechOutput::Browser => {
            for entry in &mut entries {
                entry.on = false;
            }
            entries.insert(0, browser_entry());
        }
    }
    (output != SpeechOutput::Off, entries)
}

/// The former choice that comes closest to a table, `speak` whether
/// announcements are spoken at all. It gives back what [`from_former`] got.
///
/// The former settings knew the browser only alone or after the service, so
/// a table with the browser first, for every language, is
/// [`SpeechOutput::Browser`] whatever follows.
pub fn former_output(speak: bool, entries: &[SpeechEntry]) -> SpeechOutput {
    let is_browser = |entry: &SpeechEntry| entry.kind == SpeechEntryKind::Browser;
    let mut on = entries.iter().filter(|entry| entry.on);
    let Some(first) = on.next().filter(|_| speak) else {
        return SpeechOutput::Off;
    };
    let rest: Vec<bool> = on.map(is_browser).collect();
    if is_browser(first) {
        if first.language.is_none() || rest.iter().all(|browser| *browser) {
            SpeechOutput::Browser
        } else {
            SpeechOutput::Auto
        }
    } else if rest.contains(&true) {
        SpeechOutput::Auto
    } else {
        SpeechOutput::Server
    }
}

/// The voice of the service for each language with an entry of its own, as
/// the former settings held them: that of the language's first entry,
/// whether on or off. It gives back what [`from_former`] got.
pub fn former_voices(entries: &[SpeechEntry]) -> BTreeMap<String, String> {
    let mut voices = BTreeMap::new();
    for entry in entries {
        let voice = match &entry.kind {
            SpeechEntryKind::Piper { voice: Some(voice) } => voice.as_str(),
            SpeechEntryKind::EspeakNg => FORMER_ESPEAK_VOICE,
            SpeechEntryKind::Piper { voice: None } | SpeechEntryKind::Browser => continue,
        };
        if let Some(language) = &entry.language {
            voices
                .entry(language.clone())
                .or_insert_with(|| voice.to_owned());
        }
    }
    voices
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const OUTPUTS: [SpeechOutput; 4] = [
        SpeechOutput::Auto,
        SpeechOutput::Server,
        SpeechOutput::Browser,
        SpeechOutput::Off,
    ];

    fn piper(voice: Option<&str>) -> SpeechEntryKind {
        SpeechEntryKind::Piper {
            voice: voice.map(str::to_owned),
        }
    }

    fn entry(id: &str, language: Option<&str>, kind: SpeechEntryKind) -> SpeechEntry {
        SpeechEntry {
            id: id.to_owned(),
            on: true,
            language: language.map(str::to_owned),
            kind,
        }
    }

    fn off(entry: SpeechEntry) -> SpeechEntry {
        SpeechEntry { on: false, ..entry }
    }

    fn voices(chosen: &[(&str, &str)]) -> BTreeMap<String, String> {
        chosen
            .iter()
            .map(|(language, voice)| ((*language).to_owned(), (*voice).to_owned()))
            .collect()
    }

    /// German by a Piper voice, English by eSpeak NG.
    fn chosen() -> BTreeMap<String, String> {
        voices(&[("de", "de_DE-kerstin-medium"), ("en", "espeak-ng")])
    }

    /// The entries of the service that [`chosen`] stands for.
    fn chosen_entries() -> Vec<SpeechEntry> {
        vec![
            entry("piper-de", Some("de"), piper(Some("de_DE-kerstin-medium"))),
            entry("espeak-ng-en", Some("en"), SpeechEntryKind::EspeakNg),
            entry("piper", None, piper(None)),
            entry("espeak-ng", None, SpeechEntryKind::EspeakNg),
        ]
    }

    fn browser() -> SpeechEntry {
        entry("browser", None, SpeechEntryKind::Browser)
    }

    #[test]
    fn a_new_installation_prefers_piper_then_espeak_then_the_browser() {
        let entries = default_entries();
        assert_eq!(
            entries,
            [
                entry("piper", None, piper(None)),
                entry("espeak-ng", None, SpeechEntryKind::EspeakNg),
                browser(),
            ]
        );
        assert_eq!(check_entries(&entries, DEFAULT_FALLBACK_AFTER_S), Ok(()));
        assert_eq!(
            from_former(SpeechOutput::default(), &BTreeMap::new()),
            (true, entries),
            "the former defaults are the new ones"
        );
    }

    #[test]
    fn automatic_becomes_the_voices_chosen_then_every_kind() {
        let mut expected = chosen_entries();
        expected.push(browser());
        assert_eq!(
            from_former(SpeechOutput::Auto, &chosen()),
            (true, expected.clone())
        );
        assert_eq!(
            from_former(SpeechOutput::Off, &chosen()),
            (false, expected),
            "off keeps the same table, not spoken"
        );
    }

    #[test]
    fn the_service_alone_has_no_browser() {
        assert_eq!(
            from_former(SpeechOutput::Server, &chosen()),
            (true, chosen_entries())
        );
    }

    #[test]
    fn the_browser_alone_keeps_the_services_entries_off_below_it() {
        let mut expected = vec![browser()];
        expected.extend(chosen_entries().into_iter().map(off));
        assert_eq!(
            from_former(SpeechOutput::Browser, &chosen()),
            (true, expected)
        );
    }

    #[test]
    fn something_that_is_no_language_is_left_out() {
        let odd = voices(&[("", "a"), ("de-DE", "b"), ("DE", "c")]);
        assert_eq!(
            from_former(SpeechOutput::Auto, &odd),
            (true, default_entries())
        );
    }

    #[test]
    fn a_table_of_the_former_settings_is_never_too_long() {
        let many: BTreeMap<_, _> = ('a'..='z')
            .flat_map(|a| ["a", "b"].map(|b| (format!("{a}{b}"), "espeak-ng".to_owned())))
            .collect();
        for output in OUTPUTS {
            let (_, entries) = from_former(output, &many);
            assert_eq!(check_entries(&entries, DEFAULT_FALLBACK_AFTER_S), Ok(()));
            assert!(entries.iter().any(|entry| entry.id == "piper"));
        }
    }

    /// Who speaks: a Piper voice by its id, eSpeak NG or the browser.
    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Speaker {
        Piper(String),
        EspeakNg,
        Browser,
    }

    /// What there is to speak German: the Piper voices by file name (none
    /// without the program), eSpeak NG and the display's browser.
    #[derive(Debug, Clone, Copy)]
    struct Installed {
        piper: &'static [&'static str],
        espeak: bool,
        browser: bool,
    }

    /// Who spoke German under the former settings.
    fn formerly(output: SpeechOutput, voice: Option<&str>, there: Installed) -> Option<Speaker> {
        let mut usable: Vec<&str> = there.piper.to_vec();
        if there.espeak {
            usable.push("espeak-ng");
        }
        let service = usable
            .iter()
            .find(|id| Some(**id) == voice)
            .or(usable.first())
            .map(|id| match *id {
                "espeak-ng" => Speaker::EspeakNg,
                id => Speaker::Piper(id.to_owned()),
            });
        let browser = there.browser.then_some(Speaker::Browser);
        match output {
            SpeechOutput::Auto => service.or(browser),
            SpeechOutput::Server => service,
            SpeechOutput::Browser => browser,
            SpeechOutput::Off => None,
        }
    }

    /// Who speaks German by the table: the first entry that can.
    fn by_table((speak, entries): &(bool, Vec<SpeechEntry>), there: Installed) -> Option<Speaker> {
        entries
            .iter()
            .filter(|entry| *speak && entry.on)
            .filter(|entry| entry.language.as_deref().is_none_or(|l| l == "de"))
            .find_map(|entry| match &entry.kind {
                SpeechEntryKind::Piper { voice } => there
                    .piper
                    .iter()
                    .find(|id| voice.as_deref().is_none_or(|voice| voice == **id))
                    .map(|id| Speaker::Piper((*id).to_owned())),
                SpeechEntryKind::EspeakNg => there.espeak.then_some(Speaker::EspeakNg),
                SpeechEntryKind::Browser => there.browser.then_some(Speaker::Browser),
            })
    }

    #[test]
    fn the_same_speaks_as_under_the_former_settings() {
        let auto = |voice: Option<&str>, there| {
            let voices = voice.map_or_else(BTreeMap::new, |voice| voices(&[("de", voice)]));
            by_table(&from_former(SpeechOutput::Auto, &voices), there)
        };
        let all = Installed {
            piper: &["eva", "kerstin"],
            espeak: true,
            browser: true,
        };
        let without_piper = Installed { piper: &[], ..all };
        let without_espeak = Installed {
            espeak: false,
            ..all
        };
        let eva = Some(Speaker::Piper("eva".to_owned()));
        assert_eq!(auto(None, all), eva, "no voice chosen: the first");
        assert_eq!(auto(Some("gone"), all), eva, "the one chosen is missing");
        assert_eq!(
            auto(Some("kerstin"), all),
            Some(Speaker::Piper("kerstin".to_owned()))
        );
        assert_eq!(auto(Some("espeak-ng"), all), Some(Speaker::EspeakNg));
        assert_eq!(auto(Some("espeak-ng"), without_espeak), eva);
        assert_eq!(auto(Some("eva"), without_piper), Some(Speaker::EspeakNg));

        // And in every other case.
        for output in OUTPUTS {
            for voice in [None, Some("kerstin"), Some("gone"), Some("espeak-ng")] {
                let voices = voice.map_or_else(BTreeMap::new, |voice| voices(&[("de", voice)]));
                let table = from_former(output, &voices);
                for piper in [&[][..], &["eva"], &["eva", "kerstin"]] {
                    for (espeak, browser) in
                        [(false, false), (false, true), (true, false), (true, true)]
                    {
                        let there = Installed {
                            piper,
                            espeak,
                            browser,
                        };
                        assert_eq!(
                            by_table(&table, there),
                            formerly(output, voice, there),
                            "{output:?}, {voice:?}, {there:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_table_of_the_former_settings_is_valid_and_leads_back_to_them() {
        for output in OUTPUTS {
            for voices in [BTreeMap::new(), chosen()] {
                let (speak, entries) = from_former(output, &voices);
                assert_eq!(check_entries(&entries, DEFAULT_FALLBACK_AFTER_S), Ok(()));
                assert_eq!(former_output(speak, &entries), output);
                assert_eq!(former_voices(&entries), voices, "{output:?}");
            }
        }
    }

    #[test]
    fn any_other_table_gets_the_former_output_closest_to_it() {
        let german = |entry: SpeechEntry| SpeechEntry {
            language: Some("de".to_owned()),
            ..entry
        };
        let service = || entry("piper", None, piper(None));
        for (entries, output) in [
            (vec![], SpeechOutput::Off),
            (vec![off(service()), off(browser())], SpeechOutput::Off),
            (vec![service(), off(browser())], SpeechOutput::Server),
            (vec![off(service()), browser()], SpeechOutput::Browser),
            (vec![browser(), service()], SpeechOutput::Browser),
            (vec![german(browser())], SpeechOutput::Browser),
            (vec![german(browser()), service()], SpeechOutput::Auto),
        ] {
            assert_eq!(former_output(true, &entries), output, "{entries:?}");
            assert_eq!(former_output(false, &entries), SpeechOutput::Off);
        }
    }

    #[test]
    fn the_former_voice_of_a_language_is_that_of_its_first_entry() {
        let entries = [
            entry("a", Some("de"), SpeechEntryKind::Browser),
            entry("b", Some("de"), piper(Some("kerstin"))),
            entry("c", Some("de"), SpeechEntryKind::EspeakNg),
            entry("d", Some("en"), piper(None)),
            entry("e", None, SpeechEntryKind::EspeakNg),
        ];
        assert_eq!(former_voices(&entries), voices(&[("de", "kerstin")]));
    }

    #[test]
    fn an_entry_twice_is_refused() {
        let check = |entries: &[SpeechEntry]| check_entries(entries, DEFAULT_FALLBACK_AFTER_S);
        for kind in [
            piper(None),
            piper(Some("kerstin")),
            SpeechEntryKind::EspeakNg,
            SpeechEntryKind::Browser,
        ] {
            let one = entry("one", Some("de"), kind.clone());
            let two = entry("two", Some("de"), kind.clone());
            assert_eq!(
                check(&[one.clone(), off(two)]),
                Err(SpeechEntriesProblem::EntryTwice),
                "also if one is off"
            );
            assert_eq!(check(&[one, entry("two", Some("en"), kind)]), Ok(()));
        }
        assert_eq!(
            check(&[
                entry("one", Some("de"), piper(Some("kerstin"))),
                entry("two", Some("de"), piper(Some("eva"))),
                entry("three", Some("de"), piper(None)),
                entry("four", None, piper(None)),
            ]),
            Ok(()),
            "another voice or language is another entry"
        );
        assert_eq!(
            check(&[
                entry("one", None, SpeechEntryKind::EspeakNg),
                entry("one", None, SpeechEntryKind::Browser),
            ]),
            Err(SpeechEntriesProblem::IdTwice)
        );
    }

    #[test]
    fn a_malformed_entry_is_refused() {
        let check = |entry| check_entries(&[entry], DEFAULT_FALLBACK_AFTER_S);
        let longest = "a".repeat(MAX_SPEECH_ENTRY_ID_CHARS);
        for id in ["piper-2", "7", &longest] {
            assert_eq!(check(entry(id, None, piper(None))), Ok(()), "{id}");
        }
        for id in ["", "Piper", "piper_2", "pipér", &format!("{longest}a")] {
            assert_eq!(
                check(entry(id, None, piper(None))),
                Err(SpeechEntriesProblem::Id),
                "{id}"
            );
        }
        for language in ["", "d", "DE", "de-DE", "deutsch"] {
            assert_eq!(
                check(entry("a", Some(language), SpeechEntryKind::Browser)),
                Err(SpeechEntriesProblem::Language),
                "{language}"
            );
        }
        assert_eq!(
            check(entry("a", None, piper(Some("kerstin")))),
            Err(SpeechEntriesProblem::VoiceWithoutLanguage)
        );
    }

    #[test]
    fn a_table_may_be_empty_but_not_endless() {
        let entries: Vec<SpeechEntry> = (0..=MAX_SPEECH_ENTRIES)
            .map(|n| {
                let voice = format!("voice-{n}");
                entry(&format!("piper-{n}"), Some("de"), piper(Some(&voice)))
            })
            .collect();
        let check = |entries: &[SpeechEntry]| check_entries(entries, DEFAULT_FALLBACK_AFTER_S);
        assert_eq!(check(&[]), Ok(()));
        assert_eq!(check(&entries[1..]), Ok(()));
        assert_eq!(check(&entries), Err(SpeechEntriesProblem::TooMany));
    }

    #[test]
    fn the_next_entry_speaks_after_1_to_15_seconds() {
        for seconds in [1, DEFAULT_FALLBACK_AFTER_S, 15] {
            assert_eq!(check_entries(&[], seconds), Ok(()));
        }
        for seconds in [0, 16] {
            assert_eq!(
                check_entries(&[], seconds),
                Err(SpeechEntriesProblem::FallbackAfter)
            );
        }
    }

    #[test]
    fn entries_are_kept_as_json() {
        for (entry, json) in [
            (
                entry("piper-de", Some("de"), piper(Some("de_DE-kerstin-medium"))),
                json!({"id": "piper-de", "on": true, "language": "de",
                       "kind": "piper", "voice": "de_DE-kerstin-medium"}),
            ),
            (
                entry("piper", None, piper(None)),
                json!({"id": "piper", "on": true, "language": null,
                       "kind": "piper", "voice": null}),
            ),
            (
                off(entry("espeak-ng", None, SpeechEntryKind::EspeakNg)),
                json!({"id": "espeak-ng", "on": false, "language": null,
                       "kind": "espeak-ng"}),
            ),
            (
                browser(),
                json!({"id": "browser", "on": true, "language": null,
                       "kind": "browser"}),
            ),
        ] {
            assert_eq!(serde_json::to_value(&entry).unwrap(), json);
            assert_eq!(serde_json::from_value::<SpeechEntry>(json).unwrap(), entry);
        }
        let unknown = json!({"id": "a", "on": true, "language": null, "kind": "parrot"});
        assert!(serde_json::from_value::<SpeechEntry>(unknown).is_err());
    }
}
