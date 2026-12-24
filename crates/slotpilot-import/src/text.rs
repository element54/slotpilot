//! Text of old Windows programs: Windows-1252, whatever the file claims.

/// What the bytes 0x80 to 0x9F are in Windows-1252; five are not used.
const C1: [char; 32] = [
    '€', '\u{fffd}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{fffd}', 'Ž',
    '\u{fffd}', '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{fffd}',
    'ž', 'Ÿ',
];

/// Text from bytes that are UTF-8 or Windows-1252. Text in Windows-1252 with
/// a letter beyond ASCII is practically never valid UTF-8, so what is valid
/// was written as UTF-8.
pub(crate) fn decode(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    bytes
        .iter()
        .map(|&byte| match byte {
            0x80..=0x9f => C1[usize::from(byte - 0x80)],
            _ => char::from(byte),
        })
        .collect()
}

/// The most characters a name may have; what is longer is cut.
const LONGEST_NAME: usize = 255;

/// A name as shown: without control characters, spaces around it or several
/// in a row. Names are compared like this in all formats.
pub(crate) fn clean_name(text: &str) -> String {
    let mut name = String::new();
    for word in text.split(|c: char| c.is_whitespace() || c.is_control()) {
        if word.is_empty() {
            continue;
        }
        if !name.is_empty() {
            name.push(' ');
        }
        name.push_str(word);
    }
    match name.char_indices().nth(LONGEST_NAME) {
        Some((end, _)) => name[..end].trim_end().to_owned(),
        None => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_encodings_give_the_same_text() {
        assert_eq!(decode(b"J\xfcrgen \x80 \x81"), "Jürgen € \u{fffd}");
        assert_eq!(decode("Jürgen".as_bytes()), "Jürgen");
        assert_eq!(decode(b""), "");
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  Zoë \0\r\n  Ötting "), "Zoë Ötting");
        assert_eq!(clean_name(" \t"), "");
        assert_eq!(clean_name(&"ä".repeat(300)).chars().count(), 255);
    }
}
