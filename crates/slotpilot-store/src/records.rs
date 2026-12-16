//! Lap records, worked out from the saved results: the fastest lap on each
//! track profile, and the best lap of each driver, car and lane there; the
//! best time of each sector of each lane, and the highest top speed of
//! each driver.
//!
//! Every counted lap of a saved run counts (practice, qualifying, races,
//! heats and mini races), as corrected; the overall result of a race in
//! heats repeats its heats and is left out, and so are disqualified
//! drivers and results imported from another installation. Deleting a result takes its laps out of the records.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::results::{ResultCar, ResultDriver, ResultHeat, ResultKind, ResultProfile, SavedResult};

/// One lap of a saved run.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct RecordLap {
    pub time_s: f64,
    /// The lane, counting from 1.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub lane: Option<usize>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub driver: Option<ResultDriver>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub car: Option<ResultCar>,
    /// The lap of the run it was, counting from 1.
    pub lap: usize,
    /// The id of the saved result it is part of.
    pub result: i64,
    pub kind: ResultKind,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub heat: Option<ResultHeat>,
    pub mini: bool,
    /// When the run began, in UTC.
    pub started_at: String,
    /// For the best time of a sector: which, counting from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub sector: Option<usize>,
    /// For a top speed: the model's own speed in metres per second, and
    /// the scale of the car to scale it up, if known. `time_s` is 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub speed_m_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(nullable = false))]
    pub scale: Option<u32>,
}

/// The records of one track profile; each list fastest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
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
    /// The best time of each sector of each lane, by lane and sector.
    pub sectors: Vec<RecordLap>,
    /// The highest top speed of each driver, highest first.
    pub top_speeds: Vec<RecordLap>,
}

/// The records of every track profile with laps in `results`, by name.
pub fn track_records(results: &[SavedResult]) -> Vec<TrackRecords> {
    let mut tracks: BTreeMap<&str, Vec<RecordLap>> = BTreeMap::new();
    let mut timing: BTreeMap<&str, (Vec<RecordLap>, Vec<RecordLap>)> = BTreeMap::new();
    let mut names: BTreeMap<&str, &ResultProfile> = BTreeMap::new();
    // Oldest first, so the first to drive a time keeps it.
    // Results of other installations count for no records here.
    let mut ordered: Vec<&SavedResult> = results.iter().filter(|saved| !saved.imported).collect();
    ordered.sort_by_key(|saved| saved.id);
    for saved in ordered {
        let track = &saved.result.track;
        names.insert(&track.id, track);
        tracks.entry(&track.id).or_default().extend(laps_of(saved));
        let (sectors, speeds) = timing.entry(&track.id).or_default();
        for record in timing_of(saved) {
            if record.speed_m_s.is_some() {
                speeds.push(record);
            } else {
                sectors.push(record);
            }
        }
    }
    let mut records: Vec<TrackRecords> = tracks
        .into_iter()
        .filter_map(|(id, laps)| {
            let fastest = best(laps.iter(), |_| Some(())).into_iter().next()?;
            let (sectors, speeds) = timing.remove(id).unwrap_or_default();
            let mut sectors = best(sectors.iter(), |lap| Some((lap.lane, lap.sector)));
            sectors.sort_by_key(|lap| (lap.lane, lap.sector));
            Some(TrackRecords {
                track: names[id].clone(),
                fastest,
                drivers: best(laps.iter(), |lap| lap.driver.as_ref().map(|d| d.id)),
                cars: best(laps.iter(), |lap| lap.car.as_ref().map(|c| c.id)),
                lanes: best(laps.iter(), |lap| lap.lane),
                sectors,
                top_speeds: fastest_speeds(speeds.iter()),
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
        .filter(|saved| !saved.imported && saved.result.track.id == track)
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
                    driver: entry.lap_driver(index).cloned(),
                    car: entry.car.clone(),
                    lap: index + 1,
                    result: saved.id.0,
                    kind: result.kind,
                    heat: result.heat,
                    mini: result.mini,
                    started_at: result.started_at.clone(),
                    sector: None,
                    speed_m_s: None,
                    scale: None,
                })
        })
}

/// Every sector time and top speed of `saved` that counts for records.
fn timing_of(saved: &SavedResult) -> impl Iterator<Item = RecordLap> + '_ {
    let result = &saved.result;
    let counts = result.kind != ResultKind::Meeting;
    result
        .entries
        .iter()
        .filter(move |entry| counts && !entry.disqualified)
        .flat_map(move |entry| {
            entry.lap_timing.iter().flat_map(move |lap| {
                let record = move |time_s: f64| RecordLap {
                    time_s,
                    lane: entry.lane,
                    driver: entry.driver_of_driven_lap(lap.lap).cloned(),
                    car: entry.car.clone(),
                    lap: lap.lap,
                    result: saved.id.0,
                    kind: result.kind,
                    heat: result.heat,
                    mini: result.mini,
                    started_at: result.started_at.clone(),
                    sector: None,
                    speed_m_s: None,
                    scale: entry.scale,
                };
                let sectors = lap
                    .sectors_s
                    .iter()
                    .enumerate()
                    .filter_map(|(index, time)| time.map(|time| (index + 1, time)))
                    .filter(|(_, time)| time.is_finite() && *time > 0.0)
                    .map(move |(sector, time)| RecordLap {
                        sector: Some(sector),
                        ..record(time)
                    });
                let speed = lap
                    .top_speed_m_s
                    .filter(|speed| speed.is_finite() && *speed > 0.0)
                    .map(|speed| RecordLap {
                        speed_m_s: Some(speed),
                        ..record(0.0)
                    });
                sectors.chain(speed)
            })
        })
}

/// The highest top speed of each driver, highest first; of equal speeds
/// the first keeps it.
fn fastest_speeds<'a>(speeds: impl Iterator<Item = &'a RecordLap>) -> Vec<RecordLap> {
    let mut best: BTreeMap<i64, &RecordLap> = BTreeMap::new();
    for record in speeds {
        let Some(driver) = record.driver.as_ref().map(|d| d.id) else {
            continue;
        };
        match best.get(&driver) {
            Some(held) if held.speed_m_s >= record.speed_m_s => {}
            _ => {
                best.insert(driver, record);
            }
        }
    }
    let mut list: Vec<RecordLap> = best.into_values().cloned().collect();
    list.sort_by(|a, b| {
        b.speed_m_s
            .unwrap_or(0.0)
            .total_cmp(&a.speed_m_s.unwrap_or(0.0))
    });
    list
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
            certificate: None,
            imported: false,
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
    fn imported_results_count_for_no_records() {
        let mut imported = saved(2, run("home", &[3.0], &[]));
        imported.imported = true;
        let results = [saved(1, run("home", &[4.0], &[])), imported];
        assert_eq!(track_record(&results, "home"), Some(4.0));
        let records = track_records(&results);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].fastest.time_s, 4.0);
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
    fn a_team_lap_counts_for_the_driver_who_completed_it() {
        let mut result = run("home", &[4.1, 3.8, 4.0], &[]);
        let bea = ResultDriver {
            id: 8,
            name: "Bea".to_owned(),
            short_name: "BEA".to_owned(),
        };
        let entry = &mut result.entries[0];
        entry.drivers = vec![entry.driver.clone().unwrap(), bea];
        entry.driver_changes = vec![crate::results::ResultDriverChange {
            at_s: 5.0,
            lap: 2,
            driver: 8,
        }];
        entry.lap_drivers = vec![7, 8, 8];
        entry.lap_timing = vec![
            crate::results::ResultLapTiming {
                lap: 1,
                sectors_s: Vec::new(),
                top_speed_m_s: Some(4.0),
            },
            crate::results::ResultLapTiming {
                lap: 2,
                sectors_s: Vec::new(),
                top_speed_m_s: Some(5.0),
            },
        ];
        let home = &track_records(&[saved(1, result)])[0];
        let drivers: Vec<_> = home
            .drivers
            .iter()
            .map(|lap| (lap.driver.as_ref().unwrap().id, lap.time_s))
            .collect();
        assert_eq!(drivers, [(8, 3.8), (7, 4.1)]);
        let speeds: Vec<_> = home
            .top_speeds
            .iter()
            .map(|lap| (lap.driver.as_ref().unwrap().id, lap.speed_m_s))
            .collect();
        assert_eq!(speeds, [(8, Some(5.0)), (7, Some(4.0))]);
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

    #[test]
    fn each_sector_of_each_lane_has_its_best_time_and_each_driver_a_top_speed() {
        use crate::results::ResultLapTiming;
        let timed = |sectors: Vec<Option<f64>>, speed: Option<f64>| ResultLapTiming {
            lap: 2,
            sectors_s: sectors,
            top_speed_m_s: speed,
        };
        let mut first = run("home", &[4.0, 4.1], &[4.5]);
        first.entries[0].lap_timing = vec![timed(vec![Some(1.5), Some(2.5)], Some(4.0))];
        first.entries[0].scale = Some(32);
        first.entries[1].lap_timing = vec![timed(vec![Some(2.0)], Some(9.0))];
        let mut second = run("home", &[4.0], &[]);
        second.entries[0].lap_timing = vec![timed(vec![Some(1.4), None], Some(4.5))];
        // Disqualified: no records.
        let mut third = run("home", &[4.0], &[]);
        third.entries[0].disqualified = true;
        third.entries[0].lap_timing = vec![timed(vec![Some(0.5)], Some(20.0))];
        let results = [saved(1, first), saved(2, second), saved(3, third)];
        let home = &track_records(&results)[0];
        let sectors: Vec<_> = home
            .sectors
            .iter()
            .map(|lap| (lap.lane, lap.sector, lap.time_s, lap.result))
            .collect();
        assert_eq!(
            sectors,
            [
                (Some(1), Some(1), 2.0, 1),
                (Some(2), Some(1), 1.4, 2),
                (Some(2), Some(2), 2.5, 1)
            ]
        );
        // Lane 1 has no driver, so no top speed of a driver.
        let speeds: Vec<_> = home
            .top_speeds
            .iter()
            .map(|lap| {
                (
                    lap.driver.as_ref().unwrap().id,
                    lap.speed_m_s,
                    lap.result,
                    lap.lap,
                )
            })
            .collect();
        assert_eq!(speeds, [(7, Some(4.5), 2, 2)]);
        let json = serde_json::to_value(&home.sectors[0]).unwrap();
        assert_eq!(json["sector"], 1);
        assert!(json.get("speed_m_s").is_none());
        assert_eq!(home.fastest.sector, None);
    }
}
