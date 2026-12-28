//! The lanes of a track profile: sensor, power, refuel point, timing
//! points and speed trap.

use std::time::Duration;

use super::wiring::{ChaosInput, InputPin, OutputPin};
use super::{ProfileError, invalid};
use serde::{Deserialize, Serialize};
use slotpilot_core::RefuelPoint;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LaneProfile {
    /// `None` shows the lane by its number, in the UI language.
    pub name: Option<String>,
    /// `#rrggbb`.
    pub color: String,
    pub min_lap: Duration,
    /// The length of one lap on this lane in centimetres, if known; for
    /// speeds.
    pub length_cm: Option<u32>,
    /// The start/finish sensor. Needed with a controller other than the
    /// simulator.
    pub sensor: Option<InputPin>,
    /// The relay that switches the lane's track power, if wired.
    pub power: Option<OutputPin>,
    /// Where the car refuels.
    pub refuel: LaneRefuel,
    /// The timing points between start/finish and start/finish, in the
    /// direction of travel: entry `n - 1` is timing point `n`, which ends
    /// sector `n`.
    pub timing_points: Vec<TimingPoint>,
    /// How the lane's top speed is measured, if it is.
    pub speed_trap: Option<SpeedTrap>,
}

impl LaneProfile {
    /// Every input the lane names, to change it.
    pub(super) fn inputs_mut(&mut self) -> impl Iterator<Item = &mut InputPin> {
        let refuel = match &mut self.refuel {
            LaneRefuel::StartFinish | LaneRefuel::Nowhere => [None, None],
            LaneRefuel::Sensor { sensor } => [sensor.as_mut(), None],
            LaneRefuel::Zone { entry, exit } => [entry.as_mut(), exit.as_mut()],
        };
        let trap = match &mut self.speed_trap {
            Some(SpeedTrap::Sensors { entry, exit, .. }) => [entry.as_mut(), exit.as_mut()],
            Some(SpeedTrap::Sector { .. }) | None => [None, None],
        };
        let points = self.timing_points.iter_mut().map(|point| &mut point.sensor);
        std::iter::once(&mut self.sensor)
            .chain(points)
            .map(Option::as_mut)
            .chain(refuel)
            .chain(trap)
            .flatten()
    }
}

/// The most timing points a lane may have.
pub const MAX_TIMING_POINTS: usize = 8;

/// A timing point between start/finish and start/finish. Its sensor is
/// needed with a controller other than the simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TimingPoint {
    pub sensor: Option<InputPin>,
}

/// How a lane's top speed is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeedTrap {
    /// Two sensors of its own, `distance_cm` apart; the speed is the
    /// distance over the time from the first to the second. The inputs
    /// are needed with a controller other than the simulator.
    Sensors {
        entry: Option<InputPin>,
        exit: Option<InputPin>,
        distance_cm: u32,
    },
    /// Sector `sector` (counting from 1) of the lane, `length_cm` long; the
    /// speed is its length over the sector time.
    Sector { sector: usize, length_cm: u32 },
}

impl SpeedTrap {
    /// The inputs it names, each with what it is for in messages.
    pub(super) fn inputs(self) -> Vec<(&'static str, Option<InputPin>)> {
        match self {
            SpeedTrap::Sensors { entry, exit, .. } => {
                vec![("speed trap entry", entry), ("speed trap exit", exit)]
            }
            SpeedTrap::Sector { .. } => Vec::new(),
        }
    }
}

/// Where the car of a lane refuels: its refuel point. The inputs are
/// needed with a controller other than the simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LaneRefuel {
    /// Standing over the start/finish sensor.
    #[default]
    StartFinish,
    /// Standing over a refuel sensor of its own; start/finish only counts
    /// laps.
    Sensor { sensor: Option<InputPin> },
    /// In a refuel zone, from passing its entry sensor until passing its
    /// exit sensor.
    Zone {
        entry: Option<InputPin>,
        exit: Option<InputPin>,
    },
    /// Nowhere: the lane does not refuel.
    Nowhere,
}

impl LaneRefuel {
    /// The refuel point as the race logic knows it.
    pub fn point(self) -> RefuelPoint {
        match self {
            LaneRefuel::StartFinish => RefuelPoint::StartFinish,
            LaneRefuel::Sensor { .. } | LaneRefuel::Zone { .. } => RefuelPoint::Apart,
            LaneRefuel::Nowhere => RefuelPoint::Nowhere,
        }
    }

    /// The inputs it names, each with what it is for in messages.
    pub(super) fn inputs(self) -> Vec<(&'static str, Option<InputPin>)> {
        match self {
            LaneRefuel::StartFinish | LaneRefuel::Nowhere => Vec::new(),
            LaneRefuel::Sensor { sensor } => vec![("refuel sensor", sensor)],
            LaneRefuel::Zone { entry, exit } => {
                vec![("refuel zone entry", entry), ("refuel zone exit", exit)]
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LaneFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) name: Option<String>,
    pub(super) color: String,
    pub(super) min_lap_s: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) length_cm: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) sensor: Option<InputPin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) power: Option<OutputPin>,
    /// The lane's chaos button as files before `buttons` had it: still
    /// read into the track's buttons, never written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) chaos_button: Option<ChaosInput>,
    /// Missing: at start/finish.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) refuel: Option<RefuelPointFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) timing_points: Vec<TimingPointFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) speed_trap: Option<SpeedTrapFile>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TimingPointFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) sensor: Option<InputPin>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum SpeedTrapFile {
    Sensors {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entry: Option<InputPin>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit: Option<InputPin>,
        distance_cm: u32,
    },
    Sector {
        sector: usize,
        length_cm: u32,
    },
}

impl SpeedTrapFile {
    pub(super) fn trap(self) -> SpeedTrap {
        match self {
            SpeedTrapFile::Sensors {
                entry,
                exit,
                distance_cm,
            } => SpeedTrap::Sensors {
                entry,
                exit,
                distance_cm,
            },
            SpeedTrapFile::Sector { sector, length_cm } => SpeedTrap::Sector { sector, length_cm },
        }
    }

    pub(super) fn of(trap: SpeedTrap) -> SpeedTrapFile {
        match trap {
            SpeedTrap::Sensors {
                entry,
                exit,
                distance_cm,
            } => SpeedTrapFile::Sensors {
                entry,
                exit,
                distance_cm,
            },
            SpeedTrap::Sector { sector, length_cm } => SpeedTrapFile::Sector { sector, length_cm },
        }
    }
}

/// Checks a lane's timing points and speed trap apart from their inputs.
pub(super) fn check_timing(number: usize, lane: LaneProfile) -> Result<LaneProfile, ProfileError> {
    if lane.timing_points.len() > MAX_TIMING_POINTS {
        return Err(invalid(format!(
            "lane {number}: at most {MAX_TIMING_POINTS} timing points"
        )));
    }
    match lane.speed_trap {
        Some(SpeedTrap::Sensors { distance_cm: 0, .. }) => Err(invalid(format!(
            "lane {number}: speed_trap: distance_cm must be at least 1"
        ))),
        Some(SpeedTrap::Sector { length_cm: 0, .. }) => Err(invalid(format!(
            "lane {number}: speed_trap: length_cm must be at least 1"
        ))),
        Some(SpeedTrap::Sector { sector, .. })
            if lane.timing_points.is_empty()
                || sector == 0
                || sector > lane.timing_points.len() + 1 =>
        {
            Err(invalid(format!(
                "lane {number}: speed_trap: sector must be one of the lane's sectors (1 to the number of timing points + 1), and the lane needs timing points"
            )))
        }
        _ => Ok(lane),
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum RefuelPointFile {
    StartFinish {},
    Sensor {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sensor: Option<InputPin>,
    },
    Zone {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entry: Option<InputPin>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exit: Option<InputPin>,
    },
    None {},
}

impl RefuelPointFile {
    pub(super) fn refuel(self) -> LaneRefuel {
        match self {
            RefuelPointFile::StartFinish {} => LaneRefuel::StartFinish,
            RefuelPointFile::Sensor { sensor } => LaneRefuel::Sensor { sensor },
            RefuelPointFile::Zone { entry, exit } => LaneRefuel::Zone { entry, exit },
            RefuelPointFile::None {} => LaneRefuel::Nowhere,
        }
    }

    /// The section to write; none for the default, start/finish.
    pub(super) fn of(refuel: LaneRefuel) -> Option<RefuelPointFile> {
        match refuel {
            LaneRefuel::StartFinish => None,
            LaneRefuel::Sensor { sensor } => Some(RefuelPointFile::Sensor { sensor }),
            LaneRefuel::Zone { entry, exit } => Some(RefuelPointFile::Zone { entry, exit }),
            LaneRefuel::Nowhere => Some(RefuelPointFile::None {}),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::profile::test_support::{invalid, main, pin, track, track_json, wired_track_json};
    use crate::profile::{Level, TrackProfile};

    #[test]
    fn reads_and_writes_a_lane_length_in_centimetres() {
        let mut value = track_json();
        value["lanes"][0]["length_cm"] = json!(1235);
        let profile = track(value).unwrap();
        assert_eq!(profile.lanes[0].length_cm, Some(1235));
        // Optional: a lane without one has none.
        assert_eq!(profile.lanes[1].length_cm, None);

        let written: Value = serde_json::from_str(&profile.to_json()).unwrap();
        assert_eq!(written["lanes"][0]["length_cm"], json!(1235));
        assert!(written["lanes"][1].get("length_cm").is_none());
    }

    #[test]
    fn a_lane_refuels_at_start_finish_unless_it_says_otherwise() {
        let profile = track(wired_track_json()).unwrap();
        assert_eq!(profile.lanes[0].refuel, LaneRefuel::StartFinish);
        assert!(!profile.to_json().contains("refuel"));
        let mut value = wired_track_json();
        value["lanes"][0]["refuel"] = json!({"kind": "start_finish"});
        assert_eq!(track(value), Ok(profile));
    }

    #[test]
    fn reads_where_each_lane_refuels() {
        let mut value = wired_track_json();
        value["lanes"][0]["refuel"] =
            json!({"kind": "sensor", "sensor": {"device": "main", "input": 9, "active": "low"}});
        value["lanes"][1]["refuel"] = json!({"kind": "zone",
            "entry": {"device": "main", "input": 10, "active": "low"}, "exit": {"device": "main", "input": 11, "active": "low"}});
        let profile = track(value).unwrap();
        assert_eq!(
            profile.lanes[0].refuel,
            LaneRefuel::Sensor {
                sensor: Some(pin(9))
            }
        );
        assert_eq!(
            profile.lanes[1].refuel,
            LaneRefuel::Zone {
                entry: Some(pin(10)),
                exit: Some(pin(11))
            }
        );
        let settings = profile.settings();
        assert_eq!(settings.lanes[0].refuel_point, RefuelPoint::Apart);
        assert_eq!(settings.lanes[1].refuel_point, RefuelPoint::Apart);
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));

        let mut nowhere = wired_track_json();
        nowhere["lanes"][1]["refuel"] = json!({"kind": "none"});
        let profile = track(nowhere).unwrap();
        assert_eq!(profile.lanes[1].refuel, LaneRefuel::Nowhere);
        assert_eq!(
            profile.settings().lanes[1].refuel_point,
            RefuelPoint::Nowhere
        );
        assert_eq!(
            profile.settings().lanes[0].refuel_point,
            RefuelPoint::StartFinish
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
    }

    #[test]
    fn rejects_refuel_points_that_cannot_work() {
        let with_refuel = |refuel: Value| {
            let mut value = wired_track_json();
            value["lanes"][0]["refuel"] = refuel;
            track(value)
        };
        // They may share an input, also with start/finish.
        assert!(
            with_refuel(
                json!({"kind": "sensor", "sensor": {"device": "main", "input": 1, "active": "low"}})
            )
            .is_ok()
        );
        assert!(with_refuel(json!({"kind": "zone",
            "entry": {"device": "main", "input": 10, "active": "low"}, "exit": {"device": "main", "input": 10, "active": "high"}})).is_ok());
        // The Cockpit-XP controller has no input above 64.
        assert!(invalid(with_refuel(
            json!({"kind": "sensor", "sensor": {"device": "main", "input": 65, "active": "low"}})
        )));
        // The simulator does without inputs.
        let mut simulated = track_json();
        simulated["lanes"][0]["refuel"] = json!({"kind": "zone"});
        assert_eq!(
            track(simulated).unwrap().lanes[0].refuel,
            LaneRefuel::Zone {
                entry: None,
                exit: None
            }
        );
    }

    #[test]
    fn reads_timing_points_and_speed_traps() {
        let mut value = wired_track_json();
        value["lanes"][0]["timing_points"] = json!([
            {"sensor": {"device": "main", "input": 9, "active": "low"}},
            {"sensor": {"device": "main", "input": 10, "active": "high"}},
        ]);
        value["lanes"][0]["speed_trap"] = json!({"kind": "sensors",
            "entry": {"device": "main", "input": 11, "active": "low"}, "exit": {"device": "main", "input": 12, "active": "low"},
            "distance_cm": 50});
        value["lanes"][1]["timing_points"] =
            json!([{"sensor": {"device": "main", "input": 13, "active": "low"}}]);
        value["lanes"][1]["speed_trap"] = json!({"kind": "sector", "sector": 2, "length_cm": 420});
        let profile = track(value).unwrap();
        assert_eq!(
            profile.lanes[0].timing_points,
            vec![
                TimingPoint {
                    sensor: Some(pin(9))
                },
                TimingPoint {
                    sensor: Some(InputPin {
                        device: main(),
                        input: 10,
                        active: Level::High
                    })
                }
            ]
        );
        assert_eq!(
            profile.lanes[0].speed_trap,
            Some(SpeedTrap::Sensors {
                entry: Some(pin(11)),
                exit: Some(pin(12)),
                distance_cm: 50
            })
        );
        assert_eq!(
            profile.lanes[1].speed_trap,
            Some(SpeedTrap::Sector {
                sector: 2,
                length_cm: 420
            })
        );
        let written = profile.to_json();
        assert_eq!(TrackProfile::from_json("home", &written), Ok(profile));
        // Without them nothing is written.
        assert!(
            !track(wired_track_json())
                .unwrap()
                .to_json()
                .contains("timing")
        );
    }

    #[test]
    fn rejects_timing_points_and_speed_traps_that_cannot_work() {
        let with = |points: Value, trap: Value| {
            let mut value = wired_track_json();
            value["lanes"][0]["timing_points"] = points;
            if !trap.is_null() {
                value["lanes"][0]["speed_trap"] = trap;
            }
            track(value)
        };
        let one = json!([{"sensor": {"device": "main", "input": 9, "active": "low"}}]);
        // They may share an input, also with start/finish.
        assert!(
            with(
                json!([{"sensor": {"device": "main", "input": 1, "active": "low"}}]),
                Value::Null
            )
            .is_ok()
        );
        assert!(
            with(
                one.clone(),
                json!({"kind": "sensors", "entry": {"device": "main", "input": 9, "active": "low"},
                    "exit": {"device": "main", "input": 12, "active": "low"}, "distance_cm": 5})
            )
            .is_ok()
        );
        // The sector must exist, and a lane without timing points has none to measure.
        assert!(invalid(with(
            one.clone(),
            json!({"kind": "sector", "sector": 3, "length_cm": 100})
        )));
        assert!(invalid(with(
            json!([]),
            json!({"kind": "sector", "sector": 1, "length_cm": 100})
        )));
        assert!(
            with(
                one.clone(),
                json!({"kind": "sector", "sector": 2, "length_cm": 100})
            )
            .is_ok()
        );
        // The simulator does without inputs.
        let mut simulated = track_json();
        simulated["lanes"][0]["timing_points"] = json!([{}, {}]);
        simulated["lanes"][0]["speed_trap"] = json!({"kind": "sensors", "distance_cm": 30});
        let lane = &track(simulated).unwrap().lanes[0];
        assert_eq!(lane.timing_points, vec![TimingPoint::default(); 2]);
        assert_eq!(
            lane.speed_trap,
            Some(SpeedTrap::Sensors {
                entry: None,
                exit: None,
                distance_cm: 30
            })
        );
    }
}
