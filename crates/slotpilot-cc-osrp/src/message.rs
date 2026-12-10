//! What OSRP lines mean: the host's commands and what the device sends.

use slotpilot_cc_wiring::Level;

use crate::line::{Kind, Line};

/// The protocol major version this connector speaks.
pub const MAJOR: u32 = 1;
/// The highest pin number OSRP allows.
pub const MAX_PIN: u8 = 128;

/// A pull resistor on an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pull {
    None,
    Up,
    Down,
}

/// A command of the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Hello {
        major: u32,
    },
    Caps,
    Pins,
    CfgBegin,
    CfgIn {
        pin: u8,
        pull: Pull,
        debounce_us: u32,
    },
    CfgOut {
        pin: u8,
        init: Level,
        safe: Level,
    },
    /// Links `input` to `output` in the device: when the input reaches
    /// `when`, the output is held at `set`, until released (`latch`) or
    /// while the input stays there.
    CfgLink {
        input: u8,
        output: u8,
        when: Level,
        set: Level,
        latch: bool,
    },
    CfgWatchdog {
        ms: u32,
    },
    CfgEnd {
        save: bool,
    },
    Start {
        from: u32,
    },
    /// Sets these outputs at once.
    Out(Vec<(u8, Level)>),
    /// Releases these outputs held by links.
    Release(Vec<u8>),
    Io,
    Ping,
    Time,
    Bye,
}

fn level(level: Level) -> &'static str {
    match level {
        Level::High => "H",
        Level::Low => "L",
    }
}

impl Command {
    /// The command's words.
    pub fn words(&self) -> Vec<String> {
        let words: Vec<String> = match self {
            Command::Hello { major } => vec!["HELLO".into(), major.to_string()],
            Command::Caps => vec!["CAPS".into()],
            Command::Pins => vec!["PINS".into()],
            Command::CfgBegin => vec!["CFG".into(), "BEGIN".into()],
            Command::CfgIn {
                pin,
                pull,
                debounce_us,
            } => {
                let pull = match pull {
                    Pull::None => "none",
                    Pull::Up => "up",
                    Pull::Down => "down",
                };
                vec![
                    "CFG".into(),
                    "IN".into(),
                    pin.to_string(),
                    format!("pull={pull}"),
                    format!("debounce={debounce_us}"),
                ]
            }
            Command::CfgOut { pin, init, safe } => vec![
                "CFG".into(),
                "OUT".into(),
                pin.to_string(),
                format!("init={}", level(*init)),
                format!("safe={}", level(*safe)),
            ],
            Command::CfgLink {
                input,
                output,
                when,
                set,
                latch,
            } => vec![
                "CFG".into(),
                "LINK".into(),
                input.to_string(),
                output.to_string(),
                format!("when={}", level(*when)),
                format!("set={}", level(*set)),
                format!("mode={}", if *latch { "latch" } else { "follow" }),
            ],
            Command::Release(outputs) => std::iter::once("RELEASE".to_owned())
                .chain(outputs.iter().map(u8::to_string))
                .collect(),
            Command::CfgWatchdog { ms } => vec!["CFG".into(), "WATCHDOG".into(), ms.to_string()],
            Command::CfgEnd { save } => {
                let mut words = vec!["CFG".to_owned(), "END".to_owned()];
                if *save {
                    words.push("save=1".into());
                }
                words
            }
            Command::Start { from } => vec!["START".into(), format!("from={from}")],
            Command::Out(outputs) => std::iter::once("OUT".to_owned())
                .chain(
                    outputs
                        .iter()
                        .map(|(pin, value)| format!("{pin}={}", level(*value))),
                )
                .collect(),
            Command::Io => vec!["IO".into()],
            Command::Ping => vec!["PING".into()],
            Command::Time => vec!["TIME".into()],
            Command::Bye => vec!["BYE".into()],
        };
        words
    }

    /// The command as line number `id`.
    pub fn line(&self, id: u16) -> Line {
        Line::new(Kind::Command, Some(u32::from(id)), self.words())
    }
}

/// A line of a response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// A data line before the final one: its words.
    Data(Vec<String>),
    /// The final line `OK`: its fields after `OK`.
    Ok(Vec<String>),
    /// The final line `ERR`.
    Err { code: String, text: Option<String> },
}

/// An event of the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A configured input changed to `level` at device time `at` (µs).
    Input { pin: u8, level: Level, at: u64 },
    /// The device dropped `count` events because its buffer was full.
    Lost { count: u32, at: u64 },
    /// A link holds `output` (`held`) or released it.
    Link { output: u8, held: bool, at: u64 },
    /// The watchdog switched the outputs to their safe state.
    Safe { at: u64 },
    /// An event this connector does not know: its words.
    Unknown(Vec<String>),
}

/// Something the device sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FromDevice {
    Reply {
        id: u16,
        reply: Reply,
    },
    Event {
        seq: u32,
        event: Event,
    },
    /// The device clock now (µs).
    Tick {
        at: u64,
    },
    Log {
        level: String,
        text: String,
    },
}

/// Why a line from the device makes no sense.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Malformed(pub String);

fn parse_level(text: &str) -> Option<Level> {
    match text {
        "H" => Some(Level::High),
        "L" => Some(Level::Low),
        _ => None,
    }
}

/// The value of `key=value` among `fields`, if given.
pub fn field<'a>(fields: &'a [String], key: &str) -> Option<&'a str> {
    fields.iter().find_map(|field| {
        field
            .split_once('=')
            .filter(|(k, _)| *k == key)
            .map(|(_, value)| value)
    })
}

impl FromDevice {
    /// What `line` from the device means.
    pub fn from_line(line: Line) -> Result<FromDevice, Malformed> {
        let bad = || Malformed(format!("{line:?}"));
        let fields = &line.fields;
        match line.kind {
            Kind::Response => {
                let id = u16::try_from(line.number.ok_or_else(bad)?).map_err(|_| bad())?;
                let reply = match fields[0].as_str() {
                    "OK" => Reply::Ok(fields[1..].to_vec()),
                    "ERR" => Reply::Err {
                        code: fields.get(1).cloned().ok_or_else(bad)?,
                        text: fields.get(2).cloned(),
                    },
                    _ => Reply::Data(fields.clone()),
                };
                Ok(FromDevice::Reply { id, reply })
            }
            Kind::Event => {
                let seq = line.number.ok_or_else(bad)?;
                let event = match fields[0].as_str() {
                    "IN" if fields.len() >= 4 => Event::Input {
                        pin: fields[1].parse().map_err(|_| bad())?,
                        level: parse_level(&fields[2]).ok_or_else(bad)?,
                        at: fields[3].parse().map_err(|_| bad())?,
                    },
                    "LOST" if fields.len() >= 3 => Event::Lost {
                        count: fields[1].parse().map_err(|_| bad())?,
                        at: fields[2].parse().map_err(|_| bad())?,
                    },
                    "LINK" if fields.len() >= 4 => Event::Link {
                        output: fields[1].parse().map_err(|_| bad())?,
                        held: match fields[2].as_str() {
                            "held" => true,
                            "released" => false,
                            _ => return Err(bad()),
                        },
                        at: fields[3].parse().map_err(|_| bad())?,
                    },
                    "SAFE" if fields.len() >= 2 => Event::Safe {
                        at: fields[1].parse().map_err(|_| bad())?,
                    },
                    "IN" | "LOST" | "LINK" | "SAFE" => return Err(bad()),
                    _ => Event::Unknown(fields.clone()),
                };
                Ok(FromDevice::Event { seq, event })
            }
            Kind::Tick => Ok(FromDevice::Tick {
                at: fields
                    .first()
                    .and_then(|t| t.parse().ok())
                    .ok_or_else(bad)?,
            }),
            Kind::Log => Ok(FromDevice::Log {
                level: fields.first().cloned().unwrap_or_default(),
                text: fields.get(1).cloned().unwrap_or_default(),
            }),
            Kind::Command | Kind::Ack | Kind::Nack => Err(bad()),
        }
    }
}

/// What the device said about itself in answer to `HELLO`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    /// Its protocol version, major and minor.
    pub proto: (u32, u32),
    pub firmware: String,
    pub board: String,
    pub uid: String,
    pub name: String,
    /// The id of this start of the device.
    pub boot: String,
    /// The checksum of its configuration in force, 0 for none.
    pub cfg: u16,
    /// The last event number given.
    pub last: u32,
}

impl Hello {
    /// Reads the fields of the `OK` answering `HELLO`.
    pub fn from_fields(fields: &[String]) -> Result<Hello, Malformed> {
        let bad = |what: &str| Malformed(format!("HELLO answer without a valid {what}"));
        let proto = field(fields, "proto")
            .and_then(|proto| proto.split_once('.'))
            .and_then(|(major, minor)| Some((major.parse().ok()?, minor.parse().ok()?)))
            .ok_or_else(|| bad("proto"))?;
        let text = |key| field(fields, key).unwrap_or_default().to_owned();
        Ok(Hello {
            proto,
            firmware: text("fw"),
            board: text("board"),
            uid: text("uid"),
            name: text("name"),
            boot: text("boot"),
            cfg: match field(fields, "cfg") {
                None => 0,
                Some(cfg) => u16::from_str_radix(cfg, 16).map_err(|_| bad("cfg"))?,
            },
            last: field(fields, "last")
                .unwrap_or("0")
                .parse()
                .map_err(|_| bad("last"))?,
        })
    }
}

/// A pin the device offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub id: u8,
    pub label: String,
    pub input: bool,
    pub output: bool,
    pub pull_up: bool,
    pub pull_down: bool,
}

impl Pin {
    /// Reads a `PIN <id> <label> <caps>` data line.
    pub fn from_words(words: &[String]) -> Option<Pin> {
        let [word, id, label, caps, ..] = words else {
            return None;
        };
        if word != "PIN" {
            return None;
        }
        let id: u8 = id.parse().ok().filter(|id| (1..=MAX_PIN).contains(id))?;
        let has = |cap: &str| caps.split(',').any(|c| c == cap);
        Some(Pin {
            id,
            label: label.clone(),
            input: has("in"),
            output: has("out"),
            pull_up: has("pullup"),
            pull_down: has("pulldown"),
        })
    }
}

/// Reads a `LEVEL <pin> <level>` data line.
pub fn level_line(words: &[String]) -> Option<(u8, Level)> {
    let [word, pin, value, ..] = words else {
        return None;
    };
    (word == "LEVEL").then_some(())?;
    Some((pin.parse().ok()?, parse_level(value)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_owned).collect()
    }

    fn device(text: &str) -> FromDevice {
        FromDevice::from_line(Line::parse(text).unwrap()).unwrap()
    }

    #[test]
    fn commands_are_written_as_the_specification_shows() {
        let cases = [
            (Command::Hello { major: 1 }, "HELLO 1"),
            (Command::CfgBegin, "CFG BEGIN"),
            (
                Command::CfgIn {
                    pin: 4,
                    pull: Pull::Up,
                    debounce_us: 500,
                },
                "CFG IN 4 pull=up debounce=500",
            ),
            (
                Command::CfgOut {
                    pin: 6,
                    init: Level::High,
                    safe: Level::Low,
                },
                "CFG OUT 6 init=H safe=L",
            ),
            (Command::CfgWatchdog { ms: 2000 }, "CFG WATCHDOG 2000"),
            (
                Command::CfgLink {
                    input: 5,
                    output: 3,
                    when: Level::Low,
                    set: Level::Low,
                    latch: true,
                },
                "CFG LINK 5 3 when=L set=L mode=latch",
            ),
            (Command::Release(vec![3, 4]), "RELEASE 3 4"),
            (Command::CfgEnd { save: false }, "CFG END"),
            (Command::CfgEnd { save: true }, "CFG END save=1"),
            (Command::Start { from: 1 }, "START from=1"),
            (
                Command::Out(vec![(5, Level::High), (6, Level::Low)]),
                "OUT 5=H 6=L",
            ),
            (Command::Ping, "PING"),
            (Command::Bye, "BYE"),
        ];
        for (command, text) in cases {
            assert_eq!(command.words(), words(text));
        }
        assert_eq!(
            Command::Ping.line(9),
            Line::new(Kind::Command, Some(9), words("PING"))
        );
    }

    #[test]
    fn device_lines_are_understood() {
        assert_eq!(
            device("E1 IN 4 L 1734550"),
            FromDevice::Event {
                seq: 1,
                event: Event::Input {
                    pin: 4,
                    level: Level::Low,
                    at: 1_734_550
                }
            }
        );
        assert_eq!(
            device("E9 LOST 3 2000000"),
            FromDevice::Event {
                seq: 9,
                event: Event::Lost {
                    count: 3,
                    at: 2_000_000
                }
            }
        );
        assert_eq!(
            device("E10 SAFE 4000000"),
            FromDevice::Event {
                seq: 10,
                event: Event::Safe { at: 4_000_000 }
            }
        );
        assert_eq!(
            device("E10 CAR 1 3 99"),
            FromDevice::Event {
                seq: 10,
                event: Event::Unknown(words("CAR 1 3 99"))
            }
        );
        assert_eq!(device("T 1520003"), FromDevice::Tick { at: 1_520_003 });
        assert_eq!(
            device("E3 LINK 6 held 500"),
            FromDevice::Event {
                seq: 3,
                event: Event::Link {
                    output: 6,
                    held: true,
                    at: 500
                }
            }
        );
        assert!(FromDevice::from_line(Line::parse("E3 LINK 6 maybe 500").unwrap()).is_err());
        assert_eq!(
            device(r#"R13 ERR no_such_pin "no pin 70""#),
            FromDevice::Reply {
                id: 13,
                reply: Reply::Err {
                    code: "no_such_pin".into(),
                    text: Some("no pin 70".into())
                }
            }
        );
        assert_eq!(
            device("R2 CAP io"),
            FromDevice::Reply {
                id: 2,
                reply: Reply::Data(words("CAP io"))
            }
        );
        assert!(FromDevice::from_line(Line::parse("E1 IN 4 X 5").unwrap()).is_err());
        assert!(FromDevice::from_line(Line::parse("C1 HELLO 1").unwrap()).is_err());
    }

    #[test]
    fn hello_answers_are_read() {
        let FromDevice::Reply {
            reply: Reply::Ok(fields),
            ..
        } = device(
            r#"R1 OK proto=1.0 fw=0.1.0 board=esp32-s3 uid=7C1F0A93D2E4 name="Basement" boot=5D21A7F0 cfg=9A3E last=12"#,
        )
        else {
            panic!()
        };
        assert_eq!(
            Hello::from_fields(&fields),
            Ok(Hello {
                proto: (1, 0),
                firmware: "0.1.0".into(),
                board: "esp32-s3".into(),
                uid: "7C1F0A93D2E4".into(),
                name: "Basement".into(),
                boot: "5D21A7F0".into(),
                cfg: 0x9A3E,
                last: 12,
            })
        );
        assert!(Hello::from_fields(&words("fw=1")).is_err());
    }

    #[test]
    fn pins_and_levels_are_read() {
        assert_eq!(
            Pin::from_words(&words("PIN 4 GPIO4 in,out,pullup")),
            Some(Pin {
                id: 4,
                label: "GPIO4".into(),
                input: true,
                output: true,
                pull_up: true,
                pull_down: false,
            })
        );
        assert_eq!(
            Pin::from_words(&words("PIN 128 A73 in")).map(|pin| pin.id),
            Some(128)
        );
        assert_eq!(Pin::from_words(&words("PIN 129 X in")), None);
        assert_eq!(Pin::from_words(&words("CAP io")), None);
        assert_eq!(level_line(&words("LEVEL 46 H")), Some((46, Level::High)));
    }
}
