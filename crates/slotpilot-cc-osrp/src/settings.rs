//! Device settings (section 4.8 of the specification): what a firmware
//! lets people choose besides the configuration, described by the device
//! itself so that a host shows and changes them without knowing them.

use crate::message::{field, number};

/// The most bytes a `text` or `secret` setting may hold.
pub const MAX_TEXT: u32 = 64;

/// What values a setting takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// `0` or `1`.
    Bool,
    /// A whole number from `min` to `max`, `min` plus a multiple of `step`.
    Int {
        min: i64,
        max: i64,
        step: i64,
        unit: Option<String>,
    },
    /// One of `values`.
    Enum { values: Vec<String> },
    /// Any of `values`, each once.
    Set { values: Vec<String> },
    /// A string of at most `max` bytes.
    Text { max: u32 },
    /// As `Text`, but never sent by the device.
    Secret { max: u32 },
    /// A type this host does not know: shown, never changed.
    Unknown(String),
}

/// One setting as `SETTINGS` describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    pub key: String,
    pub kind: Kind,
    /// The value stored, as the device writes it (a `text` unquoted);
    /// `None` for a secret.
    pub value: Option<String>,
    /// For a secret: whether one is stored.
    pub empty: Option<bool>,
    /// Changing it needs a proof (section 7.1).
    pub auth: bool,
    /// A change takes effect only after a restart.
    pub restart: bool,
    /// The value stored waits for a restart.
    pub pending: bool,
    pub group: Option<String>,
    pub label: String,
    pub help: Option<String>,
}

/// Why a value is not one a setting takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueError {
    /// Not a value of this setting.
    BadValue,
    /// Longer than the setting's `max`.
    TooLong,
    /// A setting of a type this host does not know.
    Unknown,
}

impl std::fmt::Display for ValueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ValueError::BadValue => "not a value the setting takes",
            ValueError::TooLong => "longer than the setting takes",
            ValueError::Unknown => "a setting of a type this host does not know",
        })
    }
}

impl std::error::Error for ValueError {}

fn choices(text: &str) -> Vec<String> {
    if text.is_empty() {
        Vec::new()
    } else {
        text.split(',').map(str::to_owned).collect()
    }
}

impl Setting {
    /// Reads a `SETTING <key> <type> …` data line; `None` if it is none or
    /// cannot be read.
    pub fn from_words(words: &[String]) -> Option<Setting> {
        let [word, key, kind, fields @ ..] = words else {
            return None;
        };
        if word != "SETTING" || key.is_empty() {
            return None;
        }
        let get = |name: &str| field(fields, name);
        let int = |name: &str| -> Option<i64> {
            let text = get(name)?;
            match text.strip_prefix('-') {
                Some(rest) if rest != "0" => number::<i64>(rest).map(|n| -n),
                Some(_) => None,
                None => number(text),
            }
        };
        let max_bytes = || {
            get("max")
                .and_then(number::<u32>)
                .filter(|max| (1..=MAX_TEXT).contains(max))
        };
        let kind = match kind.as_str() {
            "bool" => Kind::Bool,
            "int" => {
                let (min, max) = (int("min")?, int("max")?);
                if min > max {
                    return None;
                }
                Kind::Int {
                    min,
                    max,
                    step: get("step")
                        .map_or(Some(1), number::<i64>)
                        .filter(|s| *s >= 1)?,
                    unit: get("unit").map(str::to_owned),
                }
            }
            "enum" => Kind::Enum {
                values: choices(get("values")?),
            },
            "set" => Kind::Set {
                values: choices(get("values")?),
            },
            "text" => Kind::Text { max: max_bytes()? },
            "secret" => Kind::Secret { max: max_bytes()? },
            other => Kind::Unknown(other.to_owned()),
        };
        let flag = |name: &str| get(name) == Some("1");
        let text = |name: &str| get(name).filter(|t| !t.is_empty()).map(str::to_owned);
        Some(Setting {
            key: key.clone(),
            value: (!matches!(kind, Kind::Secret { .. }))
                .then(|| get("value").map(str::to_owned))
                .flatten(),
            empty: matches!(kind, Kind::Secret { .. }).then(|| get("empty") != Some("0")),
            kind,
            auth: flag("auth"),
            restart: flag("restart"),
            pending: flag("pending"),
            group: text("group"),
            label: get("label").unwrap_or(key).to_owned(),
            help: text("help"),
        })
    }

    /// Whether the setting is a secret.
    pub fn is_secret(&self) -> bool {
        matches!(self.kind, Kind::Secret { .. })
    }

    /// `value` as `SET` sends it for this setting, if the setting takes it;
    /// a `set` with its choices in the order of `values`.
    pub fn check(&self, value: &str) -> Result<String, ValueError> {
        match &self.kind {
            Kind::Bool => match value {
                "0" | "1" => Ok(value.to_owned()),
                _ => Err(ValueError::BadValue),
            },
            Kind::Int { min, max, step, .. } => {
                let parsed: i64 = value.parse().map_err(|_| ValueError::BadValue)?;
                let fits = (*min..=*max).contains(&parsed) && (parsed - min) % step == 0;
                fits.then(|| parsed.to_string()).ok_or(ValueError::BadValue)
            }
            Kind::Enum { values } => values
                .iter()
                .any(|choice| choice == value)
                .then(|| value.to_owned())
                .ok_or(ValueError::BadValue),
            Kind::Set { values } => {
                let chosen = choices(value);
                let known = chosen.iter().all(|choice| values.contains(choice));
                let once = chosen
                    .iter()
                    .enumerate()
                    .all(|(i, choice)| !chosen[..i].contains(choice));
                if !known || !once {
                    return Err(ValueError::BadValue);
                }
                Ok(values
                    .iter()
                    .filter(|choice| chosen.contains(choice))
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(","))
            }
            Kind::Text { max } | Kind::Secret { max } => {
                if value.chars().any(char::is_control) {
                    Err(ValueError::BadValue)
                } else if value.len() > *max as usize {
                    Err(ValueError::TooLong)
                } else {
                    Ok(value.to_owned())
                }
            }
            Kind::Unknown(_) => Err(ValueError::Unknown),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line::Line;

    fn setting(text: &str) -> Setting {
        let line = Line::parse(text).unwrap();
        Setting::from_words(&line.fields).unwrap()
    }

    #[test]
    fn settings_are_read_as_the_specification_shows() {
        let radios = setting(
            r#"R13 SETTING radios set values=wifi,ble value=wifi,ble auth=1 restart=1 group="Radio" label="Radios""#,
        );
        assert_eq!(
            radios,
            Setting {
                key: "radios".into(),
                kind: Kind::Set {
                    values: vec!["wifi".into(), "ble".into()]
                },
                value: Some("wifi,ble".into()),
                empty: None,
                auth: true,
                restart: true,
                pending: false,
                group: Some("Radio".into()),
                label: "Radios".into(),
                help: None,
            }
        );
        let ssid = setting(
            r#"R13 SETTING wifi_ssid text max=32 value="Basement" auth=1 restart=1 group="Radio" label="Wi-Fi network""#,
        );
        assert_eq!(ssid.kind, Kind::Text { max: 32 });
        assert_eq!(ssid.value.as_deref(), Some("Basement"));
        let password = setting(
            r#"R3 SETTING wifi_password secret max=63 empty=0 auth=1 restart=1 pending=1 group="Radio" label="Wi-Fi password""#,
        );
        assert_eq!(password.kind, Kind::Secret { max: 63 });
        assert_eq!(
            (password.value.clone(), password.empty),
            (None, Some(false))
        );
        assert!(password.pending && password.is_secret());
        let brightness = setting(
            r#"R13 SETTING brightness int min=0 max=100 step=10 unit=% value=60 label="LED brightness""#,
        );
        assert_eq!(
            brightness.kind,
            Kind::Int {
                min: 0,
                max: 100,
                step: 10,
                unit: Some("%".into())
            }
        );
        assert_eq!(brightness.group, None);
        let mode = setting(
            r#"R13 SETTING led_mode enum values=off,steady,blink value=steady label="Status LED""#,
        );
        assert_eq!(
            mode.kind,
            Kind::Enum {
                values: vec!["off".into(), "steady".into(), "blink".into()]
            }
        );
        let offset = setting(r#"R1 SETTING offset int min=-5 max=5 value=-2 label="Offset""#);
        assert!(matches!(
            offset.kind,
            Kind::Int {
                min: -5,
                max: 5,
                step: 1,
                ..
            }
        ));
        let odd = setting(r#"R1 SETTING colour rgb value=FF0000 label="Colour""#);
        assert_eq!(odd.kind, Kind::Unknown("rgb".into()));
        assert_eq!(odd.check("00FF00"), Err(ValueError::Unknown));
        assert!(Setting::from_words(&["CAP".into(), "io".into()]).is_none());
        assert!(
            Setting::from_words(&Line::parse("R1 SETTING x int min=5 max=1").unwrap().fields)
                .is_none()
        );
    }

    #[test]
    fn values_are_checked_before_they_are_sent() {
        let brightness =
            setting(r#"R1 SETTING brightness int min=0 max=100 step=10 value=60 label="B""#);
        assert_eq!(brightness.check("80"), Ok("80".into()));
        assert_eq!(brightness.check("85"), Err(ValueError::BadValue));
        assert_eq!(brightness.check("110"), Err(ValueError::BadValue));
        assert_eq!(brightness.check("x"), Err(ValueError::BadValue));
        let radios = setting(r#"R1 SETTING radios set values=wifi,ble value= label="R""#);
        assert_eq!(radios.check("ble,wifi"), Ok("wifi,ble".into()));
        assert_eq!(radios.check(""), Ok("".into()));
        assert_eq!(radios.check("ble,ble"), Err(ValueError::BadValue));
        assert_eq!(radios.check("lora"), Err(ValueError::BadValue));
        let on = setting(r#"R1 SETTING on bool value=1 label="On""#);
        assert_eq!(on.check("0"), Ok("0".into()));
        assert_eq!(on.check("true"), Err(ValueError::BadValue));
        let name = setting(r#"R1 SETTING name text max=4 value= label="N""#);
        assert_eq!(name.check("Bahn"), Ok("Bahn".into()));
        assert_eq!(name.check("Bahn 2"), Err(ValueError::TooLong));
        assert_eq!(name.check("a\nb"), Err(ValueError::BadValue));
        let mode = setting(r#"R1 SETTING mode enum values=a,b value=a label="M""#);
        assert_eq!(mode.check("b"), Ok("b".into()));
        assert_eq!(mode.check("c"), Err(ValueError::BadValue));
    }
}
