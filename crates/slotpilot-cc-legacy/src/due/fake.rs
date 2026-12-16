//! A fake controller for tests: answers commands like the firmware does,
//! over an in-memory byte stream. Outside this crate it needs the `fake`
//! feature.

use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::protocol::EventRecord;
use super::protocol::record_bytes;

/// All inputs open: nothing is active on an active-low input.
pub const IDLE: u64 = u64::MAX;

pub struct FakeState {
    /// Bytes answered to the board request.
    pub board: [u8; 2],
    /// Board requests ignored before answering, like a board starting up.
    pub ignore_board_requests: usize,
    /// No answers at all, like an unplugged board.
    pub unplugged: bool,
    /// No answer to the version request.
    pub without_version: bool,
    /// Controller time in ticks (milliseconds); advances by one per poll,
    /// or as the host's clock does with `real_time`.
    pub now: u32,
    /// How far the host's clock is counted into `now`; `None`: `now` counts
    /// polls. Needed where the clocks of several devices are compared,
    /// since each is polled as often as its thread gets to run.
    pub real_time: Option<Instant>,
    /// Current input state.
    pub inputs: u64,
    /// Buffered events: time and input state after the event.
    pub buffer: VecDeque<(u32, u64)>,
    /// Bytes sent before every answer, e.g. line noise.
    pub noise: Vec<u8>,
    /// Most bytes returned by one read.
    pub chunk: usize,
    /// Command letters received, in order.
    pub commands: Vec<u8>,
    /// Output masks received, in order.
    pub outputs: Vec<u16>,
    /// Parameter of the last chaos logic command.
    pub chaos_logic: Option<u8>,
    /// Every poll answered: when, and the controller time it answered.
    pub polls: Vec<(Instant, u32)>,
    /// The answer to the next poll that fetches an event comes this late,
    /// and everything sent after it with it, like a stalled USB link.
    pub late_event: Option<Duration>,
    /// Nothing can be read before this.
    held_until: Option<Instant>,
    sequence: u8,
    received: Vec<u8>,
    sending: VecDeque<u8>,
}

impl FakeState {
    /// Buffers an event that sets the inputs to `inputs` now.
    pub fn event(&mut self, inputs: u64) {
        self.buffer.push_back((self.now, inputs));
    }

    /// Moves the clock on for a poll.
    fn advance(&mut self) {
        let ticks = match &mut self.real_time {
            None => 1,
            Some(counted) => {
                let ticks = counted.elapsed().as_millis();
                // What is left of a millisecond counts next time.
                *counted += Duration::from_millis(ticks as u64);
                ticks as u32
            }
        };
        self.now = self.now.wrapping_add(ticks);
    }

    fn answer(&mut self, bytes: &[u8]) {
        let noise = self.noise.clone();
        self.sending.extend(noise);
        self.sending.extend(bytes);
    }

    fn handle(&mut self, command: &[u8]) {
        let letter = command[0];
        self.commands.push(letter);
        if self.unplugged {
            return;
        }
        match letter {
            b'I' if self.ignore_board_requests > 0 => self.ignore_board_requests -= 1,
            b'I' => self.answer(&[b'I', self.board[0], self.board[1]]),
            b'0' if self.without_version => {}
            b'0' => self.answer(b"01.5"),
            b'a' | b'c' => self.answer(&[letter]),
            b'M' => {
                self.chaos_logic = Some(command[1]);
                self.answer(b"M");
            }
            b'o' => {
                self.outputs
                    .push(u16::from_le_bytes([command[1], command[2]]));
                self.answer(b"o");
            }
            b't' => {
                self.advance();
                self.polls.push((Instant::now(), self.now));
                let record = match self.buffer.pop_front() {
                    Some((at, inputs)) => {
                        if let Some(late) = self.late_event.take() {
                            self.held_until = Some(Instant::now() + late);
                        }
                        self.sequence = self.sequence.checked_add(1).unwrap_or(1);
                        self.inputs = inputs;
                        EventRecord {
                            sequence: self.sequence,
                            lost: 0,
                            polled_at: self.now,
                            happened_at: at,
                            inputs,
                        }
                    }
                    None => EventRecord {
                        sequence: 0,
                        lost: 0,
                        polled_at: self.now,
                        happened_at: self.now,
                        inputs: self.inputs,
                    },
                };
                self.answer(&record_bytes(&record));
            }
            _ => {}
        }
    }
}

/// The byte stream end of a [`FakeState`].
pub struct FakeBoard(pub Arc<Mutex<FakeState>>);

impl FakeBoard {
    /// A board with 32 inputs and 15 outputs, all inputs open.
    pub fn new() -> (FakeBoard, Arc<Mutex<FakeState>>) {
        let state = Arc::new(Mutex::new(FakeState {
            board: [0x0F, 0x0F],
            ignore_board_requests: 0,
            unplugged: false,
            without_version: false,
            now: 1_000,
            real_time: None,
            inputs: IDLE,
            buffer: VecDeque::new(),
            noise: Vec::new(),
            chunk: 64,
            commands: Vec::new(),
            outputs: Vec::new(),
            chaos_logic: None,
            polls: Vec::new(),
            late_event: None,
            held_until: None,
            sequence: 0,
            received: Vec::new(),
            sending: VecDeque::new(),
        }));
        (FakeBoard(state.clone()), state)
    }
}

impl Write for FakeBoard {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut state = self.0.lock().unwrap();
        state.received.extend_from_slice(bytes);
        while let Some(&letter) = state.received.first() {
            let len = 1 + match letter {
                b'o' => 3,
                b'c' => 2,
                b'M' => 1,
                _ => 0,
            };
            if state.received.len() < len {
                break;
            }
            let command: Vec<u8> = state.received.drain(..len).collect();
            state.handle(&command);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for FakeBoard {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut state = self.0.lock().unwrap();
        let held = state.held_until.is_some_and(|until| Instant::now() < until);
        if held || state.sending.is_empty() {
            drop(state);
            thread::sleep(Duration::from_millis(1));
            return Err(ErrorKind::TimedOut.into());
        }
        let n = buffer.len().min(state.chunk).min(state.sending.len());
        for (slot, byte) in buffer.iter_mut().zip(state.sending.drain(..n)) {
            *slot = byte;
        }
        Ok(n)
    }
}
