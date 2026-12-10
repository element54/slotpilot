//! The pins a device offered when it was last connected, kept by the
//! device's own id, and which device each track profile last connected
//! to, so the track profile editor can name the pins while the device is
//! away.

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::db::{Database, DbError};

/// Migration 8: the pins of devices seen, and each track's device.
pub(crate) const MIGRATION: &str = "
    CREATE TABLE device_pins (
        device_id TEXT PRIMARY KEY,
        pins TEXT NOT NULL,
        seen_at INTEGER NOT NULL
    ) STRICT;
    CREATE TABLE track_devices (
        track_id TEXT PRIMARY KEY,
        device_id TEXT NOT NULL
    ) STRICT;
";

/// A pin a device offers: its number, the name it gives it, and whether
/// it can be an input or an output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicePin {
    pub number: u8,
    pub label: String,
    pub input: bool,
    pub output: bool,
}

/// The pins of a device as last seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownDevice {
    pub device_id: String,
    pub pins: Vec<DevicePin>,
    /// When it was connected last, in seconds since the Unix epoch.
    pub seen_at_s: i64,
}

impl Database {
    /// Keeps the pins of a device just connected, replacing what was known
    /// of it, and, with a track profile's id, that this track uses it.
    pub fn remember_device_pins(
        &self,
        device_id: &str,
        pins: &[DevicePin],
        seen_at_s: i64,
        track_id: Option<&str>,
    ) -> Result<(), DbError> {
        let json = serde_json::to_string(pins).expect("pins serialize");
        self.conn().execute(
            "INSERT INTO device_pins (device_id, pins, seen_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (device_id) DO UPDATE SET pins = ?2, seen_at = ?3",
            params![device_id, json, seen_at_s],
        )?;
        if let Some(track_id) = track_id {
            self.conn().execute(
                "INSERT INTO track_devices (track_id, device_id) VALUES (?1, ?2)
                 ON CONFLICT (track_id) DO UPDATE SET device_id = ?2",
                params![track_id, device_id],
            )?;
        }
        Ok(())
    }

    /// The pins of a device as last seen, if it was ever connected.
    pub fn device_pins(&self, device_id: &str) -> Result<Option<KnownDevice>, DbError> {
        let row: Option<(String, i64)> = self
            .conn()
            .query_row(
                "SELECT pins, seen_at FROM device_pins WHERE device_id = ?1",
                [device_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(row.and_then(|(json, seen_at_s)| {
            // Unreadable pins count as unknown; the next connection
            // writes them again.
            let pins = serde_json::from_str(&json).ok()?;
            Some(KnownDevice {
                device_id: device_id.to_owned(),
                pins,
                seen_at_s,
            })
        }))
    }

    /// The id of the device a track profile last connected to.
    pub fn track_device(&self, track_id: &str) -> Result<Option<String>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT device_id FROM track_devices WHERE track_id = ?1",
                [track_id],
                |row| row.get(0),
            )
            .optional()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(number: u8, label: &str) -> DevicePin {
        DevicePin {
            number,
            label: label.to_owned(),
            input: true,
            output: false,
        }
    }

    #[test]
    fn a_device_never_connected_is_unknown() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.device_pins("F00D").unwrap(), None);
        assert_eq!(db.track_device("standard").unwrap(), None);
    }

    #[test]
    fn the_pins_last_seen_replace_the_earlier_ones() {
        let db = Database::open_in_memory().unwrap();
        db.remember_device_pins("F00D", &[pin(4, "GPIO4")], 100, None)
            .unwrap();
        db.remember_device_pins("F00D", &[pin(4, "DI1"), pin(5, "DI2")], 200, None)
            .unwrap();
        assert_eq!(
            db.device_pins("F00D").unwrap(),
            Some(KnownDevice {
                device_id: "F00D".into(),
                pins: vec![pin(4, "DI1"), pin(5, "DI2")],
                seen_at_s: 200,
            })
        );
        assert_eq!(db.track_device("standard").unwrap(), None);
    }

    #[test]
    fn a_track_remembers_the_device_it_connected_to_last() {
        let db = Database::open_in_memory().unwrap();
        db.remember_device_pins("F00D", &[pin(4, "DI1")], 100, Some("standard"))
            .unwrap();
        db.remember_device_pins("BEEF", &[pin(1, "GPIO1")], 200, Some("standard"))
            .unwrap();
        db.remember_device_pins("F00D", &[pin(4, "DI1")], 300, None)
            .unwrap();
        assert_eq!(
            db.track_device("standard").unwrap().as_deref(),
            Some("BEEF")
        );
    }
}
