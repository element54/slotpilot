//! Turning start/finish passes of one lane into laps and lap times.

use std::time::Duration;

use crate::correction::TimedLap;
use crate::time::Timestamp;

/// What happened to a pass reported for a lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassOutcome {
    /// The first pass: timing starts, no lap is completed yet.
    Started,
    /// A lap was completed in the given time.
    Lap(Duration),
    /// The pass was not counted.
    Rejected(Rejection),
}

/// Why a pass was not counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    /// Came sooner than the minimum lap time after the last counted pass,
    /// e.g. a bouncing sensor or a double detection.
    TooSoon,
    /// Has an earlier timestamp than the last counted pass.
    OutOfOrder,
}

/// What the first pass after the start signal means. Depends on where the
/// cars stand on the grid, so it is set per track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstPass {
    /// Cars stand just before the line and cross it right after the start:
    /// the first pass only starts timing.
    StartsTiming,
    /// Cars stand just past the line and drive a full lap first: the first
    /// pass completes lap 1, timed from the start signal.
    CompletesLap,
}

/// Counts laps and lap times for one lane.
#[derive(Debug, Clone)]
pub struct LaneTimer {
    min_lap: Duration,
    /// The last counted pass (or the start signal), from which the running
    /// lap is timed.
    last_pass: Option<Timestamp>,
    /// Before timing has started, passes earlier than this are rejected.
    not_before: Option<Timestamp>,
    laps: Vec<TimedLap>,
    /// The car started within a lap begun in the heat before, which its
    /// first pass completes, still to come.
    carried: bool,
    /// The car is past the line: it started so, or passed it since.
    past_line: bool,
}

impl LaneTimer {
    /// A free-running timer, as in practice: the first pass starts timing.
    /// Passes sooner than `min_lap` after the last counted pass are ignored.
    pub fn new(min_lap: Duration) -> Self {
        Self {
            min_lap,
            last_pass: None,
            not_before: None,
            laps: Vec::new(),
            carried: false,
            past_line: false,
        }
    }

    /// A timer for a race started at `start` (controller time). Passes
    /// before the start are rejected as out of order.
    pub fn started_at(min_lap: Duration, start: Timestamp, first_pass: FirstPass) -> Self {
        let mut timer = Self::new(min_lap);
        match first_pass {
            FirstPass::StartsTiming => timer.not_before = Some(start),
            FirstPass::CompletesLap => {
                timer.last_pass = Some(start);
                timer.past_line = true;
            }
        }
        timer
    }

    /// A timer for a race started at `start` with the car where it stopped
    /// within a lap in the heat before. The first pass completes that lap,
    /// however soon it comes; its time is only that from the start, so it
    /// is off pace ([`TimedLap::off_pace`]).
    pub fn started_within_lap(min_lap: Duration, start: Timestamp) -> Self {
        Self {
            carried: true,
            ..Self::started_at(min_lap, start, FirstPass::CompletesLap)
        }
    }

    /// Whether the car is within a lap, which its next pass completes: it
    /// started past the line or has passed it. Also after a pause that
    /// dropped the running lap: the car is where it is.
    pub fn within_lap(&self) -> bool {
        self.past_line
    }

    /// Drops the running lap: the next pass at or after `at` only starts
    /// timing again. Completed laps are kept, and a lap begun in the heat
    /// before stays to be completed: it has no time to lose.
    pub fn restart_timing(&mut self, at: Timestamp) {
        if self.carried {
            self.last_pass = Some(at);
            return;
        }
        self.last_pass = None;
        self.not_before = Some(at);
    }

    /// When the running lap began: the last counted pass, or the start
    /// signal where it times the first lap; `None` before timing started.
    pub fn running_since(&self) -> Option<Timestamp> {
        self.last_pass
    }

    /// Records a pass at start/finish and reports what it meant.
    pub fn record(&mut self, at: Timestamp) -> PassOutcome {
        let Some(last_pass) = self.last_pass else {
            if self.not_before.is_some_and(|start| at < start) {
                return PassOutcome::Rejected(Rejection::OutOfOrder);
            }
            self.last_pass = Some(at);
            self.past_line = true;
            return PassOutcome::Started;
        };
        let Some(lap) = at.since(last_pass) else {
            return PassOutcome::Rejected(Rejection::OutOfOrder);
        };
        if lap < self.min_lap && !self.carried {
            return PassOutcome::Rejected(Rejection::TooSoon);
        }
        self.last_pass = Some(at);
        self.laps.push(TimedLap {
            off_pace: std::mem::take(&mut self.carried),
            ..TimedLap::new(lap, at)
        });
        PassOutcome::Lap(lap)
    }

    /// [`Self::record`] for a pass of a car rolling out without power: a
    /// lap it completes is off pace ([`TimedLap::off_pace`]).
    pub fn record_rolling_out(&mut self, at: Timestamp) -> PassOutcome {
        let outcome = self.record(at);
        if let (PassOutcome::Lap(_), Some(lap)) = (outcome, self.laps.last_mut()) {
            lap.off_pace = true;
        }
        outcome
    }

    /// Takes back the lap just completed, e.g. one driven on an empty tank.
    /// The pass that completed it still times the next lap.
    pub fn uncount_last_lap(&mut self) {
        self.laps.pop();
    }

    /// Times of all completed laps, in order.
    pub fn laps(&self) -> Vec<Duration> {
        self.laps.iter().map(|lap| lap.time).collect()
    }

    pub fn lap_count(&self) -> usize {
        self.laps.len()
    }

    pub fn last_lap(&self) -> Option<Duration> {
        self.laps.last().map(|lap| lap.time)
    }

    /// When lap `lap` (counting from 1) was completed.
    #[cfg(test)]
    pub fn lap_completed_at(&self, lap: usize) -> Option<Timestamp> {
        let index = lap.checked_sub(1)?;
        self.laps.get(index).map(|lap| lap.end)
    }

    /// The best of the laps driven at pace.
    pub fn best_lap(&self) -> Option<Duration> {
        let at_pace = self.laps.iter().filter(|lap| !lap.off_pace);
        at_pace.map(|lap| lap.time).min()
    }

    /// Whether the lap completed last is off pace.
    pub fn last_lap_off_pace(&self) -> bool {
        self.laps.last().is_some_and(|lap| lap.off_pace)
    }

    /// All completed laps with when each was completed, in order.
    pub fn timed_laps(&self) -> &[TimedLap] {
        &self.laps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN_LAP: Duration = Duration::from_millis(1_500);

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    #[test]
    fn new_timer_has_no_laps() {
        let timer = LaneTimer::new(MIN_LAP);
        assert_eq!(timer.lap_count(), 0);
        assert!(timer.laps().is_empty());
        assert_eq!(timer.last_lap(), None);
        assert_eq!(timer.best_lap(), None);
    }

    #[test]
    fn first_pass_starts_timing_without_a_lap() {
        let mut timer = LaneTimer::new(MIN_LAP);
        assert_eq!(timer.record(at(10_000)), PassOutcome::Started);
        assert_eq!(timer.lap_count(), 0);
    }

    #[test]
    fn second_pass_completes_a_lap() {
        let mut timer = LaneTimer::new(MIN_LAP);
        timer.record(at(10_000));
        assert_eq!(timer.record(at(14_321)), PassOutcome::Lap(ms(4_321)));
        assert_eq!(timer.lap_count(), 1);
        assert_eq!(timer.laps(), [ms(4_321)]);
    }

    #[test]
    fn laps_are_timed_from_pass_to_pass() {
        let mut timer = LaneTimer::new(MIN_LAP);
        for t in [0, 4_000, 7_900, 12_100] {
            timer.record(at(t));
        }
        assert_eq!(timer.laps(), [ms(4_000), ms(3_900), ms(4_200)]);
        assert_eq!(timer.last_lap(), Some(ms(4_200)));
        assert_eq!(timer.best_lap(), Some(ms(3_900)));
    }

    #[test]
    fn remembers_when_each_lap_was_completed() {
        let mut timer = LaneTimer::new(MIN_LAP);
        for t in [0, 4_000, 7_900] {
            timer.record(at(t));
        }
        timer.record(at(7_902)); // bounce
        assert_eq!(timer.lap_completed_at(0), None);
        assert_eq!(timer.lap_completed_at(1), Some(at(4_000)));
        assert_eq!(timer.lap_completed_at(2), Some(at(7_900)));
        assert_eq!(timer.lap_completed_at(3), None);
    }

    #[test]
    fn restarting_timing_drops_the_running_lap_but_keeps_completed_ones() {
        let mut timer = LaneTimer::new(MIN_LAP);
        timer.record(at(0));
        timer.record(at(4_000));
        timer.restart_timing(at(6_000));
        assert_eq!(
            timer.record(at(5_999)),
            PassOutcome::Rejected(Rejection::OutOfOrder)
        );
        assert_eq!(timer.record(at(9_000)), PassOutcome::Started);
        assert_eq!(timer.record(at(13_000)), PassOutcome::Lap(ms(4_000)));
        assert_eq!(timer.laps(), [ms(4_000), ms(4_000)]);
    }

    #[test]
    fn an_uncounted_lap_still_times_the_next_one() {
        let mut timer = LaneTimer::new(MIN_LAP);
        timer.record(at(0));
        timer.record(at(4_000));
        timer.record(at(8_000));
        timer.uncount_last_lap();
        assert_eq!(timer.laps(), [ms(4_000)]);
        assert_eq!(timer.lap_completed_at(2), None);
        assert_eq!(timer.record(at(11_000)), PassOutcome::Lap(ms(3_000)));
        assert_eq!(timer.lap_completed_at(2), Some(at(11_000)));
    }

    #[test]
    fn a_car_started_within_a_lap_completes_it_with_its_first_pass() {
        let mut timer = LaneTimer::started_within_lap(MIN_LAP, at(10_000));
        assert!(timer.within_lap());
        assert_eq!(
            timer.record(at(9_990)),
            PassOutcome::Rejected(Rejection::OutOfOrder)
        );
        // Sooner than the minimum lap time, which holds again from then on.
        assert_eq!(timer.record(at(10_300)), PassOutcome::Lap(ms(300)));
        assert_eq!(
            timer.record(at(10_304)),
            PassOutcome::Rejected(Rejection::TooSoon)
        );
        assert_eq!(timer.record(at(15_300)), PassOutcome::Lap(ms(5_000)));
        assert_eq!(timer.best_lap(), Some(ms(5_000)));
        let off_pace: Vec<bool> = timer.timed_laps().iter().map(|l| l.off_pace).collect();
        assert_eq!(off_pace, [true, false]);
    }

    #[test]
    fn a_lap_begun_in_the_heat_before_survives_a_pause_that_drops_the_running_lap() {
        let mut timer = LaneTimer::started_within_lap(MIN_LAP, at(10_000));
        timer.restart_timing(at(20_000));
        assert_eq!(
            timer.record(at(19_000)),
            PassOutcome::Rejected(Rejection::OutOfOrder)
        );
        assert_eq!(timer.record(at(21_000)), PassOutcome::Lap(ms(1_000)));
        timer.restart_timing(at(30_000));
        assert_eq!(timer.record(at(31_000)), PassOutcome::Started);
        assert_eq!(timer.lap_count(), 1);
    }

    #[test]
    fn a_car_is_within_a_lap_once_it_is_past_the_line() {
        let past = LaneTimer::started_at(MIN_LAP, at(0), FirstPass::CompletesLap);
        assert!(past.within_lap());
        let mut before = LaneTimer::started_at(MIN_LAP, at(0), FirstPass::StartsTiming);
        assert!(!before.within_lap());
        before.record(at(500));
        assert!(before.within_lap());
        before.restart_timing(at(2_000));
        assert!(before.within_lap(), "the car is where it is");
    }

    #[test]
    fn a_lap_completed_rolling_out_counts_but_is_never_the_best() {
        let mut timer = LaneTimer::new(MIN_LAP);
        timer.record(at(0));
        timer.record(at(4_000));
        assert_eq!(
            timer.record_rolling_out(at(4_100)),
            PassOutcome::Rejected(Rejection::TooSoon)
        );
        assert!(!timer.timed_laps()[0].off_pace);
        assert_eq!(
            timer.record_rolling_out(at(7_000)),
            PassOutcome::Lap(ms(3_000))
        );
        assert!(timer.timed_laps()[1].off_pace);
        assert_eq!(timer.lap_count(), 2);
        assert_eq!(timer.best_lap(), Some(ms(4_000)));
    }

    #[test]
    fn pass_sooner_than_min_lap_is_rejected() {
        let mut timer = LaneTimer::new(MIN_LAP);
        timer.record(at(10_000));
        assert_eq!(
            timer.record(at(10_003)),
            PassOutcome::Rejected(Rejection::TooSoon)
        );
        assert_eq!(timer.lap_count(), 0);
    }

    #[test]
    fn pass_exactly_at_min_lap_is_counted() {
        let mut timer = LaneTimer::new(MIN_LAP);
        timer.record(at(10_000));
        assert_eq!(timer.record(at(11_500)), PassOutcome::Lap(MIN_LAP));
    }

    #[test]
    fn rejected_pass_does_not_restart_the_lap() {
        let mut timer = LaneTimer::new(MIN_LAP);
        timer.record(at(10_000));
        timer.record(at(10_004)); // bounce
        assert_eq!(timer.record(at(14_000)), PassOutcome::Lap(ms(4_000)));
    }

    #[test]
    fn bounce_after_a_lap_is_rejected() {
        let mut timer = LaneTimer::new(MIN_LAP);
        timer.record(at(0));
        timer.record(at(4_000));
        assert_eq!(
            timer.record(at(4_002)),
            PassOutcome::Rejected(Rejection::TooSoon)
        );
        assert_eq!(timer.laps(), [ms(4_000)]);
    }

    #[test]
    fn grid_before_line_first_pass_after_start_only_starts_timing() {
        let mut timer = LaneTimer::started_at(MIN_LAP, at(10_000), FirstPass::StartsTiming);
        assert_eq!(timer.record(at(10_400)), PassOutcome::Started);
        assert_eq!(timer.record(at(14_400)), PassOutcome::Lap(ms(4_000)));
    }

    #[test]
    fn grid_before_line_first_pass_may_come_sooner_than_min_lap() {
        let mut timer = LaneTimer::started_at(MIN_LAP, at(10_000), FirstPass::StartsTiming);
        assert_eq!(timer.record(at(10_001)), PassOutcome::Started);
    }

    #[test]
    fn grid_past_line_first_pass_completes_lap_one_from_the_start() {
        let mut timer = LaneTimer::started_at(MIN_LAP, at(10_000), FirstPass::CompletesLap);
        assert_eq!(timer.record(at(14_800)), PassOutcome::Lap(ms(4_800)));
        assert_eq!(timer.record(at(18_800)), PassOutcome::Lap(ms(4_000)));
        assert_eq!(timer.lap_count(), 2);
    }

    #[test]
    fn grid_past_line_first_lap_must_respect_min_lap() {
        let mut timer = LaneTimer::started_at(MIN_LAP, at(10_000), FirstPass::CompletesLap);
        assert_eq!(
            timer.record(at(10_200)),
            PassOutcome::Rejected(Rejection::TooSoon)
        );
    }

    #[test]
    fn pass_before_the_start_is_rejected() {
        for first_pass in [FirstPass::StartsTiming, FirstPass::CompletesLap] {
            let mut timer = LaneTimer::started_at(MIN_LAP, at(10_000), first_pass);
            assert_eq!(
                timer.record(at(9_990)),
                PassOutcome::Rejected(Rejection::OutOfOrder),
                "{first_pass:?}"
            );
            assert_eq!(timer.lap_count(), 0);
        }
    }

    #[test]
    fn pass_with_earlier_timestamp_is_rejected() {
        let mut timer = LaneTimer::new(MIN_LAP);
        timer.record(at(10_000));
        assert_eq!(
            timer.record(at(9_000)),
            PassOutcome::Rejected(Rejection::OutOfOrder)
        );
        assert_eq!(timer.record(at(14_000)), PassOutcome::Lap(ms(4_000)));
    }
}
