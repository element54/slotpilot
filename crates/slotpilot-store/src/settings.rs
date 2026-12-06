//! Service settings stored in the database, each with a default.

use std::time::Duration;

use rusqlite::{OptionalExtension, params};

use crate::db::{Database, DbError};

/// How long a login lasts unless set otherwise: 12 hours.
pub const DEFAULT_SESSION_LIFETIME: Duration = Duration::from_secs(12 * 60 * 60);

const SESSION_LIFETIME_KEY: &str = "session_lifetime_s";
const SETUP_CHOICES_KEY: &str = "setup_choices";

impl Database {
    /// How long a login lasts.
    pub fn session_lifetime(&self) -> Result<Duration, DbError> {
        let seconds = self
            .setting(SESSION_LIFETIME_KEY)?
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|&seconds| seconds > 0);
        Ok(seconds.map_or(DEFAULT_SESSION_LIFETIME, Duration::from_secs))
    }

    pub fn set_session_lifetime(&mut self, lifetime: Duration) -> Result<(), DbError> {
        self.set_setting(SESSION_LIFETIME_KEY, &lifetime.as_secs().to_string())
    }

    /// The choices race control made in setup, as the server wrote them
    /// (opaque JSON), so they survive a restart of the service.
    pub fn setup_choices(&self) -> Result<Option<String>, DbError> {
        self.setting(SETUP_CHOICES_KEY)
    }

    pub fn set_setup_choices(&mut self, json: &str) -> Result<(), DbError> {
        self.set_setting(SETUP_CHOICES_KEY, json)
    }

    fn setting(&self, key: &str) -> Result<Option<String>, DbError> {
        Ok(self
            .conn()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    fn set_setting(&mut self, key: &str, value: &str) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_lifetime_defaults_to_12_hours_and_can_change() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.session_lifetime().unwrap(), DEFAULT_SESSION_LIFETIME);
        db.set_session_lifetime(Duration::from_secs(600)).unwrap();
        assert_eq!(db.session_lifetime().unwrap(), Duration::from_secs(600));
    }

    #[test]
    fn a_broken_session_lifetime_falls_back_to_the_default() {
        let mut db = Database::open_in_memory().unwrap();
        db.set_setting(SESSION_LIFETIME_KEY, "soon").unwrap();
        assert_eq!(db.session_lifetime().unwrap(), DEFAULT_SESSION_LIFETIME);
        db.set_setting(SESSION_LIFETIME_KEY, "0").unwrap();
        assert_eq!(db.session_lifetime().unwrap(), DEFAULT_SESSION_LIFETIME);
    }

    #[test]
    fn setup_choices_are_kept_as_written() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.setup_choices().unwrap(), None);
        db.set_setup_choices(r#"{"kind":"race"}"#).unwrap();
        db.set_setup_choices(r#"{"kind":"practice"}"#).unwrap();
        assert_eq!(
            db.setup_choices().unwrap().as_deref(),
            Some(r#"{"kind":"practice"}"#)
        );
    }
}
