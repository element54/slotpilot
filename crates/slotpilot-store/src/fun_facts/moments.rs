//! Facts of races driven with SlotPilot, from what only their events and
//! gauges tell ([`crate::race_moments`]): who led and who caught up,
//! reactions, chaos, pit stops, fuel and rain. Results of other race
//! programs do not tell them, so they are left out: that nothing happened
//! in them is not known.
//!
//! Chaos is nobody's: its facts name no one.

use std::collections::{BTreeMap, BTreeSet};

use super::known::Known;
use super::{Facts, FunFact, alone_on_top};
use crate::activity::{OwnRun, Starter, starter_of};
use crate::race_moments::{EntryMoments, RaceMoments};
use crate::results::ResultKind;
use crate::statistics::{EntryFacts, RunFacts};

/// What is told of the most of all races or heats takes so many of them.
const RACES: usize = 20;
/// Catching up: so many places since the first lap, in a race of so many
/// laps, of so many races where that is known.
const PLACES_GAINED: usize = 3;
const CATCH_UP_LAPS: usize = 10;
const CATCH_UP_RACES: usize = 10;
/// The most lead changes: at least so many.
const LEAD_CHANGES: usize = 5;
/// The most races won without ever giving the lead away.
const LED_WINS: usize = 3;
/// The fastest reaction: of so many on the track. Shorter ones were a
/// guess, no reaction; longer ones are a car that began its lap behind the
/// line or did not get away.
const REACTIONS: usize = 20;
const REACTION_S: std::ops::RangeInclusive<f64> = 0.1..=1.5;
/// The most turbulent race: paused so often, by chaos at least once.
const PAUSES: usize = 5;
/// The longest race without a pause: so long, with so many others that had
/// one, else it is nothing special.
const UNDISTURBED_S: f64 = 600.0;
const DISTURBED_RACES: usize = 5;
/// The fastest pit stop: of so many with new tires or so much fuel, in
/// percent of a full tank.
const STOPS: usize = 10;
const STOP_FUEL: f64 = 50.0;
/// An almost empty tank at the finish: so much at most and at least, in
/// percent, of so many finishes where it is known.
const LAST_DROP: std::ops::RangeInclusive<f64> = 0.05..=5.0;
const LAST_DROP_FINISHES: usize = 10;
/// The rain king: so many wins in the rain, of so many races in it.
const RAIN_WINS: usize = 3;
const RAIN_RACES: usize = 5;

/// A race or heat with its moments.
type Told<'a> = (&'a OwnRun, &'a RunFacts, &'a RaceMoments);

fn told<'a>(known: &Known<'a>) -> impl Iterator<Item = Told<'a>> + use<'a> {
    known
        .runs()
        .filter_map(|(own, run)| Some((own, run, run.moments.as_deref()?)))
}

/// Every entry of a race with its moments.
fn entries<'a>(
    (own, run, moments): Told<'a>,
) -> impl Iterator<Item = (&'a OwnRun, &'a RunFacts, &'a EntryFacts, &'a EntryMoments)> {
    (run.entries.iter().zip(&moments.entries)).map(move |(entry, told)| (own, run, entry, told))
}

fn is_heat(run: &RunFacts) -> bool {
    run.kind == ResultKind::Heat
}

/// What it is about: an entry of a result.
fn about(run: &RunFacts, who: &Starter) -> String {
    let who = match (&who.driver, &who.team) {
        (Some(driver), _) => driver.id.to_string(),
        (None, team) => team.clone().unwrap_or_default(),
    };
    format!("{}/{who}", run.result)
}

/// The most places gained from the end of the first lap to the result;
/// each race with as many.
pub(super) fn catch_up(known: &Known) -> Facts {
    let races: Vec<Told> = told(known)
        .filter(|(.., told)| told.lead.is_some())
        .collect();
    if races.len() < CATCH_UP_RACES {
        return Vec::new();
    }
    let mut found: Vec<(usize, (String, FunFact))> = Vec::new();
    for (own, run, entry, told) in races.into_iter().flat_map(entries) {
        let (Some(from), Some(to)) = (told.first_lap_place, told.place) else {
            continue;
        };
        let gained = from.saturating_sub(to);
        if gained < PLACES_GAINED || entry.total_laps < CATCH_UP_LAPS || !told.finished {
            continue;
        }
        let Some(who) = known.starter(&starter_of(entry)) else {
            continue;
        };
        let heat = is_heat(run);
        let about = about(run, &who);
        let day = own.day;
        let fact = FunFact::CatchUp {
            who,
            day,
            heat,
            from,
            to,
        };
        found.push((gained, (about, fact)));
    }
    let most = found.iter().map(|(gained, _)| *gained).max();
    found.retain(|(gained, _)| Some(*gained) == most);
    found.into_iter().map(|(_, fact)| fact).collect()
}

pub(super) fn lead_changes(known: &Known) -> Facts {
    let races = told(known).filter_map(|(own, run, told)| Some((own, run, told.lead?.changes)));
    let races: Vec<_> = races.collect();
    if races.len() < RACES {
        return Vec::new();
    }
    let most = alone_on_top(races, |race| race.2).filter(|race| race.2 >= LEAD_CHANGES);
    let fact = most.map(|(own, run, changes)| FunFact::LeadChanges {
        day: own.day,
        heat: is_heat(run),
        changes,
        starters: run.entries.len(),
    });
    fact.map(|fact| (String::new(), fact)).into_iter().collect()
}

/// Wins as the statistics count them, so of races and not of heats, and
/// for every driver of a team.
pub(super) fn start_to_finish(known: &Known) -> Facts {
    let mut races = 0;
    let mut wins: BTreeMap<i64, usize> = BTreeMap::new();
    for (_, run, told) in told(known).filter(|(_, run, _)| run.race) {
        let Some(lead) = told.lead else {
            continue;
        };
        races += 1;
        for id in winners(run).filter(|_| lead.start_to_finish) {
            *wins.entry(id).or_default() += 1;
        }
    }
    let most = alone_on_top(wins, |&(_, wins)| wins)
        .filter(|&(id, wins)| wins >= LED_WINS && known.career(id).is_some());
    let fact = most.filter(|_| races >= RACES).map(|(id, wins)| {
        let driver = known.name(id).clone();
        (id.to_string(), FunFact::StartToFinish { driver, wins })
    });
    fact.into_iter().collect()
}

fn winners(run: &RunFacts) -> impl Iterator<Item = i64> {
    let first = run.entries.iter().filter(|entry| entry.place == Some(1));
    let ids: BTreeSet<i64> = first
        .flat_map(|entry| entry.people().map(|driver| driver.id))
        .collect();
    ids.into_iter()
}

/// Per track: how far the cars stand from the line differs.
pub(super) fn fastest_reaction(known: &Known) -> Facts {
    let mut tracks: BTreeMap<&str, Vec<(i64, i64, &OwnRun)>> = BTreeMap::new();
    for (own, run, entry, told) in told(known).flat_map(entries) {
        let time_s = entry.reaction_s.filter(|time| REACTION_S.contains(time));
        if let (Some(time_s), Some(driver), false) = (time_s, &entry.driver, told.false_start) {
            let ms = (time_s * 1_000.0).round() as i64;
            let of_track = tracks.entry(run.track.id.as_str()).or_default();
            of_track.push((ms, driver.id, own));
        }
    }
    let mut found = Vec::new();
    for (track, reactions) in tracks {
        if reactions.len() < REACTIONS {
            continue;
        }
        let best = alone_on_top(reactions, |&(ms, ..)| -ms);
        let Some((ms, id, own)) = best.filter(|&(_, id, _)| known.career(id).is_some()) else {
            continue;
        };
        let Some(named) = known.track(track) else {
            continue;
        };
        let fact = FunFact::FastestReaction {
            driver: known.name(id).clone(),
            day: own.day,
            track: named,
            time_s: ms as f64 / 1_000.0,
        };
        found.push((track.to_owned(), fact));
    }
    found
}

pub(super) fn chaos_record(known: &Known) -> Facts {
    let races: Vec<Told> = told(known).collect();
    if races.len() < RACES {
        return Vec::new();
    }
    let most = alone_on_top(races, |(.., told)| told.paused)
        .filter(|(.., told)| told.paused >= PAUSES && told.chaos > 0);
    let fact = most.map(|(own, run, told)| FunFact::ChaosRecord {
        day: own.day,
        heat: is_heat(run),
        pauses: told.paused,
        chaos: told.chaos,
    });
    fact.map(|fact| (String::new(), fact)).into_iter().collect()
}

/// The longest race nothing stopped.
pub(super) fn undisturbed_race(known: &Known) -> Facts {
    let (undisturbed, disturbed): (Vec<Told>, Vec<Told>) =
        told(known).partition(|(.., told)| told.undisturbed);
    if undisturbed.len() + disturbed.len() < RACES || disturbed.len() < DISTURBED_RACES {
        return Vec::new();
    }
    let longest = alone_on_top(undisturbed, |(.., told)| told.length_s as u64)
        .filter(|(.., told)| told.length_s >= UNDISTURBED_S);
    let fact = longest.map(|(own, run, told)| FunFact::UndisturbedRace {
        day: own.day,
        heat: is_heat(run),
        seconds: told.length_s as u64,
    });
    fact.map(|fact| (String::new(), fact)).into_iter().collect()
}

/// The shortest stand that gave the car new tires or at least half a tank.
pub(super) fn fastest_pit_stop(known: &Known) -> Facts {
    let mut stops = Vec::new();
    for (own, _, entry, told) in told(known).flat_map(entries) {
        let useful = (told.stops.iter()).filter(|stop| stop.tires || stop.fuel >= STOP_FUEL);
        stops.extend(useful.map(|stop| (own, entry, *stop)));
    }
    if stops.len() < STOPS {
        return Vec::new();
    }
    let ms = |stood_s: f64| (stood_s * 1_000.0).round() as i64;
    let fact =
        alone_on_top(stops, |(.., stop)| -ms(stop.stood_s)).and_then(|(own, entry, stop)| {
            Some(FunFact::FastestPitStop {
                who: known.starter(&starter_of(entry))?,
                day: own.day,
                stood_s: stop.stood_s,
                fuel: stop.fuel.round() as u64,
                tires: stop.tires,
            })
        });
    fact.map(|fact| (String::new(), fact)).into_iter().collect()
}

/// The least fuel left at the finish; each with as little.
pub(super) fn last_drop(known: &Known) -> Facts {
    let mut finishes = Vec::new();
    for (own, run, entry, told) in told(known).flat_map(entries) {
        if let Some(left) = told.fuel_left.filter(|left| *left >= *LAST_DROP.start()) {
            finishes.push(((left * 10.0).round() as u64, own, run, entry));
        }
    }
    if finishes.len() < LAST_DROP_FINISHES {
        return Vec::new();
    }
    let least = finishes.iter().map(|finish| finish.0).min();
    let least = least.filter(|&tenths| tenths as f64 <= LAST_DROP.end() * 10.0);
    let found = finishes
        .into_iter()
        .filter(|finish| Some(finish.0) == least);
    let facts = found.filter_map(|(tenths, own, run, entry)| {
        let who = known.starter(&starter_of(entry))?;
        let about = about(run, &who);
        let fact = FunFact::LastDrop {
            who,
            day: own.day,
            heat: is_heat(run),
            percent: tenths as f64 / 10.0,
        };
        Some((about, fact))
    });
    facts.collect()
}

/// Whoever won most of the races it rained in.
pub(super) fn rain_king(known: &Known) -> Facts {
    let mut races = 0;
    let mut wins: BTreeMap<i64, usize> = BTreeMap::new();
    for (_, run, told) in told(known) {
        if !run.race || !told.rain || run.entries.len() < 2 {
            continue;
        }
        races += 1;
        for id in winners(run) {
            *wins.entry(id).or_default() += 1;
        }
    }
    let most = alone_on_top(wins, |&(_, wins)| wins)
        .filter(|&(id, wins)| wins >= RAIN_WINS && known.career(id).is_some());
    let fact = most.filter(|_| races >= RAIN_RACES).map(|(id, wins)| {
        let driver = known.name(id).clone();
        let fact = FunFact::RainKing {
            driver,
            wins,
            races,
        };
        (id.to_string(), fact)
    });
    fact.into_iter().collect()
}
