//! Track power: the lanes switched off during a run, and logging the
//! power.

use super::*;

impl Session {
    /// Whether the driver on `lane` is done in the run under way: finished
    /// or disqualified.
    pub(super) fn lane_done(&self, lane: usize) -> bool {
        let row = match &self.heat {
            Some(Heat::Practice { .. }) => Some(lane),
            _ => self.row_of_lane(lane),
        };
        let Some(row) = row else {
            return true;
        };
        self.snapshot_at(self.now())
            .standings
            .iter()
            .any(|s| s.lane == row && (s.finished || s.disqualified))
    }

    /// Whether track lane `lane` is without power at `now` after a driver
    /// change.
    fn cut_for_change(&self, lane: usize, state: RaceStatus, now: Timestamp) -> bool {
        state == RaceStatus::Running
            && self
                .team_race()
                .is_some_and(|(race, _)| self.crews.is_cut(lane, race.elapsed(now)))
    }

    /// Whether track lane `lane` is without power at `now` because its
    /// driver has finished, as the race profile wants. Also while paused,
    /// so a countdown to resume leaves the lane off; once the run is over,
    /// no lane is. Only for a lane with a relay (the simulator has one for
    /// each); one shared stays on while another of its lanes drives.
    fn cut_at_finish(&self, lane: usize, state: RaceStatus, now: Timestamp) -> bool {
        let Some(delay) = self.profile().lane_off_at_finish else {
            return false;
        };
        if !matches!(state, RaceStatus::Running | RaceStatus::Paused) {
            return false;
        }
        // A pass may be timed a moment ahead of `now`.
        self.has_lane_relay(lane)
            && self
                .finished_at(lane)
                .is_some_and(|at| delay.is_zero() || now >= at + delay)
    }

    /// Whether track lane `lane` is without power because its driver was
    /// knocked out of a knock-out race: at once, while the run runs or is
    /// paused; once it is over, no lane is. Only for a lane with a relay
    /// (the simulator has one for each); one shared stays on while another
    /// of its lanes drives.
    fn cut_knocked_out(&self, lane: usize, state: RaceStatus) -> bool {
        if !matches!(state, RaceStatus::Running | RaceStatus::Paused) {
            return false;
        }
        let out = self
            .team_race()
            .zip(self.race_lane(lane))
            .is_some_and(|((race, _), seat)| race.knocked_out(seat).is_some());
        out && self.has_lane_relay(lane)
    }

    /// The track lane a tournament bracket leaves unused: the last of an
    /// odd number; `None` for any other race profile.
    pub(super) fn unused_lane(&self) -> Option<usize> {
        let lanes = self.track.lanes.len();
        (self.profile().meeting == Some(MeetingFormat::Bracket) && lanes % 2 == 1)
            .then(|| lanes - 1)
    }

    /// Whether track lane `lane` is without power because a tournament
    /// bracket under way does not use it: from its start to its end, also
    /// between duels. Only for a lane with a relay; one shared stays on
    /// while another of its lanes drives.
    fn cut_unused(&self, lane: usize) -> bool {
        let under_way = matches!(
            &self.heat,
            Some(Heat::Meeting { meeting, .. }) if !meeting.is_over()
        );
        under_way && self.unused_lane() == Some(lane) && self.has_lane_relay(lane)
    }

    /// The track lanes without power at `now` while the track has power:
    /// each lane whose relay none of its lanes wants on, so a relay that
    /// lanes share stays on while one of them drives (`relay_power`).
    pub(super) fn power_cut(&self, state: RaceStatus, now: Timestamp) -> Vec<usize> {
        let wanted: Vec<bool> = (0..self.track.lanes.len())
            .map(|lane| {
                !(self.cut_for_change(lane, state, now)
                    || self.green_in(lane, now).is_some()
                    || self.cut_at_finish(lane, state, now)
                    || self.cut_knocked_out(lane, state)
                    || self.cut_unused(lane))
            })
            .collect();
        let power = self.track.relay_power(&wanted);
        (0..power.len()).filter(|&lane| !power[lane]).collect()
    }

    /// Whether track lane `lane` can be switched off: it has a relay, one
    /// that other lanes may share (the simulator has one for each).
    pub(super) fn has_lane_relay(&self, lane: usize) -> bool {
        let simulated = !self.track.main_device().connection.is_hardware();
        self.devices.features().lane_power && (simulated || self.track.lanes[lane].power.is_some())
    }

    /// When the driver on track lane `lane` finished the run under way.
    fn finished_at(&self, lane: usize) -> Option<Timestamp> {
        match self.heat.as_ref()? {
            Heat::Practice { practice, .. } => practice.finished_at(lane),
            Heat::Qualifying { qualifying, .. } => qualifying.finished_at(lane),
            Heat::Race { .. } | Heat::Meeting { .. } => {
                self.team_race()?.0.finished_at(self.race_lane(lane)?)
            }
        }
    }

    /// Logs the track power if it changed: always during a run, and before
    /// a start when the start lights changed it (`lights`, which a replay
    /// cannot rebuild, so it is journaled).
    pub(super) fn check_power(&mut self, at: Timestamp, lights: bool) {
        let on = self.snapshot_at(at).track_power;
        self.free_power(on);
        match self.log.power() {
            Some(was) if was == on => {}
            Some(_) if self.run.is_some() || lights => {
                let kind = if on {
                    ResultEventKind::PowerOn
                } else {
                    ResultEventKind::PowerOff
                };
                self.log_event(kind, None, at, lights);
            }
            _ => self.log.see_power(on),
        }
    }
}
