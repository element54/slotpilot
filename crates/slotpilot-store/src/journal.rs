//! The journal of the run under way, so that a race survives a crash of
//! the service: the server appends what happened (as opaque JSON entries
//! of its own format) and keeps the latest race clock beside them. On the
//! next start it reads them back to rebuild the run. Cleared when race
//! control leaves the run.

use rusqlite::{OptionalExtension, params};

use crate::db::{Database, DbError};

/// A change to the journal, as [`Database::write_journal`] writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JournalWrite<'a> {
    /// Adds an entry after those there are.
    Append(&'a str),
    /// Empties the journal and forgets the clock.
    Clear,
    /// Remembers how far the race clock got, in milliseconds.
    Clock(u64),
}

impl Database {
    /// Writes `changes` in order, in one transaction: all of them or, if
    /// one fails, none.
    pub fn write_journal(&self, changes: &[JournalWrite<'_>]) -> Result<(), DbError> {
        if changes.is_empty() {
            return Ok(());
        }
        let tx = self.conn().unchecked_transaction()?;
        for change in changes {
            match *change {
                JournalWrite::Append(entry) => self.append_journal(entry)?,
                JournalWrite::Clear => self.clear_journal()?,
                JournalWrite::Clock(at_ms) => self.set_journal_clock(at_ms)?,
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Appends `entry` to the journal.
    pub fn append_journal(&self, entry: &str) -> Result<(), DbError> {
        self.conn()
            .execute("INSERT INTO journal (entry) VALUES (?1)", [entry])?;
        Ok(())
    }

    /// The journal, oldest entry first.
    pub fn journal(&self) -> Result<Vec<String>, DbError> {
        let mut statement = self
            .conn()
            .prepare("SELECT entry FROM journal ORDER BY seq")?;
        let entries = statement
            .query_map([], |row| row.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        Ok(entries)
    }

    /// Remembers how far the race clock got, in milliseconds.
    pub fn set_journal_clock(&self, at_ms: u64) -> Result<(), DbError> {
        let at_ms = i64::try_from(at_ms).unwrap_or(i64::MAX);
        self.conn().execute(
            "INSERT INTO journal_clock (id, at_ms) VALUES (1, ?1)
             ON CONFLICT (id) DO UPDATE SET at_ms = excluded.at_ms",
            params![at_ms],
        )?;
        Ok(())
    }

    /// How far the race clock got, if it was remembered.
    pub fn journal_clock(&self) -> Result<Option<u64>, DbError> {
        let at: Option<i64> = self
            .conn()
            .query_row("SELECT at_ms FROM journal_clock WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(at.map(|at| u64::try_from(at).unwrap_or(0)))
    }

    /// Empties the journal and forgets the clock.
    pub fn clear_journal(&self) -> Result<(), DbError> {
        self.conn()
            .execute_batch("DELETE FROM journal; DELETE FROM journal_clock;")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_come_back_in_order_until_cleared() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.journal().unwrap().is_empty());
        assert_eq!(db.journal_clock().unwrap(), None);
        db.append_journal(r#"{"a":1}"#).unwrap();
        db.append_journal(r#"{"b":2}"#).unwrap();
        db.set_journal_clock(1_000).unwrap();
        db.set_journal_clock(2_500).unwrap();
        assert_eq!(db.journal().unwrap(), [r#"{"a":1}"#, r#"{"b":2}"#]);
        assert_eq!(db.journal_clock().unwrap(), Some(2_500));
        db.clear_journal().unwrap();
        assert!(db.journal().unwrap().is_empty());
        assert_eq!(db.journal_clock().unwrap(), None);
    }

    #[test]
    fn changes_are_written_together() {
        let db = Database::open_in_memory().unwrap();
        db.append_journal("old").unwrap();
        db.set_journal_clock(9_000).unwrap();
        db.write_journal(&[
            JournalWrite::Clear,
            JournalWrite::Append("a"),
            JournalWrite::Append("b"),
            JournalWrite::Clock(1_500),
        ])
        .unwrap();
        assert_eq!(db.journal().unwrap(), ["a", "b"]);
        assert_eq!(db.journal_clock().unwrap(), Some(1_500));
        db.write_journal(&[]).unwrap();
        assert_eq!(db.journal().unwrap(), ["a", "b"]);
    }

    #[test]
    fn changes_that_fail_part_way_write_nothing() {
        let db = Database::open_in_memory().unwrap();
        db.append_journal("old").unwrap();
        db.conn()
            .execute_batch(
                "CREATE TEMP TRIGGER refuse BEFORE INSERT ON journal
                 WHEN NEW.entry = 'bad' BEGIN SELECT RAISE(ABORT, 'refused'); END;",
            )
            .unwrap();
        let outcome = db.write_journal(&[
            JournalWrite::Clear,
            JournalWrite::Append("a"),
            JournalWrite::Append("bad"),
        ]);
        assert!(outcome.is_err());
        assert_eq!(db.journal().unwrap(), ["old"]);
        // The database takes further changes.
        db.write_journal(&[JournalWrite::Append("c")]).unwrap();
        assert_eq!(db.journal().unwrap(), ["old", "c"]);
    }

    #[test]
    fn the_journal_survives_reopening_the_database() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("slotpilot.db");
        {
            let db = Database::open(&path).unwrap();
            db.append_journal("x").unwrap();
            db.set_journal_clock(7).unwrap();
        }
        let db = Database::open(&path).unwrap();
        assert_eq!(db.journal().unwrap(), ["x"]);
        assert_eq!(db.journal_clock().unwrap(), Some(7));
    }
}
