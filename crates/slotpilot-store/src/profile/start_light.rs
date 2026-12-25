//! The start lights on a device: lamps on its outputs, or a start light of
//! addressable LEDs.

use super::wiring::Level;
use super::{is_true, yes};
use serde::{Deserialize, Serialize};
use slotpilot_core::LightType;

/// The most start lights all devices of a track profile have together.
pub const MAX_START_LIGHTS: usize = 16;

/// The most red lights a start light has: those of the countdown.
pub const MAX_RED_LIGHTS: usize = slotpilot_core::start_lights::RED_LIGHTS as usize;
/// The most ambers a drag tree has.
pub const MAX_AMBERS: usize = slotpilot_core::start_lights::DRAG_AMBERS as usize;

/// The most LEDs an LED start light has: a matrix of 32 × 32. At the
/// usual speed a picture of it then takes a quarter of a second.
pub const MAX_LEDS: u16 = 1024;

/// How bright an LED start light is unless it says otherwise, in percent:
/// half, as many LEDs at full brightness take more than a USB port gives.
pub const LED_BRIGHTNESS: u8 = 50;

/// A start light, switched in step with the start lights on screen. Its
/// [`LightType`] decides which lamps it may have (checked by the parser): a
/// five-light start light up to [`MAX_RED_LIGHTS`] reds and a yellow, a
/// traffic light one red and a yellow, a drag tree one red and up to
/// [`MAX_AMBERS`] ambers but no yellow; each may have a green.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartLight {
    /// Lamps on the outputs of the device it belongs to, each optional
    /// (at least one is there). With fewer than five reds, red light `n`
    /// comes on with the `n`-th red of the countdown and all go out at the
    /// start.
    Outputs {
        light_type: LightType,
        /// Up to [`MAX_RED_LIGHTS`], in the order they come on.
        red: Vec<LampOutput>,
        /// On for a few seconds after the start.
        green: Option<LampOutput>,
        /// On during a pause.
        yellow: Option<LampOutput>,
        /// A drag tree's ambers, from the top.
        ambers: Vec<LampOutput>,
        /// Whether yellow flashes rather than staying on.
        yellow_blinks: bool,
    },
    /// LEDs behind an LED light controller
    /// ([`ControllerChoice::Adalight`](super::ControllerChoice::Adalight)),
    /// which has exactly one such light and nothing else.
    Leds(LedLight),
}

/// A start light of addressable LEDs. A lamp is the cells that show it,
/// numbered from 1 as seen from the front: row by row from the top left (a
/// strip is one row from its start). A cell may belong to several lamps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedLight {
    /// Which lamps it may have, as for [`StartLight`].
    pub light_type: LightType,
    pub shape: LedShape,
    /// The cells of each red light, up to [`MAX_RED_LIGHTS`], in the order
    /// they come on.
    pub red: Vec<Vec<u16>>,
    pub green: Vec<u16>,
    pub yellow: Vec<u16>,
    /// The cells of a drag tree's ambers, from the top.
    pub ambers: Vec<Vec<u16>>,
    /// Whether yellow flashes rather than staying on.
    pub yellow_blinks: bool,
    /// In percent, 1 to 100.
    pub brightness: u8,
}

/// How the LEDs are laid out and wired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LedShape {
    /// LEDs in a line.
    Strip { leds: u16 },
    /// Rows of LEDs wired one after the other.
    Matrix {
        rows: u16,
        columns: u16,
        /// Where the first LED is, seen from the front; the rows follow
        /// each other from there.
        start: Corner,
        /// Every other row runs the other way, else all the same way.
        zigzag: bool,
    },
}

/// A corner of a matrix, seen from the front.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl LedShape {
    /// How many LEDs it has.
    pub fn count(self) -> usize {
        match self {
            LedShape::Strip { leds } => usize::from(leds),
            LedShape::Matrix { rows, columns, .. } => usize::from(rows) * usize::from(columns),
        }
    }

    /// The cell of every LED, counting from 1, in the order they are wired.
    pub fn wired_cells(self) -> Vec<u16> {
        match self {
            LedShape::Strip { leds } => (1..=leds).collect(),
            LedShape::Matrix {
                rows,
                columns,
                start,
                zigzag,
            } => {
                let up = matches!(start, Corner::BottomLeft | Corner::BottomRight);
                let left = matches!(start, Corner::TopRight | Corner::BottomRight);
                (0..rows)
                    .flat_map(|line| {
                        let row = if up { rows - 1 - line } else { line };
                        let leftwards = left != (zigzag && line % 2 == 1);
                        (0..columns).map(move |step| {
                            let column = if leftwards { columns - 1 - step } else { step };
                            row * columns + column + 1
                        })
                    })
                    .collect()
            }
        }
    }
}

impl LedLight {
    /// Checks its size, its lamps' cells and its brightness.
    pub(super) fn check(&self) -> Result<(), String> {
        let count = self.shape.count();
        if count == 0 || count > usize::from(MAX_LEDS) {
            return Err(format!("has 1 to {MAX_LEDS} LEDs, not {count}"));
        }
        if !(1..=100).contains(&self.brightness) {
            return Err("brightness must be 1 to 100".into());
        }
        check_lamps(
            self.light_type,
            self.red.len(),
            !self.yellow.is_empty(),
            self.ambers.len(),
        )?;
        let lamps = || {
            self.red
                .iter()
                .chain([&self.green, &self.yellow])
                .chain(&self.ambers)
        };
        for lamp in lamps() {
            let mut seen = vec![false; count];
            for &cell in lamp {
                let Some(seen) = usize::from(cell)
                    .checked_sub(1)
                    .and_then(|index| seen.get_mut(index))
                else {
                    return Err(format!("has LEDs 1 to {count}, not {cell}"));
                };
                if std::mem::replace(seen, true) {
                    return Err(format!("names LED {cell} twice in one lamp"));
                }
            }
        }
        if lamps().all(Vec::is_empty) {
            return Err("needs at least one light".into());
        }
        Ok(())
    }
}

/// Checks that a start light of `light_type` may have `red` red lights,
/// a yellow one if `yellow`, and `ambers` ambers; the message says what it
/// has wrong, following "start light n".
pub(super) fn check_lamps(
    light_type: LightType,
    red: usize,
    yellow: bool,
    ambers: usize,
) -> Result<(), String> {
    let name = match light_type {
        LightType::F1 => {
            if red > MAX_RED_LIGHTS {
                return Err(format!("has at most {MAX_RED_LIGHTS} red lights"));
            }
            None
        }
        LightType::TrafficLight => Some("a traffic light"),
        LightType::DragTree => Some("a drag tree"),
    };
    if let Some(name) = name
        && red > 1
    {
        return Err(format!("is {name}, which has at most 1 red light"));
    }
    if light_type != LightType::DragTree {
        if ambers > 0 {
            return Err("has ambers, which only a drag tree has".into());
        }
        return Ok(());
    }
    if ambers > MAX_AMBERS {
        return Err(format!(
            "is a drag tree, which has at most {MAX_AMBERS} ambers"
        ));
    }
    if yellow {
        return Err("is a drag tree, which has ambers instead of a yellow light".into());
    }
    Ok(())
}

impl StartLight {
    /// Its type, which decides the lamps it may have.
    pub fn light_type(&self) -> LightType {
        match self {
            StartLight::Outputs { light_type, .. } => *light_type,
            StartLight::Leds(light) => light.light_type,
        }
    }

    /// Whether yellow flashes rather than staying on.
    pub fn yellow_blinks(&self) -> bool {
        match self {
            StartLight::Outputs { yellow_blinks, .. } => *yellow_blinks,
            StartLight::Leds(light) => light.yellow_blinks,
        }
    }

    /// Its outputs, each with what it is for in messages.
    pub(super) fn outputs(&self) -> Vec<(&'static str, LampOutput)> {
        match self {
            StartLight::Outputs {
                red,
                green,
                yellow,
                ambers,
                ..
            } => red
                .iter()
                .map(|lamp| ("red start light", *lamp))
                .chain(green.map(|lamp| ("green start light", lamp)))
                .chain(yellow.map(|lamp| ("yellow start light", lamp)))
                .chain(ambers.iter().map(|lamp| ("amber start light", *lamp)))
                .collect(),
            StartLight::Leds(_) => Vec::new(),
        }
    }
}

/// An output of the device a start light belongs to, and the level that
/// switches its lamp on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LampOutput {
    /// Counting from 1.
    pub output: u8,
    pub on: Level,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum StartLightFile {
    Outputs {
        /// Missing: a five-light start light, so files from before the types
        /// are written as they were.
        #[serde(rename = "type", default, skip_serializing_if = "LightTypeFile::is_f1")]
        light_type: LightTypeFile,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        red: Vec<LampOutput>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        green: Option<LampOutput>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        yellow: Option<LampOutput>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ambers: Vec<LampOutput>,
        /// Missing: it blinks.
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        yellow_blinks: bool,
    },
    Leds {
        /// Missing: a five-light start light.
        #[serde(rename = "type", default, skip_serializing_if = "LightTypeFile::is_f1")]
        light_type: LightTypeFile,
        shape: LedShape,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        red: Vec<Vec<u16>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        green: Vec<u16>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        yellow: Vec<u16>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ambers: Vec<Vec<u16>>,
        /// Missing: it blinks.
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        yellow_blinks: bool,
        /// Missing: [`LED_BRIGHTNESS`].
        #[serde(default = "led_brightness")]
        brightness: u8,
    },
}

fn led_brightness() -> u8 {
    LED_BRIGHTNESS
}

/// [`LightType`] in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum LightTypeFile {
    #[default]
    F1,
    TrafficLight,
    DragTree,
}

impl LightTypeFile {
    fn is_f1(&self) -> bool {
        *self == LightTypeFile::F1
    }

    fn of(light_type: LightType) -> LightTypeFile {
        match light_type {
            LightType::F1 => LightTypeFile::F1,
            LightType::TrafficLight => LightTypeFile::TrafficLight,
            LightType::DragTree => LightTypeFile::DragTree,
        }
    }

    fn light_type(self) -> LightType {
        match self {
            LightTypeFile::F1 => LightType::F1,
            LightTypeFile::TrafficLight => LightType::TrafficLight,
            LightTypeFile::DragTree => LightType::DragTree,
        }
    }
}

impl StartLightFile {
    pub(super) fn light(self) -> StartLight {
        match self {
            StartLightFile::Outputs {
                light_type,
                red,
                green,
                yellow,
                ambers,
                yellow_blinks,
            } => StartLight::Outputs {
                light_type: light_type.light_type(),
                red,
                green,
                yellow,
                ambers,
                yellow_blinks,
            },
            StartLightFile::Leds {
                light_type,
                shape,
                red,
                green,
                yellow,
                ambers,
                yellow_blinks,
                brightness,
            } => StartLight::Leds(LedLight {
                light_type: light_type.light_type(),
                shape,
                red,
                green,
                yellow,
                ambers,
                yellow_blinks,
                brightness,
            }),
        }
    }

    pub(super) fn of(light: &StartLight) -> StartLightFile {
        match light {
            StartLight::Outputs {
                light_type,
                red,
                green,
                yellow,
                ambers,
                yellow_blinks,
            } => StartLightFile::Outputs {
                light_type: LightTypeFile::of(*light_type),
                red: red.clone(),
                green: *green,
                yellow: *yellow,
                ambers: ambers.clone(),
                yellow_blinks: *yellow_blinks,
            },
            StartLight::Leds(light) => StartLightFile::Leds {
                light_type: LightTypeFile::of(light.light_type),
                shape: light.shape,
                red: light.red.clone(),
                green: light.green.clone(),
                yellow: light.yellow.clone(),
                ambers: light.ambers.clone(),
                yellow_blinks: light.yellow_blinks,
                brightness: light.brightness,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::profile::test_support::{invalid, lamp, track, wired_track_json};
    use crate::profile::{ControllerChoice, ProfileError, TrackProfile};

    /// `wired_track_json` with `lights` as the start lights of its device.
    fn with_lights(lights: Value) -> Result<TrackProfile, ProfileError> {
        let mut value = wired_track_json();
        value["devices"][0]["start_lights"] = lights;
        track(value)
    }

    #[test]
    fn reads_the_start_lights_on_a_devices_outputs() {
        let profile = with_lights(json!([{
            "kind": "outputs",
            "red": [
                {"output": 3, "on": "high"}, {"output": 4, "on": "high"},
                {"output": 5, "on": "high"}, {"output": 6, "on": "high"},
                {"output": 7, "on": "high"}
            ],
            "green": {"output": 8, "on": "high"},
            "yellow": {"output": 9, "on": "high"}
        }]))
        .unwrap();
        assert_eq!(
            profile.main_device().start_lights,
            [StartLight::Outputs {
                light_type: LightType::F1,
                red: vec![lamp(3), lamp(4), lamp(5), lamp(6), lamp(7)],
                green: Some(lamp(8)),
                yellow: Some(lamp(9)),
                ambers: vec![],
                yellow_blinks: true,
            }]
        );
        let written = profile.to_json();
        let file: Value = serde_json::from_str(&written).unwrap();
        // Blinking is the default and not written.
        let light = &file["devices"][0]["start_lights"][0];
        assert_eq!(light["kind"], "outputs");
        assert!(light.get("yellow_blinks").is_none());
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));

        // Without any: no lights on the device, and none written.
        let plain = track(wired_track_json()).unwrap();
        assert_eq!(plain.main_device().start_lights, []);
        assert!(!plain.to_json().contains("start_lights"));
    }

    #[test]
    fn start_lights_may_have_fewer_lamps_and_a_steady_yellow() {
        let profile = with_lights(json!([{
            "kind": "outputs",
            "red": [{"output": 3, "on": "low"}],
            "yellow": {"output": 4, "on": "high"},
            "yellow_blinks": false
        }]))
        .unwrap();
        assert_eq!(
            profile.main_device().start_lights,
            [StartLight::Outputs {
                light_type: LightType::F1,
                red: vec![LampOutput {
                    output: 3,
                    on: Level::Low
                }],
                green: None,
                yellow: Some(lamp(4)),
                ambers: vec![],
                yellow_blinks: false,
            }]
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn a_device_may_have_several_start_lights() {
        let profile = with_lights(json!([
            {"kind": "outputs", "green": {"output": 5, "on": "high"}},
            {"kind": "outputs", "green": {"output": 6, "on": "high"}},
        ]))
        .unwrap();
        assert_eq!(profile.main_device().start_lights.len(), 2);
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    /// `wired_track_json` with an LED light `light` as a second device,
    /// connected with `connection`.
    fn with_led_light(connection: Value, light: Value) -> Result<TrackProfile, ProfileError> {
        let mut value = wired_track_json();
        value["devices"].as_array_mut().unwrap().push(json!({
            "id": "leds", "name": "LEDs", "on_failure": "warn",
            "connection": connection, "start_lights": [light],
        }));
        track(value)
    }

    fn strip(leds: u32) -> Value {
        json!({"kind": "leds", "shape": {"kind": "strip", "leds": leds}, "green": [1]})
    }

    #[test]
    fn reads_an_led_light() {
        let profile = with_led_light(
            json!({"kind": "adalight", "port": " /dev/ttyUSB0 ", "baud": 921600,
                   "switch_wled": true}),
            json!({"kind": "leds",
                   "shape": {"kind": "matrix", "rows": 2, "columns": 5,
                             "start": "bottom_right", "zigzag": true},
                   "red": [[1, 6], [2, 7], [], [3]], "green": [1, 2, 10], "yellow": [1],
                   "yellow_blinks": false, "brightness": 30}),
        )
        .unwrap();
        let device = &profile.devices[1];
        assert_eq!(
            device.connection,
            ControllerChoice::Adalight {
                port: "/dev/ttyUSB0".into(),
                baud: 921_600,
                switch_wled: true,
            }
        );
        assert!(!device.connection.has_clock() && device.connection.is_hardware());
        assert_eq!(
            device.start_lights,
            [StartLight::Leds(LedLight {
                light_type: LightType::F1,
                shape: LedShape::Matrix {
                    rows: 2,
                    columns: 5,
                    start: Corner::BottomRight,
                    zigzag: true,
                },
                red: vec![vec![1, 6], vec![2, 7], vec![], vec![3]],
                green: vec![1, 2, 10],
                yellow: vec![1],
                ambers: vec![],
                yellow_blinks: false,
                brightness: 30,
            })]
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn an_led_light_has_usual_settings() {
        let profile =
            with_led_light(json!({"kind": "adalight", "port": "COM3"}), strip(10)).unwrap();
        let device = &profile.devices[1];
        assert_eq!(
            device.connection,
            ControllerChoice::Adalight {
                port: "COM3".into(),
                baud: 115_200,
                switch_wled: false,
            }
        );
        let StartLight::Leds(light) = &device.start_lights[0] else {
            panic!("{device:?}");
        };
        assert!(light.yellow_blinks);
        assert_eq!(light.brightness, LED_BRIGHTNESS);
        let written = profile.to_json();
        assert!(!written.contains("baud") && !written.contains("switch_wled"));
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn rejects_led_lights_that_cannot_work() {
        let port = || json!({"kind": "adalight", "port": "COM3"});
        assert!(with_led_light(port(), strip(u32::from(MAX_LEDS))).is_ok());
        for (connection, light) in [
            (port(), strip(0)),
            (port(), strip(u32::from(MAX_LEDS) + 1)),
            // Nothing to light, an LED that is not there, one twice.
            (
                port(),
                json!({"kind": "leds", "shape": {"kind": "strip", "leds": 5}, "red": [[]]}),
            ),
            (
                port(),
                json!({"kind": "leds", "shape": {"kind": "strip", "leds": 5}, "red": [[6]]}),
            ),
            (
                port(),
                json!({"kind": "leds", "shape": {"kind": "strip", "leds": 5}, "red": [[0]]}),
            ),
            (
                port(),
                json!({"kind": "leds", "shape": {"kind": "strip", "leds": 5}, "red": [[2, 2]]}),
            ),
            // Too many LEDs in a matrix whose sides are fine.
            (
                port(),
                json!({"kind": "leds", "green": [1],
                       "shape": {"kind": "matrix", "rows": 33, "columns": 32,
                                 "start": "top_left", "zigzag": false}}),
            ),
            // The other kind of light, and LEDs on a device with outputs.
            (
                port(),
                json!({"kind": "outputs", "green": {"output": 1, "on": "high"}}),
            ),
            (json!({"kind": "osrp_serial", "port": "COM3"}), strip(5)),
            (json!({"kind": "adalight", "port": " "}), strip(5)),
            (
                json!({"kind": "adalight", "port": "COM3", "baud": 12345}),
                strip(5),
            ),
            (
                json!({"kind": "adalight", "port": "COM3", "baud": 2000000, "switch_wled": true}),
                strip(5),
            ),
            // The port of the main device.
            (
                json!({"kind": "adalight", "port": "/dev/ttyACM0"}),
                strip(5),
            ),
        ] {
            assert!(
                invalid(with_led_light(connection.clone(), light.clone())),
                "{connection} {light}"
            );
        }
    }

    #[test]
    fn an_led_light_is_no_main_device_and_has_no_pins() {
        let led = json!({"id": "leds", "name": "LEDs",
                         "connection": {"kind": "adalight", "port": "COM3"},
                         "start_lights": [strip(5)]});
        let with = |change: &dyn Fn(&mut Value)| {
            let mut value = wired_track_json();
            value["devices"].as_array_mut().unwrap().push(led.clone());
            change(&mut value);
            track(value)
        };
        assert!(with(&|_| {}).is_ok());
        let message = |result: Result<TrackProfile, ProfileError>| result.unwrap_err().to_string();
        assert!(
            message(with(&|value| {
                value["devices"][0]["main"] = json!(false);
                value["devices"][1]["main"] = json!(true);
            }))
            .contains("has no clock")
        );
        assert!(
            message(with(&|value| {
                value["lanes"][0]["sensor"]["device"] = json!("leds");
            }))
            .contains("has no inputs")
        );
        assert!(
            message(with(&|value| {
                value["lanes"][0]["power"] = json!({"device": "leds", "output": 1, "on": "high"});
            }))
            .contains("has no outputs")
        );
        assert!(invalid(with(&|value| {
            value["devices"][1]["start_lights"] = json!([]);
        })));
        assert!(invalid(with(&|value| {
            value["devices"][1]["start_lights"] = json!([strip(5), strip(5)]);
        })));
    }

    #[test]
    fn cells_follow_the_wire_from_the_start_corner() {
        let matrix = |start, zigzag| {
            LedShape::Matrix {
                rows: 3,
                columns: 2,
                start,
                zigzag,
            }
            .wired_cells()
        };
        assert_eq!(LedShape::Strip { leds: 3 }.wired_cells(), [1, 2, 3]);
        assert_eq!(matrix(Corner::TopLeft, false), [1, 2, 3, 4, 5, 6]);
        assert_eq!(matrix(Corner::TopLeft, true), [1, 2, 4, 3, 5, 6]);
        assert_eq!(matrix(Corner::TopRight, false), [2, 1, 4, 3, 6, 5]);
        assert_eq!(matrix(Corner::TopRight, true), [2, 1, 3, 4, 6, 5]);
        assert_eq!(matrix(Corner::BottomLeft, true), [5, 6, 4, 3, 1, 2]);
        assert_eq!(matrix(Corner::BottomRight, false), [6, 5, 4, 3, 2, 1]);
    }

    #[test]
    fn rejects_start_lights_that_cannot_work() {
        let one = |light: Value| with_lights(json!([light]));
        // An output of a power relay or another lamp, also of another light.
        assert!(invalid(one(
            json!({"kind": "outputs", "green": {"output": 1, "on": "high"}})
        )));
        assert!(invalid(one(json!({
            "kind": "outputs",
            "green": {"output": 5, "on": "high"},
            "yellow": {"output": 5, "on": "high"}
        }))));
        assert!(invalid(with_lights(json!([
            {"kind": "outputs", "green": {"output": 5, "on": "high"}},
            {"kind": "outputs", "red": [{"output": 5, "on": "high"}]},
        ]))));
        // The Cockpit-XP controller has no output above 16.
        assert!(invalid(one(
            json!({"kind": "outputs", "green": {"output": 17, "on": "high"}})
        )));
        // At least one lamp, at most five reds.
        assert!(invalid(one(json!({"kind": "outputs"}))));
        assert!(invalid(one(json!({"kind": "outputs", "red": []}))));
        let reds: Vec<Value> = (3..9)
            .map(|output| json!({"output": output, "on": "high"}))
            .collect();
        assert!(invalid(one(json!({"kind": "outputs", "red": reds}))));
        // Lamps are on the light's own device: they name none.
        assert!(
            one(json!({"kind": "outputs", "green": {"device": "main", "output": 5, "on": "high"}}))
                .is_err()
        );
        assert!(one(json!({"kind": "leds"})).is_err());
        assert!(one(json!({"green": {"output": 5, "on": "high"}})).is_err());
    }

    #[test]
    fn a_start_light_without_a_type_is_an_f1_light_and_written_without_one() {
        let profile = with_lights(json!([{
            "kind": "outputs",
            "red": [{"output": 3, "on": "high"}],
            "green": {"output": 4, "on": "high"},
            "yellow": {"output": 5, "on": "high"}
        }]))
        .unwrap();
        let [light] = &profile.main_device().start_lights[..] else {
            panic!("one light expected");
        };
        assert_eq!(light.light_type(), LightType::F1);
        let StartLight::Outputs { ambers, .. } = light else {
            panic!("{light:?}");
        };
        assert!(ambers.is_empty());
        let written: Value = serde_json::from_str(&profile.to_json()).unwrap();
        let light = &written["devices"][0]["start_lights"][0];
        assert!(light.get("type").is_none() && light.get("ambers").is_none());

        let leds = with_led_light(json!({"kind": "adalight", "port": "COM3"}), strip(10)).unwrap();
        let light = &leds.devices[1].start_lights[0];
        assert_eq!(light.light_type(), LightType::F1);
        let StartLight::Leds(led) = light else {
            panic!("{light:?}");
        };
        assert!(led.ambers.is_empty());
        let written: Value = serde_json::from_str(&leds.to_json()).unwrap();
        let light = &written["devices"][1]["start_lights"][0];
        assert!(light.get("type").is_none() && light.get("ambers").is_none());
    }

    #[test]
    fn reads_and_writes_the_type_of_a_start_light() {
        let profile = with_lights(json!([
            {"kind": "outputs", "type": "f1", "green": {"output": 3, "on": "high"}},
            {"kind": "outputs", "type": "traffic_light",
             "red": [{"output": 4, "on": "high"}],
             "yellow": {"output": 5, "on": "high"},
             "green": {"output": 6, "on": "high"}},
            {"kind": "outputs", "type": "drag_tree",
             "red": [{"output": 7, "on": "low"}],
             "ambers": [{"output": 8, "on": "high"}, {"output": 9, "on": "high"},
                        {"output": 10, "on": "high"}],
             "green": {"output": 11, "on": "high"},
             "yellow_blinks": false},
        ]))
        .unwrap();
        let lights = &profile.main_device().start_lights;
        assert_eq!(
            lights
                .iter()
                .map(StartLight::light_type)
                .collect::<Vec<_>>(),
            [LightType::F1, LightType::TrafficLight, LightType::DragTree]
        );
        assert_eq!(
            lights[2],
            StartLight::Outputs {
                light_type: LightType::DragTree,
                red: vec![LampOutput {
                    output: 7,
                    on: Level::Low
                }],
                green: Some(lamp(11)),
                yellow: None,
                ambers: vec![lamp(8), lamp(9), lamp(10)],
                yellow_blinks: false,
            }
        );
        let written = profile.to_json();
        let file: Value = serde_json::from_str(&written).unwrap();
        let types: Vec<&Value> = file["devices"][0]["start_lights"]
            .as_array()
            .unwrap()
            .iter()
            .map(|light| &light["type"])
            .collect();
        // Five-light start lights are the default and not written.
        assert_eq!(
            types,
            [&Value::Null, &json!("traffic_light"), &json!("drag_tree")]
        );
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));

        let leds = with_led_light(
            json!({"kind": "adalight", "port": "COM3"}),
            json!({"kind": "leds", "type": "drag_tree",
                   "shape": {"kind": "strip", "leds": 10},
                   "red": [[10]], "ambers": [[1, 2], [3, 4], []], "green": [8, 9]}),
        )
        .unwrap();
        assert_eq!(
            leds.devices[1].start_lights,
            [StartLight::Leds(LedLight {
                light_type: LightType::DragTree,
                shape: LedShape::Strip { leds: 10 },
                red: vec![vec![10]],
                green: vec![8, 9],
                yellow: vec![],
                ambers: vec![vec![1, 2], vec![3, 4], vec![]],
                yellow_blinks: true,
                brightness: LED_BRIGHTNESS,
            })]
        );
        let written = leds.to_json();
        let file: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(file["devices"][1]["start_lights"][0]["type"], "drag_tree");
        assert_eq!(TrackProfile::from_json("home", &written), Ok(leds));
        assert!(
            with_lights(json!([{"kind": "outputs", "type": "christmas_tree",
                                "green": {"output": 3, "on": "high"}}]))
            .is_err()
        );
    }

    #[test]
    fn each_type_of_start_light_has_its_own_lamps() {
        let out = |output: u8| json!({"output": output, "on": "high"});
        let reds = |count: u8| json!((3..3 + count).map(out).collect::<Vec<_>>());
        let ambers = |count: u8| json!((10..10 + count).map(out).collect::<Vec<_>>());
        let message = |light: Value| match with_lights(json!([light])) {
            Err(ProfileError::Invalid(message)) => message,
            other => panic!("{other:?}"),
        };
        for valid in [
            json!({"kind": "outputs", "red": reds(5), "yellow": out(9)}),
            json!({"kind": "outputs", "type": "traffic_light", "red": reds(1),
                   "yellow": out(9), "green": out(8)}),
            json!({"kind": "outputs", "type": "drag_tree", "red": reds(1),
                   "ambers": ambers(3), "green": out(8)}),
            // Fewer lamps, as with every type.
            json!({"kind": "outputs", "type": "drag_tree", "ambers": ambers(1)}),
            json!({"kind": "outputs", "type": "traffic_light", "green": out(8)}),
        ] {
            assert!(with_lights(json!([valid.clone()])).is_ok(), "{valid}");
        }
        for (light, expected) in [
            (
                json!({"kind": "outputs", "red": reds(6)}),
                "device \"main\": start light 1 has at most 5 red lights",
            ),
            (
                json!({"kind": "outputs", "red": reds(1), "ambers": ambers(1)}),
                "device \"main\": start light 1 has ambers, which only a drag tree has",
            ),
            (
                json!({"kind": "outputs", "type": "traffic_light", "red": reds(2)}),
                "device \"main\": start light 1 is a traffic light, which has at most 1 red light",
            ),
            (
                json!({"kind": "outputs", "type": "traffic_light", "red": reds(1),
                       "ambers": ambers(1)}),
                "device \"main\": start light 1 has ambers, which only a drag tree has",
            ),
            (
                json!({"kind": "outputs", "type": "drag_tree", "red": reds(2)}),
                "device \"main\": start light 1 is a drag tree, which has at most 1 red light",
            ),
            (
                json!({"kind": "outputs", "type": "drag_tree", "ambers": ambers(4)}),
                "device \"main\": start light 1 is a drag tree, which has at most 3 ambers",
            ),
            (
                json!({"kind": "outputs", "type": "drag_tree", "ambers": ambers(3),
                       "yellow": out(9)}),
                "device \"main\": start light 1 is a drag tree, which has ambers instead of a \
                 yellow light",
            ),
            (
                json!({"kind": "outputs", "type": "drag_tree", "ambers": []}),
                "device \"main\": start light 1 needs at least one light",
            ),
        ] {
            assert_eq!(message(light.clone()), expected, "{light}");
        }
    }

    #[test]
    fn each_type_of_led_light_has_its_own_lamps() {
        let port = || json!({"kind": "adalight", "port": "COM3"});
        let light = |fields: Value| {
            let mut light = json!({"kind": "leds", "shape": {"kind": "strip", "leds": 10}});
            light
                .as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            with_led_light(port(), light)
        };
        for valid in [
            json!({"red": [[1], [2], [3], [4], [5]], "yellow": [6]}),
            json!({"type": "traffic_light", "red": [[1]], "yellow": [2], "green": [3]}),
            json!({"type": "drag_tree", "red": [[1]], "ambers": [[2], [3], [4]],
                   "green": [5]}),
        ] {
            assert!(light(valid.clone()).is_ok(), "{valid}");
        }
        for (fields, expected) in [
            (
                json!({"red": [[1], [2], [3], [4], [5], [6]]}),
                "device \"leds\": the start light has at most 5 red lights",
            ),
            (
                json!({"green": [1], "ambers": [[2]]}),
                "device \"leds\": the start light has ambers, which only a drag tree has",
            ),
            (
                json!({"type": "traffic_light", "red": [[1], [2]]}),
                "device \"leds\": the start light is a traffic light, which has at most 1 red \
                 light",
            ),
            (
                json!({"type": "drag_tree", "red": [[1], []], "green": [3]}),
                "device \"leds\": the start light is a drag tree, which has at most 1 red light",
            ),
            (
                json!({"type": "drag_tree", "ambers": [[1], [2], [3], [4]]}),
                "device \"leds\": the start light is a drag tree, which has at most 3 ambers",
            ),
            (
                json!({"type": "drag_tree", "ambers": [[1]], "yellow": [2]}),
                "device \"leds\": the start light is a drag tree, which has ambers instead of a \
                 yellow light",
            ),
            // An amber's LEDs are checked as a red's.
            (
                json!({"type": "drag_tree", "ambers": [[11]]}),
                "device \"leds\": the start light has LEDs 1 to 10, not 11",
            ),
            (
                json!({"type": "drag_tree", "ambers": [[2, 2]]}),
                "device \"leds\": the start light names LED 2 twice in one lamp",
            ),
            (
                json!({"type": "drag_tree", "ambers": [[], []]}),
                "device \"leds\": the start light needs at least one light",
            ),
        ] {
            match light(fields.clone()) {
                Err(ProfileError::Invalid(message)) => assert_eq!(message, expected, "{fields}"),
                other => panic!("{fields}: {other:?}"),
            }
        }
    }

    #[test]
    fn ambers_count_in_the_outputs_used_twice() {
        let drag = |ambers: Value, green: Value| {
            with_lights(json!([{"kind": "outputs", "type": "drag_tree",
                                "ambers": ambers, "green": green}]))
        };
        let out = |output: u8| json!({"output": output, "on": "high"});
        assert!(drag(json!([out(5), out(6), out(7)]), out(8)).is_ok());
        for (ambers, green) in [
            // A lane's power relay, the light's green, another amber.
            (json!([out(1)]), out(8)),
            (json!([out(5)]), out(5)),
            (json!([out(5), out(5)]), out(8)),
        ] {
            match drag(ambers.clone(), green) {
                Err(ProfileError::Invalid(message)) => {
                    assert!(message.contains("is used twice"), "{ambers}: {message}");
                }
                other => panic!("{ambers}: {other:?}"),
            }
        }
        // Also against another light's lamp, and beyond the device's range.
        assert!(invalid(with_lights(json!([
            {"kind": "outputs", "green": out(5)},
            {"kind": "outputs", "type": "drag_tree", "ambers": [out(5)]},
        ]))));
        match drag(json!([out(17)]), out(8)) {
            Err(ProfileError::Invalid(message)) => {
                assert_eq!(
                    message,
                    "amber start light: outputs of device \"main\" are 1 to 16"
                );
            }
            other => panic!("{other:?}"),
        }
    }
}
