//! The names of runs: race control may name a run (all results of it share
//! `run`, e.g. the heats of a race in heats and its overall result) when it
//! starts it or later, e.g. "Club race December". The name is kept in a
//! table of its own (`run_names`), not in the result document, so that it
//! can change without touching the results; it goes with the run's last
//! result. Without one the UI titles a result as before.

use rusqlite::{OptionalExtension, params};

use crate::db::{Database, DbError};
use crate::profile_dir::name_slug;
use crate::record::Invalid;
use crate::results::results_touched;

/// The longest name of a run accepted, in characters (as long as a
/// preset's).
pub const MAX_RUN_NAME_CHARS: usize = 60;

/// `name` as it is kept: trimmed, `None` if empty or not given, or the
/// rule it breaks.
pub fn checked_run_name(name: Option<&str>) -> Result<Option<String>, Invalid> {
    let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) else {
        return Ok(None);
    };
    if name.chars().count() > MAX_RUN_NAME_CHARS {
        return Err(Invalid::NameTooLong);
    }
    Ok(Some(name.to_owned()))
}

/// The part of a file name that a run's name becomes: lowercase letters,
/// digits and hyphens; empty if the name has none of them.
pub fn run_name_slug(name: &str) -> String {
    name_slug(name)
}

impl Database {
    /// The name of `run`, if it has one.
    pub fn run_name(&self, run: &str) -> Result<Option<String>, DbError> {
        Ok(self
            .conn()
            .query_row("SELECT name FROM run_names WHERE run = ?1", [run], |row| {
                row.get(0)
            })
            .optional()?)
    }

    /// Names `run` `name` (checked with [`checked_run_name`]); no name
    /// takes it away. Answers the name kept.
    pub fn set_run_name(
        &self,
        run: &str,
        name: Option<&str>,
    ) -> Result<Option<String>, crate::RecordError> {
        let name = checked_run_name(name).map_err(crate::RecordError::Invalid)?;
        match &name {
            Some(name) => self.conn().execute(
                "INSERT INTO run_names (run, name) VALUES (?1, ?2)
                 ON CONFLICT (run) DO UPDATE SET name = excluded.name",
                params![run, name],
            ),
            None => self
                .conn()
                .execute("DELETE FROM run_names WHERE run = ?1", [run]),
        }
        .map_err(|error| crate::RecordError::Db(error.into()))?;
        results_touched();
        Ok(name)
    }

    /// Whether any result of `run` is saved.
    pub fn run_has_results(&self, run: &str) -> Result<bool, DbError> {
        Ok(self
            .conn()
            .query_row(
                "SELECT 1 FROM results WHERE run = ?1 LIMIT 1",
                [run],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// Takes the name of `run` away once none of its results is left.
    pub(crate) fn forget_unused_run_name(&self, run: &str) -> Result<(), DbError> {
        self.conn().execute(
            "DELETE FROM run_names WHERE run = ?1
             AND NOT EXISTS (SELECT 1 FROM results WHERE results.run = ?1)",
            [run],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RecordError;
    use crate::results::tests::sample;

    #[test]
    fn a_name_is_trimmed_and_empty_is_none() {
        assert_eq!(
            checked_run_name(Some("  Club race  ")),
            Ok(Some("Club race".to_owned()))
        );
        assert_eq!(checked_run_name(Some("   ")), Ok(None));
        assert_eq!(checked_run_name(None), Ok(None));
        let long = "x".repeat(MAX_RUN_NAME_CHARS + 1);
        assert_eq!(checked_run_name(Some(&long)), Err(Invalid::NameTooLong));
        let longest = "ä".repeat(MAX_RUN_NAME_CHARS);
        assert_eq!(checked_run_name(Some(&longest)), Ok(Some(longest.clone())));
    }

    #[test]
    fn a_run_is_named_renamed_and_unnamed() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.run_name("r1").unwrap(), None);
        assert_eq!(
            db.set_run_name("r1", Some(" Club race ")).unwrap(),
            Some("Club race".to_owned())
        );
        assert_eq!(db.run_name("r1").unwrap().as_deref(), Some("Club race"));
        db.set_run_name("r1", Some("Final")).unwrap();
        assert_eq!(db.run_name("r1").unwrap().as_deref(), Some("Final"));
        assert_eq!(db.set_run_name("r1", Some("")).unwrap(), None);
        assert_eq!(db.run_name("r1").unwrap(), None);
        db.set_run_name("r1", Some("Again")).unwrap();
        db.set_run_name("r1", None).unwrap();
        assert_eq!(db.run_name("r1").unwrap(), None);
    }

    #[test]
    fn a_name_too_long_is_refused() {
        let db = Database::open_in_memory().unwrap();
        let long = "x".repeat(MAX_RUN_NAME_CHARS + 1);
        assert!(matches!(
            db.set_run_name("r1", Some(&long)),
            Err(RecordError::Invalid(Invalid::NameTooLong))
        ));
        assert_eq!(db.run_name("r1").unwrap(), None);
    }

    #[test]
    fn every_result_of_a_run_carries_its_name() {
        let db = Database::open_in_memory().unwrap();
        let first = db.save_result("r1", &sample()).unwrap();
        let second = db.save_result("r1", &sample()).unwrap();
        let other = db.save_result("r2", &sample()).unwrap();
        db.set_run_name("r1", Some("Club race")).unwrap();
        for id in [first, second] {
            let saved = db.result(id).unwrap().unwrap();
            assert_eq!(saved.name.as_deref(), Some("Club race"));
        }
        assert_eq!(db.result(other).unwrap().unwrap().name, None);
        let listed: Vec<_> = db
            .results()
            .unwrap()
            .into_iter()
            .map(|saved| saved.name)
            .collect();
        assert_eq!(
            listed,
            [None, Some("Club race".into()), Some("Club race".into())]
        );
        let run: Vec<_> = db
            .run_results("r1")
            .unwrap()
            .into_iter()
            .map(|saved| saved.name)
            .collect();
        assert_eq!(run, [Some("Club race".into()), Some("Club race".into())]);
    }

    #[test]
    fn the_name_goes_with_the_run() {
        let db = Database::open_in_memory().unwrap();
        db.save_result("r1", &sample()).unwrap();
        db.set_run_name("r1", Some("Club race")).unwrap();
        db.forget_run("r1", crate::lap_log::DriveState::Discarded, None)
            .unwrap()
            .laps
            .unwrap();
        assert_eq!(db.run_name("r1").unwrap(), None);
    }

    #[test]
    fn the_name_goes_with_the_last_result_of_the_run() {
        let db = Database::open_in_memory().unwrap();
        let first = db.save_result("r1", &sample()).unwrap();
        let second = db.save_result("r1", &sample()).unwrap();
        db.set_run_name("r1", Some("Club race")).unwrap();
        db.delete_result(first).unwrap();
        assert_eq!(db.run_name("r1").unwrap().as_deref(), Some("Club race"));
        db.delete_result(second).unwrap();
        assert_eq!(db.run_name("r1").unwrap(), None);
    }

    #[test]
    fn a_run_without_results_may_be_named() {
        // The run under way has none saved yet.
        let db = Database::open_in_memory().unwrap();
        assert!(!db.run_has_results("r1").unwrap());
        db.set_run_name("r1", Some("Club race")).unwrap();
        assert_eq!(db.run_name("r1").unwrap().as_deref(), Some("Club race"));
        db.save_result("r1", &sample()).unwrap();
        assert!(db.run_has_results("r1").unwrap());
    }

    #[test]
    fn renaming_changes_the_results_stamp() {
        let db = Database::open_in_memory().unwrap();
        let before = db.results_stamp();
        db.set_run_name("r1", Some("Club race")).unwrap();
        assert_ne!(db.results_stamp(), before);
    }

    #[test]
    fn a_slug_of_the_name_goes_into_file_names() {
        assert_eq!(run_name_slug("Clubrennen Dezember!"), "clubrennen-dezember");
        assert_eq!(run_name_slug("Großer Preis"), "grosser-preis");
        assert_eq!(run_name_slug("***"), "");
    }
}
