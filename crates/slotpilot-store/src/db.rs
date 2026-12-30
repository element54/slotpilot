//! The SQLite database in the data folder: everything that is not a profile
//! file. A new database gets the tables of `BASE_SCHEMA`, those of
//! SlotPilot 0.1.0; later changes go into further migrations after it.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

/// The SQLite database in the data folder (`slotpilot.db`).
pub struct Database {
    conn: Connection,
}

/// The file name of the database in the data folder.
pub const FILE_NAME: &str = "slotpilot.db";

/// The schema version of the databases of SlotPilot 0.1.0, the oldest this
/// version brings up to date: that of [`BASE_SCHEMA`]. A database of a
/// version before (schema versions 1 to 8) is refused
/// ([`DbError::TooOld`]); SlotPilot 0.2.0 still updates it.
pub const OLDEST_VERSION: usize = 9;

/// The schema version of a database brought up to date.
const LATEST_VERSION: usize = OLDEST_VERSION + MIGRATIONS.len();

/// The tables of a new database, as SlotPilot 0.1.0 left them (schema
/// version [`OLDEST_VERSION`]), with the rows it put in. The columns are in
/// the order its migrations gave them, so that a database it wrote and a
/// new one are alike (`tests/installed.rs` compares them). AUTOINCREMENT
/// keeps ids of deleted drivers, cars, teams and results from coming back,
/// so a stale photo file or a cached id never points at someone else.
const BASE_SCHEMA: &str = "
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

-- A driver's name in two parts, the last name being optional, and the car
-- they usually drive, which lane assignment suggests.
CREATE TABLE drivers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    first_name TEXT NOT NULL,
    short_name TEXT NOT NULL,
    spoken_name TEXT,
    last_name TEXT,
    preferred_car_id INTEGER REFERENCES cars (id) ON DELETE SET NULL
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

-- Results of finished runs, with the texts of their certificates, and
-- whether they came from another installation (they count for no
-- records).
CREATE TABLE results (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run TEXT NOT NULL,
    document TEXT NOT NULL,
    certificate TEXT,
    imported INTEGER NOT NULL DEFAULT 0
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

-- The pins of devices seen, each track's device, and which device each
-- device of a track profile connected to last.
CREATE TABLE device_pins (
    device_id TEXT PRIMARY KEY,
    pins TEXT NOT NULL,
    seen_at INTEGER NOT NULL
) STRICT;
CREATE TABLE track_devices (
    track_id TEXT PRIMARY KEY,
    device_id TEXT NOT NULL
) STRICT;
CREATE TABLE track_device_pins (
    track_id TEXT NOT NULL,
    device TEXT NOT NULL,
    device_id TEXT NOT NULL,
    PRIMARY KEY (track_id, device)
) STRICT;

-- Who gave which command of race control when; `command` is JSON.
CREATE TABLE command_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    at INTEGER NOT NULL,
    command TEXT NOT NULL
) STRICT;
CREATE INDEX command_log_at ON command_log (at);

-- What automatic backups did: since when they count (the making of the
-- database, so a backup planned before is not due at once), the last that
-- worked and the last that failed.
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

-- Race series with their rounds, and saved points schemes.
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

-- Race evenings: templates of their sections, and the evenings driven or
-- under way with where each stands (`state` is JSON).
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

-- Guests signing themselves up by QR code: the desk (open until when,
-- with which key, the Wi-Fi shown beside the link) and the sign-ups with
-- what became of them.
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
";

/// Schema changes since 0.1.0 in order, after [`BASE_SCHEMA`]: the first
/// brings a database to schema version `OLDEST_VERSION + 1`, and so on.
/// Each is applied once and counted in `PRAGMA user_version`. Only ever
/// append to this list.
const MIGRATIONS: &[&str] = &[
    EXTENSION_STATE,
    PRESETS_IN_MENU,
    RUN_NAMES,
    BIRTH_DATES,
    GUESTS,
    crate::lap_log::LAP_LOG,
    crate::lap_log::LAPS_DELETED,
    crate::results::OWN_PAST,
    crate::data_import::DATA_IMPORT,
    crate::device_pins::COCKPITXP_IDS,
    crate::lap_log::LAPS_OFF_PACE,
    crate::evening_plan::PLANNED_EVENINGS,
    crate::evening_plan::NAMES_OF_ROUNDS,
    crate::evening_plan::EVENINGS_ASSIGNED_BY_HAND,
    crate::identity::UUIDS,
    crate::foreign_tracks::FOREIGN_TRACKS,
    crate::series_package::PACKAGES_TAKEN_OVER,
];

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

/// The drivers' birth dates as ISO text (`1987-05-03`), optional: the
/// drivers saved before have none.
const BIRTH_DATES: &str = "
ALTER TABLE drivers ADD COLUMN birth_date TEXT;
";

/// Whether a driver is a guest; the drivers saved before are regular ones.
const GUESTS: &str = "
ALTER TABLE drivers ADD COLUMN guest INTEGER NOT NULL DEFAULT 0 CHECK (guest IN (0, 1));
";

/// How long to wait for another process (e.g. the command line next to the
/// running service) that holds a lock.
pub(crate) const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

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

    pub(crate) fn init(conn: Connection) -> Result<Self, DbError> {
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.pragma_update(None, "foreign_keys", true)?;
        let mut db = Self { conn };
        db.migrate()?;
        crate::results::results_touched();
        crate::lap_log::laps_touched();
        Ok(db)
    }

    fn migrate(&mut self) -> Result<(), DbError> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        let version = usize::try_from(version).unwrap_or(usize::MAX);
        let pending = match version {
            0 => {
                tx.execute_batch(BASE_SCHEMA)?;
                MIGRATIONS
            }
            _ if version < OLDEST_VERSION => return Err(DbError::TooOld { version }),
            _ if version > LATEST_VERSION => return Err(DbError::TooNew { version }),
            _ => &MIGRATIONS[version - OLDEST_VERSION..],
        };
        for sql in pending {
            tx.execute_batch(sql)?;
        }
        tx.pragma_update(None, "user_version", LATEST_VERSION as i64)?;
        tx.commit()?;
        Ok(())
    }

    /// The file it is in; `None` for one only in memory.
    pub fn file(&self) -> Option<PathBuf> {
        let path = self.conn.path().filter(|path| !path.is_empty())?;
        Some(PathBuf::from(path))
    }

    /// The schema version: [`OLDEST_VERSION`] and the number of migrations
    /// applied since.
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
/// SlotPilot or one before 0.1.0 (which `open` refuses).
pub fn pending_migrations(path: &Path) -> Result<Option<PendingMigrations>, DbError> {
    if !path.exists() {
        return Ok(None);
    }
    let db = Database::open_as_it_is(path)?;
    let version: i64 = db
        .conn
        .pragma_query_value(None, "user_version", |row| row.get(0))?;
    let from = usize::try_from(version).unwrap_or(usize::MAX);
    Ok((OLDEST_VERSION..LATEST_VERSION)
        .contains(&from)
        .then_some(PendingMigrations {
            from,
            to: LATEST_VERSION,
        }))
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
    /// The file was written by a SlotPilot before 0.1.0 (a schema version
    /// below [`OLDEST_VERSION`]), which this version no longer brings up
    /// to date.
    TooOld {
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
            DbError::TooOld { version } => write!(
                f,
                "the database has schema version {version}, from a SlotPilot before 0.1.0, \
                 which this version no longer brings up to date: start SlotPilot 0.2.0 on it \
                 once first, or restore a backup of 0.1.0 or later"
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

/// A database file of the schema version `version`, from
/// [`OLDEST_VERSION`] (as 0.1.0 wrote it) on, with `fill` run on it, for
/// tests.
#[cfg(test)]
pub(crate) fn write_version(path: &Path, version: usize, fill: &str) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(BASE_SCHEMA).unwrap();
    for sql in &MIGRATIONS[..version - OLDEST_VERSION] {
        conn.execute_batch(sql).unwrap();
    }
    conn.pragma_update(None, "user_version", version as i64)
        .unwrap();
    conn.execute_batch(fill).unwrap();
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{DriverInput, LaneAssignment, RecordError};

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
    fn a_database_of_before_the_state_of_extensions_keeps_its_data() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        write_version(
            &path,
            version_before(EXTENSION_STATE),
            "INSERT INTO view_presets (slug, name, settings) VALUES ('tv', 'TV', '{}')",
        );
        let db = Database::open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), LATEST_VERSION as i64);
        assert_eq!(db.presets().unwrap()[0].name, "TV");
        assert!(db.extension_states().unwrap().is_empty());
        assert!(
            db.extension_enabled("club-tv", crate::ExtensionKind::Layout)
                .unwrap()
        );
    }

    /// The schema version of a database before the migration `sql`.
    pub(crate) fn version_before(sql: &str) -> usize {
        OLDEST_VERSION + MIGRATIONS.iter().position(|m| *m == sql).unwrap()
    }

    #[test]
    fn presets_of_before_the_menu_do_not_show_in_it() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        write_version(
            &path,
            version_before(PRESETS_IN_MENU),
            "INSERT INTO view_presets (slug, name, settings) VALUES ('tv', 'TV', '{}')",
        );
        let db = Database::open(&path).unwrap();
        let presets = db.presets().unwrap();
        assert_eq!(presets[0].name, "TV");
        assert!(!presets[0].in_menu);
    }

    #[test]
    fn results_of_before_the_names_of_runs_have_none() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        write_version(&path, version_before(RUN_NAMES), "");
        let document = serde_json::to_string(&crate::results::tests::sample()).unwrap();
        Connection::open(&path)
            .unwrap()
            .execute(
                "INSERT INTO results (run, document) VALUES ('r1', ?1)",
                [document],
            )
            .unwrap();
        let db = Database::open(&path).unwrap();
        let saved = db.results().unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, None);
        db.set_run_name("r1", Some("Club race")).unwrap();
        assert_eq!(db.results().unwrap()[0].name.as_deref(), Some("Club race"));
    }

    #[test]
    fn drivers_of_before_the_birth_dates_have_none() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        assert_eq!(version_before(BIRTH_DATES), 12, "that of 0.2.0");
        write_version(
            &path,
            version_before(BIRTH_DATES),
            "INSERT INTO drivers (first_name, last_name, short_name)
             VALUES ('Jonas', 'Keller', 'JKE')",
        );
        let db = Database::open(&path).unwrap();
        let jonas = db.drivers().unwrap().remove(0);
        assert_eq!(jonas.name.full(), "Jonas Keller");
        assert_eq!(jonas.birth_date, None);
        let dated = DriverInput {
            birth_date: Some(Some("1987-05-03".to_owned())),
            ..DriverInput::named("Jonas Keller", "JKE")
        };
        db.update_driver(jonas.id, &dated).unwrap();
        let jonas = db.driver(jonas.id).unwrap().unwrap();
        assert_eq!(jonas.birth_date.unwrap().as_str(), "1987-05-03");
    }

    #[test]
    fn drivers_of_before_the_guests_are_regular() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        write_version(
            &path,
            version_before(GUESTS),
            "INSERT INTO drivers (first_name, last_name, short_name, birth_date)
             VALUES ('Jonas', 'Keller', 'JKE', '1987-05-03')",
        );
        let db = Database::open(&path).unwrap();
        let jonas = db.drivers().unwrap().remove(0);
        assert!(!jonas.guest);
        assert_eq!(jonas.birth_date.unwrap().as_str(), "1987-05-03");
    }

    #[test]
    fn a_new_database_gets_every_migration() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), LATEST_VERSION as i64);
        assert_eq!(LATEST_VERSION, 26);
    }

    #[test]
    fn a_new_database_has_the_rows_of_0_1_0() {
        let db = Database::open_in_memory().unwrap();
        let lifetime: String = db
            .conn()
            .query_row(
                "SELECT value FROM settings WHERE key = 'session_lifetime_s'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(lifetime, "43200");
        let desk: (Option<i64>, i64) = db
            .conn()
            .query_row(
                "SELECT open_until, hours FROM signup_desk WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(desk, (None, 4));
        let since: i64 = db
            .conn()
            .query_row(
                "SELECT since FROM auto_backup_state WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        assert!((now - since).abs() < 60, "{since}");
    }

    #[test]
    fn a_database_of_a_version_before_0_1_0_is_refused_as_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        for version in 1..OLDEST_VERSION {
            Connection::open(&path)
                .unwrap()
                .execute_batch(&format!(
                    "CREATE TABLE IF NOT EXISTS drivers (name TEXT);
                     PRAGMA user_version = {version};"
                ))
                .unwrap();
            let before = std::fs::read(&path).unwrap();
            let error = Database::open(&path).err().unwrap();
            assert!(
                matches!(error, DbError::TooOld { version: v } if v == version),
                "{error:?}"
            );
            assert!(error.to_string().contains("0.2.0"), "{error}");
            assert_eq!(std::fs::read(&path).unwrap(), before);
            assert_eq!(pending_migrations(&path).unwrap(), None);
        }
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
        assert_eq!(db.schema_version().unwrap(), LATEST_VERSION as i64);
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
            conn.pragma_update(None, "user_version", LATEST_VERSION as i64 + 1)
                .unwrap();
        }
        assert!(matches!(Database::open(&path), Err(DbError::TooNew { .. })));
    }
}
