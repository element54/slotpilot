//! The winner screen's classification: a run's result as the race views
//! show it once the run is over.

use slotpilot_store::RaceResult;

use crate::protocol::{
    CarRef, DriverRef, PodiumDto, PodiumEntryDto, PodiumRanking, RecordBeatenDto,
};

/// The classification of `result`, with the drivers as the race views
/// show them (photos included) taken from `drivers` by id, the cars from
/// `cars`.
pub fn podium(
    ranking: PodiumRanking,
    result: &RaceResult,
    drivers: &[DriverRef],
    cars: &[CarRef],
    track_record: Option<RecordBeatenDto>,
) -> PodiumDto {
    let entries = result
        .entries
        .iter()
        .map(|entry| PodiumEntryDto {
            position: entry.position,
            lane: entry.lane.map(|lane| lane - 1),
            driver: entry.driver.as_ref().map(|driver| {
                drivers
                    .iter()
                    .find(|known| known.id == driver.id)
                    .cloned()
                    .unwrap_or_else(|| DriverRef {
                        id: driver.id,
                        name: driver.name.clone(),
                        short_name: driver.short_name.clone(),
                        spoken_name: None,
                        photo: None,
                    })
            }),
            team: entry.team.as_ref().map(|team| team.name.clone()),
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
        })
        .collect();
    PodiumDto {
        ranking,
        entries,
        track_record,
    }
}

fn millis(seconds: f64) -> u64 {
    (seconds * 1_000.0).round() as u64
}

#[cfg(test)]
mod tests {
    use slotpilot_store::{ResultCar, ResultDriver, ResultEntry, ResultKind, ResultProfile};

    use super::*;

    fn entry(position: usize, lane: Option<usize>, driver: Option<i64>) -> ResultEntry {
        ResultEntry {
            position,
            lane,
            driver: driver.map(|id| ResultDriver {
                id,
                name: format!("Saved {id}"),
                short_name: "SAV".into(),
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
        }
    }

    #[test]
    fn takes_the_drivers_with_their_photos_and_counts_lanes_from_zero() {
        let known = DriverRef {
            id: 7,
            name: "Jonas".into(),
            short_name: "JON".into(),
            spoken_name: None,
            photo: Some("/api/drivers/7/photo?v=1".into()),
        };
        let podium = podium(
            PodiumRanking::Race,
            &result(vec![
                entry(1, Some(2), Some(7)),
                entry(2, Some(1), Some(8)),
                entry(3, None, None),
            ]),
            std::slice::from_ref(&known),
            &[],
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
            &[],
            std::slice::from_ref(&known),
            None,
        );
        assert_eq!(podium.entries[0].car, Some(known));
        // A car no longer known keeps the saved name, without an image.
        let second = podium.entries[1].car.as_ref().unwrap();
        assert_eq!((second.name.as_str(), &second.photo), ("Saved 4", &None));
        assert_eq!(podium.entries[2].car, None);
    }
}
