//! The commands SlotPilot sends to the box, and the [`Parser`] that reads
//! its messages from the byte stream. No I/O.

/// The most inputs and relays a box is taken to have.
pub const MAX_PINS: u8 = 8;

/// The most reds of a start light.
pub const MAX_LIGHT: u8 = 5;

/// The longest message kept in one piece.
pub const MAX_MESSAGE: usize = 256;

const END: u8 = b';';

/// A command to the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Info,
    /// One relay (from 1) for `RelayVariant::Standard`.
    Relay {
        number: u8,
        on: bool,
    },
    /// One relay (from 1) for `RelayVariant::Classic`.
    RelayOn(u8),
    AllOff,
    /// This many reds on the start light.
    Light(u8),
}

impl Command {
    /// Appends the command to `bytes`.
    pub fn encode(self, bytes: &mut Vec<u8>) {
        let text = match self {
            Command::Info => "GI".to_owned(),
            Command::Relay { number, on } => format!("B{number}{}", u8::from(on)),
            Command::RelayOn(number) => format!("B{number}"),
            Command::AllOff => "B0".to_owned(),
            Command::Light(reds) => format!("A{reds}"),
        };
        bytes.extend_from_slice(text.as_bytes());
        bytes.push(END);
    }
}

/// `commands` in one piece.
pub fn encode(commands: &[Command]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for command in commands {
        command.encode(&mut bytes);
    }
    bytes
}

/// A message from the box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Inputs(u8),
    Status(Status),
    Ok,
    Refused,
    /// A pass on `input` (1 to [`MAX_PINS`]), with its stamp.
    Pass {
        input: u8,
        at: u32,
    },
    Alive {
        at: u32,
    },
    /// Anything else, unabridged. One longer than [`MAX_MESSAGE`] comes in
    /// several pieces.
    Unknown(Vec<u8>),
}

/// What [`BoxInfo`](crate::host::BoxInfo) is made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub relays: u8,
    pub chaos: u8,
    pub bridge: u8,
}

/// Cuts the byte stream into messages, however the reads split it. What it
/// cannot read becomes [`Message::Unknown`] and does not spoil the message
/// after it.
#[derive(Debug, Default)]
pub struct Parser {
    /// The message begun, at most [`MAX_MESSAGE`] bytes.
    begun: Vec<u8>,
    /// The message begun was too long: a part of it was handed out
    /// already, and the rest is no message of its own.
    overlong: bool,
}

impl Parser {
    pub fn new() -> Parser {
        Parser::default()
    }

    /// Takes in `bytes` and returns the messages they complete.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Message> {
        let mut messages = Vec::new();
        for &byte in bytes {
            match byte {
                END => {
                    let text = std::mem::take(&mut self.begun);
                    let rest = std::mem::take(&mut self.overlong);
                    if !rest {
                        messages.push(parse(text));
                    } else if !text.is_empty() {
                        messages.push(Message::Unknown(text));
                    }
                }
                b'\r' | b'\n' => {
                    self.overlong = false;
                    if !self.begun.is_empty() {
                        messages.push(Message::Unknown(std::mem::take(&mut self.begun)));
                    }
                }
                byte => {
                    self.begun.push(byte);
                    if self.begun.len() == MAX_MESSAGE {
                        messages.push(Message::Unknown(std::mem::take(&mut self.begun)));
                        self.overlong = true;
                    }
                }
            }
        }
        messages
    }
}

/// The message `text`, known or not.
fn parse(text: Vec<u8>) -> Message {
    std::str::from_utf8(&text)
        .ok()
        .and_then(known)
        .unwrap_or(Message::Unknown(text))
}

/// The message `text` if it is a known one.
fn known(text: &str) -> Option<Message> {
    match text {
        "OK" => return Some(Message::Ok),
        "ERR" => return Some(Message::Refused),
        _ => {}
    }
    if let Some(count) = text.strip_prefix("IN=") {
        return Some(Message::Inputs(number(count)?));
    }
    if let Some(status) = text.strip_prefix("BR=") {
        let (relays, rest) = status.split_once('C')?;
        let (chaos, bridge) = rest.split_once('X')?;
        return Some(Message::Status(Status {
            relays: number(relays)?,
            chaos: number(chaos)?,
            bridge: number(bridge)?,
        }));
    }
    if let Some(alive) = text.strip_prefix('H') {
        let at = time(alive.strip_prefix(':').unwrap_or(alive))?;
        return Some(Message::Alive { at });
    }
    let pass = text.strip_prefix('S')?;
    let input = number(pass.get(..1)?)?;
    if !(1..=MAX_PINS).contains(&input) {
        return None;
    }
    Some(Message::Pass {
        input,
        at: time(&pass[1..])?,
    })
}

/// `text` as a number, if it is one.
fn number(text: &str) -> Option<u8> {
    // `parse` alone would take a sign too.
    let digits = text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

/// `text` as a stamp, if it is one.
fn time(text: &str) -> Option<u32> {
    let digits = text.len() == 8 && text.bytes().all(|byte| byte.is_ascii_hexdigit());
    digits.then(|| u32::from_str_radix(text, 16).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8]) -> Vec<Message> {
        Parser::new().push(bytes)
    }

    fn unknown(text: &[u8]) -> Message {
        Message::Unknown(text.to_vec())
    }

    const STREAM: &[u8] = b"IN=8;BR=6C0X1;OK;\r\nS30000C350;H:0000C738;\nH0000CB20;ERR;what?;";

    fn stream() -> Vec<Message> {
        vec![
            Message::Inputs(8),
            Message::Status(Status {
                relays: 6,
                chaos: 0,
                bridge: 1,
            }),
            Message::Ok,
            Message::Pass {
                input: 3,
                at: 50_000,
            },
            Message::Alive { at: 51_000 },
            Message::Alive { at: 52_000 },
            Message::Refused,
            unknown(b"what?"),
        ]
    }

    #[test]
    fn commands_are_written_one_after_the_other() {
        let commands = [
            Command::Info,
            Command::Relay {
                number: 1,
                on: true,
            },
            Command::Relay {
                number: 8,
                on: false,
            },
            Command::RelayOn(4),
            Command::AllOff,
            Command::Light(5),
            Command::Light(0),
        ];
        assert_eq!(encode(&commands), b"GI;B11;B80;B4;B0;A5;A0;");
        assert_eq!(encode(&[]), b"");
    }

    #[test]
    fn several_messages_come_in_one_read() {
        assert_eq!(read(STREAM), stream());
    }

    #[test]
    fn messages_may_be_split_anywhere() {
        for cut in 0..=STREAM.len() {
            let mut parser = Parser::new();
            let mut messages = parser.push(&STREAM[..cut]);
            messages.extend(parser.push(&STREAM[cut..]));
            assert_eq!(messages, stream(), "cut at {cut}");
        }
        let mut parser = Parser::new();
        let bytewise: Vec<Message> = STREAM
            .iter()
            .flat_map(|byte| parser.push(&[*byte]))
            .collect();
        assert_eq!(bytewise, stream());
    }

    #[test]
    fn a_message_cut_short_waits_for_its_end() {
        let mut parser = Parser::new();
        assert_eq!(parser.push(b"S10000C3"), vec![]);
        assert_eq!(parser.push(b""), vec![]);
        assert_eq!(
            parser.push(b"50;"),
            vec![Message::Pass {
                input: 1,
                at: 50_000
            }]
        );
    }

    #[test]
    fn a_line_of_text_does_not_spoil_the_next_message() {
        assert_eq!(
            read(b"hello there\r\nIN=4;"),
            vec![unknown(b"hello there"), Message::Inputs(4)]
        );
    }

    #[test]
    fn the_whole_clock_is_read() {
        assert_eq!(
            read(b"H:FFFFFFFF;S8ffffffff;"),
            vec![
                Message::Alive { at: u32::MAX },
                Message::Pass {
                    input: 8,
                    at: u32::MAX
                }
            ]
        );
    }

    #[test]
    fn what_does_not_fit_is_handed_on_unabridged() {
        for text in [
            "",
            "S",
            "S1",
            "S10000C35",
            "S10000C3500",
            "S10000G350",
            "S1+000C350",
            "S00000C350",
            "S90000C350",
            "Sä0000C350",
            "H",
            "H:",
            "H:0000C35",
            "H::0000C350",
            "H:0000 350",
            "IN=",
            "IN=256",
            "IN=-1",
            "IN=+8",
            "BR=8",
            "BR=8C0",
            "BR=8X0C0",
            "BR=300C0X0",
            "BR=8C0X",
            "OK2",
            "ok",
        ] {
            assert_eq!(
                read(format!("{text};OK;").as_bytes()),
                vec![unknown(text.as_bytes()), Message::Ok],
                "{text}"
            );
        }
        assert_eq!(read(b"\xff\x00S;"), vec![unknown(b"\xff\x00S")]);
    }

    #[test]
    fn garbage_without_an_end_stays_bounded() {
        let mut parser = Parser::new();
        let garbage = vec![b'x'; 10 * MAX_MESSAGE + 5];
        let pieces = parser.push(&garbage);
        assert_eq!(pieces.len(), 10);
        assert!(parser.begun.len() < MAX_MESSAGE);
        // What follows it up to its end belongs to it, also if it looks
        // like a message.
        let rest = parser.push(b"\xfe;OK;");
        assert_eq!(rest, vec![unknown(b"xxxxx\xfe"), Message::Ok]);
        // Nothing of it was lost.
        let kept: usize = pieces
            .iter()
            .map(|piece| match piece {
                Message::Unknown(text) => text.len(),
                other => panic!("{other:?}"),
            })
            .sum();
        assert_eq!(kept + 5, garbage.len());
    }

    #[test]
    fn the_rest_of_an_overlong_message_is_no_message() {
        let mut parser = Parser::new();
        parser.push(&[b'x'; MAX_MESSAGE]);
        assert_eq!(
            parser.push(b"S10000C350;S10000C350;"),
            vec![
                unknown(b"S10000C350"),
                Message::Pass {
                    input: 1,
                    at: 50_000
                }
            ]
        );
        // Ended right after a piece, there is no rest.
        parser.push(&[b'x'; MAX_MESSAGE]);
        assert_eq!(parser.push(b";OK;"), vec![Message::Ok]);
    }
}
