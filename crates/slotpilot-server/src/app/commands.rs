//! The commands of the browsers: who may send which, running them, and
//! the error codes they answer with.

use super::*;

impl App {
    /// Simulates the car on `lane` passing its next timing point, in turn,
    /// and its speed trap of sensors; nothing on a lane with neither.
    fn sim_sector(&self, lane: usize) -> Result<(), ErrorCode> {
        let (points, trap) = {
            let session = self.session();
            let Some(profile) = session.track().lanes.get(lane) else {
                return Err(ErrorCode::UnknownLane);
            };
            let trap = matches!(
                profile.speed_trap,
                Some(slotpilot_store::SpeedTrap::Sensors { .. })
            );
            (profile.timing_points.len(), trap)
        };
        if points > 0 {
            let point = {
                let mut last = self.sim_points.lock_or_recover();
                let last = last.get_mut(lane).ok_or(ErrorCode::UnknownLane)?;
                *last = *last % points + 1;
                *last
            };
            self.sim.sector(lane, point).map_err(sim_error)?;
        }
        if trap {
            // A short while through the trap, varied by the clock.
            let nanos = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos();
            let took = Duration::from_millis(60 + u64::from(nanos % 80));
            self.sim.speed_trap(lane, took).map_err(sim_error)?;
        }
        Ok(())
    }

    /// Handles a message from the browser of `sender`.
    pub fn handle(&self, text: &str, sender: impl Into<Sender>) -> Result<(), ErrorCode> {
        let message: ClientMessage = serde_json::from_str(text).map_err(|error| {
            tracing::debug!("unreadable message from a browser: {error}");
            ErrorCode::BadMessage
        })?;
        self.command(message, sender)
    }

    /// Runs `message`, read already, for `sender`: over the WebSocket and
    /// `POST /api/commands`. What changes a run is kept in the log of
    /// commands with the sender's name.
    pub fn command(
        &self,
        message: ClientMessage,
        sender: impl Into<Sender>,
    ) -> Result<(), ErrorCode> {
        let sender = sender.into();
        let outcome = self.dispatch(message.clone(), &sender);
        log_message(&message, sender.role, outcome);
        outcome
    }

    fn dispatch(&self, message: ClientMessage, sender: &Sender) -> Result<(), ErrorCode> {
        if sender.role < required_role(&message) {
            return Err(ErrorCode::Unauthorized);
        }
        let simulated = matches!(
            message,
            ClientMessage::SimPass { .. }
                | ClientMessage::SimLeave { .. }
                | ClientMessage::SimRefuelEnter { .. }
                | ClientMessage::SimRefuelExit { .. }
                | ClientMessage::SimSector { .. }
                | ClientMessage::SimChaos { .. }
                | ClientMessage::SimStartButton { .. }
                | ClientMessage::SimReady { .. }
        );
        if simulated && !self.link().simulated() {
            return Err(ErrorCode::NotSimulated);
        }
        // The device answers nothing else while it checks a new image.
        if matches!(message, ClientMessage::Start { .. } | ClientMessage::Resume)
            && self.firmware_updating.load(Ordering::SeqCst)
        {
            return Err(ErrorCode::UpdateRunning);
        }
        if matches!(message, ClientMessage::Start { .. } | ClientMessage::Resume)
            && !self.devices_ready()
        {
            return Err(ErrorCode::NotConnected);
        }
        // Changes a run, as the sender's command.
        let change_run = |action, change: &dyn Fn(&mut Session) -> Result<(), SessionError>| {
            self.change(|session| session.given_by(sender.giver.clone(), action, change))
        };
        let (action, command) = match message {
            ClientMessage::ReplayStart { result } => return self.start_replay(result),
            ClientMessage::ReplayControl {
                speed,
                paused,
                at_ms,
            } => {
                return self.control_replay(ReplayChange {
                    speed,
                    paused,
                    at_ms,
                });
            }
            ClientMessage::ReplayStop => {
                self.end_replay();
                return Ok(());
            }
            ClientMessage::ProbeAck { id, display } => {
                self.probe_ack(id, &display);
                return Ok(());
            }
            ClientMessage::SimPass { lane } => {
                if let Some(point) = self.sim_points.lock_or_recover().get_mut(lane) {
                    *point = 0;
                }
                // The pass comes back as a track event, which publishes it.
                return self.sim.pass(lane).map_err(sim_error);
            }
            ClientMessage::SimSector { lane } => return self.sim_sector(lane),
            ClientMessage::SimLeave { lane } => {
                return self.sim.leave(lane).map_err(sim_error);
            }
            ClientMessage::SimRefuelEnter { lane } => {
                return self.sim.refuel_enter(lane).map_err(sim_error);
            }
            ClientMessage::SimRefuelExit { lane } => {
                return self.sim.refuel_exit(lane).map_err(sim_error);
            }
            ClientMessage::SimChaos { lane } => {
                // A switch in the track profile toggles: on, or off again.
                // An input that several lanes share is pressed for them all.
                let (lanes, switch_on) = self.session().simulated_chaos(lane);
                return match switch_on {
                    Some(on) => self.sim.chaos_switch(lanes, on),
                    None => self.sim.chaos(lanes),
                }
                .map_err(sim_error);
            }
            ClientMessage::SimStartButton { button } => {
                // It comes back as a track event, which starts or tells why
                // not.
                return self.sim.start_button(button).map_err(sim_error);
            }
            // It comes back as a track event, which the session takes.
            ClientMessage::SimReady { lane } => return self.sim.ready(lane).map_err(sim_error),
            ClientMessage::SetReady { lane, ready } => {
                let action = if ready {
                    CommandAction::MarkReady
                } else {
                    CommandAction::MarkWaiting
                };
                return change_run(action, &|session| session.set_ready(lane, ready));
            }
            ClientMessage::GivePenalty {
                lane,
                heat,
                penalty,
                name,
            } => {
                return change_run(CommandAction::GivePenalty, &|session| {
                    session.give_penalty(lane, heat, penalty, name.clone())
                });
            }
            ClientMessage::RevokePenalty { heat, id } => {
                return change_run(CommandAction::RevokePenalty, &|session| {
                    session.revoke_penalty(heat, id)
                });
            }
            ClientMessage::Correct {
                lane,
                heat,
                correction,
            } => {
                return change_run(CommandAction::Correct, &|session| {
                    session.correct(lane, heat, correction)
                });
            }
            ClientMessage::RevokeCorrection { heat, id } => {
                return change_run(CommandAction::RevokeCorrection, &|session| {
                    session.revoke_correction(heat, id)
                });
            }
            ClientMessage::EnterMetreLaps { marks } => {
                return change_run(CommandAction::EnterMetreLaps, &|session| {
                    session.enter_metre_laps(&marks)
                });
            }
            ClientMessage::NotePositions { heat, marks } => {
                return change_run(CommandAction::NotePositions, &|session| {
                    session.note_positions(heat, &marks)
                });
            }
            ClientMessage::End {
                metre_laps: Some(marks),
            } => {
                return change_run(CommandAction::End, &|session| {
                    session.end_with_metre_laps(&marks)
                });
            }
            ClientMessage::SelectTrack { id } => {
                return self.change(|session| session.select_track(&id));
            }
            ClientMessage::SelectRace { id } => {
                return self.change(|session| session.select_race(&id));
            }
            ClientMessage::SetLength { kind, length } => {
                return self.change(|session| session.set_length(kind, length));
            }
            ClientMessage::ReloadProfiles => {
                if !self.session().in_setup() {
                    return Err(ErrorCode::NotAllowed);
                }
                let profiles = self.profile_dir.load();
                report_problems(&profiles);
                self.read_own_tracks(&profiles);
                self.note_profiles();
                return self.change(|session| {
                    session.set_profiles(profiles.tracks, profiles.races)?;
                    self.read_track_logos(session);
                    Ok(())
                });
            }
            ClientMessage::AssignLane {
                lane,
                driver,
                car,
                team,
                co_drivers,
            } => {
                // Nobody starts for further drivers.
                if let (None, Some(_)) = (driver, co_drivers.first()) {
                    return Err(ErrorCode::UnknownDriver);
                }
                let entrant = driver.map(|driver| EntrantInput {
                    driver,
                    car,
                    team,
                    co_drivers,
                });
                return self.assign_lane(lane, entrant, car, sender);
            }
            ClientMessage::SelectKind { kind } => {
                return self.change(|session| session.select_kind(kind));
            }
            ClientMessage::ChangeDriver { lane, driver } => {
                return change_run(CommandAction::ChangeDriver, &|session| {
                    session.change_driver(lane, driver)
                });
            }
            ClientMessage::SetMini { mini } => {
                return self.change(|session| session.set_mini(mini));
            }
            ClientMessage::SetEntrants { entrants } => {
                let entrants = self.wanted_entrants(&entrants)?;
                return self.change_field(sender, |session| session.set_entrants(entrants));
            }
            ClientMessage::AddEntrants { entrants } => {
                let entrants = self.wanted_entrants(&entrants)?;
                return self.change_field(sender, |session| session.add_entrants(entrants));
            }
            ClientMessage::RemoveEntrant { driver } => {
                return self.change_field(sender, |session| session.remove_entrant(driver));
            }
            ClientMessage::MoveEntrant { driver, to } => {
                return self.change_field(sender, |session| session.move_entrant(driver, to));
            }
            ClientMessage::PlaceEntrant { driver, lane } => {
                return self.change_field(sender, |session| session.place_entrant(driver, lane));
            }
            ClientMessage::SetStartOrder { order } => {
                return self.change(|session| session.set_start_order(order));
            }
            ClientMessage::DrawStartOrder => {
                return self.change(Session::draw_start_order);
            }
            ClientMessage::DrawQualifyingOrder => {
                return self.change(Session::draw_qualifying_order);
            }
            ClientMessage::SetQualifyingOrder { drivers } => {
                return self.change(|session| session.set_qualifying_order(drivers.clone()));
            }
            ClientMessage::RecoverRun => {
                return change_run(CommandAction::RecoverRun, &Session::recover);
            }
            ClientMessage::DiscardRecovery => {
                return change_run(CommandAction::DiscardRecovery, &Session::discard_recovery);
            }
            // Only leaves a run that is over: nothing to log.
            ClientMessage::BackToSetup => {
                return self.change(|session| session.command(Command::BackToSetup));
            }
            ClientMessage::DiscardHeat => (CommandAction::DiscardHeat, Command::DiscardHeat),
            ClientMessage::EndRun => (CommandAction::EndRun, Command::EndRun),
            ClientMessage::Start { name, anyway } => {
                let name = checked_run_name(name.as_deref()).map_err(|_| ErrorCode::Invalid)?;
                return change_run(CommandAction::Start, &|session| {
                    session.check_ready(anyway)?;
                    // Its own name wins and stays the name of the next run;
                    // without one, the name of the next run names it.
                    let before = name.clone().map(|name| session.name_next_run(Some(name)));
                    let started = session.command(Command::Start);
                    if let (Err(_), Some(before)) = (&started, before) {
                        session.name_next_run(before);
                    }
                    started
                });
            }
            ClientMessage::NameNextRun { name } => {
                let name = checked_run_name(name.as_deref()).map_err(|_| ErrorCode::Invalid)?;
                return self.change(|session| {
                    session.name_next_run(name);
                    Ok(())
                });
            }
            ClientMessage::Pause => (CommandAction::Pause, Command::Pause),
            ClientMessage::Chaos => (CommandAction::Chaos, Command::Pause),
            ClientMessage::Resume => (CommandAction::Resume, Command::Resume),
            ClientMessage::End { metre_laps: None } => (CommandAction::End, Command::End),
            ClientMessage::Discard => (CommandAction::Discard, Command::Discard),
            ClientMessage::Restart => (CommandAction::Restart, Command::Restart),
            ClientMessage::Weather { rain } => (CommandAction::Weather, Command::Weather { rain }),
        };
        change_run(action, &|session| session.command(command))
    }

    /// Applies `change` to the session and, if it worked, publishes the result.
    pub(super) fn change(
        &self,
        change: impl FnOnce(&mut Session) -> Result<(), SessionError>,
    ) -> Result<(), ErrorCode> {
        let mut session = self.session();
        let counting_down = session.counting_down();
        if let Err(error) = change(&mut session) {
            // Every command but a start calls the start lights' countdown
            // off, also one refused then: the browsers and the track
            // power follow.
            let called_off = counting_down && !session.counting_down();
            drop(session);
            if called_off {
                self.publish();
            }
            return Err(error_code(error));
        }
        // Back in setup, e.g. after a discarded race: profiles changed
        // meanwhile apply now.
        self.apply_changed_profiles(&mut session);
        drop(session);
        self.publish();
        Ok(())
    }
}

/// The least role that may send `message`; `None`: anyone, also without
/// a login. Watching needs no login; every message changes something.
pub(super) fn required_role(message: &ClientMessage) -> Option<Role> {
    let race_control = Some(Role::RaceControl);
    match message {
        ClientMessage::Chaos | ClientMessage::ProbeAck { .. } => None,
        ClientMessage::Start { .. }
        | ClientMessage::NameNextRun { .. }
        | ClientMessage::Pause
        | ClientMessage::Resume
        | ClientMessage::End { .. }
        | ClientMessage::Discard
        | ClientMessage::Restart
        | ClientMessage::SimPass { .. }
        | ClientMessage::SimLeave { .. }
        | ClientMessage::SimRefuelEnter { .. }
        | ClientMessage::SimRefuelExit { .. }
        | ClientMessage::SimSector { .. }
        | ClientMessage::SimChaos { .. }
        | ClientMessage::SimStartButton { .. }
        | ClientMessage::SimReady { .. }
        | ClientMessage::SetReady { .. }
        | ClientMessage::SelectTrack { .. }
        | ClientMessage::SelectRace { .. }
        | ClientMessage::SetLength { .. }
        | ClientMessage::ReloadProfiles
        | ClientMessage::AssignLane { .. }
        | ClientMessage::ChangeDriver { .. }
        | ClientMessage::Weather { .. }
        | ClientMessage::SelectKind { .. }
        | ClientMessage::SetMini { .. }
        | ClientMessage::EndRun
        | ClientMessage::DiscardHeat
        | ClientMessage::BackToSetup
        | ClientMessage::SetEntrants { .. }
        | ClientMessage::AddEntrants { .. }
        | ClientMessage::RemoveEntrant { .. }
        | ClientMessage::MoveEntrant { .. }
        | ClientMessage::PlaceEntrant { .. }
        | ClientMessage::SetStartOrder { .. }
        | ClientMessage::DrawStartOrder
        | ClientMessage::DrawQualifyingOrder
        | ClientMessage::SetQualifyingOrder { .. }
        | ClientMessage::RecoverRun
        | ClientMessage::DiscardRecovery
        | ClientMessage::GivePenalty { .. }
        | ClientMessage::RevokePenalty { .. }
        | ClientMessage::Correct { .. }
        | ClientMessage::RevokeCorrection { .. }
        | ClientMessage::EnterMetreLaps { .. }
        | ClientMessage::NotePositions { .. }
        | ClientMessage::ReplayStart { .. }
        | ClientMessage::ReplayControl { .. }
        | ClientMessage::ReplayStop => race_control,
    }
}

fn sim_error(error: SimError) -> ErrorCode {
    match error {
        SimError::UnknownLane => ErrorCode::UnknownLane,
        SimError::Disconnected => ErrorCode::NotAllowed,
    }
}

fn error_code(error: SessionError) -> ErrorCode {
    match error {
        SessionError::NotAllowed => ErrorCode::NotAllowed,
        SessionError::UnknownProfile => ErrorCode::UnknownProfile,
        SessionError::NoProfiles => ErrorCode::NoProfiles,
        SessionError::UnknownLane => ErrorCode::UnknownLane,
        SessionError::NoEntrants => ErrorCode::NoEntrants,
        SessionError::ChaosSwitchOn => ErrorCode::ChaosSwitchOn,
        SessionError::ImportRunning => ErrorCode::ImportRunning,
        SessionError::Invalid => ErrorCode::Invalid,
        SessionError::MarkTooLarge => ErrorCode::MarkTooLarge,
        SessionError::UnknownDriver => ErrorCode::UnknownDriver,
        SessionError::DriverTwice => ErrorCode::DriverTwice,
        SessionError::DriversWithoutLane => ErrorCode::DriversWithoutLane,
        SessionError::NotReady => ErrorCode::NotReady,
    }
}

/// Logs profile files that could not be used.
/// Logs what a browser asked for and whether it was done. Simulated
/// passes come back as track events, which are logged where they arrive.
fn log_message(message: &ClientMessage, role: Option<Role>, outcome: Result<(), ErrorCode>) {
    let simulated = matches!(
        message,
        ClientMessage::SimPass { .. }
            | ClientMessage::SimLeave { .. }
            | ClientMessage::SimRefuelEnter { .. }
            | ClientMessage::SimRefuelExit { .. }
            | ClientMessage::SimSector { .. }
            | ClientMessage::SimChaos { .. }
            | ClientMessage::SimStartButton { .. }
            | ClientMessage::SimReady { .. }
    );
    // Measured and logged where they arrive.
    if matches!(message, ClientMessage::ProbeAck { .. }) {
        return;
    }
    let by = role.map_or_else(|| "no login".to_owned(), |role| format!("{role:?}"));
    match outcome {
        Ok(()) if simulated => tracing::trace!("{message:?} ({by})"),
        Ok(()) => tracing::info!("{message:?} ({by})"),
        Err(code) if simulated => tracing::debug!("refused {message:?} ({by}): {code:?}"),
        Err(code) => tracing::info!("refused {message:?} ({by}): {code:?}"),
    }
}
