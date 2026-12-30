//! Results of another installation, brought in from their
//! `slotpilot.result` file: which drivers the file names, and the file
//! with every id of a driver, team and car replaced by the ids of this
//! installation, so that no id of the file is trusted.

use std::collections::{HashMap, HashSet};

use slotpilot_core::MAX_LANES;

use crate::results::{RaceResult, ResultCar, ResultDriver, ResultDuelSide, ResultEntry, ResultRun};

/// The most entries a result brought in may have, in `entries` and in
/// `standings_after` each: a full track's drivers in as many heats as it
/// has lanes, far beyond what a club drives in one run, so that the
/// series and their tables stay quick to work out.
pub const MAX_RESULT_ENTRIES: usize = MAX_LANES * MAX_LANES;

/// A driver as the file names them; `key` is their id in the file, only
/// good for telling the file's drivers apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignDriver {
    pub key: i64,
    pub name: String,
    pub short_name: String,
    /// The year of birth the file gives, if its run needed it.
    pub birth_year: Option<i32>,
}

fn entries(result: &RaceResult) -> impl Iterator<Item = &ResultEntry> {
    result.entries.iter().chain(&result.standings_after)
}

/// Whether every place `result` gives lies among its entries: each
/// position from 1 to the number of entries, and a shared place from 1
/// to that number with `from` no greater than `to` (the standings after a
/// heat among themselves). The schema cannot say so, and the race series
/// work with these places. Neither list may have more than
/// [`MAX_RESULT_ENTRIES`] entries, as the schema says too.
pub fn places_fit(result: &RaceResult) -> bool {
    [&result.entries, &result.standings_after]
        .into_iter()
        .all(|list| {
            let count = list.len();
            count <= MAX_RESULT_ENTRIES
                && list.iter().all(|entry| {
                    (1..=count).contains(&entry.position)
                        && entry.shared_place.is_none_or(|shared| {
                            1 <= shared.from && shared.from <= shared.to && shared.to <= count
                        })
                })
        })
}

/// Every driver the file names, in the order they first appear.
pub fn foreign_drivers(result: &RaceResult) -> Vec<ForeignDriver> {
    let mut found: Vec<ForeignDriver> = Vec::new();
    let mut keys = HashSet::new();
    for entry in entries(result) {
        for driver in entry.driver.iter().chain(&entry.drivers) {
            if keys.insert(driver.id) {
                found.push(ForeignDriver {
                    key: driver.id,
                    name: driver.name.clone(),
                    short_name: driver.short_name.clone(),
                    birth_year: driver.birth_year,
                });
            }
        }
    }
    found
}

/// What the ids of the file become here.
pub struct ImportMap<'a> {
    /// The local driver of each driver of the file, by key; a driver of
    /// the file missing here goes.
    pub drivers: &'a HashMap<i64, ResultDriver>,
    /// The local saved team of a team's name, if there is one.
    pub team: &'a dyn Fn(&str) -> Option<i64>,
    /// The local car of a car's name, if there is one.
    pub car: &'a dyn Fn(&str) -> Option<i64>,
}

/// `result` with the ids of this installation: drivers as `map` says
/// (named as here), saved teams and cars by name (a team not known here
/// counts as put together for the run, a car not known here goes).
pub fn localize(mut result: RaceResult, map: &ImportMap<'_>) -> RaceResult {
    // Of drivers the file names nowhere else (events, duels) only the id
    // is known: they go.
    let local = |key: i64| map.drivers.get(&key).map(|driver| driver.id);
    for entry in result
        .entries
        .iter_mut()
        .chain(result.standings_after.iter_mut())
    {
        entry.driver = entry
            .driver
            .take()
            .and_then(|driver| map.drivers.get(&driver.id).cloned());
        entry.drivers = entry
            .drivers
            .iter()
            .filter_map(|driver| map.drivers.get(&driver.id).cloned())
            .collect();
        entry.lap_drivers = entry
            .lap_drivers
            .iter()
            .map(|&key| local(key).unwrap_or(0))
            .collect();
        entry
            .driver_changes
            .retain_mut(|change| match local(change.driver) {
                Some(id) => {
                    change.driver = id;
                    true
                }
                None => false,
            });
        if let Some(team) = &mut entry.team {
            team.id = team.id.and((map.team)(&team.name));
        }
        let car = |car: Option<ResultCar>| {
            car.and_then(|mut car| {
                car.id = (map.car)(&car.name)?;
                Some(car)
            })
        };
        // A stint with a car not known here has none: not that of the entry
        // either, which its other stints then name.
        let own: Vec<bool> = entry.runs.iter().map(|run| run.car.is_some()).collect();
        entry.car = car(entry.car.take());
        for run in &mut entry.runs {
            run.car = car(run.car.take());
        }
        let gone = |(run, own): (&ResultRun, &bool)| *own && run.car.is_none();
        if entry.car.is_some() && entry.runs.iter().zip(&own).any(gone) {
            let of_entry = entry.car.take();
            for (run, _) in entry.runs.iter_mut().zip(&own).filter(|(_, own)| !**own) {
                run.car = of_entry.clone();
            }
        }
    }
    for event in &mut result.events {
        event.driver = event.driver.and_then(local);
    }
    if let Some(bracket) = &mut result.bracket {
        for duel in &mut bracket.duels {
            for side in &mut duel.sides {
                if let ResultDuelSide::Entrant { driver, .. } = side {
                    *driver = local(*driver).unwrap_or(0);
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::tests::sample;
    use crate::results::{ResultDriverChange, ResultSharedPlace, ResultTeam};

    fn driver(id: i64, name: &str) -> ResultDriver {
        ResultDriver {
            id,
            name: name.to_owned(),
            short_name: name[..3].to_uppercase(),
            birth_year: None,
        }
    }

    fn file() -> RaceResult {
        let mut result = sample();
        result.entries[1].driver = Some(driver(8, "Bert Berg"));
        result.entries[1].drivers = vec![driver(8, "Bert Berg"), driver(9, "Cleo")];
        result.entries[1].lap_drivers = vec![9];
        result.entries[1].driver_changes = vec![ResultDriverChange {
            at_s: 1.0,
            lap: 1,
            driver: 9,
        }];
        result.entries[1].team = Some(ResultTeam {
            id: Some(77),
            name: "Blue".to_owned(),
            short_name: "BLU".to_owned(),
        });
        result.events[0].driver = Some(7);
        result
    }

    #[test]
    fn places_must_lie_among_the_entries() {
        let result = file();
        let count = result.entries.len();
        assert!(places_fit(&result));
        let shared = |from, to| {
            let mut result = file();
            result.entries[0].shared_place = Some(ResultSharedPlace { from, to });
            result
        };
        assert!(places_fit(&shared(1, count)));
        assert!(!places_fit(&shared(1, 9_007_199_254_740_991)));
        assert!(!places_fit(&shared(count + 1, count + 1)));
        assert!(!places_fit(&shared(2, 1)));
        assert!(!places_fit(&shared(0, 1)));
        let mut far = file();
        far.entries[0].position = count + 1;
        assert!(!places_fit(&far));
        far.entries[0].position = 0;
        assert!(!places_fit(&far));
        // The standings after a heat count among themselves.
        let mut heat = file();
        heat.standings_after = vec![heat.entries[0].clone()];
        heat.standings_after[0].position = 1;
        assert!(places_fit(&heat));
        heat.standings_after[0].position = 2;
        assert!(!places_fit(&heat));
    }

    #[test]
    fn a_result_has_no_more_entries_than_a_run_can_have() {
        let many = |count: usize| {
            let mut result = file();
            let template = result.entries[0].clone();
            result.entries = (1..=count)
                .map(|position| ResultEntry {
                    position,
                    shared_place: None,
                    ..template.clone()
                })
                .collect();
            result
        };
        assert_eq!(MAX_RESULT_ENTRIES, 256);
        assert!(places_fit(&many(MAX_RESULT_ENTRIES)));
        assert!(!places_fit(&many(MAX_RESULT_ENTRIES + 1)));
        let mut heat = file();
        heat.standings_after = many(MAX_RESULT_ENTRIES + 1).entries;
        assert!(!places_fit(&heat));
    }

    #[test]
    fn the_drivers_of_the_file_are_listed_once() {
        let keys: Vec<(i64, String)> = foreign_drivers(&file())
            .into_iter()
            .map(|driver| (driver.key, driver.name))
            .collect();
        assert_eq!(
            keys,
            [
                (7, "Anna, \"the fast\"".to_owned()),
                (8, "Bert Berg".to_owned()),
                (9, "Cleo".to_owned())
            ]
        );
    }

    #[test]
    fn every_id_becomes_one_of_here() {
        let drivers: HashMap<i64, ResultDriver> = [
            (7, driver(107, "Anna Here")),
            (8, driver(108, "Bert Berg")),
            (9, driver(109, "Cleo")),
        ]
        .into();
        let team = |name: &str| (name == "Blue").then_some(5);
        let car = |_: &str| None;
        let result = localize(
            file(),
            &ImportMap {
                drivers: &drivers,
                team: &team,
                car: &car,
            },
        );
        let anna = &result.entries[0];
        assert_eq!(anna.driver.as_ref().unwrap().id, 107);
        assert_eq!(anna.driver.as_ref().unwrap().name, "Anna Here");
        assert_eq!(anna.car, None, "a car not known here goes");
        let team = &result.entries[1];
        assert_eq!(
            team.drivers.iter().map(|d| d.id).collect::<Vec<_>>(),
            [108, 109]
        );
        assert_eq!(team.lap_drivers, [109]);
        assert_eq!(team.driver_changes[0].driver, 109);
        assert_eq!(team.team.as_ref().unwrap().id, Some(5));
        assert_eq!(result.events[0].driver, Some(107));
        let known_car = |name: &str| (name == "GT3").then_some(42);
        let result = localize(
            file(),
            &ImportMap {
                drivers: &drivers,
                team: &|_| None,
                car: &known_car,
            },
        );
        assert_eq!(
            result.entries[0].car,
            Some(ResultCar {
                id: 42,
                name: "GT3".to_owned()
            })
        );
        assert_eq!(result.entries[1].team.as_ref().unwrap().id, None);
    }

    #[test]
    fn the_cars_of_stints_become_those_of_here() {
        let mut result = file();
        let stint = |run, car: Option<&str>| ResultRun {
            run,
            lane: 1,
            laps: 0,
            timed_laps: 0,
            car: car.map(|name| ResultCar {
                id: 3,
                name: name.to_owned(),
            }),
            without_car: false,
        };
        result.entries[0].runs = vec![stint(1, None), stint(3, Some("GT4"))];
        let cars = |known: &dyn Fn(&str) -> Option<i64>| {
            let map = ImportMap {
                drivers: &HashMap::new(),
                team: &|_| None,
                car: known,
            };
            let entry = localize(result.clone(), &map).entries.remove(0);
            [1, 3].map(|run| entry.car_in(Some(run)).map(|car| car.id))
        };
        assert_eq!(cars(&|name| Some(name.len() as i64)), [Some(3), Some(3)]);
        assert_eq!(
            cars(&|name| (name == "GT3").then_some(42)),
            [Some(42), None]
        );
        assert_eq!(
            cars(&|name| (name == "GT4").then_some(43)),
            [None, Some(43)]
        );
    }
}
