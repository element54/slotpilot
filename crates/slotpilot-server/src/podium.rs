//! The winner screen's classification: a run's result as the race views
//! show it once the run is over.

use slotpilot_store::{RaceResult, ResultDriver, ResultRanking};

use crate::protocol::{
    CarRef, DriverRef, PodiumDto, PodiumEntryDto, PodiumRanking, RecordBeatenDto, TeamRef,
};

/// The race views' parts of a classification, known from the run: the
/// drivers (photos and melodies included), the cars and the teams.
pub struct Known<'a> {
    pub drivers: &'a [DriverRef],
    pub cars: &'a [CarRef],
    pub teams: &'a [TeamRef],
}

/// The driver of a saved result as the race views show them: from `known`
/// if there, but with the year of birth the result has, or none.
pub fn known_driver(known: &[DriverRef], driver: &ResultDriver) -> DriverRef {
    match known.iter().find(|known| known.id == driver.id) {
        Some(known) => DriverRef {
            birth_year: driver.birth_year,
            ..known.clone()
        },
        None => DriverRef::of_result(driver),
    }
}

/// The classification of `result`, with the drivers as the race views
/// show them taken from `known` by id, and so the cars and the teams'
/// melodies.
pub fn podium(
    ranking: PodiumRanking,
    result: &RaceResult,
    known: Known,
    track_record: Option<RecordBeatenDto>,
) -> PodiumDto {
    let Known {
        drivers,
        cars,
        teams,
    } = known;
    let entries = result
        .entries
        .iter()
        .map(|entry| {
            let driver = entry
                .driver
                .as_ref()
                .map(|driver| known_driver(drivers, driver));
            // A team without a melody of its own has none, not its
            // starting driver's.
            let melody = match &entry.team {
                Some(team) => team
                    .id
                    .and_then(|id| teams.iter().find(|known| known.id == Some(id)))
                    .and_then(|known| known.melody.clone()),
                None => driver.as_ref().and_then(|driver| driver.melody.clone()),
            };
            (entry, driver, melody)
        })
        .map(|(entry, driver, melody)| PodiumEntryDto {
            position: entry.position,
            lane: entry.lane.map(|lane| lane - 1),
            driver,
            team: entry.shown_team_name(),
            melody,
            car: entry.car.as_ref().map(|car| {
                cars.iter()
                    .find(|known| known.id == car.id)
                    .cloned()
                    .unwrap_or_else(|| CarRef {
                        id: car.id,
                        name: car.name.clone(),
                        scale: entry.scale,
                        photo: None,
                    })
            }),
            laps: entry.laps,
            time_ms: entry.time_s.map(millis),
            best_lap_ms: entry.best_lap_s.map(millis),
            disqualified: entry.disqualified,
            metre_lap: entry.metre_lap,
            // A replay of an imported result sets it.
            driver_unknown: false,
        })
        .collect();
    // A consistency race places by the spread, so no gap applies.
    let ranking = match (ranking, result.ranking) {
        (PodiumRanking::Race, ResultRanking::Consistency) => PodiumRanking::Consistency,
        (ranking, _) => ranking,
    };
    PodiumDto {
        ranking,
        entries,
        track_record,
        series: None,
    }
}

fn millis(seconds: f64) -> u64 {
    (seconds * 1_000.0).round() as u64
}

#[cfg(test)]
mod tests {
    use slotpilot_store::{ResultCar, ResultEntry, ResultKind, ResultProfile, ResultTeam};

    use super::*;

    fn entry(position: usize, lane: Option<usize>, driver: Option<i64>) -> ResultEntry {
        ResultEntry {
            runs: Vec::new(),
            reaction_s: None,
            start_gap_s: None,
            metre_lap: None,
            levels: None,
            shared_place: None,
            knocked_out: None,
            tires: None,
            position,
            lane,
            driver: driver.map(|id| ResultDriver {
                id,
                name: format!("Saved {id}"),
                short_name: "SAV".into(),
                birth_year: None,
            }),
            car: None,
            laps: 3,
            time_s: Some(12.3456),
            best_lap_s: Some(3.9),
            penalty_s: 0.0,
            finished: true,
            heats: None,
            lap_times_s: Vec::new(),
            timed_laps: Vec::new(),
            laps_off_pace: Vec::new(),
            named_best_lap_s: None,
            untimed_laps: 0,
            laps_deducted: 0,
            disqualified: position == 3,
            lap_timing: Vec::new(),
            scale: None,
            pit_stops: Vec::new(),
            team: None,
            drivers: Vec::new(),
            driver_changes: Vec::new(),
            lap_drivers: Vec::new(),
        }
    }

    fn result(entries: Vec<ResultEntry>) -> RaceResult {
        RaceResult {
            gauges: None,
            metre_lap_end: false,
            marks_per_lap: None,
            bracket: None,
            rain: Vec::new(),
            format: "slotpilot.result".into(),
            version: 1,
            kind: ResultKind::Race,
            heat: None,
            started_at: String::new(),
            ended_at: String::new(),
            track: ResultProfile {
                id: "a".into(),
                name: "A".into(),
            },
            race_profile: ResultProfile {
                id: "r".into(),
                name: "R".into(),
            },
            mini: false,
            length: None,
            entries,
            events: Vec::new(),
            penalties: Vec::new(),
            corrections: Vec::new(),
            standings_after: Vec::new(),
            ranking: Default::default(),
        }
    }

    #[test]
    fn a_consistency_race_is_ranked_as_one() {
        let known = || Known {
            drivers: &[],
            cars: &[],
            teams: &[],
        };
        let mut race = result(vec![entry(1, Some(1), Some(7))]);
        race.ranking = ResultRanking::Consistency;
        let podium = podium(PodiumRanking::Race, &race, known(), None);
        assert_eq!(podium.ranking, PodiumRanking::Consistency);
        race.ranking = ResultRanking::Distance;
        let podium = super::podium(PodiumRanking::Race, &race, known(), None);
        assert_eq!(podium.ranking, PodiumRanking::Race);
    }

    #[test]
    fn takes_the_drivers_with_their_photos_and_counts_lanes_from_zero() {
        let known = DriverRef {
            photo: Some("/api/drivers/7/photo?v=1".into()),
            ..DriverRef::named(7, "Jonas", "JON")
        };
        let podium = podium(
            PodiumRanking::Race,
            &result(vec![
                entry(1, Some(2), Some(7)),
                entry(2, Some(1), Some(8)),
                entry(3, None, None),
            ]),
            Known {
                drivers: std::slice::from_ref(&known),
                cars: &[],
                teams: &[],
            },
            None,
        );
        let first = &podium.entries[0];
        assert_eq!(first.lane, Some(1));
        assert_eq!(first.driver, Some(known));
        assert_eq!(first.time_ms, Some(12_346));
        assert_eq!(first.best_lap_ms, Some(3_900));
        // A driver no longer known keeps the saved name, without a photo.
        let second = podium.entries[1].driver.as_ref().unwrap();
        assert_eq!((second.name.as_str(), &second.photo), ("Saved 8", &None));
        assert_eq!(podium.entries[2].lane, None);
        assert!(podium.entries[2].disqualified);
    }

    #[test]
    fn takes_the_cars_with_their_images() {
        let known = CarRef {
            id: 3,
            name: "GT3".into(),
            scale: Some(24),
            photo: Some("/api/cars/3/photo?v=1".into()),
        };
        let with_car = |position, id| ResultEntry {
            reaction_s: None,
            start_gap_s: None,
            metre_lap: None,
            car: Some(ResultCar {
                id,
                name: format!("Saved {id}"),
            }),
            scale: Some(32),
            ..entry(position, Some(position), None)
        };
        let podium = podium(
            PodiumRanking::Race,
            &result(vec![with_car(1, 3), with_car(2, 4), entry(3, None, None)]),
            Known {
                drivers: &[],
                cars: std::slice::from_ref(&known),
                teams: &[],
            },
            None,
        );
        assert_eq!(podium.entries[0].car, Some(known));
        // A car no longer known keeps the saved name, without an image.
        let second = podium.entries[1].car.as_ref().unwrap();
        assert_eq!((second.name.as_str(), &second.photo), ("Saved 4", &None));
        assert_eq!(podium.entries[2].car, None);
    }

    #[test]
    fn each_entry_has_its_drivers_melody_or_its_teams() {
        let melody = |path: &str| Some(format!("/api/{path}/melody?v=1"));
        let drivers = [7, 8, 9].map(|id| DriverRef {
            melody: melody(&format!("drivers/{id}")),
            ..DriverRef::named(id, "Jonas", "JON")
        });
        let saved = |id: i64, melody: Option<String>| TeamRef {
            id: Some(id),
            name: "Team".into(),
            short_name: "TEA".into(),
            spoken_name: None,
            melody,
        };
        let teams = [saved(1, melody("teams/1")), saved(2, None)];
        let team = |id: Option<i64>| {
            Some(ResultTeam {
                id,
                name: "Team".into(),
                short_name: "TEA".into(),
            })
        };
        let podium = podium(
            PodiumRanking::Race,
            &result(vec![
                entry(1, Some(1), Some(7)),
                ResultEntry {
                    team: team(Some(1)),
                    ..entry(2, Some(2), Some(8))
                },
                ResultEntry {
                    team: team(Some(2)),
                    ..entry(3, Some(3), Some(9))
                },
                ResultEntry {
                    team: team(None),
                    ..entry(4, Some(4), Some(7))
                },
                entry(5, Some(5), Some(6)),
            ]),
            Known {
                drivers: &drivers,
                cars: &[],
                teams: &teams,
            },
            None,
        );
        let melodies: Vec<_> = podium.entries.iter().map(|e| e.melody.clone()).collect();
        assert_eq!(
            melodies,
            [melody("drivers/7"), melody("teams/1"), None, None, None],
            "a team without one has none, a driver no longer known none"
        );
    }

    #[test]
    fn years_of_birth_are_those_of_the_result() {
        // Known by now, and shown in the run under way: not in this result.
        let known = DriverRef {
            birth_year: Some(1987),
            known_year: Some(1987),
            ..DriverRef::named(7, "Jonas", "JON")
        };
        let shown = |saved: ResultDriver| known_driver(std::slice::from_ref(&known), &saved);
        let saved = |id, birth_year| ResultDriver {
            id,
            name: "Jonas".into(),
            short_name: "JON".into(),
            birth_year,
        };
        assert_eq!(shown(saved(7, None)).birth_year, None);
        assert_eq!(shown(saved(7, Some(1988))).birth_year, Some(1988));
        assert_eq!(shown(saved(8, Some(1990))).birth_year, Some(1990));
    }
}
