//! Facts of single drivers.

use std::collections::{BTreeMap, BTreeSet};

use super::known::Known;
use super::{Facts, FunFact, alone_on_top, percent};
use crate::calendar::Day;

/// The most laps in a day: at least so many, of so many days of a driver.
const DAY_LAPS: u64 = 200;
const DAYS_DRIVEN: usize = 20;
/// The favourite lane: so many laps on a track of so many lanes, at least
/// so many percent of them on it and twice what an even share would be;
/// and so many percent of their laps there on a known lane.
const LANE_LAPS: u64 = 300;
const LANES: usize = 3;
const LANE_PERCENT: u64 = 30;
const LANES_KNOWN_PERCENT: u64 = 90;
/// Better by so many percent; by more than that the track or the timing
/// changed. So many laps on the track before and in the month.
const BETTER_PERCENT: std::ops::RangeInclusive<f64> = 1.0..=12.0;
const LAPS_BEFORE: usize = 100;
const LAPS_IN_MONTH: usize = 20;
/// A comeback: so many days away, during which the track had so many race
/// days; so many race days before and since, or back for no longer than so
/// many days.
const AWAY_DAYS: i64 = 365;
const MISSED_RACE_DAYS: usize = 5;
const RACE_DAYS_AROUND: usize = 3;
const JUST_BACK_DAYS: i64 = 60;
/// The most loyal: so many race days of the track, at so many percent of
/// them in the last 12 months, and at so many ever.
const LOYAL_OF: usize = 10;
const LOYAL_PERCENT: usize = 50;
const LOYAL_EVER_OF: usize = 30;
const LOYAL_EVER: usize = 20;
/// Lap twins: so many laps on the track each, and no more than so many
/// drivers.
const TWIN_LAPS: usize = 50;
const TWINS: usize = 3;

/// The day a driver has the most laps of all, if nobody had as many.
pub(super) fn most_laps_in_a_day(known: &Known) -> Facts {
    let careers = known.careers();
    let days: Vec<_> = careers
        .flat_map(|(driver, career)| {
            let days = career.laps_by_day.iter();
            days.map(move |(&day, &laps)| (driver, day, laps))
        })
        .collect();
    if days.len() < DAYS_DRIVEN {
        return Vec::new();
    }
    let most = alone_on_top(days, |&(_, _, laps)| laps).filter(|&(_, _, laps)| laps >= DAY_LAPS);
    most.map(|(driver, day, laps)| {
        let driver = driver.clone();
        (String::new(), FunFact::MostLapsInADay { driver, day, laps })
    })
    .into_iter()
    .collect()
}

pub(super) fn favourite_lane(known: &Known) -> Facts {
    let mut lanes: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    for (_, run) in known.runs() {
        let driven = run.entries.iter().filter(|entry| entry.total_laps > 0);
        let driven = driven.filter_map(|entry| entry.lane);
        lanes.entry(&run.track.id).or_default().extend(driven);
    }
    let mut found = Vec::new();
    for (driver, career) in known.careers() {
        for (&id, lanes) in lanes.iter().filter(|(_, lanes)| lanes.len() >= LANES) {
            let of_track = || {
                let laps = career.laps_by_lane.iter();
                laps.filter(|((track, _), _)| track == id)
                    .map(|((_, lane), &laps)| (*lane, laps))
            };
            let all: u64 = of_track().map(|(_, laps)| laps).sum();
            let on_lanes = || of_track().filter_map(|(lane, laps)| Some((lane?, laps)));
            let on_known: u64 = on_lanes().map(|(_, laps)| laps).sum();
            if on_known < LANE_LAPS || on_known * 100 < all * LANES_KNOWN_PERCENT {
                continue;
            }
            let Some((lane, laps)) = alone_on_top(on_lanes(), |&(_, laps)| laps) else {
                continue;
            };
            let twice_even = laps * lanes.len() as u64 >= on_known * 2;
            if laps * 100 < on_known * LANE_PERCENT || !twice_even {
                continue;
            }
            if let Some(track) = known.track(id) {
                found.push((
                    format!("{}/{id}", driver.id),
                    FunFact::FavouriteLane {
                        driver: driver.clone(),
                        track,
                        lane,
                        percent: percent(laps, on_known),
                    },
                ));
            }
        }
    }
    found
}

/// A driver's laps on a track and their best in milliseconds, in some runs.
#[derive(Debug, Clone, Copy, Default)]
struct Best {
    laps: usize,
    ms: Option<u32>,
}

/// The best laps of every track and driver in the runs begun on `days`, also
/// those of results without lap times; without those of drivers whose best lap ever
/// there is too short to be a real one.
fn best_laps(known: &Known, days: impl Fn(Day) -> bool) -> BTreeMap<(String, i64), Best> {
    let mut best: BTreeMap<(String, i64), Best> = BTreeMap::new();
    let mut doubtful: BTreeSet<(String, i64)> = BTreeSet::new();
    let usual = &known.laps().usual_ms;
    for (own, run) in known.runs() {
        let Some(&usual) = usual.get(&run.track.id) else {
            continue;
        };
        for drove in run.entries.iter().flat_map(|entry| &entry.drove) {
            let Some(driver) = &drove.driver else {
                continue;
            };
            if known.career(driver.id).is_none() {
                continue;
            }
            let key = (run.track.id.clone(), driver.id);
            let bests = [drove.best_s, drove.named_best_s];
            let best_s = bests.into_iter().flatten().min_by(f64::total_cmp);
            let ms = best_s.map(|best| (best * 1_000.0).round() as u32);
            if ms.is_some_and(|ms| ms < usual / 2) {
                doubtful.insert(key.clone());
            }
            if days(own.day) {
                let held = best.entry(key).or_default();
                held.laps += drove.laps;
                held.ms = match (held.ms, ms) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
            }
        }
    }
    best.retain(|key, _| !doubtful.contains(key));
    best
}

/// Of this month, or of the last one while nobody got better in this.
pub(super) fn most_improved(known: &Known) -> Facts {
    let (year, month, _) = known.today.civil();
    for month in [month, month - 1] {
        let (first, end) = (Day::of(year, month, 1), Day::of(year, month + 1, 1));
        let before = best_laps(known, |day| day < first);
        let now = best_laps(known, |day| (first..end).contains(&day));
        let better = now.into_iter().filter_map(|(key, now)| {
            let before = before.get(&key).filter(|best| best.laps >= LAPS_BEFORE)?;
            let (from, to) = (before.ms?, now.ms.filter(|_| now.laps >= LAPS_IN_MONTH)?);
            let share = (f64::from(from) - f64::from(to)) * 100.0 / f64::from(from);
            BETTER_PERCENT
                .contains(&share)
                .then_some((key, from, to, share))
        });
        let Some(((track, driver), from, to, _)) = alone_on_top(better, |better| better.3) else {
            continue;
        };
        let Some(track) = known.track(&track) else {
            continue;
        };
        let month = first.to_string()[..7].to_owned();
        return vec![(
            month.clone(),
            FunFact::MostImproved {
                driver: known.name(driver).clone(),
                track,
                month,
                before_s: f64::from(from) / 1_000.0,
                now_s: f64::from(to) / 1_000.0,
            },
        )];
    }
    Vec::new()
}

/// The race days of the track, in order.
fn race_days(known: &Known) -> BTreeSet<Day> {
    let days = known.runs().filter(|(own, _)| own.race_day);
    days.map(|(own, _)| own.day).collect()
}

/// The longest break of each driver. While nobody raced, or no results are
/// known of it, nobody was away.
pub(super) fn comeback(known: &Known) -> Facts {
    let raced = race_days(known);
    let mut found = Vec::new();
    for (driver, career) in known.careers() {
        let days: Vec<Day> = career.race_days.iter().copied().collect();
        let breaks = days.windows(2).enumerate().filter_map(|(index, pair)| {
            let (left, back) = (pair[0], pair[1]);
            let (before, since) = (index + 1, days.len() - index - 1);
            let missed = raced.range(Day(left.0 + 1)..back).count();
            let just_back = (0..=JUST_BACK_DAYS).contains(&(known.today.0 - back.0));
            (back.0 - left.0 >= AWAY_DAYS
                && missed >= MISSED_RACE_DAYS
                && before >= RACE_DAYS_AROUND
                && (since >= RACE_DAYS_AROUND || just_back))
                .then_some((left, back, since))
        });
        if let Some((left, back, race_days)) = breaks.max_by_key(|(left, back, _)| back.0 - left.0)
        {
            found.push((
                driver.id.to_string(),
                FunFact::Comeback {
                    driver: driver.clone(),
                    left,
                    back,
                    race_days,
                },
            ));
        }
    }
    found
}

/// Whoever alone was there most often, in the last 12 months and ever.
pub(super) fn most_loyal(known: &Known) -> Facts {
    let (year, month, date) = known.today.civil();
    let raced = race_days(known);
    let mut found = Vec::new();
    for last_year in [true, false] {
        let from = if last_year {
            Day::of(year - 1, month, date)
        } else {
            Day(i64::MIN)
        };
        let of = raced.range(from..=known.today).count();
        let there = known.careers().map(|(driver, career)| {
            let days = career.race_days.range(from..=known.today).count();
            (driver, days)
        });
        let Some((driver, race_days)) = alone_on_top(there, |&(_, days)| days) else {
            continue;
        };
        let enough = if last_year {
            of >= LOYAL_OF && race_days * 100 >= of * LOYAL_PERCENT
        } else {
            of >= LOYAL_EVER_OF && race_days >= LOYAL_EVER
        };
        if enough {
            found.push((
                if last_year { "last_year" } else { "ever" }.to_owned(),
                FunFact::MostLoyal {
                    driver: driver.clone(),
                    race_days,
                    of,
                    last_year,
                },
            ));
        }
    }
    found
}

pub(super) fn lap_twins(known: &Known) -> Facts {
    let mut same: BTreeMap<(String, u32), Vec<i64>> = BTreeMap::new();
    for ((track, driver), best) in best_laps(known, |_| true) {
        if let Some(ms) = best.ms.filter(|_| best.laps >= TWIN_LAPS) {
            same.entry((track, ms)).or_default().push(driver);
        }
    }
    let same = same.into_iter();
    same.filter(|(_, drivers)| (2..=TWINS).contains(&drivers.len()))
        .filter_map(|((id, ms), drivers)| {
            let track = known.track(&id)?;
            let drivers = drivers.into_iter().map(|id| known.name(id).clone());
            Some((
                format!("{id}/{ms}"),
                FunFact::LapTwins {
                    drivers: drivers.collect(),
                    track,
                    time_s: f64::from(ms) / 1_000.0,
                },
            ))
        })
        .collect()
}
