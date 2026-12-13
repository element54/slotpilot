//! A fake LED controller on an in-memory port: a plain Adalight box or a
//! WLED, which also changes its speed and tells its version. What is sent
//! at another speed than the board's is noise to it, as on a real one.

use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::sync::{Arc, Mutex};

use slotpilot_core::LockExt;

use crate::{Port, wled};

/// The controller behind the port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// The speed it listens at.
    pub baud: u32,
    /// It runs WLED rather than only taking frames.
    pub wled: bool,
    /// It has a pin to answer with.
    pub answers: bool,
    /// It still starts up: the first writes are lost.
    pub deaf_for: usize,
}

impl Board {
    /// A plain Adalight box at `baud`.
    pub fn plain(baud: u32) -> Board {
        Board {
            baud,
            wled: false,
            answers: false,
            deaf_for: 0,
        }
    }

    /// A WLED at `baud` now.
    pub fn wled(baud: u32) -> Board {
        Board {
            baud,
            wled: true,
            answers: true,
            deaf_for: 0,
        }
    }
}

/// Where the board is in reading a frame.
#[derive(Debug, Default)]
enum Reading {
    #[default]
    Idle,
    Header(Vec<u8>),
    Leds {
        count: usize,
        bytes: Vec<u8>,
    },
}

/// What the fake saw and how it behaves; shared with the test.
#[derive(Debug)]
pub struct FakeState {
    pub board: Board,
    /// The speed of the port.
    pub baud: u32,
    /// Every speed the port was set to.
    pub speeds: Vec<u32>,
    /// The LEDs' colours of every whole frame, as they came.
    pub frames: Vec<Vec<[u8; 3]>>,
    /// Unplugged: reading and writing fail.
    pub unplugged: bool,
    /// Nothing is taken any more, as if the device hung.
    pub stuck: bool,
    /// The port was closed.
    pub closed: bool,
    reading: Reading,
    answer: VecDeque<u8>,
}

impl FakeState {
    fn take(&mut self, byte: u8) {
        self.reading = match std::mem::take(&mut self.reading) {
            Reading::Idle => {
                if self.board.wled {
                    self.command(byte);
                }
                if byte == b'A' {
                    Reading::Header(vec![byte])
                } else {
                    Reading::Idle
                }
            }
            Reading::Header(mut header) => {
                header.push(byte);
                match header[..] {
                    [b'A', b'd'] | [b'A', b'd', b'a'] | [b'A', b'd', b'a', _] => {
                        Reading::Header(header)
                    }
                    [b'A', b'd', b'a', _, _] => Reading::Header(header),
                    [b'A', b'd', b'a', hi, lo, check] if check == hi ^ lo ^ 0x55 => Reading::Leds {
                        count: usize::from(u16::from_be_bytes([hi, lo])) + 1,
                        bytes: Vec::new(),
                    },
                    _ => Reading::Idle,
                }
            }
            Reading::Leds { count, mut bytes } => {
                bytes.push(byte);
                if bytes.len() < 3 * count {
                    Reading::Leds { count, bytes }
                } else {
                    let frame = bytes.chunks(3).map(|led| [led[0], led[1], led[2]]);
                    self.frames.push(frame.collect());
                    Reading::Idle
                }
            }
        };
    }

    /// A command byte of WLED.
    fn command(&mut self, byte: u8) {
        if byte == b'v' && self.board.answers {
            self.answer.extend(b"WLED 0.15.0\r\n");
        }
        if let Some((baud, _)) = wled::SPEEDS.iter().find(|(_, command)| *command == byte) {
            self.board.baud = *baud;
        }
    }
}

/// The port to a fake LED controller.
pub struct FakePort(Arc<Mutex<FakeState>>);

impl FakePort {
    /// A port at 115200 baud to `board`, and what it sees.
    pub fn new(board: Board) -> (FakePort, Arc<Mutex<FakeState>>) {
        let state = Arc::new(Mutex::new(FakeState {
            board,
            baud: 115_200,
            speeds: Vec::new(),
            frames: Vec::new(),
            unplugged: false,
            stuck: false,
            closed: false,
            reading: Reading::Idle,
            answer: VecDeque::new(),
        }));
        (FakePort(state.clone()), state)
    }

    /// The port to the board of `state` opened again.
    pub fn reopened(state: &Arc<Mutex<FakeState>>, baud: u32) -> FakePort {
        let mut inner = state.lock_or_recover();
        inner.closed = false;
        inner.unplugged = false;
        inner.baud = baud;
        FakePort(state.clone())
    }
}

impl Drop for FakePort {
    fn drop(&mut self) {
        self.0.lock_or_recover().closed = true;
    }
}

fn gone() -> io::Error {
    io::Error::new(ErrorKind::NotConnected, "unplugged")
}

impl Read for FakePort {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut state = self.0.lock_or_recover();
        if state.unplugged {
            return Err(gone());
        }
        if state.answer.is_empty() {
            return Err(ErrorKind::TimedOut.into());
        }
        state.answer.read(buffer)
    }
}

impl Write for FakePort {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut state = self.0.lock_or_recover();
        if state.unplugged {
            return Err(gone());
        }
        if state.stuck {
            return Err(ErrorKind::TimedOut.into());
        }
        if state.board.deaf_for > 0 {
            state.board.deaf_for -= 1;
            return Ok(bytes.len());
        }
        // A board hears bytes at its own speed; else as many of noise.
        for byte in bytes {
            let heard = if state.baud == state.board.baud {
                *byte
            } else {
                0x80
            };
            state.take(heard);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.0.lock_or_recover().unplugged {
            return Err(gone());
        }
        Ok(())
    }
}

impl Port for FakePort {
    fn set_baud(&mut self, baud: u32) -> io::Result<()> {
        let mut state = self.0.lock_or_recover();
        state.baud = baud;
        state.speeds.push(baud);
        Ok(())
    }
}
