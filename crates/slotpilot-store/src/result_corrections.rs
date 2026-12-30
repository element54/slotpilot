//! Corrections in results: what race control corrected of a lane's laps
//! (a pass the sensor missed, a pass that was no lap, a lap time that was
//! off, laps set by hand), during the run as saved with it, or after the
//! run, which changes the saved result at once. The laps and times of the
//! entries are those corrected; each entry keeps its laps as timed, so
//! corrections apply to them again when one is made or taken back.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use slotpilot_core::{Correction, CorrectionBook, CorrectionError, TimedLap, Timestamp};

use crate::results::{
    PenaltyTarget, RaceResult, ResultDriver, ResultEventKind, ResultKind, ResultTimedLap,
};

/// What a correction did. Laps count from 1, as the corrected laps stood
/// when it was made (in a qualifying of several runs those of its run);
/// times in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ResultCorrectionKind {
    /// The lap held a pass the sensor missed: it became two laps of half
    /// its time each.
    SplitLap { lap: usize },
    /// The lap was no lap: its time went into the next lap.
    RemoveLap { lap: usize },
    /// The lap took `time_ms`; the next lap got the difference.
    SetLapTime { lap: usize, time_ms: u64 },
    /// Laps added (taken off, if negative) without times.
    AdjustLaps { laps: i64 },
}

/// A correction in a result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultCorrection {
    /// Counting from 0 in the order made; events refer to it.
    pub id: usize,
    /// The lane of the entry it is for, counting from 1.
    pub lane: Option<usize>,
    /// The driver of the entry it is for.
    pub driver: Option<ResultDriver>,
    pub correction: ResultCorrectionKind,
    /// Taken back; it has no effect.
    pub revoked: bool,
    /// The race clock when it was made.
    pub at_s: Option<f64>,
    /// The run of a qualifying of several it is for, counting from 1; its
    /// `lane` is then the lane of that run. Missing in any other run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<usize>,
}

/// Why a correction could not be made or taken back in a result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultCorrectionError {
    /// Practice and the overall result of a race in heats have none
    /// (correct the heats).
    NoCorrections,
    /// There is no such entry, or several (of a result taken over from
    /// another race program that names neither lane nor driver).
    UnknownEntry,
    /// The entry has no such lap.
    NoSuchLap,
    /// The lap time must be above 0 and end before the next lap does.
    InvalidTime,
    /// Laps to add or take off must not be 0 nor leave fewer than none.
    InvalidLaps,
    UnknownCorrection,
    /// Only the latest correction of an entry still in force can be taken
    /// back.
    NotLatest,
}

impl RaceResult {
    /// Makes `correction` after the run for the entry `target` (in its run,
    /// if the qualifying had several), and classifies the result again.
    /// Returns the correction's id.
    pub fn correct(
        &mut self,
        target: PenaltyTarget,
        correction: ResultCorrectionKind,
    ) -> Result<usize, ResultCorrectionError> {
        if !matches!(
            self.kind,
            ResultKind::Race | ResultKind::Heat | ResultKind::Qualifying
        ) {
            return Err(ResultCorrectionError::NoCorrections);
        }
        let index = self
            .entry_of(target)
            .ok_or(ResultCorrectionError::UnknownEntry)?;
        let stint = self
            .stint_of(index, target)
            .ok_or(ResultCorrectionError::UnknownEntry)?;
        self.keep_timed_laps(index);
        let book = self.book(index, stint.run);
        let laps = book.apply(0, &self.raw_laps(index, stint.run));
        let count = (laps.len() as i64)
            .saturating_add(self.entries[index].untimed_laps)
            .saturating_add(book.lap_adjustment(0));
        // After the run any lap may end later; only the next lap bounds it.
        let open = Timestamp::from_millis(u64::MAX / 4);
        CorrectionBook::check(core_correction(correction), &laps, count, open).map_err(
            |error| match error {
                CorrectionError::NoSuchLap => ResultCorrectionError::NoSuchLap,
                CorrectionError::InvalidTime => ResultCorrectionError::InvalidTime,
                _ => ResultCorrectionError::InvalidLaps,
            },
        )?;
        let entry = &self.entries[index];
        let id = self.corrections.iter().map(|c| c.id + 1).max().unwrap_or(0);
        self.corrections.push(ResultCorrection {
            id,
            lane: stint.lane,
            driver: entry.driver.clone(),
            correction,
            revoked: false,
            at_s: None,
            run: stint.run,
        });
        self.apply_corrections(index);
        self.log_after(ResultEventKind::Correction, index, &stint, None, Some(id));
        self.classify(index);
        Ok(id)
    }

    /// Takes the correction `id` back after the run, the latest of its
    /// entry (in its run) still in force, and classifies the result again.
    pub fn revoke_correction(&mut self, id: usize) -> Result<(), ResultCorrectionError> {
        let at = self.corrections.iter().position(|c| c.id == id);
        let at = at.ok_or(ResultCorrectionError::UnknownCorrection)?;
        let record = &self.corrections[at];
        let latest = self
            .corrections
            .iter()
            .rev()
            .find(|other| {
                (other.run, other.lane, &other.driver) == (record.run, record.lane, &record.driver)
                    && !other.revoked
            })
            .map(|latest| latest.id);
        if latest != Some(id) {
            return Err(ResultCorrectionError::NotLatest);
        }
        let found = self.meant(record.run, record.lane, record.driver.as_ref());
        self.corrections[at].revoked = true;
        if let Some((index, stint)) = found {
            self.keep_timed_laps(index);
            self.apply_corrections(index);
            let kind = ResultEventKind::CorrectionRevoked;
            self.log_after(kind, index, &stint, None, Some(id));
            self.classify(index);
        }
        Ok(())
    }

    /// Puts correction `id` of the race, taken back since, in force again
    /// and classifies the result again; to see what it was like before.
    pub(crate) fn correct_again(&mut self, id: usize) {
        let of_race = |c: &ResultCorrection| c.id == id && c.at_s.is_some() && c.revoked;
        let Some(at) = self.corrections.iter().position(of_race) else {
            return;
        };
        self.corrections[at].revoked = false;
        let record = &self.corrections[at];
        if let Some((index, _)) = self.meant(record.run, record.lane, record.driver.as_ref()) {
            self.keep_timed_laps(index);
            self.apply_corrections(index);
            self.classify(index);
        }
    }

    /// Laps entry `index` got or lost by hand, by the corrections in force.
    pub(crate) fn lap_adjustment(&self, index: usize) -> i64 {
        let stints = self.entries[index].stints().into_iter();
        stints
            .map(|stint| self.book(index, stint.run).lap_adjustment(0))
            .fold(0, i64::saturating_add)
    }

    /// The corrections in force for entry `index` (in run `run`, if the
    /// qualifying had several), as the race logic applies them, on lane 0.
    pub(crate) fn book(&self, index: usize, run: Option<usize>) -> CorrectionBook {
        let mut book = CorrectionBook::new();
        for record in &self.corrections {
            let for_it =
                record.run == run && self.is_for(index, run, record.lane, record.driver.as_ref());
            if for_it && !record.revoked {
                book.give(0, core_correction(record.correction));
            }
        }
        book
    }

    /// Entry `index`'s laps as timed, in run `run` if the qualifying had
    /// several.
    pub(crate) fn raw_laps(&self, index: usize, run: Option<usize>) -> Vec<TimedLap> {
        let entry = &self.entries[index];
        let stint = entry.stints().into_iter().find(|stint| stint.run == run);
        stint
            .map_or(&[][..], |stint| &entry.timed_laps[stint.timed])
            .iter()
            .map(|lap| {
                let end = Timestamp::from_duration(millis(lap.end_s));
                TimedLap {
                    off_pace: lap.off_pace,
                    ..TimedLap::new(millis(lap.time_s), end)
                }
            })
            .collect()
    }

    /// Makes sure entry `index` keeps its laps as timed. Results saved
    /// before they were kept had no corrections, so their lap times are
    /// as timed; each lap ends where the next began, the last when the
    /// total says (in qualifying, from the first pass).
    fn keep_timed_laps(&mut self, index: usize) {
        let entry = &mut self.entries[index];
        if !entry.timed_laps.is_empty() || entry.lap_times_s.is_empty() {
            return;
        }
        let sum: f64 = entry.lap_times_s.iter().sum();
        let last = match (self.kind, entry.time_s) {
            (ResultKind::Race | ResultKind::Heat, Some(time)) => time - entry.penalty_s,
            _ => sum,
        };
        let mut end = round_ms(last - sum);
        entry.timed_laps = entry
            .lap_times_s
            .iter()
            .enumerate()
            .map(|(index, &time_s)| {
                end = round_ms(end + time_s);
                ResultTimedLap {
                    time_s,
                    end_s: end,
                    off_pace: entry.is_off_pace(index),
                }
            })
            .collect();
    }

    /// Brings entry `index`'s lap times, best lap, total and (in
    /// qualifying) laps in line with its corrections in force; laps in
    /// races and heats follow when it is classified.
    fn apply_corrections(&mut self, index: usize) {
        let mut laps = Vec::new();
        let mut counted = 0i64;
        let mut of_runs = Vec::new();
        for stint in self.entries[index].stints() {
            let book = self.book(index, stint.run);
            let driven = book.apply(0, &self.raw_laps(index, stint.run));
            let count = (driven.len() as i64)
                .saturating_add(self.entries[index].untimed_laps)
                .saturating_add(book.lap_adjustment(0));
            counted = counted.saturating_add(count.max(0));
            of_runs.push(driven.len());
            laps.extend(driven);
        }
        let kind = self.kind;
        let entry = &mut self.entries[index];
        // Without any lap times, only the number of laps can change.
        let untimed = entry.untimed_laps != 0 && entry.timed_laps.is_empty();
        let known = untimed.then_some(entry.time_s);
        let named = entry.best_beyond_laps();
        entry.lap_times_s = laps.iter().map(|lap| seconds(lap.time)).collect();
        entry.laps_off_pace = (1..=laps.len())
            .filter(|&lap| laps[lap - 1].off_pace)
            .collect();
        for (run, laps) in entry.runs.iter_mut().zip(of_runs) {
            run.laps = laps;
        }
        if !entry.lap_drivers.is_empty() {
            entry.lap_drivers = laps
                .iter()
                .filter_map(|lap| {
                    let end = lap.end.since_origin();
                    entry.driver_at(seconds(end))
                })
                .collect();
        }
        if entry.runs.is_empty() {
            entry.set_best_lap(named, 0);
        } else {
            entry.set_best_of_runs(&vec![0; entry.runs.len()]);
        }
        match kind {
            ResultKind::Qualifying => {
                entry.laps = usize::try_from(counted).unwrap_or(0);
            }
            _ => {
                entry.time_s = laps.last().map(|lap| {
                    let end = lap.end.since_origin();
                    round_ms(seconds(end) + entry.penalty_s)
                });
            }
        }
        if let Some(time_s) = known {
            entry.time_s = time_s;
        }
    }
}

/// The correction for the race logic.
fn core_correction(correction: ResultCorrectionKind) -> Correction {
    match correction {
        ResultCorrectionKind::SplitLap { lap } => Correction::SplitLap { lap },
        ResultCorrectionKind::RemoveLap { lap } => Correction::RemoveLap { lap },
        ResultCorrectionKind::SetLapTime { lap, time_ms } => Correction::SetLapTime {
            lap,
            time: Duration::from_millis(time_ms),
        },
        ResultCorrectionKind::AdjustLaps { laps } => Correction::AdjustLaps(laps),
    }
}

fn millis(seconds: f64) -> Duration {
    Duration::from_millis((seconds.max(0.0) * 1_000.0).round() as u64)
}

fn seconds(duration: Duration) -> f64 {
    duration.as_millis() as f64 / 1_000.0
}

fn round_ms(seconds: f64) -> f64 {
    (seconds * 1_000.0).round() / 1_000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::result_penalties::ResultPenaltyKind;
    use crate::results::tests::sample;

    /// The sample's winner: lane 2, driver 7, laps of 4.1 and 4.0 s, done
    /// at 8.1 s.
    const WINNER: PenaltyTarget = PenaltyTarget {
        run: None,
        lane: Some(2),
        driver: Some(7),
    };
    /// The second: lane 1, one lap of 4.5 s, 5 s penalty, 9.5 s in all.
    const SECOND: PenaltyTarget = PenaltyTarget {
        run: None,
        lane: Some(1),
        driver: None,
    };

    fn entry(result: &RaceResult, lane: usize) -> &crate::results::ResultEntry {
        result
            .entries
            .iter()
            .find(|entry| entry.lane == Some(lane))
            .unwrap()
    }

    #[test]
    fn laps_set_by_hand_alone_come_after_as_many_laps_driven() {
        for kind in [ResultKind::Race, ResultKind::Heat] {
            let mut result = sample();
            result.kind = kind;
            // Lane 1 first, so that only the time puts it behind on a tie.
            result.entries.swap(0, 1);
            // Lane 1's only lap struck, two laps set by hand instead: as
            // many laps as the winner's, none completed at any time.
            result
                .correct(SECOND, ResultCorrectionKind::RemoveLap { lap: 1 })
                .unwrap();
            result
                .correct(SECOND, ResultCorrectionKind::AdjustLaps { laps: 2 })
                .unwrap();
            let second = entry(&result, 1);
            assert_eq!((second.laps, second.time_s), (2, None), "{kind:?}");
            assert_eq!(result.entries[0].lane, Some(2), "{kind:?}");
            assert_eq!(result.entries[1].position, 2, "{kind:?}");
        }
    }

    #[test]
    fn laps_added_by_hand_come_after_as_many_laps_driven() {
        for kind in [ResultKind::Race, ResultKind::Heat] {
            let mut result = sample();
            result.kind = kind;
            // Lane 1 without its penalty: one lap, done at 4.5 s.
            let index = result.entries.iter().position(|e| e.lane == Some(1));
            let second = &mut result.entries[index.unwrap()];
            (second.penalty_s, second.time_s) = (0.0, Some(4.5));
            // A lap added by hand: as many laps as the winner's, the last
            // pass before the winner's.
            result
                .correct(SECOND, ResultCorrectionKind::AdjustLaps { laps: 1 })
                .unwrap();
            let second = entry(&result, 1);
            assert_eq!((second.laps, second.time_s), (2, Some(4.5)), "{kind:?}");
            assert_eq!(result.entries[0].lane, Some(2), "{kind:?}");
            assert_eq!(result.entries[1].position, 2, "{kind:?}");
        }
    }

    #[test]
    fn a_split_lap_after_the_run_reorders_the_result() {
        let mut result = sample();
        let id = result
            .correct(SECOND, ResultCorrectionKind::SplitLap { lap: 1 })
            .unwrap();
        assert_eq!(id, 0);
        let second = entry(&result, 1);
        assert_eq!(second.lap_times_s, [2.25, 2.25]);
        assert_eq!(second.laps, 2);
        assert_eq!(second.best_lap_s, Some(2.25));
        assert_eq!(second.time_s, Some(9.5));
        assert_eq!(second.timed_laps.len(), 1, "the laps as timed stay");
        // Two laps each; lane 2 got there first.
        assert_eq!(result.entries[0].lane, Some(2));
        let event = result.events.last().unwrap();
        assert_eq!(
            (event.kind, event.lane, event.correction),
            (ResultEventKind::Correction, Some(1), Some(0))
        );
        assert_eq!(result.corrections[0].at_s, None);
    }

    #[test]
    fn corrected_team_laps_keep_the_driver_who_completed_them() {
        let mut result = sample();
        let winner = result
            .entries
            .iter_mut()
            .find(|entry| entry.lane == Some(2))
            .unwrap();
        winner.drivers = vec![crate::results::ResultDriver {
            id: 8,
            name: "Bea".to_owned(),
            short_name: "BEA".to_owned(),
            birth_year: None,
        }];
        winner.driver_changes = vec![crate::results::ResultDriverChange {
            at_s: 5.0,
            lap: 2,
            driver: 8,
        }];
        winner.lap_drivers = vec![7, 8];
        result
            .correct(WINNER, ResultCorrectionKind::SplitLap { lap: 1 })
            .unwrap();
        // 2.05 s each, ending at 2.05 and 4.1 s, both before the change.
        assert_eq!(entry(&result, 2).lap_drivers, [7, 7, 8]);
        assert_eq!(entry(&result, 2).lap_driver(2).unwrap().name, "Bea");
    }

    #[test]
    fn laps_by_hand_and_lap_times_change_laps_and_total() {
        let mut result = sample();
        result
            .correct(SECOND, ResultCorrectionKind::AdjustLaps { laps: 2 })
            .unwrap();
        assert_eq!(entry(&result, 1).laps, 3);
        assert_eq!(result.entries[0].lane, Some(1));
        result
            .correct(
                WINNER,
                ResultCorrectionKind::SetLapTime {
                    lap: 2,
                    time_ms: 3_500,
                },
            )
            .unwrap();
        let winner = entry(&result, 2);
        assert_eq!(winner.lap_times_s, [4.1, 3.5]);
        assert_eq!(winner.time_s, Some(7.6));
        assert_eq!(
            result.correct(WINNER, ResultCorrectionKind::RemoveLap { lap: 3 }),
            Err(ResultCorrectionError::NoSuchLap)
        );
        assert_eq!(
            result.correct(WINNER, ResultCorrectionKind::AdjustLaps { laps: -3 }),
            Err(ResultCorrectionError::InvalidLaps)
        );
        assert_eq!(
            result.correct(
                WINNER,
                ResultCorrectionKind::SetLapTime {
                    lap: 1,
                    time_ms: 8_000
                }
            ),
            Err(ResultCorrectionError::InvalidTime)
        );
    }

    #[test]
    fn only_the_latest_correction_of_an_entry_is_taken_back() {
        let mut result = sample();
        result
            .correct(WINNER, ResultCorrectionKind::RemoveLap { lap: 2 })
            .unwrap();
        assert_eq!(entry(&result, 2).time_s, Some(4.1));
        assert_eq!(entry(&result, 2).laps, 1);
        result
            .correct(SECOND, ResultCorrectionKind::SplitLap { lap: 1 })
            .unwrap();
        result
            .correct(WINNER, ResultCorrectionKind::SplitLap { lap: 1 })
            .unwrap();
        assert_eq!(
            result.revoke_correction(0),
            Err(ResultCorrectionError::NotLatest)
        );
        result.revoke_correction(2).unwrap();
        result.revoke_correction(0).unwrap();
        let winner = entry(&result, 2);
        assert_eq!(winner.lap_times_s, [4.1, 4.0]);
        assert_eq!((winner.laps, winner.time_s), (2, Some(8.1)));
        assert_eq!(
            result.revoke_correction(0),
            Err(ResultCorrectionError::NotLatest)
        );
        assert_eq!(
            result.revoke_correction(9),
            Err(ResultCorrectionError::UnknownCorrection)
        );
        let kinds: Vec<_> = result
            .events
            .iter()
            .filter(|event| event.correction.is_some())
            .map(|event| event.kind)
            .collect();
        assert_eq!(
            kinds,
            [
                ResultEventKind::Correction,
                ResultEventKind::Correction,
                ResultEventKind::Correction,
                ResultEventKind::CorrectionRevoked,
                ResultEventKind::CorrectionRevoked,
            ]
        );
    }

    #[test]
    fn penalties_count_on_top_of_laps_by_hand() {
        let mut result = sample();
        result
            .correct(WINNER, ResultCorrectionKind::AdjustLaps { laps: 1 })
            .unwrap();
        result
            .give_penalty(WINNER, crate::ResultPenaltyKind::Laps { laps: 1 }, None)
            .unwrap();
        assert_eq!(entry(&result, 2).laps, 2);
        assert_eq!(result.penalties[0].lap, 3);
    }

    #[test]
    fn practice_and_the_overall_result_take_no_corrections() {
        for kind in [ResultKind::Practice, ResultKind::Meeting] {
            let mut result = sample();
            result.kind = kind;
            assert_eq!(
                result.correct(WINNER, ResultCorrectionKind::AdjustLaps { laps: 1 }),
                Err(ResultCorrectionError::NoCorrections)
            );
        }
    }

    #[test]
    fn qualifying_corrections_change_laps_and_best_lap() {
        let mut result = sample();
        result.kind = ResultKind::Qualifying;
        result
            .correct(WINNER, ResultCorrectionKind::SplitLap { lap: 2 })
            .unwrap();
        let winner = entry(&result, 2);
        assert_eq!(winner.laps, 3);
        assert_eq!(winner.best_lap_s, Some(2.0));
        assert_eq!(
            winner.time_s,
            Some(8.1),
            "qualifying has no total to change"
        );
    }

    #[test]
    fn corrections_are_written_with_their_kind() {
        let correction = ResultCorrection {
            run: None,
            id: 0,
            lane: Some(2),
            driver: None,
            correction: ResultCorrectionKind::SetLapTime {
                lap: 3,
                time_ms: 4_250,
            },
            revoked: false,
            at_s: Some(61.5),
        };
        let json = serde_json::to_value(&correction).unwrap();
        assert_eq!(
            json["correction"],
            serde_json::json!({"kind": "set_lap_time", "lap": 3, "time_ms": 4_250})
        );
        let read: ResultCorrection = serde_json::from_value(json).unwrap();
        assert_eq!(read, correction);
    }

    /// A result taken over from another race program: laps only as a number,
    /// and some without a time.
    #[test]
    fn laps_without_times_stay_when_a_result_is_changed() {
        let mut result = sample();
        result.entries[0].lap_times_s = Vec::new();
        result.entries[0].timed_laps = Vec::new();
        result.entries[0].laps = 30;
        result.entries[0].untimed_laps = 30;
        let (time, best) = (result.entries[0].time_s, result.entries[0].best_lap_s);
        let id = result
            .correct(WINNER, ResultCorrectionKind::AdjustLaps { laps: -1 })
            .unwrap();
        let winner = entry(&result, 2);
        assert_eq!(
            (winner.laps, winner.time_s, winner.best_lap_s),
            (29, time, best)
        );
        result
            .give_penalty(WINNER, crate::ResultPenaltyKind::Laps { laps: 40 }, None)
            .unwrap();
        assert_eq!(entry(&result, 2).laps, 0);
        result.revoke_penalty(result.penalties.len() - 1).unwrap();
        result.revoke_correction(id).unwrap();
        assert_eq!(entry(&result, 2).laps, 30);
    }

    /// The sample's winner as an imported entry: `timed` laps have their
    /// times, `untimed` more do not, the best of all was `best`.
    fn named(kind: ResultKind, timed: &[f64], untimed: i64, best: f64) -> RaceResult {
        let mut result = sample();
        result.kind = kind;
        let entry = &mut result.entries[0];
        entry.lap_times_s = timed.to_vec();
        entry.timed_laps = Vec::new();
        entry.untimed_laps = untimed;
        entry.laps = usize::try_from(timed.len() as i64 + untimed).unwrap();
        entry.best_lap_s = Some(best);
        result
    }

    fn best(result: &RaceResult) -> Option<f64> {
        entry(result, 2).best_lap_s
    }

    #[test]
    fn a_penalty_taken_back_leaves_a_named_best_lap_as_it_was() {
        for kind in [ResultKind::Race, ResultKind::Qualifying] {
            // No times, some, and as many as laps counted, but not the best.
            for (timed, untimed) in [(&[][..], 5), (&[4.4, 4.2], 1), (&[4.4, 4.2], 0)] {
                for penalty in [
                    crate::ResultPenaltyKind::Laps { laps: 1 },
                    crate::ResultPenaltyKind::Laps { laps: 9 },
                    crate::ResultPenaltyKind::Disqualified {},
                ] {
                    let mut result = named(kind, timed, untimed, 4.0);
                    let before = result.entries.clone();
                    let first = result.give_penalty(WINNER, penalty, None).unwrap();
                    let struck = kind == ResultKind::Qualifying
                        && penalty != crate::ResultPenaltyKind::Disqualified {};
                    if !struck {
                        assert_eq!(best(&result), Some(4.0), "{kind:?} {penalty:?}");
                    }
                    let second = result.give_penalty(WINNER, penalty, None).unwrap();
                    result.revoke_penalty(first).unwrap();
                    result.revoke_penalty(second).unwrap();
                    assert_eq!(result.entries, before, "{kind:?} {penalty:?}");
                }
            }
        }
    }

    #[test]
    fn a_struck_named_best_lap_leaves_the_best_known_of_the_rest() {
        let strike = |timed: &[f64], untimed, laps| {
            let mut result = named(ResultKind::Qualifying, timed, untimed, 4.0);
            let penalty = crate::ResultPenaltyKind::Laps { laps };
            result.give_penalty(WINNER, penalty, None).unwrap();
            best(&result)
        };
        // The best lap is surely struck, and nobody knows the others.
        assert_eq!(strike(&[], 5, 1), None);
        assert_eq!(strike(&[4.4, 4.2], 1, 1), Some(4.2));
        assert_eq!(strike(&[4.4, 4.2], 1, 2), Some(4.4));
        assert_eq!(strike(&[4.4, 4.2], 1, 3), None);
        // The named one is a single lap: struck once, not twice.
        assert_eq!(strike(&[4.4, 4.0], 1, 1), Some(4.4));
    }

    #[test]
    fn a_correction_keeps_a_named_best_lap() {
        for kind in [ResultKind::Race, ResultKind::Qualifying] {
            for (correction, expected) in [
                (ResultCorrectionKind::AdjustLaps { laps: 2 }, 4.0),
                (ResultCorrectionKind::AdjustLaps { laps: -2 }, 4.0),
                (ResultCorrectionKind::RemoveLap { lap: 1 }, 4.0),
                // As fast as the named one, then faster.
                (
                    ResultCorrectionKind::SetLapTime {
                        lap: 1,
                        time_ms: 4_000,
                    },
                    4.0,
                ),
                (ResultCorrectionKind::SplitLap { lap: 2 }, 2.1),
            ] {
                let mut result = named(kind, &[4.4, 4.2], 1, 4.0);
                let id = result.correct(WINNER, correction).unwrap();
                assert_eq!(best(&result), Some(expected), "{kind:?} {correction:?}");
                let penalty = crate::ResultPenaltyKind::Disqualified {};
                let given = result.give_penalty(WINNER, penalty, None).unwrap();
                result.revoke_penalty(given).unwrap();
                assert_eq!(best(&result), Some(expected), "{kind:?} {correction:?}");
                result.revoke_correction(id).unwrap();
                assert_eq!(best(&result), Some(4.0), "{kind:?} {correction:?}");
                assert_eq!(entry(&result, 2).named_best_lap_s, None);
            }
            let mut result = named(kind, &[], 5, 4.0);
            for laps in [2, -3] {
                let correction = ResultCorrectionKind::AdjustLaps { laps };
                result.correct(WINNER, correction).unwrap();
                assert_eq!(best(&result), Some(4.0));
            }
        }
    }

    #[test]
    fn a_named_best_lap_that_is_a_single_lap_goes_with_it() {
        let mut result = named(ResultKind::Race, &[4.0, 4.4, 4.2], 2, 4.0);
        let id = result
            .correct(WINNER, ResultCorrectionKind::RemoveLap { lap: 1 })
            .unwrap();
        assert_eq!(best(&result), Some(4.2));
        result.revoke_correction(id).unwrap();
        assert_eq!(best(&result), Some(4.0));
    }

    #[test]
    fn a_result_measured_here_keeps_no_named_best_lap() {
        let mut result = sample();
        result.kind = ResultKind::Qualifying;
        result
            .correct(WINNER, ResultCorrectionKind::SplitLap { lap: 2 })
            .unwrap();
        assert_eq!(best(&result), Some(2.0));
        let penalty = crate::ResultPenaltyKind::Laps { laps: 1 };
        let id = result.give_penalty(WINNER, penalty, None).unwrap();
        assert_eq!(best(&result), Some(2.0));
        assert_eq!(entry(&result, 2).named_best_lap_s, None);
        result.revoke_penalty(id).unwrap();
        result.revoke_correction(0).unwrap();
        assert_eq!(best(&result), Some(4.0));
        assert_eq!(entry(&result, 2).named_best_lap_s, None);
        assert!(!result.to_json().contains("named_best_lap_s"));
    }

    #[test]
    fn entries_nobody_can_tell_apart_are_not_changed() {
        let mut result = sample();
        for entry in &mut result.entries {
            (entry.lane, entry.driver) = (None, None);
        }
        let target = PenaltyTarget {
            run: None,
            lane: None,
            driver: None,
        };
        assert_eq!(
            result.correct(target, ResultCorrectionKind::AdjustLaps { laps: 1 }),
            Err(ResultCorrectionError::UnknownEntry)
        );
    }

    /// A qualifying in two groups that both drove in twice: driver 7 on
    /// lanes 1 and 2, driver 8 on lanes 2 and 1.
    fn in_two_runs() -> RaceResult {
        let mut result = sample();
        result.kind = ResultKind::Qualifying;
        result.penalties.clear();
        result.events.truncate(1);
        let laps = [
            (7, [(1, vec![4.2, 4.1]), (2, vec![4.0, 4.3])]),
            (8, [(2, vec![4.4, 3.9]), (1, vec![4.5])]),
        ];
        for (entry, (driver, runs)) in result.entries.iter_mut().zip(laps) {
            entry.driver = Some(crate::results::ResultDriver {
                id: driver,
                name: format!("Driver {driver}"),
                short_name: String::new(),
                birth_year: None,
            });
            entry.runs = (runs.iter().enumerate())
                .map(|(index, (lane, laps))| crate::results::ResultRun {
                    run: index + 1,
                    lane: *lane,
                    laps: laps.len(),
                    timed_laps: laps.len(),
                    car: None,
                    without_car: false,
                })
                .collect();
            entry.timed_laps = Vec::new();
            for (_, laps) in &runs {
                let mut clock = 0.0;
                for lap in laps {
                    clock += lap;
                    entry.timed_laps.push(ResultTimedLap {
                        off_pace: false,
                        time_s: *lap,
                        end_s: round_ms(clock),
                    });
                }
            }
            entry.lap_times_s = runs.iter().flat_map(|(_, laps)| laps.clone()).collect();
            entry.laps = entry.lap_times_s.len();
            entry.penalty_s = 0.0;
            entry.time_s = None;
            entry.set_best_of_runs(&[0, 0]);
        }
        result.classify(0);
        result
    }

    #[test]
    fn a_run_of_several_is_a_result_of_its_own() {
        let mut result = in_two_runs();
        let laps = |laps| ResultPenaltyKind::Laps { laps };
        let give = |result: &mut RaceResult, driver, run, penalty| {
            result
                .give_penalty(of_driver(driver, Some(run)), penalty, None)
                .unwrap();
        };
        give(&mut result, 7, 2, laps(1));
        // (driver, lane, best lap, laps), best first.
        let first = result.of_run(1);
        assert_eq!(
            ranking(&first),
            [(8, Some(2), Some(3.9), 2), (7, Some(1), Some(4.1), 2)]
        );
        assert!(first.penalties.is_empty());
        assert_eq!(first.entries[1].lap_times_s, [4.2, 4.1]);
        let second = result.of_run(2);
        assert_eq!(
            ranking(&second),
            [(7, Some(2), Some(4.3), 2), (8, Some(1), Some(4.5), 1)]
        );
        assert_eq!(second.entries[0].laps_deducted, 1);
        assert_eq!(
            (second.entries[0].position, second.entries[1].position),
            (1, 2)
        );

        give(&mut result, 8, 1, ResultPenaltyKind::Disqualified {});
        assert!(result.of_run(1).entries[1].disqualified);
        assert!(result.of_run(2).entries[1].disqualified, "in the next too");
        give(&mut result, 7, 2, ResultPenaltyKind::Disqualified {});
        let first = result.of_run(1);
        assert_eq!(first.entries[0].driver.as_ref().unwrap().id, 7);
        assert!(!first.entries[0].disqualified, "not in the one before");
    }

    fn of_driver(driver: i64, run: Option<usize>) -> PenaltyTarget {
        PenaltyTarget {
            run,
            lane: None,
            driver: Some(driver),
        }
    }

    fn ranking(result: &RaceResult) -> Vec<(i64, Option<usize>, Option<f64>, usize)> {
        let ranked = result.entries.iter();
        ranked
            .map(|entry| {
                let driver = entry.driver.as_ref().unwrap().id;
                (driver, entry.lane, entry.best_lap_s, entry.laps)
            })
            .collect()
    }

    #[test]
    fn the_best_lap_of_all_runs_counts_with_its_lane() {
        let result = in_two_runs();
        assert_eq!(
            ranking(&result),
            [(8, Some(2), Some(3.9), 3), (7, Some(2), Some(4.0), 4)]
        );
        let lanes = |entry: usize, laps: usize| -> Vec<_> {
            let entry = &result.entries[entry];
            (0..laps).map(|lap| entry.lane_of_lap(lap)).collect()
        };
        assert_eq!(lanes(0, 3), [Some(2), Some(2), Some(1)]);
        assert_eq!(lanes(1, 4), [Some(1), Some(1), Some(2), Some(2)]);
        assert_eq!(result.entries[1].lane_of_driven_lap(3), Some(2));
    }

    #[test]
    fn a_correction_is_for_one_run_of_a_qualifying_of_several() {
        let mut result = in_two_runs();
        // The best lap goes: the best of the other run counts, on its lane.
        let delete = ResultCorrectionKind::RemoveLap { lap: 2 };
        let first = result.correct(of_driver(8, Some(1)), delete).unwrap();
        assert_eq!(
            ranking(&result),
            [(7, Some(2), Some(4.0), 4), (8, Some(2), Some(4.4), 2)]
        );
        assert_eq!(
            (result.corrections[0].run, result.corrections[0].lane),
            (Some(1), Some(2))
        );
        assert_eq!(result.events.last().unwrap().run, Some(1));
        // Unnamed, the latest run is meant; laps count within it.
        let set = ResultCorrectionKind::SetLapTime {
            lap: 1,
            time_ms: 3_800,
        };
        let second = result.correct(of_driver(8, None), set).unwrap();
        assert_eq!(
            ranking(&result),
            [(8, Some(1), Some(3.8), 2), (7, Some(2), Some(4.0), 4)]
        );
        let runs: Vec<_> = result.entries[0].runs.iter().map(|run| run.laps).collect();
        assert_eq!(runs, [1, 1]);
        // That of the other run is no newer one.
        result.revoke_correction(first).unwrap();
        result.revoke_correction(second).unwrap();
        assert_eq!(ranking(&result), ranking(&in_two_runs()));
        assert_eq!(
            result.correct(of_driver(8, Some(3)), delete),
            Err(ResultCorrectionError::UnknownEntry)
        );
    }

    #[test]
    fn a_penalty_strikes_the_best_laps_of_its_run() {
        let mut result = in_two_runs();
        let laps = crate::results::ResultPenaltyKind::Laps { laps: 1 };
        // One of a run thrown away left a gap in the numbers.
        let id = result
            .give_penalty(of_driver(8, Some(1)), laps, None)
            .unwrap();
        result.penalties[0].id = 4;
        assert_eq!(id, 0);
        let more = result.give_penalty(of_driver(8, None), laps, None).unwrap();
        assert_eq!(more, 5);
        assert_eq!(
            ranking(&result),
            [(7, Some(2), Some(4.0), 4), (8, Some(2), Some(4.4), 3)]
        );
        assert_eq!(result.entries[1].laps_deducted, 2);
        result.revoke_penalty(4).unwrap();
        assert_eq!(ranking(&result)[0], (8, Some(2), Some(3.9), 3));
        result.revoke_penalty(5).unwrap();
        assert_eq!(ranking(&result), ranking(&in_two_runs()));
        let out = crate::results::ResultPenaltyKind::Disqualified {};
        result
            .give_penalty(of_driver(8, Some(1)), out, None)
            .unwrap();
        assert_eq!(ranking(&result)[1].0, 8);
        assert!(result.entries[1].disqualified);
    }
}
