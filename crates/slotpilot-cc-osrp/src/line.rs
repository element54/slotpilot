//! OSRP lines: reading and writing one line, with its checksum, without
//! knowing what it means.

use std::fmt;

/// Most bytes in a line, without its line end.
pub const MAX_LINE: usize = 255;

/// What a line is, by its first letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `C<n>`: a command of the host.
    Command,
    /// `R<n>`: a line of the device's response to command `n`.
    Response,
    /// `E<s>`: an event of the device with sequence number `s`.
    Event,
    /// `A<s>`: the host has every event up to `s`.
    Ack,
    /// `N<s>`: the host asks for the events from `s` on again.
    Nack,
    /// `T`: the device clock now.
    Tick,
    /// `L`: a log line of the device.
    Log,
}

impl Kind {
    fn letter(self) -> char {
        match self {
            Kind::Command => 'C',
            Kind::Response => 'R',
            Kind::Event => 'E',
            Kind::Ack => 'A',
            Kind::Nack => 'N',
            Kind::Tick => 'T',
            Kind::Log => 'L',
        }
    }

    fn from_letter(letter: char) -> Option<Kind> {
        Some(match letter {
            'C' => Kind::Command,
            'R' => Kind::Response,
            'E' => Kind::Event,
            'A' => Kind::Ack,
            'N' => Kind::Nack,
            'T' => Kind::Tick,
            'L' => Kind::Log,
            _ => return None,
        })
    }

    /// The highest number a line of this kind may carry, or `None` for a
    /// kind without one.
    fn max_number(self) -> Option<u32> {
        match self {
            Kind::Command | Kind::Response => Some(u32::from(u16::MAX)),
            Kind::Event | Kind::Ack | Kind::Nack => Some(u32::MAX),
            Kind::Tick | Kind::Log => None,
        }
    }
}

/// One line: its kind, its number if the kind has one, and its fields
/// after the first, quoted strings already unquoted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    pub number: Option<u32>,
    pub fields: Vec<String>,
}

/// Why a line was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineError {
    /// The checksum does not match.
    BadCrc,
    Empty,
    /// The first letter is no kind.
    BadKind,
    /// A number is missing, zero or too large, or given where none belongs.
    BadNumber,
    /// A command, response or event without a word.
    NoWord,
    /// An empty field, a `*` outside quotes, a control character, or
    /// fields after an acknowledgement.
    BadField,
    /// A quoted string that is not closed, or wrongly placed or escaped.
    BadQuote,
    /// More than [`MAX_LINE`] bytes.
    TooLong,
    /// A line from the device without a checksum, which a host drops
    /// (section 2); [`Line::parse`] itself takes such lines.
    Unsigned,
}

impl LineError {
    /// The name the test vectors use.
    pub fn code(self) -> &'static str {
        match self {
            LineError::BadCrc => "bad_crc",
            LineError::Empty => "empty",
            LineError::BadKind => "bad_kind",
            LineError::BadNumber => "bad_number",
            LineError::NoWord => "no_word",
            LineError::BadField => "bad_field",
            LineError::BadQuote => "bad_quote",
            LineError::TooLong => "too_long",
            LineError::Unsigned => "unsigned",
        }
    }
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for LineError {}

/// CRC-16/CCITT-FALSE: polynomial 0x1021, initial value 0xFFFF, no
/// reflection, no final XOR.
pub fn crc16(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in bytes {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

impl Line {
    /// A line of `kind` with `number` and `fields`.
    pub fn new(kind: Kind, number: Option<u32>, fields: Vec<String>) -> Line {
        Line {
            kind,
            number,
            fields,
        }
    }

    /// Reads one line, given without its line end.
    pub fn parse(text: &str) -> Result<Line, LineError> {
        Line::parse_signed(text).map(|(line, _)| line)
    }

    /// Reads one line, given without its line end, and says whether it
    /// carried a checksum (a right one: a wrong one is an error).
    pub fn parse_signed(text: &str) -> Result<(Line, bool), LineError> {
        if text.len() > MAX_LINE {
            return Err(LineError::TooLong);
        }
        if text.is_empty() {
            return Err(LineError::Empty);
        }
        let (content, signed) = strip_checksum(text)?;
        let mut fields = split(content)?.into_iter();
        let Some(Field::Token(first)) = fields.next() else {
            return Err(LineError::BadKind);
        };
        let mut chars = first.chars();
        let kind = chars
            .next()
            .and_then(Kind::from_letter)
            .ok_or(LineError::BadKind)?;
        let digits = chars.as_str();
        let number = match kind.max_number() {
            None if digits.is_empty() => None,
            None => return Err(LineError::BadNumber),
            Some(max) => {
                if digits.is_empty()
                    || digits.starts_with('0')
                    || !digits.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err(LineError::BadNumber);
                }
                let number = digits
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (1..=u64::from(max)).contains(n))
                    .ok_or(LineError::BadNumber)?;
                Some(number as u32)
            }
        };
        let fields: Vec<String> = fields.map(Field::into_string).collect();
        match kind {
            Kind::Command | Kind::Response | Kind::Event if fields.is_empty() => {
                Err(LineError::NoWord)
            }
            Kind::Ack | Kind::Nack if !fields.is_empty() => Err(LineError::BadField),
            _ => Ok((
                Line {
                    kind,
                    number,
                    fields,
                },
                signed,
            )),
        }
    }

    /// The line as sent, with its checksum and without the line end.
    pub fn encode(&self) -> String {
        let mut text = String::new();
        text.push(self.kind.letter());
        if let Some(number) = self.number {
            text.push_str(&number.to_string());
        }
        for field in &self.fields {
            text.push(' ');
            text.push_str(&quote(field));
        }
        let crc = crc16(text.as_bytes());
        format!("{text} *{crc:04X}")
    }
}

/// The line without its checksum, which must match if there is one, and
/// whether there was one. A last field outside quotes that begins with `*`
/// is a checksum: four upper-case hex digits, else it is wrong.
pub(crate) fn strip_checksum(text: &str) -> Result<(&str, bool), LineError> {
    let Some(space) = last_space_outside_quotes(text) else {
        return Ok((text, false));
    };
    let last = &text[space + 1..];
    let Some(digits) = last.strip_prefix('*') else {
        return Ok((text, false));
    };
    let upper_hex = |b: &u8| b.is_ascii_digit() || (b'A'..=b'F').contains(b);
    if digits.len() != 4 || !digits.as_bytes().iter().all(upper_hex) {
        return Err(LineError::BadCrc);
    }
    let content = &text[..space];
    let given = u16::from_str_radix(digits, 16).map_err(|_| LineError::BadCrc)?;
    if crc16(content.as_bytes()) == given {
        Ok((content, true))
    } else {
        Err(LineError::BadCrc)
    }
}

/// Where the last space outside a quoted string is.
fn last_space_outside_quotes(text: &str) -> Option<usize> {
    let mut quoted = false;
    let mut escaped = false;
    let mut last = None;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b' ' if !quoted => last = Some(at),
            _ => {}
        }
    }
    last
}

enum Field {
    Token(String),
    /// A quoted string, possibly after `key=`.
    Quoted(String),
}

impl Field {
    fn into_string(self) -> String {
        match self {
            Field::Token(text) | Field::Quoted(text) => text,
        }
    }
}

/// Splits the line into its fields, separated by single spaces.
fn split(content: &str) -> Result<Vec<Field>, LineError> {
    let mut fields = Vec::new();
    let mut chars = content.chars().peekable();
    loop {
        let mut token = String::new();
        let mut quoted = false;
        while let Some(&c) = chars.peek() {
            match c {
                ' ' => break,
                '"' => {
                    // Only a whole field or right after `key=`.
                    if !(token.is_empty() || token.ends_with('=')) || quoted {
                        return Err(LineError::BadQuote);
                    }
                    chars.next();
                    token.push_str(&read_quoted(&mut chars)?);
                    quoted = true;
                    if chars.peek().is_some_and(|&c| c != ' ') {
                        return Err(LineError::BadQuote);
                    }
                }
                '*' => return Err(LineError::BadField),
                c if c.is_ascii_graphic() => {
                    token.push(c);
                    chars.next();
                }
                _ => return Err(LineError::BadField),
            }
        }
        if token.is_empty() && !quoted {
            return Err(LineError::BadField);
        }
        fields.push(if quoted {
            Field::Quoted(token)
        } else {
            Field::Token(token)
        });
        match chars.next() {
            None => return Ok(fields),
            Some(_space) => {}
        }
    }
}

/// Reads a quoted string after its opening quote, up to and including the
/// closing one.
fn read_quoted(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Result<String, LineError> {
    let mut text = String::new();
    loop {
        match chars.next() {
            None => return Err(LineError::BadQuote),
            Some('"') => return Ok(text),
            Some('\\') => match chars.next() {
                Some(c @ ('"' | '\\')) => text.push(c),
                _ => return Err(LineError::BadQuote),
            },
            Some(c) if c.is_control() => return Err(LineError::BadField),
            Some(c) => text.push(c),
        }
    }
}

/// Whether `text` can be sent as a bare token.
fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_graphic() && c != '"' && c != '*')
}

/// `field` as sent: bare if it can be, else quoted, after its `key=` if it
/// has one.
fn quote(field: &str) -> String {
    if is_token(field) {
        return field.to_owned();
    }
    let escape = |text: &str| {
        let mut quoted = String::from('"');
        for c in text.chars() {
            if c == '"' || c == '\\' {
                quoted.push('\\');
            }
            quoted.push(c);
        }
        quoted.push('"');
        quoted
    };
    match field.split_once('=') {
        Some((key, value)) if is_token(&format!("{key}=")) => format!("{key}={}", escape(value)),
        _ => escape(field),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRC_VECTORS: &str = include_str!("../../../osrp/test-vectors/crc.tsv");
    const LINE_VECTORS: &str = include_str!("../../../osrp/test-vectors/lines.tsv");

    fn rows(file: &str) -> impl Iterator<Item = Vec<&str>> {
        file.lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| line.split('\t').collect())
    }

    #[test]
    fn checksums_match_the_test_vectors() {
        let mut count = 0;
        for row in rows(CRC_VECTORS) {
            let expected = u16::from_str_radix(row[0], 16).unwrap();
            assert_eq!(crc16(row[1].as_bytes()), expected, "{:?}", row[1]);
            count += 1;
        }
        assert!(count >= 5);
    }

    fn kind(letter: &str) -> Kind {
        Kind::from_letter(letter.chars().next().unwrap()).unwrap()
    }

    #[test]
    fn lines_are_read_as_the_test_vectors_say() {
        let mut count = 0;
        for row in rows(LINE_VECTORS) {
            let text = row[1];
            match row[0] {
                "ok" => {
                    let line = Line::parse(text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
                    let number = (row[3] != "-").then(|| row[3].parse().unwrap());
                    let fields: Vec<String> = if row[4].is_empty() {
                        Vec::new()
                    } else {
                        row[4].split('|').map(str::to_owned).collect()
                    };
                    assert_eq!(line, Line::new(kind(row[2]), number, fields), "{text:?}");
                    let signed = text.len() >= 6 && &text[text.len() - 6..text.len() - 4] == " *";
                    assert_eq!(Line::parse_signed(text).unwrap().1, signed, "{text:?}");
                }
                "err" => assert_eq!(
                    Line::parse(text).map_err(LineError::code),
                    Err(row[2]),
                    "{text:?}"
                ),
                other => panic!("unknown row kind {other}"),
            }
            count += 1;
        }
        assert!(count >= 40);
    }

    #[test]
    fn encoded_lines_read_back_as_they_were() {
        for row in rows(LINE_VECTORS).filter(|row| row[0] == "ok") {
            let line = Line::parse(row[1]).unwrap();
            let encoded = line.encode();
            if encoded.len() <= MAX_LINE {
                assert_eq!(Line::parse(&encoded), Ok(line), "{encoded:?}");
            }
        }
    }

    #[test]
    fn encoding_signs_and_quotes_as_needed() {
        let line = Line::new(
            Kind::Log,
            None,
            vec!["warn".into(), "say \"hi\"".into(), "name=Bahn 1".into()],
        );
        let encoded = line.encode();
        let (content, crc) = encoded.rsplit_once(" *").unwrap();
        assert_eq!(content, r#"L warn "say \"hi\"" name="Bahn 1""#);
        assert_eq!(crc, format!("{:04X}", crc16(content.as_bytes())));
        assert_eq!(
            Line::new(Kind::Ack, Some(7), Vec::new()).encode(),
            format!("A7 *{:04X}", crc16(b"A7"))
        );
    }
}
