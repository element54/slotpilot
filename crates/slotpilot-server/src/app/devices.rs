//! The devices of the track: their links, the power, drive and lights
//! switched on them, the pins they name, and what the connectors tell
//! ([`Target`]).

use slotpilot_store::ControllerChoice;

use super::*;
use crate::connector::{Device, same_port};
use crate::port_devices::{OnPort, PluggedIn};

impl App {
    /// The link to the track controller, for the thread that keeps it.
    /// Set while a firmware update of the OSRP device runs; nothing starts
    /// or resumes meanwhile.
    pub fn firmware_updating(&self) -> Arc<AtomicBool> {
        self.firmware_updating.clone()
    }

    /// The link to the track's main device.
    pub fn link(&self) -> Link {
        self.links.main()
    }

    /// The links to every device of the track, for the threads that keep
    /// them.
    pub fn links(&self) -> &Links {
        &self.links
    }

    /// The name the chosen track profile gives its device `id`.
    pub fn device_name(&self, id: &DeviceId) -> Option<String> {
        self.session()
            .track()
            .devices
            .iter()
            .find(|device| device.id == *id)
            .map(|device| device.name.clone())
    }

    /// Whether device `id` of the track is connected.
    pub(super) fn connected(&self, id: &DeviceId) -> bool {
        self.links.get(id).is_some_and(|link| link.connected())
    }

    /// Whether a run may start or go on as far as the devices go: the main
    /// device, every device whose failure pauses the race and every device
    /// refused for its wiring is connected (and not under a connector
    /// test), and no device connected with timing inputs still has its
    /// clock matched to the main device's. A device that only warns may be
    /// missing.
    ///
    /// The links are asked for the chosen track first: one just chosen by
    /// another browser may not have been published yet, and its devices
    /// would be taken for connected while those of the track before still
    /// are.
    pub(super) fn devices_ready(&self) -> bool {
        let (track, group) = {
            let session = self.session();
            self.links.want(session.track());
            (session.track().clone(), session.devices().clone())
        };
        track.devices.iter().all(|device| {
            let Some(link) = self.links.get(&device.id) else {
                return false;
            };
            let status = link.status();
            let connected = status.state == DeviceState::Connected;
            let needed = device.main
                || device.on_failure == OnFailure::Pause
                || status.error == Some(ControllerError::Wiring);
            let syncing = connected
                && group.clock(&device.id).0 == DeviceClock::Syncing
                && has_timing_inputs(&track, device.id);
            (!needed || connected) && !syncing
        })
    }

    /// How the connection to each device wanted stands, by its id.
    pub(super) fn link_statuses(&self) -> Vec<(DeviceId, LinkStatus)> {
        self.links
            .all()
            .into_iter()
            .map(|(id, link)| (id, link.status()))
            .collect()
    }

    /// Matches the devices' clocks to the main device's with their
    /// newest clock samples, and sends the status if what it shows of
    /// them changed. Called every 250 ms, also in setup.
    pub fn sync_clocks(&self) {
        let changed = self.session().sync_clocks(Instant::now());
        if changed {
            self.publish_status();
        }
    }

    /// The track power each lane should get: as the race wants it, or as
    /// switched for a test while in setup.
    pub(super) fn wanted_power(&self, snapshot: &Snapshot, waits_in_setup: bool) -> Vec<bool> {
        let lanes = snapshot.track.lanes.len();
        let mut test = self.power_test.lock_or_recover();
        if !waits_in_setup || test.as_ref().is_some_and(|t| t.len() != lanes) {
            *test = None;
        }
        test.clone().unwrap_or_else(|| {
            (0..lanes)
                .map(|lane| snapshot.track_power && !snapshot.power_cut.contains(&lane))
                .collect()
        })
    }

    /// Switches the track power of every lane on every device, if it
    /// changed.
    pub(super) fn switch_power(&self, devices: &DeviceGroup, power: Vec<bool>) {
        let mut switched = self.power_switched.lock_or_recover();
        if switched.as_ref() != Some(&power) {
            devices.set_power(&power);
            *switched = Some(power);
        }
    }

    /// Tells the devices what the cars should do, if it changed.
    pub(super) fn switch_drive(&self, devices: &DeviceGroup, drive: Drive) {
        let mut switched = self.drive_switched.lock_or_recover();
        if *switched != Some(drive) {
            devices.set_drive(drive);
            *switched = Some(drive);
        }
    }

    /// Tells the track's Control Unit, if it is the main device and
    /// connected, what the run wants of it: before a start (a countdown or a
    /// start at once) a reset of its timer, which also clears its pit lane
    /// flags and fills the tanks unless its lights are on, sent before the
    /// start key is pressed; and the mask of the cars without a driver in
    /// the run, whose passes it then ignores (none in setup, between runs
    /// and after the end). The Control Unit clears the mask whenever its
    /// lights change; its connection sends it again.
    pub(super) fn switch_control_unit(&self, starts: u64, in_run: Option<Vec<bool>>) {
        let Some(cu) = self.links.main().control_unit() else {
            return;
        };
        {
            let mut reset_for = self.timer_reset_for.lock_or_recover();
            if *reset_for != starts {
                cu.reset_timer();
                *reset_for = starts;
            }
        }
        let mask = in_run.map_or(0, |lanes| {
            (0..usize::from(slotpilot_cc_carrera_cu::LANES))
                .filter(|&lane| !lanes.get(lane).copied().unwrap_or(false))
                .fold(0u8, |mask, lane| mask | 1 << lane)
        });
        let mut switched = self.mask_switched.lock_or_recover();
        if *switched != Some(mask) {
            cu.set_mask(mask);
            *switched = Some(mask);
        }
    }

    /// Shows the start lights on the devices' lamps, if they changed.
    /// Called after every change and, since the lights also change with
    /// time (the countdown, a flashing yellow), every few milliseconds.
    pub fn switch_lights(&self) {
        // Held while asking the session, so a later call never shows
        // older lights.
        let mut switched = self.lights_switched.lock_or_recover();
        let (lights, devices) = {
            let session = self.session();
            (session.lamps(), session.devices().clone())
        };
        if *switched != Some(lights) {
            devices.set_lights(lights);
            *switched = Some(lights);
        }
    }

    /// The connection to device `device` of the track broke: losing the
    /// main device or one whose profile says so pauses what runs, as race
    /// control would; losing another is logged and shown.
    pub fn device_lost(&self, device: &DeviceId) {
        {
            let mut session = self.session();
            let at = session.now();
            session.device_lost(device, at);
        }
        self.publish();
    }

    /// Keeps the pins a connected device names, and with `track` that this
    /// track profile uses it, so the track profile editor can name the
    /// pins while the device is away. Controllers without an id or names
    /// change nothing.
    pub fn remember_pins(&self, info: &slotpilot_cc::ControllerInfo, track: Option<&str>) {
        let Some(device_id) = &info.device_id else {
            return;
        };
        if info.pins.is_empty() {
            return;
        }
        let pins: Vec<DevicePin> = info
            .pins
            .iter()
            .map(|pin| DevicePin {
                number: pin.number,
                label: pin.label.clone(),
                output_label: pin.output_label.clone(),
                input: pin.input,
                output: pin.output,
            })
            .collect();
        let seen_at_s = crate::auth::unix_now();
        if let Err(error) = self
            .roster
            .db()
            .remember_device_pins(device_id, &pins, seen_at_s, track)
        {
            tracing::warn!(%error, device_id, "could not keep the pins of the device");
        }
    }

    /// Keeps that device `profile_device` of the track profile `track`
    /// connected to the device `info` names by its own id, if it has one.
    fn remember_track_device(
        &self,
        info: &slotpilot_cc::ControllerInfo,
        track: &str,
        profile_device: DeviceId,
    ) {
        let Some(device_id) = &info.device_id else {
            return;
        };
        if let Err(error) = self
            .roster
            .db()
            .remember_track_device(track, profile_device, device_id)
        {
            tracing::warn!(%error, device_id, "could not keep the device of the track");
        }
    }

    /// Keeps what the connector test learns of the device it connected to.
    pub fn remember_tested(&self, device: &Device, info: &slotpilot_cc::ControllerInfo) {
        match device {
            Device::Osrp(port) => self.remember_osrp_device(Some(port), info),
            _ => self.remember_pins(info, None),
        }
    }

    /// Keeps the pins of an OSRP device just connected to and, over a
    /// cable, the serial port `port` it is on.
    pub fn remember_osrp_device(&self, port: Option<&str>, info: &slotpilot_cc::ControllerInfo) {
        self.remember_pins(info, None);
        if let Some(port) = port {
            self.remember_port(port, info);
        }
    }

    /// Keeps that the OSRP device `info` names is on the serial port
    /// `port`, all a track profile knows of it.
    fn remember_port(&self, port: &str, info: &slotpilot_cc::ControllerInfo) {
        let Some(device_id) = &info.device_id else {
            return;
        };
        let seen = PluggedIn::now().seen(port, device_id);
        if let Err(error) = self.roster.db().remember_port_device(seen) {
            tracing::warn!(%error, device_id, port, "could not keep the port of the device");
        }
    }

    /// The pins, as last seen, of the OSRP device on the serial port
    /// `port` ([`PluggedIn::device_on`]). If none was seen there yet (e.g.
    /// it connected before ports were kept), of the device that `device`
    /// (without it the main device) of the saved track profile `track`
    /// connected to last, if the profile has it on this port.
    pub fn known_pins_on_port(
        &self,
        port: &str,
        track: Option<&str>,
        device: Option<&str>,
    ) -> Option<KnownPinsDto> {
        // Asked before the database is locked: the system may take a while.
        let plugged_in = PluggedIn::now();
        let on_port = {
            let db = self.roster.db();
            let is_known = |id: &str| matches!(db.device_pins(id), Ok(Some(_)));
            plugged_in.device_on(port, &db.port_devices().ok()?, is_known)
        };
        match on_port {
            OnPort::Seen(device_id) => self.known_pins(None, Some(&device_id)),
            OnPort::Another => None,
            OnPort::Unknown => {
                let saved = {
                    let session = self.session();
                    let track = session.track_profile(track?)?;
                    let profile = match device {
                        Some(id) => track.devices.iter().find(|d| d.id.as_str() == id)?,
                        None => track.main_device(),
                    };
                    match &profile.connection {
                        ControllerChoice::OsrpSerial { port: saved } if same_port(saved, port) => {
                            profile.id
                        }
                        _ => return None,
                    }
                };
                let device_id = self
                    .roster
                    .db()
                    .track_profile_device(track?, saved)
                    .ok()??;
                self.known_pins(None, Some(&device_id))
            }
        }
    }

    /// The pins, as last seen, of the device that device `device` of the
    /// track profile `track` connected to last; else of the device with
    /// the own id `device`; else of the device the track profile's main
    /// device connected to last.
    pub fn known_pins(&self, track: Option<&str>, device: Option<&str>) -> Option<KnownPinsDto> {
        let db = self.roster.db();
        let of_profile = || {
            let profile_device = DeviceId::new(device?)?;
            db.track_profile_device(track?, profile_device).ok()?
        };
        let device_id = match (of_profile(), device) {
            (Some(id), _) => id,
            (None, Some(id)) => id.to_owned(),
            (None, None) => db.track_device(track?).ok()??,
        };
        let known = db.device_pins(&device_id).ok()??;
        Some(KnownPinsDto {
            device_id: known.device_id,
            pins: known.pins.into_iter().map(PinNameDto::from).collect(),
            seen_at_s: known.seen_at_s,
        })
    }
}

impl Target for App {
    fn attach(&self, device: &DeviceId, controller: Arc<dyn Controller>) {
        let info = controller.info();
        let (track, main, port) = {
            let mut session = self.session();
            if !session.attach_device(*device, controller) {
                return;
            }
            let track = session.track();
            let port = track
                .devices
                .iter()
                .find(|profile| profile.id == *device)
                .and_then(|profile| match &profile.connection {
                    ControllerChoice::OsrpSerial { port } => Some(port.clone()),
                    _ => None,
                });
            let main = track.main_device().id == *device;
            (track.id.clone(), main, port)
        };
        self.remember_pins(&info, main.then_some(track.as_str()));
        self.remember_track_device(&info, &track, *device);
        // The new controller does not know the power switched or the
        // lights shown before.
        *self.power_switched.lock_or_recover() = None;
        *self.drive_switched.lock_or_recover() = None;
        *self.mask_switched.lock_or_recover() = None;
        *self.lights_switched.lock_or_recover() = None;
        self.publish();
        // Last, as asking the system for its ports may take a while.
        if let Some(port) = port {
            self.remember_port(&port, &info);
        }
    }

    fn event(&self, device: &DeviceId, event: TrackEvent) {
        self.track_event(DeviceEvent { device, event });
    }

    fn lost(&self, device: &DeviceId) {
        self.device_lost(device);
    }

    fn interrupted(&self, device: &DeviceId, interrupted: bool) {
        self.session().device_interrupted(device, interrupted);
        self.publish();
    }

    fn detach(&self, device: &DeviceId) {
        self.session().detach_device(device);
        self.publish();
    }

    fn changed(&self) {
        self.publish();
    }
}

/// What the cars should do: wait for the start lights while they count
/// down, else drive while the track power is on, else stop.
pub(super) fn wanted_drive(snapshot: &Snapshot, counting_down: bool) -> Drive {
    if counting_down {
        Drive::Countdown
    } else if snapshot.track_power {
        Drive::Free
    } else {
        Drive::Halted
    }
}
