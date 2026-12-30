//! The track profile: its lanes, devices and buttons, read from and
//! written to its file (the buttons of older files turned into the one
//! list), and when a lane's sensor counts as bouncing.

use super::devices::{DeviceFile, DeviceId, DeviceProfile, check_devices};
use super::lanes::{
    LaneFile, LaneProfile, LaneRefuel, RefuelPointFile, SpeedTrap, SpeedTrapFile, TimingPoint,
    TimingPointFile, check_timing,
};
use super::uuid::file_uuid;
use super::wiring::{
    ButtonAction, ButtonEntry, ButtonFile, ChaosInput, ControllerKey, InputPin, KeyButton, Level,
    OutputPin, TrackButton, check_wiring, relay_power, same_relay,
};
use super::{ProfileError, color, invalid, positive_seconds, present, read, required_name, write};
use crate::photos::Photo;
use crate::roster_file::RosterPhoto;
use crate::uuids::Uuid;
use serde::{Deserialize, Serialize};
use slotpilot_core::{BounceRule, FirstPass, LaneSettings, MAX_LANES, TrackSettings};
use std::collections::BTreeSet;
use std::time::Duration;

pub const TRACK_FORMAT: &str = "slotpilot.track";
/// The format version of track profiles: 2 since tracks have a list of
/// devices. Version 1 files are refused, not read.
pub const TRACK_FORMAT_VERSION: u32 = 2;

/// A track profile, checked and ready to use.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackProfile {
    pub id: String,
    /// Which profile it is, also in another installation and under another
    /// name; [`ProfileDir`](crate::ProfileDir) gives every profile it loads
    /// or writes one. `None` only for one not from there.
    pub uuid: Option<Uuid>,
    pub name: String,
    pub grid: Grid,
    pub lanes: Vec<LaneProfile>,
    /// The devices the track is wired to, 1 to
    /// [`MAX_DEVICES`](super::MAX_DEVICES); exactly one of them is the main
    /// device.
    pub devices: Vec<DeviceProfile>,
    /// The buttons and switches at the track, in the file's order: chaos
    /// buttons of a lane or of none (e.g. a marshal's), start buttons
    /// (e.g. one at race control's desk and one at the start line), which,
    /// held for [`Self::start_button_hold`], start what race control's
    /// Start would, or resume a pause, and the lanes' ready buttons.
    pub buttons: Vec<TrackButton>,
    /// The keys of devices themselves listed among the buttons, with what
    /// each does: a Control Unit's start key ([`Self::key_action`]).
    /// Written first in the file's `buttons`.
    pub keys: Vec<KeyButton>,
    /// How long a start button must be held before it fires, from
    /// [`MIN_START_BUTTON_HOLD`] to [`MAX_START_BUTTON_HOLD`].
    pub start_button_hold: Duration,
    /// When a lane's start/finish sensor counts as bouncing, for race
    /// control's notice.
    pub sensor_bounce: BounceRule,
    /// How many marks a lap has along the track, for the metre lap: a car
    /// that got to mark 47 stands before the 48th, so the largest mark is
    /// one less. It says how many digits a metre lap is shown with and what
    /// race control may enter; `None`: not known, and anything may be.
    pub marks_per_lap: Option<u32>,
}

/// How long a start button is held before it fires, unless the track
/// profile says otherwise.
pub const DEFAULT_START_BUTTON_HOLD: Duration = Duration::from_secs(1);
/// The shortest hold a track profile may set for its start buttons.
pub const MIN_START_BUTTON_HOLD: Duration = Duration::from_millis(500);
/// The longest hold a track profile may set for its start buttons.
pub const MAX_START_BUTTON_HOLD: Duration = Duration::from_secs(5);

/// The most rejections and laps a track profile's `sensor_bounce` takes.
pub const MAX_SENSOR_BOUNCE: u32 = 100;

/// The most marks a lap may have in a track profile.
pub const MAX_MARKS_PER_LAP: u32 = 100_000;

/// Where the cars stand at the start, relative to start/finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grid {
    /// Just before the line: the first pass only starts timing.
    BeforeLine,
    /// Just past the line: the first pass completes lap 1.
    PastLine,
}

impl TrackProfile {
    /// Reads a track profile with the identifier `id` from JSON.
    pub fn from_json(id: &str, json: &str) -> Result<Self, ProfileError> {
        let file: TrackFile = read(json, TRACK_FORMAT, TRACK_FORMAT_VERSION)?;
        let name = required_name(&file.name)?;
        // Only exported files carry a logo; it is checked, not kept.
        if let Some(logo) = &file.logo {
            logo.bytes()
                .map_err(|why| invalid(format!("logo: {why}")))?;
        }
        if file.lanes.is_empty() || file.lanes.len() > MAX_LANES {
            return Err(ProfileError::Invalid(format!(
                "a track has 1 to {MAX_LANES} lanes, not {}",
                file.lanes.len()
            )));
        }
        let lanes = file
            .lanes
            .iter()
            .enumerate()
            .map(|(index, lane)| {
                let number = index + 1;
                Ok(LaneProfile {
                    name: lane
                        .name
                        .as_deref()
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned),
                    color: color(&lane.color)
                        .ok_or_else(|| invalid(format!("lane {number}: color is not #rrggbb")))?,
                    min_lap: positive_seconds(lane.min_lap_s).ok_or_else(|| {
                        invalid(format!("lane {number}: min_lap_s must be above 0"))
                    })?,
                    length_cm: match lane.length_cm {
                        Some(0) => {
                            return Err(invalid(format!(
                                "lane {number}: length_cm must be at least 1"
                            )));
                        }
                        length => length,
                    },
                    sensor: lane.sensor,
                    power: lane.power,
                    refuel: lane
                        .refuel
                        .map_or(LaneRefuel::StartFinish, RefuelPointFile::refuel),
                    timing_points: lane
                        .timing_points
                        .iter()
                        .map(|point| TimingPoint {
                            sensor: point.sensor,
                        })
                        .collect(),
                    speed_trap: lane.speed_trap.map(SpeedTrapFile::trap),
                })
                .and_then(|lane| check_timing(number, lane))
            })
            .collect::<Result<Vec<LaneProfile>, ProfileError>>()?;
        let (buttons, keys) = buttons(&file)?;
        let devices = check_devices(file.devices)?;
        let lanes: Vec<LaneProfile> = lanes
            .into_iter()
            .map(|lane| without_levels(lane, &devices))
            .collect();
        check_wiring(&lanes, &buttons, &keys, &devices)?;
        let start_button_hold = match file.start_button_hold_s {
            None => DEFAULT_START_BUTTON_HOLD,
            Some(seconds) => positive_seconds(seconds)
                .filter(|hold| (MIN_START_BUTTON_HOLD..=MAX_START_BUTTON_HOLD).contains(hold))
                .ok_or_else(|| {
                    invalid(format!(
                        "start_button_hold_s must be from {} to {}",
                        MIN_START_BUTTON_HOLD.as_secs_f64(),
                        MAX_START_BUTTON_HOLD.as_secs_f64()
                    ))
                })?,
        };
        Ok(TrackProfile {
            id: id.to_owned(),
            uuid: file_uuid(file.uuid.as_deref())?,
            name,
            grid: file.grid,
            lanes,
            devices,
            buttons,
            keys,
            start_button_hold,
            sensor_bounce: file
                .sensor_bounce
                .map(SensorBounceFile::rule)
                .transpose()?
                .unwrap_or_default(),
            marks_per_lap: match file.marks_per_lap {
                Some(marks) if !(1..=MAX_MARKS_PER_LAP).contains(&marks) => {
                    return Err(invalid(format!(
                        "marks_per_lap must be from 1 to {MAX_MARKS_PER_LAP}"
                    )));
                }
                marks => marks,
            },
        })
    }

    /// The profile as a JSON file.
    pub fn to_json(&self) -> String {
        write(&self.file())
    }

    /// What the profile says, as its file without the UUID: the same for
    /// two that differ only in their id and UUID. To compare profiles both
    /// read by this version, whose form of the file it has.
    pub fn content(&self) -> String {
        let mut file = self.file();
        file.uuid = None;
        write(&file)
    }

    /// The profile as an exported file: its file with the logo embedded,
    /// if it has one. The profile files themselves never hold a logo; it
    /// is a file of its own beside them ([`crate::TrackLogos`]).
    pub fn to_export_json(&self, logo: Option<&Photo>) -> String {
        let mut file = self.file();
        file.logo = logo.map(|logo| RosterPhoto::new(logo.image_type, &logo.bytes));
        write(&file)
    }

    /// The logo embedded in an exported track profile file, checked to be
    /// an image of the type it names; `None` without one.
    pub fn exported_logo(json: &str) -> Result<Option<Vec<u8>>, ProfileError> {
        #[derive(Deserialize)]
        struct WithLogo {
            #[serde(default, deserialize_with = "present")]
            logo: Option<RosterPhoto>,
        }
        let file: WithLogo =
            serde_json::from_str(json).map_err(|error| ProfileError::Json(error.to_string()))?;
        file.logo
            .map(|logo| logo.bytes().map_err(|why| invalid(format!("logo: {why}"))))
            .transpose()
    }

    fn file(&self) -> TrackFile {
        TrackFile {
            format: TRACK_FORMAT.to_owned(),
            version: TRACK_FORMAT_VERSION,
            uuid: self.uuid.map(|uuid| uuid.to_string()),
            name: self.name.clone(),
            grid: self.grid,
            devices: self.devices.iter().map(DeviceFile::of).collect(),
            lanes: self
                .lanes
                .iter()
                .map(|lane| LaneFile {
                    name: lane.name.clone(),
                    color: lane.color.clone(),
                    min_lap_s: lane.min_lap.as_secs_f64(),
                    length_cm: lane.length_cm,
                    sensor: lane.sensor,
                    power: lane.power,
                    chaos_button: None,
                    refuel: RefuelPointFile::of(lane.refuel),
                    timing_points: lane
                        .timing_points
                        .iter()
                        .map(|point| TimingPointFile {
                            sensor: point.sensor,
                        })
                        .collect(),
                    speed_trap: lane.speed_trap.map(SpeedTrapFile::of),
                })
                .collect(),
            buttons: (!self.buttons.is_empty() || !self.keys.is_empty()).then(|| {
                let keys = self.keys.iter().map(ButtonFile::of_key);
                keys.chain(self.buttons.iter().map(ButtonFile::of))
                    .collect()
            }),
            chaos_buttons: None,
            start_buttons: None,
            start_button_hold_s: (self.start_button_hold != DEFAULT_START_BUTTON_HOLD)
                .then_some(self.start_button_hold.as_secs_f64()),
            sensor_bounce: (self.sensor_bounce != BounceRule::default()).then_some(
                SensorBounceFile {
                    rejections: self.sensor_bounce.rejections,
                    laps: self.sensor_bounce.laps,
                },
            ),
            marks_per_lap: self.marks_per_lap,
            logo: None,
        }
    }

    /// The main device, whose clock times the race.
    ///
    /// # Panics
    ///
    /// If the profile has none, which no profile read from a file does.
    pub fn main_device(&self) -> &DeviceProfile {
        self.devices
            .iter()
            .find(|device| device.main)
            .expect("a track profile has a main device")
    }

    /// The main device, to change it.
    ///
    /// # Panics
    ///
    /// If the profile has none, which no profile read from a file does.
    pub fn main_device_mut(&mut self) -> &mut DeviceProfile {
        self.devices
            .iter_mut()
            .find(|device| device.main)
            .expect("a track profile has a main device")
    }

    /// The relay of each lane, in lane order; `None` for a lane without.
    pub fn relays(&self) -> Vec<Option<OutputPin>> {
        self.lanes.iter().map(|lane| lane.power).collect()
    }

    /// The track power each lane gets when `wanted` says which lanes should
    /// have it (see [`relay_power`]).
    pub fn relay_power(&self, wanted: &[bool]) -> Vec<bool> {
        relay_power(&self.relays(), wanted)
    }

    /// The lanes whose power the relay of `lane` switches, `lane` among
    /// them, in lane order; only `lane` without a relay.
    pub fn relay_lanes(&self, lane: usize) -> Vec<usize> {
        let relays = self.relays();
        let Some(Some(relay)) = relays.get(lane) else {
            return vec![lane];
        };
        (0..relays.len())
            .filter(|&other| relays[other].is_some_and(|pin| same_relay(&pin, relay)))
            .collect()
    }

    /// Whether the relay of `lane` switches other lanes too.
    pub fn shares_relay(&self, lane: usize) -> bool {
        self.relay_lanes(lane).len() > 1
    }

    /// The device with the id `id`, if the profile has it.
    pub fn device(&self, id: DeviceId) -> Option<&DeviceProfile> {
        self.devices.iter().find(|device| device.id == id)
    }

    /// The devices that pins or start lights are on, each once, in the
    /// order of the profile's devices.
    pub fn devices_in_use(&self) -> Vec<DeviceId> {
        let mut used: Vec<DeviceId> = Vec::new();
        for lane in &self.lanes {
            let timing = lane.timing_points.iter().map(|point| point.sensor);
            let trap = lane.speed_trap.into_iter().flat_map(SpeedTrap::inputs);
            let inputs = std::iter::once(lane.sensor)
                .chain(lane.refuel.inputs().into_iter().map(|(_, pin)| pin))
                .chain(timing)
                .chain(trap.map(|(_, pin)| pin))
                .flatten()
                .map(|pin| pin.device);
            used.extend(inputs.chain(lane.power.map(|pin| pin.device)));
        }
        used.extend(self.buttons.iter().map(|button| button.device));
        used.extend(self.keys.iter().map(|key| key.device));
        self.devices
            .iter()
            .filter(|device| device.start_light_count() > 0 || used.contains(&device.id))
            .map(|device| device.id)
            .collect()
    }

    /// The chaos buttons and switches, of a lane or of none, in the
    /// profile's order.
    pub fn chaos_buttons(&self) -> impl Iterator<Item = &TrackButton> {
        self.buttons.iter().filter(|button| button.is_chaos())
    }

    /// The start buttons, in the profile's order.
    pub fn start_buttons(&self) -> impl Iterator<Item = &TrackButton> {
        self.buttons.iter().filter(|button| button.is_start())
    }

    /// The ready buttons, each of a lane, in the profile's order.
    pub fn ready_buttons(&self) -> impl Iterator<Item = &TrackButton> {
        self.buttons.iter().filter(|button| button.is_ready())
    }

    /// Whether `lane` (from 0) has a ready button.
    pub fn has_ready_button(&self, lane: usize) -> bool {
        self.ready_buttons().any(|button| button.lane == Some(lane))
    }

    /// What the key `key` of device `device` does: as its entry among the
    /// buttons says, else [`KeyButton::DEFAULT_ACTION`].
    pub fn key_action(&self, device: DeviceId, key: ControllerKey) -> ButtonAction {
        self.keys
            .iter()
            .find(|entry| entry.device == device && entry.key == key)
            .map_or(KeyButton::DEFAULT_ACTION, |entry| entry.action)
    }

    /// Whether the main device is a Carrera Digital Control Unit, which
    /// times the lanes, runs the start lights and may keep the fuel
    /// itself, and switches no lane's power.
    pub fn on_control_unit(&self) -> bool {
        self.main_device().connection.is_carrera_cu()
    }

    /// The first chaos button of `lane` (from 0), or of no lane with
    /// `None`.
    pub fn chaos_button(&self, lane: Option<usize>) -> Option<&TrackButton> {
        self.chaos_buttons().find(|button| button.lane == lane)
    }

    /// The lanes (from 0) that the chaos button or switch `button` belongs
    /// to, in order: several where its input is listed for each of them,
    /// none for one listed without a lane alone.
    pub fn chaos_lanes(&self, button: &TrackButton) -> Vec<usize> {
        let same = |other: &&TrackButton| {
            other.device == button.device
                && other.input == button.input
                && other.active == button.active
                && other.kind == button.kind
        };
        let shared = self.chaos_buttons().filter(same);
        let lanes: BTreeSet<usize> = shared.filter_map(|other| other.lane).collect();
        lanes.into_iter().collect()
    }

    /// The lanes (from 0) of the chaos buttons and switches that several
    /// lanes share, each set of lanes once.
    pub fn shared_chaos_lanes(&self) -> Vec<Vec<usize>> {
        let lanes = self.chaos_buttons().map(|button| self.chaos_lanes(button));
        let shared: BTreeSet<_> = lanes.filter(|lanes| lanes.len() > 1).collect();
        shared.into_iter().collect()
    }

    /// The settings the race logic needs.
    pub fn settings(&self) -> TrackSettings {
        TrackSettings {
            first_pass: match self.grid {
                Grid::BeforeLine => FirstPass::StartsTiming,
                Grid::PastLine => FirstPass::CompletesLap,
            },
            lanes: self
                .lanes
                .iter()
                .map(|lane| LaneSettings {
                    min_lap: lane.min_lap,
                    refuel_point: lane.refuel.point(),
                })
                .collect(),
        }
    }
}

/// `lane` with `high` for every pin on a device whose pins have no levels
/// (a Bepfe-Impulselektronik), so that nothing depends on what the file
/// says there.
fn without_levels(mut lane: LaneProfile, devices: &[DeviceProfile]) -> LaneProfile {
    let has_none = |id: DeviceId| {
        let mut on = devices.iter().filter(|device| device.id == id);
        on.any(|device| device.connection.is_bepfe())
    };
    for pin in lane.inputs_mut() {
        if has_none(pin.device) {
            pin.active = Level::High;
        }
    }
    if let Some(power) = &mut lane.power
        && has_none(power.device)
    {
        power.on = Level::High;
    }
    lane
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrackFile {
    format: String,
    version: u32,
    /// Files from before profiles had one lack it; never `null`.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    uuid: Option<String>,
    name: String,
    grid: Grid,
    devices: Vec<DeviceFile>,
    lanes: Vec<LaneFile>,
    /// Left out without buttons; never `null`.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    buttons: Option<Vec<ButtonFile>>,
    /// Chaos buttons of no lane as files before `buttons` had them: still
    /// read into the buttons, never written.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    chaos_buttons: Option<Vec<ChaosInput>>,
    /// Start buttons as a version before `buttons` had them: still read
    /// into the buttons, never written.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    start_buttons: Option<Vec<InputPin>>,
    /// Left out with the default hold; never `null`.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    start_button_hold_s: Option<f64>,
    /// Left out with the default rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sensor_bounce: Option<SensorBounceFile>,
    /// Left out where not known; never `null`.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    marks_per_lap: Option<u32>,
    /// The logo, only in exported files; never `null`.
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    logo: Option<RosterPhoto>,
}

/// The buttons of `file`: its `buttons`, or those of a file from before
/// them turned into buttons (the lanes' chaos buttons in lane order, then
/// `chaos_buttons`, then `start_buttons`). A file with both is refused, as
/// it is unclear which it means. Keys of devices themselves come apart.
fn buttons(file: &TrackFile) -> Result<(Vec<TrackButton>, Vec<KeyButton>), ProfileError> {
    let lane_chaos = file.lanes.iter().any(|lane| lane.chaos_button.is_some());
    let older = lane_chaos || file.chaos_buttons.is_some() || file.start_buttons.is_some();
    if let Some(buttons) = &file.buttons {
        if older {
            return Err(invalid(
                "buttons replaces chaos_buttons, start_buttons and the lanes' chaos_button; \
                 list every button in buttons",
            ));
        }
        let mut wired = Vec::new();
        let mut keys = Vec::new();
        for (index, button) in buttons.iter().enumerate() {
            match button.entry(index + 1, file.lanes.len())? {
                ButtonEntry::Input(button) => wired.push(button),
                ButtonEntry::Key(key) => keys.push(key),
            }
        }
        return Ok((wired, keys));
    }
    let lanes = file
        .lanes
        .iter()
        .enumerate()
        .filter_map(|(lane, file)| file.chaos_button.map(|input| input.button(Some(lane))));
    let chaos = file
        .chaos_buttons
        .iter()
        .flatten()
        .map(|input| input.button(None));
    let start = file
        .start_buttons
        .iter()
        .flatten()
        .map(|pin| TrackButton::start(pin.device, pin.input, pin.active));
    Ok((lanes.chain(chaos).chain(start).collect(), Vec::new()))
}

/// When a lane's sensor counts as bouncing: more than `rejections` passes
/// rejected as too soon within `laps` laps.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SensorBounceFile {
    #[serde(default = "default_bounce_rejections")]
    rejections: u32,
    #[serde(default = "default_bounce_laps")]
    laps: u32,
}

fn default_bounce_rejections() -> u32 {
    BounceRule::default().rejections
}

fn default_bounce_laps() -> u32 {
    BounceRule::default().laps
}

impl SensorBounceFile {
    fn rule(self) -> Result<BounceRule, ProfileError> {
        if self.rejections > MAX_SENSOR_BOUNCE {
            return Err(invalid(format!(
                "sensor_bounce: rejections must be from 0 to {MAX_SENSOR_BOUNCE}"
            )));
        }
        if !(1..=MAX_SENSOR_BOUNCE).contains(&self.laps) {
            return Err(invalid(format!(
                "sensor_bounce: laps must be from 1 to {MAX_SENSOR_BOUNCE}"
            )));
        }
        Ok(BounceRule {
            rejections: self.rejections,
            laps: self.laps,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::profile::ControllerChoice;
    use crate::profile::test_support::{
        add_button, invalid, main, race_json, track, track_json, track_with_lanes, wired_track_json,
    };
    use crate::profile::{ButtonKind, Level};

    fn logo() -> Photo {
        Photo {
            image_type: crate::ImageType::Png,
            bytes: crate::photos::tests::png(),
        }
    }

    #[test]
    fn an_exported_track_profile_carries_its_logo_and_reads_back_without_it() {
        let profile = track(track_json()).unwrap();
        let exported = profile.to_export_json(Some(&logo()));
        let value: Value = serde_json::from_str(&exported).unwrap();
        assert_eq!(value["logo"]["type"], "image/png");
        assert!(value["logo"]["data"].is_string());
        assert_eq!(TrackProfile::from_json("home", &exported).unwrap(), profile);
        assert_eq!(
            TrackProfile::exported_logo(&exported).unwrap(),
            Some(logo().bytes)
        );
        assert!(!profile.to_json().contains("logo"));
        assert_eq!(profile.to_export_json(None), profile.to_json());
        assert_eq!(
            TrackProfile::exported_logo(&profile.to_json()).unwrap(),
            None
        );
    }

    #[test]
    fn a_logo_that_is_no_image_of_its_type_is_refused() {
        for logo in [
            json!({"type": "image/jpeg", "data": "iVBORw0KGgo="}),
            json!({"type": "image/png", "data": "not base64!"}),
            json!({"type": "image/gif", "data": ""}),
        ] {
            let mut value = track_json();
            value["logo"] = logo;
            assert!(invalid(track(value.clone())), "{value}");
            assert!(invalid(TrackProfile::exported_logo(&value.to_string())));
        }
    }

    #[test]
    fn reads_a_track_profile() {
        let profile = track(track_json()).unwrap();
        assert_eq!(profile.id, "home");
        assert_eq!(profile.name, "Home track");
        assert_eq!(profile.grid, Grid::PastLine);
        assert_eq!(
            profile.lanes,
            [
                LaneProfile {
                    name: Some("Left".into()),
                    color: "#3b82f6".into(),
                    min_lap: Duration::from_millis(1_500),
                    ..LaneProfile::default()
                },
                LaneProfile {
                    name: None,
                    color: "#ef4444".into(),
                    min_lap: Duration::from_secs(2),
                    ..LaneProfile::default()
                },
            ]
        );
        assert_eq!(
            profile.devices,
            [DeviceProfile {
                main: true,
                ..DeviceProfile::new(main(), "Main", ControllerChoice::default())
            }]
        );
    }

    #[test]
    fn a_track_profile_may_say_how_many_marks_a_lap_has() {
        let profile = track(track_json()).unwrap();
        assert_eq!(profile.marks_per_lap, None);
        assert!(!profile.to_json().contains("marks_per_lap"));
        let mut json = track_json();
        json["marks_per_lap"] = json!(120);
        let profile = track(json.clone()).unwrap();
        assert_eq!(profile.marks_per_lap, Some(120));
        let again = TrackProfile::from_json("home", &profile.to_json()).unwrap();
        assert_eq!(again, profile);
        for wrong in [0, MAX_MARKS_PER_LAP + 1] {
            json["marks_per_lap"] = json!(wrong);
            assert!(matches!(
                track(json.clone()),
                Err(ProfileError::Invalid(why)) if why.contains("marks_per_lap")
            ));
        }
    }

    #[test]
    fn track_profile_gives_race_settings() {
        let settings = track(track_json()).unwrap().settings();
        assert_eq!(settings.first_pass, FirstPass::CompletesLap);
        assert_eq!(
            settings.lanes,
            [
                LaneSettings::new(Duration::from_millis(1_500)),
                LaneSettings::new(Duration::from_secs(2)),
            ]
        );
        let mut before = track_json();
        before["grid"] = json!("before_line");
        assert_eq!(
            track(before).unwrap().settings().first_pass,
            FirstPass::StartsTiming
        );
    }

    #[test]
    fn rejects_files_that_are_not_track_profiles() {
        assert!(matches!(
            TrackProfile::from_json("x", "not json"),
            Err(ProfileError::Json(_))
        ));
        assert!(matches!(
            track(race_json()),
            Err(ProfileError::WrongFormat { .. })
        ));
        let mut newer = track_json();
        newer["version"] = json!(3);
        assert_eq!(track(newer), Err(ProfileError::UnsupportedVersion(3)));
    }

    #[test]
    fn refuses_track_profiles_of_format_version_1() {
        let old = json!({
            "format": "slotpilot.track",
            "version": 1,
            "name": "Old",
            "grid": "past_line",
            "lanes": [{"color": "#3b82f6", "min_lap_s": 1.5}],
            "controller": {"kind": "simulator"},
        });
        assert_eq!(track(old), Err(ProfileError::UnsupportedVersion(1)));
    }

    #[test]
    fn a_track_has_1_to_max_lanes_lanes() {
        let osrp = json!({"kind": "osrp_serial", "port": "COM3"});
        assert_eq!(MAX_LANES, 16);
        assert_eq!(
            track(track_with_lanes(MAX_LANES, osrp.clone()))
                .unwrap()
                .lanes
                .len(),
            MAX_LANES
        );
        assert_eq!(
            track(track_with_lanes(MAX_LANES + 1, osrp.clone())),
            Err(ProfileError::Invalid(format!(
                "a track has 1 to {MAX_LANES} lanes, not {}",
                MAX_LANES + 1
            )))
        );
        assert!(invalid(track(track_with_lanes(0, osrp))));
    }

    #[test]
    fn a_start_button_fires_after_a_second_unless_the_profile_says_otherwise() {
        let profile = track(track_json()).unwrap();
        assert_eq!(profile.start_button_hold, Duration::from_secs(1));
        assert_eq!(profile.start_button_hold, DEFAULT_START_BUTTON_HOLD);
        assert!(!profile.to_json().contains("start_button"));
        for (seconds, millis) in [(0.5, 500), (2.25, 2_250), (5.0, 5_000)] {
            let mut value = track_json();
            value["start_button_hold_s"] = json!(seconds);
            let profile = track(value).unwrap();
            assert_eq!(profile.start_button_hold, Duration::from_millis(millis));
            let written = profile.to_json();
            assert!(written.contains("start_button_hold_s"));
            assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
        }
        for wrong in [
            json!(0.4),
            json!(5.1),
            json!(0),
            json!(-1),
            json!("1"),
            json!(null),
        ] {
            let mut value = track_json();
            value["start_button_hold_s"] = wrong.clone();
            assert!(track(value).is_err(), "{wrong}");
        }
        assert_eq!(MIN_START_BUTTON_HOLD, Duration::from_millis(500));
        assert_eq!(MAX_START_BUTTON_HOLD, Duration::from_secs(5));
    }

    /// `wired_track_json` with its buttons as files before `buttons` had
    /// them: lane 1's chaos switch, lane 2's chaos button, a chaos button
    /// and a chaos switch of no lane, and two start buttons.
    fn older_buttons_json() -> Value {
        let mut value = wired_track_json();
        value.as_object_mut().unwrap().remove("buttons");
        value["lanes"][0]["chaos_button"] =
            json!({"device": "main", "input": 3, "active": "low", "kind": "switch"});
        value["lanes"][1]["chaos_button"] = json!({"device": "main", "input": 4, "active": "high"});
        value["chaos_buttons"] = json!([
            {"device": "main", "input": 5, "active": "low", "kind": "button"},
            {"device": "main", "input": 6, "active": "low", "kind": "switch"},
        ]);
        value["start_buttons"] = json!([
            {"device": "main", "input": 7, "active": "low"},
            {"device": "main", "input": 8, "active": "high"},
        ]);
        value
    }

    #[test]
    fn buttons_of_older_files_become_the_one_list() {
        let switch = |button: TrackButton| TrackButton {
            kind: ButtonKind::Switch,
            ..button
        };
        let profile = track(older_buttons_json()).unwrap();
        assert_eq!(
            profile.buttons,
            [
                switch(TrackButton::chaos(main(), 3, Level::Low, Some(0))),
                TrackButton::chaos(main(), 4, Level::High, Some(1)),
                TrackButton::chaos(main(), 5, Level::Low, None),
                switch(TrackButton::chaos(main(), 6, Level::Low, None)),
                TrackButton::start(main(), 7, Level::Low),
                TrackButton::start(main(), 8, Level::High),
            ]
        );
        // Written again, they are in the one list and read the same.
        let written = profile.to_json();
        let file: Value = serde_json::from_str(&written).unwrap();
        assert!(file.get("chaos_buttons").is_none());
        assert!(file.get("start_buttons").is_none());
        assert!(
            file["lanes"]
                .as_array()
                .unwrap()
                .iter()
                .all(|lane| lane.get("chaos_button").is_none())
        );
        assert_eq!(
            file["buttons"],
            json!([
                {"device": "main", "input": 3, "active": "low", "kind": "switch",
                 "action": "chaos", "lane": 1},
                {"device": "main", "input": 4, "active": "high", "action": "chaos", "lane": 2},
                {"device": "main", "input": 5, "active": "low", "action": "chaos"},
                {"device": "main", "input": 6, "active": "low", "kind": "switch",
                 "action": "chaos"},
                {"device": "main", "input": 7, "active": "low", "action": "start"},
                {"device": "main", "input": 8, "active": "high", "action": "start"},
            ])
        );
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
        // Each older field alone, too.
        for field in ["chaos_buttons", "start_buttons"] {
            let mut value = track_json();
            value[field] = older_buttons_json()[field].clone();
            assert_eq!(track(value).unwrap().buttons.len(), 2, "{field}");
        }
        // Still checked as every pin is.
        let mut outside = older_buttons_json();
        outside["start_buttons"][0]["input"] = json!(65);
        assert_eq!(
            track(outside),
            Err(ProfileError::Invalid(
                "button 5: inputs of device \"main\" are 1 to 64".into()
            ))
        );
    }

    #[test]
    fn a_file_with_buttons_and_older_buttons_is_refused() {
        let refused = Err(ProfileError::Invalid(
            "buttons replaces chaos_buttons, start_buttons and the lanes' chaos_button; list \
             every button in buttons"
                .into(),
        ));
        let older = older_buttons_json();
        for field in ["chaos_buttons", "start_buttons"] {
            let mut value = wired_track_json();
            value[field] = older[field].clone();
            assert_eq!(track(value.clone()), refused, "{field}");
            // Also when either list is empty.
            value[field] = json!([]);
            assert_eq!(track(value.clone()), refused, "{field}");
            value["buttons"] = json!([]);
            assert_eq!(track(value), refused, "{field}");
        }
        let mut lane = wired_track_json();
        lane["lanes"][0]["chaos_button"] = older["lanes"][0]["chaos_button"].clone();
        assert_eq!(track(lane), refused);
        // Each alone is fine.
        let mut empty = track_json();
        empty["buttons"] = json!([]);
        assert_eq!(track(empty).unwrap().buttons, []);
        let mut none = track_json();
        none["chaos_buttons"] = json!([]);
        assert_eq!(track(none).unwrap().buttons, []);
        let mut null = wired_track_json();
        null["buttons"] = Value::Null;
        assert!(matches!(track(null), Err(ProfileError::Json(_))));
    }

    #[test]
    fn a_track_without_buttons_writes_none() {
        let profile = track(track_json()).unwrap();
        assert!(!profile.to_json().contains("button"));
        let mut start = track_json();
        add_button(
            &mut start,
            json!({"device": "main", "input": 1, "active": "low", "action": "start"}),
        );
        assert!(track(start).unwrap().to_json().contains("\"buttons\""));
    }

    #[test]
    fn a_track_watches_its_sensors_by_the_default_rule() {
        let profile = track(track_json()).unwrap();
        assert_eq!(profile.sensor_bounce, BounceRule::default());
        assert!(!profile.to_json().contains("sensor_bounce"));
    }

    #[test]
    fn reads_when_a_sensor_counts_as_bouncing() {
        for (section, rejections, laps) in [
            (json!({}), 2, 5),
            (json!({"rejections": 0, "laps": 1}), 0, 1),
            (json!({"rejections": 4}), 4, 5),
            (json!({"laps": 100, "rejections": 100}), 100, 100),
        ] {
            let mut value = track_json();
            value["sensor_bounce"] = section;
            let profile = track(value).unwrap();
            assert_eq!(profile.sensor_bounce, BounceRule { rejections, laps });
            let written = profile.to_json();
            assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
        }
        for wrong in [
            json!({"laps": 0}),
            json!({"laps": 101}),
            json!({"rejections": 101}),
            json!({"rejections": -1}),
            json!({"other": 1}),
        ] {
            let mut value = track_json();
            value["sensor_bounce"] = wrong.clone();
            assert!(track(value).is_err(), "{wrong}");
        }
    }
}
