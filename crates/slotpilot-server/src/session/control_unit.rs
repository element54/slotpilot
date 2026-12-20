//! A Carrera Digital Control Unit as the main device: its fuel and pit
//! lane, and how a run keeps its fuel.
//!
//! The Control Unit reports where its fuel mode switch stands, whether a
//! pit lane adapter is connected, each car's fuel (0 to 15) and which cars
//! are in its pit lane. When a run begins, it takes what they say then
//! ([`ControlUnitRun`], journaled with the run): with the switch on ON or
//! REAL the fuel is the Control Unit's, shown as SlotPilot's tank, and the
//! race profile's own fuel is off for the run; on OFF the race profile's
//! fuel runs as on any track. With the adapter connected the cars stop in
//! its pit lane, which counts their pit stops and is where they refuel,
//! change tires and serve stop-and-go penalties. A switch changed during a
//! run changes nothing of it; race control is told until it is back.

use slotpilot_cc::{FUEL_FULL, FuelMode};
use slotpilot_core::FuelRules;

use super::*;

impl Session {
    /// How the next run on the Control Unit would keep its fuel, as its
    /// switch and pit lane adapter stand now (off and none until it said);
    /// `None` on any other track.
    pub(super) fn control_unit_next(&self) -> Option<ControlUnitRun> {
        if !self.on_control_unit() {
            return None;
        }
        let (mode, pit_lane) = self.control_unit.mode.unwrap_or((FuelMode::Off, false));
        Some(ControlUnitRun {
            fuel: mode != FuelMode::Off,
            pit_lane,
        })
    }

    /// How the run under way keeps its fuel, else how the next would.
    pub(super) fn control_unit_now(&self) -> Option<ControlUnitRun> {
        if self.run.is_some() {
            self.control_unit_run
        } else {
            self.control_unit_next()
        }
    }

    /// Whether the fuel of the run under way (else of the next) is the
    /// Control Unit's, not the race profile's.
    pub(super) fn fuel_from_control_unit(&self) -> bool {
        self.control_unit_now().is_some_and(|run| run.fuel)
    }

    /// Whether the cars of the run under way (else of the next) stop in
    /// the Control Unit's pit lane.
    pub(super) fn stops_in_pit_lane(&self) -> bool {
        self.control_unit_now().is_some_and(|run| run.pit_lane)
    }

    /// Whether the switch or the adapter stand otherwise than when the
    /// run under way began (also one recovered after a crash), which keeps
    /// how it began.
    pub(super) fn control_unit_switched(&self) -> bool {
        self.run.is_some()
            && self.control_unit.mode.is_some()
            && self.control_unit_run != self.control_unit_next()
    }

    /// The Control Unit's fuel mode switch stands at `mode`, with a pit
    /// lane adapter connected or not.
    pub(super) fn control_unit_mode(&mut self, mode: FuelMode, pit_lane: bool) {
        self.control_unit.mode = Some((mode, pit_lane));
    }

    /// The car of `lane` has `level` fuel, as the Control Unit keeps it.
    pub(super) fn control_unit_fuel(&mut self, lane: usize, level: u8) {
        let laps = self.driving(lane).map_or(0, |(_, laps)| laps);
        let fuel = &mut self.control_unit;
        if fuel.levels.len() <= lane {
            fuel.levels.resize(lane + 1, None);
            fuel.since.resize(lane + 1, None);
        }
        let before = fuel.levels[lane].replace(level);
        // Refilled, or first seen: the laps the fuel lasts count from here.
        if before.is_none_or(|before| level > before) || fuel.since[lane].is_none() {
            fuel.since[lane] = Some((level, laps));
        }
    }

    /// The car of `lane` entered or left the Control Unit's pit lane.
    pub(super) fn control_unit_pit(&mut self, lane: usize, in_pit: bool) {
        let fuel = &mut self.control_unit;
        if fuel.in_pit.len() <= lane {
            fuel.in_pit.resize(lane + 1, false);
        }
        fuel.in_pit[lane] = in_pit;
    }

    /// The tank of the car of track lane `lane` as the Control Unit keeps
    /// it, as SlotPilot's tank shows: 0 to 15 as 0 to 100 percent, low at
    /// the race profile's low level, refuelling while in the pit lane, and
    /// the laps it lasts as the levels fell since it was full (a level a
    /// lap until they fell). `None` while it said nothing of it.
    pub(super) fn control_unit_tank(&self, lane: usize) -> Option<FuelDto> {
        let level = (*self.control_unit.levels.get(lane)?)?;
        let low_level = self
            .profile()
            .rules
            .fuel
            .as_ref()
            .map_or(FuelRules::default().low_level, |fuel| fuel.low_level);
        let percent = (u32::from(level) * 100)
            .div_ceil(u32::from(FUEL_FULL))
            .min(100) as u8;
        let empty = level == 0;
        let laps = self.driving(lane).map_or(0, |(_, laps)| laps);
        let laps_left = match self.control_unit.since.get(lane).copied().flatten() {
            Some((full, then)) if full > level && laps > then => {
                let used = u32::from(full - level);
                let driven = u32::try_from(laps - then).unwrap_or(u32::MAX);
                (u32::from(level) * driven).div_ceil(used)
            }
            _ => u32::from(level),
        };
        Some(FuelDto {
            percent,
            refuelling: self.control_unit.in_pit.get(lane).copied().unwrap_or(false),
            low: !empty && f64::from(percent) <= low_level,
            empty,
            laps_left,
            low_level: low_level.clamp(0.0, 100.0).round() as u8,
            consumption: None,
        })
    }

    /// `standings` with each driver's tank as the Control Unit keeps it,
    /// when the fuel is its (not in qualifying, which has none).
    pub(super) fn with_control_unit_fuel(
        &self,
        mut standings: Vec<StandingDto>,
    ) -> Vec<StandingDto> {
        let qualifying = matches!(self.heat, Some(Heat::Qualifying { .. }))
            || self.heat.is_none() && self.kind == SessionKind::Qualifying;
        if !self.fuel_from_control_unit() || qualifying {
            return standings;
        }
        for standing in &mut standings {
            standing.fuel = self.control_unit_tank(standing.lane);
        }
        standings
    }

    /// How many starts began so far: a countdown to a start (of a run, a
    /// heat or a qualifying run) or a start at once. A Control Unit's
    /// timer is reset when one begins.
    pub fn starts_begun(&self) -> u64 {
        self.starts_begun
    }

    /// The track lanes whose cars take part in the run under way: in a
    /// race those not left out, in a heat and a qualifying run those
    /// driven, in practice those with a driver (every lane if none has
    /// one); `None` in setup, between heats or qualifying runs and once
    /// the run is over, when every car counts. A Control Unit ignores the
    /// others' passes.
    pub fn lanes_in_run(&self) -> Option<Vec<bool>> {
        let heat = self.heat.as_ref()?;
        if matches!(heat.status(), RaceStatus::Over | RaceStatus::BetweenRuns) {
            return None;
        }
        let lanes = self.track.lanes.len();
        let drivers = |lane: usize| {
            self.lane_entries
                .get(lane)
                .is_some_and(|entry| entry.driver.is_some())
        };
        Some(match heat {
            Heat::Race { race, .. } => (0..lanes).map(|lane| !race.left_out(lane)).collect(),
            Heat::Meeting { .. } | Heat::Qualifying { .. } => (0..lanes)
                .map(|lane| self.driving(lane).is_some())
                .collect(),
            Heat::Practice { .. } if (0..lanes).any(drivers) => (0..lanes).map(drivers).collect(),
            Heat::Practice { .. } => vec![true; lanes],
        })
    }

    /// The track's lanes as the race logic gets them: with the Control
    /// Unit's pit lane, every lane that refuels does so apart from
    /// start/finish, at the pit lane.
    pub(super) fn track_settings(&self) -> slotpilot_core::TrackSettings {
        let mut track = self.track.settings();
        if self.stops_in_pit_lane() {
            for lane in &mut track.lanes {
                if lane.refuel_point != slotpilot_core::RefuelPoint::Nowhere {
                    lane.refuel_point = slotpilot_core::RefuelPoint::Apart;
                }
            }
        }
        track
    }
}
