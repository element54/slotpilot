//! Drivers: created once, then put on a lane for any race.

use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Database, DbError};
use crate::photos::Photos;
use crate::record::{Invalid, RecordError, optional_text, required_name};

/// Migration 2: drivers, cars and which of them are on which lane.
/// AUTOINCREMENT keeps ids of deleted rows from coming back, so a stale
/// photo file or a cached id never points at someone else.
pub(crate) const MIGRATION: &str = "
    CREATE TABLE drivers (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        short_name TEXT NOT NULL,
        spoken_name TEXT
    ) STRICT;
    CREATE TABLE cars (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        maker TEXT,
        model TEXT,
        scale TEXT,
        class TEXT,
        tank_capacity REAL,
        consumption_per_lap REAL
    ) STRICT;
    CREATE TABLE lane_assignments (
        lane INTEGER PRIMARY KEY CHECK (lane >= 0 AND lane < 8),
        driver_id INTEGER REFERENCES drivers (id) ON DELETE SET NULL,
        car_id INTEGER REFERENCES cars (id) ON DELETE SET NULL
    ) STRICT;
";

/// A driver's id, assigned by the database. Ids of deleted drivers are not
/// reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DriverId(pub i64);

/// A saved driver. The photo is a file kept by [`Photos`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Driver {
    pub id: DriverId,
    pub name: String,
    /// 3 characters, uppercase, for narrow displays like a timing tower.
    pub short_name: String,
    /// How speech output pronounces the name, if not like `name`.
    pub spoken_name: Option<String>,
}

/// What the user enters to create or change a driver. Texts are trimmed
/// and the short name is uppercased when saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DriverInput {
    pub name: String,
    pub short_name: String,
    pub spoken_name: Option<String>,
}

/// A short name to offer for `name`: the first 3 letters or digits of the
/// last word, uppercased, as in "Max Verstappen" → "VER". If the last word
/// is too short, the letters of the whole name are used. `None` if the
/// name has fewer than 3 letters and digits.
pub fn suggest_short_name(name: &str) -> Option<String> {
    let letters = |text: &str| -> String {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_uppercase)
            .collect()
    };
    let last_word = letters(name.split_whitespace().last().unwrap_or(""));
    let source = if last_word.chars().count() >= 3 {
        last_word
    } else {
        letters(name)
    };
    let short: String = source.chars().take(3).collect();
    (short.chars().count() == 3).then_some(short)
}

/// The short name trimmed and uppercased, if it is valid.
fn short_name(text: &str) -> Result<String, Invalid> {
    let short = text.trim().to_uppercase();
    let valid =
        short.chars().count() == 3 && !short.chars().any(|c| c.is_whitespace() || c.is_control());
    if valid {
        Ok(short)
    } else {
        Err(Invalid::ShortName)
    }
}

impl DriverInput {
    /// The input as it is saved, or the first rule it breaks.
    pub(crate) fn checked(&self) -> Result<DriverInput, Invalid> {
        Ok(DriverInput {
            name: required_name(&self.name)?,
            short_name: short_name(&self.short_name)?,
            spoken_name: optional_text(self.spoken_name.as_deref()),
        })
    }

    fn with_id(self, id: DriverId) -> Driver {
        Driver {
            id,
            name: self.name,
            short_name: self.short_name,
            spoken_name: self.spoken_name,
        }
    }
}

const COLUMNS: &str = "id, name, short_name, spoken_name";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Driver> {
    Ok(Driver {
        id: DriverId(row.get(0)?),
        name: row.get(1)?,
        short_name: row.get(2)?,
        spoken_name: row.get(3)?,
    })
}

impl Database {
    pub fn create_driver(&self, input: &DriverInput) -> Result<Driver, RecordError> {
        let input = input.checked()?;
        self.conn().execute(
            "INSERT INTO drivers (name, short_name, spoken_name) VALUES (?1, ?2, ?3)",
            params![input.name, input.short_name, input.spoken_name],
        )?;
        Ok(input.with_id(DriverId(self.conn().last_insert_rowid())))
    }

    pub fn driver(&self, id: DriverId) -> Result<Option<Driver>, DbError> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM drivers WHERE id = ?1"),
                [id.0],
                from_row,
            )
            .optional()?)
    }

    /// All drivers, sorted by name, ignoring case.
    pub fn drivers(&self) -> Result<Vec<Driver>, DbError> {
        let mut statement = self
            .conn()
            .prepare(&format!("SELECT {COLUMNS} FROM drivers"))?;
        let mut drivers = statement
            .query_map([], from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        drivers.sort_by_cached_key(|driver| (driver.name.to_lowercase(), driver.id));
        Ok(drivers)
    }

    pub fn update_driver(&self, id: DriverId, input: &DriverInput) -> Result<Driver, RecordError> {
        let input = input.checked()?;
        let changed = self.conn().execute(
            "UPDATE drivers SET name = ?2, short_name = ?3, spoken_name = ?4 WHERE id = ?1",
            params![id.0, input.name, input.short_name, input.spoken_name],
        )?;
        if changed == 0 {
            return Err(RecordError::NotFound);
        }
        Ok(input.with_id(id))
    }

    /// Deletes the driver and their photo, and takes them off any lane.
    /// If the photo cannot be deleted, the driver is kept.
    pub fn delete_driver(&self, id: DriverId, photos: &Photos) -> Result<(), RecordError> {
        let tx = self.conn().unchecked_transaction()?;
        if tx.execute("DELETE FROM drivers WHERE id = ?1", [id.0])? == 0 {
            return Err(RecordError::NotFound);
        }
        photos.remove(id).map_err(RecordError::Io)?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(name: &str, short_name: &str) -> DriverInput {
        DriverInput {
            name: name.to_owned(),
            short_name: short_name.to_owned(),
            spoken_name: None,
        }
    }

    fn invalid(result: Result<Driver, RecordError>) -> Invalid {
        match result {
            Err(RecordError::Invalid(invalid)) => invalid,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn a_created_driver_can_be_read_back() {
        let db = Database::open_in_memory().unwrap();
        let created = db
            .create_driver(&DriverInput {
                name: "Anna Schmidt".to_owned(),
                short_name: "SMI".to_owned(),
                spoken_name: Some("Anna Schmitt".to_owned()),
            })
            .unwrap();
        assert_eq!(created.name, "Anna Schmidt");
        assert_eq!(created.short_name, "SMI");
        assert_eq!(created.spoken_name.as_deref(), Some("Anna Schmitt"));
        assert_eq!(db.driver(created.id).unwrap(), Some(created));
    }

    #[test]
    fn texts_are_trimmed_and_the_short_name_uppercased() {
        let db = Database::open_in_memory().unwrap();
        let driver = db
            .create_driver(&DriverInput {
                name: "  Jörg Öztürk ".to_owned(),
                short_name: " öz1 ".to_owned(),
                spoken_name: Some("   ".to_owned()),
            })
            .unwrap();
        assert_eq!(driver.name, "Jörg Öztürk");
        assert_eq!(driver.short_name, "ÖZ1");
        assert_eq!(driver.spoken_name, None);
    }

    #[test]
    fn a_driver_needs_a_name() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(
            invalid(db.create_driver(&input("  ", "ABC"))),
            Invalid::EmptyName
        );
    }

    #[test]
    fn a_short_name_has_exactly_3_characters_without_spaces() {
        let db = Database::open_in_memory().unwrap();
        for short_name in ["", "AB", "ABCD", "A B", "AB\t"] {
            assert_eq!(
                invalid(db.create_driver(&input("Anna", short_name))),
                Invalid::ShortName,
                "{short_name:?}"
            );
        }
        // "ß" uppercases to "SS", which would make 4 characters.
        assert_eq!(
            invalid(db.create_driver(&input("Anna", "aßb"))),
            Invalid::ShortName
        );
    }

    #[test]
    fn missing_drivers_are_none() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.driver(DriverId(42)).unwrap(), None);
    }

    #[test]
    fn drivers_are_listed_by_name_ignoring_case() {
        let db = Database::open_in_memory().unwrap();
        for (name, short) in [("zoe", "ZOE"), ("Bea", "BEA"), ("anton", "ANT")] {
            db.create_driver(&input(name, short)).unwrap();
        }
        let names: Vec<_> = db.drivers().unwrap().into_iter().map(|d| d.name).collect();
        assert_eq!(names, ["anton", "Bea", "zoe"]);
    }

    #[test]
    fn an_update_replaces_every_field() {
        let db = Database::open_in_memory().unwrap();
        let mut first = input("Anna", "ANN");
        first.spoken_name = Some("Anna".to_owned());
        let driver = db.create_driver(&first).unwrap();
        let updated = db
            .update_driver(driver.id, &input("Anna Berg", "ber"))
            .unwrap();
        assert_eq!(
            updated,
            Driver {
                id: driver.id,
                name: "Anna Berg".to_owned(),
                short_name: "BER".to_owned(),
                spoken_name: None,
            }
        );
        assert_eq!(db.driver(driver.id).unwrap(), Some(updated));
    }

    #[test]
    fn an_update_is_validated() {
        let db = Database::open_in_memory().unwrap();
        let driver = db.create_driver(&input("Anna", "ANN")).unwrap();
        assert_eq!(
            invalid(db.update_driver(driver.id, &input("", "ANN"))),
            Invalid::EmptyName
        );
        assert_eq!(db.driver(driver.id).unwrap(), Some(driver));
    }

    #[test]
    fn updating_a_missing_driver_is_not_found() {
        let db = Database::open_in_memory().unwrap();
        let result = db.update_driver(DriverId(7), &input("Anna", "ANN"));
        assert!(matches!(result, Err(RecordError::NotFound)), "{result:?}");
    }

    #[test]
    fn deleting_a_driver_removes_them_and_their_photo() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path());
        let db = Database::open_in_memory().unwrap();
        let driver = db.create_driver(&input("Anna", "ANN")).unwrap();
        let other = db.create_driver(&input("Bea", "BEA")).unwrap();
        photos
            .save(driver.id, &crate::photos::tests::png())
            .unwrap();
        photos.save(other.id, &crate::photos::tests::png()).unwrap();

        db.delete_driver(driver.id, &photos).unwrap();

        assert_eq!(db.driver(driver.id).unwrap(), None);
        assert!(photos.find(driver.id).unwrap().is_none());
        assert!(photos.find(other.id).unwrap().is_some());
    }

    #[test]
    fn deleting_a_missing_driver_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let result = db.delete_driver(DriverId(7), &Photos::new(dir.path()));
        assert!(matches!(result, Err(RecordError::NotFound)), "{result:?}");
    }

    #[test]
    fn ids_of_deleted_drivers_are_not_reused() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let first = db.create_driver(&input("Anna", "ANN")).unwrap();
        db.delete_driver(first.id, &Photos::new(dir.path()))
            .unwrap();
        let second = db.create_driver(&input("Bea", "BEA")).unwrap();
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn suggested_short_names() {
        assert_eq!(suggest_short_name("Max Verstappen").as_deref(), Some("VER"));
        assert_eq!(suggest_short_name("  lewis  ").as_deref(), Some("LEW"));
        assert_eq!(suggest_short_name("Jörg Öztürk").as_deref(), Some("ÖZT"));
        assert_eq!(suggest_short_name("Anna-Lena Li").as_deref(), Some("ANN"));
        assert_eq!(suggest_short_name("O'Neil").as_deref(), Some("ONE"));
        assert_eq!(suggest_short_name("Car 7").as_deref(), Some("CAR"));
        assert_eq!(suggest_short_name("Strauß").as_deref(), Some("STR"));
        assert_eq!(suggest_short_name("Weiß").as_deref(), Some("WEI"));
        assert_eq!(suggest_short_name("Al").as_deref(), None);
        assert_eq!(suggest_short_name("").as_deref(), None);
    }

    #[test]
    fn a_suggested_short_name_is_accepted() {
        let db = Database::open_in_memory().unwrap();
        let name = "Lukas Groß";
        let short_name = suggest_short_name(name).unwrap();
        let driver = db.create_driver(&input(name, &short_name)).unwrap();
        assert_eq!(driver.short_name, "GRO");
    }
}
