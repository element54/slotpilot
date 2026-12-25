//! Finding the names of people in a text, whatever their number, in one
//! pass over its words.
//!
//! A name is compared word by word: a word is a run of letters and digits,
//! and up to three other characters may stand between two words of a name,
//! so `Anna Muster` is also found as `anna-muster`, `anna_muster` or
//! `Anna.Muster`. The longest name wins. How a name must be written to
//! count depends on how easily it is mistaken for something else, see
//! [`Spelling`].

use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// Words the service itself writes into its logs (and what it calls the
/// devices, `legacy` in the logs of versions up to 0.2.0): a name like one
/// of these says nothing where it stands among them, and replacing it there
/// would spoil the log.
const LOG_WORDS: &str = "\
    a about accepted address admin after again all already an and announcement api app arduino are \
    arm as asked assign at auto back backup be before bepfe best big bit ble block bluetooth board boot \
    box bridge bridged browser but button by bye byte cable cannot car carrera caps cfg change changed chaos \
    check class classic clock close closed cockpit cockpitxp code color com command computer config connect \
    connected connecting connection connector console control controller core correct count cpu create created cu data \
    database db debug default delete deleted detail device diagnostics directory discard display \
    dns done down driver drivers due end ended ends entrants entry err error esp esp32 ethernet evaluated evening \
    event events exit failed false fan file files final finish finished firmware flag folder for \
    found from fuel gone got gpio green group guest has heat hello home host http https id idle impulselektronik in \
    info input inputs install is it json key kind lan lane lanes lap laps layout led legacy length \
    level light lights line linux list listening live local lock log logged login logs lost low \
    main manual measure memory message mini mode name needs net network new next no node none not \
    nothing now ok old on once open opened osc osrp out output outputs page panic pass password path \
    pause paused penalty photo pi pico pin ping pins pit place plugin podium point port position \
    power practice press preset preview print profile profiles protocol pull qualifying race radio \
    rain raspberry raspberrypi ready recover red refuel refused relay relays remove removed \
    replay request restart result results resume role round rows run running rust save saved script \
    section sensor serial series server service session set setting settings setup show \
    signup sim simulator slot slotpilot socket some spare speech speed standard standings start started \
    status stop stopped store sync system table target task tcp team teams test text the theme \
    thread time timer to token tower trace track tray trial true type uid unknown up update usb \
    user users value version view voice wait warn warning was weather websocket wifi windows \
    wired wiring with wled worker wrong ws xp yellow zip";

/// How a name must be written to be replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spelling {
    /// In any case.
    Any,
    /// As it is saved, in any other way with a capital letter, or joined to
    /// another word with a hyphen as in the id of a profile (`max-bahn`): a
    /// name of up to three letters, such as `Max`, is often a word too
    /// (`max`).
    NotLower,
    /// Only in quotes, as a text of its own, or where a user is named: one
    /// character, digits, or a word of the logs (`Start`, `ERR`).
    OnItsOwn,
}

struct Name {
    /// The words after the first, in lower case.
    rest: Vec<String>,
    /// The name as it is saved.
    saved: String,
    spelling: Spelling,
    placeholder: String,
}

/// The names to replace, each with its placeholder.
pub struct Names {
    /// By the first word in lower case, the names of most words first.
    by_word: HashMap<String, Vec<Name>>,
    /// Names without a single letter or digit.
    signs: Vec<(String, String)>,
    log_words: HashSet<&'static str>,
}

impl Names {
    /// The names of whom each placeholder stands for. A name given twice
    /// keeps its first placeholder.
    pub fn new<'a>(all: impl IntoIterator<Item = (&'a str, &'a [String])>) -> Names {
        let mut names = Names {
            by_word: HashMap::new(),
            signs: Vec::new(),
            log_words: LOG_WORDS.split_whitespace().collect(),
        };
        let all: Vec<_> = all.into_iter().collect();
        for (placeholder, given) in &all {
            for name in *given {
                names.add(name, placeholder);
            }
        }
        // The single words of longer names count too, once every name that
        // is really one has its placeholder.
        for (placeholder, given) in &all {
            for word in given.iter().flat_map(|name| words(name)) {
                let is_long = word.chars().count() > 3;
                if is_long && names.spelling(&[word.to_lowercase()]) == Spelling::Any {
                    names.add(word, placeholder);
                }
            }
        }
        names.sort();
        names
    }

    /// Adds the names of things, each with its placeholder. Unlike those of
    /// people, their single words do not count.
    pub fn extend(&mut self, things: &[(String, String)]) {
        for (name, placeholder) in things {
            self.add(name, placeholder);
        }
        self.sort();
    }

    fn sort(&mut self) {
        for same_word in self.by_word.values_mut() {
            same_word.sort_by_key(|name| std::cmp::Reverse(name.rest.len()));
        }
    }

    /// The placeholder of `name` if all of it is a name known.
    pub fn whole(&self, name: &str) -> Option<&str> {
        let found = self.find(name, 0..name.len(), true);
        let (range, placeholder) = found.first()?;
        (*range == (0..name.len())).then_some(*placeholder)
    }

    fn spelling(&self, words: &[String]) -> Spelling {
        let plain = |word: &String| {
            word.chars().count() == 1
                || word.chars().all(char::is_numeric)
                || self.log_words.contains(word.as_str())
        };
        if words.iter().all(plain) {
            Spelling::OnItsOwn
        } else if words.len() == 1 && words[0].chars().count() <= 3 {
            Spelling::NotLower
        } else {
            Spelling::Any
        }
    }

    fn add(&mut self, name: &str, placeholder: &str) {
        let name = name.trim();
        let lower: Vec<String> = words(name).map(str::to_lowercase).collect();
        if lower.is_empty() {
            if !name.is_empty() {
                self.signs.push((name.to_owned(), placeholder.to_owned()));
            }
            return;
        }
        // As the ids of profiles spell a name.
        let spelled_out: Vec<String> = lower.iter().map(|word| spelled_out(word)).collect();
        let mut variants = vec![lower.clone(), spelled_out.clone()];
        for words in [lower, spelled_out] {
            let joined = words.concat();
            if words.len() > 1 && joined.chars().count() > 4 {
                variants.push(vec![joined]);
            }
        }
        for mut words in variants {
            let spelling = self.spelling(&words);
            let first = words.remove(0);
            let same_word = self.by_word.entry(first).or_default();
            if same_word.iter().all(|other| other.rest != words) {
                same_word.push(Name {
                    rest: words,
                    saved: name.to_owned(),
                    spelling,
                    placeholder: placeholder.to_owned(),
                });
            }
        }
    }

    /// The names in `within` of `text`, in order, with their placeholders.
    /// `alone` says that all of `text` is a text of its own, such as the
    /// name of a profile.
    pub fn find(&self, text: &str, within: Range<usize>, alone: bool) -> Vec<(Range<usize>, &str)> {
        let mut found: Vec<(Range<usize>, &str)> = Vec::new();
        let mut lower = String::new();
        let mut at = within.start;
        while let Some(word) = next_word(text, at..within.end) {
            at = word.end;
            lower.clear();
            lower.extend(text[word.clone()].chars().flat_map(char::to_lowercase));
            let stem = lower.strip_suffix('s').unwrap_or(&lower);
            let hit = self
                .match_at(text, &word, &lower, within.end, alone)
                .or_else(|| self.genitive(text, &word, stem));
            if let Some((range, placeholder)) = hit {
                at = at.max(range.end);
                found.push((range, placeholder));
            }
        }
        for (sign, placeholder) in &self.signs {
            for (start, _) in text[within.clone()].match_indices(sign.as_str()) {
                let start = within.start + start;
                let range = start..start + sign.len();
                let counts = !sign.is_ascii() || on_its_own(text, &range, alone);
                if counts && found.iter().all(|(other, _)| !overlap(other, &range)) {
                    found.push((range, placeholder));
                }
            }
        }
        found.sort_by_key(|(range, _)| range.start);
        found
    }

    fn match_at(
        &self,
        text: &str,
        first: &Range<usize>,
        lower: &str,
        end: usize,
        alone: bool,
    ) -> Option<(Range<usize>, &str)> {
        self.by_word.get(lower)?.iter().find_map(|name| {
            let mut range = first.clone();
            for expected in &name.rest {
                let word = next_word(text, range.end..end)?;
                let between = &text[range.end..word.start];
                if between.chars().count() > 3 || between.contains('\n') {
                    return None;
                }
                let word_text = text[word.clone()].to_lowercase();
                let genitive = word_text.strip_suffix('s') == Some(expected.as_str());
                if word_text != *expected && !genitive {
                    return None;
                }
                range.end = word.end - usize::from(genitive && word_text != *expected);
            }
            let written = &text[range.clone()];
            let counts = match name.spelling {
                Spelling::Any => true,
                Spelling::NotLower => written == name.saved || is_marked(text, &range),
                Spelling::OnItsOwn => on_its_own(text, &range, alone),
            };
            counts.then_some((range, name.placeholder.as_str()))
        })
    }

    /// `Annas` for `Anna`, unless that is a word of the logs.
    fn genitive(
        &self,
        text: &str,
        word: &Range<usize>,
        stem: &str,
    ) -> Option<(Range<usize>, &str)> {
        let written = &text[word.clone()];
        let is_word = self.log_words.contains(written.to_lowercase().as_str());
        if !written.ends_with(['s', 'S']) || (is_word && !is_marked(text, word)) {
            return None;
        }
        let name = self
            .by_word
            .get(stem)?
            .iter()
            .find(|name| name.rest.is_empty())?;
        let counts = match name.spelling {
            Spelling::Any => true,
            Spelling::NotLower => is_marked(text, word),
            Spelling::OnItsOwn => false,
        };
        if !counts {
            return None;
        }
        Some((word.start..word.end - 1, name.placeholder.as_str()))
    }
}

pub fn overlap(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

/// Whether the word at `range` has a capital letter or is joined to another
/// one with a hyphen.
fn is_marked(text: &str, range: &Range<usize>) -> bool {
    let joined = text[..range.start].ends_with('-') || text[range.end..].starts_with('-');
    joined || text[range.clone()].chars().any(char::is_uppercase)
}

/// Whether `range` is a text of its own: in quotes, all of `text` if
/// `alone`, or where the log names a user or a guest.
fn on_its_own(text: &str, range: &Range<usize>, alone: bool) -> bool {
    let (before, after) = (&text[..range.start], &text[range.end..]);
    let quoted = before.ends_with('"') && (after.starts_with('"') || after.starts_with("\\\""));
    quoted
        || (alone && before.trim().is_empty() && after.trim().is_empty())
        || after.starts_with(" logged in from ")
        || before.ends_with("login of ")
        || before.ends_with("a guest signed up: ")
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

/// The next run of letters and digits in `within`.
fn next_word(text: &str, within: Range<usize>) -> Option<Range<usize>> {
    let part = &text[within.clone()];
    let start = part.find(char::is_alphanumeric)?;
    let length = part[start..]
        .find(|c: char| !c.is_alphanumeric())
        .unwrap_or(part.len() - start);
    let start = within.start + start;
    Some(start..start + length)
}

fn spelled_out(word: &str) -> String {
    word.replace('ä', "ae")
        .replace('ö', "oe")
        .replace('ü', "ue")
        .replace('ß', "ss")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(all: &[(&str, &[&str])]) -> Names {
        let all: Vec<(&str, Vec<String>)> = all
            .iter()
            .map(|(who, names)| (*who, names.iter().map(|n| (*n).to_owned()).collect()))
            .collect();
        Names::new(all.iter().map(|(who, names)| (*who, names.as_slice())))
    }

    fn replaced(names: &Names, text: &str) -> String {
        let mut out = text.to_owned();
        for (range, placeholder) in names.find(text, 0..text.len(), false).into_iter().rev() {
            out.replace_range(range, placeholder);
        }
        out
    }

    #[test]
    fn names_go_whatever_their_case_the_longest_first() {
        let names = names(&[
            ("Driver 1", &["Anna", "Muster", "Anna Muster", "AMU"]),
            ("Driver 2", &["Anna", "Beispiel", "Anna Beispiel", "ABE"]),
        ]);
        for (text, expected) in [
            ("Anna Muster passed", "Driver 1 passed"),
            ("ANNA MUSTER and anna beispiel", "Driver 1 and Driver 2"),
            // Shared by both: always the first.
            ("anna, Beispiel!", "Driver 2!"),
            ("Anna: Muster; AMU", "Driver 1; Driver 1"),
            ("Hanna Musterfrau", "Hanna Musterfrau"),
            ("Annas Bahn", "Driver 1s Bahn"),
            ("Anna Musters Auto", "Driver 1s Auto"),
            ("\"annas-keller\"", "\"Driver 1s-keller\""),
        ] {
            assert_eq!(replaced(&names, text), expected);
        }
    }

    #[test]
    fn names_are_found_in_ids_and_paths() {
        let names = names(&[("Driver 1", &["Jörg", "Groß", "Jörg Groß"])]);
        assert_eq!(
            replaced(&names, "joerg-gross.json jörg_groß JoergGross /srv/joerg/x"),
            "Driver 1.json Driver 1 Driver 1 /srv/Driver 1/x"
        );
    }

    #[test]
    fn signs_in_names_do_not_hide_them() {
        let names = names(&[
            ("Driver 1", &["Tim \"Turbo\" O'Hara"]),
            ("Driver 2", &["★"]),
            ("Driver 3", &["-"]),
        ]);
        let log = format!("{:?}, {:?}, - {:?}", "Tim \"Turbo\" O'Hara", "★", "-");
        assert_eq!(
            replaced(&names, &log),
            "\"Driver 1\", \"Driver 2\", - \"Driver 3\""
        );
    }

    #[test]
    fn short_names_are_not_taken_for_ordinary_words() {
        let names = names(&[("Driver 1", &["Max", "MAX"]), ("User 1", &["tom"])]);
        assert_eq!(
            replaced(&names, "Max drove max laps, MAX; tom, Tom"),
            "Driver 1 drove max laps, Driver 1; User 1, User 1"
        );
        assert_eq!(
            replaced(&names, "max-bahn, maxs-bahn, max_laps, Maxs, maxs"),
            "Driver 1-bahn, Driver 1s-bahn, max_laps, Driver 1s, maxs"
        );
        let clas = Names::new([("Driver 1", ["Clas".to_owned()].as_slice())]);
        assert_eq!(
            replaced(&clas, "a class, Class 3 and Clas"),
            "a class, Driver 1s 3 and Driver 1"
        );
    }

    #[test]
    fn a_name_like_a_connectors_leaves_the_connector_alone() {
        let names = names(&[("Driver 1", &["Cockpit"]), ("Driver 2", &["XP"])]);
        for text in [
            "slotpilot_cc_cockpitxp::due: the Cockpit-XP Arduino Due does not answer",
            "connected to the Cockpit-XP USB-Box",
        ] {
            assert_eq!(replaced(&names, text), text);
        }
        assert_eq!(replaced(&names, "name: \"Cockpit\""), "name: \"Driver 1\"");
    }

    #[test]
    fn words_of_the_log_and_digits_are_replaced_only_on_their_own() {
        let names = names(&[
            ("Driver 1", &["Start", "ERR"]),
            ("Driver 2", &["7", "A", "007"]),
            ("User 1", &["admin"]),
        ]);
        for (text, expected) in [
            (
                "Start { name: Some(\"Start\") }",
                "Start { name: Some(\"Driver 1\") }",
            ),
            ("ERR 7 A 007", "ERR 7 A 007"),
            (
                "[\"ERR\", \"7\", \"a\", \"007\"]",
                "[\"Driver 1\", \"Driver 2\", \"Driver 2\", \"Driver 2\"]",
            ),
            ("admin logged in from x", "User 1 logged in from x"),
            (
                "login of admin from x refused",
                "login of User 1 from x refused",
            ),
            ("the admin page", "the admin page"),
        ] {
            assert_eq!(replaced(&names, text), expected);
        }
        let all = names.find("Start", 0..5, true);
        assert_eq!(all, [(0..5, "Driver 1")]);
    }

    #[test]
    fn many_names_take_one_pass() {
        let all: Vec<(String, Vec<String>)> = (0..2000)
            .map(|n| (format!("Driver {n}"), vec![format!("Racer{n}x")]))
            .collect();
        let names = Names::new(
            all.iter()
                .map(|(who, names)| (who.as_str(), names.as_slice())),
        );
        let text = "nothing to see here ".repeat(50_000) + "Racer1999x";
        assert!(replaced(&names, &text).ends_with("here Driver 1999"));
    }
}
