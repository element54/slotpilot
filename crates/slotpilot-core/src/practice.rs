//! Practice: free driving on all lanes at once, with lap times per lane.

use std::time::Duration;

use crate::driving_style::DrivingStyle;
use crate::fuel::{FuelGauge, FuelRules};
use crate::race::{
    ControlError, FinishRule, PauseRules, Race, RaceMode, RacePass, RaceRules, RaceState,
    TrackSettings,
};
use crate::time::Timestamp;
use crate::tires::{TireGauge, TireRules};
use crate::weather::RainRules;

/// How the practice standings are ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PracticeRanking {
    /// Fastest best lap first; a tie goes to whoever set that time first.
    /// Lanes without a lap come last.
    BestLap,
    /// Most laps first, like a race; a tie goes to whoever completed that
    /// many laps first.
    Laps,
}

/// What ends a practice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PracticeEnd {
    /// Only race control ends the practice.
    Open,
    /// The practice ends once this much practice time has run out, the way
    /// a time race does.
    TimeLimit(Duration),
}

/// The rules of a practice, from the race profile.
#[derive(Debug, Clone, PartialEq)]
pub struct PracticeRules {
    pub ranking: PracticeRanking,
    pub end: PracticeEnd,
    pub pause: PauseRules,
    /// `None` for a practice without fuel. A penalty for laps on an empty
    /// tank adds to a total time, which practice has none of: such laps
    /// then just count.
    pub fuel: Option<FuelRules>,
    /// `None` for a practice without tire wear. Penalties for worn tires
    /// or the wrong type have no effect, as those for an empty tank.
    pub tires: Option<TireRules>,
    /// `None` for a practice without rain.
    pub rain: Option<RainRules>,
    /// `None` for fuel and tire wear the same on every lap.
    pub driving_style: Option<DrivingStyle>,
}

/// One row of the practice standings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PracticeStanding {
    /// Lane index, counting from 0.
    pub lane: usize,
    pub laps: usize,
    pub last_lap: Option<Duration>,
    pub best_lap: Option<Duration>,
    /// The lane completed its last lap after the time limit.
    pub finished: bool,
}

/// What practice keeps per lane on top of the lane's timer.
#[derive(Debug, Clone, Copy, Default)]
struct LaneLog {
    /// The lane has had a counted pass.
    driven: bool,
    /// The best lap so far and when it was first set.
    best: Option<(Duration, Timestamp)>,
}

/// Free driving on all lanes of a track, each lap timed per lane with the
/// minimum lap time and first-pass rule of the track.
///
/// With [`PracticeEnd::TimeLimit`], practice time is kept like the clock of a
/// time race, including [`PauseRules::race_clock`]. Passes before the limit
/// count as usual. The first pass of a lane at or after the limit completes
/// its running lap, which still counts, and ends practice for that lane
/// ([`RacePass::Finished`]); its later passes are rejected. The practice is
/// over once every lane that has had a counted pass has finished; lanes
/// nobody drove are not waited for. Race control can end it at any time.
#[derive(Debug, Clone)]
pub struct Practice {
    ranking: PracticeRanking,
    limit: Option<Duration>,
    /// Does the timing, pausing and time keeping, as a time race without a
    /// goal when the practice is open-ended.
    race: Race,
    lanes: Vec<LaneLog>,
}

impl Practice {
    /// A practice whose start signal was given at `start` (controller time).
    pub fn start(track: TrackSettings, rules: PracticeRules, start: Timestamp) -> Self {
        let (mode, limit) = match rules.end {
            // A lap goal that is never reached.
            PracticeEnd::Open => (RaceMode::Laps(usize::MAX), None),
            PracticeEnd::TimeLimit(limit) => (RaceMode::Time(limit), Some(limit)),
        };
        let race_rules = RaceRules {
            driving_style: rules.driving_style,
            stop_and_go: Default::default(),
            ranking: Default::default(),
            knockout: None,
            mode,
            finish_rule: FinishRule::EachDriver,
            time_end: Default::default(),
            pause: rules.pause,
            fuel: rules.fuel,
            tires: rules.tires,
            rain: rules.rain,
        };
        let lanes = vec![LaneLog::default(); track.lanes.len()];
        Self {
            ranking: rules.ranking,
            limit,
            race: Race::start(track, race_rules, start),
            lanes,
        }
    }

    pub fn state(&self) -> RaceState {
        self.race.state()
    }

    /// Whether the time is up for every lane or race control ended the
    /// practice.
    pub fn is_over(&self) -> bool {
        self.race.is_over()
    }

    /// Pauses the practice at `at`, e.g. for chaos. Passes are rejected
    /// until it is resumed.
    pub fn pause(&mut self, at: Timestamp) -> Result<(), ControlError> {
        self.race.pause(at)
    }

    pub fn resume(&mut self, at: Timestamp) -> Result<(), ControlError> {
        self.race.resume(at)
    }

    /// Ends the practice at `at`.
    pub fn end(&mut self, at: Timestamp) -> Result<(), ControlError> {
        self.race.end(at)
    }

    /// Practice time at `now`. If the clock stops during pauses, pauses are
    /// not counted.
    pub fn elapsed(&self, now: Timestamp) -> Duration {
        self.race.elapsed(now)
    }

    /// Whether the practice clock runs now, see [`Race::clock_runs`].
    pub fn clock_runs(&self) -> bool {
        self.race.clock_runs()
    }

    /// Practice time left at `now`, or `None` if the practice is open-ended.
    pub fn remaining(&self, now: Timestamp) -> Option<Duration> {
        let limit = self.limit?;
        Some(limit.saturating_sub(self.elapsed(now)))
    }

    /// Records a pass at start/finish on `lane` (counting from 0).
    pub fn record(&mut self, lane: usize, at: Timestamp) -> RacePass {
        let pass = self.race.record(lane, at);
        let log = match pass {
            RacePass::Rejected(_) => return pass,
            RacePass::Started | RacePass::Lap(_) | RacePass::Finished(_) => &mut self.lanes[lane],
        };
        log.driven = true;
        if let RacePass::Lap(lap) | RacePass::Finished(lap) = pass
            && log.best.is_none_or(|(best, _)| lap < best)
        {
            log.best = Some((lap, at));
        }
        if matches!(pass, RacePass::Finished(_)) && !self.race.is_over() && self.all_done() {
            // Cannot fail: the practice is not over yet.
            let _ = self.race.end(at);
        }
        pass
    }

    /// The car on `lane` left the start/finish sensor at `at`, see
    /// [`Race::leave`].
    pub fn leave(&mut self, lane: usize, at: Timestamp) {
        self.race.leave(lane, at);
    }

    /// The car on `lane` reached its refuel point apart from start/finish
    /// at `at`.
    pub fn enter_refuel_point(&mut self, lane: usize, at: Timestamp) {
        self.race.enter_refuel_point(lane, at);
    }

    /// The car on `lane` left its refuel point apart from start/finish at
    /// `at`.
    pub fn leave_refuel_point(&mut self, lane: usize, at: Timestamp) {
        self.race.leave_refuel_point(lane, at);
    }

    /// What the tank of `lane` shows at `now`; `None` without fuel.
    pub fn fuel(&self, lane: usize, now: Timestamp) -> Option<FuelGauge> {
        self.race.fuel(lane, now)
    }

    /// What the tires of `lane` show at `now`; `None` without tire wear.
    pub fn tires(&self, lane: usize, now: Timestamp) -> Option<TireGauge> {
        self.race.tires(lane, now)
    }

    /// Works out the weather and tire changes up to `now`, see
    /// [`Race::advance`].
    pub fn advance(&mut self, now: Timestamp) {
        self.race.advance(now);
    }

    /// Race control calls rain or dry weather, see [`Race::call_weather`].
    pub fn call_weather(&mut self, rain: bool, at: Timestamp) -> Result<(), ControlError> {
        self.race.call_weather(rain, at)
    }

    /// The race that times the practice, e.g. for its weather and tire
    /// changes.
    pub fn race(&self) -> &Race {
        &self.race
    }

    /// When `lane` completed its last lap after the time limit; `None`
    /// while it still drives.
    pub fn finished_at(&self, lane: usize) -> Option<Timestamp> {
        self.race.finished_at(lane)
    }

    /// Whether every lane that has driven has finished.
    fn all_done(&self) -> bool {
        self.race
            .standings()
            .iter()
            .all(|s| s.finished || !self.lanes[s.lane].driven)
    }

    /// The times of the laps `lane` has completed, in order.
    pub fn laps(&self, lane: usize) -> Vec<Duration> {
        self.race.laps(lane)
    }

    /// The race clock at the end of each lap `lane` has completed.
    pub fn lap_clocks(&self, lane: usize) -> Vec<Duration> {
        self.race.lap_clocks(lane)
    }

    /// Current standings, ordered by the ranking of the rules. Lane order
    /// breaks the remaining ties.
    pub fn standings(&self) -> Vec<PracticeStanding> {
        // The race already orders by laps, then by who got there first.
        let mut standings: Vec<_> = self
            .race
            .standings()
            .into_iter()
            .map(|s| PracticeStanding {
                lane: s.lane,
                laps: s.laps,
                last_lap: s.last_lap,
                best_lap: s.best_lap,
                finished: s.finished,
            })
            .collect();
        if self.ranking == PracticeRanking::BestLap {
            standings.sort_by_key(|s| {
                let best = self.lanes[s.lane].best;
                (best.is_none(), best, s.lane)
            });
        }
        standings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lap::{FirstPass, Rejection};
    use crate::race::{LaneSettings, RaceClockOnPause, RaceRejection, RunningLapOnPause};

    const MIN_LAP: Duration = Duration::from_millis(1_500);
    const START: Timestamp = Timestamp::from_millis(10_000);

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    /// `millis` after the start signal.
    fn t(millis: u64) -> Timestamp {
        START + ms(millis)
    }

    const CONTINUE: PauseRules = PauseRules {
        running_lap: RunningLapOnPause::Continue,
        race_clock: RaceClockOnPause::Runs,
    };

    fn track(lanes: usize, first_pass: FirstPass) -> TrackSettings {
        TrackSettings {
            first_pass,
            lanes: vec![LaneSettings::new(MIN_LAP); lanes],
        }
    }

    fn practice_with(lanes: usize, ranking: PracticeRanking, end: PracticeEnd) -> Practice {
        let rules = PracticeRules {
            driving_style: None,
            tires: None,
            rain: None,
            ranking,
            end,
            pause: CONTINUE,
            fuel: None,
        };
        Practice::start(track(lanes, FirstPass::CompletesLap), rules, START)
    }

    fn open(lanes: usize) -> Practice {
        practice_with(lanes, PracticeRanking::BestLap, PracticeEnd::Open)
    }

    fn timed(lanes: usize, limit: u64) -> Practice {
        practice_with(
            lanes,
            PracticeRanking::BestLap,
            PracticeEnd::TimeLimit(ms(limit)),
        )
    }

    fn order(practice: &Practice) -> Vec<usize> {
        practice.standings().iter().map(|s| s.lane).collect()
    }

    #[test]
    fn without_wear_practice_changes_only_the_wrong_tires() {
        let rules = PracticeRules {
            driving_style: None,
            tires: Some(TireRules::without_wear(ms(5_000), ms(1_000))),
            rain: Some(RainRules {
                random: None,
                warning: ms(10_000),
                seed: 0,
            }),
            ranking: PracticeRanking::BestLap,
            end: PracticeEnd::Open,
            pause: CONTINUE,
            fuel: None,
        };
        let mut practice = Practice::start(track(1, FirstPass::CompletesLap), rules, START);
        practice.record(0, t(4_000));
        practice.advance(t(12_000));
        assert_eq!(practice.tires(0, t(12_000)).unwrap().changing, None);
        assert!(practice.race().tire_changes(0).is_empty());
        // Rain at 22 s, while the car still stands.
        practice.call_weather(true, t(12_000)).unwrap();
        practice.advance(t(23_000));
        assert_eq!(
            practice.tires(0, t(23_000)).unwrap().changing,
            Some(ms(1_000))
        );
        practice.leave(0, t(40_000));
        let changes = practice.race().tire_changes(0);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].at, t(27_000));
        assert_eq!(changes[0].tire_type, crate::TireType::Rain);
    }

    #[test]
    fn keeps_every_lap_time_of_a_lane() {
        let mut practice = open(2);
        practice.record(1, t(4_000));
        practice.record(1, t(7_500));
        assert_eq!(practice.laps(1), &[ms(4_000), ms(3_500)]);
        assert!(practice.laps(0).is_empty());
    }

    #[test]
    fn all_lanes_are_timed_at_the_same_time() {
        let mut practice = open(2);
        assert_eq!(practice.record(0, t(4_000)), RacePass::Lap(ms(4_000)));
        assert_eq!(practice.record(1, t(4_200)), RacePass::Lap(ms(4_200)));
        assert_eq!(practice.record(0, t(7_900)), RacePass::Lap(ms(3_900)));
        assert_eq!(practice.record(1, t(8_000)), RacePass::Lap(ms(3_800)));
    }

    #[test]
    fn first_pass_follows_the_grid_setting() {
        let rules = PracticeRules {
            driving_style: None,
            tires: None,
            rain: None,
            ranking: PracticeRanking::BestLap,
            end: PracticeEnd::Open,
            pause: CONTINUE,
            fuel: None,
        };
        let mut practice = Practice::start(track(1, FirstPass::StartsTiming), rules, START);
        assert_eq!(practice.record(0, t(30_000)), RacePass::Started);
        assert_eq!(practice.record(0, t(34_000)), RacePass::Lap(ms(4_000)));
    }

    #[test]
    fn passes_sooner_than_min_lap_are_rejected() {
        let mut practice = open(1);
        practice.record(0, t(4_000));
        assert_eq!(
            practice.record(0, t(4_003)),
            RacePass::Rejected(RaceRejection::Lane(Rejection::TooSoon))
        );
        assert_eq!(practice.standings()[0].laps, 1);
    }

    #[test]
    fn min_lap_is_taken_per_lane() {
        let mut track = track(2, FirstPass::CompletesLap);
        track.lanes[1].min_lap = ms(5_000);
        let rules = PracticeRules {
            driving_style: None,
            tires: None,
            rain: None,
            ranking: PracticeRanking::BestLap,
            end: PracticeEnd::Open,
            pause: CONTINUE,
            fuel: None,
        };
        let mut practice = Practice::start(track, rules, START);
        assert_eq!(practice.record(0, t(4_000)), RacePass::Lap(ms(4_000)));
        assert_eq!(
            practice.record(1, t(4_000)),
            RacePass::Rejected(RaceRejection::Lane(Rejection::TooSoon))
        );
    }

    #[test]
    fn unknown_lane_is_rejected() {
        let mut practice = open(2);
        assert_eq!(
            practice.record(2, t(4_000)),
            RacePass::Rejected(RaceRejection::UnknownLane)
        );
    }

    #[test]
    fn standings_show_laps_last_and_best_lap() {
        let mut practice = open(1);
        for at in [4_000, 7_800, 11_900] {
            practice.record(0, t(at));
        }
        assert_eq!(
            practice.standings(),
            [PracticeStanding {
                lane: 0,
                laps: 3,
                last_lap: Some(ms(4_100)),
                best_lap: Some(ms(3_800)),
                finished: false,
            }]
        );
    }

    #[test]
    fn ranking_by_best_lap_puts_the_fastest_first_and_lanes_without_a_lap_last() {
        let mut practice = open(4);
        practice.record(3, t(4_000));
        practice.record(1, t(4_500));
        practice.record(1, t(8_400)); // lane 1: best 3.9 s
        practice.record(3, t(8_100)); // lane 3: best 4.0 s, more laps does not matter
        practice.record(3, t(12_100));
        assert_eq!(order(&practice), [1, 3, 0, 2]);
    }

    #[test]
    fn ranking_by_best_lap_breaks_ties_by_who_set_the_time_first() {
        let mut practice = open(3);
        practice.record(2, t(4_000));
        practice.record(0, t(4_000));
        practice.record(1, t(4_100));
        practice.record(1, t(8_100)); // lane 1 sets 4.0 s later than the others
        assert_eq!(order(&practice), [0, 2, 1]);
    }

    #[test]
    fn ranking_by_best_lap_counts_when_the_best_lap_was_first_set() {
        let mut practice = open(2);
        practice.record(0, t(4_000));
        practice.record(1, t(4_100));
        practice.record(1, t(8_100)); // lane 1: 4.0 s at 8.1 s
        practice.record(0, t(8_000)); // lane 0: 4.0 s again, first set at 4 s
        assert_eq!(order(&practice), [0, 1]);
    }

    #[test]
    fn ranking_by_laps_works_like_a_race() {
        let mut practice = practice_with(3, PracticeRanking::Laps, PracticeEnd::Open);
        practice.record(2, t(3_000));
        practice.record(1, t(3_900));
        practice.record(1, t(7_000));
        practice.record(2, t(6_500));
        // Lanes 1 and 2 both have 2 laps; lane 2 got there first.
        assert_eq!(order(&practice), [2, 1, 0]);
    }

    #[test]
    fn without_laps_the_standings_follow_lane_order() {
        for ranking in [PracticeRanking::BestLap, PracticeRanking::Laps] {
            let practice = practice_with(3, ranking, PracticeEnd::Open);
            assert_eq!(order(&practice), [0, 1, 2], "{ranking:?}");
        }
    }

    #[test]
    fn open_practice_runs_until_race_control_ends_it() {
        let mut practice = open(1);
        for lap in 1..=200 {
            assert_eq!(practice.record(0, t(lap * 4_000)), RacePass::Lap(ms(4_000)));
        }
        assert_eq!(practice.state(), RaceState::Running);
        assert_eq!(practice.remaining(t(1_000_000)), None);
        assert_eq!(practice.end(t(900_000)), Ok(()));
        assert!(practice.is_over());
        assert_eq!(
            practice.record(0, t(904_000)),
            RacePass::Rejected(RaceRejection::Over)
        );
        assert_eq!(practice.standings()[0].laps, 200);
    }

    #[test]
    fn time_limit_laps_before_the_limit_count_as_usual() {
        let mut practice = timed(1, 60_000);
        assert_eq!(practice.record(0, t(59_999)), RacePass::Lap(ms(59_999)));
        assert!(!practice.is_over());
    }

    #[test]
    fn time_limit_the_lap_running_at_the_limit_is_driven_to_the_end() {
        let mut practice = timed(2, 60_000);
        practice.record(0, t(58_000));
        practice.record(1, t(59_000));
        assert_eq!(practice.record(0, t(61_500)), RacePass::Finished(ms(3_500)));
        assert!(!practice.is_over());
        assert_eq!(
            practice.record(0, t(65_000)),
            RacePass::Rejected(RaceRejection::AlreadyFinished)
        );
        assert_eq!(practice.record(1, t(62_000)), RacePass::Finished(ms(3_000)));
        assert!(practice.is_over());
        let result: Vec<_> = practice
            .standings()
            .iter()
            .map(|s| (s.lane, s.laps, s.best_lap, s.finished))
            .collect();
        assert_eq!(
            result,
            [(1, 2, Some(ms(3_000)), true), (0, 2, Some(ms(3_500)), true),]
        );
    }

    #[test]
    fn time_limit_a_pass_exactly_at_the_limit_finishes() {
        let mut practice = timed(1, 60_000);
        assert_eq!(
            practice.record(0, t(60_000)),
            RacePass::Finished(ms(60_000))
        );
        assert!(practice.is_over());
    }

    #[test]
    fn time_limit_lanes_nobody_drove_are_not_waited_for() {
        let mut practice = timed(3, 60_000);
        practice.record(1, t(30_000));
        assert_eq!(
            practice.record(1, t(61_000)),
            RacePass::Finished(ms(31_000))
        );
        assert!(practice.is_over());
        assert_eq!(
            practice.record(0, t(62_000)),
            RacePass::Rejected(RaceRejection::Over)
        );
    }

    #[test]
    fn time_limit_a_lane_that_started_timing_is_waited_for() {
        let rules = PracticeRules {
            driving_style: None,
            tires: None,
            rain: None,
            ranking: PracticeRanking::BestLap,
            end: PracticeEnd::TimeLimit(ms(60_000)),
            pause: CONTINUE,
            fuel: None,
        };
        let mut practice = Practice::start(track(2, FirstPass::StartsTiming), rules, START);
        practice.record(0, t(1_000));
        practice.record(1, t(1_500)); // only starts timing
        assert_eq!(
            practice.record(0, t(61_000)),
            RacePass::Finished(ms(60_000))
        );
        assert!(!practice.is_over());
        assert_eq!(
            practice.record(1, t(62_000)),
            RacePass::Finished(ms(60_500))
        );
        assert!(practice.is_over());
    }

    #[test]
    fn remaining_time_counts_down_to_the_limit() {
        let practice = timed(1, 60_000);
        assert_eq!(practice.remaining(t(15_000)), Some(ms(45_000)));
        assert_eq!(practice.remaining(t(75_000)), Some(Duration::ZERO));
        assert_eq!(practice.elapsed(t(15_000)), ms(15_000));
    }

    #[test]
    fn passes_during_a_pause_are_rejected() {
        let mut practice = open(1);
        assert_eq!(practice.pause(t(2_000)), Ok(()));
        assert_eq!(practice.state(), RaceState::Paused);
        assert_eq!(
            practice.record(0, t(4_000)),
            RacePass::Rejected(RaceRejection::Paused)
        );
        assert_eq!(practice.resume(t(10_000)), Ok(()));
        assert_eq!(practice.state(), RaceState::Running);
        // The running lap continued through the pause.
        assert_eq!(practice.record(0, t(12_000)), RacePass::Lap(ms(12_000)));
    }

    #[test]
    fn running_lap_can_restart_after_a_pause() {
        let rules = PracticeRules {
            driving_style: None,
            tires: None,
            rain: None,
            ranking: PracticeRanking::BestLap,
            end: PracticeEnd::Open,
            pause: PauseRules {
                running_lap: RunningLapOnPause::Restart,
                ..CONTINUE
            },
            fuel: None,
        };
        let mut practice = Practice::start(track(1, FirstPass::CompletesLap), rules, START);
        practice.record(0, t(4_000));
        practice.pause(t(5_000)).unwrap();
        practice.resume(t(20_000)).unwrap();
        assert_eq!(practice.record(0, t(20_500)), RacePass::Started);
        assert_eq!(practice.record(0, t(24_500)), RacePass::Lap(ms(4_000)));
    }

    #[test]
    fn practice_clock_can_stop_during_a_pause() {
        let rules = PracticeRules {
            driving_style: None,
            tires: None,
            rain: None,
            ranking: PracticeRanking::BestLap,
            end: PracticeEnd::TimeLimit(ms(60_000)),
            pause: PauseRules {
                race_clock: RaceClockOnPause::Stops,
                ..CONTINUE
            },
            fuel: None,
        };
        let mut practice = Practice::start(track(1, FirstPass::CompletesLap), rules, START);
        practice.pause(t(30_000)).unwrap();
        practice.resume(t(50_000)).unwrap();
        assert_eq!(practice.remaining(t(55_000)), Some(ms(25_000)));
        // 20 s of pause: the time is up at 80 s instead of 60 s.
        assert_eq!(practice.record(0, t(79_999)), RacePass::Lap(ms(79_999)));
        assert_eq!(practice.record(0, t(82_000)), RacePass::Finished(ms(2_001)));
    }

    #[test]
    fn race_control_commands_follow_the_state() {
        let mut practice = open(1);
        assert_eq!(practice.resume(t(1_000)), Err(ControlError::NotPaused));
        practice.pause(t(2_000)).unwrap();
        assert_eq!(practice.pause(t(3_000)), Err(ControlError::NotRunning));
        assert_eq!(practice.end(t(4_000)), Ok(()));
        assert_eq!(practice.state(), RaceState::Over);
        assert_eq!(practice.end(t(5_000)), Err(ControlError::Over));
        assert_eq!(practice.pause(t(5_000)), Err(ControlError::Over));
        assert_eq!(practice.resume(t(5_000)), Err(ControlError::Over));
        assert_eq!(practice.elapsed(t(9_000)), ms(4_000));
    }

    #[test]
    fn fuel_runs_out_lap_by_lap_and_is_refilled_at_a_stop() {
        let rules = PracticeRules {
            driving_style: None,
            tires: None,
            rain: None,
            ranking: PracticeRanking::BestLap,
            end: PracticeEnd::Open,
            pause: CONTINUE,
            fuel: Some(FuelRules {
                consumption_per_lap: 50.0,
                ..FuelRules::default()
            }),
        };
        let mut practice = Practice::start(track(1, FirstPass::CompletesLap), rules, START);
        let level = |p: &Practice, at| p.fuel(0, t(at)).map(|gauge| gauge.level);
        assert_eq!(level(&practice, 0), Some(100.0));
        for at in [4_000, 8_000] {
            assert_eq!(practice.record(0, t(at)), RacePass::Lap(ms(4_000)));
            practice.leave(0, t(at + 10));
        }
        assert_eq!(
            practice.record(0, t(12_000)),
            RacePass::Rejected(RaceRejection::EmptyTank)
        );
        assert_eq!(practice.standings()[0].laps, 2);
        // It stands on: 2 s of delay, then 2 s at 15 % a second.
        practice.leave(0, t(16_000));
        assert_eq!(level(&practice, 16_000), Some(30.0));
        assert!(matches!(practice.record(0, t(20_000)), RacePass::Lap(_)));
    }

    #[test]
    fn practice_without_fuel_rules_has_no_tanks() {
        assert_eq!(open(1).fuel(0, t(0)), None);
    }

    #[test]
    fn fuel_by_driving_style_follows_the_pace_as_in_a_race() {
        let rules = PracticeRules {
            driving_style: Some(DrivingStyle::default()),
            tires: None,
            rain: None,
            ranking: PracticeRanking::BestLap,
            end: PracticeEnd::Open,
            pause: CONTINUE,
            fuel: Some(FuelRules {
                consumption_per_lap: 10.0,
                ..FuelRules::default()
            }),
        };
        let mut practice = Practice::start(track(1, FirstPass::CompletesLap), rules, START);
        for at in [4_000, 8_000] {
            practice.record(0, t(at));
            practice.leave(0, t(at + 10));
        }
        assert_eq!(practice.fuel(0, t(8_000)).map(|g| g.level), Some(75.0));
    }
}
