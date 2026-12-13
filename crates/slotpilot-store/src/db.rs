//! The SQLite database in the data folder: everything that is not a profile
//! file. The tables are those of `SCHEMA`; later changes go into further
//! migrations after it.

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

/// The tables of a new database. AUTOINCREMENT keeps ids of deleted
/// drivers, cars, teams and results from coming back, so a stale photo file
/// or a cached id never points at someone else.
const SCHEMA: &str = "
CREATE TABLE users (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    role TEXT NOT NULL CHECK (role IN ('admin', 'race_control')),
    password_hash TEXT NOT NULL
);
CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
);
CREATE INDEX sessions_user_id ON sessions (user_id);
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
INSERT INTO settings (key, value) VALUES ('session_lifetime_s', '43200');

-- API tokens: the SHA-256 hash of the secret, never the secret.
CREATE TABLE api_tokens (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'race_control')),
    secret_hash TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    created_by TEXT NOT NULL,
    last_used_at INTEGER,
    expires_at INTEGER
);

CREATE TABLE drivers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    short_name TEXT NOT NULL,
    spoken_name TEXT
) STRICT;
-- A car's scale is the denominator of 1:n.
CREATE TABLE cars (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    maker TEXT,
    model TEXT,
    class TEXT,
    scale INTEGER
) STRICT;
-- Teams with their drivers in order.
CREATE TABLE teams (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    short_name TEXT NOT NULL,
    spoken_name TEXT
) STRICT;
CREATE TABLE team_members (
    team_id INTEGER NOT NULL REFERENCES teams (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    driver_id INTEGER NOT NULL REFERENCES drivers (id) ON DELETE CASCADE,
    PRIMARY KEY (team_id, driver_id)
) STRICT;
-- Who is on which lane: the driver who starts, the car, a saved team; the
-- further drivers of a lane are in lane_drivers, in the order offered.
CREATE TABLE lane_assignments (
    lane INTEGER PRIMARY KEY CHECK (lane >= 0 AND lane < 16),
    driver_id INTEGER REFERENCES drivers (id) ON DELETE SET NULL,
    car_id INTEGER REFERENCES cars (id) ON DELETE SET NULL,
    team_id INTEGER REFERENCES teams (id) ON DELETE SET NULL
) STRICT;
CREATE TABLE lane_drivers (
    lane INTEGER NOT NULL CHECK (lane >= 0 AND lane < 16),
    position INTEGER NOT NULL,
    driver_id INTEGER NOT NULL REFERENCES drivers (id) ON DELETE CASCADE,
    PRIMARY KEY (lane, driver_id)
) STRICT;

CREATE TABLE view_presets (
    slug TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    settings TEXT NOT NULL
) STRICT;

-- Results of finished runs, with the texts of their certificates.
CREATE TABLE results (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run TEXT NOT NULL,
    document TEXT NOT NULL,
    certificate TEXT
) STRICT;
CREATE INDEX results_run ON results (run);

-- The journal of the run under way.
CREATE TABLE journal (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    entry TEXT NOT NULL
) STRICT;
CREATE TABLE journal_clock (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    at_ms INTEGER NOT NULL
) STRICT;

-- The pins of devices seen, and each track's device.
CREATE TABLE device_pins (
    device_id TEXT PRIMARY KEY,
    pins TEXT NOT NULL,
    seen_at INTEGER NOT NULL
) STRICT;
CREATE TABLE track_devices (
    track_id TEXT PRIMARY KEY,
    device_id TEXT NOT NULL
) STRICT;

-- The keys of OSRP devices, and keys on their way to a device.
CREATE TABLE device_keys (
    uid TEXT PRIMARY KEY,
    key TEXT NOT NULL,
    stored_at INTEGER NOT NULL
) STRICT;
CREATE TABLE device_keys_pending (
    uid TEXT NOT NULL,
    key TEXT NOT NULL,
    stored_at INTEGER NOT NULL,
    PRIMARY KEY (uid, key)
) STRICT;
";

/// Schema changes in order, one SQL batch each, the first making the
/// tables. Each is applied once and counted in `PRAGMA user_version`. Only
/// ever append to this list.
const MIGRATIONS: &[&str] = &[SCHEMA, TRACK_DEVICE_PINS, COMMAND_LOG];

/// Which device each device of a track profile connected to last.
const TRACK_DEVICE_PINS: &str = "
CREATE TABLE track_device_pins (
    track_id TEXT NOT NULL,
    device TEXT NOT NULL,
    device_id TEXT NOT NULL,
    PRIMARY KEY (track_id, device)
) STRICT;
";

/// Who gave which command of race control when; `command` is JSON.
const COMMAND_LOG: &str = "
CREATE TABLE command_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at INTEGER NOT NULL,
    command TEXT NOT NULL
) STRICT;
CREATE INDEX command_log_at ON command_log (at);
";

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
    #[cfg(test)]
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
