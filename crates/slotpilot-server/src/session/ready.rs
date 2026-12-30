//! Ready buttons: who is ready to start a race or the next heat of a race
//! in heats, and the race profile's rule that the start buttons start only
//! once everyone is.
//!
//! What is ready is state before a start only: it is never journaled, so a
//! crash forgets it (everyone presses again) and replays and journals of
//! older versions are as they were.

use super::*;
use crate::protocol::ReadyDto;

/// Whom a lane had when it was said to be ready: its driver, car and team.
/// A lane counts as ready only while it still has them, so a change of its
/// assignment (or of who sits there in the next heat) makes it wait again;
/// the change also drops it (`Session::seats_changed`), so changing back
/// does not make the lane ready without a press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Seated {
    driver: Option<i64>,
    car: Option<i64>,
    team: Option<i64>,
    drivers: Vec<i64>,
}

impl Seated {
    fn of(entry: &LaneEntry) -> Seated {
        Seated {
            driver: entry.driver.as_ref().map(|driver| driver.id),
            car: entry.car.as_ref().map(|car| car.id),
            team: entry.team.as_ref().and_then(|team| team.id),
            drivers: entry.drivers.iter().map(|driver| driver.id).collect(),
        }
    }
}

impl Session {
    /// Whether the session asks who is ready: on a track with ready
    /// buttons, in setup before a race (not practice, qualifying or a mini
    /// race), and between the heats of a race in heats; never while the
    /// start lights count down.
    fn ready_asked(&self) -> bool {
        if self.countdown.is_some() || self.track.ready_buttons().next().is_none() {
            return false;
        }
        match &self.heat {
            None => self.kind == SessionKind::Race,
            Some(Heat::Meeting { meeting, .. }) => meeting.state() == MeetingState::BetweenHeats,
            Some(_) => false,
        }
    }

    /// Who sits on each track lane at the next start: the lane assignments,
    /// or in a race in heats the drivers of the next heat (in setup, the
    /// first).
    fn next_seats(&self) -> Vec<LaneEntry> {
        match &self.heat {
            Some(Heat::Meeting {
                meeting, entrants, ..
            }) => heat_lane_entries(meeting, entrants, meeting.current_heat()),
            _ => self.shown_lane_entries(None),
        }
    }

    /// The track lanes that must be ready before the next start, with whom
    /// each has: those with a driver and a ready button. A race without
    /// any driver asks every lane with a ready button, as every lane then
    /// races; a race in heats only its drivers. Empty while nothing is
    /// asked.
    fn ready_seats(&self) -> Vec<(usize, Seated)> {
        if !self.ready_asked() {
            return Vec::new();
        }
        let seats = self.next_seats();
        let lanes = 0..self.track.lanes.len();
        let entry = |lane: usize| seats.get(lane).cloned().unwrap_or_default();
        let mut driven: Vec<usize> = lanes
            .clone()
            .filter(|&lane| entry(lane).driver.is_some())
            .collect();
        if driven.is_empty() && self.heat.is_none() && self.profile().meeting.is_none() {
            driven = lanes.collect();
        }
        driven
            .into_iter()
            .filter(|&lane| self.track.has_ready_button(lane))
            .map(|lane| (lane, Seated::of(&entry(lane))))
            .collect()
    }

    /// Whether `lane` with `seated` on it was said to be ready.
    fn is_ready(&self, lane: usize, seated: &Seated) -> bool {
        self.ready
            .get(lane)
            .is_some_and(|ready| ready.as_ref() == Some(seated))
    }

    /// The lanes that must be ready and are not, in lane order.
    fn waiting_lanes(&self) -> Vec<usize> {
        self.ready_seats()
            .into_iter()
            .filter(|(lane, seated)| !self.is_ready(*lane, seated))
            .map(|(lane, _)| lane)
            .collect()
    }

    /// The lanes that keep the start buttons from starting, as the race
    /// profile starts only once everyone is ready: empty if it does not,
    /// or if they are.
    pub(super) fn not_ready_lanes(&self) -> Vec<usize> {
        if !self.profile().start_when_ready {
            return Vec::new();
        }
        self.waiting_lanes()
    }

    /// Who is ready, for the browsers; `None` while nothing is asked.
    pub(super) fn ready_dto(&self) -> Option<ReadyDto> {
        let seats = self.ready_seats();
        if seats.is_empty() {
            return None;
        }
        Some(ReadyDto {
            lanes: seats.iter().map(|(lane, _)| *lane).collect(),
            ready: seats
                .iter()
                .filter(|(lane, seated)| self.is_ready(*lane, seated))
                .map(|(lane, _)| *lane)
                .collect(),
            required: self.profile().start_when_ready,
        })
    }

    /// Marks `lane` ready (or waiting again) as it is seated now, and
    /// announces when that made everyone ready. `false` if the lane is not
    /// asked.
    fn mark_ready(&mut self, lane: usize, ready: bool) -> bool {
        let seats = self.ready_seats();
        let Some((_, seated)) = seats.iter().find(|(asked, _)| *asked == lane) else {
            return false;
        };
        let before = self.waiting_lanes();
        if self.ready.len() <= lane {
            self.ready.resize(lane + 1, None);
        }
        self.ready[lane] = ready.then(|| seated.clone());
        if !before.is_empty() && self.waiting_lanes().is_empty() {
            self.say_now(AnnouncementDto::AllReady);
        }
        true
    }

    /// The ready button of `lane` was pressed: the lane is ready, or, if it
    /// was, waits again. Ignored while nothing is asked of the lane.
    pub(super) fn ready_pressed(&mut self, lane: usize) {
        let seats = self.ready_seats();
        let ready = seats
            .iter()
            .find(|(asked, _)| *asked == lane)
            .is_some_and(|(_, seated)| self.is_ready(lane, seated));
        if !self.mark_ready(lane, !ready) {
            tracing::debug!("ready button of lane {} pressed: not asked now", lane + 1);
        }
    }

    /// Race control marks `lane` (from 0) ready, or waiting again. Only
    /// while the lane is asked: before a race or a heat, with a driver and
    /// a ready button.
    pub fn set_ready(&mut self, lane: usize, ready: bool) -> Result<(), SessionError> {
        if lane >= self.track.lanes.len() {
            return Err(SessionError::UnknownLane);
        }
        let entry = self.next_seats().get(lane).cloned().unwrap_or_default();
        if !self.mark_ready(lane, ready) {
            return Err(SessionError::NotAllowed);
        }
        self.concerns(Concern {
            lane: Some(lane + 1),
            driver: entry
                .driver
                .filter(|_| entry.team.is_none())
                .map(|driver| driver.name),
            team: entry.team.map(|team| team.name),
            ..Concern::default()
        });
        Ok(())
    }

    /// Checks race control's start against the race profile's rule that a
    /// race or heat starts only once everyone is ready: refused while some
    /// lane is not, unless race control starts `anyway`, which the log of
    /// commands keeps with the lanes not ready.
    pub fn check_ready(&mut self, anyway: bool) -> Result<(), SessionError> {
        let waiting = self.not_ready_lanes();
        if waiting.is_empty() {
            return Ok(());
        }
        if !anyway {
            return Err(SessionError::NotReady);
        }
        self.concerns(Concern {
            not_ready: waiting.iter().map(|lane| lane + 1).collect(),
            ..Concern::default()
        });
        Ok(())
    }

    /// The setup changed who may sit where at the next start: a lane no
    /// longer seated as when it became ready waits again, and stays waiting
    /// if the change is undone, until it is said to be ready anew.
    pub(super) fn seats_changed(&mut self) {
        self.keep_qualifying_draw();
        let seats = self.next_seats();
        for (lane, ready) in self.ready.iter_mut().enumerate() {
            let now = Seated::of(&seats.get(lane).cloned().unwrap_or_default());
            if ready.as_ref().is_some_and(|seated| *seated != now) {
                *ready = None;
            }
        }
    }

    /// Everyone waits again: a run or heat begins.
    pub(super) fn forget_ready(&mut self) {
        self.ready.clear();
    }
}
