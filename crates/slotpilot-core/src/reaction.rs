//! Reaction times: how long each row (a lane, or a driver) takes from its
//! green to its first pass at start/finish or a timing point.
//!
//! [`Reactions`] only tracks; it has no clock and no I/O. Whoever feeds it
//! decides which starts count and which passes reach it.

use std::time::Duration;

use crate::Timestamp;

/// The reaction times of one start, one entry per row.
///
/// Each row has a green of its own ([`Reactions::go`]), so a pursuit start
/// can give every lane its own. A row's reaction is the time from its green
/// to its first pass at or after it ([`Reactions::pass`]); passes before
/// the green are ignored, and later ones change nothing. A row outside the
/// tracker is ignored everywhere.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reactions {
    rows: Vec<Row>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Row {
    green: Option<Timestamp>,
    reaction: Option<Duration>,
}

impl Reactions {
    /// A tracker for `rows` rows, none of them green yet.
    pub fn new(rows: usize) -> Self {
        Self {
            rows: vec![Row::default(); rows],
        }
    }

    /// Gives `row` its green at `at`. A second green for the same row
    /// starts it over: its reaction so far is forgotten.
    pub fn go(&mut self, row: usize, at: Timestamp) {
        if let Some(state) = self.rows.get_mut(row) {
            *state = Row {
                green: Some(at),
                reaction: None,
            };
        }
    }

    /// Records a pass of `row` at `at`. Returns the reaction when this pass
    /// set it: the first pass at or after the row's green. A pass before
    /// the green, without a green, or once the row has its reaction gives
    /// `None`.
    pub fn pass(&mut self, row: usize, at: Timestamp) -> Option<Duration> {
        let state = self.rows.get_mut(row)?;
        if state.reaction.is_some() {
            return None;
        }
        let reaction = at.since(state.green?)?;
        state.reaction = Some(reaction);
        Some(reaction)
    }

    /// The reaction of `row`, once it has one.
    pub fn reaction(&self, row: usize) -> Option<Duration> {
        self.rows.get(row)?.reaction
    }

    /// The best (shortest) reaction and every row that has it, in
    /// ascending order; several rows on exactly the same time share it.
    /// `None` until a row has a reaction.
    pub fn best(&self) -> Option<(Vec<usize>, Duration)> {
        let best = self.rows.iter().filter_map(|row| row.reaction).min()?;
        let rows = (0..self.rows.len())
            .filter(|&row| self.reaction(row) == Some(best))
            .collect();
        Some((rows, best))
    }

    /// Whether every row of `participants` has its reaction (also true for
    /// none). A row without a green has none.
    pub fn complete(&self, participants: impl IntoIterator<Item = usize>) -> bool {
        participants
            .into_iter()
            .all(|row| self.reaction(row).is_some())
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
    fn the_reaction_runs_from_the_green_to_the_first_pass() {
        let mut reactions = Reactions::new(2);
        reactions.go(0, at(10_000));
        reactions.go(1, at(10_000));
        assert_eq!(reactions.pass(1, at(10_350)), Some(ms(350)));
        assert_eq!(reactions.reaction(1), Some(ms(350)));
        assert_eq!(reactions.reaction(0), None);
    }

    #[test]
    fn a_pass_right_at_the_green_counts() {
        let mut reactions = Reactions::new(1);
        reactions.go(0, at(10_000));
        assert_eq!(reactions.pass(0, at(10_000)), Some(ms(0)));
    }

    #[test]
    fn passes_before_the_green_are_ignored() {
        let mut reactions = Reactions::new(1);
        assert_eq!(reactions.pass(0, at(9_000)), None);
        reactions.go(0, at(10_000));
        assert_eq!(reactions.pass(0, at(9_990)), None);
        assert_eq!(reactions.reaction(0), None);
        assert_eq!(reactions.pass(0, at(10_420)), Some(ms(420)));
    }

    #[test]
    fn only_the_first_pass_after_the_green_counts() {
        let mut reactions = Reactions::new(1);
        reactions.go(0, at(10_000));
        assert_eq!(reactions.pass(0, at(10_500)), Some(ms(500)));
        assert_eq!(reactions.pass(0, at(14_800)), None);
        assert_eq!(reactions.reaction(0), Some(ms(500)));
    }

    #[test]
    fn each_row_reacts_to_its_own_green() {
        let mut reactions = Reactions::new(3);
        reactions.go(0, at(10_000));
        reactions.go(1, at(12_000));
        // Lane 1 passes before its own green, though after lane 0's.
        assert_eq!(reactions.pass(1, at(11_000)), None);
        assert_eq!(reactions.pass(0, at(10_300)), Some(ms(300)));
        assert_eq!(reactions.pass(1, at(12_250)), Some(ms(250)));
        // Lane 2 never got its green.
        assert_eq!(reactions.pass(2, at(12_500)), None);
        assert_eq!(reactions.reaction(2), None);
    }

    #[test]
    fn a_new_green_starts_the_row_over() {
        let mut reactions = Reactions::new(1);
        reactions.go(0, at(10_000));
        reactions.pass(0, at(10_300));
        reactions.go(0, at(20_000));
        assert_eq!(reactions.reaction(0), None);
        assert_eq!(reactions.pass(0, at(20_200)), Some(ms(200)));
    }

    #[test]
    fn rows_outside_the_tracker_are_ignored() {
        let mut reactions = Reactions::new(1);
        reactions.go(5, at(10_000));
        assert_eq!(reactions.pass(5, at(10_300)), None);
        assert_eq!(reactions.reaction(5), None);
        assert!(!reactions.complete([5]));
    }

    #[test]
    fn the_best_is_the_shortest_reaction() {
        let mut reactions = Reactions::new(3);
        assert_eq!(reactions.best(), None);
        for row in 0..3 {
            reactions.go(row, at(10_000));
        }
        reactions.pass(2, at(10_400));
        assert_eq!(reactions.best(), Some((vec![2], ms(400))));
        reactions.pass(0, at(10_300));
        reactions.pass(1, at(10_500));
        assert_eq!(reactions.best(), Some((vec![0], ms(300))));
    }

    #[test]
    fn rows_on_the_same_best_time_share_it() {
        let mut reactions = Reactions::new(4);
        reactions.go(0, at(10_000));
        reactions.go(1, at(10_000));
        reactions.go(2, at(10_000));
        reactions.go(3, at(11_000));
        reactions.pass(3, at(11_300));
        reactions.pass(2, at(10_500));
        reactions.pass(0, at(10_300));
        assert_eq!(reactions.best(), Some((vec![0, 3], ms(300))));
    }

    #[test]
    fn complete_once_every_participant_reacted() {
        let mut reactions = Reactions::new(4);
        for row in 0..4 {
            reactions.go(row, at(10_000));
        }
        reactions.pass(0, at(10_300));
        assert!(!reactions.complete([0, 2]));
        reactions.pass(2, at(10_400));
        // Rows 1 and 3 take no part.
        assert!(reactions.complete([0, 2]));
        assert!(!reactions.complete([0, 1, 2]));
        assert!(reactions.complete([]));
    }

    #[test]
    fn a_participant_without_a_green_is_not_complete() {
        let mut reactions = Reactions::new(2);
        reactions.go(0, at(10_000));
        reactions.pass(0, at(10_300));
        assert!(!reactions.complete([0, 1]));
    }
}
