//! When the start lights of a race profile count down, in which start mode,
//! and what a false start means.

use std::fmt;
use std::time::Duration;

use super::{ProfileError, invalid, positive_seconds, yes};
use serde::{Deserialize, Serialize};
use slotpilot_core::StartMode;

/// When the start lights count down, in which start mode, and what a
/// false start means. Each occasion has its own start mode, or `None` for
/// a start at once; a Le Mans start is only for races. The modes are timed
/// by [`slotpilot_core::start_lights::StartSequence`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartLightSettings {
    /// Before a race, and before every heat of a race in heats.
    pub race: Option<StartMode>,
    /// Before every qualifying run; never [`StartMode::LeMans`].
    pub qualifying: Option<StartMode>,
    /// Before a race or qualifying continues after a pause or chaos;
    /// never [`StartMode::LeMans`].
    pub resume: Option<StartMode>,
    /// Whether the lanes have track power while the lights count down, so
    /// that a driver can start too early; off, the power comes with the
    /// start.
    pub power: bool,
    pub false_start: FalseStart,
    /// How long after a pause began a pass makes no false start while the
    /// lights count down to resume, since the cars may still roll out.
    pub roll_out: Duration,
}

/// What happens when a car passes start/finish while the lights are red.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FalseStart {
    /// The countdown stops; race control starts it again.
    Abort,
    /// It is announced; the start goes ahead.
    Report,
}

/// Start lights; a section that is there switches them on for every occasion
/// unless it says otherwise, as five-light start lights unless it names
/// another start mode.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StartLightsFile {
    #[serde(default)]
    pub(super) race: OccasionFile,
    #[serde(default)]
    pub(super) qualifying: OccasionFile,
    #[serde(default)]
    pub(super) resume: OccasionFile,
    #[serde(default = "yes")]
    pub(super) power: bool,
    #[serde(default = "abort")]
    pub(super) false_start: FalseStart,
    #[serde(default = "default_roll_out")]
    pub(super) roll_out_s: f64,
}

fn default_roll_out() -> f64 {
    2.0
}

pub(super) fn start_lights(file: StartLightsFile) -> Result<StartLightSettings, ProfileError> {
    let roll_out = if file.roll_out_s == 0.0 {
        Duration::ZERO
    } else {
        positive_seconds(file.roll_out_s)
            .ok_or_else(|| invalid("start_lights: roll_out_s must be 0 or more"))?
    };
    for (occasion, mode) in [("qualifying", file.qualifying), ("resume", file.resume)] {
        if mode.mode() == Some(StartMode::LeMans) {
            return Err(invalid(format!(
                "start_lights: {occasion} cannot be le_mans, a Le Mans start is only for races"
            )));
        }
    }
    Ok(StartLightSettings {
        race: file.race.mode(),
        qualifying: file.qualifying.mode(),
        resume: file.resume.mode(),
        power: file.power,
        false_start: file.false_start,
        roll_out,
    })
}

/// An occasion of [`StartLightsFile`]: `false` for no start lights, or a
/// start mode. `true` is the five-light start, as files said before there
/// were start modes, and so is a missing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub(super) enum OccasionFile {
    On(bool),
    Mode(StartModeFile),
}

impl Default for OccasionFile {
    fn default() -> Self {
        OccasionFile::Mode(StartModeFile::F1)
    }
}

impl OccasionFile {
    pub(super) fn of(mode: Option<StartMode>) -> OccasionFile {
        mode.map_or(OccasionFile::On(false), |mode| {
            OccasionFile::Mode(StartModeFile::of(mode))
        })
    }

    fn mode(self) -> Option<StartMode> {
        match self {
            OccasionFile::On(on) => on.then_some(StartMode::F1),
            OccasionFile::Mode(mode) => Some(mode.mode()),
        }
    }
}

/// Reads a boolean or a start mode's name, saying which names there are.
impl<'de> Deserialize<'de> for OccasionFile {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = OccasionFile;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                write!(
                    formatter,
                    "true, false or a start mode ({})",
                    START_MODES.join(", ")
                )
            }

            fn visit_bool<E: serde::de::Error>(self, on: bool) -> Result<OccasionFile, E> {
                Ok(OccasionFile::On(on))
            }

            fn visit_str<E: serde::de::Error>(self, name: &str) -> Result<OccasionFile, E> {
                StartModeFile::deserialize(serde::de::value::StrDeserializer::<E>::new(name))
                    .map(OccasionFile::Mode)
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// The names of the start modes in a file.
const START_MODES: [&str; 6] = [
    "f1",
    "traffic_light",
    "drag_sportsman",
    "drag_pro",
    "race_control",
    "le_mans",
];

/// [`StartMode`] in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum StartModeFile {
    F1,
    TrafficLight,
    DragSportsman,
    DragPro,
    RaceControl,
    LeMans,
}

impl StartModeFile {
    fn of(mode: StartMode) -> StartModeFile {
        match mode {
            StartMode::F1 => StartModeFile::F1,
            StartMode::TrafficLight => StartModeFile::TrafficLight,
            StartMode::DragSportsman => StartModeFile::DragSportsman,
            StartMode::DragPro => StartModeFile::DragPro,
            StartMode::RaceControl => StartModeFile::RaceControl,
            StartMode::LeMans => StartModeFile::LeMans,
        }
    }

    fn mode(self) -> StartMode {
        match self {
            StartModeFile::F1 => StartMode::F1,
            StartModeFile::TrafficLight => StartMode::TrafficLight,
            StartModeFile::DragSportsman => StartMode::DragSportsman,
            StartModeFile::DragPro => StartMode::DragPro,
            StartModeFile::RaceControl => StartMode::RaceControl,
            StartModeFile::LeMans => StartMode::LeMans,
        }
    }
}

fn abort() -> FalseStart {
    FalseStart::Abort
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::profile::RaceProfile;
    use crate::profile::test_support::{race, race_json};

    #[test]
    fn reads_start_lights_with_defaults() {
        assert_eq!(race(race_json()).unwrap().start_lights, None);
        let mut value = race_json();
        value["start_lights"] = json!({});
        assert_eq!(
            race(value).unwrap().start_lights,
            Some(StartLightSettings {
                race: Some(StartMode::F1),
                qualifying: Some(StartMode::F1),
                resume: Some(StartMode::F1),
                power: true,
                false_start: FalseStart::Abort,
                roll_out: Duration::from_secs(2),
            })
        );
    }

    #[test]
    fn reads_every_start_light_setting() {
        let mut value = race_json();
        value["start_lights"] = json!({
            "race": true,
            "qualifying": false,
            "resume": false,
            "power": false,
            "false_start": "report",
            "roll_out_s": 0.5,
        });
        assert_eq!(
            race(value).unwrap().start_lights,
            Some(StartLightSettings {
                race: Some(StartMode::F1),
                qualifying: None,
                resume: None,
                power: false,
                false_start: FalseStart::Report,
                roll_out: Duration::from_millis(500),
            })
        );
    }

    #[test]
    fn reads_a_start_mode_for_each_occasion() {
        let occasions = |lights: Value| {
            let mut value = race_json();
            value["start_lights"] = lights;
            let lights = race(value).unwrap().start_lights.unwrap();
            (lights.race, lights.qualifying, lights.resume)
        };
        assert_eq!(
            occasions(json!({
                "race": "drag_pro",
                "qualifying": "traffic_light",
                "resume": "race_control",
            })),
            (
                Some(StartMode::DragPro),
                Some(StartMode::TrafficLight),
                Some(StartMode::RaceControl)
            )
        );
        assert_eq!(
            occasions(json!({"race": "le_mans", "qualifying": "drag_sportsman", "resume": false})),
            (
                Some(StartMode::LeMans),
                Some(StartMode::DragSportsman),
                None
            )
        );
        // Booleans as before: true is the five-light start.
        assert_eq!(
            occasions(json!({"race": false, "qualifying": "f1", "resume": true})),
            (None, Some(StartMode::F1), Some(StartMode::F1))
        );
        for (name, mode) in [
            ("f1", StartMode::F1),
            ("traffic_light", StartMode::TrafficLight),
            ("drag_sportsman", StartMode::DragSportsman),
            ("drag_pro", StartMode::DragPro),
            ("race_control", StartMode::RaceControl),
            ("le_mans", StartMode::LeMans),
        ] {
            assert_eq!(occasions(json!({"race": name})).0, Some(mode), "{name}");
        }
    }

    #[test]
    fn a_le_mans_start_is_only_for_races() {
        for occasion in ["qualifying", "resume"] {
            let mut value = race_json();
            value["start_lights"] = json!({occasion: "le_mans"});
            let Err(ProfileError::Invalid(message)) = race(value) else {
                panic!("{occasion}: a Le Mans start is refused");
            };
            assert!(
                message.contains(occasion) && message.contains("le_mans"),
                "{message}"
            );
        }
    }

    #[test]
    fn refuses_what_is_no_start_mode() {
        for wrong in [json!("f2"), json!("F1"), json!(1), json!(null), json!({})] {
            let mut value = race_json();
            value["start_lights"] = json!({"race": wrong});
            assert!(race(value).is_err(), "{wrong}");
        }
    }

    #[test]
    fn start_lights_are_written_as_start_modes_or_false() {
        let mut value = race_json();
        value["start_lights"] = json!({"race": true, "qualifying": false, "resume": "drag_pro"});
        let written: Value = serde_json::from_str(&race(value).unwrap().to_json()).unwrap();
        let lights = &written["start_lights"];
        assert_eq!(
            (&lights["race"], &lights["qualifying"], &lights["resume"]),
            (&json!("f1"), &json!(false), &json!("drag_pro"))
        );
    }

    #[test]
    fn start_lights_survive_writing_and_reading() {
        for lights in [
            json!({}),
            json!({"race": false, "qualifying": true, "resume": false, "false_start": "report"}),
            json!({"power": false, "roll_out_s": 0}),
            json!({"roll_out_s": 3.5}),
            json!({"race": "le_mans", "qualifying": "drag_sportsman", "resume": "traffic_light"}),
            json!({"race": "race_control", "qualifying": false, "resume": "drag_pro"}),
        ] {
            let mut value = race_json();
            value["start_lights"] = lights;
            let profile = race(value).unwrap();
            let written = profile.to_json();
            assert_eq!(RaceProfile::from_json("short", &written), Ok(profile));
        }
    }
}
