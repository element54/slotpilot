//! The chosen track and race profile in the diagnostics package: only the
//! fields named here get in, so that a field added to the file format is
//! looked at before it leaves the computer (a test compares the lists with
//! the schemas).

use serde_json::{Map, Value};

use super::scrub::Scrubber;

/// Fields with a number, a switch, a choice of the program's or a colour,
/// and those that hold other fields.
const PLAIN: &[&str] = &[
    // Track profiles.
    "format",
    "version",
    "grid",
    "devices",
    "lanes",
    "buttons",
    "chaos_buttons",
    "start_buttons",
    "start_button_hold_s",
    "sensor_bounce",
    "marks_per_lap",
    "main",
    "connection",
    "kind",
    "rejections",
    "laps",
    "type",
    "on_failure",
    "start_lights",
    "shape",
    "red",
    "green",
    "yellow",
    "ambers",
    "yellow_blinks",
    "brightness",
    "leds",
    "rows",
    "columns",
    "start",
    "zigzag",
    "halts",
    "own_start_lights",
    "box_number",
    "baud",
    "switch_wled",
    "relays",
    "start_light",
    "color",
    "min_lap_s",
    "length_cm",
    "sensor",
    "power",
    "chaos_button",
    "refuel",
    "timing_points",
    "speed_trap",
    "entry",
    "exit",
    "distance_cm",
    "sector",
    "input",
    "active",
    "key",
    "action",
    "lane",
    "output",
    "on",
    // Race profiles.
    "mode",
    "finish",
    "time_end",
    "lane_off_at_finish",
    "ranking",
    "knockout",
    "pursuit",
    "start_when_ready",
    "sensor_bounce_notice",
    "pause",
    "practice",
    "qualifying",
    "fuel",
    "tires",
    "rain",
    "driving_style",
    "scale",
    "penalties",
    "pit_stops",
    "driver_changes",
    "meeting",
    "delay_s",
    "every",
    "warn_laps",
    "warn_s",
    "order",
    "max_gap_s",
    "running_lap",
    "race_clock",
    "time_limit_s",
    "length",
    "consumption_per_lap",
    "low_level",
    "reminders",
    "empty_tank",
    "carry_between_heats",
    "per_second",
    "amount",
    "penalty_s",
    "wear_per_lap",
    "worn_level",
    "change_s",
    "worn",
    "wrong_type_penalty_s",
    "rain_tires_dry_factor",
    "at_level_s",
    "at_zero_s",
    "random",
    "warning_s",
    "tire_change_s",
    "average_dry_s",
    "average_rain_s",
    "shortest_rain_s",
    "shortest_dry_s",
    "every_s",
    "chance",
    "shortest_s",
    "longest_s",
    "reference",
    "fast_factor",
    "slow_factor",
    "slow_percent",
    "race",
    "resume",
    "roll_out_s",
    "false_start",
    "stop_and_go",
    "catalog",
    "chaos",
    "stand_s",
    "within_laps",
    "replacement_s",
    "penalty",
    "min_stand_s",
    "max",
    "min",
    "stops",
    "then",
    "plan",
    "procedure",
    "min_changes",
    "max_stint",
    "min_share",
    "off_s",
    "changes",
    "stint_s",
    "percent",
    "rotation",
    "seeding",
    "heat_rotation",
    "finalists",
    "final_rotation",
    "time_s",
    "duration_s",
];

/// Fields with a text someone entered.
const TEXTS: &[&str] = &["name", "id", "device", "port"];

/// Fields with where a device is, and the kind of its placeholder.
const ADDRESSES: &[(&str, &str)] = &[("host", "host"), ("address", "mac"), ("uid", "device")];

/// Fields known and left out: the logo, a picture, and the UUID, which files
/// the club gives away have too.
#[cfg(test)]
const LEFT_OUT: &[&str] = &["logo", "data", "uuid"];

/// `profile`, the JSON of a profile file, with its known fields only,
/// scrubbed.
pub fn scrub(profile: &Value, scrubber: &Scrubber) -> Value {
    match profile {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .filter_map(|(key, value)| Some((key.clone(), field(key, value, scrubber)?)))
                .collect::<Map<_, _>>(),
        ),
        Value::Array(items) => items.iter().map(|item| scrub(item, scrubber)).collect(),
        plain => plain.clone(),
    }
}

/// The value of the field `key`; `None` leaves it out.
fn field(key: &str, value: &Value, scrubber: &Scrubber) -> Option<Value> {
    if PLAIN.contains(&key) {
        return Some(scrub(value, scrubber));
    }
    let Value::String(text) = value else {
        // A port may be a number, an address may be missing.
        let known = TEXTS.contains(&key) || ADDRESSES.iter().any(|(name, _)| *name == key);
        return (known && !value.is_object() && !value.is_array()).then(|| value.clone());
    };
    if TEXTS.contains(&key) {
        return Some(Value::String(scrubber.value(text)));
    }
    let (_, kind) = ADDRESSES.iter().find(|(name, _)| *name == key)?;
    Some(Value::String(address(text, kind, scrubber)))
}

/// Where a device is, scrubbed: what no pattern knows, such as a host's
/// bare name, becomes a placeholder too.
pub fn address(text: &str, kind: &'static str, scrubber: &Scrubber) -> String {
    let scrubbed = scrubber.value(text);
    let local = ["localhost", "127.", "::1", "[::1]"]
        .iter()
        .any(|local| text.starts_with(local));
    if scrubbed == text && scrubber.replaces_names() && !local {
        return scrubber.numbered(kind, text);
    }
    scrubbed
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::scrub::{Known, Person};
    use super::*;

    fn scrubber(names: bool) -> Scrubber {
        let known = Known {
            secrets: Vec::new(),
            people: vec![Person {
                placeholder: "Driver 1".to_owned(),
                names: vec!["Anna".to_owned(), "Start".to_owned()],
            }],
        };
        Scrubber::new(&known, names)
    }

    /// The names of all properties in a schema.
    fn properties(schema: &Value, found: &mut Vec<String>) {
        match schema {
            Value::Object(fields) => {
                for (key, value) in fields {
                    if let ("properties", Value::Object(properties)) = (key.as_str(), value) {
                        found.extend(properties.keys().cloned());
                    }
                    properties_of(value, found);
                }
            }
            other => properties_of(other, found),
        }
    }

    fn properties_of(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Object(_) => properties(value, found),
            Value::Array(items) => items.iter().for_each(|item| properties(item, found)),
            _ => {}
        }
    }

    #[test]
    fn every_field_of_the_profiles_was_looked_at() {
        let mut found = Vec::new();
        for schema in [
            include_str!("../../../../schemas/slotpilot.track.v2.schema.json"),
            include_str!("../../../../schemas/slotpilot.race.v1.schema.json"),
        ] {
            properties(&serde_json::from_str(schema).unwrap(), &mut found);
        }
        assert!(found.len() > 100);
        for key in found {
            let key = key.as_str();
            let known = PLAIN.contains(&key)
                || TEXTS.contains(&key)
                || LEFT_OUT.contains(&key)
                || ADDRESSES.iter().any(|(name, _)| *name == key);
            assert!(
                known,
                "may the profile's field {key} get into the diagnostics package? \
                 Add it to a list in profile_fields.rs"
            );
        }
    }

    #[test]
    fn unknown_fields_and_logos_stay_out() {
        let profile = json!({
            "name": "Annas Keller",
            "logo": {"type": "image/png", "data": "AAAA"},
            "wifi_password": "hunter2",
            "lanes": [{"name": "Start", "api": {"token": "x"}, "min_lap_s": 1.5}],
            "buttons": [{"key": "start", "device": "anna-box"}],
        });
        assert_eq!(
            scrub(&profile, &scrubber(true)),
            json!({
                "name": "Driver 1s Keller",
                "lanes": [{"name": "Driver 1", "min_lap_s": 1.5}],
                "buttons": [{"key": "start", "device": "Driver 1-box"}],
            })
        );
        let kept = scrub(&profile, &scrubber(false));
        assert_eq!(kept["name"], "Annas Keller");
        assert_eq!(kept.get("logo"), None);
        assert_eq!(kept.get("wifi_password"), None);
    }

    #[test]
    fn where_a_device_is_becomes_a_placeholder() {
        let profile = json!({"devices": [
            {"connection": {"kind": "osrp_tcp", "host": "clubbox", "port": 5333}},
            {"connection": {"kind": "osrp_tcp", "host": "192.168.1.9", "uid": "7C1F0A93D2E4"}},
            {"connection": {"kind": "osrp_ble", "uid": "ABCD"}},
            {"connection": {"kind": "carrera_cu_ble", "address": null}},
            {"connection": {"kind": "osrp_serial", "port": "/dev/ttyACM0"}},
            {"connection": {"kind": "osrp_tcp", "host": "127.0.0.1"}},
        ]});
        assert_eq!(
            scrub(&profile, &scrubber(true)),
            json!({"devices": [
                {"connection": {"kind": "osrp_tcp", "host": "host-1", "port": 5333}},
                {"connection": {"kind": "osrp_tcp", "host": "ip-1", "uid": "device-1"}},
                {"connection": {"kind": "osrp_ble", "uid": "device-2"}},
                {"connection": {"kind": "carrera_cu_ble", "address": null}},
                {"connection": {"kind": "osrp_serial", "port": "/dev/ttyACM0"}},
                {"connection": {"kind": "osrp_tcp", "host": "127.0.0.1"}},
            ]})
        );
        assert_eq!(scrub(&profile, &scrubber(false)), profile);
    }
}
