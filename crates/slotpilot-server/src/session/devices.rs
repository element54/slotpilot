//! The devices of the track: attaching and losing them, their clocks,
//! and their chaos switches and buttons.

use super::*;

impl Session {
    /// Device `id` of the chosen track profile as the run's events name
    /// it; `None` for one the profile does not have.
    pub(super) fn result_device(&self, id: DeviceId) -> Option<ResultDevice> {
        self.track.device(id).map(|device| ResultDevice {
            id,
            name: device.name.clone(),
        })
    }

    /// Whether losing device `id` pauses the race: the main device always
    /// does, another as its profile says. A device the chosen track
    /// profile does not have pauses, to be safe.
    fn pauses_on_failure(&self, id: DeviceId) -> bool {
        self.track
            .device(id)
            .is_none_or(|device| device.main || device.on_failure == OnFailure::Pause)
    }

    /// The devices of the track, e.g. to switch their power.
    pub fn devices(&self) -> &DeviceGroup {
        &self.devices
    }

    /// Matches the devices' clocks to the main device's with their
    /// newest clock samples; see [`DeviceGroup::sync`].
    pub fn sync_clocks(&mut self, host_now: std::time::Instant) -> bool {
        self.devices.sync(host_now)
    }

    /// Device `id` is no longer connected for now; see
    /// [`DeviceGroup::detach`].
    pub fn detach_device(&mut self, id: &DeviceId) {
        self.cut_free_laps_of(*id);
        self.devices.detach(id);
    }

    /// The chosen track profile is `track` from now on; the devices go by
    /// its ids.
    pub(super) fn set_track(&mut self, track: TrackProfile) {
        self.cut_free_laps_for(&track);
        let kept = self.devices.set_track(&track);
        // A switch that is on goes by its device's new id too, or its
        // release would not be known; one of a device gone is gone.
        self.chaos_switches = std::mem::take(&mut self.chaos_switches)
            .into_iter()
            .filter_map(|(device, lane)| {
                let &(_, to) = kept.iter().find(|(from, _)| *from == device)?;
                Some((to, lane))
            })
            .collect();
        if track.id != self.track.id {
            self.ready.clear();
        }
        self.track = track;
        self.name_lanes();
    }

    /// Takes the events and time of `controller` as device `id` from now
    /// on, e.g. after reconnecting. For the main device the race clock
    /// goes on from where it is, since the new controller's clock may
    /// show anything. A device the chosen track profile does not have,
    /// e.g. one of the track chosen before, is not taken (`false`).
    pub fn attach_device(&mut self, id: DeviceId, controller: Arc<dyn Controller>) -> bool {
        if self.track.device(id).is_none() {
            tracing::debug!("device \"{id}\" is not one of the chosen track's; not attached");
            return false;
        }
        self.cut_free_laps_of(id);
        let session_at = self.now();
        let controller_at = controller.now();
        if self.devices.attach(id, controller) {
            self.clock = Some(ClockShift {
                controller_at,
                session_at,
            });
        }
        // It reports its switches that are on as it connects; those of
        // the other devices stay as they are.
        self.chaos_switches.retain(|(device, _)| *device != id);
        if self.run.is_some() {
            self.log_device_event(
                ResultEventKind::ConnectionRestored,
                None,
                Some(id),
                session_at,
                true,
            );
        }
        true
    }

    /// The connection to the main device broke: pauses what runs or
    /// counts down, as race control would, since no passes arrive any
    /// more.
    #[cfg(test)]
    pub fn connection_lost(&mut self) {
        let main = self.track.main_device().id;
        let now = self.now();
        self.device_lost(&main, now);
    }

    /// The connection to device `device` broke at `at` on the race clock
    /// ([`Self::now`]). The main device, and another whose profile says
    /// so, pause what runs or counts down, as race control would, and it
    /// is announced; another is only logged during a run. Its chaos
    /// switches that are on stay on until it connects again.
    pub fn device_lost(&mut self, device: &DeviceId, at: Timestamp) {
        self.cut_free_laps_of(*device);
        if self.pauses_on_failure(*device) {
            self.connection_lost_at(at, *device);
        } else if self.run.is_some() {
            self.log_device_event(
                ResultEventKind::ConnectionLost,
                None,
                Some(*device),
                at,
                true,
            );
        }
    }

    /// The connection to `device` broke and is being made again
    /// (`interrupted`), or was in time: only logged during a run, which
    /// goes on.
    pub fn device_interrupted(&mut self, device: &DeviceId, interrupted: bool) {
        self.cut_free_laps_of(*device);
        if self.run.is_some() {
            let kind = if interrupted {
                ResultEventKind::ConnectionInterrupted
            } else {
                ResultEventKind::ConnectionRestored
            };
            let now = self.now();
            self.log_device_event(kind, None, Some(*device), now, true);
        }
    }

    /// Pauses what runs or counts down as of `at` on the race clock, for
    /// the connection to `device` lost then, and announces it.
    fn connection_lost_at(&mut self, at: Timestamp, device: DeviceId) {
        let running = self.counting_down()
            || self.heat.is_some() && self.snapshot().state == RaceStatus::Running;
        if running && self.command_from(Command::Pause, at).is_ok() {
            self.journal_or_hold(JournalEntry::ConnectionLost {
                at_ms: at.as_millis(),
                device: Some(device),
            });
            self.say_by(AnnouncementDto::ConnectionLost, at, Some(device));
        }
    }

    /// For a simulated chaos input of `lane` (`None`: the first without a
    /// lane): if the track profile makes it a switch, whether pressing it
    /// switches it on (else off again); `None` for a button.
    pub fn chaos_switch_toggled(&self, lane: Option<usize>) -> Option<bool> {
        let input = self.track.chaos_button(lane)?;
        let main = self.track.main_device().id;
        (input.kind == ButtonKind::Switch).then(|| !self.chaos_switches.contains(&(main, lane)))
    }

    /// A chaos switch of `lane` (or of none) on `device` was switched on
    /// or off. On, it pauses as a button does and holds every start and
    /// resume; the last one off, of any device, makes a resume due if a
    /// switch made the pause, which the service gives as race control
    /// would, with the same checks ([`Session::take_resume_due`]).
    pub(super) fn chaos_switch(&mut self, device: DeviceId, lane: Option<usize>, on: bool) {
        let now = self.now();
        if on {
            self.chaos_switches.push((device, lane));
            if self.chaos_button(lane, device) {
                self.switch_paused = true;
            }
            self.check_power(now, false);
            return;
        }
        let Some(index) = self
            .chaos_switches
            .iter()
            .position(|&switch| switch == (device, lane))
        else {
            return;
        };
        self.chaos_switches.remove(index);
        if self.run.is_some() {
            self.log_device_event(ResultEventKind::ChaosOff, lane, Some(device), now, true);
        }
        if self.chaos_switches.is_empty() {
            self.resume_due = self.switch_paused && self.snapshot().state == RaceStatus::Paused;
            self.switch_paused = false;
        }
        self.check_power(now, false);
    }

    /// Whether switching the last chaos switch off made a resume due since
    /// the last call. The service then resumes as race control's `resume`
    /// would, if its checks let it (every needed device connected, no
    /// firmware update); else the race stays paused for race control.
    pub fn take_resume_due(&mut self) -> bool {
        std::mem::take(&mut self.resume_due)
    }

    /// A chaos button was pressed, of `lane` or of none: a pause, as race
    /// control gives it, announced with the lane. Nothing while nothing
    /// runs or counts down. Returns whether it paused.
    pub(super) fn chaos_button(&mut self, lane: Option<usize>, device: DeviceId) -> bool {
        let running = self.counting_down()
            || self.heat.is_some() && self.snapshot().state == RaceStatus::Running;
        let now = self.now();
        if running && self.command(Command::Pause).is_ok() {
            self.journal_or_hold(JournalEntry::Chaos {
                lane,
                at_ms: now.as_millis(),
                device: Some(device),
            });
            self.say_by(AnnouncementDto::ChaosCalled { lane }, now, Some(device));
            if let (Some(lane), Some(penalty)) = (lane, self.profile().penalties.chaos) {
                // The next heat of a race in heats, not the one driven before.
                let before_heat = matches!(
                    &self.heat,
                    Some(Heat::Meeting { meeting, .. }) if meeting.heat_race().is_none()
                );
                match self.row_of_lane(lane) {
                    Some(row) if self.heat.is_some() && self.run.is_some() && !before_heat => {
                        let _ = self.penalize(row, None, penalty, None, PenaltySource::Chaos, now);
                    }
                    // During the countdown before a start: at the start.
                    _ => self
                        .pending_penalties
                        .push((lane, penalty, PenaltySource::Chaos)),
                }
            }
            return true;
        }
        false
    }
}
