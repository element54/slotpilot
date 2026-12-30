//! The documents of results in the package of a series.
//!
//! Each is a result file as an export has it, but for the ids, which would
//! mean something else elsewhere:
//!
//! - A driver, car or team has a number that holds in its document only,
//!   from 1 on: its place in the lists of [`ResultContent`]. What is not
//!   known (id 0) stays 0.
//! - A track and a race profile have their UUID as id; it is empty if it is
//!   not known, and for a mini race.
//! - An event says neither who gave the command, a login, nor which device
//!   it came from, which is wiring.
//!
//! The name of the run and what is said about the certificates are in
//! [`ResultContent`], since they may change without the result.

use std::collections::HashMap;

use super::ResultContent;
use crate::results::{RaceResult, ResultDriver, ResultDuelSide, ResultEntry};
use crate::uuids::Uuid;

/// What an id in a saved result names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Named {
    Driver,
    Car,
    Team,
}

/// Replaces every id of a driver, a car and a team in `result` by what
/// `map` answers for it.
pub fn map_ids(result: &mut RaceResult, map: &mut impl FnMut(Named, i64) -> i64) {
    fn driver_id(driver: &mut ResultDriver, map: &mut impl FnMut(Named, i64) -> i64) {
        driver.id = map(Named::Driver, driver.id);
    }
    fn entry_ids(entry: &mut ResultEntry, map: &mut impl FnMut(Named, i64) -> i64) {
        for driver in entry.driver.iter_mut().chain(&mut entry.drivers) {
            driver_id(driver, map);
        }
        for change in &mut entry.driver_changes {
            change.driver = map(Named::Driver, change.driver);
        }
        for driver in &mut entry.lap_drivers {
            *driver = map(Named::Driver, *driver);
        }
        let of_runs = entry.runs.iter_mut().filter_map(|run| run.car.as_mut());
        for car in entry.car.iter_mut().chain(of_runs) {
            car.id = map(Named::Car, car.id);
        }
        if let Some(id) = entry.team.as_mut().and_then(|team| team.id.as_mut()) {
            *id = map(Named::Team, *id);
        }
    }
    for entry in result.entries.iter_mut().chain(&mut result.standings_after) {
        entry_ids(entry, map);
    }
    for driver in result.events.iter_mut().filter_map(|e| e.driver.as_mut()) {
        *driver = map(Named::Driver, *driver);
    }
    let penalties = result.penalties.iter_mut().map(|p| &mut p.driver);
    let corrections = result.corrections.iter_mut().map(|c| &mut c.driver);
    for driver in penalties.chain(corrections).flatten() {
        driver_id(driver, map);
    }
    let duels = result.bracket.iter_mut().flat_map(|b| &mut b.duels);
    for side in duels.flat_map(|duel| &mut duel.sides) {
        if let ResultDuelSide::Entrant { driver, .. } = side {
            *driver = map(Named::Driver, *driver);
        }
    }
}

/// Who the numbers of a document are: the lists of [`ResultContent`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentNames {
    pub drivers: Vec<Option<Uuid>>,
    pub cars: Vec<Option<Uuid>>,
    pub teams: Vec<Option<Uuid>>,
}

impl DocumentNames {
    fn of(&mut self, named: Named) -> &mut Vec<Option<Uuid>> {
        match named {
            Named::Driver => &mut self.drivers,
            Named::Car => &mut self.cars,
            Named::Team => &mut self.teams,
        }
    }
}

/// Makes `result`, as it is saved here, the document of a package: `uuid_of`
/// knows the drivers, cars and teams here, `track` and `race_profile` are
/// the UUIDs of its profiles.
pub fn pack(
    result: &mut RaceResult,
    uuid_of: impl Fn(Named, i64) -> Option<Uuid>,
    track: Option<Uuid>,
    race_profile: Option<Uuid>,
) -> DocumentNames {
    let names = number(result, uuid_of);
    for event in &mut result.events {
        event.by = None;
        event.device = None;
    }
    let text = |uuid: Option<Uuid>| uuid.map(|uuid| uuid.to_string()).unwrap_or_default();
    result.track.id = text(track);
    result.race_profile.id = text(race_profile);
    names
}

/// Replaces the ids in `result` by numbers from 1 on, in the order they come,
/// and answers who they are.
pub(super) fn number(
    result: &mut RaceResult,
    uuid_of: impl Fn(Named, i64) -> Option<Uuid>,
) -> DocumentNames {
    let mut names = DocumentNames::default();
    let mut numbers = HashMap::new();
    map_ids(result, &mut |named, id| {
        if id == 0 {
            return 0;
        }
        *numbers.entry((named, id)).or_insert_with(|| {
            let list = names.of(named);
            list.push(uuid_of(named, id));
            list.len() as i64
        })
    });
    names
}

/// Whether every number `result` names is one of the lists of `content`, or
/// 0.
pub fn numbers_fit(result: &RaceResult, content: &ResultContent) -> bool {
    let mut fit = true;
    let mut result = result.clone();
    map_ids(&mut result, &mut |named, number| {
        let list = match named {
            Named::Driver => &content.drivers,
            Named::Car => &content.cars,
            Named::Team => &content.teams,
        };
        fit &= usize::try_from(number).is_ok_and(|number| number <= list.len());
        number
    });
    fit
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::results::tests::sample;
    use crate::results::{
        ResultBracket, ResultCar, ResultDriverChange, ResultDuel, ResultRun, ResultTeam,
    };
    use crate::uuids::new_uuid;

    fn driver(id: i64) -> ResultDriver {
        ResultDriver {
            id,
            name: "Somebody".to_owned(),
            short_name: "SOM".to_owned(),
            birth_year: None,
        }
    }

    /// A result with an id in every place one can be: drivers from 701 on,
    /// cars from 801, teams from 901.
    fn full() -> RaceResult {
        let mut result = sample();
        let car = |id| ResultCar {
            id,
            name: "GT3".to_owned(),
        };
        for (index, entry) in result.entries.iter_mut().enumerate() {
            entry.driver = Some(driver(701 + index as i64));
            entry.car = Some(car(801));
        }
        let entry = &mut result.entries[0];
        entry.drivers = vec![driver(701), driver(710)];
        entry.lap_drivers = vec![701, 710, 0];
        entry.driver_changes = vec![ResultDriverChange {
            at_s: 1.0,
            lap: 1,
            driver: 710,
        }];
        entry.team = Some(ResultTeam {
            id: Some(901),
            name: "Blue".to_owned(),
            short_name: "BLU".to_owned(),
        });
        entry.runs = vec![ResultRun {
            run: 1,
            lane: 1,
            laps: 0,
            timed_laps: 0,
            car: Some(car(802)),
            without_car: false,
        }];
        result.standings_after = result.entries.clone();
        result.standings_after[0].driver = Some(driver(711));
        result.events[0].driver = Some(712);
        result.events[0].by = serde_json::from_value(json!({"name": "secret-login"})).ok();
        result.penalties = serde_json::from_value(json!([{
            "id": 0, "lane": 2, "driver": driver(714), "status": "active", "lap": 1,
            "at_s": 2.0, "penalty": {"kind": "time", "time_ms": 5}, "source": "race_control",
        }]))
        .unwrap();
        result.corrections = serde_json::from_value(json!([{
            "id": 0, "lane": 2, "driver": driver(715), "revoked": false, "at_s": 2.0,
            "correction": {"kind": "adjust_laps", "laps": 1},
        }]))
        .unwrap();
        result.bracket = Some(ResultBracket {
            rounds: 1,
            duels: vec![ResultDuel {
                round: 1,
                third_place: false,
                sides: vec![
                    ResultDuelSide::Entrant {
                        driver: 713,
                        seed: 1,
                        laps: 3,
                        time_s: None,
                        disqualified: false,
                    },
                    ResultDuelSide::Bye,
                ],
                heats: Vec::new(),
                winner: Some(1),
            }],
        });
        result
    }

    /// Every number of `value`.
    fn numbers(value: &Value, found: &mut Vec<i64>) {
        match value {
            Value::Number(number) => found.extend(number.as_i64()),
            Value::Array(items) => items.iter().for_each(|item| numbers(item, found)),
            Value::Object(fields) => fields.values().for_each(|item| numbers(item, found)),
            _ => {}
        }
    }

    #[test]
    fn a_document_names_everything_by_its_own_numbers() {
        let mut result = full();
        let known = new_uuid();
        let (track, race) = (new_uuid(), new_uuid());
        let uuid_of = |named, id| ((named, id) == (Named::Driver, 710)).then_some(known);
        let names = pack(&mut result, uuid_of, Some(track), Some(race));
        let mut found = Vec::new();
        numbers(&serde_json::to_value(&result).unwrap(), &mut found);
        assert!(
            !found.iter().any(|id| (700..1000).contains(id)),
            "{found:?}"
        );
        // 701, 710 and whoever else is named, each once.
        assert_eq!(names.drivers[1], Some(known));
        assert_eq!(names.drivers.iter().flatten().count(), 1);
        assert_eq!(names.cars, [None, None]);
        assert_eq!(names.teams, [None]);
        let entry = &result.entries[0];
        assert_eq!(
            entry.drivers.iter().map(|d| d.id).collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(entry.lap_drivers, [1, 2, 0], "nobody known stays so");
        assert_eq!(result.track.id, track.to_string());
        assert_eq!(result.race_profile.id, race.to_string());
        assert!(
            result
                .events
                .iter()
                .all(|e| e.by.is_none() && e.device.is_none())
        );
        assert!(!result.to_json().contains("secret-login"));
    }

    #[test]
    fn numbers_go_back_to_what_they_were_of() {
        let before = full();
        let mut result = before.clone();
        let ids = std::cell::RefCell::new(Vec::new());
        let names = pack(
            &mut result,
            |named, id| {
                ids.borrow_mut().push((named, id));
                None
            },
            None,
            None,
        );
        let content = |drivers: Vec<Option<Uuid>>| ResultContent {
            run: "run".to_owned(),
            name: None,
            certificate: None,
            drivers,
            cars: names.cars.clone(),
            teams: names.teams.clone(),
            sha256: String::new(),
        };
        assert!(numbers_fit(&result, &content(names.drivers.clone())));
        assert!(!numbers_fit(&result, &content(Vec::new())));
        let ids = ids.into_inner();
        map_ids(&mut result, &mut |named, number| {
            let mut of_kind = ids.iter().filter(|(kind, _)| *kind == named);
            match number {
                0 => 0,
                number => of_kind.nth(number as usize - 1).unwrap().1,
            }
        });
        assert_eq!(result.entries, before.entries);
        assert_eq!(result.standings_after, before.standings_after);
        assert_eq!(result.bracket, before.bracket);
        assert_eq!(result.penalties, before.penalties);
        assert_eq!(result.corrections, before.corrections);
        assert_eq!(
            (result.track.id, result.race_profile.id),
            Default::default()
        );
    }
}
