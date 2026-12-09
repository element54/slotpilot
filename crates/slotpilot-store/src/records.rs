//! Lap records, worked out from the saved results: the fastest lap on each
//! track profile, and the best lap of each driver, car and lane there.
//!
//! Every counted lap of a saved run counts (practice, qualifying, races,
//! heats and mini races), as corrected; the overall result of a race in
//! heats repeats its heats and is left out, and so are disqualified
//! drivers. Deleting a result takes its laps out of the records.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::results::{ResultCar, ResultDriver, ResultHeat, ResultKind, ResultProfile, SavedResult};

/// One lap of a saved run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecordLap {
    pub time_s: f64,
    /// The lane, counting from 1.
    pub lane: Option<usize>,
    pub driver: Option<ResultDriver>,
    pub car: Option<ResultCar>,
    /// The lap of the run it was, counting from 1.
    pub lap: usize,
    /// The id of the saved result it is part of.
    pub result: i64,
    pub kind: ResultKind,
    pub heat: Option<ResultHeat>,
    pub mini: bool,
    /// When the run began, in UTC.
    pub started_at: String,
}

/// The records of one track profile; each list fastest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrackRecords {
    /// The track profile as the newest result names it.
    pub track: ResultProfile,
    /// The track record: the fastest lap of all.
    pub fastest: RecordLap,
    /// The best lap of each driver.
    pub drivers: Vec<RecordLap>,
    /// The best lap of each car.
    pub cars: Vec<RecordLap>,
    /// The best lap on each lane.
    pub lanes: Vec<RecordLap>,
}

/// The records of every track profile with laps in `results`, by name.
pub fn track_records(results: &[SavedResult]) -> Vec<TrackRecords> {
    let mut tracks: BTreeMap<&str, Vec<RecordLap>> = BTreeMap::new();
    let mut names: BTreeMap<&str, &ResultProfile> = BTreeMap::new();
    // Oldest first, so the first to drive a time keeps it.
    let mut ordered: Vec<&SavedResult> = results.iter().collect();
    ordered.sort_by_key(|saved| saved.id);
    for saved in ordered {
        let track = &saved.result.track;
        names.insert(&track.id, track);
        tracks.entry(&track.id).or_default().extend(laps_of(saved));
    }
    let mut records: Vec<TrackRecords> = tracks
        .into_iter()
        .filter_map(|(id, laps)| {
            let fastest = best(laps.iter(), |_| Some(())).into_iter().next()?;
            Some(TrackRecords {
                track: names[id].clone(),
                fastest,
                drivers: best(laps.iter(), |lap| lap.driver.as_ref().map(|d| d.id)),
                cars: best(laps.iter(), |lap| lap.car.as_ref().map(|c| c.id)),
                lanes: best(laps.iter(), |lap| lap.lane),
            })
        })
        .collect();
    records.sort_by(|a, b| {
        a.track
            .name
            .cmp(&b.track.name)
            .then(a.track.id.cmp(&b.track.id))
    });
    records
}

/// The fastest lap on the track profile `track` in `results`, in seconds.
pub fn track_record(results: &[SavedResult], track: &str) -> Option<f64> {
    results
        .iter()
        .filter(|saved| saved.result.track.id == track)
        .flat_map(laps_of)
        .map(|lap| lap.time_s)
        .min_by(f64::total_cmp)
}

/// Every lap of `saved` that counts for records.
fn laps_of(saved: &SavedResult) -> impl Iterator<Item = RecordLap> + '_ {
    let result = &saved.result;
    let counts = result.kind != ResultKind::Meeting;
    result
        .entries
        .iter()
        .filter(move |entry| counts && !entry.disqualified)
        .flat_map(move |entry| {
            entry
                .lap_times_s
                .iter()
                .enumerate()
                .filter(|(_, time)| time.is_finite() && **time > 0.0)
                .map(move |(index, time)| RecordLap {
                    time_s: *time,
                    lane: entry.lane,
                    driver: entry.driver.clone(),
                    car: entry.car.clone(),
                    lap: index + 1,
                    result: saved.id.0,
                    kind: result.kind,
                    heat: result.heat,
                    mini: result.mini,
                    started_at: result.started_at.clone(),
                })
        })
}

/// The fastest lap for each key that `key` gives, fastest first; laps
/// without a key are left out. Of equal times the first keeps it.
fn best<'a, K: Ord>(
    laps: impl Iterator<Item = &'a RecordLap>,
    key: impl Fn(&RecordLap) -> Option<K>,
) -> Vec<RecordLap> {
    let mut best: BTreeMap<K, &RecordLap> = BTreeMap::new();
    for lap in laps {
        let Some(key) = key(lap) else { continue };
        match best.get(&key) {
            Some(held) if held.time_s <= lap.time_s => {}
            _ => {
                best.insert(key, lap);
            }
        }
    }
    let mut list: Vec<RecordLap> = best.into_values().cloned().collect();
    list.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::tests::sample;
    use crate::results::{RaceResult, ResultId};

    fn saved(id: i64, result: RaceResult) -> SavedResult {
        SavedResult {
            id: ResultId(id),
            run: format!("run-{id}"),
            result,
        }
    }

    /// The sample on `track` with Anna's laps `laps` on lane 2 and laps of
    /// nobody's on lane 1.
    fn run(track: &str, laps: &[f64], other: &[f64]) -> RaceResult {
        let mut result = sample();
        result.track = ResultProfile {
            id: track.to_owned(),
            name: track.to_uppercase(),
        };
        result.entries[0].lap_times_s = laps.to_vec();
        result.entries[1].lap_times_s = other.to_vec();
        result
    }

    #[test]
    fn the_fastest_lap_of_all_is_the_track_record() {
        let results = [
            saved(1, run("home", &[4.1, 4.0], &[4.5])),
            saved(2, run("home", &[3.95, 4.2], &[4.4])),
            saved(3, run("club", &[3.0], &[])),
        ];
        let records = track_records(&results);
        assert_eq!(
            records
                .iter()
                .map(|r| r.track.id.as_str())
                .collect::<Vec<_>>(),
            ["club", "home"]
        );
        let home = &records[1];
        assert_eq!(home.fastest.time_s, 3.95);
        assert_eq!(home.fastest.result, 2);
        assert_eq!(home.fastest.lap, 1);
        assert_eq!(home.fastest.lane, Some(2));
        assert_eq!(home.fastest.driver.as_ref().map(|d| d.id), Some(7));
        assert_eq!(track_record(&results, "home"), Some(3.95));
        assert_eq!(track_record(&results, "club"), Some(3.0));
        assert_eq!(track_record(&results, "elsewhere"), None);
    }

    #[test]
    fn each_driver_car_and_lane_has_its_best_lap() {
        let mut second = run("home", &[3.9], &[4.2]);
        second.entries[1].driver = Some(ResultDriver {
            id: 8,
            name: "Bert".to_owned(),
            short_name: "BER".to_owned(),
        });
        let results = [saved(1, run("home", &[4.1, 4.0], &[4.5])), saved(2, second)];
        let home = &track_records(&results)[0];
        let drivers: Vec<_> = home
            .drivers
            .iter()
            .map(|lap| (lap.driver.as_ref().unwrap().id, lap.time_s))
            .collect();
        assert_eq!(drivers, [(7, 3.9), (8, 4.2)]);
        // Only Anna drove a car.
        let cars: Vec<_> = home.cars.iter().map(|lap| lap.time_s).collect();
        assert_eq!(cars, [3.9]);
        let lanes: Vec<_> = home
            .lanes
            .iter()
            .map(|lap| (lap.lane, lap.time_s))
            .collect();
        assert_eq!(lanes, [(Some(2), 3.9), (Some(1), 4.2)]);
    }

    #[test]
    fn an_equal_time_leaves_the_record_with_whoever_drove_it_first() {
        let results = [
            saved(2, run("home", &[4.0], &[])),
            saved(1, run("home", &[4.0], &[])),
        ];
        assert_eq!(track_records(&results)[0].fastest.result, 1);
    }

    #[test]
    fn overall_results_and_disqualified_drivers_do_not_count() {
        let mut overall = run("home", &[1.0], &[]);
        overall.kind = ResultKind::Meeting;
        let mut disqualified = run("home", &[2.0], &[]);
        disqualified.entries[0].disqualified = true;
        let results = [
            saved(1, overall),
            saved(2, disqualified),
            saved(3, run("home", &[4.0], &[])),
        ];
        assert_eq!(track_records(&results)[0].fastest.time_s, 4.0);
        assert_eq!(track_record(&results, "home"), Some(4.0));
    }

    #[test]
    fn a_track_without_laps_has_no_records() {
        let results = [saved(1, run("home", &[], &[]))];
        assert!(track_records(&results).is_empty());
        assert_eq!(track_record(&results, "home"), None);
    }

    #[test]
    fn records_name_the_run_they_were_driven_in() {
        let mut mini = run("home", &[3.5], &[]);
        mini.mini = true;
        mini.kind = ResultKind::Race;
        let lap = track_records(&[saved(4, mini)])[0].fastest.clone();
        assert!(lap.mini);
        assert_eq!(lap.kind, ResultKind::Race);
        assert_eq!(lap.started_at, "2026-12-06T14:00:00Z");
        let json = serde_json::to_value(&lap).unwrap();
        assert_eq!(json["result"], 4);
        assert_eq!(json["kind"], "race");
    }
}
