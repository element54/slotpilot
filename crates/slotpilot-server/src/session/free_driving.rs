//! Free driving: laps driven while nothing is measured, in setup, between
//! runs or heats and after the end, for the lap log. Nobody is known to
//! drive them: the lanes still name the drivers of the last run. Nothing
//! shows them, and the race never knows of them.
//!
//! A lap is two passes in a row on a lane, at least its minimum lap time
//! and at most three times its usual lap time apart; after longer, the car
//! stood. Whatever may have moved a car or the clock in between
//! ([`Session::cut_free_laps`]) cuts the lap under way.

use std::collections::VecDeque;

use slotpilot_store::lap_log::{FreeLap, FreeLaps, PassReason, UncountedPass};

use super::lap_notes::{WallTime, lane_lengths_mm};
use super::*;
use crate::protocol::DeviceClock;

/// The longest lap of a lane without laps yet.
const FIRST_LAP_LIMIT: Duration = Duration::from_secs(30);
/// How many times the usual lap time a lap may take.
const LIMIT_FACTOR: u32 = 3;
/// The laps a lane's usual lap time is the median of.
const USUAL_OF: usize = 9;
/// A car on the sensor for this long stood there.
const STOOD: Duration = Duration::from_secs(1);
/// The most passes in a row kept that came too soon: a car left on the
/// sensor may give them for hours.
const EARLY_KEPT: usize = 10;

/// Free driving on the track.
#[derive(Default)]
pub(super) struct FreeDriving {
    /// Administrators do not want it counted.
    pub off: bool,
    /// The wiring is being tested: whoever passes a sensor, it is no car.
    testing: bool,
    /// By track lane.
    lanes: HashMap<usize, FreeLane>,
    /// The track power as last seen.
    power: Option<bool>,
    clock: WallTime,
    laps: Vec<FreeLap>,
    passes: Vec<UncountedPass>,
}

#[derive(Default)]
struct FreeLane {
    /// The last pass.
    passed: Option<Timestamp>,
    /// When the car standing on the sensor since then left it.
    left: Option<Timestamp>,
    /// Passes in a row that came too soon.
    early: usize,
    /// The times of the last laps on the lane, also of runs.
    recent: VecDeque<Duration>,
}

/// What a pass while nothing is measured makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FreePass {
    /// A lap begins.
    First,
    Lap(Duration),
    TooSoon(Duration),
}

impl FreeLane {
    fn drove(&mut self, time: Duration) {
        if self.recent.len() == USUAL_OF {
            self.recent.pop_front();
        }
        self.recent.push_back(time);
    }

    /// The longest a lap may take.
    fn limit(&self) -> Duration {
        let mut times: Vec<_> = self.recent.iter().copied().collect();
        times.sort_unstable();
        times
            .get(times.len() / 2)
            .map_or(FIRST_LAP_LIMIT, |usual| *usual * LIMIT_FACTOR)
    }

    fn cut(&mut self) {
        (self.passed, self.left, self.early) = (None, None, 0);
    }

    fn pass(&mut self, at: Timestamp, min_lap: Duration) -> FreePass {
        let before = self.passed.replace(at);
        let left = self.left.take();
        let Some(time) = before.and_then(|before| at.since(before)) else {
            self.early = 0;
            return FreePass::First;
        };
        // A car that stood on the sensor has the lap ahead of it only from
        // when it left.
        let under_way = left.map_or(Some(time), |left| at.since(left));
        if under_way.is_none_or(|under_way| under_way < min_lap) {
            self.early += 1;
            return FreePass::TooSoon(time);
        }
        self.early = 0;
        if time > self.limit() {
            return FreePass::First;
        }
        self.drove(time);
        FreePass::Lap(time)
    }

    fn leave(&mut self, at: Timestamp) {
        if let Some(passed) = self.passed
            && at.since(passed).is_some_and(|stood| stood >= STOOD)
        {
            self.left = Some(at);
        }
    }
}

impl Session {
    /// Whether to count free driving, as administrators set it.
    pub fn count_free_driving(&mut self, count: bool) {
        self.free.off = !count;
        self.cut_free_laps();
    }

    /// Whether the track's wiring is being tested right now.
    pub fn testing_wiring(&mut self, testing: bool) {
        if testing != self.free.testing {
            self.free.testing = testing;
            self.cut_free_laps();
        }
    }

    /// No lap of free driving reaches over this moment, on any lane.
    pub fn cut_free_laps(&mut self) {
        self.free.lanes.values_mut().for_each(FreeLane::cut);
    }

    /// No lap of free driving reaches over this moment on the lanes device
    /// `id` times; the main device has the clock of all.
    pub(super) fn cut_free_laps_of(&mut self, id: DeviceId) {
        let all = self.track.main_device().id == id;
        for (&lane, free) in &mut self.free.lanes {
            let sensor = self.track.lanes.get(lane).and_then(|lane| lane.sensor);
            if all || sensor.is_none_or(|sensor| sensor.device == id) {
                free.cut();
            }
        }
    }

    /// Another track, or the same one changed.
    pub(super) fn cut_free_laps_for(&mut self, track: &TrackProfile) {
        self.cut_free_laps();
        if track.id != self.track.id {
            self.free.lanes.clear();
        }
    }

    /// The track power is `on`: switching it cuts the laps under way.
    pub(super) fn free_power(&mut self, on: bool) {
        if self.free.power.replace(on) != Some(on) {
            self.cut_free_laps();
        }
    }

    /// A lap of `time` was driven on track lane `lane` in a run.
    pub(super) fn usual_lap(&mut self, lane: usize, time: Duration) {
        self.free.lanes.entry(lane).or_default().drove(time);
    }

    /// Whether nothing is measured, so that a pass now is free driving.
    pub(super) fn drives_free(&self) -> bool {
        !self.counting_down()
            && self.heat.as_ref().is_none_or(|heat| {
                matches!(heat.status(), RaceStatus::BetweenRuns | RaceStatus::Over)
            })
    }

    /// Takes a pass or a leave while nothing is measured, as `device`
    /// reported it.
    pub(super) fn free_event(&mut self, event: TrackEvent, device: DeviceId) {
        let (lane, at) = match event {
            TrackEvent::Pass { lane, at } | TrackEvent::Leave { lane, at } => (lane, at),
            _ => return,
        };
        let Some(min_lap) = self.track.lanes.get(lane).map(|lane| lane.min_lap) else {
            return;
        };
        if self.free.off || self.free.testing || !self.logs_laps() {
            return;
        }
        // Without power a car does not lap; without a relay it always has
        // some, also after the end.
        let dark = self.has_lane_relay(lane) && {
            let now = self.snapshot_at(at);
            !now.track_power || now.power_cut.contains(&lane)
        };
        let unsure = self.devices.clock(&device).0 == DeviceClock::Syncing;
        let on = self.free.lanes.entry(lane).or_default();
        if dark || unsure {
            on.cut();
            return;
        }
        if matches!(event, TrackEvent::Leave { .. }) {
            on.leave(at);
            return;
        }
        let made = on.pass(at, min_lap);
        let early = on.early;
        if made == FreePass::First || early > EARLY_KEPT {
            return;
        }
        let utc = self.utc();
        self.free.clock.anchor(at, &utc);
        let ended_ms = self.free.clock.utc_at(at);
        let device = Some(device.to_string());
        match (made, ended_ms) {
            (FreePass::Lap(time), Some(ended_ms)) => self.free.laps.push(FreeLap {
                lane: lane + 1,
                ended_ms,
                time_ms: saturating_millis(time),
                device,
            }),
            (FreePass::TooSoon(gap), _) => self.free.passes.push(UncountedPass {
                entry: None,
                lane: Some(lane + 1),
                at_ms: ended_ms,
                clock_ms: None,
                reason: PassReason::TooSoon,
                device,
                gap_ms: Some(saturating_millis(gap)),
            }),
            _ => {}
        }
    }

    /// When the lap under way on track lane `lane` began.
    #[cfg(test)]
    pub(super) fn free_lap_begun(&self, lane: usize) -> Option<Timestamp> {
        self.free.lanes.get(&lane).and_then(|lane| lane.passed)
    }

    /// The free driving since the last call, for the lap log.
    pub fn take_free_laps(&mut self) -> Option<FreeLaps> {
        if self.free.laps.is_empty() && self.free.passes.is_empty() {
            return None;
        }
        Some(FreeLaps {
            track: (self.track.id.clone(), self.track.name.clone()),
            lane_lengths_mm: lane_lengths_mm(&self.track),
            laps: std::mem::take(&mut self.free.laps),
            passes: std::mem::take(&mut self.free.passes),
        })
    }
}
