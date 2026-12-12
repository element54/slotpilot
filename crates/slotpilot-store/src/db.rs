//! The SQLite database in the data folder: everything that is not a profile
//! file. Each module adds its tables through the migrations below.

use std::fmt;
use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

/// The SQLite database in the data folder (`slotpilot.db`).
pub struct Database {
    conn: Connection,
}

/// The file name of the database in the data folder.
pub const FILE_NAME: &str = "slotpilot.db";

/// Schema changes in order, one SQL batch each. Each is applied once and
/// counted in `PRAGMA user_version`. Only ever append to this list.
const MIGRATIONS: &[&str] = &[
    crate::users::MIGRATION,
    crate::drivers::MIGRATION,
    crate::presets::MIGRATION,
    crate::cars::MIGRATION_DROP_FUEL,
    crate::results::MIGRATION,
    crate::journal::MIGRATION,
    crate::cars::MIGRATION_SCALE_NUMBER,
    crate::device_pins::MIGRATION,
    crate::teams::MIGRATION,
    crate::api_tokens::MIGRATION,
    crate::certificates::MIGRATION,
    crate::device_keys::MIGRATION,
    crate::device_keys::MIGRATION_PENDING,
];

/// How long to wait for another process (e.g. the command line next to the
/// running service) that holds a lock.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

impl Database {
    /// Opens the database file, creating it if needed, and brings its
    /// schema up to date.
    pub fn open(path: &Path) -> Result<Self, DbError> {
        Self::init(Connection::open(path)?)
    }

    /// A fresh database that lives only in memory, for tests.
    pub fn open_in_memory() -> Result<Self, DbError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self, DbError> {
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let mut db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&mut self) -> Result<(), DbError> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        let version = usize::try_from(version).unwrap_or(usize::MAX);
        if version > MIGRATIONS.len() {
            return Err(DbError::TooNew { version });
        }
        for migration in &MIGRATIONS[version..] {
            tx.execute_batch(migration)?;
        }
        tx.pragma_update(None, "user_version", MIGRATIONS.len() as i64)?;
        tx.commit()?;
        Ok(())
    }

    /// The schema version: the number of migrations applied.
    pub fn schema_version(&self) -> Result<i64, DbError> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?)
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub(crate) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}

#[derive(Debug)]
pub enum DbError {
    Sqlite(rusqlite::Error),
    /// The file was written by a newer SlotPilot with more migrations.
    TooNew {
        version: usize,
    },
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DbError::Sqlite(error) => write!(f, "database error: {error}"),
            DbError::TooNew { version } => write!(
                f,
                "the database has schema version {version}, newer than this SlotPilot knows"
            ),
        }
    }
}

impl std::error::Error for DbError {}

impl From<rusqlite::Error> for DbError {
    fn from(error: rusqlite::Error) -> Self {
        DbError::Sqlite(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_database_gets_every_migration() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len() as i64);
    }

    #[test]
    fn foreign_keys_are_enforced() {
        let db = Database::open_in_memory().unwrap();
        let on: bool = db
            .conn()
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .unwrap();
        assert!(on);
    }

    #[test]
    fn opening_again_keeps_the_data_and_applies_nothing_twice() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        {
            let db = Database::open(&path).unwrap();
            db.conn()
                .execute("INSERT INTO settings (key, value) VALUES ('x', '1')", [])
                .unwrap();
        }
        let db = Database::open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len() as i64);
        let value: String = db
            .conn()
            .query_row("SELECT value FROM settings WHERE key = 'x'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(value, "1");
    }

    #[test]
    fn only_missing_migrations_are_applied() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(MIGRATIONS[0]).unwrap();
            conn.pragma_update(None, "user_version", 1).unwrap();
            conn.execute("INSERT INTO settings (key, value) VALUES ('x', '1')", [])
                .unwrap();
        }
        let db = Database::open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len() as i64);
        db.conn()
            .execute("INSERT INTO cars (name) VALUES ('New')", [])
            .unwrap();
    }

    #[test]
    fn a_database_from_a_newer_version_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", MIGRATIONS.len() as i64 + 1)
                .unwrap();
        }
        assert!(matches!(Database::open(&path), Err(DbError::TooNew { .. })));
    }
}
