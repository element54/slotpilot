//! Race control commands: applying them, and who gave them.

use super::*;

/// What a start button at the track does when it fires, as things stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonPress {
    /// Race control's Start: of the run set up, or of the next heat or
    /// qualifying run.
    Start,
    /// Race control's Resume.
    Resume,
    /// Nothing, and nothing to tell: something runs, or the start lights
    /// count down.
    Ignored,
    /// Nothing, for this reason, where it would have done `action`.
    Refused(CommandAction, StartRefusal),
}

impl Session {
    /// What a start button does now: in setup and between heats or
    /// qualifying runs it starts, in a pause it resumes. It never restarts
    /// a run that is over, nor throws away a run waiting to be recovered,
    /// and it starts a race or heat only once everyone is ready if the
    /// race profile says so.
    pub fn button_press(&self) -> ButtonPress {
        if self.countdown.is_some() {
            return ButtonPress::Ignored;
        }
        if self.in_setup() && self.recovery.is_some() {
            return ButtonPress::Refused(CommandAction::Start, StartRefusal::RecoveryOffered);
        }
        match self.snapshot().state {
            RaceStatus::Setup if !self.drivers_without_lane().is_empty() => {
                ButtonPress::Refused(CommandAction::Start, StartRefusal::DriversWithoutLane)
            }
            RaceStatus::Setup | RaceStatus::BetweenRuns if !self.not_ready_lanes().is_empty() => {
                ButtonPress::Refused(CommandAction::Start, StartRefusal::NotReady)
            }
            RaceStatus::Setup | RaceStatus::BetweenRuns => ButtonPress::Start,
            RaceStatus::Paused => ButtonPress::Resume,
            RaceStatus::Running | RaceStatus::MetreLaps => ButtonPress::Ignored,
            RaceStatus::Over => ButtonPress::Refused(CommandAction::Start, StartRefusal::RunOver),
        }
    }

    /// Runs `change`, the command `action` that start button `button`
    /// gave, as [`Self::given_by`] without a login does, and keeps the
    /// button with it for the log of commands.
    pub fn given_by_button(
        &mut self,
        button: CommandButton,
        action: CommandAction,
        change: impl FnOnce(&mut Self) -> Result<(), SessionError>,
    ) -> Result<(), SessionError> {
        let logged = self.commands.len();
        self.given_by(None, action, change)?;
        if let Some(command) = self.commands.get_mut(logged) {
            command.button = Some(button);
        }
        Ok(())
    }

    /// Tells that start button `button` started nothing, for `reason`,
    /// where it would have done `action`: an announcement for the race
    /// views and race control, and an entry in the log of commands.
    pub fn button_refused(
        &mut self,
        button: CommandButton,
        action: CommandAction,
        reason: StartRefusal,
    ) {
        self.say_now(AnnouncementDto::StartRefused { reason });
        let mut command =
            command_log::command(action, None, self.command_run(action), Concern::default());
        command.button = Some(CommandButton {
            refused: Some(reason),
            ..button
        });
        self.commands.push(command);
    }

    /// Runs `change`, the command `action` given by `by` (`None`: without a
    /// login), so that the event log names them. If it took effect, the
    /// command is kept for the log of commands ([`Self::take_commands`]).
    pub fn given_by(
        &mut self,
        by: Option<CommandGiver>,
        action: CommandAction,
        change: impl FnOnce(&mut Self) -> Result<(), SessionError>,
    ) -> Result<(), SessionError> {
        let before = self.command_run(action);
        let concern = self.acting_as(by.clone(), |session| {
            change(session)?;
            Ok(session.acting.take().map(|acting| acting.concern))
        })?;
        // A run begun is named as it is now, one ended or thrown away as
        // it was.
        let run = match action {
            CommandAction::Start | CommandAction::RecoverRun => self.command_run(action),
            _ => before,
        };
        self.commands.push(command_log::command(
            action,
            by,
            run,
            concern.unwrap_or_default(),
        ));
        Ok(())
    }

    /// The commands that took effect since the last call, oldest first.
    pub fn take_commands(&mut self) -> Vec<LoggedCommand> {
        std::mem::take(&mut self.commands)
    }

    /// Runs `change` as commanded by `by`.
    pub(super) fn acting_as<T>(
        &mut self,
        by: Option<CommandGiver>,
        change: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let before = self.acting.replace(Acting {
            by,
            concern: Concern::default(),
        });
        let outcome = change(self);
        self.acting = before;
        outcome
    }

    /// Runs `change`, which nobody commands, e.g. within a command.
    pub(super) fn unattended<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.acting.take();
        let outcome = change(self);
        self.acting = before;
        outcome
    }

    /// Who gives the command being applied, if a login did.
    pub(super) fn giver(&self) -> Option<CommandGiver> {
        self.acting.as_ref().and_then(|acting| acting.by.clone())
    }

    /// The command being applied, if any, is about `concern`.
    pub(super) fn concerns(&mut self, concern: Concern) {
        if let Some(acting) = &mut self.acting {
            acting.concern = concern;
        }
    }

    /// The command being applied, if any, is about penalty `id` (of heat
    /// `heat`).
    pub(super) fn concerns_penalty(&mut self, heat: Option<usize>, id: PenaltyId) {
        if self.acting.is_none() {
            return;
        }
        let found = self
            .result_penalties_by_heat()
            .into_iter()
            .find(|(view, _)| view.heat == heat && view.record.id == id);
        if let Some((view, penalty)) = found {
            self.concerns(Concern {
                penalty: Some(CommandPenalty {
                    penalty: penalty.penalty,
                    name: penalty.name,
                }),
                ..self.row_concern(heat, view.row, view.lane)
            });
        }
    }

    /// The command being applied, if any, is about correction `id` (of
    /// heat `heat`).
    pub(super) fn concerns_correction(&mut self, heat: Option<usize>, id: CorrectionId) {
        if self.acting.is_none() {
            return;
        }
        let found = self
            .correction_views()
            .into_iter()
            .find(|view| view.heat == heat && view.record.id == id);
        if let Some(view) = found {
            self.concerns(Concern {
                correction: Some(result_correction_kind(view.record.correction)),
                ..self.row_concern(heat, view.row, view.lane)
            });
        }
    }

    /// Standings row `row` on track lane `lane` in heat `heat`, with who
    /// drives there: the team, if one does, else the driver.
    fn row_concern(&self, heat: Option<usize>, row: usize, lane: usize) -> Concern {
        let (driver, team) = match &self.heat {
            Some(Heat::Meeting {
                meeting, entrants, ..
            }) => heat
                .and_then(|heat| meeting.heats().get(heat))
                .and_then(|heat| heat.seats.iter().find(|seat| seat.lane == lane))
                .and_then(|seat| entrants.get(seat.participant.0 as usize))
                .map(|entrant| (Some(&entrant.driver), entrant.team.as_ref())),
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) => qualifiers
                .entry_at(qualifying, (heat, row))
                .map(|entry| (entry.driver.as_ref(), entry.team.as_ref())),
            _ => self
                .run
                .as_ref()
                .and_then(|run| run.lanes.get(row))
                .map(|entry| (entry.driver.as_ref(), entry.team.as_ref())),
        }
        .unwrap_or_default();
        Concern {
            heat,
            lane: Some(lane + 1),
            driver: driver
                .filter(|_| team.is_none())
                .map(|driver| driver.name.clone()),
            team: team.map(|team| team.name.clone()),
            ..Concern::default()
        }
    }

    /// The run the command `action` is about, as the log of commands names
    /// it: the one under way, the interrupted one, or the one that the
    /// start lights count down to.
    pub(super) fn command_run(&self, action: CommandAction) -> CommandRun {
        if let (CommandAction::DiscardRecovery, Some(recovery)) = (action, &self.recovery) {
            return recovery.command_run.clone();
        }
        let kind = self.heat.as_ref().map_or(self.kind, Heat::kind);
        let meeting = match &self.heat {
            Some(Heat::Meeting { .. }) => true,
            Some(_) => false,
            None => kind == SessionKind::Race && self.profile().meeting.is_some(),
        };
        let heat = match (&self.heat, action) {
            // About the run as a whole.
            (
                _,
                CommandAction::End
                | CommandAction::Discard
                | CommandAction::Restart
                | CommandAction::RecoverRun,
            ) => None,
            (Some(Heat::Meeting { meeting, .. }), _) => {
                meeting.current_heat().or_else(|| latest_heat(meeting))
            }
            (
                Some(Heat::Qualifying {
                    qualifying,
                    qualifiers,
                    ..
                }),
                _,
            ) if qualifiers.by_run() => qualifying.current_run().or(qualifying.latest_run()),
            _ => None,
        };
        CommandRun {
            id: self.run.as_ref().map(|run| run.id.clone()),
            result: None,
            kind: match kind {
                SessionKind::Practice => ResultKind::Practice,
                SessionKind::Qualifying => ResultKind::Qualifying,
                SessionKind::Race if meeting => ResultKind::Meeting,
                SessionKind::Race | SessionKind::Mini => ResultKind::Race,
            },
            mini: kind == SessionKind::Mini,
            heat: heat.map(|index| index + 1),
            started_at: self.run.as_ref().map(|run| run.info.started_at.clone()),
            track: self.track.name.clone(),
            race_profile: self.profile().name.clone(),
            name: None,
        }
    }

    /// Applies a race control command at the controller's current time.
    /// A start or resume may wait for the start lights; any other command
    /// calls their countdown off.
    pub fn command(&mut self, command: Command) -> Result<(), SessionError> {
        let now = self.now();
        self.command_from(command, now)
    }

    /// Applies `command` as given at `now` on the race clock.
    pub(super) fn command_from(
        &mut self,
        command: Command,
        now: Timestamp,
    ) -> Result<(), SessionError> {
        if matches!(command, Command::Start | Command::Resume) && self.importing {
            return Err(SessionError::ImportRunning);
        }
        if matches!(command, Command::Start | Command::Resume) && !self.chaos_switches.is_empty() {
            return Err(SessionError::ChaosSwitchOn);
        }
        if command == Command::Start && !self.drivers_without_lane().is_empty() {
            return Err(SessionError::DriversWithoutLane);
        }
        if command != Command::Pause {
            self.switch_paused = false;
        }
        self.check_power(now, false);
        self.advance(now);
        // The weather leaves start lights counting down to a resume alone.
        if matches!(command, Command::Weather { .. }) {
            return self.execute(command, now);
        }
        if self.countdown.is_some() {
            return match command {
                Command::Start | Command::Resume => Err(SessionError::NotAllowed),
                Command::Pause => {
                    self.countdown = None;
                    self.countdown_aborted(now);
                    Ok(())
                }
                _ => {
                    self.countdown = None;
                    self.countdown_aborted(now);
                    if self.heat.is_some() {
                        self.execute(command, now)
                    } else {
                        Ok(())
                    }
                }
            };
        }
        if let Some(mode) = self.start_mode(command) {
            self.check_start(command)?;
            self.false_starts_shown = None;
            if command == Command::Start {
                self.starts_begun += 1;
            }
            if mode == StartMode::RaceControl {
                // Green at once: no countdown, so no false start.
                self.lights_mode = mode;
                return self.lights_go_out(command, self.giver(), now);
            }
            let lights = if self.devices.features().own_start_lights || self.on_control_unit() {
                Sequence::Controller { red: 0, out: None }
            } else {
                Sequence::Own(StartSequence::new(mode, now, (self.hold)()))
            };
            self.lights_mode = lights.shown_mode(mode);
            self.countdown = Some(Countdown {
                command,
                mode,
                lights,
                by: self.giver(),
                false_starts: Vec::new(),
            });
            self.lights_out = None;
            if command == Command::Start {
                self.call_up_next_heat();
            }
            self.log_event(ResultEventKind::Countdown, None, now, true);
            if mode == StartMode::LeMans {
                self.say(AnnouncementDto::ToStartPositions, now);
            }
            self.check_power(now, true);
            return Ok(());
        }
        let started = command == Command::Start;
        self.execute(command, now)?;
        if started {
            self.starts_begun += 1;
        }
        Ok(())
    }

    /// Applies a race control command given at `now` on the race clock and
    /// records it in the journal.
    pub(super) fn execute(&mut self, command: Command, now: Timestamp) -> Result<(), SessionError> {
        if self.in_setup() {
            // Worked out once, then journaled: a replay takes them from there.
            self.start_gaps = self.pursuit_gaps();
            self.control_unit_run = self.control_unit_next();
        }
        let begin = self.in_setup().then(|| self.begin_entry());
        if begin.is_some() {
            self.rules_version = RULES_VERSION;
        }
        let utc = self.utc();
        self.command_utc = Some(utc.clone());
        let outcome = self.command_at(command, now);
        self.command_utc = None;
        let new_runs = std::mem::take(&mut self.new_runs);
        outcome?;
        if command == Command::Start {
            self.forget_ready();
        }
        if self.in_setup() || self.is_over() {
            // Penalties waiting for a start of the run left or over (a
            // false start or a chaos button before its next heat) go with
            // it: the next start begins another run.
            self.pending_penalties.clear();
        }
        if let Some(begin) = begin {
            // A new run replaces one interrupted by a crash.
            if self.recovery.is_some() {
                let _ = self.discard_recovery();
            }
            self.journal_changes.push(JournalChange::Clear);
            self.journal(begin);
            for entry in std::mem::take(&mut self.pending_journal) {
                self.journal(entry);
            }
        }
        for (id, utc) in new_runs {
            self.journal(JournalEntry::Run { id, utc });
        }
        if self.in_setup() {
            self.journal_changes.push(JournalChange::Clear);
            self.choose_stored_race();
            // A run continued from its journal had the lanes as that has.
            self.show_field();
        } else {
            let (at_ms, by) = (now.as_millis(), self.giver());
            self.journal(match self.end_metre_laps.clone() {
                Some(metre_laps) => JournalEntry::EndWithMetreLaps {
                    metre_laps,
                    at_ms,
                    utc,
                    by,
                },
                None => JournalEntry::Command {
                    command,
                    at_ms,
                    utc,
                    by,
                },
            });
        }
        Ok(())
    }

    /// Back in setup, the chosen race profile is as it is stored again,
    /// with the lengths set in setup: a run continued after a crash ran by
    /// the profile (with its lengths) and the rules of its journal.
    pub(super) fn choose_stored_race(&mut self) {
        if let Ok(stored) = find(&self.races, &self.race_profile.id, |p| &p.id) {
            self.take_race(stored.clone());
        }
    }

    /// Applies a race control command at `now` on the race clock, and
    /// keeps the pauses it makes or ends for the analysis.
    pub(super) fn command_at(
        &mut self,
        command: Command,
        now: Timestamp,
    ) -> Result<(), SessionError> {
        // A pursuit lane green by now is so before the command, e.g. a pause.
        self.give_lane_greens(now);
        // So is the end of a heat that waited for nobody's metre lap.
        if let Some(Heat::Meeting { meeting, .. }) = &self.heat
            && meeting
                .heat_race()
                .is_some_and(|race| race.rolled_out_by(now))
        {
            self.observe(now);
        }
        // And that of a practice whose time ran out with nobody left who
        // drove.
        if self.runs_out_undriven(now) {
            self.observe(now);
        }
        let before = self.snapshot_at(now).state;
        // An end is logged where the run stood, before it ends.
        let ending = (self.run.is_some() && matches!(command, Command::End | Command::EndRun))
            .then(|| self.moment(now));
        let heat = match &self.heat {
            Some(Heat::Meeting { meeting, .. }) => meeting.current_heat(),
            _ => None,
        };
        let run = self.run_to_discard();
        // Before the heat is gone.
        let unsaved = (command == Command::DiscardHeat)
            .then(|| match &run {
                Some((run, _)) => self.unsaved_run(*run),
                None => self.unsaved_laps(),
            })
            .flatten();
        // Only a start through a start mode times reactions; the journal
        // keeps the command at its green, so a replay times them alike.
        let reacting = command == Command::Start && self.start_mode(command).is_some();
        self.apply_command(command, now)?;
        self.cut_free_laps();
        let utc = self.utc();
        self.lap_notes.anchor(now, &utc);
        if reacting {
            self.begin_reactions(now);
        }
        let after = self.snapshot_at(now).state;
        if (before, after) == (RaceStatus::Running, RaceStatus::Paused) {
            self.paused_at = Some(now);
            // A pass after the pause is no reaction to the start.
            self.reactions.close();
        }
        // A heat ended early that waits for its metre laps goes on as after
        // its time: what is reported late still counts.
        if after != before && after != RaceStatus::MetreLaps {
            // No sector spans a pause or a start.
            self.timing.interrupt();
            self.pits.interrupt();
        }
        if self.run.is_some() {
            match (before, after) {
                (RaceStatus::Running, RaceStatus::Paused) => {
                    let moment = self.moment(now);
                    self.log.paused(&moment);
                }
                (RaceStatus::Paused, RaceStatus::Running) => {
                    let moment = self.moment(now);
                    self.log.resumed(&moment);
                    self.log.note(ResultEventKind::Resume, None, &moment);
                }
                _ => {}
            }
        }
        match command {
            Command::Start if self.run.is_some() => {
                let moment = self.moment(now);
                self.log.started(&moment);
                self.log.note(ResultEventKind::Start, None, &moment);
            }
            Command::End | Command::EndRun => {
                if let Some(moment) = ending {
                    self.log.note(ResultEventKind::End, None, &moment);
                }
            }
            Command::Discard => self.log_event(ResultEventKind::Discarded, None, now, false),
            Command::Restart => self.log_event(ResultEventKind::Restarted, None, now, false),
            Command::DiscardHeat => {
                if let (Some(run), Some(unsaved)) = (&self.run, unsaved) {
                    self.result_changes.push(ResultChange::ForgetHeat {
                        run: run.id.clone(),
                        unsaved,
                    });
                }
                if let Some((run, places)) = run {
                    self.drop_run(run, &places);
                    self.drop_record(run);
                }
                if let Some(heat) = heat {
                    let gone = |(of, _): lap_timing::Driver| of == Some(heat);
                    self.drop_record(heat);
                    self.log.drop_heat(heat);
                    self.timing.drop(gone);
                    self.pits.drop(gone);
                    self.lap_notes.drop_heat(heat);
                    self.reactions.drop(gone);
                    // Driven again, it begins with its starters and keeps
                    // only the changes of that attempt.
                    if self.crews_heat == Some(heat) {
                        self.crews.reset();
                        self.crews_heat = None;
                    }
                    self.past_crews.remove(&heat);
                }
                self.log_event(ResultEventKind::HeatDiscarded, None, now, false);
            }
            _ => {}
        }
        self.check_power(now, false);
        Ok(())
    }

    /// Applies a race control command at `now` on the race clock.
    fn apply_command(&mut self, command: Command, now: Timestamp) -> Result<(), SessionError> {
        // A run that just ended is saved before anything replaces it.
        self.collect_results();
        let Some(heat) = &mut self.heat else {
            return match command {
                Command::Start => {
                    let restart = self.restart_next;
                    self.heat = Some(self.begin(self.kind, now, restart)?);
                    self.restart_next = false;
                    Ok(())
                }
                _ => Err(SessionError::NotAllowed),
            };
        };
        if matches!(command, Command::BackToSetup) {
            // Only a race that is over; one under way is ended or discarded.
            if self.snapshot().state != RaceStatus::Over {
                return Err(SessionError::NotAllowed);
            }
            self.heat = None;
            self.run = None;
            self.next_run_name = None;
            return Ok(());
        }
        match (command, heat) {
            (command, Heat::Meeting { .. }) => self.meeting_command(command, now)?,
            (Command::Weather { rain }, Heat::Race { race, .. }) => {
                race.call_weather(rain, now).map_err(refused)?;
            }
            (Command::Weather { rain }, Heat::Practice { practice: p, .. }) => {
                p.call_weather(rain, now).map_err(refused)?;
            }
            (Command::Weather { .. }, Heat::Qualifying { .. }) => {
                return Err(SessionError::NotAllowed);
            }
            (Command::Restart, _) => {
                self.restart();
                return Ok(());
            }
            (Command::Discard, _) => {
                self.forget_run(true);
                match self.heat.take() {
                    Some(Heat::Race { announcer, .. }) => {
                        self.announce(announcer.discard(), &[], now);
                    }
                    Some(Heat::Practice { announcer, .. }) => {
                        self.announce(announcer.discard(), &[], now);
                    }
                    Some(Heat::Qualifying {
                        announcer,
                        qualifying: q,
                        qualifiers,
                    }) => {
                        let events = announcer.discard().into_iter();
                        for event in
                            events.filter_map(|e| qualifying_announcement_dto(e, &q, &qualifiers))
                        {
                            self.say(event, now);
                        }
                    }
                    Some(Heat::Meeting { .. }) | None => {}
                }
                return Ok(());
            }
            (
                Command::Start,
                Heat::Qualifying {
                    qualifying: q,
                    qualifiers,
                    ..
                },
            ) => {
                q.start_run(now).map_err(refused)?;
                let (run, by_run) = (q.current_run(), qualifiers.by_run());
                self.run_begins(run, by_run);
            }
            (
                Command::DiscardHeat,
                Heat::Qualifying {
                    qualifying: q,
                    announcer,
                    ..
                },
            ) => {
                // A qualifying of one run is discarded or restarted whole.
                let run = numbered(q, q.current_run()).ok_or(SessionError::NotAllowed)?;
                q.discard_run().map_err(refused)?;
                announcer.run_discarded(q);
                self.say_now(AnnouncementDto::HeatDiscarded { heat: run + 1 });
            }
            (Command::Pause, Heat::Qualifying { qualifying: q, .. }) => {
                q.pause(now).map_err(refused)?
            }
            (Command::Resume, Heat::Qualifying { qualifying: q, .. }) => {
                q.resume(now).map_err(refused)?
            }
            (Command::EndRun, Heat::Qualifying { qualifying: q, .. }) => {
                q.end_run(now).map_err(refused)?
            }
            (Command::End, Heat::Qualifying { qualifying: q, .. }) => {
                q.end(now).map_err(refused)?
            }
            (Command::Pause, Heat::Practice { practice: p, .. }) => {
                p.pause(now).map_err(refused)?
            }
            (Command::Resume, Heat::Practice { practice: p, .. }) => {
                p.resume(now).map_err(refused)?
            }
            (Command::End, Heat::Practice { practice: p, .. }) => p.end(now).map_err(refused)?,
            (Command::Pause, Heat::Race { race, .. }) => race.pause(now).map_err(refused)?,
            (Command::Resume, Heat::Race { race, .. }) => race.resume(now).map_err(refused)?,
            (Command::End, Heat::Race { race, .. }) => match &self.end_metre_laps {
                Some(given) => {
                    let marks = metre_laps::by_lane(given, self.track.lanes.len());
                    race.end_with_metre_laps(&marks, now).map_err(refused)?;
                }
                None => race.end(now).map_err(refused)?,
            },
            (Command::Start | Command::EndRun | Command::DiscardHeat | Command::BackToSetup, _) => {
                return Err(SessionError::NotAllowed);
            }
        }
        self.observe(now);
        Ok(())
    }

    /// Throws the run away and goes back to setup with the same choices;
    /// it begins again when race control starts it. A run that was over
    /// keeps its result.
    pub(super) fn restart(&mut self) {
        self.forget_run(false);
        self.heat = None;
        self.run = None;
        self.restart_next = true;
    }
}
