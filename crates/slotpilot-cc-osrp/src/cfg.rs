//! The id of a configuration (section 4.3 of the specification): the first
//! 16 hex digits, in upper case, of the SHA-256 of its canonical form.
//!
//! The host works it out for the configuration it would send, to send it
//! only when the device reports another one in `HELLO`.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

/// The watchdog time a device has unless configured otherwise, in ms.
/// These three are the protocol's; the store keeps the same for track
/// profiles (`OSRP_WATCHDOG_MS`, `OSRP_WATCHDOG_RANGE`), which cannot
/// depend on this crate, and the server tests that they agree.
pub const DEFAULT_WATCHDOG_MS: u32 = 2_000;
/// The shortest watchdog time a device takes, in ms.
pub const MIN_WATCHDOG_MS: u32 = 1_500;
/// The longest watchdog time, in ms: a device takes no longer one, so
/// its watchdog strikes before its session expires (section 4.6).
pub const MAX_WATCHDOG_MS: u32 = 60_000;

/// The id of the configuration whose lines are `lines`, each the words of
/// a configuration line after `CFG` (e.g. `["IN", "4", "pull=up"]`), in
/// the order sent. A later line for the same pin, sensor or watchdog
/// replaces an earlier one. `None` for a line it cannot read.
pub fn cfg_id<S: AsRef<str>>(lines: &[Vec<S>]) -> Option<String> {
    canonical(lines).map(|text| id_of(&text))
}

/// The id of a canonical form.
pub fn id_of(canonical: &str) -> String {
    let digest = Sha256::digest(canonical.as_bytes());
    digest[..8].iter().map(|b| format!("{b:02X}")).collect()
}

/// The canonical form of the configuration whose lines are `lines`.
pub fn canonical<S: AsRef<str>>(lines: &[Vec<S>]) -> Option<String> {
    let mut inputs: BTreeMap<u32, String> = BTreeMap::new();
    let mut outputs: BTreeMap<u32, String> = BTreeMap::new();
    let mut links: Vec<String> = Vec::new();
    let mut sensors: BTreeMap<u32, String> = BTreeMap::new();
    let mut watchdog = DEFAULT_WATCHDOG_MS;
    for line in lines {
        let words: Vec<&str> = line.iter().map(AsRef::as_ref).collect();
        let (&kind, rest) = words.split_first()?;
        let value = |key: &str| {
            rest.iter()
                .find_map(|word| word.strip_prefix(key)?.strip_prefix('='))
        };
        match kind {
            "IN" => {
                let pin: u32 = rest.first()?.parse().ok()?;
                let mut text = format!("IN {pin}");
                let pull = value("pull").unwrap_or("none");
                if pull != "none" {
                    text.push_str(&format!(" pull={pull}"));
                }
                let debounce: u32 = value("debounce").unwrap_or("0").parse().ok()?;
                if debounce != 0 {
                    text.push_str(&format!(" debounce={debounce}"));
                }
                inputs.insert(pin, text);
            }
            "OUT" => {
                let pin: u32 = rest.first()?.parse().ok()?;
                let mut text = format!("OUT {pin}");
                let init = value("init").unwrap_or("L");
                let safe = value("safe").unwrap_or(init);
                if init != "L" {
                    text.push_str(&format!(" init={init}"));
                }
                if safe != init {
                    text.push_str(&format!(" safe={safe}"));
                }
                outputs.insert(pin, text);
            }
            "LINK" => {
                let input: u32 = rest.first()?.parse().ok()?;
                let output: u32 = rest.get(1)?.parse().ok()?;
                let mut text = format!(
                    "LINK {input} {output} when={} set={}",
                    value("when")?,
                    value("set")?
                );
                let mode = value("mode").unwrap_or("latch");
                if mode != "latch" {
                    text.push_str(&format!(" mode={mode}"));
                }
                links.push(text);
            }
            "SENSOR" => {
                let sensor: u32 = rest.first()?.parse().ok()?;
                let mut text = format!("SENSOR {sensor}");
                if let Some(pin) = value("pin") {
                    text.push_str(&format!(" pin={pin}"));
                }
                sensors.insert(sensor, text);
            }
            "WATCHDOG" => watchdog = rest.first()?.parse().ok()?,
            _ => return None,
        }
    }
    let mut text = String::new();
    for line in inputs
        .values()
        .chain(outputs.values())
        .chain(&links)
        .chain(sensors.values())
    {
        text.push_str(line);
        text.push('\n');
    }
    if watchdog != DEFAULT_WATCHDOG_MS {
        text.push_str(&format!("WATCHDOG {watchdog}\n"));
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<Vec<String>> {
        text.lines()
            .map(|line| line.split(' ').map(str::to_owned).collect())
            .collect()
    }

    #[test]
    fn ids_match_the_specification_and_its_vectors() {
        let cases = [
            (
                "IN 4 pull=up debounce=500\nIN 46 debounce=20000\nOUT 5 init=H safe=L\nWATCHDOG 2000",
                "024A23FEB0AF9C01",
            ),
            (
                "IN 4 pull=up debounce=500\nIN 5 pull=up debounce=500\nOUT 6 init=H safe=L\nOUT 7 init=H safe=L\nWATCHDOG 2000",
                "9BDFC976DB57CED0",
            ),
            (
                "IN 5 pull=up debounce=20000\nIN 46 debounce=20000\nOUT 6 init=H safe=L\nOUT 7 init=H safe=L\nLINK 46 6 when=L set=L\nLINK 46 7 when=L set=L\nLINK 5 6 when=L set=L mode=follow\nWATCHDOG 3000",
                "585FEBE8460C58FA",
            ),
            ("IN 5", "28F6154152B31B5C"),
            (
                "OUT 6 init=H safe=L\nWATCHDOG 1500\nWATCHDOG 3000",
                "C54592A394C4918F",
            ),
            ("IN 4", "28B9C239B8590647"),
            ("IN 4\nIN 4 pull=up", "30E26EE807CE0A00"),
        ];
        for (text, id) in cases {
            assert_eq!(cfg_id(&lines(text)).as_deref(), Some(id), "{text}");
        }
        // Defaults count as left out.
        assert_eq!(
            canonical(&lines("IN 4 pull=none debounce=0\nOUT 5 init=L safe=L")).unwrap(),
            "IN 4\nOUT 5\n"
        );
        assert_eq!(id_of(""), cfg_id::<String>(&[]).unwrap());
        assert_eq!(cfg_id(&lines("BEEP 3")), None);
    }
}
