//! The log of each plugin: what happened to it in the service (uploaded,
//! switched on or off, its settings changed) and what went wrong with it
//! in a browser, as SlotPilot's own code reports it there
//! (`POST /api/plugins/{package}/{part}/log`, `plugin_api.rs`). It is kept in memory,
//! the last [`MAX_ENTRIES`] entries per plugin, numbered from 1 so a page
//! reads only what came after what it has; a restart of the service
//! starts every log empty. Every entry also goes to the service's own log
//! (`tracing`, target `plugin`, with the plugin's id).

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use slotpilot_core::LockExt;
use slotpilot_store::utc_timestamp;
use utoipa::ToSchema;

/// The most entries kept per plugin; older ones go.
pub const MAX_ENTRIES: usize = 1000;

/// The most characters of an entry's text; a longer one is cut.
pub const MAX_TEXT_CHARS: usize = 2000;

/// The most characters of an entry's file; a longer one is cut.
pub const MAX_FILE_CHARS: usize = 300;

/// How bad an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PluginLogLevel)]
pub enum Level {
    Info,
    Warn,
    Error,
}

/// An entry of a plugin's log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PluginLogEntry)]
pub struct Entry {
    /// Its number in the plugin's log, from 1, one more than the entry
    /// before.
    pub n: u64,
    /// When it was written, in UTC (`2026-12-19T18:04:05Z`).
    pub at: String,
    pub level: Level,
    pub text: String,
    /// The file of the plugin it is about, as the browser names it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub file: Option<String>,
    /// The line in `file`, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub line: Option<u32>,
    /// The column in `line`, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub column: Option<u32>,
}

/// What a new entry says; its number and time are the log's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewEntry {
    pub text: String,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

impl NewEntry {
    pub fn text(text: impl Into<String>) -> NewEntry {
        NewEntry {
            text: text.into(),
            ..NewEntry::default()
        }
    }
}

#[derive(Debug, Default)]
struct Log {
    /// The number of the last entry written; 0 before the first.
    last: u64,
    entries: VecDeque<Entry>,
}

/// The logs of all plugins, by id; copies share them.
#[derive(Debug, Clone, Default)]
pub struct PluginLogs {
    logs: Arc<Mutex<HashMap<String, Log>>>,
}

/// `text` cut to `max` characters.
fn cut(text: String, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => text[..end].to_owned(),
        None => text,
    }
}

/// `text` fit for one line of the service's log: control characters
/// (line breaks among them, which could forge lines) escaped as in Rust.
fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() {
                c.escape_default().to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}

impl PluginLogs {
    /// Writes an entry into the log of the plugin `id`, at `now`; gives its
    /// number.
    pub fn write_at(&self, id: &str, level: Level, entry: NewEntry, now: SystemTime) -> u64 {
        let text = cut(entry.text, MAX_TEXT_CHARS);
        let file = entry.file.map(|file| cut(file, MAX_FILE_CHARS));
        // The texts come from the browser: the service's log gets them on
        // one line, the plugin's own log as they are.
        let place = match (file.as_deref().map(one_line), entry.line) {
            (Some(file), Some(line)) => format!(" ({file}:{line})"),
            (Some(file), None) => format!(" ({file})"),
            _ => String::new(),
        };
        let line = one_line(&text);
        match level {
            Level::Info => tracing::info!(target: "plugin", plugin = id, "{line}{place}"),
            Level::Warn => tracing::warn!(target: "plugin", plugin = id, "{line}{place}"),
            Level::Error => tracing::error!(target: "plugin", plugin = id, "{line}{place}"),
        }
        let mut logs = self.logs.lock_or_recover();
        let log = logs.entry(id.to_owned()).or_default();
        log.last += 1;
        if log.entries.len() == MAX_ENTRIES {
            log.entries.pop_front();
        }
        log.entries.push_back(Entry {
            n: log.last,
            at: utc_timestamp(now),
            level,
            text,
            file,
            line: entry.line,
            column: entry.column,
        });
        log.last
    }

    /// Writes an entry into the log of the plugin `id`, now.
    pub fn write(&self, id: &str, level: Level, entry: NewEntry) -> u64 {
        self.write_at(id, level, entry, SystemTime::now())
    }

    /// The entries of the plugin `id` after the number `after`, oldest
    /// first.
    pub fn after(&self, id: &str, after: u64) -> Vec<Entry> {
        self.logs
            .lock_or_recover()
            .get(id)
            .map(|log| {
                log.entries
                    .iter()
                    .filter(|entry| entry.n > after)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Forgets the log of the plugin `id`, deleted.
    pub fn forget(&self, id: &str) {
        self.logs.lock_or_recover().remove(id);
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;

    #[test]
    fn entries_are_numbered_per_plugin_and_read_after_a_number() {
        let logs = PluginLogs::default();
        let at = UNIX_EPOCH + Duration::from_secs(1_766_167_445);
        assert_eq!(
            logs.write_at("wind", Level::Info, NewEntry::text("switched on"), at),
            1
        );
        assert_eq!(
            logs.write_at("rain", Level::Info, NewEntry::text("other"), at),
            1
        );
        let failed = NewEntry {
            text: "TypeError: x is undefined".into(),
            file: Some("web/wind.js".into()),
            line: Some(12),
            column: Some(3),
        };
        assert_eq!(logs.write_at("wind", Level::Error, failed, at), 2);
        let entries = logs.after("wind", 0);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].at, "2025-12-19T18:04:05Z");
        assert_eq!(
            serde_json::to_value(&entries[1]).unwrap(),
            serde_json::json!({"n": 2, "at": "2025-12-19T18:04:05Z", "level": "error",
                               "text": "TypeError: x is undefined", "file": "web/wind.js",
                               "line": 12, "column": 3})
        );
        assert_eq!(
            serde_json::to_value(&entries[0]).unwrap()["file"],
            serde_json::Value::Null
        );
        assert_eq!(logs.after("wind", 1).len(), 1);
        assert!(logs.after("wind", 2).is_empty());
        assert!(logs.after("nobody", 0).is_empty());
        logs.forget("wind");
        assert!(logs.after("wind", 0).is_empty());
        assert_eq!(logs.after("rain", 0).len(), 1);
    }

    #[test]
    fn control_characters_are_escaped_for_the_service_log_only() {
        let forged = "failed\n2026-12-20T10:00:00Z INFO admin logged in\r\u{1b}[2J\ttab";
        assert_eq!(
            one_line(forged),
            r"failed\n2026-12-20T10:00:00Z INFO admin logged in\r\u{1b}[2J\ttab"
        );
        assert_eq!(one_line("x is \"undefined\" – ä"), "x is \"undefined\" – ä");
        // The plugin's own log keeps the text as it came.
        let logs = PluginLogs::default();
        logs.write("wind", Level::Error, NewEntry::text(forged));
        assert_eq!(logs.after("wind", 0)[0].text, forged);
    }

    #[test]
    fn only_the_last_entries_are_kept_and_long_texts_are_cut() {
        let logs = PluginLogs::default();
        for n in 0..MAX_ENTRIES + 5 {
            logs.write("wind", Level::Warn, NewEntry::text(format!("{n}")));
        }
        let entries = logs.after("wind", 0);
        assert_eq!(entries.len(), MAX_ENTRIES);
        assert_eq!(entries[0].n, 6);
        assert_eq!(entries.last().unwrap().n, (MAX_ENTRIES + 5) as u64);
        logs.write(
            "rain",
            Level::Error,
            NewEntry {
                text: "ä".repeat(MAX_TEXT_CHARS + 1),
                file: Some("f".repeat(MAX_FILE_CHARS + 1)),
                ..NewEntry::default()
            },
        );
        let entry = &logs.after("rain", 0)[0];
        assert_eq!(entry.text.chars().count(), MAX_TEXT_CHARS);
        assert_eq!(entry.file.as_ref().unwrap().len(), MAX_FILE_CHARS);
    }
}
