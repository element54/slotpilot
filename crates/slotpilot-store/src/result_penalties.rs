//! Penalties in results: those given during a run, as saved with it, and
//! those race control gives or takes back after the run, which change the
//! saved result at once.

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};

use crate::results::{
    RaceResult, ResultDriver, ResultEntry, ResultEvent, ResultEventKind, ResultKind, ResultRanking,
    Stint,
};

/// What a penalty takes; times in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ResultPenaltyKind {
    /// Added to the driver's total time.
    Time { time_ms: u64 },
    /// Taken off the driver's laps; in qualifying, the best laps struck.
    Laps { laps: usize },
    /// A stop-and-go; `replacement_ms` is added to the total if it is not
    /// served.
    StopAndGo { replacement_ms: u64 },
    /// Classified last.
    Disqualified {},
}

impl ResultPenaltyKind {
    /// Whether it takes nothing, which the result schema refuses: a time,
    /// laps or a stop-and-go's replacement of 0. A stop-and-go needs a
    /// replacement above 0 as the race profile's `replacement_s` does, or
    /// one not served would cost nothing.
    pub fn is_nothing(self) -> bool {
        match self {
            Self::Time { time_ms } => time_ms == 0,
            Self::Laps { laps } => laps == 0,
            Self::StopAndGo { replacement_ms } => replacement_ms == 0,
            Self::Disqualified {} => false,
        }
    }
}

/// Where a penalty stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema), schema(as = PenaltyStatus))]
#[serde(rename_all = "snake_case")]
pub enum ResultPenaltyStatus {
    /// In force.
    Active,
    /// A stop-and-go still to serve (only while the run is under way).
    Pending,
    /// A stop-and-go the driver served.
    Served,
    /// A stop-and-go not served: its replacement time applies.
    Replaced,
    /// Taken back; it has no effect.
    Revoked,
}

/// Who gave a penalty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum PenaltySource {
    RaceControl,
    /// The race profile, for a false start.
    FalseStart,
    /// The race profile, for pressing the lane's chaos button.
    Chaos,
    /// The race profile, for a pit stop beyond the most allowed or one
    /// missing of those required.
    PitStops,
    /// The race profile, for breaking a rule of driver changes.
    DriverChanges,
}

/// A penalty in a result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultPenalty {
    /// Counting from 0 in the order given.
    pub id: usize,
    /// The entry it is for: its lane (counting from 1; `None` in the
    /// overall result of a race in heats) and driver.
    pub lane: Option<usize>,
    pub driver: Option<ResultDriver>,
    pub penalty: ResultPenaltyKind,
    pub status: ResultPenaltyStatus,
    /// The driver's laps when it was given.
    pub lap: usize,
    /// The race clock when it was given; `None` if given after the run.
    pub at_s: Option<f64>,
    /// The name of the catalog entry it came from, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub source: PenaltySource,
    /// The run of a qualifying of several it is for, counting from 1; its
    /// `lane` is then the lane of that run. Missing in any other run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<usize>,
}

/// The entry of a result a penalty is for: its lane and driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PenaltyTarget {
    /// Counting from 1; `None` in the overall result of a race in heats.
    pub lane: Option<usize>,
    pub driver: Option<i64>,
    /// Which of its runs, counting from 1, in a qualifying of several;
    /// `None`: the last it drove in.
    pub run: Option<usize>,
}

impl PenaltyTarget {
    pub(crate) fn matches(&self, lane: Option<usize>, driver: Option<&ResultDriver>) -> bool {
        self.lane == lane && self.driver == driver.map(|driver| driver.id)
    }
}

/// Why a penalty could not be given or taken back in a result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultPenaltyError {
    /// Practice has no penalties.
    NoPenalties,
    /// This kind of penalty does not exist in this kind of result: time
    /// penalties and stop-and-gos in qualifying; anything but
    /// disqualification in the overall result of a race in heats (time and
    /// laps go on its heats).
    NotAllowed,
    UnknownEntry,
    UnknownPenalty,
    /// The penalty was already taken back.
    Revoked,
}

impl RaceResult {
    /// Gives `penalty` after the run to the entry `target`, and classifies
    /// the result again. A stop-and-go can no longer be served, so its
    /// replacement applies at once. Returns the penalty's id.
    pub fn give_penalty(
        &mut self,
        target: PenaltyTarget,
        penalty: ResultPenaltyKind,
        name: Option<String>,
    ) -> Result<usize, ResultPenaltyError> {
        let allowed = match (self.kind, penalty) {
            (ResultKind::Practice, _) => return Err(ResultPenaltyError::NoPenalties),
            (_, ResultPenaltyKind::Disqualified {}) => true,
            (ResultKind::Meeting, _) => false,
            (
                ResultKind::Qualifying,
                ResultPenaltyKind::Time { .. } | ResultPenaltyKind::StopAndGo { .. },
            ) => false,
            _ => true,
        };
        if !allowed {
            return Err(ResultPenaltyError::NotAllowed);
        }
        let index = self
            .entry_of(target)
            .ok_or(ResultPenaltyError::UnknownEntry)?;
        let stint = self
            .stint_of(index, target)
            .ok_or(ResultPenaltyError::UnknownEntry)?;
        let entry = &self.entries[index];
        let id = self.penalties.iter().map(|p| p.id + 1).max().unwrap_or(0);
        let status = match penalty {
            ResultPenaltyKind::StopAndGo { .. } => ResultPenaltyStatus::Replaced,
            _ => ResultPenaltyStatus::Active,
        };
        let lap = match stint.run {
            Some(_) => stint.laps.len(),
            None => self.gross_laps(index),
        };
        self.penalties.push(ResultPenalty {
            id,
            lane: stint.lane,
            driver: entry.driver.clone(),
            penalty,
            status,
            lap,
            at_s: None,
            name,
            source: PenaltySource::RaceControl,
            run: stint.run,
        });
        self.add_time(index, effect_time(penalty, status));
        self.log_after(ResultEventKind::Penalty, index, &stint, Some(id), None);
        self.classify(index);
        Ok(id)
    }

    /// Takes the penalty `id` back after the run and classifies the result
    /// again.
    pub fn revoke_penalty(&mut self, id: usize) -> Result<(), ResultPenaltyError> {
        let at = self.penalties.iter().position(|p| p.id == id);
        let at = at.ok_or(ResultPenaltyError::UnknownPenalty)?;
        let record = &self.penalties[at];
        if record.status == ResultPenaltyStatus::Revoked {
            return Err(ResultPenaltyError::Revoked);
        }
        let time = effect_time(record.penalty, record.status);
        let found = self.meant(record.run, record.lane, record.driver.as_ref());
        self.penalties[at].status = ResultPenaltyStatus::Revoked;
        if let Some((index, stint)) = found {
            self.add_time(index, -time);
            let kind = ResultEventKind::PenaltyRevoked;
            self.log_after(kind, index, &stint, Some(id), None);
            self.classify(index);
        }
        Ok(())
    }

    /// Puts penalty `id` of the race, taken back since, in force again as
    /// it was, a stop-and-go with its replacement, and classifies the
    /// result again; to see what it was like before.
    pub(crate) fn give_penalty_again(&mut self, id: usize) {
        let of_race = |p: &ResultPenalty| {
            p.id == id && p.at_s.is_some() && p.status == ResultPenaltyStatus::Revoked
        };
        let Some(at) = self.penalties.iter().position(of_race) else {
            return;
        };
        let record = &mut self.penalties[at];
        record.status = match record.penalty {
            ResultPenaltyKind::StopAndGo { .. } => ResultPenaltyStatus::Replaced,
            _ => ResultPenaltyStatus::Active,
        };
        let time = effect_time(record.penalty, record.status);
        let record = &self.penalties[at];
        if let Some((index, _)) = self.meant(record.run, record.lane, record.driver.as_ref()) {
            self.add_time(index, time);
            self.classify(index);
        }
    }

    /// Adds `seconds` (negative: takes them off) to an entry's penalty
    /// time and total.
    fn add_time(&mut self, index: usize, seconds: f64) {
        if seconds == 0.0 {
            return;
        }
        let entry = &mut self.entries[index];
        entry.penalty_s = round_ms((entry.penalty_s + seconds).max(0.0));
        entry.time_s = entry.time_s.map(|time| round_ms(time + seconds));
    }

    /// An event after the run about a penalty or a correction, at the
    /// race clock the run (that of `stint`) ended with.
    pub(crate) fn log_after(
        &mut self,
        kind: ResultEventKind,
        index: usize,
        stint: &Stint,
        penalty: Option<usize>,
        correction: Option<usize>,
    ) {
        let lap = self.gross_laps(index);
        let at_s = self
            .events
            .iter()
            .filter(|event| event.run == stint.run)
            .map(|event| event.at_s)
            .fold(0.0, f64::max);
        self.events.push(ResultEvent {
            lanes: Vec::new(),
            tires: None,
            kind,
            at_s,
            lap,
            lane: stint.lane,
            time_s: None,
            duration_s: None,
            position: None,
            pass: None,
            place: None,
            penalty,
            correction,
            sector: None,
            speed_m_s: None,
            driver: None,
            device: None,
            by: None,
            run: stint.run,
        });
    }

    /// Brings entry `index` in line with its penalties (laps taken off or
    /// struck, disqualification), then orders the entries again and
    /// renumbers them.
    pub(crate) fn classify(&mut self, index: usize) {
        let kind = self.kind;
        let gross = self.gross_laps(index);
        let stints = self.entries[index].stints();
        let mut struck = vec![0; stints.len()];
        let mut disqualified = false;
        for (stint, laps) in stints.iter().zip(&mut struck) {
            let mine = self.penalties.iter().filter(|penalty| {
                penalty.run == stint.run
                    && self.is_for(index, stint.run, penalty.lane, penalty.driver.as_ref())
                    && penalty.status == ResultPenaltyStatus::Active
            });
            for penalty in mine {
                match penalty.penalty {
                    ResultPenaltyKind::Laps { laps: more } => {
                        *laps = usize::saturating_add(*laps, more)
                    }
                    ResultPenaltyKind::Disqualified {} => disqualified = true,
                    _ => {}
                }
            }
        }
        let laps = struck.iter().copied().fold(0, usize::saturating_add);
        let entry = &mut self.entries[index];
        entry.laps_deducted = laps;
        entry.disqualified = disqualified;
        if !entry.runs.is_empty() {
            entry.set_best_of_runs(&struck);
        } else if kind == ResultKind::Qualifying {
            entry.set_best_lap(entry.best_beyond_laps(), laps);
        } else if kind != ResultKind::Meeting {
            entry.laps = gross.saturating_sub(laps);
        }
        // A consistency race places by the spread first, while rated.
        let consistency = matches!(kind, ResultKind::Race | ResultKind::Heat)
            && self.ranking == ResultRanking::Consistency;
        // A knock-out race places those still in first, then the last to
        // go out; the disqualified, who are last, by distance.
        let knockout = self.ranking == ResultRanking::Knockout;
        // A tournament bracket places by its duels.
        let bracket = (kind == ResultKind::Meeting && self.ranking == ResultRanking::Bracket)
            .then(|| self.bracket_standings())
            .flatten();
        let scores: Vec<Option<std::time::Duration>> = (0..self.entries.len())
            .map(|index| consistency.then(|| self.consistency_score(index)).flatten())
            .collect();
        // Laps added by hand have no time: on the same laps they come
        // after laps driven.
        let added: Vec<bool> = (0..self.entries.len())
            .map(|index| {
                matches!(kind, ResultKind::Race | ResultKind::Heat)
                    && self.lap_adjustment(index) > 0
            })
            .collect();
        let mut order: Vec<(usize, ResultEntry)> = std::mem::take(&mut self.entries)
            .into_iter()
            .enumerate()
            .collect();
        order.sort_by(|(a_position, a), (b_position, b)| {
            let by_spread = if consistency {
                let (a_score, b_score) = (scores[*a_position], scores[*b_position]);
                a_score
                    .is_none()
                    .cmp(&b_score.is_none())
                    .then(a_score.cmp(&b_score))
            } else if knockout && !(a.disqualified && b.disqualified) {
                let out = |entry: &ResultEntry| entry.knocked_out.map(|out| Reverse(out.at_s));
                a.knocked_out
                    .is_some()
                    .cmp(&b.knocked_out.is_some())
                    .then_with(|| {
                        out(a)
                            .zip(out(b))
                            .map_or(std::cmp::Ordering::Equal, |(a, b)| b.0.total_cmp(&a.0))
                    })
            } else if let Some(bracket) = &bracket {
                let key = |position: usize| {
                    bracket[position].map_or((usize::MAX, usize::MAX), |standing| {
                        (standing.place.from, standing.seed)
                    })
                };
                key(*a_position).cmp(&key(*b_position))
            } else {
                std::cmp::Ordering::Equal
            };
            let rank = match kind {
                ResultKind::Qualifying => a.best_lap_s.is_none().cmp(&b.best_lap_s.is_none()).then(
                    a.best_lap_s
                        .unwrap_or_default()
                        .total_cmp(&b.best_lap_s.unwrap_or_default()),
                ),
                // Its order comes from heats and final; only
                // disqualification moves a driver.
                ResultKind::Meeting => std::cmp::Ordering::Equal,
                _ => Reverse(a.laps)
                    .cmp(&Reverse(b.laps))
                    .then(Reverse(a.metre_lap.unwrap_or(0)).cmp(&Reverse(b.metre_lap.unwrap_or(0))))
                    .then(added[*a_position].cmp(&added[*b_position]))
                    .then(a.time_s.is_none().cmp(&b.time_s.is_none()))
                    .then(
                        a.time_s
                            .unwrap_or_default()
                            .total_cmp(&b.time_s.unwrap_or_default()),
                    ),
            };
            a.disqualified
                .cmp(&b.disqualified)
                .then(by_spread)
                .then(rank)
                .then(a_position.cmp(b_position))
        });
        self.entries = order
            .into_iter()
            .enumerate()
            .map(|(position, (before, mut entry))| {
                entry.position = position + 1;
                if let Some(bracket) = &bracket {
                    entry.shared_place = bracket[before]
                        .map(|standing| standing.place)
                        .filter(|place| place.to > place.from)
                        .map(Into::into);
                }
                entry
            })
            .collect();
    }
}

impl RaceResult {
    /// The entry `target` means, if it is the only one it can mean.
    pub(crate) fn entry_of(&self, target: PenaltyTarget) -> Option<usize> {
        let mut found = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                // Whoever drove in several runs is told by who they are:
                // their lane is only that of the best lap.
                let driver = entry.driver.as_ref();
                let lane = match (driver, &entry.runs[..]) {
                    (Some(_), [_, ..]) => target.lane,
                    _ => entry.lane,
                };
                let runs = &mut entry.runs.iter();
                target.matches(lane, driver)
                    && target.run.is_none_or(|run| runs.any(|r| r.run == run))
            })
            .map(|(index, _)| index);
        found.next().filter(|_| found.next().is_none())
    }

    /// The laps of entry `index` that `target` means: those of its run, or
    /// of the last run of the entry; all, unless the qualifying had
    /// several.
    pub(crate) fn stint_of(&self, index: usize, target: PenaltyTarget) -> Option<Stint> {
        let mut stints = self.entries[index].stints().into_iter();
        match target.run {
            Some(run) => stints.find(|stint| stint.run == Some(run)),
            None => stints.next_back(),
        }
    }

    /// Whether a penalty or correction of `driver` on `lane` in run `run`
    /// is for entry `index`.
    pub(crate) fn is_for(
        &self,
        index: usize,
        run: Option<usize>,
        lane: Option<usize>,
        driver: Option<&ResultDriver>,
    ) -> bool {
        let entry = &self.entries[index];
        let mut stints = entry.stints().into_iter();
        entry.driver.as_ref() == driver && stints.any(|s| (s.run, s.lane) == (run, lane))
    }

    /// The entry, with its laps, that a penalty or correction of `driver`
    /// on `lane` in run `run` is for.
    pub(crate) fn meant(
        &self,
        run: Option<usize>,
        lane: Option<usize>,
        driver: Option<&ResultDriver>,
    ) -> Option<(usize, Stint)> {
        let mut entries = 0..self.entries.len();
        let index = entries.find(|&index| self.is_for(index, run, lane, driver))?;
        let mut stints = self.entries[index].stints().into_iter();
        Some((index, stints.find(|stint| stint.run == run)?))
    }

    /// Entry `index`'s laps before any were taken off by penalties: in
    /// races and heats its lap times and the laps race control added or
    /// took off by hand.
    fn gross_laps(&self, index: usize) -> usize {
        let entry = &self.entries[index];
        match self.kind {
            ResultKind::Race | ResultKind::Heat => {
                let count = (entry.lap_times_s.len() as i64)
                    .saturating_add(entry.untimed_laps)
                    .saturating_add(self.lap_adjustment(index));
                usize::try_from(count).unwrap_or(0)
            }
            _ => entry.laps,
        }
    }
}

/// The seconds a penalty in `status` adds to the total.
fn effect_time(penalty: ResultPenaltyKind, status: ResultPenaltyStatus) -> f64 {
    let ms = match (penalty, status) {
        (ResultPenaltyKind::Time { time_ms }, ResultPenaltyStatus::Active) => time_ms,
        (ResultPenaltyKind::StopAndGo { replacement_ms }, ResultPenaltyStatus::Replaced) => {
            replacement_ms
        }
        _ => 0,
    };
    ms as f64 / 1_000.0
}

fn round_ms(seconds: f64) -> f64 {
    (seconds * 1_000.0).round() / 1_000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::results::tests::sample;

    #[test]
    fn a_penalty_of_nothing_is_one_without_time_laps_or_replacement() {
        use ResultPenaltyKind::*;
        for nothing in [
            Time { time_ms: 0 },
            Laps { laps: 0 },
            StopAndGo { replacement_ms: 0 },
        ] {
            assert!(nothing.is_nothing(), "{nothing:?}");
        }
        for something in [
            Time { time_ms: 1 },
            Laps { laps: 1 },
            StopAndGo { replacement_ms: 1 },
            Disqualified {},
        ] {
            assert!(!something.is_nothing(), "{something:?}");
        }
    }

    /// The sample's second entry: lane 1, no driver.
    const SECOND: PenaltyTarget = PenaltyTarget {
        run: None,
        lane: Some(1),
        driver: None,
    };
    /// The sample's winner: lane 2, driver 7.
    const WINNER: PenaltyTarget = PenaltyTarget {
        run: None,
        lane: Some(2),
        driver: Some(7),
    };

    fn lanes(result: &RaceResult) -> Vec<Option<usize>> {
        result.entries.iter().map(|entry| entry.lane).collect()
    }

    #[test]
    fn time_penalty_adds_to_total_and_logs_it() {
        let mut result = sample();
        let id = result
            .give_penalty(WINNER, ResultPenaltyKind::Time { time_ms: 2_500 }, None)
            .unwrap();
        assert_eq!(id, 0);
        let winner = &result.entries[0];
        assert_eq!((winner.time_s, winner.penalty_s), (Some(10.6), 2.5));
        let penalty = &result.penalties[0];
        assert_eq!(penalty.status, ResultPenaltyStatus::Active);
        assert_eq!((penalty.lap, penalty.at_s), (2, None));
        let event = result.events.last().unwrap();
        assert_eq!(
            (event.kind, event.lane, event.penalty),
            (ResultEventKind::Penalty, Some(2), Some(0))
        );
    }

    #[test]
    fn on_the_same_laps_the_longer_metre_lap_comes_first() {
        let mut result = sample();
        let marks = |result: &mut RaceResult, lane: usize, marks: u64| {
            for entry in &mut result.entries {
                if entry.lane == Some(lane) {
                    entry.metre_lap = Some(marks);
                }
            }
        };
        marks(&mut result, 1, 40);
        marks(&mut result, 2, 3);
        result
            .give_penalty(WINNER, ResultPenaltyKind::Laps { laps: 1 }, None)
            .unwrap();
        // Both have one lap now; 40 marks beat 3, though 8.1 s beats 9.5 s.
        assert_eq!(lanes(&result), [Some(1), Some(2)]);
        marks(&mut result, 1, 3);
        result.classify(0);
        assert_eq!(lanes(&result), [Some(2), Some(1)]);
    }

    #[test]
    fn lap_penalty_reorders_the_result() {
        let mut result = sample();
        result
            .give_penalty(
                WINNER,
                ResultPenaltyKind::Laps { laps: 1 },
                Some("Cutting".to_owned()),
            )
            .unwrap();
        // Both have one lap now; 8.1 s beats 9.5 s.
        assert_eq!(lanes(&result), [Some(2), Some(1)]);
        result
            .give_penalty(WINNER, ResultPenaltyKind::Laps { laps: 1 }, None)
            .unwrap();
        assert_eq!(lanes(&result), [Some(1), Some(2)]);
        let winner = &result.entries[1];
        assert_eq!(
            (winner.laps, winner.laps_deducted, winner.position),
            (0, 2, 2)
        );
        assert_eq!(result.penalties[0].name.as_deref(), Some("Cutting"));
    }

    #[test]
    fn laps_taken_off_add_up_saturating() {
        let mut result = sample();
        for laps in [usize::MAX - 1, 2] {
            result
                .give_penalty(WINNER, ResultPenaltyKind::Laps { laps }, None)
                .unwrap();
        }
        let winner = &result.entries[1];
        assert_eq!((winner.laps, winner.laps_deducted), (0, usize::MAX));
    }

    #[test]
    fn a_knockout_race_keeps_its_order_after_laps_are_taken_off() {
        let mut result = sample();
        result.ranking = ResultRanking::Knockout;
        result.entries[1].knocked_out = Some(crate::results::ResultKnockout {
            lap: 1,
            at_s: 9.5,
            section: 1,
        });
        result
            .give_penalty(WINNER, ResultPenaltyKind::Laps { laps: 2 }, None)
            .unwrap();
        // The winner was never knocked out: still first.
        assert_eq!(lanes(&result), [Some(2), Some(1)]);
        result
            .give_penalty(WINNER, ResultPenaltyKind::Disqualified {}, None)
            .unwrap();
        assert_eq!(lanes(&result), [Some(1), Some(2)]);
    }

    #[test]
    fn disqualified_entry_comes_last_until_taken_back() {
        let mut result = sample();
        let id = result
            .give_penalty(WINNER, ResultPenaltyKind::Disqualified {}, None)
            .unwrap();
        assert_eq!(lanes(&result), [Some(1), Some(2)]);
        assert!(result.entries[1].disqualified);
        result.revoke_penalty(id).unwrap();
        assert_eq!(lanes(&result), [Some(2), Some(1)]);
        assert!(!result.entries[0].disqualified);
        assert_eq!(result.penalties[0].status, ResultPenaltyStatus::Revoked);
        assert_eq!(
            result.events.last().map(|event| event.kind),
            Some(ResultEventKind::PenaltyRevoked)
        );
        assert_eq!(result.revoke_penalty(id), Err(ResultPenaltyError::Revoked));
        assert_eq!(
            result.revoke_penalty(5),
            Err(ResultPenaltyError::UnknownPenalty)
        );
    }

    #[test]
    fn stop_and_go_after_the_run_is_replaced_at_once() {
        let mut result = sample();
        let id = result
            .give_penalty(
                SECOND,
                ResultPenaltyKind::StopAndGo {
                    replacement_ms: 10_000,
                },
                None,
            )
            .unwrap();
        assert_eq!(result.penalties[id].status, ResultPenaltyStatus::Replaced);
        assert_eq!(result.entries[1].time_s, Some(19.5));
        assert_eq!(result.entries[1].penalty_s, 15.0);
        result.revoke_penalty(id).unwrap();
        assert_eq!(result.entries[1].time_s, Some(9.5));
        assert_eq!(result.entries[1].penalty_s, 5.0);
    }

    #[test]
    fn revoking_a_penalty_of_the_run_takes_its_time_back() {
        let mut result = sample();
        result.penalties.push(ResultPenalty {
            run: None,
            id: 0,
            lane: Some(1),
            driver: None,
            penalty: ResultPenaltyKind::Time { time_ms: 5_000 },
            status: ResultPenaltyStatus::Active,
            lap: 1,
            at_s: Some(6.0),
            name: None,
            source: PenaltySource::FalseStart,
        });
        result.revoke_penalty(0).unwrap();
        assert_eq!(result.entries[1].penalty_s, 0.0);
        assert_eq!(result.entries[1].time_s, Some(4.5));
    }

    #[test]
    fn qualifying_strikes_best_laps() {
        let mut result = sample();
        result.kind = ResultKind::Qualifying;
        result.entries[0].lap_times_s = vec![4.1, 4.0, 4.3];
        result.entries[0].laps = 3;
        result
            .give_penalty(WINNER, ResultPenaltyKind::Laps { laps: 1 }, None)
            .unwrap();
        let winner = &result.entries[0];
        assert_eq!((winner.laps, winner.best_lap_s), (3, Some(4.1)));
        // 4.1 s still beats 4.5 s; striking the other two leaves no lap.
        result
            .give_penalty(WINNER, ResultPenaltyKind::Laps { laps: 2 }, None)
            .unwrap();
        assert_eq!(result.entries[1].best_lap_s, None);
        assert_eq!(lanes(&result), [Some(1), Some(2)]);
        assert_eq!(
            result.give_penalty(WINNER, ResultPenaltyKind::Time { time_ms: 1_000 }, None),
            Err(ResultPenaltyError::NotAllowed)
        );
    }

    #[test]
    fn practice_and_unknown_entries_take_no_penalties() {
        let mut result = sample();
        let unknown = PenaltyTarget {
            run: None,
            lane: Some(2),
            driver: None,
        };
        assert_eq!(
            result.give_penalty(unknown, ResultPenaltyKind::Laps { laps: 1 }, None),
            Err(ResultPenaltyError::UnknownEntry)
        );
        result.kind = ResultKind::Practice;
        assert_eq!(
            result.give_penalty(WINNER, ResultPenaltyKind::Laps { laps: 1 }, None),
            Err(ResultPenaltyError::NoPenalties)
        );
    }

    #[test]
    fn overall_result_of_heats_only_takes_disqualification() {
        let mut result = sample();
        result.kind = ResultKind::Meeting;
        assert_eq!(
            result.give_penalty(WINNER, ResultPenaltyKind::Laps { laps: 1 }, None),
            Err(ResultPenaltyError::NotAllowed)
        );
        result
            .give_penalty(WINNER, ResultPenaltyKind::Disqualified {}, None)
            .unwrap();
        assert_eq!(lanes(&result), [Some(1), Some(2)]);
    }
}
