//! The consistency rating of saved results: how evenly each entry lapped.
//!
//! It is worked out when a result is shown, not kept in it, so the
//! threshold for outliers (an administrator's setting) applies to every
//! result, also those saved before. The arithmetic is the race logic's
//! ([`slotpilot_core::consistency`]); here the laps of a result are told
//! apart: a lap with a pit stop, or one the run was paused or stopped by
//! chaos in, is disturbed, and so is a lap off pace. The overall result of a race in heats rates the
//! laps of every heat of the entry's driver, which the caller hands in.

use std::time::Duration;

use serde::Serialize;
use slotpilot_core::{RaceSpread, RatedLap, consistency, race_spread};

use crate::results::{
    PassStatus, RaceResult, ResultEntry, ResultEventKind, ResultKind, ResultRanking, ResultRound,
};

/// How sure a lap's end must lie after a pause before the pause counts as
/// in the lap, in seconds: times are rounded to the millisecond, and a lap
/// timed afresh after a pause begins exactly when it ends.
const PAUSE_TOLERANCE_S: f64 = 0.005;

/// How evenly an entry of a result lapped.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EntryConsistency {
    /// The standard deviation of the counted laps in seconds; `null` with
    /// fewer than five of them.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub spread_s: Option<f64>,
    /// The laps the spread is of.
    pub counted: usize,
    /// The laps left out: the first lap (of each heat), laps with a pit
    /// stop, a pause or chaos, laps off pace, and laps more than the
    /// threshold slower than the median.
    pub left_out: usize,
    /// In a consistency race, what placed the entry: the standard
    /// deviation of every lap but the first (of each heat) and those off
    /// pace, with time penalties added; `null` with fewer than five such laps and in any
    /// other result.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub race_spread_s: Option<f64>,
}

impl RaceResult {
    /// The consistency rating of each entry, in the order of the entries,
    /// with laps more than `outlier_percent` slower than the median left
    /// out. The overall result of a race in heats rates every heat of the
    /// entry's driver among `heats` (the results of the same run; others
    /// are ignored), but those they were disqualified in.
    pub fn consistency(&self, outlier_percent: u32, heats: &[RaceResult]) -> Vec<EntryConsistency> {
        (0..self.entries.len())
            .map(|index| {
                let (runs, spread) = if self.kind == ResultKind::Meeting {
                    self.overall_laps(index, heats)
                } else {
                    (
                        vec![self.rated_laps(index)],
                        self.race_spread_of(&[&self.entries[index]]),
                    )
                };
                let rating = consistency(runs.iter().map(Vec::as_slice), outlier_percent);
                EntryConsistency {
                    spread_s: rating.spread.map(seconds),
                    counted: rating.counted,
                    left_out: rating.left_out,
                    race_spread_s: spread
                        .and_then(|spread| spread.score(millis(self.entries[index].penalty_s)))
                        .map(seconds),
                }
            })
            .collect()
    }

    /// The laps of entry `index` as the rating looks at them, as
    /// corrected: those with a pit stop, a pause or chaos and those off
    /// pace disturbed.
    /// Empty for the overall result of a race in heats.
    pub fn rated_laps(&self, index: usize) -> Vec<RatedLap> {
        let Some(entry) = self.entries.get(index) else {
            return Vec::new();
        };
        let pauses: Vec<f64> = self
            .events
            .iter()
            .filter(|event| {
                matches!(
                    event.kind,
                    ResultEventKind::Pause
                        | ResultEventKind::Chaos
                        | ResultEventKind::ConnectionLost
                )
            })
            .map(|event| event.at_s)
            .collect();
        let ends = self.lap_ends(index);
        entry
            .lap_times_s
            .iter()
            .enumerate()
            .map(|(lap, &time_s)| {
                let pit = entry.pit_stops.iter().any(|stop| stop.lap == lap);
                let paused = ends.as_ref().is_some_and(|ends| {
                    let end = ends[lap];
                    pauses
                        .iter()
                        .any(|&at| end - time_s < at - PAUSE_TOLERANCE_S && at < end)
                });
                RatedLap {
                    time: millis(time_s),
                    disturbed: pit || paused || entry.is_off_pace(lap),
                }
            })
            .collect()
    }

    /// The clock each lap of entry `index` ended at, as the events are
    /// timed; `None` where it cannot be told.
    fn lap_ends(&self, index: usize) -> Option<Vec<f64>> {
        let entry = &self.entries[index];
        if !entry.runs.is_empty() {
            // Each run has a clock of its own.
            return None;
        }
        let ends: Vec<f64> = match self.kind {
            ResultKind::Race | ResultKind::Heat if !entry.timed_laps.is_empty() => self
                .book(index, None)
                .apply(0, &self.raw_laps(index, None))
                .iter()
                .map(|lap| seconds(lap.end.since_origin()))
                .collect(),
            // Saved before laps were kept as timed: no corrections, the
            // last lap ending when the total says.
            ResultKind::Race | ResultKind::Heat => {
                let last = entry.time_s? - entry.penalty_s;
                let mut end = last - entry.lap_times_s.iter().sum::<f64>();
                entry
                    .lap_times_s
                    .iter()
                    .map(|time| {
                        end += time;
                        end
                    })
                    .collect()
            }
            // The passes that counted a lap on the entry's lane.
            ResultKind::Practice | ResultKind::Qualifying => self
                .events
                .iter()
                .filter(|event| {
                    event.kind == ResultEventKind::Pass
                        && event.lane.is_some()
                        && event.lane == entry.lane
                        && matches!(
                            event.pass,
                            Some(PassStatus::Lap | PassStatus::Finished | PassStatus::Penalty)
                        )
                })
                .map(|event| event.at_s)
                .collect(),
            ResultKind::Meeting => return None,
        };
        (ends.len() == entry.lap_times_s.len()).then_some(ends)
    }

    /// The spread that placed `entries` (an entry's heats, or the entry
    /// itself) in a consistency race; `None` in any other result.
    fn race_spread_of(&self, entries: &[&ResultEntry]) -> Option<RaceSpread> {
        (self.ranking == ResultRanking::Consistency
            && self.kind != ResultKind::Practice
            && self.kind != ResultKind::Qualifying)
            .then(|| {
                let laps: Vec<Vec<Duration>> =
                    entries.iter().map(|entry| spread_laps(entry)).collect();
                race_spread(laps.iter().map(Vec::as_slice))
            })
    }

    /// The rated laps of each heat among `heats` that the driver of entry
    /// `index` of this overall result drove and was not disqualified in,
    /// and the spread of those of the round that placed them.
    fn overall_laps(
        &self,
        index: usize,
        heats: &[RaceResult],
    ) -> (Vec<Vec<RatedLap>>, Option<RaceSpread>) {
        let Some(driver) = self.entries[index].driver.as_ref().map(|driver| driver.id) else {
            return (Vec::new(), None);
        };
        let driven: Vec<(&RaceResult, usize)> = heats
            .iter()
            .filter(|heat| heat.kind == ResultKind::Heat)
            .filter_map(|heat| {
                let position = heat.entries.iter().position(|entry| {
                    !entry.disqualified && entry.driver.as_ref().map(|d| d.id) == Some(driver)
                })?;
                Some((heat, position))
            })
            .collect();
        let runs = driven
            .iter()
            .map(|(heat, position)| heat.rated_laps(*position))
            .collect();
        // A finalist is placed by the final, everyone else by the heats.
        let round_of = |heat: &RaceResult| heat.heat.map(|heat| heat.round);
        let finalist = driven
            .iter()
            .any(|(heat, _)| round_of(heat) == Some(ResultRound::Final));
        let counted = if finalist {
            Some(ResultRound::Final)
        } else {
            Some(ResultRound::Heats)
        };
        let placing: Vec<&ResultEntry> = driven
            .iter()
            .filter(|(heat, _)| round_of(heat).is_none() || round_of(heat) == counted)
            .map(|(heat, position)| &heat.entries[*position])
            .collect();
        (runs, self.race_spread_of(&placing))
    }

    /// The spread that places entry `index` of a race or a heat in a
    /// consistency race, with its time penalties on top; `None` while it
    /// is not rated.
    pub(crate) fn consistency_score(&self, index: usize) -> Option<Duration> {
        let entry = &self.entries[index];
        race_spread([spread_laps(entry).as_slice()]).score(millis(entry.penalty_s))
    }
}

/// The laps of `entry` a consistency race looks at, as the race does: none
/// off pace but the first, which counts nowhere anyway.
pub(crate) fn spread_laps(entry: &ResultEntry) -> Vec<Duration> {
    let laps = entry.lap_times_s.iter().enumerate();
    laps.filter(|&(index, _)| index == 0 || !entry.is_off_pace(index))
        .map(|(_, &time)| millis(time))
        .collect()
}

fn millis(seconds: f64) -> Duration {
    Duration::from_millis((seconds * 1_000.0).round().max(0.0) as u64)
}

fn seconds(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 1_000_000.0).round() / 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::tests::sample;
    use crate::results::{ResultDriver, ResultEvent, ResultHeat, ResultPitStop, ResultTimedLap};

    /// A race with one entry on lane 1 of these laps, ending at the race
    /// clock their sum says.
    fn race(laps: &[f64]) -> RaceResult {
        let mut result = sample();
        result.entries.truncate(1);
        let entry = &mut result.entries[0];
        entry.lane = Some(1);
        entry.lap_times_s = laps.to_vec();
        entry.laps = laps.len();
        entry.time_s = Some(laps.iter().sum());
        entry.penalty_s = 0.0;
        let mut end = 0.0;
        entry.timed_laps = laps
            .iter()
            .map(|&time_s| {
                end += time_s;
                ResultTimedLap {
                    time_s,
                    end_s: end,
                    off_pace: false,
                }
            })
            .collect();
        result.events.clear();
        result
    }

    fn event(kind: ResultEventKind, at_s: f64) -> ResultEvent {
        let mut event = sample().events[0].clone();
        event.kind = kind;
        event.at_s = at_s;
        event.lane = None;
        event
    }

    const EVEN: [f64; 7] = [6.0, 4.0, 4.2, 4.0, 4.2, 4.0, 4.2];

    #[test]
    fn a_run_is_rated_without_its_first_lap() {
        let rating = race(&EVEN).consistency(50, &[]);
        assert_eq!(
            rating,
            [EntryConsistency {
                spread_s: Some(0.1),
                counted: 6,
                left_out: 1,
                race_spread_s: None,
            }]
        );
    }

    #[test]
    fn fewer_than_five_counted_laps_are_not_rated() {
        let rating = race(&EVEN[..5]).consistency(50, &[]);
        assert_eq!((rating[0].spread_s, rating[0].counted), (None, 4));
    }

    #[test]
    fn laps_with_a_pit_stop_are_left_out() {
        let mut result = race(&[6.0, 4.0, 4.2, 4.0, 7.0, 4.2, 4.0, 4.2]);
        result.entries[0].pit_stops = vec![ResultPitStop {
            lap: 4,
            at_s: 22.2,
            stood_s: 2.5,
        }];
        let laps = result.rated_laps(0);
        assert!(laps[4].disturbed);
        assert_eq!(laps.iter().filter(|lap| lap.disturbed).count(), 1);
        let rating = result.consistency(90, &[]);
        assert_eq!((rating[0].spread_s, rating[0].left_out), (Some(0.1), 2));
    }

    #[test]
    fn laps_the_run_was_paused_in_are_left_out() {
        let mut result = race(&[6.0, 4.0, 4.2, 9.0, 4.2, 4.0, 4.2, 4.0]);
        // Paused 5 s after lap 3 began at 14.2 s; the lap ran on.
        result.events.push(event(ResultEventKind::Chaos, 15.0));
        let laps = result.rated_laps(0);
        assert_eq!(
            laps.iter().map(|lap| lap.disturbed).collect::<Vec<_>>(),
            [false, false, false, true, false, false, false, false]
        );
        let rating = result.consistency(500, &[]);
        assert_eq!((rating[0].spread_s, rating[0].counted), (Some(0.1), 6));
    }

    #[test]
    fn results_saved_before_laps_were_kept_as_timed_find_pauses_by_the_total() {
        let mut result = race(&[6.0, 4.0, 4.2, 9.0, 4.2, 4.0, 4.2, 4.0]);
        result.entries[0].timed_laps.clear();
        // The car crossed the line first 1.5 s after the start signal.
        result.entries[0].time_s = Some(39.6 + 1.5);
        result.events.push(event(ResultEventKind::Chaos, 16.5));
        let laps = result.rated_laps(0);
        assert!(laps[3].disturbed);
        assert_eq!(laps.iter().filter(|lap| lap.disturbed).count(), 1);
    }

    #[test]
    fn a_lap_timed_afresh_after_a_pause_counts() {
        // The race clock stopped during the pause at 10 s, and the next
        // lap was timed from its end: it ends 4.2 s after the pause began.
        let mut result = race(&[6.0, 4.0, 4.2, 4.0, 4.2, 4.0, 4.2]);
        result.events.push(event(ResultEventKind::Pause, 10.0));
        assert!(result.rated_laps(0).iter().all(|lap| !lap.disturbed));
    }

    #[test]
    fn outliers_follow_the_threshold() {
        let result = race(&[6.0, 4.0, 4.2, 4.0, 6.5, 4.2, 4.0, 4.2]);
        // Median 4.2 s: 6.5 s is more than 50 % slower, not more than 60 %.
        assert_eq!(result.consistency(50, &[])[0].left_out, 2);
        assert_eq!(result.consistency(60, &[])[0].left_out, 1);
    }

    #[test]
    fn corrected_laps_are_rated() {
        let mut result = race(&[6.0, 4.0, 8.4, 4.0, 4.2, 4.0, 4.2]);
        result
            .correct(
                crate::results::PenaltyTarget {
                    run: None,
                    lane: Some(1),
                    driver: Some(7),
                },
                crate::result_corrections::ResultCorrectionKind::SplitLap { lap: 3 },
            )
            .unwrap();
        assert_eq!(result.entries[0].lap_times_s.len(), 8);
        let rating = result.consistency(50, &[]);
        assert_eq!((rating[0].counted, rating[0].left_out), (7, 1));
    }

    #[test]
    fn practice_finds_pauses_by_its_passes() {
        let mut result = race(&[6.0, 4.0, 9.0, 4.0, 4.2, 4.0, 4.2]);
        result.kind = ResultKind::Practice;
        result.entries[0].timed_laps.clear();
        result.entries[0].time_s = None;
        let mut at = 1.0;
        for &time in &result.entries[0].lap_times_s.clone() {
            at += time;
            let mut pass = event(ResultEventKind::Pass, at);
            pass.lane = Some(1);
            pass.pass = Some(PassStatus::Lap);
            result.events.push(pass);
        }
        result.events.push(event(ResultEventKind::Pause, 13.0));
        let laps = result.rated_laps(0);
        assert!(laps[2].disturbed);
        assert_eq!(laps.iter().filter(|lap| lap.disturbed).count(), 1);
    }

    #[test]
    fn a_consistency_race_shows_what_placed_each_entry() {
        let mut result = race(&EVEN);
        result.ranking = ResultRanking::Consistency;
        result.entries[0].penalty_s = 2.0;
        let rating = result.consistency(50, &[]);
        assert_eq!(rating[0].race_spread_s, Some(2.1));
        result.entries[0].lap_times_s.truncate(5);
        assert_eq!(result.consistency(50, &[])[0].race_spread_s, None);
    }

    #[test]
    fn a_penalty_after_the_run_places_a_consistency_race_again() {
        let mut result = race(&EVEN);
        let mut second = result.entries[0].clone();
        second.position = 2;
        second.lane = Some(2);
        second.driver = None;
        second.lap_times_s = vec![6.0, 4.0, 4.4, 4.0, 4.4, 4.0, 4.4];
        result.entries.push(second);
        result.ranking = ResultRanking::Consistency;
        result
            .give_penalty(
                crate::results::PenaltyTarget {
                    run: None,
                    lane: Some(1),
                    driver: Some(7),
                },
                crate::results::ResultPenaltyKind::Time { time_ms: 500 },
                None,
            )
            .unwrap();
        let lanes: Vec<_> = result.entries.iter().map(|entry| entry.lane).collect();
        assert_eq!(lanes, [Some(2), Some(1)]);
        assert_eq!(result.entries[0].position, 1);
    }

    fn heat(number: usize, round: ResultRound, driver: i64, laps: &[f64]) -> RaceResult {
        let mut result = race(laps);
        result.kind = ResultKind::Heat;
        result.heat = Some(ResultHeat { number, round });
        result.entries[0].driver = Some(ResultDriver {
            id: driver,
            name: format!("Driver {driver}"),
            short_name: String::new(),
            birth_year: None,
        });
        result
    }

    #[test]
    fn the_overall_result_rates_every_heat_of_the_driver() {
        let mut overall = race(&[]);
        overall.kind = ResultKind::Meeting;
        overall.entries[0].lane = None;
        overall.entries[0].lap_times_s.clear();
        overall.entries[0].timed_laps.clear();
        let heats = [
            heat(1, ResultRound::Heats, 7, &[6.0, 4.0, 4.2, 4.0]),
            heat(2, ResultRound::Heats, 8, &[6.0, 3.0, 3.0, 3.0]),
            heat(3, ResultRound::Heats, 7, &[6.0, 4.2, 4.0, 4.2]),
        ];
        let rating = overall.consistency(50, &heats);
        assert_eq!(
            (rating[0].spread_s, rating[0].counted, rating[0].left_out),
            (Some(0.1), 6, 2)
        );
        let mut disqualified = heats.clone();
        disqualified[2].entries[0].disqualified = true;
        assert_eq!(overall.consistency(50, &disqualified)[0].counted, 3);
        overall.ranking = ResultRanking::Consistency;
        let mut heats = heats.to_vec();
        for heat in &mut heats {
            heat.ranking = ResultRanking::Consistency;
        }
        assert_eq!(overall.consistency(50, &heats)[0].race_spread_s, Some(0.1));
        // A finalist is placed by the final alone.
        heats.push(heat(
            4,
            ResultRound::Final,
            7,
            &[6.0, 4.0, 4.0, 4.0, 4.0, 4.0],
        ));
        let rating = overall.consistency(50, &heats);
        assert_eq!(rating[0].race_spread_s, Some(0.0));
        assert_eq!(rating[0].counted, 11);
    }
}
