//! The device's side of the OSRP session vectors, played to the fake
//! device: every conversation in the specification's
//! `test-vectors/sessions` that is meant for devices, with the directives
//! of the README there, so the fake does not drift from the specification.
//! Files that need what the fake does not model are skipped, each with its
//! reason ([`SKIPPED`]); a skipped file that passes fails the test, so the
//! list stays true.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::{FakeDevice, FakeState};
use crate::line::{Kind, Line};
use crate::message::parse_level;

/// Device vectors the fake does not pass, and why: what it leaves out on
/// purpose, as a fake for host tests.
const SKIPPED: &[(&str, &str)] = &[
    (
        "auth.txt",
        "SET END does not answer the refusal of a SET line before it (section 4.8)",
    ),
    (
        "buffer.txt",
        "keeps every event: no full buffer, LOST events or place kept for SAFE (section 4.4)",
    ),
    (
        "config.txt",
        "checks configuration lines only for their pin, not their arguments (section 4.3)",
    ),
    (
        "links-held.txt",
        "wanted levels of held outputs and LINK events on RELEASE only in part (section 4.5)",
    ),
    (
        "outputs.txt",
        "checks OUT only for configured outputs, not its arguments (section 4.5)",
    ),
    ("persist.txt", "no CFG CLEAR (section 4.3)"),
    (
        "repeat.txt",
        "carries out a command sent again instead of answering it as before (section 2)",
    ),
    (
        "resend.txt",
        "sends no events again after a second without acknowledgement (section 4.4)",
    ),
    (
        "resume.txt",
        "does not check the form of resume= (section 4.1)",
    ),
    (
        "safe.txt",
        "checks configuration lines only for their pin, not their arguments (section 4.3)",
    ),
    (
        "settings-auth.txt",
        "SET END does not answer the refusal of a SET line before it (section 4.8)",
    ),
    (
        "settings-refused.txt",
        "does not check setting values against their type (section 4.8)",
    ),
    (
        "settings.txt",
        "does not check or normalise setting values, so its proofs differ (sections 4.8, 7.1)",
    ),
    (
        "start.txt",
        "N sends acknowledged events again and starts no resend timer (section 4.4)",
    ),
];

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../osrp/test-vectors/sessions")
}

/// How a host is connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    Serial,
    Tcp,
    Ble,
}

/// A connection of the file, by its name.
struct Connection {
    stream: FakeDevice,
    link: Link,
    /// The host has gone away: what the device sends is lost.
    gone: bool,
}

/// One file played to the fake device.
struct Player {
    name: String,
    device: Vec<String>,
    pins: Vec<(u8, String, String)>,
    settings: Vec<Vec<String>>,
    state: Option<Arc<Mutex<FakeState>>>,
    /// The device clock, in µs.
    clock: u64,
    connections: BTreeMap<String, Connection>,
    using: String,
    /// The `<` lines expected since the last step, with their connection
    /// and the line number in the file.
    expected: Vec<(String, usize, Line)>,
    /// The file's session ids and the device's.
    sessions: HashMap<String, String>,
}

impl Player {
    fn state(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.state
            .as_ref()
            .expect("the device is powered on")
            .lock()
            .unwrap()
    }

    /// The text with the file's session ids replaced by the device's.
    fn mapped(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for (file, device) in &self.sessions {
            text = text.replace(file.as_str(), device);
        }
        text
    }

    /// Everything the device sends now, per connection; what it sends to a
    /// host gone is dropped. The clock does not move meanwhile.
    fn drain(&mut self) -> Vec<(String, String)> {
        let mut sent = Vec::new();
        for (name, connection) in &mut self.connections {
            let mut bytes = Vec::new();
            let mut buffer = [0u8; 256];
            loop {
                {
                    let state = connection.stream.0.lock().unwrap();
                    // A restart waits for the file's `@restart`.
                    if state.restarting
                        && state
                            .buffers
                            .get(&connection.stream.1)
                            .is_none_or(|(_, sending)| sending.is_empty())
                    {
                        break;
                    }
                }
                match connection.stream.read(&mut buffer) {
                    Ok(n) => bytes.extend_from_slice(&buffer[..n]),
                    Err(_) => break,
                }
            }
            if connection.gone {
                continue;
            }
            let text = String::from_utf8_lossy(&bytes).into_owned();
            sent.extend(
                text.lines()
                    .map(|line| (name.clone(), line.trim_end_matches('\r').to_owned())),
            );
        }
        if let Some(state) = &self.state {
            let mut state = state.lock().unwrap();
            state.now = self.clock;
            state.idle_reads = 0;
        }
        sent
    }

    /// Checks what the device sent since the last step against the file.
    fn check(&mut self) -> Result<(), String> {
        let sent = self.drain();
        let expected = std::mem::take(&mut self.expected);
        let mut sent = sent
            .into_iter()
            .map(|(name, text)| {
                let (line, signed) =
                    Line::parse_signed(&text).map_err(|e| format!("{name}: {text:?}: {e:?}"))?;
                if !signed {
                    return Err(format!("{name}: {text:?} has no checksum"));
                }
                Ok((name, line))
            })
            .filter(|line| {
                !matches!(line, Ok((_, line)) if matches!(line.kind, Kind::Tick | Kind::Log))
            })
            .collect::<Result<Vec<_>, _>>()?;
        for (name, number, want) in expected {
            let at = sent.iter().position(|(on, _)| *on == name);
            let Some(at) = at else {
                return Err(format!(
                    "line {number}: {name}: nothing sent, {want:?} wanted"
                ));
            };
            let (_, got) = sent.remove(at);
            self.compare(number, &want, &got)?;
        }
        if let Some((name, line)) = sent.first() {
            return Err(format!("{name}: {line:?} sent, nothing wanted"));
        }
        Ok(())
    }

    fn compare(&mut self, number: usize, want: &Line, got: &Line) -> Result<(), String> {
        let differ = || format!("line {number}: {got:?} sent, {want:?} wanted");
        if want.kind != got.kind
            || want.number != got.number
            || want.fields.len() != got.fields.len()
        {
            return Err(differ());
        }
        let err = want.fields.first().is_some_and(|word| word == "ERR");
        for (index, (want, got)) in want.fields.iter().zip(&got.fields).enumerate() {
            // The text after an ERR's code is not compared.
            if err && index > 1 {
                continue;
            }
            if let (Some(file), Some(device)) =
                (want.strip_prefix("session="), got.strip_prefix("session="))
            {
                let hex16 = device.len() == 16
                    && device
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b));
                let known = self.sessions.get(file);
                let reused = self.sessions.iter().any(|(f, d)| d == device && f != file);
                if !hex16 || known.is_some_and(|known| known != device) || reused {
                    return Err(differ());
                }
                self.sessions.insert(file.to_owned(), device.to_owned());
                continue;
            }
            if want != got {
                return Err(differ());
            }
        }
        Ok(())
    }

    fn send(&mut self, text: &str) -> Result<(), String> {
        let text = self.mapped(text);
        let Some(connection) = self.connections.get_mut(&self.using) else {
            return Err(format!("{} is not connected", self.using));
        };
        connection.stream.0.lock().unwrap().serial = connection.link == Link::Serial;
        connection
            .stream
            .write_all(format!("{text}\n").as_bytes())
            .map_err(|e| format!("{} broken: {e}", self.using))
    }

    fn power_on(&mut self) {
        let (main, state) = FakeDevice::new();
        {
            let mut fake = state.lock().unwrap();
            fake.proto = "1.0".into();
            fake.caps = vec!["io".into()];
            for word in &self.device {
                let (key, value) = word.split_once('=').unwrap_or((word, ""));
                match key {
                    "fw" => fake.firmware = value.into(),
                    "board" => fake.board = value.into(),
                    "uid" => fake.uid = value.into(),
                    "boot" => fake.boot = value.into(),
                    "persist" => fake.caps.push("persist".into()),
                    "update" => {
                        let (max, chunk) = value.split_once('/').unwrap();
                        fake.update_max = max.parse().unwrap();
                        fake.update_chunk = chunk.parse().unwrap();
                        fake.caps.push(format!("update max={max}"));
                    }
                    // Its buffer holds every event.
                    "buffer" => {}
                    other => panic!("{}: @device {other} unknown", self.name),
                }
            }
            if !self.settings.is_empty() {
                fake.caps.push("settings".into());
            }
            fake.pins = self.pins.clone();
            fake.settings = self.settings.clone();
            fake.now = self.clock;
            fake.idle_reads = 0;
            // The first connection, if serial, is this one.
            fake.open.clear();
        }
        self.state = Some(state);
        drop(main);
    }

    fn connect(&mut self, link: Link, name: &str) {
        if let Some(connection) = self.connections.get_mut(name)
            && link == Link::Serial
            && connection.link == Link::Serial
        {
            // The same serial link to the device.
            connection.gone = false;
            self.using = name.to_owned();
            return;
        }
        let state = self.state.clone().expect("the device is powered on");
        let stream = FakeDevice::connect(&state).expect("connected");
        if link == Link::Serial {
            state.lock().unwrap().serial_links.push(stream.1);
        }
        self.connections.insert(
            name.to_owned(),
            Connection {
                stream,
                link,
                gone: false,
            },
        );
        self.using = name.to_owned();
    }

    fn directive(&mut self, words: &[String]) -> Result<(), String> {
        let rest = &words[1..];
        match words[0].as_str() {
            "@device" => self.device = rest.to_vec(),
            "@pin" => self
                .pins
                .push((rest[0].parse().unwrap(), rest[1].clone(), rest[2].clone())),
            "@setting" => {
                let line = Line::parse(&format!("R1 SETTING {}", rest.join(" "))).unwrap();
                self.settings.push(line.fields);
            }
            "@power-on" => self.power_on(),
            "@at" => {
                self.clock = self.clock.max(rest[0].parse().unwrap());
                if let Some(state) = &self.state {
                    state.lock().unwrap().advance_to(self.clock);
                }
            }
            "@edge" => {
                let level = parse_level(&rest[1]).unwrap();
                self.clock = self.clock.max(rest[2].parse().unwrap());
                let pin = rest[0].parse().unwrap();
                let clock = self.clock;
                let mut state = self.state();
                state.advance_to(clock);
                state.edge(pin, level);
            }
            "@level" => {
                let level = parse_level(&rest[1]).unwrap();
                let pin = rest[0].parse().unwrap();
                self.state().edge(pin, level);
            }
            "@connect" => {
                let (link, name) = match rest.first().map(String::as_str) {
                    Some("tcp") => (Link::Tcp, rest.get(1)),
                    Some("ble") => (Link::Ble, rest.get(1)),
                    _ => (Link::Serial, rest.first()),
                };
                let name = name.map_or("main", String::as_str).to_owned();
                self.connect(link, &name);
            }
            "@use" => self.using = rest[0].clone(),
            "@disconnect" => {
                let name = rest.first().unwrap_or(&self.using).clone();
                let connection = self.connections.get_mut(&name).expect("connected");
                connection.gone = true;
                if connection.link != Link::Serial {
                    let id = connection.stream.1;
                    connection.stream.0.lock().unwrap().close(id);
                    self.connections.remove(&name);
                }
            }
            "@closed" => {
                let connection = &self.connections[&rest[0]];
                let id = connection.stream.1;
                if connection.stream.0.lock().unwrap().open.contains(&id) {
                    return Err(format!("{} still open", rest[0]));
                }
                self.connections.remove(&rest[0]);
            }
            "@out" => {
                let pin: u8 = rest[0].parse().unwrap();
                let want = parse_level(&rest[1]);
                let got = self.state().outputs.get(&pin).copied();
                if got != want {
                    return Err(format!("output {pin} is {got:?}, {want:?} wanted"));
                }
            }
            "@nonce" => {
                let nonce = (0..rest[0].len())
                    .step_by(2)
                    .map(|at| u8::from_str_radix(&rest[0][at..at + 2], 16).unwrap())
                    .collect();
                self.state().next_nonce = Some(nonce);
            }
            "@restart" => {
                self.clock = 0;
                let mut state = self.state();
                state.now = 0;
                state.restart();
                for word in rest {
                    if let Some(boot) = word.strip_prefix("boot=") {
                        state.boot = boot.into();
                    } else if let Some(firmware) = word.strip_prefix("fw=") {
                        // Back at the firmware before: the one on trial
                        // was not kept.
                        if state.on_trial_from.as_deref() == Some(firmware) {
                            state.on_trial_from = None;
                        }
                        state.firmware = firmware.into();
                    }
                }
                drop(state);
                // Every connection is gone with the restart.
                self.connections.clear();
            }
            "@change" => {
                let changes: Vec<(String, String)> = rest
                    .iter()
                    .map(|change| {
                        let (key, value) = change.split_once('=').unwrap_or((change, ""));
                        (key.to_owned(), value.to_owned())
                    })
                    .collect();
                self.state().change_settings(&changes);
            }
            "@keep" => self.state().keep(),
            "@corrupt-image" => {
                let mut state = self.state();
                let block = state
                    .update
                    .as_mut()
                    .and_then(|update| update.blocks.values_mut().next());
                if let Some(byte) = block.and_then(|block| block.first_mut()) {
                    *byte ^= 0xFF;
                }
            }
            "@taken" | "@end" => {}
            other => return Err(format!("{other} unknown")),
        }
        Ok(())
    }

    fn play(path: &Path) -> Result<(), String> {
        let text = fs::read_to_string(path).unwrap();
        let mut player = Player {
            name: path.display().to_string(),
            device: Vec::new(),
            pins: Vec::new(),
            settings: Vec::new(),
            state: None,
            clock: 0,
            connections: BTreeMap::new(),
            using: "main".into(),
            expected: Vec::new(),
            sessions: HashMap::new(),
        };
        let name = player.name.clone();
        for (index, line) in text.lines().enumerate() {
            let number = index + 1;
            let parse =
                |rest: &str| Line::parse(rest).unwrap_or_else(|e| panic!("{name}:{number}: {e:?}"));
            if line.is_empty() || line.starts_with('#') || line.starts_with("<! ") {
                continue;
            }
            if let Some(rest) = line.strip_prefix("< ").or(line.strip_prefix("<- ")) {
                let want = parse(rest);
                if !matches!(want.kind, Kind::Tick | Kind::Log) {
                    player.expected.push((player.using.clone(), number, want));
                }
                continue;
            }
            // Every other line is a step: what came before it is checked.
            player
                .check()
                .map_err(|e| format!("before line {number}: {e}"))?;
            if line.starts_with("@for ") {
                continue;
            } else if let Some(rest) = line.strip_prefix("> ") {
                let text = player.mapped(rest);
                player
                    .send(&parse(&text).encode())
                    .map_err(|e| format!("line {number}: {e}"))?;
            } else if let Some(rest) = line.strip_prefix(">! ") {
                player
                    .send(rest)
                    .map_err(|e| format!("line {number}: {e}"))?;
            } else if line.starts_with('@') {
                let words: Vec<String> = line.split(' ').map(str::to_owned).collect();
                player
                    .directive(&words)
                    .map_err(|e| format!("line {number}: {e}"))?;
            } else {
                panic!("{}:{number}: unknown line", player.name);
            }
        }
        player.check().map_err(|e| format!("at the end: {e}"))
    }
}

fn for_devices(path: &Path) -> bool {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("@for "))
        .is_some_and(|ends| ends.split(' ').any(|end| end == "device"))
}

#[test]
fn the_fake_plays_the_device_in_every_session_vector() {
    let mut files: Vec<PathBuf> = fs::read_dir(folder())
        .expect("the osrp submodule is checked out")
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "txt"))
        .filter(|path| for_devices(path))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    let mut failures = Vec::new();
    for path in &files {
        let name = path.file_name().unwrap().to_str().unwrap();
        let skipped = SKIPPED.iter().any(|(file, _)| *file == name);
        let played = std::panic::catch_unwind(|| Player::play(path))
            .unwrap_or_else(|_| Err("panicked".into()));
        match (played, skipped) {
            (Ok(()), false) | (Err(_), true) => {}
            (Err(e), false) => failures.push(format!("{name}: {e}")),
            (Ok(()), true) => failures.push(format!("{name}: passes, take it off SKIPPED")),
        }
    }
    for (file, _) in SKIPPED {
        assert!(
            files.iter().any(|path| path.ends_with(file)),
            "{file} is no device vector"
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
