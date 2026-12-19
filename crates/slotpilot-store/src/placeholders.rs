//! Texts with placeholders in braces, such as a certificate's free text
//! (`{t:awarded_to}\n{name}`): what a text may name and the check of it.
//! Each user brings its own [`Vocabulary`]; the UI fills them in
//! (`ui/src/lib/placeholders.ts`, held in step by a test).
//!
//! A placeholder is `{name}`, a value of [`Vocabulary::names`];
//! `{name|format}`, the value in one of the formats its name allows; or
//! `{t:word}`, a word of [`Vocabulary::words`] in the page's language.
//! `{{` and `}}` stand for the braces themselves. A line whose values are
//! all empty is left out.

/// What a text may name.
#[derive(Debug, Clone, Copy)]
pub struct Vocabulary<'a> {
    /// The values, each with the formats it may be given in:
    /// `{drivers|comma}`.
    pub names: &'a [(&'a str, &'a [&'a str])],
    /// The words: `{t:title}`.
    pub words: &'a [&'a str],
}

impl Vocabulary<'_> {
    /// Every placeholder as it is written, for a problem's sentence.
    fn listed(&self) -> String {
        let mut all: Vec<String> = Vec::new();
        for (name, formats) in self.names {
            all.push(format!("{{{name}}}"));
            all.extend(formats.iter().map(|format| format!("{{{name}|{format}}}")));
        }
        all.push(format!(
            "{{t:<word>}} with a word of {}",
            self.words.join(", ")
        ));
        all.join(", ")
    }
}

/// What is wrong with the placeholders of `text`, as a sentence about
/// `field`; `None` if nothing.
pub fn problem(text: &str, field: &str, vocabulary: &Vocabulary) -> Option<String> {
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        let tail = &rest[at..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            rest = &tail[2..];
            continue;
        }
        if tail.starts_with('}') {
            return Some(format!(
                "{field} has a }} without its {{ (write }}}} for the brace itself)"
            ));
        }
        let Some(end) = tail.find('}') else {
            return Some(format!(
                "{field} has a {{ without its }} (write {{{{ for the brace itself)"
            ));
        };
        let inside = &tail[1..end];
        let known = match (inside.split_once(':'), inside.split_once('|')) {
            (Some(("t", word)), None) => vocabulary.words.contains(&word),
            (None, Some((name, format))) => vocabulary
                .names
                .iter()
                .any(|(known, formats)| *known == name && formats.contains(&format)),
            (None, None) => vocabulary.names.iter().any(|(known, _)| *known == inside),
            _ => false,
        };
        if !known {
            return Some(format!(
                "{field} names {{{inside}}}, which is no placeholder: {}",
                vocabulary.listed()
            ));
        }
        rest = &tail[end + 1..];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const VOCABULARY: Vocabulary = Vocabulary {
        names: &[("name", &[]), ("drivers", &["comma"])],
        words: &["title"],
    };

    #[test]
    fn a_text_names_only_what_its_vocabulary_holds() {
        for text in [
            "Hello",
            "{name}",
            "{t:title}\n{drivers}\n{drivers|comma}",
            "{{braces}} and }}",
        ] {
            assert_eq!(problem(text, "f", &VOCABULARY), None, "{text}");
        }
        for text in [
            "{nam}",
            "{t:hello}",
            "{t}",
            "{name|comma}",
            "{drivers|}",
            "{drivers|semicolon}",
            "{t:title|upper}",
            "{name",
            "name}",
            "{}",
        ] {
            assert!(problem(text, "f", &VOCABULARY).is_some(), "{text}");
        }
        let problem = problem("Hi {nmae}", "text", &VOCABULARY).unwrap();
        assert!(problem.starts_with("text names {nmae}"), "{problem}");
        assert!(problem.contains("{drivers|comma}"), "{problem}");
    }
}
