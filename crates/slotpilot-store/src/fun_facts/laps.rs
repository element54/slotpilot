//! Facts only the lap log knows.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::known::Known;
use super::milestones::{MilestoneOf, last_round};
use super::{Facts, FunFact, alone_on_top, percent};
use crate::calendar::{Day, utc_text};
use crate::lap_log::LapSum;
use crate::results::ResultProfile;

/// The first round number of laps worth looking back at.
const ROUND_FROM: u64 = 10_000;
/// The busiest minute: at least so many laps, of so many whose clock is
/// known.
const MINUTE_LAPS: u64 = 10;
const CLOCK_LAPS: u64 = 5_000;
/// The most driven lane: of so many laps of a track on known lanes, which
/// so many percent of its laps are; so many percent more than an even
/// share.
const LANE_LAPS: u64 = 1_000;
const LANE_KNOWN_PERCENT: u64 = 90;
const LANE_MORE_PERCENT: u64 = 10;
/// The longest drive: at least so many minutes.
const DRIVE_MINUTES: u64 = 15;

/// When the track reached each round number of laps: the day, and the lane
/// if the order of all laps of the day is known.
pub(super) fn round_lap(known: &Known) -> Facts {
    #[derive(Default)]
    struct Held {
        laps: u64,
        unordered: bool,
        minutes: BTreeMap<i64, u64>,
    }
    let laps = known.laps();
    let mut days: BTreeMap<Day, Held> = BTreeMap::new();
    for sum in &laps.laps {
        let held = days.entry(sum.day).or_default();
        held.laps += sum.laps;
        held.unordered |= !sum.clock_known;
        *held.minutes.entry(sum.at).or_default() += sum.laps;
    }
    for sum in &laps.deleted {
        let held = days.entry(sum.day).or_default();
        held.laps += sum.laps;
        held.unordered = true;
    }
    let mut found = Vec::new();
    let mut before = 0;
    for (day, held) in days {
        let after = before + held.laps;
        let number = last_round(MilestoneOf::Laps, after)
            .filter(|&number| number > before && number >= ROUND_FROM);
        if let Some(number) = number {
            let place = Some(&held)
                .filter(|held| !held.unordered)
                .and_then(|held| place_of(known, &held.minutes, number - before));
            let (lane, track) = place.unzip();
            found.push((
                number.to_string(),
                FunFact::RoundLap {
                    number,
                    day,
                    lane,
                    track: track.flatten(),
                },
            ));
        }
        before = after;
    }
    found
}

/// The lane and track of lap `number` of a day, counted from 1.
fn place_of(
    known: &Known,
    minutes: &BTreeMap<i64, u64>,
    number: u64,
) -> Option<(usize, Option<ResultProfile>)> {
    let mut before = 0;
    let (&at, &laps) = minutes.iter().find(|(_, laps)| {
        before += **laps;
        before >= number
    })?;
    let in_minute = (known.source.laps_in_minute)(at);
    // Else the log changed since it was summed up.
    if in_minute.len() as u64 != laps {
        return None;
    }
    let index = number - (before - laps) - 1;
    let (lane, track) = in_minute.get(usize::try_from(index).ok()?)?;
    Some(((*lane)?, known.track(track.as_deref()?)?))
}

/// The laps of `sum` that are no implausible ones, on a track whose usual
/// lap is known; `None` if there are more than a lane can have in a minute.
fn credible(known: &Known, sum: &LapSum) -> Option<u64> {
    let laps = known.laps();
    let track = laps.drives[sum.drive].track.as_ref()?;
    let shortest = (*laps.usual_ms.get(track)? / 2).max(1);
    let credible = sum.laps - sum.short;
    (credible <= u64::from(60_000 / shortest) + 1).then_some(credible)
}

/// Of one run, as the clocks of two may not agree; of equal ones the first.
pub(super) fn busiest_minute(known: &Known) -> Facts {
    let sums = || known.laps().laps.iter().filter(|sum| sum.clock_known);
    if sums().map(|sum| sum.laps).sum::<u64>() < CLOCK_LAPS {
        return Vec::new();
    }
    let mut minutes: HashMap<(i64, usize), (u64, HashSet<usize>)> = HashMap::new();
    for sum in sums() {
        let (Some(laps), Some(lane)) = (credible(known, sum), sum.lane) else {
            continue;
        };
        let held = minutes.entry((sum.at, sum.drive)).or_default();
        held.0 += laps;
        held.1.insert(lane);
    }
    let most = minutes
        .into_iter()
        .max_by_key(|(key, (laps, _))| (*laps, std::cmp::Reverse(*key)))
        .filter(|(_, (laps, _))| *laps >= MINUTE_LAPS);
    most.map(|((at, _), (laps, lanes))| {
        let fact = FunFact::BusiestMinute {
            at: utc_text(at),
            laps,
            lanes: lanes.len(),
        };
        (String::new(), fact)
    })
    .into_iter()
    .collect()
}

/// Per track.
pub(super) fn most_driven_lane(known: &Known) -> Facts {
    let laps = known.laps();
    let mut tracks: BTreeMap<&str, BTreeMap<Option<usize>, u64>> = BTreeMap::new();
    let driven = laps.laps.iter().map(|sum| {
        let track = laps.drives[sum.drive].track.as_deref();
        (track, sum.lane, sum.laps)
    });
    let deleted = laps.deleted.iter();
    let deleted = deleted.map(|sum| (sum.track.as_deref(), sum.lane, sum.laps));
    for (track, lane, laps) in driven.chain(deleted) {
        if let Some(track) = track {
            *tracks.entry(track).or_default().entry(lane).or_default() += laps;
        }
    }
    let mut found = Vec::new();
    for (id, mut lanes) in tracks {
        let all: u64 = lanes.values().sum();
        lanes.remove(&None);
        let (count, on_known) = (lanes.len() as u64, lanes.values().sum::<u64>());
        if count < 2 || on_known < LANE_LAPS || on_known * 100 < all * LANE_KNOWN_PERCENT {
            continue;
        }
        let Some((Some(lane), laps)) = alone_on_top(lanes, |&(_, laps)| laps) else {
            continue;
        };
        if laps * count * 100 < on_known * (100 + LANE_MORE_PERCENT) {
            continue;
        }
        if let Some(track) = known.track(id) {
            found.push((
                id.to_owned(),
                FunFact::MostDrivenLane {
                    track,
                    lane,
                    laps,
                    percent: percent(laps, on_known),
                },
            ));
        }
    }
    found
}

/// The most minutes in a row with a lap on a lane in one run; of equal ones
/// the first.
pub(super) fn longest_drive(known: &Known) -> Facts {
    let laps = known.laps();
    let mut lanes: BTreeMap<(usize, usize), BTreeMap<i64, u64>> = BTreeMap::new();
    for sum in laps.laps.iter().filter(|sum| sum.clock_known) {
        if let (Some(lane), Some(credible @ 1..)) = (sum.lane, credible(known, sum)) {
            let minutes = lanes.entry((sum.drive, lane)).or_default();
            *minutes.entry(sum.at).or_default() += credible;
        }
    }
    // Minutes, when it began, drive, lane and laps.
    let mut longest: Option<(u64, i64, usize, usize, u64)> = None;
    for ((drive, lane), minutes) in lanes {
        let (mut begun, mut last, mut driven) = (0, i64::MIN, 0);
        for (at, laps) in minutes {
            if last.saturating_add(60) != at {
                (begun, driven) = (at, 0);
            }
            (last, driven) = (at, driven + laps);
            // Neither the first minute nor the last is driven in whole.
            let length = ((at - begun) / 60) as u64;
            let longer = longest
                .is_none_or(|(held, from, ..)| length > held || (length == held && begun < from));
            if longer {
                longest = Some((length, begun, drive, lane, driven));
            }
        }
    }
    let longest = longest.filter(|(minutes, ..)| *minutes >= DRIVE_MINUTES);
    let fact = longest.and_then(|(minutes, begun, drive, lane, driven)| {
        Some(FunFact::LongestDrive {
            day: known.time().day(begun),
            track: known.track(laps.drives[drive].track.as_deref()?)?,
            lane,
            minutes,
            laps: driven,
        })
    });
    fact.map(|fact| (String::new(), fact)).into_iter().collect()
}
