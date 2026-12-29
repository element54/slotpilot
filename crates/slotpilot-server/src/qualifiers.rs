//! Who takes part in a qualifying.
//!
//! The core's [`Qualifying`] numbers its participants and knows who drives
//! on which track lane in which run ([`Qualifying::seats`]). [`Qualifiers`]
//! says who such a number is: the entry (driver, car and team), and the
//! standings row, by which the snapshot, race events, commands, the
//! journal, the event log and the measured times name them. Today that is
//! the lane whose driver they are, whatever lane they drive on.
//!
//! So there are three numbers that must not be taken for each other: the
//! participant, their standings row, and the track lane they drive on in a
//! run.

use slotpilot_core::{ParticipantId, Qualifying, QualifyingFormat};
use slotpilot_store::QualifyingStyle;

use crate::protocol::LaneEntry;

/// The participants of a qualifying, by their number.
#[derive(Debug, Clone, Default)]
pub struct Qualifiers(Vec<Qualifier>);

#[derive(Debug, Clone)]
struct Qualifier {
    row: usize,
    entry: LaneEntry,
}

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
        if driven.is_empty() {
            return Self((0..lanes).map(on).collect());
        }
        Self(driven)
    }

    /// Who drives where and when as `style` says, on a track of `lanes`
    /// lanes: everyone at once on the lane whose driver they are, or one
    /// after another.
    pub fn format(&self, style: QualifyingStyle, lanes: usize) -> QualifyingFormat {
        match style {
            QualifyingStyle::Simultaneous | QualifyingStyle::EveryLane => {
                QualifyingFormat::Simultaneous {
                    lanes: (0..lanes).map(|lane| self.participant(lane)).collect(),
                }
            }
            QualifyingStyle::OneAtATime { lane } => QualifyingFormat::OneAtATime {
                lane,
                order: (0..self.0.len()).map(number).collect(),
            },
        }
    }

    /// Everyone's entry, by participant.
    pub fn entries(&self) -> impl Iterator<Item = &LaneEntry> {
        self.0.iter().map(|qualifier| &qualifier.entry)
    }

    /// The standings row of `participant`.
    pub fn row(&self, participant: ParticipantId) -> usize {
        let index = participant.0 as usize;
        self.0.get(index).map_or(index, |qualifier| qualifier.row)
    }

    /// Who `participant` is.
    pub fn entry(&self, participant: ParticipantId) -> Option<&LaneEntry> {
        self.0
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

    /// The participant of standings row `row`.
    pub fn participant(&self, row: usize) -> Option<ParticipantId> {
        self.0
            .iter()
            .position(|qualifier| qualifier.row == row)
            .map(number)
    }

    /// Who the participant of standings row `row` is.
    pub fn entry_of_row(&self, row: usize) -> Option<&LaneEntry> {
        self.entry(self.participant(row)?)
    }

    /// The standings row of who drives on track lane `lane` in run `run` of
    /// `qualifying`; `None` if nobody does or there is no such run.
    pub fn row_on(
        &self,
        qualifying: &Qualifying,
        run: Option<usize>,
        lane: usize,
    ) -> Option<usize> {
        qualifying
            .seats(run?)
            .iter()
            .find(|seat| seat.lane == lane)
            .map(|seat| self.row(seat.participant))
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

    /// Four lanes, of which 1 and 3 have the drivers 11 and 13.
    fn two_of_four() -> Qualifiers {
        let driver = |id| LaneEntry {
            driver: Some(DriverRef::named(id, "Driver", "DRV")),
            ..LaneEntry::default()
        };
        let nobody = LaneEntry::default();
        Qualifiers::of_lanes(&[nobody.clone(), driver(11), nobody, driver(13)], 4)
    }

    #[test]
    fn only_lanes_with_a_driver_take_part_named_by_their_lane() {
        let qualifiers = two_of_four();
        assert_eq!(qualifiers.entries().count(), 2);
        assert_eq!((qualifiers.row(FIRST), qualifiers.row(SECOND)), (1, 3));
        assert_eq!(qualifiers.driver(SECOND), Some(13));
        assert_eq!(qualifiers.participant(3), Some(SECOND));
        assert_eq!(qualifiers.participant(0), None);
        assert!(qualifiers.entry_of_row(2).is_none());
        let of_row = qualifiers.entry_of_row(1).unwrap();
        assert_eq!(of_row.driver.as_ref().unwrap().id, 11);
    }

    #[test]
    fn without_any_driver_every_lane_takes_part() {
        let qualifiers = Qualifiers::of_lanes(&[], 3);
        assert_eq!(qualifiers.participant(2), Some(ParticipantId(2)));
        assert_eq!(qualifiers.driver(FIRST), None);
        assert_eq!(qualifiers.entry(FIRST), Some(&LaneEntry::default()));
        assert_eq!(qualifiers.participant(3), None);
    }

    #[test]
    fn who_drives_on_a_lane_goes_by_the_run() {
        let qualifiers = two_of_four();
        let plan = |style| {
            let track = TrackSettings {
                first_pass: FirstPass::CompletesLap,
                lanes: vec![LaneSettings::new(Duration::from_secs(1)); 4],
            };
            let rules = QualifyingRules {
                length: QualifyingLength::Laps(1),
                pause: PauseRules {
                    running_lap: RunningLapOnPause::Restart,
                    race_clock: RaceClockOnPause::Stops,
                },
            };
            Qualifying::new(track, rules, qualifiers.format(style, 4)).unwrap()
        };
        let row = |q: &Qualifying, run, lane| qualifiers.row_on(q, run, lane);

        let at_once = plan(QualifyingStyle::Simultaneous);
        assert_eq!(row(&at_once, Some(0), 3), Some(3));
        assert_eq!(row(&at_once, Some(0), 2), None);

        let mut in_turn = plan(QualifyingStyle::OneAtATime { lane: 2 });
        assert_eq!(row(&in_turn, Some(0), 2), Some(1));
        assert_eq!(row(&in_turn, Some(1), 2), Some(3));
        assert_eq!(row(&in_turn, Some(1), 3), None);
        assert_eq!(row(&in_turn, None, 2), None);
        in_turn.start_run(Timestamp::from_millis(0)).unwrap();
        in_turn.record(2, Timestamp::from_millis(4_000));
        assert_eq!(row(&in_turn, in_turn.latest_run(), 2), Some(1));
        assert_eq!(row(&in_turn, in_turn.current_run(), 2), Some(3));
    }
}
