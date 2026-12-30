//! Which moments of a practice are worth announcing: the start, pauses,
//! best laps, fuel, the time running out and the end.
//!
//! Drivers may change the lanes; what they drove before counts for their
//! best laps.
//!
//! Practice announces less than a race: no lap times, lead changes or
//! final laps, only what is worth hearing while drivers find their pace.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::announce::{Announcement, SimWatch, fuel_announcement};
use crate::fuel::FuelWatch;
use crate::practice::{Practice, PracticeStanding};
use crate::race::RaceState;
use crate::time::Timestamp;

/// Finds the announcements a practice calls for by comparing it with what
/// it saw last time, like [`crate::Announcer`] does for a race. Call
/// [`PracticeAnnouncer::observe`] after each pass and race control command,
/// and regularly while the practice is live so that the time running out
/// is noticed on time.
///
/// Decisions:
/// - The start, a restart, pauses, resuming and discarding are announced
///   as in a race.
/// - [`Announcement::PersonalBest`]: a lap strictly faster than the
///   driver's best so far; never on their first lap.
/// - [`Announcement::FastestLap`]: a lap strictly faster than every lap of
///   the practice so far; the very first lap only sets the mark, but a
///   driver's first lap may beat it.
/// - Fuel as in a race: the reminder levels, and an empty tank at every
///   lap until the car has refuelled. Tires and rain as in a race.
/// - [`Announcement::TimeUp`] once the time limit has run out, if there is
///   one.
/// - [`Announcement::RaceOver`] once the practice is over, with the lane
///   on top of the standings (the fastest, or with the ranking by laps the
///   one with the most), if anyone has completed a lap; `None` also if
///   whoever is on top has no lane any more, whom the caller names.
#[derive(Debug, Clone)]
pub struct PracticeAnnouncer {
    /// The laps and best lap last seen of each driver, by their first
    /// stint.
    drivers: BTreeMap<usize, (usize, Option<Duration>)>,
    /// By stint.
    tanks: BTreeMap<usize, FuelWatch>,
    state: RaceState,
    fastest_lap: Option<Duration>,
    time_up: bool,
    over: bool,
    sim: SimWatch,
}

impl PracticeAnnouncer {
    /// An announcer for a practice that has just started.
    pub fn start(practice: &Practice) -> (Self, Vec<Announcement>) {
        (Self::new(practice), vec![Announcement::RaceStarted])
    }

    /// An announcer for a practice that race control has just begun again
    /// from scratch.
    pub fn restart(practice: &Practice) -> (Self, Vec<Announcement>) {
        (Self::new(practice), vec![Announcement::RaceRestarted])
    }

    fn new(practice: &Practice) -> Self {
        Self {
            drivers: BTreeMap::new(),
            tanks: BTreeMap::new(),
            state: practice.state(),
            fastest_lap: None,
            time_up: false,
            over: false,
            sim: SimWatch::default(),
        }
    }

    /// The practice is thrown away; nothing is observed after this.
    pub fn discard(self) -> Vec<Announcement> {
        vec![Announcement::RaceDiscarded]
    }

    /// What happened in `practice` since the last call, at controller time
    /// `now`.
    pub fn observe(&mut self, practice: &Practice, now: Timestamp) -> Vec<Announcement> {
        let mut events = Vec::new();
        if self.over {
            return events;
        }
        let was = self.state;
        let state = practice.state();
        self.state = state;
        if !self.time_up && practice.remaining(now) == Some(Duration::ZERO) {
            self.time_up = true;
            events.push(Announcement::TimeUp);
        }
        if was == RaceState::Paused && state == RaceState::Running {
            events.push(Announcement::RaceResumed);
        }
        let standings = practice.standings();
        let mut by_lane: Vec<&PracticeStanding> = standings.iter().collect();
        by_lane.sort_by_key(|s| s.lane);
        for standing in by_lane {
            let (laps, best) = self.drivers.entry(standing.driver).or_default();
            if standing.laps <= *laps {
                continue;
            }
            if let Some(time) = standing.last_lap {
                let lane = standing.lane;
                if best.is_some_and(|best| time < best) {
                    events.push(Announcement::PersonalBest { lane, time });
                }
                if self.fastest_lap.is_some_and(|fastest| time < fastest) {
                    events.push(Announcement::FastestLap { lane, time });
                }
                self.fastest_lap = Some(self.fastest_lap.map_or(time, |f| f.min(time)));
            }
            *laps = standing.laps;
            *best = standing.best_lap;
        }
        let done = |stint: usize| {
            practice.has_ended(stint) || practice.race().finished_at(stint).is_some()
        };
        for lane in 0.. {
            let Some(stint) = practice.stint_on(lane) else {
                break;
            };
            let tank = self.tanks.entry(stint).or_default();
            let notice = practice.fuel(lane, now).and_then(|gauge| tank.see(&gauge));
            if !done(stint) {
                events.extend(notice.map(|notice| fuel_announcement(lane, notice)));
            }
        }
        let mut of_stints = Vec::new();
        self.sim.observe(practice.race(), now, done, &mut of_stints);
        let lane = |stint: usize| practice.lane_of(stint).unwrap_or(stint);
        events.extend(of_stints.into_iter().map(|event| event.on_lane(lane)));
        if was == RaceState::Running && state == RaceState::Paused {
            events.push(Announcement::RacePaused);
        }
        if practice.is_over() {
            self.over = true;
            let mut everyone = practice.everyone();
            everyone.retain(|s| s.laps > 0);
            events.push(Announcement::RaceOver {
                // Announced by lane: nobody is named who has none now.
                winner: everyone.first().filter(|s| s.on_lane).map(|s| s.lane),
            });
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuel::FuelRules;
    use crate::lap::FirstPass;
    use crate::practice::{PracticeEnd, PracticeRanking, PracticeRules};
    use crate::race::{
        LaneSettings, PauseRules, RaceClockOnPause, RunningLapOnPause, TrackSettings,
    };

    const START: Timestamp = Timestamp::from_millis(10_000);

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    /// `millis` after the start signal.
    fn t(millis: u64) -> Timestamp {
        START + ms(millis)
    }

    fn practice(lanes: usize, ranking: PracticeRanking, end: PracticeEnd) -> Practice {
        practice_with(lanes, ranking, end, None)
    }

    fn practice_with(
        lanes: usize,
        ranking: PracticeRanking,
        end: PracticeEnd,
        fuel: Option<FuelRules>,
    ) -> Practice {
        let track = TrackSettings {
            first_pass: FirstPass::CompletesLap,
            lanes: vec![LaneSettings::new(ms(1_500)); lanes],
        };
        let rules = PracticeRules {
            driving_style: None,
            tires: None,
            rain: None,
            ranking,
            end,
            pause: PauseRules {
                running_lap: RunningLapOnPause::Continue,
                race_clock: RaceClockOnPause::Runs,
            },
            fuel,
        };
        Practice::start(track, rules, START)
    }

    fn empty(again: bool) -> Announcement {
        Announcement::FuelEmpty { lane: 0, again }
    }

    #[test]
    fn announces_fuel_reminders_and_an_empty_tank() {
        let fuel = FuelRules {
            consumption_per_lap: 45.0,
            ..FuelRules::default()
        };
        let mut p = practice_with(1, PracticeRanking::BestLap, PracticeEnd::Open, Some(fuel));
        let (mut a, _) = PracticeAnnouncer::start(&p);
        assert_eq!(pass(&mut p, &mut a, 0, 4_000), []);
        p.leave(0, t(4_010));
        let percent = 10;
        assert_eq!(
            pass(&mut p, &mut a, 0, 8_000),
            [Announcement::FuelLow { lane: 0, percent }]
        );
        p.leave(0, t(8_010));
        assert_eq!(pass(&mut p, &mut a, 0, 12_000), [empty(false)]);
        p.leave(0, t(12_010));
        // The lap does not count, but the warning comes again.
        assert_eq!(pass(&mut p, &mut a, 0, 16_000), [empty(true)]);
        assert_eq!(p.standings()[0].laps, 3);
        assert_eq!(a.observe(&p, t(16_000)), []);
        p.leave(0, t(16_010));
        // Contact bounce.
        assert_eq!(pass(&mut p, &mut a, 0, 16_020), []);
        p.leave(0, t(16_030));
        // Stops for fuel: quiet until it is empty again.
        assert_eq!(pass(&mut p, &mut a, 0, 20_000), [empty(true)]);
        assert_eq!(a.observe(&p, t(21_000)), []);
        assert_eq!(a.observe(&p, t(23_000)), []); // 15 %
        p.leave(0, t(23_000));
        assert_eq!(a.observe(&p, t(23_000)), []);
        assert!(pass(&mut p, &mut a, 0, 27_000).contains(&empty(false)));
    }

    /// Records a pass and returns what the announcer makes of it.
    fn pass(
        practice: &mut Practice,
        announcer: &mut PracticeAnnouncer,
        lane: usize,
        millis: u64,
    ) -> Vec<Announcement> {
        practice.record(lane, t(millis));
        announcer.observe(practice, t(millis))
    }

    #[test]
    fn announces_best_laps_but_not_lap_times() {
        let mut p = practice(2, PracticeRanking::BestLap, PracticeEnd::Open);
        let (mut a, _) = PracticeAnnouncer::start(&p);
        // The very first lap only sets the mark.
        assert_eq!(pass(&mut p, &mut a, 0, 4_000), []);
        // Lane 1's first lap beats it: fastest, but no personal best yet.
        assert_eq!(
            pass(&mut p, &mut a, 1, 3_800),
            [Announcement::FastestLap {
                lane: 1,
                time: ms(3_800)
            }]
        );
        // Lane 0 improves on itself, not on the fastest lap.
        assert_eq!(
            pass(&mut p, &mut a, 0, 7_900),
            [Announcement::PersonalBest {
                lane: 0,
                time: ms(3_900)
            }]
        );
        // Both at once.
        assert_eq!(
            pass(&mut p, &mut a, 0, 11_600),
            [
                Announcement::PersonalBest {
                    lane: 0,
                    time: ms(3_700)
                },
                Announcement::FastestLap {
                    lane: 0,
                    time: ms(3_700)
                },
            ]
        );
        // A slower lap, or one as fast, is no news.
        assert_eq!(pass(&mut p, &mut a, 0, 15_300), []);
    }

    #[test]
    fn announces_the_end_with_the_fastest() {
        let mut p = practice(3, PracticeRanking::BestLap, PracticeEnd::Open);
        let (mut a, _) = PracticeAnnouncer::start(&p);
        pass(&mut p, &mut a, 0, 4_000);
        pass(&mut p, &mut a, 2, 3_500);
        pass(&mut p, &mut a, 0, 8_000);
        p.end(t(9_000)).unwrap();
        assert_eq!(
            a.observe(&p, t(9_000)),
            [Announcement::RaceOver { winner: Some(2) }]
        );
        // Only once.
        assert_eq!(a.observe(&p, t(9_500)), []);
    }

    #[test]
    fn ranked_by_laps_the_end_names_the_one_with_most_laps() {
        let mut p = practice(2, PracticeRanking::Laps, PracticeEnd::Open);
        let (mut a, _) = PracticeAnnouncer::start(&p);
        pass(&mut p, &mut a, 1, 3_000);
        pass(&mut p, &mut a, 0, 4_000);
        pass(&mut p, &mut a, 0, 8_000);
        p.end(t(9_000)).unwrap();
        assert_eq!(
            a.observe(&p, t(9_000)),
            [Announcement::RaceOver { winner: Some(0) }]
        );
    }

    #[test]
    fn the_end_without_a_lap_names_nobody() {
        let mut p = practice(2, PracticeRanking::BestLap, PracticeEnd::Open);
        let (mut a, _) = PracticeAnnouncer::start(&p);
        p.end(t(1_000)).unwrap();
        assert_eq!(
            a.observe(&p, t(1_000)),
            [Announcement::RaceOver { winner: None }]
        );
    }

    #[test]
    fn announces_the_time_running_out_once_then_the_end() {
        let mut p = practice(
            1,
            PracticeRanking::BestLap,
            PracticeEnd::TimeLimit(ms(10_000)),
        );
        let (mut a, _) = PracticeAnnouncer::start(&p);
        pass(&mut p, &mut a, 0, 4_000);
        assert_eq!(a.observe(&p, t(9_999)), []);
        assert_eq!(a.observe(&p, t(10_000)), [Announcement::TimeUp]);
        assert_eq!(a.observe(&p, t(10_500)), []);
        // The running lap ends the practice for the only lane driven.
        assert_eq!(
            pass(&mut p, &mut a, 0, 11_000),
            [Announcement::RaceOver { winner: Some(0) }]
        );
    }

    #[test]
    fn announces_the_start_or_a_restart() {
        let p = practice(2, PracticeRanking::BestLap, PracticeEnd::Open);
        assert_eq!(PracticeAnnouncer::start(&p).1, [Announcement::RaceStarted]);
        assert_eq!(
            PracticeAnnouncer::restart(&p).1,
            [Announcement::RaceRestarted]
        );
    }

    #[test]
    fn announces_pauses_resumes_and_discarding() {
        let mut p = practice(2, PracticeRanking::BestLap, PracticeEnd::Open);
        let (mut a, _) = PracticeAnnouncer::start(&p);
        p.pause(t(1_000)).unwrap();
        assert_eq!(a.observe(&p, t(1_000)), [Announcement::RacePaused]);
        assert_eq!(a.observe(&p, t(1_500)), []);
        p.resume(t(2_000)).unwrap();
        assert_eq!(a.observe(&p, t(2_000)), [Announcement::RaceResumed]);
        assert_eq!(a.discard(), [Announcement::RaceDiscarded]);
    }

    #[test]
    fn ending_while_paused_only_announces_the_end() {
        let mut p = practice(1, PracticeRanking::BestLap, PracticeEnd::Open);
        let (mut a, _) = PracticeAnnouncer::start(&p);
        p.pause(t(1_000)).unwrap();
        a.observe(&p, t(1_000));
        p.end(t(2_000)).unwrap();
        assert_eq!(
            a.observe(&p, t(2_000)),
            [Announcement::RaceOver { winner: None }]
        );
    }

    #[test]
    fn an_open_practice_has_no_time_to_run_out() {
        let p = practice(1, PracticeRanking::BestLap, PracticeEnd::Open);
        let (mut a, _) = PracticeAnnouncer::start(&p);
        assert_eq!(a.observe(&p, t(1_000_000_000)), []);
    }

    #[test]
    fn a_drivers_laps_are_compared_with_their_own_before() {
        let practice = practice(1, PracticeRanking::BestLap, PracticeEnd::Open);
        let (mut announcer, _) = PracticeAnnouncer::start(&practice);
        let mut practice = practice;
        let mut pass = |practice: &mut Practice, at: u64| {
            practice.record(0, t(at));
            announcer.observe(practice, t(at))
        };
        pass(&mut practice, 5_000);
        practice.take_over(0, None, t(6_000));
        assert_eq!(pass(&mut practice, 7_000), []);
        // Slower than the first driver, and their own first.
        assert_eq!(pass(&mut practice, 13_000), []);
        practice.take_over(0, Some(0), t(14_000));
        assert_eq!(pass(&mut practice, 15_000), []);
        assert_eq!(
            pass(&mut practice, 19_500),
            [
                Announcement::PersonalBest {
                    lane: 0,
                    time: ms(4_500)
                },
                Announcement::FastestLap {
                    lane: 0,
                    time: ms(4_500)
                },
            ]
        );
    }

    #[test]
    fn a_fresh_tank_is_reminded_of_again() {
        let practice = practice_with(
            1,
            PracticeRanking::BestLap,
            PracticeEnd::Open,
            Some(FuelRules {
                consumption_per_lap: 25.0,
                ..FuelRules::default()
            }),
        );
        let (mut announcer, _) = PracticeAnnouncer::start(&practice);
        let mut practice = practice;
        let mut low = Vec::new();
        for (from, change) in [(0, true), (40_000, false)] {
            for lap in 1..=8 {
                let at = t(from + lap * 4_000);
                practice.record(0, at);
                practice.leave(0, at + ms(100));
                let events = announcer.observe(&practice, at + ms(100));
                low.extend(events.into_iter().filter(|event| {
                    matches!(
                        event,
                        Announcement::FuelLow { .. } | Announcement::FuelEmpty { .. }
                    )
                }));
            }
            if change {
                practice.take_over(0, None, t(39_000));
                assert_eq!(announcer.observe(&practice, t(39_000)), []);
            }
        }
        let first = Announcement::FuelEmpty {
            lane: 0,
            again: false,
        };
        let firsts = low.iter().filter(|event| **event == first).count();
        assert_eq!(firsts, 2, "{low:?}");
    }
}
