//! Pins: inputs, outputs and chaos inputs of the devices, the track power
//! of relays several lanes share, and the check of a track's wiring.

use super::controller::{ControllerChoice, SIMULATOR_LANES};
use super::devices::{DeviceId, DeviceProfile, OnFailure};
use super::lanes::{LaneProfile, LaneRefuel, SpeedTrap};
use super::{ProfileError, invalid};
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

/// A chaos input: the device and its input, its active level and whether
/// it is a button or a switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChaosInput {
    /// The device the input is on.
    pub device: DeviceId,
    /// Counting from 1.
    pub input: u8,
    pub active: Level,
    /// Missing: a button.
    #[serde(default, skip_serializing_if = "ChaosKind::is_button")]
    pub kind: ChaosKind,
}

impl ChaosInput {
    /// A button on `input` of `device`.
    pub fn button(device: DeviceId, input: u8, active: Level) -> ChaosInput {
        ChaosInput {
            device,
            input,
            active,
            kind: ChaosKind::Button,
        }
    }

    pub fn pin(&self) -> InputPin {
        InputPin {
            device: self.device,
            input: self.input,
            active: self.active,
        }
    }
}

/// How a chaos input stops the race and lets it go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChaosKind {
    /// Pressing it pauses what runs; race control resumes.
    #[default]
    Button,
    /// Switching it on pauses what runs; switching it off again resumes,
    /// once no switch is on any more. Race control cannot start or resume
    /// while one is on.
    Switch,
}

impl ChaosKind {
    fn is_button(&self) -> bool {
        *self == ChaosKind::Button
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

/// Checks that every input and output is on a device of the track, in that
/// device's range and used once (only lanes may share a power relay, one
/// switched on at the same level for all of them), and that a main device other than the
/// simulator has a sensor on every lane and the inputs of every refuel
/// point, timing point and speed trap, and that only devices that pause
/// the race when they fail switch lane power.
pub(super) fn check_wiring(
    lanes: &[LaneProfile],
    chaos_buttons: &[ChaosInput],
    start_buttons: &[InputPin],
    devices: &[DeviceProfile],
) -> Result<(), ProfileError> {
    let main = devices
        .iter()
        .find(|device| device.main)
        .expect("checked before");
    let real = main.connection.is_hardware();
    if !real && lanes.len() > SIMULATOR_LANES {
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
        if inputs.contains(&(pin.device, pin.input)) {
            return Err(invalid(format!(
                "input {} of device \"{}\" is used twice",
                pin.input, pin.device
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
    for (index, lane) in lanes.iter().enumerate() {
        let number = index + 1;
        if lane.sensor.is_none() && real {
            return Err(invalid(format!(
                "lane {number}: needs a sensor, as the main device is not the simulator"
            )));
        }
        let chaos = lane.chaos_button.map(|button| button.pin());
        for pin in [lane.sensor, chaos].into_iter().flatten() {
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
    for button in chaos_buttons {
        use_input(button.pin(), "chaos_buttons")?;
    }
    for button in start_buttons {
        use_input(*button, "start_buttons")?;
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::profile::TrackProfile;
    use crate::profile::test_support::{
        add_device, invalid, main, no_sensor_json, track, track_with_lanes, two_devices_json,
        wired_track_json,
    };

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
            ControllerChoice::LegacyDue {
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
            lane.chaos_button,
            Some(ChaosInput::button(main(), 4, Level::Low))
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn chaos_inputs_are_buttons_or_switches() {
        let mut value = wired_track_json();
        value["lanes"][0]["chaos_button"]["kind"] = json!("switch");
        value["chaos_buttons"] =
            json!([{"device": "main", "input": 7, "active": "low", "kind": "button"}]);
        let profile = track(value.clone()).unwrap();
        assert_eq!(
            profile.lanes[0].chaos_button.unwrap().kind,
            ChaosKind::Switch
        );
        assert_eq!(
            profile.lanes[1].chaos_button.unwrap().kind,
            ChaosKind::Button
        );
        assert_eq!(profile.chaos_buttons[0].kind, ChaosKind::Button);
        let written = profile.to_json();
        assert!(written.contains("\"switch\""));
        assert!(!written.contains("\"button\""), "a button is the default");
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
        value["lanes"][0]["chaos_button"]["kind"] = json!("lever");
        assert!(track(value).is_err());
    }

    #[test]
    fn reads_chaos_buttons_without_a_lane() {
        let mut value = wired_track_json();
        for lane in 0..2 {
            value["lanes"][lane]
                .as_object_mut()
                .unwrap()
                .remove("chaos_button");
        }
        assert_eq!(track(value.clone()).unwrap().chaos_buttons, []);
        value["chaos_buttons"] = json!([{"device": "main", "input": 5, "active": "low"}, {"device": "main", "input": 6, "active": "high"}]);
        let profile = track(value).unwrap();
        assert_eq!(
            profile.chaos_buttons,
            [
                ChaosInput::button(main(), 5, Level::Low),
                ChaosInput::button(main(), 6, Level::High)
            ]
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));

        // Their inputs are not shared with the lanes' either.
        let mut shared = wired_track_json();
        shared["chaos_buttons"] = json!([{"device": "main", "input": 1, "active": "low"}]);
        assert!(invalid(track(shared)));
        let mut out_of_range = wired_track_json();
        out_of_range["chaos_buttons"] = json!([{"device": "main", "input": 65, "active": "low"}]);
        assert!(invalid(track(out_of_range)));
    }

    #[test]
    fn reads_start_buttons_on_any_device_with_inputs() {
        let mut value = two_devices_json();
        assert_eq!(track(value.clone()).unwrap().start_buttons, []);
        value["start_buttons"] = json!([
            {"device": "main", "input": 9, "active": "low"},
            {"device": "relays", "input": 2, "active": "high"},
        ]);
        let profile = track(value).unwrap();
        let relays = DeviceId::new("relays").unwrap();
        assert_eq!(
            profile.start_buttons,
            [
                InputPin {
                    device: main(),
                    input: 9,
                    active: Level::Low
                },
                InputPin {
                    device: relays,
                    input: 2,
                    active: Level::High
                },
            ]
        );
        assert!(profile.devices_in_use().contains(&relays));
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn a_start_button_takes_an_input_of_its_own() {
        for (input, used) in [
            (1, "a sensor"),
            (3, "a chaos button"),
            (9, "a start button"),
        ] {
            let mut value = wired_track_json();
            value["start_buttons"] = json!([
                {"device": "main", "input": 9, "active": "low"},
                {"device": "main", "input": input, "active": "low"},
            ]);
            assert_eq!(
                track(value),
                Err(ProfileError::Invalid(format!(
                    "input {input} of device \"main\" is used twice"
                ))),
                "{used}"
            );
        }
        let mut out_of_range = wired_track_json();
        out_of_range["start_buttons"] = json!([{"device": "main", "input": 65, "active": "low"}]);
        assert!(invalid(track(out_of_range)));
        let mut nowhere = wired_track_json();
        nowhere["start_buttons"] = json!([{"device": "nowhere", "input": 9, "active": "low"}]);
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
        on_a_light["start_buttons"] = json!([{"device": "light", "input": 1, "active": "low"}]);
        assert_eq!(
            track(on_a_light),
            Err(ProfileError::Invalid(
                "start_buttons: device \"light\" has no inputs".to_owned()
            ))
        );
    }

    #[test]
    fn rejects_wiring_that_cannot_work() {
        // An input or output used twice.
        let mut shared_input = wired_track_json();
        shared_input["lanes"][1]["chaos_button"]["input"] = json!(1);
        assert!(invalid(track(shared_input)));
        let mut lamp_on_a_relay = wired_track_json();
        lamp_on_a_relay["devices"][0]["start_lights"] =
            json!([{"kind": "outputs", "green": {"output": 1, "on": "high"}}]);
        assert!(invalid(track(lamp_on_a_relay)));

        // The legacy controller has no input above 64 and no output above 16.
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
        // Inputs are never shared.
        let mut input = value;
        input["lanes"][1]["sensor"]["input"] = json!(1);
        assert_eq!(
            track(input),
            Err(ProfileError::Invalid(
                "input 1 of device \"main\" is used twice".into()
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
        chaos_only["chaos_buttons"] = json!([{"device": "relays", "input": 1, "active": "low"}]);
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
            (
                "chaos_button",
                json!({"device": "nowhere", "input": 9, "active": "low"}),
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
        chaos["chaos_buttons"] = json!([{"device": "nowhere", "input": 9, "active": "low"}]);
        assert!(invalid(track(chaos)));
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
    fn each_pin_of_a_device_is_used_once() {
        // The same number on two devices is fine.
        let mut value = two_devices_json();
        value["chaos_buttons"] = json!([{"device": "relays", "input": 1, "active": "low"}]);
        value["devices"][1]["start_lights"] =
            json!([{"kind": "outputs", "green": {"output": 1, "on": "high"}}]);
        assert!(track(value.clone()).is_ok());
        // Twice on one is not.
        value["chaos_buttons"][0]["device"] = json!("main");
        assert_eq!(
            track(value),
            Err(ProfileError::Invalid(
                "input 1 of device \"main\" is used twice".into()
            ))
        );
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
}
