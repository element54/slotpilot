//! Track events from the devices, and time passing.

use super::*;

impl App {
    /// Lets time pass, e.g. for the end of a time race, and publishes the
    /// result; called regularly while something runs.
    pub fn tick(&self) {
        self.session().tick();
        self.publish();
    }

    /// Whether a race is running or paused, so its clock should be shown
    /// live, or the start lights count down, or a heat ends by itself once
    /// its cars have rolled out.
    pub fn is_live(&self) -> bool {
        let session = self.session();
        session.counting_down()
            || session.rolling_out()
            || matches!(
                session.snapshot().state,
                RaceStatus::Running | RaceStatus::Paused
            )
    }

    /// Hands a track event of the main device to the race.
    #[cfg(test)]
    pub(crate) fn main_event(&self, event: TrackEvent) {
        let device = self.session().track().main_device().id;
        self.track_event(DeviceEvent {
            device: &device,
            event,
        });
    }

    /// Hands a device's track event to the race, its times put on the
    /// main device's clock.
    pub fn track_event(&self, DeviceEvent { device, event }: DeviceEvent) {
        if let TrackEvent::StartButton { button, .. } = event {
            self.start_button(device, button);
            return;
        }
        if let TrackEvent::Key {
            key: slotpilot_cc::Key::Start,
            at,
        } = event
        {
            self.start_key(device, at);
            return;
        }
        let received = Instant::now();
        let tested = self.is_track_tested();
        let pass = {
            let mut session = self.session();
            session.testing_wiring(tested);
            let event = session.devices().race_event(device, event);
            // The controller clock of its latest answer, which brought it.
            let now = session.devices().now();
            session.device_event(device, event);
            let pass = match event {
                TrackEvent::Pass { lane, at } => Some((lane, now.since(at).unwrap_or_default())),
                _ => None,
            };
            (pass, session.take_resume_due())
        };
        let (pass, resume_due) = pass;
        if resume_due {
            self.resume_after_chaos_switches();
        }
        self.publish();
        if let Some((lane, age)) = pass {
            let id = {
                let mut latency = self.latency.lock_or_recover();
                latency
                    .is_on()
                    .then(|| latency.probe(lane, age, received, Instant::now()))
            };
            if let Some(id) = id {
                let _ = self.updates.send(to_json(&ServerMessage::Probe { id }));
            }
        }
    }

    /// Start button `button` of device `device` (counting that device's
    /// start buttons in the track profile from 0) was held: it gives race
    /// control's Start or Resume as the state asks, with the same checks
    /// and no login, as physical access is enough. What it cannot start is
    /// told on the race views and in race control, and logged.
    fn start_button(&self, device: &DeviceId, button: usize) {
        let (pressed, press) = {
            let session = self.session();
            let track = session.track();
            let pin = track
                .start_buttons()
                .filter(|pin| pin.device == *device)
                .nth(button);
            let profile = track.device(*device);
            // The simulator plays a start button also without one in the
            // track profile, as it plays chaos buttons.
            let simulated = profile.is_some_and(|device| !device.connection.is_hardware());
            if pin.is_none() && !simulated {
                tracing::warn!(
                    "start button {} of device \"{device}\" is not wired",
                    button + 1
                );
                return;
            }
            let pressed = CommandButton {
                device: profile.map_or_else(|| device.to_string(), |device| device.name.clone()),
                input: pin.map(|pin| pin.input),
                refused: None,
            };
            (pressed, session.button_press())
        };
        self.press_start(pressed, press);
    }

    /// The start key of the Control Unit `device` was pressed at the track
    /// (at `at` on its clock). The Control Unit has acted on it already: it
    /// stopped every car (all reds on), began its countdown, or went back
    /// to all reds during one. The service follows, as the track profile
    /// says the key does (chaos unless its entry says start):
    ///
    /// - while something runs or the start lights count down: a pause,
    ///   which calls a countdown off (chaos: as a chaos button of no lane;
    ///   start: as race control's Pause given by the key);
    /// - in a pause: a resume, with race control's checks, as the Control
    ///   Unit then counts down and lets the cars go; if refused, the
    ///   service keeps the cars halted (the Control Unit is pressed back);
    /// - in setup and between heats or qualifying runs: with start, race
    ///   control's Start, counting down on the Control Unit; with chaos,
    ///   nothing (the Control Unit halts and releases the cars itself);
    /// - after the end: nothing; with start it is refused as a start
    ///   button's is.
    fn start_key(&self, device: &DeviceId, at: slotpilot_core::Timestamp) {
        let (action, pressed, press, state, counting) = {
            let session = self.session();
            let track = session.track();
            let action = track.key_action(*device, slotpilot_store::ControllerKey::Start);
            let pressed = CommandButton {
                device: track
                    .device(*device)
                    .map_or_else(|| device.to_string(), |profile| profile.name.clone()),
                input: None,
                refused: None,
            };
            let state = session.snapshot().state;
            (
                action,
                pressed,
                session.button_press(),
                state,
                session.counting_down(),
            )
        };
        let chaos = action == slotpilot_store::ButtonAction::Chaos;
        if counting || state == RaceStatus::Running {
            if chaos {
                let event = TrackEvent::Chaos {
                    lanes: Lanes::NONE,
                    at,
                };
                let resume_due = {
                    let mut session = self.session();
                    let event = session.devices().race_event(device, event);
                    session.device_event(device, event);
                    session.take_resume_due()
                };
                if resume_due {
                    self.resume_after_chaos_switches();
                }
                self.publish();
            } else {
                let given = pressed.clone();
                let outcome = self.change(|session| {
                    session.given_by_button(given, CommandAction::Pause, |session| {
                        session.command(Command::Pause)
                    })
                });
                if let Err(code) = outcome {
                    tracing::info!("start key ({}): no pause: {code:?}", pressed.device);
                }
            }
            return;
        }
        match (state, press) {
            (RaceStatus::Paused, _) => self.press_start(pressed, ButtonPress::Resume),
            (_, ButtonPress::Start | ButtonPress::Refused(..)) if !chaos => {
                self.press_start(pressed, press)
            }
            _ => tracing::info!(
                "start key pressed ({}): the Control Unit acts on it alone",
                pressed.device
            ),
        }
    }

    /// Gives race control's Start or Resume as `press` says for `pressed`,
    /// a start button or a Control Unit's start key, with the checks of
    /// race control's buttons, or tells why it cannot.
    fn press_start(&self, pressed: CommandButton, press: ButtonPress) {
        let from = button_text(&pressed);
        let (action, command) = match press {
            ButtonPress::Ignored => {
                tracing::info!("start button held ({from}): nothing to start now");
                return;
            }
            ButtonPress::Refused(action, reason) => {
                return self.refuse_start_button(pressed, action, reason);
            }
            ButtonPress::Start => (CommandAction::Start, Command::Start),
            ButtonPress::Resume => (CommandAction::Resume, Command::Resume),
        };
        if self.firmware_updating.load(Ordering::SeqCst) {
            return self.refuse_start_button(pressed, action, StartRefusal::UpdateRunning);
        }
        if !self.devices_ready() {
            return self.refuse_start_button(pressed, action, StartRefusal::NotConnected);
        }
        let given = pressed.clone();
        let outcome = self.change(|session| {
            session.given_by_button(given, action, |session| session.command(command))
        });
        match outcome {
            Ok(()) => tracing::info!("{action:?} by start button ({from})"),
            Err(code) => {
                let reason = match code {
                    ErrorCode::NoEntrants => StartRefusal::NoEntrants,
                    ErrorCode::DriversWithoutLane => StartRefusal::DriversWithoutLane,
                    ErrorCode::ChaosSwitchOn => StartRefusal::ChaosSwitchOn,
                    ErrorCode::ImportRunning => StartRefusal::ImportRunning,
                    _ => StartRefusal::NotAllowed,
                };
                self.refuse_start_button(pressed, action, reason);
            }
        }
    }

    /// Tells that a start button's press started nothing, for `reason`.
    fn refuse_start_button(
        &self,
        button: CommandButton,
        action: CommandAction,
        reason: StartRefusal,
    ) {
        tracing::info!(
            "start by button refused ({}): {reason:?}",
            button_text(&button)
        );
        self.session().button_refused(button, action, reason);
        self.publish();
    }

    /// Resumes once the last chaos switch is off after a pause a switch
    /// made, with the checks of race control's `resume`: not while a
    /// firmware update runs or a needed device is missing or matching its
    /// clock. Else the race stays paused, and race control sees why and
    /// resumes once it can.
    fn resume_after_chaos_switches(&self) {
        if self.firmware_updating.load(Ordering::SeqCst) {
            tracing::warn!("the chaos switches are off, but a firmware update runs: still paused");
            return;
        }
        if !self.devices_ready() {
            tracing::warn!("the chaos switches are off, but a device is not ready: still paused");
            return;
        }
        if let Err(error) = self.session().command(Command::Resume) {
            tracing::debug!("the chaos switches are off, but no resume: {error:?}");
        }
    }
}

/// A start button as the log names it: "Main · input 9", or the device
/// alone for one the simulator played.
fn button_text(button: &CommandButton) -> String {
    match button.input {
        Some(input) => format!("{} · input {input}", button.device),
        None => button.device.clone(),
    }
}
