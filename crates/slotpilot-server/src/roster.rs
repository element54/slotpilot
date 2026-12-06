//! Drivers, cars and who drives what on each lane, as the service shows them:
//! a thin layer over the database and the photo folder.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::UNIX_EPOCH;

use slotpilot_store::{Database, DbError, Driver, Photos};

use crate::protocol::{CarRef, DriverRef, EntrantDto, EntrantInput, LaneEntry};

/// Shared access to drivers, cars, lane assignments and photos.
#[derive(Clone)]
pub struct Roster {
    db: Arc<Mutex<Database>>,
    photos: Arc<Photos>,
}

impl Roster {
    pub fn new(db: Arc<Mutex<Database>>, photos: Photos) -> Self {
        Self {
            db,
            photos: Arc::new(photos),
        }
    }

    pub fn db(&self) -> MutexGuard<'_, Database> {
        // A panic while holding the lock leaves the database usable.
        self.db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn photos(&self) -> &Photos {
        &self.photos
    }

    /// The driver as race views show them, with the address of their photo.
    pub fn driver_ref(&self, driver: &Driver) -> DriverRef {
        DriverRef {
            id: driver.id.0,
            name: driver.name.clone(),
            short_name: driver.short_name.clone(),
            spoken_name: driver.spoken_name.clone(),
            photo: self
                .photo_version(driver)
                .map(|v| photo_url(driver.id.0, v)),
        }
    }

    /// When the driver's photo was last written, as its version; `None`
    /// without a photo.
    fn photo_version(&self, driver: &Driver) -> Option<u128> {
        let file = match self.photos.find(driver.id) {
            Ok(file) => file?,
            Err(error) => {
                eprintln!(
                    "warning: cannot look for the photo of driver {}: {error}",
                    driver.id.0
                );
                return None;
            }
        };
        let modified = std::fs::metadata(&file.path)
            .and_then(|m| m.modified())
            .ok();
        Some(
            modified
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_millis()),
        )
    }

    /// The drivers and cars of `wanted`, as race views show them. Unknown
    /// drivers and cars are refused, or left out if `lenient`, e.g. after
    /// they were deleted.
    pub fn entrants(
        &self,
        wanted: &[EntrantInput],
        lenient: bool,
    ) -> Result<Vec<EntrantDto>, EntrantError> {
        let (drivers, cars) = {
            let db = self.db();
            let read = |error: DbError| EntrantError::Db(error.to_string());
            (db.drivers().map_err(read)?, db.cars().map_err(read)?)
        };
        let mut entrants = Vec::new();
        for entrant in wanted {
            let Some(driver) = drivers.iter().find(|d| d.id.0 == entrant.driver) else {
                if lenient {
                    continue;
                }
                return Err(EntrantError::UnknownDriver);
            };
            let car = match entrant.car {
                None => None,
                Some(id) => match cars.iter().find(|c| c.id.0 == id) {
                    Some(car) => Some(CarRef {
                        id: car.id.0,
                        name: car.name.clone(),
                    }),
                    None if lenient => None,
                    None => return Err(EntrantError::UnknownCar),
                },
            };
            entrants.push(EntrantDto {
                driver: self.driver_ref(driver),
                car,
            });
        }
        Ok(entrants)
    }

    /// Who drives what on each lane, for every lane that can exist.
    pub fn lane_entries(&self) -> Result<Vec<LaneEntry>, DbError> {
        let (assignments, drivers, cars) = {
            let db = self.db();
            (db.lane_assignments()?, db.drivers()?, db.cars()?)
        };
        let drivers: HashMap<_, _> = drivers.into_iter().map(|d| (d.id, d)).collect();
        let cars: HashMap<_, _> = cars.into_iter().map(|c| (c.id, c)).collect();
        Ok(assignments
            .into_iter()
            .map(|assignment| LaneEntry {
                driver: assignment
                    .driver
                    .and_then(|id| drivers.get(&id))
                    .map(|driver| self.driver_ref(driver)),
                car: assignment
                    .car
                    .and_then(|id| cars.get(&id))
                    .map(|car| CarRef {
                        id: car.id.0,
                        name: car.name.clone(),
                    }),
            })
            .collect())
    }
}

/// Why entrants could not be named.
#[derive(Debug, PartialEq)]
pub enum EntrantError {
    UnknownDriver,
    UnknownCar,
    Db(String),
}

/// Where a driver's photo is served. The version changes with every new
/// photo, so browsers don't show a cached old one.
pub fn photo_url(driver: i64, version: u128) -> String {
    format!("/api/drivers/{driver}/photo?v={version}")
}

#[cfg(test)]
pub mod tests {
    use slotpilot_store::{CarDetails, CarId, CarInput, DriverInput, LaneAssignment};
    use tempfile::TempDir;

    use super::*;

    /// A roster on an empty database and a temporary photo folder.
    pub fn roster() -> (Roster, TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let roster = Roster::new(Arc::new(Mutex::new(db)), Photos::new(folder.path()));
        (roster, folder)
    }

    fn anna(roster: &Roster) -> Driver {
        roster
            .db()
            .create_driver(&DriverInput {
                name: "Anna Berg".into(),
                short_name: "ber".into(),
                spoken_name: None,
            })
            .unwrap()
    }

    /// A real PNG of one green pixel, small enough to be stored as it is.
    pub(crate) const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x02\0\0\0\x90\x77\x53\xde\0\0\0\x0cIDAT\x78\x9c\x63\xf8\xcf\xc0\0\0\x03\x01\x01\0\xc9\xfe\x92\xef\0\0\0\0IEND\xae\x42\x60\x82";

    #[test]
    fn race_views_get_how_to_say_the_name() {
        let (roster, _folder) = roster();
        let driver = roster
            .db()
            .create_driver(&DriverInput {
                name: "Jörg Öztürk".into(),
                short_name: "OEZ".into(),
                spoken_name: Some("Jörg Östürk".into()),
            })
            .unwrap();
        assert_eq!(
            roster.driver_ref(&driver).spoken_name.as_deref(),
            Some("Jörg Östürk")
        );
    }

    #[test]
    fn drivers_without_a_photo_have_no_photo_address() {
        let (roster, _folder) = roster();
        let anna = anna(&roster);
        assert_eq!(
            roster.driver_ref(&anna),
            DriverRef {
                id: anna.id.0,
                name: "Anna Berg".into(),
                short_name: "BER".into(),
                spoken_name: None,
                photo: None,
            }
        );
    }

    #[test]
    fn a_photo_is_served_under_a_versioned_address() {
        let (roster, _folder) = roster();
        let anna = anna(&roster);
        roster.photos().save(anna.id, PNG).unwrap();
        let photo = roster.driver_ref(&anna).photo.unwrap();
        assert!(
            photo.starts_with(&format!("/api/drivers/{}/photo?v=", anna.id.0)),
            "{photo}"
        );
    }

    fn bmw(roster: &Roster) -> CarId {
        roster
            .db()
            .create_car(&CarInput {
                name: "BMW M4".into(),
                details: CarDetails::default(),
            })
            .unwrap()
            .id
    }

    #[test]
    fn entrants_name_their_drivers_and_cars() {
        let (roster, _folder) = roster();
        let anna = anna(&roster);
        let car = bmw(&roster);
        let wanted = [
            EntrantInput {
                driver: anna.id.0,
                car: Some(car.0),
            },
            EntrantInput {
                driver: anna.id.0,
                car: None,
            },
        ];
        let entrants = roster.entrants(&wanted, false).unwrap();
        assert_eq!(entrants[0].driver.name, "Anna Berg");
        assert_eq!(entrants[0].car.as_ref().unwrap().name, "BMW M4");
        assert_eq!(entrants[1].car, None);
    }

    #[test]
    fn unknown_entrants_are_refused_or_left_out() {
        let (roster, _folder) = roster();
        let anna = anna(&roster);
        let unknown_driver = [EntrantInput {
            driver: 99,
            car: None,
        }];
        assert_eq!(
            roster.entrants(&unknown_driver, false),
            Err(EntrantError::UnknownDriver)
        );
        assert_eq!(roster.entrants(&unknown_driver, true), Ok(Vec::new()));
        let unknown_car = [EntrantInput {
            driver: anna.id.0,
            car: Some(99),
        }];
        assert_eq!(
            roster.entrants(&unknown_car, false),
            Err(EntrantError::UnknownCar)
        );
        let lenient = roster.entrants(&unknown_car, true).unwrap();
        assert_eq!((lenient.len(), &lenient[0].car), (1, &None));
    }

    #[test]
    fn lane_entries_name_the_assigned_drivers_and_cars() {
        let (roster, _folder) = roster();
        let anna = anna(&roster);
        let car = roster
            .db()
            .create_car(&CarInput {
                name: "BMW M4".into(),
                details: CarDetails::default(),
            })
            .unwrap();
        roster
            .db()
            .set_lane_assignment(
                1,
                LaneAssignment {
                    driver: Some(anna.id),
                    car: Some(car.id),
                },
            )
            .unwrap();
        let entries = roster.lane_entries().unwrap();
        assert_eq!(entries.len(), 8);
        assert_eq!(entries[0], LaneEntry::default());
        assert_eq!(entries[1].driver.as_ref().unwrap().name, "Anna Berg");
        assert_eq!(
            entries[1].car,
            Some(CarRef {
                id: car.id.0,
                name: "BMW M4".into()
            })
        );
    }
}
