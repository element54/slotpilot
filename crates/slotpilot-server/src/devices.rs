//! The devices of the track: the controllers the chosen track profile
//! connects, one of them the main device. The main device's clock is the
//! clock of the race; events of the others are put on it, matched by
//! clock samples ([`ClockSync`]) or, until their clocks are matched, as
//! of when they arrive. Each device is a [`Controller`] of its own; the
//! group is not one, it hands every switch to all of them.
//!
//! Devices go by the ids the track profile gives them; a group holds the
//! devices connected, the main one always (until its device connects,
//! the controller that stood in for it).

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use slotpilot_cc::{Controller, Drive, Features, Lights, TrackEvent};
use slotpilot_core::Timestamp;
pub use slotpilot_store::DeviceId;
use slotpilot_store::{
    BepfeLight, DeviceProfile, LaneRefuel, OutputPin, SpeedTrap, StartLight, TrackProfile,
    relay_power,
};

use crate::clock_sync::{Added, ClockSync, SyncState};
use crate::connector::{Attach, Device, LinkStatus};
use crate::protocol::{
    DeviceClock, DeviceDto, DeviceStartLightDto, DeviceState, InterruptionDto, LampDto,
};

/// A device that has given no clock sample this long after it was
/// attached gives none: its events count as of when they arrive.
const NO_SAMPLES_AFTER: Duration = Duration::from_secs(5);

/// The host time all clock samples are measured from, fixed for the
/// whole process.
fn origin() -> Instant {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    *ORIGIN.get_or_init(Instant::now)
}

/// `at` in ns since [`origin`]; `None` before it.
fn host_ns(at: Instant) -> Option<u64> {
    at.checked_duration_since(origin())
        .map(|since| u64::try_from(since.as_nanos()).unwrap_or(u64::MAX))
}

/// Whether device `id` of `track` has timing inputs: a lane's
/// start/finish, refuel, timing point or speed trap sensor.
pub fn has_timing_inputs(track: &TrackProfile, id: DeviceId) -> bool {
    track.lanes.iter().any(|lane| {
        let refuel = match lane.refuel {
            LaneRefuel::Sensor { sensor } => vec![sensor],
            LaneRefuel::Zone { entry, exit } => vec![entry, exit],
            LaneRefuel::StartFinish | LaneRefuel::Nowhere => Vec::new(),
        };
        let trap = match lane.speed_trap {
            Some(SpeedTrap::Sensors { entry, exit, .. }) => vec![entry, exit],
            None | Some(SpeedTrap::Sector { .. }) => Vec::new(),
        };
        std::iter::once(lane.sensor)
            .chain(refuel)
            .chain(lane.timing_points.iter().map(|point| point.sensor))
            .chain(trap)
            .any(|pin| pin.is_some_and(|pin| pin.device == id))
    })
}

/// The id the simulator has while it stands in before the chosen track
/// profile is wanted, e.g. on starting: the id the default track profile
/// gives its simulator. Once a track is chosen, its main device's id is
/// used, also for the simulator standing in during a connector test.
pub fn stand_in() -> DeviceId {
    DeviceId::new("simulator").expect("a device id")
}

/// The devices of `track` as status and diagnostics show them, in the
/// profile's order, each with its connection as its link in `links`
/// says it stands (a device without a link yet is connecting) and its
/// clock as `group` matches it.
pub fn device_list(
    track: &TrackProfile,
    links: &[(DeviceId, LinkStatus)],
    group: &DeviceGroup,
) -> Vec<DeviceDto> {
    track
        .devices
        .iter()
        .map(|device| {
            let (clock, accuracy_ms) = if device.connection.has_clock() {
                group.clock(&device.id)
            } else {
                (DeviceClock::None, None)
            };
            let listed = DeviceDto {
                clock,
                timing_inputs: has_timing_inputs(track, device.id),
                accuracy_ms,
                ..unlinked(device)
            };
            match links.iter().find(|(id, _)| *id == device.id) {
                Some((_, link)) => DeviceDto {
                    kind: link.kind,
                    port: link.port.clone(),
                    box_number: link.box_number,
                    address: link.address.clone(),
                    uid: link.uid.clone(),
                    state: link.state,
                    interruption: link.interruption.map(|interruption| InterruptionDto {
                        passes_follow: interruption.events_kept
                            && listed.timing_inputs
                            && matches!(listed.clock, DeviceClock::Main | DeviceClock::Synced),
                    }),
                    error: link.error,
                    detail: link.detail.clone(),
                    found_config: link.found_config,
                    control_unit: link.control_unit.clone(),
                    power_bypassed: link.power_bypassed,
                    ..listed
                },
                None => listed,
            }
        })
        .collect()
}

/// `device` connecting, where its track profile says to find it, its
/// clock not matched yet.
fn unlinked(device: &DeviceProfile) -> DeviceDto {
    let wired = match Attach::of(&device.connection) {
        Attach::Simulator(_) => None,
        Attach::Device(device) => Some(device),
    };
    DeviceDto {
        id: device.id,
        name: device.name.clone(),
        kind: device.connection.kind(),
        main: device.main,
        on_failure: device.on_failure,
        state: DeviceState::Connecting,
        interruption: None,
        error: None,
        detail: None,
        port: wired.as_ref().and_then(|d| d.port()).map(str::to_owned),
        box_number: wired.as_ref().and_then(|d| d.box_number()),
        address: wired.as_ref().and_then(|d| d.address()),
        uid: wired.as_ref().and_then(|d| d.uid()).map(str::to_owned),
        clock: if device.main {
            DeviceClock::Main
        } else if device.connection.has_clock() {
            DeviceClock::Syncing
        } else {
            DeviceClock::None
        },
        timing_inputs: false,
        accuracy_ms: None,
        found_config: None,
        start_lights: device
            .start_lights
            .iter()
            .map(start_light)
            .chain(device.connection.own_start_light().map(own_start_light))
            .collect(),
        control_unit: None,
        power_bypassed: false,
    }
}

/// A start light of a track profile as the status lists it: its type and
/// the lamps wired, an output each or an LED lamp with cells.
fn start_light(light: &StartLight) -> DeviceStartLightDto {
    let (red, green, yellow, ambers): (Vec<bool>, bool, bool, Vec<bool>) = match light {
        StartLight::Outputs {
            red,
            green,
            yellow,
            ambers,
            ..
        } => (
            vec![true; red.len()],
            green.is_some(),
            yellow.is_some(),
            vec![true; ambers.len()],
        ),
        StartLight::Leds(led) => (
            led.red.iter().map(|cells| !cells.is_empty()).collect(),
            !led.green.is_empty(),
            !led.yellow.is_empty(),
            led.ambers.iter().map(|cells| !cells.is_empty()).collect(),
        ),
    };
    let wired = |lamps: &[LampDto], wired: Vec<bool>| {
        lamps
            .iter()
            .zip(wired)
            .filter_map(|(&lamp, wired)| wired.then_some(lamp))
            .collect::<Vec<_>>()
    };
    let lamps = wired(&LampDto::REDS, red)
        .into_iter()
        .chain(green.then_some(LampDto::Green))
        .chain(yellow.then_some(LampDto::Yellow))
        .chain(wired(&LampDto::AMBERS, ambers))
        .collect();
    DeviceStartLightDto {
        light_type: light.light_type().into(),
        lamps,
    }
}

/// The start light plugged into a Bepfe-Impulselektronik, listed as
/// [`start_light`] does.
fn own_start_light(light: BepfeLight) -> DeviceStartLightDto {
    let reds = LampDto::REDS.into_iter().take(light.reds());
    DeviceStartLightDto {
        light_type: light.light_type().into(),
        lamps: reds
            .chain(light.has_green().then_some(LampDto::Green))
            .collect(),
    }
}

/// Where a device of a track profile is connected, to tell devices of two
/// track profiles apart: the wired device, or `None` for the simulator
/// (a track has at most one).
pub fn connection_of(device: &DeviceProfile) -> Option<Device> {
    match Attach::of(&device.connection) {
        Attach::Simulator(_) => None,
        Attach::Device(device) => Some(device),
    }
}

/// How the devices connected for one track profile go on for another:
/// see [`match_devices`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Matching {
    /// Devices that stay, each as `(old id, new id)`: the same id and
    /// connection, the same connection under another id (renamed, so it
    /// stays connected), or the same id with another connection (connected
    /// anew).
    pub kept: Vec<(DeviceId, DeviceId)>,
    /// Devices to connect that were not there before.
    pub new: Vec<DeviceId>,
    /// Devices of before that are no longer wanted.
    pub gone: Vec<DeviceId>,
}

/// Matches the devices connected now, `old` with their connections and
/// `old_main` the main one, with the devices `new` of the track profile
/// chosen now, in this order: the same id and connection, then the same
/// connection under another id, then the same id with another connection;
/// last, an old main device left over goes on as the new main device left
/// over (with one device this is what a single connection did: it took
/// the new id and connected anew only if the device differed). The rest
/// of `new` is new, the rest of `old` gone. The links and the device
/// group both follow it, so they rename and drop devices alike.
pub fn match_devices(
    old: &[(DeviceId, Option<Device>)],
    old_main: DeviceId,
    new: &[DeviceProfile],
) -> Matching {
    let new: Vec<(DeviceId, Option<Device>, bool)> = new
        .iter()
        .map(|device| (device.id, connection_of(device), device.main))
        .collect();
    let mut old_of: Vec<Option<usize>> = vec![None; new.len()];
    let mut taken = vec![false; old.len()];
    let rules: [&dyn Fn(usize, usize) -> bool; 4] = [
        &|n, o| new[n].0 == old[o].0 && new[n].1 == old[o].1,
        &|n, o| new[n].1 == old[o].1,
        &|n, o| new[n].0 == old[o].0,
        &|n, o| new[n].2 && old[o].0 == old_main,
    ];
    for rule in rules {
        for (n, matched) in old_of.iter_mut().enumerate() {
            if matched.is_some() {
                continue;
            }
            if let Some(o) = (0..old.len()).find(|&o| !taken[o] && rule(n, o)) {
                taken[o] = true;
                *matched = Some(o);
            }
        }
    }
    let mut matching = Matching::default();
    for ((id, ..), matched) in new.iter().zip(&old_of) {
        match matched {
            Some(o) => matching.kept.push((old[*o].0, *id)),
            None => matching.new.push(*id),
        }
    }
    matching.gone = old
        .iter()
        .zip(&taken)
        .filter(|(_, taken)| !**taken)
        .map(|((id, _), _)| *id)
        .collect();
    matching
}

/// Puts the times of a device's clock on the main device's clock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ClockMap {
    /// The main device's own clock.
    #[default]
    Own,
    /// Another device's, matched to the main device's: its times are put
    /// on the main device's clock through both clocks' samples.
    Synced,
    /// Another device's, not matched (yet): its events count as of when
    /// they arrive, on the main device's clock.
    Arrival,
}

/// `event` with every time in it passed through `map`.
fn map_times(event: TrackEvent, map: impl Fn(Timestamp) -> Timestamp) -> TrackEvent {
    use TrackEvent as E;
    match event {
        E::Pass { lane, at } => E::Pass { lane, at: map(at) },
        E::Leave { lane, at } => E::Leave { lane, at: map(at) },
        E::Sector { lane, sector, at } => E::Sector {
            lane,
            sector,
            at: map(at),
        },
        E::SpeedTrap { lane, entered, at } => E::SpeedTrap {
            lane,
            entered: map(entered),
            at: map(at),
        },
        E::RefuelEnter { lane, at } => E::RefuelEnter { lane, at: map(at) },
        E::RefuelExit { lane, at } => E::RefuelExit { lane, at: map(at) },
        E::Chaos { lanes, at } => E::Chaos { lanes, at: map(at) },
        E::StartLights { red, at } => E::StartLights { red, at: map(at) },
        E::LightsOut { at } => E::LightsOut { at: map(at) },
        E::FalseStart { lane, at } => E::FalseStart { lane, at: map(at) },
        E::ChaosSwitch { lanes, on, at } => E::ChaosSwitch {
            lanes,
            on,
            at: map(at),
        },
        E::StartButton { button, at } => E::StartButton {
            button,
            at: map(at),
        },
        E::Ready { lane, at } => E::Ready { lane, at: map(at) },
        E::Key { key, at } => E::Key { key, at: map(at) },
        E::FuelMode { mode, pit_lane, at } => E::FuelMode {
            mode,
            pit_lane,
            at: map(at),
        },
        E::Fuel { lane, level, at } => E::Fuel {
            lane,
            level,
            at: map(at),
        },
        E::PitLane { lane, in_pit, at } => E::PitLane {
            lane,
            in_pit,
            at: map(at),
        },
    }
}

/// A device of the group: its controller and how its clock maps onto the
/// main device's.
#[derive(Clone)]
pub struct Member {
    pub id: DeviceId,
    pub controller: Arc<dyn Controller>,
    pub clock: ClockMap,
    /// Its clock matched to the host's, from its samples.
    sync: ClockSync,
    /// Host time (ns) of the first poll since it was attached, to tell
    /// when it gives no samples.
    polled_since: Option<u64>,
    /// Whether it gave a sample since it was attached.
    sampled: bool,
    /// How status shows its clock: the state and accuracy in ms.
    shown: (DeviceClock, Option<u32>),
}

impl Member {
    fn new(id: DeviceId, controller: Arc<dyn Controller>, main: bool) -> Self {
        Self {
            id,
            controller,
            clock: if main {
                ClockMap::Own
            } else {
                ClockMap::Arrival
            },
            sync: ClockSync::new(),
            polled_since: None,
            sampled: false,
            shown: (
                if main {
                    DeviceClock::Main
                } else {
                    DeviceClock::Syncing
                },
                None,
            ),
        }
    }

    /// Forgets its clock, as for a new connection, which may bring a new
    /// one.
    fn forget_clock(&mut self) {
        self.sync.reset();
        self.polled_since = None;
        self.sampled = false;
    }

    /// Takes its newest clock sample, if any.
    fn poll(&mut self, now: u64) {
        self.polled_since.get_or_insert(now);
        let Some(sample) = self.controller.clock_sample() else {
            return;
        };
        let (Some(sent), Some(received)) = (host_ns(sample.sent), host_ns(sample.received)) else {
            return;
        };
        match self.sync.add(sent, sample.device, received) {
            Added::Rejected => {}
            Added::Kept => self.sampled = true,
            Added::Reset => {
                self.sampled = true;
                tracing::info!(
                    "the clock of device \"{}\" went back; matching it anew",
                    self.id
                );
            }
        }
    }

    /// Whether it gives clock samples, as far as known at host time
    /// `now` (ns).
    fn gives_samples(&self, now: u64) -> bool {
        self.sampled
            || self
                .polled_since
                .is_none_or(|since| now.saturating_sub(since) < NO_SAMPLES_AFTER.as_nanos() as u64)
    }
}

/// The devices of the track. Cloned, it shares their controllers.
#[derive(Clone)]
pub struct DeviceGroup {
    /// Every device connected, the main one among them.
    members: Vec<Member>,
    main: DeviceId,
    /// The devices of the track profile chosen, with their connections,
    /// to match them with the next one's.
    devices: Vec<(DeviceId, Option<Device>)>,
    /// The relay of each lane of the track profile chosen.
    relays: Vec<Option<OutputPin>>,
}

/// An event of the track and the device that reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceEvent<'a> {
    pub device: &'a DeviceId,
    pub event: TrackEvent,
}

impl DeviceGroup {
    /// A group of one device, `id`, the main device, connected as the
    /// simulator (which stands in until a track profile's devices are).
    pub fn single(id: DeviceId, controller: Arc<dyn Controller>) -> Self {
        // Fixed before the first clock sample is taken.
        origin();
        Self {
            members: vec![Member::new(id, controller, true)],
            main: id,
            devices: vec![(id, None)],
            relays: Vec::new(),
        }
    }

    /// The main device's controller, whose clock the race runs on.
    pub fn main(&self) -> &Arc<dyn Controller> {
        &self
            .member(&self.main)
            .expect("the main device is a member")
            .controller
    }

    /// The current time on the main device's clock.
    pub fn now(&self) -> Timestamp {
        self.main().now()
    }

    /// What the devices can do: switching lane power, start light lamps,
    /// halting cars, chaos inputs and timing inputs if any device can;
    /// start lights of their own only as the main device can, which starts
    /// the race.
    pub fn features(&self) -> Features {
        let main = self.main().info().features;
        self.members
            .iter()
            .filter(|member| member.id != self.main)
            .map(|member| member.controller.info().features)
            .fold(main, |all, other| Features {
                lane_power: all.lane_power || other.lane_power,
                halts: all.halts || other.halts,
                start_lights: all.start_lights || other.start_lights,
                chaos: all.chaos || other.chaos,
                sectors: all.sectors || other.sectors,
                speed_trap: all.speed_trap || other.speed_trap,
                refuel_points: all.refuel_points || other.refuel_points,
                ..all
            })
    }

    /// The controller of device `id`, if it is connected.
    pub fn controller(&self, id: &DeviceId) -> Option<&Arc<dyn Controller>> {
        self.member(id).map(|member| &member.controller)
    }

    /// Switches the track power on every device: `power` says which lanes
    /// should have it, and a relay several lanes share is on while any of
    /// them should ([`relay_power`]), so every connector is told the same
    /// for each lane of a relay.
    pub fn set_power(&self, power: &[bool]) {
        let power = relay_power(&self.relays, power);
        for member in &self.members {
            member.controller.set_power(&power);
        }
    }

    /// Tells every device what the cars should do.
    pub fn set_drive(&self, drive: Drive) {
        for member in &self.members {
            member.controller.set_drive(drive);
        }
    }

    /// Shows the start lights on every device.
    pub fn set_lights(&self, lights: Lights) {
        for member in &self.members {
            member.controller.set_lights(lights);
        }
    }

    /// The devices of `track` from now on, e.g. after another track
    /// profile was chosen, matched with those of before as
    /// [`match_devices`] does: a device that stays keeps its controller
    /// (under its new id) until it is attached again, the others leave.
    /// Until its device is attached the main device goes on with the
    /// controller of the main device before, as the race needs a clock.
    /// Returns the devices that stay: their ids so far and from now on.
    pub fn set_track(&mut self, track: &TrackProfile) -> Vec<(DeviceId, DeviceId)> {
        let matching = match_devices(&self.devices, self.main, &track.devices);
        let old_main = self.member(&self.main).cloned();
        let mut members = Vec::with_capacity(self.members.len());
        for &(from, to) in &matching.kept {
            if let Some(at) = self.members.iter().position(|member| member.id == from) {
                let mut member = self.members.swap_remove(at);
                member.id = to;
                members.push(member);
            }
        }
        self.main = track.main_device().id;
        if !members.iter().any(|member| member.id == self.main)
            && let Some(old_main) = old_main
        {
            members.push(Member {
                id: self.main,
                ..old_main
            });
        }
        self.members = members;
        self.match_clocks(host_ns(Instant::now()).unwrap_or_default());
        self.devices = track
            .devices
            .iter()
            .map(|device| (device.id, connection_of(device)))
            .collect();
        self.relays = track.relays();
        matching.kept
    }

    /// Device `id` is no longer connected, e.g. while a connector test has
    /// it: nothing is switched on it until it is attached again. The main
    /// device stays, as the race needs a clock.
    pub fn detach(&mut self, id: &DeviceId) {
        if *id != self.main {
            self.members.retain(|member| member.id != *id);
        }
    }

    /// Takes `controller` as device `id` from now on, e.g. after
    /// reconnecting; a device not in the group yet joins it. Its clock is
    /// matched anew, as a new connection may bring a new clock. Whether it
    /// is the main device, whose clock the race runs on.
    pub fn attach(&mut self, id: DeviceId, controller: Arc<dyn Controller>) -> bool {
        let main = id == self.main;
        match self.members.iter_mut().find(|member| member.id == id) {
            Some(member) => {
                member.controller = controller;
                member.forget_clock();
            }
            None => self.members.push(Member::new(id, controller, main)),
        }
        self.match_clocks(host_ns(Instant::now()).unwrap_or_default());
        main
    }

    /// Takes a clock sample from every device, if it has one, to match
    /// its clock; `host_now` is the host time now. Whether what status
    /// shows of the clocks changed.
    pub fn sync(&mut self, host_now: Instant) -> bool {
        let Some(now) = host_ns(host_now) else {
            return false;
        };
        for member in &mut self.members {
            member.poll(now);
        }
        self.match_clocks(now)
    }

    /// How each device's clock maps onto the main device's, and how status
    /// shows it, at host time `now` (ns). Whether what status shows
    /// changed.
    fn match_clocks(&mut self, now: u64) -> bool {
        let Some(main) = self.member(&self.main).cloned() else {
            return false;
        };
        let main_synced = main.sync.state() == SyncState::Synced;
        let mut changed = false;
        for member in &mut self.members {
            let (clock, shown) = if member.id == self.main {
                (ClockMap::Own, (DeviceClock::Main, None))
            } else if !member.gives_samples(now) || !main.gives_samples(now) {
                (ClockMap::Arrival, (DeviceClock::Unsynced, None))
            } else if main_synced && member.sync.state() == SyncState::Synced {
                let accuracy = member
                    .sync
                    .accuracy_on_main_ms(&main.sync, now)
                    .map(|ms| u32::try_from(ms).unwrap_or(u32::MAX));
                (ClockMap::Synced, (DeviceClock::Synced, accuracy))
            } else {
                (ClockMap::Arrival, (DeviceClock::Syncing, None))
            };
            member.clock = clock;
            changed |= member.shown != shown;
            member.shown = shown;
        }
        changed
    }

    /// How status shows the clock of device `id`: how it is matched and
    /// how closely (ms); a device not connected is still being matched.
    pub fn clock(&self, id: &DeviceId) -> (DeviceClock, Option<u32>) {
        match self.member(id) {
            Some(member) => member.shown,
            None if *id == self.main => (DeviceClock::Main, None),
            None => (DeviceClock::Syncing, None),
        }
    }

    /// `event` of device `device` with its times on the main device's
    /// clock: as they are for the main device, matched for a device whose
    /// clock is, otherwise as of now, when it arrives.
    pub fn race_event(&self, device: &DeviceId, event: TrackEvent) -> TrackEvent {
        let now = self.now();
        let Some(member) = self.member(device) else {
            return event;
        };
        match member.clock {
            ClockMap::Own => event,
            ClockMap::Arrival => map_times(event, |_| now),
            ClockMap::Synced => {
                let main = &self
                    .member(&self.main)
                    .expect("the main device is a member")
                    .sync;
                map_times(event, |at| member.sync.to_main(main, at).unwrap_or(now))
            }
        }
    }

    fn member(&self, id: &DeviceId) -> Option<&Member> {
        self.members.iter().find(|member| &member.id == id)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use slotpilot_cc::{ClockSample, ControllerInfo, Lanes};
    use slotpilot_core::LightType;

    use super::*;
    use crate::protocol::LightTypeDto;

    /// A controller at a fixed time that keeps what it was told, and
    /// hands out the clock sample it was given last.
    #[derive(Default)]
    struct Fake {
        at: u64,
        own_start_lights: bool,
        told: Mutex<Vec<String>>,
        sample: Mutex<Option<ClockSample>>,
    }

    impl Fake {
        fn at(at: u64) -> Arc<Self> {
            Arc::new(Self {
                at,
                ..Default::default()
            })
        }

        fn told(&self) -> Vec<String> {
            self.told.lock().unwrap().clone()
        }

        /// Asked for its time at host time `sent`, it answers within
        /// `width` with its clock `ahead` of the host's (since `base`).
        fn answer(&self, base: Instant, sent: Duration, width: Duration, ahead: Duration) {
            *self.sample.lock().unwrap() = Some(ClockSample {
                sent: base + sent,
                device: Timestamp::from_duration(sent + width / 2 + ahead),
                received: base + sent + width,
            });
        }
    }

    impl Controller for Fake {
        fn now(&self) -> Timestamp {
            Timestamp::from_millis(self.at)
        }
        fn set_power(&self, power: &[bool]) {
            self.told.lock().unwrap().push(format!("power {power:?}"));
        }
        fn set_drive(&self, drive: Drive) {
            self.told.lock().unwrap().push(format!("drive {drive:?}"));
        }
        fn set_lights(&self, lights: Lights) {
            self.told
                .lock()
                .unwrap()
                .push(format!("red {:#b}", lights.f1.red));
        }
        fn info(&self) -> ControllerInfo {
            ControllerInfo {
                features: Features {
                    own_start_lights: self.own_start_lights,
                    ..Default::default()
                },
                ..Default::default()
            }
        }
        fn clock_sample(&self) -> Option<ClockSample> {
            self.sample.lock().unwrap().take()
        }
    }

    fn main_id() -> DeviceId {
        DeviceId::new("due").unwrap()
    }

    fn other() -> DeviceId {
        DeviceId::new("lights").unwrap()
    }

    #[test]
    fn the_group_runs_on_the_main_device_clock() {
        let mut group = DeviceGroup::single(main_id(), Fake::at(1_000));
        group.attach(other(), Fake::at(5_000));
        assert_eq!(group.now(), Timestamp::from_millis(1_000));
        assert_eq!(group.main().now(), Timestamp::from_millis(1_000));
    }

    #[test]
    fn the_group_has_the_main_device_features() {
        let main = Arc::new(Fake {
            own_start_lights: true,
            ..Default::default()
        });
        let group = DeviceGroup::single(main_id(), main);
        assert!(group.features().own_start_lights);
    }

    #[test]
    fn switches_go_to_every_device() {
        let (main, lights) = (Fake::at(0), Fake::at(0));
        let mut group = DeviceGroup::single(main_id(), main.clone());
        group.attach(other(), lights.clone());
        group.set_power(&[true, false]);
        group.set_drive(Drive::Halted);
        group.set_lights(Lights::f1(3, false, false));
        let told = ["power [true, false]", "drive Halted", "red 0b111"];
        assert_eq!(main.told(), told);
        assert_eq!(lights.told(), told);
    }

    #[test]
    fn a_relay_lanes_share_is_on_while_any_of_them_should_have_power() {
        let (main, relays) = (Fake::at(0), Fake::at(0));
        let mut group = DeviceGroup::single(stand_in(), main.clone());
        let mut track = track_with(vec![usb_box("relays", 2)]);
        let lane = track.lanes[0].clone();
        track.lanes = vec![lane; 3];
        let relay = |output| {
            Some(OutputPin {
                device: id("relays"),
                output,
                on: slotpilot_store::Level::High,
            })
        };
        // Lanes 0 and 1 share relay 1, lane 2 has relay 2.
        (track.lanes[0].power, track.lanes[1].power) = (relay(1), relay(1));
        track.lanes[2].power = relay(2);
        group.set_track(&track);
        group.attach(id("relays"), relays.clone());
        group.set_power(&[false, true, false]);
        group.set_power(&[false, false, true]);
        let told = ["power [true, true, false]", "power [false, false, true]"];
        assert_eq!(main.told(), told);
        assert_eq!(relays.told(), told);
    }

    #[test]
    fn attaching_says_whether_it_is_the_main_device() {
        let mut group = DeviceGroup::single(main_id(), Fake::at(1_000));
        assert!(!group.attach(other(), Fake::at(5_000)));
        assert_eq!(group.now(), Timestamp::from_millis(1_000));
        assert!(group.attach(main_id(), Fake::at(200)));
        assert_eq!(group.now(), Timestamp::from_millis(200));
        // Attached again, a device replaces its controller.
        let lights = Fake::at(0);
        assert!(!group.attach(other(), lights.clone()));
        group.set_drive(Drive::Free);
        assert_eq!(lights.told(), ["drive Free"]);
    }

    /// A USB box with box number `number`, pausing the race when it
    /// fails.
    fn usb_box(id: &str, number: u8) -> DeviceProfile {
        DeviceProfile::new(
            DeviceId::new(id).unwrap(),
            id,
            slotpilot_store::ControllerChoice::CockpitXpUsbBox {
                box_number: Some(number),
            },
        )
    }

    fn id(id: &str) -> DeviceId {
        DeviceId::new(id).unwrap()
    }

    /// The devices of `track` with their connections, as connected for it.
    fn connected(track: &TrackProfile) -> Vec<(DeviceId, Option<Device>)> {
        track
            .devices
            .iter()
            .map(|device| (device.id, connection_of(device)))
            .collect()
    }

    #[test]
    fn devices_stay_by_id_and_connection_then_by_connection_then_by_id() {
        let before = track_with(vec![usb_box("relays", 2), usb_box("lights", 3)]);
        let old = connected(&before);
        // The same devices stay.
        assert_eq!(
            match_devices(&old, main_id(), &before.devices),
            Matching {
                kept: vec![
                    (main_id(), main_id()),
                    (id("relays"), id("relays")),
                    (id("lights"), id("lights"))
                ],
                ..Matching::default()
            }
        );
        // Box 3 is called "chaos" now, "relays" is box 4 and box 5 is new;
        // "lights" is gone as a name, box 2 as a connection.
        let after = track_with(vec![
            usb_box("chaos", 3),
            usb_box("relays", 4),
            usb_box("extra", 5),
        ]);
        assert_eq!(
            match_devices(&old, main_id(), &after.devices),
            Matching {
                kept: vec![
                    (main_id(), main_id()),
                    (id("lights"), id("chaos")),
                    (id("relays"), id("relays"))
                ],
                new: vec![id("extra")],
                gone: Vec::new(),
            }
        );
        let fewer = track_with(Vec::new());
        assert_eq!(
            match_devices(&old, main_id(), &fewer.devices).gone,
            [id("relays"), id("lights")]
        );
    }

    #[test]
    fn a_main_device_left_over_goes_on_as_the_new_main_device() {
        // The simulator standing in becomes the track's Cockpit-XP Due.
        let track = track_with(vec![usb_box("relays", 2)]);
        assert_eq!(
            match_devices(&[(stand_in(), None)], stand_in(), &track.devices),
            Matching {
                kept: vec![(stand_in(), main_id())],
                new: vec![id("relays")],
                gone: Vec::new(),
            }
        );
        // A main device on another port under another id, too.
        let mut other = track_with(Vec::new());
        other.devices[0].id = id("other");
        other.devices[0].connection = slotpilot_store::ControllerChoice::CockpitXpDue {
            port: "/dev/ttyACM1".into(),
        };
        let old = connected(&track);
        assert_eq!(
            match_devices(&old, main_id(), &other.devices),
            Matching {
                kept: vec![(main_id(), id("other"))],
                new: Vec::new(),
                gone: vec![id("relays")],
            }
        );
    }

    #[test]
    fn a_new_track_keeps_the_controllers_of_the_devices_that_stay() {
        let (main, relays) = (Fake::at(1_000), Fake::at(0));
        let mut group = DeviceGroup::single(stand_in(), main.clone());
        let track = track_with(vec![usb_box("relays", 2)]);
        group.set_track(&track);
        // The simulator stands in for the main device until it attaches.
        assert_eq!(group.now(), Timestamp::from_millis(1_000));
        assert!(!group.attach(id("relays"), relays.clone()));
        // The Due is "main" now and the relays are gone.
        let mut renamed = track_with(Vec::new());
        renamed.devices[0].id = id("main");
        group.set_track(&renamed);
        assert_eq!(group.now(), Timestamp::from_millis(1_000));
        group.set_drive(Drive::Free);
        assert_eq!(main.told(), ["drive Free"]);
        assert!(relays.told().is_empty());
        // Attached under its new id, the main device is replaced.
        assert!(group.attach(id("main"), Fake::at(200)));
        assert_eq!(group.now(), Timestamp::from_millis(200));
    }

    #[test]
    fn a_detached_device_is_told_nothing_more() {
        let (main, relays) = (Fake::at(0), Fake::at(0));
        let mut group = DeviceGroup::single(main_id(), main.clone());
        group.attach(id("relays"), relays.clone());
        group.detach(&id("relays"));
        // The main device stays: the race needs its clock.
        group.detach(&main_id());
        group.set_drive(Drive::Free);
        assert_eq!(main.told(), ["drive Free"]);
        assert!(relays.told().is_empty());
    }

    /// A track whose main device is a Cockpit-XP Due on `/dev/ttyACM0`, with
    /// `others` besides.
    fn track_with(others: Vec<DeviceProfile>) -> TrackProfile {
        let mut track = TrackProfile::from_json(
            "club",
            r##"{"format": "slotpilot.track", "version": 2, "name": "Club",
                "grid": "past_line",
                "devices": [{"id": "due", "name": "Due", "main": true,
                             "connection": {"kind": "cockpitxp_arduino_due",
                                            "port": "/dev/ttyACM0"}}],
                "lanes": [{"color": "#3b82f6", "min_lap_s": 1.5,
                           "sensor": {"device": "due", "input": 1, "active": "low"}}]}"##,
        )
        .unwrap();
        track.devices.extend(others);
        track
    }

    fn failed_due() -> LinkStatus {
        LinkStatus {
            kind: slotpilot_store::ControllerKind::CockpitXpDue,
            port: Some("/dev/ttyACM0".into()),
            box_number: None,
            address: None,
            uid: None,
            state: DeviceState::Failed,
            error: Some(crate::protocol::ControllerError::Port),
            detail: Some("no such file".into()),
            interruption: None,
            found_config: None,
            control_unit: None,
            power_bypassed: false,
        }
    }

    #[test]
    fn the_main_device_shows_how_its_connection_stands() {
        let track = track_with(Vec::new());
        let group = DeviceGroup::single(main_id(), Fake::at(0));
        let devices = device_list(&track, &[(main_id(), failed_due())], &group);
        assert_eq!(
            serde_json::to_value(&devices).unwrap(),
            serde_json::json!([{
                "id": "due", "name": "Due", "kind": "cockpitxp_arduino_due", "main": true,
                "on_failure": "pause", "state": "failed", "error": "port",
                "detail": "no such file", "port": "/dev/ttyACM0", "box_number": null,
                "address": null, "uid": null, "clock": "main", "timing_inputs": true,
                "accuracy_ms": null, "interruption": null, "found_config": null, "start_lights": [],
                "control_unit": null,
            }])
        );
    }

    #[test]
    fn every_device_shows_how_its_own_connection_stands() {
        use slotpilot_store::{ControllerChoice, OnFailure};
        let relays = DeviceProfile {
            on_failure: OnFailure::Warn,
            ..usb_box("relays", 2)
        };
        let lights = DeviceProfile::new(
            id("lights"),
            "Lights",
            ControllerChoice::CockpitXpUsbBox {
                box_number: Some(3),
            },
        );
        let track = track_with(vec![relays, lights]);
        let connected = LinkStatus {
            kind: slotpilot_store::ControllerKind::CockpitXpUsbBox,
            port: None,
            box_number: Some(2),
            address: None,
            uid: None,
            state: DeviceState::Connected,
            error: None,
            detail: None,
            interruption: None,
            found_config: None,
            control_unit: None,
            power_bypassed: false,
        };
        let mut group = DeviceGroup::single(main_id(), Fake::at(0));
        group.set_track(&track);
        group.attach(id("relays"), Fake::at(0));
        let devices = device_list(
            &track,
            &[(main_id(), failed_due()), (id("relays"), connected)],
            &group,
        );
        assert_eq!(devices.len(), 3);
        assert_eq!(devices[0].state, DeviceState::Failed);
        let relays = &devices[1];
        assert_eq!(relays.id, id("relays"));
        assert_eq!(relays.name, "relays");
        assert_eq!(
            relays.kind,
            slotpilot_store::ControllerKind::CockpitXpUsbBox
        );
        assert!(!relays.main);
        assert_eq!(relays.on_failure, OnFailure::Warn);
        assert_eq!(relays.state, DeviceState::Connected);
        assert_eq!((relays.error, relays.detail.as_deref()), (None, None));
        assert_eq!(relays.box_number, Some(2));
        assert_eq!(relays.clock, DeviceClock::Syncing);
        assert!(!relays.timing_inputs);
        assert_eq!(relays.accuracy_ms, None);
        // Without a link yet, a device is connecting where its profile
        // puts it.
        assert_eq!(devices[2].state, DeviceState::Connecting);
        assert_eq!(devices[2].box_number, Some(3));
    }

    #[test]
    fn an_interrupted_device_promises_passes_only_if_they_come_with_their_times() {
        let mut track = track_with(vec![usb_box("relays", 2), usb_box("sectors", 3)]);
        // "sectors" times laps too, but its clock is not matched yet.
        track.lanes.push(track.lanes[0].clone());
        track.lanes[1].sensor.as_mut().unwrap().device = id("sectors");
        let mut group = DeviceGroup::single(main_id(), Fake::at(0));
        group.set_track(&track);
        let link = |events_kept| LinkStatus {
            state: DeviceState::Connected,
            error: None,
            detail: None,
            interruption: Some(slotpilot_cc::Interruption {
                since: Instant::now(),
                events_kept,
            }),
            ..failed_due()
        };
        let follow = |kept| {
            let links = [main_id(), id("relays"), id("sectors")].map(|id| (id, link(kept)));
            device_list(&track, &links, &group)
                .into_iter()
                .map(|device| device.interruption.unwrap().passes_follow)
                .collect::<Vec<_>>()
        };
        assert_eq!(follow(true), [true, false, false]);
        assert_eq!(follow(false), [false; 3]);
    }

    #[test]
    fn events_of_other_devices_count_as_of_their_arrival() {
        let mut group = DeviceGroup::single(main_id(), Fake::at(2_000));
        group.attach(other(), Fake::at(5_000));
        let at = Timestamp::from_millis(1_234);
        let pass = TrackEvent::Pass { lane: 0, at };
        assert_eq!(group.race_event(&main_id(), pass), pass);
        assert_eq!(
            group.race_event(
                &other(),
                TrackEvent::Chaos {
                    lanes: Lanes::NONE,
                    at
                }
            ),
            TrackEvent::Chaos {
                lanes: Lanes::NONE,
                at: Timestamp::from_millis(2_000)
            }
        );
    }

    #[test]
    fn the_group_can_do_what_any_device_can_but_start_lights_of_its_own() {
        struct Can(Features);
        impl Controller for Can {
            fn now(&self) -> Timestamp {
                Timestamp::from_millis(0)
            }
            fn set_power(&self, _: &[bool]) {}
            fn set_drive(&self, _: Drive) {}
            fn set_lights(&self, _: Lights) {}
            fn info(&self) -> ControllerInfo {
                ControllerInfo {
                    features: self.0,
                    ..Default::default()
                }
            }
        }
        let mut group = DeviceGroup::single(
            main_id(),
            Arc::new(Can(Features {
                own_start_lights: true,
                sectors: true,
                ..Default::default()
            })),
        );
        group.attach(
            other(),
            Arc::new(Can(Features {
                lane_power: true,
                start_lights: true,
                chaos: true,
                speed_trap: true,
                ..Default::default()
            })),
        );
        assert_eq!(
            group.features(),
            Features {
                lane_power: true,
                start_lights: true,
                chaos: true,
                own_start_lights: true,
                sectors: true,
                speed_trap: true,
                ..Default::default()
            }
        );
    }

    const MS: Duration = Duration::from_millis(1);

    /// Lets `seconds` of host time pass from `base`, every 250 ms each
    /// device in `clocks` answering within `width` with its clock ahead of
    /// the host's by its offset, and the group taking the samples.
    fn run_clocks(
        group: &mut DeviceGroup,
        base: Instant,
        from: Duration,
        seconds: u64,
        width: Duration,
        clocks: &[(&Fake, Duration)],
    ) -> bool {
        let mut changed = false;
        let mut at = from;
        while at < from + Duration::from_secs(seconds) {
            for (fake, ahead) in clocks {
                fake.answer(base, at, width, *ahead);
            }
            changed |= group.sync(base + at + width);
            at += 250 * MS;
        }
        changed
    }

    #[test]
    fn a_pass_on_another_device_is_put_on_the_main_device_clock_once_both_are_matched() {
        let (main, lights) = (Fake::at(2_000), Fake::at(0));
        let mut group = DeviceGroup::single(main_id(), main.clone());
        group.attach(other(), lights.clone());
        let base = Instant::now();
        // The main device's clock is 10 s ahead of the host's, the other
        // one's 50 s: 40 s ahead of the main device's.
        let clocks = [
            (&*main, Duration::from_secs(10)),
            (&*lights, Duration::from_secs(50)),
        ];
        let pass = |at| TrackEvent::Pass { lane: 1, at };
        let on_other = Timestamp::from_millis(51_000);
        // Until matched, as of its arrival.
        run_clocks(&mut group, base, Duration::ZERO, 1, 2 * MS, &clocks);
        assert_eq!(group.clock(&other()), (DeviceClock::Syncing, None));
        assert_eq!(
            group.race_event(&other(), pass(on_other)),
            pass(Timestamp::from_millis(2_000))
        );
        assert!(run_clocks(
            &mut group,
            base,
            Duration::from_secs(1),
            3,
            2 * MS,
            &clocks
        ));
        let TrackEvent::Pass { at, .. } = group.race_event(&other(), pass(on_other)) else {
            panic!("a pass expected");
        };
        let expected = Timestamp::from_millis(11_000);
        let off = at.since(expected).or(expected.since(at)).unwrap();
        assert!(off <= MS, "{at:?} is {off:?} off");
        // Each clock to within half its round trip: 1 ms each.
        assert_eq!(group.clock(&other()), (DeviceClock::Synced, Some(2)));
        assert_eq!(group.clock(&main_id()), (DeviceClock::Main, None));
        // The main device's own times stay as they are.
        assert_eq!(group.race_event(&main_id(), pass(on_other)), pass(on_other));
        // Nothing to show changes while the samples stay alike.
        assert!(!run_clocks(
            &mut group,
            base,
            Duration::from_secs(4),
            2,
            2 * MS,
            &clocks
        ));
    }

    #[test]
    fn a_device_attached_again_is_matched_anew() {
        let (main, lights) = (Fake::at(2_000), Fake::at(0));
        let mut group = DeviceGroup::single(main_id(), main.clone());
        group.attach(other(), lights.clone());
        let base = Instant::now();
        let clocks = [(&*main, Duration::ZERO), (&*lights, Duration::from_secs(5))];
        run_clocks(&mut group, base, Duration::ZERO, 4, 2 * MS, &clocks);
        assert_eq!(group.clock(&other()).0, DeviceClock::Synced);
        // It may come back with another clock.
        group.attach(other(), lights.clone());
        assert_eq!(group.clock(&other()), (DeviceClock::Syncing, None));
        let chaos = TrackEvent::Chaos {
            lanes: Lanes::NONE,
            at: Timestamp::from_millis(9_000),
        };
        assert_eq!(
            group.race_event(&other(), chaos),
            TrackEvent::Chaos {
                lanes: Lanes::NONE,
                at: Timestamp::from_millis(2_000)
            }
        );
        // So does the main device, and the others' times wait for it.
        run_clocks(&mut group, base, Duration::from_secs(4), 4, 2 * MS, &clocks);
        assert_eq!(group.clock(&other()).0, DeviceClock::Synced);
        group.attach(main_id(), main.clone());
        assert_eq!(group.clock(&other()), (DeviceClock::Syncing, None));
    }

    #[test]
    fn a_device_without_clock_samples_counts_as_of_arrival() {
        let (main, lights) = (Fake::at(2_000), Fake::at(0));
        let mut group = DeviceGroup::single(main_id(), main.clone());
        group.attach(other(), lights.clone());
        let base = Instant::now();
        // Only the main device answers.
        let clocks = [(&*main, Duration::ZERO)];
        run_clocks(&mut group, base, Duration::ZERO, 4, 2 * MS, &clocks);
        assert_eq!(group.clock(&other()).0, DeviceClock::Syncing);
        assert!(run_clocks(
            &mut group,
            base,
            Duration::from_secs(4),
            2,
            2 * MS,
            &clocks
        ));
        assert_eq!(group.clock(&other()), (DeviceClock::Unsynced, None));
        // One that starts to answer is matched after all.
        let clocks = [(&*main, Duration::ZERO), (&*lights, Duration::ZERO)];
        run_clocks(&mut group, base, Duration::from_secs(6), 4, 2 * MS, &clocks);
        assert_eq!(group.clock(&other()).0, DeviceClock::Synced);
    }

    /// A lamp on output `output`.
    fn lamp(output: u8) -> slotpilot_store::LampOutput {
        slotpilot_store::LampOutput {
            output,
            on: slotpilot_store::Level::High,
        }
    }

    #[test]
    fn devices_list_their_start_lights_with_the_lamps_wired_in_order() {
        let outputs = |light_type, red: Vec<_>, green, yellow, ambers: Vec<_>| {
            slotpilot_store::StartLight::Outputs {
                light_type,
                red,
                green,
                yellow,
                ambers,
                yellow_blinks: false,
            }
        };
        let mut track = track_with(vec![usb_box("lights", 2)]);
        track.devices[1].start_lights = vec![
            outputs(
                LightType::DragTree,
                vec![lamp(1)],
                Some(lamp(2)),
                None,
                vec![lamp(3), lamp(4)],
            ),
            outputs(
                LightType::F1,
                vec![lamp(5), lamp(6), lamp(7)],
                None,
                Some(lamp(8)),
                vec![],
            ),
            outputs(LightType::TrafficLight, vec![], Some(lamp(9)), None, vec![]),
        ];
        let group = DeviceGroup::single(main_id(), Fake::at(0));
        let listed = device_list(&track, &[], &group);
        assert_eq!(listed[0].start_lights, []);
        let light = |light_type, lamps: &[LampDto]| DeviceStartLightDto {
            light_type,
            lamps: lamps.to_vec(),
        };
        assert_eq!(
            listed[1].start_lights,
            [
                light(
                    LightTypeDto::DragTree,
                    &[
                        LampDto::Red1,
                        LampDto::Green,
                        LampDto::Amber1,
                        LampDto::Amber2
                    ]
                ),
                light(
                    LightTypeDto::F1,
                    &[LampDto::Red1, LampDto::Red2, LampDto::Red3, LampDto::Yellow]
                ),
                light(LightTypeDto::TrafficLight, &[LampDto::Green]),
            ]
        );
        let json = serde_json::to_value(&listed[1]).unwrap();
        assert_eq!(
            json["start_lights"],
            serde_json::json!([
                {"type": "drag_tree", "lamps": ["red_1", "green", "amber_1", "amber_2"]},
                {"type": "f1", "lamps": ["red_1", "red_2", "red_3", "yellow"]},
                {"type": "traffic_light", "lamps": ["green"]},
            ])
        );
    }

    #[test]
    fn an_led_light_lists_the_lamps_that_have_cells() {
        let mut track = track_with(vec![]);
        track.devices[0].start_lights = vec![slotpilot_store::StartLight::Leds(
            slotpilot_store::LedLight {
                light_type: LightType::F1,
                shape: slotpilot_store::LedShape::Strip { leds: 4 },
                red: vec![vec![1], vec![], vec![2, 3]],
                green: Vec::new(),
                yellow: vec![4],
                ambers: Vec::new(),
                yellow_blinks: true,
                brightness: 50,
            },
        )];
        let group = DeviceGroup::single(main_id(), Fake::at(0));
        let listed = device_list(&track, &[], &group);
        assert_eq!(
            listed[0].start_lights[0].lamps,
            [LampDto::Red1, LampDto::Red3, LampDto::Yellow]
        );
    }

    #[test]
    fn the_start_light_of_a_bepfe_box_is_listed_with_its_lamps() {
        for (light, listed) in [
            (None, serde_json::json!([])),
            (
                Some(BepfeLight::FiveReds),
                serde_json::json!([{"type": "f1", "lamps": ["red_1", "red_2", "red_3", "red_4", "red_5"]}]),
            ),
            (
                Some(BepfeLight::FourRedsGreen),
                serde_json::json!([{"type": "f1", "lamps": ["red_1", "red_2", "red_3", "red_4", "green"]}]),
            ),
            (
                Some(BepfeLight::RedGreen),
                serde_json::json!([{"type": "traffic_light", "lamps": ["red_1", "green"]}]),
            ),
        ] {
            let mut track = crate::connector::tests::bepfe_track();
            track.devices[0].connection = slotpilot_store::ControllerChoice::Bepfe {
                port: "COM9".into(),
                relays: slotpilot_store::BepfeRelays::Standard,
                start_light: light,
            };
            let group = DeviceGroup::single(main_id(), Fake::at(0));
            let device = &device_list(&track, &[], &group)[0];
            assert_eq!(serde_json::to_value(&device.start_lights).unwrap(), listed);
        }
    }

    #[test]
    fn start_lights_of_a_profile_from_before_the_types_list_their_lamps() {
        // The track profile as the version before start modes wrote it:
        // Five-light start lights on the Due's outputs and an LED board,
        // neither with a type.
        let track = TrackProfile::from_json(
            "club",
            include_str!("../../slotpilot-store/tests/data/v0.1.0/tracks/club.json"),
        )
        .unwrap();
        let group = DeviceGroup::single(main_id(), Fake::at(0));
        let listed = device_list(&track, &[], &group);
        let all_f1 = vec![
            LampDto::Red1,
            LampDto::Red2,
            LampDto::Red3,
            LampDto::Red4,
            LampDto::Red5,
            LampDto::Green,
            LampDto::Yellow,
        ];
        let lights: Vec<_> = listed
            .iter()
            .map(|device| (device.id.to_string(), device.start_lights.clone()))
            .collect();
        let f1 = DeviceStartLightDto {
            light_type: LightTypeDto::F1,
            lamps: all_f1,
        };
        assert_eq!(
            lights,
            [
                ("due".to_owned(), vec![f1.clone()]),
                ("relays".to_owned(), vec![]),
                ("led-bar".to_owned(), vec![f1]),
            ]
        );
    }

    #[test]
    fn devices_say_whether_they_have_timing_inputs() {
        let track = track_with(vec![usb_box("relays", 2), usb_box("gate", 3)]);
        let mut timed = track.clone();
        timed.lanes[0].timing_points = vec![slotpilot_store::TimingPoint {
            sensor: Some(slotpilot_store::InputPin {
                device: id("gate"),
                ..track.lanes[0].sensor.unwrap()
            }),
        }];
        assert!(has_timing_inputs(&timed, main_id()));
        assert!(!has_timing_inputs(&timed, id("relays")));
        assert!(has_timing_inputs(&timed, id("gate")));
        assert!(!has_timing_inputs(&track, id("gate")));
        let mut group = DeviceGroup::single(main_id(), Fake::at(0));
        group.set_track(&timed);
        let listed = device_list(&timed, &[], &group);
        let shown: Vec<_> = listed
            .iter()
            .map(|device| (device.clock, device.timing_inputs))
            .collect();
        assert_eq!(
            shown,
            [
                (DeviceClock::Main, true),
                (DeviceClock::Syncing, false),
                (DeviceClock::Syncing, true)
            ]
        );
    }
}
