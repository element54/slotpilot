//! Round numbers just reached or soon to come.

use serde::Serialize;

use super::known::Known;
use super::{Facts, FunFact};
use crate::calendar::Day;

/// What is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum MilestoneOf {
    Laps,
    Races,
    Wins,
}

/// For so many days a round number is just reached.
const JUST_DAYS: i64 = 30;
/// Whoever drove in so many days may reach the next one soon.
const ACTIVE_DAYS: i64 = 60;
/// Soon are laps when at most one in so many is left, and races and wins
/// when so many are.
const SOON_LAPS: u64 = 50;
const SOON_RACES: u64 = 3;

impl MilestoneOf {
    pub(super) const ALL: [Self; 3] = [Self::Laps, Self::Races, Self::Wins];

    /// The round numbers: these, then on in steps of the last.
    fn rounds(self) -> (&'static [u64], u64) {
        match self {
            Self::Laps => (
                &[
                    1_000, 2_500, 5_000, 7_500, 10_000, 15_000, 20_000, 25_000, 30_000, 40_000,
                    50_000, 75_000, 100_000,
                ],
                50_000,
            ),
            Self::Races => (&[25, 50, 75, 100, 150, 200, 250, 300, 400, 500], 250),
            Self::Wins => (&[10, 25, 50, 75, 100, 150, 200, 250, 300, 400, 500], 250),
        }
    }
}

/// The last round number up to `count`.
pub(super) fn last_round(of: MilestoneOf, count: u64) -> Option<u64> {
    let (listed, step) = of.rounds();
    let top = *listed.last()?;
    if count >= top {
        return Some(top + (count - top) / step * step);
    }
    listed
        .iter()
        .rev()
        .find(|&&number| number <= count)
        .copied()
}

/// The first round number after `count`.
fn next_round(of: MilestoneOf, count: u64) -> u64 {
    let (listed, step) = of.rounds();
    let top = listed.last().copied().unwrap_or(0);
    let listed = listed.iter().find(|&&number| number > count).copied();
    listed.unwrap_or_else(|| top + (count.saturating_sub(top) / step + 1) * step)
}

/// How many are left from `count` to `next`, if it comes soon.
fn left(of: MilestoneOf, count: u64, next: u64) -> Option<u64> {
    let soon = match of {
        MilestoneOf::Laps => next / SOON_LAPS,
        MilestoneOf::Races | MilestoneOf::Wins => SOON_RACES,
    };
    Some(next - count).filter(|&left| left <= soon)
}

/// Laps, races and wins of the drivers, laps and races of the track. When
/// the track reached a round number of laps is a fact of its own
/// ([`super::laps::round_lap`]).
pub(super) fn milestone(known: &Known) -> Facts {
    let today = known.today;
    let within = |day: Day, days: i64| (0..=days).contains(&(today.0 - day.0));
    let mut found = Vec::new();
    let mut add = |who: String, driver: Option<_>, of, number, day: Option<Day>, remaining| {
        found.push((
            format!("{who}/{of:?}/{number}"),
            FunFact::Milestone {
                of,
                driver,
                number,
                day,
                remaining,
            },
        ));
    };
    for (driver, career) in known.careers() {
        let active = career.last.is_some_and(|last| within(last, ACTIVE_DAYS));
        for of in MilestoneOf::ALL {
            let count = career.count(of);
            let who = || (driver.id.to_string(), Some(driver.clone()));
            let next = next_round(of, count);
            if let Some(left) = left(of, count, next).filter(|_| active) {
                let (who, driver) = who();
                add(who, driver, of, next, None, left);
            }
            if let Some(&(number, day)) = career.reached.get(&of)
                && within(day, JUST_DAYS)
            {
                let (who, driver) = who();
                add(who, driver, of, number, Some(day), 0);
            }
        }
    }

    let track = || "track".to_owned();
    let races: Vec<Day> = known
        .runs()
        .filter(|(_, run)| run.race)
        .map(|(own, _)| own.day)
        .collect();
    let laps = known.all.totals.laps;
    let last_lap = known.laps().laps.iter().map(|sum| sum.day).max();
    if last_lap.is_some_and(|day| within(day, ACTIVE_DAYS)) {
        let next = next_round(MilestoneOf::Laps, laps);
        if let Some(left) = left(MilestoneOf::Laps, laps, next) {
            add(track(), None, MilestoneOf::Laps, next, None, left);
        }
    }
    let of = MilestoneOf::Races;
    let count = races.len() as u64;
    let next = next_round(of, count);
    if let Some(left) = left(of, count, next)
        && races.last().is_some_and(|&day| within(day, ACTIVE_DAYS))
    {
        add(track(), None, of, next, None, left);
    }
    if let Some(number) = last_round(of, count) {
        let day = races[number as usize - 1];
        if within(day, JUST_DAYS) {
            add(track(), None, of, number, Some(day), 0);
        }
    }
    found
}
