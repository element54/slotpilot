//! A fake box for tests, over an in-memory byte stream. It behaves as
//! SlotPilot assumes a real one does. Outside this crate it needs the
//! `fake` feature.

use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use slotpilot_core::LockExt;

use crate::outputs::RelayVariant;

/// What the box is, does and was told.
pub struct FakeState {
    pub inputs: u8,
    pub relays: u8,
    pub chaos: u8,
    pub bridge: u8,
    /// How it takes the switching of its relays; it refuses the other way.
    pub variant: RelayVariant,
    /// It says that it is alive once a second.
    pub alive: bool,
    /// It answers nothing and says nothing.
    pub silent: bool,
    /// It refuses this many of the next commands that switch something.
    pub refusing: usize,
    /// Its cable is pulled: reading and writing fail.
    pub unplugged: bool,
    /// Most bytes returned by one read.
    pub chunk: usize,
    /// The relays on: relay `n` is bit `n - 1`.
    pub relays_on: u16,
    /// Every state the relays had, in order.
    pub switched: Vec<u16>,
    /// The steps of the start light it was told, in order.
    pub lights: Vec<u8>,
    /// Every write that switched something, whole.
    pub writes: Vec<String>,
    /// How often it was asked how it stands.
    pub asked: usize,
    /// Its clock showed `clock.0` at host time `clock.1`.
    clock: (u32, Instant),
    alive_at: Instant,
    received: Vec<u8>,
    sending: VecDeque<u8>,
}

impl FakeState {
    /// What its clock shows now, in milliseconds.
    pub fn now(&self) -> u32 {
        let (shown, at) = self.clock;
        shown.wrapping_add(at.elapsed().as_millis() as u32)
    }

    /// Sets its clock; it runs on from there.
    pub fn set_clock(&mut self, shown: u32) {
        self.clock = (shown, Instant::now());
    }

    /// A car passes `input` now.
    pub fn pass(&mut self, input: u8) {
        self.pass_at(input, self.now());
    }

    /// A car passed `input` when its clock showed `at`.
    pub fn pass_at(&mut self, input: u8, at: u32) {
        self.say(&format!("S{input}{at:08X};"));
    }

    /// It sends `text` as it is.
    pub fn say(&mut self, text: &str) {
        if !self.silent {
            self.sending.extend(text.as_bytes());
        }
    }

    fn handle(&mut self, command: &str) {
        let number = |text: &str| text.parse::<u8>().ok();
        if command == "GI" {
            self.asked += 1;
            let status = format!(
                "IN={};BR={}C{}X{};OK;",
                self.inputs, self.relays, self.chaos, self.bridge
            );
            return self.say(&status);
        }
        if self.refusing > 0 {
            self.refusing -= 1;
            return self.say("ERR;");
        }
        if let Some(step) = command.strip_prefix('A').and_then(number) {
            self.lights.push(step);
            return self.say("OK;");
        }
        let bit = |relay: u8| 1u16 << (relay - 1);
        let on = match (self.variant, command.strip_prefix('B').and_then(number)) {
            (_, Some(0)) => Some(0),
            (RelayVariant::Classic, Some(relay)) if relay <= self.relays => {
                Some(self.relays_on | bit(relay))
            }
            (RelayVariant::Standard, Some(command))
                if (1..=self.relays).contains(&(command / 10)) =>
            {
                match command % 10 {
                    0 => Some(self.relays_on & !bit(command / 10)),
                    1 => Some(self.relays_on | bit(command / 10)),
                    _ => None,
                }
            }
            _ => None,
        };
        match on {
            Some(on) => {
                self.relays_on = on;
                self.switched.push(on);
                self.say("OK;");
            }
            None => self.say("ERR;"),
        }
    }
}

/// The byte stream end of a [`FakeState`].
pub struct FakeBox(pub Arc<Mutex<FakeState>>);

impl FakeBox {
    /// A box with 8 inputs and 8 relays, its first three relays on as
    /// another program left them, its clock at a minute.
    pub fn new() -> (FakeBox, Arc<Mutex<FakeState>>) {
        let now = Instant::now();
        let state = Arc::new(Mutex::new(FakeState {
            inputs: 8,
            relays: 8,
            chaos: 0,
            bridge: 0,
            variant: RelayVariant::Standard,
            alive: true,
            silent: false,
            refusing: 0,
            unplugged: false,
            chunk: 64,
            relays_on: 0b111,
            switched: Vec::new(),
            lights: Vec::new(),
            writes: Vec::new(),
            asked: 0,
            clock: (60_000, now),
            alive_at: now,
            received: Vec::new(),
            sending: VecDeque::new(),
        }));
        (FakeBox(state.clone()), state)
    }
}

fn unplugged() -> io::Error {
    io::Error::new(ErrorKind::BrokenPipe, "the cable is unplugged")
}

impl Write for FakeBox {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut state = self.0.lock_or_recover();
        if state.unplugged {
            return Err(unplugged());
        }
        if bytes != b"GI;" {
            let text = String::from_utf8_lossy(bytes).into_owned();
            state.writes.push(text);
        }
        for &byte in bytes {
            if byte == b';' {
                let command = std::mem::take(&mut state.received);
                state.handle(&String::from_utf8_lossy(&command));
            } else {
                state.received.push(byte);
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for FakeBox {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut state = self.0.lock_or_recover();
        if state.unplugged {
            return Err(unplugged());
        }
        if state.alive && state.alive_at.elapsed() >= Duration::from_secs(1) {
            state.alive_at = Instant::now();
            let now = state.now();
            state.say(&format!("H:{now:08X};"));
        }
        if state.sending.is_empty() {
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
