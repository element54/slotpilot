//! Sector times and top speeds of the run under way.
//!
//! Timing points split a lane's lap into sectors: sector 1 runs from
//! start/finish to timing point 1, sector `n` ends at timing point `n`,
//! and the last sector ends at start/finish. A sector is timed only when
//! the car passed the point before it in turn; a missed timing point, a
//! pause or the start of a run leaves the sectors it spans untimed. Times
//! are on the race clock, mapped from the clock of the device that timed
//! each point; a point earlier than where the car was last seen (reported
//! late by another device) is ignored.
//!
//! A lane's top speed comes from its speed trap: two sensors a known
//! distance apart, or one of its sectors with a known length.
//!
//! Times are kept by whoever drove: the track lane, or in qualifying the
//! participant, and in a race in heats per heat. The session feeds it and
//! a replay of the journal rebuilds it.
//!
//! It also keeps each lane's lap under way, from its pass at start/finish
//! with the timing points passed since, for the race views' ghost, which
//! drives against a reference lap.

use std::collections::BTreeMap;
use std::time::Duration;

use slotpilot_core::Timestamp;
use slotpilot_store::{SpeedTrap, TrackProfile};

/// Whose laps the times belong to: the heat of a race in heats, if any,
/// and the track lane or, in qualifying, the participant.
pub type Driver = (Option<usize>, usize);

/// A sector time or top speed just measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measured {
    /// Sector `sector` (counting from 1) of lap `lap` took `time`.
    Sector {
        lap: usize,
        sector: usize,
        time: Duration,
    },
    /// The car went at `mm_per_s` through the speed trap on lap `lap`
    /// (the model's own speed).
    Speed { lap: usize, mm_per_s: u32 },
}

/// What one lap of one driver measured.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LapTimes {
    /// By sector, counting from 1 at index 0; `None` for a sector not
    /// timed.
    pub sectors: Vec<Option<Duration>>,
    /// The top speed in millimetres per second.
    pub speed: Option<u32>,
}

/// Where a car was last seen on its lap: start/finish (0) or timing point
/// `n`, and when.
#[derive(Debug, Clone, Copy)]
struct Mark {
    point: usize,
    at: Timestamp,
}

/// The lap under way on a lane: when it began at start/finish, and when
/// the car passed each timing point since, by point (point 1 first).
#[derive(Debug, Clone)]
struct UnderWay {
    started: Timestamp,
    points: Vec<Option<Timestamp>>,
}

/// The lap under way of a driver, as the race views' ghost needs it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LapClock {
    /// How long the lap under way has run; `None` when none is timed:
    /// before the first pass at start/finish, and after a pause or a
    /// start until the next.
    pub running: Option<Duration>,
    /// By timing point (point 1 first): the time from the lap's start to
    /// its pass; `None` for a point not passed (yet). Empty when no lap
    /// is timed.
    pub splits: Vec<Option<Duration>>,
    /// The driver's last counted lap was timed whole: from a pass at
    /// start/finish to the next, with no pause or start between.
    pub last_whole: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trap {
    Sensors { distance_cm: u32 },
    Sector { sector: usize, length_cm: u32 },
}

#[derive(Debug, Clone, Default)]
pub struct LapTiming {
    /// Timing points by track lane.
    points: Vec<usize>,
    /// By track lane.
    traps: Vec<Option<Trap>>,
    /// By track lane.
    marks: Vec<Option<Mark>>,
    /// By track lane.
    under_way: Vec<Option<UnderWay>>,
    /// Whether each driver's last counted lap was timed whole.
    whole: BTreeMap<Driver, bool>,
    /// By driver, then lap (counting from 1).
    laps: BTreeMap<Driver, BTreeMap<usize, LapTimes>>,
    /// The highest top speed so far in each heat (`None` outside a race
    /// in heats).
    best_speed: BTreeMap<Option<usize>, u32>,
}

impl LapTiming {
    /// Timing for the lanes of `track`.
    pub fn new(track: &TrackProfile) -> Self {
        Self {
            points: track
                .lanes
                .iter()
                .map(|lane| lane.timing_points.len())
                .collect(),
            traps: track
                .lanes
                .iter()
                .map(|lane| {
                    lane.speed_trap.map(|trap| match trap {
                        SpeedTrap::Sensors { distance_cm, .. } => Trap::Sensors { distance_cm },
                        SpeedTrap::Sector { sector, length_cm } => {
                            Trap::Sector { sector, length_cm }
                        }
                    })
                })
                .collect(),
            marks: vec![None; track.lanes.len()],
            under_way: vec![None; track.lanes.len()],
            whole: BTreeMap::new(),
            laps: BTreeMap::new(),
            best_speed: BTreeMap::new(),
        }
    }

    /// Forgets where every car was, e.g. at a pause or a start: no sector
    /// spans it.
    pub fn interrupt(&mut self) {
        self.marks.iter_mut().for_each(|mark| *mark = None);
        self.under_way.iter_mut().for_each(|lap| *lap = None);
    }

    /// Forgets where the car on `lane` was: another drives there now.
    pub fn interrupt_lane(&mut self, lane: usize) {
        if let Some(mark) = self.marks.get_mut(lane) {
            *mark = None;
        }
        if let Some(lap) = self.under_way.get_mut(lane) {
            *lap = None;
        }
    }

    /// Forgets everything of the drivers `gone`, who drive again.
    pub fn drop(&mut self, gone: impl Fn(Driver) -> bool) {
        self.laps.retain(|driver, _| !gone(*driver));
        self.whole.retain(|driver, _| !gone(*driver));
        self.best_speed.clear();
        for ((heat, _), laps) in &self.laps {
            let speed = laps.values().filter_map(|lap| lap.speed).max();
            if let Some(speed) = speed {
                let best = self.best_speed.entry(*heat).or_default();
                *best = speed.max(*best);
            }
        }
    }

    /// Whether `at` lies before where the car on `lane` was last seen: a
    /// timing point another device reported only after a later pass.
    pub fn is_behind(&self, lane: usize, at: Timestamp) -> bool {
        self.marks
            .get(lane)
            .copied()
            .flatten()
            .is_some_and(|mark| at < mark.at)
    }

    /// The car on `lane` passed timing point `point` at `at`, driving lap
    /// `lap` for `driver`. A point behind the last mark is ignored, else
    /// it would time a sector a lap too long.
    pub fn timing_point(
        &mut self,
        lane: usize,
        point: usize,
        at: Timestamp,
        driver: Driver,
        lap: usize,
    ) -> Vec<Measured> {
        if point == 0
            || point > self.points.get(lane).copied().unwrap_or(0)
            || self.is_behind(lane, at)
        {
            return Vec::new();
        }
        let before = self.marks[lane].replace(Mark { point, at });
        if let Some(passed) = self.under_way[lane]
            .as_mut()
            .and_then(|lap| lap.points.get_mut(point - 1))
            .filter(|passed| passed.is_none())
        {
            *passed = Some(at);
        }
        let mut measured = Vec::new();
        if let Some(time) = before
            .filter(|mark| mark.point + 1 == point)
            .and_then(|mark| at.since(mark.at))
        {
            measured.extend(self.sector(lane, driver, lap, point, time));
        }
        measured
    }

    /// The car on `lane` passed start/finish at `at`. If the pass counted
    /// a lap, `completed` is that lap's number for `driver`; the pass
    /// starts the next lap either way, unless it was ignored (`starts`
    /// false, e.g. too soon after the last).
    pub fn start_finish(
        &mut self,
        lane: usize,
        at: Timestamp,
        driver: Driver,
        completed: Option<usize>,
        starts: bool,
    ) -> Vec<Measured> {
        let Some(points) = self.points.get(lane).copied() else {
            return Vec::new();
        };
        if !starts {
            return Vec::new();
        }
        let before = self.marks[lane].replace(Mark { point: 0, at });
        let lap = self.under_way[lane].replace(UnderWay {
            started: at,
            points: vec![None; points],
        });
        if completed.is_some() {
            self.whole.insert(driver, lap.is_some());
        }
        let mut measured = Vec::new();
        if let (Some(lap), Some(mark)) = (completed, before)
            && points > 0
            && mark.point == points
            && let Some(time) = at.since(mark.at)
        {
            measured.extend(self.sector(lane, driver, lap, points + 1, time));
        }
        measured
    }

    /// The car on `lane` went through its speed trap of sensors from
    /// `entered` to `at`, driving lap `lap` for `driver`.
    pub fn speed_trap(
        &mut self,
        lane: usize,
        entered: Timestamp,
        at: Timestamp,
        driver: Driver,
        lap: usize,
    ) -> Option<Measured> {
        let Some(Trap::Sensors { distance_cm }) = self.traps.get(lane).copied().flatten() else {
            return None;
        };
        let took = at.since(entered)?;
        self.speed(driver, lap, distance_cm, took)
    }

    fn sector(
        &mut self,
        lane: usize,
        driver: Driver,
        lap: usize,
        sector: usize,
        time: Duration,
    ) -> Vec<Measured> {
        let times = self.lap_mut(driver, lap);
        if times.sectors.len() < sector {
            times.sectors.resize(sector, None);
        }
        times.sectors[sector - 1] = Some(time);
        let mut measured = vec![Measured::Sector { lap, sector, time }];
        if let Some(Trap::Sector {
            sector: trap,
            length_cm,
        }) = self.traps.get(lane).copied().flatten()
            && trap == sector
        {
            measured.extend(self.speed(driver, lap, length_cm, time));
        }
        measured
    }

    fn speed(&mut self, driver: Driver, lap: usize, cm: u32, took: Duration) -> Option<Measured> {
        let micros = took.as_micros();
        if micros == 0 {
            return None;
        }
        // cm / µs → mm/s: cm × 10 mm × 1e6.
        let mm_per_s = u32::try_from(u128::from(cm) * 10_000_000 / micros).ok()?;
        let times = self.lap_mut(driver, lap);
        times.speed = Some(times.speed.map_or(mm_per_s, |speed| speed.max(mm_per_s)));
        Some(Measured::Speed { lap, mm_per_s })
    }

    fn lap_mut(&mut self, driver: Driver, lap: usize) -> &mut LapTimes {
        self.laps.entry(driver).or_default().entry(lap).or_default()
    }

    /// Takes `mm_per_s` measured in heat `heat` as the highest so far if
    /// it is: `true` if it beats an earlier one (the first only sets the
    /// mark).
    pub fn beats_best_speed(&mut self, heat: Option<usize>, mm_per_s: u32) -> bool {
        match self.best_speed.get(&heat) {
            Some(&best) if mm_per_s <= best => false,
            best => {
                let beaten = best.is_some();
                self.best_speed.insert(heat, mm_per_s);
                beaten
            }
        }
    }

    /// The lap under way on track lane `lane` at `now`, driven by
    /// `driver`.
    pub fn lap_clock(&self, lane: usize, driver: Driver, now: Timestamp) -> LapClock {
        let lap = self.under_way.get(lane).and_then(Option::as_ref);
        LapClock {
            running: lap.and_then(|lap| now.since(lap.started)),
            splits: lap.map_or_else(Vec::new, |lap| {
                lap.points
                    .iter()
                    .map(|passed| passed.and_then(|at| at.since(lap.started)))
                    .collect()
            }),
            last_whole: self.whole.get(&driver).copied().unwrap_or(false),
        }
    }

    /// The sector times of lap `lap` (from 1) of `driver`, by sector;
    /// empty if it timed none.
    pub fn sectors_of(&self, driver: Driver, lap: usize) -> Vec<Option<Duration>> {
        self.laps
            .get(&driver)
            .and_then(|laps| laps.get(&lap))
            .map_or_else(Vec::new, |times| times.sectors.clone())
    }

    /// The laps of `driver` with anything measured, by lap number.
    pub fn laps_of(&self, driver: Driver) -> Vec<(usize, LapTimes)> {
        self.laps
            .get(&driver)
            .map(|laps| {
                laps.iter()
                    .map(|(lap, times)| (*lap, times.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slotpilot_store::{LaneProfile, TimingPoint};

    fn ms(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn secs(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    /// Lane 0 with two timing points and a speed trap of sensors 50 cm
    /// apart; lane 1 with one timing point, sector 2 (150 cm) its trap;
    /// lane 2 with nothing.
    fn timing() -> LapTiming {
        let mut track = TrackProfile::from_json(
            "t",
            r##"{"format": "slotpilot.track", "version": 2, "name": "T", "grid": "past_line",
                "devices": [{"id": "sim", "name": "Simulator", "main": true,
                             "connection": {"kind": "simulator"}}],
                "lanes": [{"color": "#000000", "min_lap_s": 1},
                          {"color": "#000000", "min_lap_s": 1},
                          {"color": "#000000", "min_lap_s": 1}]}"##,
        )
        .unwrap();
        track.lanes[0] = LaneProfile {
            timing_points: vec![TimingPoint::default(); 2],
            speed_trap: Some(SpeedTrap::Sensors {
                entry: None,
                exit: None,
                distance_cm: 50,
            }),
            ..track.lanes[0].clone()
        };
        track.lanes[1] = LaneProfile {
            timing_points: vec![TimingPoint::default()],
            speed_trap: Some(SpeedTrap::Sector {
                sector: 2,
                length_cm: 150,
            }),
            ..track.lanes[1].clone()
        };
        LapTiming::new(&track)
    }

    const LANE0: Driver = (None, 0);
    const LANE1: Driver = (None, 1);

    #[test]
    fn sectors_are_timed_from_point_to_point() {
        let mut timing = timing();
        assert_eq!(timing.start_finish(0, ms(1_000), LANE0, None, true), vec![]);
        assert_eq!(
            timing.timing_point(0, 1, ms(2_500), LANE0, 1),
            vec![Measured::Sector {
                lap: 1,
                sector: 1,
                time: secs(1_500)
            }]
        );
        assert_eq!(
            timing.timing_point(0, 2, ms(4_000), LANE0, 1),
            vec![Measured::Sector {
                lap: 1,
                sector: 2,
                time: secs(1_500)
            }]
        );
        assert_eq!(
            timing.start_finish(0, ms(5_200), LANE0, Some(1), true),
            vec![Measured::Sector {
                lap: 1,
                sector: 3,
                time: secs(1_200)
            }]
        );
        assert_eq!(
            timing.laps_of(LANE0),
            vec![(
                1,
                LapTimes {
                    sectors: vec![Some(secs(1_500)), Some(secs(1_500)), Some(secs(1_200))],
                    speed: None
                }
            )]
        );
    }

    #[test]
    fn a_missed_timing_point_leaves_its_sectors_untimed() {
        let mut timing = timing();
        timing.start_finish(0, ms(1_000), LANE0, None, true);
        // Point 1 missed: sector 2 is not timed from start/finish.
        assert_eq!(timing.timing_point(0, 2, ms(4_000), LANE0, 1), vec![]);
        assert_eq!(
            timing
                .start_finish(0, ms(5_000), LANE0, Some(1), true)
                .len(),
            1
        );
        // Point 2 missed: the last sector is not timed.
        timing.timing_point(0, 1, ms(6_000), LANE0, 2);
        assert_eq!(
            timing.start_finish(0, ms(9_000), LANE0, Some(2), true),
            vec![]
        );
    }

    #[test]
    fn a_pass_that_does_not_count_keeps_the_lap_going() {
        let mut timing = timing();
        timing.start_finish(0, ms(1_000), LANE0, None, true);
        timing.timing_point(0, 1, ms(2_000), LANE0, 1);
        timing.timing_point(0, 2, ms(3_000), LANE0, 1);
        // Too soon: ignored.
        assert_eq!(
            timing.start_finish(0, ms(3_100), LANE0, None, false),
            vec![]
        );
        assert_eq!(
            timing
                .start_finish(0, ms(4_000), LANE0, Some(1), true)
                .len(),
            1
        );
    }

    #[test]
    fn an_interruption_leaves_the_sector_under_way_untimed() {
        let mut timing = timing();
        timing.start_finish(0, ms(1_000), LANE0, None, true);
        timing.interrupt();
        assert_eq!(timing.timing_point(0, 1, ms(2_000), LANE0, 1), vec![]);
        assert_eq!(timing.timing_point(0, 2, ms(3_000), LANE0, 1).len(), 1);
    }

    #[test]
    fn a_point_earlier_than_the_last_mark_is_ignored() {
        let mut timing = timing();
        timing.start_finish(0, ms(1_000), LANE0, None, true);
        timing.timing_point(0, 1, ms(2_500), LANE0, 1);
        assert!(!timing.is_behind(0, ms(4_000)));
        // Start/finish at 5 s arrives before point 2 at 4 s, which another
        // device timed: point 2 belongs to the lap just ended.
        timing.start_finish(0, ms(5_000), LANE0, None, true);
        assert!(timing.is_behind(0, ms(4_000)));
        assert_eq!(timing.timing_point(0, 2, ms(4_000), LANE0, 2), vec![]);
        // The lap goes on from start/finish: no sector a lap too long.
        assert_eq!(
            timing.timing_point(0, 1, ms(6_000), LANE0, 2),
            vec![Measured::Sector {
                lap: 2,
                sector: 1,
                time: secs(1_000)
            }]
        );
        assert!(!timing.is_behind(1, ms(0)));
        assert!(!timing.is_behind(7, ms(0)));
    }

    #[test]
    fn lanes_without_timing_points_have_no_sectors() {
        let mut timing = timing();
        timing.start_finish(2, ms(1_000), (None, 2), None, true);
        assert_eq!(
            timing.start_finish(2, ms(5_000), (None, 2), Some(1), true),
            vec![]
        );
        assert_eq!(timing.timing_point(2, 1, ms(2_000), (None, 2), 1), vec![]);
        // A timing point the lane does not have is ignored.
        assert_eq!(timing.timing_point(0, 3, ms(2_000), LANE0, 1), vec![]);
        assert_eq!(timing.timing_point(7, 1, ms(2_000), (None, 7), 1), vec![]);
        assert_eq!(
            timing.start_finish(7, ms(2_000), (None, 7), Some(1), true),
            vec![]
        );
    }

    #[test]
    fn a_speed_trap_of_sensors_gives_the_distance_over_the_time() {
        let mut timing = timing();
        // 50 cm in 125 ms: 4 m/s.
        assert_eq!(
            timing.speed_trap(0, ms(1_000), ms(1_125), LANE0, 3),
            Some(Measured::Speed {
                lap: 3,
                mm_per_s: 4_000
            })
        );
        // The faster of two on one lap counts.
        timing.speed_trap(0, ms(2_000), ms(2_250), LANE0, 3);
        assert_eq!(timing.laps_of(LANE0)[0].1.speed, Some(4_000));
        // Lane 1 measures in a sector, not with sensors.
        assert_eq!(timing.speed_trap(1, ms(1_000), ms(1_100), LANE1, 1), None);
        assert_eq!(timing.speed_trap(0, ms(1_000), ms(1_000), LANE0, 1), None);
    }

    #[test]
    fn a_speed_trap_in_a_sector_gives_its_length_over_the_sector_time() {
        let mut timing = timing();
        timing.start_finish(1, ms(1_000), LANE1, None, true);
        timing.timing_point(1, 1, ms(2_000), LANE1, 1);
        // Sector 2: 150 cm in 500 ms = 3 m/s.
        assert_eq!(
            timing.start_finish(1, ms(2_500), LANE1, Some(1), true),
            vec![
                Measured::Sector {
                    lap: 1,
                    sector: 2,
                    time: secs(500)
                },
                Measured::Speed {
                    lap: 1,
                    mm_per_s: 3_000
                }
            ]
        );
    }

    #[test]
    fn the_best_speed_is_beaten_only_after_a_first() {
        let mut timing = timing();
        assert!(!timing.beats_best_speed(None, 3_000));
        assert!(!timing.beats_best_speed(None, 3_000));
        assert!(!timing.beats_best_speed(None, 2_000));
        assert!(timing.beats_best_speed(None, 3_100));
        assert!(!timing.beats_best_speed(Some(1), 5_000));
        timing.drop(|(heat, _)| heat == Some(1));
        assert!(!timing.beats_best_speed(Some(1), 6_000));
    }

    #[test]
    fn drivers_keep_their_laps_apart() {
        let mut timing = timing();
        timing.speed_trap(0, ms(0), ms(100), (Some(0), 0), 1);
        timing.speed_trap(0, ms(0), ms(100), (Some(1), 0), 1);
        timing.drop(|(heat, _)| heat == Some(0));
        assert!(timing.laps_of((Some(0), 0)).is_empty());
        assert_eq!(timing.laps_of((Some(1), 0)).len(), 1);
    }

    #[test]
    fn the_lap_under_way_runs_from_its_pass_at_start_finish_with_its_splits() {
        let mut timing = timing();
        // Nothing timed before the first pass.
        assert_eq!(timing.lap_clock(0, LANE0, ms(500)), LapClock::default());
        timing.timing_point(0, 1, ms(600), LANE0, 1);
        assert_eq!(timing.lap_clock(0, LANE0, ms(700)).running, None);
        timing.start_finish(0, ms(1_000), LANE0, None, true);
        timing.timing_point(0, 2, ms(3_000), LANE0, 1);
        assert_eq!(
            timing.lap_clock(0, LANE0, ms(3_500)),
            LapClock {
                running: Some(secs(2_500)),
                splits: vec![None, Some(secs(2_000))],
                last_whole: false,
            }
        );
        timing.start_finish(0, ms(5_000), LANE0, Some(1), true);
        timing.timing_point(0, 1, ms(6_200), LANE0, 2);
        // The first pass of a point in a lap counts.
        timing.timing_point(0, 1, ms(6_300), LANE0, 2);
        assert_eq!(
            timing.lap_clock(0, LANE0, ms(6_500)),
            LapClock {
                running: Some(secs(1_500)),
                splits: vec![Some(secs(1_200)), None],
                last_whole: true,
            }
        );
        // A lane without timing points has a clock without splits.
        timing.start_finish(2, ms(1_000), (None, 2), None, true);
        assert_eq!(
            timing.lap_clock(2, (None, 2), ms(1_400)).running,
            Some(secs(400))
        );
    }

    #[test]
    fn a_pause_stops_the_lap_under_way_and_the_next_lap_is_not_whole() {
        let mut timing = timing();
        timing.start_finish(0, ms(1_000), LANE0, None, true);
        timing.start_finish(0, ms(5_000), LANE0, Some(1), true);
        timing.interrupt();
        let clock = timing.lap_clock(0, LANE0, ms(6_000));
        assert_eq!((clock.running, clock.last_whole), (None, true));
        // The lap over the pause counts, but not as whole; the next runs.
        timing.start_finish(0, ms(9_000), LANE0, Some(2), true);
        let clock = timing.lap_clock(0, LANE0, ms(9_100));
        assert_eq!((clock.running, clock.last_whole), (Some(secs(100)), false));
        // A pass that does not count keeps the last lap as it was.
        timing.start_finish(0, ms(13_000), LANE0, None, true);
        assert!(!timing.lap_clock(0, LANE0, ms(13_100)).last_whole);
        // An ignored pass changes nothing.
        timing.start_finish(0, ms(13_200), LANE0, Some(3), false);
        assert_eq!(
            timing.lap_clock(0, LANE0, ms(13_300)).running,
            Some(secs(300))
        );
    }

    #[test]
    fn the_sectors_of_a_lap_are_kept_by_driver() {
        let mut timing = timing();
        timing.start_finish(0, ms(1_000), LANE0, None, true);
        timing.timing_point(0, 1, ms(2_000), LANE0, 1);
        timing.timing_point(0, 2, ms(3_500), LANE0, 1);
        timing.start_finish(0, ms(5_000), LANE0, Some(1), true);
        assert_eq!(
            timing.sectors_of(LANE0, 1),
            [Some(secs(1_000)), Some(secs(1_500)), Some(secs(1_500))]
        );
        assert!(timing.sectors_of(LANE0, 2).is_empty());
        assert!(timing.sectors_of(LANE1, 1).is_empty());
    }
}
