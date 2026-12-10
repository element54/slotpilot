//! Who is at the controller of a team's car: the driver changes of the
//! run under way, by lane, on the race clock.

use std::time::Duration;

use crate::protocol::{DriverRef, LaneEntry};

/// Race control handed a lane's car to another driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriverChange {
    /// The race clock of the change.
    pub at: Duration,
    /// The first lap the new driver completes, counting from 1, as driven
    /// (before corrections).
    pub lap: usize,
    pub driver: i64,
}

/// The next change a plan has for a lane: when on the race clock, and to
/// whom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedChange {
    pub at: Duration,
    pub driver: i64,
}

/// Something said or done once for a lane at a time on the race clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// The warning of the planned change at that time.
    Warning,
    /// The planned change at that time is due (waiting for a pit stop).
    Due,
    /// The stint begun at that time is too long.
    LongStint,
    /// The rules checked once the car is done.
    Done,
}

/// The driver changes of a run, by lane (counting from 0).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Crews {
    changes: Vec<Vec<DriverChange>>,
    /// What was said or done once already: what, lane and when.
    noticed: Vec<(Notice, usize, Duration)>,
    /// Lanes without power after a change, until when on the race clock.
    cuts: Vec<(usize, Duration)>,
}

impl Crews {
    /// Forgets every change, for a new run.
    pub fn reset(&mut self) {
        self.changes.clear();
        self.noticed.clear();
        self.cuts.clear();
    }

    /// The change a plan of one every `every` has next for the team on
    /// `lane`: `every` after the last change (or the start), to the next of
    /// its drivers in their order, round again after the last. `None` for a
    /// lane with fewer than two drivers.
    pub fn planned(
        &self,
        lane: usize,
        entry: &LaneEntry,
        every: Duration,
    ) -> Option<PlannedChange> {
        if entry.drivers.len() < 2 {
            return None;
        }
        let current = self.current(lane, entry.driver.as_ref().map(|d| d.id))?;
        let index = entry.drivers.iter().position(|d| d.id == current)?;
        let next = &entry.drivers[(index + 1) % entry.drivers.len()];
        let last = self.of(lane).last().map_or(Duration::ZERO, |c| c.at);
        Some(PlannedChange {
            at: last + every,
            driver: next.id,
        })
    }

    /// Whether `notice` for `lane` at `at` is new; from now on it is not.
    pub fn first(&mut self, notice: Notice, lane: usize, at: Duration) -> bool {
        if self.noticed.contains(&(notice, lane, at)) {
            return false;
        }
        self.noticed.push((notice, lane, at));
        true
    }

    /// When the driver at the controller of `lane` took over: the race
    /// clock of the last change, else the start.
    pub fn stint_start(&self, lane: usize) -> Duration {
        self.of(lane)
            .last()
            .map_or(Duration::ZERO, |change| change.at)
    }

    /// How long each of the team's drivers drove until `end` on the race
    /// clock, in the order of `entry.drivers`.
    pub fn driving_times(
        &self,
        lane: usize,
        entry: &LaneEntry,
        end: Duration,
    ) -> Vec<(i64, Duration)> {
        let mut times: Vec<(i64, Duration)> = entry
            .drivers
            .iter()
            .map(|d| (d.id, Duration::ZERO))
            .collect();
        let mut driver = entry.driver.as_ref().map(|d| d.id);
        let mut from = Duration::ZERO;
        let stints = self
            .of(lane)
            .iter()
            .map(|change| (change.at, Some(change.driver)))
            .chain(std::iter::once((end, None)));
        for (until, next) in stints {
            let until = until.min(end);
            if let Some((_, time)) = times.iter_mut().find(|(id, _)| Some(*id) == driver) {
                *time += until.saturating_sub(from);
            }
            from = from.max(until);
            if let Some(next) = next {
                driver = Some(next);
            }
        }
        times
    }

    /// Takes the power off `lane` until `until` on the race clock.
    pub fn cut(&mut self, lane: usize, until: Duration) {
        self.cuts.retain(|(cut, _)| *cut != lane);
        self.cuts.push((lane, until));
    }

    /// Whether `lane` is without power at `clock` after a change.
    pub fn is_cut(&self, lane: usize, clock: Duration) -> bool {
        self.cuts
            .iter()
            .any(|(cut, until)| *cut == lane && clock < *until)
    }

    pub fn change(&mut self, lane: usize, change: DriverChange) {
        if self.changes.len() <= lane {
            self.changes.resize(lane + 1, Vec::new());
        }
        self.changes[lane].push(change);
    }

    /// The changes on `lane`, in order.
    pub fn of(&self, lane: usize) -> &[DriverChange] {
        self.changes.get(lane).map_or(&[], Vec::as_slice)
    }

    /// The id of the driver at the controller of `lane` now; `starting`
    /// until the first change.
    pub fn current(&self, lane: usize, starting: Option<i64>) -> Option<i64> {
        self.of(lane)
            .last()
            .map(|change| change.driver)
            .or(starting)
    }

    /// The driver of each lap that ended at the race clock `ends`: the one
    /// at the controller when it was completed.
    pub fn lap_drivers(&self, lane: usize, starting: Option<i64>, ends: &[Duration]) -> Vec<i64> {
        ends.iter()
            .filter_map(|end| {
                self.of(lane)
                    .iter()
                    .rev()
                    .find(|change| change.at < *end)
                    .map(|change| change.driver)
                    .or(starting)
            })
            .collect()
    }

    /// `entries` with the driver at the controller of each team lane.
    pub fn applied(&self, entries: &[LaneEntry]) -> Vec<LaneEntry> {
        entries
            .iter()
            .enumerate()
            .map(|(lane, entry)| {
                let mut entry = entry.clone();
                if let Some(driver) = self.of(lane).last().and_then(|change| {
                    entry
                        .drivers
                        .iter()
                        .find(|driver| driver.id == change.driver)
                }) {
                    entry.driver = Some(driver.clone());
                }
                entry
            })
            .collect()
    }
}

/// The driver `id` of a team lane, if they are one of its drivers.
pub fn team_driver(entry: &LaneEntry, id: i64) -> Option<&DriverRef> {
    entry.drivers.iter().find(|driver| driver.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::TeamRef;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn driver(id: i64) -> DriverRef {
        DriverRef {
            id,
            name: format!("Driver {id}"),
            short_name: "DRV".into(),
            spoken_name: None,
            photo: None,
        }
    }

    #[test]
    fn the_last_change_is_at_the_controller() {
        let mut crews = Crews::default();
        assert_eq!(crews.current(1, Some(7)), Some(7));
        crews.change(
            1,
            DriverChange {
                at: ms(5_000),
                lap: 2,
                driver: 8,
            },
        );
        assert_eq!(crews.current(1, Some(7)), Some(8));
        assert_eq!(crews.current(0, Some(3)), Some(3));
        crews.reset();
        assert_eq!(crews.current(1, Some(7)), Some(7));
    }

    fn team(drivers: &[i64]) -> LaneEntry {
        LaneEntry {
            driver: drivers.first().map(|&id| driver(id)),
            car: None,
            team: None,
            drivers: drivers.iter().map(|&id| driver(id)).collect(),
        }
    }

    #[test]
    fn a_plan_hands_the_car_on_in_order_after_the_last_change() {
        let mut crews = Crews::default();
        let entry = team(&[7, 8, 9]);
        let every = ms(600_000);
        assert_eq!(
            crews.planned(0, &entry, every),
            Some(PlannedChange {
                at: ms(600_000),
                driver: 8,
            })
        );
        crews.change(
            0,
            DriverChange {
                at: ms(650_000),
                lap: 40,
                driver: 9,
            },
        );
        assert_eq!(
            crews.planned(0, &entry, every),
            Some(PlannedChange {
                at: ms(1_250_000),
                driver: 7,
            })
        );
        assert_eq!(crews.planned(1, &team(&[7]), every), None);
        assert_eq!(crews.planned(1, &LaneEntry::default(), every), None);
    }

    #[test]
    fn a_notice_is_given_once() {
        let mut crews = Crews::default();
        assert!(crews.first(Notice::Warning, 0, ms(600_000)));
        assert!(!crews.first(Notice::Warning, 0, ms(600_000)));
        assert!(crews.first(Notice::Due, 0, ms(600_000)));
        assert!(crews.first(Notice::Warning, 1, ms(600_000)));
        assert!(crews.first(Notice::Warning, 0, ms(1_200_000)));
        crews.reset();
        assert!(crews.first(Notice::Warning, 0, ms(600_000)));
    }

    #[test]
    fn driving_times_add_up_the_stints_of_each_driver() {
        let mut crews = Crews::default();
        let entry = team(&[7, 8, 9]);
        assert_eq!(
            crews.driving_times(0, &entry, ms(100_000)),
            [(7, ms(100_000)), (8, ms(0)), (9, ms(0))]
        );
        assert_eq!(crews.stint_start(0), ms(0));
        for (at, driver) in [(30_000, 8), (50_000, 7), (90_000, 8)] {
            crews.change(
                0,
                DriverChange {
                    at: ms(at),
                    lap: 1,
                    driver,
                },
            );
        }
        assert_eq!(crews.stint_start(0), ms(90_000));
        assert_eq!(
            crews.driving_times(0, &entry, ms(100_000)),
            [(7, ms(70_000)), (8, ms(30_000)), (9, ms(0))]
        );
        // A change after the end does not count.
        assert_eq!(
            crews.driving_times(0, &entry, ms(80_000)),
            [(7, ms(60_000)), (8, ms(20_000)), (9, ms(0))]
        );
    }

    #[test]
    fn a_lane_is_without_power_until_its_cut_ends() {
        let mut crews = Crews::default();
        crews.cut(1, ms(15_000));
        assert!(crews.is_cut(1, ms(10_000)));
        assert!(!crews.is_cut(1, ms(15_000)));
        assert!(!crews.is_cut(0, ms(10_000)));
        crews.cut(1, ms(20_000));
        assert!(crews.is_cut(1, ms(17_000)));
        crews.reset();
        assert!(!crews.is_cut(1, ms(17_000)));
    }

    #[test]
    fn a_lap_belongs_to_whoever_completed_it() {
        let mut crews = Crews::default();
        crews.change(
            0,
            DriverChange {
                at: ms(5_000),
                lap: 2,
                driver: 8,
            },
        );
        crews.change(
            0,
            DriverChange {
                at: ms(9_000),
                lap: 3,
                driver: 7,
            },
        );
        assert_eq!(
            crews.lap_drivers(0, Some(7), &[ms(4_000), ms(8_000), ms(9_500)]),
            [7, 8, 7]
        );
    }

    #[test]
    fn a_team_lane_shows_the_driver_at_the_controller() {
        let mut crews = Crews::default();
        let entry = LaneEntry {
            driver: Some(driver(7)),
            car: None,
            team: Some(TeamRef {
                id: None,
                name: "Team".into(),
                short_name: "TEA".into(),
                spoken_name: None,
            }),
            drivers: vec![driver(7), driver(8)],
        };
        crews.change(
            0,
            DriverChange {
                at: ms(1_000),
                lap: 1,
                driver: 8,
            },
        );
        let shown = crews.applied(&[entry.clone(), LaneEntry::default()]);
        assert_eq!(shown[0].driver, Some(driver(8)));
        assert_eq!(shown[1], LaneEntry::default());
        assert_eq!(team_driver(&entry, 8), Some(&driver(8)));
        assert_eq!(team_driver(&entry, 9), None);
    }
}
