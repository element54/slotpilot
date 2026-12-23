//! The connector log in the diagnostics package. What was said with the
//! devices stands there as hex bytes, a piece of a line at a time as it
//! arrived; an OSRP device's lines are text and hold its name, its uid and
//! the texts of its settings, such as the name of the Wi-Fi. The bytes are
//! put together again for each device and direction, and what must not get
//! out is overwritten in place, so every other byte stays as it was.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::scrub::Scrubber;

/// Overwrites a byte that must not get out: `x`.
const COVER: u8 = b'x';
/// Shorter pieces of text are no names.
const MIN_TEXT: usize = 3;
/// How many bytes at most count as the rest of a line cut off at the front.
const MAX_LINE: usize = 1024;

/// What a device says and hears, put together again.
#[derive(Default)]
struct Stream {
    bytes: Vec<u8>,
    /// The lines of the log its bytes stand in, with how many each has.
    pieces: Vec<(usize, usize)>,
}

/// `text`, a connector log, scrubbed. `cut` says that its beginning is
/// missing, so that the first bytes may be the end of anything.
pub fn scrub(text: &str, cut: bool, scrubber: &Scrubber) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut streams: HashMap<&str, Stream> = HashMap::new();
    for (index, line) in lines.iter().enumerate() {
        if let Some((prefix, hex)) = split_bytes(line) {
            // The device and the arrow, without the time.
            let who = prefix.splitn(3, '\t').last().unwrap_or(prefix);
            let stream = streams.entry(who).or_default();
            let before = stream.bytes.len();
            stream.bytes.extend(hex.split(' ').filter_map(byte));
            stream.pieces.push((index, stream.bytes.len() - before));
        }
    }
    let mut covered: HashMap<usize, String> = HashMap::new();
    for stream in streams.values_mut() {
        cover(&mut stream.bytes, cut, scrubber);
        let mut from = 0;
        for (index, length) in &stream.pieces {
            let piece = &stream.bytes[from..from + length];
            covered.insert(*index, crate::bytes::spaced_hex(piece));
            from += length;
        }
    }
    let mut out = String::with_capacity(text.len());
    for (index, line) in lines.iter().enumerate() {
        match (covered.get(&index), split_bytes(line)) {
            (Some(hex), Some((prefix, _))) => {
                out.push_str(&scrubber.line(prefix));
                out.push_str(hex);
            }
            _ => out.push_str(&scrubber.line(line)),
        }
        out.push('\n');
    }
    out
}

/// A line with bytes: what stands before them, with the arrow, and the
/// bytes in hex.
fn split_bytes(line: &str) -> Option<(&str, &str)> {
    let arrow = ["→ ", "← "]
        .iter()
        .find_map(|arrow| line.find(arrow).map(|at| at + arrow.len()))?;
    let (prefix, hex) = line.split_at(arrow);
    let is_hex = !hex.is_empty() && hex.split(' ').all(|two| byte(two).is_some());
    is_hex.then_some((prefix, hex))
}

fn byte(two: &str) -> Option<u8> {
    let is_hex = two.len() == 2 && two.bytes().all(|b| b.is_ascii_hexdigit());
    is_hex.then(|| u8::from_str_radix(two, 16).ok()).flatten()
}

/// Overwrites what must not get out in `bytes`.
fn cover(bytes: &mut [u8], cut: bool, scrubber: &Scrubber) {
    if cut {
        let end = bytes.iter().take(MAX_LINE).position(|&b| b == b'\n');
        let end = end.unwrap_or(bytes.len().min(MAX_LINE));
        for byte in bytes[..end].iter_mut().filter(|b| is_text(**b)) {
            *byte = COVER;
        }
    }
    let mut start = 0;
    while start < bytes.len() {
        if !is_text(bytes[start]) {
            start += 1;
            continue;
        }
        let length = bytes[start..].iter().position(|&b| !is_text(b));
        let end = length.map_or(bytes.len(), |length| start + length);
        if end - start >= MIN_TEXT {
            cover_text(&mut bytes[start..end], scrubber);
        }
        start = end;
    }
}

/// Whether a byte may be part of a text in UTF-8.
fn is_text(byte: u8) -> bool {
    byte >= 0x80 || (0x20..0x7f).contains(&byte)
}

fn cover_text(bytes: &mut [u8], scrubber: &Scrubber) {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    // Bytes that are no UTF-8 end a text.
    let mut from = 0;
    for chunk in bytes.utf8_chunks() {
        let text = chunk.valid();
        let found = scrubber.findings(text, 0, false);
        let found = found.into_iter().map(|finding| finding.range);
        let found = found.chain(osrp_texts(text, scrubber.replaces_names()));
        ranges.extend(found.map(|range| from + range.start..from + range.end));
        from += text.len() + chunk.invalid().len();
    }
    for range in ranges {
        bytes[range].fill(COVER);
    }
}

/// The texts in a line of OSRP that no pattern knows: always the value of
/// a setting that is a secret by its type or its name, which no device
/// should send; with `names` also the device's name and uid, and the
/// values of the settings that are texts.
fn osrp_texts(line: &str, names: bool) -> Vec<Range<usize>> {
    static SECRET: LazyLock<Regex> = LazyLock::new(|| {
        let name = "[0-9a-z_.]*(?:pass|secret|psk|token|key)[0-9a-z_.]*";
        Regex::new(&format!(
            r"SETTING (?:\S+ secret|{name} \S+) .*?\bvalue=(.+)"
        ))
        .expect("the pattern is valid")
    });
    static TEXTS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        let text = r#"("(?:[^"\\]|\\.)*"?|\S+)"#;
        [
            format!(r"SETTING \S+ text .*?\bvalue={text}"),
            format!(r"\bname={text}"),
            format!(r"^C[0-9]+ NAME {text}"),
            r"\buid=([0-9A-Fa-f]+)".to_owned(),
        ]
        .iter()
        .map(|pattern| Regex::new(pattern).expect("the patterns are valid"))
        .collect()
    });
    let texts = names.then(|| TEXTS.iter()).into_iter().flatten();
    std::iter::once(&*SECRET)
        .chain(texts)
        .flat_map(|pattern| pattern.captures_iter(line))
        .filter_map(|captures| Some(captures.get(1)?.range()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::scrub::{Known, Person};
    use super::*;
    use crate::bytes::spaced_hex;

    const HELLO: &str = "R1 OK proto=1.0 uid=7C1F0A93D2E4 name=\"Keller\" boot=5D21A7F0 *A1B2\n";

    fn scrubber(names: bool) -> Scrubber {
        let known = Known {
            secrets: vec!["opensesame".to_owned()],
            people: vec![Person {
                placeholder: "Driver 1".to_owned(),
                names: vec!["Anna".to_owned()],
            }],
        };
        Scrubber::new(&known, names)
    }

    /// A log of `bytes`, `size` of them in each line.
    fn log(device: &str, arrow: char, bytes: &[u8], size: usize) -> String {
        bytes
            .chunks(size)
            .map(|piece| {
                let hex = spaced_hex(piece);
                format!("2026-12-23T10:00:00.000Z\t\t[{device}] {arrow} {hex}\n")
            })
            .collect()
    }

    /// The bytes of `log`, put together again.
    fn said(log: &str) -> String {
        let bytes: Vec<u8> = log
            .lines()
            .filter_map(split_bytes)
            .flat_map(|(_, hex)| hex.split(' ').filter_map(byte))
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[test]
    fn texts_are_found_across_lines() {
        for size in [1, 5, 7, 500] {
            let log = log("osrp", '←', HELLO.as_bytes(), size);
            let scrubbed = scrub(&log, false, &scrubber(true));
            assert_eq!(
                said(&scrubbed),
                "R1 OK proto=1.0 uid=xxxxxxxxxxxx name=xxxxxxxx boot=5D21A7F0 *A1B2\n"
            );
            // Only the bytes changed.
            assert_eq!(scrubbed.len(), log.len());
            assert_eq!(scrub(&log, false, &scrubber(false)), log);
        }
    }

    #[test]
    fn devices_and_directions_are_kept_apart() {
        let mut mixed = String::new();
        for (a, b) in log("a", '←', b"for Anna!\n", 2)
            .lines()
            .zip(log("b", '→', b"to  Anna!\n", 2).lines())
        {
            mixed += &format!("{a}\n{b}\n");
        }
        let scrubbed = scrub(&mixed, false, &scrubber(true));
        let of = |device: &str| {
            let lines = scrubbed.lines().filter(|line| line.contains(device));
            said(&lines.map(|line| format!("{line}\n")).collect::<String>())
        };
        assert_eq!(of("[a]"), "for xxxx!\n");
        assert_eq!(of("[b]"), "to  xxxx!\n");
    }

    #[test]
    fn secrets_never_stay() {
        for names in [true, false] {
            for (line, secret) in [
                ("C9 SET wifi_password=\"hunter 2\" *0000\n", "hunter"),
                (
                    "R9 SETTING wifi_password secret max=63 value=hunter2\n",
                    "hunter2",
                ),
                (
                    "R9 SETTING ap_pass text max=63 value=\"hunter\"\n",
                    "hunter",
                ),
                ("E9 HEARD opensesame\n", "opensesame"),
            ] {
                let log = log("osrp", '→', line.as_bytes(), 6);
                let scrubbed = said(&scrub(&log, false, &scrubber(names)));
                assert!(!scrubbed.contains(secret), "{scrubbed}");
                assert_eq!(scrubbed.len(), line.len());
            }
        }
    }

    #[test]
    fn the_text_of_settings_goes_but_not_their_numbers() {
        let line = "R2 SETTING wifi_ssid text max=32 value=\"Club \\\"A\\\" 5\" group=\"Radio\"\n\
                    R2 SETTING brightness int value=80\n";
        let scrubbed = said(&scrub(
            &log("osrp", '←', line.as_bytes(), 20),
            false,
            &scrubber(true),
        ));
        assert!(!scrubbed.contains("Club"), "{scrubbed}");
        assert!(scrubbed.contains("group=\"Radio\"") && scrubbed.contains("value=80"));
    }

    #[test]
    fn a_line_cut_off_at_the_front_tells_nothing() {
        for names in [true, false] {
            let log = log("osrp", '←', b"ster\" secret=ab\nR3 OK\n", 4);
            let scrubbed = said(&scrub(&log, true, &scrubber(names)));
            assert_eq!(scrubbed, "xxxxxxxxxxxxxxx\nR3 OK\n");
        }
    }

    #[test]
    fn other_lines_and_binary_bytes_stay() {
        let text = "# SlotPilot 0.2.0, controller log\n\
                    2026-12-23T10:00:00.000Z\t\t[box] ← 00 41 ff 0a 80 7f\n\
                    2026-12-23T10:00:00.000Z\t12\t[box] pass, lane 1\n\
                    2026-12-23T10:00:00.000Z\t\t[box] →\n";
        assert_eq!(scrub(text, false, &scrubber(true)), text);
        let text = "2026-12-23T10:00:00.000Z\t\t[anna] at 10.0.0.7\n";
        assert_eq!(
            scrub(text, false, &scrubber(true)),
            "2026-12-23T10:00:00.000Z\t\t[Driver 1] at ip-1\n"
        );
    }
}
