//! The key of each OSRP device, by its uid: the secret SlotPilot proves
//! protected actions with (firmware updates, the bootloader, a new key,
//! protected settings). Kept in the database, so a backup carries it.
//!
//! A new key is kept as pending before it goes to the device: if the
//! answer to `KEY set` is lost, the device may have either key, and the
//! next proof finds out which.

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

/// Migration 13: keys on their way to a device.
pub(crate) const MIGRATION_PENDING: &str = "
    CREATE TABLE device_keys_pending (
        uid TEXT NOT NULL,
        key TEXT NOT NULL,
        stored_at INTEGER NOT NULL,
        PRIMARY KEY (uid, key)
    ) STRICT;
";

impl Database {
    /// The keys on their way to the device `uid`, the newest first: each
    /// sent with a `KEY set` whose answer was lost.
    pub fn pending_device_keys(&self, uid: &str) -> Result<Vec<String>, DbError> {
        let conn = self.conn();
        let mut statement = conn.prepare(
            "SELECT key FROM device_keys_pending WHERE uid = ?1
             ORDER BY stored_at DESC, rowid DESC",
        )?;
        let keys = statement
            .query_map([uid.to_ascii_uppercase()], |row| row.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(keys)
    }

    /// Keeps `key` as on its way to the device `uid`, beside any other.
    pub fn add_pending_device_key(
        &self,
        uid: &str,
        key: &str,
        stored_at_s: i64,
    ) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT INTO device_keys_pending (uid, key, stored_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (uid, key) DO UPDATE SET stored_at = ?3",
            params![
                uid.to_ascii_uppercase(),
                key.to_ascii_uppercase(),
                stored_at_s
            ],
        )?;
        Ok(())
    }

    /// Forgets `key` as on its way to the device `uid`.
    pub fn forget_pending_device_key(&self, uid: &str, key: &str) -> Result<(), DbError> {
        self.conn().execute(
            "DELETE FROM device_keys_pending WHERE uid = ?1 AND key = ?2",
            params![uid.to_ascii_uppercase(), key.to_ascii_uppercase()],
        )?;
        Ok(())
    }

    /// Forgets every key on its way to the device `uid`.
    pub fn forget_pending_device_keys(&self, uid: &str) -> Result<(), DbError> {
        self.conn().execute(
            "DELETE FROM device_keys_pending WHERE uid = ?1",
            [uid.to_ascii_uppercase()],
        )?;
        Ok(())
    }

    /// `key` proved to be the one the device `uid` has: it becomes the
    /// kept key, and no other is on its way any more.
    pub fn confirm_device_key(
        &self,
        uid: &str,
        key: &str,
        stored_at_s: i64,
    ) -> Result<(), DbError> {
        self.set_device_key(uid, key, stored_at_s)?;
        self.forget_pending_device_keys(uid)
    }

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

    #[test]
    fn keys_on_their_way_are_kept_apart_until_one_is_confirmed() {
        let db = Database::open_in_memory().unwrap();
        db.set_device_key("7C1F", &"ab".repeat(32), 1).unwrap();
        db.add_pending_device_key("7c1f", &"cd".repeat(32), 2)
            .unwrap();
        db.add_pending_device_key("7C1F", &"ef".repeat(32), 3)
            .unwrap();
        assert_eq!(db.device_key("7C1F").unwrap(), Some("AB".repeat(32)));
        assert_eq!(
            db.pending_device_keys("7C1F").unwrap(),
            ["EF".repeat(32), "CD".repeat(32)]
        );
        db.forget_pending_device_key("7C1F", &"ef".repeat(32))
            .unwrap();
        assert_eq!(db.pending_device_keys("7C1F").unwrap(), ["CD".repeat(32)]);
        db.add_pending_device_key("7C1F", &"ef".repeat(32), 4)
            .unwrap();
        db.confirm_device_key("7C1F", &"CD".repeat(32), 5).unwrap();
        assert_eq!(db.device_key("7C1F").unwrap(), Some("CD".repeat(32)));
        assert!(db.pending_device_keys("7C1F").unwrap().is_empty());
    }
}
