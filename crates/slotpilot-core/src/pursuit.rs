//! Pursuit races: every lane gets its green at a time of its own, from the
//! qualifying, and whoever completes the laps first wins.

use std::time::Duration;

/// Who starts first in a pursuit race.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PursuitOrder {
    /// The fastest first; the others follow by how far they were behind
    /// in the qualifying.
    Pursuit,
    /// The slowest first, so that everyone arrives at about the same time.
    Handicap,
}

/// The pursuit start of a race, from the race profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PursuitRules {
    pub order: PursuitOrder,
    /// No lane starts later than this after the first.
    pub max_gap: Duration,
}

/// The start gap of every lane, in the order of `best`: how long after the
/// first green each gets its own, from the best qualifying laps (`None`
/// for a driver without a time) and the laps of the race.
///
/// In a pursuit a driver starts `(own best − best of all) × laps` after
/// the first, in a handicap `(slowest best − own best) × laps`; no gap is
/// longer than `max_gap`. A driver without a time counts as the slowest:
/// in a pursuit they start last, with the largest gap of those timed, in a
/// handicap first. Without any time everyone starts together.
pub fn gaps(best: &[Option<Duration>], laps: usize, rules: &PursuitRules) -> Vec<Duration> {
    let fastest = best.iter().flatten().min();
    let slowest = best.iter().flatten().max();
    let (Some(&fastest), Some(&slowest)) = (fastest, slowest) else {
        return vec![Duration::ZERO; best.len()];
    };
    let laps = u32::try_from(laps).unwrap_or(u32::MAX);
    let times = |behind: Duration| {
        behind
            .checked_mul(laps)
            .unwrap_or(rules.max_gap)
            .min(rules.max_gap)
    };
    best.iter()
        .map(|own| match (rules.order, own) {
            (PursuitOrder::Pursuit, Some(own)) => times(*own - fastest),
            (PursuitOrder::Pursuit, None) => times(slowest - fastest),
            (PursuitOrder::Handicap, Some(own)) => times(slowest - *own),
            (PursuitOrder::Handicap, None) => Duration::ZERO,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    const fn rules(order: PursuitOrder) -> PursuitRules {
        PursuitRules {
            order,
            max_gap: Duration::from_secs(30),
        }
    }

    const PURSUIT: PursuitRules = rules(PursuitOrder::Pursuit);
    const HANDICAP: PursuitRules = rules(PursuitOrder::Handicap);

    #[test]
    fn a_pursuit_starts_the_fastest_first_with_the_others_behind_by_their_gap() {
        let best = [Some(ms(4_200)), Some(ms(4_000)), Some(ms(4_100))];
        assert_eq!(gaps(&best, 20, &PURSUIT), [ms(4_000), ms(0), ms(2_000)]);
    }

    #[test]
    fn a_handicap_starts_the_slowest_first() {
        let best = [Some(ms(4_200)), Some(ms(4_000)), Some(ms(4_100))];
        assert_eq!(gaps(&best, 20, &HANDICAP), [ms(0), ms(4_000), ms(2_000)]);
    }

    #[test]
    fn no_gap_is_longer_than_the_cap() {
        let best = [Some(ms(4_000)), Some(ms(6_000))];
        assert_eq!(gaps(&best, 20, &PURSUIT), [ms(0), ms(30_000)]);
        assert_eq!(gaps(&best, 20, &HANDICAP), [ms(30_000), ms(0)]);
        // Also where the product would not fit.
        assert_eq!(gaps(&best, usize::MAX, &PURSUIT), [ms(0), ms(30_000)]);
    }

    #[test]
    fn a_driver_without_a_time_counts_as_the_slowest() {
        let best = [Some(ms(4_000)), None, Some(ms(4_100))];
        // In a pursuit last, together with the slowest timed driver.
        assert_eq!(gaps(&best, 10, &PURSUIT), [ms(0), ms(1_000), ms(1_000)]);
        assert_eq!(gaps(&best, 10, &HANDICAP), [ms(1_000), ms(0), ms(0)]);
        // The largest gap is capped for them too.
        let best = [Some(ms(4_000)), None, Some(ms(6_000))];
        assert_eq!(gaps(&best, 20, &PURSUIT), [ms(0), ms(30_000), ms(30_000)]);
        // With one time alone, they start with that driver.
        assert_eq!(gaps(&[None, Some(ms(4_000))], 20, &PURSUIT), [ms(0), ms(0)]);
    }

    #[test]
    fn drivers_on_the_same_time_start_together() {
        let best = [Some(ms(4_000)), Some(ms(4_000)), Some(ms(4_300))];
        assert_eq!(gaps(&best, 10, &PURSUIT), [ms(0), ms(0), ms(3_000)]);
        assert_eq!(gaps(&best, 10, &HANDICAP), [ms(3_000), ms(3_000), ms(0)]);
    }

    #[test]
    fn without_any_time_everyone_starts_together() {
        assert_eq!(gaps(&[None, None], 10, &PURSUIT), [ms(0), ms(0)]);
        assert_eq!(gaps(&[None, None], 10, &HANDICAP), [ms(0), ms(0)]);
        assert!(gaps(&[], 10, &PURSUIT).is_empty());
    }
}
