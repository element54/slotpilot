//! Quiz questions made of the facts that suit it: the fact is the right
//! answer's, and the wrong ones are drivers, lanes, weekdays or numbers
//! that could be it.
//!
//! No wrong answer is right as well: only facts with one driver, lane or
//! day alone on top are asked for, and wrong numbers are far enough off.
//! Nothing is said of whoever stands in a wrong answer.

use std::collections::BTreeSet;

use serde::Serialize;

use super::known::Known;
use super::races::LUCKY_STARTS;
use super::{Found, FunFact};
use crate::results::{ResultDriver, ResultProfile};

/// The answers of a question: as many as this, or one less.
const ANSWERS: usize = 4;
const FEWEST_ANSWERS: usize = 3;
/// Drivers in wrong answers have so many race days and laps, and are among
/// so many with the most races, so that everybody knows them.
const RACE_DAYS: usize = 3;
const LAPS: u64 = 100;
const WELL_KNOWN: usize = 8;
/// A wrong number is so many percent of the next lower one, at least two
/// more, and so many for the speed, which nobody takes for 900 km/h.
const APART_PERCENT: u64 = 160;
const SPEED_APART_PERCENT: u64 = 135;

/// A question with its answers; `fact` says what is asked and explains the
/// right answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Quiz {
    pub fact: FunFact,
    /// Three or four, in the order shown.
    pub answers: Vec<QuizAnswer>,
    /// Which of `answers` is right, counting from 0.
    pub right: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QuizAnswer {
    Driver {
        driver: ResultDriver,
    },
    Lane {
        lane: usize,
    },
    /// 1 for Monday to 7 for Sunday.
    Weekday {
        weekday: i64,
    },
    /// What the fact has in the place of its own number, in its unit.
    Number {
        value: f64,
    },
}

/// The question about `found`, if its fact suits one and there are enough
/// wrong answers.
pub(super) fn quiz(known: &Known, found: &Found) -> Option<Quiz> {
    let number = |value: u64, unit: f64, apart: u64| {
        let chance = known.chance(&format!("quiz/{}", found.id));
        let (numbers, right) = numbers(value, apart, chance)?;
        let answers = numbers.into_iter().map(|value| QuizAnswer::Number {
            value: value as f64 / unit,
        });
        Some((answers.collect(), right))
    };
    let count = |value: usize| number(value as u64, 1.0, APART_PERCENT);
    let who = |right: &ResultDriver, not: &BTreeSet<i64>| {
        let wrong = drivers(known, found, right, not);
        let answer = |driver: &ResultDriver| QuizAnswer::Driver {
            driver: driver.clone(),
        };
        shuffled(
            known,
            found,
            answer(right),
            wrong.iter().copied().map(answer),
        )
    };
    let nobody = BTreeSet::new();
    let lane = |right: usize, lanes: BTreeSet<usize>| {
        let wrong = lanes.into_iter().filter(|&lane| lane != right);
        let wrong = wrong.map(|lane| QuizAnswer::Lane { lane });
        shuffled(known, found, QuizAnswer::Lane { lane: right }, wrong)
    };
    let (answers, right) = match &found.fact {
        FunFact::Distance { metres, .. } => number(*metres, 1.0, APART_PERCENT),
        FunFact::BusiestDay { laps, .. } => number(*laps, 1.0, APART_PERCENT),
        FunFact::DrivingTime { seconds } | FunFact::UndisturbedRace { seconds, .. } => {
            number(*seconds, 1.0, APART_PERCENT)
        }
        FunFact::PhotoFinish { gap_s, .. } => {
            number((gap_s * 1_000.0).round() as u64, 1_000.0, APART_PERCENT)
        }
        FunFact::ScaledSpeed { metres_per_s, .. } => number(
            (metres_per_s * 1_000.0).round() as u64,
            1_000.0,
            SPEED_APART_PERCENT,
        ),
        FunFact::LeadChanges { changes, .. } => count(*changes),
        FunFact::ChaosRecord { pauses, .. } => count(*pauses),
        FunFact::WinningStreak { driver, .. }
        | FunFact::MostLapsInADay { driver, .. }
        | FunFact::MostLoyal { driver, .. }
        | FunFact::StartToFinish { driver, .. }
        | FunFact::RainKing { driver, .. } => who(driver, &nobody),
        FunFact::FastestReaction {
            driver,
            track,
            time_s,
            ..
        } => who(driver, &reacted_within(known, track.as_ref(), *time_s)),
        FunFact::LuckyLane { track, lane: l, .. } => {
            lane(*l, lanes(known, track.as_ref(), LUCKY_STARTS))
        }
        FunFact::MostDrivenLane { track, lane: l, .. }
        | FunFact::FavouriteLane { track, lane: l, .. } => {
            lane(*l, lanes(known, track.as_ref(), 1))
        }
        FunFact::BusiestTime { weekday, .. } => {
            let wrong = (1..=7).filter(|day| day != weekday);
            let wrong = wrong.map(|weekday| QuizAnswer::Weekday { weekday });
            let right = QuizAnswer::Weekday { weekday: *weekday };
            shuffled(known, found, right, wrong)
        }
        _ => None,
    }?;
    Some(Quiz {
        fact: found.fact.clone(),
        answers,
        right,
    })
}

/// `right` among up to three of `wrong`, picked and shuffled by the chance
/// of the day, and where it is.
fn shuffled(
    known: &Known,
    found: &Found,
    right: QuizAnswer,
    wrong: impl Iterator<Item = QuizAnswer>,
) -> Option<(Vec<QuizAnswer>, usize)> {
    let chance = |answer: &QuizAnswer, what: &str| {
        let answer = match answer {
            QuizAnswer::Driver { driver } => driver.id,
            QuizAnswer::Lane { lane } => *lane as i64,
            QuizAnswer::Weekday { weekday } => *weekday,
            QuizAnswer::Number { value } => *value as i64,
        };
        known.chance(&format!("{what}/{}/{answer}", found.id))
    };
    let mut answers: Vec<QuizAnswer> = wrong.collect();
    answers.sort_by_cached_key(|answer| chance(answer, "pick"));
    answers.truncate(ANSWERS - 1);
    answers.push(right.clone());
    answers.sort_by_cached_key(|answer| chance(answer, "place"));
    let place = answers.iter().position(|answer| *answer == right)?;
    (answers.len() >= FEWEST_ANSWERS).then_some((answers, place))
}

/// The drivers for wrong answers about `right`, none of `not` among them,
/// and none who is called the same.
fn drivers<'a>(
    known: &'a Known,
    found: &Found,
    right: &ResultDriver,
    not: &BTreeSet<i64>,
) -> Vec<&'a ResultDriver> {
    let mut drivers: Vec<_> = known
        .careers()
        .filter(|(driver, career)| {
            driver.id != right.id
                && !not.contains(&driver.id)
                && career.race_days.len() >= RACE_DAYS
                && career.laps >= LAPS
        })
        .collect();
    drivers.sort_by_cached_key(|(driver, career)| {
        let chance = known.chance(&format!("quiz/{}/{}", found.id, driver.id));
        (std::cmp::Reverse(career.races), chance)
    });
    let mut names = BTreeSet::from([right.shown_name()]);
    drivers.retain(|(driver, _)| names.insert(driver.shown_name()));
    drivers.truncate(WELL_KNOWN);
    drivers.into_iter().map(|(driver, _)| driver).collect()
}

/// Whoever reacted as fast on `track` in any way, such as before the green
/// or in qualifying: not told of, but no wrong answer either.
fn reacted_within(known: &Known, track: Option<&ResultProfile>, time_s: f64) -> BTreeSet<i64> {
    let runs = known.runs().map(|(_, run)| run);
    let runs = runs.filter(|run| track.is_none_or(|track| track.id == run.track.id));
    let entries = runs.flat_map(|run| &run.entries);
    let fast = entries.filter(|entry| entry.reaction_s.is_some_and(|time| time < time_s + 0.001));
    fast.filter_map(|entry| Some(entry.driver.as_ref()?.id))
        .collect()
}

/// The lanes of `track` (of the only one without) raced on so often.
fn lanes(known: &Known, track: Option<&ResultProfile>, starts: usize) -> BTreeSet<usize> {
    let mut lanes = std::collections::BTreeMap::<usize, usize>::new();
    for (_, run) in known.runs() {
        if track.is_none_or(|track| track.id == run.track.id) {
            let driven = run.entries.iter().filter(|entry| entry.total_laps > 0);
            for lane in driven.filter_map(|entry| entry.lane) {
                *lanes.entry(lane).or_default() += 1;
            }
        }
    }
    lanes.retain(|_, count| *count >= starts);
    lanes.into_keys().collect()
}

/// Four numbers, each `apart` percent of the one before and at least two
/// more, with `right` among them at a place by `chance`; `None` for zero.
fn numbers(right: u64, apart: u64, chance: u64) -> Option<([u64; ANSWERS], usize)> {
    let lower = |of: u64| {
        let lower = (of * 100 / apart).min(of.saturating_sub(2));
        (lower > 0).then_some(lower)
    };
    let higher = |of: u64| (of * apart).div_ceil(100).max(of + 2);
    let below: Vec<u64> = std::iter::successors(lower(right), |&of| lower(of))
        .take(chance as usize % ANSWERS)
        .collect();
    let place = below.len();
    let mut numbers = [right; ANSWERS];
    for (index, number) in below.into_iter().enumerate() {
        numbers[place - 1 - index] = number;
    }
    for index in place + 1..ANSWERS {
        numbers[index] = higher(numbers[index - 1]);
    }
    (right > 0).then_some((numbers, place))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_numbers_are_clearly_off_and_never_nothing() {
        // 1,000 / 1.6 = 625, / 1.6 = 390; 1,000 * 1.6 = 1,600, 2,560.
        assert_eq!(
            numbers(1_000, 160, 1),
            Some(([625, 1_000, 1_600, 2_560], 1))
        );
        assert_eq!(numbers(1_000, 160, 6), Some(([390, 625, 1_000, 1_600], 2)));
        assert_eq!(numbers(1_000, 160, 0).unwrap().1, 0);
        // Of 5 there is 3 below and 1, then nothing.
        assert_eq!(numbers(5, 160, 3), Some(([1, 3, 5, 8], 2)));
        assert_eq!(numbers(1, 160, 3), Some(([1, 3, 5, 8], 0)));
        assert_eq!(numbers(0, 160, 3), None);
        for right in 1..500 {
            for chance in 0..4 {
                let (numbers, place) = numbers(right, 160, chance).unwrap();
                assert_eq!(numbers[place], right);
                assert!(
                    numbers.windows(2).all(|pair| pair[1] >= pair[0] + 2),
                    "{numbers:?}"
                );
            }
        }
    }
}
