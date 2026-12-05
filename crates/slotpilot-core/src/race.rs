//! A race over several lanes: lap or time races, finish rules and standings.

use std::cmp::Reverse;
use std::time::Duration;

use crate::lap::{FirstPass, LaneTimer, PassOutcome, Rejection};
use crate::time::Timestamp;

/// What ends a race.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceMode {
    /// The goal is to complete this many laps.
    Laps(usize),
    /// The goal is the first pass after this time has run out; the running
    /// lap is always driven to the end.
    Time(Duration),
}

/// When a driver's race is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishRule {
    /// Every driver finishes when they reach the goal themselves.
    EachDriver,
    /// The leader finishes on reaching the goal; from then on, every other
    /// driver finishes at their next pass.
    AfterLeader,
}

/// Per-lane settings, taken from the track profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaneSettings {
    /// Passes sooner than this after the last counted pass are ignored.
    pub min_lap: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceSettings {
    pub mode: RaceMode,
    pub finish_rule: FinishRule,
    pub first_pass: FirstPass,
    /// One entry per lane, in lane order.
    pub lanes: Vec<LaneSettings>,
}

/// What happened to a pass reported during a race.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RacePass {
    /// The first pass: timing starts, no lap is completed yet.
    Started,
    /// A lap was completed in the given time.
    Lap(Duration),
    /// The last lap was completed in the given time; this driver is finished.
    Finished(Duration),
    /// The pass was not counted.
    Rejected(RaceRejection),
}

/// Why a pass was not counted during a race.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceRejection {
    /// Rejected by the lane's timer.
    Lane(Rejection),
    /// The driver on this lane has already finished.
    AlreadyFinished,
    /// There is no such lane in this race.
    UnknownLane,
}

/// How far a driver is behind the leader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    /// Behind by this many laps.
    Laps(usize),
    /// On the same lap, this much later across the line.
    Time(Duration),
}

/// One row of the standings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// Lane index, counting from 0.
    pub lane: usize,
    pub laps: usize,
    pub last_lap: Option<Duration>,
    pub best_lap: Option<Duration>,
    pub finished: bool,
    /// `None` for the leader, and for everyone while no lap is completed.
    pub gap: Option<Gap>,
}

#[derive(Debug, Clone)]
struct Lane {
    timer: LaneTimer,
    finished: bool,
}

#[derive(Debug, Clone)]
pub struct Race {
    settings: RaceSettings,
    start: Timestamp,
    lanes: Vec<Lane>,
    /// When the first driver finished.
    first_finish: Option<Timestamp>,
}

impl Race {
    /// A race whose start signal was given at `start` (controller time).
    pub fn start(settings: RaceSettings, start: Timestamp) -> Self {
        let lanes = settings
            .lanes
            .iter()
            .map(|lane| Lane {
                timer: LaneTimer::started_at(lane.min_lap, start, settings.first_pass),
                finished: false,
            })
            .collect();
        Self {
            settings,
            start,
            lanes,
            first_finish: None,
        }
    }

    /// Records a pass at start/finish on `lane` (counting from 0).
    pub fn record(&mut self, lane: usize, at: Timestamp) -> RacePass {
        let Some(state) = self.lanes.get_mut(lane) else {
            return RacePass::Rejected(RaceRejection::UnknownLane);
        };
        if state.finished {
            return RacePass::Rejected(RaceRejection::AlreadyFinished);
        }
        let lap = match state.timer.record(at) {
            PassOutcome::Started => return RacePass::Started,
            PassOutcome::Rejected(why) => return RacePass::Rejected(RaceRejection::Lane(why)),
            PassOutcome::Lap(lap) => lap,
        };
        if !self.finishes(lane, at) {
            return RacePass::Lap(lap);
        }
        self.lanes[lane].finished = true;
        self.first_finish.get_or_insert(at);
        RacePass::Finished(lap)
    }

    /// Whether the lap `lane` just completed at `at` ends its race.
    fn finishes(&self, lane: usize, at: Timestamp) -> bool {
        match self.settings.finish_rule {
            FinishRule::EachDriver => self.reached_goal(lane, at),
            FinishRule::AfterLeader => {
                self.first_finish.is_some()
                    || (self.reached_goal(lane, at) && self.leader() == Some(lane))
            }
        }
    }

    fn reached_goal(&self, lane: usize, at: Timestamp) -> bool {
        match self.settings.mode {
            RaceMode::Laps(laps) => self.lanes[lane].timer.lap_count() >= laps,
            RaceMode::Time(duration) => at >= self.start + duration,
        }
    }

    fn leader(&self) -> Option<usize> {
        self.ranking().first().copied()
    }

    /// Lane indices, leader first: most laps, then who completed that many
    /// laps first, then lane order.
    fn ranking(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.lanes.len()).collect();
        order.sort_by_key(|&lane| {
            let timer = &self.lanes[lane].timer;
            let laps = timer.lap_count();
            (Reverse(laps), timer.lap_completed_at(laps), lane)
        });
        order
    }

    /// Current standings, leader first.
    pub fn standings(&self) -> Vec<Standing> {
        let ranking = self.ranking();
        let Some(&leader) = ranking.first() else {
            return Vec::new();
        };
        let leader = &self.lanes[leader].timer;
        ranking
            .iter()
            .enumerate()
            .map(|(position, &lane)| {
                let state = &self.lanes[lane];
                let timer = &state.timer;
                let laps = timer.lap_count();
                let gap = if position == 0 || leader.lap_count() == 0 {
                    None
                } else if laps < leader.lap_count() {
                    Some(Gap::Laps(leader.lap_count() - laps))
                } else {
                    timer
                        .lap_completed_at(laps)
                        .zip(leader.lap_completed_at(laps))
                        .and_then(|(own, leaders)| own.since(leaders))
                        .map(Gap::Time)
                };
                Standing {
                    lane,
                    laps,
                    last_lap: timer.last_lap(),
                    best_lap: timer.best_lap(),
                    finished: state.finished,
                    gap,
                }
            })
            .collect()
    }

    /// Whether every driver has finished.
    pub fn is_over(&self) -> bool {
        self.lanes.iter().all(|lane| lane.finished)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN_LAP: Duration = Duration::from_millis(1_500);
    const START: Timestamp = Timestamp::from_millis(10_000);

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    /// `millis` after the start signal.
    fn t(millis: u64) -> Timestamp {
        START + ms(millis)
    }

    fn race(lanes: usize, mode: RaceMode, finish_rule: FinishRule) -> Race {
        let settings = RaceSettings {
            mode,
            finish_rule,
            first_pass: FirstPass::CompletesLap,
            lanes: vec![LaneSettings { min_lap: MIN_LAP }; lanes],
        };
        Race::start(settings, START)
    }

    #[test]
    fn passes_count_as_laps_per_lane() {
        let mut race = race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(race.record(0, t(4_000)), RacePass::Lap(ms(4_000)));
        assert_eq!(race.record(1, t(4_500)), RacePass::Lap(ms(4_500)));
        assert_eq!(race.record(0, t(8_100)), RacePass::Lap(ms(4_100)));
        let laps: Vec<_> = race.standings().iter().map(|s| (s.lane, s.laps)).collect();
        assert_eq!(laps, [(0, 2), (1, 1)]);
    }

    #[test]
    fn first_pass_follows_the_grid_setting() {
        let mut settings = race(1, RaceMode::Laps(10), FinishRule::EachDriver).settings;
        settings.first_pass = FirstPass::StartsTiming;
        let mut race = Race::start(settings, START);
        assert_eq!(race.record(0, t(300)), RacePass::Started);
        assert_eq!(race.record(0, t(4_300)), RacePass::Lap(ms(4_000)));
    }

    #[test]
    fn lane_rejections_are_passed_on() {
        let mut race = race(1, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(
            race.record(0, t(200)),
            RacePass::Rejected(RaceRejection::Lane(Rejection::TooSoon))
        );
    }

    #[test]
    fn unknown_lane_is_rejected() {
        let mut race = race(2, RaceMode::Laps(10), FinishRule::EachDriver);
        assert_eq!(
            race.record(2, t(4_000)),
            RacePass::Rejected(RaceRejection::UnknownLane)
        );
    }

    #[test]
    fn lap_race_each_driver_finishes_after_all_laps() {
        let mut race = race(2, RaceMode::Laps(2), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(1, t(5_000));
        assert_eq!(race.record(0, t(8_000)), RacePass::Finished(ms(4_000)));
        assert!(!race.is_over());
        // Lane 1 still has to complete its second lap.
        assert_eq!(race.record(1, t(10_000)), RacePass::Finished(ms(5_000)));
        assert!(race.is_over());
    }

    #[test]
    fn passes_after_finishing_are_rejected() {
        let mut race = race(2, RaceMode::Laps(1), FinishRule::EachDriver);
        race.record(0, t(4_000));
        assert_eq!(
            race.record(0, t(8_000)),
            RacePass::Rejected(RaceRejection::AlreadyFinished)
        );
        assert_eq!(race.standings()[0].laps, 1);
    }

    #[test]
    fn lap_race_after_leader_others_finish_at_their_next_pass() {
        let mut race = race(2, RaceMode::Laps(2), FinishRule::AfterLeader);
        race.record(0, t(4_000));
        assert_eq!(race.record(0, t(8_000)), RacePass::Finished(ms(4_000)));
        // Lane 1 has not completed a lap yet; its first pass ends its race.
        assert_eq!(race.record(1, t(9_000)), RacePass::Finished(ms(9_000)));
        assert!(race.is_over());
        let laps: Vec<_> = race.standings().iter().map(|s| (s.lane, s.laps)).collect();
        assert_eq!(laps, [(0, 2), (1, 1)]);
    }

    #[test]
    fn time_race_laps_before_the_time_is_up_do_not_finish() {
        let mut race = race(1, RaceMode::Time(ms(60_000)), FinishRule::EachDriver);
        assert_eq!(race.record(0, t(59_999)), RacePass::Lap(ms(59_999)));
    }

    #[test]
    fn time_race_each_driver_finishes_at_first_pass_after_the_time() {
        let mut race = race(2, RaceMode::Time(ms(60_000)), FinishRule::EachDriver);
        race.record(0, t(30_000));
        race.record(1, t(31_000));
        assert_eq!(race.record(1, t(60_500)), RacePass::Finished(ms(29_500)));
        assert!(!race.is_over());
        assert_eq!(race.record(0, t(61_000)), RacePass::Finished(ms(31_000)));
        assert!(race.is_over());
    }

    #[test]
    fn time_race_pass_exactly_when_time_is_up_finishes() {
        let mut race = race(1, RaceMode::Time(ms(60_000)), FinishRule::EachDriver);
        assert_eq!(race.record(0, t(60_000)), RacePass::Finished(ms(60_000)));
    }

    #[test]
    fn time_race_after_leader_others_keep_going_until_the_leader_finishes() {
        let mut race = race(2, RaceMode::Time(ms(60_000)), FinishRule::AfterLeader);
        race.record(0, t(20_000));
        race.record(0, t(40_000)); // lane 0 leads with 2 laps
        race.record(1, t(25_000));
        // Time is up, but lane 1 is not the leader: it keeps going.
        assert_eq!(race.record(1, t(60_500)), RacePass::Lap(ms(35_500)));
        assert_eq!(race.record(0, t(61_000)), RacePass::Finished(ms(21_000)));
        assert!(!race.is_over());
        assert_eq!(race.record(1, t(64_000)), RacePass::Finished(ms(3_500)));
        assert!(race.is_over());
    }

    #[test]
    fn standings_rank_by_laps_then_by_who_got_there_first() {
        let mut race = race(3, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(2, t(3_900));
        race.record(1, t(4_000));
        race.record(0, t(4_100));
        race.record(1, t(8_000));
        let order: Vec<_> = race.standings().iter().map(|s| s.lane).collect();
        assert_eq!(order, [1, 2, 0]);
    }

    #[test]
    fn race_without_lanes_has_empty_standings() {
        let race = race(0, RaceMode::Laps(10), FinishRule::EachDriver);
        assert!(race.standings().is_empty());
    }

    #[test]
    fn standings_without_laps_follow_lane_order() {
        let race = race(3, RaceMode::Laps(10), FinishRule::EachDriver);
        let order: Vec<_> = race.standings().iter().map(|s| s.lane).collect();
        assert_eq!(order, [0, 1, 2]);
        assert!(race.standings().iter().all(|s| s.gap.is_none()));
    }

    #[test]
    fn standings_show_gaps_to_the_leader() {
        let mut race = race(3, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(1, t(4_250));
        race.record(0, t(8_000));
        race.record(1, t(8_600));
        race.record(0, t(12_000));
        let gaps: Vec<_> = race.standings().iter().map(|s| (s.lane, s.gap)).collect();
        assert_eq!(
            gaps,
            [(0, None), (1, Some(Gap::Laps(1))), (2, Some(Gap::Laps(3))),]
        );
        race.record(1, t(12_700));
        // Same lap count: the gap is the time between crossing the line.
        assert_eq!(race.standings()[1].gap, Some(Gap::Time(ms(700))));
    }

    #[test]
    fn standings_show_last_and_best_lap() {
        let mut race = race(1, RaceMode::Laps(10), FinishRule::EachDriver);
        race.record(0, t(4_000));
        race.record(0, t(7_800));
        race.record(0, t(11_900));
        let s = &race.standings()[0];
        assert_eq!(s.last_lap, Some(ms(4_100)));
        assert_eq!(s.best_lap, Some(ms(3_800)));
        assert!(!s.finished);
    }
}
