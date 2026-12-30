//! Who takes part in a qualifying.
//!
//! The core's [`Qualifying`] numbers its participants and knows who drives
//! on which track lane in which run ([`Qualifying::seats`]). [`Qualifiers`]
//! says who such a number is: the entry (driver, car and team), and the
//! standings row, by which the snapshot, race events, commands, the
//! journal, the event log and the measured times name them.
//!
//! There are two ways to name them:
//!
//! - **By their lane** ([`Qualifiers::of_lanes`]), when everyone has a lane
//!   of their own and drives once: the row is the lane whose driver they
//!   are, whatever lane they drive on, for the whole qualifying.
//! - **By run** ([`Qualifiers::in_turn`]), when there are more of them than
//!   lanes or everyone drives on every lane: like a heat of a race in
//!   heats, each run has rows of its own, the track lanes, and what belongs
//!   to a run is kept with its number as with that of a heat.
//!
//! So there are three numbers that must not be taken for each other: the
//! participant, their standings row, and the track lane they drive on in a
//! run.

use slotpilot_core::{
    Drive, GroupSeeding, LaneRotation, ParticipantId, Qualifying, QualifyingFormat, group_heats,
    rotation_heats,
};
use slotpilot_store::QualifyingStyle;

use crate::protocol::LaneEntry;

/// The participants of a qualifying, by their number.
#[derive(Debug, Clone, Default)]
pub struct Qualifiers {
    everyone: Vec<Qualifier>,
    by_run: bool,
}

#[derive(Debug, Clone)]
struct Qualifier {
    /// The lane whose driver they are; by run their place in the order.
    row: usize,
    entry: LaneEntry,
}

/// Where a participant stands in the standings: in which run, if those are
/// by run, and in which row.
pub type Place = (Option<usize>, usize);

impl Qualifiers {
    /// The drivers `entries` have on the `lanes` lanes of the track, in lane
    /// order; without any driver every lane, as whoever drives there.
    pub fn of_lanes(entries: &[LaneEntry], lanes: usize) -> Self {
        let on = |row: usize| Qualifier {
            row,
            entry: entries.get(row).cloned().unwrap_or_default(),
        };
        let driven: Vec<Qualifier> = (0..lanes)
            .map(on)
            .filter(|qualifier| qualifier.entry.driver.is_some())
            .collect();
        let everyone = if driven.is_empty() {
            (0..lanes).map(on).collect()
        } else {
            driven
        };
        Self {
            everyone,
            by_run: false,
        }
    }

    /// The drivers of the list `entries`, who take turns on the lanes in
    /// this order.
    pub fn in_turn(entries: Vec<LaneEntry>) -> Self {
        let everyone = entries.into_iter().enumerate();
        Self {
            everyone: everyone
                .map(|(row, entry)| Qualifier { row, entry })
                .collect(),
            by_run: true,
        }
    }

    /// Whether each run has standings rows of its own, see the module.
    pub fn by_run(&self) -> bool {
        self.by_run
    }

    /// Who drives where and when as `style` says, on a track of `lanes`
    /// lanes: everyone at once on the lane whose driver they are, in groups
    /// as in a race in heats, or one after another.
    pub fn format(&self, style: QualifyingStyle, lanes: usize) -> QualifyingFormat {
        let everyone: Vec<ParticipantId> = (0..self.everyone.len()).map(number).collect();
        let on: Vec<usize> = (0..lanes).collect();
        match style {
            QualifyingStyle::OneAtATime { lane } => QualifyingFormat::OneAtATime {
                lane,
                order: everyone,
            },
            QualifyingStyle::Simultaneous if self.by_run => QualifyingFormat::Groups {
                runs: group_heats(&everyone, &on, GroupSeeding::Consecutive, None),
            },
            QualifyingStyle::EveryLane if self.by_run => QualifyingFormat::Groups {
                runs: rotation_heats(&everyone, &on, LaneRotation::Sequential),
            },
            // Without drivers to take turns, every lane drives once.
            QualifyingStyle::Simultaneous | QualifyingStyle::EveryLane => {
                QualifyingFormat::Simultaneous {
                    lanes: on.into_iter().map(|lane| self.of_row(lane)).collect(),
                }
            }
        }
    }

    /// Everyone's entry, by participant.
    pub fn entries(&self) -> impl Iterator<Item = &LaneEntry> {
        self.everyone.iter().map(|qualifier| &qualifier.entry)
    }

    /// Who `participant` is.
    pub fn entry(&self, participant: ParticipantId) -> Option<&LaneEntry> {
        self.everyone
            .get(participant.0 as usize)
            .map(|qualifier| &qualifier.entry)
    }

    /// The driver of `participant`, by id.
    pub fn driver(&self, participant: ParticipantId) -> Option<i64> {
        self.entry(participant)?
            .driver
            .as_ref()
            .map(|driver| driver.id)
    }

    fn of_row(&self, row: usize) -> Option<ParticipantId> {
        self.everyone
            .iter()
            .position(|qualifier| qualifier.row == row)
            .map(number)
    }

    /// Where the participant of `drive` stands.
    pub fn place(&self, drive: Drive) -> Place {
        if self.by_run {
            return (Some(drive.run), drive.lane);
        }
        let index = drive.participant.0 as usize;
        let row = self
            .everyone
            .get(index)
            .map_or(index, |qualifier| qualifier.row);
        (None, row)
    }

    /// Who stands at `place` of `qualifying`, and in which run of theirs;
    /// by run without one, in the run under way or driven last, else the
    /// first. Named by their lane, they drive in one run.
    pub fn at(&self, qualifying: &Qualifying, (run, row): Place) -> Option<Drive> {
        if self.by_run {
            let run = run
                .or(qualifying.latest_run())
                .or(qualifying.current_run())?;
            let seats = qualifying.seats(run);
            let seat = seats.iter().find(|seat| seat.lane == row)?;
            return Some(Drive {
                participant: seat.participant,
                run,
                lane: seat.lane,
            });
        }
        qualifying.drives(self.of_row(row)?).into_iter().next()
    }

    /// Who the participant at `place` of `qualifying` is.
    pub fn entry_at(&self, qualifying: &Qualifying, place: Place) -> Option<&LaneEntry> {
        self.entry(self.at(qualifying, place)?.participant)
    }

    /// The standings row of who drives on track lane `lane` in run `run` of
    /// `qualifying`; `None` if nobody does or there is no such run.
    pub fn row_on(
        &self,
        qualifying: &Qualifying,
        run: Option<usize>,
        lane: usize,
    ) -> Option<usize> {
        let run = run?;
        let seats = qualifying.seats(run);
        let seat = seats.iter().find(|seat| seat.lane == lane)?;
        let drive = Drive {
            participant: seat.participant,
            run,
            lane,
        };
        Some(self.place(drive).1)
    }

    /// The standings row of `participant` as race events name it: by run
    /// that in the run under way or driven last, `None` if they are not in
    /// it.
    pub fn row_now(&self, qualifying: &Qualifying, participant: ParticipantId) -> Option<usize> {
        let mut drives = qualifying.drives(participant).into_iter();
        let drive = if self.by_run {
            drives.find(|drive| Some(drive.run) == qualifying.latest_run())
        } else {
            drives.next()
        };
        Some(self.place(drive?).1)
    }
}

fn number(index: usize) -> ParticipantId {
    ParticipantId(index as u32)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use slotpilot_core::{
        FirstPass, LaneSettings, PauseRules, QualifyingLength, QualifyingRules, RaceClockOnPause,
        RunningLapOnPause, Timestamp, TrackSettings,
    };

    use super::*;
    use crate::protocol::DriverRef;

    const FIRST: ParticipantId = ParticipantId(0);
    const SECOND: ParticipantId = ParticipantId(1);

    fn driver(id: i64) -> LaneEntry {
        LaneEntry {
            driver: Some(DriverRef::named(id, "Driver", "DRV")),
            ..LaneEntry::default()
        }
    }

    /// One lap for everyone of `qualifiers` as `style` says.
    fn plan(qualifiers: &Qualifiers, style: QualifyingStyle, lanes: usize) -> Qualifying {
        let track = TrackSettings {
            first_pass: FirstPass::CompletesLap,
            lanes: vec![LaneSettings::new(Duration::from_secs(1)); lanes],
        };
        let rules = QualifyingRules {
            length: QualifyingLength::Laps(1),
            pause: PauseRules {
                running_lap: RunningLapOnPause::Restart,
                race_clock: RaceClockOnPause::Stops,
            },
        };
        Qualifying::new(track, rules, qualifiers.format(style, lanes)).unwrap()
    }

    /// The drivers of each run of `q`, by lane.
    fn drivers(qualifiers: &Qualifiers, q: &Qualifying) -> Vec<Vec<i64>> {
        (0..q.run_count())
            .map(|run| {
                let mut seats = q.seats(run);
                seats.sort_by_key(|seat| seat.lane);
                let of = |seat: &slotpilot_core::Seat| qualifiers.driver(seat.participant);
                seats.iter().filter_map(of).collect()
            })
            .collect()
    }

    /// Four lanes, of which 1 and 3 have the drivers 11 and 13.
    fn two_of_four() -> Qualifiers {
        let nobody = LaneEntry::default();
        Qualifiers::of_lanes(&[nobody.clone(), driver(11), nobody, driver(13)], 4)
    }

    #[test]
    fn only_lanes_with_a_driver_take_part_named_by_their_lane() {
        let qualifiers = two_of_four();
        assert_eq!(qualifiers.entries().count(), 2);
        assert_eq!(qualifiers.driver(SECOND), Some(13));
        assert_eq!(qualifiers.of_row(3), Some(SECOND));
        assert_eq!(qualifiers.of_row(0), None);
        let q = plan(&qualifiers, QualifyingStyle::Simultaneous, 4);
        let rows = [FIRST, SECOND].map(|who| qualifiers.row_now(&q, who));
        assert_eq!(rows, [Some(1), Some(3)]);
        assert!(qualifiers.entry_at(&q, (None, 2)).is_none());
        let of_row = qualifiers.entry_at(&q, (None, 1)).unwrap();
        assert_eq!(of_row.driver.as_ref().unwrap().id, 11);
    }

    #[test]
    fn without_any_driver_every_lane_takes_part() {
        let qualifiers = Qualifiers::of_lanes(&[], 3);
        assert_eq!(qualifiers.of_row(2), Some(ParticipantId(2)));
        assert_eq!(qualifiers.driver(FIRST), None);
        assert_eq!(qualifiers.entry(FIRST), Some(&LaneEntry::default()));
        assert_eq!(qualifiers.of_row(3), None);
    }

    #[test]
    fn who_drives_on_a_lane_goes_by_the_run() {
        let qualifiers = two_of_four();
        let row = |q: &Qualifying, run, lane| qualifiers.row_on(q, run, lane);

        let at_once = plan(&qualifiers, QualifyingStyle::Simultaneous, 4);
        assert_eq!(row(&at_once, Some(0), 3), Some(3));
        assert_eq!(row(&at_once, Some(0), 2), None);

        let mut in_turn = plan(&qualifiers, QualifyingStyle::OneAtATime { lane: 2 }, 4);
        assert_eq!(row(&in_turn, Some(0), 2), Some(1));
        assert_eq!(row(&in_turn, Some(1), 2), Some(3));
        assert_eq!(row(&in_turn, Some(1), 3), None);
        assert_eq!(row(&in_turn, None, 2), None);
        in_turn.start_run(Timestamp::from_millis(0)).unwrap();
        in_turn.record(2, Timestamp::from_millis(4_000));
        assert_eq!(row(&in_turn, in_turn.latest_run(), 2), Some(1));
        assert_eq!(row(&in_turn, in_turn.current_run(), 2), Some(3));
    }

    #[test]
    fn more_drivers_than_lanes_go_in_groups_as_even_as_possible() {
        let nine = Qualifiers::in_turn((1..=9).map(driver).collect());
        let q = plan(&nine, QualifyingStyle::Simultaneous, 4);
        assert_eq!(
            drivers(&nine, &q),
            [vec![1, 2, 3], vec![4, 5, 6], vec![7, 8, 9]]
        );
        let q = plan(&nine, QualifyingStyle::EveryLane, 4);
        assert_eq!(q.run_count(), 9);
        let drives = |who: u32| q.drives(ParticipantId(who));
        assert!((0..9).all(|who| {
            let mut lanes: Vec<_> = drives(who).iter().map(|drive| drive.lane).collect();
            lanes.sort_unstable();
            lanes == [0, 1, 2, 3]
        }));
        let q = plan(&nine, QualifyingStyle::OneAtATime { lane: 3 }, 4);
        assert_eq!((q.run_count(), q.seats(8)[0].lane), (9, 3));
    }

    #[test]
    fn in_turn_the_rows_are_the_lanes_of_each_run() {
        let four = Qualifiers::in_turn((1..=4).map(driver).collect());
        let mut q = plan(&four, QualifyingStyle::Simultaneous, 2);
        let driver = |q: &Qualifying, place| {
            let entry = four.entry_at(q, place)?;
            entry.driver.as_ref().map(|driver| driver.id)
        };
        // Without a run: the first, then that under way or driven last.
        assert_eq!(driver(&q, (None, 1)), Some(2));
        assert_eq!(driver(&q, (Some(1), 1)), Some(4));
        assert_eq!(four.row_now(&q, FIRST), None);
        q.start_run(Timestamp::from_millis(0)).unwrap();
        q.end_run(Timestamp::from_millis(1_000)).unwrap();
        assert_eq!(driver(&q, (None, 1)), Some(2));
        assert_eq!(four.row_now(&q, SECOND), Some(1));
        assert_eq!(four.row_now(&q, ParticipantId(2)), None);
        q.start_run(Timestamp::from_millis(2_000)).unwrap();
        assert_eq!(driver(&q, (None, 1)), Some(4));
        assert_eq!(four.row_on(&q, Some(1), 0), Some(0));
        let drive = four.at(&q, (Some(0), 1)).unwrap();
        assert_eq!(four.place(drive), (Some(0), 1));
    }
}
