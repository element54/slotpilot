//! Practice: free driving on all lanes at once, with lap times per lane.
//!
//! Drivers may take turns on the lanes as they like
//! ([`Practice::take_over`]): what one of them drives on a lane, from when
//! they have it until they leave it, is a *stint*. Each lane begins with a
//! stint of its own, numbered as the lane; every change adds one. A driver
//! is known by the number of their first stint, and stands with the laps of
//! all of theirs.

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

/// One row of the practice standings: a driver on a lane, or one who drove
/// before, with the laps of all their stints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PracticeStanding {
    /// The lane they have, counting from 0; that of their last stint for
    /// somebody without one.
    pub lane: usize,
    /// The driver, as the number of their first stint.
    pub driver: usize,
    /// They have the lane now.
    pub on_lane: bool,
    pub laps: usize,
    pub last_lap: Option<Duration>,
    pub best_lap: Option<Duration>,
    /// The stint of the best lap.
    pub best_stint: Option<usize>,
    /// They completed their last lap after the time limit.
    pub finished: bool,
}

/// What practice keeps per stint on top of its timer.
#[derive(Debug, Clone, Copy)]
struct StintLog {
    /// The track lane.
    lane: usize,
    /// The number of the driver's first stint.
    driver: usize,
    /// Somebody else has the lane now.
    ended: bool,
    /// There was a counted pass.
    driven: bool,
    /// The best lap so far and when it was first set.
    best: Option<(Duration, Timestamp)>,
}

impl StintLog {
    fn new(lane: usize, driver: usize) -> Self {
        Self {
            lane,
            driver,
            ended: false,
            driven: false,
            best: None,
        }
    }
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
/// nobody drove are not waited for, nor is a driver whose lane another has
/// taken over: if all who drove made way, the practice is over as its time
/// is up ([`Practice::advance`]). Race control can end it at any time.
#[derive(Debug, Clone)]
pub struct Practice {
    ranking: PracticeRanking,
    limit: Option<Duration>,
    /// Does the timing, pausing and time keeping, as a time race without a
    /// goal when the practice is open-ended. Its lanes are the stints.
    race: Race,
    stints: Vec<StintLog>,
    /// The stint under way on each track lane.
    on: Vec<usize>,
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
        let lanes = track.lanes.len();
        Self {
            ranking: rules.ranking,
            limit,
            race: Race::start(track, race_rules, start),
            stints: (0..lanes).map(|lane| StintLog::new(lane, lane)).collect(),
            on: (0..lanes).collect(),
        }
    }

    /// Somebody else takes over `lane` at `at`: the driver of the stint
    /// `driver`, who comes back, or somebody new (`None`; also nobody, who
    /// then has the lane). The lap under way counts for nobody; the new
    /// stint starts with a full tank and new tires for the weather, and its
    /// first pass starts its first lap. A stint of the driver on another
    /// lane goes on until that lane is taken over too. Returns the number
    /// of the stint; `None` once the practice is over or its time is up, on
    /// an unknown lane and for an unknown stint.
    pub fn take_over(
        &mut self,
        lane: usize,
        driver: Option<usize>,
        at: Timestamp,
    ) -> Option<usize> {
        let before = *self.on.get(lane)?;
        let driver = match driver {
            Some(stint) => Some(self.stints.get(stint)?.driver),
            None => None,
        };
        if self.closed_to_changes(at) {
            return None;
        }
        self.stints[before].ended = true;
        let stint = self.race.hand_over(before, at);
        self.stints
            .push(StintLog::new(lane, driver.unwrap_or(stint)));
        self.on[lane] = stint;
        Some(stint)
    }

    /// Whether nobody may take over a lane at `now`: the practice is over,
    /// or its time is up and everyone only drives their last lap.
    pub fn closed_to_changes(&self, now: Timestamp) -> bool {
        self.is_over() || self.remaining(now) == Some(Duration::ZERO)
    }

    /// The stint under way on `lane`, or the last one there.
    pub fn stint_on(&self, lane: usize) -> Option<usize> {
        self.on.get(lane).copied()
    }

    /// Whether somebody has taken over the lane of `stint` since.
    pub(crate) fn has_ended(&self, stint: usize) -> bool {
        self.stints.get(stint).is_some_and(|stint| stint.ended)
    }

    /// The track lane of `stint`.
    pub fn lane_of(&self, stint: usize) -> Option<usize> {
        self.stints.get(stint).map(|stint| stint.lane)
    }

    /// The driver of `stint`, as the number of their first.
    pub fn driver_of(&self, stint: usize) -> Option<usize> {
        self.stints.get(stint).map(|stint| stint.driver)
    }

    /// The stints of the driver whose first is `driver`, in order.
    pub fn stints_of(&self, driver: usize) -> Vec<usize> {
        (0..self.stints.len())
            .filter(|&stint| self.stints[stint].driver == driver)
            .collect()
    }

    /// Whether anybody took over a lane.
    pub fn changed(&self) -> bool {
        self.stints.len() > self.on.len()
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
        self.end_without_drivers(at);
        let stint = self.race_lane(lane);
        let pass = self.race.record(stint, at);
        let log = match pass {
            RacePass::Rejected(_) => return pass,
            _ => &mut self.stints[stint],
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
        self.race.leave(self.race_lane(lane), at);
    }

    /// The car on `lane` reached its refuel point apart from start/finish
    /// at `at`.
    pub fn enter_refuel_point(&mut self, lane: usize, at: Timestamp) {
        self.race.enter_refuel_point(self.race_lane(lane), at);
    }

    /// The car on `lane` left its refuel point apart from start/finish at
    /// `at`.
    pub fn leave_refuel_point(&mut self, lane: usize, at: Timestamp) {
        self.race.leave_refuel_point(self.race_lane(lane), at);
    }

    /// What the tank of `lane` shows at `now`; `None` without fuel.
    pub fn fuel(&self, lane: usize, now: Timestamp) -> Option<FuelGauge> {
        self.race.fuel(self.race_lane(lane), now)
    }

    /// What the tires of `lane` show at `now`; `None` without tire wear.
    pub fn tires(&self, lane: usize, now: Timestamp) -> Option<TireGauge> {
        self.race.tires(self.race_lane(lane), now)
    }

    /// Works out the weather and tire changes up to `now`, see
    /// [`Race::advance`], and ends the practice when its time ran out by
    /// then and nobody who drove has a lane any more.
    pub fn advance(&mut self, now: Timestamp) {
        self.end_without_drivers(now);
        self.race.advance(now);
    }

    /// When the time ran out, if it did by `now` with nobody left to drive
    /// their last lap: everyone who drove made way for others, who have not
    /// passed yet.
    pub fn over_without_drivers(&self, now: Timestamp) -> Option<Timestamp> {
        let past = self.elapsed(now).checked_sub(self.limit?)?;
        let drove = self.stints.iter().any(|stint| stint.driven);
        if self.is_over() || !self.changed() || !drove || !self.all_done() {
            return None;
        }
        Some(Timestamp::from_duration(
            now.since_origin().saturating_sub(past),
        ))
    }

    fn end_without_drivers(&mut self, now: Timestamp) {
        if let Some(up) = self.over_without_drivers(now) {
            // Cannot fail: the practice is not over yet.
            let _ = self.race.end(up);
        }
    }

    /// Race control calls rain or dry weather, see [`Race::call_weather`].
    pub fn call_weather(&mut self, rain: bool, at: Timestamp) -> Result<(), ControlError> {
        self.race.call_weather(rain, at)
    }

    /// The race that times the practice, e.g. for its weather and tire
    /// changes. Its lanes are the stints.
    pub fn race(&self) -> &Race {
        &self.race
    }

    /// When `lane` completed its last lap after the time limit; `None`
    /// while it still drives.
    pub fn finished_at(&self, lane: usize) -> Option<Timestamp> {
        self.race.finished_at(self.race_lane(lane))
    }

    /// The lane of the race that a pass on track lane `lane` is for: the
    /// stint under way; an unknown one for an unknown lane.
    fn race_lane(&self, lane: usize) -> usize {
        self.stint_on(lane).unwrap_or(usize::MAX)
    }

    /// Whether every lane that has driven has finished.
    fn all_done(&self) -> bool {
        self.stints
            .iter()
            .enumerate()
            .all(|(stint, log)| log.ended || !log.driven || self.race.finished_at(stint).is_some())
    }

    /// The times of the laps completed in the stint under way on `lane`, in
    /// order.
    pub fn laps(&self, lane: usize) -> Vec<Duration> {
        self.race.laps(self.race_lane(lane))
    }

    /// Current standings of those who have a lane, one row for each lane,
    /// ordered by the ranking of the rules. Lane order breaks the remaining
    /// ties.
    pub fn standings(&self) -> Vec<PracticeStanding> {
        let mut standings = self.everyone();
        standings.retain(|standing| standing.on_lane);
        standings
    }

    /// [`Self::standings`] with those who drove before and have no lane
    /// now.
    pub fn everyone(&self) -> Vec<PracticeStanding> {
        let mut rows: Vec<_> = (0..self.stints.len())
            .filter(|&stint| self.stints[stint].driver == stint)
            .map(|driver| self.standing_of(driver))
            .collect();
        match self.ranking {
            PracticeRanking::BestLap => {
                rows.sort_by_key(|(s, best, _)| (best.is_none(), *best, s.lane, s.driver));
            }
            PracticeRanking::Laps => rows.sort_by_key(|(s, _, crossed)| {
                let laps = std::cmp::Reverse(s.laps);
                (laps, crossed.is_none(), *crossed, s.lane, s.driver)
            }),
        }
        rows.into_iter().map(|(standing, ..)| standing).collect()
    }

    /// Where `driver` stands, with their best lap and when they set it, and
    /// when they completed their last.
    fn standing_of(
        &self,
        driver: usize,
    ) -> (
        PracticeStanding,
        Option<(Duration, Timestamp)>,
        Option<Timestamp>,
    ) {
        let stints = self.stints_of(driver);
        let now = stints.iter().copied().find(|&s| !self.stints[s].ended);
        let best = stints
            .iter()
            .filter_map(|&stint| Some((self.stints[stint].best?, stint)))
            .min();
        let drove = |stint: &&usize| !self.race.laps(**stint).is_empty();
        let last = stints.iter().rfind(drove).copied();
        let lane = now.or(stints.last().copied()).unwrap_or(driver);
        let standing = PracticeStanding {
            lane: self.stints[lane].lane,
            driver,
            on_lane: now.is_some(),
            laps: stints
                .iter()
                .map(|&stint| self.race.laps(stint).len())
                .sum(),
            last_lap: last.and_then(|stint| self.race.laps(stint).last().copied()),
            best_lap: best.map(|((lap, _), _)| lap),
            best_stint: best.map(|(_, stint)| stint),
            finished: now.is_some_and(|stint| self.race.finished_at(stint).is_some()),
        };
        let crossed = last.and_then(|stint| self.race.crossed(stint));
        (standing, best.map(|(best, _)| best), crossed)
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
                grid: None,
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
                driver: 0,
                on_lane: true,
                best_stint: Some(0),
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

    /// Everyone as (lane, driver, on a lane, laps, best lap in ms).
    fn everyone(practice: &Practice) -> Vec<(usize, usize, bool, usize, Option<u128>)> {
        let row = |s: PracticeStanding| {
            let best = s.best_lap.map(|lap| lap.as_millis());
            (s.lane, s.driver, s.on_lane, s.laps, best)
        };
        practice.everyone().into_iter().map(row).collect()
    }

    #[test]
    fn a_driver_who_takes_over_a_lane_begins_with_their_first_pass() {
        let mut practice = open(1);
        practice.record(0, t(5_000));
        // Within the second lap, which is nobody's.
        assert_eq!(practice.take_over(0, None, t(7_000)), Some(1));
        assert_eq!(practice.laps(0), []);
        assert_eq!(practice.record(0, t(9_000)), RacePass::Started);
        assert_eq!(practice.record(0, t(13_000)), RacePass::Lap(ms(4_000)));
        assert_eq!(practice.laps(0), [ms(4_000)]);
        assert_eq!(practice.race().laps(0), [ms(5_000)]);
        assert_eq!(
            everyone(&practice),
            [(0, 1, true, 1, Some(4_000)), (0, 0, false, 1, Some(5_000))]
        );
        assert_eq!(practice.standings().len(), 1, "one row for each lane");
        assert!(practice.changed());
    }

    #[test]
    fn a_pass_from_before_the_change_does_not_start_a_lap() {
        let mut practice = open(1);
        practice.take_over(0, None, t(7_000));
        assert_eq!(
            practice.record(0, t(6_990)),
            RacePass::Rejected(RaceRejection::Lane(Rejection::OutOfOrder))
        );
    }

    #[test]
    fn a_driver_who_comes_back_goes_on_with_their_laps_also_on_another_lane() {
        let mut practice = open(2);
        practice.record(0, t(5_000));
        practice.record(1, t(6_000));
        practice.take_over(0, None, t(7_000)); // Stint 2.
        practice.record(0, t(8_000));
        practice.record(0, t(12_500));
        // Driver 0 relieves driver 1.
        assert_eq!(practice.take_over(1, Some(0), t(13_000)), Some(3));
        practice.record(1, t(14_000));
        practice.record(1, t(18_000));
        practice.record(1, t(22_700));
        assert_eq!(
            everyone(&practice),
            [
                (1, 0, true, 3, Some(4_000)),
                (0, 2, true, 1, Some(4_500)),
                (1, 1, false, 1, Some(6_000)),
            ]
        );
        let first = &practice.everyone()[0];
        assert_eq!(first.best_stint, Some(3));
        assert_eq!(first.last_lap, Some(ms(4_700)));
        assert_eq!(practice.stints_of(0), [0, 3]);
        assert_eq!(practice.lane_of(3), Some(1));
        // Whoever comes back is known by any of their stints.
        assert_eq!(practice.take_over(0, Some(3), t(23_000)), Some(4));
        assert_eq!(practice.stints_of(0), [0, 3, 4]);
    }

    #[test]
    fn two_drivers_swap_their_lanes() {
        let mut practice = open(2);
        practice.record(0, t(5_000));
        practice.record(1, t(4_000));
        practice.take_over(0, Some(1), t(6_000));
        practice.take_over(1, Some(0), t(6_000));
        assert_eq!(
            everyone(&practice),
            [(0, 1, true, 1, Some(4_000)), (1, 0, true, 1, Some(5_000))]
        );
    }

    #[test]
    fn of_two_with_as_many_laps_whoever_had_them_first_leads() {
        let mut practice = practice_with(1, PracticeRanking::Laps, PracticeEnd::Open);
        practice.record(0, t(5_000));
        practice.take_over(0, None, t(6_000));
        practice.record(0, t(7_000));
        practice.record(0, t(9_000));
        let drivers = |practice: &Practice| -> Vec<usize> {
            practice.everyone().iter().map(|s| s.driver).collect()
        };
        assert_eq!(drivers(&practice), [0, 1]);
        practice.record(0, t(11_000));
        assert_eq!(drivers(&practice), [1, 0]);
    }

    #[test]
    fn a_lane_can_be_taken_over_in_a_pause() {
        let mut practice = open(1);
        practice.pause(t(5_000)).unwrap();
        assert_eq!(practice.take_over(0, None, t(6_000)), Some(1));
        assert_eq!(practice.state(), RaceState::Paused);
        practice.resume(t(8_000)).unwrap();
        assert_eq!(practice.record(0, t(9_000)), RacePass::Started);
        assert_eq!(practice.record(0, t(12_000)), RacePass::Lap(ms(3_000)));
    }

    #[test]
    fn nobody_takes_over_a_lane_once_the_time_is_up_or_practice_over() {
        let mut practice = timed(2, 10_000);
        practice.record(0, t(5_000));
        assert_eq!(practice.take_over(2, None, t(6_000)), None, "no such lane");
        assert_eq!(practice.take_over(0, Some(9), t(6_000)), None);
        assert_eq!(practice.take_over(0, None, t(10_000)), None);
        practice.end(t(11_000)).unwrap();
        assert_eq!(practice.take_over(0, None, t(12_000)), None);
        assert!(!practice.changed());
    }

    #[test]
    fn a_driver_relieved_is_not_waited_for_at_the_end() {
        let mut practice = timed(2, 10_000);
        practice.record(0, t(5_000));
        practice.record(1, t(5_000));
        // Nobody drives on lane 1 from here on.
        practice.take_over(1, None, t(6_000));
        practice.record(0, t(11_000));
        assert!(practice.is_over());
        assert!(!practice.everyone()[1].finished);
    }

    #[test]
    fn once_all_who_drove_made_way_the_practice_ends_with_its_time() {
        let mut practice = timed(2, 10_000);
        practice.record(0, t(5_000));
        practice.take_over(0, None, t(6_000));
        practice.advance(t(9_999));
        assert!(!practice.is_over());
        assert_eq!(practice.over_without_drivers(t(9_999)), None);
        assert_eq!(practice.over_without_drivers(t(10_080)), Some(t(10_000)));
        practice.advance(t(10_080));
        assert!(practice.is_over());
        assert_eq!(practice.elapsed(t(12_000)), ms(10_000));
        // Noticed only by a pass, it ends just so.
        let mut practice = timed(2, 10_000);
        practice.record(0, t(5_000));
        practice.take_over(0, None, t(6_000));
        let late = practice.record(0, t(10_050));
        assert_eq!(late, RacePass::Rejected(RaceRejection::Over));
        // Whoever began a lap still finishes it.
        let mut practice = timed(2, 10_000);
        practice.record(0, t(5_000));
        practice.take_over(0, None, t(6_000));
        practice.record(0, t(7_000));
        practice.advance(t(11_000));
        assert!(!practice.is_over());
        practice.record(0, t(12_000));
        assert!(practice.is_over());
    }

    #[test]
    fn whoever_takes_over_starts_with_a_full_tank_and_new_tires() {
        let rules = PracticeRules {
            tires: Some(TireRules::without_wear(ms(5_000), ms(1_000))),
            rain: Some(RainRules {
                random: None,
                grid: None,
                warning: ms(0),
                seed: 0,
            }),
            fuel: Some(FuelRules {
                consumption_per_lap: 10.0,
                ..FuelRules::default()
            }),
            driving_style: None,
            ranking: PracticeRanking::BestLap,
            end: PracticeEnd::Open,
            pause: CONTINUE,
        };
        let mut practice = Practice::start(track(1, FirstPass::CompletesLap), rules, START);
        practice.record(0, t(5_000));
        practice.leave(0, t(5_100));
        practice.record(0, t(10_000));
        practice.leave(0, t(10_100));
        assert!(practice.fuel(0, t(10_100)).unwrap().level < 90.0);
        practice.call_weather(true, t(11_000)).unwrap();
        practice.take_over(0, None, t(12_000));
        assert_eq!(practice.fuel(0, t(12_000)).unwrap().level, 100.0);
        let tires = practice.tires(0, t(12_000)).unwrap();
        assert_eq!(tires.tire_type, crate::tires::TireType::Rain);
        assert_eq!(practice.race().tire_changes(1), [], "no stop of theirs");
        // Dry again, they are the wrong ones, as anybody's.
        practice.call_weather(false, t(13_000)).unwrap();
        practice.record(0, t(14_000));
        practice.advance(t(20_000));
        let tires = practice.tires(0, t(20_000)).unwrap();
        assert_eq!(tires.tire_type, crate::tires::TireType::Slick);
    }
}
