//! The key of each OSRP device, by its uid: the secret SlotPilot proves
//! protected actions with (firmware updates, the bootloader, a new key,
//! protected settings). Kept in the database, so a backup carries it.

use rusqlite::{OptionalExtension, params};

use crate::db::{Database, DbError};

/// Migration 12: the keys of devices.
pub(crate) const MIGRATION: &str = "
    CREATE TABLE device_keys (
        uid TEXT PRIMARY KEY,
        key TEXT NOT NULL,
        stored_at INTEGER NOT NULL
    ) STRICT;
";

impl Database {
    /// The key kept for the device `uid` (any case), as 64 hex digits.
    pub fn device_key(&self, uid: &str) -> Result<Option<String>, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT key FROM device_keys WHERE uid = ?1",
                [uid.to_ascii_uppercase()],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Keeps `key` (64 hex digits) for the device `uid`, replacing one kept
    /// before.
    pub fn set_device_key(&self, uid: &str, key: &str, stored_at_s: i64) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT INTO device_keys (uid, key, stored_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (uid) DO UPDATE SET key = ?2, stored_at = ?3",
            params![
                uid.to_ascii_uppercase(),
                key.to_ascii_uppercase(),
                stored_at_s
            ],
        )?;
        Ok(())
    }

    /// Forgets the key of the device `uid`; whether one was kept.
    pub fn forget_device_key(&self, uid: &str) -> Result<bool, DbError> {
        Ok(self.conn().execute(
            "DELETE FROM device_keys WHERE uid = ?1",
            [uid.to_ascii_uppercase()],
        )? > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_kept_by_uid_replaced_and_forgotten() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.device_key("7C1F").unwrap(), None);
        db.set_device_key("7c1f", &"ab".repeat(32), 1).unwrap();
        assert_eq!(db.device_key("7C1F").unwrap(), Some("AB".repeat(32)));
        db.set_device_key("7C1F", &"cd".repeat(32), 2).unwrap();
        assert_eq!(db.device_key("7c1f").unwrap(), Some("CD".repeat(32)));
        assert!(db.forget_device_key("7C1F").unwrap());
        assert!(!db.forget_device_key("7C1F").unwrap());
        assert_eq!(db.device_key("7C1F").unwrap(), None);
    }
}
