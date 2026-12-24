//! What happened on this day of the year, years ago. A 29 February has its
//! anniversary only on a 29 February.

use std::collections::BTreeMap;

use super::known::Known;
use super::{Facts, FunFact, alone_on_top};
use crate::calendar::Day;

/// The races a driver needs for their first one to be a fact.
const RACES_SINCE: usize = 10;

/// How many years before `today` `day` was, if on the same day of the year.
fn years_ago(today: Day, day: Day) -> Option<i64> {
    let ((year, month, date), then) = (today.civil(), day.civil());
    (then.1 == month && then.2 == date && then.0 < year).then(|| year - then.0)
}

/// A race day with a race of two starters or more.
pub(super) fn on_this_day(known: &Known) -> Facts {
    struct Held {
        races: usize,
        contested: bool,
        wins: BTreeMap<i64, usize>,
        /// Races of which it is not known who won.
        unknown: usize,
    }
    let mut days: BTreeMap<Day, Held> = BTreeMap::new();
    let mut first = None;
    for (own, run) in known.runs().filter(|(_, run)| run.race) {
        first = Some(first.map_or(own.day, |first: Day| first.min(own.day)));
        if years_ago(known.today, own.day).is_none() {
            continue;
        }
        let held = days.entry(own.day).or_insert_with(|| Held {
            races: 0,
            contested: false,
            wins: BTreeMap::new(),
            unknown: 0,
        });
        held.races += 1;
        held.contested |= run.entries.len() > 1;
        let first = run.entries.iter().filter(|entry| entry.place == Some(1));
        let won: Vec<i64> = first
            .flat_map(|entry| entry.people().map(|driver| driver.id))
            .collect();
        held.unknown += usize::from(won.is_empty());
        for id in won {
            *held.wins.entry(id).or_default() += 1;
        }
    }
    let laps = known.laps();
    let mut found = Vec::new();
    for (day, held) in days.into_iter().filter(|(_, held)| held.contested) {
        let driven = (laps.laps.iter()).filter(|sum| sum.day == day);
        let deleted = (laps.deleted.iter()).filter(|sum| sum.day == day);
        let laps =
            driven.map(|sum| sum.laps).sum::<u64>() + deleted.map(|sum| sum.laps).sum::<u64>();
        // Not in the lap log yet, just after an update or an import.
        if laps == 0 {
            continue;
        }
        let winner = alone_on_top(held.wins, |&(_, wins)| wins)
            .filter(|&(id, wins)| wins > held.unknown && known.career(id).is_some());
        found.push((
            day.to_string(),
            FunFact::OnThisDay {
                day,
                years: years_ago(known.today, day).unwrap_or_default(),
                races: held.races,
                laps,
                winner: winner.map(|(id, _)| known.name(id).clone()),
                wins: winner.map_or(0, |(_, wins)| wins),
                first: first == Some(day),
            },
        ));
    }
    found
}

/// The first race of a driver.
pub(super) fn first_race(known: &Known) -> Facts {
    let careers = known.careers();
    careers
        .filter(|(_, career)| career.races >= RACES_SINCE)
        .filter_map(|(driver, career)| {
            let day = career.first_race?;
            Some((
                driver.id.to_string(),
                FunFact::FirstRace {
                    driver: driver.clone(),
                    day,
                    years: years_ago(known.today, day)?,
                    races: career.races,
                },
            ))
        })
        .collect()
}
