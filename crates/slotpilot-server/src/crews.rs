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

/// The driver changes of a run, by lane (counting from 0).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Crews {
    changes: Vec<Vec<DriverChange>>,
}

impl Crews {
    /// Forgets every change, for a new run.
    pub fn reset(&mut self) {
        self.changes.clear();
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
