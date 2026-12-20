//! The SQLite database in the data folder: everything that is not a profile
//! file. The tables are those of `SCHEMA`; later changes go into further
//! migrations after it.

use std::fmt;
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

use crate::drivers::DriverName;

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

/// One change of the schema: an SQL batch, and what SQL cannot say about
/// the rows there are, run after it.
struct Migration {
    sql: &'static str,
    rows: Option<fn(&Connection) -> rusqlite::Result<()>>,
}

impl Migration {
    const fn sql(sql: &'static str) -> Self {
        Migration { sql, rows: None }
    }
}

/// Schema changes in order, the first making the tables. Each is applied
/// once and counted in `PRAGMA user_version`. Only ever append to this
/// list.
const MIGRATIONS: &[Migration] = &[
    Migration::sql(SCHEMA),
    Migration::sql(TRACK_DEVICE_PINS),
    Migration::sql(COMMAND_LOG),
    Migration {
        sql: DRIVER_NAMES,
        rows: Some(split_driver_names),
    },
    Migration::sql(OSRP_WITHOUT_SESSIONS),
    Migration::sql(AUTO_BACKUP_STATE),
    Migration::sql(SERIES),
    Migration::sql(EVENINGS),
    Migration::sql(SIGNUPS),
    Migration::sql(EXTENSION_STATE),
    Migration::sql(PRESETS_IN_MENU),
    Migration::sql(RUN_NAMES),
];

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

/// A driver's name in two parts, the last name being optional.
const DRIVER_NAMES: &str = "
ALTER TABLE drivers RENAME COLUMN name TO first_name;
ALTER TABLE drivers ADD COLUMN last_name TEXT;
";

/// OSRP devices have neither keys nor sessions any more: the keys, the
/// sessions kept and a firmware update kept in the form of before go.
const OSRP_WITHOUT_SESSIONS: &str = "
DROP TABLE device_keys;
DROP TABLE device_keys_pending;
DELETE FROM settings WHERE key IN ('osrp_sessions', 'osrp_session', 'firmware_update');
";

/// What automatic backups did: since when they count (the update that
/// brought them, so a backup planned before is not due at once), the last
/// that worked and the last that failed.
const AUTO_BACKUP_STATE: &str = "
CREATE TABLE auto_backup_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    since INTEGER NOT NULL,
    success_at INTEGER,
    success_file TEXT,
    failure_at INTEGER,
    failure_kind TEXT,
    failure_detail TEXT
) STRICT;
INSERT INTO auto_backup_state (id, since)
    VALUES (1, CAST(strftime('%s', 'now') AS INTEGER));
";

/// Race series with their rounds, saved points schemes, and which
/// results came from another installation (they count for no records).
const SERIES: &str = "
CREATE TABLE points_schemes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    scheme TEXT NOT NULL
) STRICT;
CREATE TABLE series (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('drivers', 'teams')),
    scheme TEXT NOT NULL,
    drop_results INTEGER NOT NULL DEFAULT 0,
    tie_break TEXT NOT NULL DEFAULT 'places',
    closed INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE series_rounds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    series_id INTEGER NOT NULL REFERENCES series (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    date TEXT,
    track_id TEXT,
    race_result INTEGER REFERENCES results (id) ON DELETE SET NULL,
    qualifying_result INTEGER REFERENCES results (id) ON DELETE SET NULL
) STRICT;
CREATE INDEX series_rounds_series ON series_rounds (series_id);
CREATE INDEX series_rounds_race ON series_rounds (race_result);
CREATE INDEX series_rounds_qualifying ON series_rounds (qualifying_result);
ALTER TABLE results ADD COLUMN imported INTEGER NOT NULL DEFAULT 0;
";

/// Race evenings: templates of their sections, and the evenings driven
/// or under way with where each stands (`state` is JSON).
const EVENINGS: &str = "
CREATE TABLE evening_templates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    sections TEXT NOT NULL
) STRICT;
CREATE TABLE evenings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    started_at TEXT NOT NULL,
    finished_at TEXT,
    state TEXT NOT NULL
) STRICT;
";

/// Guests signing themselves up by QR code: the desk (open until when,
/// with which key, the Wi-Fi shown beside the link) and the sign-ups with
/// what became of them; and the car a driver usually drives, which lane
/// assignment suggests.
const SIGNUPS: &str = "
CREATE TABLE signup_desk (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    open_until INTEGER,
    key TEXT,
    hours INTEGER NOT NULL DEFAULT 4,
    wifi_name TEXT,
    wifi_password TEXT
) STRICT;
INSERT INTO signup_desk (id) VALUES (1);
CREATE TABLE signups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    token_hash TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    first_name TEXT NOT NULL,
    last_name TEXT,
    spoken_name TEXT,
    car_id INTEGER REFERENCES cars (id) ON DELETE SET NULL,
    car_maker TEXT,
    car_model TEXT,
    state TEXT NOT NULL DEFAULT 'pending'
        CHECK (state IN ('pending', 'accepted', 'rejected')),
    driver_id INTEGER REFERENCES drivers (id) ON DELETE SET NULL,
    decided_at INTEGER
) STRICT;
CREATE INDEX signups_state ON signups (state);
ALTER TABLE drivers ADD COLUMN preferred_car_id INTEGER REFERENCES cars (id) ON DELETE SET NULL;
";

/// What the service keeps of an extension package beside its files: on or
/// off, and what else its kind needs (`data`, JSON). A package without a
/// row is as its kind starts.
const EXTENSION_STATE: &str = "
CREATE TABLE extension_state (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    data TEXT NOT NULL DEFAULT '{}'
) STRICT;
";

/// Whether a preset shows in the menu of the app, under the displays;
/// presets saved before do not.
const PRESETS_IN_MENU: &str = "
ALTER TABLE view_presets
    ADD COLUMN in_menu INTEGER NOT NULL DEFAULT 0 CHECK (in_menu IN (0, 1));
";

/// The names race control gives runs: one per run, shared by all its
/// results (`results.run`), not part of their documents.
const RUN_NAMES: &str = "
CREATE TABLE run_names (
    run TEXT PRIMARY KEY,
    name TEXT NOT NULL
) STRICT;
";

/// Splits the names that were one text.
fn split_driver_names(conn: &Connection) -> rusqlite::Result<()> {
    let names: Vec<(i64, String)> = conn
        .prepare("SELECT id, first_name FROM drivers")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (id, name) in names {
        let name = DriverName::split(&name);
        conn.execute(
            "UPDATE drivers SET first_name = ?2, last_name = ?3 WHERE id = ?1",
            rusqlite::params![id, name.first, name.last],
        )?;
    }
    Ok(())
}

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

    /// Opens the database file at `path`, which must be there, as it is:
    /// its schema stays as it was. Only to read what every version has
    /// (the `settings` table) and to copy it, before it is brought up to
    /// date ([`crate::update_backup`]).
    pub(crate) fn open_as_it_is(path: &Path) -> Result<Self, DbError> {
        // Not read-only: a journal left by a crash must be rolled back
        // before the file reads consistently, as on every open.
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        Ok(Self { conn })
    }

    fn init(conn: Connection) -> Result<Self, DbError> {
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let mut db = Self { conn };
        db.migrate()?;
        crate::results::results_touched();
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
            tx.execute_batch(migration.sql)?;
            if let Some(rows) = migration.rows {
                rows(&tx)?;
            }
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

    /// Runs `work` so that either all it changes is kept or, if it fails
    /// (or panics), nothing: as a transaction of its own, or as a part of
    /// one begun already that is undone on its own.
    pub fn atomically<T, E: From<DbError>>(
        &self,
        work: impl FnOnce(&Self) -> Result<T, E>,
    ) -> Result<T, E> {
        self.conn
            .execute_batch("SAVEPOINT atomically")
            .map_err(|error| E::from(error.into()))?;
        let mut part = Undo {
            conn: &self.conn,
            kept: false,
        };
        let value = work(self)?;
        self.conn
            .execute_batch("RELEASE atomically")
            .map_err(|error| E::from(error.into()))?;
        part.kept = true;
        Ok(value)
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub(crate) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}

/// The migrations a database file still needs: they bring its schema from
/// version `from` to `to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingMigrations {
    pub from: usize,
    pub to: usize,
}

/// Which migrations [`Database::open`] would apply to the database file at
/// `path`, found without changing it: `None` if there is no file, if it is
/// new (schema version 0, nothing in it yet), up to date, or from a newer
/// SlotPilot (which `open` refuses).
pub fn pending_migrations(path: &Path) -> Result<Option<PendingMigrations>, DbError> {
    if !path.exists() {
        return Ok(None);
    }
    let db = Database::open_as_it_is(path)?;
    let version: i64 = db
        .conn
        .pragma_query_value(None, "user_version", |row| row.get(0))?;
    let from = usize::try_from(version).unwrap_or(usize::MAX);
    Ok(
        (from > 0 && from < MIGRATIONS.len()).then_some(PendingMigrations {
            from,
            to: MIGRATIONS.len(),
        }),
    )
}

/// Checks the database file at `path` for damage with SQLite's
/// `PRAGMA quick_check`, without changing it: a database broken past its
/// first page opens all the same, and fails only once that page is read.
pub(crate) fn quick_check(path: &Path) -> Result<(), DbError> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut statement = conn.prepare("PRAGMA quick_check")?;
    let problems = statement
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    if problems == ["ok"] {
        return Ok(());
    }
    Err(DbError::Sqlite(rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
        Some(problems.join("; ")),
    )))
}

/// Undoes the changes since the savepoint of [`Database::atomically`]
/// unless they are to be kept.
struct Undo<'a> {
    conn: &'a Connection,
    kept: bool,
}

impl Drop for Undo<'_> {
    fn drop(&mut self) {
        if !self.kept
            && let Err(error) = self
                .conn
                .execute_batch("ROLLBACK TO atomically; RELEASE atomically")
        {
            tracing::error!("cannot undo the changes of a failed step: {error}");
        }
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

/// A database file as the version before the first and last names wrote it
/// (`user_version` 3), with `fill` run on it, for tests.
#[cfg(test)]
pub(crate) fn write_version_3(path: &Path, fill: &str) {
    let conn = Connection::open(path).unwrap();
    for migration in &MIGRATIONS[..3] {
        conn.execute_batch(migration.sql).unwrap();
    }
    conn.pragma_update(None, "user_version", 3).unwrap();
    conn.execute_batch(fill).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::DriverId;
    use crate::{DriverInput, LaneAssignment, RecordError, TeamId};

    #[test]
    fn what_fails_atomically_leaves_nothing_behind() {
        let db = Database::open_in_memory().unwrap();
        let names = |db: &Database| -> Vec<String> {
            db.drivers()
                .unwrap()
                .into_iter()
                .map(|driver| driver.name.full())
                .collect()
        };
        let refused: Result<(), DbError> = db.atomically(|db| {
            db.create_driver(&DriverInput::named("Anna", "ANN"))
                .unwrap();
            Err(DbError::TooNew { version: 0 })
        });
        assert!(refused.is_err());
        assert!(names(&db).is_empty());
        // Nested: a part that fails is undone, the rest is kept.
        let kept: Result<(), DbError> = db.atomically(|db| {
            db.create_driver(&DriverInput::named("Bert", "BER"))
                .unwrap();
            let inner: Result<(), DbError> = db.atomically(|db| {
                db.create_driver(&DriverInput::named("Cleo", "CLE"))
                    .unwrap();
                Err(DbError::TooNew { version: 0 })
            });
            assert!(inner.is_err());
            db.atomically(|db| {
                db.create_driver(&DriverInput::named("Dora", "DOR"))
                    .map(drop)
                    .map_err(|_| DbError::TooNew { version: 0 })
            })
        });
        kept.unwrap();
        assert_eq!(names(&db), ["Bert", "Dora"]);
        // A panic undoes it too.
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _: Result<(), DbError> = db.atomically(|db| {
                db.create_driver(&DriverInput::named("Emil", "EMI"))
                    .unwrap();
                panic!("in the middle");
            });
        }));
        assert!(caught.is_err());
        assert_eq!(names(&db), ["Bert", "Dora"]);
        db.create_driver(&DriverInput::named("Fritz", "FRI"))
            .unwrap();
        assert!(db.conn().is_autocommit());
    }

    #[test]
    fn writes_of_their_own_all_or_nothing_nest_in_a_part() {
        use crate::journal::JournalWrite;
        let folder = tempfile::tempdir().unwrap();
        let photos = crate::Photos::new(folder.path());
        let db = Database::open_in_memory().unwrap();
        let anna = db
            .create_driver(&DriverInput::named("Anna", "ANN"))
            .unwrap();
        let refused: Result<(), RecordError> = db.atomically(|db| {
            db.write_journal(&[JournalWrite::Append("{}")])?;
            let team = db.create_team(&crate::TeamInput {
                name: "Red".to_owned(),
                short_name: "RED".to_owned(),
                spoken_name: None,
                members: vec![anna.id],
            })?;
            db.update_team(
                team.id,
                &crate::TeamInput {
                    name: "Blue".to_owned(),
                    short_name: "BLU".to_owned(),
                    spoken_name: None,
                    members: vec![],
                },
            )?;
            db.set_lane_assignment(
                0,
                &LaneAssignment {
                    driver: Some(anna.id),
                    ..LaneAssignment::default()
                },
            )?;
            db.create_preset(&crate::PresetInput {
                name: "Big".to_owned(),
                settings: Default::default(),
            })?;
            db.delete_driver(anna.id, &photos)?;
            Err(RecordError::NotFound)
        });
        assert!(matches!(refused, Err(RecordError::NotFound)));
        assert!(db.journal().unwrap().is_empty());
        assert!(db.teams().unwrap().is_empty());
        assert_eq!(db.lane_assignments().unwrap()[0], LaneAssignment::default());
        assert!(db.presets().unwrap().is_empty());
        assert_eq!(db.drivers().unwrap().len(), 1);
        assert!(db.conn().is_autocommit());
    }

    #[test]
    fn names_of_one_text_become_first_and_last_names() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        write_version_3(
            &path,
            "INSERT INTO drivers (id, name, short_name, spoken_name) VALUES
                (1, 'Anna Schmidt', 'SMI', 'Anna Schmitt'),
                (2, 'Bert', 'BER', NULL),
                (4, 'Jan  Peter van der Berg', 'JPB', NULL);
             INSERT INTO teams (id, name, short_name, spoken_name)
                VALUES (1, 'Team Blue Sky', 'TBS', NULL);
             INSERT INTO team_members VALUES (1, 0, 4), (1, 1, 1);
             INSERT INTO lane_assignments (lane, driver_id) VALUES (0, 1);
             INSERT INTO lane_drivers VALUES (0, 0, 2);
             INSERT INTO settings (key, value) VALUES ('x', '1');",
        );
        // Opened twice: the names are split only once.
        drop(Database::open(&path).unwrap());
        let db = Database::open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len() as i64);
        let drivers: Vec<_> = db
            .drivers()
            .unwrap()
            .into_iter()
            .map(|d| (d.id.0, d.name.first, d.name.last, d.short_name))
            .collect();
        let row = |id, first: &str, last: Option<&str>, short: &str| {
            let last = last.map(str::to_owned);
            (id, first.to_owned(), last, short.to_owned())
        };
        assert_eq!(
            drivers,
            [
                row(1, "Anna", Some("Schmidt"), "SMI"),
                row(2, "Bert", None, "BER"),
                row(4, "Jan Peter van der", Some("Berg"), "JPB"),
            ]
        );
        let anna = db.driver(DriverId(1)).unwrap().unwrap();
        assert_eq!(anna.spoken_name.as_deref(), Some("Anna Schmitt"));
        let team = db.team(TeamId(1)).unwrap().unwrap();
        assert_eq!(team.name, "Team Blue Sky", "teams keep one name");
        assert_eq!(team.members, [DriverId(4), DriverId(1)]);
        assert_eq!(
            db.lane_assignments().unwrap()[0],
            LaneAssignment {
                driver: Some(DriverId(1)),
                co_drivers: vec![DriverId(2)],
                ..LaneAssignment::default()
            }
        );
    }

    #[test]
    fn osrp_keys_sessions_and_old_updates_go() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        {
            let conn = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..4] {
                conn.execute_batch(migration.sql).unwrap();
            }
            conn.pragma_update(None, "user_version", 4).unwrap();
            conn.execute_batch(
                "INSERT INTO device_keys VALUES ('F00D', 'AB', 1);
                 INSERT INTO device_keys_pending VALUES ('F00D', 'CD', 2);
                 INSERT INTO settings (key, value) VALUES
                    ('osrp_sessions', '{}'),
                    ('osrp_session', '{}'),
                    ('firmware_update', '{\"phase\":\"trial\"}'),
                    ('x', '1');",
            )
            .unwrap();
        }
        let db = Database::open(&path).unwrap();
        let tables: i64 = db
            .conn()
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name LIKE 'device_keys%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0);
        let keys: Vec<String> = db
            .conn()
            .prepare("SELECT key FROM settings WHERE key NOT LIKE 'session%' ORDER BY key")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(keys, ["x"]);
    }

    #[test]
    fn results_saved_before_series_stay_and_may_be_assigned() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        let document = serde_json::to_string(&crate::results::tests::sample()).unwrap();
        {
            let conn = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..6] {
                conn.execute_batch(migration.sql).unwrap();
            }
            conn.pragma_update(None, "user_version", 6).unwrap();
            conn.execute(
                "INSERT INTO results (run, document) VALUES ('old', ?1)",
                [&document],
            )
            .unwrap();
        }
        let db = Database::open(&path).unwrap();
        let saved = db.results().unwrap();
        assert_eq!(saved.len(), 1);
        assert!(!saved[0].imported);
        let series = db
            .create_series(&crate::SeriesInput {
                name: "Cup".to_owned(),
                scheme: crate::PointsScheme::f1(),
                ..crate::SeriesInput::default()
            })
            .unwrap();
        db.assign_result(crate::SeriesId(series.id), None, saved[0].id)
            .unwrap();
        let series = db.series(crate::SeriesId(series.id)).unwrap().unwrap();
        assert_eq!(db.table_of(&series).unwrap().rows[0].total, 25);
    }

    #[test]
    fn a_database_of_before_the_state_of_extensions_keeps_its_data() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        let before = migration_of(EXTENSION_STATE);
        {
            let conn = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..before] {
                conn.execute_batch(migration.sql).unwrap();
            }
            conn.pragma_update(None, "user_version", before as i64)
                .unwrap();
            conn.execute(
                "INSERT INTO view_presets (slug, name, settings) VALUES ('tv', 'TV', '{}')",
                [],
            )
            .unwrap();
        }
        let db = Database::open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len() as i64);
        assert_eq!(db.presets().unwrap()[0].name, "TV");
        assert!(db.extension_states().unwrap().is_empty());
        assert!(
            db.extension_enabled("club-tv", crate::ExtensionKind::Layout)
                .unwrap()
        );
    }

    /// The place of the migration `sql` in the list.
    fn migration_of(sql: &str) -> usize {
        MIGRATIONS.iter().position(|m| m.sql == sql).unwrap()
    }

    #[test]
    fn presets_of_before_the_menu_do_not_show_in_it() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        let before = migration_of(PRESETS_IN_MENU);
        {
            let conn = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..before] {
                conn.execute_batch(migration.sql).unwrap();
            }
            conn.pragma_update(None, "user_version", before as i64)
                .unwrap();
            conn.execute(
                "INSERT INTO view_presets (slug, name, settings) VALUES ('tv', 'TV', '{}')",
                [],
            )
            .unwrap();
        }
        let db = Database::open(&path).unwrap();
        let presets = db.presets().unwrap();
        assert_eq!(presets[0].name, "TV");
        assert!(!presets[0].in_menu);
    }

    #[test]
    fn results_of_before_the_names_of_runs_have_none() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        let before = migration_of(RUN_NAMES);
        {
            let conn = Connection::open(&path).unwrap();
            for migration in &MIGRATIONS[..before] {
                conn.execute_batch(migration.sql).unwrap();
            }
            conn.pragma_update(None, "user_version", before as i64)
                .unwrap();
            let document = serde_json::to_string(&crate::results::tests::sample()).unwrap();
            conn.execute(
                "INSERT INTO results (run, document) VALUES ('r1', ?1)",
                [document],
            )
            .unwrap();
        }
        let db = Database::open(&path).unwrap();
        let saved = db.results().unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, None);
        db.set_run_name("r1", Some("Club race")).unwrap();
        assert_eq!(db.results().unwrap()[0].name.as_deref(), Some("Club race"));
    }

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
