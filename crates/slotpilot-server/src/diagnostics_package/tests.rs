use std::collections::BTreeMap;
use std::io::Read;

use serde_json::json;

use super::*;
use crate::bytes::spaced_hex;

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// 2026-12-23, 18:30.
fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_050_600)
}

fn known() -> Known {
    let person = |placeholder: &str, names: &[&str]| Person {
        placeholder: placeholder.to_owned(),
        names: names.iter().map(|name| (*name).to_owned()).collect(),
    };
    Known {
        secrets: vec!["hunter22".to_owned()],
        people: vec![
            person("User 1", &["Bert"]),
            person("Driver 4", &["Anna Muster", "Anna", "Muster", "AMU"]),
        ],
    }
}

/// Unpacks the package made of `facts` in memory.
fn made(facts: &Facts, replace_names: bool) -> BTreeMap<String, String> {
    let mut file = tempfile::tempfile().unwrap();
    let size = write(&mut file, facts, replace_names, now()).unwrap();
    assert_eq!(size, file.metadata().unwrap().len());
    unpacked(file)
}

fn unpacked(file: File) -> BTreeMap<String, String> {
    let mut zip = zip::ZipArchive::new(file).unwrap();
    (0..zip.len())
        .map(|index| {
            let mut file = zip.by_index(index).unwrap();
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            (file.name().unwrap().into_owned(), text)
        })
        .collect()
}

/// A folder with every kind of log, each with a name and a secret in it.
fn full_folder() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let line = format!(
        "2026-12-23T10:00:00Z  INFO slotpilot_server::api: Anna, Bert at 10.0.0.7: \
         hunter22 sp_{TOKEN} SET wifi_password=sesame\n"
    );
    let said = "R1 OK uid=7C1F0A93D2E4 name=\"Annas Box\"\nC2 SET wifi_password=sesame\nhunter22\n";
    let said = spaced_hex(said.as_bytes());
    let connector = format!("{line}2026-12-23T10:00:00.000Z\t\t[anna] ← {said}\n");
    for (name, text) in [
        ("slotpilot.2026-12-20.log", &line),
        ("slotpilot.2026-12-21.log", &line),
        ("slotpilot.2026-12-22.log", &line),
        ("slotpilot.2026-12-23.log", &line),
        ("slotpilot.Anna.log", &line),
        ("service-errors.txt", &line),
        ("controller-2026-12-22T10-00-00Z.log", &connector),
        ("controller-2026-12-23T10-00-00Z.log", &connector),
    ] {
        fs::write(folder.path().join(name), text).unwrap();
    }
    folder
}

fn facts(folder: &Path) -> Facts {
    Facts {
        service: vec![("data folder", "/home/bert/slotpilot".to_owned())],
        start_options: vec![format!(
            "SLOTPILOT_VOICES_URL=https://a:{TOKEN}@voices.example/"
        )],
        track: json!({"name": "Annas Keller", "password": "sesame", "logo": {"data": "AAAA"}}),
        race: json!({"name": "Club"}),
        console: format!("Bert logged in with hunter22 and {TOKEN}\n"),
        logs: LogPlaces {
            files: Some(folder.to_owned()),
            controller: None,
            controller_folders: vec![folder.to_owned()],
            errors_folders: vec![folder.to_owned()],
        },
        known: known(),
        ..Facts::default()
    }
}

#[test]
fn a_package_holds_what_there_is() {
    let folder = full_folder();
    let files = made(&facts(folder.path()), true);
    let names: Vec<&str> = files.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "logs/console.txt",
            "logs/controller-2026-12-23T10-00-00Z.log",
            "logs/service-errors.txt",
            "logs/slotpilot.2026-12-21.log",
            "logs/slotpilot.2026-12-22.log",
            "logs/slotpilot.2026-12-23.log",
            "profiles/race.json",
            "profiles/track.json",
            "summary.txt",
        ]
    );
    let summary = &files["summary.txt"];
    assert!(summary.contains("were replaced"), "{summary}");
    for name in &names[..names.len() - 1] {
        assert!(summary.contains(&format!("  {name}\n")), "{summary}");
    }
}

/// `text` and what its hex bytes say.
fn with_bytes(text: &str) -> String {
    let bytes: Vec<u8> = text
        .split_whitespace()
        .filter(|two| two.len() == 2)
        .filter_map(|two| u8::from_str_radix(two, 16).ok())
        .collect();
    format!("{text}{}", String::from_utf8_lossy(&bytes))
}

#[test]
fn secrets_never_get_in() {
    let folder = full_folder();
    for replace_names in [true, false] {
        for (name, text) in made(&facts(folder.path()), replace_names) {
            let text = with_bytes(&text);
            for secret in [TOKEN, "hunter22", "sesame", "AAAA"] {
                assert!(!text.contains(secret), "{secret} in {name}: {text}");
            }
        }
    }
}

#[test]
fn names_are_the_same_placeholder_everywhere_or_kept() {
    let folder = full_folder();
    let replaced = made(&facts(folder.path()), true);
    for (name, text) in &replaced {
        let text = with_bytes(text).to_lowercase();
        for person in ["anna", "bert", "muster", "10.0.0.7", "7c1f0a93d2e4"] {
            assert!(!text.contains(person), "{person} in {name}: {text}");
        }
    }
    for name in [
        "logs/slotpilot.2026-12-23.log",
        "logs/service-errors.txt",
        "logs/controller-2026-12-23T10-00-00Z.log",
    ] {
        assert!(
            replaced[name].contains("api: Driver 4, User 1 at ip-1:"),
            "{}",
            replaced[name]
        );
    }
    assert!(replaced["profiles/track.json"].contains("Driver 4s Keller"));

    let kept = made(&facts(folder.path()), false);
    assert!(kept["logs/slotpilot.2026-12-23.log"].contains("Anna, Bert at 10.0.0.7"));
    assert!(kept["profiles/track.json"].contains("Annas Keller"));
    assert!(kept["summary.txt"].contains("NOT replaced"));
    assert!(kept["summary.txt"].contains("/home/bert"));
}

#[test]
fn a_device_renamed_and_gone_since_is_replaced_everywhere() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(
        folder.path().join("slotpilot.2026-12-23.log"),
        "2026-12-23T10:00:00Z  INFO slotpilot_server::x: later Wave123\n\
         2026-12-23T10:00:01Z  INFO slotpilot_cc_osrp::device: OSRP: esp32-s3 \"Wave\" \
         (uid 7C1F0A93D2E4), firmware 0.1.0, protocol 1.0\n\
         2026-12-23T10:00:02Z  INFO slotpilot_server::controller_api: OSRP device 7C1F0A93D2E4: \
         named \"Wave123\"\n",
    )
    .unwrap();
    fs::write(
        folder.path().join("controller-2026-12-23T10-00-00Z.log"),
        "2026-12-23T10:00:00.000Z\t\t[box] connected: esp32-s3 \"Wave123\", uid 7C1F0A93D2E4\n",
    )
    .unwrap();
    let mut facts = facts(folder.path());
    facts.track = json!({"name": "Wave Club", "devices": [{"id": "wave123", "name": "Relays"}]});
    let files = made(&facts, true);
    for (name, text) in &files {
        assert!(!text.to_lowercase().contains("wave"), "{name}: {text}");
    }
    let log = &files["logs/slotpilot.2026-12-23.log"];
    assert!(
        log.contains("esp32-s3 \"device-name-1\" (uid device-1)"),
        "{log}"
    );
    assert!(log.contains("later device-name-2\n"), "{log}");
    assert!(
        files["logs/controller-2026-12-23T10-00-00Z.log"]
            .contains("esp32-s3 \"device-name-2\", uid device-1")
    );
    let track = &files["profiles/track.json"];
    // What a profile calls things stays, but for the names known.
    assert!(
        track.contains("device-name-1 Club") && track.contains("Relays"),
        "{track}"
    );
    let kept = made(&facts, false);
    assert!(kept["logs/slotpilot.2026-12-23.log"].contains("\"Wave123\""));
}

#[test]
fn missing_logs_are_only_noted() {
    let folder = tempfile::tempdir().unwrap();
    let gone = folder.path().join("gone");
    let mut facts = facts(&gone);
    // It vanished after it was found.
    facts.logs.controller = Some(gone.join("controller-2026-12-23T10-00-00Z.log"));
    let files = made(&facts, true);
    assert!(files.keys().all(|name| !name.ends_with(".log")));
    let summary = &files["summary.txt"];
    for expected in [
        "log files: left out, their folder cannot be read",
        "service-errors.txt: none",
        "logs/controller-2026-12-23T10-00-00Z.log: left out, cannot be read",
    ] {
        assert!(summary.contains(expected), "{summary}");
    }

    let summary = made(&Facts::default(), true).remove("summary.txt").unwrap();
    assert!(summary.contains("log files: none, the service writes no log files"));
    assert!(summary.contains("connector log: none"));
}

/// `size` bytes of lines that hardly compress; their numbers count up.
fn noise(size: usize) -> String {
    let mut state = 1u64;
    let mut text = String::with_capacity(size + 100);
    let mut number = 0;
    while text.len() < size {
        let _ = write!(text, "{number} ");
        number += 1;
        for _ in 0..60 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            text.push(char::from(b'g' + (state % 20) as u8));
        }
        text.push('\n');
    }
    text
}

#[test]
fn large_logs_lose_their_oldest_lines() {
    let folder = tempfile::tempdir().unwrap();
    let text = noise(30_000);
    let last = text.lines().last().unwrap().to_owned();
    for name in [
        "slotpilot.2026-12-21.log",
        "slotpilot.2026-12-22.log",
        "slotpilot.2026-12-23.log",
        "controller-2026-12-23T10-00-00Z.log",
    ] {
        fs::write(folder.path().join(name), &text).unwrap();
    }
    let facts = facts(folder.path());
    let mut scrubber = Scrubber::new(&facts.known, true);
    let mut file = tempfile::tempfile().unwrap();
    // The first try is too large, the second fits.
    let size = write_within(
        &mut file,
        &facts,
        &mut scrubber,
        now(),
        [100_000, 40_000],
        50_000,
    )
    .unwrap();
    assert!(size <= 50_000 && size > 30_000, "{size}");
    let files = unpacked(file);
    assert_eq!(files["logs/slotpilot.2026-12-23.log"], text);
    let shortened = &files["logs/slotpilot.2026-12-22.log"];
    let mut lines = shortened.lines();
    let head = lines.next().unwrap();
    assert!(
        head.starts_with("[shortened") && head.contains("kB"),
        "{head}"
    );
    assert_eq!(lines.next().unwrap().len(), last.len());
    assert_eq!(lines.last().unwrap(), last);
    let summary = &files["summary.txt"];
    assert!(summary.contains("logs/slotpilot.2026-12-21.log: left out, too large"));
    assert!(summary.contains("logs/slotpilot.2026-12-22.log: shortened"));

    // Never larger than allowed.
    assert!(
        write_within(
            &mut tempfile::tempfile().unwrap(),
            &facts,
            &mut scrubber,
            now(),
            [9000; 2],
            100
        )
        .is_err()
    );
}

#[test]
fn the_limits_hold_even_if_nothing_compresses() {
    // The two profiles, the console, the errors, and the headers.
    let largest = 2 * LOG_BYTES[1] + 4 * SMALL_BYTES + SMALL_BYTES;
    assert!((largest as u64) < MAX_BYTES);
    const { assert!(MAX_BYTES < 25_000_000) };
}

#[test]
fn a_log_being_written_does_no_harm() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("slotpilot.2026-12-23.log");
    fs::write(&path, "first\n").unwrap();
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut file = File::options().append(true).open(&path).unwrap();
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                file.write_all(b"Anna passed\n").unwrap();
                std::thread::sleep(Duration::from_micros(50));
            }
        });
        for _ in 0..5 {
            let files = made(&facts(folder.path()), true);
            let log = &files["logs/slotpilot.2026-12-23.log"];
            assert!(log.starts_with("first\n") || log.starts_with("[shortened"));
            assert!(!log.contains("Anna"));
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);
    });
}
