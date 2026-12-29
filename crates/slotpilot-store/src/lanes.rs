//! Who drives what on which lane: a driver and a car, or a team whose
//! drivers take turns. Race control sets this before a race; it stays for
//! the next race.

use rusqlite::params;

use crate::cars::CarId;
use crate::db::{Database, DbError};
use crate::drivers::DriverId;
use crate::profile::MAX_LANES;
use crate::record::{Invalid, RecordError};
use crate::teams::TeamId;

/// The driver and car on one lane; either may be missing. A lane with a
/// team or with further drivers is driven by a team: `driver` starts, and
/// race control hands over to the others during the run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaneAssignment {
    pub driver: Option<DriverId>,
    pub car: Option<CarId>,
    /// The saved team on the lane; `None` for a single driver or a team
    /// put together for this lane only.
    pub team: Option<TeamId>,
    /// The other drivers of the lane, in the order offered for a change;
    /// never `driver` itself.
    pub co_drivers: Vec<DriverId>,
}

impl LaneAssignment {
    /// A single driver with their car.
    pub fn single(driver: Option<DriverId>, car: Option<CarId>) -> Self {
        Self {
            driver,
            car,
            ..Self::default()
        }
    }

    /// Whether a team drives on the lane.
    pub fn is_team(&self) -> bool {
        self.team.is_some() || !self.co_drivers.is_empty()
    }

    /// Every driver of the lane, the one who starts first.
    pub fn drivers(&self) -> impl Iterator<Item = DriverId> + '_ {
        self.driver
            .into_iter()
            .chain(self.co_drivers.iter().copied())
    }
}

/// Only versions up to 0.3.0 kept who drives on the lanes here. Since then
/// the drivers of the next run are kept with the setup choices
/// ([`Database::setup_choices`]); this is read once after an update.
impl Database {
    /// The assignment of every lane, indexed by lane number from 0, always
    /// [`MAX_LANES`] entries. Unassigned lanes are empty.
    pub fn lane_assignments(&self) -> Result<Vec<LaneAssignment>, DbError> {
        let mut lanes = vec![LaneAssignment::default(); MAX_LANES];
        let mut statement = self
            .conn()
            .prepare("SELECT lane, driver_id, car_id, team_id FROM lane_assignments")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                LaneAssignment {
                    driver: row.get::<_, Option<i64>>(1)?.map(DriverId),
                    car: row.get::<_, Option<i64>>(2)?.map(CarId),
                    team: row.get::<_, Option<i64>>(3)?.map(TeamId),
                    co_drivers: Vec::new(),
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
        let mut statement = self
            .conn()
            .prepare("SELECT lane, driver_id FROM lane_drivers ORDER BY lane, position")?;
        let rows =
            statement.query_map([], |row| Ok((row.get::<_, i64>(0)?, DriverId(row.get(1)?))))?;
        for row in rows {
            let (lane, driver) = row?;
            if let Some(slot) = usize::try_from(lane)
                .ok()
                .and_then(|lane| lanes.get_mut(lane))
                && slot.driver != Some(driver)
            {
                slot.co_drivers.push(driver);
            }
        }
        // A lane whose starting driver was deleted is started by the next.
        for lane in &mut lanes {
            if lane.driver.is_none() && !lane.co_drivers.is_empty() {
                lane.driver = Some(lane.co_drivers.remove(0));
            }
        }
        Ok(lanes)
    }

    /// Puts a driver (or team) and a car on `lane` (from 0), replacing what
    /// was there, as versions up to 0.3.0 did; kept to try updates out.
    /// Everything named must exist, and no driver may be listed twice.
    pub fn set_lane_assignment(
        &self,
        lane: usize,
        assignment: &LaneAssignment,
    ) -> Result<(), RecordError> {
        if lane >= MAX_LANES {
            return Err(Invalid::Lane(lane).into());
        }
        let drivers: Vec<_> = assignment.drivers().collect();
        if assignment.driver.is_none() && !assignment.co_drivers.is_empty() {
            return Err(Invalid::UnknownDriver(assignment.co_drivers[0]).into());
        }
        self.check_drivers(&drivers)?;
        if let Some(id) = assignment.car
            && self.car(id)?.is_none()
        {
            return Err(Invalid::UnknownCar(id).into());
        }
        if let Some(id) = assignment.team
            && self.team(id)?.is_none()
        {
            return Err(Invalid::UnknownTeam(id).into());
        }
        self.atomically(|db| -> Result<(), RecordError> {
            let conn = db.conn();
            conn.execute(
                "INSERT INTO lane_assignments (lane, driver_id, car_id, team_id) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (lane) DO UPDATE SET driver_id = ?2, car_id = ?3, team_id = ?4",
                params![
                    lane as i64,
                    assignment.driver.map(|id| id.0),
                    assignment.car.map(|id| id.0),
                    assignment.team.map(|id| id.0)
                ],
            )?;
            conn.execute("DELETE FROM lane_drivers WHERE lane = ?1", [lane as i64])?;
            for (position, driver) in assignment.co_drivers.iter().enumerate() {
                conn.execute(
                    "INSERT INTO lane_drivers (lane, position, driver_id) VALUES (?1, ?2, ?3)",
                    params![lane as i64, position as i64, driver.0],
                )?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::CarInput;
    use crate::drivers::DriverInput;
    use crate::photos::Photos;
    use crate::teams::TeamId;

    fn driver(db: &Database, name: &str) -> DriverId {
        db.create_driver(&DriverInput::named(name, &name[..3]))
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
        LaneAssignment::single(driver, car)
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
            vec![LaneAssignment::default(); MAX_LANES]
        );
    }

    #[test]
    fn assignments_are_kept_per_lane() {
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let bea = driver(&db, "Bea");
        let red = car(&db, "Red");
        db.set_lane_assignment(0, &assigned(Some(anna), Some(red)))
            .unwrap();
        db.set_lane_assignment(7, &assigned(Some(bea), None))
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
        db.set_lane_assignment(1, &assigned(Some(anna), Some(red)))
            .unwrap();
        db.set_lane_assignment(1, &assigned(None, Some(red)))
            .unwrap();
        assert_eq!(db.lane_assignments().unwrap()[1], assigned(None, Some(red)));
        db.set_lane_assignment(1, &LaneAssignment::default())
            .unwrap();
        assert_eq!(db.lane_assignments().unwrap()[1], LaneAssignment::default());
    }

    #[test]
    fn there_are_only_max_lanes_lanes() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(
            invalid(db.set_lane_assignment(MAX_LANES, &LaneAssignment::default())),
            Invalid::Lane(MAX_LANES)
        );
    }

    #[test]
    fn the_database_takes_every_lane_a_track_may_have() {
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let bea = driver(&db, "Bea");
        let last = MAX_LANES - 1;
        let crew = LaneAssignment {
            co_drivers: vec![bea],
            ..assigned(Some(anna), None)
        };
        db.set_lane_assignment(last, &crew).unwrap();
        assert_eq!(db.lane_assignments().unwrap()[last], crew);
        // The tables' CHECKs refuse the first lane beyond.
        for table in ["lane_assignments", "lane_drivers"] {
            let columns = if table == "lane_drivers" {
                "(lane, position, driver_id) VALUES (?1, 0, 1)"
            } else {
                "(lane) VALUES (?1)"
            };
            let insert = format!("INSERT INTO {table} {columns}");
            assert!(
                db.conn().execute(&insert, [MAX_LANES as i64]).is_err(),
                "{table}"
            );
        }
    }

    #[test]
    fn only_existing_drivers_and_cars_can_be_assigned() {
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let red = car(&db, "Red");
        assert_eq!(
            invalid(db.set_lane_assignment(0, &assigned(Some(DriverId(99)), Some(red)))),
            Invalid::UnknownDriver(DriverId(99))
        );
        assert_eq!(
            invalid(db.set_lane_assignment(0, &assigned(Some(anna), Some(CarId(99))))),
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
        db.set_lane_assignment(0, &assigned(Some(anna), Some(red)))
            .unwrap();
        db.set_lane_assignment(1, &assigned(Some(bea), Some(blue)))
            .unwrap();

        db.delete_driver(anna, &Photos::new(dir.path())).unwrap();
        db.delete_car(blue, &Photos::new(dir.path()).cars())
            .unwrap();

        let lanes = db.lane_assignments().unwrap();
        assert_eq!(lanes[0], assigned(None, Some(red)));
        assert_eq!(lanes[1], assigned(Some(bea), None));
    }

    fn team_lane(
        driver: DriverId,
        co_drivers: &[DriverId],
        team: Option<TeamId>,
    ) -> LaneAssignment {
        LaneAssignment {
            driver: Some(driver),
            car: None,
            team,
            co_drivers: co_drivers.to_vec(),
        }
    }

    #[test]
    fn a_lane_keeps_its_team_and_drivers_in_order() {
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let bea = driver(&db, "Bea");
        let cleo = driver(&db, "Cleo");
        let team = db
            .create_team(&crate::teams::TeamInput {
                name: "Team".to_owned(),
                short_name: "TEA".to_owned(),
                spoken_name: None,
                members: vec![anna, bea, cleo],
            })
            .unwrap();
        let lane = team_lane(bea, &[cleo, anna], Some(team.id));
        db.set_lane_assignment(2, &lane).unwrap();
        assert_eq!(db.lane_assignments().unwrap()[2], lane);
        assert!(lane.is_team());
        assert_eq!(lane.drivers().collect::<Vec<_>>(), [bea, cleo, anna]);

        // Without a saved team: drivers put together for this lane.
        let spontaneous = team_lane(anna, &[bea], None);
        db.set_lane_assignment(2, &spontaneous).unwrap();
        assert_eq!(db.lane_assignments().unwrap()[2], spontaneous);
        assert!(spontaneous.is_team());

        db.set_lane_assignment(2, &assigned(Some(anna), None))
            .unwrap();
        assert_eq!(
            db.lane_assignments().unwrap()[2],
            assigned(Some(anna), None)
        );
    }

    #[test]
    fn a_lane_lists_each_driver_once_and_only_known_teams() {
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        assert_eq!(
            invalid(db.set_lane_assignment(0, &team_lane(anna, &[anna], None))),
            Invalid::DriverTwice(anna)
        );
        assert_eq!(
            invalid(db.set_lane_assignment(0, &team_lane(anna, &[], Some(TeamId(9))))),
            Invalid::UnknownTeam(TeamId(9))
        );
        assert_eq!(
            invalid(db.set_lane_assignment(0, &team_lane(anna, &[DriverId(9)], None))),
            Invalid::UnknownDriver(DriverId(9))
        );
    }

    #[test]
    fn deleting_the_starting_driver_lets_the_next_start_and_a_deleted_team_leaves() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let anna = driver(&db, "Anna");
        let bea = driver(&db, "Bea");
        let team = db
            .create_team(&crate::teams::TeamInput {
                name: "Team".to_owned(),
                short_name: "TEA".to_owned(),
                spoken_name: None,
                members: vec![anna, bea],
            })
            .unwrap();
        db.set_lane_assignment(0, &team_lane(anna, &[bea], Some(team.id)))
            .unwrap();
        db.delete_driver(anna, &Photos::new(dir.path())).unwrap();
        assert_eq!(
            db.lane_assignments().unwrap()[0],
            team_lane(bea, &[], Some(team.id))
        );
        db.delete_team(team.id).unwrap();
        assert_eq!(db.lane_assignments().unwrap()[0], team_lane(bea, &[], None));
    }
}
