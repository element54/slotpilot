//! A fake USB box for tests: answers requests as the firmware does,
//! without USB. Outside this crate it needs the `fake` feature.

use std::collections::VecDeque;
use std::io::{self, ErrorKind};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::Transport;
use super::protocol::{Record, poll_answer};

/// All inputs open: nothing is active on an active-low input.
pub const IDLE: u16 = u16::MAX;

/// Clock ticks the fake box advances per poll (about 1 ms).
pub const TICKS_PER_POLL: u32 = 47;

pub struct FakeBoxState {
    /// Code answered to the kind request.
    pub kind: u8,
    /// Firmware type and version answered to the version request.
    pub firmware: (u8, u8),
    /// Box number answered to the box number request.
    pub box_number: u8,
    /// No answers at all, like an unplugged box.
    pub unplugged: bool,
    /// Box time in ticks; advances by [`TICKS_PER_POLL`] per poll.
    pub now: u32,
    /// Current input state.
    pub inputs: u16,
    /// Buffered events.
    pub buffer: VecDeque<Record>,
    /// Most event records in one poll answer.
    pub max_records: usize,
    /// Sequence numbers to skip before the next event, like events the
    /// box dropped.
    pub skip: u8,
    /// Requests received, in order.
    pub requests: Vec<Vec<u8>>,
    /// Output masks received with polls, in order.
    pub outputs: Vec<u16>,
    /// Poll answers end without the record of the current time, as if
    /// events were always left in the buffer.
    pub without_time: bool,
    /// Every poll answered: when, and the box time it answered with if
    /// the answer ended with the record of the current time.
    pub polls: Vec<(Instant, Option<u32>)>,
    /// The next this many polls are answered too late: the transfer times
    /// out, and the answer stays in the box's endpoint, where the next
    /// transfer reads it instead of its own, which stays in turn.
    pub late: usize,
    /// Answers left in the endpoint, oldest first.
    left: VecDeque<Vec<u8>>,
    sequence: u8,
}

impl FakeBoxState {
    /// Buffers an event that sets the inputs to `inputs` now.
    pub fn event(&mut self, inputs: u16) {
        for _ in 0..=self.skip {
            self.sequence = if self.sequence == 255 {
                1
            } else {
                self.sequence + 1
            };
        }
        self.skip = 0;
        self.buffer.push_back(Record {
            sequence: self.sequence,
            digital: 0,
            inputs,
            time: self.now,
        });
    }

    /// The command bytes of the requests received, in order.
    pub fn commands(&self) -> Vec<u8> {
        self.requests.iter().map(|request| request[0]).collect()
    }

    fn answer(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
        self.requests.push(request.to_vec());
        if self.unplugged {
            return Err(ErrorKind::TimedOut.into());
        }
        Ok(match request[0] {
            0x00 => vec![0x00, 0x00, self.firmware.1, self.firmware.0],
            b'B' => vec![b'B', self.kind],
            b'E' => vec![b'E', self.box_number],
            b'?' | b'C' => vec![request[0]],
            b'>' => {
                let mask = request[1..]
                    .iter()
                    .rev()
                    .fold(0u16, |mask, byte| mask << 8 | u16::from(*byte));
                self.outputs.push(mask);
                self.now = self.now.wrapping_add(TICKS_PER_POLL);
                let mut records = Vec::new();
                while records.len() < self.max_records
                    && let Some(record) = self.buffer.pop_front()
                {
                    self.inputs = record.inputs;
                    records.push(record);
                }
                let time = (self.buffer.is_empty() && !self.without_time).then_some(self.now);
                self.polls.push((Instant::now(), time));
                if time.is_some() {
                    records.push(Record {
                        sequence: 0,
                        digital: 0,
                        inputs: self.inputs,
                        time: self.now,
                    });
                }
                self.left.push_back(poll_answer(&records));
                if self.late > 0 {
                    self.late -= 1;
                    return Err(ErrorKind::TimedOut.into());
                }
                self.left.pop_front().expect("just left")
            }
            // The firmware ignores what it does not know.
            _ => return Err(ErrorKind::TimedOut.into()),
        })
    }
}

/// The transport end of a fake box; the state stays with the test.
pub struct FakeBox(pub Arc<Mutex<FakeBoxState>>);

impl FakeBox {
    /// An 8-input, 8-output box with firmware 3.10 and box number 1, all
    /// inputs open.
    pub fn new() -> (FakeBox, Arc<Mutex<FakeBoxState>>) {
        let state = Arc::new(Mutex::new(FakeBoxState {
            kind: 1,
            firmware: (3, 10),
            box_number: 1,
            unplugged: false,
            now: 10_000,
            inputs: IDLE,
            buffer: VecDeque::new(),
            max_records: 6,
            skip: 0,
            requests: Vec::new(),
            outputs: Vec::new(),
            without_time: false,
            polls: Vec::new(),
            late: 0,
            left: VecDeque::new(),
            sequence: 0,
        }));
        (FakeBox(state.clone()), state)
    }
}

impl Transport for FakeBox {
    fn transfer(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
        self.0.lock().unwrap().answer(request)
    }

    fn drain(&mut self) -> usize {
        self.0
            .lock()
            .unwrap()
            .left
            .drain(..)
            .map(|answer| answer.len())
            .sum()
    }
}
