//! The diagnostics package: one ZIP for a bug report, which administrators
//! download on the service page (`GET /api/service/diagnostics`). SlotPilot
//! sends it nowhere.
//!
//! It holds a summary, the chosen track and race profile (only the fields
//! known, `profile_fields.rs`), the last lines of the console, the log
//! files of the last days, the tray's `service-errors.txt` and the newest
//! connector log (`connector_log.rs`). Secrets never get in; names and
//! addresses become placeholders unless they are to be kept (`scrub.rs`,
//! `names.rs`). It stays below [`MAX_BYTES`]: of large logs only the newest
//! lines get in, and no more than those are read (`shorten.rs`).
//!
//! Everything here blocks and may take seconds. It holds no lock: what it
//! needs from the race and the database is gathered before ([`Facts`]).

mod connector_log;
mod known;
mod names;
mod profile_fields;
mod scrub;
mod shorten;

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use serde_json::Value;
use slotpilot_control::ERRORS_FILE;
use slotpilot_store::utc_timestamp;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub use self::known::{from_database, of_hosts, of_this_computer, start_options, system_name};
pub use self::scrub::Known;
#[cfg(test)]
pub use self::scrub::Person;
use self::scrub::Scrubber;
use crate::app::DeviceDiagnosticsDto;
use crate::controller_log;

/// The largest package: GitHub takes attachments of up to 25 MB.
pub const MAX_BYTES: u64 = 24_000_000;
/// How much of the log files, and of the connector log, gets in before it
/// is compressed. The second is for logs that hardly compress: with it the
/// package stays below [`MAX_BYTES`] even if nothing does.
const LOG_BYTES: [usize; 2] = [16_000_000, 8_000_000];
/// How much of everything else gets in, each.
const SMALL_BYTES: usize = 1_000_000;
/// The log files of how many days get in, today's among them.
const DAYS: u32 = 3;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Where logs may be.
#[derive(Debug, Clone, Default)]
pub struct LogPlaces {
    /// The folder of the log files, if there is one.
    pub files: Option<PathBuf>,
    /// The connector log written now.
    pub controller: Option<PathBuf>,
    /// The folders older connector logs may be in.
    pub controller_folders: Vec<PathBuf>,
    /// The folders `service-errors.txt` may be in, the likeliest first.
    pub errors_folders: Vec<PathBuf>,
}

/// What goes into a package, but for the logs in files.
#[derive(Debug, Default)]
pub struct Facts {
    /// Lines for the summary: what it says and its value.
    pub service: Vec<(&'static str, String)>,
    /// The options and variables the service was started with.
    pub start_options: Vec<String>,
    /// What race control chose, as the profiles' files.
    pub track: Value,
    pub race: Value,
    pub devices: Vec<DeviceDiagnosticsDto>,
    /// The last lines of the console.
    pub console: String,
    pub logs: LogPlaces,
    pub known: Known,
}

/// The file name of a package made at `now`, e.g.
/// `slotpilot-diagnostics-20261223T183000Z.zip`.
pub fn file_name(now: SystemTime) -> String {
    let stamp: String = utc_timestamp(now)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    format!("slotpilot-diagnostics-{stamp}.zip")
}

/// Writes a package made at `now` to the empty file `out` and gives its
/// size.
pub fn write(
    out: &mut File,
    facts: &Facts,
    replace_names: bool,
    now: SystemTime,
) -> io::Result<u64> {
    let scrubber = Scrubber::new(&facts.known, replace_names);
    write_within(out, facts, &scrubber, now, LOG_BYTES, MAX_BYTES)
}

fn write_within(
    out: &mut File,
    facts: &Facts,
    scrubber: &Scrubber,
    now: SystemTime,
    log_bytes: [usize; 2],
    max_bytes: u64,
) -> io::Result<u64> {
    let mut size = 0;
    for bytes in log_bytes {
        out.set_len(0)?;
        out.rewind()?;
        let package = Package {
            zip: ZipWriter::new(&mut *out),
            scrubber,
            contents: Vec::new(),
        };
        package.fill(facts, now, bytes)?;
        size = out.seek(SeekFrom::End(0))?;
        if size <= max_bytes {
            return Ok(size);
        }
    }
    Err(io::Error::other(format!(
        "the diagnostics package is too large: {size} bytes"
    )))
}

struct Package<'a, W: Write + Seek> {
    zip: ZipWriter<W>,
    scrubber: &'a Scrubber,
    /// What got in and what did not, for the summary.
    contents: Vec<String>,
}

impl<W: Write + Seek> Package<'_, W> {
    fn fill(mut self, facts: &Facts, now: SystemTime, log_bytes: usize) -> io::Result<()> {
        for (name, profile) in [("track", &facts.track), ("race", &facts.race)] {
            self.profile(&format!("profiles/{name}.json"), profile)?;
        }
        let console = self.scrubber.log(&facts.console);
        self.text("logs/console.txt", console, 0, SMALL_BYTES)?;
        self.log_files(facts.logs.files.as_deref(), now, log_bytes)?;
        self.errors(&facts.logs.errors_folders)?;
        self.connector_log(&facts.logs, log_bytes)?;
        let summary = self.summary(facts, now);
        self.add("summary.txt", &summary)?;
        self.zip.finish()?;
        Ok(())
    }

    fn add(&mut self, name: &str, text: &str) -> io::Result<()> {
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        self.zip.start_file(name, options)?;
        self.zip.write_all(text.as_bytes())
    }

    fn profile(&mut self, name: &str, profile: &Value) -> io::Result<()> {
        let scrubbed = profile_fields::scrub(profile, self.scrubber);
        let text = serde_json::to_string_pretty(&scrubbed)?;
        if text.len() > SMALL_BYTES {
            self.contents.push(format!("{name}: left out, too large"));
            return Ok(());
        }
        self.contents.push(name.to_owned());
        self.add(name, &(text + "\n"))
    }

    /// Adds a text already scrubbed, of which `left_out` bytes are missing
    /// at the front, with its newest `max` bytes. Gives how many it took.
    fn text(&mut self, name: &str, text: String, left_out: u64, max: usize) -> io::Result<usize> {
        let (text, more) = shorten::keep_newest(text, max);
        let left_out = left_out + more;
        if left_out == 0 {
            self.contents.push(name.to_owned());
            self.add(name, &text)?;
            return Ok(text.len());
        }
        let missing = megabytes(left_out);
        self.contents.push(format!(
            "{name}: shortened, the oldest {missing} are left out"
        ));
        let head = format!(
            "[shortened for the diagnostics package: the oldest {missing} of this log are left out]\n"
        );
        self.add(name, &(head + &text))?;
        Ok(text.len())
    }

    /// Reads the end of `path`. A file that is gone or cannot be read is
    /// only noted: the rest is worth having.
    fn read(&mut self, name: &str, path: &Path, max: usize) -> Option<shorten::Tail> {
        match shorten::read_tail(path, max) {
            Ok(tail) => Some(tail),
            Err(error) => {
                self.contents
                    .push(format!("{name}: left out, cannot be read ({error})"));
                None
            }
        }
    }

    fn log_files(&mut self, folder: Option<&Path>, now: SystemTime, max: usize) -> io::Result<()> {
        let Some(folder) = folder else {
            self.contents
                .push("log files: none, the service writes no log files".to_owned());
            return Ok(());
        };
        let files = match newest_log_files(folder, now) {
            Ok(files) => files,
            Err(error) => {
                self.contents.push(format!(
                    "log files: left out, their folder cannot be read ({error})"
                ));
                return Ok(());
            }
        };
        if files.is_empty() {
            self.contents
                .push(format!("log files: none of the last {DAYS} days"));
        }
        // The newest first, so that the oldest lose out.
        let mut left = max;
        for file in files {
            let name = format!("logs/{file}");
            if left == 0 {
                self.contents.push(format!("{name}: left out, too large"));
                continue;
            }
            if let Some(tail) = self.read(&name, &folder.join(&file), left) {
                let text = self.scrubber.log(&tail.text);
                let took = self.text(&name, text, tail.left_out, left)?;
                // A file that was shortened used up the rest.
                left = if tail.left_out > 0 { 0 } else { left - took };
            }
        }
        Ok(())
    }

    fn errors(&mut self, folders: &[PathBuf]) -> io::Result<()> {
        let found = folders
            .iter()
            .map(|folder| folder.join(ERRORS_FILE))
            .find(|path| path.is_file());
        let Some(path) = found else {
            self.contents.push(format!("{ERRORS_FILE}: none"));
            return Ok(());
        };
        let name = format!("logs/{ERRORS_FILE}");
        if let Some(tail) = self.read(&name, &path, SMALL_BYTES) {
            let text = self.scrubber.log(&tail.text);
            self.text(&name, text, tail.left_out, SMALL_BYTES)?;
        }
        Ok(())
    }

    fn connector_log(&mut self, logs: &LogPlaces, max: usize) -> io::Result<()> {
        let newest = logs
            .controller
            .clone()
            .or_else(|| controller_log::newest(&logs.controller_folders));
        let file = newest
            .as_deref()
            .and_then(|path| Some((path, path.file_name()?.to_str()?)));
        let Some((path, file)) = file else {
            self.contents.push("connector log: none".to_owned());
            return Ok(());
        };
        let name = format!("logs/{file}");
        if let Some(tail) = self.read(&name, path, max) {
            let text = connector_log::scrub(&tail.text, tail.left_out > 0, self.scrubber);
            self.text(&name, text, tail.left_out, max)?;
        }
        Ok(())
    }

    fn summary(&self, facts: &Facts, now: SystemTime) -> String {
        let mut text = format!(
            "SlotPilot diagnostics package\nmade {}\n",
            utc_timestamp(now)
        );
        text.push_str(if self.scrubber.replaces_names() {
            "\nNames of drivers, teams and users, addresses and host names were replaced by \
             placeholders:\nthe same placeholder always stands for the same name. Misspelt names \
             or those of deleted\ndrivers may remain. In the connector log's bytes, names and \
             addresses are overwritten with\n78 (x), so the checksums of these lines no longer \
             fit.\n"
        } else {
            "\nNames of drivers, teams and users, addresses and host names were NOT replaced.\n"
        });
        text.push_str("Passwords, tokens and keys are always left out (<removed>).\n");
        text.push_str("\nService\n");
        for (what, value) in &facts.service {
            let _ = writeln!(text, "  {what}: {}", self.scrubber.value(value));
        }
        text.push_str("\nStart options\n");
        if facts.start_options.is_empty() {
            text.push_str("  none\n");
        }
        for option in &facts.start_options {
            let _ = writeln!(text, "  {}", self.scrubber.line(option));
        }
        text.push_str("\nDevices of the track profile\n");
        for device in &facts.devices {
            self.device(&mut text, device);
        }
        text.push_str("\nContents\n");
        for line in &self.contents {
            let _ = writeln!(text, "  {line}");
        }
        text
    }

    fn device(&self, text: &mut String, device: &DeviceDiagnosticsDto) {
        let info = device.info.as_ref();
        let device = &device.device;
        let value = |text: &str| self.scrubber.value(text);
        let _ = writeln!(
            text,
            "  {} \"{}\": {}, {}",
            value(&device.id.to_string()),
            value(&device.name),
            word(&device.kind),
            word(&device.state)
        );
        let address = |text: &Option<String>, kind| {
            let text = text.as_deref()?;
            Some(profile_fields::address(text, kind, self.scrubber))
        };
        let facts = [
            ("main device", device.main.then(|| "yes".to_owned())),
            ("error", device.error.as_ref().map(word)),
            ("detail", device.detail.as_deref().map(value)),
            ("port", device.port.as_deref().map(value)),
            ("box number", device.box_number.map(|n| n.to_string())),
            ("address", address(&device.address, "host")),
            ("uid", address(&device.uid, "device")),
            (
                "firmware",
                info.and_then(|info| info.firmware.as_deref().map(value)),
            ),
            (
                "inputs",
                info.and_then(|info| info.inputs.map(|n| n.to_string())),
            ),
            (
                "outputs",
                info.and_then(|info| info.outputs.map(|n| n.to_string())),
            ),
            ("clock", Some(word(&device.clock))),
        ];
        for (what, fact) in facts {
            if let Some(fact) = fact {
                let _ = writeln!(text, "    {what}: {fact}");
            }
        }
    }
}

/// A choice of the program's as the API names it, e.g. `osrp_tcp`.
pub fn word(choice: &impl Serialize) -> String {
    match serde_json::to_value(choice) {
        Ok(Value::String(word)) => word,
        Ok(value) => value.to_string(),
        Err(_) => "unknown".to_owned(),
    }
}

fn megabytes(bytes: u64) -> String {
    if bytes < 100_000 {
        format!("{} kB", bytes.div_ceil(1000))
    } else {
        format!("{:.1} MB", bytes as f64 / 1e6)
    }
}

/// The names of the service's log files in `folder` of the last [`DAYS`]
/// days, by the date in their names, the newest first. More than that only
/// if the clock was ahead; then the newest count.
fn newest_log_files(folder: &Path, now: SystemTime) -> io::Result<Vec<String>> {
    let first_day = now.checked_sub(DAY * (DAYS - 1)).unwrap_or(now);
    let first_day = utc_timestamp(first_day)[..10].to_owned();
    let mut files: Vec<String> = fs::read_dir(folder)?
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| log_file_day(name).is_some_and(|day| *day >= *first_day))
        .collect();
    files.sort_unstable_by(|a, b| b.cmp(a));
    files.truncate(DAYS as usize);
    Ok(files)
}

/// The day of a log file, `slotpilot.<day>.log`; `None` for other names.
fn log_file_day(name: &str) -> Option<&str> {
    let day = name.strip_prefix("slotpilot.")?.strip_suffix(".log")?;
    let fits = day.len() == 10
        && day.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    fits.then_some(day)
}

#[cfg(test)]
mod tests;
