//! Pins: inputs and outputs of the devices, the buttons at the track, the
//! track power of relays several lanes share, and the check of a track's
//! wiring.

use super::controller::{
    CARRERA_CU_LANES, CARRERA_CU_TIMING_POINTS, ControllerChoice, SIMULATOR_LANES,
};
use super::devices::{DeviceId, DeviceProfile, OnFailure};
use super::lanes::{LaneProfile, LaneRefuel, SpeedTrap};
use super::{ProfileError, invalid, present};
use serde::{Deserialize, Serialize};

/// An electrical level on an input or output.
///
/// The file format's pin types (`Level`, [`InputPin`], [`OutputPin`]) are
/// kept apart from the runtime ones in `slotpilot-cc-wiring` on purpose:
/// these carry serde, those do not; the server maps one to the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Low,
    High,
}

/// An input of a device and the level at which it counts as active, e.g.
/// low for a sensor that pulls the input to ground while a car is over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputPin {
    /// The device the input is on.
    pub device: DeviceId,
    /// Counting from 1.
    pub input: u8,
    pub active: Level,
}

/// A button or switch at the track: its input, whether it is a button or
/// a switch, what it does and the lane it belongs to, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackButton {
    /// The device the input is on.
    pub device: DeviceId,
    /// Counting from 1.
    pub input: u8,
    /// Pressed, or switched on.
    pub active: Level,
    pub kind: ButtonKind,
    pub action: ButtonAction,
    /// The lane it belongs to, counting from 0: a lane's chaos button,
    /// whose pause names the lane, or a lane's ready button. `None`: of no
    /// lane, e.g. a marshal's. A start button has none, a ready button
    /// always one.
    pub lane: Option<usize>,
}

impl TrackButton {
    /// A chaos button on `input` of `device`, of `lane` (from 0) or of
    /// none.
    pub fn chaos(device: DeviceId, input: u8, active: Level, lane: Option<usize>) -> TrackButton {
        TrackButton {
            device,
            input,
            active,
            kind: ButtonKind::Button,
            action: ButtonAction::Chaos,
            lane,
        }
    }

    /// A start button on `input` of `device`.
    pub fn start(device: DeviceId, input: u8, active: Level) -> TrackButton {
        TrackButton {
            device,
            input,
            active,
            kind: ButtonKind::Button,
            action: ButtonAction::Start,
            lane: None,
        }
    }

    /// A ready button of `lane` (from 0) on `input` of `device`.
    pub fn ready(device: DeviceId, input: u8, active: Level, lane: usize) -> TrackButton {
        TrackButton {
            device,
            input,
            active,
            kind: ButtonKind::Button,
            action: ButtonAction::Ready,
            lane: Some(lane),
        }
    }

    pub fn pin(&self) -> InputPin {
        InputPin {
            device: self.device,
            input: self.input,
            active: self.active,
        }
    }

    pub fn is_chaos(&self) -> bool {
        self.action == ButtonAction::Chaos
    }

    pub fn is_start(&self) -> bool {
        self.action == ButtonAction::Start
    }

    pub fn is_ready(&self) -> bool {
        self.action == ButtonAction::Ready
    }
}

/// Whether a button at the track is pressed or switched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonKind {
    /// Pressed: a chaos button pauses what runs and race control resumes;
    /// a start button fires once held long enough.
    #[default]
    Button,
    /// Only for chaos: switching it on pauses what runs; switching it off
    /// again resumes, once no switch is on any more. Race control cannot
    /// start or resume while one is on.
    Switch,
}

impl ButtonKind {
    fn is_button(&self) -> bool {
        *self == ButtonKind::Button
    }
}

/// What a button at the track does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonAction {
    /// Pauses what runs, as race control's Pause, named by its lane if it
    /// has one.
    Chaos,
    /// Held long enough, starts what race control's Start would, or
    /// resumes a pause.
    Start,
    /// A lane's driver says they are ready to start, pressed again not
    /// ready any more: asked before a race and before each heat.
    Ready,
}

/// A key of a device itself, not wired to an input: the start key of a
/// Carrera Digital Control Unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControllerKey {
    /// The Control Unit's start key: it stops every car at once (all reds
    /// on), and pressed again begins the Control Unit's start lights.
    Start,
}

/// A key of a device itself in the track profile's `buttons`, with what
/// it does: a Control Unit's start key with `chaos` or `start`. Without an
/// entry the start key does what [`KeyButton::DEFAULT_ACTION`] says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyButton {
    /// The device whose key it is: a Control Unit.
    pub device: DeviceId,
    pub key: ControllerKey,
    pub action: ButtonAction,
}

impl KeyButton {
    /// What a Control Unit's start key does without an entry.
    pub const DEFAULT_ACTION: ButtonAction = ButtonAction::Chaos;
}

/// An entry of `buttons`: a wired button or a key of a device itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ButtonEntry {
    Input(TrackButton),
    Key(KeyButton),
}

/// A button as the file has it in `buttons`: its lane counting from 1; a
/// key of a device itself with `key` instead of `input` and `active`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ButtonFile {
    device: DeviceId,
    /// Missing only for a key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    input: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active: Option<Level>,
    /// A key of the device itself instead of an input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<ControllerKey>,
    /// Missing: a button.
    #[serde(default, skip_serializing_if = "ButtonKind::is_button")]
    kind: ButtonKind,
    action: ButtonAction,
    /// Counting from 1; missing: of no lane. Never `null`.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    lane: Option<usize>,
}

impl ButtonFile {
    pub(super) fn of(button: &TrackButton) -> ButtonFile {
        ButtonFile {
            device: button.device,
            input: Some(button.input),
            active: Some(button.active),
            key: None,
            kind: button.kind,
            action: button.action,
            lane: button.lane.map(|lane| lane + 1),
        }
    }

    pub(super) fn of_key(key: &KeyButton) -> ButtonFile {
        ButtonFile {
            device: key.device,
            input: None,
            active: None,
            key: Some(key.key),
            kind: ButtonKind::Button,
            action: key.action,
            lane: None,
        }
    }

    /// The button numbered `number` (from 1) of a track with `lanes`
    /// lanes: a start button is a button of no lane, and a lane is one the
    /// track has; a key is a button of no lane without an input.
    pub(super) fn entry(self, number: usize, lanes: usize) -> Result<ButtonEntry, ProfileError> {
        let (input, active) = match (self.key, self.input, self.active) {
            (Some(key), None, None) => {
                if self.kind == ButtonKind::Switch {
                    return Err(invalid(format!(
                        "button {number}: a key is a button, not a switch"
                    )));
                }
                if self.lane.is_some() {
                    return Err(invalid(format!(
                        "button {number}: a key belongs to no lane"
                    )));
                }
                if self.action == ButtonAction::Ready {
                    return Err(invalid(format!(
                        "button {number}: a key does chaos or start, not ready"
                    )));
                }
                return Ok(ButtonEntry::Key(KeyButton {
                    device: self.device,
                    key,
                    action: self.action,
                }));
            }
            (Some(_), _, _) => {
                return Err(invalid(format!(
                    "button {number}: a key has no input and no active level"
                )));
            }
            (None, Some(input), Some(active)) => (input, active),
            (None, _, _) => {
                return Err(invalid(format!(
                    "button {number}: needs an input and its active level, or a key"
                )));
            }
        };
        if self.action == ButtonAction::Start {
            if self.kind == ButtonKind::Switch {
                return Err(invalid(format!(
                    "button {number}: a start button is a button, not a switch"
                )));
            }
            if self.lane.is_some() {
                return Err(invalid(format!(
                    "button {number}: a start button belongs to no lane"
                )));
            }
        }
        if self.action == ButtonAction::Ready {
            if self.kind == ButtonKind::Switch {
                return Err(invalid(format!(
                    "button {number}: a ready button is a button, not a switch"
                )));
            }
            if self.lane.is_none() {
                return Err(invalid(format!(
                    "button {number}: a ready button belongs to a lane"
                )));
            }
        }
        let lane = match self.lane {
            None => None,
            Some(lane) if (1..=lanes).contains(&lane) => Some(lane - 1),
            Some(lane) => {
                return Err(invalid(format!(
                    "button {number}: lane {lane}: the track has lanes 1 to {lanes}"
                )));
            }
        };
        Ok(ButtonEntry::Input(TrackButton {
            device: self.device,
            input,
            active,
            kind: self.kind,
            action: self.action,
            lane,
        }))
    }
}

/// A chaos input as files before `buttons` had it: a lane's
/// `chaos_button` and the entries of `chaos_buttons`. Still read, and
/// turned into [`TrackButton`]s; never written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ChaosInput {
    device: DeviceId,
    input: u8,
    active: Level,
    /// Missing: a button.
    #[serde(default, skip_serializing_if = "ButtonKind::is_button")]
    kind: ButtonKind,
}

impl ChaosInput {
    /// The chaos button it is, of `lane` (from 0) or of none.
    pub(super) fn button(self, lane: Option<usize>) -> TrackButton {
        TrackButton {
            kind: self.kind,
            ..TrackButton::chaos(self.device, self.input, self.active, lane)
        }
    }
}

/// The track power each lane gets, with `relays` the relay of each lane
/// (`None` without) and `wanted` whether each lane should have power (by
/// lane; missing entries mean off). The one rule for relays that several
/// lanes share: such a relay is on while any of its lanes should have
/// power, and off only once none should. A lane without a relay gets what
/// it wants. Lanes of the same relay so always get the same, and a
/// connector just switches each relay as its lanes say.
pub fn relay_power(relays: &[Option<OutputPin>], wanted: &[bool]) -> Vec<bool> {
    let wants = |lane: usize| wanted.get(lane).copied().unwrap_or(false);
    (0..wanted.len())
        .map(|lane| match relays.get(lane).copied().flatten() {
            Some(relay) => relays.iter().enumerate().any(|(other, pin)| {
                pin.is_some_and(|pin| same_relay(&pin, &relay)) && wants(other)
            }),
            None => wants(lane),
        })
        .collect()
}

/// Whether `a` and `b` are the same output of the same device.
pub(super) fn same_relay(a: &OutputPin, b: &OutputPin) -> bool {
    a.device == b.device && a.output == b.output
}

/// An output of a device and the level that switches its load on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputPin {
    /// The device the output is on.
    pub device: DeviceId,
    /// Counting from 1.
    pub output: u8,
    pub on: Level,
}

/// Checks that every input and output is on a device of the track and in
/// that device's range, and every output used once (only lanes may share a
/// power relay, one switched on at the same level for all of them; an input
/// may serve any number of purposes, e.g. start/finish as the exit of the
/// refuel zone too), and that a main device
/// other than the simulator and a Control Unit has a sensor on every lane
/// and the inputs of every refuel point, timing point and speed trap, and
/// that only devices that pause the race when they fail switch lane power.
/// A Control Unit as the main device times its lanes itself (its cars, at
/// most six, see [`check_control_unit`]); keys are a Control Unit's own,
/// each listed once. A Bepfe-Impulselektronik has no refuel sensors and no
/// buttons.
pub(super) fn check_wiring(
    lanes: &[LaneProfile],
    buttons: &[TrackButton],
    keys: &[KeyButton],
    devices: &[DeviceProfile],
) -> Result<(), ProfileError> {
    let main = devices
        .iter()
        .find(|device| device.main)
        .expect("checked before");
    let real = main.connection.wires_lanes();
    if main.connection.is_carrera_cu() {
        check_control_unit(lanes)?;
    }
    for (index, key) in keys.iter().enumerate() {
        let Some(device) = devices.iter().find(|device| device.id == key.device) else {
            return Err(invalid(format!(
                "key of device \"{}\": there is no such device",
                key.device
            )));
        };
        if !device.connection.is_carrera_cu() {
            return Err(invalid(format!(
                "device \"{}\" has no keys of its own; only a Control Unit has",
                key.device
            )));
        }
        if keys[..index]
            .iter()
            .any(|other| other.device == key.device && other.key == key.key)
        {
            return Err(invalid(format!(
                "the start key of device \"{}\" is listed twice",
                key.device
            )));
        }
    }
    if !main.connection.is_hardware() && lanes.len() > SIMULATOR_LANES {
        return Err(invalid(format!(
            "the simulator has at most {SIMULATOR_LANES} lanes, not {}",
            lanes.len()
        )));
    }
    let device = |id: DeviceId, what: &str| {
        devices
            .iter()
            .find(|device| device.id == id)
            .ok_or_else(|| invalid(format!("{what}: there is no device \"{id}\"")))
    };
    let mut inputs: Vec<(DeviceId, u8)> = Vec::new();
    let mut outputs: Vec<(DeviceId, u8)> = Vec::new();
    let mut relays: Vec<OutputPin> = Vec::new();
    let mut use_input = |pin: InputPin, what: &str| {
        let range = device(pin.device, what)?.connection.inputs();
        if range.is_empty() {
            return Err(invalid(format!(
                "{what}: device \"{}\" has no inputs",
                pin.device
            )));
        }
        if !range.contains(&pin.input) {
            return Err(invalid(format!(
                "{what}: inputs of device \"{}\" are {} to {}",
                pin.device,
                range.start(),
                range.end()
            )));
        }
        inputs.push((pin.device, pin.input));
        Ok(())
    };
    let mut use_output = |id: DeviceId, output: u8, what: &str| {
        let range = device(id, what)?.connection.outputs();
        if range.is_empty() {
            return Err(invalid(format!("{what}: device \"{id}\" has no outputs")));
        }
        if !range.contains(&output) {
            return Err(invalid(format!(
                "{what}: outputs of device \"{id}\" are {} to {}",
                range.start(),
                range.end()
            )));
        }
        if outputs.contains(&(id, output)) {
            return Err(invalid(format!(
                "output {output} of device \"{id}\" is used twice"
            )));
        }
        outputs.push((id, output));
        Ok(())
    };
    // It reports passes only, not how long a car stands or a button is held.
    let only_passes = |pin: InputPin, what: &str| {
        if device(pin.device, what)?.connection.is_bepfe() {
            return Err(invalid(format!(
                "{what}: device \"{}\" is a Bepfe-Impulselektronik, which only reports passes: \
                 it has no refuel sensors (a refuel zone works) and no buttons",
                pin.device
            )));
        }
        Ok(())
    };
    for (index, lane) in lanes.iter().enumerate() {
        let number = index + 1;
        if let LaneRefuel::Sensor { sensor: Some(pin) } = lane.refuel {
            only_passes(pin, &format!("lane {number}: refuel sensor"))?;
        }
        if lane.sensor.is_none() && real {
            return Err(invalid(format!(
                "lane {number}: needs a sensor, as the main device is not the simulator"
            )));
        }
        if let Some(pin) = lane.sensor {
            use_input(pin, &format!("lane {number}"))?;
        }
        let timing = lane
            .timing_points
            .iter()
            .map(|point| ("timing point sensor", point.sensor));
        let trap = lane.speed_trap.into_iter().flat_map(SpeedTrap::inputs);
        for (what, pin) in lane.refuel.inputs().into_iter().chain(timing).chain(trap) {
            match pin {
                Some(pin) => use_input(pin, &format!("lane {number}"))?,
                None if real => {
                    return Err(invalid(format!(
                        "lane {number}: needs the {what}, as the main device is not the simulator"
                    )));
                }
                None => {}
            }
        }
        if let Some(pin) = lane.power {
            // Lanes may share a relay, switched on at one level.
            match relays.iter().find(|relay| same_relay(relay, &pin)) {
                Some(relay) if relay.on != pin.on => {
                    return Err(invalid(format!(
                        "lane {number}: power: lanes sharing output {} of device \"{}\" \
                         must switch it on at the same level",
                        pin.output, pin.device
                    )));
                }
                Some(_) => {}
                None => {
                    use_output(pin.device, pin.output, &format!("lane {number}: power"))?;
                    relays.push(pin);
                }
            }
        }
        // A device times both sensors of a pair on its own clock.
        let trap = match lane.speed_trap {
            Some(SpeedTrap::Sensors { entry, exit, .. }) => Some(("speed_trap", entry, exit)),
            _ => None,
        };
        let zone = match lane.refuel {
            LaneRefuel::Zone { entry, exit } => Some(("refuel", entry, exit)),
            _ => None,
        };
        for (what, entry, exit) in [trap, zone].into_iter().flatten() {
            if let (Some(entry), Some(exit)) = (entry, exit)
                && entry.device != exit.device
            {
                return Err(invalid(format!(
                    "lane {number}: {what}: entry and exit must be on one device"
                )));
            }
        }
    }
    for (index, button) in buttons.iter().enumerate() {
        let what = format!("button {}", index + 1);
        only_passes(button.pin(), &what)?;
        use_input(button.pin(), &what)?;
    }
    for device in devices {
        for light in &device.start_lights {
            for (what, lamp) in light.outputs() {
                use_output(device.id, lamp.output, what)?;
            }
        }
    }
    // Where input n and output n are the same pin, whatever the device
    // itself would say about it (an OSRP device is asked when connecting).
    for device in devices {
        let both = |(id, pin): &&(DeviceId, u8)| *id == device.id && inputs.contains(&(*id, *pin));
        if device.connection == ControllerChoice::RpiGpio
            && let Some((id, pin)) = outputs.iter().find(both)
        {
            return Err(invalid(format!(
                "pin {pin} of device \"{id}\" is used as an input and an output"
            )));
        }
    }
    for lane in lanes {
        let Some(power) = lane.power else { continue };
        let device = device(power.device, "power")?;
        if !device.main && device.on_failure != OnFailure::Pause {
            return Err(invalid(format!(
                "device \"{}\" switches lane power and must pause the race when it fails \
                 (on_failure: pause)",
                device.id
            )));
        }
    }
    Ok(())
}

/// The lanes of a track whose main device is a Control Unit, which times
/// them itself: its cars 1 to [`CARRERA_CU_LANES`], each with up to
/// [`CARRERA_CU_TIMING_POINTS`] timing points of its check lanes (the
/// sector times it reports), and no sensor, relay or other input on any
/// device, as it switches no lane's power and its timing cannot be mixed
/// with another device's. Other devices of such a track have buttons and
/// start lights only.
fn check_control_unit(lanes: &[LaneProfile]) -> Result<(), ProfileError> {
    if lanes.len() > CARRERA_CU_LANES {
        return Err(invalid(format!(
            "a Control Unit has at most {CARRERA_CU_LANES} lanes, its cars 1 to \
             {CARRERA_CU_LANES}, not {}",
            lanes.len()
        )));
    }
    for (index, lane) in lanes.iter().enumerate() {
        let number = index + 1;
        let refused = |what: &str| {
            Err(invalid(format!(
                "lane {number}: {what}: a Control Unit times its lanes itself and switches \
                 no lane's power, so its track has no sensors or relays on other devices"
            )))
        };
        if lane.sensor.is_some() {
            return refused("sensor");
        }
        if lane.power.is_some() {
            return refused("power");
        }
        if matches!(
            lane.refuel,
            LaneRefuel::Sensor { .. } | LaneRefuel::Zone { .. }
        ) {
            return refused("refuel point apart from start/finish");
        }
        if matches!(lane.speed_trap, Some(SpeedTrap::Sensors { .. })) {
            return refused("speed trap with sensors");
        }
        if lane
            .timing_points
            .iter()
            .any(|point| point.sensor.is_some())
        {
            return refused("timing point sensor");
        }
        if lane.timing_points.len() > CARRERA_CU_TIMING_POINTS {
            return Err(invalid(format!(
                "lane {number}: a Control Unit reports at most {CARRERA_CU_TIMING_POINTS} \
                 timing points (its check lanes), not {}",
                lane.timing_points.len()
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::profile::TrackProfile;
    use crate::profile::test_support::{
        add_button, add_device, invalid, main, no_sensor_json, track, track_with_lanes,
        two_devices_json, wired_track_json,
    };

    /// A track of two lanes on a Control Unit on its cable (`cu`), with a
    /// Cockpit-XP Arduino Due beside it (`due`).
    fn control_unit_track() -> serde_json::Value {
        let mut value = crate::profile::test_support::track_json();
        value["devices"] = json!([
            {"id": "cu", "name": "CU", "main": true,
             "connection": {"kind": "carrera_cu_serial", "port": "COM3"}},
            {"id": "due", "name": "Due",
             "connection": {"kind": "cockpitxp_arduino_due", "port": "COM4"}},
        ]);
        value
    }

    #[test]
    fn a_control_units_start_key_is_listed_among_the_buttons() {
        let cu = DeviceId::new("cu").unwrap();
        // Without an entry it is a chaos key.
        let plain = track(control_unit_track()).unwrap();
        assert!(plain.keys.is_empty());
        assert_eq!(
            plain.key_action(cu, ControllerKey::Start),
            ButtonAction::Chaos
        );
        assert!(plain.on_control_unit());
        let mut value = control_unit_track();
        add_button(
            &mut value,
            json!({"device": "due", "input": 3, "active": "low", "action": "chaos"}),
        );
        add_button(
            &mut value,
            json!({"device": "cu", "key": "start", "action": "start"}),
        );
        let profile = track(value).unwrap();
        assert_eq!(
            profile.keys,
            [KeyButton {
                device: cu,
                key: ControllerKey::Start,
                action: ButtonAction::Start
            }]
        );
        assert_eq!(profile.buttons.len(), 1);
        assert_eq!(
            profile.key_action(cu, ControllerKey::Start),
            ButtonAction::Start
        );
        assert!(profile.devices_in_use().contains(&cu));
        // Written first among the buttons, and read back the same.
        let written: serde_json::Value = serde_json::from_str(&profile.to_json()).unwrap();
        assert_eq!(
            written["buttons"][0],
            json!({"device": "cu", "key": "start", "action": "start"})
        );
        assert_eq!(
            TrackProfile::from_json("home", &profile.to_json()),
            Ok(profile)
        );
        for wrong in [
            // Only a Control Unit has keys.
            json!({"device": "due", "key": "start", "action": "chaos"}),
            json!({"device": "cu", "key": "start", "input": 1, "active": "low", "action": "chaos"}),
            json!({"device": "cu", "key": "start", "action": "chaos", "kind": "switch"}),
            json!({"device": "cu", "key": "start", "action": "chaos", "lane": 1}),
            json!({"device": "cu", "action": "chaos"}),
            json!({"device": "due", "input": 1, "action": "chaos"}),
        ] {
            let mut value = control_unit_track();
            add_button(&mut value, wrong.clone());
            assert!(invalid(track(value)), "{wrong}");
        }
        let mut twice = control_unit_track();
        for action in ["chaos", "start"] {
            add_button(
                &mut twice,
                json!({"device": "cu", "key": "start", "action": action}),
            );
        }
        assert!(invalid(track(twice)));
    }

    #[test]
    fn a_control_unit_times_its_lanes_and_other_devices_have_buttons_and_lights() {
        let mut fine = control_unit_track();
        fine["lanes"][0]["timing_points"] = json!([{}, {}]);
        fine["lanes"][0]["speed_trap"] = json!({"kind": "sector", "sector": 2, "length_cm": 120});
        fine["lanes"][1]["refuel"] = json!({"kind": "none"});
        add_button(
            &mut fine,
            json!({"device": "due", "input": 3, "active": "low", "action": "start"}),
        );
        fine["devices"][1]["start_lights"] =
            json!([{"kind": "outputs", "red": [{"output": 1, "on": "high"}]}]);
        let profile = track(fine.clone()).unwrap();
        assert_eq!(profile.lanes[0].timing_points.len(), 2);
        let due = json!({"device": "due", "input": 1, "active": "low"});
        let wrong = [
            ("sensor", due.clone()),
            ("power", json!({"device": "due", "output": 2, "on": "high"})),
            ("refuel", json!({"kind": "sensor", "sensor": due.clone()})),
            ("refuel", json!({"kind": "sensor"})),
            ("refuel", json!({"kind": "zone"})),
            ("speed_trap", json!({"kind": "sensors", "distance_cm": 20})),
            ("timing_points", json!([{"sensor": due}])),
            ("timing_points", json!([{}, {}, {}])),
        ];
        for (field, value) in wrong {
            let mut track_value = fine.clone();
            track_value["lanes"][1][field] = value.clone();
            assert!(invalid(track(track_value)), "{field}: {value}");
        }
    }

    #[test]
    fn a_shared_relay_is_on_while_any_of_its_lanes_should_have_power() {
        let pin = |device: &str, output: u8| {
            Some(OutputPin {
                device: DeviceId::new(device).unwrap(),
                output,
                on: Level::High,
            })
        };
        // Lanes 0 and 2 share output 1 of the main device; lane 1 has
        // output 1 of another device, lane 3 no relay.
        let relays = [pin("main", 1), pin("relays", 1), pin("main", 1), None];
        assert_eq!(
            relay_power(&relays, &[false, false, true, false]),
            [true, false, true, false]
        );
        assert_eq!(
            relay_power(&relays, &[true, true, false, true]),
            [true, true, true, true]
        );
        assert_eq!(relay_power(&relays, &[false; 4]), [false; 4]);
        // Missing entries mean off.
        assert_eq!(relay_power(&relays, &[false, true]), [false, true]);
    }

    #[test]
    fn reads_how_the_track_is_wired() {
        let profile = track(wired_track_json()).unwrap();
        assert_eq!(
            profile.main_device().connection,
            ControllerChoice::CockpitXpDue {
                port: "/dev/ttyACM0".into()
            }
        );
        let lane = &profile.lanes[1];
        assert_eq!(
            lane.sensor,
            Some(InputPin {
                device: main(),
                input: 2,
                active: Level::Low
            })
        );
        assert_eq!(
            lane.power,
            Some(OutputPin {
                device: main(),
                output: 2,
                on: Level::High
            })
        );
        assert_eq!(
            profile.buttons,
            [
                TrackButton::chaos(main(), 3, Level::Low, Some(0)),
                TrackButton::chaos(main(), 4, Level::Low, Some(1))
            ]
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn chaos_inputs_are_buttons_or_switches() {
        let mut value = wired_track_json();
        value["buttons"][0]["kind"] = json!("switch");
        add_button(
            &mut value,
            json!({"device": "main", "input": 7, "active": "low", "kind": "button",
                   "action": "chaos"}),
        );
        let profile = track(value.clone()).unwrap();
        let kinds: Vec<ButtonKind> = profile.buttons.iter().map(|button| button.kind).collect();
        assert_eq!(
            kinds,
            [ButtonKind::Switch, ButtonKind::Button, ButtonKind::Button]
        );
        let written = profile.to_json();
        assert!(written.contains("\"switch\""));
        assert!(!written.contains("\"button\""), "a button is the default");
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
        value["buttons"][0]["kind"] = json!("lever");
        assert!(track(value).is_err());
    }

    #[test]
    fn reads_chaos_buttons_without_a_lane() {
        let mut value = wired_track_json();
        value.as_object_mut().unwrap().remove("buttons");
        assert_eq!(track(value.clone()).unwrap().buttons, []);
        value["buttons"] = json!([
            {"device": "main", "input": 5, "active": "low", "action": "chaos"},
            {"device": "main", "input": 6, "active": "high", "action": "chaos"},
        ]);
        let profile = track(value).unwrap();
        assert_eq!(
            profile.buttons,
            [
                TrackButton::chaos(main(), 5, Level::Low, None),
                TrackButton::chaos(main(), 6, Level::High, None)
            ]
        );
        assert_eq!(profile.chaos_button(None), Some(&profile.buttons[0]));
        assert_eq!(profile.chaos_button(Some(0)), None);
        let written = profile.to_json();
        assert!(!written.contains("lane\""), "{written}");
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));

        // They may share a lane's input.
        let mut shared = wired_track_json();
        add_button(
            &mut shared,
            json!({"device": "main", "input": 1, "active": "low", "action": "chaos"}),
        );
        assert!(track(shared).is_ok());
        let mut out_of_range = wired_track_json();
        add_button(
            &mut out_of_range,
            json!({"device": "main", "input": 65, "active": "low", "action": "chaos"}),
        );
        assert!(invalid(track(out_of_range)));
    }

    #[test]
    fn a_chaos_input_listed_for_several_lanes_is_one_button_of_them_all() {
        let mut value = wired_track_json();
        let chaos = |input: u8, active: &str, kind: &str, lane: Option<usize>| {
            let mut button = json!({"device": "main", "input": input, "active": active,
                "kind": kind, "action": "chaos"});
            if let Some(lane) = lane {
                button["lane"] = json!(lane);
            }
            button
        };
        value["buttons"] = json!([
            chaos(5, "low", "button", Some(2)),
            chaos(5, "low", "button", None),
            chaos(5, "low", "button", Some(1)),
            chaos(5, "high", "button", Some(2)),
            chaos(5, "low", "switch", Some(1)),
            chaos(6, "low", "button", None),
        ]);
        let profile = track(value).unwrap();
        let lanes: Vec<_> = profile
            .chaos_buttons()
            .map(|button| profile.chaos_lanes(button))
            .collect();
        assert_eq!(
            lanes,
            [vec![0, 1], vec![0, 1], vec![0, 1], vec![1], vec![0], vec![]]
        );
    }

    #[test]
    fn a_lanes_chaos_button_names_its_lane() {
        let profile = track(wired_track_json()).unwrap();
        assert_eq!(
            profile.chaos_button(Some(1)),
            Some(&TrackButton::chaos(main(), 4, Level::Low, Some(1)))
        );
        let written: serde_json::Value = serde_json::from_str(&profile.to_json()).unwrap();
        assert_eq!(written["buttons"][1]["lane"], 2, "counting from 1");
        // A lane may have more than one, e.g. one at each end of the
        // driver's stand.
        let mut two = wired_track_json();
        add_button(
            &mut two,
            json!({"device": "main", "input": 5, "active": "low", "action": "chaos", "lane": 2}),
        );
        let profile = track(two).unwrap();
        assert_eq!(
            profile
                .chaos_buttons()
                .filter(|button| button.lane == Some(1))
                .count(),
            2
        );
        // Only lanes the track has.
        for (lane, refused) in [
            (
                json!(3),
                Some("button 1: lane 3: the track has lanes 1 to 2"),
            ),
            (
                json!(0),
                Some("button 1: lane 0: the track has lanes 1 to 2"),
            ),
            (json!(-1), None),
            (json!(1.5), None),
            (json!(null), None),
        ] {
            let mut value = wired_track_json();
            value["buttons"][0]["lane"] = lane.clone();
            match refused {
                Some(message) => {
                    assert_eq!(track(value), Err(ProfileError::Invalid(message.into())))
                }
                None => assert!(matches!(track(value), Err(ProfileError::Json(_))), "{lane}"),
            }
        }
    }

    #[test]
    fn every_button_does_one_thing() {
        let mut value = wired_track_json();
        value["buttons"][0]
            .as_object_mut()
            .unwrap()
            .remove("action");
        assert!(matches!(track(value), Err(ProfileError::Json(_))));
        let mut value = wired_track_json();
        value["buttons"][0]["action"] = json!("pause");
        assert!(matches!(track(value), Err(ProfileError::Json(_))));
    }

    #[test]
    fn a_start_button_is_a_button_of_no_lane() {
        let start = || json!({"device": "main", "input": 9, "active": "low", "action": "start"});
        let mut value = wired_track_json();
        add_button(&mut value, start());
        assert_eq!(
            track(value.clone()).unwrap().buttons[2],
            TrackButton::start(main(), 9, Level::Low)
        );
        let mut switch = value.clone();
        switch["buttons"][2]["kind"] = json!("switch");
        assert_eq!(
            track(switch),
            Err(ProfileError::Invalid(
                "button 3: a start button is a button, not a switch".into()
            ))
        );
        let mut button = value.clone();
        button["buttons"][2]["kind"] = json!("button");
        assert!(track(button).is_ok());
        let mut lane = value;
        lane["buttons"][2]["lane"] = json!(1);
        assert_eq!(
            track(lane),
            Err(ProfileError::Invalid(
                "button 3: a start button belongs to no lane".into()
            ))
        );
    }

    #[test]
    fn a_ready_button_is_a_button_of_a_lane() {
        let ready =
            || json!({"device": "main", "input": 9, "active": "low", "action": "ready", "lane": 2});
        let mut value = wired_track_json();
        add_button(&mut value, ready());
        let profile = track(value.clone()).unwrap();
        assert_eq!(
            profile.buttons[2],
            TrackButton::ready(main(), 9, Level::Low, 1)
        );
        assert!(profile.buttons[2].is_ready());
        assert_eq!(profile.ready_buttons().count(), 1);
        assert_eq!(profile.chaos_buttons().count(), 2);
        assert_eq!(profile.start_buttons().count(), 0);
        assert!(profile.has_ready_button(1));
        assert!(!profile.has_ready_button(0));
        let written: serde_json::Value = serde_json::from_str(&profile.to_json()).unwrap();
        assert_eq!(written["buttons"][2], ready());
        assert_eq!(
            TrackProfile::from_json("home", &profile.to_json()),
            Ok(profile)
        );
        let mut switch = value.clone();
        switch["buttons"][2]["kind"] = json!("switch");
        assert_eq!(
            track(switch),
            Err(ProfileError::Invalid(
                "button 3: a ready button is a button, not a switch".into()
            ))
        );
        let mut no_lane = value.clone();
        no_lane["buttons"][2]
            .as_object_mut()
            .unwrap()
            .remove("lane");
        assert_eq!(
            track(no_lane),
            Err(ProfileError::Invalid(
                "button 3: a ready button belongs to a lane".into()
            ))
        );
        let mut other_lane = value.clone();
        other_lane["buttons"][2]["lane"] = json!(3);
        assert!(invalid(track(other_lane)));
        // Its input may be another button's too.
        let mut shared = value;
        shared["buttons"][2]["input"] = json!(3);
        assert!(track(shared).is_ok());
    }

    #[test]
    fn a_lane_may_have_several_ready_buttons() {
        let mut value = two_devices_json();
        add_button(
            &mut value,
            json!({"device": "main", "input": 9, "active": "low", "action": "ready", "lane": 1}),
        );
        add_button(
            &mut value,
            json!({"device": "relays", "input": 2, "active": "high", "action": "ready", "lane": 1}),
        );
        let profile = track(value).unwrap();
        let relays = DeviceId::new("relays").unwrap();
        assert_eq!(
            profile.ready_buttons().copied().collect::<Vec<_>>(),
            [
                TrackButton::ready(main(), 9, Level::Low, 0),
                TrackButton::ready(relays, 2, Level::High, 0),
            ]
        );
        assert!(profile.devices_in_use().contains(&relays));
    }

    #[test]
    fn a_key_is_no_ready_button() {
        let mut value = control_unit_track();
        add_button(
            &mut value,
            json!({"device": "cu", "key": "start", "action": "ready"}),
        );
        assert_eq!(
            track(value),
            Err(ProfileError::Invalid(
                "button 1: a key does chaos or start, not ready".into()
            ))
        );
        let mut on_the_due = control_unit_track();
        add_button(
            &mut on_the_due,
            json!({"device": "due", "input": 3, "active": "low", "action": "ready", "lane": 2}),
        );
        assert!(track(on_the_due).unwrap().has_ready_button(1));
    }

    #[test]
    fn reads_start_buttons_on_any_device_with_inputs() {
        let mut value = two_devices_json();
        assert_eq!(track(value.clone()).unwrap().start_buttons().count(), 0);
        add_button(
            &mut value,
            json!({"device": "main", "input": 9, "active": "low", "action": "start"}),
        );
        add_button(
            &mut value,
            json!({"device": "relays", "input": 2, "active": "high", "action": "start"}),
        );
        let profile = track(value).unwrap();
        let relays = DeviceId::new("relays").unwrap();
        assert_eq!(
            profile.start_buttons().copied().collect::<Vec<_>>(),
            [
                TrackButton::start(main(), 9, Level::Low),
                TrackButton::start(relays, 2, Level::High),
            ]
        );
        assert_eq!(profile.chaos_buttons().count(), 2);
        assert!(profile.devices_in_use().contains(&relays));
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn a_start_button_takes_any_input_of_a_device_with_inputs() {
        let start = |input: u8| json!({"device": "main", "input": input, "active": "low", "action": "start"});
        for (input, used) in [
            (1, "a sensor"),
            (3, "a chaos button"),
            (9, "a start button"),
        ] {
            let mut value = wired_track_json();
            add_button(&mut value, start(9));
            add_button(&mut value, start(input));
            assert!(track(value).is_ok(), "{used}");
        }
        let mut out_of_range = wired_track_json();
        add_button(&mut out_of_range, start(65));
        assert!(invalid(track(out_of_range)));
        let mut nowhere = wired_track_json();
        add_button(&mut nowhere, start(9));
        nowhere["buttons"][2]["device"] = json!("nowhere");
        assert!(invalid(track(nowhere)));
        // An LED start light has no inputs.
        let mut on_a_light = wired_track_json();
        add_device(
            &mut on_a_light,
            json!({"id": "light", "name": "Light", "on_failure": "warn",
                   "connection": {"kind": "adalight", "port": "/dev/ttyUSB1"},
                   "start_lights": [{"kind": "leds", "shape": {"kind": "strip", "leds": 5},
                                     "green": [1]}]}),
        );
        assert!(track(on_a_light.clone()).is_ok());
        add_button(&mut on_a_light, start(1));
        on_a_light["buttons"][2]["device"] = json!("light");
        assert_eq!(
            track(on_a_light),
            Err(ProfileError::Invalid(
                "button 3: device \"light\" has no inputs".to_owned()
            ))
        );
    }

    #[test]
    fn rejects_wiring_that_cannot_work() {
        // An output used twice.
        let mut lamp_on_a_relay = wired_track_json();
        lamp_on_a_relay["devices"][0]["start_lights"] =
            json!([{"kind": "outputs", "green": {"output": 1, "on": "high"}}]);
        assert!(invalid(track(lamp_on_a_relay)));

        // The Cockpit-XP controller has no input above 64 and no output above 16.
        let mut value = wired_track_json();
        value["lanes"][0]["sensor"]["input"] = json!(65);
        assert!(invalid(track(value)));
        let mut value = wired_track_json();
        value["lanes"][0]["power"]["output"] = json!(17);
        assert!(invalid(track(value)));
    }

    #[test]
    fn lanes_may_share_a_power_relay() {
        let mut value = wired_track_json();
        value["lanes"][1]["power"]["output"] = json!(1);
        let profile = track(value.clone()).unwrap();
        assert_eq!(profile.lanes[0].power, profile.lanes[1].power);
        assert_eq!(profile.relay_lanes(1), [0, 1]);
        assert!(profile.shares_relay(0));
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));

        // Also on a device other than the main one.
        let mut relays = two_devices_json();
        for lane in 0..2 {
            relays["lanes"][lane]["power"] = json!({"device": "relays", "output": 3, "on": "low"});
        }
        assert!(track(relays).is_ok());

        // One relay switches on at one level.
        let mut levels = value.clone();
        levels["lanes"][1]["power"]["on"] = json!("low");
        assert_eq!(
            track(levels),
            Err(ProfileError::Invalid(
                "lane 2: power: lanes sharing output 1 of device \"main\" must switch it on \
                 at the same level"
                    .into()
            ))
        );
        // A shared relay is still no lamp.
        let mut lamp = value.clone();
        lamp["devices"][0]["start_lights"] =
            json!([{"kind": "outputs", "green": {"output": 1, "on": "high"}}]);
        assert_eq!(
            track(lamp),
            Err(ProfileError::Invalid(
                "output 1 of device \"main\" is used twice".into()
            ))
        );
    }

    #[test]
    fn an_input_may_serve_several_purposes() {
        let pin =
            |input: u8, active: &str| json!({"device": "main", "input": input, "active": active});
        let mut value = wired_track_json();
        // Start/finish is the exit of the refuel zone and a timing point.
        value["lanes"][0]["refuel"] =
            json!({"kind": "zone", "entry": pin(9, "low"), "exit": pin(1, "low")});
        value["lanes"][0]["timing_points"] = json!([{"sensor": pin(1, "low")}]);
        // Another lane's sensor, a speed trap and a button, one of them
        // active at the other level.
        value["lanes"][1]["sensor"]["input"] = json!(1);
        value["lanes"][1]["speed_trap"] = json!({"kind": "sensors", "entry": pin(9, "high"),
            "exit": pin(1, "low"), "distance_cm": 30});
        value["buttons"][1]["input"] = json!(1);
        let profile = track(value.clone()).unwrap();
        let LaneRefuel::Zone { exit, .. } = profile.lanes[0].refuel else {
            panic!("a zone");
        };
        assert_eq!(exit.unwrap().input, 1);
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
        // Still each in the range of its device.
        value["lanes"][0]["refuel"]["exit"]["input"] = json!(65);
        assert!(invalid(track(value)));
    }

    #[test]
    fn a_shared_input_of_the_raspberry_pi_is_still_no_output() {
        let mut value = wired_track_json();
        value["devices"][0]["connection"] = json!({"kind": "rpi_gpio"});
        for (lane, pin) in [(0, 17), (1, 17)] {
            value["lanes"][lane]["sensor"]["input"] = json!(pin);
        }
        value["lanes"][0]["power"]["output"] = json!(22);
        value["lanes"][1]["power"]["output"] = json!(23);
        for (button, pin) in [(0, 17), (1, 24)] {
            value["buttons"][button]["input"] = json!(pin);
        }
        assert!(track(value.clone()).is_ok());
        value["lanes"][1]["power"]["output"] = json!(17);
        assert_eq!(
            track(value),
            Err(ProfileError::Invalid(
                "pin 17 of device \"main\" is used as an input and an output".into()
            ))
        );
    }

    #[test]
    fn only_a_device_that_pauses_the_race_switches_lane_power() {
        let mut warns = two_devices_json();
        warns["devices"][1]["on_failure"] = json!("warn");
        warns["lanes"][1]["power"]["device"] = json!("relays");
        assert_eq!(
            track(warns.clone()),
            Err(ProfileError::Invalid(
                "device \"relays\" switches lane power and must pause the race when it fails \
                 (on_failure: pause)"
                    .into()
            ))
        );
        let mut pauses = warns.clone();
        pauses["devices"][1]["on_failure"] = json!("pause");
        assert!(track(pauses).is_ok());
        // Without relays it may only warn.
        let mut chaos_only = two_devices_json();
        chaos_only["devices"][1]["on_failure"] = json!("warn");
        chaos_only["buttons"][0]["device"] = json!("relays");
        assert!(track(chaos_only).is_ok());
        // The main device's failure pauses the race whatever it says.
        let mut main_warns = wired_track_json();
        main_warns["devices"][0]["on_failure"] = json!("warn");
        assert!(track(main_warns).is_ok());
    }

    #[test]
    fn every_pin_names_a_device_of_the_track() {
        for (path, pin) in [
            (
                "sensor",
                json!({"device": "nowhere", "input": 9, "active": "low"}),
            ),
            (
                "power",
                json!({"device": "nowhere", "output": 9, "on": "low"}),
            ),
        ] {
            let mut value = two_devices_json();
            value["lanes"][0][path] = pin;
            assert_eq!(
                track(value),
                Err(ProfileError::Invalid(format!(
                    "lane 1{}: there is no device \"nowhere\"",
                    if path == "power" { ": power" } else { "" }
                )))
            );
        }
        let mut chaos = two_devices_json();
        chaos["buttons"][1]["device"] = json!("nowhere");
        assert_eq!(
            track(chaos),
            Err(ProfileError::Invalid(
                "button 2: there is no device \"nowhere\"".into()
            ))
        );
        let mut refuel = two_devices_json();
        refuel["lanes"][0]["refuel"] = json!({"kind": "sensor",
            "sensor": {"device": "nowhere", "input": 9, "active": "low"}});
        assert!(invalid(track(refuel)));
        // Every pin names one.
        let mut unnamed = two_devices_json();
        unnamed["lanes"][0]["sensor"] = json!({"input": 9, "active": "low"});
        assert!(matches!(track(unnamed), Err(ProfileError::Json(_))));
    }

    #[test]
    fn every_pin_lies_within_its_devices_range() {
        // The Arduino Due has no input above 64 and no output above 16;
        // the OSRP device beside it has up to 128 of each.
        let mut value = two_devices_json();
        value["lanes"][0]["sensor"] = json!({"device": "relays", "input": 128, "active": "low"});
        value["lanes"][0]["power"] = json!({"device": "relays", "output": 128, "on": "high"});
        assert!(track(value.clone()).is_ok());
        value["lanes"][0]["sensor"]["device"] = json!("main");
        assert_eq!(
            track(value.clone()),
            Err(ProfileError::Invalid(
                "lane 1: inputs of device \"main\" are 1 to 64".into()
            ))
        );
        value["lanes"][0]["sensor"]["input"] = json!(9);
        value["lanes"][0]["power"]["device"] = json!("main");
        assert_eq!(
            track(value),
            Err(ProfileError::Invalid(
                "lane 1: power: outputs of device \"main\" are 1 to 16".into()
            ))
        );
        // Lamps of a start light are in their own device's range.
        let mut lamps = two_devices_json();
        lamps["devices"][1]["start_lights"] =
            json!([{"kind": "outputs", "green": {"output": 100, "on": "high"}}]);
        assert!(track(lamps.clone()).is_ok());
        lamps["devices"][0]["start_lights"] = lamps["devices"][1]["start_lights"].clone();
        assert!(invalid(track(lamps)));
    }

    #[test]
    fn each_output_of_a_device_is_used_once() {
        // The same number on two devices is fine.
        let mut value = two_devices_json();
        add_button(
            &mut value,
            json!({"device": "relays", "input": 1, "active": "low", "action": "chaos"}),
        );
        value["devices"][1]["start_lights"] =
            json!([{"kind": "outputs", "green": {"output": 1, "on": "high"}}]);
        assert!(track(value.clone()).is_ok());
        // An input also twice on one, an output not.
        value["buttons"][2]["device"] = json!("main");
        assert!(track(value).is_ok());
        let mut lamp = two_devices_json();
        lamp["lanes"][0]["power"]["device"] = json!("relays");
        lamp["devices"][1]["start_lights"] =
            json!([{"kind": "outputs", "green": {"output": 1, "on": "high"}}]);
        assert_eq!(
            track(lamp),
            Err(ProfileError::Invalid(
                "output 1 of device \"relays\" is used twice".into()
            ))
        );
    }

    #[test]
    fn a_speed_trap_and_a_refuel_zone_have_their_sensors_on_one_device() {
        let pin =
            |device: &str, input: u8| json!({"device": device, "input": input, "active": "low"});
        let mut value = two_devices_json();
        value["lanes"][0]["speed_trap"] = json!({"kind": "sensors", "entry": pin("relays", 5), "exit": pin("relays", 6), "distance_cm": 50});
        value["lanes"][1]["refuel"] =
            json!({"kind": "zone", "entry": pin("relays", 7), "exit": pin("relays", 8)});
        // Each pair on a device other than the main one is fine.
        assert!(track(value.clone()).is_ok());

        let mut trap = value.clone();
        trap["lanes"][0]["speed_trap"]["exit"] = pin("main", 20);
        assert_eq!(
            track(trap),
            Err(ProfileError::Invalid(
                "lane 1: speed_trap: entry and exit must be on one device".into()
            ))
        );
        let mut zone = value;
        zone["lanes"][1]["refuel"]["entry"] = pin("main", 20);
        assert_eq!(
            track(zone),
            Err(ProfileError::Invalid(
                "lane 2: refuel: entry and exit must be on one device".into()
            ))
        );
    }

    #[test]
    fn the_main_device_decides_whether_sensors_are_needed() {
        // A real main device needs a sensor on every lane, wherever it is.
        let mut value = no_sensor_json();
        value["lanes"][1]["sensor"] = json!({"device": "relays", "input": 2, "active": "low"});
        add_device(
            &mut value,
            json!({"id": "relays", "name": "Relays", "connection": {"kind": "simulator"}}),
        );
        assert!(track(value.clone()).is_ok());
        value["lanes"][1].as_object_mut().unwrap().remove("sensor");
        assert_eq!(
            track(value.clone()),
            Err(ProfileError::Invalid(
                "lane 2: needs a sensor, as the main device is not the simulator".into()
            ))
        );
        // With the simulator as the main device none is, even beside a
        // real device.
        value["devices"][0]["main"] = json!(false);
        value["devices"][1]["main"] = json!(true);
        assert!(track(value).is_ok());
    }

    #[test]
    fn the_simulator_runs_only_as_many_lanes_as_it_has() {
        let simulator = json!({"kind": "simulator"});
        assert!(track(track_with_lanes(SIMULATOR_LANES, simulator.clone())).is_ok());
        let refused = Err(ProfileError::Invalid(format!(
            "the simulator has at most {SIMULATOR_LANES} lanes, not {}",
            SIMULATOR_LANES + 1
        )));
        assert_eq!(
            track(track_with_lanes(SIMULATOR_LANES + 1, simulator.clone())),
            refused
        );
        // Whatever the other devices are, as long as it is the main one.
        let mut with_relays = track_with_lanes(SIMULATOR_LANES + 1, simulator.clone());
        add_device(
            &mut with_relays,
            json!({"id": "relays", "name": "Relays",
                   "connection": {"kind": "osrp_tcp", "host": "relays.local"}}),
        );
        assert_eq!(track(with_relays.clone()), refused);
        // A real main device runs more, even with the simulator beside it.
        with_relays["devices"][0]["main"] = json!(false);
        with_relays["devices"][1]["main"] = json!(true);
        assert!(track(with_relays).is_ok());
    }

    /// `two_devices_json` with a Bepfe-Impulselektronik, `box`, that times
    /// and switches both lanes.
    fn bepfe_track() -> serde_json::Value {
        let mut value = two_devices_json();
        add_device(
            &mut value,
            json!({"id": "box", "name": "Box", "connection": {"kind": "bepfe", "port": "COM3"}}),
        );
        for lane in 0..2 {
            value["lanes"][lane]["sensor"]["device"] = json!("box");
            value["lanes"][lane]["power"]["device"] = json!("box");
        }
        value
    }

    #[test]
    fn a_bepfe_box_times_lanes_but_has_no_refuel_sensors_and_buttons() {
        let pin = |input: u8| json!({"device": "box", "input": input, "active": "low"});
        let mut value = bepfe_track();
        value["lanes"][0]["timing_points"] = json!([{"sensor": pin(3)}]);
        value["lanes"][0]["speed_trap"] =
            json!({"kind": "sensors", "entry": pin(4), "exit": pin(5), "distance_cm": 10});
        value["lanes"][0]["refuel"] = json!({"kind": "zone", "entry": pin(6), "exit": pin(7)});
        assert!(track(value.clone()).is_ok());
        let refused = |value: serde_json::Value| {
            let Err(crate::profile::ProfileError::Invalid(why)) = track(value) else {
                panic!("it was taken");
            };
            assert!(why.contains("Bepfe-Impulselektronik"), "{why}");
        };
        let mut sensor = value.clone();
        sensor["lanes"][1]["refuel"] = json!({"kind": "sensor", "sensor": pin(8)});
        refused(sensor);
        for button in [
            json!({"action": "chaos"}),
            json!({"action": "chaos", "lane": 1}),
            json!({"action": "chaos", "kind": "switch"}),
            json!({"action": "start"}),
            json!({"action": "ready", "lane": 1}),
        ] {
            let mut wired = pin(8);
            wired
                .as_object_mut()
                .unwrap()
                .extend(button.as_object().unwrap().clone());
            let mut value = value.clone();
            add_button(&mut value, wired);
            refused(value);
        }
    }

    #[test]
    fn levels_on_a_bepfe_box_have_no_meaning() {
        let mut value = bepfe_track();
        // Both lanes on one relay, at different levels in the file.
        value["lanes"][1]["power"] = json!({"device": "box", "output": 1, "on": "low"});
        value["lanes"][0]["timing_points"] =
            json!([{"sensor": {"device": "box", "input": 3, "active": "low"}}]);
        let profile = track(value).unwrap();
        for lane in &profile.lanes {
            assert_eq!(lane.sensor.unwrap().active, Level::High);
            assert_eq!(lane.power.unwrap().on, Level::High);
        }
        let point = profile.lanes[0].timing_points[0].sensor.unwrap();
        assert_eq!(point.active, Level::High);
        // Those on other devices stay.
        assert_eq!(profile.buttons[0].active, Level::Low);
        assert_eq!(
            TrackProfile::from_json("home", &profile.to_json()),
            Ok(profile)
        );
    }
}
