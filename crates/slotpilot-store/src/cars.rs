//! Cars: created once, then put on a lane for any race.

use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Database, DbError};
use crate::record::{Invalid, RecordError, optional_text, required_name};
use crate::scale::valid_scale;

/// Migration 4: fuel is set in the race profile, the same for every car,
/// so cars no longer have a tank or a consumption of their own.
pub(crate) const MIGRATION_DROP_FUEL: &str = "
    ALTER TABLE cars DROP COLUMN tank_capacity;
    ALTER TABLE cars DROP COLUMN consumption_per_lap;
";

/// Migration 7: a car's scale becomes a number, the denominator of 1:n, as
/// in race profiles. `1:32`, `1/32` and `32` become 32; any other text is
/// dropped.
pub(crate) const MIGRATION_SCALE_NUMBER: &str = "
    ALTER TABLE cars ADD COLUMN scale_number INTEGER;
    UPDATE cars SET scale_number = CASE
        WHEN trim(scale) GLOB '[0-9]*' AND NOT trim(scale) GLOB '*[^0-9]*'
            THEN CAST(trim(scale) AS INTEGER)
        WHEN trim(substr(scale, 1, instr(replace(scale, '/', ':'), ':') - 1)) = '1'
            AND trim(substr(scale, instr(replace(scale, '/', ':'), ':') + 1)) GLOB '[0-9]*'
            AND NOT trim(substr(scale, instr(replace(scale, '/', ':'), ':') + 1)) GLOB '*[^0-9]*'
            THEN CAST(trim(substr(scale, instr(replace(scale, '/', ':'), ':') + 1)) AS INTEGER)
    END
    WHERE scale IS NOT NULL;
    UPDATE cars SET scale_number = NULL WHERE scale_number NOT BETWEEN 1 AND 1000;
    ALTER TABLE cars DROP COLUMN scale;
    ALTER TABLE cars RENAME COLUMN scale_number TO scale;
";

/// A car's id, assigned by the database. Ids of deleted cars are not
/// reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CarId(pub i64);

/// A saved car.
#[derive(Debug, Clone, PartialEq)]
pub struct Car {
    pub id: CarId,
    pub name: String,
    pub details: CarDetails,
}

/// Everything about a car but its id and name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CarDetails {
    pub maker: Option<String>,
    pub model: Option<String>,
    /// The scale as the denominator of 1:n, e.g. 32, see
    /// [`crate::SCALES`].
    pub scale: Option<u32>,
    /// Free text, e.g. "GT3".
    pub class: Option<String>,
}

/// What the user enters to create or change a car. Texts are trimmed;
/// empty optional texts are saved as not given.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CarInput {
    pub name: String,
    pub details: CarDetails,
}

impl CarInput {
    /// The input as it is saved, or the first rule it breaks.
    pub(crate) fn checked(&self) -> Result<CarInput, Invalid> {
        let details = &self.details;
        if details.scale.is_some_and(|scale| !valid_scale(scale)) {
            return Err(Invalid::Scale);
        }
        Ok(CarInput {
            name: required_name(&self.name)?,
            details: CarDetails {
                maker: optional_text(details.maker.as_deref()),
                model: optional_text(details.model.as_deref()),
                scale: details.scale,
                class: optional_text(details.class.as_deref()),
            },
        })
    }

    fn with_id(self, id: CarId) -> Car {
        Car {
            id,
            name: self.name,
            details: self.details,
        }
    }
}

const COLUMNS: &str = "id, name, maker, model, scale, class";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Car> {
    Ok(Car {
        id: CarId(row.get(0)?),
        name: row.get(1)?,
        details: CarDetails {
            maker: row.get(2)?,
            model: row.get(3)?,
            scale: row.get(4)?,
            class: row.get(5)?,
        },
    })
}

impl Database {
    pub fn create_car(&self, input: &CarInput) -> Result<Car, RecordError> {
        let input = input.checked()?;
        let d = &input.details;
        self.conn().execute(
            "INSERT INTO cars
                (name, maker, model, scale, class)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![input.name, d.maker, d.model, d.scale, d.class],
        )?;
        Ok(input.with_id(CarId(self.conn().last_insert_rowid())))
    }

    pub fn car(&self, id: CarId) -> Result<Option<Car>, DbError> {
        Ok(self
            .conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM cars WHERE id = ?1"),
                [id.0],
                from_row,
            )
            .optional()?)
    }

    /// All cars, sorted by name, ignoring case.
    pub fn cars(&self) -> Result<Vec<Car>, DbError> {
        let mut statement = self
            .conn()
            .prepare(&format!("SELECT {COLUMNS} FROM cars"))?;
        let mut cars = statement
            .query_map([], from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        cars.sort_by_cached_key(|car| (car.name.to_lowercase(), car.id));
        Ok(cars)
    }

    pub fn update_car(&self, id: CarId, input: &CarInput) -> Result<Car, RecordError> {
        let input = input.checked()?;
        let d = &input.details;
        let changed = self.conn().execute(
            "UPDATE cars SET name = ?2, maker = ?3, model = ?4, scale = ?5, class = ?6
             WHERE id = ?1",
            params![id.0, input.name, d.maker, d.model, d.scale, d.class],
        )?;
        if changed == 0 {
            return Err(RecordError::NotFound);
        }
        Ok(input.with_id(id))
    }

    /// Deletes the car and takes it off any lane.
    pub fn delete_car(&self, id: CarId) -> Result<(), RecordError> {
        if self
            .conn()
            .execute("DELETE FROM cars WHERE id = ?1", [id.0])?
            == 0
        {
            return Err(RecordError::NotFound);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> CarInput {
        CarInput {
            name: name.to_owned(),
            details: CarDetails::default(),
        }
    }

    fn full() -> CarInput {
        CarInput {
            name: "Red GT".to_owned(),
            details: CarDetails {
                maker: Some("Maker".to_owned()),
                model: Some("GT 3 RS".to_owned()),
                scale: Some(32),
                class: Some("GT3".to_owned()),
            },
        }
    }

    fn invalid(result: Result<Car, RecordError>) -> Invalid {
        match result {
            Err(RecordError::Invalid(invalid)) => invalid,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn a_created_car_can_be_read_back() {
        let db = Database::open_in_memory().unwrap();
        let car = db.create_car(&full()).unwrap();
        assert_eq!(car.name, "Red GT");
        assert_eq!(car.details, full().details);
        assert_eq!(db.car(car.id).unwrap(), Some(car));
    }

    #[test]
    fn only_the_name_is_required() {
        let db = Database::open_in_memory().unwrap();
        let car = db.create_car(&named("Blue")).unwrap();
        assert_eq!(car.details, CarDetails::default());
        assert_eq!(db.car(car.id).unwrap(), Some(car));
        assert_eq!(invalid(db.create_car(&named(" "))), Invalid::EmptyName);
    }

    #[test]
    fn texts_are_trimmed_and_empty_ones_dropped() {
        let db = Database::open_in_memory().unwrap();
        let car = db
            .create_car(&CarInput {
                name: " Red GT ".to_owned(),
                details: CarDetails {
                    maker: Some("  ".to_owned()),
                    model: Some(" RS ".to_owned()),
                    scale: None,
                    class: Some(" GT3".to_owned()),
                },
            })
            .unwrap();
        assert_eq!(car.name, "Red GT");
        assert_eq!(car.details.maker, None);
        assert_eq!(car.details.model.as_deref(), Some("RS"));
        assert_eq!(car.details.scale, None);
        assert_eq!(car.details.class.as_deref(), Some("GT3"));
    }

    #[test]
    fn the_scale_must_be_one_the_service_accepts() {
        let db = Database::open_in_memory().unwrap();
        for scale in [0, 1001] {
            let mut input = full();
            input.details.scale = Some(scale);
            assert_eq!(invalid(db.create_car(&input)), Invalid::Scale);
        }
    }

    #[test]
    fn scales_saved_as_text_become_numbers() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(crate::db::FILE_NAME);
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            for migration in [
                crate::users::MIGRATION,
                crate::drivers::MIGRATION,
                crate::presets::MIGRATION,
                MIGRATION_DROP_FUEL,
                crate::results::MIGRATION,
                crate::journal::MIGRATION,
            ] {
                conn.execute_batch(migration).unwrap();
            }
            conn.pragma_update(None, "user_version", 6).unwrap();
            for (name, scale) in [
                ("a", Some("1:32")),
                ("b", Some(" 1 / 24 ")),
                ("c", Some("43")),
                ("d", Some("GT3")),
                ("e", Some("2:32")),
                ("f", Some("1:0")),
                ("g", Some("1:32 Slot")),
                ("h", None),
            ] {
                conn.execute(
                    "INSERT INTO cars (name, scale) VALUES (?1, ?2)",
                    params![name, scale],
                )
                .unwrap();
            }
        }
        let db = Database::open(&path).unwrap();
        let scales: Vec<_> = db
            .cars()
            .unwrap()
            .into_iter()
            .map(|car| (car.name, car.details.scale))
            .collect();
        let expected = [
            ("a", Some(32)),
            ("b", Some(24)),
            ("c", Some(43)),
            ("d", None),
            ("e", None),
            ("f", None),
            ("g", None),
            ("h", None),
        ]
        .map(|(name, scale)| (name.to_owned(), scale));
        assert_eq!(scales, expected);
    }

    #[test]
    fn cars_are_listed_by_name_ignoring_case() {
        let db = Database::open_in_memory().unwrap();
        for name in ["yellow", "Blue", "green"] {
            db.create_car(&named(name)).unwrap();
        }
        let names: Vec<_> = db.cars().unwrap().into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["Blue", "green", "yellow"]);
    }

    #[test]
    fn an_update_replaces_every_field() {
        let db = Database::open_in_memory().unwrap();
        let car = db.create_car(&full()).unwrap();
        let updated = db.update_car(car.id, &named("Renamed")).unwrap();
        assert_eq!(
            updated,
            Car {
                id: car.id,
                name: "Renamed".to_owned(),
                details: CarDetails::default(),
            }
        );
        assert_eq!(db.car(car.id).unwrap(), Some(updated));
    }

    #[test]
    fn an_update_is_validated() {
        let db = Database::open_in_memory().unwrap();
        let car = db.create_car(&full()).unwrap();
        let mut input = full();
        input.name = " ".to_owned();
        assert_eq!(invalid(db.update_car(car.id, &input)), Invalid::EmptyName);
        assert_eq!(db.car(car.id).unwrap(), Some(car));
    }

    #[test]
    fn missing_cars() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.car(CarId(9)).unwrap(), None);
        let update = db.update_car(CarId(9), &named("Blue"));
        assert!(matches!(update, Err(RecordError::NotFound)), "{update:?}");
        let delete = db.delete_car(CarId(9));
        assert!(matches!(delete, Err(RecordError::NotFound)), "{delete:?}");
    }

    #[test]
    fn a_deleted_car_is_gone_and_its_id_not_reused() {
        let db = Database::open_in_memory().unwrap();
        let car = db.create_car(&named("Blue")).unwrap();
        db.delete_car(car.id).unwrap();
        assert_eq!(db.car(car.id).unwrap(), None);
        let next = db.create_car(&named("Green")).unwrap();
        assert_ne!(next.id, car.id);
    }
}
