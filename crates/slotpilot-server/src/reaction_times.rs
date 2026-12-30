//! Reaction times of the run under way: how long each driver took from the
//! green to their first pass at start/finish or a timing point.
//!
//! Only starts through a start mode of the start lights count (a race, a
//! heat, a qualifying run, a mini race), never a resume. The session tells
//! [`ReactionTimes::start`] who takes part in such a start and when each
//! got the green (in a pursuit start a lane's own green comes later, through
//! [`ReactionTimes::go`]), feeds it every pass and timing point of the run,
//! and asks [`ReactionTimes::best_start_due`] when to announce the best
//! start.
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
    /// The lanes taking part whose own green is still to come.
    waiting: Vec<bool>,
    /// The lanes a pause closed: whoever had not reacted then has no
    /// reaction.
    closed: Vec<bool>,
    /// The last green given; `None` while every lane waits for its own.
    last_green: Option<Timestamp>,
    /// Whether its best start was announced (or is no longer due).
    announced: bool,
}

impl ReactionTimes {
    /// Forgets everything: a new run begins.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// A start through a start mode on a track of `lanes` lanes: each of
    /// `greens` (track lane, who drives there, their green) takes part. In
    /// a pursuit start a lane's own green may come later (`None`): it
    /// waits for [`Self::go`]. Any start before is over: its best start,
    /// if not announced yet, is no more.
    pub fn start(
        &mut self,
        lanes: usize,
        greens: impl IntoIterator<Item = (usize, Driver, Option<Timestamp>)>,
    ) {
        let mut start = Start {
            tracker: Reactions::new(lanes),
            drivers: vec![None; lanes],
            waiting: vec![false; lanes],
            closed: vec![false; lanes],
            last_green: None,
            announced: false,
        };
        for (lane, driver, green) in greens {
            if lane >= lanes {
                continue;
            }
            start.drivers[lane] = Some(driver);
            match green {
                Some(green) => {
                    start.tracker.go(lane, green);
                    start.last_green = start.last_green.max(Some(green));
                }
                None => start.waiting[lane] = true,
            }
        }
        self.start = start.drivers.iter().any(Option::is_some).then_some(start);
    }

    /// The own green of track lane `lane`, which waited for it in the
    /// latest start, came at `at`: its reaction counts from there, also
    /// after a pause before it. Nothing for any other lane.
    pub fn go(&mut self, lane: usize, at: Timestamp) {
        let Some(start) = &mut self.start else {
            return;
        };
        if !start.waiting.get(lane).copied().unwrap_or(false) {
            return;
        }
        start.waiting[lane] = false;
        start.tracker.go(lane, at);
        start.last_green = start.last_green.max(Some(at));
    }

    /// A pass at start/finish or a timing point on track lane `lane` at
    /// `at`. Returns who reacted with it and their reaction time, if this
    /// pass ended a reaction; the caller then keeps it with [`Self::keep`].
    pub fn pass(&mut self, lane: usize, at: Timestamp) -> Option<(Driver, Duration)> {
        let start = self.start.as_mut()?;
        if start.closed.get(lane).copied().unwrap_or(true) {
            return None;
        }
        let driver = (*start.drivers.get(lane)?)?;
        let time = start.tracker.pass(lane, at)?;
        Some((driver, time))
    }

    /// The run paused: drivers of the latest start who had their green
    /// and have not reacted yet get no reaction. A lane still waiting for
    /// its own green reacts from it once it comes. Its best start is still
    /// announced when due.
    pub fn close(&mut self) {
        if let Some(start) = &mut self.start {
            for (closed, waiting) in start.closed.iter_mut().zip(&start.waiting) {
                *closed |= !waiting;
            }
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
    /// green; never while a lane still waits for its own green. Once per
    /// start: `Some` the first time it is due, then `None`. It holds who
    /// reacted fastest and how fast (`None` if nobody reacted); of several
    /// on exactly the same time, the one on the first track lane.
    pub fn best_start_due(&mut self, now: Timestamp) -> Option<Option<(Driver, Duration)>> {
        let start = self.start.as_mut().filter(|start| !start.announced)?;
        if start.waiting.contains(&true) {
            return None;
        }
        let taking_part = (0..start.drivers.len()).filter(|&lane| start.drivers[lane].is_some());
        let complete = start.tracker.complete(taking_part);
        let late = start
            .last_green
            .and_then(|last| now.since(last))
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

    /// Forgets the reactions of the drivers `gone`, who drive again.
    pub fn drop(&mut self, gone: impl Fn(Driver) -> bool) {
        self.reactions.retain(|driver, _| !gone(*driver));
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
        times.start(
            2,
            [
                (0, (None, 0), Some(at(1_000))),
                (1, (None, 1), Some(at(1_000))),
            ],
        );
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
        times.start(2, [(1, (None, 3), Some(at(1_000)))]);
        assert_eq!(times.pass(0, at(1_300)), None);
        assert_eq!(times.pass(1, at(1_300)), Some(((None, 3), ms(300))));
        assert!(times.in_latest_start((None, 3)));
        assert!(!times.in_latest_start((None, 0)));
    }

    #[test]
    fn the_best_start_is_due_once_everyone_reacted() {
        let mut times = ReactionTimes::default();
        times.start(
            3,
            [(0, (None, 0), Some(at(0))), (2, (None, 2), Some(at(0)))],
        );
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
        times.start(
            2,
            [
                (0, (None, 0), Some(at(1_000))),
                (1, (None, 1), Some(at(3_000))),
            ],
        );
        times.pass(1, at(3_700));
        assert_eq!(times.best_start_due(at(12_999)), None);
        assert_eq!(
            times.best_start_due(at(13_000)),
            Some(Some(((None, 1), ms(700))))
        );
        // Nobody reacted: due all the same, with nobody to name.
        times.start(2, [(0, (None, 0), Some(at(20_000)))]);
        assert_eq!(times.best_start_due(at(30_000)), Some(None));
    }

    #[test]
    fn of_a_tie_the_first_track_lane_has_the_best_start() {
        let mut times = ReactionTimes::default();
        times.start(
            3,
            [
                (0, (Some(1), 0), Some(at(0))),
                (1, (Some(1), 1), Some(at(0))),
                (2, (Some(1), 2), Some(at(0))),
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
        times.start(
            2,
            [(0, (None, 0), Some(at(0))), (1, (None, 1), Some(at(0)))],
        );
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
    fn a_lane_of_a_pursuit_start_reacts_from_its_own_green() {
        let mut times = ReactionTimes::default();
        times.start(2, [(0, (None, 0), Some(at(1_000))), (1, (None, 1), None)]);
        // Before its green no pass is a reaction.
        assert_eq!(times.pass(1, at(1_500)), None);
        assert_eq!(times.pass(0, at(1_200)), Some(((None, 0), ms(200))));
        // Not due while a lane waits, however long.
        assert_eq!(times.best_start_due(at(20_000)), None);
        times.go(1, at(25_000));
        // A second green for it changes nothing.
        times.go(1, at(26_000));
        times.go(0, at(26_000));
        assert_eq!(times.pass(1, at(25_400)), Some(((None, 1), ms(400))));
        assert_eq!(
            times.best_start_due(at(25_400)),
            Some(Some(((None, 0), ms(200))))
        );
    }

    #[test]
    fn a_pause_leaves_a_lane_still_waiting_for_its_green_to_react_after_it() {
        let mut times = ReactionTimes::default();
        times.start(
            3,
            [
                (0, (None, 0), Some(at(0))),
                (1, (None, 1), Some(at(0))),
                (2, (None, 2), None),
            ],
        );
        times.pass(0, at(300));
        times.close();
        assert_eq!(times.pass(1, at(6_000)), None, "had its green");
        // Ten seconds after the last green given, but lane 2 still waits.
        assert_eq!(times.best_start_due(at(15_000)), None);
        times.go(2, at(20_000));
        assert_eq!(times.pass(2, at(20_500)), Some(((None, 2), ms(500))));
        assert_eq!(times.best_start_due(at(29_999)), None);
        assert_eq!(
            times.best_start_due(at(30_000)),
            Some(Some(((None, 0), ms(300))))
        );
    }

    #[test]
    fn a_settled_start_is_not_announced() {
        let mut times = ReactionTimes::default();
        times.start(1, [(0, (None, 0), Some(at(0)))]);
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
        times.drop(|(heat, _)| heat == Some(1));
        assert_eq!(times.of((Some(0), 0)), Some(reaction));
        assert_eq!(times.of((Some(1), 0)), None);
        times.reset();
        assert_eq!(times.of((Some(0), 0)), None);
    }
}
