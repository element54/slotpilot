//! Cars: created once, then put on a lane for any race.

use rusqlite::{OptionalExtension, Row, params};

use crate::db::{Database, DbError};
use crate::record::{Invalid, RecordError, optional_text, required_name};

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

/// Everything about a car but its id and name. Fuel amounts are in
/// abstract fuel units; the fuel feature defines what one unit is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CarDetails {
    pub maker: Option<String>,
    pub model: Option<String>,
    /// Free text, e.g. "1:32".
    pub scale: Option<String>,
    /// Free text, e.g. "GT3".
    pub class: Option<String>,
    /// Fuel units in a full tank; above 0.
    pub tank_capacity: Option<f64>,
    /// Fuel units used per lap; above 0.
    pub consumption_per_lap: Option<f64>,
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
    fn checked(&self) -> Result<CarInput, Invalid> {
        let details = &self.details;
        Ok(CarInput {
            name: required_name(&self.name)?,
            details: CarDetails {
                maker: optional_text(details.maker.as_deref()),
                model: optional_text(details.model.as_deref()),
                scale: optional_text(details.scale.as_deref()),
                class: optional_text(details.class.as_deref()),
                tank_capacity: positive(details.tank_capacity, Invalid::TankCapacity)?,
                consumption_per_lap: positive(
                    details.consumption_per_lap,
                    Invalid::ConsumptionPerLap,
                )?,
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

/// `value` if it is not given or a finite number above 0.
fn positive(value: Option<f64>, invalid: Invalid) -> Result<Option<f64>, Invalid> {
    match value {
        Some(number) if !(number.is_finite() && number > 0.0) => Err(invalid),
        _ => Ok(value),
    }
}

const COLUMNS: &str = "id, name, maker, model, scale, class, tank_capacity, consumption_per_lap";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Car> {
    Ok(Car {
        id: CarId(row.get(0)?),
        name: row.get(1)?,
        details: CarDetails {
            maker: row.get(2)?,
            model: row.get(3)?,
            scale: row.get(4)?,
            class: row.get(5)?,
            tank_capacity: row.get(6)?,
            consumption_per_lap: row.get(7)?,
        },
    })
}

impl Database {
    pub fn create_car(&self, input: &CarInput) -> Result<Car, RecordError> {
        let input = input.checked()?;
        let d = &input.details;
        self.conn().execute(
            "INSERT INTO cars
                (name, maker, model, scale, class, tank_capacity, consumption_per_lap)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                input.name,
                d.maker,
                d.model,
                d.scale,
                d.class,
                d.tank_capacity,
                d.consumption_per_lap
            ],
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
            "UPDATE cars SET name = ?2, maker = ?3, model = ?4, scale = ?5, class = ?6,
                tank_capacity = ?7, consumption_per_lap = ?8
             WHERE id = ?1",
            params![
                id.0,
                input.name,
                d.maker,
                d.model,
                d.scale,
                d.class,
                d.tank_capacity,
                d.consumption_per_lap
            ],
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
                scale: Some("1:32".to_owned()),
                class: Some("GT3".to_owned()),
                tank_capacity: Some(100.0),
                consumption_per_lap: Some(2.5),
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
                    scale: Some("".to_owned()),
                    class: Some(" GT3".to_owned()),
                    ..CarDetails::default()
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
    fn fuel_amounts_must_be_above_0() {
        let db = Database::open_in_memory().unwrap();
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let mut input = full();
            input.details.tank_capacity = Some(bad);
            assert_eq!(invalid(db.create_car(&input)), Invalid::TankCapacity);
            let mut input = full();
            input.details.consumption_per_lap = Some(bad);
            assert_eq!(invalid(db.create_car(&input)), Invalid::ConsumptionPerLap);
        }
        assert!(db.cars().unwrap().is_empty());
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
        input.details.consumption_per_lap = Some(0.0);
        assert_eq!(
            invalid(db.update_car(car.id, &input)),
            Invalid::ConsumptionPerLap
        );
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
