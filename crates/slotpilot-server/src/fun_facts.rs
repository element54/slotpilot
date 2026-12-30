//! The fun facts of the slide show (`slotpilot_store::fun_facts`): those of
//! the day, kept and found anew once the day, the results, a lane's length
//! or the scale changes, and at most every [`MIN_AGE`] when only the lap log
//! does; and which of them is on, and which is asked for in the quiz, for
//! all displays alike.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slotpilot_core::LockExt;
use slotpilot_store::fun_facts::{
    FactRotation, FactSource, Found, FunFact, Quiz, Wanted, fun_facts,
};
use slotpilot_store::{ActivitySource, Day, LaneLengths, LocalTime, unix_seconds};

use crate::activity_api::ActivityState;
use crate::api::ApiError;

/// How old the facts may be while only the lap log changes.
const MIN_AGE: Duration = Duration::from_secs(600);

/// What the facts were found in.
struct Inputs {
    source: Arc<ActivitySource>,
    day: Day,
    lengths: LaneLengths,
    scale: Option<u32>,
}

struct Kept {
    inputs: Inputs,
    since: Instant,
    facts: Arc<Vec<Found>>,
}

#[derive(Clone)]
pub struct FunFactsState {
    activity: ActivityState,
    /// The scale of the cars, if all have the same.
    scale: Arc<dyn Fn() -> Option<u32> + Send + Sync>,
    /// Held while they are found, so displays that ask at once wait for one
    /// to do it.
    kept: Arc<Mutex<Option<Kept>>>,
    rotation: Arc<Mutex<FactRotation>>,
    min_age: Duration,
}

impl FunFactsState {
    pub fn new(activity: ActivityState, scale: Arc<dyn Fn() -> Option<u32> + Send + Sync>) -> Self {
        Self {
            activity,
            scale,
            kept: Arc::new(Mutex::new(None)),
            rotation: Arc::new(Mutex::new(FactRotation::default())),
            min_age: MIN_AGE,
        }
    }

    /// The fact and the question on, or others once they were on for
    /// `hold`, which is told whether a fact and a question are; each `None`
    /// if not `wanted` or while none fits. May block.
    pub fn turn(
        &self,
        hold: impl Fn(Wanted) -> Duration,
        wanted: Wanted,
    ) -> Result<(Option<FunFact>, Option<Quiz>), ApiError> {
        let facts = self.facts(unix_seconds(std::time::SystemTime::now()))?;
        let mut rotation = self.rotation.lock_or_recover();
        let on = rotation.turn(&facts, Instant::now(), hold, wanted);
        let fact = on.fact.map(|found| found.fact.clone());
        Ok((fact, on.quiz.and_then(|found| found.quiz.clone())))
    }

    /// The facts at `now`, in Unix seconds.
    fn facts(&self, now: i64) -> Result<Arc<Vec<Found>>, ApiError> {
        let time = LocalTime::of_this_computer();
        let inputs = Inputs {
            source: self.activity.source()?,
            day: time.day(now),
            lengths: self.activity.lengths(),
            scale: (self.scale)(),
        };
        let mut kept = self.kept.lock_or_recover();
        if let Some(kept) = kept.as_ref().filter(|kept| self.goes(kept, &inputs)) {
            return Ok(kept.facts.clone());
        }
        let facts = Arc::new(fun_facts(&FactSource {
            activity: &inputs.source,
            lengths: &inputs.lengths,
            scale: inputs.scale,
            now,
            time: &time,
            laps_in_minute: &|at| self.activity.laps_in_minute(at),
        }));
        *kept = Some(Kept {
            inputs,
            since: Instant::now(),
            facts: facts.clone(),
        });
        Ok(facts)
    }

    /// Whether the facts kept are still those of `inputs`.
    fn goes(&self, kept: &Kept, inputs: &Inputs) -> bool {
        let of = &kept.inputs;
        let laps = Arc::ptr_eq(&of.source, &inputs.source)
            || (of.source.same_results(&inputs.source) && kept.since.elapsed() < self.min_age);
        laps && of.day == inputs.day && of.lengths == inputs.lengths && of.scale == inputs.scale
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use slotpilot_store::Database;
    use slotpilot_store::lap_log::{FreeLap, FreeLaps};

    use super::*;
    use crate::statistics_api::StatisticsState;

    /// The first noon of 2027 in UTC.
    const NOW: i64 = 1_798_804_800;

    fn state(scale: Option<u32>) -> (Arc<Mutex<Database>>, FunFactsState) {
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let lengths = || LaneLengths::from_iter([("home".to_owned(), vec![Some(10_000)])]);
        let activity = ActivityState::new(
            StatisticsState::new(db.clone(), Default::default()),
            Arc::new(lengths),
        );
        (db, FunFactsState::new(activity, Arc::new(move || scale)))
    }

    /// Saves a race of 1,200 laps of 5 s on 10 m, two years ago today.
    fn save(db: &Mutex<Database>, name: &str) {
        let result = serde_json::from_value(json!({
            "format": "slotpilot.result",
            "version": 1,
            "kind": "race",
            "heat": null,
            "started_at": "2025-01-01T12:00:00Z",
            "ended_at": "2025-01-01T14:00:00Z",
            "track": {"id": "home", "name": "Home"},
            "race_profile": {"id": "laps", "name": "Laps"},
            "length": {"kind": "laps", "laps": 1200},
            "entries": [{
                "position": 1,
                "lane": 1,
                "driver": {"id": 1, "name": "Anna", "short_name": "ANN"},
                "car": null,
                "laps": 1200,
                "time_s": 6000.0,
                "best_lap_s": 5.0,
                "penalty_s": 0.0,
                "finished": true,
                "heats": null,
                "lap_times_s": vec![5.0; 1200]
            }],
            "events": []
        }))
        .unwrap();
        let db = db.lock_or_recover();
        db.save_result(name, &result).unwrap();
        while db.take_over_results(1_000, |_| false).unwrap().more {}
    }

    fn kinds(facts: &[Found]) -> Vec<&str> {
        let mut kinds: Vec<_> = facts.iter().map(|found| found.kind).collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds
    }

    #[test]
    fn the_facts_are_kept_until_the_day_or_the_results_change() {
        let (db, state) = state(Some(32));
        assert!(state.facts(NOW).unwrap().is_empty());
        save(&db, "one");
        // The other tests of the process move the stamp of the results too:
        // then they are rightly found anew.
        let stamp = || db.lock_or_recover().results_stamp();
        let before = stamp();
        let facts = state.facts(NOW).unwrap();
        assert_eq!(kinds(&facts), ["distance", "scaled_speed"]);
        let again = state.facts(NOW + 60).unwrap();
        assert!(Arc::ptr_eq(&facts, &again) || stamp() != before);
        let tomorrow = state.facts(NOW + 86_400).unwrap();
        assert!(!Arc::ptr_eq(&facts, &tomorrow));
        save(&db, "two");
        assert!(!Arc::ptr_eq(&tomorrow, &state.facts(NOW + 86_400).unwrap()));
    }

    #[test]
    fn laps_driven_meanwhile_do_not_have_them_found_anew_each_time() {
        let (db, mut state) = state(None);
        state.activity.set_min_age(Duration::ZERO);
        save(&db, "one");
        let stamp = || db.lock_or_recover().results_stamp();
        let before = stamp();
        let facts = state.facts(NOW).unwrap();
        let laps = FreeLaps {
            laps: vec![FreeLap {
                lane: 1,
                ended_ms: NOW * 1_000,
                time_ms: 5_000,
                device: None,
            }],
            track: ("home".into(), "Home".into()),
            ..FreeLaps::default()
        };
        db.lock_or_recover().log_free_laps(&laps).unwrap();
        let again = state.facts(NOW).unwrap();
        assert!(Arc::ptr_eq(&facts, &again) || stamp() != before);
        state.min_age = Duration::ZERO;
        assert!(!Arc::ptr_eq(&facts, &state.facts(NOW).unwrap()));
    }

    #[test]
    fn displays_get_one_fact_until_its_round_is_over() {
        let (db, state) = state(Some(32));
        let turn = |hold: Duration| {
            let wanted = Wanted {
                fact: true,
                quiz: true,
            };
            state.turn(|_| hold, wanted).unwrap()
        };
        assert_eq!(turn(Duration::ZERO), (None, None));
        save(&db, "one");
        let hour = Duration::from_secs(3_600);
        let on = turn(hour);
        // The two kinds there are, one told and the other asked for.
        let (Some(fact), Some(quiz)) = &on else {
            panic!("{on:?}");
        };
        assert_ne!(*fact, quiz.fact);
        assert_eq!(turn(hour), on);
        assert_ne!(turn(Duration::ZERO), on);
    }
}
