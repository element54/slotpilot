//! Tournament brackets: single elimination in duels, with a match for
//! third place.
//!
//! A bracket for `n` entrants has room for the next power of two; the
//! places left over are byes, which go to the best seeds. Seeds meet in the
//! usual order (1 against the last, 2 against the second last, …, placed
//! so that 1 and 2 can only meet in the final). Whoever loses a duel is
//! out; the losers of the semi-finals drive for third place. Everyone out
//! in an earlier round shares the places of that round (5th to 8th, …).
//!
//! This module only knows the shape of the bracket. Who won a duel comes
//! from outside ([`Meeting`](crate::meeting::Meeting) drives the duels), as
//! a function of the duel giving the side that won.

/// Where a side of a duel comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feed {
    /// The entrant of this seed (counting from 0, best first); a seed
    /// beyond the entrants is a bye.
    Seed(usize),
    /// The winner of the duel with this index.
    Winner(usize),
    /// The loser of the duel with this index.
    Loser(usize),
}

/// One duel of the bracket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BracketDuel {
    /// The round, counting from 0; the last round is the final's.
    pub round: usize,
    /// The match for third place, in the final's round.
    pub third_place: bool,
    pub feeds: [Feed; 2],
}

/// Who is on one side of a duel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The entrant with this seed.
    Entrant(usize),
    /// Nobody will come: a bye, or the loser of a duel won without a
    /// race.
    Bye,
    /// Not known yet: a duel before it is not decided.
    Open,
}

/// How a duel ended, or that it has not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Not decided yet.
    Open,
    /// Only one side has an entrant, who goes on without a race.
    Walkover(usize),
    /// Raced and decided.
    Won { winner: usize, loser: usize },
    /// Neither side has an entrant.
    Empty,
}

/// A place, shared by everyone out in the same round: from `from` to `to`
/// (counting from 1, both included); `from == to` for a place of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    pub from: usize,
    pub to: usize,
}

/// The shape of a bracket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bracket {
    entrants: usize,
    rounds: usize,
    /// Round by round, each round's duels from the top of the bracket;
    /// the match for third place last.
    duels: Vec<BracketDuel>,
}

impl Bracket {
    /// The bracket for `entrants` seeds (at least two).
    pub fn new(entrants: usize) -> Self {
        let size = entrants.max(2).next_power_of_two();
        let rounds = size.trailing_zeros() as usize;
        let order = seed_order(size);
        let mut duels: Vec<BracketDuel> = order
            .chunks(2)
            .map(|pair| BracketDuel {
                round: 0,
                third_place: false,
                feeds: [Feed::Seed(pair[0]), Feed::Seed(pair[1])],
            })
            .collect();
        // The first duel of the round before.
        let mut first = 0;
        let mut semi_finals = 0;
        for round in 1..rounds {
            semi_finals = first;
            let count = size >> (round + 1);
            for duel in 0..count {
                duels.push(BracketDuel {
                    round,
                    third_place: false,
                    feeds: [
                        Feed::Winner(first + 2 * duel),
                        Feed::Winner(first + 2 * duel + 1),
                    ],
                });
            }
            first += count * 2;
        }
        if rounds >= 2 {
            duels.push(BracketDuel {
                round: rounds - 1,
                third_place: true,
                feeds: [Feed::Loser(semi_finals), Feed::Loser(semi_finals + 1)],
            });
        }
        Self {
            entrants,
            rounds,
            duels,
        }
    }

    /// How many rounds there are, the final's included.
    pub fn rounds(&self) -> usize {
        self.rounds
    }

    /// Every duel, round by round, the match for third place last.
    pub fn duels(&self) -> &[BracketDuel] {
        &self.duels
    }

    /// The index of the final.
    pub fn final_duel(&self) -> usize {
        self.duels
            .iter()
            .rposition(|duel| !duel.third_place)
            .unwrap_or(0)
    }

    /// The index of the match for third place, if the bracket has
    /// semi-finals.
    pub fn third_place_duel(&self) -> Option<usize> {
        self.duels.iter().position(|duel| duel.third_place)
    }

    /// Who is on side `side` (0 or 1) of duel `duel`, given `won`, which
    /// says for a duel with an entrant on both sides which side won it, or
    /// `None` while it is not decided.
    pub fn side(&self, duel: usize, side: usize, won: &dyn Fn(usize) -> Option<usize>) -> Side {
        match self.duels[duel].feeds[side] {
            Feed::Seed(seed) if seed < self.entrants => Side::Entrant(seed),
            Feed::Seed(_) => Side::Bye,
            Feed::Winner(before) => match self.outcome(before, won) {
                Outcome::Won { winner, .. } | Outcome::Walkover(winner) => Side::Entrant(winner),
                Outcome::Empty => Side::Bye,
                Outcome::Open => Side::Open,
            },
            Feed::Loser(before) => match self.outcome(before, won) {
                Outcome::Won { loser, .. } => Side::Entrant(loser),
                Outcome::Walkover(_) | Outcome::Empty => Side::Bye,
                Outcome::Open => Side::Open,
            },
        }
    }

    /// Both sides of duel `duel`, see [`Bracket::side`].
    pub fn sides(&self, duel: usize, won: &dyn Fn(usize) -> Option<usize>) -> [Side; 2] {
        [self.side(duel, 0, won), self.side(duel, 1, won)]
    }

    /// How duel `duel` ended, see [`Bracket::side`] for `won`.
    pub fn outcome(&self, duel: usize, won: &dyn Fn(usize) -> Option<usize>) -> Outcome {
        match self.sides(duel, won) {
            [Side::Entrant(a), Side::Entrant(b)] => match won(duel) {
                Some(0) => Outcome::Won {
                    winner: a,
                    loser: b,
                },
                Some(_) => Outcome::Won {
                    winner: b,
                    loser: a,
                },
                None => Outcome::Open,
            },
            [Side::Entrant(one), Side::Bye] | [Side::Bye, Side::Entrant(one)] => {
                Outcome::Walkover(one)
            }
            [Side::Bye, Side::Bye] => Outcome::Empty,
            _ => Outcome::Open,
        }
    }

    /// The place of each seed so far, by seed. The winner and loser of the
    /// final are 1st and 2nd, of the match for third place 3rd and 4th
    /// (without one, the losers of the semi-finals share 3rd); everyone out
    /// in an earlier round shares the places of that round. Whoever is
    /// still in shares the places at the top; so do the semi-finalists out
    /// while their match for third place is not decided.
    pub fn places(&self, won: &dyn Fn(usize) -> Option<usize>) -> Vec<Place> {
        // The round each seed lost in, in the duels for the title.
        let mut lost: Vec<Option<usize>> = vec![None; self.entrants];
        for (index, duel) in self.duels.iter().enumerate() {
            if duel.third_place {
                continue;
            }
            if let Outcome::Won { loser, .. } = self.outcome(index, won) {
                lost[loser] = Some(duel.round);
            }
        }
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let in_round = |round: Option<usize>| -> Vec<usize> {
            (0..self.entrants).filter(|&s| lost[s] == round).collect()
        };
        match self.outcome(self.final_duel(), won) {
            Outcome::Won { winner, loser } => {
                groups.push(vec![winner]);
                groups.push(vec![loser]);
            }
            _ => groups.push(in_round(None)),
        }
        if self.rounds >= 2 {
            match self.third_place_duel().map(|duel| self.outcome(duel, won)) {
                Some(Outcome::Won { winner, loser }) => {
                    groups.push(vec![winner]);
                    groups.push(vec![loser]);
                }
                _ => groups.push(in_round(Some(self.rounds - 2))),
            }
        }
        for round in (0..self.rounds.saturating_sub(2)).rev() {
            groups.push(in_round(Some(round)));
        }
        let mut places = vec![
            Place {
                from: self.entrants,
                to: self.entrants,
            };
            self.entrants
        ];
        let mut next = 1;
        for group in groups.into_iter().filter(|group| !group.is_empty()) {
            let place = Place {
                from: next,
                to: next + group.len() - 1,
            };
            for seed in &group {
                places[*seed] = place;
            }
            next += group.len();
        }
        places
    }
}

/// The seeds (counting from 0) in the order they stand in the first round
/// of a bracket of `size` (a power of two): neighbours meet, 1 against the
/// last, and 1 and 2 only in the final.
pub fn seed_order(size: usize) -> Vec<usize> {
    let mut order = vec![0];
    while order.len() < size {
        let len = order.len() * 2;
        order = order
            .iter()
            .flat_map(|&seed| [seed, len - 1 - seed])
            .collect();
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: usize) -> Option<usize> {
        None
    }

    fn first_round(bracket: &Bracket) -> Vec<[Side; 2]> {
        bracket
            .duels()
            .iter()
            .enumerate()
            .filter(|(_, duel)| duel.round == 0)
            .map(|(index, _)| bracket.sides(index, &none))
            .collect()
    }

    #[test]
    fn seeds_meet_the_last_first_and_the_best_two_only_in_the_final() {
        assert_eq!(seed_order(1), [0]);
        assert_eq!(seed_order(2), [0, 1]);
        assert_eq!(seed_order(4), [0, 3, 1, 2]);
        assert_eq!(seed_order(8), [0, 7, 3, 4, 1, 6, 2, 5]);
    }

    #[test]
    fn two_entrants_drive_only_a_final() {
        let bracket = Bracket::new(2);
        assert_eq!(bracket.rounds(), 1);
        assert_eq!(bracket.duels().len(), 1);
        assert_eq!(bracket.third_place_duel(), None);
        assert_eq!(
            first_round(&bracket),
            [[Side::Entrant(0), Side::Entrant(1)]]
        );
    }

    #[test]
    fn byes_go_to_the_best_seeds() {
        use Side::{Bye, Entrant};
        let bracket = Bracket::new(5);
        assert_eq!(bracket.rounds(), 3);
        assert_eq!(
            first_round(&bracket),
            [
                [Entrant(0), Bye],
                [Entrant(3), Entrant(4)],
                [Entrant(1), Bye],
                [Entrant(2), Bye],
            ]
        );
        // Who has a bye is through already.
        assert_eq!(
            bracket.sides(4, &none),
            [Entrant(0), Side::Open],
            "semi-final 1"
        );
        assert_eq!(bracket.sides(5, &none), [Entrant(1), Entrant(2)]);
    }

    #[test]
    fn the_semi_final_losers_drive_for_third_place() {
        let bracket = Bracket::new(4);
        // Semi-finals 0 v 3 and 1 v 2, then the final and the match for
        // third place.
        assert_eq!(bracket.duels().len(), 4);
        assert_eq!(bracket.final_duel(), 2);
        assert_eq!(bracket.third_place_duel(), Some(3));
        // Seed 3 beat seed 0; seed 1 beat seed 2.
        let won = |duel: usize| match duel {
            0 => Some(1),
            1 => Some(0),
            _ => None,
        };
        assert_eq!(bracket.sides(2, &won), [Side::Entrant(3), Side::Entrant(1)]);
        assert_eq!(bracket.sides(3, &won), [Side::Entrant(0), Side::Entrant(2)]);
    }

    #[test]
    fn places_of_a_finished_bracket_are_shared_behind_the_semi_finals() {
        let bracket = Bracket::new(8);
        // Everyone on top wins: seeds 0..3 win the quarter-finals, 0 and 1
        // the semi-finals, 0 the final, 2 the match for third place.
        let won = |_: usize| Some(0);
        let places = bracket.places(&won);
        let place = |from, to| Place { from, to };
        assert_eq!(places[0], place(1, 1));
        // Semi-finals: 0 v 3 and 1 v 2 (seed order 0 7 3 4 | 1 6 2 5).
        assert_eq!(places[1], place(2, 2));
        assert_eq!(places[3], place(3, 3));
        assert_eq!(places[2], place(4, 4));
        for (seed, at) in places.iter().enumerate().skip(4) {
            assert_eq!(*at, place(5, 8), "seed {seed}");
        }
    }

    #[test]
    fn three_entrants_have_no_match_for_third_place_to_drive() {
        let bracket = Bracket::new(3);
        // Seed 0 has a bye in its semi-final; 1 v 2 is driven.
        let won = |duel: usize| match duel {
            1 => Some(1),
            2 => Some(0),
            _ => None,
        };
        assert_eq!(bracket.outcome(0, &won), Outcome::Walkover(0));
        assert_eq!(bracket.outcome(3, &won), Outcome::Walkover(1));
        let places = bracket.places(&won);
        assert_eq!(places[0], Place { from: 1, to: 1 });
        assert_eq!(places[2], Place { from: 2, to: 2 });
        assert_eq!(places[1], Place { from: 3, to: 3 });
    }

    #[test]
    fn places_with_byes_count_only_those_out() {
        let bracket = Bracket::new(6);
        // First round: 0 v bye, 3 v 4, 1 v bye, 2 v 5; the top seeds win.
        let won = |_: usize| Some(0);
        let places = bracket.places(&won);
        assert_eq!(places[4], Place { from: 5, to: 6 });
        assert_eq!(places[5], Place { from: 5, to: 6 });
    }

    #[test]
    fn those_still_in_share_the_top_places() {
        let bracket = Bracket::new(4);
        // Only semi-final 0 is decided: seed 3 is out.
        let won = |duel: usize| (duel == 0).then_some(0);
        let places = bracket.places(&won);
        for seed in [0, 1, 2] {
            assert_eq!(places[seed], Place { from: 1, to: 3 });
        }
        assert_eq!(places[3], Place { from: 4, to: 4 });
    }
}
