//! How evenly a driver laps: the standard deviation of their lap times.
//!
//! Two measures share the arithmetic here. The consistency rating of a run
//! ([`consistency`]) leaves out laps that say nothing about driving: the
//! first lap, laps with a pit stop or a pause, and laps much slower than
//! the driver's median (outliers). The consistency race ([`race_spread`])
//! ranks by the spread of every lap but the first, so a pit stop or an off
//! costs as it should.

use std::time::Duration;

/// The fewest counted laps a rating or a place by spread needs.
pub const RATED_LAPS: usize = 5;

/// How much slower than the median a lap may be before the rating leaves
/// it out, in percent, unless set otherwise.
pub const DEFAULT_OUTLIER_PERCENT: u32 = 50;

/// A lap as the consistency rating looks at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RatedLap {
    pub time: Duration,
    /// The lap had a pit stop, a pause or chaos in it.
    pub disturbed: bool,
}

impl RatedLap {
    pub fn new(time: Duration) -> Self {
        RatedLap {
            time,
            disturbed: false,
        }
    }
}

/// A driver's consistency rating over one or more runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Consistency {
    /// The standard deviation of the counted laps; `None` with fewer than
    /// [`RATED_LAPS`] of them.
    pub spread: Option<Duration>,
    /// The laps the spread is of.
    pub counted: usize,
    /// The laps left out: first laps, disturbed laps and outliers.
    pub left_out: usize,
}

/// The consistency rating of the laps of one or more runs (`runs`, each
/// its laps in order). Each run's first lap and its disturbed laps are
/// left out, then every lap more than `outlier_percent` slower than the
/// median of the rest.
pub fn consistency<'a>(
    runs: impl IntoIterator<Item = &'a [RatedLap]>,
    outlier_percent: u32,
) -> Consistency {
    let mut total = 0;
    let mut candidates = Vec::new();
    for laps in runs {
        total += laps.len();
        candidates.extend(
            laps.iter()
                .skip(1)
                .filter(|lap| !lap.disturbed)
                .map(|lap| lap.time),
        );
    }
    let counted: Vec<Duration> = match median(&candidates) {
        Some(median) => {
            let limit = median.as_secs_f64() * (1.0 + f64::from(outlier_percent) / 100.0);
            candidates
                .into_iter()
                .filter(|time| time.as_secs_f64() <= limit)
                .collect()
        }
        None => Vec::new(),
    };
    Consistency {
        spread: if counted.len() >= RATED_LAPS {
            std_dev(&counted)
        } else {
            None
        },
        counted: counted.len(),
        left_out: total - counted.len(),
    }
}

/// The spread of a driver's laps in a consistency race, over one or more
/// runs (the heats of a race in heats), each without its first lap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaceSpread {
    /// The standard deviation of the counted laps; `None` with fewer than
    /// two of them.
    pub spread: Option<Duration>,
    /// The mean of the counted laps; `None` without any.
    pub mean: Option<Duration>,
    /// The laps the spread is of.
    pub counted: usize,
}

impl RaceSpread {
    /// The spread that places the driver: `None` with fewer than
    /// [`RATED_LAPS`] laps counted.
    pub fn rated(&self) -> Option<Duration> {
        self.spread.filter(|_| self.counted >= RATED_LAPS)
    }

    /// What places the driver in a consistency race: the rated spread
    /// with the time penalties on top; `None` while not rated.
    pub fn score(&self, penalty: Duration) -> Option<Duration> {
        self.rated().map(|spread| spread + penalty)
    }
}

/// The spread of the laps of `runs` (each its laps in order) in a
/// consistency race: every lap but each run's first.
pub fn race_spread<'a>(runs: impl IntoIterator<Item = &'a [Duration]>) -> RaceSpread {
    let counted: Vec<Duration> = runs
        .into_iter()
        .flat_map(|laps| laps.iter().skip(1).copied())
        .collect();
    RaceSpread {
        spread: if counted.len() >= 2 {
            std_dev(&counted)
        } else {
            None
        },
        mean: mean_ms(&counted).map(micros_of_ms),
        counted: counted.len(),
    }
}

/// How far the last of `laps` (of one run) is off the mean of the laps a
/// consistency race counts, in milliseconds, slower above 0; `None` until
/// the last lap is one of them.
pub fn last_off_mean_ms(laps: &[Duration]) -> Option<i64> {
    if laps.len() < 2 {
        return None;
    }
    let mean = mean_ms(&laps[1..])?;
    let last = laps.last()?.as_secs_f64() * 1_000.0;
    Some((last - mean).round() as i64)
}

/// The standard deviation of `times` (of the population, not of a
/// sample), to the microsecond; `None` for no times.
pub fn std_dev(times: &[Duration]) -> Option<Duration> {
    let mean = mean_ms(times)?;
    let variance = times
        .iter()
        .map(|time| (time.as_secs_f64() * 1_000.0 - mean).powi(2))
        .sum::<f64>()
        / times.len() as f64;
    Some(micros_of_ms(variance.sqrt()))
}

fn mean_ms(times: &[Duration]) -> Option<f64> {
    if times.is_empty() {
        return None;
    }
    Some(
        times
            .iter()
            .map(|time| time.as_secs_f64() * 1_000.0)
            .sum::<f64>()
            / times.len() as f64,
    )
}

fn micros_of_ms(ms: f64) -> Duration {
    Duration::from_micros((ms * 1_000.0).round() as u64)
}

fn median(times: &[Duration]) -> Option<Duration> {
    if times.is_empty() {
        return None;
    }
    let mut sorted = times.to_vec();
    sorted.sort();
    let middle = sorted.len() / 2;
    Some(if sorted.len() % 2 == 1 {
        sorted[middle]
    } else {
        (sorted[middle - 1] + sorted[middle]) / 2
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn laps(times: &[u64]) -> Vec<RatedLap> {
        times.iter().map(|&time| RatedLap::new(ms(time))).collect()
    }

    #[test]
    fn the_spread_is_the_standard_deviation_of_the_population() {
        assert_eq!(std_dev(&[ms(4_000), ms(6_000)]), Some(ms(1_000)));
        assert_eq!(std_dev(&[ms(5_000)]), Some(Duration::ZERO));
        assert_eq!(std_dev(&[]), None);
        // 2, 4, 4, 4, 5, 5, 7, 9 seconds: mean 5, deviation 2.
        let times: Vec<_> = [2, 4, 4, 4, 5, 5, 7, 9].map(|s| ms(s * 1_000)).into();
        assert_eq!(std_dev(&times), Some(ms(2_000)));
    }

    #[test]
    fn the_rating_leaves_out_the_first_lap() {
        let rating = consistency(
            [laps(&[9_000, 5_000, 5_000, 5_000, 5_000, 5_000]).as_slice()],
            50,
        );
        assert_eq!(
            rating,
            Consistency {
                spread: Some(Duration::ZERO),
                counted: 5,
                left_out: 1
            }
        );
    }

    #[test]
    fn the_rating_needs_five_counted_laps() {
        let rating = consistency([laps(&[5_000, 5_000, 5_000, 5_000, 5_000]).as_slice()], 50);
        assert_eq!(rating.spread, None);
        assert_eq!((rating.counted, rating.left_out), (4, 1));
        assert_eq!(consistency([[].as_slice()], 50).counted, 0);
    }

    #[test]
    fn disturbed_laps_and_outliers_are_left_out() {
        let mut run = laps(&[
            5_000, 4_000, 6_000, 4_000, 6_000, 4_000, 6_000, 7_000, 9_100,
        ]);
        run[7].disturbed = true;
        // Median of the rest 6 s: 9.1 s is more than 50 % slower.
        let rating = consistency([run.as_slice()], 50);
        assert_eq!(
            rating,
            Consistency {
                spread: Some(ms(1_000)),
                counted: 6,
                left_out: 3
            }
        );
        // A higher threshold keeps it.
        assert_eq!(consistency([run.as_slice()], 90).counted, 7);
    }

    #[test]
    fn several_runs_each_leave_out_their_first_lap() {
        let first = laps(&[9_000, 4_000, 6_000, 4_000]);
        let second = laps(&[9_000, 6_000, 4_000, 6_000]);
        let rating = consistency([first.as_slice(), second.as_slice()], 50);
        assert_eq!(
            rating,
            Consistency {
                spread: Some(ms(1_000)),
                counted: 6,
                left_out: 2
            }
        );
    }

    #[test]
    fn a_race_spread_leaves_out_only_the_first_lap() {
        let run = [
            ms(9_000),
            ms(4_000),
            ms(6_000),
            ms(4_000),
            ms(6_000),
            ms(15_000),
        ];
        let spread = race_spread([run.as_slice()]);
        assert_eq!(spread.counted, 5);
        assert_eq!(spread.mean, Some(ms(7_000)));
        // 4, 6, 4, 6, 15: deviations -3, -1, -3, -1, 8; variance 84 / 5.
        assert_eq!(spread.spread, Some(Duration::from_micros(4_098_780)));
        assert_eq!(spread.rated(), spread.spread);
        assert_eq!(
            spread.score(ms(2_000)),
            Some(Duration::from_micros(6_098_780))
        );
    }

    #[test]
    fn a_race_spread_is_shown_from_two_laps_and_rated_from_five() {
        let spread = race_spread([[ms(9_000), ms(5_000)].as_slice()]);
        assert_eq!((spread.spread, spread.counted), (None, 1));
        let spread = race_spread([[ms(9_000), ms(5_000), ms(6_000)].as_slice()]);
        assert_eq!(spread.spread, Some(ms(500)));
        assert_eq!(spread.rated(), None);
        assert_eq!(spread.score(ms(1_000)), None);
    }

    #[test]
    fn a_race_spread_over_heats_leaves_out_each_first_lap() {
        let first = [ms(9_000), ms(4_000), ms(6_000)];
        let second = [ms(9_000), ms(4_000), ms(6_000), ms(5_000)];
        let spread = race_spread([first.as_slice(), second.as_slice()]);
        assert_eq!(spread.counted, 5);
        assert_eq!(spread.mean, Some(ms(5_000)));
    }

    #[test]
    fn the_last_lap_is_measured_against_the_mean() {
        assert_eq!(last_off_mean_ms(&[ms(9_000)]), None);
        assert_eq!(last_off_mean_ms(&[ms(9_000), ms(5_000)]), Some(0));
        assert_eq!(
            last_off_mean_ms(&[ms(9_000), ms(5_000), ms(5_000), ms(5_600)]),
            Some(400)
        );
        assert_eq!(
            last_off_mean_ms(&[ms(9_000), ms(5_000), ms(5_000), ms(4_400)]),
            Some(-400)
        );
    }
}
