//! Facts of the track as a whole.

use std::collections::{BTreeMap, HashMap};

use super::known::Known;
use super::{Facts, FunFact, alone_on_top, percent};
use crate::lap_log::LapKind;

/// The busiest day: at least so many laps, of so many days with laps; at
/// most so many percent of its laps too short to be real ones.
const DAY_LAPS: u64 = 500;
const DAYS: usize = 20;
const SHORT_PERCENT: u64 = 5;
/// The time all laps took: at least so many hours.
const DRIVING_HOURS: u64 = 10;
/// The busiest weekday: of so many laps on so many days; its hour only if
/// the clock of so many percent of the laps on it is known.
const WEEKDAY_LAPS: u64 = 2_000;
const WEEKDAY_DAYS: usize = 20;
const CLOCK_PERCENT: u64 = 50;
/// The speed: of so many laps with a time and a length.
const SPEED_LAPS: u64 = 1_000;
/// Sixty seconds: the mean of so many minutes of races.
const MINUTES: usize = 100;

fn one(fact: FunFact) -> Facts {
    vec![(String::new(), fact)]
}

/// The day of the activity.
pub(super) fn busiest_day(known: &Known) -> Facts {
    let laps = known.laps();
    let mut days: BTreeMap<_, u64> = BTreeMap::new();
    for sum in &laps.laps {
        *days.entry(sum.day).or_default() += sum.short;
    }
    for sum in &laps.deleted {
        days.entry(sum.day).or_default();
    }
    let busiest = known.all.busiest_day.filter(|busiest| {
        let short = days.get(&busiest.day).copied().unwrap_or(0);
        days.len() >= DAYS
            && busiest.laps >= DAY_LAPS
            && short * 100 <= busiest.laps * SHORT_PERCENT
    });
    let fact = busiest.map(|busiest| FunFact::BusiestDay {
        day: busiest.day,
        laps: busiest.laps,
    });
    fact.map(one).unwrap_or_default()
}

pub(super) fn driving_time(known: &Known) -> Facts {
    let laps = known.laps();
    let driven: u64 = laps.laps.iter().map(|sum| sum.time_ms).sum();
    let deleted: u64 = laps.deleted.iter().map(|sum| sum.time_ms).sum();
    let seconds = (driven + deleted) / 1_000;
    if seconds < DRIVING_HOURS * 3_600 {
        return Vec::new();
    }
    one(FunFact::DrivingTime { seconds })
}

pub(super) fn busiest_time(known: &Known) -> Facts {
    let laps = known.laps();
    let mut weekdays: BTreeMap<i64, u64> = BTreeMap::new();
    let mut hours: BTreeMap<(i64, i64), u64> = BTreeMap::new();
    let mut driven_on = std::collections::HashSet::new();
    let mut clock = known.time().days();
    for sum in &laps.laps {
        let weekday = sum.day.weekday();
        *weekdays.entry(weekday).or_default() += sum.laps;
        driven_on.insert(sum.day);
        if sum.clock_known {
            let hour = clock.hour(sum.at);
            *hours.entry((weekday, hour)).or_default() += sum.laps;
        }
    }
    for sum in &laps.deleted {
        *weekdays.entry(sum.day.weekday()).or_default() += sum.laps;
        driven_on.insert(sum.day);
    }
    let all: u64 = weekdays.values().sum();
    if all < WEEKDAY_LAPS || driven_on.len() < WEEKDAY_DAYS {
        return Vec::new();
    }
    let Some((weekday, laps)) = alone_on_top(weekdays, |&(_, laps)| laps) else {
        return Vec::new();
    };
    hours.retain(|(day, _), _| *day == weekday);
    let on_clock: u64 = hours.values().sum();
    let hour = alone_on_top(hours, |&(_, laps)| laps)
        .filter(|_| on_clock * 100 >= laps * CLOCK_PERCENT)
        .map(|((_, hour), _)| hour);
    one(FunFact::BusiestTime {
        weekday,
        percent: percent(laps, all),
        hour,
    })
}

pub(super) fn scaled_speed(known: &Known) -> Facts {
    let Some(scale) = known.source.scale else {
        return Vec::new();
    };
    let laps = known.laps();
    let (mut count, mut mm, mut ms, mut approximate) = (0, 0, 0, false);
    for sum in laps.laps.iter().filter(|sum| sum.timed > 0) {
        let drive = &laps.drives[sum.drive];
        let length = sum.length_mm.map(|mm| (mm, false)).or_else(|| {
            let (track, then) = (drive.track.as_deref(), &drive.lane_lengths_mm);
            known.source.lengths.of(track, sum.lane, then)
        });
        if let Some((length, mean)) = length {
            count += sum.timed;
            mm += sum.timed * u64::from(length);
            ms += sum.time_ms;
            approximate |= mean;
        }
    }
    if count < SPEED_LAPS || ms == 0 {
        return Vec::new();
    }
    one(FunFact::ScaledSpeed {
        metres_per_s: (mm as f64 / ms as f64 * 1_000.0).round() / 1_000.0,
        scale,
        approximate,
    })
}

/// The mean over the minutes with laps between the first and the last of
/// each race or heat, which are not driven in whole.
pub(super) fn sixty_seconds(known: &Known) -> Facts {
    #[derive(Default)]
    struct Minute {
        laps: u64,
        mm: u64,
    }
    let laps = known.laps();
    let mut minutes: HashMap<(usize, i64), Minute> = HashMap::new();
    let mut ends: HashMap<usize, (i64, i64)> = HashMap::new();
    let (mut lengths_known, mut approximate) = (true, false);
    for sum in laps.laps.iter().filter(|sum| sum.clock_known) {
        let drive = &laps.drives[sum.drive];
        if !matches!(drive.kind, LapKind::Race | LapKind::Mini) {
            continue;
        }
        let ends = ends.entry(sum.drive).or_insert((sum.at, sum.at));
        *ends = (ends.0.min(sum.at), ends.1.max(sum.at));
        let length = sum.length_mm.map(|mm| (mm, false)).or_else(|| {
            let (track, then) = (drive.track.as_deref(), &drive.lane_lengths_mm);
            known.source.lengths.of(track, sum.lane, then)
        });
        lengths_known &= length.is_some();
        let (mm, mean) = length.unwrap_or_default();
        approximate |= mean;
        let minute = minutes.entry((sum.drive, sum.at)).or_default();
        let laps = sum.laps - sum.short;
        minute.laps += laps;
        minute.mm += laps * u64::from(mm);
    }
    minutes.retain(|(drive, at), _| ends[drive].0 < *at && *at < ends[drive].1);
    if minutes.len() < MINUTES {
        return Vec::new();
    }
    let count = minutes.len() as f64;
    let laps: u64 = minutes.values().map(|minute| minute.laps).sum();
    let mm: u64 = minutes.values().map(|minute| minute.mm).sum();
    one(FunFact::SixtySeconds {
        laps: (laps as f64 / count * 10.0).round() / 10.0,
        metres: lengths_known.then(|| (mm as f64 / count / 1_000.0).round() as u64),
        approximate,
    })
}
