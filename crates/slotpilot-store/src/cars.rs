//! Cars: created once, then put on a lane for any race.

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::db::{Database, DbError};
use crate::photos::CarPhotos;
use crate::record::{Invalid, RecordError, optional_text, required_name};
use crate::scale::valid_scale;

/// A car's id, assigned by the database. Ids of deleted cars are not
/// reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct CarId(pub i64);

/// A saved car. Its image is a file kept by [`CarPhotos`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Car {
    pub id: CarId,
    pub name: String,
    pub maker: Option<String>,
    pub model: Option<String>,
    /// The denominator of 1:n.
    pub scale: Option<u32>,
    pub class: Option<String>,
}

/// A car to create, or a car's new fields; also a car in a
/// `slotpilot.cars` file. Texts are trimmed; empty optional texts are
/// saved as not given.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct CarInput {
    /// Not empty; trimmed.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The denominator of 1:n, 1 to 1000.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(minimum = 1, maximum = 1000))]
    pub scale: Option<u32>,
    /// Free text, e.g. "GT3".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
}

impl CarInput {
    /// The input as it is saved, or the first rule it breaks.
    pub(crate) fn checked(&self) -> Result<CarInput, Invalid> {
        if self.scale.is_some_and(|scale| !valid_scale(scale)) {
            return Err(Invalid::Scale);
        }
        Ok(CarInput {
            name: required_name(&self.name)?,
            maker: optional_text(self.maker.as_deref()),
            model: optional_text(self.model.as_deref()),
            scale: self.scale,
            class: optional_text(self.class.as_deref()),
        })
    }

    fn with_id(self, id: CarId) -> Car {
        Car {
            id,
            name: self.name,
            maker: self.maker,
            model: self.model,
            scale: self.scale,
            class: self.class,
        }
    }
}

impl From<Car> for CarInput {
    /// The car without its id, as entered.
    fn from(car: Car) -> Self {
        CarInput {
            name: car.name,
            maker: car.maker,
            model: car.model,
            scale: car.scale,
            class: car.class,
        }
    }
}

const COLUMNS: &str = "id, name, maker, model, scale, class";

fn from_row(row: &Row<'_>) -> rusqlite::Result<Car> {
    Ok(Car {
        id: CarId(row.get(0)?),
        name: row.get(1)?,
        maker: row.get(2)?,
        model: row.get(3)?,
        scale: row.get(4)?,
        class: row.get(5)?,
    })
}

impl Database {
    pub fn create_car(&self, input: &CarInput) -> Result<Car, RecordError> {
        self.create_car_as(None, input)
    }

    /// As [`create_driver_as`](Self::create_driver_as).
    pub(crate) fn create_car_as(
        &self,
        id: Option<CarId>,
        input: &CarInput,
    ) -> Result<Car, RecordError> {
        let input = input.checked()?;
        self.conn().execute(
            "INSERT INTO cars
                (name, maker, model, scale, class, id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                input.name,
                input.maker,
                input.model,
                input.scale,
                input.class,
                id.map(|id| id.0)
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
        let changed = self.conn().execute(
            "UPDATE cars SET name = ?2, maker = ?3, model = ?4, scale = ?5, class = ?6
             WHERE id = ?1",
            params![
                id.0,
                input.name,
                input.maker,
                input.model,
                input.scale,
                input.class
            ],
        )?;
        if changed == 0 {
            return Err(RecordError::NotFound);
        }
        Ok(input.with_id(id))
    }

    /// Deletes the car and its image, and takes it off any lane. If the
    /// image cannot be deleted, the car is kept.
    pub fn delete_car(&self, id: CarId, photos: &CarPhotos) -> Result<(), RecordError> {
        crate::lap_log::laps_touched();
        if self.car(id)?.is_none() {
            return Err(RecordError::NotFound);
        }
        photos.remove(id).map_err(RecordError::Io)?;
        self.conn()
            .execute("DELETE FROM cars WHERE id = ?1", [id.0])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photos::Photos;

    #[test]
    fn deleting_a_car_removes_it_and_its_image() {
        let dir = tempfile::tempdir().unwrap();
        let photos = Photos::new(dir.path()).cars();
        let db = Database::open_in_memory().unwrap();
        let car = db.create_car(&named("Blue")).unwrap();
        let other = db.create_car(&named("Green")).unwrap();
        let png = crate::photos::tests::png();
        photos.save(car.id, &png).unwrap();
        photos.save(other.id, &png).unwrap();
        db.delete_car(car.id, &photos).unwrap();
        assert!(photos.find(car.id).unwrap().is_none());
        assert!(photos.find(other.id).unwrap().is_some());
    }

    fn named(name: &str) -> CarInput {
        CarInput {
            name: name.to_owned(),
            ..CarInput::default()
        }
    }

    fn full() -> CarInput {
        CarInput {
            name: "Red GT".to_owned(),
            maker: Some("Maker".to_owned()),
            model: Some("GT 3 RS".to_owned()),
            scale: Some(32),
            class: Some("GT3".to_owned()),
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
        assert_eq!(CarInput::from(car.clone()), full());
        assert_eq!(db.car(car.id).unwrap(), Some(car));
    }

    #[test]
    fn only_the_name_is_required() {
        let db = Database::open_in_memory().unwrap();
        let car = db.create_car(&named("Blue")).unwrap();
        assert_eq!(CarInput::from(car.clone()), named("Blue"));
        assert_eq!(db.car(car.id).unwrap(), Some(car));
        assert_eq!(invalid(db.create_car(&named(" "))), Invalid::EmptyName);
    }

    #[test]
    fn texts_are_trimmed_and_empty_ones_dropped() {
        let db = Database::open_in_memory().unwrap();
        let car = db
            .create_car(&CarInput {
                name: " Red GT ".to_owned(),
                maker: Some("  ".to_owned()),
                model: Some(" RS ".to_owned()),
                scale: None,
                class: Some(" GT3".to_owned()),
            })
            .unwrap();
        assert_eq!(car.name, "Red GT");
        assert_eq!(car.maker, None);
        assert_eq!(car.model.as_deref(), Some("RS"));
        assert_eq!(car.scale, None);
        assert_eq!(car.class.as_deref(), Some("GT3"));
    }

    #[test]
    fn the_scale_must_be_one_the_service_accepts() {
        let db = Database::open_in_memory().unwrap();
        for scale in [0, 1001] {
            let mut input = full();
            input.scale = Some(scale);
            assert_eq!(invalid(db.create_car(&input)), Invalid::Scale);
        }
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
                maker: None,
                model: None,
                scale: None,
                class: None,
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
        let dir = tempfile::tempdir().unwrap();
        let delete = db.delete_car(CarId(9), &Photos::new(dir.path()).cars());
        assert!(matches!(delete, Err(RecordError::NotFound)), "{delete:?}");
    }

    #[test]
    fn a_deleted_car_is_gone_and_its_id_not_reused() {
        let db = Database::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let car = db.create_car(&named("Blue")).unwrap();
        db.delete_car(car.id, &Photos::new(dir.path()).cars())
            .unwrap();
        assert_eq!(db.car(car.id).unwrap(), None);
        let next = db.create_car(&named("Green")).unwrap();
        assert_ne!(next.id, car.id);
    }
}
