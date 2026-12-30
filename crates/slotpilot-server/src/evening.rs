//! Running a race evening: the open evening (at most one, kept in the
//! database until it is driven, also over days) follows the session.
//!
//! Beginning it sets up its track, its drivers and its first section, all
//! or nothing. A run that begins while a section is next and of the same
//! kind becomes that section's run; its result saved makes the section
//! done and the next one next; a run thrown away leaves the section to
//! drive again. Whenever the session waits in setup and the next section
//! was not set up yet, its kind and race profile are chosen (and, for a
//! race after a qualifying of the evening, the start order by that
//! qualifying, also if another was driven elsewhere since), so race control only starts. A run beside the plan, of
//! another kind than the section next, changes nothing of it: left, the
//! section is set up again. The drivers stay as race
//! control has them: the field in setup is who drives at the evening, and
//! nobody else's. Once nothing is left to drive and the last run was left,
//! the evening closes by itself; opened again, a section can be repeated.
//!
//! An evening of a series is a round of it from its beginning: its final
//! race and the qualifying before it go there, and why one does not is
//! told in the snapshot. Since the evening's state is in the database, a
//! crash changes nothing: the interrupted run is offered as always, and
//! continued it is the section's run again.

use slotpilot_core::LockExt;
use slotpilot_store::{
    Database, DbError, Evening, EveningError, EveningId, EveningInput, EveningSection,
    EveningStart, EveningStatus, EveningTemplateId, PlanError, ResultKind, RoundId, SectionKind,
    SectionStatus, SeriesError, SeriesId, TemplateSection, entrants_fit, utc_timestamp,
};

use crate::app::App;
use crate::protocol::{
    EntrantInput, EveningDto, EveningProblem, EveningSectionDto, EveningSeriesDto, SeriesChoice,
    SessionKind, Snapshot, StartOrder,
};
use crate::roster::EntrantError;
use crate::session::{DaySetup, ResultChange, SessionError, SetupChoices};

/// The open evening as the service holds it.
#[derive(Debug, Default)]
pub struct EveningRuntime {
    open: Option<Evening>,
    /// The evening closed last, shown until another run or evening begins.
    closed: Option<Evening>,
    /// What was set up as it closed, once back in setup.
    closed_with: Option<SetupChoices>,
    /// Something else was set up since it closed.
    set_aside: bool,
    /// The section last set up in the session; set up again only once
    /// the next section is another.
    applied: Option<usize>,
    /// The race profile of the section set up last does not exist.
    profile_missing: bool,
    /// Its results may have to go to its series still.
    unsettled: bool,
    /// Why the last of them did not.
    refused: Option<EveningProblem>,
    /// Opened again with nothing left to drive: it does not close by
    /// itself before race control chose what to repeat, or left a run
    /// beside the plan.
    kept_open: bool,
    /// A run is under way or its result shows.
    in_run: bool,
}

impl EveningRuntime {
    /// `open` as it is taken up: its results may not have been assigned
    /// before a crash, and its next section is to be set up.
    fn of(open: Option<Evening>) -> Self {
        Self {
            open,
            unsettled: true,
            ..Self::default()
        }
    }

    /// The evening shown: the open one, else the one closed last.
    fn shown(&self) -> Option<&Evening> {
        self.open.as_ref().or(self.closed.as_ref())
    }

    /// What race control has to know of `evening`, the one shown.
    fn problems(&self, evening: &Evening) -> Vec<EveningProblem> {
        let mut problems = Vec::new();
        if self.profile_missing && self.open.is_some() {
            problems.push(EveningProblem::UnknownRaceProfile);
        }
        let Some(round) = &evening.day.round else {
            return problems;
        };
        let race = evening.final_race();
        let race = race.and_then(|index| evening.sections[index].run.as_ref());
        // The race that counts is still to come, or did not get there.
        let missing = if evening.is_open() && race.is_none() {
            true
        } else {
            let counted = evening.series.as_ref().and_then(|held| held.race.as_ref());
            race.is_some() && race != counted
        };
        if missing && round.closed {
            problems.push(EveningProblem::SeriesClosed);
        }
        if missing && evening.is_open() && !entrants_fit(round.kind, &evening.day.entrants) {
            problems.push(EveningProblem::WrongEntrants);
        }
        problems.extend(self.refused.filter(|refused| !problems.contains(refused)));
        problems
    }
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

fn now() -> String {
    utc_timestamp(std::time::SystemTime::now())
}

/// What race control does to an evening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EveningAction {
    Skip(usize),
    Repeat(usize),
    Finish,
}

/// Who is there, where and what is driven, as race control checked it when
/// the evening begins; `None`: as planned.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attendance {
    pub track: Option<String>,
    pub entrants: Option<Vec<EntrantInput>>,
    pub plan: Option<Vec<TemplateSection>>,
}

/// Why an evening did not begin or was not opened again.
#[derive(Debug)]
pub enum BeginError {
    /// Something runs, or a run is offered for recovery.
    NotInSetup,
    /// Its track profile is missing.
    UnknownTrack,
    /// A race profile of its plan is missing.
    UnknownRaceProfile,
    Entrants(EntrantError),
    /// A driver is there twice.
    DriverTwice,
    Plan(PlanError),
}

impl From<PlanError> for BeginError {
    fn from(error: PlanError) -> Self {
        BeginError::Plan(error)
    }
}

impl From<EveningError> for BeginError {
    fn from(error: EveningError) -> Self {
        BeginError::Plan(error.into())
    }
}

impl From<DbError> for BeginError {
    fn from(error: DbError) -> Self {
        BeginError::Plan(error.into())
    }
}

impl App {
    /// Reads the open evening from the database, e.g. at the start or
    /// after a restore.
    pub(crate) fn load_evening(&self) {
        let open = self.roster().db().open_evening().unwrap_or_else(|error| {
            tracing::error!("cannot read the open evening: {error}");
            None
        });
        *self.evening.lock_or_recover() = EveningRuntime::of(open);
    }

    /// Makes the open evening a round of the series that an installation of
    /// 0.3.0 or before chose in setup for its results. Not one whose final
    /// race was driven: that version assigned it as it was saved, so the
    /// series was chosen later, for something else, and its table stays.
    pub(crate) fn keep_series_chosen(&self, choice: SeriesChoice) {
        let db = self.roster().db();
        let kept = (|| -> Result<(), PlanError> {
            let Some(evening) = db.open_evening()? else {
                return Ok(());
            };
            let settled = evening.day.round.is_some()
                || evening.series.is_some()
                || evening.final_race().is_some();
            let series = db.series(SeriesId(choice.series))?;
            let Some(series) = series.filter(|_| !settled) else {
                return Ok(());
            };
            // Without a round, the first that would have got the race.
            let chosen = choice.round.or_else(|| {
                let mut rounds = series.rounds.iter();
                let open = rounds.find(|round| round.race.is_none() && !round.cancelled);
                open.map(|round| round.id)
            });
            db.put_in_series(
                EveningId(evening.id),
                SeriesId(series.id),
                chosen.map(RoundId),
            )?;
            Ok(())
        })();
        if let Err(error) = kept {
            tracing::warn!(
                "the open evening is of no series, as the one chosen refused it: {error}"
            );
        }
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
    /// `kind`), the results saved or thrown away (`changes`) and who is in
    /// the field (`entrants`).
    pub(crate) fn follow_evening(
        &self,
        run: Option<&str>,
        kind: SessionKind,
        changes: &[ResultChange],
        entrants: Vec<EntrantInput>,
    ) {
        let mut runtime = self.evening.lock_or_recover();
        let runtime = &mut *runtime;
        let was_in_run = std::mem::replace(&mut runtime.in_run, run.is_some());
        // Not by the run whose result showed as it was finished early.
        if run.is_some() && !was_in_run {
            runtime.closed = None;
        }
        let Some(evening) = runtime.open.as_mut() else {
            return;
        };
        if evening.day.entrants != entrants {
            evening.day.entrants = entrants;
            if let Err(error) = self.roster().db().save_evening_entrants(evening) {
                tracing::error!("cannot write who drives at the evening: {error}");
            }
        }
        if was_in_run && run.is_none() {
            runtime.applied = None;
            let discarded = |change: &ResultChange| matches!(change, ResultChange::Forget { .. });
            runtime.kept_open &= changes.iter().any(discarded);
        }
        let mut changed = false;
        if let Some(run) = run {
            changed |= evening.run_began(run, section_kind(kind));
        }
        for change in changes {
            match change {
                ResultChange::Save { run, result, .. } if result.kind != ResultKind::Heat => {
                    if evening.run_saved(run).is_some() {
                        changed = true;
                        runtime.kept_open = false;
                    }
                    // Also one a crash kept from being saved with its run.
                    runtime.unsettled |= evening.section_of_run(run).is_some();
                }
                ResultChange::Save { .. } | ResultChange::ForgetHeat { .. } => {}
                ResultChange::Forget { run, .. } => {
                    let forgotten = evening.run_forgotten(run);
                    changed |= forgotten;
                    // Nothing is refused any more.
                    runtime.unsettled |= forgotten;
                }
                // Resolved before by `App::missing_results`.
                ResultChange::SaveIfMissing { .. } | ResultChange::Name { .. } => {}
            }
        }
        if run.is_none() {
            changed |= evening.run_gone();
        }
        if changed {
            runtime.applied = None;
            self.save_evening(evening);
        }
    }

    /// Assigns the evening's final race and the qualifying before it to the
    /// series it is a round of, if that may still have to be done: once the
    /// final race is driven, again after one of them was repeated, and after
    /// the series changed.
    pub(crate) fn settle_evening(&self) {
        let mut runtime = self.evening.lock_or_recover();
        let runtime = &mut *runtime;
        if !std::mem::take(&mut runtime.unsettled) {
            return;
        }
        let Some(evening) = runtime.open.as_mut().or(runtime.closed.as_mut()) else {
            return;
        };
        let before = evening.clone();
        let assigned = self.roster().db().assign_evening_series(evening);
        if *evening != before {
            self.save_evening(evening);
        }
        runtime.refused = assigned.err().map(|error| {
            tracing::warn!("the evening's final race was not assigned to the series: {error}");
            match error {
                SeriesError::WrongEntrants => EveningProblem::WrongEntrants,
                SeriesError::Closed => EveningProblem::SeriesClosed,
                _ => EveningProblem::NotAssigned,
            }
        });
    }

    /// Reads the evening shown again after its series, its round or what is
    /// planned of it changed, tries again to assign its results, and sends
    /// it to every browser.
    pub(crate) fn evening_changed(&self) {
        {
            let mut runtime = self.evening.lock_or_recover();
            let runtime = &mut *runtime;
            let db = self.roster().db();
            for held in [&mut runtime.open, &mut runtime.closed] {
                let there = held.as_mut().map(|evening| db.refresh_evening(evening));
                match there {
                    Some(Ok(false)) => *held = None,
                    Some(Err(error)) => tracing::error!("cannot read the evening: {error}"),
                    Some(Ok(true)) | None => {}
                }
            }
            runtime.unsettled = true;
        }
        self.publish();
    }

    /// Closes the evening once nothing of it is left to drive and its last
    /// run was left.
    pub(crate) fn close_evening_driven(&self) {
        if !self.waits_in_setup() {
            return;
        }
        let mut runtime = self.evening.lock_or_recover();
        let driven = |evening: &&mut Evening| evening.current.is_none();
        let kept_open = runtime.kept_open;
        let Some(evening) = runtime.open.as_mut().filter(driven).filter(|_| !kept_open) else {
            return;
        };
        let before = evening.clone();
        let closed = evening.finish(now()).and_then(|()| {
            let db = self.roster().db();
            db.save_evening(evening)
        });
        match closed {
            Ok(()) => runtime.closed = runtime.open.take(),
            Err(error) => {
                *evening = before;
                tracing::error!("cannot close the evening: {error}");
            }
        }
    }

    /// Sets the evening closed last aside once `choices`, what is set up
    /// now, are no longer those it closed with.
    pub(crate) fn set_closed_evening_aside(&self, choices: &SetupChoices) {
        let mut runtime = self.evening.lock_or_recover();
        if runtime.closed.is_none() {
            return;
        }
        match &runtime.closed_with {
            Some(before) => runtime.set_aside |= before != choices,
            None => runtime.closed_with = Some(choices.clone()),
        }
    }

    /// Sets the next section up in the session if it waits in setup and
    /// the section is not set up yet. Answers whether it did.
    pub(crate) fn apply_evening_section(&self) -> bool {
        let (index, section, qualifying, again) = {
            let runtime = self.evening.lock_or_recover();
            let Some(evening) = runtime.open.as_ref() else {
                return false;
            };
            let Some(index) = evening.current else {
                return false;
            };
            let applied = runtime.applied == Some(index);
            if (applied && !runtime.profile_missing) || evening.running.is_some() {
                return false;
            }
            (
                index,
                evening.sections[index].clone(),
                (evening.qualifying_before(index))
                    .and_then(|qualifying| evening.sections[qualifying].run.clone())
                    .filter(|_| evening.sections[index].kind == SectionKind::Race),
                applied,
            )
        };
        let known = |run: &String| self.session().qualifying_run() == Some(run);
        let elsewhere = qualifying.as_ref().filter(|run| !known(run));
        let elsewhere = elsewhere.and_then(|run| {
            let saved = self.roster().db().whole_run_result(run);
            let saved = saved.unwrap_or_else(|error| {
                tracing::error!("cannot read the evening's qualifying: {error}");
                None
            });
            Some((run.clone(), saved?.1))
        });
        let profile_missing = {
            let mut session = self.session();
            if !session.waits_in_setup() {
                return false;
            }
            let missing = session.race_profile_name(&section.race_profile).is_none();
            if again && missing {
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
            if let Some((run, result)) = elsewhere {
                session.take_qualifying(run, &result);
            }
            if qualifying.is_some()
                && session.setup_choices().order != StartOrder::Qualifying
                && let Err(error) = session.set_start_order(StartOrder::Qualifying)
            {
                tracing::warn!("cannot set the start order by the qualifying: {error:?}");
            }
            let choices = session.setup_choices();
            if section.kind == SectionKind::Race
                && qualifying.is_none()
                && choices.order == StartOrder::Qualifying
                && choices.qualifying_result.is_none()
            {
                // The one it went by was thrown away: as on an evening
                // without a qualifying.
                let _ = session.set_start_order(StartOrder::default());
            }
            missing
        };
        let mut runtime = self.evening.lock_or_recover();
        runtime.applied = Some(index);
        runtime.profile_missing = profile_missing;
        true
    }

    /// Puts the evening shown into `snapshot`.
    pub(crate) fn show_evening(&self, snapshot: &mut Snapshot) {
        let runtime = self.evening.lock_or_recover();
        let Some(evening) = runtime.shown() else {
            return;
        };
        let round = evening.day.round.as_ref();
        snapshot.series_choice = round.map(|round| SeriesChoice {
            series: round.series,
            round: Some(round.round),
        });
        snapshot.evening = Some(EveningDto {
            id: evening.id,
            name: evening.title(),
            status: evening.status(),
            set_aside: runtime.set_aside && !evening.is_open(),
            date: evening.day.date.clone(),
            track: evening.day.track.clone(),
            series: round.map(|round| EveningSeriesDto {
                series: round.series,
                name: round.series_name.clone(),
                kind: round.kind,
                round: round.round,
                round_number: round.number,
            }),
            problems: runtime.problems(evening),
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
        });
    }

    /// Begins an evening of no series from template `template` (named after
    /// it unless `name` says otherwise), on the track and with the drivers
    /// chosen in setup.
    pub fn start_evening(
        &self,
        template: EveningTemplateId,
        name: Option<String>,
    ) -> Result<Evening, BeginError> {
        let template = self
            .roster()
            .db()
            .evening_template(template)?
            .ok_or(EveningError::UnknownTemplate)?;
        let name = name.filter(|name| !name.trim().is_empty());
        let input = EveningInput {
            name: name.unwrap_or(template.name),
            plan: Some(template.sections.clone()),
            ..EveningInput::default()
        };
        let there = Attendance {
            plan: Some(template.sections),
            ..Attendance::default()
        };
        self.begin(there, |db| Ok(db.plan_evenings(None, &[input])?[0]))
    }

    /// Begins evening `id`, planned, with who is `there`: its track, its
    /// drivers and its first section are set up and it is under way, or it
    /// is refused and nothing changed. Only in setup, while no other
    /// evening is open. Nobody planned leaves the drivers as they are.
    pub fn begin_evening(&self, id: i64, there: Attendance) -> Result<Evening, BeginError> {
        let planned = self.roster().db().evening(EveningId(id))?;
        let day = planned.ok_or(EveningError::UnknownEvening)?;
        if day.status() != EveningStatus::Planned {
            return Err(PlanError::NotPlanned.into());
        }
        let day = day.day;
        let named = day.own_entrants || !day.entrants.is_empty();
        let there = Attendance {
            track: there.track.or(day.track),
            entrants: there.entrants.or(named.then_some(day.entrants)),
            plan: there.plan.or(Some(day.plan)),
        };
        self.begin(there, |_| Ok(EveningId(id)))
    }

    /// Begins the evening `planned` answers, or makes, with who is `there`.
    fn begin(
        &self,
        there: Attendance,
        planned: impl FnOnce(&Database) -> Result<EveningId, PlanError>,
    ) -> Result<Evening, BeginError> {
        let plan = there.plan.unwrap_or_default();
        let sections = {
            let session = self.session();
            let named = |section: &TemplateSection| {
                Some(EveningSection {
                    kind: section.kind,
                    race_profile: section.race_profile.clone(),
                    profile_name: session.race_profile_name(&section.race_profile)?,
                    status: SectionStatus::Pending,
                    run: None,
                })
            };
            let sections: Option<Vec<_>> = plan.iter().map(named).collect();
            sections.ok_or(BeginError::UnknownRaceProfile)?
        };
        let first = plan.first().ok_or(EveningError::InvalidSections)?;
        let first = (session_kind(first.kind), first.race_profile.clone());
        let entrants = there
            .entrants
            .map(|wanted| self.roster().entrants(&wanted, false));
        let setup = DaySetup {
            track: there.track,
            entrants: entrants.transpose().map_err(BeginError::Entrants)?,
            section: Some(first),
        };
        self.take_up(setup, |db, track, entrants| {
            let evening = db.evening(planned(db)?)?;
            let mut evening = evening.ok_or(EveningError::UnknownEvening)?;
            let start = EveningStart {
                at: now(),
                sections,
                track: Some(track),
                entrants: Some(entrants),
            };
            db.begin_evening(&mut evening, start)?;
            Ok(evening)
        })
    }

    /// Opens evening `id`, closed, again, with its track and its drivers;
    /// `section` is the one to repeat next, without it the first still to
    /// drive, if any. Only in setup and while no other evening is open. A
    /// track or a driver deleted since is left out.
    pub fn reopen_evening(&self, id: i64, section: Option<usize>) -> Result<Evening, BeginError> {
        let closed = self.roster().db().evening(EveningId(id))?;
        let mut evening = closed.ok_or(EveningError::UnknownEvening)?;
        let entrants = &evening.day.entrants;
        let entrants = (!entrants.is_empty()).then(|| self.roster().entrants(entrants, true));
        let track = evening.day.track.clone();
        let setup = DaySetup {
            track: track.filter(|track| self.session().has_track(track)),
            entrants: entrants.transpose().map_err(BeginError::Entrants)?,
            // Set up with the next publish, as after a restart.
            section: None,
        };
        self.take_up(setup, move |db, _, _| {
            db.reopen_evening(&mut evening)?;
            if let Some(section) = section {
                evening.repeat(section)?;
                db.save_evening(&evening)?;
            }
            Ok(evening)
        })
    }

    /// Sets up `setup` and makes the evening `work` answers the open one:
    /// both or neither. `work` gets the track and the drivers set up, and
    /// what it writes is written together with the setup choices, so that a
    /// crash in between cannot leave an evening with the drivers of another.
    fn take_up(
        &self,
        setup: DaySetup,
        work: impl FnOnce(&Database, String, Vec<EntrantInput>) -> Result<Evening, BeginError>,
    ) -> Result<Evening, BeginError> {
        // Nobody sees a half of it, and one evening begins at a time.
        let turn = self.publishing.lock_or_recover();
        if self.evening.lock_or_recover().open.is_some() {
            return Err(EveningError::AlreadyOpen.into());
        }
        let applied = setup.section.is_some();
        let (before, choices, track) = {
            let mut session = self.session();
            if !session.waits_in_setup() {
                return Err(BeginError::NotInSetup);
            }
            if (setup.track.as_ref()).is_some_and(|track| !session.has_track(track)) {
                return Err(BeginError::UnknownTrack);
            }
            let before = session.setup_choices();
            session.set_up_day(setup).map_err(|error| match error {
                SessionError::UnknownProfile => BeginError::UnknownRaceProfile,
                SessionError::DriverTwice => BeginError::DriverTwice,
                _ => BeginError::NotInSetup,
            })?;
            (before, session.setup_choices(), session.track().id.clone())
        };
        let begun = {
            let json = serde_json::to_string(&choices).expect("choices serialize");
            let db = self.roster().db();
            db.atomically(|db| {
                let evening = work(db, track, choices.entrants)?;
                db.set_setup_choices(&json)?;
                Ok::<_, BeginError>(evening)
            })
        };
        let evening = match begun {
            Ok(evening) => evening,
            Err(error) => {
                self.take_choices(&before);
                return Err(error);
            }
        };
        *self.evening.lock_or_recover() = EveningRuntime {
            applied: evening.current.filter(|_| applied),
            kept_open: evening.current.is_none(),
            ..EveningRuntime::of(Some(evening.clone()))
        };
        drop(turn);
        self.publish();
        Ok(evening)
    }

    /// Skips or repeats a section of the open evening `id`, or finishes
    /// it.
    pub fn change_evening(&self, id: i64, action: EveningAction) -> Result<Evening, EveningError> {
        {
            let mut runtime = self.evening.lock_or_recover();
            let runtime = &mut *runtime;
            let evening = match runtime.open.as_mut() {
                Some(evening) if evening.id == id => evening,
                _ => {
                    return Err(match self.roster().db().evening(EveningId(id))? {
                        Some(evening) if evening.has_begun() => EveningError::Finished,
                        Some(_) => EveningError::NotAllowed,
                        None => EveningError::UnknownEvening,
                    });
                }
            };
            let mut changed = evening.clone();
            match action {
                EveningAction::Skip(index) => changed.skip(index)?,
                EveningAction::Repeat(index) => changed.repeat(index)?,
                EveningAction::Finish => changed.finish(now())?,
            }
            self.roster().db().save_evening(&changed)?;
            *evening = changed;
            runtime.applied = None;
            runtime.kept_open = false;
            // Without the race left out, the last one driven is the final.
            runtime.unsettled = true;
        }
        self.settle_evening();
        let evening = {
            let mut runtime = self.evening.lock_or_recover();
            if action == EveningAction::Finish {
                runtime.closed = runtime.open.take();
            }
            runtime.shown().cloned()
        };
        self.publish();
        evening.ok_or(EveningError::UnknownEvening)
    }

    /// Plans, changes or deletes evenings with `work`, all or nothing, and
    /// shows every browser what became of the one under way.
    pub fn change_days<T>(
        &self,
        work: impl FnOnce(&Database) -> Result<T, PlanError>,
    ) -> Result<T, PlanError> {
        let done = {
            // Nothing of the evening is saved in between.
            let _runtime = self.evening.lock_or_recover();
            let db = self.roster().db();
            db.atomically(work)?
        };
        self.evening_changed();
        Ok(done)
    }
}

#[cfg(test)]
mod tests;
