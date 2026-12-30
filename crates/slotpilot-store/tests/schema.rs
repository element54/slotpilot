//! Keeps the JSON Schemas in `schemas/` and the profile parser in step:
//! every sample is either accepted by both or refused by both. What only
//! the parser checks is tested in `src/profile/`.
//!
//! Known gaps: JSON Schema counts `10.0` as an integer, the parser does
//! not; and only the parser checks the devices of a track profile against
//! each other and the pins against the devices (unique ids and names, no
//! two devices with the same connection, a device for every pin, pins
//! within its range and used once (but for a power relay that lanes
//! share), how many LEDs a matrix has and that a
//! lamp's LEDs are there, lane power only on devices that pause
//! the race when they fail, a speed trap's two sensors and a refuel zone's
//! entry and exit on one device; see
//! `only_the_parser_checks_devices_against_each_other_and_their_pins`).
//! No other sample here relies on either. For drivers files (and the logo
//! of an exported track profile), only the parser checks that a photo
//! decodes to an image of its type and size, that a melody is a sound file
//! of its type and size, and that a short name stays 3
//! characters when uppercased.
//!
//! For extension manifests, the schema describes every kind; whether the
//! files a theme, a layout, a design or a plugin names are in the package
//! and fit their type, only the package's check knows. Of a plugin, the
//! schema describes what this version loads: the parts a later version
//! runs (`service`, `format`, `http`, secret settings, rights beyond
//! `read`, features) are refused by both, by the parser as
//! `feature_missing`. Only the parser compares a plugin's values with each
//! other: names and keys given once, the fields of groups counted with the
//! others, a block's preferred size not below its min, a default within
//! its field's rules (a number's min, max and step, a choice's options, a
//! text's max_length, a colour of 8 digits only with alpha).
//! A font family's name is checked by the Unicode categories of letters
//! and digits in the schema, by alphabetic and numeric characters in the
//! parser, which also take a few combining marks; no sample here relies on
//! that. Of a certificate design, only the parser compares values with
//! each other: that a field lies wholly on the page (x + width, y +
//! height; the schema knows only each value's own bounds per page), that
//! its `min_size` is not more than its `size`, that its font's family is
//! bundled, generic or one of the design's `fonts`, and that those name
//! each family once. Of a layout, likewise only the parser compares values
//! with each other: that a row or column of `fit_rows` or `fit_columns` is
//! one of the grid and that a block lies wholly on it (x + w, y + h; the
//! schema knows only the largest grid). `PARSER_ONLY` lists the examples
//! that rely on either.

use std::fs;

use serde_json::{Value, json};
use slotpilot_store::certificate_file::{
    self, CertificateFile, FieldKind, MAX_FIELDS, MAX_FONTS, MAX_TEXT_CHARS, MAX_TEXT_SIZE,
    MIN_TEXT_SIZE, Page,
};
use slotpilot_store::extensions::{
    MAX_AUTHOR_CHARS, MAX_DESCRIPTION_CHARS, MAX_NAME_CHARS, MAX_PARTS, MAX_PATH_CHARS, first_part,
};
use slotpilot_store::form::{self, FieldKind as FormFieldKind};
use slotpilot_store::layout_file::{
    self, IMAGE_BLOCKS, LayoutFile, MAX_BLOCK_TYPE_CHARS, MAX_BLOCKS, MAX_GRID,
    MAX_SETTING_KEY_CHARS, MAX_SETTING_TEXT_CHARS, MAX_SETTINGS, MAX_SPACING, VariantName,
};
use slotpilot_store::plugin_file::{
    self, FEATURES, MAX_FEATURE_CHARS, MAX_NOTE_CHARS, MAX_TITLE_CHARS, PluginFile, Role,
};
use slotpilot_store::{
    CARRERA_CU_LANES, EXTENSION_API, ExtensionKind, ExtensionManifest, ExtensionReason, LED_BAUDS,
    LED_BRIGHTNESS, MAX_AMBERS, MAX_DEVICES, MAX_INPUT, MAX_LANES, MAX_LEDS, MAX_OUTPUT,
    MAX_RED_LIGHTS, MAX_START_BUTTON_HOLD, MAX_START_LIGHTS, MAX_TIMING_POINTS,
    MIN_START_BUTTON_HOLD, OSRP_TCP_PORT, ProfileDir, RaceProfile, SIMULATOR_LANES, TrackProfile,
    WLED_BAUDS, theme,
};

const TRACK_SCHEMA: &str = include_str!("../../../schemas/slotpilot.track.v2.schema.json");
const RACE_SCHEMA: &str = include_str!("../../../schemas/slotpilot.race.v1.schema.json");

fn validator(schema: &str) -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(schema).expect("the schema is JSON");
    jsonschema::draft202012::new(&schema).expect("the schema is a valid JSON Schema")
}

struct Kind {
    validator: jsonschema::Validator,
    parse: fn(&str) -> bool,
}

fn track() -> Kind {
    Kind {
        validator: validator(TRACK_SCHEMA),
        parse: |json| TrackProfile::from_json("x", json).is_ok(),
    }
}

fn race() -> Kind {
    Kind {
        validator: validator(RACE_SCHEMA),
        parse: |json| RaceProfile::from_json("x", json).is_ok(),
    }
}

impl Kind {
    /// Checks that schema and parser agree on `sample`, and that they
    /// both give `expected`.
    fn agree(&self, sample: &Value, expected: bool) {
        let by_schema = self.validator.is_valid(sample);
        let by_parser = (self.parse)(&sample.to_string());
        assert_eq!(
            (by_schema, by_parser),
            (expected, expected),
            "(schema, parser) for {sample:#}"
        );
    }
}

fn track_sample() -> Value {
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

fn race_sample() -> Value {
    json!({
        "format": "slotpilot.race",
        "version": 1,
        "name": "Short lap race",
        "mode": {"kind": "laps", "laps": 10},
        "finish": "after_leader",
        "pause": {"running_lap": "restart", "race_clock": "stops"},
    })
}

/// `base` with the value at `path` (keys and indexes, separated by `/`)
/// replaced, or removed if `value` is `None`.
fn with(base: &Value, path: &str, value: Option<Value>) -> Value {
    let mut result = base.clone();
    let (parent, last) = path.rsplit_once('/').unwrap_or(("", path));
    let mut target = &mut result;
    for part in parent.split('/').filter(|part| !part.is_empty()) {
        target = match part.parse::<usize>() {
            Ok(index) => &mut target[index],
            Err(_) => &mut target[part],
        };
    }
    match (value, target) {
        (Some(value), Value::Array(items)) => items[last.parse::<usize>().unwrap()] = value,
        (Some(value), target) => target[last] = value,
        (None, Value::Object(map)) => {
            map.remove(last);
        }
        (None, Value::Array(items)) => {
            items.remove(last.parse::<usize>().unwrap());
        }
        (None, _) => panic!("cannot remove {path}"),
    }
    result
}

fn set(base: &Value, path: &str, value: Value) -> Value {
    with(base, path, Some(value))
}

fn without(base: &Value, path: &str) -> Value {
    with(base, path, None)
}

/// `base` with `button` after its other buttons.
fn with_button(base: &Value, button: Value) -> Value {
    let mut result = base.clone();
    result["buttons"].as_array_mut().unwrap().push(button);
    result
}

#[test]
fn the_default_profiles_match_the_schemas() {
    let root = tempfile::tempdir().unwrap();
    let dir = ProfileDir::new(root.path());
    dir.create_defaults().unwrap();
    for (folder, kind) in [("tracks", track()), ("races", race())] {
        let mut count = 0;
        for entry in fs::read_dir(root.path().join(folder)).unwrap() {
            let text = fs::read_to_string(entry.unwrap().path()).unwrap();
            kind.agree(&serde_json::from_str(&text).unwrap(), true);
            count += 1;
        }
        assert!(count > 0);
    }
}

#[test]
fn written_profiles_match_the_schemas() {
    let race_profile = RaceProfile::from_json(
        "x",
        &set(
            &set(
                &race_sample(),
                "qualifying",
                json!({"length": {"kind": "laps", "laps": 5}, "format": "one_at_a_time", "lane": 2}),
            ),
            "practice",
            json!({"ranking": "laps", "time_limit_s": 600}),
        )
        .to_string(),
    )
    .unwrap();
    race().agree(
        &serde_json::from_str(&race_profile.to_json()).unwrap(),
        true,
    );
    for meeting in [
        json!({"format": "rotation", "rotation": "alternating"}),
        json!({"format": "heats_and_final", "seeding": "spread", "finalists": 3,
               "heat_rotation": "sequential", "final_rotation": "alternating"}),
    ] {
        let profile =
            RaceProfile::from_json("x", &set(&race_sample(), "meeting", meeting).to_string())
                .unwrap();
        race().agree(&serde_json::from_str(&profile.to_json()).unwrap(), true);
    }
    let track_profile = TrackProfile::from_json("x", &track_sample().to_string()).unwrap();
    track().agree(
        &serde_json::from_str(&track_profile.to_json()).unwrap(),
        true,
    );
}

#[test]
fn a_profile_may_have_a_uuid_in_its_usual_form_only() {
    let uuid = "0b4ff8a2-6a0d-4f0e-9f5e-0a4c3f1d2e3b";
    for (kind, sample) in [(track(), track_sample()), (race(), race_sample())] {
        kind.agree(&set(&sample, "uuid", json!(uuid)), true);
        kind.agree(&set(&sample, "uuid", json!(uuid.to_uppercase())), true);
        for invalid in [
            json!(null),
            json!(1),
            json!(""),
            json!("club"),
            json!(uuid.replace('-', "")),
            json!(format!("{{{uuid}}}")),
            json!(uuid.replace('b', "g")),
            json!("0b4ff8a26-a0d-4f0e-9f5e-0a4c3f1d2e3b"),
        ] {
            kind.agree(&set(&sample, "uuid", invalid), false);
        }
    }
    // It is written as it was read, and only where there is one.
    let with = set(&race_sample(), "uuid", json!(uuid)).to_string();
    let profile = RaceProfile::from_json("x", &with).unwrap();
    assert!(profile.to_json().contains(uuid));
    assert_eq!(RaceProfile::from_json("x", &profile.to_json()), Ok(profile));
    let profile = TrackProfile::from_json("x", &track_sample().to_string()).unwrap();
    assert!(!profile.to_json().contains("uuid"));
}

#[test]
fn exported_track_profiles_match_the_schema() {
    let profile = TrackProfile::from_json("x", &track_sample().to_string()).unwrap();
    for (image_type, data) in [
        (slotpilot_store::ImageType::Png, PNG_BASE64),
        (slotpilot_store::ImageType::Svg, SVG_BASE64),
    ] {
        let logo = slotpilot_store::Photo {
            image_type,
            bytes: base64::engine::Engine::decode(&base64::engine::general_purpose::STANDARD, data)
                .unwrap(),
        };
        let exported = profile.to_export_json(Some(&logo));
        track().agree(&serde_json::from_str(&exported).unwrap(), true);
    }
}

#[test]
fn schema_and_parser_agree_on_logos() {
    let kind = track();
    let base = set(
        &track_sample(),
        "logo",
        json!({"type": "image/png", "data": PNG_BASE64}),
    );
    kind.agree(&base, true);
    kind.agree(
        &set(
            &base,
            "logo",
            json!({"type": "image/svg+xml", "data": SVG_BASE64}),
        ),
        true,
    );
    for invalid in [
        set(&base, "logo", json!(null)),
        set(&base, "logo", json!("logo.png")),
        set(&base, "logo/type", json!("image/gif")),
        set(&base, "logo/data", json!("not base64!")),
        without(&base, "logo/data"),
        without(&base, "logo/type"),
        set(&base, "logo/extra", json!(1)),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_track_profiles() {
    let kind = track();
    let base = track_sample();
    let wired = wired_sample();
    let older = older_wired_sample();
    let lanes = |count: usize| json!(vec![json!({"color": "#000000", "min_lap_s": 1}); count]);
    // Every lane with a sensor of its own, for a controller other than the
    // simulator.
    let wired_lanes = |count: usize| {
        json!(
            (1..=count)
                .map(|input| json!({"color": "#000000", "min_lap_s": 1,
                                    "sensor": {"device": "main", "input": input, "active": "low"}}))
                .collect::<Vec<_>>()
        )
    };
    let osrp = set(
        &set(
            &base,
            "devices/0/connection",
            json!({"kind": "osrp_serial", "port": "COM3"}),
        ),
        "lanes",
        wired_lanes(MAX_LANES),
    );
    for valid in [
        base.clone(),
        set(&base, "grid", json!("before_line")),
        set(&base, "lanes", lanes(SIMULATOR_LANES)),
        set(
            &set(&base, "devices/0/connection", json!({"kind": "simulator"})),
            "lanes",
            lanes(SIMULATOR_LANES),
        ),
        osrp.clone(),
        set(&base, "lanes/0/name", Value::Null),
        set(&base, "lanes/0/name", json!("  ")),
        without(&base, "lanes/0/name"),
        set(&base, "lanes/0/min_lap_s", json!(0.25)),
        set(&base, "lanes/0/length_cm", json!(1)),
        set(&base, "lanes/0/length_cm", json!(1235)),
        set(&base, "lanes/0/length_cm", json!(u32::MAX)),
        set(&base, "devices/0/connection", json!({"kind": "simulator"})),
        set(
            &base,
            "lanes/0/power",
            json!({"device": "main", "output": 16, "on": "low"}),
        ),
        set(
            &base,
            "lanes/0/chaos_button",
            json!({"device": "main", "input": 64, "active": "high"}),
        ),
        wired.clone(),
        without(&wired, "lanes/0/power"),
        without(&wired, "buttons/1"),
        without(&wired, "buttons"),
        set(&wired, "buttons", json!([])),
        set(&wired, "buttons/0/kind", json!("switch")),
        set(&wired, "buttons/2/kind", json!("switch")),
        set(&wired, "buttons/3/kind", json!("button")),
        set(&wired, "buttons/0/lane", json!(2)),
        without(&wired, "buttons/0/lane"),
        set(
            &wired,
            "buttons/3",
            json!({"device": "main", "input": 8, "active": "high", "action": "start"}),
        ),
        // A ready button of a lane.
        with_button(
            &wired,
            json!({"device": "main", "input": 9, "active": "low", "action": "ready", "lane": 2}),
        ),
        with_button(
            &wired,
            json!({"device": "main", "input": 9, "active": "low", "action": "ready",
                   "kind": "button", "lane": 1}),
        ),
        // Buttons as older versions wrote them.
        older.clone(),
        without(&older, "lanes/1/chaos_button"),
        without(&without(&older, "chaos_buttons"), "start_buttons"),
        set(
            &without(&wired, "lanes/0/sensor"),
            "devices/0/connection",
            json!({"kind": "simulator"}),
        ),
        set(
            &older,
            "chaos_buttons",
            json!([{"device": "main", "input": 5, "active": "low"}]),
        ),
        set(&older, "chaos_buttons", json!([])),
        set(
            &older,
            "start_buttons",
            json!([{"device": "main", "input": 9, "active": "low"},
                   {"device": "main", "input": 10, "active": "high"}]),
        ),
        set(&older, "start_buttons", json!([])),
        set(&wired, "start_button_hold_s", json!(0.5)),
        set(&wired, "start_button_hold_s", json!(2.5)),
        set(&wired, "start_button_hold_s", json!(5)),
        set(&older, "lanes/0/chaos_button/kind", json!("switch")),
        set(&older, "chaos_buttons/0/kind", json!("button")),
        // The kinds of before they were called Cockpit-XP.
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "legacy_arduino_due", "port": "COM3"}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "legacy_usb_box"}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "legacy_usb_box", "box_number": 255}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "cockpitxp_usb_box"}),
        ),
        set(
            &base,
            "devices/0/connection",
            json!({"kind": "simulator", "halts": true, "own_start_lights": true}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "cockpitxp_usb_box", "box_number": 1}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "cockpitxp_usb_box", "box_number": 255}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_serial", "port": "/dev/ttyACM0"}),
        ),
        set(
            &set(
                &wired,
                "devices/0/connection",
                json!({"kind": "osrp_serial", "port": "COM3"}),
            ),
            "lanes/0/power/output",
            json!(128),
        ),
        // Lanes may share a power relay.
        set(&wired, "lanes/1/power/output", json!(1)),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_tcp", "host": "192.168.1.20"}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_tcp", "host": "osc.local", "port": 9000}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_tcp", "uid": "7c1f0a93d2e4"}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_ble", "uid": "7c1f0a93d2e4"}),
        ),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        json!("not an object"),
        set(&base, "format", json!("slotpilot.race")),
        set(&base, "version", json!(1)),
        set(&base, "version", json!(3)),
        without(&base, "format"),
        without(&base, "version"),
        without(&base, "name"),
        without(&base, "grid"),
        without(&base, "lanes"),
        set(&base, "name", json!("   ")),
        set(&base, "name", json!(7)),
        set(&base, "grid", json!("on_line")),
        set(&base, "lanes", json!([])),
        set(&base, "lanes", lanes(SIMULATOR_LANES + 1)),
        set(
            &set(&base, "devices/0/connection", json!({"kind": "simulator"})),
            "lanes",
            lanes(SIMULATOR_LANES + 1),
        ),
        set(&osrp, "lanes", wired_lanes(MAX_LANES + 1)),
        set(&base, "lanes/0/color", json!("red")),
        set(&base, "lanes/0/color", json!("#12345")),
        set(&base, "lanes/0/color", json!("#1234567")),
        set(&base, "lanes/0/color", json!("#12345g")),
        without(&base, "lanes/0/color"),
        set(&base, "lanes/0/min_lap_s", json!(0)),
        set(&base, "lanes/0/min_lap_s", json!(-1)),
        set(&base, "lanes/0/min_lap_s", json!("1.5")),
        without(&base, "lanes/0/min_lap_s"),
        set(&base, "lanes/0/length_cm", json!(0)),
        set(&base, "lanes/0/length_cm", json!(-5)),
        set(&base, "lanes/0/length_cm", json!(12.5)),
        set(&base, "lanes/0/length_cm", json!("1235")),
        set(&base, "lanes/0/length_cm", json!(u64::from(u32::MAX) + 1)),
        // Unknown fields are refused to catch typos.
        set(&base, "lanes/0/min_lap", json!(1.5)),
        set(&base, "colour", json!("red")),
        set(&base, "$schema", json!("slotpilot.track.v2.schema.json")),
        // Wiring.
        set(
            &base,
            "devices/0/connection",
            json!({"kind": "cockpitxp_arduino_due"}),
        ),
        set(
            &base,
            "devices/0/connection",
            json!({"kind": "cockpitxp_arduino_due", "port": " "}),
        ),
        set(
            &base,
            "devices/0/connection",
            json!({"kind": "simulator", "port": "COM3"}),
        ),
        set(&base, "devices/0/connection", json!({"kind": "digital"})),
        set(
            &base,
            "devices/0/connection",
            json!({"kind": "osrp_serial"}),
        ),
        set(
            &base,
            "devices/0/connection",
            json!({"kind": "osrp_serial", "port": ""}),
        ),
        set(
            &without(&wired, "lanes/0/sensor"),
            "devices/0/connection",
            json!({"kind": "osrp_serial", "port": "COM3"}),
        ),
        set(&wired, "devices/0/connection", json!({"kind": "osrp_tcp"})),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_tcp", "host": " "}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_tcp", "host": "a b"}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_tcp", "host": "a", "port": 0}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_tcp", "host": "a", "port": 65536}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_tcp", "host": "a", "uid": "AB"}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_tcp", "uid": "AB", "port": 7350}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_tcp", "uid": "not hex"}),
        ),
        // A watchdog time of the OSRP before 0.1.0.
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_serial", "port": "COM3", "watchdog_s": 2}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_tcp", "uid": "7C1F", "watchdog_s": 1.5}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "cockpitxp_usb_box", "watchdog_s": 2}),
        ),
        set(
            &without(&wired, "lanes/0/sensor"),
            "devices/0/connection",
            json!({"kind": "osrp_tcp", "host": "a"}),
        ),
        set(&wired, "devices/0/connection", json!({"kind": "osrp_ble"})),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_ble", "uid": "not hex"}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "osrp_ble", "uid": "AB", "host": "a"}),
        ),
        set(
            &without(&wired, "lanes/0/sensor"),
            "devices/0/connection",
            json!({"kind": "osrp_ble", "uid": "AB"}),
        ),
        set(
            &base,
            "devices/0/connection",
            json!({"kind": "simulator", "halts": "yes"}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "cockpitxp_usb_box", "halts": true}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "cockpitxp_usb_box", "box_number": 0}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "cockpitxp_usb_box", "box_number": 256}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "cockpitxp_usb_box", "box_number": "1"}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "cockpitxp_usb_box", "port": "/dev/ttyACM0"}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "legacy_arduino_due"}),
        ),
        set(
            &wired,
            "devices/0/connection",
            json!({"kind": "legacy_usb_box", "box_number": 0}),
        ),
        set(
            &without(&wired, "lanes/0/sensor"),
            "devices/0/connection",
            json!({"kind": "legacy_usb_box"}),
        ),
        set(
            &without(&wired, "lanes/0/sensor"),
            "devices/0/connection",
            json!({"kind": "legacy_arduino_due", "port": "COM3"}),
        ),
        set(
            &without(&wired, "lanes/0/sensor"),
            "devices/0/connection",
            json!({"kind": "cockpitxp_usb_box"}),
        ),
        without(&wired, "lanes/0/sensor"),
        set(&wired, "lanes/0/sensor/input", json!(0)),
        set(&wired, "lanes/0/sensor/input", json!(129)),
        set(&wired, "lanes/0/sensor/active", json!("on")),
        without(&wired, "lanes/0/sensor/active"),
        set(&wired, "lanes/0/power/output", json!(0)),
        set(&wired, "lanes/0/power/output", json!(129)),
        set(&wired, "lanes/0/power/on", json!("off")),
        set(&wired, "lanes/0/power/pin", json!(1)),
        set(&older, "lanes/0/chaos_button/input", json!(0)),
        set(&older, "lanes/0/chaos_button/input", json!(1.5)),
        set(
            &older,
            "chaos_buttons",
            json!({"device": "main", "input": 5, "active": "low"}),
        ),
        set(
            &older,
            "chaos_buttons",
            json!([{"device": "main", "input": 0, "active": "low"}]),
        ),
        set(
            &older,
            "chaos_buttons",
            json!([{"device": "main", "input": 5}]),
        ),
        set(
            &older,
            "chaos_buttons",
            json!([{"device": "main", "input": 5, "active": "low", "action": "chaos"}]),
        ),
        set(&older, "lanes/0/chaos_button/kind", json!("lever")),
        set(
            &older,
            "start_buttons",
            json!({"device": "main", "input": 9, "active": "low"}),
        ),
        set(
            &older,
            "start_buttons",
            json!([{"device": "main", "input": 0, "active": "low"}]),
        ),
        set(
            &older,
            "start_buttons",
            json!([{"device": "main", "input": 9}]),
        ),
        set(
            &older,
            "start_buttons",
            json!([{"device": "main", "input": 9, "active": "low", "kind": "button"}]),
        ),
        // The buttons.
        set(&wired, "buttons", Value::Null),
        set(
            &wired,
            "buttons",
            json!({"device": "main", "input": 9, "active": "low", "action": "start"}),
        ),
        without(&wired, "buttons/0/action"),
        without(&wired, "buttons/0/active"),
        without(&wired, "buttons/0/device"),
        set(&wired, "buttons/0/action", json!("pause")),
        set(&wired, "buttons/0/kind", json!("lever")),
        set(&wired, "buttons/0/input", json!(0)),
        set(&wired, "buttons/0/input", json!(129)),
        set(&wired, "buttons/0/lane", json!(0)),
        set(&wired, "buttons/0/lane", json!(17)),
        set(&wired, "buttons/0/lane", json!(1.5)),
        set(&wired, "buttons/0/lane", Value::Null),
        set(&wired, "buttons/0/pin", json!(1)),
        // A start button is a button of no lane.
        set(&wired, "buttons/3/kind", json!("switch")),
        set(&wired, "buttons/3/lane", json!(1)),
        // A ready button is a button of a lane.
        with_button(
            &wired,
            json!({"device": "main", "input": 9, "active": "low", "action": "ready"}),
        ),
        with_button(
            &wired,
            json!({"device": "main", "input": 9, "active": "low", "action": "ready",
                   "kind": "switch", "lane": 1}),
        ),
        // The one list or the older fields, never both.
        set(&wired, "chaos_buttons", json!([])),
        set(
            &wired,
            "chaos_buttons",
            json!([{"device": "main", "input": 9, "active": "low"}]),
        ),
        set(&wired, "start_buttons", json!([])),
        set(
            &wired,
            "lanes/0/chaos_button",
            json!({"device": "main", "input": 9, "active": "low"}),
        ),
        set(&older, "buttons", json!([])),
        set(&wired, "start_button_hold_s", json!(0.4)),
        set(&wired, "start_button_hold_s", json!(5.5)),
        set(&wired, "start_button_hold_s", json!("1")),
        set(&wired, "start_button_hold_s", Value::Null),
    ] {
        kind.agree(&invalid, false);
    }
}

/// `track_sample` wired to the Cockpit-XP controller, with the chaos
/// buttons of both lanes (buttons 1 and 2), one of no lane (3) and a start
/// button (4).
fn wired_sample() -> Value {
    let mut value = track_sample();
    value["devices"][0]["connection"] =
        json!({"kind": "cockpitxp_arduino_due", "port": "/dev/ttyACM0"});
    for lane in 0..2 {
        value["lanes"][lane]["sensor"] =
            json!({"device": "main", "input": lane + 1, "active": "low"});
        value["lanes"][lane]["power"] = json!({"device": "main", "output": lane + 1, "on": "high"});
    }
    value["buttons"] = json!([
        {"device": "main", "input": 3, "active": "low", "action": "chaos", "lane": 1},
        {"device": "main", "input": 4, "active": "low", "action": "chaos", "lane": 2},
        {"device": "main", "input": 7, "active": "low", "action": "chaos"},
        {"device": "main", "input": 8, "active": "low", "action": "start"},
    ]);
    value["start_button_hold_s"] = json!(1.5);
    value
}

/// `wired_sample` with its buttons as versions before `buttons` wrote
/// them: in the lanes' `chaos_button`, `chaos_buttons` and
/// `start_buttons`.
fn older_wired_sample() -> Value {
    let mut value = wired_sample();
    value.as_object_mut().unwrap().remove("buttons");
    for lane in 0..2 {
        value["lanes"][lane]["chaos_button"] =
            json!({"device": "main", "input": lane + 3, "active": "low"});
    }
    value["chaos_buttons"] = json!([{"device": "main", "input": 7, "active": "low"}]);
    value["start_buttons"] = json!([{"device": "main", "input": 8, "active": "low"}]);
    value
}

#[test]
fn written_wiring_matches_the_schema() {
    let mut on_usb_box = wired_sample();
    on_usb_box["devices"][0]["connection"] = json!({"kind": "cockpitxp_usb_box", "box_number": 3});
    // On the Raspberry Pi's own pins, from GPIO 4 on.
    let mut on_gpio = wired_sample();
    on_gpio["devices"][0]["connection"] = json!({"kind": "rpi_gpio"});
    for lane in 0..2 {
        on_gpio["lanes"][lane]["sensor"]["input"] = json!(lane + 4);
        on_gpio["lanes"][lane]["power"]["output"] = json!(lane + 22);
        on_gpio["buttons"][lane]["input"] = json!(lane + 16);
    }
    for sample in [
        wired_sample(),
        older_wired_sample(),
        on_usb_box,
        on_gpio.clone(),
    ] {
        let profile = TrackProfile::from_json("x", &sample.to_string()).unwrap();
        track().agree(&serde_json::from_str(&profile.to_json()).unwrap(), true);
    }
    // As the main device it needs a sensor on every lane, as all hardware.
    track().agree(&without(&on_gpio, "lanes/0/sensor"), false);
}

#[test]
fn schema_and_parser_agree_on_race_profiles() {
    let kind = race();
    let base = race_sample();
    let one_at_a_time = json!({"format": "one_at_a_time", "lane": 2});
    for valid in [
        base.clone(),
        set(&base, "mode", json!({"kind": "time", "duration_s": 300})),
        set(&base, "mode", json!({"kind": "time", "duration_s": 0.5})),
        set(&base, "finish", json!("each_driver")),
        set(&base, "time_end", json!("finish_lap")),
        set(&base, "time_end", json!("metre_lap")),
        set(
            &base,
            "pause",
            json!({"running_lap": "continue", "race_clock": "runs"}),
        ),
        set(&base, "practice", json!({})),
        set(&base, "practice", json!({"ranking": "laps"})),
        set(&base, "practice", json!({"time_limit_s": 600})),
        set(&base, "practice", json!({"time_limit_s": null})),
        set(&base, "qualifying", json!({})),
        set(
            &base,
            "qualifying",
            json!({"length": {"kind": "laps", "laps": 5}}),
        ),
        set(&base, "qualifying", json!({"format": "simultaneous"})),
        set(
            &base,
            "qualifying",
            json!({"format": "simultaneous", "lane": null}),
        ),
        set(&base, "qualifying", json!({"lane": null})),
        set(&base, "qualifying", json!({"format": "every_lane"})),
        set(&base, "qualifying", one_at_a_time.clone()),
        set(
            &set(&base, "qualifying", one_at_a_time),
            "qualifying/lane",
            json!(MAX_LANES),
        ),
        set(&base, "scale", json!(32)),
        set(&base, "scale", json!(1)),
        set(&base, "scale", json!(1000)),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        set(&base, "format", json!("slotpilot.track")),
        set(&base, "version", json!(0)),
        without(&base, "name"),
        without(&base, "mode"),
        without(&base, "finish"),
        without(&base, "pause"),
        set(&base, "name", json!("")),
        set(&base, "mode", json!({"kind": "laps", "laps": 0})),
        set(&base, "mode", json!({"kind": "laps", "laps": -3})),
        set(&base, "mode", json!({"kind": "laps", "laps": 2.5})),
        set(&base, "mode", json!({"kind": "laps"})),
        set(&base, "mode", json!({"kind": "time", "duration_s": 0})),
        set(&base, "mode", json!({"kind": "time", "laps": 10})),
        set(
            &base,
            "mode",
            json!({"kind": "laps", "laps": 10, "duration_s": 60}),
        ),
        set(&base, "mode", json!({"kind": "distance", "laps": 10})),
        set(&base, "mode", json!({"laps": 10})),
        set(&base, "finish", json!("first")),
        set(&base, "time_end", json!("stop")),
        set(&base, "time_end", Value::Null),
        without(&base, "pause/race_clock"),
        set(&base, "pause/running_lap", json!("stops")),
        set(&base, "pause/extra", json!(true)),
        set(&base, "practice", Value::Null),
        set(&base, "practice", json!({"ranking": "fastest"})),
        set(&base, "practice", json!({"time_limit_s": 0})),
        set(&base, "practice", json!({"time_limit_s": -5})),
        set(&base, "practice", json!({"limit_s": 60})),
        set(&base, "qualifying", Value::Null),
        set(
            &base,
            "qualifying",
            json!({"length": {"kind": "laps", "laps": 0}}),
        ),
        set(
            &base,
            "qualifying",
            json!({"length": {"kind": "time", "duration_s": -1}}),
        ),
        set(&base, "qualifying", json!({"format": "one_at_a_time"})),
        set(
            &base,
            "qualifying",
            json!({"format": "one_at_a_time", "lane": null}),
        ),
        set(
            &base,
            "qualifying",
            json!({"format": "one_at_a_time", "lane": 0}),
        ),
        set(
            &base,
            "qualifying",
            json!({"format": "one_at_a_time", "lane": MAX_LANES + 1}),
        ),
        set(
            &base,
            "qualifying",
            json!({"format": "simultaneous", "lane": 1}),
        ),
        set(
            &base,
            "qualifying",
            json!({"format": "every_lane", "lane": 1}),
        ),
        set(&base, "qualifying", json!({"lane": 1})),
        set(&base, "qualifying", json!({"format": "relay"})),
        set(&base, "qualifying", json!({"runs": 2})),
        set(&base, "fuel", json!(true)),
        set(&base, "scale", json!(0)),
        set(&base, "scale", json!(1001)),
        set(&base, "scale", json!(24.5)),
        set(&base, "scale", json!("1:32")),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_meetings() {
    let kind = race();
    let base = race_sample();
    for valid in [
        set(&base, "meeting", Value::Null),
        set(
            &base,
            "meeting",
            json!({"format": "rotation", "rotation": "sequential"}),
        ),
        set(
            &base,
            "meeting",
            json!({"format": "rotation", "rotation": "alternating"}),
        ),
        set(
            &base,
            "meeting",
            json!({"format": "heats_and_final", "seeding": "consecutive"}),
        ),
        set(
            &base,
            "meeting",
            json!({
                "format": "heats_and_final",
                "seeding": "spread",
                "heat_rotation": "alternating",
                "finalists": MAX_LANES,
                "final_rotation": "sequential",
            }),
        ),
        set(
            &base,
            "meeting",
            json!({
                "format": "heats_and_final",
                "seeding": "spread",
                "heat_rotation": null,
                "finalists": null,
                "final_rotation": null,
            }),
        ),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        set(&base, "meeting", json!({})),
        set(&base, "meeting", json!("rotation")),
        set(&base, "meeting", json!({"format": "rotation"})),
        set(
            &base,
            "meeting",
            json!({"format": "rotation", "rotation": "random"}),
        ),
        set(
            &base,
            "meeting",
            json!({"format": "rotation", "rotation": "sequential", "finalists": 2}),
        ),
        set(&base, "meeting", json!({"format": "heats_and_final"})),
        set(
            &base,
            "meeting",
            json!({"format": "heats_and_final", "seeding": "random"}),
        ),
        set(
            &base,
            "meeting",
            json!({"format": "heats_and_final", "seeding": "spread", "finalists": 0}),
        ),
        set(
            &base,
            "meeting",
            json!({"format": "heats_and_final", "seeding": "spread", "finalists": MAX_LANES + 1}),
        ),
        set(
            &base,
            "meeting",
            json!({"format": "heats_and_final", "seeding": "spread", "finalists": 1.5}),
        ),
        set(
            &base,
            "meeting",
            json!({"format": "heats_and_final", "seeding": "spread", "heat_rotation": "up"}),
        ),
        set(
            &base,
            "meeting",
            json!({"format": "heats_and_final", "seeding": "spread", "rotation": "sequential"}),
        ),
        set(&base, "meeting", json!({"format": "knockout"})),
        set(&base, "meeting", json!({"rotation": "sequential"})),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_fuel() {
    let kind = race();
    let base = race_sample();
    let fuel = |value: Value| set(&base, "fuel", value);
    for valid in [
        fuel(Value::Null),
        fuel(json!({"consumption_per_lap": 5})),
        fuel(json!({"consumption_per_lap": 100})),
        fuel(json!({
            "consumption_per_lap": 2.5,
            "low_level": 0,
            "reminders": [],
            "refuel": {"mode": "rate", "per_second": 12.5},
            "delay_s": 0,
            "empty_tank": {"mode": "laps_do_not_count"},
        })),
        fuel(json!({
            "consumption_per_lap": 4,
            "low_level": 100,
            "reminders": [1, 99, 50],
            "refuel": {"mode": "amount", "amount": 100},
            "delay_s": 1.5,
            "empty_tank": {"mode": "penalty", "penalty_s": 3},
            "carry_between_heats": false,
        })),
        fuel(json!({"consumption_per_lap": 4, "refuel": {"mode": "full"}})),
        fuel(json!({"consumption_per_lap": 4, "carry_between_heats": true})),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        fuel(json!({})),
        fuel(json!({"consumption_per_lap": 0})),
        fuel(json!({"consumption_per_lap": 100.5})),
        fuel(json!({"consumption_per_lap": "5"})),
        fuel(json!({"consumption_per_lap": 5, "low_level": -1})),
        fuel(json!({"consumption_per_lap": 5, "low_level": 101})),
        fuel(json!({"consumption_per_lap": 5, "reminders": 20})),
        fuel(json!({"consumption_per_lap": 5, "reminders": [0]})),
        fuel(json!({"consumption_per_lap": 5, "reminders": [100]})),
        fuel(json!({"consumption_per_lap": 5, "reminders": [7.5]})),
        fuel(json!({"consumption_per_lap": 5, "reminders": [20, 20]})),
        fuel(json!({"consumption_per_lap": 5, "refuel": {"mode": "rate"}})),
        fuel(json!({"consumption_per_lap": 5, "refuel": {"mode": "rate", "per_second": 0}})),
        fuel(json!({"consumption_per_lap": 5, "refuel": {"mode": "amount", "amount": 0}})),
        fuel(json!({"consumption_per_lap": 5, "refuel": {"mode": "amount", "amount": 101}})),
        fuel(json!({"consumption_per_lap": 5, "refuel": {"mode": "full", "amount": 5}})),
        fuel(json!({"consumption_per_lap": 5, "refuel": {"mode": "pump"}})),
        fuel(json!({"consumption_per_lap": 5, "delay_s": -1})),
        fuel(json!({"consumption_per_lap": 5, "empty_tank": {"mode": "penalty"}})),
        fuel(json!({"consumption_per_lap": 5, "empty_tank": {"mode": "penalty", "penalty_s": 0}})),
        fuel(json!({"consumption_per_lap": 5, "empty_tank": {"mode": "stop"}})),
        fuel(json!({"consumption_per_lap": 5, "carry_between_heats": null})),
        fuel(json!({"consumption_per_lap": 5, "carry_between_heats": "final"})),
        fuel(json!({"consumption_per_lap": 5, "capacity": 60})),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_tires_and_rain() {
    let kind = race();
    let base = race_sample();
    let tires = |value: Value| set(&base, "tires", value);
    let rain = |value: Value| set(&base, "rain", value);
    for valid in [
        tires(Value::Null),
        tires(json!({})),
        tires(json!({
            "wear_per_lap": 100,
            "worn_level": 0,
            "reminders": [],
            "change_s": 0.5,
            "worn": {"mode": "laps_do_not_count"},
            "wrong_type_penalty_s": 0,
            "rain_tires_dry_factor": 1,
            "carry_between_heats": false,
        })),
        tires(json!({"worn": {"mode": "penalty", "penalty_s": 2}})),
        tires(json!({"worn": {"mode": "rising_penalty", "at_level_s": 0, "at_zero_s": 3}})),
        rain(Value::Null),
        rain(json!({})),
        rain(json!({"random": null, "warning_s": 0})),
        rain(json!({"random": {}})),
        rain(json!({"random": {
            "average_dry_s": 86_400,
            "average_rain_s": 30,
            "shortest_rain_s": 0,
            "shortest_dry_s": 86_400
        }})),
        rain(json!({"random": {"average_dry_s": 600}, "warning_s": 0})),
        // As written up to 0.3.0.
        rain(json!({"random": {"every_s": 60, "chance": 100, "shortest_s": 10, "longest_s": 20}})),
        rain(json!({"random": {"chance": 0}})),
        rain(json!({"tire_change_s": 3, "wrong_type_penalty_s": 0})),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        tires(json!({"wear_per_lap": 0})),
        tires(json!({"wear_per_lap": 101})),
        tires(json!({"worn_level": -1})),
        tires(json!({"reminders": [100]})),
        tires(json!({"reminders": [20, 20]})),
        tires(json!({"change_s": 0})),
        tires(json!({"worn": {"mode": "penalty"}})),
        tires(json!({"worn": {"mode": "penalty", "penalty_s": 0}})),
        tires(json!({"worn": {"mode": "rising_penalty", "at_level_s": 1}})),
        tires(json!({"worn": {"mode": "skid"}})),
        tires(json!({"wrong_type_penalty_s": -1})),
        tires(json!({"rain_tires_dry_factor": 11})),
        tires(json!({"grip": 1})),
        rain(json!({"random": {"every_s": 0}})),
        rain(json!({"random": {"chance": 101}})),
        rain(json!({"random": {"shortest_s": 0}})),
        rain(json!({"random": {"average_dry_s": 0}})),
        rain(json!({"random": {"average_rain_s": 86_401}})),
        rain(json!({"random": {"shortest_rain_s": -1}})),
        rain(json!({"random": {"shortest_dry_s": 86_401}})),
        rain(json!({"random": {"average_dry_s": 600, "every_s": 60}})),
        rain(json!({"random": {"storm": 1}})),
        rain(json!({"warning_s": -1})),
        rain(json!({"tire_change_s": 0})),
        rain(json!({"wrong_type_penalty_s": -1})),
        rain(json!({"storm": true})),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_driving_style() {
    let kind = race();
    let base = race_sample();
    let style = |value: Value| set(&base, "driving_style", value);
    for valid in [
        style(Value::Null),
        style(json!({})),
        style(json!({
            "fuel": false,
            "tires": false,
            "reference": "fastest_of_all",
            "fast_factor": 10,
            "slow_factor": 0.1,
            "slow_percent": 100,
        })),
        style(json!({"reference": "own_best"})),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        style(json!({"fuel": "yes"})),
        style(json!({"reference": "leader"})),
        style(json!({"fast_factor": 0})),
        style(json!({"fast_factor": 11})),
        style(json!({"slow_factor": -1})),
        style(json!({"slow_percent": 0})),
        style(json!({"slow_percent": 101})),
        style(json!({"pace": 1})),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_start_lights() {
    let kind = race();
    let base = race_sample();
    let lights = |value: Value| set(&base, "start_lights", value);
    for valid in [
        lights(Value::Null),
        lights(json!({})),
        lights(json!({
            "race": true,
            "qualifying": false,
            "resume": false,
            "false_start": "report",
        })),
        lights(json!({"false_start": "abort"})),
        lights(json!({"power": false, "roll_out_s": 0})),
        lights(json!({"power": true, "roll_out_s": 3.5})),
        lights(json!({"race": "le_mans", "qualifying": "drag_pro", "resume": "race_control"})),
        lights(json!({"race": "f1", "qualifying": "traffic_light", "resume": "drag_sportsman"})),
        lights(json!({"race": false, "qualifying": true, "resume": "f1"})),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        lights(json!(true)),
        lights(json!({"race": "yes"})),
        lights(json!({"race": "F1"})),
        lights(json!({"race": null})),
        lights(json!({"qualifying": "le_mans"})),
        lights(json!({"resume": "le_mans"})),
        lights(json!({"resume": 1})),
        lights(json!({"false_start": "penalty"})),
        lights(json!({"green_s": 3})),
        lights(json!({"power": "on"})),
        lights(json!({"roll_out_s": -1})),
        lights(json!({"roll_out_s": null})),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_penalties() {
    let kind = race();
    let base = race_sample();
    let penalties = |value: Value| set(&base, "penalties", value);
    for valid in [
        penalties(Value::Null),
        penalties(json!({})),
        penalties(json!({
            "stop_and_go": {"stand_s": 2.5, "within_laps": 0, "replacement_s": 30},
            "catalog": [
                {"name": "Pushing", "penalty": {"kind": "time", "time_s": 5}},
                {"name": "Cutting", "penalty": {"kind": "laps", "laps": 2}},
                {"name": "Drive-through", "penalty": {"kind": "stop_and_go"}},
                {"name": "Black flag", "penalty": {"kind": "disqualified"}},
            ],
            "false_start": {"kind": "time", "time_s": 10},
            "chaos": {"kind": "laps", "laps": 1},
        })),
        penalties(json!({"stop_and_go": {}})),
        penalties(json!({"chaos": {"kind": "disqualified"}})),
        penalties(json!({"chaos": null, "false_start": null})),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        penalties(json!(true)),
        penalties(json!({"auto": {}})),
        penalties(json!({"stop_and_go": {"stand_s": 0}})),
        penalties(json!({"stop_and_go": {"within_laps": -1}})),
        penalties(json!({"stop_and_go": {"within_laps": 1.5}})),
        penalties(json!({"stop_and_go": {"replacement_s": 0}})),
        penalties(json!({"stop_and_go": {"drive_s": 3}})),
        penalties(json!({"catalog": [{"name": " ", "penalty": {"kind": "stop_and_go"}}]})),
        penalties(json!({"catalog": [{"penalty": {"kind": "stop_and_go"}}]})),
        penalties(json!({"catalog": [{"name": "X"}]})),
        penalties(json!({"catalog": [{"name": "X", "penalty": {"kind": "laps", "laps": 0}}]})),
        penalties(json!({"catalog": [{"name": "X", "penalty": {"kind": "time", "time_s": -1}}]})),
        penalties(json!({"false_start": {"kind": "time"}})),
        penalties(json!({"false_start": {"kind": "warning"}})),
        penalties(json!({"chaos": {"kind": "stop_and_go", "time_s": 3}})),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_pit_stops() {
    let kind = race();
    let base = race_sample();
    let pit_stops = |value: Value| set(&base, "pit_stops", value);
    for valid in [
        pit_stops(Value::Null),
        pit_stops(json!({})),
        pit_stops(json!({
            "min_stand_s": 2.5,
            "max": {"stops": 3, "then": {"kind": "no_refuel"}},
            "min": {"stops": 1, "penalty": {"kind": "time", "time_s": 10}},
        })),
        pit_stops(json!({
            "max": {"stops": 2, "then": {"kind": "penalty", "penalty": {"kind": "disqualified"}}},
            "min": null,
        })),
        pit_stops(
            json!({"max": null, "min": {"stops": 2, "penalty": {"kind": "laps", "laps": 1}}}),
        ),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        pit_stops(json!(true)),
        pit_stops(json!({"limit": 3})),
        pit_stops(json!({"min_stand_s": 0})),
        pit_stops(json!({"max": {"stops": 0, "then": {"kind": "no_refuel"}}})),
        pit_stops(json!({"max": {"stops": 1.5, "then": {"kind": "no_refuel"}}})),
        pit_stops(json!({"max": {"stops": 2}})),
        pit_stops(json!({"max": {"stops": 2, "then": {"kind": "penalty"}}})),
        pit_stops(
            json!({"max": {"stops": 2, "then": {"kind": "no_refuel", "penalty": {"kind": "disqualified"}}}}),
        ),
        pit_stops(json!({"min": {"stops": 0, "penalty": {"kind": "disqualified"}}})),
        pit_stops(json!({"min": {"stops": 1}})),
        pit_stops(json!({"min": {"stops": 1, "penalty": {"kind": "time", "time_s": 0}}})),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_lanes_off_at_the_finish() {
    let kind = race();
    let base = race_sample();
    let off = |value: Value| set(&base, "lane_off_at_finish", value);
    for valid in [
        off(Value::Null),
        off(json!({})),
        off(json!({"delay_s": 0})),
        off(json!({"delay_s": 2.5})),
        off(json!({"delay_s": 60})),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        off(json!(true)),
        off(json!(2)),
        off(json!({"delay_s": null})),
        off(json!({"delay_s": -1})),
        off(json!({"delay_s": 60.5})),
        off(json!({"delay_s": 2, "power": false})),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_bouncing_sensors() {
    let kind = track();
    let base = track_sample();
    let rule = |value: Value| set(&base, "sensor_bounce", value);
    for valid in [
        rule(Value::Null),
        rule(json!({})),
        rule(json!({"rejections": 0, "laps": 1})),
        rule(json!({"rejections": 100, "laps": 100})),
        rule(json!({"laps": 8})),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        rule(json!(true)),
        rule(json!(2)),
        rule(json!({"rejections": null})),
        rule(json!({"rejections": -1})),
        rule(json!({"rejections": 101})),
        rule(json!({"rejections": 1.5})),
        rule(json!({"laps": 0})),
        rule(json!({"laps": 101})),
        rule(json!({"laps": 5, "window": 3})),
    ] {
        kind.agree(&invalid, false);
    }
    let kind = race();
    let base = race_sample();
    let notice = |value: Value| set(&base, "sensor_bounce_notice", value);
    for valid in [notice(json!(true)), notice(json!(false))] {
        kind.agree(&valid, true);
    }
    for invalid in [notice(Value::Null), notice(json!(1)), notice(json!("off"))] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_the_marks_per_lap() {
    let kind = track();
    let base = track_sample();
    let marks = |value: Value| set(&base, "marks_per_lap", value);
    for valid in [base.clone(), marks(json!(1)), marks(json!(100_000))] {
        kind.agree(&valid, true);
    }
    for invalid in [
        marks(Value::Null),
        marks(json!(0)),
        marks(json!(-1)),
        marks(json!(12.5)),
        marks(json!(100_001)),
        marks(json!("120")),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_starting_when_everyone_is_ready() {
    let kind = race();
    let base = race_sample();
    let ready = |value: Value| set(&base, "start_when_ready", value);
    for valid in [base.clone(), ready(json!(true)), ready(json!(false))] {
        kind.agree(&valid, true);
    }
    for invalid in [ready(Value::Null), ready(json!(1)), ready(json!("on"))] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_knockout_races() {
    let kind = race();
    let base = race_sample();
    let knockout = |value: Value| set(&base, "knockout", value);
    for valid in [
        knockout(Value::Null),
        knockout(json!({"every": {"kind": "laps", "laps": 5}})),
        knockout(
            json!({"every": {"kind": "time", "duration_s": 120}, "warn_laps": 0, "warn_s": 0}),
        ),
        knockout(json!({"every": {"kind": "laps", "laps": 1}, "warn_laps": 3, "warn_s": 12.5})),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        knockout(json!({})),
        knockout(json!(5)),
        knockout(json!({"every": {"kind": "laps", "laps": 0}})),
        knockout(json!({"every": {"kind": "time", "duration_s": 0}})),
        knockout(json!({"every": {"kind": "laps", "laps": 5}, "warn_laps": -1})),
        knockout(json!({"every": {"kind": "laps", "laps": 5}, "warn_s": -1})),
        knockout(json!({"every": {"kind": "laps", "laps": 5}, "extra": 1})),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_pursuit_races() {
    let kind = race();
    let base = race_sample();
    let pursuit = |value: Value| set(&base, "pursuit", value);
    for valid in [
        pursuit(Value::Null),
        pursuit(json!({"order": "pursuit"})),
        pursuit(json!({"order": "handicap", "max_gap_s": 12.5})),
        pursuit(json!({"order": "pursuit", "max_gap_s": 300})),
        pursuit(json!({"order": "handicap", "max_gap_s": 0.001})),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        pursuit(json!({})),
        pursuit(json!(true)),
        pursuit(json!("pursuit")),
        pursuit(json!({"order": "fastest"})),
        pursuit(json!({"order": null})),
        pursuit(json!({"order": "pursuit", "max_gap_s": 0})),
        pursuit(json!({"order": "pursuit", "max_gap_s": -1})),
        pursuit(json!({"order": "pursuit", "max_gap_s": 300.5})),
        pursuit(json!({"order": "pursuit", "max_gap_s": null})),
        pursuit(json!({"order": "pursuit", "extra": 1})),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn a_written_pursuit_race_matches_the_schema() {
    for section in [
        json!({"order": "pursuit"}),
        json!({"order": "handicap", "max_gap_s": 45.5}),
    ] {
        let profile =
            RaceProfile::from_json("x", &set(&race_sample(), "pursuit", section).to_string())
                .unwrap();
        let written: Value = serde_json::from_str(&profile.to_json()).unwrap();
        assert!(written["pursuit"].is_object());
        race().agree(&written, true);
    }
}

#[test]
fn schema_and_parser_agree_on_the_ranking_of_a_race() {
    let kind = race();
    let base = race_sample();
    let ranking = |value: Value| set(&base, "ranking", value);
    for valid in [ranking(json!("distance")), ranking(json!("consistency"))] {
        kind.agree(&valid, true);
    }
    for invalid in [
        ranking(Value::Null),
        ranking(json!(1)),
        ranking(json!("spread")),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_driver_changes() {
    let kind = race();
    let base = race_sample();
    let changes = |value: Value| set(&base, "driver_changes", value);
    for valid in [
        changes(Value::Null),
        changes(json!({})),
        changes(json!({"plan": null})),
        changes(json!({"plan": {"every_s": 600}})),
        changes(json!({"plan": {"every_s": 600, "warn_s": 0}})),
        changes(json!({"plan": {"every_s": 90.5, "warn_s": 30}})),
        changes(json!({"procedure": {"kind": "on_track"}})),
        changes(json!({"procedure": {"kind": "pit"}, "plan": {"every_s": 600}})),
        changes(json!({"procedure": {"kind": "power_off", "off_s": 4.5}})),
        changes(json!({
            "min_changes": {"changes": 2, "then": {"kind": "warn"}},
            "max_stint": {"stint_s": 1200, "then": {"kind": "penalty", "penalty": {"kind": "stop_and_go"}}},
            "min_share": {"percent": 25, "then": {"kind": "penalty", "penalty": {"kind": "time", "time_s": 10}}},
        })),
        changes(
            json!({"procedure": null, "min_changes": null, "max_stint": null, "min_share": null}),
        ),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        changes(json!(true)),
        changes(json!({"every_s": 60})),
        changes(json!({"plan": {}})),
        changes(json!({"plan": {"every_s": 0}})),
        changes(json!({"plan": {"every_s": 60, "warn_s": -1}})),
        changes(json!({"plan": {"every_s": 60, "after": 3}})),
        changes(json!({"procedure": {"kind": "swap"}})),
        changes(json!({"procedure": {"kind": "power_off"}})),
        changes(json!({"procedure": {"kind": "power_off", "off_s": 0}})),
        changes(json!({"procedure": {"kind": "pit", "off_s": 2}})),
        changes(json!({"min_changes": {"changes": 0, "then": {"kind": "warn"}}})),
        changes(json!({"min_changes": {"changes": 2}})),
        changes(json!({"max_stint": {"stint_s": 0, "then": {"kind": "warn"}}})),
        changes(json!({"max_stint": {"stint_s": 60, "then": {"kind": "penalty"}}})),
        changes(json!({"min_share": {"percent": 101, "then": {"kind": "warn"}}})),
        changes(json!({"min_share": {"percent": 0, "then": {"kind": "warn"}}})),
        changes(json!({"min_share": {"percent": 20.5, "then": {"kind": "warn"}}})),
        changes(
            json!({"min_share": {"percent": 20, "then": {"kind": "warn", "penalty": {"kind": "disqualified"}}}}),
        ),
    ] {
        kind.agree(&invalid, false);
    }
}

const RESULT_SCHEMA: &str = include_str!("../../../schemas/slotpilot.result.v1.schema.json");

fn result_sample() -> slotpilot_store::RaceResult {
    use slotpilot_store::{
        PassStatus, RESULT_FORMAT, RESULT_VERSION, RaceResult, ResultCar, ResultDriver,
        ResultEntry, ResultEvent, ResultEventKind, ResultHeat, ResultKind, ResultLane,
        ResultLength, ResultProfile, ResultRound, ResultTrack,
    };
    let mut result = RaceResult {
        gauges: None,
        metre_lap_end: true,
        marks_per_lap: Some(120),
        bracket: None,
        rain: Vec::new(),
        format: RESULT_FORMAT.to_owned(),
        version: RESULT_VERSION,
        kind: ResultKind::Heat,
        heat: Some(ResultHeat {
            number: 2,
            round: ResultRound::Final,
        }),
        started_at: "2026-12-06T14:00:00Z".to_owned(),
        ended_at: "2026-12-06T14:05:00Z".to_owned(),
        track: ResultTrack {
            uuid: slotpilot_store::parse_uuid("7d0f3f2a-6a0b-4c9e-9a53-1f0f7f0b8a11"),
            lanes: vec![
                ResultLane {
                    name: Some("Inside".to_owned()),
                    color: "#ef4444".to_owned(),
                    length_cm: Some(1_240),
                },
                ResultLane {
                    name: None,
                    color: "#3b82f6".to_owned(),
                    length_cm: None,
                },
            ],
            ..ResultTrack::named("home", "Home")
        },
        race_profile: ResultProfile {
            id: "laps-10".to_owned(),
            name: "10 laps".to_owned(),
        },
        mini: false,
        length: Some(ResultLength::Time { duration_s: 300.0 }),
        entries: vec![
            ResultEntry {
                runs: Vec::new(),
                reaction_s: Some(0.312),
                start_gap_s: Some(2.5),
                metre_lap: Some(47),
                levels: None,
                shared_place: None,
                knocked_out: None,
                tires: None,
                position: 1,
                lane: Some(2),
                driver: Some(ResultDriver {
                    id: 7,
                    name: "Anna".to_owned(),
                    short_name: "ANN".to_owned(),
                    birth_year: None,
                }),
                car: Some(ResultCar {
                    id: 3,
                    name: "GT3".to_owned(),
                }),
                laps: 2,
                time_s: Some(8.1),
                best_lap_s: Some(4.0),
                penalty_s: 0.0,
                finished: true,
                heats: None,
                seed: Some(1),
                lap_times_s: vec![4.1, 4.0],
                timed_laps: Vec::new(),
                laps_off_pace: Vec::new(),
                lap_timing: Vec::new(),
                scale: None,
                pit_stops: Vec::new(),
                disqualified: false,
                named_best_lap_s: None,
                untimed_laps: 0,
                laps_deducted: 0,
                team: None,
                drivers: Vec::new(),
                driver_changes: Vec::new(),
                lap_drivers: Vec::new(),
            },
            ResultEntry {
                runs: Vec::new(),
                reaction_s: None,
                start_gap_s: None,
                metre_lap: None,
                levels: None,
                shared_place: None,
                knocked_out: None,
                tires: None,
                position: 2,
                lane: None,
                driver: None,
                car: None,
                laps: 0,
                time_s: None,
                best_lap_s: None,
                penalty_s: 2.5,
                finished: false,
                heats: Some(3),
                seed: None,
                lap_times_s: vec![],
                timed_laps: Vec::new(),
                laps_off_pace: Vec::new(),
                lap_timing: Vec::new(),
                scale: None,
                pit_stops: Vec::new(),
                disqualified: false,
                named_best_lap_s: None,
                untimed_laps: 0,
                laps_deducted: 0,
                team: None,
                drivers: Vec::new(),
                driver_changes: Vec::new(),
                lap_drivers: Vec::new(),
            },
        ],
        events: vec![
            ResultEvent {
                run: None,
                lanes: Vec::new(),
                tires: None,
                kind: ResultEventKind::DrivingShareShort,
                at_s: 300.0,
                lap: 40,
                lane: Some(1),
                time_s: None,
                duration_s: None,
                position: None,
                pass: None,
                place: None,
                penalty: None,
                correction: None,
                sector: None,
                speed_m_s: None,
                driver: Some(2),
                device: None,
                by: None,
            },
            ResultEvent {
                run: None,
                lanes: Vec::new(),
                tires: None,
                kind: ResultEventKind::Chaos,
                at_s: 3.2,
                lap: 1,
                lane: None,
                time_s: None,
                duration_s: None,
                position: None,
                pass: None,
                place: None,
                penalty: None,
                correction: None,
                sector: None,
                speed_m_s: None,
                driver: None,
                device: Some(slotpilot_store::ResultDevice {
                    id: slotpilot_store::DeviceId::new("relays").unwrap(),
                    name: "Relay board".into(),
                }),
                by: None,
            },
            ResultEvent {
                run: None,
                lanes: Vec::new(),
                tires: None,
                kind: ResultEventKind::Countdown,
                at_s: -5.9,
                lap: 0,
                lane: None,
                time_s: None,
                duration_s: None,
                position: None,
                pass: None,
                place: None,
                penalty: None,
                correction: None,
                sector: None,
                speed_m_s: None,
                driver: None,
                device: None,
                by: Some(slotpilot_store::CommandGiver {
                    name: "Overlay".into(),
                    token: true,
                }),
            },
            ResultEvent {
                run: None,
                lanes: Vec::new(),
                tires: None,
                kind: ResultEventKind::Pass,
                at_s: 4.1,
                lap: 1,
                lane: Some(2),
                time_s: Some(4.1),
                duration_s: None,
                position: None,
                pass: Some(PassStatus::Lap),
                place: None,
                penalty: None,
                correction: None,
                sector: None,
                speed_m_s: None,
                driver: None,
                device: None,
                by: None,
            },
            ResultEvent {
                run: None,
                lanes: Vec::new(),
                tires: None,
                kind: ResultEventKind::Finished,
                at_s: 8.1,
                lap: 2,
                lane: Some(2),
                time_s: Some(4.0),
                duration_s: Some(1.5),
                position: Some(1),
                pass: None,
                place: None,
                penalty: None,
                correction: None,
                sector: None,
                speed_m_s: None,
                driver: None,
                device: None,
                by: None,
            },
            ResultEvent {
                run: None,
                lanes: Vec::new(),
                tires: None,
                kind: ResultEventKind::Refuel,
                at_s: 9.5,
                lap: 2,
                lane: Some(1),
                time_s: None,
                duration_s: Some(3.0),
                position: None,
                pass: None,
                place: Some(slotpilot_store::RefuelPlace::Sensor),
                penalty: None,
                correction: None,
                sector: None,
                speed_m_s: None,
                driver: None,
                device: None,
                by: None,
            },
            ResultEvent {
                run: None,
                lanes: Vec::new(),
                tires: None,
                kind: ResultEventKind::Pass,
                at_s: 1.2,
                lap: 1,
                lane: Some(1),
                time_s: None,
                duration_s: None,
                position: None,
                pass: Some(PassStatus::BeforeGreen),
                place: None,
                penalty: None,
                correction: None,
                sector: None,
                speed_m_s: None,
                driver: None,
                device: None,
                by: None,
            },
            ResultEvent {
                run: None,
                lanes: Vec::new(),
                tires: None,
                kind: ResultEventKind::LaneGreen,
                at_s: 2.5,
                lap: 1,
                lane: Some(1),
                time_s: None,
                duration_s: None,
                position: None,
                pass: None,
                place: None,
                penalty: None,
                correction: None,
                sector: None,
                speed_m_s: None,
                driver: None,
                device: None,
                by: None,
            },
            ResultEvent {
                run: None,
                lanes: Vec::new(),
                tires: None,
                kind: ResultEventKind::Reaction,
                at_s: 0.312,
                lap: 0,
                lane: Some(2),
                time_s: Some(0.312),
                duration_s: None,
                position: None,
                pass: None,
                place: None,
                penalty: None,
                correction: None,
                sector: None,
                speed_m_s: None,
                driver: None,
                device: None,
                by: None,
            },
        ],
        penalties: Vec::new(),
        corrections: Vec::new(),
        standings_after: Vec::new(),
        ranking: Default::default(),
    };
    // As if it were a heat: the standings after it, without lanes.
    let mut standing = result.entries[0].clone();
    standing.lane = None;
    standing.lap_times_s = Vec::new();
    standing.heats = Some(1);
    result.standings_after = vec![standing];
    result
}

#[test]
fn a_result_file_with_the_name_of_its_run_matches_the_schema() {
    let validator = validator(RESULT_SCHEMA);
    let result = result_sample();
    let named: Value =
        serde_json::from_str(&result.to_file_json(Some("Club race December"))).unwrap();
    assert!(validator.is_valid(&named), "{named:#}");
    let long = "x".repeat(slotpilot_store::MAX_RUN_NAME_CHARS + 1);
    assert!(!validator.is_valid(&set(&named, "/name", json!(long))));
    assert!(!validator.is_valid(&set(&named, "/name", json!(3))));
    // The parser takes what the schema takes.
    let (read, name) = slotpilot_store::RaceResult::from_file(&named).unwrap();
    assert_eq!(read, result);
    assert_eq!(name.as_deref(), Some("Club race December"));
}

#[test]
fn the_track_of_a_result_file_says_only_what_a_track_can_be() {
    use slotpilot_store::{MAX_LANES, MAX_RESULT_LANE_NAME_CHARS, RaceResult, foreign_result_fits};
    let validator = validator(RESULT_SCHEMA);
    let file: Value = serde_json::from_str(&result_sample().to_json()).unwrap();
    // The schema and the check beside it agree.
    let agree = |track: &str, value: Value, valid: bool| {
        let file = set(&file, track, value);
        assert_eq!(validator.is_valid(&file), valid, "{}", file["track"]);
        let fits =
            RaceResult::from_file(&file).is_ok_and(|(result, _)| foreign_result_fits(&result));
        assert_eq!(fits, valid, "{}", file["track"]);
    };
    // As results were saved before.
    agree("/track", json!({"id": "home", "name": "Home"}), true);
    for uuid in [
        json!("mine"),
        json!(7),
        json!("7d0f3f2a6a0b4c9e9a531f0f7f0b8a11"),
    ] {
        agree("/track/uuid", uuid, false);
    }
    let lane = json!({"color": "#EF4444"});
    agree("/track/lanes", json!(vec![&lane; MAX_LANES]), true);
    agree("/track/lanes", json!(vec![&lane; MAX_LANES + 1]), false);
    for color in [
        "red",
        "#ef444",
        "#ef44445",
        "#gg0000",
        "#ef4444\n",
        "var(--x)",
    ] {
        agree("/track/lanes/0/color", json!(color), false);
    }
    let named = |chars| json!("x".repeat(chars));
    agree(
        "/track/lanes/0/name",
        named(MAX_RESULT_LANE_NAME_CHARS),
        true,
    );
    agree(
        "/track/lanes/0/name",
        named(MAX_RESULT_LANE_NAME_CHARS + 1),
        false,
    );
    for length in [json!(0), json!(-1), json!(1.5), json!(4_294_967_296_u64)] {
        agree("/track/lanes/0/length_cm", length, false);
    }
    agree("/track/lanes/0", json!({"name": "Inside"}), false);
    agree(
        "/track/lanes/0",
        json!({"color": "#ef4444", "sensor": 1}),
        false,
    );
    agree(
        "/track",
        json!({"id": "home", "name": "Home", "logo": "x"}),
        false,
    );
}

#[test]
fn a_result_file_has_no_more_entries_than_a_run_can_have() {
    let schema: Value = serde_json::from_str(RESULT_SCHEMA).unwrap();
    for list in ["entries", "standings_after"] {
        let most = schema["properties"][list]["maxItems"].as_u64();
        assert_eq!(
            most,
            Some(slotpilot_store::MAX_RESULT_ENTRIES as u64),
            "{list}"
        );
    }
    let validator = validator(RESULT_SCHEMA);
    let file: Value = serde_json::from_str(&result_sample().to_json()).unwrap();
    let entry = file["entries"][0].clone();
    let with = |count: usize| set(&file, "/entries", json!(vec![entry.clone(); count]));
    assert!(validator.is_valid(&with(slotpilot_store::MAX_RESULT_ENTRIES)));
    assert!(!validator.is_valid(&with(slotpilot_store::MAX_RESULT_ENTRIES + 1)));
}

#[test]
fn written_results_match_the_schema() {
    let validator = validator(RESULT_SCHEMA);
    let mut result = result_sample();
    let check = |result: &slotpilot_store::RaceResult| {
        let value: Value = serde_json::from_str(&result.to_json()).unwrap();
        assert!(validator.is_valid(&value), "{value:#}");
    };
    check(&result);
    // With the gauges of fuel and tires and what they showed.
    result.gauges = Some(slotpilot_store::ResultGauges {
        fuel: Some(slotpilot_store::ResultFuelGauge {
            per_lap: 2.5,
            low_level: 20.0,
            reminders: vec![20, 10],
            by_style: true,
        }),
        tires: Some(slotpilot_store::ResultTireGauge {
            per_lap: 1.5,
            worn_level: 20.0,
            reminders: Vec::new(),
            change_s: 3.0,
            by_style: false,
            wear: true,
        }),
    });
    result.entries[0].levels = Some(slotpilot_store::ResultLevels {
        start: slotpilot_store::ResultLevel {
            fuel: Some(100.0),
            tires: Some(80.0),
        },
        laps: vec![slotpilot_store::ResultLapLevel {
            at_s: 4.2,
            fuel: Some(97.5),
            tires: Some(78.5),
            pace: Some(1.12),
        }],
        refuels: vec![slotpilot_store::ResultRefuel {
            from_s: 5.2,
            to_s: 7.0,
            from: 97.5,
            to: 100.0,
        }],
    });
    check(&result);
    let mut value: Value = serde_json::from_str(&result.to_json()).unwrap();
    value["entries"][0]["levels"]["laps"][0]["fuel"] = json!(101);
    assert!(!validator.is_valid(&value), "a level above 100 %");
    // Tires that only had a type.
    if let Some(tires) = result.gauges.as_mut().and_then(|g| g.tires.as_mut()) {
        tires.wear = false;
    }
    check(&result);
    result.gauges = None;
    result.entries[0].levels = None;
    result.ranking = slotpilot_store::ResultRanking::Consistency;
    check(&result);
    result.ranking = slotpilot_store::ResultRanking::Knockout;
    result.entries[0].knocked_out = Some(slotpilot_store::ResultKnockout {
        lap: 3,
        at_s: 61.5,
        section: 2,
    });
    check(&result);
    result.entries[0].knocked_out = None;
    result.ranking = slotpilot_store::ResultRanking::Bracket;
    result.entries[1].shared_place = Some(slotpilot_store::ResultSharedPlace { from: 2, to: 3 });
    let entrant = |driver, seed| slotpilot_store::ResultDuelSide::Entrant {
        driver,
        seed,
        laps: 8,
        time_s: Some(41.5),
        disqualified: seed == 3,
    };
    result.bracket = Some(slotpilot_store::ResultBracket {
        rounds: 2,
        duels: vec![
            slotpilot_store::ResultDuel {
                round: 1,
                third_place: false,
                sides: vec![entrant(7, 1), slotpilot_store::ResultDuelSide::Bye],
                heats: Vec::new(),
                winner: Some(0),
            },
            slotpilot_store::ResultDuel {
                round: 2,
                third_place: true,
                sides: vec![entrant(8, 2), entrant(9, 3)],
                heats: vec![3, 4],
                winner: None,
            },
            slotpilot_store::ResultDuel {
                round: 2,
                third_place: false,
                sides: vec![entrant(7, 1), slotpilot_store::ResultDuelSide::Open],
                heats: Vec::new(),
                winner: None,
            },
        ],
    });
    check(&result);
    result.bracket = None;
    result.entries[1].shared_place = None;
    result.ranking = slotpilot_store::ResultRanking::Distance;
    result.kind = slotpilot_store::ResultKind::Practice;
    result.heat = None;
    result.length = None;
    check(&result);
    result.length = Some(slotpilot_store::ResultLength::Laps { laps: 10 });
    check(&result);
    result.kind = slotpilot_store::ResultKind::Race;
    result.mini = true;
    // A chaos button that two lanes share.
    let mut shared = result.events[1].clone();
    assert_eq!(shared.kind, slotpilot_store::ResultEventKind::Chaos);
    shared.lane = Some(1);
    shared.lanes = vec![1, 2];
    result.events.push(shared);
    check(&result);
    let mut record = result.events[0].clone();
    record.kind = slotpilot_store::ResultEventKind::TrackRecord;
    record.time_s = Some(3.95);
    result.events.push(record);
    let mut sector = result.events[0].clone();
    sector.kind = slotpilot_store::ResultEventKind::Sector;
    sector.lane = Some(1);
    sector.sector = Some(2);
    result.events.push(sector.clone());
    let mut sector_time = sector.clone();
    sector_time.kind = slotpilot_store::ResultEventKind::SectorTime;
    sector_time.time_s = Some(1.234);
    result.events.push(sector_time);
    let mut bounce = result.events[0].clone();
    bounce.kind = slotpilot_store::ResultEventKind::SensorBounce;
    bounce.lane = Some(2);
    bounce.pass = None;
    result.events.push(bounce);
    for kind in [
        slotpilot_store::ResultEventKind::Speed,
        slotpilot_store::ResultEventKind::TopSpeed,
    ] {
        let mut speed = sector.clone();
        speed.kind = kind;
        speed.sector = None;
        speed.speed_m_s = Some(4.5);
        result.events.push(speed);
    }
    result.entries[0].lap_timing = vec![
        slotpilot_store::ResultLapTiming {
            lap: 1,
            sectors_s: vec![Some(1.5), None, Some(2.25)],
            top_speed_m_s: Some(4.5),
        },
        slotpilot_store::ResultLapTiming {
            lap: 3,
            sectors_s: Vec::new(),
            top_speed_m_s: Some(3.75),
        },
    ];
    result.entries[0].scale = Some(32);
    result.entries[0].team = Some(slotpilot_store::ResultTeam {
        id: Some(4),
        name: "Team".to_owned(),
        short_name: "TEA".to_owned(),
    });
    result.entries[0].drivers = vec![slotpilot_store::ResultDriver {
        id: 8,
        name: "Bea".to_owned(),
        short_name: "BEA".to_owned(),
        birth_year: Some(1987),
    }];
    result.entries[0].driver_changes = vec![slotpilot_store::ResultDriverChange {
        at_s: 5.0,
        lap: 2,
        driver: 8,
    }];
    result.entries[0].lap_drivers = vec![7, 8];
    result.entries[1].team = Some(slotpilot_store::ResultTeam {
        id: None,
        name: "Anna / Bea".to_owned(),
        short_name: "A/B".to_owned(),
    });
    result.entries[0].pit_stops = vec![slotpilot_store::ResultPitStop {
        lap: 2,
        at_s: 8.0,
        stood_s: 2.5,
    }];
    let mut pit_stop = sector.clone();
    pit_stop.kind = slotpilot_store::ResultEventKind::PitStop;
    pit_stop.sector = None;
    pit_stop.duration_s = Some(2.5);
    pit_stop.place = Some(slotpilot_store::RefuelPlace::Zone);
    result.events.push(pit_stop);
    check(&result);
    // A result always has its events, if none.
    let mut without: Value = serde_json::from_str(&result.to_json()).unwrap();
    without.as_object_mut().unwrap().remove("events");
    assert!(!validator.is_valid(&without), "{without:#}");
}

/// The sample with penalties of every kind, given after the run.
fn penalised_sample() -> slotpilot_store::RaceResult {
    use slotpilot_store::{PenaltyTarget, ResultPenaltyKind};
    let mut result = result_sample();
    let first = &result.entries[0];
    let target = PenaltyTarget {
        run: None,
        lane: first.lane,
        driver: first.driver.as_ref().map(|driver| driver.id),
    };
    for penalty in [
        ResultPenaltyKind::Time { time_ms: 2_500 },
        ResultPenaltyKind::Laps { laps: 1 },
        ResultPenaltyKind::StopAndGo {
            replacement_ms: 10_000,
        },
        ResultPenaltyKind::Disqualified {},
    ] {
        result
            .give_penalty(target, penalty, Some("Catalog".to_owned()))
            .unwrap();
    }
    result.revoke_penalty(0).unwrap();
    result
}

#[test]
fn results_with_penalties_match_the_schema() {
    let validator = validator(RESULT_SCHEMA);
    let value: Value = serde_json::from_str(&penalised_sample().to_json()).unwrap();
    assert!(
        value["penalties"]
            .as_array()
            .is_some_and(|all| all.len() == 4)
    );
    assert!(validator.is_valid(&value), "{value:#}");
}

/// An imported qualifying whose named best lap a penalty struck.
#[test]
fn a_struck_best_lap_without_lap_times_matches_the_schema() {
    use slotpilot_store::{PenaltyTarget, ResultKind, ResultPenaltyKind};
    let mut result = result_sample();
    result.kind = ResultKind::Qualifying;
    let entry = &mut result.entries[0];
    entry.lap_times_s = Vec::new();
    (entry.laps, entry.untimed_laps) = (5, 5);
    entry.best_lap_s = Some(4.0);
    let target = PenaltyTarget {
        run: None,
        lane: entry.lane,
        driver: entry.driver.as_ref().map(|driver| driver.id),
    };
    let strike = ResultPenaltyKind::Laps { laps: 1 };
    result.give_penalty(target, strike, None).unwrap();
    let value: Value = serde_json::from_str(&result.to_json()).unwrap();
    let entries = value["entries"].as_array().unwrap();
    assert!(entries.iter().any(|entry| {
        entry["named_best_lap_s"] == json!(4.0) && entry["best_lap_s"] == Value::Null
    }));
    assert!(validator(RESULT_SCHEMA).is_valid(&value), "{value:#}");
}

/// The sample with a correction of every kind, the first taken back.
fn corrected_sample() -> slotpilot_store::RaceResult {
    use slotpilot_store::{ResultCorrection, ResultCorrectionKind, ResultEvent, ResultEventKind};
    let mut result = result_sample();
    result.entries[0].timed_laps = vec![slotpilot_store::ResultTimedLap {
        time_s: 4.1,
        end_s: 4.1,
        off_pace: true,
    }];
    result.entries[0].laps_off_pace = vec![1];
    let first = result.entries[0].clone();
    for (id, correction) in [
        ResultCorrectionKind::SplitLap { lap: 1 },
        ResultCorrectionKind::RemoveLap { lap: 2 },
        ResultCorrectionKind::SetLapTime {
            lap: 1,
            time_ms: 4_250,
        },
        ResultCorrectionKind::AdjustLaps { laps: -1 },
    ]
    .into_iter()
    .enumerate()
    {
        result.corrections.push(ResultCorrection {
            run: None,
            id,
            lane: first.lane,
            driver: first.driver.clone(),
            correction,
            revoked: id == 0,
            at_s: Some(12.5),
        });
    }
    let mut event = result.events[0].clone();
    event.kind = ResultEventKind::Correction;
    event.lane = first.lane;
    event.correction = Some(1);
    result.events.push(ResultEvent {
        kind: ResultEventKind::CorrectionRevoked,
        correction: Some(0),
        ..event.clone()
    });
    result.events.push(event);
    result
}

#[test]
fn the_result_of_a_practice_whose_drivers_changed_matches_the_schema() {
    let mut result = result_sample();
    result.kind = slotpilot_store::ResultKind::Practice;
    result.heat = None;
    let stint = |run, laps, car| slotpilot_store::ResultRun {
        run,
        lane: 2,
        laps,
        timed_laps: 0,
        car,
        without_car: run == 5,
    };
    let other = slotpilot_store::ResultCar {
        id: 5,
        name: "Another".to_owned(),
    };
    let laps = result.entries[0].lap_times_s.len();
    result.entries[0].timed_laps = Vec::new();
    result.entries[0].runs = vec![
        stint(1, laps, None),
        stint(4, 0, Some(other)),
        stint(5, 0, None),
    ];
    let template = result.events[0].clone();
    for kind in [
        slotpilot_store::ResultEventKind::PutOnLane,
        slotpilot_store::ResultEventKind::TakenOffLane,
    ] {
        result.events.push(slotpilot_store::ResultEvent {
            kind,
            lane: Some(2),
            driver: Some(7),
            run: Some(4),
            ..template.clone()
        });
    }
    let json: Value = serde_json::from_str(&result.to_json()).unwrap();
    let validator = validator(RESULT_SCHEMA);
    let errors: Vec<_> = validator
        .iter_errors(&json)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let (read, _) = slotpilot_store::RaceResult::from_file(&json).unwrap();
    assert_eq!(read, result);
}

#[test]
fn the_result_of_a_qualifying_of_several_runs_matches_the_schema() {
    let mut result = corrected_sample();
    result.kind = slotpilot_store::ResultKind::Qualifying;
    result.entries[0].runs = vec![slotpilot_store::ResultRun {
        run: 2,
        lane: 2,
        laps: result.entries[0].lap_times_s.len(),
        timed_laps: result.entries[0].timed_laps.len(),
        car: None,
        without_car: false,
    }];
    for correction in &mut result.corrections {
        correction.run = Some(2);
    }
    for event in &mut result.events {
        event.run = Some(2);
    }
    let value: Value = serde_json::from_str(&result.to_json()).unwrap();
    assert_eq!(value["events"][0]["run"], json!(2));
    assert!(validator(RESULT_SCHEMA).is_valid(&value), "{value:#}");
    assert_eq!(
        serde_json::from_value::<slotpilot_store::RaceResult>(value).unwrap(),
        result
    );
}

#[test]
fn results_with_corrections_match_the_schema() {
    let validator = validator(RESULT_SCHEMA);
    let value: Value = serde_json::from_str(&corrected_sample().to_json()).unwrap();
    assert_eq!(value["corrections"].as_array().map(Vec::len), Some(4));
    assert!(validator.is_valid(&value), "{value:#}");
    let reads = |value: &Value| {
        serde_json::from_value::<slotpilot_store::RaceResult>(value.clone()).is_ok()
    };
    for invalid in [
        set(&value, "corrections/0/extra", json!(1)),
        without(&value, "corrections/0/revoked"),
        set(
            &value,
            "corrections/0/correction",
            json!({"kind": "split_lap"}),
        ),
        set(
            &value,
            "corrections/2/correction",
            json!({"kind": "set_lap_time", "lap": 1}),
        ),
        // Times are whole milliseconds.
        set(
            &value,
            "corrections/2/correction",
            json!({"kind": "set_lap_time", "lap": 1, "time_s": 4.25}),
        ),
        set(&value, "corrections/2/correction/time_ms", json!(4.25)),
        set(&value, "corrections/3/correction/kind", json!("set_laps")),
        set(&value, "corrections/0/run", json!(0.5)),
        set(&value, "entries/0/runs", json!([{"run": 1, "lane": 2}])),
        without(&value, "entries/0/timed_laps/0/end_s"),
        set(&value, "entries/0/timed_laps/0/lap", json!(1)),
    ] {
        assert!(!validator.is_valid(&invalid), "schema accepts {invalid:#}");
        assert!(!reads(&invalid), "reader accepts {invalid:#}");
    }
}

#[test]
fn the_result_schema_refuses_what_the_reader_refuses() {
    let validator = validator(RESULT_SCHEMA);
    let base: Value = serde_json::from_str(&result_sample().to_json()).unwrap();
    let reads = |value: &Value| {
        serde_json::from_value::<slotpilot_store::RaceResult>(value.clone()).is_ok()
    };
    for invalid in [
        set(&base, "kind", json!("final")),
        set(&base, "extra", json!(1)),
        set(&base, "mini", json!("yes")),
        set(&base, "ranking", json!("spread")),
        set(&base, "entries/0/knocked_out", json!({"lap": 1, "at_s": 2})),
        set(&base, "entries/0/shared_place", json!({"from": 5})),
        set(&base, "bracket", json!({"rounds": 1})),
        set(
            &base,
            "bracket",
            json!({"rounds": 1, "duels": [{"round": 1, "sides": [{"kind": "nobody"}, {"kind": "bye"}]}]}),
        ),
        set(&base, "ranking", Value::Null),
        without(&base, "entries"),
        set(&base, "entries/0/extra", json!(1)),
        without(&base, "entries/0/laps"),
        set(&base, "length", json!({"kind": "distance"})),
        set(&base, "events/0/kind", json!("coffee_break")),
        set(&base, "events/0/extra", json!(1)),
        without(&base, "events/0/lap"),
        set(&base, "events/2/pass", json!("wheelspin")),
        set(&base, "events/4/place", json!("pit_lane")),
        set(&base, "events/4/kind", json!("refuel_stop")),
        set(&base, "events/1/device/extra", json!(1)),
        without(&base, "events/1/device/name"),
        without(&base, "events/1/device/id"),
        set(&base, "events/1/device/id", json!("Relays")),
        set(&base, "events/0/device", json!("relays")),
    ] {
        assert!(!validator.is_valid(&invalid), "schema accepts {invalid:#}");
        assert!(!reads(&invalid), "reader accepts {invalid:#}");
    }
    let penalised: Value = serde_json::from_str(&penalised_sample().to_json()).unwrap();
    for invalid in [
        set(&penalised, "penalties/0/extra", json!(1)),
        set(&penalised, "penalties/0/status", json!("forgiven")),
        set(&penalised, "penalties/0/source", json!("marshal")),
        set(&penalised, "penalties/0/penalty", json!({"kind": "time"})),
        set(
            &penalised,
            "penalties/2/penalty",
            json!({"kind": "stop_and_go"}),
        ),
        set(&penalised, "penalties/1/penalty/kind", json!("warning")),
        // Times are whole milliseconds.
        set(
            &penalised,
            "penalties/0/penalty",
            json!({"kind": "time", "time_s": 2.5}),
        ),
        set(&penalised, "penalties/0/penalty/time_ms", json!(2.5)),
        set(
            &penalised,
            "penalties/2/penalty",
            json!({"kind": "stop_and_go", "replacement_s": 10}),
        ),
        without(&penalised, "penalties/0/lap"),
        set(&penalised, "entries/0/disqualified", json!("yes")),
        set(&penalised, "entries/0/laps_deducted", json!(-1)),
    ] {
        assert!(!validator.is_valid(&invalid), "schema accepts {invalid:#}");
        assert!(!reads(&invalid), "reader accepts {invalid:#}");
    }
}

const DRIVERS_SCHEMA: &str = include_str!("../../../schemas/slotpilot.drivers.v4.schema.json");
const DRIVERS_SCHEMA_V3: &str = include_str!("../../../schemas/slotpilot.drivers.v3.schema.json");
const CARS_SCHEMA: &str = include_str!("../../../schemas/slotpilot.cars.v1.schema.json");

/// A PNG's first bytes, Base64-encoded: enough to count as a PNG.
const PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUg==";

/// An ID3 tag's first bytes, Base64-encoded: enough to count as an MP3.
const MP3_BASE64: &str = "SUQzBAAAAAAAAA==";

/// An empty SVG drawing, Base64-encoded.
const SVG_BASE64: &str = "PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=";

fn drivers() -> Kind {
    Kind {
        validator: validator(DRIVERS_SCHEMA),
        parse: |json| slotpilot_store::DriversFile::from_json(json).is_ok(),
    }
}

/// Drivers files as 0.1.0 and 0.2.0 wrote them, still read.
fn drivers_v3() -> Kind {
    Kind {
        validator: validator(DRIVERS_SCHEMA_V3),
        parse: |json| {
            slotpilot_store::DriversFile::from_json(json).is_ok_and(|file| file.version == 3)
        },
    }
}

fn cars() -> Kind {
    Kind {
        validator: validator(CARS_SCHEMA),
        parse: |json| slotpilot_store::CarsFile::from_json(json).is_ok(),
    }
}

fn drivers_sample() -> Value {
    json!({
        "format": "slotpilot.drivers",
        "version": 4,
        "exported_at": "2026-12-06T18:30:00Z",
        "drivers": [
            {"first_name": "Anna", "last_name": "Schmidt", "short_name": "SMI",
             "spoken_name": "Anna Schmitt", "birth_date": "1987-05-03",
             "photo": {"type": "image/png", "data": PNG_BASE64},
             "melody": {"type": "audio/mpeg", "data": MP3_BASE64}},
            {"first_name": "Bert", "last_name": null, "short_name": " ber ",
             "spoken_name": null, "birth_date": null, "photo": null, "melody": null},
        ],
    })
}

fn cars_sample() -> Value {
    json!({
        "format": "slotpilot.cars",
        "version": 1,
        "exported_at": "2026-12-06T18:30:00Z",
        "cars": [
            {"name": "Porsche 911", "maker": "Carrera", "model": null, "scale": 32, "class": "GT3",
             "photo": {"type": "image/png", "data": PNG_BASE64}},
            {"name": "BMW", "scale": null},
        ],
    })
}

#[test]
fn written_drivers_and_cars_match_their_schemas() {
    let db = slotpilot_store::Database::open_in_memory().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let photos = slotpilot_store::Photos::new(folder.path());
    let melodies = slotpilot_store::Melodies::new(folder.path());
    let none = slotpilot_store::Replace::default();
    let file = slotpilot_store::DriversFile::from_json(&drivers_sample().to_string()).unwrap();
    db.import_drivers(&file, &none, &Default::default(), &photos, &melodies)
        .unwrap();
    let file = slotpilot_store::CarsFile::from_json(&cars_sample().to_string()).unwrap();
    db.import_cars(&file, &none, &photos.cars()).unwrap();
    let written = db
        .export_drivers(&photos, &melodies, "2026-12-06T18:30:00Z")
        .unwrap();
    drivers().agree(&serde_json::from_str(&written.to_json()).unwrap(), true);
    let written = db
        .export_cars(&photos.cars(), "2026-12-06T18:30:00Z")
        .unwrap();
    cars().agree(&serde_json::from_str(&written.to_json()).unwrap(), true);
}

#[test]
fn the_drivers_schema_and_parser_agree() {
    let kind = drivers();
    let base = drivers_sample();
    kind.agree(&base, true);
    kind.agree(&without(&base, "drivers/0/last_name"), true);
    kind.agree(&set(&base, "drivers/0/last_name", json!(" ")), true);
    kind.agree(&without(&base, "drivers/0/birth_date"), true);
    kind.agree(&set(&base, "drivers/0/birth_date", json!(" ")), true);
    for guest in [json!(true), json!(false), Value::Null] {
        kind.agree(&set(&base, "drivers/0/guest", guest), true);
    }
    kind.agree(&without(&base, "exported_at"), true);
    kind.agree(&set(&base, "drivers", json!([])), true);
    kind.agree(
        &set(
            &base,
            "drivers/0/photo",
            json!({"type": "image/svg+xml", "data": SVG_BASE64}),
        ),
        true,
    );
    for invalid in [
        set(&base, "format", json!("slotpilot.cars")),
        set(&base, "format", json!("slotpilot.roster")),
        set(&base, "version", json!(5)),
        set(&base, "drivers/0/birth_date", json!("03.05.1987")),
        set(&base, "drivers/0/birth_date", json!("1987-13-03")),
        set(&base, "drivers/0/birth_date", json!("1899-12-31")),
        set(&base, "drivers/0/birth_date", json!(1987)),
        set(&base, "drivers/0/guest", json!("yes")),
        // Files of versions before 0.1.0.
        set(&base, "version", json!(2)),
        set(&base, "version", json!(1)),
        without(&base, "drivers"),
        set(&base, "cars", json!([])),
        set(&base, "extra", json!(1)),
        set(&base, "drivers/0/first_name", json!("  ")),
        set(&base, "drivers/0/last_name", json!(3)),
        without(&base, "drivers/0/first_name"),
        set(&base, "drivers/0/name", json!("Anna Schmidt")),
        without(&base, "drivers/0/short_name"),
        set(&base, "drivers/0/short_name", json!("ABCD")),
        set(&base, "drivers/0/short_name", json!("A B")),
        set(&base, "drivers/0/nick", json!("x")),
        set(&base, "drivers/0/photo/type", json!("image/gif")),
        set(&base, "drivers/0/photo/data", json!("not base64!")),
        without(&base, "drivers/0/photo/data"),
        set(&base, "drivers/0/photo/extra", json!(1)),
        set(&base, "drivers/0/melody/type", json!("audio/flac")),
        set(&base, "drivers/0/melody/data", json!("not base64!")),
        without(&base, "drivers/0/melody/type"),
        set(&base, "drivers/0/melody/extra", json!(1)),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn the_older_drivers_schema_and_parser_agree() {
    let kind = drivers_v3();
    let mut base = set(&drivers_sample(), "version", json!(3));
    // Version 3 knew no birth dates.
    kind.agree(&base, false);
    for index in [0, 1] {
        base = without(&base, &format!("drivers/{index}/birth_date"));
    }
    kind.agree(&base, true);
    kind.agree(&set(&base, "drivers/0/guest", json!(true)), false);
    kind.agree(&set(&base, "version", json!(4)), false);
}

#[test]
fn the_cars_schema_and_parser_agree() {
    let kind = cars();
    let base = cars_sample();
    kind.agree(&base, true);
    kind.agree(&without(&base, "exported_at"), true);
    kind.agree(&set(&base, "cars", json!([])), true);
    kind.agree(&without(&base, "cars/1/scale"), true);
    kind.agree(&set(&base, "cars/1/photo", json!(null)), true);
    kind.agree(
        &set(
            &base,
            "cars/1/photo",
            json!({"type": "image/svg+xml", "data": SVG_BASE64}),
        ),
        true,
    );
    for invalid in [
        set(&base, "format", json!("slotpilot.drivers")),
        set(&base, "version", json!(2)),
        without(&base, "cars"),
        set(&base, "drivers", json!([])),
        set(&base, "cars/0/name", json!("")),
        without(&base, "cars/1/name"),
        set(&base, "cars/0/maker", json!(3)),
        set(&base, "cars/0/scale", json!("1:32")),
        set(&base, "cars/0/scale", json!(0)),
        set(&base, "cars/0/scale", json!(1001)),
        set(&base, "cars/0/colour", json!("red")),
        set(&base, "cars/0/photo/type", json!("image/gif")),
        set(&base, "cars/0/photo/data", json!("not base64!")),
        without(&base, "cars/0/photo/data"),
        set(&base, "cars/0/photo/extra", json!(1)),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_refuel_points() {
    let kind = track();
    let base = track_sample();
    let wired = wired_sample();
    let sensor =
        json!({"kind": "sensor", "sensor": {"device": "main", "input": 9, "active": "low"}});
    let zone = json!({"kind": "zone", "entry": {"device": "main", "input": 10, "active": "low"},
        "exit": {"device": "main", "input": 11, "active": "high"}});
    for valid in [
        set(&base, "lanes/0/refuel", json!({"kind": "start_finish"})),
        set(&base, "lanes/0/refuel", json!({"kind": "none"})),
        set(&base, "lanes/0/refuel", json!({"kind": "sensor"})),
        set(&base, "lanes/0/refuel", json!({"kind": "zone"})),
        set(&base, "lanes/0/refuel", zone.clone()),
        set(&wired, "lanes/0/refuel", json!({"kind": "start_finish"})),
        set(&wired, "lanes/0/refuel", json!({"kind": "none"})),
        set(&wired, "lanes/0/refuel", sensor.clone()),
        set(&wired, "lanes/1/refuel", zone.clone()),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        set(&base, "lanes/0/refuel", json!({"kind": "pit"})),
        set(&base, "lanes/0/refuel", json!("sensor")),
        set(&base, "lanes/0/refuel", json!({})),
        set(
            &base,
            "lanes/0/refuel",
            json!({"kind": "none", "sensor": {"device": "main", "input": 9, "active": "low"}}),
        ),
        set(
            &base,
            "lanes/0/refuel",
            json!({"kind": "sensor", "entry": {"device": "main", "input": 9, "active": "low"}}),
        ),
        set(
            &base,
            "lanes/0/refuel",
            set(&sensor, "sensor/input", json!(0)),
        ),
        set(
            &base,
            "lanes/0/refuel",
            set(&zone, "exit/active", json!("on")),
        ),
        // A real controller needs the inputs.
        set(&wired, "lanes/0/refuel", json!({"kind": "sensor"})),
        set(&wired, "lanes/0/refuel", without(&zone, "exit")),
        set(&wired, "lanes/0/refuel", without(&zone, "entry")),
    ] {
        kind.agree(&invalid, false);
    }
    let mut both = wired.clone();
    both["lanes"][0]["refuel"] = sensor;
    both["lanes"][1]["refuel"] = zone;
    let profile = TrackProfile::from_json("x", &both.to_string()).unwrap();
    kind.agree(&serde_json::from_str(&profile.to_json()).unwrap(), true);
}

#[test]
fn schema_and_parser_agree_on_timing_points_and_speed_traps() {
    let kind = track();
    let base = track_sample();
    let wired = wired_sample();
    let points = json!([{"sensor": {"device": "main", "input": 9, "active": "low"}}, {"sensor": {"device": "main", "input": 10, "active": "high"}}]);
    let trap = json!({"kind": "sensors", "entry": {"device": "main", "input": 11, "active": "low"},
        "exit": {"device": "main", "input": 12, "active": "low"}, "distance_cm": 40});
    let sector = json!({"kind": "sector", "sector": 2, "length_cm": 300});
    for valid in [
        set(&base, "lanes/0/timing_points", json!([])),
        set(&base, "lanes/0/timing_points", json!([{}, {}])),
        set(
            &base,
            "lanes/0/speed_trap",
            json!({"kind": "sensors", "distance_cm": 1}),
        ),
        set(&wired, "lanes/0/timing_points", points.clone()),
        set(&wired, "lanes/0/speed_trap", trap.clone()),
        set(
            &set(&wired, "lanes/0/timing_points", points.clone()),
            "lanes/0/speed_trap",
            sector.clone(),
        ),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        set(&base, "lanes/0/timing_points", json!({})),
        set(
            &base,
            "lanes/0/timing_points",
            json!([{"device": "main", "input": 3}]),
        ),
        set(&base, "lanes/0/speed_trap", json!({"kind": "sensors"})),
        set(
            &base,
            "lanes/0/speed_trap",
            set(&trap, "distance_cm", json!(0)),
        ),
        set(
            &base,
            "lanes/0/speed_trap",
            set(&trap, "kind", json!("laser")),
        ),
        set(&base, "lanes/0/speed_trap", without(&sector, "length_cm")),
        set(
            &base,
            "lanes/0/speed_trap",
            set(&sector, "length_cm", json!(0)),
        ),
        set(
            &base,
            "lanes/0/timing_points",
            json!(vec![json!({}); MAX_TIMING_POINTS + 1]),
        ),
        set(
            &base,
            "lanes/0/speed_trap",
            set(&sector, "sector", json!(0)),
        ),
        set(
            &base,
            "lanes/0/speed_trap",
            set(&sector, "distance_cm", json!(5)),
        ),
        // A real controller needs the inputs.
        set(&wired, "lanes/0/timing_points", json!([{}])),
        set(&wired, "lanes/0/speed_trap", without(&trap, "exit")),
    ] {
        kind.agree(&invalid, false);
    }
    let mut both = set(&wired, "lanes/0/timing_points", points);
    both["lanes"][0]["speed_trap"] = sector;
    both["lanes"][1]["speed_trap"] = set(
        &set(&trap, "entry/input", json!(13)),
        "exit/input",
        json!(14),
    );
    let profile = TrackProfile::from_json("x", &both.to_string()).unwrap();
    kind.agree(&serde_json::from_str(&profile.to_json()).unwrap(), true);
}

#[test]
fn schema_and_parser_agree_on_start_light_wiring() {
    let kind = track();
    let wired = wired_sample();
    let out = |n: u8| json!({"output": n, "on": "high"});
    let reds = |n: u8| json!((3..3 + n).map(out).collect::<Vec<_>>());
    let ambers = |n: u8| json!((10..10 + n).map(out).collect::<Vec<_>>());
    let lights = |lights: Value| set(&wired, "devices/0/start_lights", lights);
    let light = |light: Value| lights(json!([light]));
    for valid in [
        light(json!({"kind": "outputs", "red": reds(5), "green": out(8), "yellow": out(9)})),
        light(json!({"kind": "outputs", "red": reds(1)})),
        light(json!({"kind": "outputs", "green": out(8)})),
        light(json!({"kind": "outputs", "yellow": out(9), "yellow_blinks": false})),
        light(json!({"kind": "outputs", "type": "f1", "red": reds(5), "yellow": out(9)})),
        light(
            json!({"kind": "outputs", "type": "traffic_light", "red": reds(1),
                     "yellow": out(9), "green": out(8)}),
        ),
        light(
            json!({"kind": "outputs", "type": "drag_tree", "red": reds(1),
                     "ambers": ambers(3), "green": out(8)}),
        ),
        light(
            json!({"kind": "outputs", "type": "drag_tree", "ambers": ambers(1),
                     "yellow_blinks": false}),
        ),
        light(json!({"kind": "outputs", "type": "drag_tree", "green": out(8), "ambers": []})),
        light(json!({"kind": "outputs", "green": out(8), "ambers": []})),
        lights(json!([])),
        lights(json!([
            {"kind": "outputs", "green": out(8)},
            {"kind": "outputs", "green": out(9)},
        ])),
    ] {
        kind.agree(&valid, true);
        let profile = TrackProfile::from_json("x", &valid.to_string()).unwrap();
        kind.agree(&serde_json::from_str(&profile.to_json()).unwrap(), true);
    }
    for invalid in [
        light(json!({"kind": "outputs"})),
        light(json!({"kind": "outputs", "red": []})),
        light(json!({"kind": "outputs", "yellow_blinks": true})),
        light(json!({"kind": "outputs", "red": reds(6)})),
        light(json!({"kind": "outputs", "green": out(0)})),
        light(json!({"kind": "outputs", "green": out(129)})),
        light(json!({"kind": "outputs", "green": out(8), "blue": out(9)})),
        light(json!({"kind": "outputs", "green": out(8), "yellow_blinks": "yes"})),
        light(json!({"kind": "outputs", "green": {"output": 8}})),
        light(json!({"kind": "outputs", "green": {"device": "main", "output": 8, "on": "high"}})),
        light(json!({"kind": "leds", "green": out(8)})),
        light(json!({"green": out(8)})),
        lights(json!({"kind": "outputs", "green": out(8)})),
        lights(json!(vec![json!({"kind": "outputs", "green": out(8)}); 17])),
        // What each type of light may have.
        light(json!({"kind": "outputs", "type": "christmas_tree", "green": out(8)})),
        light(json!({"kind": "outputs", "type": "f1", "red": reds(6)})),
        light(json!({"kind": "outputs", "red": reds(1), "ambers": ambers(1)})),
        light(json!({"kind": "outputs", "type": "f1", "ambers": ambers(1)})),
        light(json!({"kind": "outputs", "type": "traffic_light", "red": reds(2)})),
        light(json!({"kind": "outputs", "type": "traffic_light", "ambers": ambers(1)})),
        light(json!({"kind": "outputs", "type": "drag_tree", "red": reds(2)})),
        light(json!({"kind": "outputs", "type": "drag_tree", "ambers": ambers(4)})),
        light(
            json!({"kind": "outputs", "type": "drag_tree", "ambers": ambers(1),
                     "yellow": out(9)}),
        ),
        light(json!({"kind": "outputs", "type": "drag_tree", "ambers": []})),
        light(json!({"kind": "outputs", "type": "drag_tree", "ambers": [{"output": 10}]})),
    ] {
        kind.agree(&invalid, false);
    }
}

/// `wired_sample` with a second device, `relays`, an OSRP device on the
/// network that is not the main one.
fn two_devices_sample() -> Value {
    let mut value = wired_sample();
    value["devices"].as_array_mut().unwrap().push(json!({
        "id": "relays",
        "name": "Relays",
        "connection": {"kind": "osrp_tcp", "host": "relays.local"},
    }));
    value
}

#[test]
fn schema_and_parser_agree_on_devices() {
    let kind = track();
    let base = track_sample();
    let two = two_devices_sample();
    let device = |number: usize| {
        json!({"id": format!("d{number}"), "name": format!("D{number}"),
               "connection": {"kind": "cockpitxp_usb_box", "box_number": number}})
    };
    let devices = |count: usize| {
        let mut value = base.clone();
        let list = value["devices"].as_array_mut().unwrap();
        list.extend((1..count).map(device));
        value
    };
    for valid in [
        two.clone(),
        devices(16),
        set(&two, "devices/1/on_failure", json!("warn")),
        set(&two, "devices/1/on_failure", json!("pause")),
        set(&two, "devices/0/on_failure", json!("warn")),
        set(&two, "devices/1/main", json!(false)),
        set(&two, "devices/1/id", json!("r")),
        set(&two, "devices/1/id", json!("0-relay_board")),
        set(&two, "devices/1/id", json!("x".repeat(32))),
        set(&two, "devices/1/connection", json!({"kind": "simulator"})),
        set(&two, "devices/1/connection", json!({"kind": "rpi_gpio"})),
        set(
            &set(&two, "devices/0/main", json!(false)),
            "devices/1/main",
            json!(true),
        ),
        set(&two, "lanes/0/power/device", json!("relays")),
        set(&two, "buttons/2/device", json!("relays")),
        set(&two, "lanes/0/sensor/device", json!("relays")),
        set(
            &two,
            "devices/1/start_lights",
            json!([{"kind": "outputs", "green": {"output": 1, "on": "high"}}]),
        ),
    ] {
        kind.agree(&valid, true);
        let profile = TrackProfile::from_json("x", &valid.to_string()).unwrap();
        kind.agree(&serde_json::from_str(&profile.to_json()).unwrap(), true);
    }
    for invalid in [
        set(&base, "devices", json!([])),
        set(&base, "devices", json!({})),
        without(&base, "devices"),
        devices(17),
        set(&two, "devices/1/main", json!(true)),
        set(&two, "devices/0/main", json!(false)),
        without(&two, "devices/0/main"),
        set(&two, "devices/0/main", json!("yes")),
        set(&two, "devices/1/on_failure", json!("stop")),
        without(&two, "devices/1/id"),
        without(&two, "devices/1/name"),
        without(&two, "devices/1/connection"),
        set(&two, "devices/1/id", json!("")),
        set(&two, "devices/1/id", json!("Relays")),
        set(&two, "devices/1/id", json!("-relays")),
        set(&two, "devices/1/id", json!("relay board")),
        set(&two, "devices/1/id", json!("x".repeat(33))),
        set(&two, "devices/1/name", json!(" ")),
        set(&two, "devices/1/port", json!("COM3")),
        set(&two, "devices/1/connection", json!({"kind": "osrp_tcp"})),
        set(
            &set(&two, "devices/0/connection", json!({"kind": "simulator"})),
            "devices/1/connection",
            json!({"kind": "simulator"}),
        ),
        set(
            &set(&two, "devices/0/connection", json!({"kind": "rpi_gpio"})),
            "devices/1/connection",
            json!({"kind": "rpi_gpio"}),
        ),
        set(
            &two,
            "devices/1/connection",
            json!({"kind": "rpi_gpio", "port": "/dev/gpiochip0"}),
        ),
        // Every pin names a device.
        without(&two, "lanes/0/sensor/device"),
        without(&two, "lanes/0/power/device"),
        without(&two, "buttons/2/device"),
        set(&two, "lanes/0/sensor/device", json!("Main")),
        // A real main device needs the sensors, wherever they are.
        set(
            &set(&two, "devices/0/connection", json!({"kind": "simulator"})),
            "lanes",
            json!(vec![
                json!({"color": "#000000", "min_lap_s": 1});
                SIMULATOR_LANES + 1
            ]),
        ),
        without(
            &set(
                &set(
                    &set(&two, "devices/0/connection", json!({"kind": "simulator"})),
                    "devices/0/main",
                    json!(false),
                ),
                "devices/1/main",
                json!(true),
            ),
            "lanes/0/sensor",
        ),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_control_units() {
    let kind = track();
    let base = set(
        &track_sample(),
        "devices/0/connection",
        json!({"kind": "carrera_cu_serial", "port": "/dev/ttyUSB0"}),
    );
    let lanes = |count: usize| json!(vec![json!({"color": "#000000", "min_lap_s": 1}); count]);
    let ble = |connection: Value| set(&base, "devices/0/connection", connection);
    for valid in [
        base.clone(),
        set(&base, "lanes", lanes(6)),
        ble(json!({"kind": "carrera_cu_ble"})),
        ble(json!({"kind": "carrera_cu_ble", "address": "C0:FF:EE:00:00:01"})),
        ble(json!({"kind": "carrera_cu_ble", "address": null})),
        ble(json!({"kind": "carrera_cu_ble", "address": " "})),
        set(&base, "lanes/0/timing_points", json!([{}, {}])),
        set(&base, "lanes/0/refuel", json!({"kind": "none"})),
        set(&base, "lanes/0/refuel", json!({"kind": "start_finish"})),
        set(
            &set(&base, "lanes/0/timing_points", json!([{}])),
            "lanes/0/speed_trap",
            json!({"kind": "sector", "sector": 1, "length_cm": 80}),
        ),
        set(
            &base,
            "buttons",
            json!([{"device": "main", "key": "start", "action": "start"}]),
        ),
        set(
            &base,
            "buttons",
            json!([{"device": "main", "key": "start", "action": "chaos", "kind": "button"}]),
        ),
    ] {
        kind.agree(&valid, true);
    }
    let mut beside = wired_sample();
    beside["devices"].as_array_mut().unwrap().push(json!({
        "id": "cu", "name": "CU",
        "connection": {"kind": "carrera_cu_ble"},
    }));
    for invalid in [
        set(&base, "lanes", lanes(7)),
        ble(json!({"kind": "carrera_cu_serial"})),
        ble(json!({"kind": "carrera_cu_serial", "port": " "})),
        ble(json!({"kind": "carrera_cu_serial", "port": "COM3", "baud": 19200})),
        ble(json!({"kind": "carrera_cu_ble", "address": "C0 FF"})),
        ble(json!({"kind": "carrera_cu_ble", "uid": "AB"})),
        beside,
        set(&base, "lanes/0/timing_points", json!([{}, {}, {}])),
        set(&base, "lanes/0/refuel", json!({"kind": "sensor"})),
        set(&base, "lanes/0/refuel", json!({"kind": "zone"})),
        set(
            &base,
            "lanes/0/speed_trap",
            json!({"kind": "sensors", "distance_cm": 20}),
        ),
        set(
            &base,
            "buttons",
            json!([{"device": "main", "key": "start", "action": "chaos", "lane": 1}]),
        ),
        set(
            &base,
            "buttons",
            json!([{"device": "main", "key": "start", "action": "ready"}]),
        ),
        set(
            &base,
            "buttons",
            json!([{"device": "main", "key": "start", "action": "chaos", "kind": "switch"}]),
        ),
        set(
            &base,
            "buttons",
            json!([{"device": "main", "key": "start", "input": 1, "active": "low",
                    "action": "chaos"}]),
        ),
        set(
            &base,
            "buttons",
            json!([{"device": "main", "action": "chaos"}]),
        ),
        set(
            &base,
            "buttons",
            json!([{"device": "main", "key": "stop", "action": "chaos"}]),
        ),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_a_bepfe_box() {
    let kind = track();
    let mut base = wired_sample();
    base.as_object_mut().unwrap().remove("buttons");
    let base = set(
        &base,
        "devices/0/connection",
        json!({"kind": "bepfe", "port": "COM3"}),
    );
    let on = |connection: Value| set(&base, "devices/0/connection", connection);
    for valid in [
        base.clone(),
        on(json!({"kind": "bepfe", "port": "COM3", "relays": "standard"})),
        on(json!({"kind": "bepfe", "port": "COM3", "relays": "classic"})),
        on(json!({"kind": "bepfe", "port": "COM3", "start_light": "five_reds"})),
        on(json!({"kind": "bepfe", "port": "COM3", "start_light": "four_reds_green"})),
        on(json!({"kind": "bepfe", "port": "COM3", "start_light": "red_green"})),
        set(&base, "devices/0/start_lights", json!([])),
    ] {
        kind.agree(&valid, true);
    }
    for invalid in [
        on(json!({"kind": "bepfe"})),
        on(json!({"kind": "bepfe", "port": " "})),
        on(json!({"kind": "bepfe", "port": "COM3", "relays": null})),
        on(json!({"kind": "bepfe", "port": "COM3", "relays": "other"})),
        on(json!({"kind": "bepfe", "port": "COM3", "start_light": null})),
        on(json!({"kind": "bepfe", "port": "COM3", "start_light": "drag_tree"})),
        on(json!({"kind": "bepfe", "port": "COM3", "baud": 9600})),
        without(&base, "lanes/0/sensor"),
        set(
            &base,
            "devices/0/start_lights",
            json!([{"kind": "outputs", "green": {"output": 8, "on": "high"}}]),
        ),
    ] {
        kind.agree(&invalid, false);
    }
}

#[test]
fn schema_and_parser_agree_on_led_lights() {
    let kind = track();
    let mut base = wired_sample();
    base["devices"].as_array_mut().unwrap().push(json!({
        "id": "leds", "name": "LEDs", "on_failure": "warn",
        "connection": {"kind": "adalight", "port": "/dev/ttyUSB0"},
        "start_lights": [{"kind": "leds", "shape": {"kind": "strip", "leds": 10},
                          "red": [[1, 2], [3, 4]], "green": [1], "yellow": [1, 2]}],
    }));
    let connection = |value: Value| set(&base, "devices/1/connection", value);
    let light =
        |key: &str, value: Value| set(&base, &format!("devices/1/start_lights/0/{key}"), value);
    let matrix = |rows: u32, columns: u32, start: &str| {
        light(
            "shape",
            json!({"kind": "matrix", "rows": rows, "columns": columns, "start": start,
                   "zigzag": true}),
        )
    };
    let baud = |baud: u32, wled: bool| {
        connection(json!({"kind": "adalight", "port": "COM3", "baud": baud, "switch_wled": wled}))
    };
    // A drag tree of 10 LEDs with `lamps`.
    let drag = |lamps: Value| {
        let mut light = json!({"kind": "leds", "type": "drag_tree",
                               "shape": {"kind": "strip", "leds": 10}});
        light
            .as_object_mut()
            .unwrap()
            .extend(lamps.as_object().unwrap().clone());
        set(&base, "devices/1/start_lights/0", light)
    };
    let mut valid = vec![
        base.clone(),
        without(&base, "devices/1/on_failure"),
        set(&base, "devices/1/main", json!(false)),
        without(&base, "devices/1/start_lights/0/red"),
        light("red", json!([[], [], [], [], [1]])),
        light("brightness", json!(1)),
        light("brightness", json!(100)),
        light("yellow_blinks", json!(false)),
        light("shape", json!({"kind": "strip", "leds": MAX_LEDS})),
        matrix(8, 32, "top_left"),
        matrix(4, 4, "top_right"),
        matrix(4, 4, "bottom_left"),
        matrix(4, 4, "bottom_right"),
        light("type", json!("f1")),
        light("ambers", json!([])),
        set(
            &light("type", json!("traffic_light")),
            "devices/1/start_lights/0/red",
            json!([[1, 2]]),
        ),
        drag(json!({"red": [[1]], "ambers": [[2], [3], [4]], "green": [5]})),
        drag(json!({"ambers": [[], [], [1]], "yellow": []})),
    ];
    valid.extend(LED_BAUDS.map(|speed| baud(speed, false)));
    valid.extend(WLED_BAUDS.map(|speed| baud(speed, true)));
    for valid in valid {
        kind.agree(&valid, true);
        let profile = TrackProfile::from_json("x", &valid.to_string()).unwrap();
        kind.agree(&serde_json::from_str(&profile.to_json()).unwrap(), true);
    }
    let outputs = json!({"kind": "outputs", "green": {"output": 8, "on": "high"}});
    let leds = base["devices"][1]["start_lights"][0].clone();
    let mut invalid = vec![
        without(&base, "devices/1/start_lights"),
        set(&base, "devices/1/start_lights", json!([])),
        set(&base, "devices/1/start_lights", json!([leds, leds])),
        set(&base, "devices/1/start_lights", json!([outputs])),
        set(&base, "devices/0/start_lights", json!([leds])),
        set(
            &set(&base, "devices/0/main", json!(false)),
            "devices/1/main",
            json!(true),
        ),
        connection(json!({"kind": "adalight"})),
        connection(json!({"kind": "adalight", "port": " "})),
        connection(json!({"kind": "adalight", "port": "COM3", "watchdog_s": 2})),
        baud(9600, false),
        without(&base, "devices/1/start_lights/0/shape"),
        light("shape", json!({"kind": "strip", "leds": 0})),
        light("shape", json!({"kind": "strip", "leds": MAX_LEDS + 1})),
        light("shape", json!({"kind": "ring", "leds": 12})),
        light("shape", json!({"kind": "matrix", "rows": 8, "columns": 8})),
        matrix(8, 8, "middle"),
        matrix(0, 8, "top_left"),
        light("red", json!([[1], [2], [3], [4], [5], [6]])),
        light("red", json!([1, 2])),
        light("green", json!([0])),
        light("green", json!([1, 1])),
        light("brightness", json!(0)),
        light("brightness", json!(101)),
        light("color", json!("#ff0000")),
        // What each type of light may have.
        light("type", json!("christmas_tree")),
        light("ambers", json!([[3]])),
        light("type", json!("traffic_light")),
        drag(json!({"red": [[1], [2]], "green": [3]})),
        drag(json!({"ambers": [[1], [2], [3], [4]]})),
        drag(json!({"ambers": [[1]], "yellow": [2]})),
        drag(json!({"ambers": [[0]]})),
        drag(json!({"ambers": [[1, 1]]})),
        drag(json!({"ambers": [1]})),
    ];
    invalid.extend(
        LED_BAUDS
            .iter()
            .filter(|speed| !WLED_BAUDS.contains(speed))
            .map(|speed| baud(*speed, true)),
    );
    for invalid in invalid {
        kind.agree(&invalid, false);
    }
    // Only the parser counts a matrix's LEDs and knows which there are.
    for sample in [
        matrix(33, 32, "top_left"),
        light("green", json!([11])),
        drag(json!({"ambers": [[11]]})),
        drag(json!({"ambers": [[], []]})),
        set(
            &base,
            "devices/1/start_lights/0",
            json!({"kind": "leds", "shape": {"kind": "strip", "leds": 10}}),
        ),
    ] {
        assert!(kind.validator.is_valid(&sample), "{sample:#}");
        assert!(!(kind.parse)(&sample.to_string()), "{sample:#}");
    }
}

#[test]
fn the_track_schema_states_the_parsers_led_lights() {
    let schema: Value = serde_json::from_str(TRACK_SCHEMA).unwrap();
    let light = &schema["$defs"]["startLightLeds"]["properties"];
    assert_eq!(light["brightness"]["default"], json!(LED_BRIGHTNESS));
    assert_eq!(light["red"]["maxItems"], json!(MAX_RED_LIGHTS));
    assert_eq!(light["ambers"]["maxItems"], json!(MAX_AMBERS));
    let outputs = &schema["$defs"]["startLightOutputs"]["properties"];
    assert_eq!(outputs["red"]["maxItems"], json!(MAX_RED_LIGHTS));
    assert_eq!(outputs["ambers"]["maxItems"], json!(MAX_AMBERS));
    let light_type = &schema["$defs"]["startLightType"];
    assert_eq!(
        light_type["enum"],
        json!(["f1", "traffic_light", "drag_tree"])
    );
    assert_eq!(light_type["default"], json!("f1"));
    let lamp = &schema["$defs"]["ledLamp"];
    assert_eq!(lamp["maxItems"], json!(MAX_LEDS));
    assert_eq!(lamp["items"]["maximum"], json!(MAX_LEDS));
    let connection = schema["$defs"]["controller"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| choice["properties"]["kind"]["const"] == "adalight")
        .unwrap();
    let baud = &connection["properties"]["baud"];
    assert_eq!(baud["enum"], json!(LED_BAUDS));
    assert_eq!(baud["default"], json!(LED_BAUDS[0]));
}

/// What only the parser checks: unique ids and names, one device per
/// connection, devices that pins name, pins within their device's range,
/// outputs used once, and lane power only on a device that pauses the race.
#[test]
fn only_the_parser_checks_devices_against_each_other_and_their_pins() {
    let schema = track().validator;
    let two = two_devices_sample();
    for sample in [
        set(&two, "devices/1/id", json!("main")),
        set(&two, "devices/1/name", json!("main")),
        set(&two, "lanes/0/sensor/device", json!("nowhere")),
        set(&two, "lanes/0/sensor/input", json!(65)),
        // An output that is a relay and a lamp.
        set(
            &set(
                &two,
                "devices/0/start_lights",
                json!([{"kind": "outputs", "green": {"output": 5, "on": "high"}}]),
            ),
            "lanes/0/power",
            json!({"device": "main", "output": 5, "on": "high"}),
        ),
        // A lane the track does not have.
        set(&two, "buttons/0/lane", json!(3)),
        set(
            &two,
            "devices/1/connection",
            json!({"kind": "cockpitxp_arduino_due", "port": "/dev/ttyACM0"}),
        ),
        set(
            &set(&two, "devices/1/on_failure", json!("warn")),
            "lanes/0/power/device",
            json!("relays"),
        ),
        set(
            &two,
            "lanes/0/speed_trap",
            json!({"kind": "sensors", "distance_cm": 5,
                   "entry": {"device": "main", "input": 20, "active": "low"},
                   "exit": {"device": "relays", "input": 20, "active": "low"}}),
        ),
        set(
            &two,
            "lanes/0/refuel",
            json!({"kind": "zone",
                   "entry": {"device": "relays", "input": 20, "active": "low"},
                   "exit": {"device": "main", "input": 20, "active": "low"}}),
        ),
    ] {
        assert!(schema.is_valid(&sample), "{sample:#}");
        assert!(TrackProfile::from_json("x", &sample.to_string()).is_err());
    }
}

#[test]
fn the_example_track_profiles_match_the_schema() {
    for example in [
        include_str!("../../../schemas/examples/track.v2.minimal.json"),
        include_str!("../../../schemas/examples/track.v2.full.json"),
    ] {
        track().agree(&serde_json::from_str(example).unwrap(), true);
        let profile = TrackProfile::from_json("x", example).unwrap();
        track().agree(&serde_json::from_str(&profile.to_json()).unwrap(), true);
    }
}

#[test]
fn the_track_schema_states_the_usual_osrp_port() {
    let schema: Value = serde_json::from_str(TRACK_SCHEMA).unwrap();
    let at_address = schema["$defs"]["controller"]["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|choice| {
            choice["properties"]["kind"]["const"] == "osrp_tcp"
                && choice["properties"]["host"].is_object()
        })
        .unwrap();
    assert_eq!(
        at_address["properties"]["port"]["default"],
        json!(OSRP_TCP_PORT)
    );
}

#[test]
fn the_track_schema_states_the_parsers_most_red_lights() {
    let schema: Value = serde_json::from_str(TRACK_SCHEMA).unwrap();
    let red = &schema["$defs"]["startLightOutputs"]["properties"]["red"]["maxItems"];
    assert_eq!(red.as_u64(), Some(MAX_RED_LIGHTS as u64));
}

#[test]
fn the_track_schema_states_the_parsers_most_devices_and_start_lights() {
    let schema: Value = serde_json::from_str(TRACK_SCHEMA).unwrap();
    let devices = &schema["properties"]["devices"]["maxItems"];
    assert_eq!(devices.as_u64(), Some(MAX_DEVICES as u64));
    let lights = &schema["$defs"]["device"]["properties"]["start_lights"]["maxItems"];
    assert_eq!(lights.as_u64(), Some(MAX_START_LIGHTS as u64));
}

#[test]
fn the_schemas_state_the_parsers_most_lanes() {
    let track: Value = serde_json::from_str(TRACK_SCHEMA).unwrap();
    assert_eq!(
        track["properties"]["lanes"]["maxItems"].as_u64(),
        Some(MAX_LANES as u64)
    );
    let simulator = &track["allOf"][1]["then"]["properties"]["lanes"]["maxItems"];
    assert_eq!(simulator.as_u64(), Some(SIMULATOR_LANES as u64));
    let control_unit = track["allOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rule| {
            rule["description"]
                .as_str()
                .unwrap()
                .starts_with("A Control Unit")
        })
        .unwrap();
    assert_eq!(
        control_unit["then"]["properties"]["lanes"]["maxItems"].as_u64(),
        Some(CARRERA_CU_LANES as u64)
    );
    let race: Value = serde_json::from_str(RACE_SCHEMA).unwrap();
    for pointer in [
        "/properties/qualifying/then/properties/lane/maximum",
        "/properties/meeting/oneOf/2/properties/finalists/maximum",
    ] {
        let maximum = race.pointer(pointer).and_then(Value::as_u64);
        assert_eq!(maximum, Some(MAX_LANES as u64), "{pointer}");
    }
    // Every lane a result names, counting from 1.
    let result: Value = serde_json::from_str(RESULT_SCHEMA).unwrap();
    let mut maxima = Vec::new();
    lane_maxima(&result, &mut maxima);
    assert_eq!(maxima.len(), 5);
    assert!(
        maxima.iter().all(|&most| most == MAX_LANES as u64),
        "{maxima:?}"
    );
}

/// The `maximum` of every property named `lane` in `schema`.
fn lane_maxima(schema: &Value, maxima: &mut Vec<u64>) {
    match schema {
        Value::Object(map) => {
            if let Some(most) = map.get("lane").and_then(|lane| lane["maximum"].as_u64()) {
                maxima.push(most);
            }
            map.values().for_each(|value| lane_maxima(value, maxima));
        }
        Value::Array(items) => items.iter().for_each(|value| lane_maxima(value, maxima)),
        _ => {}
    }
}

#[test]
fn the_track_schema_states_the_parsers_start_button_hold() {
    let schema: Value = serde_json::from_str(TRACK_SCHEMA).unwrap();
    let hold = &schema["properties"]["start_button_hold_s"];
    assert_eq!(
        hold["minimum"].as_f64(),
        Some(MIN_START_BUTTON_HOLD.as_secs_f64())
    );
    assert_eq!(
        hold["maximum"].as_f64(),
        Some(MAX_START_BUTTON_HOLD.as_secs_f64())
    );
}

#[test]
fn the_track_schema_states_the_parsers_highest_pins() {
    let schema: Value = serde_json::from_str(TRACK_SCHEMA).unwrap();
    let defs = &schema["$defs"];
    for (def, key, most) in [
        ("input", "input", MAX_INPUT),
        ("chaosInput", "input", MAX_INPUT),
        ("output", "output", MAX_OUTPUT),
    ] {
        let maximum = &defs[def]["properties"][key]["maximum"];
        assert_eq!(maximum.as_u64(), Some(u64::from(most)), "{def}");
    }
}

const SERIES_SCHEMA: &str = include_str!("../../../schemas/slotpilot.series.v1.schema.json");

#[test]
fn series_files_match_the_schema() {
    use slotpilot_store::{
        Competitor, PointsScheme, Series, SeriesCell, SeriesFile, SeriesKind, SeriesRound,
        SeriesRow, SeriesTable, TieBreak,
    };
    let series = Series {
        id: 1,
        name: "Cup".to_owned(),
        kind: SeriesKind::Teams,
        scheme: PointsScheme {
            pole: 1,
            ..PointsScheme::f1()
        },
        drop_results: 1,
        tie_break: TieBreak::LastRound,
        closed: true,
        entrants: Vec::new(),
        plan: Vec::new(),
        rounds: vec![
            SeriesRound {
                id: 3,
                name: String::new(),
                date: Some("2026-12-01".to_owned()),
                track: Some("home".to_owned()),
                foreign_track: None,
                race: Some(5),
                qualifying: Some(4),
                evening: None,
                cancelled: false,
            },
            SeriesRound {
                id: 4,
                name: "Final".to_owned(),
                date: None,
                track: None,
                foreign_track: None,
                race: None,
                qualifying: None,
                evening: None,
                cancelled: false,
            },
        ],
    };
    let table = SeriesTable {
        rows: vec![SeriesRow {
            place: 1,
            competitor: Competitor {
                id: 2,
                name: "Blue".to_owned(),
                short_name: "BLU".to_owned(),
                birth_year: None,
            },
            total: 26,
            cells: vec![
                SeriesCell {
                    points: Some(26),
                    bonus: 1,
                    place: Some(1),
                    ..SeriesCell::default()
                },
                SeriesCell::default(),
            ],
        }],
    };
    let file = SeriesFile::new(&series, &table, "2026-12-16T20:00:00Z".to_owned());
    let json: Value = serde_json::from_str(&file.to_json()).unwrap();
    let validator = validator(SERIES_SCHEMA);
    assert!(validator.is_valid(&json), "{json:#}");
    let mut wrong = json.clone();
    wrong["tie_break"] = Value::from("coin");
    assert!(!validator.is_valid(&wrong));
}

const EVENING_SCHEMA: &str = include_str!("../../../schemas/slotpilot.evening.v1.schema.json");

#[test]
fn evening_files_match_the_schema() {
    use slotpilot_store::{
        Evening, EveningFile, EveningOverview, OverviewCell, OverviewCompetitor, OverviewRow,
        OverviewSection, SectionKind, SectionStatus,
    };
    let evening = Evening::new("Night", "2026-12-16T18:00:00Z".to_owned(), Vec::new());
    let overview = EveningOverview {
        sections: vec![
            OverviewSection {
                kind: SectionKind::Race,
                race_profile: "main".to_owned(),
                profile_name: "Main".to_owned(),
                status: SectionStatus::Done,
                result: Some(4),
                started_at: Some("2026-12-16T19:00:00Z".to_owned()),
                name: None,
            },
            OverviewSection {
                kind: SectionKind::Practice,
                race_profile: "free".to_owned(),
                profile_name: "Free".to_owned(),
                status: SectionStatus::Skipped,
                result: None,
                started_at: None,
                name: None,
            },
        ],
        final_race: Some(0),
        final_decided: true,
        pole_from: None,
        fastest_lap_s: Some(4.2),
        rows: vec![OverviewRow {
            competitor: OverviewCompetitor {
                key: "d1".to_owned(),
                name: "Anna".to_owned(),
                short_name: "ANN".to_owned(),
                driver: Some(1),
                team: false,
                birth_year: None,
            },
            place: Some(5),
            place_to: Some(8),
            disqualified: false,
            cells: vec![
                Some(OverviewCell {
                    place: 5,
                    place_to: Some(8),
                    laps: 12,
                    best_lap_s: Some(4.2),
                    disqualified: false,
                }),
                None,
            ],
            pole: false,
            best_lap_s: Some(4.2),
            fastest_lap: true,
        }],
    };
    let file = EveningFile::new(&evening, &overview, "2026-12-16T22:00:00Z".to_owned());
    let json: Value = serde_json::from_str(&file.to_json()).unwrap();
    let validator = validator(EVENING_SCHEMA);
    assert!(validator.is_valid(&json), "{json:#}");
    assert_eq!(json["final_race"], 1);
    let mut wrong = json.clone();
    wrong["sections"][0]["kind"] = Value::from("mini");
    assert!(!validator.is_valid(&wrong));
}

const EXTENSION_SCHEMA: &str = include_str!("../../../schemas/slotpilot.extension.v1.schema.json");
const EXTENSION_EXAMPLE: &str = include_str!("../../../schemas/examples/extension.v1.full.json");
const CERTIFICATE_EXAMPLE: &str =
    include_str!("../../../schemas/examples/extension.v1.certificate.json");
const LAYOUT_EXAMPLE: &str = include_str!("../../../schemas/examples/extension.v1.layout.json");
const PLUGIN_EXAMPLE: &str = include_str!("../../../schemas/examples/extension.v1.plugin.json");

/// The examples the schema takes and only the parser refuses, because
/// they compare values with each other.
const PARSER_ONLY: [&str; 6] = [
    "extension.v1.invalid-certificate-follows.json",
    "extension.v1.invalid-certificate-min-size.json",
    "extension.v1.invalid-certificate-placeholder.json",
    "extension.v1.invalid-certificate-unknown-family.json",
    "extension.v1.invalid-layout-fit-row.json",
    "extension.v1.invalid-layout-outside.json",
];

/// `full` with the first part of its list `list` written as `part` is,
/// its id and name kept.
fn with_part(full: &Value, list: &str, part: &impl serde::Serialize) -> Value {
    let mut written = serde_json::to_value(part).unwrap();
    written["id"] = full[list][0]["id"].clone();
    written["name"] = full[list][0]["name"].clone();
    set(full, &format!("{list}/0"), written)
}

fn extension() -> Kind {
    Kind {
        validator: validator(EXTENSION_SCHEMA),
        parse: |json| ExtensionManifest::from_json(json).is_ok(),
    }
}

/// The examples of manifests in `schemas/examples/`, by name, with whether
/// they are valid (`extension.v1.invalid-*.json` are not). A validator of
/// the UI checks the same files.
fn extension_examples() -> Vec<(String, Value, bool)> {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/examples");
    let mut examples: Vec<(String, Value, bool)> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_owned();
            let rest = name.strip_prefix("extension.v1.")?;
            let valid = !rest.starts_with("invalid-");
            let value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            Some((name, value, valid))
        })
        .collect();
    examples.sort_by(|a, b| a.0.cmp(&b.0));
    examples
}

#[test]
fn the_extension_examples_match_the_schema_and_the_parser() {
    let examples = extension_examples();
    assert!(examples.iter().filter(|(_, _, valid)| *valid).count() >= 2);
    assert!(examples.iter().filter(|(_, _, valid)| !*valid).count() >= 10);
    let kind = extension();
    for (name, example, valid) in examples {
        let by_schema = kind.validator.is_valid(&example);
        let by_parser = (kind.parse)(&example.to_string());
        let schema_takes = valid || PARSER_ONLY.contains(&name.as_str());
        assert_eq!(
            (by_schema, by_parser),
            (schema_takes, valid),
            "(schema, parser) for {name}"
        );
    }
}

#[test]
fn each_invalid_certificate_example_is_refused_for_its_rule() {
    let examples = extension_examples();
    let at = "certificates[0].fields";
    let expected = [
        ("color", ExtensionReason::BadColor, format!("{at}[0].color")),
        (
            "family",
            ExtensionReason::BadFamily,
            format!("{at}[0].font.family"),
        ),
        (
            "field-kind",
            ExtensionReason::BadValue,
            format!("{at}[0].kind"),
        ),
        (
            "follows",
            ExtensionReason::BadValue,
            format!("{at}[1].follows.field"),
        ),
        (
            "min-size",
            ExtensionReason::BadValue,
            format!("{at}[0].min_size"),
        ),
        (
            "no-text",
            ExtensionReason::BadValue,
            format!("{at}[0].text"),
        ),
        ("outside", ExtensionReason::BadValue, format!("{at}[0].x")),
        (
            "placeholder",
            ExtensionReason::UnknownPlaceholder,
            format!("{at}[0].text"),
        ),
        ("too-many-fields", ExtensionReason::BadValue, at.to_owned()),
        (
            "unknown-family",
            ExtensionReason::UnknownFamily,
            format!("{at}[0].font.family"),
        ),
        (
            "unknown-value",
            ExtensionReason::UnknownValue,
            format!("{at}[0].opacity"),
        ),
    ];
    let mut names: Vec<&str> = examples
        .iter()
        .filter_map(|(name, _, _)| {
            name.strip_prefix("extension.v1.invalid-certificate-")?
                .strip_suffix(".json")
        })
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        expected
            .iter()
            .map(|(name, _, _)| *name)
            .collect::<Vec<_>>()
    );
    for (name, reason, field) in expected {
        let file = format!("extension.v1.invalid-certificate-{name}.json");
        let (_, example, _) = examples.iter().find(|(n, _, _)| *n == file).unwrap();
        let error = ExtensionManifest::from_json(&example.to_string()).unwrap_err();
        assert_eq!((error.reason, error.field), (reason, Some(field)), "{name}");
    }
}

#[test]
fn a_written_manifest_matches_the_schema() {
    let manifest = ExtensionManifest::from_json(EXTENSION_EXAMPLE).unwrap();
    let written: Value = serde_json::from_str(&manifest.to_json()).unwrap();
    extension().agree(&written, true);
}

#[test]
fn schema_and_parser_agree_on_extension_manifests() {
    let full: Value = serde_json::from_str(EXTENSION_EXAMPLE).unwrap();
    let kind = extension();
    let font_file = "themes/0/fonts/text/files/0";
    for (sample, expected) in [
        (without(&full, "author"), true),
        (without(&full, "themes/0/fonts"), true),
        (
            set(&full, "themes/0", json!({"id": "a", "name": "A"})),
            true,
        ),
        (set(&full, "themes/0", json!({})), false),
        (without(&full, "themes/0/id"), false),
        (without(&full, "themes/0/name"), false),
        (set(&full, "themes/0/id", json!("Club")), false),
        (set(&full, "themes/0/id", json!("a".repeat(41))), false),
        (set(&full, "themes/0/name", json!(" ")), false),
        (set(&full, "themes/0/name", json!("x".repeat(61))), false),
        (set(&full, "themes", json!({})), false),
        (set(&full, "themes", json!([])), false),
        (set(&full, "layouts", json!([])), true),
        (set(&full, "api", json!(0)), false),
        (set(&full, "api", json!("1")), false),
        (without(&full, "api"), false),
        (without(&full, "format"), false),
        (set(&full, "kind", json!("theme")), false),
        (
            set(&full, "widgets", json!([{"id": "a", "name": "A"}])),
            false,
        ),
        (without(&full, "id"), false),
        (set(&full, "id", json!("a")), true),
        (set(&full, "id", json!("9-lives")), true),
        (set(&full, "id", json!("a".repeat(40))), true),
        (set(&full, "id", json!("a".repeat(41))), false),
        (set(&full, "id", json!("-club")), false),
        (set(&full, "id", json!("club_colours")), false),
        (set(&full, "name", json!("")), false),
        (set(&full, "name", json!("   ")), false),
        (set(&full, "name", json!("x".repeat(60))), true),
        (set(&full, "name", json!("x".repeat(61))), false),
        (without(&full, "name"), false),
        (set(&full, "version", json!("2.1.0-beta.1+7")), true),
        (set(&full, "version", json!("v 2")), false),
        (set(&full, "version", json!(".1")), false),
        (without(&full, "version"), false),
        (set(&full, "description", json!("x".repeat(500))), true),
        (set(&full, "description", json!("x".repeat(501))), false),
        (set(&full, "author", json!(3)), false),
        (set(&full, "license", json!("x".repeat(101))), false),
        (set(&full, "themes/0", json!([])), false),
        (set(&full, "themes/0/colors", json!({})), false),
        (set(&full, "themes/0/page", json!("portrait")), false),
        (set(&full, "themes/0/light/accent", json!("#ABC")), true),
        (
            set(&full, "themes/0/light/accent", json!("#aabbcc80")),
            true,
        ),
        (set(&full, "themes/0/light/accent", json!("#aabbc")), false),
        (set(&full, "themes/0/light/accent", json!("red")), false),
        (set(&full, "themes/0/light/accent", json!("#abcd")), false),
        (
            set(&full, "themes/0/light/background-veil", json!("#00000080")),
            true,
        ),
        (
            set(&full, "themes/0/light/on-lane", json!("#000000")),
            false,
        ),
        (
            set(&full, "themes/0/light/font-text", json!("#000000")),
            false,
        ),
        (
            set(&full, "themes/0/fonts/mono", json!({"family": "serif"})),
            false,
        ),
        (
            set(
                &full,
                "themes/0/fonts/text/family",
                json!("Überschrift 2_b-c"),
            ),
            true,
        ),
        (
            set(&full, "themes/0/fonts/text/family", json!("x".repeat(60))),
            true,
        ),
        (
            set(&full, "themes/0/fonts/text/family", json!("x".repeat(61))),
            false,
        ),
        (
            set(&full, "themes/0/fonts/text/family", json!("Club, serif")),
            false,
        ),
        (set(&full, "themes/0/fonts/text/family", json!("")), false),
        (
            set(&full, "themes/0/fonts/headings/family", json!("Tangerine")),
            true,
        ),
        (
            set(&full, "themes/0/fonts/headings/family", json!("monospace")),
            true,
        ),
        (
            set(&full, "themes/0/fonts/headings/family", json!("Arial")),
            false,
        ),
        (set(&full, "themes/0/fonts/text/files", json!([])), false),
        (set(&full, "themes/0/fonts/text/size", json!(3)), false),
        (without(&full, &format!("{font_file}/weight")), true),
        (without(&full, &format!("{font_file}/style")), true),
        (
            set(&full, &format!("{font_file}/weight"), json!(1000)),
            true,
        ),
        (
            set(&full, &format!("{font_file}/weight"), json!(1001)),
            false,
        ),
        (set(&full, &format!("{font_file}/weight"), json!(0)), false),
        (
            set(&full, &format!("{font_file}/weight"), json!("700")),
            true,
        ),
        (
            set(&full, &format!("{font_file}/weight"), json!("1 1000")),
            true,
        ),
        (
            set(&full, &format!("{font_file}/weight"), json!("0700")),
            false,
        ),
        (
            set(&full, &format!("{font_file}/weight"), json!("bold")),
            false,
        ),
        (
            set(&full, &format!("{font_file}/weight"), json!("100  900")),
            false,
        ),
        (
            set(&full, &format!("{font_file}/style"), json!("oblique")),
            false,
        ),
        (
            set(&full, &format!("{font_file}/file"), json!("club.otf")),
            true,
        ),
        (
            set(
                &full,
                &format!("{font_file}/file"),
                json!("fonts/club.WOFF2"),
            ),
            false,
        ),
        (
            set(
                &full,
                &format!("{font_file}/file"),
                json!("images/logo.svg"),
            ),
            false,
        ),
        (without(&full, &format!("{font_file}/file")), false),
        (set(&full, &format!("{font_file}/extra"), json!(1)), false),
        (
            set(&full, "themes/0/logo/light", json!("a/b/c/logo.png")),
            true,
        ),
        (
            set(&full, "themes/0/logo/light", json!("a/b/c/d/logo.png")),
            false,
        ),
        (set(&full, "themes/0/logo/light", json!("logo.jpeg")), true),
        (set(&full, "themes/0/logo/light", json!("logo.webp")), true),
        (set(&full, "themes/0/logo/light", json!("logo.gif")), false),
        (set(&full, "themes/0/logo/light", json!("/logo.png")), false),
        (
            set(&full, "themes/0/logo/light", json!("../logo.png")),
            false,
        ),
        (
            set(&full, "themes/0/logo/light", json!("images/.logo.png")),
            false,
        ),
        (
            set(&full, "themes/0/logo/light", json!("images//logo.png")),
            false,
        ),
        (
            set(&full, "themes/0/logo/light", json!("images\\logo.png")),
            false,
        ),
        (
            set(&full, "themes/0/logo/light", json!("bild ä.png")),
            false,
        ),
        (
            set(
                &full,
                "themes/0/logo/light",
                json!(format!("{}.png", "a".repeat(116))),
            ),
            true,
        ),
        (
            set(
                &full,
                "themes/0/logo/light",
                json!(format!("{}.png", "a".repeat(117))),
            ),
            false,
        ),
        (set(&full, "themes/0/logo/print", json!("logo.png")), false),
        (without(&full, "themes/0/logo/dark"), true),
        (set(&full, "themes/0/background/fit", json!("tile")), true),
        (
            set(&full, "themes/0/background/fit", json!("contain")),
            true,
        ),
        (
            set(&full, "themes/0/background/fit", json!("stretch")),
            false,
        ),
        (without(&full, "themes/0/background/fit"), true),
        (without(&full, "themes/0"), false),
        (without(&full, "themes"), false),
        (set(&full, "homepage", json!("https://example.org")), false),
        (
            set(
                &full,
                "certificates",
                json!([{"id": "frame", "name": "Frame", "page": "portrait", "fields": []}]),
            ),
            true,
        ),
        (
            set(
                &full,
                "layouts",
                json!([{"id": "tv", "name": "TV",
                        "variants": {"wide": {"columns": 1, "rows": 1, "blocks": []}}}]),
            ),
            true,
        ),
        (
            set(
                &full,
                "plugins",
                json!([{"id": "board", "name": "Board", "blocks": []}]),
            ),
            false,
        ),
        (
            set(
                &full,
                "certificates",
                json!([{"page": "portrait", "fields": []}]),
            ),
            false,
        ),
    ] {
        kind.agree(&sample, expected);
    }
}

#[test]
fn schema_and_parser_agree_on_certificate_designs() {
    let full: Value = serde_json::from_str(CERTIFICATE_EXAMPLE).unwrap();
    let kind = extension();
    let c = "certificates/0";
    let fields = "certificates/0/fields";
    let logo = json!({"kind": "logo", "x": 0, "y": 0, "width": 10, "height": 10});
    let font = json!({"family": "Extra", "files": [{"file": "fonts/extra.woff2"}]});
    for (sample, expected) in [
        (without(&full, c), false),
        (set(&full, c, json!([])), false),
        (set(&full, "themes", json!([{}])), false),
        (set(&full, &format!("{c}/rotate"), json!(90)), false),
        (without(&full, &format!("{c}/page")), false),
        (set(&full, &format!("{c}/page"), json!("a5")), false),
        (without(&full, &format!("{c}/paper")), true),
        (set(&full, &format!("{c}/paper"), json!("#FFF")), true),
        (set(&full, &format!("{c}/paper"), json!("white")), false),
        (without(&full, &format!("{c}/background")), true),
        (without(&full, &format!("{c}/background/file")), false),
        (
            set(&full, &format!("{c}/background/fit"), json!("cover")),
            false,
        ),
        (
            set(&full, &format!("{c}/background/file"), json!("frame.gif")),
            false,
        ),
        (
            set(
                &full,
                &format!("{c}/background/file"),
                json!("../frame.svg"),
            ),
            false,
        ),
        (
            set(&full, &format!("{c}/background"), json!("images/frame.svg")),
            false,
        ),
        (without(&full, &format!("{c}/logo")), true),
        (
            set(&full, &format!("{c}/logo"), json!("fonts/club-serif.woff2")),
            false,
        ),
        (
            set(
                &full,
                &format!("{c}/fonts"),
                json!([full["certificates"][0]["fonts"][0], font]),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{c}/fonts"),
                json!(vec![
                    full["certificates"][0]["fonts"][0].clone();
                    MAX_FONTS + 1
                ]),
            ),
            false,
        ),
        (without(&full, &format!("{c}/fonts/0/files")), false),
        (set(&full, &format!("{c}/fonts/0/files"), json!([])), false),
        (
            set(&full, &format!("{c}/fonts/0/family"), json!("Club, Serif")),
            false,
        ),
        (
            set(&full, &format!("{c}/fonts/0/files/0/weight"), json!(0)),
            false,
        ),
        (
            set(&full, &format!("{c}/fonts/0/files/0/file"), json!("a.svg")),
            false,
        ),
        (set(&full, &format!("{c}/fonts/0/size"), json!(3)), false),
        (without(&full, fields), false),
        (set(&full, fields, json!([])), true),
        (
            set(&full, fields, json!(vec![logo.clone(); MAX_FIELDS])),
            true,
        ),
        (
            set(&full, fields, json!(vec![logo.clone(); MAX_FIELDS + 1])),
            false,
        ),
        (set(&full, &format!("{fields}/1"), json!("run")), false),
        (
            set(&full, &format!("{fields}/1/kind"), json!("ribbon")),
            false,
        ),
        (without(&full, &format!("{fields}/1/kind")), false),
        (set(&full, &format!("{fields}/1/rotate"), json!(90)), true),
        (set(&full, &format!("{fields}/1/rotate"), json!(-180)), true),
        (set(&full, &format!("{fields}/1/rotate"), json!(181)), false),
        (
            set(&full, &format!("{fields}/1/rotate"), json!(1.25)),
            false,
        ),
        (set(&full, &format!("{fields}/1/opacity"), json!(1)), false),
        (
            set(
                &full,
                &format!("{fields}/1/shadow"),
                json!({"x": -10, "y": 10}),
            ),
            true,
        ),
        (
            set(&full, &format!("{fields}/1/shadow"), json!({"x": 10.5})),
            false,
        ),
        (
            set(&full, &format!("{fields}/1/shadow"), json!({"blur": 1})),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/1/box"),
                json!({"fill": "#fff", "border_color": "#000", "border_width": 5, "border_style": "dashed", "radius": 150, "skew": -45, "padding_x": 20, "padding_y": 0}),
            ),
            true,
        ),
        (
            set(&full, &format!("{fields}/1/box"), json!({"skew": 45.5})),
            false,
        ),
        (
            set(&full, &format!("{fields}/1/box"), json!({"radius": 0.05})),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/1/box"),
                json!({"border_style": "dotted"}),
            ),
            false,
        ),
        (
            set(&full, &format!("{fields}/1/box"), json!({"color": "#fff"})),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/2/box"),
                json!({"padding_x": 20.5}),
            ),
            false,
        ),
        (set(&full, &format!("{fields}/15/box"), json!({})), false),
        (set(&full, &format!("{fields}/15/radius"), json!(1)), false),
        (
            set(&full, &format!("{fields}/16/padding_x"), json!(1)),
            false,
        ),
        (
            set(&full, &format!("{fields}/16/radius"), json!(150.5)),
            false,
        ),
        (
            set(&full, &format!("{fields}/8/label_above"), json!(1)),
            false,
        ),
        (
            set(&full, &format!("{fields}/8/cell_gap"), json!(20.5)),
            false,
        ),
        (
            set(&full, &format!("{fields}/8/icon_size"), json!(0.9)),
            false,
        ),
        (
            set(&full, &format!("{fields}/8/icon_size"), json!(50)),
            true,
        ),
        (
            set(
                &full,
                &format!("{fields}/8/per_value"),
                json!({"speed": {}}),
            ),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/8/per_value"),
                json!({"pole": {"weight": 10}, "fastest": {"color": "#000"}}),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{fields}/8/per_value"),
                json!({"best": {"weight": 0.05}}),
            ),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/8/per_value"),
                json!({"best": {"icon": "fonts/x.woff2"}}),
            ),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/8/per_value"),
                json!({"best": {"size": 1}}),
            ),
            false,
        ),
        (set(&full, &format!("{fields}/9/cell"), json!({})), false),
        (
            set(&full, &format!("{fields}/1/fit"), json!("cover")),
            false,
        ),
        (set(&full, &format!("{fields}/1/text"), json!("Hi")), false),
        (set(&full, &format!("{fields}/2/size"), json!(10)), false),
        (
            set(&full, &format!("{fields}/2/file"), json!("images/a.png")),
            false,
        ),
        (
            set(&full, &format!("{fields}/5/layout"), json!("row")),
            false,
        ),
        (
            set(&full, &format!("{fields}/5/line_color"), json!("#000")),
            false,
        ),
        (
            set(&full, &format!("{fields}/14/layout"), json!("row")),
            false,
        ),
        (
            set(&full, &format!("{fields}/8/line_color"), json!("#000")),
            false,
        ),
        (without(&full, &format!("{fields}/1/x")), false),
        (without(&full, &format!("{fields}/1/height")), false),
        (set(&full, &format!("{fields}/1/x"), json!(0)), true),
        (set(&full, &format!("{fields}/1/x"), json!(20.1)), true),
        (set(&full, &format!("{fields}/1/x"), json!(20.7)), true),
        (set(&full, &format!("{fields}/1/x"), json!(0.3)), true),
        (set(&full, &format!("{fields}/1/x"), json!(20.25)), false),
        (set(&full, &format!("{fields}/1/x"), json!(-1)), false),
        (set(&full, &format!("{fields}/1/x"), json!("20")), false),
        (set(&full, &format!("{fields}/1/x"), json!(296.1)), false),
        (set(&full, &format!("{fields}/1/y"), json!(209.1)), false),
        (set(&full, &format!("{fields}/1/width"), json!(1)), true),
        (set(&full, &format!("{fields}/1/width"), json!(0.9)), false),
        (
            set(&full, &format!("{fields}/1/width"), json!(297.1)),
            false,
        ),
        (
            set(&full, &format!("{fields}/1/height"), json!(210.1)),
            false,
        ),
        (set(&full, &format!("{c}/page"), json!("portrait")), false),
        (without(&full, &format!("{fields}/1/size")), false),
        (set(&full, &format!("{fields}/1/size"), json!(4)), true),
        (set(&full, &format!("{fields}/1/size"), json!(200)), true),
        (set(&full, &format!("{fields}/1/size"), json!(12.5)), true),
        (set(&full, &format!("{fields}/1/size"), json!(3.9)), false),
        (set(&full, &format!("{fields}/1/size"), json!(400)), true),
        (set(&full, &format!("{fields}/1/size"), json!(400.1)), false),
        (set(&full, &format!("{fields}/1/size"), json!(12.25)), true),
        (
            set(&full, &format!("{fields}/1/size"), json!(12.345)),
            false,
        ),
        (
            set(&full, &format!("{fields}/1/letter_spacing"), json!(-0.06)),
            true,
        ),
        (
            set(&full, &format!("{fields}/1/letter_spacing"), json!(2.5)),
            false,
        ),
        (
            set(&full, &format!("{fields}/1/line_height"), json!(0.73)),
            true,
        ),
        (
            set(&full, &format!("{fields}/1/line_height"), json!(0.4)),
            false,
        ),
        (
            set(&full, &format!("{fields}/1/uppercase"), json!(true)),
            true,
        ),
        (
            set(&full, &format!("{fields}/1/uppercase"), json!(1)),
            false,
        ),
        (
            set(&full, &format!("{fields}/1/valign"), json!("bottom")),
            true,
        ),
        (
            set(&full, &format!("{fields}/1/valign"), json!("center")),
            false,
        ),
        (set(&full, &format!("{fields}/1/wrap_size"), json!(8)), true),
        (set(&full, &format!("{fields}/1/suffix"), json!({})), false),
        (
            set(
                &full,
                &format!("{fields}/3/suffix"),
                json!({"scale": 0.3, "color": "#e0301e", "gap": 0.15}),
            ),
            true,
        ),
        (
            set(&full, &format!("{fields}/3/suffix"), json!({"scale": 1.5})),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/3/word"),
                json!({"size": 26, "gap": 6, "letter_spacing": -0.01}),
            ),
            true,
        ),
        (
            set(&full, &format!("{fields}/3/word"), json!({"bold": true})),
            false,
        ),
        (
            set(&full, &format!("{fields}/3/scale_by_digits"), json!(true)),
            true,
        ),
        (
            set(&full, &format!("{fields}/8/layout"), json!("table")),
            true,
        ),
        (
            set(&full, &format!("{fields}/8/rule_width"), json!(0.3)),
            true,
        ),
        (
            set(&full, &format!("{fields}/8/divider_width"), json!(5.5)),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/8/label_font"),
                json!({"family": "Inter", "weight": 400}),
            ),
            true,
        ),
        (
            set(&full, &format!("{fields}/14/text"), json!("{t:date}")),
            true,
        ),
        (
            set(&full, &format!("{fields}/14/line_width"), json!(0.35)),
            true,
        ),
        (
            set(&full, &format!("{fields}/2/align"), json!("left")),
            true,
        ),
        (set(&full, &format!("{fields}/2/size"), json!(10)), false),
        (
            set(&full, &format!("{fields}/15/thickness"), json!(0)),
            false,
        ),
        (
            set(&full, &format!("{fields}/16/thickness"), json!(1)),
            false,
        ),
        (set(&full, &format!("{fields}/18/y"), json!(190)), false),
        (without(&full, &format!("{fields}/18/follows")), false),
        (
            set(&full, &format!("{fields}/18/follows/gap"), json!(-2.5)),
            true,
        ),
        (
            set(&full, &format!("{fields}/18/follows/gap"), json!(0.25)),
            false,
        ),
        (
            set(&full, &format!("{fields}/18/follows/after"), json!("crew")),
            false,
        ),
        (set(&full, &format!("{fields}/17/id"), json!("Crew")), false),
        (set(&full, &format!("{fields}/1/min_size"), json!(12)), true),
        (set(&full, &format!("{fields}/1/min_size"), json!(3)), false),
        (
            set(&full, &format!("{fields}/1/color"), json!("#12345")),
            false,
        ),
        (
            set(&full, &format!("{fields}/1/align"), json!("left")),
            true,
        ),
        (
            set(&full, &format!("{fields}/1/align"), json!("justify")),
            false,
        ),
        (
            set(&full, &format!("{fields}/1/font"), json!("Inter")),
            false,
        ),
        (set(&full, &format!("{fields}/1/font"), json!({})), false),
        (
            set(
                &full,
                &format!("{fields}/1/font"),
                json!({"family": "serif"}),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{fields}/1/font"),
                json!({"family": "Fraunces"}),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{fields}/1/font"),
                json!({"family": "Club Serif"}),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{fields}/1/font"),
                json!({"family": "A, B"}),
            ),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/1/font"),
                json!({"family": "Inter", "weight": 1000, "style": "italic"}),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{fields}/1/font"),
                json!({"family": "Inter", "weight": 0}),
            ),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/1/font"),
                json!({"family": "Inter", "weight": "700"}),
            ),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/1/font"),
                json!({"family": "Inter", "style": "oblique"}),
            ),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/1/font"),
                json!({"family": "Inter", "size": 3}),
            ),
            false,
        ),
        (without(&full, &format!("{fields}/0/text")), false),
        (set(&full, &format!("{fields}/0/text"), json!("")), false),
        (
            set(&full, &format!("{fields}/0/text"), json!("Line\nbreak")),
            true,
        ),
        (
            set(
                &full,
                &format!("{fields}/0/text"),
                json!("ä".repeat(MAX_TEXT_CHARS)),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{fields}/0/text"),
                json!("x".repeat(MAX_TEXT_CHARS + 1)),
            ),
            false,
        ),
        (set(&full, &format!("{fields}/0/text"), json!(3)), false),
        (set(&full, &format!("{fields}/2/fit"), json!("tile")), false),
        (without(&full, &format!("{fields}/2/fit")), true),
        (without(&full, &format!("{fields}/13/file")), false),
        (
            set(
                &full,
                &format!("{fields}/13/file"),
                json!("fonts/club-serif.woff2"),
            ),
            false,
        ),
        (
            set(
                &full,
                &format!("{fields}/13/file"),
                json!("images/sponsor.webp"),
            ),
            true,
        ),
        (
            set(&full, &format!("{fields}/8/layout"), json!("column")),
            true,
        ),
        (
            set(&full, &format!("{fields}/8/layout"), json!("grid")),
            false,
        ),
        (
            set(&full, &format!("{fields}/8/label_size"), json!(2)),
            false,
        ),
        (
            set(&full, &format!("{fields}/8/label_color"), json!("grey")),
            false,
        ),
        (
            set(&full, &format!("{fields}/14/line_color"), json!("black")),
            false,
        ),
    ] {
        kind.agree(&sample, expected);
    }
}

#[test]
fn only_the_parser_compares_a_certificate_designs_values() {
    let full: Value = serde_json::from_str(CERTIFICATE_EXAMPLE).unwrap();
    let kind = extension();
    let fields = "certificates/0/fields";
    let club = full["certificates"][0]["fonts"][0].clone();
    for sample in [
        // On the page by each value, past its edge together.
        set(&full, &format!("{fields}/1/x"), json!(41)),
        set(&full, &format!("{fields}/1/y"), json!(203)),
        set(&full, &format!("{fields}/1/min_size"), json!(12.1)),
        set(
            &full,
            &format!("{fields}/1/font"),
            json!({"family": "Arial"}),
        ),
        set(&full, "certificates/0/fonts", json!([club.clone(), club])),
        // A family the fields use, without the design's fonts.
        without(&full, "certificates/0/fonts"),
    ] {
        assert!(kind.validator.is_valid(&sample), "{sample:#}");
        assert!(!(kind.parse)(&sample.to_string()), "{sample:#}");
    }
}

#[test]
fn a_written_certificate_design_matches_the_schema() {
    let full: Value = serde_json::from_str(CERTIFICATE_EXAMPLE).unwrap();
    let kind = extension();
    for design in [
        CertificateFile::from_value(&first_part(&full, ExtensionKind::Certificate).unwrap())
            .unwrap(),
        certificate_file::starter_design(),
    ] {
        let written = with_part(&full, "certificates", &design);
        kind.agree(&written, true);
    }
}

#[test]
fn the_extension_schema_states_the_certificate_rules() {
    let schema: Value = serde_json::from_str(EXTENSION_SCHEMA).unwrap();
    let defs = &schema["$defs"];
    let certificate = &defs["certificate"];
    let field = &defs["certificate_field"];
    let strings = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item.as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(certificate["properties"]["fields"]["maxItems"], MAX_FIELDS);
    assert_eq!(certificate["properties"]["fonts"]["maxItems"], MAX_FONTS);
    assert_eq!(
        defs["certificate_font"]["properties"]["files"]["maxItems"],
        theme::MAX_FONT_FILES
    );
    assert_eq!(field["properties"]["text"]["maxLength"], MAX_TEXT_CHARS);
    assert_eq!(defs["certificate_pt"]["minimum"], MIN_TEXT_SIZE.get());
    assert_eq!(defs["certificate_pt"]["maximum"], MAX_TEXT_SIZE.get());
    assert_eq!(
        strings(&certificate["properties"]["page"]["enum"]),
        Page::ALL.map(|page| page.as_str().to_owned())
    );
    for rule in certificate["allOf"].as_array().unwrap() {
        let page =
            Page::parse(rule["if"]["properties"]["page"]["const"].as_str().unwrap()).unwrap();
        let bounds = &rule["then"]["properties"]["fields"]["items"]["properties"];
        assert_eq!(bounds["width"]["maximum"], page.width().get());
        assert_eq!(bounds["height"]["maximum"], page.height().get());
        assert_eq!(bounds["x"]["maximum"], page.width().get() - 1.0);
        assert_eq!(bounds["y"]["maximum"], page.height().get() - 1.0);
    }
    assert_eq!(
        strings(&field["properties"]["kind"]["enum"]),
        FieldKind::ALL.map(|kind| kind.as_str().to_owned())
    );
    let mut stated = Vec::new();
    for rule in field["allOf"].as_array().unwrap() {
        let kinds = &rule["if"]["properties"]["kind"];
        let kinds = match kinds.get("const") {
            Some(kind) => vec![kind.as_str().unwrap().to_owned()],
            None => strings(&kinds["enum"]),
        };
        for name in kinds {
            let kind = FieldKind::parse(&name).unwrap();
            let mut keys = strings(&rule["then"]["propertyNames"]["enum"]);
            let mut known: Vec<String> = kind.keys().into_iter().map(str::to_owned).collect();
            keys.sort();
            known.sort();
            assert_eq!(keys, known, "{name}");
            let required = rule["then"]
                .get("required")
                .map(strings)
                .unwrap_or_default();
            let wanted: Vec<&str> = match kind {
                FieldKind::Text => vec!["text", "size"],
                FieldKind::Image => vec!["file"],
                kind if kind.is_text() => vec!["size"],
                _ => vec![],
            };
            assert_eq!(required, wanted, "{name}");
            stated.push(kind);
        }
    }
    stated.sort_by_key(|kind| kind.as_str());
    let mut all = FieldKind::ALL.to_vec();
    all.sort_by_key(|kind| kind.as_str());
    assert_eq!(stated, all);
}

#[test]
fn the_extension_schema_states_the_public_design_values() {
    let schema: Value = serde_json::from_str(EXTENSION_SCHEMA).unwrap();
    let colors: Vec<&str> = schema["$defs"]["colors"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut public: Vec<&str> = theme::public_colors().collect();
    let mut stated = colors.clone();
    public.sort();
    stated.sort();
    assert_eq!(stated, public);
    let fonts: Vec<&str> = schema["$defs"]["theme"]["properties"]["fonts"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut slots: Vec<&str> = theme::font_slots().collect();
    let mut stated = fonts.clone();
    slots.sort();
    stated.sort();
    assert_eq!(stated, slots);
    assert_eq!(schema["properties"]["api"]["const"], EXTENSION_API);
}

#[test]
fn the_extension_schema_states_the_bundled_and_generic_families() {
    let schema: Value = serde_json::from_str(EXTENSION_SCHEMA).unwrap();
    let stated: Vec<&str> = schema["$defs"]["font"]["then"]["properties"]["family"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|family| family.as_str().unwrap())
        .collect();
    let known: Vec<&str> = theme::bundled_families()
        .iter()
        .map(String::as_str)
        .chain(theme::GENERIC_FAMILIES)
        .collect();
    assert_eq!(stated, known);
}

#[test]
fn the_extension_schema_states_the_parsers_limits() {
    let schema: Value = serde_json::from_str(EXTENSION_SCHEMA).unwrap();
    let defs = &schema["$defs"];
    assert_eq!(defs["path"]["maxLength"], MAX_PATH_CHARS);
    assert_eq!(schema["properties"]["name"]["maxLength"], MAX_NAME_CHARS);
    assert_eq!(
        schema["properties"]["author"]["maxLength"],
        MAX_AUTHOR_CHARS
    );
    assert_eq!(
        schema["properties"]["license"]["maxLength"],
        MAX_AUTHOR_CHARS
    );
    assert_eq!(
        schema["properties"]["description"]["maxLength"],
        MAX_DESCRIPTION_CHARS
    );
    assert_eq!(
        defs["font"]["properties"]["files"]["maxItems"],
        theme::MAX_FONT_FILES
    );
    // A list of parts for each kind, each of its own definition.
    for kind in ExtensionKind::ALL {
        let list = &schema["properties"][kind.list()];
        assert_eq!(list["maxItems"], MAX_PARTS, "{}", kind.list());
        assert_eq!(
            list["items"]["$ref"],
            format!("#/$defs/{}", kind.as_str()),
            "{}",
            kind.list()
        );
        let part = &defs[kind.as_str()];
        assert_eq!(part["properties"]["id"]["$ref"], "#/$defs/part_id");
        assert_eq!(part["properties"]["name"]["$ref"], "#/$defs/part_name");
        assert_eq!(part["additionalProperties"], false);
    }
    assert_eq!(defs["part_name"]["maxLength"], MAX_NAME_CHARS);
    let lists: Vec<&str> = schema["anyOf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|rule| rule["required"][0].as_str().unwrap())
        .collect();
    assert_eq!(lists, ExtensionKind::ALL.map(|kind| kind.list()).to_vec());
}

#[test]
fn each_invalid_layout_example_is_refused_for_its_rule() {
    let examples = extension_examples();
    let at = "layouts[0].variants";
    let block = format!("{at}.wide.blocks[0]");
    let expected = [
        (
            "block-type",
            ExtensionReason::BadValue,
            format!("{block}.block"),
        ),
        (
            "fit-row",
            ExtensionReason::BadValue,
            format!("{at}.wide.fit_rows[0]"),
        ),
        (
            "grid",
            ExtensionReason::BadValue,
            format!("{at}.wide.columns"),
        ),
        (
            "image",
            ExtensionReason::UnknownValue,
            format!("{block}.image"),
        ),
        ("no-wide", ExtensionReason::BadValue, format!("{at}.wide")),
        (
            "none",
            ExtensionReason::BadValue,
            "layouts[0].variants".to_owned(),
        ),
        ("outside", ExtensionReason::BadValue, format!("{block}.x")),
        (
            "setting",
            ExtensionReason::BadValue,
            format!("{block}.settings.seconds"),
        ),
        (
            "too-many-blocks",
            ExtensionReason::BadValue,
            format!("{at}.wide.blocks"),
        ),
        (
            "unknown-value",
            ExtensionReason::UnknownValue,
            format!("{block}.rotate"),
        ),
        (
            "variant",
            ExtensionReason::UnknownValue,
            format!("{at}.square"),
        ),
    ];
    let mut names: Vec<&str> = examples
        .iter()
        .filter_map(|(name, _, _)| {
            name.strip_prefix("extension.v1.invalid-layout-")?
                .strip_suffix(".json")
        })
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        expected
            .iter()
            .map(|(name, _, _)| *name)
            .collect::<Vec<_>>()
    );
    for (name, reason, field) in expected {
        let file = format!("extension.v1.invalid-layout-{name}.json");
        let (_, example, _) = examples.iter().find(|(n, _, _)| *n == file).unwrap();
        let error = ExtensionManifest::from_json(&example.to_string()).unwrap_err();
        assert_eq!((error.reason, error.field), (reason, Some(field)), "{name}");
    }
}

#[test]
fn schema_and_parser_agree_on_layouts() {
    let full: Value = serde_json::from_str(LAYOUT_EXAMPLE).unwrap();
    let kind = extension();
    let variants = "layouts/0/variants";
    let wide = "layouts/0/variants/wide";
    let block = "layouts/0/variants/wide/blocks/0";
    let clock = json!({"block": "clock", "x": 0, "y": 0, "w": 1, "h": 1});
    let forty = "a".repeat(40);
    for (sample, expected) in [
        (without(&full, "layouts/0"), false),
        (set(&full, "layouts/0", json!([])), false),
        (set(&full, "themes", json!([{}])), false),
        (set(&full, "layouts/0/grid", json!(12)), false),
        (without(&full, variants), false),
        (set(&full, variants, json!([])), false),
        (without(&full, &format!("{variants}/tall")), true),
        (without(&full, &format!("{variants}/phone")), true),
        (without(&full, wide), false),
        (set(&full, &format!("{variants}/square"), json!({})), false),
        (set(&full, &format!("{variants}/tall"), json!({})), false),
        (set(&full, &format!("{wide}/areas"), json!([])), false),
        (without(&full, &format!("{wide}/columns")), false),
        (without(&full, &format!("{wide}/rows")), false),
        (set(&full, &format!("{wide}/columns"), json!(0)), false),
        (set(&full, &format!("{wide}/columns"), json!(24)), true),
        (set(&full, &format!("{wide}/columns"), json!(25)), false),
        (set(&full, &format!("{wide}/rows"), json!(0)), false),
        (set(&full, &format!("{wide}/rows"), json!(12.5)), false),
        (set(&full, &format!("{wide}/rows"), json!("12")), false),
        (without(&full, &format!("{wide}/fit_rows")), true),
        (without(&full, &format!("{wide}/fit_columns")), true),
        (set(&full, &format!("{wide}/fit_rows"), json!([])), true),
        (set(&full, &format!("{wide}/fit_rows"), json!(0)), false),
        (
            set(&full, &format!("{wide}/fit_rows"), json!([3, 3])),
            false,
        ),
        (set(&full, &format!("{wide}/fit_rows"), json!([-1])), false),
        (
            set(&full, &format!("{wide}/fit_columns"), json!([11, 0])),
            true,
        ),
        (
            set(&full, &format!("{wide}/fit_columns"), json!([24])),
            false,
        ),
        (without(&full, &format!("{wide}/padding")), true),
        (
            set(&full, &format!("{wide}/padding"), json!([0, 200])),
            true,
        ),
        (
            set(&full, &format!("{wide}/padding"), json!([0, 201])),
            false,
        ),
        (set(&full, &format!("{wide}/padding"), json!([8])), false),
        (
            set(&full, &format!("{wide}/padding"), json!([8, 8, 8])),
            false,
        ),
        (set(&full, &format!("{wide}/padding"), json!(8)), false),
        (without(&full, &format!("{wide}/gap")), true),
        (set(&full, &format!("{wide}/gap"), json!(200)), true),
        (set(&full, &format!("{wide}/gap"), json!(-1)), false),
        (without(&full, &format!("{wide}/blocks")), false),
        (set(&full, &format!("{wide}/blocks"), json!([])), true),
        (
            set(
                &full,
                &format!("{wide}/blocks"),
                json!(vec![clock.clone(); MAX_BLOCKS]),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{wide}/blocks"),
                json!(vec![clock.clone(); MAX_BLOCKS + 1]),
            ),
            false,
        ),
        (set(&full, block, json!("clock")), false),
        (without(&full, &format!("{block}/block")), false),
        (
            set(&full, &format!("{block}/block"), json!("Header")),
            false,
        ),
        (set(&full, &format!("{block}/block"), json!("3d")), false),
        (set(&full, &format!("{block}/block"), json!(forty)), true),
        (
            set(&full, &format!("{block}/block"), json!(format!("{forty}a"))),
            false,
        ),
        (set(&full, &format!("{block}/block"), json!("9/9.9")), true),
        (
            set(
                &full,
                &format!("{block}/block"),
                json!(format!("{forty}/{forty}.{forty}")),
            ),
            true,
        ),
        (set(&full, &format!("{block}/block"), json!("9.9")), false),
        (
            set(&full, &format!("{block}/block"), json!("club/a.")),
            false,
        ),
        (
            set(&full, &format!("{block}/block"), json!("club.wind")),
            false,
        ),
        (
            set(&full, &format!("{block}/block"), json!("a/b.c.d")),
            false,
        ),
        (
            set(&full, &format!("{block}/block"), json!("a/b/c.d")),
            false,
        ),
        (
            set(&full, &format!("{block}/block"), json!("-a/b.c")),
            false,
        ),
        (set(&full, &format!("{block}/rotate"), json!(90)), false),
        (without(&full, &format!("{block}/x")), false),
        (without(&full, &format!("{block}/h")), false),
        (set(&full, &format!("{block}/y"), json!(-1)), false),
        (set(&full, &format!("{block}/w"), json!(0)), false),
        (set(&full, &format!("{block}/h"), json!(25)), false),
        (
            set(&full, &format!("{block}/image"), json!("images/a.png")),
            false,
        ),
        (
            set(
                &full,
                "layouts/0/variants/wide/blocks/2/image",
                json!("a.gif"),
            ),
            false,
        ),
        (
            set(
                &full,
                "layouts/0/variants/wide/blocks/2/image",
                json!("../a.png"),
            ),
            false,
        ),
        (
            without(&full, "layouts/0/variants/wide/blocks/2/image"),
            true,
        ),
        (
            set(
                &full,
                "layouts/0/variants/wide/blocks/2/block",
                json!("logo"),
            ),
            true,
        ),
        (set(&full, &format!("{block}/settings"), json!({})), true),
        (set(&full, &format!("{block}/settings"), json!([])), false),
        (
            set(&full, &format!("{block}/settings/Weather"), json!(true)),
            false,
        ),
        (
            set(&full, &format!("{block}/settings/1st"), json!(true)),
            false,
        ),
        (
            set(
                &full,
                &format!(
                    "{block}/settings/a{}",
                    "_".repeat(MAX_SETTING_KEY_CHARS - 1)
                ),
                json!(1),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{block}/settings/a{}", "_".repeat(MAX_SETTING_KEY_CHARS)),
                json!(1),
            ),
            false,
        ),
        (
            set(&full, &format!("{block}/settings/level"), json!(-2.5)),
            true,
        ),
        (
            set(
                &full,
                &format!("{block}/settings/title"),
                json!("x".repeat(MAX_SETTING_TEXT_CHARS)),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{block}/settings/title"),
                json!("x".repeat(MAX_SETTING_TEXT_CHARS + 1)),
            ),
            false,
        ),
        (
            set(&full, &format!("{block}/settings/weather"), json!(null)),
            false,
        ),
        (
            set(&full, &format!("{block}/settings/weather"), json!([true])),
            false,
        ),
        (
            set(
                &full,
                &format!("{block}/settings"),
                json!(
                    (0..MAX_SETTINGS)
                        .map(|n| (format!("s{n}"), json!(n)))
                        .collect::<serde_json::Map<_, _>>()
                ),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{block}/settings"),
                json!(
                    (0..=MAX_SETTINGS)
                        .map(|n| (format!("s{n}"), json!(n)))
                        .collect::<serde_json::Map<_, _>>()
                ),
            ),
            false,
        ),
        // Blocks may overlap.
        (
            set(
                &full,
                "layouts/0/variants/wide/blocks/1",
                json!({"block": "clock", "x": 0, "y": 0, "w": 12, "h": 12}),
            ),
            true,
        ),
    ] {
        kind.agree(&sample, expected);
    }
}

#[test]
fn only_the_parser_compares_a_layouts_values() {
    let full: Value = serde_json::from_str(LAYOUT_EXAMPLE).unwrap();
    let kind = extension();
    let wide = "layouts/0/variants/wide";
    for sample in [
        // On the grid by each value, past its edge together.
        set(&full, &format!("{wide}/blocks/0/x"), json!(1)),
        set(&full, &format!("{wide}/blocks/1/y"), json!(3)),
        // Within the largest grid, but not this one.
        set(&full, &format!("{wide}/blocks/0/x"), json!(12)),
        set(&full, &format!("{wide}/blocks/1/h"), json!(13)),
        set(&full, &format!("{wide}/fit_rows"), json!([12])),
        set(&full, &format!("{wide}/fit_columns"), json!([23])),
    ] {
        assert!(kind.validator.is_valid(&sample), "{sample:#}");
        assert!(!(kind.parse)(&sample.to_string()), "{sample:#}");
    }
}

#[test]
fn a_written_layout_matches_the_schema() {
    let full: Value = serde_json::from_str(LAYOUT_EXAMPLE).unwrap();
    let kind = extension();
    for layout in [
        LayoutFile::from_value(&first_part(&full, ExtensionKind::Layout).unwrap()).unwrap(),
        layout_file::starter_layout(),
    ] {
        let written = with_part(&full, "layouts", &layout);
        kind.agree(&written, true);
    }
    let manifest = ExtensionManifest::from_json(LAYOUT_EXAMPLE).unwrap();
    let written: Value = serde_json::from_str(&manifest.to_json()).unwrap();
    kind.agree(&written, true);
}

#[test]
fn the_extension_schema_states_the_layout_rules() {
    let schema: Value = serde_json::from_str(EXTENSION_SCHEMA).unwrap();
    let defs = &schema["$defs"];
    let variant = &defs["layout_variant"]["properties"];
    let block = &defs["layout_block"];
    let names: Vec<&str> = defs["layout"]["properties"]["variants"]["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut known: Vec<&str> = VariantName::ALL.map(VariantName::as_str).to_vec();
    let mut stated = names.clone();
    known.sort_unstable();
    stated.sort_unstable();
    assert_eq!(stated, known);
    for size in ["columns", "rows"] {
        assert_eq!(variant[size]["minimum"], 1);
        assert_eq!(variant[size]["maximum"], MAX_GRID);
    }
    for fitted in ["fit_rows", "fit_columns"] {
        assert_eq!(variant[fitted]["items"]["maximum"], MAX_GRID - 1);
    }
    assert_eq!(variant["gap"]["maximum"], MAX_SPACING);
    assert_eq!(variant["padding"]["items"]["maximum"], MAX_SPACING);
    assert_eq!(variant["blocks"]["maxItems"], MAX_BLOCKS);
    let cells = &block["properties"];
    for edge in ["x", "y"] {
        assert_eq!(cells[edge]["maximum"], MAX_GRID - 1);
    }
    for span in ["w", "h"] {
        assert_eq!(cells[span]["maximum"], MAX_GRID);
    }
    let pattern = cells["block"]["pattern"].as_str().unwrap();
    assert!(pattern.contains(&format!("{{0,{}}}", MAX_BLOCK_TYPE_CHARS - 1)));
    let settings = &cells["settings"];
    assert_eq!(settings["maxProperties"], MAX_SETTINGS);
    assert_eq!(
        settings["propertyNames"]["pattern"],
        format!("^[a-z][a-z0-9_]{{0,{}}}$", MAX_SETTING_KEY_CHARS - 1)
    );
    assert_eq!(
        settings["additionalProperties"]["anyOf"][0]["maxLength"],
        MAX_SETTING_TEXT_CHARS
    );
    let images: Vec<&str> = block["if"]["properties"]["block"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert_eq!(images, IMAGE_BLOCKS);
}

#[test]
fn each_invalid_plugin_example_is_refused_for_its_rule() {
    let examples = extension_examples();
    let block = "plugins[0].blocks[0]";
    let expected = [
        ("api", ExtensionReason::ApiMismatch, "api".to_owned()),
        (
            "feature",
            ExtensionReason::FeatureMissing,
            "plugins[0].features[0]".into(),
        ),
        (
            "format",
            ExtensionReason::FeatureMissing,
            "plugins[0].format".into(),
        ),
        (
            "http",
            ExtensionReason::FeatureMissing,
            "plugins[0].http[0]".into(),
        ),
        (
            "module",
            ExtensionReason::WrongFileKind,
            format!("{block}.module"),
        ),
        ("none", ExtensionReason::BadValue, "plugins[0]".into()),
        (
            "role",
            ExtensionReason::FeatureMissing,
            "plugins[0].role".into(),
        ),
        (
            "secret",
            ExtensionReason::FeatureMissing,
            "plugins[0].settings[0]".into(),
        ),
        (
            "service",
            ExtensionReason::FeatureMissing,
            "plugins[0].service".into(),
        ),
        (
            "setting",
            ExtensionReason::BadValue,
            format!("{block}.settings[0].type"),
        ),
        (
            "unknown-value",
            ExtensionReason::UnknownValue,
            format!("{block}.icon"),
        ),
    ];
    let mut names: Vec<&str> = examples
        .iter()
        .filter_map(|(name, _, _)| {
            name.strip_prefix("extension.v1.invalid-plugin-")?
                .strip_suffix(".json")
        })
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        expected
            .iter()
            .map(|(name, _, _)| *name)
            .collect::<Vec<_>>()
    );
    for (name, reason, field) in expected {
        let file = format!("extension.v1.invalid-plugin-{name}.json");
        let (_, example, _) = examples.iter().find(|(n, _, _)| *n == file).unwrap();
        let error = ExtensionManifest::from_json(&example.to_string()).unwrap_err();
        assert_eq!((error.reason, error.field), (reason, Some(field)), "{name}");
    }
}

#[test]
fn schema_and_parser_agree_on_plugins() {
    let full: Value = serde_json::from_str(PLUGIN_EXAMPLE).unwrap();
    let kind = extension();
    let view = "plugins/0/views/1";
    let block = "plugins/0/blocks/0";
    let field = "plugins/0/settings/0";
    let switch = json!({"type": "switch", "key": "on", "label": "On"});
    for (sample, expected) in [
        (without(&full, "plugins/0"), false),
        (set(&full, "plugins/0", json!([])), false),
        (set(&full, "layouts/0", json!({})), false),
        (set(&full, "plugins/0/role", json!("read")), true),
        (set(&full, "plugins/0/role", json!("race_control")), false),
        (set(&full, "plugins/0/role", json!("admin")), false),
        (set(&full, "plugins/0/role", json!("owner")), false),
        (set(&full, "plugins/0/features", json!([])), true),
        (set(&full, "plugins/0/features", json!(["publish"])), false),
        (set(&full, "plugins/0/service", json!("service.js")), false),
        (set(&full, "plugins/0/format", json!({})), false),
        (set(&full, "plugins/0/http", json!([])), true),
        (
            set(
                &full,
                "plugins/0/http",
                json!(["https://hooks.example.net/"]),
            ),
            false,
        ),
        (set(&full, "plugins/0/script", json!("a.js")), false),
        (without(&full, "plugins/0/views"), true),
        (without(&full, "plugins/0/blocks"), true),
        (
            without(&without(&full, "plugins/0/views"), "plugins/0/blocks"),
            false,
        ),
        (
            set(
                &set(&full, "plugins/0/views", json!([])),
                "plugins/0/blocks",
                json!([]),
            ),
            false,
        ),
        (set(&full, &format!("{view}/name"), json!("Split")), false),
        (set(&full, &format!("{view}/name"), json!("9-split")), true),
        (
            set(&full, &format!("{view}/name"), json!("a".repeat(41))),
            false,
        ),
        (without(&full, &format!("{view}/title")), false),
        (without(&full, &format!("{view}/module")), false),
        (
            set(&full, &format!("{view}/module"), json!("web/split.ts")),
            false,
        ),
        (
            set(&full, &format!("{view}/module"), json!("../split.js")),
            false,
        ),
        (set(&full, &format!("{view}/shape"), json!("phone")), true),
        (set(&full, &format!("{view}/shape"), json!("square")), false),
        (set(&full, &format!("{view}/lanes"), json!(1)), false),
        (set(&full, &format!("{view}/icon"), json!("x")), false),
        (
            set(
                &full,
                &format!("{view}/title"),
                json!("x".repeat(MAX_TITLE_CHARS)),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{view}/title"),
                json!("x".repeat(MAX_TITLE_CHARS + 1)),
            ),
            false,
        ),
        (
            set(
                &full,
                &format!("{view}/title"),
                json!({"de": "Tafel", "pt-BR": "Quadro"}),
            ),
            true,
        ),
        (set(&full, &format!("{view}/title"), json!({})), false),
        (
            set(&full, &format!("{view}/title"), json!({"english": "Board"})),
            false,
        ),
        (set(&full, &format!("{view}/title"), json!(" ")), false),
        (
            set(
                &full,
                &format!("{view}/note"),
                json!("x".repeat(MAX_NOTE_CHARS + 1)),
            ),
            false,
        ),
        (without(&full, &format!("{block}/name")), false),
        (without(&full, &format!("{block}/size")), true),
        (
            set(&full, &format!("{block}/size/min"), json!([0, 1])),
            false,
        ),
        (
            set(&full, &format!("{block}/size/min"), json!([1, 1, 1])),
            false,
        ),
        (set(&full, &format!("{block}/size/min"), json!([1])), false),
        (
            set(&full, &format!("{block}/size/preferred"), json!([24, 24])),
            true,
        ),
        (
            set(&full, &format!("{block}/size/preferred"), json!([25, 1])),
            false,
        ),
        (without(&full, &format!("{block}/size/min")), false),
        (set(&full, &format!("{field}/key"), json!("Club")), false),
        (
            set(&full, &format!("{field}/key"), json!("a".repeat(32))),
            true,
        ),
        (
            set(&full, &format!("{field}/key"), json!("a".repeat(33))),
            false,
        ),
        (set(&full, &format!("{field}/type"), json!("color")), false),
        (set(&full, &format!("{field}/type"), json!("secret")), false),
        (set(&full, &format!("{field}/max_length"), json!(0)), false),
        (
            set(&full, &format!("{field}/max_length"), json!(10_001)),
            false,
        ),
        (set(&full, &format!("{field}/required"), json!(true)), true),
        (
            set(&full, &format!("{field}/required"), json!("yes")),
            false,
        ),
        (
            set(&full, &format!("{field}/help"), json!("x".repeat(500))),
            true,
        ),
        (
            set(&full, &format!("{field}/help"), json!("x".repeat(501))),
            false,
        ),
        (set(&full, &format!("{field}/unit"), json!("s")), false),
        (set(&full, "plugins/0/settings/1/options", json!([])), false),
        (
            set(
                &full,
                "plugins/0/settings/1/options/0/value",
                json!("x".repeat(41)),
            ),
            false,
        ),
        (without(&full, "plugins/0/settings/1/options"), false),
        (
            set(&full, &format!("{view}/settings/0/step"), json!(0)),
            false,
        ),
        (
            set(&full, &format!("{view}/settings/0/unit"), json!("rows")),
            true,
        ),
        (
            set(
                &full,
                &format!("{view}/settings/1/fields/0/default"),
                json!("red"),
            ),
            false,
        ),
        (
            set(
                &full,
                &format!("{view}/settings/1/fields/0/alpha"),
                json!(true),
            ),
            true,
        ),
        (
            set(
                &full,
                &format!("{view}/settings/1/fields/1"),
                json!({"type": "group",
                "key": "inner", "label": "Inner", "fields": []}),
            ),
            false,
        ),
        (
            set(&full, &format!("{block}/settings"), json!([switch.clone()])),
            true,
        ),
        (
            set(
                &full,
                &format!("{block}/settings"),
                json!([{"type": "secret", "key": "k", "label": "K"}]),
            ),
            false,
        ),
        (
            set(
                &full,
                &format!("{block}/settings"),
                Value::Array(vec![switch; form::MAX_FIELDS + 1]),
            ),
            false,
        ),
    ] {
        kind.agree(&sample, expected);
    }
}

#[test]
fn only_the_parser_compares_a_plugins_values() {
    let full: Value = serde_json::from_str(PLUGIN_EXAMPLE).unwrap();
    let kind = extension();
    let rows = "plugins/0/views/1/settings/0";
    for sample in [
        without(&full, "plugins/0/views/1/name"),
        set(
            &full,
            "plugins/0/blocks",
            json!([
                full["plugins"][0]["blocks"][0].clone(),
                full["plugins"][0]["blocks"][0].clone()
            ]),
        ),
        set(&full, "plugins/0/blocks/0/size/preferred", json!([1, 1])),
        set(&full, &format!("{rows}/default"), json!(30)),
        set(&full, &format!("{rows}/min"), json!(40)),
        set(&full, &format!("{rows}/default"), json!(8.5)),
        set(&full, "plugins/0/settings/1/default", json!("h")),
        set(&full, "plugins/0/settings/1/options/1/value", json!("s")),
        set(&full, "plugins/0/settings/0/default", json!("x".repeat(41))),
        set(
            &full,
            "plugins/0/views/1/settings/1/fields/0/default",
            json!("#ffcc0080"),
        ),
        set(&full, "plugins/0/settings/1/key", json!("club")),
    ] {
        assert!(kind.validator.is_valid(&sample), "{sample:#}");
        assert!(!(kind.parse)(&sample.to_string()), "{sample:#}");
    }
}

#[test]
fn a_written_plugin_matches_the_schema() {
    let full: Value = serde_json::from_str(PLUGIN_EXAMPLE).unwrap();
    let kind = extension();
    let plugin =
        PluginFile::from_value(&first_part(&full, ExtensionKind::Plugin).unwrap()).unwrap();
    let written = with_part(&full, "plugins", &plugin);
    kind.agree(&written, true);
    let manifest = ExtensionManifest::from_json(PLUGIN_EXAMPLE).unwrap();
    let written: Value = serde_json::from_str(&manifest.to_json()).unwrap();
    kind.agree(&written, true);
}

#[test]
fn the_extension_schema_states_the_plugin_rules() {
    let schema: Value = serde_json::from_str(EXTENSION_SCHEMA).unwrap();
    let defs = &schema["$defs"];
    let plugin = &defs["plugin"]["properties"];
    assert_eq!(plugin["role"]["enum"], json!([Role::Read.as_str()]));
    assert_eq!(plugin["features"]["maxItems"], FEATURES.len());
    assert_eq!(plugin["http"]["maxItems"], 0);
    assert_eq!(
        plugin["features"]["items"]["pattern"],
        format!("^[a-z][a-z0-9_]{{0,{}}}$", MAX_FEATURE_CHARS - 1)
    );
    assert_eq!(plugin["views"]["maxItems"], plugin_file::MAX_VIEWS);
    assert_eq!(plugin["blocks"]["maxItems"], plugin_file::MAX_BLOCKS);
    let stated = |name: &str| -> Vec<String> {
        defs[name]["items"]["anyOf"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|entry| entry["$ref"].as_str())
            .map(|reference| reference.trim_start_matches("#/$defs/field_").to_owned())
            .collect()
    };
    let named = |kinds: &[FormFieldKind]| -> Vec<String> {
        kinds
            .iter()
            .filter(|kind| **kind != FormFieldKind::Secret)
            .map(|kind| kind.as_str().to_owned())
            .collect()
    };
    assert_eq!(
        stated("plugin_settings"),
        named(&plugin_file::SETTING_KINDS)
    );
    assert_eq!(
        stated("view_settings"),
        named(&plugin_file::VIEW_SETTING_KINDS)
    );
    for kind in FormFieldKind::ALL
        .into_iter()
        .filter(|kind| *kind != FormFieldKind::Secret)
    {
        let mut keys: Vec<&str> = defs[format!("field_{}", kind.as_str())]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut known: Vec<&str> = form::COMMON_KEYS.to_vec();
        known.extend_from_slice(kind.own_keys());
        keys.sort_unstable();
        known.sort_unstable();
        assert_eq!(keys, known, "{kind:?}");
        assert_eq!(
            defs[format!("field_{}", kind.as_str())]["properties"]["key"]["pattern"],
            format!("^[a-z][a-z0-9_]{{0,{}}}$", form::MAX_KEY_CHARS - 1)
        );
    }
    for (name, max) in [
        ("text_label", form::MAX_LABEL_CHARS),
        ("text_title", MAX_TITLE_CHARS),
        ("text_note", MAX_NOTE_CHARS),
        ("text_help", form::MAX_TEXT_CHARS),
    ] {
        assert_eq!(defs[name]["anyOf"][0]["maxLength"], max, "{name}");
        assert_eq!(
            defs[name]["anyOf"][1]["additionalProperties"]["maxLength"], max,
            "{name}"
        );
        assert_eq!(defs[name]["anyOf"][1]["maxProperties"], form::MAX_LANGUAGES);
    }
    assert_eq!(defs["plugin_settings"]["maxItems"], form::MAX_FIELDS);
    let choice = &defs["field_choice"]["properties"]["options"];
    assert_eq!(choice["maxItems"], form::MAX_OPTIONS);
    assert_eq!(
        choice["items"]["properties"]["value"]["maxLength"],
        form::MAX_OPTION_CHARS
    );
    assert_eq!(
        defs["field_text"]["properties"]["max_length"]["maximum"],
        form::MAX_LENGTH
    );
    assert_eq!(
        defs["field_text"]["properties"]["default"]["maxLength"],
        form::MAX_TEXT_CHARS
    );
    let cells = &defs["plugin_block"]["properties"]["size"]["properties"]["min"];
    assert_eq!(cells["prefixItems"][0]["maximum"], MAX_GRID);
}

const PACKAGE_SCHEMA: &str =
    include_str!("../../../schemas/slotpilot.series-package.v1.schema.json");

/// A package with everything a package can have.
fn full_package() -> Value {
    const UUID: &str = "3f2b8c1e-5d4a-4f6b-9c7d-8e9f0a1b2c3d";
    const UTC: &str = "2026-12-30T10:00:00Z";
    let hash = "0a".repeat(32);
    let item = |content: Value| {
        json!({
            "uuid": UUID, "further_uuids": [UUID], "versions": [UUID], "changed_at": UTC,
            "content": content,
        })
    };
    let entrants = json!([{"driver": UUID, "car": UUID, "team": UUID, "co_drivers": [UUID]}]);
    let plan = json!([
        {"kind": "practice", "race_profile": null}, {"kind": "race", "race_profile": UUID}
    ]);
    json!({
        "format": "slotpilot.series-package", "version": 1, "app_version": "0.4.0",
        "created_at": UTC,
        "series": item(json!({
            "name": "Cup", "kind": "teams",
            "scheme": {
                "points": [3, 2, 1], "linear": false, "fastest_lap": 1, "pole": 1,
                "participation": 0
            },
            "drop_results": 1, "tie_break": "last_round", "closed": true,
            "entrants": entrants, "plan": plan,
        })),
        "days": [
            item(json!({
                "name": "Opening", "date": "2026-12-31", "track": UUID, "entrants": entrants,
                "plan": plan, "cancelled": true,
            })),
            item(json!({
                "name": "",
                "driven": {
                    "started_at": UTC, "finished_at": UTC,
                    "sections": [{
                        "kind": "qualifying", "race_profile": null, "profile_name": "Quali",
                        "status": "done", "run": "r",
                    }],
                    "counted": {"race": "r", "qualifying": "r"},
                },
                "race": UUID, "qualifying": UUID,
            })),
        ],
        "drivers": [item(json!({
            "first_name": "Anna", "last_name": "Berg", "short_name": "ANN",
            "spoken_name": "Änna", "birth_date": "1990-05-17", "guest": true,
            "preferred_car": UUID, "photo": format!("photos/{hash}.png"),
            "melody": format!("melodies/{hash}.mp3"),
        }))],
        "cars": [item(json!({
            "name": "GT3", "maker": "Carrera", "model": "X", "scale": 32, "class": "GT",
            "photo": format!("photos/{hash}.webp"),
        }))],
        "teams": [item(json!({
            "name": "Blue", "short_name": "BLU", "spoken_name": "Bluh", "members": [UUID],
            "melody": format!("melodies/{hash}.wav"),
        }))],
        "results": [item(json!({
            "run": "r", "name": "Final",
            "certificate": {"event": "a", "location": "b", "date": "c", "signature": "d"},
            "drivers": [UUID, null], "cars": [null], "teams": [UUID], "sha256": hash,
        }))],
        "tracks": [{
            "uuid": UUID, "name": "Club", "as_of": UTC,
            "lanes": [{"name": "Outer", "color": "#ff0000", "length_cm": 1240}],
            "logo": format!("track-logos/{UUID}.png"),
        }],
        "race_profiles": [{"uuid": UUID, "name": "Ten laps"}],
    })
}

#[test]
fn series_packages_match_the_schema() {
    use slotpilot_store::series_package::SeriesPackage;
    let validator = validator(PACKAGE_SCHEMA);
    let full = full_package();
    let errors: Vec<_> = validator
        .iter_errors(&full)
        .map(|e| e.to_string())
        .collect();
    assert_eq!(errors, Vec::<String>::new());
    let read: SeriesPackage = serde_json::from_value(full.clone()).unwrap();
    // Nothing of it is lost, so the schema has all the types have.
    let written: Value = serde_json::from_str(&read.to_json()).unwrap();
    assert_eq!(written, full);

    // Both refuse what is not of the format, wherever it is.
    let mut objects = Vec::new();
    object_pointers(&full, String::new(), &mut objects);
    assert!(objects.len() > 25, "{objects:?}");
    for pointer in objects {
        let mut wrong = full.clone();
        wrong.pointer_mut(&pointer).unwrap()["unknown"] = json!(1);
        assert!(!validator.is_valid(&wrong), "{pointer}");
        // The points of a series are read as leniently as everywhere.
        if pointer != "/series/content/scheme" {
            let read = serde_json::from_value::<SeriesPackage>(wrong);
            assert!(read.is_err(), "{pointer}");
        }
    }
}

/// The JSON pointers of every object in `value`.
fn object_pointers(value: &Value, at: String, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                object_pointers(value, format!("{at}/{name}"), found);
            }
            found.push(at);
        }
        Value::Array(items) => {
            for (index, value) in items.iter().enumerate() {
                object_pointers(value, format!("{at}/{index}"), found);
            }
        }
        _ => {}
    }
}

#[test]
fn the_package_schema_states_the_limits() {
    use slotpilot_store::series_package::*;
    let schema: Value = serde_json::from_str(PACKAGE_SCHEMA).unwrap();
    for (list, most) in [
        ("days", MAX_PACKAGE_DAYS),
        ("drivers", MAX_PACKAGE_DRIVERS),
        ("cars", MAX_PACKAGE_CARS),
        ("teams", MAX_PACKAGE_TEAMS),
        ("results", MAX_PACKAGE_RESULTS),
        ("tracks", MAX_PACKAGE_TRACKS),
        ("race_profiles", MAX_PACKAGE_RACE_PROFILES),
    ] {
        let stated = schema["properties"][list]["maxItems"].as_u64();
        assert_eq!(stated, Some(most as u64), "{list}");
    }
}
