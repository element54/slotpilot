//! A copy of the database to try an import out on, so that the database
//! itself stays free meanwhile, e.g. for a race that starts.

use std::path::Path;
use std::time::Duration;

use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags};
use tempfile::TempDir;

use super::DataImportError;
use crate::backup::BACKUP_PREFIX;
use crate::db::{BUSY_TIMEOUT, Database, FILE_NAME};

/// How many pages are copied at once. Whoever writes to the database
/// meanwhile waits for one such step at most.
const PAGES_PER_STEP: i32 = 256;

/// How long to wait when someone writes just now.
const WAIT: Duration = Duration::from_millis(2);

/// A copy of the database, removed when dropped.
pub struct TrialCopy {
    // Closed before its folder goes.
    db: Database,
    _folder: TempDir,
}

impl TrialCopy {
    /// Copies the database file `database` as it stands into a hidden
    /// folder in `data_dir`, step by step over a connection of its own. A
    /// change made meanwhile begins the copy again. Asks `go_on` before
    /// each step and gives `None` once it says no.
    pub fn take(
        database: &Path,
        data_dir: &Path,
        go_on: &dyn Fn() -> bool,
    ) -> Result<Option<Self>, DataImportError> {
        let folder = tempfile::Builder::new()
            .prefix(BACKUP_PREFIX)
            .tempdir_in(data_dir)
            .map_err(DataImportError::Io)?;
        let from = Connection::open_with_flags(
            database,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        from.busy_timeout(BUSY_TIMEOUT)?;
        let mut to = Connection::open(folder.path().join(FILE_NAME))?;
        // It need not survive anything.
        to.pragma_update(None, "synchronous", "OFF")?;
        to.pragma_update(None, "journal_mode", "MEMORY")?;
        {
            let copying = Backup::new(&from, &mut to)?;
            loop {
                if !go_on() {
                    return Ok(None);
                }
                match copying.step(PAGES_PER_STEP)? {
                    StepResult::Done => break,
                    StepResult::More => {}
                    _ => std::thread::sleep(WAIT),
                }
            }
        }
        Ok(Some(Self {
            db: Database::init(to)?,
            _folder: folder,
        }))
    }

    pub fn db(&self) -> &Database {
        &self.db
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::Instant;

    use super::*;
    use crate::drivers::DriverInput;

    fn names(db: &Database) -> Vec<String> {
        let drivers = db.drivers().unwrap().into_iter();
        drivers.map(|driver| driver.name.first).collect()
    }

    /// A database on disk of many more pages than one step copies.
    fn large(folder: &Path) -> Database {
        let db = Database::open(&folder.join(FILE_NAME)).unwrap();
        db.conn()
            .execute_batch(
                "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
                 INSERT INTO command_log (at, command) SELECT i, hex(randomblob(2000)) FROM n;",
            )
            .unwrap();
        db.create_driver(&DriverInput::named("Anna", "ANN"))
            .unwrap();
        db
    }

    fn entries(folder: &Path) -> usize {
        std::fs::read_dir(folder).unwrap().count()
    }

    #[test]
    fn the_database_is_written_while_it_is_copied_and_the_copy_has_it() {
        let folder = tempfile::tempdir().unwrap();
        let db = large(folder.path());
        let steps = Cell::new(0);
        let longest = Cell::new(Duration::ZERO);
        let copy = TrialCopy::take(&folder.path().join(FILE_NAME), folder.path(), &|| {
            steps.set(steps.get() + 1);
            if steps.get() == 3 {
                let asked = Instant::now();
                db.create_driver(&DriverInput::named("Bert", "BER"))
                    .unwrap();
                longest.set(asked.elapsed());
            }
            true
        });
        let copy = copy.unwrap().unwrap();
        assert!(steps.get() > 3, "{} steps", steps.get());
        assert!(longest.get() < BUSY_TIMEOUT, "it waited for the copy");
        assert_eq!(names(copy.db()), ["Anna", "Bert"]);
        // What is tried out stays in the copy, and that goes away.
        copy.db()
            .create_driver(&DriverInput::named("Carl", "CAR"))
            .unwrap();
        assert_eq!(names(&db), ["Anna", "Bert"]);
        drop(copy);
        assert_eq!(entries(folder.path()), 1);
    }

    #[test]
    fn a_copy_not_wanted_any_more_stops_and_leaves_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let _db = large(folder.path());
        let steps = Cell::new(0);
        let copy = TrialCopy::take(&folder.path().join(FILE_NAME), folder.path(), &|| {
            steps.set(steps.get() + 1);
            steps.get() < 3
        });
        assert!(copy.unwrap().is_none());
        assert_eq!(steps.get(), 3);
        assert_eq!(entries(folder.path()), 1);
    }
}
