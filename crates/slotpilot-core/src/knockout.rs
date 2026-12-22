//! Knock-out races: at the end of each section the last driver is out,
//! until one is left.
//!
//! The logic lives in [`Race`](crate::race::Race); this module holds what
//! describes it.

use std::time::Duration;

use crate::time::Timestamp;

/// How long each section of a knock-out race lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnockoutInterval {
    /// A section ends when the leader (of those still in) has completed
    /// another this many laps.
    Laps(usize),
    /// A section ends after this much racing time. Pauses never count,
    /// whatever the race clock does during them.
    Time(Duration),
}

/// The rules of a knock-out race, from the race profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnockoutRules {
    pub every: KnockoutInterval,
    /// With sections by laps: the driver in danger is warned when the
    /// leader has this many laps of the section left; 0 for no warning.
    pub warn_laps: usize,
    /// With sections by time: the driver in danger is warned this long
    /// before the section ends; zero for no warning.
    pub warn_time: Duration,
}

impl KnockoutRules {
    /// The default warnings: one lap, or 30 seconds, before the end of a
    /// section.
    pub const WARN_LAPS: usize = 1;
    pub const WARN_TIME: Duration = Duration::from_secs(30);

    /// Rules knocking out every `every`, with the default warnings.
    pub fn new(every: KnockoutInterval) -> Self {
        Self {
            every,
            warn_laps: Self::WARN_LAPS,
            warn_time: Self::WARN_TIME,
        }
    }
}

/// A driver knocked out of a race.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Knockout {
    pub lane: usize,
    /// When (controller time) and on which race clock.
    pub at: Timestamp,
    pub clock: Duration,
    /// The laps the driver had then, without those taken off.
    pub laps: usize,
    /// Which section ended, counting from 1.
    pub section: usize,
}

/// What happened in the knock-outs of a race, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnockoutEvent {
    /// The section `section` ends soon; `lane` was last then.
    Warning {
        lane: usize,
        at: Timestamp,
        section: usize,
    },
    /// A driver was knocked out.
    Out(Knockout),
}

impl KnockoutEvent {
    pub fn at(&self) -> Timestamp {
        match *self {
            KnockoutEvent::Warning { at, .. } => at,
            KnockoutEvent::Out(knockout) => knockout.at,
        }
    }

    pub fn lane(&self) -> usize {
        match *self {
            KnockoutEvent::Warning { lane, .. } => lane,
            KnockoutEvent::Out(knockout) => knockout.lane,
        }
    }
}

/// How far the next knock-out is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnockoutDue {
    /// The leader still has to complete this many laps.
    Laps(usize),
    /// In this much racing time.
    Time(Duration),
}

/// Where a knock-out race stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnockoutState {
    /// The section under way, counting from 1.
    pub section: usize,
    /// How far its end is.
    pub due: KnockoutDue,
    /// The drivers still in.
    pub remaining: usize,
    /// The driver last right now, once the section's warning came; the
    /// mark moves as the order changes.
    pub danger: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::correction::Correction;
    use crate::lap::FirstPass;
    use crate::penalty::Penalty;
    use crate::race::{
        FinishRule, LaneSettings, PauseRules, Race, RaceClockOnPause, RaceMode, RacePass,
        RaceRejection, RaceRules, RaceState, RunningLapOnPause, TrackSettings,
    };

    const MIN_LAP: Duration = Duration::from_millis(1_500);
    const START: Timestamp = Timestamp::from_millis(10_000);

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn t(millis: u64) -> Timestamp {
        START + ms(millis)
    }

    fn rules(every: KnockoutInterval, race_clock: RaceClockOnPause) -> RaceRules {
        RaceRules {
            mode: RaceMode::Laps(3),
            finish_rule: FinishRule::EachDriver,
            time_end: Default::default(),
            pause: PauseRules {
                running_lap: RunningLapOnPause::Continue,
                race_clock,
            },
            fuel: None,
            tires: None,
            rain: None,
            driving_style: None,
            stop_and_go: Default::default(),
            ranking: Default::default(),
            knockout: Some(KnockoutRules::new(every)),
        }
    }

    fn race(lanes: usize, every: KnockoutInterval) -> Race {
        let track = TrackSettings {
            first_pass: FirstPass::CompletesLap,
            lanes: vec![LaneSettings::new(MIN_LAP); lanes],
        };
        Race::start(track, rules(every, RaceClockOnPause::Runs), START)
    }

    fn order(race: &Race) -> Vec<usize> {
        race.standings().iter().map(|s| s.lane).collect()
    }

    fn outs(race: &Race) -> Vec<(usize, usize, usize)> {
        race.knockouts()
            .iter()
            .map(|k| (k.lane, k.laps, k.section))
            .collect()
    }

    #[test]
    fn the_last_is_out_when_the_leader_ends_a_section() {
        let mut race = race(3, KnockoutInterval::Laps(3));
        race.record(0, t(3_000));
        race.record(1, t(3_100));
        race.record(2, t(3_200));
        race.record(1, t(6_000));
        // Lane 2 crosses after lane 0 on the same lap: it is out.
        assert_eq!(race.record(0, t(6_100)), RacePass::Lap(ms(3_100)));
        assert!(race.knockouts().is_empty());
        assert_eq!(race.record(2, t(6_300)), RacePass::Lap(ms(3_100)));
        assert!(race.knockouts().is_empty());
        race.record(1, t(9_000));
        assert_eq!(outs(&race), [(2, 2, 1)]);
        assert_eq!(race.knockouts()[0].at, t(9_000));
        assert_eq!(race.knockouts()[0].clock, ms(9_000));
        assert_eq!(
            race.record(2, t(9_500)),
            RacePass::Rejected(RaceRejection::KnockedOut)
        );
        assert_eq!(race.state(), RaceState::Running);
        let standing = &race.standings()[2];
        assert_eq!(standing.lane, 2);
        assert_eq!(standing.knocked_out.map(|k| k.laps), Some(2));
    }

    #[test]
    fn a_driver_knocked_out_has_no_lap_under_way() {
        let mut race = race(3, KnockoutInterval::Laps(1));
        race.record(2, t(2_000));
        race.record(0, t(3_000));
        assert_eq!(outs(&race), [(1, 0, 1)]);
        assert_eq!(race.lap_under_way(1, t(3_500)), None);
        assert_eq!(race.lap_under_way(2, t(3_500)), Some(ms(1_500)));
        assert_eq!(race.lap_under_way(0, t(3_500)), Some(ms(500)));
    }

    #[test]
    fn on_equal_laps_the_later_one_is_out() {
        let mut race = race(3, KnockoutInterval::Laps(2));
        race.record(0, t(3_000));
        race.record(1, t(3_200));
        race.record(2, t(3_100));
        race.record(0, t(6_000));
        assert_eq!(outs(&race), [(1, 1, 1)]);
    }

    #[test]
    fn laps_taken_off_count() {
        let mut race = race(3, KnockoutInterval::Laps(2));
        race.record(0, t(3_000));
        race.record(1, t(3_100));
        race.record(2, t(3_200));
        race.penalize(1, Penalty::Laps(1), t(3_300)).unwrap();
        race.record(0, t(6_000));
        assert_eq!(outs(&race), [(1, 0, 1)]);
    }

    #[test]
    fn the_race_ends_when_one_is_left_and_places_go_by_the_knockouts() {
        let mut race = race(3, KnockoutInterval::Laps(1));
        race.record(0, t(3_000));
        assert_eq!(outs(&race), [(2, 0, 1)]);
        assert_eq!(race.state(), RaceState::Running);
        race.record(1, t(3_500));
        race.record(1, t(6_000));
        assert_eq!(outs(&race), [(2, 0, 1), (0, 1, 2)]);
        assert_eq!(race.state(), RaceState::Over);
        assert_eq!(order(&race), [1, 0, 2]);
        assert!(race.standings().iter().all(|s| !s.finished));
    }

    #[test]
    fn the_driver_in_danger_is_warned_and_the_mark_moves() {
        let mut race = race(2, KnockoutInterval::Laps(4));
        race.record(0, t(3_000));
        race.record(1, t(3_100));
        race.record(1, t(4_700));
        race.record(0, t(6_000));
        assert_eq!(race.knockout_state(t(6_000)).unwrap().danger, None);
        race.record(1, t(6_300));
        let state = race.knockout_state(t(6_300)).unwrap();
        assert_eq!(state.section, 1);
        assert_eq!(state.due, KnockoutDue::Laps(1));
        assert_eq!(state.danger, Some(0));
        assert_eq!(
            race.knockout_log(),
            [KnockoutEvent::Warning {
                lane: 0,
                at: t(6_300),
                section: 1
            }]
        );
        race.penalize(1, Penalty::Laps(2), t(7_000)).unwrap();
        assert_eq!(race.knockout_state(t(7_000)).unwrap().danger, Some(1));
        assert_eq!(race.knockout_log().len(), 1);
    }

    #[test]
    fn sections_by_time_end_without_a_pass() {
        let every = KnockoutInterval::Time(Duration::from_secs(60));
        let mut race = race(3, every);
        race.record(0, t(3_000));
        race.record(1, t(3_100));
        race.record(2, t(3_200));
        race.advance(t(29_000));
        assert!(race.knockout_log().is_empty());
        race.advance(t(31_000));
        assert_eq!(
            race.knockout_log(),
            [KnockoutEvent::Warning {
                lane: 2,
                at: t(30_000),
                section: 1
            }]
        );
        let state = race.knockout_state(t(31_000)).unwrap();
        assert_eq!(state.due, KnockoutDue::Time(ms(29_000)));
        race.advance(t(60_500));
        assert_eq!(outs(&race), [(2, 1, 1)]);
        assert_eq!(race.knockouts()[0].at, t(60_000));
    }

    #[test]
    fn pauses_stop_the_time_and_no_one_is_out_in_one() {
        let every = KnockoutInterval::Time(Duration::from_secs(60));
        let mut race = race(2, every);
        race.record(0, t(3_000));
        race.pause(t(50_000)).unwrap();
        race.advance(t(80_000));
        assert!(race.knockouts().is_empty());
        race.resume(t(90_000)).unwrap();
        race.advance(t(99_000));
        assert!(race.knockouts().is_empty());
        race.advance(t(100_000));
        assert_eq!(outs(&race), [(1, 0, 1)]);
        assert_eq!(race.knockouts()[0].at, t(100_000));
        assert_eq!(race.state(), RaceState::Over);
    }

    #[test]
    fn a_knockout_that_falls_due_in_a_pause_comes_after_resuming() {
        let mut race = race(3, KnockoutInterval::Laps(2));
        race.record(0, t(3_000));
        race.record(1, t(3_100));
        race.pause(t(4_000)).unwrap();
        race.correct(0, Correction::AdjustLaps(1), t(5_000))
            .unwrap();
        assert!(race.knockouts().is_empty());
        race.resume(t(8_000)).unwrap();
        assert_eq!(outs(&race), [(2, 0, 1)]);
        assert_eq!(race.knockouts()[0].at, t(8_000));
    }

    #[test]
    fn the_disqualified_are_out_without_using_up_a_section() {
        let mut race = race(3, KnockoutInterval::Laps(2));
        race.record(0, t(3_000));
        race.record(1, t(3_100));
        race.record(2, t(3_200));
        race.penalize(1, Penalty::Disqualified, t(4_000)).unwrap();
        assert!(race.knockouts().is_empty());
        assert_eq!(race.knockout_state(t(4_000)).unwrap().remaining, 2);
        race.record(0, t(6_000));
        assert_eq!(outs(&race), [(2, 1, 1)]);
        assert_eq!(race.state(), RaceState::Over);
        assert_eq!(order(&race), [0, 2, 1]);
    }

    #[test]
    fn a_disqualification_leaving_one_ends_the_race() {
        let mut race = race(2, KnockoutInterval::Laps(5));
        race.record(0, t(3_000));
        race.penalize(1, Penalty::Disqualified, t(4_000)).unwrap();
        assert_eq!(race.state(), RaceState::Over);
    }

    #[test]
    fn lanes_left_out_take_no_part() {
        let mut race = race(3, KnockoutInterval::Laps(1));
        race.leave_out(1);
        race.record(0, t(3_000));
        assert_eq!(outs(&race), [(2, 0, 1)]);
        assert_eq!(race.state(), RaceState::Over);
        assert_eq!(order(&race)[0], 0);
    }

    #[test]
    fn one_driver_alone_is_never_knocked_out() {
        let mut race = race(2, KnockoutInterval::Laps(1));
        race.leave_out(1);
        race.record(0, t(3_000));
        race.record(0, t(6_000));
        assert!(race.knockouts().is_empty());
        assert_eq!(race.state(), RaceState::Running);
    }

    #[test]
    fn no_warning_when_switched_off() {
        let every = KnockoutInterval::Laps(2);
        let mut rules = rules(every, RaceClockOnPause::Runs);
        rules.knockout = Some(KnockoutRules {
            every,
            warn_laps: 0,
            warn_time: Duration::ZERO,
        });
        let track = TrackSettings {
            first_pass: FirstPass::CompletesLap,
            lanes: vec![LaneSettings::new(MIN_LAP); 2],
        };
        let mut race = Race::start(track, rules, START);
        race.record(0, t(3_000));
        race.record(0, t(6_000));
        assert_eq!(race.knockout_log().len(), 1);
        assert!(matches!(race.knockout_log()[0], KnockoutEvent::Out(_)));
    }

    #[test]
    fn a_race_without_knockouts_has_no_state() {
        let mut rules = rules(KnockoutInterval::Laps(1), RaceClockOnPause::Runs);
        rules.knockout = None;
        let track = TrackSettings {
            first_pass: FirstPass::CompletesLap,
            lanes: vec![LaneSettings::new(MIN_LAP); 2],
        };
        let race = Race::start(track, rules, START);
        assert!(race.knockout_state(t(0)).is_none());
    }
}
