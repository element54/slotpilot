//! The fake device's configuration (section 4.3): each line checked alone
//! as it comes, the whole checked at `CFG END`, and its canonical form.

use slotpilot_cc_wiring::Level;

use crate::cfg::{DEFAULT_WATCHDOG_MS, MAX_WATCHDOG_MS, MIN_WATCHDOG_MS};
use crate::message::{MAX_PIN, level_text, number, parse_level};

/// The longest debounce time an input takes, in µs.
const MAX_DEBOUNCE_US: u64 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pull {
    None,
    Up,
    Down,
}

/// `CFG IN`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Input {
    pub pin: u8,
    pub pull: Pull,
    pub debounce: u64,
}

/// `CFG OUT`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Output {
    pub pin: u8,
    pub init: Level,
    pub safe: Level,
}

/// `CFG LINK`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Link {
    pub input: u8,
    pub output: u8,
    pub when: Level,
    pub set: Level,
    pub latch: bool,
}

/// A configuration, collected or in force.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Config {
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    pub links: Vec<Link>,
    pub watchdog_ms: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            inputs: Vec::new(),
            outputs: Vec::new(),
            links: Vec::new(),
            watchdog_ms: DEFAULT_WATCHDOG_MS,
        }
    }
}

/// A pin number as OSRP writes it: 1–128.
pub(super) fn parse_pin(text: &str) -> Option<u8> {
    number::<u8>(text).filter(|pin| (1..=MAX_PIN).contains(pin))
}

/// The `key=value` fields of a configuration line after its arguments,
/// each key once.
fn fields(words: &[String]) -> Option<Vec<(&str, &str)>> {
    let mut fields: Vec<(&str, &str)> = Vec::new();
    for word in words {
        let (key, value) = word.split_once('=')?;
        if key.is_empty() || fields.iter().any(|(k, _)| *k == key) {
            return None;
        }
        fields.push((key, value));
    }
    Some(fields)
}

/// What a pin can do, from its capabilities as `PINS` lists them.
fn pin_can(pins: &[(u8, String, String)], pin: u8, what: &str) -> Option<bool> {
    pins.iter()
        .find(|(id, ..)| *id == pin)
        .map(|(_, _, caps)| caps.split(',').any(|cap| cap == what))
}

impl Config {
    /// Reads the configuration of `lines` (as `cfg` keeps them, each the
    /// words after `CFG`), lines it cannot read left out.
    pub fn from_lines(lines: &[String]) -> Config {
        let mut config = Config::default();
        for line in lines {
            let words: Vec<String> = line.split(' ').map(str::to_owned).collect();
            let _ = config.add(&words, None);
        }
        config
    }

    /// Adds the configuration line `words` (after `CFG`), checked alone
    /// against the device's pins if given; the error code if it is wrong.
    pub fn add(
        &mut self,
        words: &[String],
        pins: Option<&[(u8, String, String)]>,
    ) -> Result<(), &'static str> {
        let can = |pin: u8, what: &str| match pins {
            None => Ok(()),
            Some(pins) => match pin_can(pins, pin, what) {
                None => Err("no_such_pin"),
                Some(false) => Err("pin_cannot"),
                Some(true) => Ok(()),
            },
        };
        match words.first().map(String::as_str) {
            Some("IN") => {
                let pin = words.get(1).and_then(|pin| parse_pin(pin));
                let fields = fields(words.get(2..).unwrap_or_default());
                let (Some(pin), Some(fields)) = (pin, fields) else {
                    return Err("bad_args");
                };
                let mut input = Input {
                    pin,
                    pull: Pull::None,
                    debounce: 0,
                };
                for (key, value) in fields {
                    match (key, value) {
                        ("pull", "up") => input.pull = Pull::Up,
                        ("pull", "down") => input.pull = Pull::Down,
                        ("pull", "none") => input.pull = Pull::None,
                        ("debounce", us) => {
                            input.debounce = number::<u64>(us)
                                .filter(|us| *us <= MAX_DEBOUNCE_US)
                                .ok_or("bad_args")?;
                        }
                        _ => return Err("bad_args"),
                    }
                }
                can(pin, "in")?;
                match input.pull {
                    Pull::Up => can(pin, "pullup")?,
                    Pull::Down => can(pin, "pulldown")?,
                    Pull::None => {}
                }
                self.inputs.retain(|other| other.pin != pin);
                self.inputs.push(input);
            }
            Some("OUT") => {
                let pin = words.get(1).and_then(|pin| parse_pin(pin));
                let fields = fields(words.get(2..).unwrap_or_default());
                let (Some(pin), Some(fields)) = (pin, fields) else {
                    return Err("bad_args");
                };
                let (mut init, mut safe) = (Level::Low, None);
                for (key, value) in fields {
                    let level = parse_level(value).ok_or("bad_args")?;
                    match key {
                        "init" => init = level,
                        "safe" => safe = Some(level),
                        _ => return Err("bad_args"),
                    }
                }
                can(pin, "out")?;
                self.outputs.retain(|other| other.pin != pin);
                self.outputs.push(Output {
                    pin,
                    init,
                    safe: safe.unwrap_or(init),
                });
            }
            Some("LINK") => {
                let input = words.get(1).and_then(|pin| parse_pin(pin));
                let output = words.get(2).and_then(|pin| parse_pin(pin));
                let fields = fields(words.get(3..).unwrap_or_default());
                let (Some(input), Some(output), Some(fields)) = (input, output, fields) else {
                    return Err("bad_args");
                };
                let (mut when, mut set, mut latch) = (None, None, true);
                for (key, value) in fields {
                    match (key, value) {
                        ("when", level) => when = Some(parse_level(level).ok_or("bad_args")?),
                        ("set", level) => set = Some(parse_level(level).ok_or("bad_args")?),
                        ("mode", "latch") => latch = true,
                        ("mode", "follow") => latch = false,
                        _ => return Err("bad_args"),
                    }
                }
                let (Some(when), Some(set)) = (when, set) else {
                    return Err("bad_args");
                };
                if let Some(pins) = pins
                    && (pin_can(pins, input, "in").is_none()
                        || pin_can(pins, output, "out").is_none())
                {
                    return Err("no_such_pin");
                }
                self.links.push(Link {
                    input,
                    output,
                    when,
                    set,
                    latch,
                });
            }
            Some("WATCHDOG") => {
                let ms = match words {
                    [_, ms] => number::<u32>(ms),
                    _ => None,
                };
                self.watchdog_ms = ms
                    .filter(|ms| (MIN_WATCHDOG_MS..=MAX_WATCHDOG_MS).contains(ms))
                    .ok_or("bad_args")?;
            }
            _ => return Err("bad_args"),
        }
        Ok(())
    }

    /// Checks the lines together, as `CFG END` does.
    pub fn check(&self) -> Result<(), &'static str> {
        let mut used = Vec::new();
        for pin in self
            .inputs
            .iter()
            .map(|i| i.pin)
            .chain(self.outputs.iter().map(|o| o.pin))
        {
            if used.contains(&pin) {
                return Err("pin_in_use");
            }
            used.push(pin);
        }
        for link in &self.links {
            if self.input(link.input).is_none() || self.output(link.output).is_none() {
                return Err("not_configured");
            }
        }
        for (at, link) in self.links.iter().enumerate() {
            let twice = self.links[..at]
                .iter()
                .any(|before| before.input == link.input && before.output == link.output);
            if twice || self.output(link.output).is_some_and(|o| o.safe != link.set) {
                return Err("bad_args");
            }
        }
        Ok(())
    }

    pub fn input(&self, pin: u8) -> Option<&Input> {
        self.inputs.iter().find(|input| input.pin == pin)
    }

    pub fn output(&self, pin: u8) -> Option<&Output> {
        self.outputs.iter().find(|output| output.pin == pin)
    }

    /// The canonical form, one line each without its `\n`.
    pub fn canonical(&self) -> Vec<String> {
        let mut inputs = self.inputs.clone();
        inputs.sort_by_key(|input| input.pin);
        let mut outputs = self.outputs.clone();
        outputs.sort_by_key(|output| output.pin);
        let mut lines = Vec::new();
        for input in inputs {
            let mut line = format!("IN {}", input.pin);
            match input.pull {
                Pull::Up => line.push_str(" pull=up"),
                Pull::Down => line.push_str(" pull=down"),
                Pull::None => {}
            }
            if input.debounce != 0 {
                line.push_str(&format!(" debounce={}", input.debounce));
            }
            lines.push(line);
        }
        for output in outputs {
            let mut line = format!("OUT {}", output.pin);
            if output.init != Level::Low {
                line.push_str(&format!(" init={}", level_text(output.init)));
            }
            if output.safe != output.init {
                line.push_str(&format!(" safe={}", level_text(output.safe)));
            }
            lines.push(line);
        }
        for link in &self.links {
            let mut line = format!(
                "LINK {} {} when={} set={}",
                link.input,
                link.output,
                level_text(link.when),
                level_text(link.set)
            );
            if !link.latch {
                line.push_str(" mode=follow");
            }
            lines.push(line);
        }
        if self.watchdog_ms != DEFAULT_WATCHDOG_MS {
            lines.push(format!("WATCHDOG {}", self.watchdog_ms));
        }
        lines
    }

    /// Its id (section 4.3).
    pub fn id(&self) -> String {
        let text: String = self
            .canonical()
            .iter()
            .map(|line| format!("{line}\n"))
            .collect();
        crate::cfg::id_of(&text)
    }
}
