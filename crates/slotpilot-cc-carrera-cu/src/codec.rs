//! The Control Unit's frames, without I/O: building the host's requests and
//! reading the answers.
//!
//! A frame here is what lies between the framing: on the serial port the
//! host sends `"` + frame + `$` and the Control Unit answers frame + `$`
//! (or `#` alone for a command it does not know); over Bluetooth LE the
//! host writes the frame alone and gets one notification per answer (see
//! [`ble_frame`]). Answers start with the letter of the request they
//! answer.
//!
//! Every character carries four bits, its low nibble: a value `v` is the
//! character `'0' + v`, so 10 to 15 are `:` `;` `<` `=` `>` `?`. A byte is
//! two characters, the low nibble first; values of several bytes start
//! with the most significant byte. The checksum is the sum of the low
//! nibbles of the characters after the letter, its low nibble as a
//! character. The Control Unit's timer counts milliseconds in 32 bits.

use std::fmt;

/// The serial port's speed (8N1).
pub const BAUD_RATE: u32 = 19_200;

/// What the host puts before a frame on the serial port.
pub const SERIAL_START: u8 = b'"';
/// What ends a frame on the serial port, both ways.
pub const END: u8 = b'$';
/// The Control Unit's answer to a command it does not know.
pub const UNKNOWN: u8 = b'#';

/// The character carrying the low nibble of `value`.
pub fn nibble(value: u8) -> u8 {
    b'0' + (value & 0x0F)
}

/// The value a character carries: its low nibble.
pub fn value(character: u8) -> u8 {
    character & 0x0F
}

/// The checksum character of `characters`: the sum of their low nibbles,
/// its low nibble as a character.
pub fn checksum(characters: &[u8]) -> u8 {
    nibble(
        characters
            .iter()
            .fold(0u8, |sum, &c| sum.wrapping_add(value(c))),
    )
}

/// Appends `byte` as two characters, the low nibble first.
fn push_byte(out: &mut Vec<u8>, byte: u8) {
    out.push(nibble(byte));
    out.push(nibble(byte >> 4));
}

/// The byte in two characters, the low nibble first.
fn byte_of(characters: &[u8]) -> u8 {
    value(characters[0]) | value(characters[1]) << 4
}

/// The 32-bit value in eight characters: four bytes, the most significant
/// first, each the low nibble first.
pub fn decode_u32(characters: &[u8; 8]) -> u32 {
    characters
        .chunks(2)
        .fold(0u32, |sum, byte| sum << 8 | u32::from(byte_of(byte)))
}

/// `value` in the eight characters [`decode_u32`] reads.
pub fn encode_u32(value: u32) -> [u8; 8] {
    let mut out = Vec::with_capacity(8);
    for byte in value.to_be_bytes() {
        push_byte(&mut out, byte);
    }
    out.try_into().expect("four bytes make eight characters")
}

/// A key of the Control Unit, as the host may press it (`T`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// PACE CAR / ESC.
    PaceCar,
    /// START / ENTER: the start lights and the race interruption.
    Start,
    Speed,
    Brake,
    Fuel,
    Code,
}

impl Key {
    /// Its number in the `T` command.
    pub fn number(self) -> u8 {
        match self {
            Key::PaceCar => 1,
            Key::Start => 2,
            Key::Speed => 5,
            Key::Brake => 6,
            Key::Fuel => 7,
            Key::Code => 8,
        }
    }

    pub fn from_number(number: u8) -> Option<Key> {
        Some(match number {
            1 => Key::PaceCar,
            2 => Key::Start,
            5 => Key::Speed,
            6 => Key::Brake,
            7 => Key::Fuel,
            8 => Key::Code,
            _ => return None,
        })
    }
}

/// A data word the Control Unit sends to the cars on the rails (`J`):
/// e.g. a car's position on the position tower, or its speed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Program {
    word: u8,
    address: u8,
    value: u8,
    repeat: u8,
}

impl Program {
    /// Word `word` (0 to 31) with `value` (0 to 15) for address `address`
    /// (0 to 7, car 1 is 0), sent `repeat` times (1 to 15); `None` out of
    /// range.
    pub fn new(word: u8, address: u8, value: u8, repeat: u8) -> Option<Program> {
        (word < 32 && address < 8 && value < 16 && (1..16).contains(&repeat)).then_some(Program {
            word,
            address,
            value,
            repeat,
        })
    }

    pub fn word(self) -> u8 {
        self.word
    }

    pub fn address(self) -> u8 {
        self.address
    }

    pub fn value(self) -> u8 {
        self.value
    }

    pub fn repeat(self) -> u8 {
        self.repeat
    }
}

/// A request of the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// `0`: the firmware version.
    Version,
    /// `?`: the oldest pass not fetched yet, else the status.
    Poll,
    /// `J`: a data word for the cars.
    Program(Program),
    /// `:`: ignore the finish line passes of the cars whose bit is set
    /// (bit 0 is car 1); the start lights clear it.
    Mask(u8),
    /// `=`: the timer starts again from 0.
    ResetTimer,
    /// `T`: a key pressed.
    Press(Key),
}

impl Request {
    /// The letter it starts with, which its answer starts with too.
    pub fn letter(self) -> u8 {
        match self {
            Request::Version => b'0',
            Request::Poll => b'?',
            Request::Program(_) => b'J',
            Request::Mask(_) => b':',
            Request::ResetTimer => b'=',
            Request::Press(_) => b'T',
        }
    }

    /// Whether it asks for data rather than telling the Control Unit to
    /// do something, which it only acknowledges.
    pub fn reads(self) -> bool {
        matches!(self, Request::Version | Request::Poll)
    }

    /// The frame, without framing. Commands carry their checksum, which
    /// leaves out the letter.
    pub fn encode(self) -> Vec<u8> {
        let mut frame = vec![self.letter()];
        match self {
            Request::Version | Request::Poll => return frame,
            Request::Program(program) => {
                push_byte(&mut frame, program.word | program.address << 5);
                frame.push(nibble(program.value));
                frame.push(nibble(program.repeat));
            }
            Request::Mask(mask) => push_byte(&mut frame, mask),
            Request::ResetTimer => frame.extend([nibble(1), nibble(0)]),
            Request::Press(key) => frame.push(nibble(key.number())),
        }
        frame.push(checksum(&frame[1..]));
        frame
    }

    /// Reads a request the host sent, as a Control Unit does; its
    /// checksum is not checked, as the Control Unit seems not to.
    pub fn decode(frame: &[u8]) -> Option<Request> {
        let (&letter, rest) = frame.split_first()?;
        Some(match (letter, rest.len()) {
            (b'0', 0) => Request::Version,
            (b'?', 0) => Request::Poll,
            (b'J', 5) => {
                let byte = byte_of(&rest[..2]);
                Request::Program(Program::new(
                    byte & 0x1F,
                    byte >> 5,
                    value(rest[2]),
                    value(rest[3]),
                )?)
            }
            (b':', 3) => Request::Mask(byte_of(&rest[..2])),
            // `=1` of the old firmware, `=10` and the checksum now.
            (b'=', 1..=3) => Request::ResetTimer,
            (b'T', 2) => Request::Press(Key::from_number(value(rest[0]))?),
            _ => return None,
        })
    }
}

/// The firmware version the Control Unit reports: four digits, e.g.
/// `5337` for firmware 3.37 on hardware 5.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version(pub String);

impl Version {
    /// The answer to [`Request::Version`] with this version.
    pub fn encode(&self) -> Vec<u8> {
        let digits: Vec<u8> = self.0.bytes().take(4).collect();
        let mut frame = vec![b'0'];
        frame.extend(&digits);
        frame.push(checksum(&digits));
        frame
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A car passing a sensor, as the Control Unit stamped it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timer {
    /// The car, 1 to 8 (7 the ghost car, 8 the pace car).
    pub car: u8,
    /// The Control Unit's timer in milliseconds.
    pub time: u32,
    /// The sensor: 1 the finish line, 2 and 3 the timing points of check
    /// lanes (sector times).
    pub group: u8,
}

impl Timer {
    /// The answer to [`Request::Poll`] carrying it.
    pub fn encode(&self) -> Vec<u8> {
        let mut frame = vec![b'?', nibble(self.car)];
        frame.extend(encode_u32(self.time));
        frame.push(nibble(self.group));
        frame.push(checksum(&frame[1..]));
        frame
    }
}

/// The car ids the status has a fuel level for.
pub const CARS: usize = 8;

/// The Control Unit's status, the answer to a poll without a pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    /// Fuel per car 1 to 8, 0 (empty) to 15 (full).
    pub fuel: [u8; CARS],
    /// The start lights, 0 to 9 (see `lights`).
    pub start: u8,
    /// The mode bits (see [`Status::fuel_on`] and the others).
    pub mode: u8,
    /// Bit `n`: car `n + 1` is in a pit lane with an adapter and may
    /// refuel.
    pub pit: u8,
    /// How many cars the position tower shows, 6 or 8.
    pub display: u8,
    /// The two characters newer firmware adds, whose meaning is unknown;
    /// `None` for the older, shorter status.
    pub extra: Option<[u8; 2]>,
}

impl Status {
    /// The fuel mode switch is on (ON or REAL).
    pub fn fuel_on(&self) -> bool {
        self.mode & 1 != 0
    }

    /// The fuel mode switch is at REAL.
    pub fn real(&self) -> bool {
        self.mode & 2 != 0
    }

    /// A pit lane adapter is connected; without one every fuel level is 0.
    pub fn pit_lane(&self) -> bool {
        self.mode & 4 != 0
    }

    /// The old lap counter is connected to its own socket, which turns
    /// the Control Unit's own timing off.
    pub fn lap_counter(&self) -> bool {
        self.mode & 8 != 0
    }

    /// Whether car `car` (1 to 8) is in the pit lane.
    pub fn in_pit(&self, car: u8) -> bool {
        (1..=8).contains(&car) && self.pit >> (car - 1) & 1 != 0
    }

    /// The answer to [`Request::Poll`] carrying it.
    pub fn encode(&self) -> Vec<u8> {
        let mut frame = vec![b'?', b':'];
        frame.extend(self.fuel.iter().map(|&fuel| nibble(fuel)));
        frame.push(nibble(self.start));
        frame.push(nibble(self.mode));
        push_byte(&mut frame, self.pit);
        frame.push(nibble(self.display));
        if let Some(extra) = self.extra {
            frame.extend(extra);
        }
        frame.push(checksum(&frame[1..]));
        frame
    }
}

/// An answer of the Control Unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Version(Version),
    Status(Status),
    Timer(Timer),
    /// A command acknowledged: its letter.
    Ack(u8),
    /// `#`: the command was not known.
    Unknown,
}

impl Reply {
    /// The letter of the request it answers; `None` for [`Reply::Unknown`].
    pub fn letter(&self) -> Option<u8> {
        match self {
            Reply::Version(_) => Some(b'0'),
            Reply::Status(_) | Reply::Timer(_) => Some(b'?'),
            Reply::Ack(letter) => Some(*letter),
            Reply::Unknown => None,
        }
    }
}

/// Why an answer could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    /// Its checksum does not match.
    Checksum,
    /// Nothing of that length starts so.
    Malformed,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty answer"),
            ParseError::Checksum => write!(f, "wrong checksum"),
            ParseError::Malformed => write!(f, "malformed answer"),
        }
    }
}

impl std::error::Error for ParseError {}

/// The letters of commands that are only acknowledged.
const COMMANDS: &[u8] = b"J:=T";

/// Reads an answer: a frame without framing, starting with its letter.
pub fn parse(frame: &[u8]) -> Result<Reply, ParseError> {
    let (&letter, rest) = frame.split_first().ok_or(ParseError::Empty)?;
    let checked = |body: &[u8]| {
        let (&sum, data) = body.split_last().ok_or(ParseError::Malformed)?;
        if checksum(data) == sum {
            Ok(data.to_vec())
        } else {
            Err(ParseError::Checksum)
        }
    };
    match (letter, frame.len()) {
        (UNKNOWN, 1) => Ok(Reply::Unknown),
        (letter, 1) if COMMANDS.contains(&letter) => Ok(Reply::Ack(letter)),
        (b'0', 6) => {
            let digits = checked(rest)?;
            Ok(Reply::Version(Version(
                String::from_utf8_lossy(&digits).into_owned(),
            )))
        }
        (b'?', 12) if rest[0] != b':' => {
            let data = checked(rest)?;
            Ok(Reply::Timer(Timer {
                car: value(data[0]),
                time: decode_u32(data[1..9].try_into().expect("eight characters")),
                group: value(data[9]),
            }))
        }
        (b'?', 16 | 18) if rest[0] == b':' => {
            let data = checked(rest)?;
            let fuel: [u8; CARS] = std::array::from_fn(|car| value(data[1 + car]));
            Ok(Reply::Status(Status {
                fuel,
                start: value(data[9]),
                mode: value(data[10]),
                pit: byte_of(&data[11..13]),
                display: value(data[13]),
                extra: (data.len() == 16).then(|| [data[14], data[15]]),
            }))
        }
        _ => Err(ParseError::Malformed),
    }
}

/// The frame of one Bluetooth LE notification, as [`parse`] reads it.
///
/// Over Bluetooth LE the answers to `?` and `0` end with `$` but come, as
/// most hosts saw them, without their leading letter; one description of
/// the protocol shows the version with it. Commands are acknowledged by
/// their letter alone. Both are taken: the letter is put back by what the
/// answer is like (a status starts with `:`, a pass is 11 characters, the
/// version 5).
pub fn ble_frame(notification: &[u8]) -> Vec<u8> {
    let frame = notification.strip_suffix(&[END]).unwrap_or(notification);
    match (frame.first(), frame.len()) {
        (None, _) => Vec::new(),
        (Some(_), 1) => frame.to_vec(),
        (Some(b'?'), _) => frame.to_vec(),
        (Some(b'0'), 6) => frame.to_vec(),
        (Some(_), 5) => [b"0", frame].concat(),
        (Some(_), _) => [b"?", frame].concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test vectors from the published descriptions of the protocol.

    #[test]
    fn the_checksum_sums_the_low_nibbles() {
        assert_eq!(checksum(b"5321"), b';');
        assert_eq!(checksum(b"5337"), b'2');
        assert_eq!(checksum(b""), b'0');
    }

    #[test]
    fn versions_are_read() {
        assert_eq!(parse(b"05321;"), Ok(Reply::Version(Version("5321".into()))));
        assert_eq!(parse(b"053372"), Ok(Reply::Version(Version("5337".into()))));
        assert_eq!(parse(b"053373"), Err(ParseError::Checksum));
        assert_eq!(Version("5337".into()).encode(), b"053372");
    }

    #[test]
    fn passes_are_read() {
        assert_eq!(
            parse(b"?2003037?>1="),
            Ok(Reply::Timer(Timer {
                car: 2,
                time: 226_287,
                group: 1
            }))
        );
        assert_eq!(
            parse(b"?20010;9?41;"),
            Ok(Reply::Timer(Timer {
                car: 2,
                time: 105_295,
                group: 1
            }))
        );
        assert_eq!(parse(b"?20010;9?41<"), Err(ParseError::Checksum));
    }

    #[test]
    fn passes_are_written_as_they_are_read() {
        let timer = Timer {
            car: 2,
            time: 226_287,
            group: 1,
        };
        assert_eq!(timer.encode(), b"?2003037?>1=");
        let late = Timer {
            car: 8,
            time: u32::MAX - 5,
            group: 3,
        };
        assert_eq!(parse(&late.encode()), Ok(Reply::Timer(late)));
    }

    #[test]
    fn times_keep_their_nibble_order() {
        // [27:24] [31:28] [19:16] [23:20] [11:8] [15:12] [3:0] [7:4]
        assert_eq!(&encode_u32(0x1234_5678), b"21436587");
        assert_eq!(decode_u32(b"21436587"), 0x1234_5678);
    }

    #[test]
    fn the_newer_status_is_read() {
        let Ok(Reply::Status(status)) = parse(b"?:>>>>>>000600800<") else {
            panic!("not a status");
        };
        assert_eq!(status.fuel, [14, 14, 14, 14, 14, 14, 0, 0]);
        assert_eq!(status.start, 0);
        assert_eq!(status.mode, 6);
        assert!(!status.fuel_on() && status.real() && status.pit_lane());
        assert!(!status.lap_counter());
        assert_eq!(status.pit, 0);
        assert_eq!(status.display, 8);
        assert_eq!(status.extra, Some(*b"00"));
        assert_eq!(status.encode(), b"?:>>>>>>000600800<");
    }

    #[test]
    fn the_older_status_is_read() {
        let status = Status {
            fuel: [15, 3, 0, 9, 12, 1, 0, 0],
            start: 3,
            mode: 5,
            pit: 0b10_0010,
            display: 6,
            extra: None,
        };
        let frame = status.encode();
        assert_eq!(frame.len(), 16);
        assert_eq!(parse(&frame), Ok(Reply::Status(status)));
        assert!(status.in_pit(2) && status.in_pit(6));
        assert!(!status.in_pit(1) && !status.in_pit(0) && !status.in_pit(9));
    }

    #[test]
    fn a_status_of_another_length_is_malformed() {
        let mut frame = b"?:>>>>>>000600800<".to_vec();
        frame.insert(10, b'0');
        assert_eq!(parse(&frame), Err(ParseError::Malformed));
        assert_eq!(parse(b""), Err(ParseError::Empty));
        assert_eq!(parse(b"X"), Err(ParseError::Malformed));
    }

    #[test]
    fn commands_are_acknowledged_by_their_letter() {
        assert_eq!(parse(b"J"), Ok(Reply::Ack(b'J')));
        assert_eq!(parse(b":"), Ok(Reply::Ack(b':')));
        assert_eq!(parse(b"="), Ok(Reply::Ack(b'=')));
        assert_eq!(parse(b"T"), Ok(Reply::Ack(b'T')));
        assert_eq!(parse(b"#"), Ok(Reply::Unknown));
        assert_eq!(Reply::Unknown.letter(), None);
        assert_eq!(Reply::Ack(b'T').letter(), Some(b'T'));
    }

    #[test]
    fn requests_are_written() {
        assert_eq!(Request::Version.encode(), b"0");
        assert_eq!(Request::Poll.encode(), b"?");
        // Reset the positions and the lap on the position tower.
        let clear = Program::new(6, 0, 9, 1).unwrap();
        assert_eq!(Request::Program(clear).encode(), b"J60910");
        // Position 4 for car 6.
        let fourth = Program::new(6, 5, 4, 1).unwrap();
        assert_eq!(Request::Program(fourth).encode(), b"J6:415");
        assert_eq!(Request::Mask(0xFF).encode(), b":??>");
        assert_eq!(Request::ResetTimer.encode(), b"=101");
        assert_eq!(Request::Press(Key::Start).encode(), b"T22");
        assert_eq!(Request::Press(Key::PaceCar).encode(), b"T11");
    }

    #[test]
    fn requests_are_read_as_they_are_written() {
        for request in [
            Request::Version,
            Request::Poll,
            Request::Program(Program::new(31, 7, 15, 15).unwrap()),
            Request::Mask(0b1100_0000),
            Request::ResetTimer,
            Request::Press(Key::Code),
        ] {
            assert_eq!(Request::decode(&request.encode()), Some(request));
        }
        assert_eq!(Request::decode(b"=1"), Some(Request::ResetTimer));
        assert_eq!(Request::decode(b"H"), None);
        assert_eq!(Request::decode(b"T33"), None);
    }

    #[test]
    fn data_words_out_of_range_are_refused() {
        assert!(Program::new(32, 0, 0, 1).is_none());
        assert!(Program::new(0, 8, 0, 1).is_none());
        assert!(Program::new(0, 0, 16, 1).is_none());
        assert!(Program::new(0, 0, 0, 0).is_none());
        assert!(Program::new(0, 0, 0, 16).is_none());
    }

    #[test]
    fn notifications_get_their_letter_back() {
        assert_eq!(ble_frame(b"53372$"), b"053372");
        assert_eq!(ble_frame(b"053372$"), b"053372");
        assert_eq!(ble_frame(b"2003037?>1=$"), b"?2003037?>1=");
        assert_eq!(ble_frame(b"?2003037?>1=$"), b"?2003037?>1=");
        assert_eq!(ble_frame(b":>>>>>>000600800<$"), b"?:>>>>>>000600800<");
        assert_eq!(ble_frame(b"J"), b"J");
        assert_eq!(ble_frame(b":"), b":");
        assert_eq!(ble_frame(b"#"), b"#");
        assert_eq!(ble_frame(b""), b"");
    }
}
