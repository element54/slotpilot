//! The devices of a track profile: their ids, what their failure does, and
//! the checks of the list of devices.

use std::fmt;

use super::controller::{ControllerChoice, ControllerFile, OsrpTarget};
use super::start_light::{MAX_START_LIGHTS, StartLight, StartLightFile, check_lamps};
use super::{ProfileError, invalid, is_false, required_name};
use serde::{Deserialize, Serialize};

/// The most devices a track profile may have.
pub const MAX_DEVICES: usize = 16;

/// What a device's id must look like, as errors say it.
const DEVICE_ID_RULE: &str = "a device id is 1 to 32 lower-case letters, digits, '-' or '_', \
                              starting with a letter or digit";

/// The id of a device of a track profile: 1 to [`DeviceId::MAX_LEN`]
/// lower-case ASCII letters, digits, `-` and `_`, starting with a letter
/// or digit. Pins name their device by it. It is kept inline, so that it
/// and the pins that carry it are `Copy`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DeviceId {
    len: u8,
    bytes: [u8; DeviceId::MAX_LEN],
}

impl DeviceId {
    /// The longest id, in characters.
    pub const MAX_LEN: usize = 32;

    /// `text` as a device id, if it is one.
    pub fn new(text: &str) -> Option<DeviceId> {
        let bytes = text.as_bytes();
        let first = |byte: &u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
        let other = |byte: &u8| first(byte) || *byte == b'-' || *byte == b'_';
        if bytes.len() > Self::MAX_LEN
            || !bytes.first().is_some_and(first)
            || !bytes.iter().all(other)
        {
            return None;
        }
        let mut id = DeviceId {
            len: bytes.len() as u8,
            bytes: [0; Self::MAX_LEN],
        };
        id.bytes[..bytes.len()].copy_from_slice(bytes);
        Some(id)
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).expect("only ASCII")
    }
}

impl TryFrom<String> for DeviceId {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        DeviceId::new(&text).ok_or_else(|| format!("\"{text}\": {DEVICE_ID_RULE}"))
    }
}

impl From<DeviceId> for String {
    fn from(id: DeviceId) -> String {
        id.as_str().to_owned()
    }
}

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DeviceId({:?})", self.as_str())
    }
}

/// A string with the pattern of an id, described as the track profile's
/// schema describes it.
#[cfg(feature = "openapi")]
impl utoipa::PartialSchema for DeviceId {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        utoipa::openapi::schema::ObjectBuilder::new()
            .schema_type(utoipa::openapi::schema::Type::String)
            .pattern(Some("^[a-z0-9][a-z0-9_-]{0,31}$"))
            .description(Some(
                "The id of a device of a track profile: 1 to 32 characters, lower-case \
                 letters, digits, '-' and '_', starting with a letter or digit.",
            ))
            .into()
    }
}

#[cfg(feature = "openapi")]
impl utoipa::ToSchema for DeviceId {}

/// A device the track is wired to: how the service connects to it, and the
/// start lights on its outputs.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceProfile {
    /// Unique among the profile's devices; pins name the device by it.
    pub id: DeviceId,
    /// Shown in the UI; unique among the profile's devices, ignoring case.
    pub name: String,
    /// Whether it is the main device, whose clock times the race.
    pub main: bool,
    /// What a failure of the device during a race does; without effect on
    /// the main device, whose failure always pauses the race.
    pub on_failure: OnFailure,
    /// How the service connects to it.
    pub connection: ControllerChoice,
    /// The start lights on its outputs. A Bepfe-Impulselektronik has none
    /// here: its connection names the one plugged into it
    /// ([`ControllerChoice::own_start_light`]).
    pub start_lights: Vec<StartLight>,
}

impl DeviceProfile {
    /// A device that is not the main one, pauses the race when it fails,
    /// and has no start lights.
    pub fn new(id: DeviceId, name: impl Into<String>, connection: ControllerChoice) -> Self {
        DeviceProfile {
            id,
            name: name.into(),
            main: false,
            on_failure: OnFailure::default(),
            connection,
            start_lights: Vec::new(),
        }
    }

    /// How many start lights it has: those listed and the one its
    /// connection names.
    pub fn start_light_count(&self) -> usize {
        self.start_lights.len() + usize::from(self.connection.own_start_light().is_some())
    }
}

/// What a device's failure during a race does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum OnFailure {
    /// The race pauses.
    #[default]
    Pause,
    /// Race control is only warned.
    Warn,
}

impl OnFailure {
    fn is_pause(&self) -> bool {
        *self == OnFailure::Pause
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DeviceFile {
    id: DeviceId,
    name: String,
    /// Missing: not the main device.
    #[serde(default, skip_serializing_if = "is_false")]
    main: bool,
    /// Missing: pause.
    #[serde(default, skip_serializing_if = "OnFailure::is_pause")]
    on_failure: OnFailure,
    connection: ControllerFile,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    start_lights: Vec<StartLightFile>,
}

impl DeviceFile {
    pub(super) fn of(device: &DeviceProfile) -> DeviceFile {
        DeviceFile {
            id: device.id,
            name: device.name.clone(),
            main: device.main,
            on_failure: device.on_failure,
            connection: ControllerFile::of(&device.connection),
            start_lights: device.start_lights.iter().map(StartLightFile::of).collect(),
        }
    }
}

/// Reads and checks the devices: their number, ids and names, exactly one
/// main device with a clock, at most one simulator, no two with the same
/// connection, and their start lights.
pub(super) fn check_devices(files: Vec<DeviceFile>) -> Result<Vec<DeviceProfile>, ProfileError> {
    if files.is_empty() || files.len() > MAX_DEVICES {
        return Err(invalid(format!(
            "a track has 1 to {MAX_DEVICES} devices, not {}",
            files.len()
        )));
    }
    let mut devices: Vec<DeviceProfile> = Vec::with_capacity(files.len());
    for file in files {
        let id = file.id;
        let name = required_name(&file.name)
            .map_err(|_| invalid(format!("device \"{id}\": name must not be empty")))?;
        if devices.iter().any(|device| device.id == id) {
            return Err(invalid(format!("device id \"{id}\" is used twice")));
        }
        if devices
            .iter()
            .any(|device| device.name.to_lowercase() == name.to_lowercase())
        {
            return Err(invalid(format!("device name \"{name}\" is used twice")));
        }
        let connection = ControllerChoice::try_from(file.connection)
            .map_err(|message| invalid(format!("device \"{id}\": {message}")))?;
        let start_lights: Vec<StartLight> = file
            .start_lights
            .into_iter()
            .map(StartLightFile::light)
            .collect();
        if connection.is_led_light() && !matches!(start_lights[..], [StartLight::Leds(_)]) {
            return Err(invalid(format!(
                "device \"{id}\": an LED light has exactly one start light, of LEDs"
            )));
        }
        if connection.is_bepfe() && !start_lights.is_empty() {
            return Err(invalid(format!(
                "device \"{id}\": a Bepfe-Impulselektronik has no start lights on its relays; \
                 the one plugged into it is start_light of its connection"
            )));
        }
        for (index, light) in start_lights.iter().enumerate() {
            let number = index + 1;
            let (light_type, red, yellow, ambers) = match light {
                StartLight::Outputs {
                    light_type,
                    red,
                    yellow,
                    ambers,
                    ..
                } => (*light_type, red, yellow, ambers),
                StartLight::Leds(_) if !connection.is_led_light() => {
                    return Err(invalid(format!(
                        "device \"{id}\": start light {number} is of LEDs, which only an LED \
                         light has"
                    )));
                }
                StartLight::Leds(light) => {
                    light.check().map_err(|message| {
                        invalid(format!("device \"{id}\": the start light {message}"))
                    })?;
                    continue;
                }
            };
            check_lamps(light_type, red.len(), yellow.is_some(), ambers.len()).map_err(
                |message| invalid(format!("device \"{id}\": start light {number} {message}")),
            )?;
            if light.outputs().is_empty() {
                return Err(invalid(format!(
                    "device \"{id}\": start light {number} needs at least one light"
                )));
            }
        }
        devices.push(DeviceProfile {
            id,
            name,
            main: file.main,
            on_failure: file.on_failure,
            connection,
            start_lights,
        });
    }
    let mains: Vec<&DeviceProfile> = devices.iter().filter(|device| device.main).collect();
    let [main] = mains[..] else {
        return Err(invalid(format!(
            "exactly one device is the main device, not {}",
            mains.len()
        )));
    };
    if let Some(cu) = devices
        .iter()
        .find(|device| device.connection.is_carrera_cu() && !device.main)
    {
        return Err(invalid(format!(
            "device \"{}\" is a Control Unit, which can only be the main device",
            cu.id
        )));
    }
    if !main.connection.has_clock() {
        return Err(invalid(format!(
            "device \"{}\" has no clock and cannot be the main device",
            main.id
        )));
    }
    let simulators = devices
        .iter()
        .filter(|device| !device.connection.is_hardware())
        .count();
    if simulators > 1 {
        return Err(invalid(format!(
            "a track has at most one simulator, not {simulators}"
        )));
    }
    for (index, device) in devices.iter().enumerate() {
        let shares = devices[..index]
            .iter()
            .find(|other| same_connection(&other.connection, &device.connection));
        if let Some(other) = shares {
            return Err(invalid(format!(
                "devices \"{}\" and \"{}\" have the same connection",
                other.id, device.id
            )));
        }
    }
    let lights: usize = devices.iter().map(DeviceProfile::start_light_count).sum();
    if lights > MAX_START_LIGHTS {
        return Err(invalid(format!(
            "all devices together have at most {MAX_START_LIGHTS} start lights, not {lights}"
        )));
    }
    Ok(devices)
}

/// Whether two connections reach the same device, so that no two devices
/// of a track may have them: the same serial port (named as
/// [`same_serial_port`] compares), the same USB box number or two USB
/// boxes without one, the same OSRP uid (over TCP or Bluetooth LE) or the
/// same TCP host and port, or both the Raspberry Pi's own pins. Two
/// simulators are refused on their own.
fn same_connection(a: &ControllerChoice, b: &ControllerChoice) -> bool {
    use ControllerChoice::*;
    fn port(choice: &ControllerChoice) -> Option<&str> {
        match choice {
            CockpitXpDue { port }
            | OsrpSerial { port, .. }
            | Adalight { port, .. }
            | CarreraCuSerial { port }
            | Bepfe { port, .. } => Some(port),
            _ => None,
        }
    }
    fn uid(choice: &ControllerChoice) -> Option<&str> {
        match choice {
            OsrpTcp {
                target: OsrpTarget::Uid(uid),
                ..
            }
            | OsrpBle { uid, .. } => Some(uid),
            _ => None,
        }
    }
    if let (Some(a), Some(b)) = (port(a), port(b)) {
        return same_serial_port(a, b);
    }
    if let (Some(a), Some(b)) = (uid(a), uid(b)) {
        return a.eq_ignore_ascii_case(b);
    }
    match (a, b) {
        (CockpitXpUsbBox { box_number: a }, CockpitXpUsbBox { box_number: b }) => a == b,
        (RpiGpio, RpiGpio) => true,
        (
            OsrpTcp {
                target: OsrpTarget::Address { host: a, port: p },
                ..
            },
            OsrpTcp {
                target: OsrpTarget::Address { host: b, port: q },
                ..
            },
        ) => p == q && a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

/// Whether two serial port names name the same port, as far as the names
/// tell: the same name, a COM port in any case and with or without `\\.\`
/// before it, or macOS's `/dev/tty.X` and `/dev/cu.X`. Links such as
/// `/dev/serial/by-id/…` are not resolved, as a profile is read without
/// touching the ports.
fn same_serial_port(a: &str, b: &str) -> bool {
    fn plain(name: &str) -> String {
        let name = name.trim();
        let name = name.strip_prefix(r"\\.\").unwrap_or(name);
        let is_com = name
            .get(..3)
            .is_some_and(|start| start.eq_ignore_ascii_case("COM"))
            && name.len() > 3
            && name[3..].chars().all(|c| c.is_ascii_digit());
        if is_com {
            return name.to_ascii_uppercase();
        }
        match name.strip_prefix("/dev/tty.") {
            Some(rest) => format!("/dev/cu.{rest}"),
            None => name.to_owned(),
        }
    }
    plain(a) == plain(b)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::profile::TrackProfile;
    use crate::profile::test_support::{
        add_button, add_device, invalid, main, track, track_json, two_devices_json,
    };

    #[test]
    fn a_device_id_is_short_and_plain() {
        for good in ["a", "due", "relay-board_2", "0", &"x".repeat(32)] {
            let id = DeviceId::new(good).unwrap();
            assert_eq!(id.as_str(), good);
            assert_eq!(id.to_string(), good);
        }
        for bad in [
            "",
            "Due",
            "-due",
            "_due",
            "due board",
            "düe",
            &"x".repeat(33),
        ] {
            assert_eq!(DeviceId::new(bad), None, "{bad}");
        }
        assert_eq!(
            serde_json::to_value(DeviceId::new("due").unwrap()).unwrap(),
            json!("due")
        );
        assert!(serde_json::from_value::<DeviceId>(json!("Due")).is_err());
    }

    #[test]
    fn reads_and_writes_several_devices() {
        let mut value = two_devices_json();
        value["devices"][1]["on_failure"] = json!("warn");
        value["buttons"][0]["device"] = json!("relays");
        add_button(
            &mut value,
            json!({"device": "relays", "input": 1, "active": "low", "action": "chaos"}),
        );
        let profile = track(value).unwrap();
        let relays = DeviceId::new("relays").unwrap();
        assert_eq!(profile.devices.len(), 2);
        assert_eq!(profile.main_device().id, main());
        let second = profile.device(relays).unwrap();
        assert!(!second.main);
        assert_eq!(second.on_failure, OnFailure::Warn);
        assert_eq!(profile.chaos_button(Some(0)).unwrap().device, relays);
        assert_eq!(profile.chaos_button(None).unwrap().device, relays);
        // The same number on another device is another pin.
        assert_eq!(profile.lanes[0].sensor.unwrap().input, 1);
        assert_eq!(profile.lanes[1].power.unwrap().output, 2);
        let written = profile.to_json();
        let file: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(file["devices"][1]["on_failure"], "warn");
        assert!(file["devices"][1].get("main").is_none());
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn tells_which_devices_pins_and_start_lights_are_on() {
        let relays = DeviceId::new("relays").unwrap();
        assert_eq!(track(track_json()).unwrap().devices_in_use(), []);
        assert_eq!(
            track(two_devices_json()).unwrap().devices_in_use(),
            [main()]
        );
        let pins = [
            ("lanes/1/power/device", json!("relays")),
            ("buttons/1/device", json!("relays")),
            (
                "lanes/1/timing_points",
                json!([{"sensor": {"device": "relays", "input": 9, "active": "low"}}]),
            ),
            (
                "lanes/1/refuel",
                json!({"kind": "sensor", "sensor": {"device": "relays", "input": 9, "active": "low"}}),
            ),
            (
                "lanes/1/speed_trap",
                json!({"kind": "sensors", "distance_cm": 5,
                       "entry": {"device": "relays", "input": 9, "active": "low"},
                       "exit": {"device": "relays", "input": 10, "active": "low"}}),
            ),
            (
                "buttons",
                json!([{"device": "relays", "input": 9, "active": "low", "action": "start"}]),
            ),
            (
                "devices/1/start_lights",
                json!([{"kind": "outputs", "green": {"output": 1, "on": "high"}}]),
            ),
        ];
        for (path, value) in pins {
            let mut file = two_devices_json();
            let mut target = &mut file;
            for part in path.split('/') {
                target = match part.parse::<usize>() {
                    Ok(index) => &mut target[index],
                    Err(_) => &mut target[part],
                };
            }
            *target = value;
            let profile = track(file).unwrap();
            assert_eq!(profile.devices_in_use(), [main(), relays], "{path}");
        }
    }

    #[test]
    fn a_device_pauses_the_race_on_failure_unless_it_says_otherwise() {
        let profile = track(two_devices_json()).unwrap();
        assert!(
            profile
                .devices
                .iter()
                .all(|device| device.on_failure == OnFailure::Pause)
        );
        assert!(!profile.to_json().contains("on_failure"));
        // The main device may say so too, without effect.
        let mut value = two_devices_json();
        value["devices"][0]["on_failure"] = json!("warn");
        assert_eq!(
            track(value.clone()).unwrap().main_device().on_failure,
            OnFailure::Warn
        );
        value["devices"][0]["on_failure"] = json!("stop");
        assert!(track(value).is_err());
    }

    #[test]
    fn a_track_has_1_to_max_devices_devices() {
        let mut none = track_json();
        none["devices"] = json!([]);
        assert_eq!(
            track(none),
            Err(ProfileError::Invalid(format!(
                "a track has 1 to {MAX_DEVICES} devices, not 0"
            )))
        );
        let mut most = track_json();
        for number in 1..MAX_DEVICES {
            add_device(
                &mut most,
                json!({"id": format!("d{number}"), "name": format!("D{number}"),
                       "connection": {"kind": "cockpitxp_usb_box", "box_number": number}}),
            );
        }
        assert_eq!(track(most.clone()).unwrap().devices.len(), MAX_DEVICES);
        add_device(
            &mut most,
            json!({"id": "one-more", "name": "One more",
                   "connection": {"kind": "cockpitxp_usb_box"}}),
        );
        assert!(invalid(track(most)));
        let mut missing = track_json();
        missing.as_object_mut().unwrap().remove("devices");
        assert!(track(missing).is_err());
    }

    #[test]
    fn device_ids_and_names_are_unique() {
        let with = |id: &str, name: &str| {
            let mut value = two_devices_json();
            value["devices"][1]["id"] = json!(id);
            value["devices"][1]["name"] = json!(name);
            track(value)
        };
        assert!(with("relays", "Relays").is_ok());
        assert_eq!(
            with("main", "Relays"),
            Err(ProfileError::Invalid(
                "device id \"main\" is used twice".into()
            ))
        );
        // Names ignore case and surrounding blanks.
        assert_eq!(
            with("relays", " mAIN "),
            Err(ProfileError::Invalid(
                "device name \"mAIN\" is used twice".into()
            ))
        );
        assert!(invalid(with("relays", "  ")));
        assert!(matches!(
            with("Relays", "Relays"),
            Err(ProfileError::Json(_))
        ));
        assert!(matches!(with("", "Relays"), Err(ProfileError::Json(_))));
        let mut no_name = two_devices_json();
        no_name["devices"][1]
            .as_object_mut()
            .unwrap()
            .remove("name");
        assert!(track(no_name).is_err());
        let mut no_connection = two_devices_json();
        no_connection["devices"][1]
            .as_object_mut()
            .unwrap()
            .remove("connection");
        assert!(track(no_connection).is_err());
        let mut unknown = two_devices_json();
        unknown["devices"][1]["port"] = json!("COM3");
        assert!(track(unknown).is_err());
    }

    #[test]
    fn exactly_one_device_is_the_main_device() {
        let mut two = two_devices_json();
        two["devices"][1]["main"] = json!(true);
        assert_eq!(
            track(two),
            Err(ProfileError::Invalid(
                "exactly one device is the main device, not 2".into()
            ))
        );
        let mut none = two_devices_json();
        none["devices"][0]["main"] = json!(false);
        assert_eq!(
            track(none),
            Err(ProfileError::Invalid(
                "exactly one device is the main device, not 0".into()
            ))
        );
        // Any device with a clock may be: every kind so far has one.
        let mut other = two_devices_json();
        other["devices"][0]["main"] = json!(false);
        other["devices"][1]["main"] = json!(true);
        assert_eq!(track(other).unwrap().main_device().id.as_str(), "relays");
        for controller in [
            json!({"kind": "simulator"}),
            json!({"kind": "cockpitxp_arduino_due", "port": "COM3"}),
            json!({"kind": "cockpitxp_usb_box"}),
            json!({"kind": "osrp_serial", "port": "COM3"}),
            json!({"kind": "osrp_tcp", "uid": "AB"}),
            json!({"kind": "osrp_ble", "uid": "AB"}),
        ] {
            let choice: ControllerChoice = serde_json::from_value(controller).unwrap();
            assert!(choice.has_clock(), "{choice:?}");
        }
    }

    #[test]
    fn a_track_has_at_most_one_simulator() {
        let mut value = track_json();
        add_device(
            &mut value,
            json!({"id": "sim2", "name": "Simulator 2", "connection": {"kind": "simulator"}}),
        );
        assert_eq!(
            track(value),
            Err(ProfileError::Invalid(
                "a track has at most one simulator, not 2".into()
            ))
        );
        // Beside real devices it may be the main device or not.
        let mut beside = two_devices_json();
        beside["devices"][1]["connection"] = json!({"kind": "simulator"});
        assert!(track(beside).is_ok());
    }

    #[test]
    fn no_two_devices_share_a_connection() {
        let shared = |first: Value, second: Value| {
            let mut value = two_devices_json();
            value["devices"][0]["connection"] = first;
            value["devices"][1]["connection"] = second;
            track(value)
        };
        let refused = Err(ProfileError::Invalid(
            "devices \"main\" and \"relays\" have the same connection".into(),
        ));
        let due = |port: &str| json!({"kind": "cockpitxp_arduino_due", "port": port});
        let osrp_serial = |port: &str| json!({"kind": "osrp_serial", "port": port});
        let usb_box = |number: Option<u8>| match number {
            Some(number) => json!({"kind": "cockpitxp_usb_box", "box_number": number}),
            None => json!({"kind": "cockpitxp_usb_box"}),
        };
        let tcp_host =
            |host: &str, port: u16| json!({"kind": "osrp_tcp", "host": host, "port": port});
        let tcp_uid = |uid: &str| json!({"kind": "osrp_tcp", "uid": uid});
        let ble = |uid: &str| json!({"kind": "osrp_ble", "uid": uid});
        for (first, second) in [
            (due("/dev/ttyACM0"), due("/dev/ttyACM0")),
            (due("/dev/ttyACM0"), osrp_serial("/dev/ttyACM0")),
            (due("COM3"), osrp_serial("com3")),
            (due(r"\\.\COM3"), osrp_serial("COM3")),
            (due("/dev/tty.usbmodem1"), osrp_serial("/dev/cu.usbmodem1")),
            (usb_box(Some(2)), usb_box(Some(2))),
            (usb_box(None), usb_box(None)),
            (
                tcp_host("relays.local", 7350),
                tcp_host("relays.local", 7350),
            ),
            (tcp_uid("A1B2"), tcp_uid("a1b2")),
            (tcp_uid("A1B2"), ble("A1B2")),
            (ble("A1B2"), ble("A1B2")),
        ] {
            assert_eq!(
                shared(first.clone(), second.clone()),
                refused,
                "{first} {second}"
            );
        }
        for (first, second) in [
            (due("/dev/ttyACM0"), due("/dev/ttyACM1")),
            (due("COM3"), osrp_serial("COM4")),
            (usb_box(Some(1)), usb_box(Some(2))),
            (usb_box(None), usb_box(Some(2))),
            (
                tcp_host("relays.local", 7350),
                tcp_host("relays.local", 7351),
            ),
            (tcp_host("a.local", 7350), tcp_host("b.local", 7350)),
            (tcp_uid("A1B2"), tcp_uid("A1B3")),
            (tcp_uid("A1B2"), ble("C3D4")),
            (due("/dev/ttyACM0"), tcp_uid("A1B2")),
        ] {
            assert!(
                shared(first.clone(), second.clone()).is_ok(),
                "{first} {second}"
            );
        }
    }

    #[test]
    fn all_devices_together_have_at_most_max_start_lights_start_lights() {
        let light =
            |output: u8| json!({"kind": "outputs", "green": {"output": output, "on": "high"}});
        let mut value = two_devices_json();
        value["devices"][0]["start_lights"] = json!((3..=10).map(light).collect::<Vec<_>>());
        value["devices"][1]["start_lights"] = json!((1..=8).map(light).collect::<Vec<_>>());
        assert!(track(value.clone()).is_ok());
        value["devices"][1]["start_lights"] = json!((1..=9).map(light).collect::<Vec<_>>());
        assert_eq!(
            track(value),
            Err(ProfileError::Invalid(format!(
                "all devices together have at most {MAX_START_LIGHTS} start lights, not 17"
            )))
        );
    }

    /// `track_json` with a Bepfe-Impulselektronik, `box`, beside the
    /// simulator, with the start light `start_light`.
    fn beside_a_bepfe_box(start_light: Option<&str>) -> Value {
        let mut connection = json!({"kind": "bepfe", "port": "COM3"});
        if let Some(light) = start_light {
            connection["start_light"] = json!(light);
        }
        let mut value = track_json();
        add_device(
            &mut value,
            json!({"id": "box", "name": "Box", "connection": connection}),
        );
        value
    }

    #[test]
    fn a_bepfe_boxs_start_light_is_in_its_connection_only() {
        let light =
            |output: u8| json!({"kind": "outputs", "green": {"output": output, "on": "high"}});
        let with = track(beside_a_bepfe_box(Some("red_green"))).unwrap();
        assert_eq!(with.devices[1].start_light_count(), 1);
        assert_eq!(with.devices_in_use(), [with.devices[1].id]);
        let without = track(beside_a_bepfe_box(None)).unwrap();
        assert_eq!(without.devices[1].start_light_count(), 0);
        assert_eq!(without.devices_in_use(), []);
        let mut on_relays = beside_a_bepfe_box(None);
        on_relays["devices"][1]["start_lights"] = json!([light(1)]);
        assert!(invalid(track(on_relays)));
        // It counts among all start lights.
        let mut many = beside_a_bepfe_box(Some("five_reds"));
        many["devices"][0]["start_lights"] = (1..=MAX_START_LIGHTS as u8).map(light).collect();
        assert!(invalid(track(many.clone())));
        many["devices"][1]["connection"] = json!({"kind": "bepfe", "port": "COM3"});
        assert!(track(many).is_ok());
    }

    #[test]
    fn a_bepfe_box_shares_its_port_with_no_other_device() {
        for (kind, port, fits) in [
            ("bepfe", r"\\.\com3", false),
            ("cockpitxp_arduino_due", "COM3", false),
            ("osrp_serial", "COM3", false),
            ("osrp_serial", "COM4", true),
        ] {
            let mut value = beside_a_bepfe_box(None);
            add_device(
                &mut value,
                json!({"id": "other", "name": "Other", "connection": {"kind": kind, "port": port}}),
            );
            assert_eq!(track(value).is_ok(), fits, "{kind} {port}");
        }
    }
}
