//! Which laps and which heats belong to which race. The tables do not refer
//! to each other, so what was driven has to agree to the millisecond, and
//! only one race may fit; everything else stays without a race.

use std::collections::HashMap;

use crate::model::*;
use crate::time::LocalDateTime;

const DAY_MS: i64 = 86_400_000;

/// Gives entries of races their laps and lanes. Laps of races and
/// qualifyings left over stay in their session.
pub(super) fn laps_to_races(model: &mut Model) {
    // Where a stint and an entry are.
    type Place = (usize, usize);
    // Entries by what has to agree.
    let mut entries: HashMap<(RunKind, &str, u32, Option<u32>), Vec<Place>> = HashMap::new();
    for (r, race) in model.races.iter().enumerate() {
        for (e, entry) in race.entries.iter().enumerate() {
            if let Some(name) = &entry.name {
                let of = (entry.kind, name.as_str(), entry.laps, entry.total_ms);
                entries.entry(of).or_default().push((r, e));
            }
        }
    }
    let mut pairs: Vec<(Place, Place)> = Vec::new();
    for (s, session) in model.sessions.iter().enumerate() {
        let (Some(kind), Some(start)) = (session.kind, session.started_at) else {
            continue;
        };
        for (t, stint) in session.stints.iter().enumerate() {
            let (Some(name), Some(last)) = (&stint.name, stint.laps.last()) else {
                continue;
            };
            if last.total_ms.is_none() {
                continue;
            }
            let of = (kind, name.as_str(), last.number, last.total_ms);
            for &(r, e) in entries.get(&of).into_iter().flatten() {
                let race = &model.races[r];
                if race.track == session.track
                    && (0..DAY_MS).contains(&race.ended_at.ms_since(start))
                    && best_fits(&race.entries[e], stint)
                {
                    pairs.push(((s, t), (r, e)));
                }
            }
        }
    }
    let mut of_stint: HashMap<Place, usize> = HashMap::new();
    let mut of_entry: HashMap<Place, usize> = HashMap::new();
    for (stint, entry) in &pairs {
        *of_stint.entry(*stint).or_default() += 1;
        *of_entry.entry(*entry).or_default() += 1;
    }
    let clear: HashMap<Place, Place> = pairs
        .into_iter()
        .filter(|(stint, entry)| of_stint[stint] == 1 && of_entry[entry] == 1)
        .collect();
    model.warn(
        WarningKind::LapsAmbiguous,
        None,
        of_stint.len() - clear.len(),
    );
    let mut left = 0;
    for (s, session) in model.sessions.iter_mut().enumerate() {
        let stints = std::mem::take(&mut session.stints);
        for (t, stint) in stints.into_iter().enumerate() {
            if let Some(&(r, e)) = clear.get(&(s, t)) {
                let race = &mut model.races[r];
                if let Some(start) = start_of(&stint) {
                    // The stints of a race began together.
                    race.started_at = match race.start_is {
                        StartIs::Measured => race.started_at.min(start),
                        StartIs::Estimated => start,
                    };
                    race.start_is = StartIs::Measured;
                }
                race.entries[e].lane = stint.slot.lane();
                race.entries[e].stint = Some(stint);
            } else {
                if matches!(session.kind, Some(RunKind::Race | RunKind::Qualifying)) {
                    left += stint.laps.len();
                }
                session.stints.push(stint);
            }
        }
    }
    model.sessions.retain(|session| !session.stints.is_empty());
    model.warn(WarningKind::LapsWithoutResult, None, left);
}

/// Whether the best lap of a result can be one of the stint.
fn best_fits(entry: &Entry, stint: &Stint) -> bool {
    let best = stint.laps.iter().map(|lap| lap.time_ms).min();
    let last = stint.laps.last().map_or(0, |lap| lap.number as usize);
    match (entry.best_ms, best) {
        // It may be a lap that was not stored.
        (Some(result), Some(laps)) => result == laps || (stint.laps.len() < last && result < laps),
        _ => true,
    }
}

/// When the race of a stint began, by the clock kept with its laps.
fn start_of(stint: &Stint) -> Option<LocalDateTime> {
    let mut laps = stint.laps.iter();
    laps.find_map(|lap| lap.ended_at?.minus_ms(lap.total_ms?.into()))
}

/// Finds the race that is the result of each heat of the race days, and
/// takes the lanes from there.
pub(super) fn heats_to_races(model: &mut Model) {
    // Races by the day they ended, a driver and that driver's best lap.
    let mut races: HashMap<(i64, &str, Option<u32>), Vec<usize>> = HashMap::new();
    for (r, race) in model.races.iter().enumerate() {
        let day = race.ended_at.date().day_number();
        for line in race.entries.iter().filter(|e| e.kind == RunKind::Race) {
            if let Some(name) = &line.name {
                races.entry((day, name, line.best_ms)).or_default().push(r);
            }
        }
    }
    let mut found: Vec<Option<usize>> = Vec::new();
    let mut heats_of = HashMap::<usize, usize>::new();
    let days = || model.groups.iter().flat_map(|group| &group.days);
    for day in days() {
        let number = day.date.day_number();
        for heat in &day.heats {
            let mut lines = heat.entries.iter();
            let first = lines.find_map(|e| Some((e.name.as_deref()?, e.result?)));
            // A race day may go on after midnight.
            let near = [number, number + 1].into_iter().filter_map(|day| {
                let (name, result) = first?;
                races.get(&(day, name, result.best_ms))
            });
            let near = near.flatten();
            let mut fit = near.filter(|&&r| is_result_of_heat(&model.races[r], heat));
            let race = match (fit.next(), fit.next()) {
                (Some(&race), None) => Some(race),
                _ => None,
            };
            if let Some(race) = race {
                *heats_of.entry(race).or_default() += 1;
            }
            found.push(race);
        }
    }
    let mut found = found.into_iter();
    let (mut without, mut corrected, mut lanes_differ) = (0, 0, 0);
    let heats = model.groups.iter_mut().flat_map(|group| &mut group.days);
    for heat in heats.flat_map(|day| &mut day.heats) {
        let race = found.next().flatten().filter(|race| heats_of[race] == 1);
        let driven = heat.entries.iter().any(|entry| entry.result.is_some());
        let Some(race) = race else {
            without += usize::from(driven);
            continue;
        };
        let race = &mut model.races[race];
        heat.race = Some(race.key.clone());
        for entry in &heat.entries {
            let Some(result) = entry.result else { continue };
            let Some(line) = line_of(&race.entries, entry) else {
                continue;
            };
            let line = &mut race.entries[line];
            if line.laps != result.laps {
                line.corrected_laps = Some(result.laps);
                corrected += 1;
            }
            match line.lane {
                Some(lane) => lanes_differ += usize::from(entry.lane.is_some_and(|l| l != lane)),
                None => line.lane = entry.lane,
            }
        }
    }
    model.warn(WarningKind::HeatsWithoutRace, None, without);
    model.warn(WarningKind::LapsCorrected, None, corrected);
    model.warn(WarningKind::LanesDiffer, None, lanes_differ);
}

fn is_result_of_heat(race: &Race, heat: &Heat) -> bool {
    let mut driven = heat
        .entries
        .iter()
        .filter(|e| e.result.is_some())
        .peekable();
    driven.peek().is_some() && driven.all(|entry| line_of(&race.entries, entry).is_some())
}

/// The line of a race that is the result of an entry of a heat. Race
/// control may have corrected the laps of the heat, but never the times.
fn line_of(lines: &[Entry], entry: &HeatEntry) -> Option<usize> {
    let result = entry.result?;
    let name = entry.name.as_ref()?;
    lines.iter().position(|line| {
        line.kind == RunKind::Race
            && line.name.as_ref() == Some(name)
            && result.best_ms == line.best_ms
            && match result.total_ms {
                Some(total) => line.total_ms == Some(total),
                None => line.laps == result.laps,
            }
    })
}
