//! Reaction times of the run under way: how long each driver took from the
//! green to their first pass at start/finish or a timing point.
//!
//! Only starts through a start mode of the start lights count (a race, a
//! heat, a qualifying run, a mini race), never a resume. The session tells
//! [`ReactionTimes::start`] who takes part in such a start and when each
//! got the green, feeds it every pass and timing point of the run, and asks
//! [`ReactionTimes::best_start_due`] when to announce the best start.
//! Everything comes from the journaled start command and passes, so a
//! replay of the journal rebuilds it.
//!
//! Reactions are kept by whoever drove, as sector times are (see
//! [`crate::lap_timing::Driver`]): a race in heats keeps each heat's, a
//! qualifying one at a time each participant's run.

use std::collections::HashMap;
use std::time::Duration;

use slotpilot_core::{Reactions, Timestamp};

use crate::lap_timing::Driver;

/// How long after the last green of a start its best start is announced
/// at the latest, if not every driver reacted before.
pub const BEST_START_AFTER: Duration = Duration::from_secs(10);

/// A driver's reaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reaction {
    /// From the green to the first pass.
    pub time: Duration,
    /// The race clock (of the run, the heat or the qualifying run) of the
    /// pass that ended it, in ms.
    pub clock_ms: u64,
}

/// The reaction times of the run under way.
#[derive(Debug, Default)]
pub struct ReactionTimes {
    /// The latest start through a start mode.
    start: Option<Start>,
    /// Every reaction of the run.
    reactions: HashMap<Driver, Reaction>,
}

/// One start through a start mode.
#[derive(Debug)]
struct Start {
    /// By track lane.
    tracker: Reactions,
    /// Who takes part, by track lane; `None` for a lane that does not.
    drivers: Vec<Option<Driver>>,
    /// The last green given.
    last_green: Timestamp,
    /// Whether its best start was announced (or is no longer due).
    announced: bool,
    /// Whether a pause ended it: whoever had not reacted then has no
    /// reaction.
    closed: bool,
}

impl ReactionTimes {
    /// Forgets everything: a new run begins.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// A start through a start mode on a track of `lanes` lanes: each of
    /// `greens` (track lane, who drives there, their green) takes part. A
    /// pursuit start may give each lane a green of its own. Any start
    /// before is over: its best start, if not announced yet, is no more.
    pub fn start(
        &mut self,
        lanes: usize,
        greens: impl IntoIterator<Item = (usize, Driver, Timestamp)>,
    ) {
        let mut tracker = Reactions::new(lanes);
        let mut drivers = vec![None; lanes];
        let mut last_green = None;
        for (lane, driver, green) in greens {
            if lane >= lanes {
                continue;
            }
            tracker.go(lane, green);
            drivers[lane] = Some(driver);
            last_green = last_green.max(Some(green));
        }
        self.start = last_green.map(|last_green| Start {
            tracker,
            drivers,
            last_green,
            announced: false,
            closed: false,
        });
    }

    /// A pass at start/finish or a timing point on track lane `lane` at
    /// `at`. Returns who reacted with it and their reaction time, if this
    /// pass ended a reaction; the caller then keeps it with [`Self::keep`].
    pub fn pass(&mut self, lane: usize, at: Timestamp) -> Option<(Driver, Duration)> {
        let start = self.start.as_mut().filter(|start| !start.closed)?;
        let driver = (*start.drivers.get(lane)?)?;
        let time = start.tracker.pass(lane, at)?;
        Some((driver, time))
    }

    /// The run paused: drivers of the latest start who have not reacted
    /// yet get no reaction. Its best start is still announced when due.
    pub fn close(&mut self) {
        if let Some(start) = &mut self.start {
            start.closed = true;
        }
    }

    /// Keeps the reaction of `driver`.
    pub fn keep(&mut self, driver: Driver, reaction: Reaction) {
        self.reactions.insert(driver, reaction);
    }

    /// The reaction of `driver`, if they reacted in the run.
    pub fn of(&self, driver: Driver) -> Option<Reaction> {
        self.reactions.get(&driver).copied()
    }

    /// Whether `driver` takes part in the latest start.
    pub fn in_latest_start(&self, driver: Driver) -> bool {
        self.start
            .as_ref()
            .is_some_and(|start| start.drivers.contains(&Some(driver)))
    }

    /// The best start of the latest start, once due at `now`: when every
    /// driver taking part reacted, or [`BEST_START_AFTER`] after the last
    /// green. Once per start: `Some` the first time it is due, then
    /// `None`. It holds who reacted fastest and how fast (`None` if nobody
    /// reacted); of several on exactly the same time, the one on the first
    /// track lane.
    pub fn best_start_due(&mut self, now: Timestamp) -> Option<Option<(Driver, Duration)>> {
        let start = self.start.as_mut().filter(|start| !start.announced)?;
        let taking_part = (0..start.drivers.len()).filter(|&lane| start.drivers[lane].is_some());
        let complete = start.tracker.complete(taking_part);
        let late = now
            .since(start.last_green)
            .is_some_and(|since| since >= BEST_START_AFTER);
        if !complete && !late {
            return None;
        }
        start.announced = true;
        let best = start.tracker.best().and_then(|(lanes, time)| {
            let driver = (*start.drivers.get(*lanes.first()?)?)?;
            Some((driver, time))
        });
        Some(best)
    }

    /// The best start of the latest start is no longer announced, e.g. as
    /// it was before a crash.
    pub fn settle(&mut self) {
        if let Some(start) = &mut self.start {
            start.announced = true;
        }
    }

    /// Forgets the reactions of heat `heat`, which is driven again.
    pub fn drop_heat(&mut self, heat: usize) {
        self.reactions.retain(|(h, _), _| *h != Some(heat));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn a_pass_after_the_green_is_the_reaction_of_who_drives_there() {
        let mut times = ReactionTimes::default();
        times.start(2, [(0, (None, 0), at(1_000)), (1, (None, 1), at(1_000))]);
        assert_eq!(times.pass(1, at(1_420)), Some(((None, 1), ms(420))));
        // Only the first.
        assert_eq!(times.pass(1, at(5_000)), None);
        times.keep(
            (None, 1),
            Reaction {
                time: ms(420),
                clock_ms: 420,
            },
        );
        assert_eq!(times.of((None, 1)).map(|r| r.time), Some(ms(420)));
        assert_eq!(times.of((None, 0)), None);
    }

    #[test]
    fn lanes_not_taking_part_and_passes_without_a_start_react_not() {
        let mut times = ReactionTimes::default();
        assert_eq!(times.pass(0, at(1_000)), None);
        // In a qualifying run on lane 1 only, participant 3 drives there.
        times.start(2, [(1, (None, 3), at(1_000))]);
        assert_eq!(times.pass(0, at(1_300)), None);
        assert_eq!(times.pass(1, at(1_300)), Some(((None, 3), ms(300))));
        assert!(times.in_latest_start((None, 3)));
        assert!(!times.in_latest_start((None, 0)));
    }

    #[test]
    fn the_best_start_is_due_once_everyone_reacted() {
        let mut times = ReactionTimes::default();
        times.start(3, [(0, (None, 0), at(0)), (2, (None, 2), at(0))]);
        times.pass(2, at(500));
        assert_eq!(times.best_start_due(at(500)), None);
        times.pass(0, at(400));
        assert_eq!(
            times.best_start_due(at(600)),
            Some(Some(((None, 0), ms(400))))
        );
        assert_eq!(times.best_start_due(at(20_000)), None);
    }

    #[test]
    fn the_best_start_is_due_ten_seconds_after_the_last_green_at_the_latest() {
        let mut times = ReactionTimes::default();
        times.start(2, [(0, (None, 0), at(1_000)), (1, (None, 1), at(3_000))]);
        times.pass(1, at(3_700));
        assert_eq!(times.best_start_due(at(12_999)), None);
        assert_eq!(
            times.best_start_due(at(13_000)),
            Some(Some(((None, 1), ms(700))))
        );
        // Nobody reacted: due all the same, with nobody to name.
        times.start(2, [(0, (None, 0), at(20_000))]);
        assert_eq!(times.best_start_due(at(30_000)), Some(None));
    }

    #[test]
    fn of_a_tie_the_first_track_lane_has_the_best_start() {
        let mut times = ReactionTimes::default();
        times.start(
            3,
            [
                (0, (Some(1), 0), at(0)),
                (1, (Some(1), 1), at(0)),
                (2, (Some(1), 2), at(0)),
            ],
        );
        times.pass(2, at(300));
        times.pass(1, at(300));
        times.pass(0, at(350));
        assert_eq!(
            times.best_start_due(at(400)),
            Some(Some(((Some(1), 1), ms(300))))
        );
    }

    #[test]
    fn a_pause_ends_the_reactions_of_the_start() {
        let mut times = ReactionTimes::default();
        times.start(2, [(0, (None, 0), at(0)), (1, (None, 1), at(0))]);
        times.pass(0, at(300));
        times.close();
        assert_eq!(times.pass(1, at(6_000)), None);
        // Announced when due all the same.
        assert_eq!(times.best_start_due(at(5_000)), None);
        assert_eq!(
            times.best_start_due(at(10_000)),
            Some(Some(((None, 0), ms(300))))
        );
    }

    #[test]
    fn a_settled_start_is_not_announced() {
        let mut times = ReactionTimes::default();
        times.start(1, [(0, (None, 0), at(0))]);
        times.settle();
        times.pass(0, at(300));
        assert_eq!(times.best_start_due(at(400)), None);
    }

    #[test]
    fn a_heat_driven_again_forgets_its_reactions() {
        let mut times = ReactionTimes::default();
        let reaction = Reaction {
            time: ms(300),
            clock_ms: 300,
        };
        times.keep((Some(0), 0), reaction);
        times.keep((Some(1), 0), reaction);
        times.drop_heat(1);
        assert_eq!(times.of((Some(0), 0)), Some(reaction));
        assert_eq!(times.of((Some(1), 0)), None);
        times.reset();
        assert_eq!(times.of((Some(0), 0)), None);
    }
}
