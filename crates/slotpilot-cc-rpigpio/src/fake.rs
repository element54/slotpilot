//! Fake pins, for tests without a Raspberry Pi.

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slotpilot_cc_wiring::{Inputs, Pull};
use slotpilot_core::LockExt;

use crate::OpenError;
use crate::header::{
    CONSUMER, Clock, Edge, Header, InputLine, InputLines, OutputLine, OutputLines, Taken,
};

/// How long waiting for an edge takes at most, whatever the fake clock
/// says.
const WAIT: Duration = Duration::from_millis(1);

/// How many edges the fake kernel keeps.
pub const BUFFER: usize = 1024;

/// The pins of a fake Raspberry Pi; clones are the same one.
#[derive(Clone, Default)]
pub struct FakePi {
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    /// Since when the clock runs by itself.
    running: Option<Instant>,
    /// The clock, as far as it was moved by hand.
    moved: Duration,
    /// The levels outside; a pin not named is open.
    outside: BTreeMap<u8, bool>,
    used: BTreeMap<u8, String>,
    inputs: BTreeMap<u8, Pull>,
    /// The pins driven now.
    driven: BTreeMap<u8, bool>,
    /// The last level of every pin ever driven, as Raspberry Pi OS keeps it.
    kept: BTreeMap<u8, bool>,
    output_pulls: BTreeMap<u8, Pull>,
    edges: Vec<Edge>,
    seq: u32,
    pin_seq: BTreeMap<u8, u32>,
    denied: bool,
    broken: bool,
    panics: bool,
}

impl State {
    fn now(&self) -> Duration {
        // Any moment but zero, as a machine's that has been up for a while.
        let up = Duration::from_secs(1_000);
        up + self.moved + self.running.map_or(Duration::ZERO, |since| since.elapsed())
    }

    fn level(&self, pin: u8) -> bool {
        let pulled_up = self.inputs.get(&pin) == Some(&Pull::Up);
        self.outside.get(&pin).copied().unwrap_or(pulled_up)
    }

    fn check(&self) -> io::Result<()> {
        if self.broken {
            return Err(io::Error::from_raw_os_error(5));
        }
        Ok(())
    }
}

impl FakePi {
    /// One whose clock stands still until moved ([`FakePi::advance`]).
    pub fn new() -> FakePi {
        FakePi::default()
    }

    /// One whose clock runs.
    pub fn running() -> FakePi {
        let pi = FakePi::new();
        pi.state.lock_or_recover().running = Some(Instant::now());
        pi
    }

    /// Moves the clock on.
    pub fn advance(&self, by: Duration) {
        self.state.lock_or_recover().moved += by;
    }

    /// Puts an input at a level from outside, with an edge if that is a new
    /// one.
    pub fn set(&self, pin: u8, high: bool) {
        self.change(pin, high, true);
    }

    /// As [`FakePi::set`], but the kernel loses the edge.
    pub fn set_unseen(&self, pin: u8, high: bool) {
        self.change(pin, high, false);
    }

    fn change(&self, pin: u8, high: bool, seen: bool) {
        let mut state = self.state.lock_or_recover();
        let before = state.level(pin);
        state.outside.insert(pin, high);
        if before == high || !state.inputs.contains_key(&pin) {
            return;
        }
        state.seq += 1;
        let pin_seq = state.pin_seq.entry(pin).or_default();
        *pin_seq += 1;
        let edge = Edge {
            pin,
            high,
            pin_seq: *pin_seq,
            seq: state.seq,
            at: state.now(),
        };
        if !seen {
            return;
        }
        if state.edges.len() == BUFFER {
            state.edges.remove(0);
        }
        state.edges.push(edge);
    }

    /// Something else uses `pin`.
    pub fn take(&self, pin: u8, by: &str) {
        self.state.lock_or_recover().used.insert(pin, by.into());
    }

    /// The service may not open the device file.
    pub fn deny(&self) {
        self.state.lock_or_recover().denied = true;
    }

    /// Reading and setting pins fails from now on.
    pub fn break_down(&self) {
        self.state.lock_or_recover().broken = true;
    }

    /// The next reading panics.
    pub fn panic_next(&self) {
        self.state.lock_or_recover().panics = true;
    }

    /// The level of an output now, or the one it had last when let go of;
    /// `None` for a pin that never was one.
    pub fn output(&self, pin: u8) -> Option<bool> {
        self.state.lock_or_recover().kept.get(&pin).copied()
    }

    /// How an input is pulled, if it is one now.
    pub fn pull(&self, pin: u8) -> Option<Pull> {
        self.state.lock_or_recover().inputs.get(&pin).copied()
    }

    /// How an output is pulled.
    pub fn output_pull(&self, pin: u8) -> Option<Pull> {
        self.state.lock_or_recover().output_pulls.get(&pin).copied()
    }

    /// Whether no pin is taken.
    pub fn is_free(&self) -> bool {
        let state = self.state.lock_or_recover();
        state.inputs.is_empty() && state.driven.is_empty()
    }
}

impl Clock for FakePi {
    fn now(&self) -> Duration {
        self.state.lock_or_recover().now()
    }
}

impl Header for FakePi {
    fn in_use(&self) -> Result<BTreeMap<u8, String>, OpenError> {
        let state = self.state.lock_or_recover();
        if state.denied {
            return Err(OpenError::Access("/dev/gpiochip0".into()));
        }
        let own = state.inputs.keys().chain(state.driven.keys());
        let mut used = state.used.clone();
        used.extend(own.map(|&pin| (pin, CONSUMER.to_owned())));
        Ok(used)
    }

    fn request(&self, inputs: &[InputLine], outputs: &[OutputLine]) -> Result<Taken, OpenError> {
        let mut state = self.state.lock_or_recover();
        state.seq = 0;
        state.pin_seq.clear();
        state.edges.clear();
        state.inputs = inputs.iter().map(|line| (line.pin, line.pull)).collect();
        state.driven = outputs.iter().map(|line| (line.pin, line.high)).collect();
        for line in outputs {
            state.kept.insert(line.pin, line.high);
            state.output_pulls.insert(line.pin, line.pull);
        }
        Ok((
            Box::new(FakeInputs(self.clone())),
            Box::new(FakeOutputs(self.clone())),
        ))
    }

    fn clock(&self) -> Arc<dyn Clock> {
        Arc::new(self.clone())
    }
}

struct FakeInputs(FakePi);

impl InputLines for FakeInputs {
    fn wait(&mut self, timeout: Duration) -> io::Result<()> {
        if self.0.state.lock_or_recover().edges.is_empty() {
            std::thread::sleep(timeout.min(WAIT));
        }
        Ok(())
    }

    fn edges(&mut self, limit: usize) -> io::Result<Vec<Edge>> {
        let mut state = self.0.state.lock_or_recover();
        state.check()?;
        if std::mem::take(&mut state.panics) {
            drop(state);
            panic!("as the test wants");
        }
        let count = state.edges.len().min(limit);
        Ok(state.edges.drain(..count).collect())
    }

    fn levels(&mut self) -> io::Result<Inputs> {
        let state = self.0.state.lock_or_recover();
        state.check()?;
        let high = state.inputs.keys().filter(|&&pin| state.level(pin));
        Ok(high.fold(0, |levels, pin| levels | 1 << (pin - 1)))
    }
}

impl Drop for FakeInputs {
    fn drop(&mut self) {
        self.0.state.lock_or_recover().inputs.clear();
    }
}

struct FakeOutputs(FakePi);

impl OutputLines for FakeOutputs {
    fn set(&mut self, levels: &BTreeMap<u8, bool>) -> io::Result<()> {
        let mut state = self.0.state.lock_or_recover();
        state.check()?;
        for (&pin, &high) in levels {
            assert!(state.driven.contains_key(&pin), "GPIO {pin} is no output");
            state.driven.insert(pin, high);
            state.kept.insert(pin, high);
        }
        Ok(())
    }
}

impl Drop for FakeOutputs {
    fn drop(&mut self) {
        self.0.state.lock_or_recover().driven.clear();
    }
}
