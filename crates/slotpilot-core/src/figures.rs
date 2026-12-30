//! How the heats of a race in heats add up, and in which order the sums
//! place the drivers: the one place that says so, for the race while it is
//! driven ([`Meeting`](crate::meeting::Meeting)) and for its saved results,
//! which are worked out again when a heat is changed later.

use std::cmp::Reverse;
use std::time::Duration;

use crate::consistency::{RaceSpread, race_spread};

/// What a driver did in one heat, as far as it counts beyond the heat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeatFigures {
    /// The heat was driven to its end, or was under way when race control
    /// ended the meeting.
    pub driven: bool,
    pub laps: usize,
    /// When the last counted lap was completed, on the heat's race clock,
    /// penalties included.
    pub time: Option<Duration>,
    pub best_lap: Option<Duration>,
    /// Penalty time included in `time`.
    pub penalty: Duration,
    /// Disqualified in the heat, which then counts nothing.
    pub disqualified: bool,
    /// Race control added laps by hand, which have no time: `time` lacks
    /// when they were completed.
    pub laps_added: bool,
    /// The metre lap that counts for the distance, in marks.
    pub metre_lap: Option<u64>,
    /// The laps a consistency race looks at; may be left out in any other.
    pub laps_at_pace: Vec<Duration>,
}

/// The figures of a driver over some heats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Figures {
    /// How many of the heats were driven.
    pub heats: usize,
    pub laps: usize,
    pub time: Duration,
    pub best_lap: Option<Duration>,
    pub penalty: Duration,
    /// Disqualified in one of the heats.
    pub disqualified: bool,
    /// In a heat counted, laps were added by hand.
    pub untimed: bool,
    pub metre_laps: Option<u64>,
    /// In a consistency race only.
    pub spread: Option<RaceSpread>,
}

/// How heats add up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Adding {
    /// A consistency race: the spread of the laps places the drivers.
    pub by_spread: bool,
    /// The metre laps of all heats add up, as in races of before, instead
    /// of that of the last heat driven standing alone.
    pub metre_laps: bool,
}

impl Figures {
    /// `heats` of one driver, in driving order, added up.
    pub fn of(heats: impl IntoIterator<Item = HeatFigures>, adding: Adding) -> Self {
        let mut total = Figures {
            heats: 0,
            laps: 0,
            time: Duration::ZERO,
            best_lap: None,
            penalty: Duration::ZERO,
            disqualified: false,
            untimed: false,
            metre_laps: None,
            spread: None,
        };
        let mut laps: Vec<Vec<Duration>> = Vec::new();
        for heat in heats {
            total.heats += usize::from(heat.driven);
            let marks = heat.metre_lap.filter(|_| !heat.disqualified);
            if !adding.metre_laps {
                if heat.driven {
                    total.metre_laps = marks;
                }
            } else if let Some(marks) = marks {
                total.metre_laps = Some(total.metre_laps.unwrap_or(0).saturating_add(marks));
            }
            if heat.disqualified {
                total.disqualified = true;
                continue;
            }
            total.laps = total.laps.saturating_add(heat.laps);
            total.time += heat.time.unwrap_or_default();
            total.penalty += heat.penalty;
            total.untimed |= heat.laps > 0 && (heat.time.is_none() || heat.laps_added);
            total.best_lap = match (total.best_lap, heat.best_lap) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            laps.push(heat.laps_at_pace);
        }
        if adding.by_spread {
            total.spread = Some(race_spread(laps.iter().map(Vec::as_slice)));
        }
        total
    }

    /// Where the figures place their driver, the lowest first: in a
    /// consistency race by the spread, those rated first; then more laps,
    /// the longer metre lap, laps driven before laps added by hand, and
    /// less time. Drivers who are equal are in the order of their seeds.
    pub fn place(&self) -> impl Ord + use<> {
        // By distance there is no score: the same for all.
        let score = self.spread.map(|spread| spread.score(self.penalty));
        let unrated = score.is_some_and(|score| score.is_none());
        (unrated, score, self.by_distance())
    }

    /// Where the figures of both runs place a driver in their duel of a
    /// tournament bracket, the lowest first: whoever was disqualified loses;
    /// then as by distance.
    pub fn place_in_duel(&self) -> impl Ord + use<> {
        (self.disqualified, self.by_distance())
    }

    fn by_distance(&self) -> impl Ord + use<> {
        (
            Reverse(self.laps),
            Reverse(self.metre_laps.unwrap_or(0)),
            self.untimed,
            self.time,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heat(laps: usize, millis: u64) -> HeatFigures {
        HeatFigures {
            driven: true,
            laps,
            time: Some(Duration::from_millis(millis)),
            best_lap: Some(Duration::from_millis(millis / laps.max(1) as u64)),
            ..HeatFigures::default()
        }
    }

    #[test]
    fn a_heat_disqualified_in_counts_nothing_but_as_driven() {
        let out = HeatFigures {
            disqualified: true,
            penalty: Duration::from_secs(1),
            metre_lap: Some(7),
            ..heat(9, 9_000)
        };
        let total = Figures::of([heat(3, 6_000), out], Adding::default());
        assert_eq!(
            (total.heats, total.laps, total.time, total.penalty),
            (2, 3, Duration::from_secs(6), Duration::ZERO)
        );
        assert_eq!(total.metre_laps, None);
        assert!(total.disqualified);
    }

    #[test]
    fn the_metre_lap_of_the_last_heat_driven_stands_unless_they_add_up() {
        let marks = |marks| HeatFigures {
            metre_lap: Some(marks),
            ..heat(1, 1_000)
        };
        let planned = HeatFigures::default();
        let heats = [marks(5), marks(3), planned];
        let last = Figures::of(heats.clone(), Adding::default());
        assert_eq!(last.metre_laps, Some(3));
        let adding = Adding {
            metre_laps: true,
            ..Adding::default()
        };
        assert_eq!(Figures::of(heats, adding).metre_laps, Some(8));
    }

    #[test]
    fn laps_driven_come_before_laps_added_and_a_disqualification_loses_a_duel() {
        let driven = Figures::of([heat(3, 9_000)], Adding::default());
        let added = HeatFigures {
            laps_added: true,
            ..heat(3, 6_000)
        };
        let added = Figures::of([added], Adding::default());
        assert!(driven.place() < added.place());
        let out = HeatFigures {
            disqualified: true,
            ..heat(5, 5_000)
        };
        let out = Figures::of([heat(4, 8_000), out], Adding::default());
        assert!(out.place() < driven.place());
        assert!(driven.place_in_duel() < out.place_in_duel());
    }
}
