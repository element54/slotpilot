//! The USB box's protocol, without any I/O.
//!
//! The host writes a request to the interrupt endpoint [`ENDPOINT_OUT`] and reads
//! the answer, at most [`MAX_PACKET`] bytes, from [`ENDPOINT_IN`]; the box
//! never sends on its own. A request starts with a command byte and every
//! answer with an echo of it. Multi-byte values are little-endian.

use slotpilot_cc_wiring::tracker::Sample;

/// The box's USB vendor id.
pub const VENDOR_ID: u16 = 0x04d8;
/// The box's USB product id.
pub const PRODUCT_ID: u16 = 0x0f01;
/// Interrupt endpoint for requests.
pub const ENDPOINT_OUT: u8 = 0x01;
/// Interrupt endpoint for answers.
pub const ENDPOINT_IN: u8 = 0x81;
/// Largest answer.
pub const MAX_PACKET: usize = 64;
/// Clock ticks per second of the box's timestamps (48 MHz / 1024).
pub const TICKS_PER_SECOND: u32 = 46_875;

/// Bytes in an event record of a poll answer.
const RECORD_LEN: usize = 8;

/// A command the connector sends to the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Ask for the firmware's type and version.
    Version,
    /// Ask which kind of box this is.
    Kind,
    /// Ask for the box number set with the firmware loader.
    BoxNumber,
    /// Turn reading digital (infrared) car ids off on every input: all
    /// inputs are plain analog inputs. `wide` for firmware that takes a
    /// 16-bit mask.
    NoDigitalInputs { wide: bool },
    /// Set the operating mode; 0 is analog only.
    Mode(u8),
    /// Set the outputs and fetch buffered input events: bit `n - 1` of the
    /// mask switches output `n` on; `bytes` is the number of output bytes
    /// the box takes.
    Poll { outputs: u16, bytes: usize },
}

impl Command {
    /// The request bytes for this command.
    pub fn encode(self) -> Vec<u8> {
        match self {
            Command::Version => vec![0x00],
            Command::Kind => vec![b'B'],
            Command::BoxNumber => vec![b'E'],
            Command::NoDigitalInputs { wide: false } => vec![b'?', 0],
            Command::NoDigitalInputs { wide: true } => vec![b'?', 0, 0],
            Command::Mode(mode) => vec![b'C', mode],
            Command::Poll { outputs, bytes } => {
                let mut request = vec![b'>'];
                request.extend(outputs.to_le_bytes().iter().take(bytes));
                request
            }
        }
    }

    /// The command byte the answer echoes.
    pub fn echo(self) -> u8 {
        self.encode()[0]
    }
}

/// The kind of box, as it reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 8 inputs and 8 outputs, also with one relay or two optocouplers
    /// built in.
    Inputs8Outputs8,
    /// 16 inputs, no outputs.
    Inputs16,
    /// 12 inputs and 4 outputs, with relays (relay card).
    RelayCard12Outputs4,
    /// 16 outputs, no inputs.
    Outputs16,
    /// 12 inputs and 4 outputs.
    Inputs12Outputs4,
    /// A device this connector does not drive, by its code.
    Unknown(u8),
}

impl Kind {
    /// The kind for the code the box answers to [`Command::Kind`].
    pub fn from_code(code: u8) -> Kind {
        match code {
            1 => Kind::Inputs8Outputs8,
            5 => Kind::Inputs16,
            9 => Kind::RelayCard12Outputs4,
            10 => Kind::Outputs16,
            11 => Kind::Inputs12Outputs4,
            other => Kind::Unknown(other),
        }
    }

    /// Number of inputs; input `n` is bit `n - 1` of the input state.
    pub fn inputs(self) -> u8 {
        match self {
            Kind::Inputs8Outputs8 => 8,
            Kind::Inputs16 => 16,
            Kind::RelayCard12Outputs4 | Kind::Inputs12Outputs4 => 12,
            Kind::Outputs16 | Kind::Unknown(_) => 0,
        }
    }

    /// Number of outputs; output `n` is bit `n - 1` of the output mask.
    pub fn outputs(self) -> u8 {
        match self {
            Kind::Inputs8Outputs8 => 8,
            Kind::Outputs16 => 16,
            Kind::RelayCard12Outputs4 | Kind::Inputs12Outputs4 => 4,
            Kind::Inputs16 | Kind::Unknown(_) => 0,
        }
    }

    /// Bytes of outputs in a poll request.
    pub fn output_bytes(self) -> usize {
        if self.outputs() > 8 { 2 } else { 1 }
    }
}

/// The firmware's type and version, e.g. 3.10.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    pub firmware_type: u8,
    pub version: u8,
}

impl Version {
    /// Whether the firmware knows its box number.
    pub fn has_box_number(self) -> bool {
        self.version >= 6
    }

    /// Whether the firmware takes a 16-bit mask of digital inputs.
    pub fn wide_digital_mask(self) -> bool {
        self.version >= 12
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}", self.firmware_type, self.version)
    }
}

/// One record of a poll answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    /// Counts 1 to 255, then 1 again; 0 marks the record that only tells
    /// the current time and inputs, after all buffered events.
    pub sequence: u8,
    /// For a digital (infrared) sensor: input in the upper four bits, car
    /// id in the lower four; 0 for an analog event.
    pub digital: u8,
    /// State of all inputs: input `n` is bit `n - 1`.
    pub inputs: u16,
    /// Box clock in ticks of [`TICKS_PER_SECOND`].
    pub time: u32,
}

impl Record {
    /// Whether this record reports an input change.
    pub fn is_event(&self) -> bool {
        self.sequence != 0
    }

    /// The record as a sample for the tracker: an event's time is both
    /// when it happened and the box clock it was read at.
    pub fn sample(&self, lost: u8) -> Sample {
        Sample {
            polled_at: self.time,
            happened_at: self.time,
            inputs: u128::from(self.inputs),
            event: self.is_event(),
            lost,
        }
    }

    fn parse(bytes: &[u8; RECORD_LEN]) -> Record {
        Record {
            sequence: bytes[0],
            digital: bytes[1],
            inputs: u16::from_le_bytes([bytes[2], bytes[3]]),
            time: u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
        }
    }

    /// The bytes of this record in a poll answer.
    pub fn encode(&self) -> [u8; RECORD_LEN] {
        let mut bytes = [0; RECORD_LEN];
        bytes[0] = self.sequence;
        bytes[1] = self.digital;
        bytes[2..4].copy_from_slice(&self.inputs.to_le_bytes());
        bytes[4..].copy_from_slice(&self.time.to_le_bytes());
        bytes
    }
}

/// Why an answer could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerError {
    /// The answer does not start with the echo of the command.
    WrongEcho { expected: u8, answer: Vec<u8> },
    /// The answer is shorter than the command's answer must be.
    TooShort { answer: Vec<u8> },
}

impl std::fmt::Display for AnswerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AnswerError::WrongEcho { expected, answer } => {
                write!(
                    f,
                    "expected an answer to {expected:#04x}, got {answer:02x?}"
                )
            }
            AnswerError::TooShort { answer } => write!(f, "answer too short: {answer:02x?}"),
        }
    }
}

impl std::error::Error for AnswerError {}

/// Checks the echo and that the answer has at least `len` bytes.
fn checked(command: Command, answer: &[u8], len: usize) -> Result<&[u8], AnswerError> {
    match answer.first() {
        Some(&echo) if echo == command.echo() => {}
        _ => {
            return Err(AnswerError::WrongEcho {
                expected: command.echo(),
                answer: answer.to_vec(),
            });
        }
    }
    if answer.len() < len {
        return Err(AnswerError::TooShort {
            answer: answer.to_vec(),
        });
    }
    Ok(answer)
}

/// Reads the answer to [`Command::Version`].
pub fn parse_version(answer: &[u8]) -> Result<Version, AnswerError> {
    let answer = checked(Command::Version, answer, 4)?;
    Ok(Version {
        firmware_type: answer[3],
        version: answer[2],
    })
}

/// Reads the answer to [`Command::Kind`].
pub fn parse_kind(answer: &[u8]) -> Result<Kind, AnswerError> {
    let answer = checked(Command::Kind, answer, 2)?;
    Ok(Kind::from_code(answer[1]))
}

/// Reads the answer to [`Command::BoxNumber`].
pub fn parse_box_number(answer: &[u8]) -> Result<u8, AnswerError> {
    let answer = checked(Command::BoxNumber, answer, 2)?;
    Ok(answer[1])
}

/// Checks the answer of a command that is answered by its echo only.
pub fn parse_echo(command: Command, answer: &[u8]) -> Result<(), AnswerError> {
    checked(command, answer, 1).map(|_| ())
}

/// Reads the records of a poll answer; trailing bytes that make no whole
/// record are ignored.
pub fn parse_poll(answer: &[u8]) -> Result<Vec<Record>, AnswerError> {
    let answer = checked(
        Command::Poll {
            outputs: 0,
            bytes: 0,
        },
        answer,
        1,
    )?;
    Ok(answer[1..]
        .as_chunks::<RECORD_LEN>()
        .0
        .iter()
        .map(Record::parse)
        .collect())
}

/// The bytes of a poll answer with `records`.
pub fn poll_answer(records: &[Record]) -> Vec<u8> {
    let mut answer = vec![b'>'];
    for record in records {
        answer.extend_from_slice(&record.encode());
    }
    answer
}

/// Follows the sequence numbers of event records to count events the box
/// dropped.
#[derive(Debug, Clone, Default)]
pub struct Sequence {
    last: Option<u8>,
}

impl Sequence {
    /// Takes in an event's sequence number and returns how many numbers
    /// were skipped since the last one.
    pub fn next(&mut self, sequence: u8) -> u8 {
        let skipped = match self.last {
            None => 0,
            Some(last) => {
                let expected = if last == 255 { 1 } else { last + 1 };
                // Numbers run 1..=255; 0 is never an event.
                ((u16::from(sequence) + 255 - u16::from(expected)) % 255) as u8
            }
        };
        self.last = Some(sequence);
        skipped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_encode_as_the_box_expects() {
        assert_eq!(Command::Version.encode(), [0x00]);
        assert_eq!(Command::Kind.encode(), b"B");
        assert_eq!(Command::BoxNumber.encode(), b"E");
        assert_eq!(Command::NoDigitalInputs { wide: false }.encode(), [b'?', 0]);
        assert_eq!(
            Command::NoDigitalInputs { wide: true }.encode(),
            [b'?', 0, 0]
        );
        assert_eq!(Command::Mode(0).encode(), [b'C', 0]);
    }

    #[test]
    fn a_poll_carries_as_many_output_bytes_as_the_box_takes() {
        let poll = |bytes| Command::Poll {
            outputs: 0x1281,
            bytes,
        };
        assert_eq!(poll(1).encode(), [b'>', 0x81]);
        assert_eq!(poll(2).encode(), [b'>', 0x81, 0x12]);
        assert_eq!(poll(0).echo(), b'>');
    }

    #[test]
    fn kinds_know_their_inputs_and_outputs() {
        let shape = |code| {
            let kind = Kind::from_code(code);
            (kind.inputs(), kind.outputs(), kind.output_bytes())
        };
        assert_eq!(shape(1), (8, 8, 1));
        assert_eq!(shape(5), (16, 0, 1));
        assert_eq!(shape(9), (12, 4, 1));
        assert_eq!(shape(10), (0, 16, 2));
        assert_eq!(shape(11), (12, 4, 1));
        assert_eq!(Kind::from_code(15), Kind::Unknown(15));
    }

    #[test]
    fn reads_version_kind_and_box_number() {
        let version = parse_version(&[0x00, 0x00, 10, 3]).unwrap();
        assert_eq!(version.to_string(), "3.10");
        assert!(version.has_box_number());
        assert!(!version.wide_digital_mask());
        assert_eq!(parse_kind(b"B\x0b"), Ok(Kind::Inputs12Outputs4));
        assert_eq!(parse_box_number(b"E\x02"), Ok(2));
    }

    #[test]
    fn refuses_answers_to_another_command_or_too_short() {
        assert_eq!(
            parse_kind(b"E\x01"),
            Err(AnswerError::WrongEcho {
                expected: b'B',
                answer: b"E\x01".to_vec()
            })
        );
        assert!(matches!(
            parse_version(&[0x00, 0x00]),
            Err(AnswerError::TooShort { .. })
        ));
        assert!(matches!(
            parse_kind(b""),
            Err(AnswerError::WrongEcho { .. })
        ));
        assert_eq!(parse_echo(Command::Mode(0), b"C"), Ok(()));
    }

    #[test]
    fn a_poll_answer_holds_records_of_eight_bytes() {
        let answer = [
            b'>', 7, 0, 0xFE, 0x00, 0x10, 0x20, 0x30, 0x40, //
            0, 0, 0xFF, 0x00, 0x11, 0x20, 0x30, 0x40,
        ];
        assert_eq!(
            parse_poll(&answer),
            Ok(vec![
                Record {
                    sequence: 7,
                    digital: 0,
                    inputs: 0x00FE,
                    time: 0x4030_2010
                },
                Record {
                    sequence: 0,
                    digital: 0,
                    inputs: 0x00FF,
                    time: 0x4030_2011
                },
            ])
        );
        assert_eq!(poll_answer(&parse_poll(&answer).unwrap()), answer);
    }

    #[test]
    fn a_poll_answer_ignores_a_partial_record() {
        assert_eq!(parse_poll(&[b'>', 1, 0, 0, 0, 0, 0, 0]), Ok(vec![]));
    }

    #[test]
    fn records_become_samples_on_the_box_clock() {
        let record = Record {
            sequence: 3,
            digital: 0,
            inputs: 0xFFFE,
            time: 46_875,
        };
        assert_eq!(
            record.sample(2),
            Sample {
                polled_at: 46_875,
                happened_at: 46_875,
                inputs: 0xFFFE,
                event: true,
                lost: 2,
            }
        );
        let now = Record {
            sequence: 0,
            ..record
        };
        assert!(!now.sample(0).event);
    }

    #[test]
    fn counts_skipped_sequence_numbers() {
        let mut sequence = Sequence::default();
        assert_eq!(sequence.next(5), 0);
        assert_eq!(sequence.next(6), 0);
        assert_eq!(sequence.next(9), 2);
        assert_eq!(sequence.next(255), 245);
        // 255 is followed by 1, never by 0.
        assert_eq!(sequence.next(1), 0);
        let mut sequence = Sequence::default();
        sequence.next(254);
        assert_eq!(sequence.next(2), 2);
    }
}
