//! The devices of the track: the controllers the chosen track profile
//! connects, one of them the main device. The main device's clock is the
//! clock of the race; events of the others are put on it. Each device is
//! a [`Controller`] of its own; the group is not one, it hands every
//! switch to all of them.
//!
//! Devices go by the ids the track profile gives them; a group holds the
//! devices connected, the main one always (until its device connects,
//! the controller that stood in for it).

use std::sync::Arc;

use slotpilot_cc::{Controller, Drive, Features, Lights, TrackEvent};
use slotpilot_core::Timestamp;
pub use slotpilot_store::DeviceId;
use slotpilot_store::{DeviceProfile, TrackProfile};

use crate::connector::{Attach, Device, LinkStatus};
use crate::protocol::{DeviceDto, DeviceState};

/// The id the simulator has while it stands in before the chosen track
/// profile is wanted, e.g. on starting: the id the default track profile
/// gives its simulator. Once a track is chosen, its main device's id is
/// used, also for the simulator standing in during a connector test.
pub fn stand_in() -> DeviceId {
    DeviceId::new("simulator").expect("a device id")
}

/// The devices of `track` as status and diagnostics show them, in the
/// profile's order, each with its connection as its link in `links`
/// says it stands (a device without a link yet is connecting).
pub fn device_list(track: &TrackProfile, links: &[(DeviceId, LinkStatus)]) -> Vec<DeviceDto> {
    track
        .devices
        .iter()
        .map(
            |device| match links.iter().find(|(id, _)| *id == device.id) {
                Some((_, link)) => DeviceDto {
                    kind: link.kind,
                    port: link.port.clone(),
                    box_number: link.box_number,
                    address: link.address.clone(),
                    uid: link.uid.clone(),
                    state: link.state,
                    error: link.error,
                    detail: link.detail.clone(),
                    ..unlinked(device)
                },
                None => unlinked(device),
            },
        )
        .collect()
}

/// `device` connecting, where its track profile says to find it.
fn unlinked(device: &DeviceProfile) -> DeviceDto {
    let wired = match Attach::of(&device.connection) {
        Attach::Simulator(_) => None,
        Attach::Device { device, .. } => Some(device),
    };
    DeviceDto {
        id: device.id,
        name: device.name.clone(),
        kind: device.connection.kind(),
        main: device.main,
        on_failure: device.on_failure,
        state: DeviceState::Connecting,
        error: None,
        detail: None,
        port: wired.as_ref().and_then(|d| d.port()).map(str::to_owned),
        box_number: wired.as_ref().and_then(|d| d.box_number()),
        address: wired.as_ref().and_then(|d| d.address()),
        uid: wired.as_ref().and_then(|d| d.uid()).map(str::to_owned),
        accuracy_ms: None,
    }
}

/// Where a device of a track profile is connected, to tell devices of two
/// track profiles apart: the wired device, or `None` for the simulator
/// (a track has at most one).
pub fn connection_of(device: &DeviceProfile) -> Option<Device> {
    match Attach::of(&device.connection) {
        Attach::Simulator(_) => None,
        Attach::Device { device, .. } => Some(device),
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
    /// Another device's: its events count as of when they arrive, on the
    /// main device's clock (good enough for chaos and a power cut, which
    /// is all such a device reports so far).
    Arrival,
}

impl ClockMap {
    /// `at` on the device's clock as a time on the main device's clock,
    /// whose time is `now`.
    fn map(self, at: Timestamp, now: Timestamp) -> Timestamp {
        match self {
            ClockMap::Own => at,
            ClockMap::Arrival => now,
        }
    }

    /// `event` with every time in it on the main device's clock.
    fn event(self, event: TrackEvent, now: Timestamp) -> TrackEvent {
        use TrackEvent as E;
        let map = |at| self.map(at, now);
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
            E::Chaos { lane, at } => E::Chaos { lane, at: map(at) },
            E::StartLights { red, at } => E::StartLights { red, at: map(at) },
            E::LightsOut { at } => E::LightsOut { at: map(at) },
            E::FalseStart { lane, at } => E::FalseStart { lane, at: map(at) },
            E::ChaosSwitch { lane, on, at } => E::ChaosSwitch {
                lane,
                on,
                at: map(at),
            },
            E::PowerCut { at } => E::PowerCut { at: map(at) },
        }
    }
}

/// A device of the group: its controller and how its clock maps onto the
/// main device's.
#[derive(Clone)]
pub struct Member {
    pub id: DeviceId,
    pub controller: Arc<dyn Controller>,
    pub clock: ClockMap,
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
        Self {
            members: vec![Member {
                id,
                controller,
                clock: ClockMap::Own,
            }],
            main: id,
            devices: vec![(id, None)],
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
    /// halting cars and chaos inputs if any device can; start lights of
    /// its own and timing inputs only as the main device can, which alone
    /// has timing inputs so far.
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
                ..all
            })
    }

    /// The controller of device `id`, if it is connected.
    pub fn controller(&self, id: &DeviceId) -> Option<&Arc<dyn Controller>> {
        self.member(id).map(|member| &member.controller)
    }

    /// Switches the track power on every device.
    pub fn set_power(&self, power: &[bool]) {
        for member in &self.members {
            member.controller.set_power(power);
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
    pub fn set_track(&mut self, track: &TrackProfile) {
        let matching = match_devices(&self.devices, self.main, &track.devices);
        let old_main = self.member(&self.main).map(|main| main.controller.clone());
        let mut members = Vec::with_capacity(self.members.len());
        for (from, to) in matching.kept {
            if let Some(at) = self.members.iter().position(|member| member.id == from) {
                let mut member = self.members.swap_remove(at);
                member.id = to;
                members.push(member);
            }
        }
        self.main = track.main_device().id;
        if !members.iter().any(|member| member.id == self.main)
            && let Some(controller) = old_main
        {
            members.push(Member {
                id: self.main,
                controller,
                clock: ClockMap::Own,
            });
        }
        for member in &mut members {
            member.clock = self.clock_of(&member.id);
        }
        self.members = members;
        self.devices = track
            .devices
            .iter()
            .map(|device| (device.id, connection_of(device)))
            .collect();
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
    /// reconnecting; a device not in the group yet joins it. Whether it is
    /// the main device, whose clock the race runs on.
    pub fn attach(&mut self, id: DeviceId, controller: Arc<dyn Controller>) -> bool {
        let main = id == self.main;
        match self.members.iter_mut().find(|member| member.id == id) {
            Some(member) => member.controller = controller,
            None => self.members.push(Member {
                id,
                controller,
                clock: self.clock_of(&id),
            }),
        }
        main
    }

    /// How the clock of device `id` maps onto the main device's.
    fn clock_of(&self, id: &DeviceId) -> ClockMap {
        if *id == self.main {
            ClockMap::Own
        } else {
            ClockMap::Arrival
        }
    }

    /// `event` of device `device` with its times on the main device's
    /// clock.
    pub fn race_event(&self, device: &DeviceId, event: TrackEvent) -> TrackEvent {
        let now = self.now();
        self.member(device)
            .map_or(event, |member| member.clock.event(event, now))
    }

    fn member(&self, id: &DeviceId) -> Option<&Member> {
        self.members.iter().find(|member| &member.id == id)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use slotpilot_cc::ControllerInfo;

    use super::*;

    /// A controller at a fixed time that keeps what it was told.
    #[derive(Default)]
    struct Fake {
        at: u64,
        own_start_lights: bool,
        told: Mutex<Vec<String>>,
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
                .push(format!("red {}", lights.red));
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
        group.set_lights(Lights {
            red: 3,
            ..Default::default()
        });
        let told = ["power [true, false]", "drive Halted", "red 3"];
        assert_eq!(main.told(), told);
        assert_eq!(lights.told(), told);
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
            slotpilot_store::ControllerChoice::LegacyUsbBox {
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
        // The simulator standing in becomes the track's legacy Due.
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
        other.devices[0].connection = slotpilot_store::ControllerChoice::LegacyDue {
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

    /// A track whose main device is a legacy Due on `/dev/ttyACM0`, with
    /// `others` besides.
    fn track_with(others: Vec<DeviceProfile>) -> TrackProfile {
        let mut track = TrackProfile::from_json(
            "club",
            r##"{"format": "slotpilot.track", "version": 2, "name": "Club",
                "grid": "past_line",
                "devices": [{"id": "due", "name": "Due", "main": true,
                             "connection": {"kind": "legacy_arduino_due",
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
            kind: slotpilot_store::ControllerKind::LegacyDue,
            port: Some("/dev/ttyACM0".into()),
            box_number: None,
            address: None,
            uid: None,
            state: DeviceState::Failed,
            error: Some(crate::protocol::ControllerError::Port),
            detail: Some("no such file".into()),
        }
    }

    #[test]
    fn the_main_device_shows_how_its_connection_stands() {
        let track = track_with(Vec::new());
        let devices = device_list(&track, &[(main_id(), failed_due())]);
        assert_eq!(
            serde_json::to_value(&devices).unwrap(),
            serde_json::json!([{
                "id": "due", "name": "Due", "kind": "legacy_arduino_due", "main": true,
                "on_failure": "pause", "state": "failed", "error": "port",
                "detail": "no such file", "port": "/dev/ttyACM0", "box_number": null,
                "address": null, "uid": null, "accuracy_ms": null,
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
            ControllerChoice::LegacyUsbBox {
                box_number: Some(3),
            },
        );
        let track = track_with(vec![relays, lights]);
        let connected = LinkStatus {
            kind: slotpilot_store::ControllerKind::LegacyUsbBox,
            port: None,
            box_number: Some(2),
            address: None,
            uid: None,
            state: DeviceState::Connected,
            error: None,
            detail: None,
        };
        let devices = device_list(
            &track,
            &[(main_id(), failed_due()), (id("relays"), connected)],
        );
        assert_eq!(devices.len(), 3);
        assert_eq!(devices[0].state, DeviceState::Failed);
        let relays = &devices[1];
        assert_eq!(relays.id, id("relays"));
        assert_eq!(relays.name, "relays");
        assert_eq!(relays.kind, slotpilot_store::ControllerKind::LegacyUsbBox);
        assert!(!relays.main);
        assert_eq!(relays.on_failure, OnFailure::Warn);
        assert_eq!(relays.state, DeviceState::Connected);
        assert_eq!((relays.error, relays.detail.as_deref()), (None, None));
        assert_eq!(relays.box_number, Some(2));
        assert_eq!(relays.accuracy_ms, None);
        // Without a link yet, a device is connecting where its profile
        // puts it.
        assert_eq!(devices[2].state, DeviceState::Connecting);
        assert_eq!(devices[2].box_number, Some(3));
    }

    #[test]
    fn events_of_other_devices_count_as_of_their_arrival() {
        let mut group = DeviceGroup::single(main_id(), Fake::at(2_000));
        group.attach(other(), Fake::at(5_000));
        let at = Timestamp::from_millis(1_234);
        let pass = TrackEvent::Pass { lane: 0, at };
        assert_eq!(group.race_event(&main_id(), pass), pass);
        assert_eq!(
            group.race_event(&other(), TrackEvent::Chaos { lane: None, at }),
            TrackEvent::Chaos {
                lane: None,
                at: Timestamp::from_millis(2_000)
            }
        );
    }

    #[test]
    fn the_group_can_do_what_any_device_can_but_time_as_the_main_device() {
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
                ..Default::default()
            }
        );
    }
}
