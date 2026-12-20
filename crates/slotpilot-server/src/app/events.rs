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
    /// live, or the start lights count down.
    pub fn is_live(&self) -> bool {
        let session = self.session();
        session.counting_down()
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
        let received = Instant::now();
        let pass = {
            let mut session = self.session();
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
