//! Helpers shared by the tests of the profile modules.

use serde_json::{Value, json};
use std::fmt;

use crate::profile::{
    DeviceId, InputPin, LampOutput, Level, ProfileError, RaceProfile, TrackProfile,
};

pub(super) fn track_json() -> Value {
    json!({
        "format": "slotpilot.track",
        "version": 2,
        "name": "Home track",
        "grid": "past_line",
        "devices": [
            {"id": "main", "name": "Main", "main": true, "connection": {"kind": "simulator"}},
        ],
        "lanes": [
            {"name": "Left", "color": "#3b82f6", "min_lap_s": 1.5},
            {"color": "#EF4444", "min_lap_s": 2},
        ],
    })
}

/// The id of the main device of `track_json`.
pub(super) fn main() -> DeviceId {
    DeviceId::new("main").unwrap()
}

pub(super) fn race_json() -> Value {
    json!({
        "format": "slotpilot.race",
        "version": 1,
        "name": "Short lap race",
        "mode": {"kind": "laps", "laps": 10},
        "finish": "after_leader",
        "pause": {"running_lap": "restart", "race_clock": "stops"},
    })
}

pub(super) fn track(value: Value) -> Result<TrackProfile, ProfileError> {
    TrackProfile::from_json("home", &value.to_string())
}

pub(super) fn race(value: Value) -> Result<RaceProfile, ProfileError> {
    RaceProfile::from_json("short", &value.to_string())
}

pub(super) fn invalid(result: Result<impl fmt::Debug, ProfileError>) -> bool {
    matches!(result, Err(ProfileError::Invalid(_)))
}

/// `track_json` wired to the Cockpit-XP controller: sensors on inputs 1
/// and 2, power relays on outputs 1 and 2, the chaos buttons of lanes 1
/// and 2 on inputs 3 and 4 (buttons 1 and 2).
pub(super) fn wired_track_json() -> Value {
    let mut value = track_json();
    value["devices"][0]["connection"] =
        json!({"kind": "cockpitxp_arduino_due", "port": "/dev/ttyACM0"});
    for lane in 0..2 {
        value["lanes"][lane]["sensor"] =
            json!({"device": "main", "input": lane + 1, "active": "low"});
        value["lanes"][lane]["power"] = json!({"device": "main", "output": lane + 1, "on": "high"});
        add_button(
            &mut value,
            json!({"device": "main", "input": lane + 3, "active": "low", "action": "chaos",
                   "lane": lane + 1}),
        );
    }
    value
}

/// Adds `button` after the track's other buttons.
pub(super) fn add_button(track: &mut Value, button: Value) {
    match track["buttons"].as_array_mut() {
        Some(buttons) => buttons.push(button),
        None => track["buttons"] = json!([button]),
    }
}

pub(super) fn lamp(output: u8) -> LampOutput {
    LampOutput {
        output,
        on: Level::High,
    }
}

pub(super) fn no_sensor_json() -> Value {
    let mut value = wired_track_json();
    value["lanes"][1].as_object_mut().unwrap().remove("sensor");
    value
}

/// `count` lanes, each with a sensor of its own, on `controller`.
pub(super) fn track_with_lanes(count: usize, controller: Value) -> Value {
    let mut value = track_json();
    value["lanes"] = (1..=count)
        .map(|input| {
            json!({"color": "#3b82f6", "min_lap_s": 1, "sensor": {"device": "main", "input": input, "active": "low"}})
        })
        .collect();
    value["devices"][0]["connection"] = controller;
    value
}

pub(super) fn add_device(track: &mut Value, device: Value) {
    track["devices"].as_array_mut().unwrap().push(device);
}

/// `wired_track_json` with a second device, `relays`, an OSRP device
/// on the network that is not the main one.
pub(super) fn two_devices_json() -> Value {
    let mut value = wired_track_json();
    add_device(
        &mut value,
        json!({"id": "relays", "name": "Relays",
               "connection": {"kind": "osrp_tcp", "host": "relays.local"}}),
    );
    value
}

pub(super) fn pin(input: u8) -> InputPin {
    InputPin {
        device: main(),
        input,
        active: Level::Low,
    }
}
