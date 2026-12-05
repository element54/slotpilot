//! Which driver and car are on which lane. Race control sets this before
//! a race; it stays for the next race.

use rusqlite::params;

use crate::cars::CarId;
use crate::db::{Database, DbError};
use crate::drivers::DriverId;
use crate::profile::MAX_LANES;
use crate::record::{Invalid, RecordError};

/// The driver and car on one lane; either may be missing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LaneAssignment {
    pub driver: Option<DriverId>,
    pub car: Option<CarId>,
}

impl Database {
    /// The assignment of every lane, indexed by lane number from 0, always
    /// [`MAX_LANES`] entries. Unassigned lanes are empty.
    pub fn lane_assignments(&self) -> Result<Vec<LaneAssignment>, DbError> {
        let mut lanes = vec![LaneAssignment::default(); MAX_LANES];
        let mut statement = self
            .conn()
            .prepare("SELECT lane, driver_id, car_id FROM lane_assignments")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                LaneAssignment {
                    driver: row.get::<_, Option<i64>>(1)?.map(DriverId),
                    car: row.get::<_, Option<i64>>(2)?.map(CarId),
                },
            ))
        })?;
        for row in rows {
            let (lane, assignment) = row?;
            // The table only holds lanes 0 to 7.
            if let Some(slot) = usize::try_from(lane)
                .ok()
                .and_then(|lane| lanes.get_mut(lane))
            {
                *slot = assignment;
            }
        }
        Ok(lanes)
    }

    /// Puts a driver and a car on `lane` (from 0), replacing what was
    /// there. Both must exist.
    pub fn set_lane_assignment(
        &self,
        lane: usize,
        assignment: LaneAssignment,
    ) -> Result<(), RecordError> {
        if lane >= MAX_LANES {
            return Err(Invalid::Lane(lane).into());
        }
        if let Some(id) = assignment.driver
            && self.driver(id)?.is_none()
        {
            return Err(Invalid::UnknownDriver(id).into());
        }
        if let Some(id) = assignment.car
            && self.car(id)?.is_none()
        {
            return Err(Invalid::UnknownCar(id).into());
        }
        self.conn().execute(
            "INSERT INTO lane_assignments (lane, driver_id, car_id) VALUES (?1, ?2, ?3)
             ON CONFLICT (lane) DO UPDATE SET driver_id = ?2, car_id = ?3",
            params![
                lane as i64,
                assignment.driver.map(|id| id.0),
                assignment.car.map(|id| id.0)
            ],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarInput;
    use crate::drivers::DriverInput;
    use crate::photos::Photos;

    fn driver(db: &Database, name: &str) -> DriverId {
        db.create_driver(&DriverInput {
            name: name.to_owned(),
            short_name: name[..3].to_owned(),
            spoken_name: None,
        })
        .unwrap()
        .id
    }

    fn car(db: &Database, name: &str) -> CarId {
        db.create_car(&CarInput {
            name: name.to_owned(),
            ..CarInput::default()
        })
        .unwrap()
        .id
    }

    fn assigned(driver: Option<DriverId>, car: Option<CarId>) -> LaneAssignment {
        LaneAssignment { driver, car }
    }

    fn invalid(result: Result<(), RecordError>) -> Invalid {
        match result {
            Err(RecordError::Invalid(invalid)) => invalid,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    #[test]
    fn every_lane_starts_empty() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(
            db.lane_assignments().unwrap(),
            [LaneAssignment::default(); MAX_LANES]
        );
    }

    #[test]
    fn assignments_are_kept_per_lane() {
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let bea = driver(&db, "Bea");
        let red = car(&db, "Red");
        db.set_lane_assignment(0, assigned(Some(anna), Some(red)))
            .unwrap();
        db.set_lane_assignment(7, assigned(Some(bea), None))
            .unwrap();
        let lanes = db.lane_assignments().unwrap();
        assert_eq!(lanes.len(), MAX_LANES);
        assert_eq!(lanes[0], assigned(Some(anna), Some(red)));
        assert_eq!(lanes[7], assigned(Some(bea), None));
        assert!(
            lanes[1..7]
                .iter()
                .all(|lane| *lane == LaneAssignment::default())
        );
    }

    #[test]
    fn a_new_assignment_replaces_the_old_one() {
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let red = car(&db, "Red");
        db.set_lane_assignment(1, assigned(Some(anna), Some(red)))
            .unwrap();
        db.set_lane_assignment(1, assigned(None, Some(red)))
            .unwrap();
        assert_eq!(db.lane_assignments().unwrap()[1], assigned(None, Some(red)));
        db.set_lane_assignment(1, LaneAssignment::default())
            .unwrap();
        assert_eq!(db.lane_assignments().unwrap()[1], LaneAssignment::default());
    }

    #[test]
    fn there_are_only_8_lanes() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(
            invalid(db.set_lane_assignment(MAX_LANES, LaneAssignment::default())),
            Invalid::Lane(MAX_LANES)
        );
    }

    #[test]
    fn only_existing_drivers_and_cars_can_be_assigned() {
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let red = car(&db, "Red");
        assert_eq!(
            invalid(db.set_lane_assignment(0, assigned(Some(DriverId(99)), Some(red)))),
            Invalid::UnknownDriver(DriverId(99))
        );
        assert_eq!(
            invalid(db.set_lane_assignment(0, assigned(Some(anna), Some(CarId(99))))),
            Invalid::UnknownCar(CarId(99))
        );
        assert_eq!(db.lane_assignments().unwrap()[0], LaneAssignment::default());
    }

    #[test]
    fn deleting_a_driver_or_car_takes_it_off_its_lane() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let bea = driver(&db, "Bea");
        let red = car(&db, "Red");
        let blue = car(&db, "Blue");
        db.set_lane_assignment(0, assigned(Some(anna), Some(red)))
            .unwrap();
        db.set_lane_assignment(1, assigned(Some(bea), Some(blue)))
            .unwrap();

        db.delete_driver(anna, &Photos::new(dir.path())).unwrap();
        db.delete_car(blue).unwrap();

        let lanes = db.lane_assignments().unwrap();
        assert_eq!(lanes[0], assigned(None, Some(red)));
        assert_eq!(lanes[1], assigned(Some(bea), None));
    }
}
