//! Running a race evening: the open evening (at most one, kept in the
//! database until race control finishes it, also over days) follows the
//! session. A run that begins while a section is next and of the same
//! kind becomes that section's run; its result saved makes the section
//! done and the next one next; a run thrown away leaves the section to
//! drive again. Whenever the session waits in setup and the next section
//! was not set up yet, its kind and race profile are chosen (and, for a
//! race after a qualifying of the evening, the start order by that
//! qualifying), so race control only starts. The final race and the
//! qualifying before it go to the series chosen in setup, other runs of
//! the evening to none. Since the evening's state is in the database, a
//! crash changes nothing: the interrupted run is offered as always, and
//! continued it is the section's run again.

use slotpilot_core::LockExt;
use slotpilot_store::{
    Evening, EveningError, EveningId, EveningSection, EveningTemplateId, ResultKind, RoundId,
    SectionKind, SectionStatus, SeriesId, utc_timestamp,
};

use crate::app::App;
use crate::protocol::{EveningDto, EveningSectionDto, SessionKind, StartOrder};
use crate::session::ResultChange;

/// The open evening as the service holds it.
#[derive(Debug, Default)]
pub struct EveningRuntime {
    pub open: Option<Evening>,
    /// The section last set up in the session; set up again only once
    /// the next section is another.
    applied: Option<usize>,
}

/// The kind of section a run of `kind` may be.
fn section_kind(kind: SessionKind) -> Option<SectionKind> {
    match kind {
        SessionKind::Practice => Some(SectionKind::Practice),
        SessionKind::Qualifying => Some(SectionKind::Qualifying),
        SessionKind::Race => Some(SectionKind::Race),
        SessionKind::Mini => None,
    }
}

fn session_kind(kind: SectionKind) -> SessionKind {
    match kind {
        SectionKind::Practice => SessionKind::Practice,
        SectionKind::Qualifying => SessionKind::Qualifying,
        SectionKind::Race => SessionKind::Race,
    }
}

/// What following the session did to the evening.
#[derive(Debug, Default)]
pub struct Followed {
    /// The runs of the evening: no result of them goes to the series
    /// chosen on its own.
    pub runs: Vec<String>,
    /// A section was done.
    pub done: bool,
}

/// What race control does to an evening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EveningAction {
    Skip(usize),
    Repeat(usize),
    Finish,
}

impl App {
    /// Reads the open evening from the database, e.g. at the start or
    /// after a restore.
    pub(crate) fn load_evening(&self) {
        let open = self.roster().db().open_evening().unwrap_or_else(|error| {
            tracing::error!("cannot read the open evening: {error}");
            None
        });
        *self.evening.lock_or_recover() = EveningRuntime {
            open,
            applied: None,
        };
    }

    /// The open evening, if there is one.
    #[cfg(test)]
    pub(crate) fn open_evening(&self) -> Option<Evening> {
        self.evening.lock_or_recover().open.clone()
    }

    fn save_evening(&self, evening: &Evening) {
        if let Err(error) = self.roster().db().save_evening(evening) {
            tracing::error!("cannot write the evening: {error}");
        }
    }

    /// Follows the session: the run under way or just over (`run`, of
    /// `kind`) and the results saved or thrown away (`changes`).
    pub(crate) fn follow_evening(
        &self,
        run: Option<&str>,
        kind: SessionKind,
        changes: &[ResultChange],
    ) -> Followed {
        let mut runtime = self.evening.lock_or_recover();
        let Some(evening) = runtime.open.as_mut() else {
            return Followed::default();
        };
        let mut changed = false;
        let mut done = false;
        if let Some(run) = run {
            changed |= evening.run_began(run, section_kind(kind));
        }
        for change in changes {
            match change {
                ResultChange::Save { run, result, .. } if result.kind != ResultKind::Heat => {
                    if evening.run_saved(run).is_some() {
                        changed = true;
                        done = true;
                    }
                }
                ResultChange::Save { .. } | ResultChange::ForgetHeat { .. } => {}
                ResultChange::Forget { run, .. } => changed |= evening.run_forgotten(run),
                // Resolved before by `App::missing_results`.
                ResultChange::SaveIfMissing { .. } | ResultChange::Name { .. } => {}
            }
        }
        if run.is_none() {
            changed |= evening.run_gone();
        }
        let runs = evening
            .sections
            .iter()
            .filter_map(|section| section.run.clone())
            .chain(evening.running.as_ref().map(|running| running.run.clone()))
            .collect();
        if changed {
            runtime.applied = None;
            let evening = runtime.open.clone().expect("open");
            drop(runtime);
            self.save_evening(&evening);
        }
        Followed { runs, done }
    }

    /// Assigns the evening's final race and the qualifying before it to
    /// the series chosen in setup, once the final race is driven, and
    /// again after one of them was repeated. Answers the setup's next
    /// series choice if it changed: the round got its race, so the next
    /// results go to the next round, as for a race alone.
    pub(crate) fn assign_evening_series(&self) -> Option<Option<crate::protocol::SeriesChoice>> {
        let choice = self.series_choice();
        let mut runtime = self.evening.lock_or_recover();
        let evening = runtime.open.as_mut()?;
        let before = evening.series.is_some();
        let assigned = self.roster().db().assign_evening_series(
            evening,
            choice.map(|choice| (SeriesId(choice.series), choice.round.map(RoundId))),
        );
        match assigned {
            Ok(true) => {
                let evening = evening.clone();
                drop(runtime);
                self.save_evening(&evening);
                (!before && evening.series.is_some()).then(|| {
                    choice.map(|choice| crate::protocol::SeriesChoice {
                        round: None,
                        ..choice
                    })
                })
            }
            Ok(false) => None,
            Err(error) => {
                tracing::warn!("the evening's final race was not assigned to the series: {error}");
                None
            }
        }
    }

    /// Sets the next section up in the session if it waits in setup and
    /// the section is not set up yet. Answers whether it did.
    pub(crate) fn apply_evening_section(&self) -> bool {
        let (index, section, after_qualifying) = {
            let runtime = self.evening.lock_or_recover();
            let Some(evening) = runtime.open.as_ref() else {
                return false;
            };
            let Some(index) = evening.current else {
                return false;
            };
            if runtime.applied == Some(index) || evening.running.is_some() {
                return false;
            }
            (
                index,
                evening.sections[index].clone(),
                evening.qualifying_before(index).is_some(),
            )
        };
        {
            let mut session = self.session();
            if !session.waits_in_setup() {
                return false;
            }
            if let Err(error) = session.select_kind(session_kind(section.kind)) {
                tracing::warn!("cannot set up the evening's next section: {error:?}");
            }
            if let Err(error) = session.select_race(&section.race_profile) {
                tracing::warn!(
                    "the race profile {} of the evening's next section is missing: {error:?}",
                    section.race_profile
                );
            }
            if section.kind == SectionKind::Race
                && after_qualifying
                && session.setup_choices().order != StartOrder::Qualifying
                && let Err(error) = session.set_start_order(StartOrder::Qualifying)
            {
                tracing::warn!("cannot set the start order by the qualifying: {error:?}");
            }
        }
        self.evening.lock_or_recover().applied = Some(index);
        true
    }

    /// The open evening as the snapshot shows it.
    pub(crate) fn evening_dto(&self) -> Option<EveningDto> {
        let runtime = self.evening.lock_or_recover();
        let evening = runtime.open.as_ref()?;
        Some(EveningDto {
            id: evening.id,
            name: evening.name.clone(),
            sections: evening
                .sections
                .iter()
                .map(|section| EveningSectionDto {
                    kind: section.kind,
                    race_profile: section.race_profile.clone(),
                    profile_name: section.profile_name.clone(),
                    status: section.status,
                })
                .collect(),
            current: evening.current,
            running: evening.running.as_ref().map(|running| running.section),
        })
    }

    /// Begins an evening from template `template` (named after it unless
    /// `name` says otherwise); only in setup and while no other evening
    /// is open. Every race profile of the template must exist.
    pub fn start_evening(
        &self,
        template: EveningTemplateId,
        name: Option<String>,
    ) -> Result<Evening, StartError> {
        let template = self
            .roster()
            .db()
            .evening_template(template)
            .map_err(|error| StartError::Evening(error.into()))?
            .ok_or(StartError::Evening(EveningError::UnknownTemplate))?;
        let sections = {
            let session = self.session();
            if !session.waits_in_setup() {
                return Err(StartError::NotInSetup);
            }
            template
                .sections
                .iter()
                .map(|section| {
                    let profile_name = session
                        .race_profile_name(&section.race_profile)
                        .ok_or(StartError::UnknownProfile)?;
                    Ok(EveningSection {
                        kind: section.kind,
                        race_profile: section.race_profile.clone(),
                        profile_name,
                        status: SectionStatus::Pending,
                        run: None,
                    })
                })
                .collect::<Result<Vec<_>, _>>()?
        };
        let name = name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(template.name);
        let mut evening =
            Evening::new(&name, utc_timestamp(std::time::SystemTime::now()), sections);
        {
            let mut runtime = self.evening.lock_or_recover();
            if runtime.open.is_some() {
                return Err(StartError::Evening(EveningError::AlreadyOpen));
            }
            self.roster()
                .db()
                .create_evening(&mut evening)
                .map_err(StartError::Evening)?;
            *runtime = EveningRuntime {
                open: Some(evening.clone()),
                applied: None,
            };
        }
        self.publish();
        Ok(evening)
    }

    /// Skips or repeats a section of the open evening `id`, or finishes
    /// it.
    pub fn change_evening(&self, id: i64, action: EveningAction) -> Result<Evening, EveningError> {
        let evening = {
            let mut runtime = self.evening.lock_or_recover();
            let evening = match runtime.open.as_mut() {
                Some(evening) if evening.id == id => evening,
                _ => {
                    return Err(match self.roster().db().evening(EveningId(id))? {
                        Some(evening) if evening.has_begun() => EveningError::Finished,
                        // Of one planned the API does not tell yet.
                        _ => EveningError::UnknownEvening,
                    });
                }
            };
            match action {
                EveningAction::Skip(index) => evening.skip(index)?,
                EveningAction::Repeat(index) => evening.repeat(index)?,
                EveningAction::Finish => {
                    evening.finish(utc_timestamp(std::time::SystemTime::now()))?
                }
            }
            let evening = evening.clone();
            runtime.applied = None;
            evening
        };
        self.roster().db().save_evening(&evening)?;
        if action == EveningAction::Finish {
            // Finished early, its last race driven is the final.
            if let Some(Some(choice)) = self.assign_evening_series() {
                self.set_series_choice(Some(choice));
            }
            let finished = self.evening.lock_or_recover().open.take();
            let finished = finished.unwrap_or(evening);
            self.publish();
            return Ok(finished);
        }
        self.publish();
        Ok(evening)
    }

    /// Deletes evening `id`; the results of its runs stay.
    pub fn delete_evening(&self, id: i64) -> Result<(), EveningError> {
        {
            let mut runtime = self.evening.lock_or_recover();
            if runtime.open.as_ref().is_some_and(|open| open.id == id) {
                if runtime
                    .open
                    .as_ref()
                    .is_some_and(|open| open.running.is_some())
                {
                    return Err(EveningError::RunUnderWay);
                }
                *runtime = EveningRuntime::default();
            }
        }
        {
            let db = self.roster().db();
            // Of one planned the API does not tell yet.
            if !db.evening(EveningId(id))?.is_some_and(|it| it.has_begun()) {
                return Err(EveningError::UnknownEvening);
            }
            db.delete_evening(EveningId(id))?;
        }
        self.publish();
        Ok(())
    }
}

/// Why an evening did not begin.
#[derive(Debug)]
pub enum StartError {
    /// Something runs, or a run is offered for recovery.
    NotInSetup,
    /// A race profile of the template is missing.
    UnknownProfile,
    Evening(EveningError),
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;
    use std::sync::{Arc, Mutex};

    use serde_json::{Value, json};
    use slotpilot_cc::TrackEvent;
    use slotpilot_store::{
        Database, DriverInput, EveningTemplateInput, PointsScheme, Role, RoundInput, SeriesInput,
        TemplateSection,
    };

    use super::*;
    use crate::app::tests::{app, app_on, snapshot};

    const STAFF: Option<Role> = Some(Role::RaceControl);

    fn send(app: &App, message: Value) {
        let text = message.to_string();
        app.handle(&text, STAFF)
            .unwrap_or_else(|error| panic!("{text}: {error:?}"));
    }

    /// A template of practice, qualifying and two races.
    fn template(app: &App) -> EveningTemplateId {
        let section = |kind, profile: &str| TemplateSection {
            kind,
            race_profile: profile.to_owned(),
        };
        let template = app
            .roster()
            .db()
            .create_evening_template(&EveningTemplateInput {
                name: "Club night".to_owned(),
                sections: vec![
                    section(SectionKind::Practice, "laps-10"),
                    section(SectionKind::Qualifying, "time-5min"),
                    section(SectionKind::Race, "laps-10"),
                    section(SectionKind::Race, "laps-50"),
                ],
            })
            .unwrap();
        EveningTemplateId(template.id)
    }

    /// Anna on lane 0.
    fn anna(app: &App) {
        let id = app
            .roster()
            .db()
            .create_driver(&DriverInput::named("Anna", "ANN"))
            .unwrap()
            .id
            .0;
        send(
            app,
            json!({"type": "assign_lane", "lane": 0, "driver": id, "car": null}),
        );
    }

    /// Starts what is set up, drives two passes and ends it.
    fn drive(app: &App, events: &Receiver<TrackEvent>) {
        send(app, json!({"type": "start"}));
        for _ in 0..2 {
            send(app, json!({"type": "sim_pass", "lane": 0}));
            app.main_event(events.try_recv().unwrap());
        }
        if snapshot(app)["state"] != "over" {
            send(app, json!({"type": "pause"}));
            send(app, json!({"type": "end"}));
        }
    }

    fn statuses(app: &App) -> Vec<Value> {
        snapshot(app)["evening"]["sections"]
            .as_array()
            .unwrap()
            .iter()
            .map(|section| section["status"].clone())
            .collect()
    }

    #[test]
    fn an_evening_sets_up_its_sections_one_after_the_other() {
        let (app, events, _folder) = app();
        anna(&app);
        let template = template(&app);
        let evening = app.start_evening(template, None).unwrap();
        assert_eq!(evening.name, "Club night");
        assert_eq!(evening.sections[1].profile_name, "5 minutes");
        // Only one at a time.
        assert!(matches!(
            app.start_evening(template, None),
            Err(StartError::Evening(EveningError::AlreadyOpen))
        ));
        let shown = snapshot(&app);
        assert_eq!(shown["kind"], "practice");
        assert_eq!(shown["race_profile"]["id"], "laps-10");
        assert_eq!(shown["evening"]["current"], 0);
        assert_eq!(shown["evening"]["running"], Value::Null);

        drive(&app, &events);
        assert_eq!(snapshot(&app)["evening"]["running"], Value::Null);
        assert_eq!(statuses(&app)[0], "done");
        assert_eq!(snapshot(&app)["evening"]["current"], 1);
        // Set up only back in setup.
        send(&app, json!({"type": "back_to_setup"}));
        let shown = snapshot(&app);
        assert_eq!(shown["kind"], "qualifying");
        assert_eq!(shown["race_profile"]["id"], "time-5min");
        assert_eq!(shown["evening"]["running"], Value::Null);

        // Skipped: the race comes next, with the start order of the
        // qualifying only after one.
        app.change_evening(evening.id, EveningAction::Skip(1))
            .unwrap();
        let shown = snapshot(&app);
        assert_eq!(shown["kind"], "race");
        assert_eq!(app.session().setup_choices().order, StartOrder::Random);
        // Race control may choose otherwise for once: it stays chosen.
        send(&app, json!({"type": "select_kind", "kind": "mini"}));
        assert_eq!(snapshot(&app)["kind"], "mini");
        assert_eq!(statuses(&app), ["done", "skipped", "pending", "pending"]);
        send(&app, json!({"type": "select_kind", "kind": "race"}));
        drive(&app, &events);
        send(&app, json!({"type": "back_to_setup"}));
        assert_eq!(snapshot(&app)["race_profile"]["id"], "laps-50");

        // The qualifying after all.
        app.change_evening(evening.id, EveningAction::Repeat(1))
            .unwrap();
        assert_eq!(snapshot(&app)["kind"], "qualifying");
        drive(&app, &events);
        send(&app, json!({"type": "back_to_setup"}));
        assert_eq!(statuses(&app), ["done", "done", "done", "pending"]);
        assert_eq!(app.session().setup_choices().order, StartOrder::Qualifying);
        drive(&app, &events);
        send(&app, json!({"type": "back_to_setup"}));
        assert_eq!(snapshot(&app)["evening"]["current"], Value::Null);

        let finished = app
            .change_evening(evening.id, EveningAction::Finish)
            .unwrap();
        assert!(finished.finished_at.is_some());
        assert_eq!(snapshot(&app).get("evening"), None);
        assert!(app.open_evening().is_none());
        let overview = app.roster().db().evening_overview(&finished).unwrap();
        assert_eq!(overview.final_race, Some(3));
        assert_eq!(overview.rows.len(), 1);
        assert_eq!(overview.rows[0].place, Some(1));
        assert!(overview.rows[0].pole);
        assert!(matches!(
            app.change_evening(evening.id, EveningAction::Skip(3)),
            Err(EveningError::Finished)
        ));
    }

    #[test]
    fn the_final_race_and_its_qualifying_go_to_the_series_chosen() {
        let (app, events, _folder) = app();
        anna(&app);
        let (series, round) = {
            let db = app.roster().db();
            let series = db
                .create_series(&SeriesInput {
                    name: "Cup".to_owned(),
                    scheme: PointsScheme::f1(),
                    ..SeriesInput::default()
                })
                .unwrap();
            let round = db
                .add_round(SeriesId(series.id), &RoundInput::default())
                .unwrap();
            (series.id, round.0)
        };
        app.set_series_choice(Some(crate::protocol::SeriesChoice {
            series,
            round: Some(round),
        }));
        let evening = app.start_evening(template(&app), None).unwrap();
        for _ in 0..3 {
            drive(&app, &events);
            send(&app, json!({"type": "back_to_setup"}));
        }
        // Nothing assigned before the final race.
        let rounds = || {
            app.roster()
                .db()
                .series(SeriesId(series))
                .unwrap()
                .unwrap()
                .rounds
        };
        assert_eq!(rounds()[0].race, None);
        assert_eq!(rounds()[0].qualifying, None);
        drive(&app, &events);
        let shown = snapshot(&app);
        assert_eq!(shown["podium"]["series"]["name"], "Cup");
        let held = rounds();
        assert_eq!(held.len(), 1);
        assert!(held[0].race.is_some());
        assert!(held[0].qualifying.is_some());
        // The next results go to the next round.
        assert_eq!(app.series_choice().unwrap().round, None);
        let assigned = app.open_evening().unwrap().series.unwrap();
        assert_eq!(assigned.round, round);
        assert_eq!(assigned.race, app.open_evening().unwrap().sections[3].run);
        app.change_evening(evening.id, EveningAction::Finish)
            .unwrap();
    }

    #[test]
    fn an_evening_goes_on_after_a_restart_of_the_service() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, events) = app_on(&folder, db.clone());
        anna(&app);
        app.start_evening(template(&app), None).unwrap();
        send(&app, json!({"type": "start"}));
        send(&app, json!({"type": "sim_pass", "lane": 0}));
        app.main_event(events.try_recv().unwrap());
        app.tick();
        drop(app);

        let (app, events) = app_on(&folder, db.clone());
        assert_eq!(snapshot(&app)["evening"]["current"], 0);
        send(&app, json!({"type": "recover_run"}));
        assert_eq!(snapshot(&app)["evening"]["running"], 0);
        send(&app, json!({"type": "resume"}));
        send(&app, json!({"type": "sim_pass", "lane": 0}));
        app.main_event(events.try_recv().unwrap());
        send(&app, json!({"type": "end"}));
        assert_eq!(statuses(&app)[0], "done");
        send(&app, json!({"type": "back_to_setup"}));
        assert_eq!(snapshot(&app)["kind"], "qualifying");
        drop(app);

        // Kept until finished, also without a run.
        let (app, _events) = app_on(&folder, db);
        assert_eq!(snapshot(&app)["kind"], "qualifying");
        assert_eq!(statuses(&app)[0], "done");
    }
}
