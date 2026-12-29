//! The places of a tournament bracket in its saved overall result, worked
//! out again from its duels, e.g. after a disqualification.

use slotpilot_core::{Bracket, Place};

use crate::results::{RaceResult, ResultDuelSide, ResultSharedPlace};

/// Where an entry of the overall result of a tournament bracket stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BracketStanding {
    /// The places it shares, after leaving out the disqualified.
    pub place: Place,
    /// Its seed, counting from 0, which orders those sharing a place.
    pub seed: usize,
}

impl RaceResult {
    /// Each entry's standing in the tournament bracket, by entry: places
    /// as the bracket's duels give them (see [`Bracket::places`]), the
    /// disqualified left out (`None`) and those behind them moving up.
    /// `None` for a result without a bracket, or one whose duels do not
    /// fit a bracket.
    pub(crate) fn bracket_standings(&self) -> Option<Vec<Option<BracketStanding>>> {
        let bracket = self.bracket.as_ref()?;
        let mut seeds: Vec<(i64, usize)> = Vec::new();
        for side in bracket.duels.iter().flat_map(|duel| &duel.sides) {
            if let ResultDuelSide::Entrant { driver, seed, .. } = side
                && !seeds.iter().any(|(d, _)| d == driver)
            {
                seeds.push((*driver, seed.checked_sub(1)?));
            }
        }
        let entrants = seeds.iter().map(|(_, seed)| seed + 1).max()?;
        let shape = Bracket::new(entrants);
        if shape.duels().len() != bracket.duels.len() || shape.rounds() != bracket.rounds {
            return None;
        }
        let won = |duel: usize| bracket.duels.get(duel).and_then(|duel| duel.winner);
        let places = shape.places(&won);
        // Each entry's seed and place before leaving anyone out.
        let found: Vec<Option<(usize, Place)>> = self
            .entries
            .iter()
            .map(|entry| {
                let id = entry.driver.as_ref()?.id;
                let (_, seed) = seeds.iter().find(|(driver, _)| *driver == id)?;
                Some((*seed, *places.get(*seed)?))
            })
            .collect();
        let mut counted: Vec<(usize, usize, Place)> = found
            .iter()
            .enumerate()
            .filter(|(index, _)| !self.entries[*index].disqualified)
            .filter_map(|(index, found)| found.map(|(seed, place)| (index, seed, place)))
            .collect();
        counted.sort_by_key(|&(_, seed, place)| (place.from, seed));
        let mut standings = vec![None; self.entries.len()];
        let mut next = 1;
        for group in counted.chunk_by(|a, b| a.2 == b.2) {
            let place = Place {
                from: next,
                to: next + group.len() - 1,
            };
            for &(index, seed, _) in group {
                standings[index] = Some(BracketStanding { place, seed });
            }
            next += group.len();
        }
        Some(standings)
    }
}

impl From<Place> for ResultSharedPlace {
    fn from(place: Place) -> Self {
        Self {
            from: place.from,
            to: place.to,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::tests::sample;
    use crate::results::{
        ResultBracket, ResultDriver, ResultDuel, ResultEntry, ResultKind, ResultRanking,
    };
    use crate::{PenaltyTarget, ResultPenaltyKind};

    fn side(driver: i64, seed: usize) -> ResultDuelSide {
        ResultDuelSide::Entrant {
            driver,
            seed,
            laps: 4,
            time_s: Some(20.0),
            disqualified: false,
        }
    }

    fn duel(round: usize, sides: [ResultDuelSide; 2], winner: usize) -> ResultDuel {
        ResultDuel {
            round,
            third_place: false,
            sides: sides.to_vec(),
            heats: vec![1, 2],
            winner: Some(winner),
        }
    }

    /// Eight drivers, ids 1 to 8 by seed; the better seed wins every duel.
    fn bracket_result() -> RaceResult {
        let mut result = sample();
        result.kind = ResultKind::Meeting;
        result.ranking = ResultRanking::Bracket;
        let template = result.entries[0].clone();
        let order = [1, 2, 3, 4, 5, 6, 7, 8];
        result.entries = order
            .iter()
            .enumerate()
            .map(|(index, &id)| ResultEntry {
                reaction_s: None,
                start_gap_s: None,
                metre_lap: None,
                position: index + 1,
                lane: None,
                driver: Some(ResultDriver {
                    id,
                    name: format!("Driver {id}"),
                    short_name: format!("D{id}"),
                    birth_year: None,
                }),
                shared_place: (index >= 4).then_some(ResultSharedPlace { from: 5, to: 8 }),
                ..template.clone()
            })
            .collect();
        let quarter = |a: i64, b: i64| duel(1, [side(a, a as usize), side(b, b as usize)], 0);
        let mut third = duel(2, [side(4, 4), side(3, 3)], 1);
        third.third_place = true;
        third.round = 2;
        result.bracket = Some(ResultBracket {
            rounds: 3,
            duels: vec![
                quarter(1, 8),
                quarter(4, 5),
                quarter(2, 7),
                quarter(3, 6),
                duel(2, [side(1, 1), side(4, 4)], 0),
                duel(2, [side(2, 2), side(3, 3)], 0),
                duel(3, [side(1, 1), side(2, 2)], 0),
                third,
            ],
        });
        result
    }

    fn places(result: &RaceResult) -> Vec<(i64, Option<(usize, usize)>)> {
        result
            .entries
            .iter()
            .map(|entry| {
                (
                    entry.driver.as_ref().unwrap().id,
                    entry.shared_place.map(|place| (place.from, place.to)),
                )
            })
            .collect()
    }

    #[test]
    fn the_duels_give_the_places() {
        let result = bracket_result();
        let standings = result.bracket_standings().unwrap();
        let place = |index: usize| standings[index].unwrap().place;
        assert_eq!(place(0), Place { from: 1, to: 1 });
        assert_eq!(place(2), Place { from: 3, to: 3 });
        assert_eq!(place(7), Place { from: 5, to: 8 });
    }

    #[test]
    fn a_disqualified_entry_goes_last_and_those_sharing_with_it_close_up() {
        let mut result = bracket_result();
        let target = |id: i64| PenaltyTarget {
            run: None,
            lane: None,
            driver: Some(id),
        };
        let id = result
            .give_penalty(target(6), ResultPenaltyKind::Disqualified {}, None)
            .unwrap();
        assert_eq!(
            places(&result),
            [
                (1, None),
                (2, None),
                (3, None),
                (4, None),
                (5, Some((5, 7))),
                (7, Some((5, 7))),
                (8, Some((5, 7))),
                (6, None),
            ]
        );
        result
            .give_penalty(target(1), ResultPenaltyKind::Disqualified {}, None)
            .unwrap();
        assert_eq!(places(&result)[0], (2, None));
        assert_eq!(
            result.entries[3].shared_place,
            Some(ResultSharedPlace { from: 4, to: 6 })
        );
        result.revoke_penalty(id).unwrap();
        assert_eq!(
            result.entries[3].shared_place,
            Some(ResultSharedPlace { from: 4, to: 7 })
        );
        assert_eq!(result.entries[6].driver.as_ref().unwrap().id, 8);
    }

    #[test]
    fn a_result_without_a_bracket_has_no_bracket_places() {
        assert_eq!(sample().bracket_standings(), None);
    }
}
