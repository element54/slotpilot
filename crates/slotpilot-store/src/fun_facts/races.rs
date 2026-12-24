//! Facts of the races: who met whom, close finishes, streaks, lanes that
//! win.

use std::collections::BTreeMap;

use super::known::Known;
use super::{Facts, FunFact, alone_on_top};
use crate::activity::finish;
use crate::calendar::Day;

/// The most starters: at least so many, after so many races.
const STARTERS: usize = 5;
const STARTERS_RACES: usize = 20;
/// The wins in a row it takes.
const STREAK: usize = 3;
/// A photo finish: at least a thousandth and at most so far apart, of so
/// many races with a finish that is known.
const PHOTO_GAP_S: f64 = 1.0;
const PHOTO_RACES: usize = 20;
/// Rivals: so many races against each other over so many days, each ahead
/// in so many percent of them.
const RIVAL_RACES: usize = 10;
const RIVAL_DAYS: i64 = 365;
const RIVAL_PERCENT: usize = 40;
/// A nemesis: so many races against each other, ahead in so many percent;
/// the other was ahead too and has won races, so nobody is shown up.
const NEMESIS_RACES: usize = 12;
const NEMESIS_PERCENT: usize = 75;
const NEMESIS_AHEAD: usize = 2;
const NEMESIS_WINS: usize = 3;
/// The lucky lane: of so many races, each lane with so many starts, won on
/// so many percent more often than the lanes together.
const LUCKY_RACES: usize = 30;
pub(super) const LUCKY_STARTS: usize = 20;
const LUCKY_MORE_PERCENT: usize = 25;

/// Of races with as many, the first, as in the activity.
pub(super) fn most_starters(known: &Known) -> Facts {
    let most = known.all.most_starters.as_ref();
    let most = most.filter(|most| most.starters >= STARTERS);
    let most = most.filter(|_| known.all.totals.races >= STARTERS_RACES);
    let fact = most.and_then(|most| {
        Some(FunFact::MostStarters {
            day: known.day_of(most.race.result)?,
            starters: most.starters,
        })
    });
    fact.map(|fact| (String::new(), fact)).into_iter().collect()
}

/// The longest streak, if one driver alone has it.
pub(super) fn winning_streak(known: &Known) -> Facts {
    let rows = known.all.winning_streaks.iter();
    let longest = alone_on_top(rows, |row| row.streak.wins)
        .filter(|row| row.streak.wins >= STREAK && known.career(row.driver.id).is_some());
    longest
        .map(|row| {
            let id = row.driver.id;
            let fact = FunFact::WinningStreak {
                driver: known.name(id).clone(),
                wins: row.streak.wins,
                first: row.streak.first,
                last: row.streak.last,
                running: row.streak.running,
            };
            (id.to_string(), fact)
        })
        .into_iter()
        .collect()
}

/// The closest finish of the activity. Times that are equal are left out:
/// in results of other programs they may be a time copied.
pub(super) fn photo_finish(known: &Known) -> Facts {
    let finishes = known.runs().filter(|(_, run)| finish(run).is_some());
    if finishes.count() < PHOTO_RACES {
        return Vec::new();
    }
    let closest = known.all.closest_finish.as_ref();
    let closest = closest.filter(|closest| closest.gap_s >= 0.0005 && closest.gap_s <= PHOTO_GAP_S);
    let fact = closest.and_then(|closest| {
        let names = known
            .starter(&closest.first)
            .zip(known.starter(&closest.second));
        let (first, second) = names.unzip();
        Some(FunFact::PhotoFinish {
            day: known.day_of(closest.race.result)?,
            gap_s: closest.gap_s,
            laps: closest.laps,
            first,
            second,
        })
    });
    fact.map(|fact| (String::new(), fact)).into_iter().collect()
}

/// The races of two drivers against each other, as the statistics compare
/// them ([`duel`](crate::statistics::duel)).
struct Pair {
    drivers: (i64, i64),
    races: usize,
    ahead: (usize, usize),
    first: Day,
    last: Day,
}

fn pairs(known: &Known) -> Vec<Pair> {
    let mut pairs: BTreeMap<(i64, i64), Pair> = BTreeMap::new();
    for (own, run) in known.runs().filter(|(_, run)| run.race) {
        // Everyone in the first entry they are in.
        let mut people: BTreeMap<i64, usize> = BTreeMap::new();
        for (index, entry) in run.entries.iter().enumerate() {
            for driver in entry.people() {
                people.entry(driver.id).or_insert(index);
            }
        }
        people.retain(|&id, _| known.career(id).is_some());
        let rank = |index: usize| run.entries[index].place.unwrap_or(usize::MAX);
        for (&a, &in_a) in &people {
            for (&b, &in_b) in people.range(a + 1..) {
                if in_a == in_b {
                    continue;
                }
                let pair = pairs.entry((a, b)).or_insert(Pair {
                    drivers: (a, b),
                    races: 0,
                    ahead: (0, 0),
                    first: own.day,
                    last: own.day,
                });
                pair.races += 1;
                pair.first = pair.first.min(own.day);
                pair.last = pair.last.max(own.day);
                match rank(in_a).cmp(&rank(in_b)) {
                    std::cmp::Ordering::Less => pair.ahead.0 += 1,
                    std::cmp::Ordering::Greater => pair.ahead.1 += 1,
                    std::cmp::Ordering::Equal => {}
                }
            }
        }
    }
    let pairs = pairs.into_values();
    // Whoever was ahead more often first.
    pairs
        .map(|pair| {
            if pair.ahead.1 > pair.ahead.0 {
                Pair {
                    drivers: (pair.drivers.1, pair.drivers.0),
                    ahead: (pair.ahead.1, pair.ahead.0),
                    ..pair
                }
            } else {
                pair
            }
        })
        .collect()
}

pub(super) fn rivals(known: &Known) -> Facts {
    let pairs = pairs(known).into_iter().filter(|pair| {
        let decided = pair.ahead.0 + pair.ahead.1;
        pair.races >= RIVAL_RACES
            && pair.last.0 - pair.first.0 >= RIVAL_DAYS
            && pair.ahead.1 * 100 >= decided * RIVAL_PERCENT
            && decided * 2 > pair.races
    });
    pairs
        .map(|pair| {
            let (first, second) = pair.drivers;
            (
                format!("{}/{}", first.min(second), first.max(second)),
                FunFact::Rivals {
                    first: known.name(first).clone(),
                    second: known.name(second).clone(),
                    races: pair.races,
                    first_ahead: pair.ahead.0,
                    second_ahead: pair.ahead.1,
                    since: pair.first,
                },
            )
        })
        .collect()
}

pub(super) fn nemesis(known: &Known) -> Facts {
    let pairs = pairs(known).into_iter();
    pairs
        .filter_map(|pair| {
            let (winner, other) = pair.drivers;
            let other_wins = known.career(other)?.wins;
            (pair.races >= NEMESIS_RACES
                && pair.ahead.0 * 100 >= pair.races * NEMESIS_PERCENT
                && pair.ahead.1 >= NEMESIS_AHEAD
                && other_wins >= NEMESIS_WINS)
                .then(|| {
                    (
                        format!("{winner}/{other}"),
                        FunFact::Nemesis {
                            winner: known.name(winner).clone(),
                            other: known.name(other).clone(),
                            races: pair.races,
                            winner_ahead: pair.ahead.0,
                            other_wins,
                        },
                    )
                })
        })
        .collect()
}

/// Per track, of the races of two or more whose lanes are all known.
pub(super) fn lucky_lane(known: &Known) -> Facts {
    struct Held {
        races: usize,
        /// Wins and starts by lane.
        lanes: BTreeMap<usize, (usize, usize)>,
    }
    let mut tracks: BTreeMap<&str, Held> = BTreeMap::new();
    for (_, run) in known.runs() {
        let won = run.entries.iter().any(|entry| entry.place == Some(1));
        let lanes: Option<Vec<usize>> = run.entries.iter().map(|entry| entry.lane).collect();
        let Some(lanes) = lanes.filter(|lanes| run.race && won && lanes.len() > 1) else {
            continue;
        };
        let held = tracks.entry(&run.track.id).or_insert(Held {
            races: 0,
            lanes: BTreeMap::new(),
        });
        held.races += 1;
        for (lane, entry) in lanes.into_iter().zip(&run.entries) {
            let lane = held.lanes.entry(lane).or_default();
            lane.0 += usize::from(entry.place == Some(1));
            lane.1 += 1;
        }
    }
    let mut found = Vec::new();
    for (id, held) in tracks {
        let mut lanes = held.lanes;
        lanes.retain(|_, (_, starts)| *starts >= LUCKY_STARTS);
        if held.races < LUCKY_RACES || lanes.len() < 2 {
            continue;
        }
        let wins: usize = lanes.values().map(|lane| lane.0).sum();
        let starts: usize = lanes.values().map(|lane| lane.1).sum();
        let rate = |&(_, (wins, starts)): &(usize, (usize, usize))| wins as f64 / starts as f64;
        let Some((lane, (won, started))) = alone_on_top(lanes, rate) else {
            continue;
        };
        // won / started >= 1.25 * wins / starts
        if won * starts * 100 < wins * started * (100 + LUCKY_MORE_PERCENT) {
            continue;
        }
        if let Some(track) = known.track(id) {
            found.push((
                id.to_owned(),
                FunFact::LuckyLane {
                    track,
                    lane,
                    wins: won,
                    races: started,
                },
            ));
        }
    }
    found
}
