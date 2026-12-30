//! The overall result of a race in heats and the standings after its
//! heats, worked out anew from the saved heats when one of them is changed
//! after the race. What the race itself does then, the saved results do
//! too: the heats add up and place the drivers by the race logic's own
//! rules ([`Figures`]), a final that was driven keeps its drivers, and in a
//! tournament bracket whoever drove the next round has won the duel before.
//!
//! Only what follows from the heats is replaced, and only when it surely
//! does: the heats as they were before the change have to give what is
//! saved. A heat that is missing or a race of an older version with other
//! rules leaves it as it is. Up to 0.3.0 a change after the race did not
//! reach the overall result; such changes can be told apart (they have no
//! race clock), so the heats without them are tried as well, and the next
//! change puts the result right.
//!
//! Times are saved in milliseconds while the race may have counted finer,
//! so the sums may be off by one for each heat. Whoever a change does not
//! concern therefore keeps their figures and their order among each other,
//! and everyone else gets the difference it makes.

use std::time::Duration;

use slotpilot_core::{Adding, Bracket, Figures, HeatFigures, Outcome, Side};

use crate::consistency::spread_laps;
use crate::db::{Database, DbError};
use crate::results::{
    RaceResult, ResultBracket, ResultDuelSide, ResultEntry, ResultEventKind, ResultId, ResultKind,
    ResultPenaltyStatus, ResultRanking, ResultRound,
};
use crate::series_package::document::map_ids;

/// What became of the overall result of a race in heats when one of its
/// heats was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverallAfter {
    /// Worked out anew.
    WorkedOut(ResultId),
    /// Left as it was.
    Kept(ResultId, NotWorkedOut),
}

/// Why an overall result could not be worked out from its heats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotWorkedOut {
    /// Not all heats are here.
    HeatsMissing,
    /// The heats before the change do not give what is saved.
    DoesNotFit,
}

/// How far apart two spreads may be that finer times could have put the
/// other way round.
const SPREAD_TOLERANCE: Duration = Duration::from_millis(1);

impl Database {
    /// Saves `result`, changed after the race, in place of result `id`; of
    /// a race in heats also what follows from its heats: the overall result
    /// and the standings after each heat. All or nothing. Answers what
    /// became of the overall result if a heat was changed and there is one.
    pub fn save_changed_result(
        &self,
        id: ResultId,
        result: &RaceResult,
    ) -> Result<Option<OverallAfter>, DbError> {
        self.atomically(|db| {
            let run = match (result.kind, db.run_of_result(id)?) {
                (ResultKind::Heat | ResultKind::Meeting, Some(run)) => db.run_results(&run)?,
                _ => Vec::new(),
            };
            db.update_result(id, result)?;
            let ids: Vec<ResultId> = run.iter().map(|saved| saved.id).collect();
            let before: Vec<RaceResult> = run.into_iter().map(|saved| saved.result).collect();
            let Some(changed) = ids.iter().position(|of| *of == id) else {
                return Ok(None);
            };
            let mut after = before.clone();
            after[changed] = result.clone();
            let mut overall = None;
            for (index, worked_out) in worked_out(&before, &after).into_iter().enumerate() {
                if after[index].kind == ResultKind::Meeting {
                    overall = Some(match &worked_out {
                        Ok(_) => OverallAfter::WorkedOut(ids[index]),
                        Err(why) => OverallAfter::Kept(ids[index], *why),
                    });
                }
                let Some(worked_out) = worked_out.ok().filter(|now| *now != after[index]) else {
                    continue;
                };
                // Somebody changed the one result, the others follow.
                let changed_at = db.changed_at(ids[index])?;
                db.replace_document(ids[index], &worked_out)?;
                db.set_changed_at(ids[index], changed_at.as_deref())?;
            }
            Ok(overall.filter(|_| result.kind == ResultKind::Heat))
        })
    }
}

/// Whether part of `result` only follows from the heats of its run.
pub(crate) fn follows_heats(result: &RaceResult) -> bool {
    match result.kind {
        ResultKind::Meeting => true,
        ResultKind::Heat => !result.standings_after.is_empty(),
        _ => false,
    }
}

/// `result` without what only follows from the heats of its run: what
/// somebody gave or changed in it. The entries are in no order of meaning.
pub(crate) fn without_what_follows(result: &RaceResult) -> RaceResult {
    let mut result = result.clone();
    match result.kind {
        ResultKind::Meeting => {
            for entry in &mut result.entries {
                entry.position = 0;
                entry.laps = 0;
                entry.time_s = None;
                entry.best_lap_s = None;
                entry.metre_lap = None;
                entry.penalty_s = 0.0;
                entry.disqualified = false;
            }
            result.bracket = None;
            result.marks_per_lap = None;
        }
        ResultKind::Heat => result.standings_after.clear(),
        _ => {}
    }
    result
}

/// Takes what follows from the heats over from `other`, the same result.
fn take_what_follows(result: &mut RaceResult, other: &RaceResult) {
    match result.kind {
        ResultKind::Meeting => {
            result.entries.clone_from(&other.entries);
            result.bracket.clone_from(&other.bracket);
            result.marks_per_lap = other.marks_per_lap;
        }
        ResultKind::Heat => result.standings_after.clone_from(&other.standings_after),
        _ => {}
    }
}

/// Whether both are the same result of a run.
fn is_same(one: &RaceResult, other: &RaceResult) -> bool {
    one.kind == other.kind && number_of(one) == number_of(other)
}

/// Each of `after`, the results of a run after a change of which `before`
/// are those before it, with what follows from its heats worked out anew.
fn worked_out(
    before: &[RaceResult],
    after: &[RaceResult],
) -> Vec<Result<RaceResult, NotWorkedOut>> {
    let heats = Heats::of(after);
    let tries: Vec<Heats> = [Later::Kept, Later::WithoutGiven, Later::Undone]
        .into_iter()
        .map(|later| Heats::of(before).without(later))
        .collect();
    let seeds = seeds_of(before);
    let one = |now: &RaceResult| {
        let saved = before.iter().find(|saved| is_same(saved, now));
        let saved = saved.ok_or(NotWorkedOut::HeatsMissing)?;
        let mut why = NotWorkedOut::DoesNotFit;
        for tried in &tries {
            match follow(saved, now, tried, &heats, &seeds) {
                Ok(result) => return Ok(result),
                Err(NotWorkedOut::HeatsMissing) => why = NotWorkedOut::HeatsMissing,
                Err(NotWorkedOut::DoesNotFit) => {}
            }
        }
        Err(why)
    };
    after.iter().map(one).collect()
}

/// The result `now` of a run as the heats `after` give it; `saved` is what
/// it was before the change, which the heats `before` have to give.
fn follow(
    saved: &RaceResult,
    now: &RaceResult,
    before: &Heats,
    after: &Heats,
    seeds: &[(i64, usize)],
) -> Result<RaceResult, NotWorkedOut> {
    if now.kind == ResultKind::Meeting {
        return overall_result(saved, now, before, after);
    }
    let standings_after =
        standings_after(saved, before, after, seeds).ok_or(NotWorkedOut::DoesNotFit)?;
    Ok(RaceResult {
        standings_after,
        ..now.clone()
    })
}

/// The order the heats of a run were planned from, if its overall result
/// says so.
fn seeds_of(run: &[RaceResult]) -> Vec<(i64, usize)> {
    let overall = run.iter().find(|result| result.kind == ResultKind::Meeting);
    let entries = overall.into_iter().flat_map(|overall| &overall.entries);
    entries
        .filter_map(|entry| Some((driver_of(entry)?, entry.seed?)))
        .collect()
}

/// Brings what follows from the heats in line in `run`, the results of a
/// run after some of them were taken over from another installation: each is
/// there as it is in `ours` or in `theirs`, the same run here before and
/// there, whose ids name the same. Whoever has the same heats then has the
/// same overall result, whichever way they came.
pub(crate) fn settle_heats(run: &mut [RaceResult], ours: &[RaceResult], theirs: &[RaceResult]) {
    let given = |run: &[RaceResult]| -> Vec<RaceResult> {
        run.iter()
            .map(without_what_follows)
            .map(in_no_order)
            .collect()
    };
    let wanted = given(run);
    // Whether all that is here now is as on that side.
    let all_of = |side: &[RaceResult]| {
        let side = given(side);
        wanted.iter().all(|result| side.contains(result))
    };
    let sides = [(ours, all_of(ours)), (theirs, all_of(theirs))];
    let anew = sides.map(|(side, _)| worked_out(side, run));
    for (index, result) in run.iter_mut().enumerate() {
        if !follows_heats(result) {
            continue;
        }
        let on = |side: &'_ [RaceResult]| side.iter().position(|other| is_same(other, result));
        let whole = |fitting: bool| {
            let sides = sides.iter().filter(|(_, all)| *all);
            let found = sides.filter_map(|(side, _)| {
                let at = on(side)?;
                (!fitting || fits(side, at)).then(|| &side[at])
            });
            // Rounding or two equal drivers may still tell them apart.
            found.min_by_key(|result| without_ids(result))
        };
        if let Some(other) = whole(true) {
            let other = other.clone();
            take_what_follows(result, &other);
        } else if let Some(worked_out) = anew.iter().find_map(|anew| anew[index].as_ref().ok()) {
            take_what_follows(result, worked_out);
        } else if let Some(other) = whole(false).cloned() {
            take_what_follows(result, &other);
        }
    }
}

/// Whether what follows from the heats of result `index` of `run` is just
/// what they give.
pub(crate) fn fits(run: &[RaceResult], index: usize) -> bool {
    let heats = Heats::of(run);
    let result = &run[index];
    follow(result, result, &heats, &heats, &seeds_of(run)).is_ok()
}

/// `result` with its entries in an order that says nothing.
fn in_no_order(mut result: RaceResult) -> RaceResult {
    if result.kind == ResultKind::Meeting {
        result.entries.sort_by_key(driver_of);
    }
    result
}

/// `result` as text that is the same on every installation.
fn without_ids(result: &RaceResult) -> String {
    let mut result = result.clone();
    map_ids(&mut result, &mut |_, _| 0);
    result.to_json()
}

/// What of the changes made after the race a try to explain the saved
/// overall result leaves out.
#[derive(Clone, Copy)]
enum Later {
    /// Nothing: the heats as they are saved.
    Kept,
    /// The penalties and corrections given after the race.
    WithoutGiven,
    /// Also that those of the race were taken back after it.
    Undone,
}

/// The heats of a run, in driving order.
struct Heats(Vec<RaceResult>);

impl Heats {
    fn of(run: &[RaceResult]) -> Self {
        let heats = run.iter().filter(|result| result.kind == ResultKind::Heat);
        let mut heats: Vec<RaceResult> = heats.cloned().collect();
        heats.sort_by_key(number_of);
        Self(heats)
    }

    fn without(mut self, later: Later) -> Self {
        for heat in &mut self.0 {
            match later {
                Later::Kept => {}
                Later::WithoutGiven => heat.take_back_later_changes(),
                Later::Undone => {
                    heat.take_back_later_changes();
                    heat.give_again_what_was_taken_back_later();
                }
            }
        }
        self
    }

    /// The heats up to number `last` (all of them without), if none of them
    /// is missing.
    fn complete(&self, last: Option<usize>) -> Option<&[RaceResult]> {
        let count = last.unwrap_or(self.0.len());
        let heats = self.0.get(..count).filter(|heats| !heats.is_empty())?;
        let mut numbers = heats.iter().map(number_of).zip(1..);
        numbers
            .all(|(number, expected)| number == expected)
            .then_some(heats)
    }
}

fn number_of(heat: &RaceResult) -> usize {
    heat.heat.map_or(0, |heat| heat.number)
}

fn round_of(heat: &RaceResult) -> Option<ResultRound> {
    heat.heat.map(|heat| heat.round)
}

fn driver_of(entry: &ResultEntry) -> Option<i64> {
    entry.driver.as_ref().map(|driver| driver.id)
}

/// The drivers of `heat` by lane, the order it was planned in.
fn by_lane(heat: &RaceResult) -> Vec<i64> {
    let mut seats: Vec<(Option<usize>, i64)> = heat
        .entries
        .iter()
        .filter_map(|entry| Some((entry.lane, driver_of(entry)?)))
        .collect();
    seats.sort_unstable();
    seats.into_iter().map(|(_, driver)| driver).collect()
}

/// The heats of a driver added up, as saved.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sum {
    figures: Figures,
    /// The time penalties of all of them, also of one the driver was
    /// disqualified in: what the results show.
    penalty: Duration,
}

/// The heats of `driver` among `heats` added up.
fn sum<'a>(heats: impl Iterator<Item = &'a RaceResult>, driver: i64, by_spread: bool) -> Sum {
    let mut penalty = Duration::ZERO;
    let figures: Vec<HeatFigures> = heats
        .filter_map(|heat| {
            let mut entries = heat.entries.iter();
            let index = entries.position(|entry| driver_of(entry) == Some(driver))?;
            let entry = &heat.entries[index];
            penalty += duration(entry.penalty_s);
            Some(HeatFigures {
                driven: true,
                laps: entry.laps,
                time: entry.time_s.map(duration),
                best_lap: entry.best_lap_s.map(duration),
                penalty: duration(entry.penalty_s),
                disqualified: entry.disqualified,
                laps_added: heat.lap_adjustment(index) > 0,
                metre_lap: entry.metre_lap,
                laps_at_pace: if by_spread {
                    spread_laps(entry)
                } else {
                    Vec::new()
                },
            })
        })
        .collect();
    let adding = Adding {
        by_spread,
        metre_laps: false,
    };
    Sum {
        figures: Figures::of(figures, adding),
        penalty,
    }
}

/// A group of drivers placed by the same heats: the finalists by the
/// final, everyone else by the heats.
struct Group<'a> {
    /// What each heat counted gave before the change and gives after it.
    before: Vec<&'a RaceResult>,
    after: Vec<&'a RaceResult>,
    by_spread: bool,
    /// A knock-out final has an order of its own: that of its first heat.
    knockout: bool,
    /// The place of a driver in the order the heats were planned from.
    seed: &'a dyn Fn(i64) -> Option<usize>,
    /// Drivers whose place in the saved order says nothing: they were
    /// disqualified in the overall result.
    misplaced: &'a [i64],
}

impl<'a> Group<'a> {
    /// `rows` as the heats after the change give them, best first; `None`
    /// if those before it do not give them as they are.
    fn work_out(&self, rows: &[&ResultEntry]) -> Option<Vec<ResultEntry>> {
        let rows = rows
            .iter()
            .enumerate()
            .map(|(position, &row)| self.row(position, row))
            .collect::<Option<Vec<Row>>>()?;
        let placed: Vec<&Row> = rows.iter().filter(|row| !row.misplaced).collect();
        if self.knockout {
            let before = order_of(self.before.first()?);
            let after = order_of(self.after.first()?);
            let place = |order: &[i64], row: &Row| order.iter().position(|&d| d == row.driver);
            if !placed.is_sorted_by_key(|row| place(&before, row)) {
                return None;
            }
            let mut rows = rows;
            rows.sort_by_key(|row| place(&after, row));
            return Some(rows.into_iter().map(|row| row.entry).collect());
        }
        if !placed.is_sorted_by(|a, b| a.may_come_before(b)) {
            return None;
        }
        // Those concerned find their place among the others, who stay in
        // their order.
        let (mut moved, mut order): (Vec<Row>, Vec<Row>) =
            rows.into_iter().partition(|row| row.moved);
        moved.sort_by(|a, b| a.cmp_place(b));
        for row in moved {
            let at = order
                .iter()
                .position(|other| row.cmp_place(other).is_lt())
                .unwrap_or(order.len());
            order.insert(at, row);
        }
        Some(order.into_iter().map(|row| row.entry).collect())
    }

    /// `row`, at `position` of its group, as the heats after the change
    /// give it.
    fn row(&self, position: usize, row: &ResultEntry) -> Option<Row> {
        let driver = driver_of(row)?;
        let sum = |heats: &[&RaceResult]| sum(heats.iter().copied(), driver, self.by_spread);
        let (before, after) = (sum(&self.before), sum(&self.after));
        let figures = before.figures;
        let fits = row.laps == figures.laps
            && row.heats == Some(figures.heats)
            && row.best_lap_s.map(duration) == figures.best_lap
            && row.metre_lap == figures.metre_laps
            && close(duration(row.penalty_s), before.penalty, figures.heats)
            && time_fits(row.laps, row.time_s, figures);
        if !fits {
            return None;
        }
        let mut entry = row.clone();
        let mut placing = after.figures;
        placing.time = moved_by(row.time_s, figures.time, after.figures.time);
        if before != after {
            let penalty = moved_by(Some(row.penalty_s), before.penalty, after.penalty);
            entry.laps = placing.laps;
            entry.time_s = (placing.laps > 0).then(|| seconds(placing.time));
            entry.best_lap_s = placing.best_lap.map(seconds);
            entry.penalty_s = seconds(penalty);
            entry.metre_lap = placing.metre_laps;
        }
        let misplaced = self.misplaced.contains(&driver);
        Some(Row {
            moved: misplaced || before != after,
            misplaced,
            driver,
            position,
            seed: (self.seed)(driver),
            was: Figures {
                time: row.time_s.map_or(figures.time, duration),
                ..figures
            },
            figures: placing,
            entry,
        })
    }
}

/// An entry on its way to its place.
struct Row {
    entry: ResultEntry,
    driver: i64,
    /// Its place in the saved order of its group, and that before the race.
    position: usize,
    seed: Option<usize>,
    /// What placed it before the change, and does after it.
    was: Figures,
    figures: Figures,
    /// The change concerns it, or its saved place says nothing.
    moved: bool,
    misplaced: bool,
}

impl Row {
    fn cmp_place(&self, other: &Row) -> std::cmp::Ordering {
        let tie = match (self.seed, other.seed) {
            (Some(own), Some(theirs)) => own.cmp(&theirs),
            _ => self.position.cmp(&other.position),
        };
        self.figures.place().cmp(&other.figures.place()).then(tie)
    }

    /// Whether the figures before the change let this one be ahead of
    /// `other`, equal ones either way round.
    fn may_come_before(&self, other: &Row) -> bool {
        let mut best = self.was;
        if let Some(spread) = &mut best.spread {
            let better = |spread: Duration| spread.saturating_sub(SPREAD_TOLERANCE);
            spread.spread = spread.spread.map(better);
        }
        best.place() <= other.was.place()
    }
}

/// The drivers of `heat` in the order it placed them.
fn order_of(heat: &RaceResult) -> Vec<i64> {
    heat.entries.iter().filter_map(driver_of).collect()
}

/// The standings after heat `heat` as `after` gives them; `None` if it has
/// none, or `before` does not give those it has.
fn standings_after(
    heat: &RaceResult,
    before: &Heats,
    after: &Heats,
    seeds: &[(i64, usize)],
) -> Option<Vec<ResultEntry>> {
    let rows: Vec<&ResultEntry> = heat.standings_after.iter().collect();
    let round = round_of(heat).filter(|&round| round != ResultRound::Bracket)?;
    if heat.kind != ResultKind::Heat || rows.is_empty() {
        return None;
    }
    let last = Some(number_of(heat));
    let (before, after) = (before.complete(last)?, after.complete(last)?);
    let finalists = first_of(after, ResultRound::Final).map_or_else(Vec::new, by_lane);
    let seed = |driver: i64| match round {
        ResultRound::Final => finalists.iter().position(|&d| d == driver),
        _ => seed_in(seeds, driver),
    };
    let group = Group {
        before: heats_of(before, round),
        after: heats_of(after, round),
        by_spread: is_by_spread(before),
        knockout: is_knockout_final(before, round),
        seed: &seed,
        misplaced: &[],
    };
    let mut rows = group.work_out(&rows)?;
    renumber(&mut rows);
    Some(rows)
}

/// The overall result `now` as the heats `after` give it; its own
/// disqualifications stay. `saved` is what it was before the change, which
/// the heats `before` have to give.
fn overall_result(
    saved: &RaceResult,
    now: &RaceResult,
    before: &Heats,
    after: &Heats,
) -> Result<RaceResult, NotWorkedOut> {
    let heats = before.complete(None).zip(after.complete(None));
    let (before, after) = heats.ok_or(NotWorkedOut::HeatsMissing)?;
    let driven = |entry: &ResultEntry| {
        let driver = driver_of(entry);
        let entries = before.iter().flat_map(|heat| &heat.entries);
        entries.filter(|entry| driver_of(entry) == driver).count()
    };
    if (saved.entries.iter()).any(|entry| entry.heats.is_some_and(|heats| heats > driven(entry))) {
        return Err(NotWorkedOut::HeatsMissing);
    }
    let misplaced: Vec<i64> = [saved, now]
        .iter()
        .flat_map(|result| &result.penalties)
        .filter_map(|penalty| penalty.driver.as_ref().map(|driver| driver.id))
        .collect();
    let worked_out = if saved.ranking == ResultRanking::Bracket {
        bracket_result(saved, before, after, &misplaced)
    } else {
        heats_and_final(saved, before, after, &misplaced)
    };
    let (entries, bracket) = worked_out.ok_or(NotWorkedOut::DoesNotFit)?;
    let mut result = RaceResult {
        entries,
        bracket,
        ..now.clone()
    };
    let marks = after.iter().find_map(|heat| heat.marks_per_lap);
    let metre_laps = result.entries.iter().any(|entry| entry.metre_lap.is_some());
    result.marks_per_lap = now.marks_per_lap.or(marks).filter(|_| metre_laps);
    renumber(&mut result.entries);
    if result.ranking == ResultRanking::Bracket && !result.entries.is_empty() {
        // Puts them in the order of the duels.
        result.classify(0);
    }
    for driver in misplaced {
        let mut entries = result.entries.iter();
        if let Some(index) = entries.position(|entry| driver_of(entry) == Some(driver)) {
            result.classify(index);
        }
    }
    Ok(result)
}

/// The entries of an overall result by heats, or by heats and a final.
fn heats_and_final(
    saved: &RaceResult,
    before: &[RaceResult],
    after: &[RaceResult],
    misplaced: &[i64],
) -> Option<(Vec<ResultEntry>, Option<ResultBracket>)> {
    let driver = |entry: &&ResultEntry| driver_of(entry);
    let first = first_of(before, ResultRound::Final);
    let finalists: Vec<i64> = match first {
        Some(heat) => by_lane(heat),
        // A race ended before its final: whoever had reached it counts the
        // heats of the final alone, none.
        None => saved
            .entries
            .iter()
            .filter(|entry| entry.heats == Some(0))
            .filter(|entry| before.iter().any(|heat| drives(heat, driver_of(entry))))
            .filter_map(driver_of)
            .collect(),
    };
    let seeds: Vec<(i64, usize)> = saved
        .entries
        .iter()
        .filter_map(|entry| Some((driver_of(entry)?, entry.seed?)))
        .collect();
    let (of_final, rest): (Vec<&ResultEntry>, Vec<&ResultEntry>) = saved
        .entries
        .iter()
        .partition(|entry| driver(entry).is_some_and(|driver| finalists.contains(&driver)));
    if of_final.len() != finalists.len() {
        return None;
    }
    let ahead = saved
        .entries
        .iter()
        .filter(|entry| driver(entry).is_none_or(|driver| !misplaced.contains(&driver)));
    if !ahead.is_sorted_by_key(|entry| !finalists.contains(&driver_of(entry).unwrap_or_default())) {
        return None;
    }
    let final_seed = |driver: i64| {
        first?;
        finalists.iter().position(|&finalist| finalist == driver)
    };
    let heat_seed = |driver: i64| seed_in(&seeds, driver);
    let group = |round, seed| Group {
        before: heats_of(before, round),
        after: heats_of(after, round),
        by_spread: saved.ranking == ResultRanking::Consistency,
        knockout: is_knockout_final(before, round),
        seed,
        misplaced,
    };
    let mut entries = group(ResultRound::Final, &final_seed).work_out(&of_final)?;
    entries.extend(group(ResultRound::Heats, &heat_seed).work_out(&rest)?);
    Some((entries, None))
}

/// The entries of the overall result of a tournament bracket, not in order
/// yet, and its duels.
fn bracket_result(
    saved: &RaceResult,
    before: &[RaceResult],
    after: &[RaceResult],
    misplaced: &[i64],
) -> Option<(Vec<ResultEntry>, Option<ResultBracket>)> {
    let bracket = saved.bracket.as_ref()?;
    let duels = rework_duels(bracket, before, after)?;
    let group = Group {
        before: heats_of(before, ResultRound::Bracket),
        after: heats_of(after, ResultRound::Bracket),
        by_spread: false,
        knockout: false,
        seed: &|_| None,
        misplaced,
    };
    let entries = saved
        .entries
        .iter()
        .map(|entry| group.row(0, entry).map(|row| row.entry))
        .collect::<Option<Vec<_>>>()?;
    // The duels give the places, before the change those that are saved.
    let places = saved.bracket_standings()?;
    let standing = |index: &usize| places[*index].map(|place| (place.place.from, place.seed));
    let placed = (0..entries.len())
        .filter(|&index| driver_of(&entries[index]).is_none_or(|d| !misplaced.contains(&d)));
    let fits = placed.clone().all(|index| standing(&index).is_some())
        && placed.is_sorted_by_key(|index| standing(&index));
    fits.then_some((entries, Some(duels)))
}

/// The duels of `bracket` as the heats after the change give them. Whoever
/// won a duel of a round before the last one planned drove on and stays its
/// winner. `None` if the heats before the change do not give them.
fn rework_duels(
    bracket: &ResultBracket,
    before: &[RaceResult],
    after: &[RaceResult],
) -> Option<ResultBracket> {
    let last = bracket
        .duels
        .iter()
        .filter(|duel| !duel.heats.is_empty())
        .map(|duel| duel.round)
        .max()?;
    let mut reworked = bracket.clone();
    for duel in &mut reworked.duels {
        if duel.heats.is_empty() {
            continue;
        }
        let runs = |heats: &[RaceResult]| -> Vec<usize> {
            let numbers = heats.iter().map(number_of);
            numbers
                .filter(|number| duel.heats.contains(number))
                .collect()
        };
        let driven = runs(before).len() == duel.heats.len();
        let mut places = Vec::new();
        let mut concerned = false;
        for side in &mut duel.sides {
            let ResultDuelSide::Entrant {
                driver,
                seed,
                laps,
                time_s,
                disqualified,
            } = side
            else {
                return None;
            };
            let sum = |heats: &[RaceResult]| {
                let heats = heats.iter();
                let runs = heats.filter(|heat| duel.heats.contains(&number_of(heat)));
                sum(runs, *driver, false).figures
            };
            let (was, mut now) = (sum(before), sum(after));
            if was.laps != *laps
                || was.disqualified != *disqualified
                || !time_fits(*laps, *time_s, was)
            {
                return None;
            }
            let saved = Figures {
                time: time_s.map_or(was.time, duration),
                ..was
            };
            now.time = moved_by(*time_s, was.time, now.time);
            if was != sum(after) {
                concerned = true;
                *laps = now.laps;
                *time_s = (now.laps > 0).then(|| seconds(now.time));
                *disqualified = now.disqualified;
            }
            places.push((saved, now, *seed));
        }
        let [a, b] = &places[..] else { return None };
        if duel.round < last {
            duel.winner?;
            continue;
        }
        if !driven {
            if duel.winner.is_some() {
                return None;
            }
            continue;
        }
        let winner = duel.winner?;
        let (won, lost) = if winner == 0 { (a, b) } else { (b, a) };
        if won.0.place_in_duel() > lost.0.place_in_duel() {
            return None;
        }
        if concerned {
            let place = |side: &(Figures, Figures, usize)| (side.1.place_in_duel(), side.2);
            duel.winner = Some(usize::from(place(b) < place(a)));
        }
    }
    sides_fit(&reworked).then_some(reworked)
}

/// Whether the sides of the duels of `bracket` are those its winners give.
fn sides_fit(bracket: &ResultBracket) -> bool {
    let seeds = bracket.duels.iter().flat_map(|duel| &duel.sides);
    let entrants = seeds
        .filter_map(|side| match side {
            ResultDuelSide::Entrant { seed, .. } => Some(*seed),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let shape = Bracket::new(entrants);
    if shape.duels().len() != bracket.duels.len() || shape.rounds() != bracket.rounds {
        return false;
    }
    let won = |duel: usize| bracket.duels[duel].winner;
    bracket.duels.iter().enumerate().all(|(index, duel)| {
        let sides = shape.sides(index, &won);
        let same =
            duel.sides.len() == sides.len() && duel.sides.iter().zip(sides).all(|(saved, side)| {
                match side {
                    Side::Entrant(seed) => {
                        matches!(saved, ResultDuelSide::Entrant { seed: of, .. } if *of == seed + 1)
                    }
                    Side::Bye => *saved == ResultDuelSide::Bye,
                    Side::Open => *saved == ResultDuelSide::Open,
                }
            });
        let decided = matches!(
            shape.outcome(index, &won),
            Outcome::Won { .. } | Outcome::Walkover(_)
        );
        same && decided == duel.winner.is_some()
    })
}

fn heats_of(heats: &[RaceResult], round: ResultRound) -> Vec<&RaceResult> {
    let of_round = heats.iter().filter(|heat| round_of(heat) == Some(round));
    of_round.collect()
}

fn first_of(heats: &[RaceResult], round: ResultRound) -> Option<&RaceResult> {
    heats.iter().find(|heat| round_of(heat) == Some(round))
}

fn drives(heat: &RaceResult, driver: Option<i64>) -> bool {
    heat.entries.iter().any(|entry| driver_of(entry) == driver)
}

fn is_by_spread(heats: &[RaceResult]) -> bool {
    heats
        .iter()
        .any(|heat| heat.ranking == ResultRanking::Consistency)
}

fn is_knockout_final(heats: &[RaceResult], round: ResultRound) -> bool {
    round == ResultRound::Final
        && first_of(heats, round).is_some_and(|heat| heat.ranking == ResultRanking::Knockout)
}

fn seed_in(seeds: &[(i64, usize)], driver: i64) -> Option<usize> {
    let seed = seeds.iter().find(|(of, _)| *of == driver);
    seed.map(|&(_, seed)| seed)
}

fn renumber(entries: &mut [ResultEntry]) {
    for (entry, position) in entries.iter_mut().zip(1..) {
        entry.position = position;
    }
}

/// Whether a saved time is that of `figures`: none without a lap.
fn time_fits(laps: usize, time_s: Option<f64>, figures: Figures) -> bool {
    match time_s {
        Some(time) => laps > 0 && close(duration(time), figures.time, figures.heats),
        None => laps == 0,
    }
}

/// Whether two sums over `heats` heats can be the same, each time rounded
/// to the millisecond.
fn close(a: Duration, b: Duration, heats: usize) -> bool {
    a.abs_diff(b) <= Duration::from_millis(heats as u64)
}

/// The saved sum `saved` once its heats give `after` instead of `before`.
fn moved_by(saved: Option<f64>, before: Duration, after: Duration) -> Duration {
    saved.map_or(after, |saved| {
        (duration(saved) + after).saturating_sub(before)
    })
}

fn duration(seconds: f64) -> Duration {
    Duration::from_millis((seconds.max(0.0) * 1_000.0).round() as u64)
}

fn seconds(duration: Duration) -> f64 {
    duration.as_millis() as f64 / 1_000.0
}

impl RaceResult {
    /// Takes back every penalty and correction in force that was given
    /// after the race.
    fn take_back_later_changes(&mut self) {
        let corrections: Vec<usize> = self
            .corrections
            .iter()
            .rev()
            .filter(|correction| correction.at_s.is_none() && !correction.revoked)
            .map(|correction| correction.id)
            .collect();
        for id in corrections {
            let _ = self.revoke_correction(id);
        }
        let penalties: Vec<usize> = self
            .penalties
            .iter()
            .filter(|penalty| {
                penalty.at_s.is_none() && penalty.status != ResultPenaltyStatus::Revoked
            })
            .map(|penalty| penalty.id)
            .collect();
        for id in penalties {
            let _ = self.revoke_penalty(id);
        }
    }

    /// Puts every penalty and correction of the race back in force that was
    /// taken back once the heat was over, which only the event log tells:
    /// after the heat everything is logged at its end.
    fn give_again_what_was_taken_back_later(&mut self) {
        let end = self.events.iter().map(|event| event.at_s);
        let end = end.fold(0.0, f64::max);
        let later: Vec<(Option<usize>, Option<usize>)> = self
            .events
            .iter()
            .rev()
            .take_while(|event| {
                let change = event.penalty.is_some() || event.correction.is_some();
                change && event.at_s >= end
            })
            .map(|event| match event.kind {
                ResultEventKind::PenaltyRevoked => (event.penalty, None),
                ResultEventKind::CorrectionRevoked => (None, event.correction),
                _ => (None, None),
            })
            .collect();
        for (penalty, correction) in later {
            if let Some(id) = penalty {
                self.give_penalty_again(id);
            }
            if let Some(id) = correction {
                self.correct_again(id);
            }
        }
    }
}
