//! What the numbers of a result can be. A result file of another
//! installation may say anything, and so may a result saved before files
//! were checked for it, while what reads results adds up their laps and
//! times, counts on from their numbers and makes a lane or a run for the
//! highest of them.
//!
//! So there is one list of what each number can be, [`hold`], far beyond
//! what any run gives. A file that says anything else is refused
//! ([`foreign_result_fits`]), and a saved result is held to it whenever it
//! is read ([`read_document`]), so its readers need not ask.

use slotpilot_core::MAX_LANES;

use crate::profile::color;
use crate::result_corrections::ResultCorrectionKind;
use crate::result_import::{MAX_RESULT_ENTRIES, places_fit};
use crate::result_track::MAX_RESULT_LANE_NAME_CHARS;
use crate::results::{
    RaceResult, ResultDuelSide, ResultEntry, ResultEvent, ResultKind, ResultLength,
    ResultPenaltyKind, ResultTires,
};

/// The most a result can count of anything (laps, places, heats, stints),
/// and the highest number anything in it can have: a million laps of one
/// second are more than eleven days without a break.
const MAX_COUNT: usize = 1_000_000;
/// The longest time a result can give, in seconds: more than three years.
/// As many of them as [`MAX_COUNT`], in milliseconds, still add up.
const MAX_TIME_S: f64 = 100_000_000.0;
/// The most a rate can be: a speed in m/s, percent per lap, a factor.
const MAX_RATE: f64 = 1_000_000.0;
/// The longest metre lap, or as many of them added up, in marks.
const MAX_MARKS: u64 = 1_000_000_000;
/// The most rounds of a tournament bracket: enough for 65,536 entrants.
const MAX_ROUNDS: usize = 16;
/// The most sectors of a lap; a track has far fewer timing points.
const MAX_SECTORS: usize = 100;

/// The most laps an entry of a result brought in may have: a day and a
/// night of laps of one second.
pub const MAX_RESULT_LAPS: usize = 100_000;
/// The most runs or stints an entry of a result brought in may have.
pub const MAX_ENTRY_RUNS: usize = 1_000;
/// The most runs of a qualifying of several that may be brought in or
/// replayed one after the other.
pub const MAX_QUALIFYING_RUNS: usize = 1_000;

/// Whether `result`, read from a file of another installation, can be a
/// result at all: its places lie among its entries ([`places_fit`]), its
/// track can be one ([`track_fits`]), every number is one a run can give ([`hold`]) and no list is longer than a run
/// makes it. The schema says less, as not every installation of before kept
/// to more; check a file against the schema as well.
///
/// Every result brought in from elsewhere has to pass this, whichever way it
/// comes.
pub fn foreign_result_fits(result: &RaceResult) -> bool {
    if !places_fit(result) || !track_fits(result) {
        return false;
    }
    let several = result.kind == ResultKind::Qualifying;
    let lists_fit = entries(result).all(|entry| {
        let laps = [
            entry.lap_times_s.len(),
            entry.timed_laps.len(),
            entry.laps_off_pace.len(),
            entry.lap_timing.len(),
            entry.lap_drivers.len(),
            entry.driver_changes.len(),
            entry.pit_stops.len(),
            entry.tires.as_ref().map_or(0, |tires| tires.changes.len()),
            entry.levels.as_ref().map_or(0, |levels| levels.laps.len()),
            (entry.levels.as_ref()).map_or(0, |levels| levels.refuels.len()),
        ];
        let numbered = |run: usize| !several || run <= MAX_QUALIFYING_RUNS;
        laps.into_iter().all(|count| count <= MAX_RESULT_LAPS)
            && entry.runs.len() <= MAX_ENTRY_RUNS
            && entry.runs.iter().all(|run| numbered(run.run))
            && entry.drivers.len() <= MAX_RESULT_ENTRIES
    });
    let duels = result.bracket.as_ref().map_or(0, |b| b.duels.len());
    if !lists_fit || duels > 2 * MAX_RESULT_ENTRIES {
        return false;
    }
    let mut held = result.clone();
    hold(&mut held);
    held == *result
}

/// Whether the lanes `result` gives its track, if it does, each have a colour
/// and a short name, and no entry is on a lane beyond them. How many there
/// are and how long is for [`hold`].
pub(crate) fn track_fits(result: &RaceResult) -> bool {
    let lanes = &result.track.lanes;
    let mut driven = entries(result).flat_map(|entry| {
        let runs = entry.runs.iter().map(|run| run.lane);
        entry.lane.into_iter().chain(runs)
    });
    lanes.iter().all(|lane| {
        let name = lane.name.as_deref().unwrap_or_default();
        color(&lane.color).is_some() && name.chars().count() <= MAX_RESULT_LANE_NAME_CHARS
    }) && (lanes.is_empty() || driven.all(|lane| lane <= lanes.len()))
}

/// The result of a saved document, its numbers held to what they can be:
/// how every result of the database is read.
pub fn read_document(document: &str) -> Result<RaceResult, serde_json::Error> {
    let mut result = serde_json::from_str(document)?;
    hold(&mut result);
    Ok(result)
}

fn entries(result: &RaceResult) -> impl Iterator<Item = &ResultEntry> {
    result.entries.iter().chain(&result.standings_after)
}

/// Holds every number of `result` to what it can be; those of a run are
/// all left as they are. A new number of a result belongs here too.
fn hold(result: &mut RaceResult) {
    result.track.lanes.truncate(MAX_LANES);
    for lane in &mut result.track.lanes {
        // As long as a track profile may have it.
        (lane.length_cm.iter_mut()).for_each(|length| limit(length, 1, u32::MAX));
    }
    if let Some(heat) = &mut result.heat {
        number(&mut heat.number);
    }
    match &mut result.length {
        Some(ResultLength::Laps { laps }) => count(laps),
        Some(ResultLength::Time { duration_s }) => time(duration_s),
        None => {}
    }
    for entry in (result.entries.iter_mut()).chain(&mut result.standings_after) {
        hold_entry(entry);
    }
    result.events.iter_mut().for_each(hold_event);
    for penalty in &mut result.penalties {
        count(&mut penalty.id);
        penalty.lane.iter_mut().for_each(lane);
        match &mut penalty.penalty {
            ResultPenaltyKind::Time { time_ms } => millis(time_ms),
            ResultPenaltyKind::Laps { laps } => count(laps),
            ResultPenaltyKind::StopAndGo { replacement_ms } => millis(replacement_ms),
            ResultPenaltyKind::Disqualified {} => {}
        }
        count(&mut penalty.lap);
        penalty.at_s.iter_mut().for_each(clock);
        penalty.run.iter_mut().for_each(number);
    }
    for correction in &mut result.corrections {
        count(&mut correction.id);
        correction.lane.iter_mut().for_each(lane);
        match &mut correction.correction {
            ResultCorrectionKind::SplitLap { lap } | ResultCorrectionKind::RemoveLap { lap } => {
                number(lap)
            }
            ResultCorrectionKind::SetLapTime { lap, time_ms } => {
                number(lap);
                millis(time_ms);
            }
            ResultCorrectionKind::AdjustLaps { laps } => signed(laps),
        }
        correction.at_s.iter_mut().for_each(clock);
        correction.run.iter_mut().for_each(number);
    }
    for rain in &mut result.rain {
        time(&mut rain.from_s);
        rain.to_s.iter_mut().for_each(time);
    }
    if let Some(bracket) = &mut result.bracket {
        limit(&mut bracket.rounds, 1, MAX_ROUNDS);
        for duel in &mut bracket.duels {
            limit(&mut duel.round, 1, MAX_ROUNDS);
            duel.heats.iter_mut().for_each(number);
            duel.winner.iter_mut().for_each(|side| limit(side, 0, 1));
            for side in &mut duel.sides {
                if let ResultDuelSide::Entrant {
                    seed, laps, time_s, ..
                } = side
                {
                    limit(seed, 1, 1 << MAX_ROUNDS);
                    count(laps);
                    time_s.iter_mut().for_each(time);
                }
            }
        }
    }
    if let Some(gauges) = &mut result.gauges {
        if let Some(fuel) = &mut gauges.fuel {
            rate(&mut fuel.per_lap);
            percent(&mut fuel.low_level);
        }
        if let Some(tires) = &mut gauges.tires {
            rate(&mut tires.per_lap);
            percent(&mut tires.worn_level);
            time(&mut tires.change_s);
        }
    }
    if let Some(marks) = &mut result.marks_per_lap {
        limit(marks, 1, MAX_MARKS as u32);
    }
}

fn hold_entry(entry: &mut ResultEntry) {
    number(&mut entry.position);
    entry.lane.iter_mut().for_each(lane);
    count(&mut entry.laps);
    for time_s in [
        &mut entry.time_s,
        &mut entry.best_lap_s,
        &mut entry.reaction_s,
        &mut entry.start_gap_s,
        &mut entry.named_best_lap_s,
    ] {
        time_s.iter_mut().for_each(time);
    }
    if let Some(marks) = &mut entry.metre_lap {
        limit(marks, 0, MAX_MARKS);
    }
    time(&mut entry.penalty_s);
    entry.heats.iter_mut().for_each(count);
    entry.seed.iter_mut().for_each(number);
    entry.lap_times_s.iter_mut().for_each(time);
    for lap in &mut entry.timed_laps {
        time(&mut lap.time_s);
        time(&mut lap.end_s);
    }
    entry.laps_off_pace.iter_mut().for_each(number);
    for run in &mut entry.runs {
        number(&mut run.run);
        lane(&mut run.lane);
        count(&mut run.laps);
        count(&mut run.timed_laps);
    }
    signed(&mut entry.untimed_laps);
    count(&mut entry.laps_deducted);
    for lap in &mut entry.lap_timing {
        number(&mut lap.lap);
        lap.sectors_s.truncate(MAX_SECTORS);
        lap.sectors_s.iter_mut().flatten().for_each(time);
        lap.top_speed_m_s.iter_mut().for_each(rate);
    }
    if let Some(scale) = &mut entry.scale {
        limit(scale, 1, 1_000);
    }
    for stop in &mut entry.pit_stops {
        count(&mut stop.lap);
        clock(&mut stop.at_s);
        time(&mut stop.stood_s);
    }
    for change in &mut entry.driver_changes {
        clock(&mut change.at_s);
        number(&mut change.lap);
    }
    if let Some(ResultTires {
        changes,
        penalty_s,
        worn_laps,
        wrong_type_laps,
    }) = &mut entry.tires
    {
        for change in changes {
            count(&mut change.lap);
            clock(&mut change.at_s);
        }
        time(penalty_s);
        count(worn_laps);
        count(wrong_type_laps);
    }
    if let Some(out) = &mut entry.knocked_out {
        count(&mut out.lap);
        time(&mut out.at_s);
        number(&mut out.section);
    }
    if let Some(shared) = &mut entry.shared_place {
        number(&mut shared.from);
        number(&mut shared.to);
    }
    if let Some(levels) = &mut entry.levels {
        levels.start.fuel.iter_mut().for_each(percent);
        levels.start.tires.iter_mut().for_each(percent);
        for lap in &mut levels.laps {
            time(&mut lap.at_s);
            lap.fuel.iter_mut().for_each(percent);
            lap.tires.iter_mut().for_each(percent);
            lap.pace.iter_mut().for_each(rate);
        }
        for refuel in &mut levels.refuels {
            time(&mut refuel.from_s);
            time(&mut refuel.to_s);
            percent(&mut refuel.from);
            percent(&mut refuel.to);
        }
    }
}

fn hold_event(event: &mut ResultEvent) {
    clock(&mut event.at_s);
    count(&mut event.lap);
    event.lane.iter_mut().for_each(lane);
    event.lanes.iter_mut().for_each(lane);
    event.time_s.iter_mut().for_each(time);
    event.duration_s.iter_mut().for_each(time);
    event.position.iter_mut().for_each(number);
    event.penalty.iter_mut().for_each(count);
    event.correction.iter_mut().for_each(count);
    event.sector.iter_mut().for_each(number);
    event.speed_m_s.iter_mut().for_each(rate);
    event.run.iter_mut().for_each(number);
}

/// Holds `value` to `least` to `most`. A NaN, which JSON cannot say, stays.
fn limit<T: PartialOrd>(value: &mut T, least: T, most: T) {
    if *value < least {
        *value = least;
    } else if *value > most {
        *value = most;
    }
}

/// How many there are.
fn count(value: &mut usize) {
    limit(value, 0, MAX_COUNT);
}

/// Which one it is, counting from 1.
fn number(value: &mut usize) {
    limit(value, 1, MAX_COUNT);
}

fn lane(value: &mut usize) {
    limit(value, 1, MAX_LANES);
}

/// Laps more or, below 0, fewer.
fn signed(value: &mut i64) {
    limit(value, -(MAX_COUNT as i64), MAX_COUNT as i64);
}

fn time(seconds: &mut f64) {
    limit(seconds, 0.0, MAX_TIME_S);
}

/// A race clock, below 0 before the start.
fn clock(seconds: &mut f64) {
    limit(seconds, -MAX_TIME_S, MAX_TIME_S);
}

fn millis(value: &mut u64) {
    limit(value, 0, MAX_TIME_S as u64 * 1_000);
}

fn percent(value: &mut f64) {
    limit(value, 0.0, 100.0);
}

fn rate(value: &mut f64) {
    limit(value, 0.0, MAX_RATE);
}
