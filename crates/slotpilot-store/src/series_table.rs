//! The table of a race series, worked out from the results assigned to its
//! rounds, so that a correction, a penalty or a changed points scheme shows
//! at once: points by place (or by the number of starters), the bonuses,
//! dropped results and the tie-break. Nothing of it is stored.
//!
//! Rules:
//! - Places count among the entries not disqualified: those behind a
//!   disqualified entry move up. A shared place (tournament brackets) gets
//!   the average of the points of the places shared, rounded up.
//! - A disqualified entry gets no points at all, no bonus either; the round
//!   counts as driven and may be dropped.
//! - The fastest lap goes to the entry not disqualified with the fastest
//!   best lap (of equal ones the better placed), the pole to the first of
//!   the round's qualifying not disqualified if it drove the race, the
//!   participation to every entry not disqualified.
//! - A round driven without a competitor counts 0 for them and is dropped
//!   first; at most all rounds driven but one are dropped.
//! - Equal totals are told apart as the series says ([`TieBreak`]); those
//!   still equal share a place.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::Serialize;

use crate::namesakes::{Named, show_needed_years};
use crate::results::{RaceResult, ResultEntry};
use crate::series::{PointsScheme, Series, SeriesKind, TieBreak};

/// A competitor of a series: a driver in a driver series, a saved team in
/// a team series, named as in the newest result they drove.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesCompetitor))]
pub struct Competitor {
    /// The driver's or the saved team's id.
    pub id: i64,
    pub name: String,
    pub short_name: String,
    /// The driver's year of birth, only where another driver of the series
    /// has the same name and a result gives it; missing otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false))]
    pub birth_year: Option<i32>,
}

impl Named for Competitor {
    fn driver_id(&self) -> Option<i64> {
        Some(self.id)
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn known_year(&self) -> Option<i32> {
        self.birth_year
    }
    fn show_year(&mut self, year: Option<i32>) {
        self.birth_year = year;
    }
}

/// What a competitor got in one round.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesCell))]
pub struct Cell {
    /// The points, bonuses included; `None` for a round without a race
    /// result yet.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub points: Option<u32>,
    /// Of the points, those of bonuses.
    pub bonus: u32,
    /// The place the points were given for (the first of a shared place),
    /// counting from 1; `None` when missed or disqualified.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub place: Option<usize>,
    /// The round was driven without the competitor.
    pub missed: bool,
    pub disqualified: bool,
    /// The round is one of the competitor's dropped results.
    pub dropped: bool,
}

/// One row of the table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesRow))]
pub struct Row {
    /// Counting from 1; equal for competitors the tie-break cannot tell
    /// apart.
    pub place: usize,
    pub competitor: Competitor,
    /// The points of the rounds not dropped.
    pub total: u32,
    /// One cell per round, in the order of the series' rounds.
    pub cells: Vec<Cell>,
}

/// The table of a series: best first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = SeriesTable))]
pub struct Table {
    pub rows: Vec<Row>,
}

impl Table {
    /// The row of competitor `id`, if they drove.
    pub fn row(&self, id: i64) -> Option<&Row> {
        self.rows.iter().find(|row| row.competitor.id == id)
    }
}

/// The competitor an entry counts for in a series of `kind`.
pub fn competitor_of(kind: SeriesKind, entry: &ResultEntry) -> Option<Competitor> {
    match kind {
        SeriesKind::Drivers => entry.driver.as_ref().map(|driver| Competitor {
            id: driver.id,
            name: driver.name.clone(),
            short_name: driver.short_name.clone(),
            birth_year: driver.birth_year,
        }),
        SeriesKind::Teams => entry.team.as_ref().and_then(|team| {
            team.id.map(|id| Competitor {
                id,
                name: team.name.clone(),
                short_name: team.short_name.clone(),
                birth_year: None,
            })
        }),
    }
}

/// The places among a result's entries not disqualified, worked out once
/// for all its entries: sorting instead of counting through the entries
/// for each, so that a long result costs no more than sorting it.
struct Places {
    /// The positions of the entries disqualified, sorted.
    disqualified: Vec<usize>,
    /// The positions of the entries not disqualified, sorted.
    placed: Vec<usize>,
}

impl Places {
    fn of(entries: &[ResultEntry]) -> Self {
        let (mut disqualified, mut placed): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
        for entry in entries {
            if entry.disqualified {
                disqualified.push(entry.position);
            } else {
                placed.push(entry.position);
            }
        }
        disqualified.sort_unstable();
        placed.sort_unstable();
        Places {
            disqualified,
            placed,
        }
    }

    /// The place of `entry` among the entries not disqualified, as the
    /// first and last place it shares (the same for a place of its own);
    /// `None` when disqualified.
    fn of_entry(&self, entry: &ResultEntry) -> Option<(usize, usize)> {
        if entry.disqualified {
            return None;
        }
        let disqualified_before =
            |position: usize| self.disqualified.partition_point(|&other| other < position);
        match entry.shared_place {
            Some(shared) => {
                // Held to the places there are: a result saved before files
                // brought in were checked may name any.
                let places = self.placed.len().max(1);
                let from = shared
                    .from
                    .saturating_sub(disqualified_before(shared.from))
                    .clamp(1, places);
                let to = shared
                    .to
                    .saturating_sub(disqualified_before(shared.to.saturating_add(1)))
                    .clamp(from, places);
                Some((from, to))
            }
            None => {
                let place = 1 + self.placed.partition_point(|&other| other < entry.position);
                Some((place, place))
            }
        }
    }
}

impl PointsScheme {
    /// The points for place `place` of `starters`.
    fn points_for(&self, place: usize, starters: usize) -> u32 {
        if self.linear {
            u32::try_from((starters + 1).saturating_sub(place)).unwrap_or(u32::MAX)
        } else {
            place
                .checked_sub(1)
                .and_then(|index| self.points.get(index))
                .copied()
                .unwrap_or(0)
        }
    }

    /// The points for the places `from` to `to` shared: their average,
    /// rounded up. Only the places that score are added up, so a range of
    /// any length costs no more than the scheme has places.
    pub fn shared_points(&self, from: usize, to: usize, starters: usize) -> u32 {
        let to = to.max(from);
        let last_scoring = if self.linear {
            starters
        } else {
            self.points.len()
        };
        let sum: u128 = (from..=to.min(last_scoring))
            .map(|place| u128::from(self.points_for(place, starters)))
            .sum();
        let count = (to - from) as u128 + 1;
        u32::try_from(sum.div_ceil(count)).unwrap_or(u32::MAX)
    }
}

/// What one competitor got in one round driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Score {
    points: u32,
    bonus: u32,
    place: Option<usize>,
    disqualified: bool,
}

/// The scores of a round with race result `race` and maybe qualifying
/// `qualifying`, with each competitor's name as the race gives it.
fn round_scores(
    scheme: &PointsScheme,
    kind: SeriesKind,
    race: &RaceResult,
    qualifying: Option<&RaceResult>,
) -> Vec<(Competitor, Score)> {
    let starters = race.entries.len();
    let fastest = race
        .entries
        .iter()
        .filter(|entry| !entry.disqualified)
        .filter_map(|entry| entry.best_lap_s.map(|best| (best, entry.position)))
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, position)| position);
    let pole = qualifying.and_then(|qualifying| {
        qualifying
            .entries
            .iter()
            .filter(|entry| !entry.disqualified)
            .min_by_key(|entry| entry.position)
            .and_then(|entry| competitor_of(kind, entry))
            .map(|competitor| competitor.id)
    });
    let places = Places::of(&race.entries);
    let mut scores: Vec<(Competitor, Score)> = Vec::new();
    let mut scored = HashSet::new();
    for entry in &race.entries {
        let Some(competitor) = competitor_of(kind, entry) else {
            continue;
        };
        if !scored.insert(competitor.id) {
            continue;
        }
        let score = match places.of_entry(entry) {
            None => Score {
                points: 0,
                bonus: 0,
                place: None,
                disqualified: true,
            },
            Some((from, to)) => {
                let mut bonus = scheme.participation;
                if fastest == Some(entry.position) {
                    bonus = bonus.saturating_add(scheme.fastest_lap);
                }
                if pole == Some(competitor.id) {
                    bonus = bonus.saturating_add(scheme.pole);
                }
                Score {
                    points: scheme
                        .shared_points(from, to, starters)
                        .saturating_add(bonus),
                    bonus,
                    place: Some(from),
                    disqualified: false,
                }
            }
        };
        scores.push((competitor, score));
    }
    scores
}

/// The table of `series` from `results`, the documents of the results
/// assigned to its rounds by id; a result missing there counts as not
/// assigned.
pub fn series_table(series: &Series, results: &HashMap<i64, RaceResult>) -> Table {
    let rounds = series.rounds.len();
    // Per round driven: the scores by competitor; `None` for a round
    // without a race.
    let mut driven: Vec<Option<HashMap<i64, Score>>> = Vec::with_capacity(rounds);
    let mut competitors: Vec<Competitor> = Vec::new();
    let mut index_of: HashMap<i64, usize> = HashMap::new();
    for round in &series.rounds {
        let race = round.race.and_then(|id| results.get(&id));
        let qualifying = round.qualifying.and_then(|id| results.get(&id));
        let scores = race.map(|race| round_scores(&series.scheme, series.kind, race, qualifying));
        for (competitor, _) in scores.iter().flatten() {
            // The newest name wins.
            match index_of.get(&competitor.id) {
                Some(&index) => {
                    let known_year = competitors[index].birth_year;
                    competitors[index] = competitor.clone();
                    competitors[index].birth_year = competitor.birth_year.or(known_year);
                }
                None => {
                    index_of.insert(competitor.id, competitors.len());
                    competitors.push(competitor.clone());
                }
            }
        }
        driven.push(scores.map(|scores| {
            scores
                .into_iter()
                .map(|(competitor, score)| (competitor.id, score))
                .collect()
        }));
    }
    if series.kind == SeriesKind::Drivers {
        show_needed_years(&mut competitors);
    }
    let driven_count = driven.iter().filter(|scores| scores.is_some()).count();
    let drops = (series.drop_results as usize).min(driven_count.saturating_sub(1));
    let mut rows: Vec<Row> = competitors
        .into_iter()
        .map(|competitor| {
            let mut cells: Vec<Cell> = driven
                .iter()
                .map(|scores| match scores {
                    None => Cell::default(),
                    Some(scores) => match scores.get(&competitor.id) {
                        None => Cell {
                            points: Some(0),
                            missed: true,
                            ..Cell::default()
                        },
                        Some(score) => Cell {
                            points: Some(score.points),
                            bonus: score.bonus,
                            place: score.place,
                            disqualified: score.disqualified,
                            ..Cell::default()
                        },
                    },
                })
                .collect();
            drop_worst(&mut cells, drops);
            let total = cells
                .iter()
                .filter(|cell| !cell.dropped)
                .filter_map(|cell| cell.points)
                .fold(0u32, u32::saturating_add);
            Row {
                place: 0,
                competitor,
                total,
                cells,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        b.total
            .cmp(&a.total)
            .then_with(|| tie_break(series.tie_break, a, b))
            .then_with(|| a.competitor.name.cmp(&b.competitor.name))
            .then_with(|| a.competitor.id.cmp(&b.competitor.id))
    });
    for index in 0..rows.len() {
        rows[index].place = if index > 0
            && rows[index - 1].total == rows[index].total
            && tie_break(series.tie_break, &rows[index - 1], &rows[index]) == Ordering::Equal
        {
            rows[index - 1].place
        } else {
            index + 1
        };
    }
    Table { rows }
}

/// Marks the `drops` worst rounds driven of `cells` as dropped: missed
/// rounds first, then the fewest points, the earlier round first.
fn drop_worst(cells: &mut [Cell], drops: usize) {
    let mut candidates: Vec<usize> = (0..cells.len())
        .filter(|&index| cells[index].points.is_some())
        .collect();
    candidates.sort_by_key(|&index| (!cells[index].missed, cells[index].points, index));
    for index in candidates.into_iter().take(drops) {
        cells[index].dropped = true;
    }
}

/// Which of two rows with equal totals comes first: `Less` if `a`.
fn tie_break(rule: TieBreak, a: &Row, b: &Row) -> Ordering {
    match rule {
        TieBreak::Places => places_count(a, b).then_with(|| last_common_round(a, b)),
        TieBreak::LastRound => last_common_round(a, b),
        TieBreak::Shared => Ordering::Equal,
    }
}

/// More wins first, then more second places, and so on, over every round
/// driven (dropped ones included).
fn places_count(a: &Row, b: &Row) -> Ordering {
    // By place, so that no place, however far down, takes memory.
    let counts = |row: &Row| {
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for place in row.cells.iter().filter_map(|cell| cell.place) {
            *counts.entry(place).or_default() += 1;
        }
        counts
    };
    let (a, b) = (counts(a), counts(b));
    let places: BTreeSet<usize> = a.keys().chain(b.keys()).copied().collect();
    for place in places {
        let (x, y) = (
            a.get(&place).copied().unwrap_or(0),
            b.get(&place).copied().unwrap_or(0),
        );
        if x != y {
            return y.cmp(&x);
        }
    }
    Ordering::Equal
}

/// The better result in the last round both drove; if equal there, the
/// round before, and so on. Disqualified counts behind any place.
fn last_common_round(a: &Row, b: &Row) -> Ordering {
    let driven = |cell: &Cell| cell.points.is_some() && !cell.missed;
    for (x, y) in a.cells.iter().zip(&b.cells).rev() {
        if !driven(x) || !driven(y) {
            continue;
        }
        let order = match (x.place, y.place) {
            (Some(x), Some(y)) => x.cmp(&y),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::tests::sample;
    use crate::results::{ResultDriver, ResultKind, ResultSharedPlace, ResultTeam};
    use crate::series::{SeriesKind, SeriesRound};

    fn driver(id: i64) -> ResultDriver {
        ResultDriver {
            id,
            name: format!("Driver {id}"),
            short_name: format!("D{id:02}"),
            birth_year: None,
        }
    }

    /// A race with the drivers of `ids` in this order.
    fn race(ids: &[i64]) -> RaceResult {
        let mut result = sample();
        let template = result.entries[0].clone();
        result.entries = ids
            .iter()
            .enumerate()
            .map(|(index, &id)| ResultEntry {
                reaction_s: None,
                start_gap_s: None,
                metre_lap: None,
                position: index + 1,
                driver: Some(driver(id)),
                best_lap_s: Some(5.0 + index as f64),
                ..template.clone()
            })
            .collect();
        result
    }

    fn series(scheme: PointsScheme, rounds: usize) -> Series {
        Series {
            id: 1,
            name: "Cup".to_owned(),
            kind: SeriesKind::Drivers,
            scheme,
            drop_results: 0,
            tie_break: TieBreak::Places,
            closed: false,
            entrants: Vec::new(),
            plan: Vec::new(),
            rounds: (0..rounds)
                .map(|index| SeriesRound {
                    id: index as i64 + 1,
                    name: format!("R{}", index + 1),
                    date: None,
                    track: None,
                    foreign_track: None,
                    race: Some(100 + index as i64),
                    qualifying: None,
                    evening: None,
                    cancelled: false,
                })
                .collect(),
        }
    }

    fn results(races: Vec<RaceResult>) -> HashMap<i64, RaceResult> {
        races
            .into_iter()
            .enumerate()
            .map(|(index, race)| (100 + index as i64, race))
            .collect()
    }

    fn totals(table: &Table) -> Vec<(i64, usize, u32)> {
        table
            .rows
            .iter()
            .map(|row| (row.competitor.id, row.place, row.total))
            .collect()
    }

    fn club() -> PointsScheme {
        PointsScheme::club()
    }

    #[test]
    fn templates_give_their_points() {
        assert_eq!(
            PointsScheme::f1().points,
            [25, 18, 15, 12, 10, 8, 6, 4, 2, 1]
        );
        assert_eq!(PointsScheme::club().points, [10, 8, 6, 5, 4, 3, 2, 1]);
        assert!(PointsScheme::linear().linear);
        let linear = PointsScheme::linear();
        assert_eq!(linear.shared_points(1, 1, 6), 6);
        assert_eq!(linear.shared_points(6, 6, 6), 1);
        assert_eq!(linear.shared_points(7, 7, 6), 0);
        assert_eq!(PointsScheme::f1().shared_points(11, 11, 20), 0);
    }

    #[test]
    fn points_add_up_over_rounds_best_first() {
        let table = series_table(
            &series(club(), 2),
            &results(vec![race(&[1, 2, 3]), race(&[2, 1, 3])]),
        );
        // Equal totals and equal wins and seconds: the last common round,
        // which 2 won.
        assert_eq!(totals(&table), [(2, 1, 18), (1, 2, 18), (3, 3, 12)]);
        assert_eq!(table.rows[0].cells[0].points, Some(8));
        assert_eq!(table.rows[0].cells[1].place, Some(1));
        assert_eq!(table.rows[0].competitor.name, "Driver 2");
    }

    #[test]
    fn linear_points_follow_the_starters() {
        let table = series_table(
            &series(PointsScheme::linear(), 1),
            &results(vec![race(&[1, 2, 3, 4])]),
        );
        assert_eq!(totals(&table), [(1, 1, 4), (2, 2, 3), (3, 3, 2), (4, 4, 1)]);
    }

    #[test]
    fn the_disqualified_get_nothing_and_the_others_move_up() {
        let mut first = race(&[1, 2, 3]);
        first.entries[0].disqualified = true;
        let mut scheme = club();
        scheme.participation = 1;
        scheme.fastest_lap = 2;
        let table = series_table(&series(scheme, 1), &results(vec![first]));
        // Driver 1 had the fastest lap but is disqualified: driver 2 gets it.
        assert_eq!(totals(&table), [(2, 1, 13), (3, 2, 9), (1, 3, 0)]);
        let disqualified = table.row(1).unwrap();
        assert!(disqualified.cells[0].disqualified);
        assert_eq!(disqualified.cells[0].place, None);
        assert_eq!(table.row(2).unwrap().cells[0].bonus, 3);
    }

    #[test]
    fn the_pole_comes_from_the_assigned_qualifying() {
        let mut cup = series(PointsScheme { pole: 3, ..club() }, 1);
        cup.rounds[0].qualifying = Some(200);
        let mut qualifying = race(&[3, 1, 2]);
        qualifying.kind = ResultKind::Qualifying;
        let mut all = results(vec![race(&[1, 2, 3])]);
        all.insert(200, qualifying);
        let table = series_table(&cup, &all);
        assert_eq!(totals(&table), [(1, 1, 10), (3, 2, 9), (2, 3, 8)]);
    }

    #[test]
    fn shared_places_share_their_points_rounded_up() {
        let mut bracket = race(&[1, 2, 3, 4, 5, 6, 7, 8]);
        for entry in &mut bracket.entries[4..] {
            entry.shared_place = Some(ResultSharedPlace { from: 5, to: 8 });
        }
        let table = series_table(&series(PointsScheme::f1(), 1), &results(vec![bracket]));
        // (10 + 8 + 6 + 4) / 4 = 7.
        let five_to_eight: Vec<u32> = (5..=8).map(|id| table.row(id).unwrap().total).collect();
        assert_eq!(five_to_eight, [7, 7, 7, 7]);
        assert_eq!(table.row(5).unwrap().place, 5);
        assert_eq!(table.row(8).unwrap().place, 5);
        let mut odd = race(&[1, 2, 3]);
        odd.entries[1].shared_place = Some(ResultSharedPlace { from: 2, to: 3 });
        odd.entries[2].shared_place = Some(ResultSharedPlace { from: 2, to: 3 });
        let table = series_table(&series(club(), 1), &results(vec![odd]));
        // (8 + 6) / 2 = 7.
        assert_eq!(table.row(3).unwrap().total, 7);
    }

    #[test]
    fn shared_places_beyond_the_entries_are_held_to_the_places_there_are() {
        // As a result saved before files brought in were checked for it.
        let mut bracket = race(&[1, 2, 3, 4]);
        bracket.entries[2].shared_place = Some(ResultSharedPlace {
            from: 3,
            to: 9_007_199_254_740_991,
        });
        bracket.entries[3].shared_place = Some(ResultSharedPlace {
            from: usize::MAX,
            to: usize::MAX,
        });
        let table = series_table(&series(club(), 1), &results(vec![bracket]));
        // Places 3–4: (6 + 5) / 2 rounded up; place 4 alone: 5.
        assert_eq!(table.row(3).unwrap().total, 6);
        assert_eq!(table.row(3).unwrap().cells[0].place, Some(3));
        assert_eq!(table.row(4).unwrap().total, 5);
        assert_eq!(table.row(4).unwrap().cells[0].place, Some(4));
    }

    #[test]
    fn shared_points_are_worked_out_without_counting_through_the_places() {
        let linear = PointsScheme::linear();
        // (6 + 5 + 4 + 3 + 2 + 1) / 6 = 3.5, rounded up.
        assert_eq!(linear.shared_points(1, 6, 6), 4);
        // (2 + 1 + 0 + 0) / 4, rounded up.
        assert_eq!(linear.shared_points(5, 8, 6), 1);
        assert_eq!(linear.shared_points(7, 9, 6), 0);
        assert_eq!(linear.shared_points(1, usize::MAX, 6), 1);
        assert_eq!(linear.shared_points(usize::MAX, usize::MAX, 6), 0);
        let f1 = PointsScheme::f1();
        // (2 + 1 + 0) / 3, rounded up.
        assert_eq!(f1.shared_points(9, 11, 20), 1);
        assert_eq!(f1.shared_points(9, usize::MAX, 20), 1);
        assert_eq!(f1.shared_points(usize::MAX - 1, usize::MAX, 20), 0);
        assert_eq!(f1.shared_points(5, 3, 20), 10, "to before from is from");
    }

    #[test]
    fn a_disqualified_entry_ahead_moves_a_shared_place_up() {
        let mut bracket = race(&[1, 2, 3, 4]);
        bracket.entries[0].disqualified = true;
        bracket.entries[2].shared_place = Some(ResultSharedPlace { from: 3, to: 4 });
        bracket.entries[3].shared_place = Some(ResultSharedPlace { from: 3, to: 4 });
        let table = series_table(&series(club(), 1), &results(vec![bracket]));
        // Places 2–3 now: (8 + 6) / 2 = 7.
        assert_eq!(table.row(3).unwrap().total, 7);
        assert_eq!(table.row(3).unwrap().cells[0].place, Some(2));
    }

    #[test]
    fn missed_rounds_count_nothing_and_are_dropped_first() {
        let mut cup = series(club(), 3);
        cup.drop_results = 1;
        let table = series_table(
            &cup,
            &results(vec![race(&[1, 2]), race(&[2]), race(&[2, 1])]),
        );
        let one = table.row(1).unwrap();
        assert!(one.cells[1].missed);
        assert!(one.cells[1].dropped);
        assert_eq!(one.total, 18);
        let two = table.row(2).unwrap();
        // Two's worst: the second place in round 1 (8 points).
        assert!(two.cells[0].dropped);
        assert_eq!(two.total, 20);
    }

    #[test]
    fn at_least_one_round_driven_counts() {
        let mut cup = series(club(), 3);
        cup.drop_results = 5;
        cup.rounds[2].race = None;
        let table = series_table(&cup, &results(vec![race(&[1, 2]), race(&[1, 2])]));
        assert_eq!(totals(&table), [(1, 1, 10), (2, 2, 8)]);
        // The open round is neither driven nor dropped.
        assert_eq!(table.rows[0].cells[2], Cell::default());
    }

    #[test]
    fn more_wins_break_a_tie_then_the_last_common_round() {
        // 1: 10 + 0 (missed) + 8 = 18 with one win; 2: 8 + 10 = 18, one
        // win; 3: 6 + 6 + 6 = 18 without a win.
        let table = series_table(
            &series(club(), 3),
            &results(vec![race(&[1, 2, 3]), race(&[2, 3]), race(&[3, 1])]),
        );
        let order: Vec<i64> = table.rows.iter().map(|row| row.competitor.id).collect();
        // 3: 6 + 8 + 10 = 24 leads; 1 and 2 both 18 with one win and one
        // second: their last common round is round 1, where 1 won.
        assert_eq!(order, [3, 1, 2]);
        assert_eq!(table.rows[1].place, 2);
        assert_eq!(table.rows[2].place, 3);
    }

    #[test]
    fn the_last_common_round_alone_can_break_a_tie() {
        let mut cup = series(club(), 2);
        cup.tie_break = TieBreak::LastRound;
        // 1: 10 + 8; 2: 8 + 10: 2 was ahead in the last round.
        let table = series_table(&cup, &results(vec![race(&[1, 2]), race(&[2, 1])]));
        assert_eq!(totals(&table), [(2, 1, 18), (1, 2, 18)]);
    }

    #[test]
    fn equal_totals_may_share_a_place() {
        let mut cup = series(club(), 2);
        cup.tie_break = TieBreak::Shared;
        let table = series_table(
            &cup,
            &results(vec![race(&[1, 2, 3, 4]), race(&[2, 1, 4, 3])]),
        );
        let places: Vec<usize> = table.rows.iter().map(|row| row.place).collect();
        assert_eq!(places, [1, 1, 3, 3]);
    }

    #[test]
    fn a_team_series_counts_saved_teams() {
        let mut result = race(&[1, 2]);
        for (index, entry) in result.entries.iter_mut().enumerate() {
            entry.team = Some(ResultTeam {
                id: Some(50 + index as i64),
                name: format!("Team {index}"),
                short_name: "TEA".to_owned(),
            });
        }
        let mut cup = series(club(), 1);
        cup.kind = SeriesKind::Teams;
        let table = series_table(&cup, &results(vec![result]));
        assert_eq!(totals(&table), [(50, 1, 10), (51, 2, 8)]);
        assert_eq!(table.rows[0].competitor.name, "Team 0");
    }

    #[test]
    fn rounds_without_a_race_are_open() {
        let mut cup = series(club(), 2);
        cup.rounds[1].race = None;
        let table = series_table(&cup, &results(vec![race(&[1])]));
        assert_eq!(table.rows[0].cells[1].points, None);
        assert!(!table.rows[0].cells[1].missed);
    }

    #[test]
    fn drivers_of_the_same_name_show_the_year_a_result_gives() {
        let mut first = race(&[1, 2, 3]);
        for entry in &mut first.entries {
            let driver = entry.driver.as_mut().unwrap();
            driver.birth_year = Some(1980 + driver.id as i32);
            driver.name = if driver.id == 3 { "Bea" } else { "Jonas" }.to_owned();
        }
        // The newest run needed no years.
        let mut second = race(&[1]);
        second.entries[0].driver.as_mut().unwrap().name = "Jonas".to_owned();
        let table = series_table(&series(club(), 2), &results(vec![first, second]));
        let year = |id| table.row(id).unwrap().competitor.birth_year;
        assert_eq!((year(1), year(2), year(3)), (Some(1981), Some(1982), None));
    }
}
