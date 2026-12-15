//! OSRP lines: reading and writing one line, with its checksum, without
//! knowing what it means (section 2 of the specification).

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
    /// `A<s>`: the host took in every event up to `s`.
    Ack,
    /// `T <time> <last>`: the device clock now and its last event.
    Tick,
}

impl Kind {
    fn letter(self) -> char {
        match self {
            Kind::Command => 'C',
            Kind::Response => 'R',
            Kind::Event => 'E',
            Kind::Ack => 'A',
            Kind::Tick => 'T',
        }
    }

    fn from_letter(letter: char) -> Option<Kind> {
        Some(match letter {
            'C' => Kind::Command,
            'R' => Kind::Response,
            'E' => Kind::Event,
            'A' => Kind::Ack,
            'T' => Kind::Tick,
            _ => return None,
        })
    }

    /// The highest number a line of this kind carries, or `None` for a
    /// kind without one.
    fn max_number(self) -> Option<u32> {
        match self {
            Kind::Command | Kind::Response => Some(u32::from(u16::MAX)),
            Kind::Event | Kind::Ack => Some(u32::MAX),
            Kind::Tick => None,
        }
    }

    /// Whether a device sends lines of this kind (else a host does).
    pub fn from_device(self) -> bool {
        matches!(self, Kind::Response | Kind::Event | Kind::Tick)
    }
}

/// One line: its kind, its number if the kind has one, and its fields
/// after the first, quoted strings already read as their content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    pub number: Option<u32>,
    pub fields: Vec<String>,
}

/// Why a line is not valid; it is dropped, whatever the fault.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineError {
    /// More than [`MAX_LINE`] bytes without the line end.
    TooLong,
    /// No checksum, a wrong one, or one not of four upper-case hex
    /// digits; also an empty line.
    BadCrc,
    /// The first letter is no kind.
    BadKind,
    /// A number is missing, zero, has a leading zero or is too large, or
    /// is given where none belongs.
    BadNumber,
    /// A command, response or event without a word.
    NoWord,
    /// An empty field, a `*` or a byte that is not printable ASCII
    /// outside quotes, or an argument after `A`.
    BadField,
    /// A quoted string that is not closed, wrongly placed or escaped, or
    /// holds a control byte.
    BadQuote,
    /// A tick without its time and last event as two numbers.
    BadTick,
}

impl LineError {
    /// The name the test vectors use.
    pub fn code(self) -> &'static str {
        match self {
            LineError::TooLong => "too_long",
            LineError::BadCrc => "bad_crc",
            LineError::BadKind => "bad_kind",
            LineError::BadNumber => "bad_number",
            LineError::NoWord => "no_word",
            LineError::BadField => "bad_field",
            LineError::BadQuote => "bad_quote",
            LineError::BadTick => "bad_tick",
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

/// A decimal number as OSRP writes them: digits only, no leading zero.
pub fn number<T: std::str::FromStr>(text: &str) -> Option<T> {
    let plain = !text.is_empty()
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    plain.then(|| text.parse().ok()).flatten()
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

    /// Reads one line, given without its `\n`; a `\r` before it is
    /// ignored.
    pub fn parse(text: &str) -> Result<Line, LineError> {
        Line::parse_bytes(text.as_bytes())
    }

    /// As [`parse`](Self::parse), from the bytes as they came.
    pub fn parse_bytes(bytes: &[u8]) -> Result<Line, LineError> {
        let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
        if bytes.len() > MAX_LINE {
            return Err(LineError::TooLong);
        }
        let content = strip_checksum(bytes)?;
        // Outside quotes only printable ASCII: bytes of UTF-8 are only
        // ever inside quotes, which take them as they are.
        let content = std::str::from_utf8(content).map_err(|_| {
            if inside_quotes_only(content) {
                LineError::BadQuote
            } else {
                LineError::BadField
            }
        })?;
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
            Some(max) => Some(
                number::<u64>(digits)
                    .filter(|n| (1..=u64::from(max)).contains(n))
                    .ok_or(LineError::BadNumber)? as u32,
            ),
        };
        let fields: Vec<Field> = fields.collect();
        match kind {
            Kind::Command | Kind::Response | Kind::Event if fields.is_empty() => {
                return Err(LineError::NoWord);
            }
            Kind::Ack if fields.iter().any(|field| !field.is_key_value()) => {
                return Err(LineError::BadField);
            }
            Kind::Tick => {
                let time = fields.first().and_then(Field::number::<u64>);
                let last = fields.get(1).and_then(Field::number::<u32>);
                if time.is_none()
                    || last.is_none()
                    || fields[2..].iter().any(|field| !field.is_key_value())
                {
                    return Err(LineError::BadTick);
                }
            }
            _ => {}
        }
        Ok(Line {
            kind,
            number,
            fields: fields.into_iter().map(Field::into_string).collect(),
        })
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

    /// The first word, empty for a line without one.
    pub fn word(&self) -> &str {
        self.fields.first().map_or("", String::as_str)
    }
}

/// The line without its checksum, which must be there and match: the
/// line ends in a space, `*` and four upper-case hex digits.
fn strip_checksum(text: &[u8]) -> Result<&[u8], LineError> {
    let [content @ .., b' ', b'*', a, b, c, d] = text else {
        return Err(LineError::BadCrc);
    };
    let digits = [*a, *b, *c, *d];
    let upper_hex = |b: &u8| b.is_ascii_digit() || (b'A'..=b'F').contains(b);
    if !digits.iter().all(upper_hex) {
        return Err(LineError::BadCrc);
    }
    let given = std::str::from_utf8(&digits)
        .ok()
        .and_then(|digits| u16::from_str_radix(digits, 16).ok())
        .ok_or(LineError::BadCrc)?;
    if crc16(content) == given {
        Ok(content)
    } else {
        Err(LineError::BadCrc)
    }
}

/// Whether every byte that is not ASCII lies inside quotes, so that bytes
/// that are no UTF-8 spoil a quoted string rather than a field.
fn inside_quotes_only(bytes: &[u8]) -> bool {
    let mut quoted = false;
    let mut escaped = false;
    for &byte in bytes {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            byte if !byte.is_ascii() && !quoted => return false,
            _ => {}
        }
    }
    true
}

enum Field {
    Token(String),
    /// A quoted string, possibly after `key=`: whether alone, and its text
    /// with the key.
    Quoted {
        alone: bool,
        text: String,
    },
}

impl Field {
    fn into_string(self) -> String {
        match self {
            Field::Token(text) | Field::Quoted { text, .. } => text,
        }
    }

    /// Whether the field is `key=value`, which a receiver may ignore,
    /// rather than an argument.
    fn is_key_value(&self) -> bool {
        match self {
            Field::Token(text) => text.find('=').is_some_and(|at| at > 0),
            Field::Quoted { alone, .. } => !alone,
        }
    }

    fn number<T: std::str::FromStr>(&self) -> Option<T> {
        match self {
            Field::Token(text) => number(text),
            Field::Quoted { .. } => None,
        }
    }
}

/// Splits the line into its fields, separated by single spaces.
fn split(content: &str) -> Result<Vec<Field>, LineError> {
    let mut fields = Vec::new();
    let mut chars = content.chars().peekable();
    loop {
        let mut token = String::new();
        let mut quoted = None;
        while let Some(&c) = chars.peek() {
            match c {
                ' ' => break,
                '"' => {
                    // Only a whole field or right after `key=`.
                    if !(token.is_empty() || token.ends_with('=')) || quoted.is_some() {
                        return Err(LineError::BadQuote);
                    }
                    chars.next();
                    quoted = Some(token.is_empty());
                    token.push_str(&read_quoted(&mut chars)?);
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
        fields.push(match quoted {
            Some(alone) => Field::Quoted { alone, text: token },
            None if token.is_empty() => return Err(LineError::BadField),
            None => Field::Token(token),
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
            Some(c) if c.is_control() => return Err(LineError::BadQuote),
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

    /// The bytes of a line of `lines.tsv`, `{HH}` standing for a byte.
    fn bytes_of(text: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut rest = text.as_bytes();
        while let Some((&first, tail)) = rest.split_first() {
            if first == b'{' {
                let hex = std::str::from_utf8(&tail[..2]).unwrap();
                bytes.push(u8::from_str_radix(hex, 16).unwrap());
                assert_eq!(tail[2], b'}', "{text}");
                rest = &tail[3..];
            } else {
                bytes.push(first);
                rest = tail;
            }
        }
        bytes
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
            let bytes = bytes_of(text);
            match row[0] {
                "ok" => {
                    let line =
                        Line::parse_bytes(&bytes).unwrap_or_else(|e| panic!("{text:?}: {e}"));
                    let number = (row[3] != "-").then(|| row[3].parse().unwrap());
                    let fields: Vec<String> = if row[4].is_empty() {
                        Vec::new()
                    } else {
                        row[4].split('|').map(str::to_owned).collect()
                    };
                    assert_eq!(line, Line::new(kind(row[2]), number, fields), "{text:?}");
                }
                "err" => assert_eq!(
                    Line::parse_bytes(&bytes).map_err(LineError::code),
                    Err(row[2]),
                    "{text:?}"
                ),
                other => panic!("unknown row kind {other}"),
            }
            count += 1;
        }
        assert!(count >= 100);
    }

    #[test]
    fn encoded_lines_read_back_as_they_were() {
        for row in rows(LINE_VECTORS).filter(|row| row[0] == "ok") {
            let line = Line::parse_bytes(&bytes_of(row[1])).unwrap();
            let encoded = line.encode();
            if encoded.len() <= MAX_LINE {
                assert_eq!(Line::parse(&encoded), Ok(line), "{encoded:?}");
            }
        }
    }

    #[test]
    fn encoding_signs_and_quotes_as_needed() {
        let line = Line::new(
            Kind::Command,
            Some(3),
            vec!["NAME".into(), "say \"hi\"".into(), "name=Bahn 1".into()],
        );
        let encoded = line.encode();
        let (content, crc) = encoded.rsplit_once(" *").unwrap();
        assert_eq!(content, r#"C3 NAME "say \"hi\"" name="Bahn 1""#);
        assert_eq!(crc, format!("{:04X}", crc16(content.as_bytes())));
        assert_eq!(
            Line::new(Kind::Ack, Some(7), Vec::new()).encode(),
            format!("A7 *{:04X}", crc16(b"A7"))
        );
    }
}
