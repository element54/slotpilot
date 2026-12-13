//! The devices of the track: the controllers the chosen track profile
//! connects, one of them the main device. The main device's clock is the
//! clock of the race; events of the others are put on it. Each device is
//! a [`Controller`] of its own; the group is not one, it hands every
//! switch to all of them.
//!
//! Devices go by the ids the track profile gives them. For now a group
//! holds exactly one device, the main one.

use std::sync::Arc;

use slotpilot_cc::{Controller, Drive, Features, Lights, TrackEvent};
use slotpilot_core::Timestamp;
pub use slotpilot_store::DeviceId;
use slotpilot_store::{DeviceProfile, TrackProfile};

use crate::connector::{Attach, LinkStatus};
use crate::protocol::{DeviceDto, DeviceState};

/// The id the simulator has while it stands in before the chosen track
/// profile is wanted, e.g. on starting: the id the default track profile
/// gives its simulator. Once a track is chosen, its main device's id is
/// used, also for the simulator standing in during a connector test.
pub fn stand_in() -> DeviceId {
    DeviceId::new("simulator").expect("a device id")
}

/// The devices of `track` as status and diagnostics show them, in the
/// profile's order: the main device with its connection as `link` says it
/// stands, the others inactive, since only the main device is connected
/// so far.
pub fn device_list(track: &TrackProfile, link: &LinkStatus) -> Vec<DeviceDto> {
    track
        .devices
        .iter()
        .map(|device| {
            if device.main {
                DeviceDto {
                    kind: link.kind,
                    port: link.port.clone(),
                    box_number: link.box_number,
                    address: link.address.clone(),
                    uid: link.uid.clone(),
                    state: link.state,
                    error: link.error,
                    detail: link.detail.clone(),
                    ..inactive(device)
                }
            } else {
                inactive(device)
            }
        })
        .collect()
}

/// `device` not connected, where its track profile says to find it.
fn inactive(device: &DeviceProfile) -> DeviceDto {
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
        state: DeviceState::Inactive,
        error: None,
        detail: None,
        port: wired.as_ref().and_then(|d| d.port()).map(str::to_owned),
        box_number: wired.as_ref().and_then(|d| d.box_number()),
        address: wired.as_ref().and_then(|d| d.address()),
        uid: wired.as_ref().and_then(|d| d.uid()).map(str::to_owned),
        accuracy_ms: None,
    }
}

/// Puts the times of a device's clock on the main device's clock. For now
/// every clock is the main device's own.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClockMap;

impl ClockMap {
    /// `at` on the device's clock as a time on the main device's clock.
    fn map(self, at: Timestamp) -> Timestamp {
        at
    }

    /// `event` with every time in it on the main device's clock.
    fn event(self, event: TrackEvent) -> TrackEvent {
        use TrackEvent as E;
        let map = |at| self.map(at);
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
    /// Every device, the main one among them.
    members: Vec<Member>,
    main: DeviceId,
}

/// An event of the track and the device that reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceEvent<'a> {
    pub device: &'a DeviceId,
    pub event: TrackEvent,
}

impl DeviceGroup {
    /// A group of one device, `id`, the main device.
    pub fn single(id: DeviceId, controller: Arc<dyn Controller>) -> Self {
        Self {
            members: vec![Member {
                id,
                controller,
                clock: ClockMap,
            }],
            main: id,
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

    /// What the devices can do: for now the main device's features.
    pub fn features(&self) -> Features {
        self.main().info().features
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

    /// The track's main device is now `id`, e.g. after another track
    /// profile was chosen: the main device takes the id and keeps its
    /// controller until the device is attached; the other devices leave,
    /// as they belong to the track before.
    pub fn set_main(&mut self, id: DeviceId) {
        let main = self.main;
        self.members.retain(|member| member.id == main);
        if let Some(member) = self.members.first_mut() {
            member.id = id;
        }
        self.main = id;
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
                clock: ClockMap,
            }),
        }
        main
    }

    /// `event` of device `device` with its times on the main device's
    /// clock.
    pub fn race_event(&self, device: &DeviceId, event: TrackEvent) -> TrackEvent {
        self.member(device)
            .map_or(event, |member| member.clock.event(event))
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

    #[test]
    fn a_new_main_device_keeps_the_controller_and_drops_the_others() {
        let (main, lights) = (Fake::at(1_000), Fake::at(0));
        let mut group = DeviceGroup::single(main_id(), main.clone());
        group.attach(other(), lights.clone());
        let relays = DeviceId::new("relays").unwrap();
        group.set_main(relays);
        assert_eq!(group.now(), Timestamp::from_millis(1_000));
        group.set_drive(Drive::Free);
        assert_eq!(main.told(), ["drive Free"]);
        assert!(lights.told().is_empty());
        // Attached under its new id, the main device is replaced.
        assert!(group.attach(relays, Fake::at(200)));
        assert_eq!(group.now(), Timestamp::from_millis(200));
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
        let devices = device_list(&track, &failed_due());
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
    fn further_devices_are_inactive_where_the_profile_puts_them() {
        use slotpilot_store::{ControllerChoice, OnFailure};
        let relays = DeviceProfile {
            on_failure: OnFailure::Warn,
            ..DeviceProfile::new(
                DeviceId::new("relays").unwrap(),
                "Relays",
                ControllerChoice::LegacyUsbBox {
                    box_number: Some(2),
                },
            )
        };
        let track = track_with(vec![relays]);
        let devices = device_list(&track, &failed_due());
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].state, DeviceState::Failed);
        let relays = &devices[1];
        assert_eq!(relays.id, DeviceId::new("relays").unwrap());
        assert_eq!(relays.name, "Relays");
        assert_eq!(relays.kind, slotpilot_store::ControllerKind::LegacyUsbBox);
        assert!(!relays.main);
        assert_eq!(relays.on_failure, OnFailure::Warn);
        assert_eq!(relays.state, DeviceState::Inactive);
        assert_eq!((relays.error, relays.detail.as_deref()), (None, None));
        assert_eq!(relays.box_number, Some(2));
        assert_eq!(relays.accuracy_ms, None);
    }

    #[test]
    fn race_events_keep_their_times_for_now() {
        let mut group = DeviceGroup::single(main_id(), Fake::at(0));
        group.attach(other(), Fake::at(5_000));
        let at = Timestamp::from_millis(1_234);
        let trap = TrackEvent::SpeedTrap {
            lane: 1,
            entered: Timestamp::from_millis(1_200),
            at,
        };
        let pass = TrackEvent::Pass { lane: 0, at };
        assert_eq!(group.race_event(&main_id(), pass), pass);
        assert_eq!(group.race_event(&other(), trap), trap);
    }
}
