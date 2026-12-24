//! A fake OSRP device for tests: answers commands as a device does, over an
//! in-memory byte stream, and sends events and ticks. Outside this crate it
//! needs the `fake` feature.
//!
//! It keeps what the specification asks of a device that matters to a host:
//! one active connection (the newest valid `HELLO` wins), a configuration
//! that stays in force across connections, buffered events numbered and
//! sent after `START`, chaos inputs that switch outputs off, ticks, `BYE`,
//! `RESTART`, settings, names and firmware updates with their trial.

use std::collections::BTreeMap;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use sha2::{Digest, Sha256};
use slotpilot_cc_wiring::Level;

use crate::line::{Kind, Line};
use crate::message::{field, level_text, parse_level};
use crate::settings::Setting;

/// How far the fake clock moves on each read without news, in µs.
const IDLE_STEP_US: u64 = 1_000;
/// Idle reads between two ticks.
const TICK_EVERY: u32 = 5;

/// An input of the configuration in force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FakeInput {
    pub pull: Option<Level>,
    pub chaos: Option<Level>,
}

/// An output of the configuration in force.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FakeOutput {
    pub off: Level,
    /// Switched off by chaos inputs (no `chaos=0`).
    pub chaos: bool,
}

/// A firmware update under way.
struct FakeUpdate {
    size: usize,
    sha256: String,
    chunk: usize,
    data: Vec<u8>,
    /// `UPDATE END` found the image whole.
    sealed: bool,
}

/// One connection to the device.
#[derive(Default)]
struct Conn {
    /// Bytes from the host not yet a whole line.
    incoming: Vec<u8>,
    /// Bytes for the host not yet read.
    outgoing: Vec<u8>,
    /// `START` was answered on it: events go out.
    started: bool,
    /// The highest event sent on it since `START`.
    sent_through: u32,
    idle_reads: u32,
    /// When its latest valid `HELLO` was answered.
    hello_at: Option<Instant>,
}

/// What the fake device is and does; tests change it at will.
pub struct FakeState {
    pub proto: String,
    pub firmware: String,
    pub board: String,
    pub uid: String,
    pub boot: String,
    /// What `NAME` stored.
    pub name: String,
    /// `NAME` is refused with this code, e.g. `unsupported`.
    pub refuse_name: Option<String>,
    /// The `CAP` lines, without `CAP`, e.g. `io` or `update max=4096`.
    pub caps: Vec<String>,
    /// Pin, label and caps (`in,out,pullup,pulldown`).
    pub pins: Vec<(u8, String, String)>,
    /// Answers `HELLO` as a firmware of the OSRP with sessions did.
    pub old_firmware: bool,
    /// The connection is a serial link (updates are taken only there).
    pub serial: bool,
    /// Commands (their first word, or first two such as `CFG END`) whose
    /// responses are lost, as long as they are listed.
    pub mute: Vec<String>,
    /// Sends nothing at all, not even ticks.
    pub silent: bool,
    /// Sends no ticks, but everything else.
    pub no_ticks: bool,
    /// The `SETTING` lines, without `SETTING`.
    pub settings: Vec<Vec<String>>,
    /// Every `SET` is refused with this code.
    pub refuse_sets: Option<String>,
    /// Pins whose `CFG IN` and `CFG OUT` it refuses with `pin_cannot`,
    /// though `PINS` offers what is asked (e.g. a pull it cannot make).
    pub cannot: Vec<u8>,
    /// The size of an update block.
    pub update_chunk: usize,
    /// The firmware an applied image reports; else the version unchanged.
    pub image_firmware: Option<String>,
    /// An applied image falls back to the firmware before at once.
    pub roll_back: bool,
    /// The firmware runs on trial.
    pub trial: bool,
    /// The firmware before the one on trial.
    firmware_before: Option<String>,
    /// The next start runs on trial.
    pending_trial: bool,
    /// How long after a valid `HELLO` a host line keeps the firmware.
    pub keep_after: Duration,
    /// Updates applied so far.
    pub applied: usize,
    /// The device clock in µs.
    pub now: u64,
    /// Take the clock from the host's own instead of counting reads.
    pub real_time: bool,
    clock_base: Option<(Instant, u64)>,
    /// The id of the configuration in force.
    pub cfg: Option<String>,
    /// The configuration in force.
    pub cfg_inputs: BTreeMap<u8, FakeInput>,
    pub cfg_outputs: BTreeMap<u8, FakeOutput>,
    /// A configuration being collected.
    collecting: Option<(BTreeMap<u8, FakeInput>, BTreeMap<u8, FakeOutput>)>,
    /// The input levels at the pins.
    pub inputs: BTreeMap<u8, Level>,
    /// The input levels reported.
    reported: BTreeMap<u8, Level>,
    /// The output levels.
    pub outputs: BTreeMap<u8, Level>,
    /// Every `OUT` taken, in order.
    pub outs: Vec<Vec<(u8, Level)>>,
    /// The words of every command received, in order.
    pub received: Vec<String>,
    /// Buffered events, by number.
    pub events: BTreeMap<u32, Vec<String>>,
    /// The last number given.
    pub seq: u32,
    /// Events up to this one were acknowledged.
    pub acked: u32,
    /// How many events the buffer holds.
    pub buffer: usize,
    /// Events dropped for a full buffer, not reported yet.
    dropped: u32,
    /// Connection attempts still refused.
    pub refuse_connections: usize,
    /// Once it restarted with an applied image, the device refuses every
    /// connection until `refuse_connections` is 0 again.
    pub away_after_apply: bool,
    /// Valid `HELLO`s answered.
    pub hellos: usize,
    /// Restarts so far.
    pub restarts: usize,
    /// Connections opened so far.
    pub connections: u32,
    update: Option<FakeUpdate>,
    /// Restart once the response that asked for it is read.
    restarting: bool,
    conns: BTreeMap<u32, Conn>,
    active: Option<u32>,
    /// The connection whose bytes are being handled.
    current: u32,
}

impl FakeState {
    /// Breaks every open connection, as a cable pulled out.
    pub fn cut(&mut self) {
        self.conns.clear();
        self.active = None;
        self.update = None;
    }

    /// Sets the level at an input pin; a configured input reports the
    /// change as an event, and a chaos input fires.
    pub fn set_input(&mut self, pin: u8, level: Level) {
        self.inputs.insert(pin, level);
        let Some(input) = self.cfg_inputs.get(&pin).copied() else {
            return;
        };
        if self.reported.get(&pin) == Some(&level) {
            return;
        }
        self.reported.insert(pin, level);
        let at = self.clock();
        self.push_event(vec![
            "IN".into(),
            pin.to_string(),
            level_text(level).into(),
            at.to_string(),
        ]);
        if input.chaos == Some(level) {
            self.chaos_off();
        }
    }

    /// Whether a chaos input stands at its level.
    pub fn chaos_stands(&self) -> bool {
        self.cfg_inputs.iter().any(|(pin, input)| {
            input.chaos.is_some() && self.reported.get(pin) == input.chaos.as_ref()
        })
    }

    fn chaos_off(&mut self) {
        for (pin, output) in &self.cfg_outputs {
            if output.chaos {
                self.outputs.insert(*pin, output.off);
            }
        }
    }

    /// Buffers an event (its words after the number); a full buffer drops
    /// it and counts it.
    pub fn push_event(&mut self, words: Vec<String>) {
        if self.events.len() >= self.buffer {
            self.dropped += 1;
            return;
        }
        if self.dropped > 0 {
            let count = std::mem::take(&mut self.dropped);
            let at = self.clock();
            self.seq += 1;
            self.events.insert(
                self.seq,
                vec!["LOST".into(), count.to_string(), at.to_string()],
            );
            if self.events.len() >= self.buffer {
                self.dropped += 1;
                return;
            }
        }
        self.seq += 1;
        self.events.insert(self.seq, words);
    }

    /// The last event number given.
    pub fn last(&self) -> u32 {
        self.seq
    }

    /// The commands received that begin with `prefix`, as their words.
    pub fn received_starting(&self, prefix: &str) -> Vec<String> {
        self.received
            .iter()
            .filter(|line| line.starts_with(prefix))
            .cloned()
            .collect()
    }

    /// Restarts the device as after a crash: a new `boot`, a new clock,
    /// an empty buffer, no configuration, outputs off; every connection
    /// breaks. A firmware on trial falls back.
    pub fn crash(&mut self) {
        self.restart();
    }

    /// Keeps the firmware on trial at once, as its own rule may.
    pub fn keep(&mut self) {
        if self.trial {
            self.trial = false;
            self.firmware_before = None;
            let at = self.clock();
            self.push_event(vec!["KEPT".into(), at.to_string()]);
        }
    }

    /// Whether `pin` can be `what` (`in`, `out`, `pullup`, `pulldown`).
    fn pin_can(&self, pin: u8, what: &str) -> Option<bool> {
        self.pins
            .iter()
            .find(|(id, _, _)| *id == pin)
            .map(|(_, _, caps)| caps.split(',').any(|cap| cap == what))
    }

    /// The device clock now.
    fn clock(&mut self) -> u64 {
        if self.real_time {
            let (base, at) = *self.clock_base.get_or_insert((Instant::now(), self.now));
            self.now = at + base.elapsed().as_micros() as u64;
        }
        self.now
    }

    fn restart(&mut self) {
        self.restarts += 1;
        self.boot = format!("{:08X}", 0xB007_0000u32 + self.restarts as u32);
        if self.trial
            && let Some(before) = self.firmware_before.take()
        {
            self.firmware = before;
            self.trial = false;
        }
        self.now = 1_000_000;
        self.clock_base = None;
        self.events.clear();
        self.seq = 0;
        self.acked = 0;
        self.dropped = 0;
        self.end_cfg();
        self.outputs.clear();
        self.restarting = false;
        self.cut();
    }

    /// The configuration ends: outputs off, own operation again.
    fn end_cfg(&mut self) {
        for (pin, output) in std::mem::take(&mut self.cfg_outputs) {
            self.outputs.insert(pin, output.off);
        }
        self.cfg_inputs.clear();
        self.reported.clear();
        self.cfg = None;
    }

    fn conn(&mut self) -> &mut Conn {
        let current = self.current;
        self.conns.entry(current).or_default()
    }

    fn send(&mut self, line: &Line) {
        if self.silent {
            return;
        }
        let text = line.encode();
        let conn = self.conn();
        conn.outgoing.extend_from_slice(text.as_bytes());
        conn.outgoing.push(b'\n');
    }

    fn reply(&mut self, number: u32, words: Vec<String>) {
        self.send(&Line::new(Kind::Response, Some(number), words));
    }

    fn ok(&mut self, number: u32, fields: Vec<String>) {
        let words = std::iter::once("OK".to_owned()).chain(fields).collect();
        self.reply(number, words);
    }

    fn err(&mut self, number: u32, code: &str) {
        self.reply(number, vec!["ERR".into(), code.into()]);
    }

    /// Handles one line from the host.
    fn handle(&mut self, bytes: &[u8]) {
        let Ok(line) = Line::parse_bytes(bytes) else {
            return;
        };
        let is_active = self.active == Some(self.current);
        // A valid line 60 s (here `keep_after`) after a valid HELLO on the
        // connection still active keeps a firmware on trial.
        if is_active
            && self.trial
            && self
                .conns
                .get(&self.current)
                .and_then(|conn| conn.hello_at)
                .is_some_and(|at| at.elapsed() >= self.keep_after)
        {
            self.keep();
        }
        match line.kind {
            Kind::Ack => {
                if let Some(seq) = line.number {
                    let through = seq.min(self.seq);
                    self.acked = self.acked.max(through);
                    self.events.retain(|&number, _| number > through);
                }
            }
            Kind::Command => {
                let Some(number) = line.number else { return };
                let fields = line.fields;
                self.received.push(fields.join(" "));
                let word = command_word(&fields);
                let muted = self.mute.contains(&word);
                let start = self.conn().outgoing.len();
                self.command(number, &fields, is_active);
                if muted {
                    self.conn().outgoing.truncate(start);
                }
            }
            _ => {}
        }
    }

    fn command(&mut self, number: u32, fields: &[String], is_active: bool) {
        let word = fields[0].as_str();
        let rest = &fields[1..];
        if word == "HELLO" {
            return self.hello(number, rest);
        }
        if !is_active && word != "CAPS" && word != "PINS" {
            // Only HELLO, CAPS and PINS before a valid HELLO.
            return self.err(number, "not_configured");
        }
        match word {
            "CAPS" => {
                for cap in self.caps.clone() {
                    let words = std::iter::once("CAP".to_owned())
                        .chain(cap.split(' ').map(str::to_owned))
                        .collect();
                    self.reply(number, words);
                }
                self.ok(number, Vec::new());
            }
            "PINS" => {
                for (pin, label, caps) in self.pins.clone() {
                    self.reply(number, vec!["PIN".into(), pin.to_string(), label, caps]);
                }
                self.ok(number, Vec::new());
            }
            "CFG" => self.cfg_line(number, rest),
            "START" => {
                let first = self.events.keys().next().copied().unwrap_or(self.seq + 1);
                let conn = self.conn();
                conn.started = true;
                conn.sent_through = first - 1;
                self.ok(number, vec![format!("first={first}")]);
            }
            "OUT" => self.out(number, rest),
            "IO" => {
                let mut levels: BTreeMap<u8, Level> = BTreeMap::new();
                for pin in self.cfg_inputs.keys() {
                    levels.insert(*pin, self.reported.get(pin).copied().unwrap_or(Level::High));
                }
                for (pin, output) in &self.cfg_outputs {
                    levels.insert(*pin, self.outputs.get(pin).copied().unwrap_or(output.off));
                }
                for (pin, level) in levels {
                    let words = vec!["LEVEL".into(), pin.to_string(), level_text(level).into()];
                    self.reply(number, words);
                }
                self.ok(number, Vec::new());
            }
            "PING" => {
                let at = self.clock();
                self.ok(number, vec![at.to_string()]);
            }
            "BYE" => {
                if self.cfg.is_some() {
                    self.end_cfg();
                }
                self.update = None;
                self.ok(number, Vec::new());
                self.active = None;
            }
            "RESTART" => {
                if self.cfg.is_some() {
                    return self.err(number, "busy");
                }
                self.ok(number, Vec::new());
                self.restarting = true;
            }
            "NAME" => {
                if let Some(code) = self.refuse_name.clone() {
                    return self.err(number, &code);
                }
                match rest {
                    [name] if name.len() <= 32 => {
                        self.name = name.clone();
                        self.ok(number, Vec::new());
                    }
                    [_] => self.err(number, "too_long"),
                    _ => self.err(number, "bad_args"),
                }
            }
            "SETTINGS" => {
                if !self.has("settings") {
                    return self.err(number, "unsupported");
                }
                let settings = self.settings.clone();
                for setting in settings {
                    if rest.first().is_none_or(|key| *key == setting[0]) {
                        let words = std::iter::once("SETTING".to_owned())
                            .chain(setting)
                            .collect();
                        self.reply(number, words);
                    }
                }
                self.ok(number, Vec::new());
            }
            "SET" => self.set(number, rest),
            "UPDATE" => self.update(number, rest),
            _ => self.err(number, "unknown_command"),
        }
    }

    fn has(&self, cap: &str) -> bool {
        self.caps
            .iter()
            .any(|line| line.split(' ').next() == Some(cap))
    }

    fn hello(&mut self, number: u32, rest: &[String]) {
        if rest.first().map(String::as_str) != Some("1") {
            return self.err(number, "unsupported");
        }
        let mut fields = vec![
            format!("proto={}", self.proto),
            format!("fw={}", self.firmware),
            format!("board={}", self.board),
            format!("uid={}", self.uid),
            format!("name={}", self.name),
            format!("boot={}", self.boot),
        ];
        if self.old_firmware {
            fields.push("session=1A2B".into());
            fields.push("held=0".into());
            return self.ok(number, fields);
        }
        fields.push(format!("cfg={}", self.cfg.as_deref().unwrap_or("none")));
        fields.push(format!("last={}", self.seq));
        if self.has("update") {
            fields.push(format!("trial={}", u8::from(self.trial)));
        }
        // The newest valid HELLO wins; it drops an update under way and a
        // configuration being collected, and sends no events until START.
        self.hellos += 1;
        self.active = Some(self.current);
        self.update = None;
        self.collecting = None;
        let conn = self.conn();
        conn.started = false;
        conn.hello_at = Some(Instant::now());
        self.ok(number, fields);
    }

    fn cfg_line(&mut self, number: u32, rest: &[String]) {
        let Some(part) = rest.first() else {
            return self.err(number, "bad_args");
        };
        match part.as_str() {
            "BEGIN" => {
                self.collecting = Some((BTreeMap::new(), BTreeMap::new()));
                self.ok(number, Vec::new());
            }
            "IN" | "OUT" => {
                let Some(pin) = rest.get(1).and_then(|pin| pin.parse::<u8>().ok()) else {
                    return self.err(number, "bad_args");
                };
                let what = if part == "IN" { "in" } else { "out" };
                match self.pin_can(pin, what) {
                    None => return self.err(number, "no_such_pin"),
                    Some(false) => return self.err(number, "pin_cannot"),
                    Some(true) if self.cannot.contains(&pin) => {
                        return self.err(number, "pin_cannot");
                    }
                    Some(true) => {}
                }
                let options = &rest[2..];
                let Some((inputs, outputs)) = self.collecting.as_mut() else {
                    return self.err(number, "not_configured");
                };
                if part == "IN" {
                    let pull = match field(options, "pull") {
                        Some("up") => Some(Level::High),
                        Some("down") => Some(Level::Low),
                        _ => None,
                    };
                    let chaos = field(options, "chaos").and_then(parse_level);
                    inputs.insert(pin, FakeInput { pull, chaos });
                } else {
                    let Some(off) = field(options, "off").and_then(parse_level) else {
                        return self.err(number, "bad_args");
                    };
                    let chaos = field(options, "chaos") != Some("0");
                    outputs.insert(pin, FakeOutput { off, chaos });
                }
                self.ok(number, Vec::new());
            }
            "END" => {
                let Some(id) = field(&rest[1..], "id").map(str::to_owned) else {
                    return self.err(number, "bad_args");
                };
                let Some((inputs, outputs)) = self.collecting.take() else {
                    return self.err(number, "not_configured");
                };
                // A pin in the configuration before but not in this one
                // goes back to off.
                for (pin, output) in std::mem::take(&mut self.cfg_outputs) {
                    if !outputs.contains_key(&pin) {
                        self.outputs.insert(pin, output.off);
                    }
                }
                for (pin, output) in &outputs {
                    self.outputs.insert(*pin, output.off);
                }
                self.reported.clear();
                for (pin, input) in &inputs {
                    let level = self
                        .inputs
                        .get(pin)
                        .copied()
                        .unwrap_or(input.pull.unwrap_or(Level::High));
                    self.reported.insert(*pin, level);
                }
                self.cfg_inputs = inputs;
                self.cfg_outputs = outputs;
                self.cfg = Some(id);
                if self.chaos_stands() {
                    self.chaos_off();
                }
                self.ok(number, Vec::new());
            }
            _ => self.err(number, "bad_args"),
        }
    }

    fn out(&mut self, number: u32, rest: &[String]) {
        let mut levels = Vec::new();
        for argument in rest {
            let parsed = argument
                .split_once('=')
                .and_then(|(pin, level)| Some((pin.parse::<u8>().ok()?, parse_level(level)?)));
            match parsed {
                Some((pin, level)) if !levels.iter().any(|(p, _)| *p == pin) => {
                    levels.push((pin, level));
                }
                _ => return self.err(number, "bad_args"),
            }
        }
        if levels.is_empty() {
            return self.err(number, "bad_args");
        }
        for (pin, _) in &levels {
            if self.pin_can(*pin, "out").is_none() {
                return self.err(number, "no_such_pin");
            }
        }
        for (pin, _) in &levels {
            if !self.cfg_outputs.contains_key(pin) {
                return self.err(number, "not_configured");
            }
        }
        if self.chaos_stands()
            && levels.iter().any(|(pin, level)| {
                let output = self.cfg_outputs[pin];
                output.chaos && *level != output.off
            })
        {
            return self.err(number, "chaos");
        }
        for (pin, level) in &levels {
            self.outputs.insert(*pin, *level);
        }
        self.outs.push(levels);
        self.ok(number, Vec::new());
    }

    fn set(&mut self, number: u32, rest: &[String]) {
        if !self.has("settings") {
            return self.err(number, "unsupported");
        }
        let Some((key, value)) = rest.first().and_then(|kv| kv.split_once('=')) else {
            return self.err(number, "bad_args");
        };
        let Some(index) = self.settings.iter().position(|s| s[0] == key) else {
            return self.err(number, "unknown_setting");
        };
        if let Some(code) = self.refuse_sets.clone() {
            return self.err(number, &code);
        }
        let words = self.settings[index].clone();
        let line: Vec<String> = std::iter::once("SETTING".to_owned())
            .chain(words.iter().cloned())
            .collect();
        let Some(setting) = Setting::from_words(&line) else {
            return self.err(number, "internal");
        };
        if setting.check(value).is_err() {
            return self.err(number, "bad_value");
        }
        let entry = &mut self.settings[index];
        entry.retain(|word| !word.starts_with("value="));
        if !setting.is_secret() {
            entry.insert(2.min(entry.len()), format!("value={value}"));
        }
        let restart = field(&words, "restart") == Some("1");
        self.ok(
            number,
            if restart {
                vec!["restart=1".into()]
            } else {
                Vec::new()
            },
        );
    }

    fn update(&mut self, number: u32, rest: &[String]) {
        if !self.has("update") {
            return self.err(number, "unsupported");
        }
        let part = rest.first().map(String::as_str).unwrap_or("");
        let refused = |state: &mut FakeState, code: &str| {
            state.update = None;
            state.err(number, code);
        };
        match part {
            "BEGIN" => {
                if !self.serial {
                    return refused(self, "unsupported");
                }
                if self.cfg.is_some() || self.trial {
                    return refused(self, "busy");
                }
                let size = field(&rest[1..], "size").and_then(|s| s.parse::<usize>().ok());
                let sha256 = field(&rest[1..], "sha256").map(str::to_owned);
                let (Some(size), Some(sha256)) = (size, sha256) else {
                    return refused(self, "bad_args");
                };
                if size == 0 {
                    return refused(self, "bad_args");
                }
                let max = self
                    .caps
                    .iter()
                    .find(|cap| cap.starts_with("update"))
                    .and_then(|cap| cap.split(' ').find_map(|w| w.strip_prefix("max=")))
                    .and_then(|max| max.parse::<usize>().ok())
                    .unwrap_or(usize::MAX);
                if size > max {
                    return refused(self, "too_long");
                }
                let chunk = self.update_chunk;
                self.update = Some(FakeUpdate {
                    size,
                    sha256,
                    chunk,
                    data: Vec::new(),
                    sealed: false,
                });
                self.ok(number, vec![format!("chunk={chunk}")]);
            }
            "DATA" => {
                let Some(update) = self.update.as_mut().filter(|u| !u.sealed) else {
                    return refused(self, "not_configured");
                };
                let offset = rest.get(1).and_then(|o| o.parse::<usize>().ok());
                let block = rest.get(2).and_then(|data| BASE64.decode(data).ok());
                let (Some(offset), Some(block)) = (offset, block) else {
                    return refused(self, "bad_args");
                };
                let want = update
                    .chunk
                    .min(update.size - update.data.len().min(update.size));
                if offset != update.data.len() || block.len() != want || block.is_empty() {
                    return refused(self, "bad_args");
                }
                update.data.extend_from_slice(&block);
                self.ok(number, Vec::new());
            }
            "END" => {
                let Some(update) = self.update.as_mut().filter(|u| !u.sealed) else {
                    return refused(self, "not_configured");
                };
                let sha: String = Sha256::digest(&update.data)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                if update.data.len() != update.size || sha != update.sha256 {
                    return refused(self, "update_failed");
                }
                update.sealed = true;
                self.ok(number, Vec::new());
            }
            "APPLY" => {
                if !self.update.as_ref().is_some_and(|u| u.sealed) {
                    return refused(self, "not_configured");
                }
                self.update = None;
                self.ok(number, Vec::new());
                self.applied += 1;
                self.restarting = true;
                let before = self.firmware.clone();
                self.restart_after_apply(before);
            }
            _ => refused(self, "bad_args"),
        }
    }

    /// The restart `RESTART` or `APPLY` asked for.
    fn restart_asked(&mut self) {
        self.restart();
        if std::mem::take(&mut self.pending_trial) {
            self.trial = true;
            if self.away_after_apply {
                self.refuse_connections = usize::MAX;
            }
        }
    }

    /// Sets up what the device runs after the restart `APPLY` asked for.
    fn restart_after_apply(&mut self, before: String) {
        if self.roll_back {
            return;
        }
        if let Some(firmware) = self.image_firmware.clone() {
            self.firmware = firmware;
        }
        self.firmware_before = Some(before);
        // `restart` falls back while on trial; the trial begins after it.
        self.pending_trial = true;
    }

    /// Sends what is due on the active connection: events after `START`
    /// and ticks.
    fn produce(&mut self) {
        let current = self.current;
        let Some(conn) = self.conns.get(&current) else {
            return;
        };
        if conn.started {
            let from = conn.sent_through;
            let due: Vec<(u32, Vec<String>)> = self
                .events
                .range(from + 1..)
                .map(|(n, words)| (*n, words.clone()))
                .collect();
            if let Some((last, _)) = due.last() {
                let last = *last;
                for (n, words) in due {
                    self.send(&Line::new(Kind::Event, Some(n), words));
                }
                self.conn().sent_through = last;
                return;
            }
        }
        let conn = self.conn();
        conn.idle_reads += 1;
        if !self.real_time {
            self.now += IDLE_STEP_US;
        }
        if !self.no_ticks && self.conn().idle_reads.is_multiple_of(TICK_EVERY) {
            let at = self.clock();
            let last = if self.conn().started {
                self.conn().sent_through
            } else {
                self.seq
            };
            self.send(&Line::new(
                Kind::Tick,
                None,
                vec![at.to_string(), last.to_string()],
            ));
        }
    }
}

/// The word that names a command for `mute`: the first, or the first
/// two for `CFG`, `UPDATE`.
fn command_word(fields: &[String]) -> String {
    match fields {
        [first, second, ..] if first == "CFG" || first == "UPDATE" => format!("{first} {second}"),
        [first, ..] => first.clone(),
        [] => String::new(),
    }
}

/// The byte stream end of a [`FakeState`], for one connection.
pub struct FakeDevice(pub Arc<Mutex<FakeState>>, u32);

impl FakeDevice {
    /// A device with the capability `io` and pins 1–8, each an input or
    /// output with pull-up and pull-down.
    pub fn new() -> (FakeDevice, Arc<Mutex<FakeState>>) {
        let state = Arc::new(Mutex::new(FakeState {
            proto: "1.0".into(),
            firmware: "0.1.0".into(),
            board: "fake".into(),
            uid: "F00D".into(),
            boot: "B0070000".into(),
            name: String::new(),
            refuse_name: None,
            caps: vec!["io".into()],
            pins: (1..=8)
                .map(|pin| (pin, format!("P{pin}"), "in,out,pullup,pulldown".into()))
                .collect(),
            old_firmware: false,
            serial: true,
            mute: Vec::new(),
            silent: false,
            no_ticks: false,
            settings: Vec::new(),
            refuse_sets: None,
            cannot: Vec::new(),
            update_chunk: 128,
            image_firmware: None,
            roll_back: false,
            trial: false,
            pending_trial: false,
            firmware_before: None,
            keep_after: Duration::from_millis(300),
            applied: 0,
            now: 1_000_000,
            real_time: false,
            clock_base: None,
            cfg: None,
            cfg_inputs: BTreeMap::new(),
            cfg_outputs: BTreeMap::new(),
            collecting: None,
            inputs: BTreeMap::new(),
            reported: BTreeMap::new(),
            outputs: BTreeMap::new(),
            outs: Vec::new(),
            received: Vec::new(),
            events: BTreeMap::new(),
            seq: 0,
            acked: 0,
            buffer: 64,
            dropped: 0,
            refuse_connections: 0,
            away_after_apply: false,
            hellos: 0,
            restarts: 0,
            connections: 0,
            update: None,
            restarting: false,
            conns: BTreeMap::new(),
            active: None,
            current: 0,
        }));
        let device = FakeDevice::connect(&state).expect("first connection");
        (device, state)
    }

    /// A new connection to the device `state`, beside those open.
    /// Refused while `refuse_connections` says so.
    pub fn connect(state: &Arc<Mutex<FakeState>>) -> io::Result<FakeDevice> {
        let mut fake = state.lock().unwrap();
        if fake.refuse_connections > 0 {
            fake.refuse_connections -= 1;
            return Err(ErrorKind::ConnectionRefused.into());
        }
        fake.connections += 1;
        let id = fake.connections;
        fake.conns.insert(id, Conn::default());
        Ok(FakeDevice(state.clone(), id))
    }
}

/// The error of a stream whose connection is gone.
pub(crate) fn broken() -> io::Error {
    io::Error::new(ErrorKind::ConnectionReset, "connection cut")
}

impl Write for FakeDevice {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut state = self.0.lock().unwrap();
        let Some(conn) = state.conns.get_mut(&self.1) else {
            return Err(broken());
        };
        conn.incoming.extend_from_slice(bytes);
        state.current = self.1;
        while let Some(end) = state
            .conns
            .get(&self.1)
            .and_then(|conn| conn.incoming.iter().position(|&b| b == b'\n'))
        {
            let conn = state.conns.get_mut(&self.1).expect("open");
            let line: Vec<u8> = conn.incoming.drain(..=end).collect();
            state.handle(&line[..line.len() - 1]);
            if !state.conns.contains_key(&self.1) {
                break;
            }
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for FakeDevice {
    /// A device that answered `RESTART` or `APPLY` restarts also when the
    /// host lets go of the connection before reading on.
    fn drop(&mut self) {
        if let Ok(mut state) = self.0.lock()
            && state.restarting
        {
            state.restart_asked();
        }
    }
}

impl Read for FakeDevice {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut state = self.0.lock().unwrap();
        if !state.conns.contains_key(&self.1) {
            return Err(broken());
        }
        state.current = self.1;
        let empty = state.conn().outgoing.is_empty();
        if empty && state.restarting {
            state.restart_asked();
            return Err(broken());
        }
        if empty && state.active == Some(self.1) && !state.silent {
            state.produce();
        }
        let conn = state.conn();
        if conn.outgoing.is_empty() {
            drop(state);
            thread::sleep(Duration::from_millis(1));
            return Err(ErrorKind::TimedOut.into());
        }
        let n = buffer.len().min(conn.outgoing.len());
        for (slot, byte) in buffer.iter_mut().zip(conn.outgoing.drain(..n)) {
            *slot = byte;
        }
        Ok(n)
    }
}

/// A fake device behind a TCP port on this machine, each connection one
/// of the device's; [`FakeState::cut`] breaks them.
pub fn listening() -> (SocketAddr, Arc<Mutex<FakeState>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (_, state) = FakeDevice::new();
    state.lock().unwrap().serial = false;
    let device = state.clone();
    thread::spawn(move || {
        for socket in listener.incoming() {
            let Ok(socket) = socket else { return };
            // A refused connection is closed at once.
            if let Ok(fake) = FakeDevice::connect(&device) {
                thread::spawn(move || pump(socket, fake));
            }
        }
    });
    (address, state)
}

/// Carries bytes between `socket` and `fake` until either ends.
fn pump(mut socket: TcpStream, mut fake: FakeDevice) {
    socket
        .set_read_timeout(Some(Duration::from_millis(2)))
        .unwrap();
    let mut buffer = [0u8; 512];
    loop {
        match socket.read(&mut buffer) {
            Ok(0) => return,
            Ok(n) => {
                if fake.write_all(&buffer[..n]).is_err() {
                    return;
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return,
        }
        match fake.read(&mut buffer) {
            Ok(n) => {
                if socket.write_all(&buffer[..n]).is_err() {
                    return;
                }
            }
            Err(e) if e.kind() == ErrorKind::TimedOut => {}
            Err(_) => return,
        }
    }
}

/// A fake OSRP device on Bluetooth LE: a [`FakeState`] behind the OSRP
/// service, with what the radio adds. Tests change it at will.
pub struct FakeBle {
    pub device: Arc<Mutex<FakeState>>,
    /// The advertised name.
    pub name: Option<String>,
    /// The ATT_MTU of every link.
    pub mtu: usize,
    /// Paired with this host; without, subscribing fails.
    pub bonded: bool,
    /// Advertising and reachable; out of range, links break.
    pub in_range: bool,
    /// Known to the system without a scan, as a paired device is.
    pub known: bool,
    /// Writes dropped because they came before the subscription.
    pub dropped: usize,
    /// The length of every write taken.
    pub written: Vec<usize>,
    /// The length of every notification sent.
    pub notified: Vec<usize>,
    /// Whether a notification held the end of one line and more.
    pub lines_shared_a_piece: bool,
    /// Subscriptions so far.
    pub subscriptions: usize,
    /// Its scan response carries its uid (section 3.2).
    pub advertises_uid: bool,
    /// How long connecting to it takes.
    pub connect_delay: Duration,
}

/// Fake Bluetooth LE air with fake devices, standing in for the radio.
#[derive(Default)]
pub struct FakeAir {
    devices: Mutex<BTreeMap<String, Arc<Mutex<FakeBle>>>>,
    /// Scans so far.
    pub scans: std::sync::atomic::AtomicUsize,
}

impl FakeAir {
    /// Adds a paired device in range with the uid `F00D`, as
    /// [`FakeDevice::new`] makes it, under the peripheral id `id`; its scan
    /// response carries its uid.
    pub fn add(&self, id: &str, name: Option<&str>, mtu: usize) -> Arc<Mutex<FakeBle>> {
        let (_, device) = FakeDevice::new();
        device.lock().unwrap().serial = false;
        let ble = Arc::new(Mutex::new(FakeBle {
            device,
            name: name.map(str::to_owned),
            mtu,
            bonded: true,
            in_range: true,
            known: true,
            dropped: 0,
            written: Vec::new(),
            notified: Vec::new(),
            lines_shared_a_piece: false,
            subscriptions: 0,
            advertises_uid: true,
            connect_delay: Duration::ZERO,
        }));
        self.devices
            .lock()
            .unwrap()
            .insert(id.to_owned(), ble.clone());
        ble
    }
}

impl crate::ble::Central for FakeAir {
    fn peripherals(
        &self,
        scan: Option<Duration>,
    ) -> Result<Vec<crate::ble::Advertised>, crate::ble::BleError> {
        if let Some(scan) = scan {
            self.scans.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            thread::sleep(scan);
        }
        Ok(self
            .devices
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, ble)| {
                let ble = ble.lock().unwrap();
                if scan.is_some() {
                    ble.in_range
                } else {
                    ble.known
                }
            })
            .map(|(id, ble)| {
                let ble = ble.lock().unwrap();
                crate::ble::Advertised {
                    id: id.clone(),
                    name: ble.name.clone(),
                    uid: ble
                        .advertises_uid
                        .then(|| ble.device.lock().unwrap().uid.clone()),
                }
            })
            .collect())
    }

    fn connect(
        &self,
        id: &str,
        until: Option<Instant>,
    ) -> Result<Box<dyn crate::ble::Link>, crate::ble::BleError> {
        let ble = self
            .devices
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or_else(|| crate::ble::BleError::Connect("no such peripheral".into()))?;
        let delay = ble.lock().unwrap().connect_delay;
        let left = until.map_or(delay, |until| {
            until.saturating_duration_since(Instant::now())
        });
        thread::sleep(delay.min(left));
        if delay > left {
            return Err(crate::ble::BleError::Connect("timed out".into()));
        }
        if !ble.lock().unwrap().in_range {
            return Err(crate::ble::BleError::Connect("out of range".into()));
        }
        Ok(Box::new(FakeBleLink {
            ble,
            stream: None,
            pieces: 0,
        }))
    }
}

/// A link to a [`FakeBle`]: pieces no longer than its MTU allows, cut at
/// changing places.
struct FakeBleLink {
    ble: Arc<Mutex<FakeBle>>,
    /// The device's stream once subscribed.
    stream: Option<FakeDevice>,
    /// Notifications sent, to vary where the next one is cut.
    pieces: usize,
}

impl FakeBleLink {
    fn gone(&self) -> bool {
        !self.ble.lock().unwrap().in_range
    }
}

impl crate::ble::Link for FakeBleLink {
    fn mtu(&self) -> usize {
        self.ble.lock().unwrap().mtu
    }

    fn subscribe(&mut self, _until: Option<Instant>) -> Result<(), crate::ble::BleError> {
        let mut ble = self.ble.lock().unwrap();
        if !ble.in_range {
            return Err(crate::ble::BleError::Connect("out of range".into()));
        }
        if !ble.bonded {
            return Err(crate::ble::BleError::Subscribe(
                "insufficient encryption".into(),
            ));
        }
        ble.subscriptions += 1;
        // From now on this link is a connection of the device's; it becomes
        // the active one with a valid HELLO.
        let stream = FakeDevice::connect(&ble.device)
            .map_err(|e| crate::ble::BleError::Connect(e.to_string()))?;
        self.stream = Some(stream);
        Ok(())
    }

    fn write(&mut self, piece: &[u8]) -> io::Result<()> {
        if self.gone() {
            return Err(broken());
        }
        let mut ble = self.ble.lock().unwrap();
        if piece.is_empty() || piece.len() > ble.mtu - 3 {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                format!("a write of {} bytes", piece.len()),
            ));
        }
        let Some(stream) = self.stream.as_mut() else {
            ble.dropped += 1;
            return Ok(());
        };
        ble.written.push(piece.len());
        drop(ble);
        stream.write_all(piece)
    }

    fn receive(&mut self, wait: Duration) -> io::Result<Option<Vec<u8>>> {
        if self.gone() {
            return Err(broken());
        }
        let Some(stream) = self.stream.as_mut() else {
            thread::sleep(wait);
            return Ok(None);
        };
        let most = self.ble.lock().unwrap().mtu - 3;
        // Cut at changing places: 1, 7, the most, 3, 13, …
        let sizes = [1, 7, most, 3, 13, most, 2, 40];
        let size = sizes[self.pieces % sizes.len()].min(most);
        let mut piece = vec![0u8; size];
        let mut filled = 0;
        while filled < size {
            match stream.read(&mut piece[filled..]) {
                Ok(n) => filled += n,
                Err(e) if e.kind() == ErrorKind::TimedOut => break,
                Err(e) => return Err(e),
            }
        }
        if filled == 0 {
            return Ok(None);
        }
        piece.truncate(filled);
        self.pieces += 1;
        let mut ble = self.ble.lock().unwrap();
        ble.notified.push(filled);
        if piece[..filled - 1].contains(&b'\n') {
            ble.lines_shared_a_piece = true;
        }
        Ok(Some(piece))
    }
}
