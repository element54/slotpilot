//! The Arduino Due controller's serial protocol, without any I/O.
//!
//! The host asks and the controller answers; the controller never sends on
//! its own. Every command is one ASCII letter, sometimes followed by
//! parameter bytes, and every answer starts with an echo of that letter.
//! Multi-byte values are little-endian.

use slotpilot_cc_wiring::tracker::Sample;

/// Line speed; the frame format is 8 data bits, no parity, 1 stop bit.
pub const BAUD_RATE: u32 = 115_200;

/// Bytes in an event record, without the echo and the checksum.
const RECORD_LEN: usize = 20;

/// A command the connector sends to the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Ask which board configuration the firmware runs.
    Board,
    /// Ask for the firmware version.
    Version,
    /// Switch to analog mode and reset the controller's counters.
    AnalogMode,
    /// Fetch the oldest buffered input event.
    NextEvent,
    /// Set all outputs at once: bit `n - 1` set drives output `n` high.
    /// The firmware applies them only when they are sent; with its own
    /// chaos handling on, it also sets the outputs of a pressed chaos
    /// button then.
    SetOutputs(u16),
    /// Forget the chaos buttons and outputs the controller handles itself.
    ClearChaos,
    /// Turn the controller's own chaos handling on or off. It is on after
    /// the board starts.
    ChaosLogic(bool),
}

impl Command {
    /// The bytes to send for this command.
    pub fn encode(self) -> Vec<u8> {
        match self {
            Command::Board => vec![b'I'],
            Command::Version => vec![b'0'],
            Command::AnalogMode => vec![b'a'],
            Command::NextEvent => vec![b't'],
            Command::SetOutputs(mask) => {
                // The firmware ignores the third byte; the controller's
                // original software sends the sum of the other two.
                let [low, high] = mask.to_le_bytes();
                vec![b'o', low, high, low.wrapping_add(high)]
            }
            Command::ClearChaos => vec![b'c', 0, 0],
            Command::ChaosLogic(on) => vec![b'M', if on { b'R' } else { 0 }],
        }
    }

    /// What the controller answers to this command.
    pub fn response(self) -> ResponseKind {
        match self {
            Command::Board => ResponseKind::Board,
            Command::Version => ResponseKind::Version,
            Command::NextEvent => ResponseKind::Event,
            other => ResponseKind::Echo(other.encode()[0]),
        }
    }
}

/// The board configuration the firmware reports: a type code, followed by
/// the same code again as a check byte. The board's number (always 1, so
/// several boards cannot be told apart) is not asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Board {
    /// 32 inputs and 15 outputs.
    Inputs32Outputs15,
    /// 47 inputs, numbered 1 to 48 without [`Board::NOT_CONNECTED`], and no
    /// outputs.
    Inputs47,
    /// An answer this connector does not know.
    Unknown([u8; 2]),
}

impl Board {
    fn from_bytes(bytes: [u8; 2]) -> Board {
        match bytes {
            [0x0F, 0x0F] => Board::Inputs32Outputs15,
            [0x0E, 0x0E] => Board::Inputs47,
            other => Board::Unknown(other),
        }
    }

    /// The one number up to the last input of [`Board::Inputs47`] that is no
    /// input: nothing is connected there.
    const NOT_CONNECTED: u8 = 27;

    /// How many inputs it has, for showing it; not always the number of the
    /// last one ([`Board::last_input`]).
    pub fn inputs(self) -> u8 {
        match self {
            Board::Inputs32Outputs15 => 32,
            Board::Inputs47 => 47,
            Board::Unknown(_) => 0,
        }
    }

    /// The number of its last input; input `n` is bit `n - 1` of the input
    /// state.
    pub fn last_input(self) -> u8 {
        match self {
            Board::Inputs47 => 48,
            other => other.inputs(),
        }
    }

    /// Whether it has an input of this number.
    pub fn has_input(self, number: u8) -> bool {
        (1..=self.last_input()).contains(&number)
            && !(self == Board::Inputs47 && number == Board::NOT_CONNECTED)
    }

    /// Number of outputs; output `n` is bit `n - 1` of the output mask.
    pub fn outputs(self) -> u8 {
        match self {
            Board::Inputs32Outputs15 => 15,
            Board::Inputs47 | Board::Unknown(_) => 0,
        }
    }
}

/// The firmware version, three characters such as `1.5`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Firmware(pub [u8; 3]);

impl std::fmt::Display for Firmware {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0
            .iter()
            .try_for_each(|b| write!(f, "{}", char::from(*b)))
    }
}

/// One answer to [`Command::NextEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventRecord {
    /// Running number 1–255 (0 is skipped); 0 means no new event, and the
    /// record then only reports the current time and input state.
    pub sequence: u8,
    /// Events the controller dropped because its buffer was full.
    pub lost: u8,
    /// Controller time when the record was fetched, in controller ticks.
    pub polled_at: u32,
    /// Controller time of the event, in controller ticks.
    pub happened_at: u32,
    /// State of all inputs after the event: input `n` is bit `n - 1`, an
    /// open input reads 1 and an input pulled to ground reads 0.
    pub inputs: u64,
}

impl EventRecord {
    /// The record as a sample for the tracker; the clock counts in
    /// milliseconds.
    pub fn sample(&self) -> Sample {
        Sample {
            polled_at: self.polled_at,
            happened_at: self.happened_at,
            inputs: u128::from(self.inputs),
            event: self.is_event(),
            lost: self.lost,
        }
    }

    /// Whether this record reports a new event.
    pub fn is_event(&self) -> bool {
        self.sequence != 0
    }

    /// How many events were numbered between the event numbered
    /// `previous` and this one: events whose records never arrived, e.g.
    /// an answer dropped after a timeout. Numbers run from 1 to 255 and
    /// then from 1 again; 0 for a record without an event.
    pub fn skipped_since(&self, previous: u8) -> u8 {
        if !self.is_event() || previous == 0 {
            return 0;
        }
        let next = if previous == u8::MAX { 1 } else { previous + 1 };
        let skipped = (u16::from(self.sequence) + 255 - u16::from(next)) % 255;
        skipped as u8
    }

    fn parse(bytes: &[u8; RECORD_LEN]) -> EventRecord {
        let u32_at = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        EventRecord {
            sequence: bytes[0],
            lost: bytes[3],
            polled_at: u32_at(4),
            happened_at: u32_at(8),
            inputs: u64::from_le_bytes(bytes[12..20].try_into().unwrap()),
        }
    }
}

/// The checksum of an event record: the sum of its bytes modulo 256.
pub fn checksum(record: &[u8]) -> u8 {
    record.iter().fold(0u8, |sum, b| sum.wrapping_add(*b))
}

/// The kind of answer the decoder waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseKind {
    /// Only the echo of the given command letter.
    Echo(u8),
    /// The board configuration.
    Board,
    /// The firmware version.
    Version,
    /// An event record.
    Event,
}

impl ResponseKind {
    fn echo(self) -> u8 {
        match self {
            ResponseKind::Echo(letter) => letter,
            ResponseKind::Board => b'I',
            ResponseKind::Version => b'0',
            ResponseKind::Event => b't',
        }
    }

    fn len(self) -> usize {
        match self {
            ResponseKind::Echo(_) => 1,
            ResponseKind::Board => 3,
            ResponseKind::Version => 4,
            ResponseKind::Event => 1 + RECORD_LEN + 1,
        }
    }
}

/// A complete answer from the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Response {
    Echo(u8),
    Board(Board),
    Version(Firmware),
    Event(EventRecord),
}

/// Turns the bytes read from the controller, in chunks of any size, into
/// the answer currently expected.
///
/// The stream does not mark where an answer starts, so the decoder skips
/// bytes up to the expected echo letter and checks event records against
/// their checksum; a mismatch makes it look for the next echo letter.
#[derive(Debug, Default)]
pub struct Decoder {
    expected: Option<ResponseKind>,
    buffer: Vec<u8>,
    skipped: usize,
}

impl Decoder {
    pub fn new() -> Decoder {
        Decoder::default()
    }

    /// Waits for `kind` next, e.g. right after sending a command.
    pub fn expect(&mut self, kind: ResponseKind) {
        self.expected = Some(kind);
    }

    /// Waits for nothing and drops the bytes buffered, which belong to
    /// earlier commands, e.g. before sending a command or after a timeout.
    pub fn clear(&mut self) {
        self.expected = None;
        self.skip(self.buffer.len());
    }

    /// Adds received bytes and returns the expected answer once it is
    /// complete. Bytes after it stay buffered for the next answer.
    pub fn push(&mut self, bytes: &[u8]) -> Option<Response> {
        self.buffer.extend_from_slice(bytes);
        let Some(kind) = self.expected else {
            self.skip(self.buffer.len());
            return None;
        };
        loop {
            let start = self.buffer.iter().position(|b| *b == kind.echo());
            let Some(start) = start else {
                self.skip(self.buffer.len());
                return None;
            };
            self.skip(start);
            if self.buffer.len() < kind.len() {
                return None;
            }
            match Self::decode(kind, &self.buffer[..kind.len()]) {
                Some(response) => {
                    self.buffer.drain(..kind.len());
                    self.expected = None;
                    return Some(response);
                }
                None => self.skip(1),
            }
        }
    }

    /// Number of bytes skipped so far because they fit no answer.
    pub fn skipped(&self) -> usize {
        self.skipped
    }

    fn skip(&mut self, count: usize) {
        self.buffer.drain(..count);
        self.skipped += count;
    }

    /// Decodes a complete frame that starts with the right echo letter.
    fn decode(kind: ResponseKind, frame: &[u8]) -> Option<Response> {
        match kind {
            ResponseKind::Echo(letter) => Some(Response::Echo(letter)),
            ResponseKind::Board => Some(Response::Board(Board::from_bytes([frame[1], frame[2]]))),
            ResponseKind::Version => {
                let text: [u8; 3] = frame[1..4].try_into().unwrap();
                text.iter()
                    .all(|b| b.is_ascii_graphic())
                    .then_some(Response::Version(Firmware(text)))
            }
            ResponseKind::Event => {
                let record: &[u8; RECORD_LEN] = frame[1..=RECORD_LEN].try_into().unwrap();
                (checksum(record) == frame[RECORD_LEN + 1])
                    .then(|| Response::Event(EventRecord::parse(record)))
            }
        }
    }
}

/// The bytes the controller sends for an event record, echo and checksum
/// included.
#[cfg(any(test, feature = "fake"))]
pub(crate) fn record_bytes(record: &EventRecord) -> Vec<u8> {
    let mut body = vec![record.sequence, 0, 0, record.lost];
    body.extend_from_slice(&record.polled_at.to_le_bytes());
    body.extend_from_slice(&record.happened_at.to_le_bytes());
    body.extend_from_slice(&record.inputs.to_le_bytes());
    let mut bytes = vec![b't'];
    bytes.extend_from_slice(&body);
    bytes.push(checksum(&body));
    bytes
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn sample() -> EventRecord {
        EventRecord {
            sequence: 7,
            lost: 2,
            polled_at: 0x0403_0201,
            happened_at: 0x0807_0605,
            inputs: 0xFFFF_FFFF_FFFF_FFFE,
        }
    }

    #[test]
    fn counts_the_events_numbered_in_between() {
        let numbered = |sequence| EventRecord {
            sequence,
            ..sample()
        };
        assert_eq!(numbered(7).skipped_since(6), 0);
        assert_eq!(numbered(9).skipped_since(6), 2);
        // 0 is left out when the numbers wrap.
        assert_eq!(numbered(1).skipped_since(255), 0);
        assert_eq!(numbered(2).skipped_since(254), 2);
        // Nothing to compare: no event, or none before.
        assert_eq!(numbered(0).skipped_since(6), 0);
        assert_eq!(numbered(9).skipped_since(0), 0);
    }

    #[test]
    fn clearing_drops_what_is_buffered() {
        let mut decoder = Decoder::new();
        decoder.expect(ResponseKind::Echo(b'a'));
        // The second echo stays buffered for the next answer ...
        assert_eq!(decoder.push(b"aa"), Some(Response::Echo(b'a')));
        // ... unless cleared.
        decoder.clear();
        decoder.expect(ResponseKind::Echo(b'a'));
        assert_eq!(decoder.push(&[]), None);
        assert_eq!(decoder.skipped(), 1);
        assert_eq!(decoder.push(b"a"), Some(Response::Echo(b'a')));
    }

    #[test]
    fn commands_encode_to_their_letter_and_parameters() {
        assert_eq!(Command::Board.encode(), b"I");
        assert_eq!(Command::AnalogMode.encode(), b"a");
        assert_eq!(Command::NextEvent.encode(), b"t");
        assert_eq!(Command::Version.encode(), b"0");
        // The third byte is the sum of the other two, as the controller's
        // original software sends it; the firmware ignores it.
        assert_eq!(
            Command::SetOutputs(0x4321).encode(),
            [b'o', 0x21, 0x43, 0x64]
        );
        assert_eq!(
            Command::SetOutputs(0xFFFF).encode(),
            [b'o', 0xFF, 0xFF, 0xFE]
        );
        assert_eq!(Command::ClearChaos.encode(), [b'c', 0, 0]);
        assert_eq!(Command::ChaosLogic(true).encode(), [b'M', b'R']);
        assert_eq!(Command::ChaosLogic(false).encode(), [b'M', 0]);
    }

    #[test]
    fn commands_know_their_answer() {
        assert_eq!(Command::Board.response(), ResponseKind::Board);
        assert_eq!(Command::NextEvent.response(), ResponseKind::Event);
        assert_eq!(Command::Version.response(), ResponseKind::Version);
        assert_eq!(Command::SetOutputs(1).response(), ResponseKind::Echo(b'o'));
        assert_eq!(Command::ClearChaos.response(), ResponseKind::Echo(b'c'));
    }

    #[test]
    fn checksum_is_the_byte_sum_modulo_256() {
        assert_eq!(checksum(&[]), 0);
        assert_eq!(checksum(&[1, 2, 3]), 6);
        assert_eq!(checksum(&[0xFF, 0x02]), 0x01);
    }

    #[test]
    fn decodes_the_board_configurations() {
        for (bytes, board) in [
            ([b'I', 0x0F, 0x0F], Board::Inputs32Outputs15),
            ([b'I', 0x0E, 0x0E], Board::Inputs47),
            ([b'I', 0x01, 0x02], Board::Unknown([0x01, 0x02])),
        ] {
            let mut decoder = Decoder::new();
            decoder.expect(ResponseKind::Board);
            assert_eq!(decoder.push(&bytes), Some(Response::Board(board)));
        }
        assert_eq!(Board::Inputs32Outputs15.outputs(), 15);
        assert_eq!(Board::Inputs47.outputs(), 0);
    }

    #[test]
    fn the_47_inputs_go_up_to_48_and_leave_out_27() {
        let numbers = |board: Board| (0..=u8::MAX).filter(move |&n| board.has_input(n));
        let board = Board::Inputs47;
        assert_eq!(numbers(board).count(), usize::from(board.inputs()));
        assert_eq!(board.inputs(), 47);
        assert_eq!(numbers(board).next_back(), Some(48));
        assert_eq!(board.last_input(), 48);
        assert!(!board.has_input(27));
        let board = Board::Inputs32Outputs15;
        assert!(numbers(board).eq(1..=32));
        assert_eq!((board.inputs(), board.last_input()), (32, 32));
        assert_eq!(numbers(Board::Unknown([1, 1])).count(), 0);
    }

    #[test]
    fn decodes_the_firmware_version() {
        let mut decoder = Decoder::new();
        decoder.expect(ResponseKind::Version);
        let response = decoder.push(b"01.5");
        assert_eq!(response, Some(Response::Version(Firmware(*b"1.5"))));
        assert_eq!(Firmware(*b"1.5").to_string(), "1.5");
    }

    #[test]
    fn a_version_must_be_printable_text() {
        let mut decoder = Decoder::new();
        decoder.expect(ResponseKind::Version);
        assert_eq!(decoder.push(&[b'0', 0x01, 0x00, 0xFF]), None);
    }

    #[test]
    fn decodes_an_event_record() {
        let mut decoder = Decoder::new();
        decoder.expect(ResponseKind::Event);
        assert_eq!(
            decoder.push(&record_bytes(&sample())),
            Some(Response::Event(sample()))
        );
        assert_eq!(decoder.skipped(), 0);
    }

    #[test]
    fn decodes_an_event_record_sent_byte_by_byte() {
        let bytes = record_bytes(&sample());
        let mut decoder = Decoder::new();
        decoder.expect(ResponseKind::Event);
        let (last, head) = bytes.split_last().unwrap();
        for byte in head {
            assert_eq!(decoder.push(&[*byte]), None);
        }
        assert_eq!(decoder.push(&[*last]), Some(Response::Event(sample())));
    }

    #[test]
    fn skips_garbage_before_the_answer() {
        let mut bytes = vec![0x00, 0x55, b'x'];
        bytes.extend(record_bytes(&sample()));
        let mut decoder = Decoder::new();
        decoder.expect(ResponseKind::Event);
        assert_eq!(decoder.push(&bytes), Some(Response::Event(sample())));
        assert_eq!(decoder.skipped(), 3);
    }

    #[test]
    fn resyncs_after_a_false_start_letter() {
        // A stray 't' followed by bytes that fail the checksum.
        let mut bytes = vec![b't', 1, 2, 3];
        bytes.extend(record_bytes(&sample()));
        let mut decoder = Decoder::new();
        decoder.expect(ResponseKind::Event);
        assert_eq!(decoder.push(&bytes), Some(Response::Event(sample())));
        assert_eq!(decoder.skipped(), 4);
    }

    #[test]
    fn rejects_a_record_with_a_wrong_checksum() {
        let mut bytes = record_bytes(&sample());
        *bytes.last_mut().unwrap() ^= 0xFF;
        let mut decoder = Decoder::new();
        decoder.expect(ResponseKind::Event);
        assert_eq!(decoder.push(&bytes), None);
    }

    #[test]
    fn keeps_bytes_after_an_answer_for_the_next_one() {
        let mut bytes = vec![b'o'];
        bytes.extend(record_bytes(&sample())[..5].iter());
        let mut decoder = Decoder::new();
        decoder.expect(ResponseKind::Echo(b'o'));
        assert_eq!(decoder.push(&bytes), Some(Response::Echo(b'o')));
        decoder.expect(ResponseKind::Event);
        assert_eq!(
            decoder.push(&record_bytes(&sample())[5..]),
            Some(Response::Event(sample()))
        );
    }

    #[test]
    fn answers_only_once_per_expectation() {
        let mut decoder = Decoder::new();
        decoder.expect(ResponseKind::Echo(b'a'));
        assert_eq!(decoder.push(b"a"), Some(Response::Echo(b'a')));
        assert_eq!(decoder.push(b"a"), None);
        assert_eq!(decoder.skipped(), 1);
    }

    #[test]
    fn empty_record_reports_no_event() {
        let record = EventRecord {
            sequence: 0,
            ..sample()
        };
        assert!(!record.is_event());
        assert!(sample().is_event());
    }
}
