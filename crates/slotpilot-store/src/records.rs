//! Lap records, worked out from the saved results: the fastest lap on each
//! track profile, and the best lap of each driver, car and lane there; the
//! best time of each sector of each lane, and the highest top speed of
//! each driver.
//!
//! Every counted lap of a saved run counts (practice, qualifying, races,
//! heats and mini races), as corrected; the overall result of a race in
//! heats repeats its heats and is left out, and so are disqualified
//! drivers and results imported from another installation. Results of the
//! past, taken over from another race program, count if they are to, from
//! the shortest credible lap time on ([`crate::results::Past`]), also with
//! a best lap they only name. Deleting a result takes its laps out of the
//! records.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::result_track::ResultTrack;
use crate::results::{
    ResultCar, ResultDriver, ResultEntry, ResultHeat, ResultKind, ResultProfile, SavedResult,
    in_driving_order,
};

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
    /// The lap of the run it was, counting from 1; `null` if not known, as
    /// of a best lap that a result taken over from another race program
    /// names without its lap times.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub lap: Option<usize>,
    /// The id of the saved result it is part of.
    pub result: i64,
    pub kind: ResultKind,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub heat: Option<ResultHeat>,
    pub mini: bool,
    /// When the run began, in UTC.
    pub started_at: String,
    /// The name race control gave the run, if any.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub name: Option<String>,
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
    let mut names: BTreeMap<&str, &ResultTrack> = BTreeMap::new();
    // Oldest first, so the first to drive a time keeps it.
    // Results of other installations count for no records here.
    let mut ordered: Vec<&SavedResult> = results
        .iter()
        .filter(|saved| saved.records_from_s().is_some())
        .collect();
    in_driving_order(&mut ordered);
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
                track: names[id].clone().into(),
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
        .filter(|saved| saved.result.track.id == track)
        .flat_map(laps_of)
        .map(|lap| lap.time_s)
        .min_by(f64::total_cmp)
}

/// A saved lap to drive against, as the race views' ghost does: its time
/// and, where timing points timed it, its sector times.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct GhostLap {
    /// The lap time in ms, as corrected.
    pub time_ms: u64,
    /// The lap's sector times in ms by sector (sector 1 first, the last
    /// ending at start/finish); `null` for a sector not timed. Empty
    /// when none was timed or the lap's time was corrected since.
    pub sectors_ms: Vec<Option<u64>>,
    /// Who drove it.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub driver: Option<ResultDriver>,
    /// The id of the saved result it is part of.
    pub result: i64,
    /// The lap of the run it was, counting from 1; `null` if not known, as
    /// of a best lap that a result taken over from another race program
    /// names without its lap times.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub lap: Option<usize>,
}

/// The laps to drive against on one track profile, as the records count
/// them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct GhostLaps {
    /// The track record; `null` without a saved lap.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub record: Option<GhostLap>,
    /// The best lap of each driver, fastest first.
    pub drivers: Vec<GhostLap>,
}

/// The laps to drive against on every track profile with laps in
/// `results`, by its id: the track record and each driver's best lap, as
/// [`track_records`] finds them, with their sector times.
pub fn ghost_laps(results: &[SavedResult]) -> BTreeMap<String, GhostLaps> {
    type Found<'a> = (Lap<'a>, &'a SavedResult, &'a ResultEntry);
    let mut ordered: Vec<&SavedResult> = results
        .iter()
        .filter(|saved| saved.records_from_s().is_some())
        .collect();
    in_driving_order(&mut ordered);
    let mut fastest: BTreeMap<&str, Found> = BTreeMap::new();
    let mut drivers: BTreeMap<(&str, i64), Found> = BTreeMap::new();
    for saved in ordered {
        let result = &saved.result;
        if result.kind == ResultKind::Meeting {
            continue;
        }
        let track = result.track.id.as_str();
        let from = saved.records_from_s().unwrap_or(f64::INFINITY);
        for entry in result.entries.iter().filter(|entry| !entry.disqualified) {
            for lap in laps_in(saved, entry, from) {
                let found = (lap, saved, entry);
                let beats = |held: &Found| lap.time_s < held.0.time_s;
                // Of equal times the older keeps it.
                if fastest.get(track).is_none_or(beats) {
                    fastest.insert(track, found);
                }
                if let Some(driver) = lap.driver {
                    let key = (track, driver.id);
                    if drivers.get(&key).is_none_or(beats) {
                        drivers.insert(key, found);
                    }
                }
            }
        }
    }
    let ghost = |(lap, saved, entry): Found| GhostLap {
        time_ms: millis(lap.time_s),
        sectors_ms: lap
            .index
            .and_then(|index| driven_lap(entry, index))
            .and_then(|lap| entry.lap_timing.iter().find(|timing| timing.lap == lap))
            .map(|timing| {
                timing
                    .sectors_s
                    .iter()
                    .map(|sector| sector.filter(|s| s.is_finite() && *s > 0.0).map(millis))
                    .collect()
            })
            .unwrap_or_default(),
        driver: lap.driver.cloned(),
        result: saved.id.0,
        lap: lap.index.map(|index| index + 1),
    };
    let mut laps: BTreeMap<String, GhostLaps> = BTreeMap::new();
    for (track, found) in fastest {
        laps.entry(track.to_owned()).or_default().record = Some(ghost(found));
    }
    for ((track, _), found) in drivers {
        laps.entry(track.to_owned())
            .or_default()
            .drivers
            .push(ghost(found));
    }
    for track in laps.values_mut() {
        track.drivers.sort_by_key(|lap| lap.time_ms);
    }
    laps
}

fn millis(seconds: f64) -> u64 {
    (seconds * 1_000.0).round() as u64
}

/// Which lap as driven (from 1, as sector times count them) lap `index`
/// (from 0) of `lap_times_s` is: the same lap where the run kept no laps as
/// timed (practice) or it has the same time there, else the first timed
/// lap of its time; `None` for a time that corrections made.
fn driven_lap(entry: &ResultEntry, index: usize) -> Option<usize> {
    if entry.timed_laps.is_empty() {
        return Some(index + 1);
    }
    let time = *entry.lap_times_s.get(index)?;
    if entry
        .timed_laps
        .get(index)
        .is_some_and(|lap| lap.time_s == time)
    {
        return Some(index + 1);
    }
    entry
        .timed_laps
        .iter()
        .position(|lap| lap.time_s == time)
        .map(|position| position + 1)
}

/// A lap of an entry that counts for records.
#[derive(Clone, Copy)]
struct Lap<'a> {
    time_s: f64,
    /// Its index in `lap_times_s`; `None` for a best lap the result only
    /// names.
    index: Option<usize>,
    driver: Option<&'a ResultDriver>,
}

/// The laps of `entry` of `saved` that took `from` seconds or longer: its
/// single laps but those off pace, and a best lap it only names.
fn laps_in<'a>(
    saved: &SavedResult,
    entry: &'a ResultEntry,
    from: f64,
) -> impl Iterator<Item = Lap<'a>> + use<'a> {
    let single = entry.laps_at_pace().map(|(index, time_s)| Lap {
        time_s,
        index: Some(index),
        driver: entry.lap_driver(index),
    });
    let named = saved.named_best(entry, from).map(|(time_s, driver)| Lap {
        time_s,
        index: None,
        driver,
    });
    single
        .chain(named)
        .filter(move |lap| lap.time_s.is_finite() && lap.time_s > 0.0 && lap.time_s >= from)
}

/// Every lap of `saved` that counts for records.
fn laps_of(saved: &SavedResult) -> impl Iterator<Item = RecordLap> + '_ {
    let result = &saved.result;
    let from = saved.records_from_s();
    let counts = result.kind != ResultKind::Meeting && from.is_some();
    let from = from.unwrap_or_default();
    result
        .entries
        .iter()
        .filter(move |entry| counts && !entry.disqualified)
        .flat_map(move |entry| {
            laps_in(saved, entry, from).map(move |lap| RecordLap {
                time_s: lap.time_s,
                lane: lap
                    .index
                    .map_or(entry.lane, |index| entry.lane_of_lap(index)),
                driver: lap.driver.cloned(),
                car: lap
                    .index
                    .map_or(entry.car.as_ref(), |index| entry.car_of_lap(index))
                    .cloned(),
                lap: lap.index.map(|index| index + 1),
                result: saved.id.0,
                kind: result.kind,
                heat: result.heat,
                mini: result.mini,
                started_at: result.started_at.clone(),
                name: saved.name.clone(),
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
                    lane: entry.lane_of_driven_lap(lap.lap),
                    driver: entry.driver_of_driven_lap(lap.lap).cloned(),
                    car: entry.car_of_driven_lap(lap.lap).cloned(),
                    lap: Some(lap.lap),
                    result: saved.id.0,
                    kind: result.kind,
                    heat: result.heat,
                    mini: result.mini,
                    started_at: result.started_at.clone(),
                    name: saved.name.clone(),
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
    use crate::results::Past;
    use crate::results::tests::sample;
    use crate::results::{RaceResult, ResultId};

    fn saved(id: i64, result: RaceResult) -> SavedResult {
        SavedResult {
            id: ResultId(id),
            run: format!("run-{id}"),
            result,
            certificate: None,
            imported: false,
            past: None,
            name: None,
        }
    }

    /// The sample on `track` with Anna's laps `laps` on lane 2 and laps of
    /// nobody's on lane 1.
    fn run(track: &str, laps: &[f64], other: &[f64]) -> RaceResult {
        let mut result = sample();
        result.track = ResultTrack::named(track.to_owned(), track.to_uppercase());
        result.entries[0].lap_times_s = laps.to_vec();
        result.entries[1].lap_times_s = other.to_vec();
        result
    }

    #[test]
    fn a_record_names_its_run() {
        let mut named = saved(1, run("home", &[4.0], &[]));
        named.name = Some("Club race".to_owned());
        let results = [named, saved(2, run("club", &[3.0], &[]))];
        let records = track_records(&results);
        let of = |track: &str| {
            records
                .iter()
                .find(|records| records.track.id == track)
                .unwrap()
                .fastest
                .name
                .clone()
        };
        assert_eq!(of("home").as_deref(), Some("Club race"));
        assert_eq!(of("club"), None);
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
        assert_eq!(home.fastest.lap, Some(1));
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
            birth_year: None,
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
            birth_year: None,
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
        assert_eq!(speeds, [(7, Some(4.5), 2, Some(2))]);
        let json = serde_json::to_value(&home.sectors[0]).unwrap();
        assert_eq!(json["sector"], 1);
        assert!(json.get("speed_m_s").is_none());
        assert_eq!(home.fastest.sector, None);
    }

    #[test]
    fn ghost_laps_are_the_record_and_each_drivers_best_with_their_sectors() {
        use crate::results::{ResultLapTiming, ResultTimedLap};
        let timed = |lap: usize, sectors: Vec<Option<f64>>| ResultLapTiming {
            lap,
            sectors_s: sectors,
            top_speed_m_s: None,
        };
        // Practice keeps no laps as timed: its laps are those driven.
        let mut practice = run("home", &[4.2, 4.0], &[]);
        practice.kind = ResultKind::Practice;
        practice.entries[0].lap_timing = vec![
            timed(1, vec![Some(2.0), Some(2.2)]),
            timed(2, vec![Some(1.9), None]),
        ];
        let mut second = run("home", &[4.5], &[3.9]);
        second.entries[1].driver = Some(ResultDriver {
            id: 8,
            name: "Bert".to_owned(),
            short_name: "BER".to_owned(),
            birth_year: None,
        });
        // A race: lap 1 struck by a correction, so the 3.9 was driven second.
        second.entries[1].timed_laps = vec![
            ResultTimedLap {
                time_s: 4.4,
                end_s: 4.4,
                off_pace: false,
            },
            ResultTimedLap {
                time_s: 3.9,
                end_s: 8.3,
                off_pace: false,
            },
        ];
        second.entries[1].lap_timing = vec![timed(2, vec![Some(1.8), Some(2.1)])];
        // A changed time has no sectors of its own.
        let mut changed = run("club", &[3.5], &[]);
        changed.entries[0].timed_laps = vec![ResultTimedLap {
            time_s: 3.7,
            end_s: 3.7,
            off_pace: false,
        }];
        changed.entries[0].lap_timing = vec![timed(1, vec![Some(1.7), Some(2.0)])];
        let mut imported = saved(4, run("home", &[1.0], &[]));
        imported.imported = true;
        let results = [
            saved(1, practice),
            saved(2, second),
            saved(3, changed),
            imported,
        ];
        let laps = ghost_laps(&results);
        let home = &laps["home"];
        let record = home.record.as_ref().unwrap();
        assert_eq!(
            (record.time_ms, record.result, record.lap),
            (3_900, 2, Some(1))
        );
        assert_eq!(record.sectors_ms, [Some(1_800), Some(2_100)]);
        assert_eq!(record.driver.as_ref().map(|d| d.id), Some(8));
        let drivers: Vec<_> = home
            .drivers
            .iter()
            .map(|lap| {
                (
                    lap.driver.as_ref().unwrap().id,
                    lap.time_ms,
                    lap.sectors_ms.clone(),
                )
            })
            .collect();
        assert_eq!(
            drivers,
            [
                (8, 3_900, vec![Some(1_800), Some(2_100)]),
                (7, 4_000, vec![Some(1_900), None]),
            ]
        );
        let club = &laps["club"];
        assert_eq!(club.record.as_ref().unwrap().time_ms, 3_500);
        assert!(club.record.as_ref().unwrap().sectors_ms.is_empty());
        assert!(!laps.contains_key("elsewhere"));
    }

    #[test]
    fn the_past_counts_for_records_only_as_chosen() {
        let mut past = saved(9, run("home", &[2.0, 4.0], &[]));
        past.result.started_at = "2015-01-01T18:00:00Z".to_owned();
        past.past = Some(Past {
            import: 1,
            records_from_ms: None,
        });
        let mut results = [saved(1, run("home", &[4.0], &[])), past];
        assert_eq!(track_records(&results)[0].fastest.result, 1);
        assert!(!results[1].counts_for_records());
        // Chosen: laps too short to be true do not count, and who drove a
        // time first keeps it, whichever result was saved first.
        results[1].past.as_mut().unwrap().records_from_ms = Some(3_000);
        assert_eq!(track_record(&results, "home"), Some(4.0));
        assert_eq!(track_records(&results)[0].fastest.result, 9);
        let ghost = ghost_laps(&results)["home"].record.clone().unwrap();
        assert_eq!((ghost.time_ms, ghost.result), (4_000, 9));
        // Practice never does.
        results[1].result.kind = ResultKind::Practice;
        assert_eq!(track_records(&results)[0].fastest.result, 1);
    }

    /// `result` of the past, whose laps count for records from `from_ms`
    /// on, with `laps` counted of each entry and the best laps `best`.
    fn past(id: i64, mut result: RaceResult, from_ms: Option<u32>, best: [f64; 2]) -> SavedResult {
        for (entry, best) in result.entries.iter_mut().zip(best) {
            entry.laps = 20;
            entry.untimed_laps = 20 - entry.lap_times_s.len() as i64;
            entry.best_lap_s = Some(best);
        }
        let mut saved = saved(id, result);
        saved.past = Some(Past {
            import: 1,
            records_from_ms: from_ms,
        });
        saved
    }

    #[test]
    fn a_best_lap_a_past_result_names_counts_without_a_lap_number() {
        // Anna, on lane 2, has some lap times; lane 1 nobody known.
        let result = run("home", &[4.0, 4.5], &[]);
        let results = [past(1, result, Some(3_000), [3.8, 3.5])];
        let home = &track_records(&results)[0];
        let shown = |lap: &RecordLap| (lap.time_s, lap.lane, lap.lap, lap.result);
        assert_eq!(shown(&home.fastest), (3.8, Some(2), None, 1));
        assert_eq!(home.drivers.len(), 1);
        assert_eq!(shown(&home.drivers[0]), (3.8, Some(2), None, 1));
        assert_eq!(home.cars.len(), 1);
        assert_eq!(shown(&home.cars[0]), (3.8, Some(2), None, 1));
        assert_eq!(home.lanes.len(), 1);
        assert_eq!(
            serde_json::to_value(&home.fastest).unwrap()["lap"],
            serde_json::Value::Null
        );
        assert_eq!(track_record(&results, "home"), Some(3.8));
        let ghosts = &ghost_laps(&results)["home"];
        let ghost = ghosts.record.as_ref().unwrap();
        assert_eq!((ghost.time_ms, ghost.lap), (3_800, None));
        assert!(ghost.sectors_ms.is_empty());
        assert_eq!(ghosts.drivers, std::slice::from_ref(ghost));
    }

    #[test]
    fn a_named_best_lap_that_is_a_single_lap_keeps_its_number() {
        let result = run("home", &[4.5, 4.0], &[]);
        let results = [past(1, result, Some(3_000), [4.0, 0.0])];
        assert_eq!(track_records(&results)[0].fastest.lap, Some(2));
        let ghost = ghost_laps(&results)["home"].record.clone().unwrap();
        assert_eq!(ghost.lap, Some(2));
    }

    #[test]
    fn a_named_best_lap_counts_for_records_only_by_the_rules_of_the_past() {
        let named = |kind, from_ms, best| {
            let mut result = run("home", &[4.0], &[]);
            result.kind = kind;
            let results = [past(1, result, from_ms, [best, 0.0])];
            let record = track_record(&results, "home");
            let records = track_records(&results);
            assert_eq!(records.first().map(|home| home.fastest.time_s), record);
            let ghosts = ghost_laps(&results);
            let ghost = ghosts.get("home").and_then(|laps| laps.record.as_ref());
            assert_eq!(ghost.map(|lap| lap.time_ms), record.map(millis));
            record
        };
        assert_eq!(named(ResultKind::Race, Some(3_000), 3.0), Some(3.0));
        // Not chosen; shorter than credible; practice; an overall result.
        assert_eq!(named(ResultKind::Race, None, 3.0), None);
        assert_eq!(named(ResultKind::Race, Some(3_000), 2.999), Some(4.0));
        assert_eq!(named(ResultKind::Practice, Some(3_000), 3.0), None);
        assert_eq!(named(ResultKind::Meeting, Some(3_000), 3.0), None);
        // Disqualified.
        let mut out = past(1, run("home", &[], &[]), Some(3_000), [3.8, 0.0]);
        out.result.entries[0].disqualified = true;
        assert_eq!(track_record(&[out], "home"), None);
    }

    #[test]
    fn a_named_best_lap_counts_beside_a_single_one_too_short() {
        let result = run("home", &[0.2, 4.0], &[]);
        let results = [past(1, result, Some(3_000), [3.8, 0.0])];
        assert_eq!(track_record(&results, "home"), Some(3.8));
    }

    #[test]
    fn a_result_measured_here_has_records_of_its_single_laps_only() {
        let mut result = run("home", &[4.0], &[]);
        result.entries[0].laps = 5;
        result.entries[0].best_lap_s = Some(3.0);
        let results = [saved(1, result)];
        assert_eq!(track_record(&results, "home"), Some(4.0));
        assert_eq!(track_records(&results)[0].fastest.lap, Some(1));
        assert_eq!(ghost_laps(&results)["home"].drivers[0].time_ms, 4_000);
    }

    #[test]
    fn a_lap_of_a_qualifying_of_several_runs_counts_for_the_lane_driven_on() {
        let mut result = run("home", &[4.0, 3.8, 3.9], &[]);
        result.kind = crate::results::ResultKind::Qualifying;
        let of = |run, lane, laps| crate::results::ResultRun {
            run,
            lane,
            laps,
            timed_laps: 0,
            car: None,
            without_car: false,
        };
        result.entries[0].runs = vec![of(1, 1, 2), of(2, 2, 1)];
        result.entries[0].lane = Some(1);
        let records = &track_records(&[saved(1, result)])[0];
        let lanes: Vec<_> = (records.lanes.iter())
            .map(|lane| (lane.lane.unwrap(), lane.time_s))
            .collect();
        assert_eq!(lanes, [(1, 3.8), (2, 3.9)]);
    }

    #[test]
    fn a_lap_of_a_practice_counts_for_the_lane_and_car_of_its_stint() {
        let mut result = run("home", &[4.0, 3.8, 3.9], &[]);
        let entry = &mut result.entries[0];
        entry.timed_laps = Vec::new();
        entry.car = Some(crate::results::ResultCar {
            id: 1,
            name: "BMW".to_owned(),
        });
        let porsche = crate::results::ResultCar {
            id: 2,
            name: "Porsche".to_owned(),
        };
        let of = |run, lane, laps, car| crate::results::ResultRun {
            run,
            lane,
            laps,
            timed_laps: 0,
            car,
            without_car: false,
        };
        entry.runs = vec![of(1, 1, 2, None), of(3, 2, 1, Some(porsche))];
        entry.lane = Some(1);
        entry.lap_timing = vec![crate::results::ResultLapTiming {
            lap: 3,
            sectors_s: vec![Some(1.5)],
            top_speed_m_s: None,
        }];
        result.kind = crate::results::ResultKind::Practice;
        let saved = [saved(1, result)];
        let records = &track_records(&saved)[0];
        let lanes: Vec<_> = (records.lanes.iter())
            .map(|lane| (lane.lane, lane.time_s, lane.car.as_ref().map(|car| car.id)))
            .collect();
        assert_eq!(lanes, [(Some(1), 3.8, Some(1)), (Some(2), 3.9, Some(2))]);
        let sector = timing_of(&saved[0]).next().unwrap();
        assert_eq!(
            (sector.lane, sector.car.map(|car| car.id)),
            (Some(2), Some(2))
        );
    }
}
