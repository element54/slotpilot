//! Drivers, cars and who drives what on each lane, as the service shows them:
//! a thin layer over the database and the folders of photos and melodies.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::UNIX_EPOCH;

use slotpilot_core::LockExt;
use slotpilot_store::{
    BirthDate, Car, CarId, CarPhotos, Database, DbError, Driver, Melodies, PhotoOwner, Photos,
    SlideImages, Team, TeamMelodies, show_needed_years,
};

use crate::protocol::{CarRef, DriverRef, EntrantDto, EntrantInput, LaneEntry, TeamRef};

/// Shared access to drivers, cars, lane assignments, photos (cars' images
/// among them) and winner melodies (teams' among them).
#[derive(Clone)]
pub struct Roster {
    db: Arc<Mutex<Database>>,
    photos: Arc<Photos>,
    car_photos: Arc<CarPhotos>,
    melodies: Arc<Melodies>,
    team_melodies: Arc<TeamMelodies>,
}

impl Roster {
    pub fn new(db: Arc<Mutex<Database>>, photos: Photos, melodies: Melodies) -> Self {
        Self {
            db,
            car_photos: Arc::new(photos.cars()),
            photos: Arc::new(photos),
            team_melodies: Arc::new(melodies.teams()),
            melodies: Arc::new(melodies),
        }
    }

    /// The drivers' winner melodies.
    pub fn melodies(&self) -> &Melodies {
        &self.melodies
    }

    /// The teams' winner melodies.
    pub fn team_melodies(&self) -> &TeamMelodies {
        &self.team_melodies
    }

    /// A saved team as race views show it, with the address of its melody.
    pub fn team_ref(&self, team: &Team) -> TeamRef {
        TeamRef {
            melody: melody_version(&self.team_melodies, team.id)
                .map(|v| team_melody_url(team.id.0, v)),
            ..team_ref(team)
        }
    }

    /// The slide show's own images, beside the photos.
    pub fn slide_images(&self) -> SlideImages {
        self.photos.slides()
    }

    pub fn db(&self) -> MutexGuard<'_, Database> {
        // A panic while holding the lock leaves the database usable.
        self.db.lock_or_recover()
    }

    pub fn photos(&self) -> &Photos {
        &self.photos
    }

    /// The cars' images.
    pub fn car_photos(&self) -> &CarPhotos {
        &self.car_photos
    }

    /// Where the car's image is served, versioned; `None` without one.
    pub fn car_photo(&self, car: CarId) -> Option<String> {
        photo_version(&self.car_photos, car).map(|v| car_photo_url(car.0, v))
    }

    /// The car as race views show it, with the address of its image.
    fn car_ref(&self, car: &Car) -> CarRef {
        CarRef {
            id: car.id.0,
            name: car.name.clone(),
            scale: car.scale,
            photo: self.car_photo(car.id),
        }
    }

    /// The driver as race views show them, with the address of their photo.
    pub fn driver_ref(&self, driver: &Driver) -> DriverRef {
        DriverRef {
            id: driver.id.0,
            name: driver.name.full(),
            first_name: driver.name.first.clone(),
            last_name: driver.name.last.clone(),
            short_name: driver.short_name.clone(),
            spoken_name: driver.spoken_name.clone(),
            photo: photo_version(&self.photos, driver.id).map(|v| photo_url(driver.id.0, v)),
            melody: melody_version(&self.melodies, driver.id).map(|v| melody_url(driver.id.0, v)),
            // Shown only by who knows everyone in the run.
            birth_year: None,
            known_year: driver.birth_date.as_ref().map(BirthDate::year),
        }
    }

    /// The car `id` as race views show it, if there is one.
    pub fn car(&self, id: i64) -> Result<Option<CarRef>, EntrantError> {
        let car = self.db().car(CarId(id));
        let car = car.map_err(|error| EntrantError::Db(error.to_string()))?;
        Ok(car.map(|car| self.car_ref(&car)))
    }

    /// The drivers and cars of `wanted`, as race views show them. Unknown
    /// drivers, cars and teams are refused, or left out if `lenient`, e.g.
    /// after they were deleted: a team whose starter is gone starts with
    /// the next. Drivers of the same name show their years of birth.
    pub fn entrants(
        &self,
        wanted: &[EntrantInput],
        lenient: bool,
    ) -> Result<Vec<EntrantDto>, EntrantError> {
        let (drivers, cars, teams) = {
            let db = self.db();
            let read = |error: DbError| EntrantError::Db(error.to_string());
            (
                db.drivers().map_err(read)?,
                db.cars().map_err(read)?,
                db.teams().map_err(read)?,
            )
        };
        let mut entrants = Vec::new();
        for entrant in wanted {
            let car = match entrant.car {
                None => None,
                Some(id) => match cars.iter().find(|c| c.id.0 == id) {
                    Some(car) => Some(self.car_ref(car)),
                    None if lenient => None,
                    None => return Err(EntrantError::UnknownCar),
                },
            };
            let mut crew = Vec::new();
            for id in std::iter::once(&entrant.driver).chain(&entrant.co_drivers) {
                match drivers.iter().find(|d| d.id.0 == *id) {
                    Some(driver) => crew.push(self.driver_ref(driver)),
                    None if lenient => {}
                    None => return Err(EntrantError::UnknownDriver),
                }
            }
            let Some(starter) = crew.first().cloned() else {
                continue;
            };
            let saved = entrant
                .team
                .and_then(|id| teams.iter().find(|team| team.id.0 == id));
            if entrant.team.is_some() && saved.is_none() && !lenient {
                return Err(EntrantError::UnknownTeam);
            }
            let team = match saved {
                Some(team) => Some(self.team_ref(team)),
                None if crew.len() > 1 => Some(spontaneous_team(&crew)),
                None => None,
            };
            entrants.push(EntrantDto {
                driver: starter,
                car,
                drivers: if team.is_some() { crew } else { Vec::new() },
                team,
            });
        }
        show_needed_years(
            entrants
                .iter_mut()
                .flat_map(|entrant| entrant.drivers.iter_mut().chain([&mut entrant.driver])),
        );
        Ok(entrants)
    }

    /// Who drove what on each lane in an installation of 0.3.0 or before,
    /// which kept it in the database, for every lane that can exist. Which
    /// years of birth show depends on the track, so none does here.
    pub fn lane_entries(&self) -> Result<Vec<LaneEntry>, DbError> {
        let (assignments, drivers, cars, teams) = {
            let db = self.db();
            (
                db.lane_assignments()?,
                db.drivers()?,
                db.cars()?,
                db.teams()?,
            )
        };
        let drivers: HashMap<_, _> = drivers.into_iter().map(|d| (d.id, d)).collect();
        let cars: HashMap<_, _> = cars.into_iter().map(|c| (c.id, c)).collect();
        let teams: HashMap<_, _> = teams.into_iter().map(|t| (t.id, t)).collect();
        Ok(assignments
            .into_iter()
            .map(|assignment| {
                let crew: Vec<DriverRef> = assignment
                    .drivers()
                    .filter_map(|id| drivers.get(&id))
                    .map(|driver| self.driver_ref(driver))
                    .collect();
                let team = if assignment.is_team() {
                    Some(match assignment.team.and_then(|id| teams.get(&id)) {
                        Some(team) => self.team_ref(team),
                        None => spontaneous_team(&crew),
                    })
                } else {
                    None
                };
                LaneEntry {
                    driver: crew.first().cloned(),
                    car: assignment
                        .car
                        .and_then(|id| cars.get(&id))
                        .map(|car| self.car_ref(car)),
                    drivers: if team.is_some() { crew } else { Vec::new() },
                    team,
                }
            })
            .collect())
    }
}

/// A saved team as race views show it, without its melody.
pub fn team_ref(team: &Team) -> TeamRef {
    TeamRef {
        id: Some(team.id.0),
        name: team.name.clone(),
        short_name: team.short_name.clone(),
        spoken_name: team.spoken_name.clone(),
        melody: None,
    }
}

/// A team put together on a lane without a saved team: named after its
/// drivers ("Anna / Bea"), its short name made of their initials ("A/B",
/// or the first three: "ABC").
pub fn spontaneous_team(crew: &[DriverRef]) -> TeamRef {
    let name = crew
        .iter()
        .map(|driver| driver.name.as_str())
        .collect::<Vec<_>>()
        .join(" / ");
    let spoken = crew
        .iter()
        .map(DriverRef::spoken)
        .collect::<Vec<_>>()
        .join(", ");
    let initials: Vec<char> = crew
        .iter()
        .filter_map(|driver| driver.short_name.chars().next())
        .collect();
    let short_name = match initials.as_slice() {
        [] => "---".to_owned(),
        [one] => format!("{one}--"),
        [one, two] => format!("{one}/{two}"),
        more => more.iter().take(3).collect(),
    };
    TeamRef {
        id: None,
        name,
        short_name,
        spoken_name: Some(spoken),
        melody: None,
    }
}

/// Why entrants could not be named.
#[derive(Debug, PartialEq)]
pub enum EntrantError {
    UnknownDriver,
    UnknownCar,
    UnknownTeam,
    Db(String),
}

/// When the photo of `owner` was last written, as its version; `None`
/// without a photo.
pub(crate) fn photo_version<Id: PhotoOwner + Clone>(
    photos: &Photos<Id>,
    owner: Id,
) -> Option<u128> {
    let file = match photos.find(owner.clone()) {
        Ok(file) => file?,
        Err(error) => {
            tracing::warn!(
                "cannot look for the photo {} in {}: {error}",
                owner.photo_key(),
                photos.folder().display()
            );
            return None;
        }
    };
    Some(modified_millis(&file.path))
}

/// When the melody of `owner` was last written, as its version; `None`
/// without a melody.
pub(crate) fn melody_version<Id: PhotoOwner + Clone>(
    melodies: &Melodies<Id>,
    owner: Id,
) -> Option<u128> {
    let file = match melodies.find(owner.clone()) {
        Ok(file) => file?,
        Err(error) => {
            tracing::warn!(
                "cannot look for the melody {} in {}: {error}",
                owner.photo_key(),
                melodies.folder().display()
            );
            return None;
        }
    };
    Some(modified_millis(&file.path))
}

/// When the file at `path` was last written, in ms since 1970; 0 if the
/// system cannot say.
fn modified_millis(path: &std::path::Path) -> u128 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_millis())
}

/// Where a driver's winner melody is served, versioned as a photo.
pub fn melody_url(driver: i64, version: u128) -> String {
    format!("/api/drivers/{driver}/melody?v={version}")
}

/// Where a team's winner melody is served, versioned as a photo.
pub fn team_melody_url(team: i64, version: u128) -> String {
    format!("/api/teams/{team}/melody?v={version}")
}

/// Where a car's image is served, versioned as a driver's photo.
pub fn car_photo_url(car: i64, version: u128) -> String {
    format!("/api/cars/{car}/photo?v={version}")
}

/// Where a driver's photo is served. The version changes with every new
/// photo, so browsers don't show a cached old one.
pub fn photo_url(driver: i64, version: u128) -> String {
    format!("/api/drivers/{driver}/photo?v={version}")
}

#[cfg(test)]
pub mod tests {
    use slotpilot_store::{CarId, CarInput, DriverInput, LaneAssignment};
    use tempfile::TempDir;

    use super::*;

    /// A roster on an empty database and a temporary photo folder.
    pub fn roster() -> (Roster, TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let roster = Roster::new(
            Arc::new(Mutex::new(db)),
            Photos::new(folder.path()),
            Melodies::new(folder.path()),
        );
        (roster, folder)
    }

    fn anna(roster: &Roster) -> Driver {
        roster
            .db()
            .create_driver(&DriverInput::named("Anna Berg", "ber"))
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
                spoken_name: Some("Jörg Östürk".into()),
                ..DriverInput::named("Jörg Öztürk", "OEZ")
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
                first_name: "Anna".into(),
                last_name: Some("Berg".into()),
                short_name: "BER".into(),
                spoken_name: None,
                photo: None,
                melody: None,
                birth_year: None,
                known_year: None,
            }
        );
    }

    #[test]
    fn a_car_image_is_served_under_a_versioned_address() {
        let (roster, _folder) = roster();
        let car = roster
            .db()
            .create_car(&CarInput {
                name: "GT3".into(),
                ..CarInput::default()
            })
            .unwrap();
        assert_eq!(roster.car_photo(car.id), None);
        roster.car_photos().save(car.id, PNG).unwrap();
        let image = roster.car_photo(car.id).unwrap();
        assert!(
            image.starts_with(&format!("/api/cars/{}/photo?v=", car.id.0)),
            "{image}"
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

    #[test]
    fn a_melody_is_served_under_a_versioned_address() {
        let (roster, _folder) = roster();
        let anna = anna(&roster);
        assert_eq!(roster.driver_ref(&anna).melody, None);
        roster.melodies().save(anna.id, b"OggS\0").unwrap();
        let melody = roster.driver_ref(&anna).melody.unwrap();
        assert!(
            melody.starts_with(&format!("/api/drivers/{}/melody?v=", anna.id.0)),
            "{melody}"
        );
    }

    fn bmw(roster: &Roster) -> CarId {
        roster
            .db()
            .create_car(&CarInput {
                name: "BMW M4".into(),
                ..CarInput::default()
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
                team: None,
                co_drivers: Vec::new(),
            },
            EntrantInput {
                driver: anna.id.0,
                car: None,
                team: None,
                co_drivers: Vec::new(),
            },
        ];
        let entrants = roster.entrants(&wanted, false).unwrap();
        assert_eq!(entrants[0].driver.name, "Anna Berg");
        assert_eq!(entrants[0].car.as_ref().unwrap().name, "BMW M4");
        assert_eq!(entrants[1].car, None);
    }

    #[test]
    fn a_team_enters_with_its_drivers_the_starter_first() {
        let (roster, _folder) = roster();
        let anna = driver_named(&roster, "Anna");
        let bea = driver_named(&roster, "Bea");
        let cleo = driver_named(&roster, "Cleo");
        let team = roster
            .db()
            .create_team(&slotpilot_store::TeamInput {
                name: "Racers".into(),
                short_name: "RAC".into(),
                spoken_name: None,
                members: vec![anna, bea],
            })
            .unwrap();
        let wanted = [
            EntrantInput {
                driver: bea.0,
                car: None,
                team: Some(team.id.0),
                co_drivers: vec![anna.0],
            },
            EntrantInput {
                driver: cleo.0,
                car: None,
                team: None,
                co_drivers: vec![anna.0, 99],
            },
        ];
        let entrants = roster.entrants(&wanted, true).unwrap();
        assert_eq!(entrants[0].driver.name, "Bea");
        assert_eq!(
            entrants[0].team.as_ref().map(|t| t.name.as_str()),
            Some("Racers")
        );
        assert_eq!(
            entrants[0]
                .drivers
                .iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>(),
            ["Bea", "Anna"]
        );
        // Put together without a saved team; an unknown driver left out.
        assert_eq!(entrants[1].team.as_ref().map(|t| t.id), Some(None));
        assert_eq!(entrants[1].drivers.len(), 2);
        assert_eq!(
            roster.entrants(&wanted, false),
            Err(EntrantError::UnknownDriver)
        );
    }

    #[test]
    fn unknown_entrants_are_refused_or_left_out() {
        let (roster, _folder) = roster();
        let anna = anna(&roster);
        let unknown_driver = [EntrantInput {
            driver: 99,
            car: None,
            team: None,
            co_drivers: Vec::new(),
        }];
        assert_eq!(
            roster.entrants(&unknown_driver, false),
            Err(EntrantError::UnknownDriver)
        );
        assert_eq!(roster.entrants(&unknown_driver, true), Ok(Vec::new()));
        let unknown_car = [EntrantInput {
            driver: anna.id.0,
            car: Some(99),
            team: None,
            co_drivers: Vec::new(),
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
                ..CarInput::default()
            })
            .unwrap();
        roster
            .db()
            .set_lane_assignment(1, &LaneAssignment::single(Some(anna.id), Some(car.id)))
            .unwrap();
        let entries = roster.lane_entries().unwrap();
        assert_eq!(entries.len(), slotpilot_store::MAX_LANES);
        assert_eq!(entries[0], LaneEntry::default());
        assert_eq!(entries[1].driver.as_ref().unwrap().name, "Anna Berg");
        assert_eq!(
            entries[1].car,
            Some(CarRef {
                id: car.id.0,
                name: "BMW M4".into(),
                scale: car.scale,
                photo: None,
            })
        );
        roster.car_photos().save(car.id, PNG).unwrap();
        let entries = roster.lane_entries().unwrap();
        let photo = entries[1].car.as_ref().unwrap().photo.clone();
        assert!(photo.is_some());
        assert_eq!(photo, roster.car_photo(car.id));
    }

    fn driver_named(roster: &Roster, name: &str) -> slotpilot_store::DriverId {
        roster
            .db()
            .create_driver(&DriverInput::named(name, &name[..3]))
            .unwrap()
            .id
    }

    #[test]
    fn a_saved_team_on_a_lane_lists_its_drivers_the_starter_first() {
        let (roster, _folder) = roster();
        let anna = driver_named(&roster, "Anna");
        let bea = driver_named(&roster, "Bea");
        let team = roster
            .db()
            .create_team(&slotpilot_store::TeamInput {
                name: "Racers".into(),
                short_name: "RAC".into(),
                spoken_name: None,
                members: vec![anna, bea],
            })
            .unwrap();
        roster
            .db()
            .set_lane_assignment(
                0,
                &LaneAssignment {
                    driver: Some(bea),
                    car: None,
                    team: Some(team.id),
                    co_drivers: vec![anna],
                },
            )
            .unwrap();
        let entry = &roster.lane_entries().unwrap()[0];
        assert_eq!(entry.driver.as_ref().unwrap().name, "Bea");
        assert_eq!(
            entry
                .drivers
                .iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>(),
            ["Bea", "Anna"]
        );
        assert_eq!(entry.team, Some(team_ref(&team)));
        assert_eq!(entry.team.as_ref().unwrap().melody, None);
        roster.team_melodies().save(team.id, b"OggS\0").unwrap();
        let entry = &roster.lane_entries().unwrap()[0];
        let melody = entry.team.as_ref().unwrap().melody.clone().unwrap();
        assert!(
            melody.starts_with(&format!("/api/teams/{}/melody?v=", team.id.0)),
            "{melody}"
        );
    }

    #[test]
    fn drivers_put_together_on_a_lane_are_named_after_them() {
        let (roster, _folder) = roster();
        let anna = driver_named(&roster, "Anna");
        let bea = driver_named(&roster, "Bea");
        roster
            .db()
            .set_lane_assignment(
                1,
                &LaneAssignment {
                    driver: Some(anna),
                    co_drivers: vec![bea],
                    ..LaneAssignment::default()
                },
            )
            .unwrap();
        let entries = roster.lane_entries().unwrap();
        let team = entries[1].team.clone().unwrap();
        assert_eq!(team.id, None);
        assert_eq!(team.name, "Anna / Bea");
        assert_eq!(team.short_name, "A/B");
        assert_eq!(team.spoken_name.as_deref(), Some("Anna, Bea"));
        // A single driver has no team.
        assert_eq!(entries[0].team, None);
        assert!(entries[0].drivers.is_empty());
    }

    #[test]
    fn a_team_put_together_is_shown_with_last_names_but_said_without() {
        let spoken = DriverRef {
            spoken_name: Some("Beh".into()),
            ..DriverRef::named(2, "Bea Maier", "MAI")
        };
        let team = spontaneous_team(&[DriverRef::named(1, "Anna Berg", "BER"), spoken]);
        assert_eq!(team.name, "Anna Berg / Bea Maier");
        assert_eq!(team.spoken_name.as_deref(), Some("Anna, Beh"));
    }

    #[test]
    fn short_names_of_teams_put_together_have_three_characters() {
        let driver = |short: &str| DriverRef::named(1, short, short);
        let short = |crew: &[&str]| {
            spontaneous_team(&crew.iter().map(|s| driver(s)).collect::<Vec<_>>()).short_name
        };
        assert_eq!(short(&["ANN", "BEA", "CLE", "DOR"]), "ABC");
        assert_eq!(short(&["ANN", "BEA"]), "A/B");
        assert_eq!(short(&["ANN"]), "A--");
    }
}
