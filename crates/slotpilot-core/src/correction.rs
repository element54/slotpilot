//! Corrections race control makes to the laps a lane was timed with, when
//! the counting went wrong: a pass the sensor missed, a pass that was no
//! lap (a hand or another car at the sensor), a lap time that is off, or a
//! lap count to set by hand.
//!
//! The passes the controller reported stay as they are. A run keeps its
//! corrections in a [`CorrectionBook`], which turns a lane's timed laps
//! into the corrected ones whenever they are needed, so laps completed
//! after a correction fit in as they come.

use std::time::Duration;

use crate::time::Timestamp;

/// A correction of one lane's laps. Laps are numbered from 1 as the
/// corrected laps stood when it was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Correction {
    /// The lap held a pass the sensor missed: it becomes two laps of half
    /// its time each (the first rounded down to the millisecond).
    SplitLap { lap: usize },
    /// The lap was no lap: its time goes into the next lap. Without a next
    /// lap, the lap under way is timed from the pass before it.
    RemoveLap { lap: usize },
    /// The lap took `time`: the pass that ended it moves, and the next lap
    /// gets the difference, so later passes stay where they are.
    SetLapTime { lap: usize, time: Duration },
    /// Laps added (or taken off, if negative) without times, e.g. to set
    /// the lap count by hand.
    AdjustLaps(i64),
}

/// The most laps [`Correction::AdjustLaps`] adds or takes off at once.
pub const MAX_LAP_ADJUSTMENT: i64 = 10_000;

/// A completed lap: its time and when it was completed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedLap {
    pub time: Duration,
    pub end: Timestamp,
    /// The lap counts as any other, but its time says nothing about the
    /// driving: in a race ending with the metre lap, it was completed
    /// rolling out after the time, or begun in the heat before and only
    /// completed in this one. It is never a best lap nor a reference, and
    /// no statistics of lap times take it in.
    pub off_pace: bool,
}

impl TimedLap {
    /// A lap driven at pace, as nearly every lap is.
    pub fn new(time: Duration, end: Timestamp) -> Self {
        Self {
            time,
            end,
            off_pace: false,
        }
    }
}

/// A correction's number within its run, counting from 0 in the order
/// made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CorrectionId(pub usize);

/// A correction made in a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorrectionRecord {
    pub id: CorrectionId,
    /// The lane (or seat) it corrects, counting from 0.
    pub lane: usize,
    pub correction: Correction,
    /// Taken back by race control; it has no effect.
    pub revoked: bool,
}

/// Why a correction could not be made or taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrectionError {
    UnknownLane,
    /// The lane has no such lap.
    NoSuchLap,
    /// The lap time is zero, or would move its pass past the next one or
    /// into the future.
    InvalidTime,
    /// The lap count would drop below zero, or the adjustment is zero or
    /// beyond [`MAX_LAP_ADJUSTMENT`].
    InvalidLaps,
    UnknownCorrection,
    /// Only the latest correction of a lane, not yet taken back, can be
    /// taken back.
    NotLatest,
    /// Corrections do not exist in this kind of run.
    NotAllowed,
}

/// The corrections of one run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CorrectionBook {
    records: Vec<CorrectionRecord>,
}

impl CorrectionBook {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every correction made, in order, also those taken back.
    pub fn records(&self) -> &[CorrectionRecord] {
        &self.records
    }

    /// Checks `correction` for a lane whose corrected laps are `laps` (as
    /// [`Self::apply`] gives them) and whose lap count is `count` (with
    /// adjustments), at `now`.
    pub fn check(
        correction: Correction,
        laps: &[TimedLap],
        count: i64,
        now: Timestamp,
    ) -> Result<(), CorrectionError> {
        let lap = |lap: usize| {
            lap.checked_sub(1)
                .and_then(|index| laps.get(index).map(|found| (index, *found)))
                .ok_or(CorrectionError::NoSuchLap)
        };
        match correction {
            Correction::SplitLap { lap: number } | Correction::RemoveLap { lap: number } => {
                lap(number).map(|_| ())
            }
            Correction::SetLapTime { lap: number, time } => {
                let (index, found) = lap(number)?;
                let end = shifted_back(found.end, found.time) + time;
                let limit = laps.get(index + 1).map_or(now, |next| next.end);
                if time.is_zero() || end >= limit && end != found.end {
                    return Err(CorrectionError::InvalidTime);
                }
                Ok(())
            }
            Correction::AdjustLaps(laps) => {
                let counted = count.checked_add(laps).filter(|&count| count >= 0);
                if laps == 0 || laps.abs_diff(0) > MAX_LAP_ADJUSTMENT as u64 || counted.is_none() {
                    return Err(CorrectionError::InvalidLaps);
                }
                Ok(())
            }
        }
    }

    /// Records `correction` for `lane`; check it first.
    pub fn give(&mut self, lane: usize, correction: Correction) -> CorrectionId {
        let id = CorrectionId(self.records.len());
        self.records.push(CorrectionRecord {
            id,
            lane,
            correction,
            revoked: false,
        });
        id
    }

    /// Takes the correction `id` back; only the latest of its lane that
    /// is still in force.
    pub fn revoke(&mut self, id: CorrectionId) -> Result<CorrectionRecord, CorrectionError> {
        let record = *self
            .records
            .get(id.0)
            .ok_or(CorrectionError::UnknownCorrection)?;
        let latest = self
            .records
            .iter()
            .rev()
            .find(|other| other.lane == record.lane && !other.revoked);
        if latest.map(|latest| latest.id) != Some(id) {
            return Err(CorrectionError::NotLatest);
        }
        self.records[id.0].revoked = true;
        Ok(self.records[id.0])
    }

    /// The corrections of `lane` in force, in order.
    fn in_force(&self, lane: usize) -> impl Iterator<Item = Correction> + '_ {
        self.records
            .iter()
            .filter(move |record| record.lane == lane && !record.revoked)
            .map(|record| record.correction)
    }

    /// `lane`'s laps as timed (`raw`), corrected.
    pub fn apply(&self, lane: usize, raw: &[TimedLap]) -> Vec<TimedLap> {
        self.trace(lane, raw)
            .into_iter()
            .map(|(lap, _)| lap)
            .collect()
    }

    /// `lane`'s laps as timed (`raw`), corrected, each with the index in
    /// `raw` of the lap whose pass ended it; `None` for the first half of
    /// a split lap, whose pass the sensor missed.
    pub fn trace(&self, lane: usize, raw: &[TimedLap]) -> Vec<(TimedLap, Option<usize>)> {
        let mut laps = raw
            .iter()
            .enumerate()
            .map(|(index, &lap)| (lap, Some(index)))
            .collect();
        for correction in self.in_force(lane) {
            apply(&mut laps, correction);
        }
        laps
    }

    /// Laps added to `lane`'s count without times (negative: taken off),
    /// held to what an `i64` holds.
    pub fn lap_adjustment(&self, lane: usize) -> i64 {
        self.in_force(lane)
            .map(|correction| match correction {
                Correction::AdjustLaps(laps) => laps,
                _ => 0,
            })
            .fold(0, i64::saturating_add)
    }
}

fn apply(laps: &mut Vec<(TimedLap, Option<usize>)>, correction: Correction) {
    let index = |lap: usize| lap.checked_sub(1).filter(|&index| index < laps.len());
    match correction {
        Correction::SplitLap { lap } => {
            let Some(index) = index(lap) else { return };
            let (whole, _) = laps[index];
            // Whole milliseconds, as lap times are shown.
            let half_ms = whole.time.as_millis() / 2;
            let first = Duration::from_millis(u64::try_from(half_ms).unwrap_or(u64::MAX));
            let second = whole.time - first;
            laps[index].0.time = second;
            laps.insert(
                index,
                (
                    TimedLap {
                        time: first,
                        end: shifted_back(whole.end, second),
                        ..whole
                    },
                    None,
                ),
            );
        }
        Correction::RemoveLap { lap } => {
            let Some(index) = index(lap) else { return };
            let (removed, _) = laps.remove(index);
            if let Some((next, _)) = laps.get_mut(index) {
                next.time += removed.time;
                next.off_pace |= removed.off_pace;
            }
        }
        Correction::SetLapTime { lap, time } => {
            let Some(index) = index(lap) else { return };
            let (old, _) = laps[index];
            let end = shifted_back(old.end, old.time) + time;
            laps[index].0 = TimedLap { time, end, ..old };
            if let Some((next, _)) = laps.get_mut(index + 1) {
                next.time = next.end.since(end).unwrap_or_default();
            }
        }
        Correction::AdjustLaps(_) => {}
    }
}

/// `by` before `at`, or the clock's origin.
fn shifted_back(at: Timestamp, by: Duration) -> Timestamp {
    Timestamp::from_duration(at.since_origin().saturating_sub(by))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    /// Laps of the given times, the first begun at 0.
    fn timed(times: &[u64]) -> Vec<TimedLap> {
        let mut end = 0;
        times
            .iter()
            .map(|&time| {
                end += time;
                TimedLap::new(ms(time), at(end))
            })
            .collect()
    }

    fn times(laps: &[TimedLap]) -> Vec<u64> {
        laps.iter().map(|lap| lap.time.as_millis() as u64).collect()
    }

    fn ends(laps: &[TimedLap]) -> Vec<u64> {
        laps.iter()
            .map(|lap| lap.end.since(at(0)).unwrap().as_millis() as u64)
            .collect()
    }

    fn corrected(raw: &[u64], corrections: &[Correction]) -> Vec<TimedLap> {
        let mut book = CorrectionBook::new();
        for &correction in corrections {
            book.give(0, correction);
        }
        book.apply(0, &timed(raw))
    }

    #[test]
    fn a_split_lap_becomes_two_halves() {
        let laps = corrected(&[3_000, 6_001, 3_000], &[Correction::SplitLap { lap: 2 }]);
        assert_eq!(times(&laps), [3_000, 3_000, 3_001, 3_000]);
        assert_eq!(ends(&laps), [3_000, 6_000, 9_001, 12_001]);
    }

    #[test]
    fn a_removed_lap_goes_into_the_next() {
        let laps = corrected(&[3_000, 500, 2_600], &[Correction::RemoveLap { lap: 2 }]);
        assert_eq!(times(&laps), [3_000, 3_100]);
        assert_eq!(ends(&laps), [3_000, 6_100]);
        // The last lap removed: the lap under way goes on from the pass
        // before it, so the next lap timed takes its time.
        let mut book = CorrectionBook::new();
        book.give(0, Correction::RemoveLap { lap: 2 });
        assert_eq!(times(&book.apply(0, &timed(&[3_000, 500]))), [3_000]);
        assert_eq!(
            times(&book.apply(0, &timed(&[3_000, 500, 2_600]))),
            [3_000, 3_100]
        );
    }

    #[test]
    fn a_corrected_lap_off_pace_stays_off_pace() {
        let mut raw = timed(&[3_000, 4_000, 3_000]);
        raw[1].off_pace = true;
        let marks = |correction| {
            let mut book = CorrectionBook::new();
            book.give(0, correction);
            let laps = book.apply(0, &raw);
            laps.iter().map(|lap| lap.off_pace).collect::<Vec<_>>()
        };
        assert_eq!(
            marks(Correction::SplitLap { lap: 2 }),
            [false, true, true, false]
        );
        // The next lap takes the time of the one removed.
        assert_eq!(marks(Correction::RemoveLap { lap: 2 }), [false, true]);
        assert_eq!(marks(Correction::RemoveLap { lap: 1 }), [true, false]);
        let time = ms(3_500);
        assert_eq!(
            marks(Correction::SetLapTime { lap: 2, time }),
            [false, true, false]
        );
    }

    #[test]
    fn a_lap_time_set_moves_its_pass_and_the_next_lap_takes_the_difference() {
        let set = Correction::SetLapTime {
            lap: 1,
            time: ms(2_800),
        };
        let laps = corrected(&[3_000, 3_000], &[set]);
        assert_eq!(times(&laps), [2_800, 3_200]);
        assert_eq!(ends(&laps), [2_800, 6_000]);
        // On the last lap the total changes, until a next lap comes.
        let mut book = CorrectionBook::new();
        book.give(0, set);
        assert_eq!(ends(&book.apply(0, &timed(&[3_000]))), [2_800]);
    }

    #[test]
    fn corrections_apply_in_the_order_made() {
        let laps = corrected(
            &[3_000, 6_000, 3_000],
            &[
                Correction::SplitLap { lap: 2 },
                Correction::RemoveLap { lap: 4 },
            ],
        );
        assert_eq!(times(&laps), [3_000, 3_000, 3_000]);
    }

    #[test]
    fn corrected_laps_know_the_pass_that_ended_them() {
        let mut book = CorrectionBook::new();
        book.give(0, Correction::SplitLap { lap: 2 });
        book.give(0, Correction::RemoveLap { lap: 4 });
        let set = Correction::SetLapTime {
            lap: 1,
            time: ms(2_900),
        };
        book.give(0, set);
        let raw = timed(&[3_000, 6_000, 500, 2_500]);
        let laps = book.trace(0, &raw);
        let passes: Vec<_> = laps.iter().map(|(_, pass)| *pass).collect();
        assert_eq!(passes, [Some(0), None, Some(1), Some(3)]);
    }

    #[test]
    fn laps_are_adjusted_without_times() {
        let mut book = CorrectionBook::new();
        book.give(0, Correction::AdjustLaps(2));
        book.give(1, Correction::AdjustLaps(-1));
        book.give(0, Correction::AdjustLaps(-1));
        assert_eq!(book.lap_adjustment(0), 1);
        assert_eq!(book.lap_adjustment(1), -1);
        assert_eq!(times(&book.apply(0, &timed(&[3_000]))), [3_000]);
    }

    #[test]
    fn only_the_latest_correction_of_a_lane_is_taken_back() {
        let mut book = CorrectionBook::new();
        let first = book.give(0, Correction::SplitLap { lap: 1 });
        let other_lane = book.give(1, Correction::AdjustLaps(1));
        let second = book.give(0, Correction::AdjustLaps(1));
        assert_eq!(book.revoke(first), Err(CorrectionError::NotLatest));
        assert!(book.revoke(second).unwrap().revoked);
        assert_eq!(book.revoke(second), Err(CorrectionError::NotLatest));
        assert!(book.revoke(first).is_ok());
        assert!(book.revoke(other_lane).is_ok());
        assert_eq!(
            book.revoke(CorrectionId(9)),
            Err(CorrectionError::UnknownCorrection)
        );
        assert_eq!(times(&book.apply(0, &timed(&[3_000]))), [3_000]);
        assert_eq!(book.records().len(), 3);
    }

    #[test]
    fn corrections_are_checked_against_the_laps() {
        let laps = timed(&[3_000, 3_000]);
        let check = |correction| CorrectionBook::check(correction, &laps, 2, at(7_000));
        assert_eq!(check(Correction::SplitLap { lap: 2 }), Ok(()));
        for lap in [0, 3] {
            assert_eq!(
                check(Correction::RemoveLap { lap }),
                Err(CorrectionError::NoSuchLap)
            );
        }
        let set = |lap, time| {
            check(Correction::SetLapTime {
                lap,
                time: ms(time),
            })
        };
        assert_eq!(set(1, 5_999), Ok(()));
        assert_eq!(set(1, 6_000), Err(CorrectionError::InvalidTime));
        assert_eq!(set(1, 0), Err(CorrectionError::InvalidTime));
        // The last lap cannot end in the future.
        assert_eq!(set(2, 3_999), Ok(()));
        assert_eq!(set(2, 4_000), Err(CorrectionError::InvalidTime));
        assert_eq!(
            check(Correction::AdjustLaps(0)),
            Err(CorrectionError::InvalidLaps)
        );
        assert_eq!(check(Correction::AdjustLaps(-2)), Ok(()));
        assert_eq!(
            check(Correction::AdjustLaps(-3)),
            Err(CorrectionError::InvalidLaps)
        );
        // At most so many laps at once, and never past what a count holds.
        assert_eq!(check(Correction::AdjustLaps(MAX_LAP_ADJUSTMENT)), Ok(()));
        for laps in [
            MAX_LAP_ADJUSTMENT + 1,
            -MAX_LAP_ADJUSTMENT - 1,
            i64::MAX,
            i64::MIN,
        ] {
            assert_eq!(
                check(Correction::AdjustLaps(laps)),
                Err(CorrectionError::InvalidLaps),
                "{laps}"
            );
        }
        assert_eq!(
            CorrectionBook::check(Correction::AdjustLaps(1), &laps, i64::MAX, at(7_000)),
            Err(CorrectionError::InvalidLaps)
        );
    }

    #[test]
    fn laps_adjusted_add_up_without_overflowing() {
        let mut book = CorrectionBook::new();
        book.give(0, Correction::AdjustLaps(i64::MAX));
        book.give(0, Correction::AdjustLaps(1));
        assert_eq!(book.lap_adjustment(0), i64::MAX);
    }
}
