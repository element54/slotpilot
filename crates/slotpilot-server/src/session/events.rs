//! Events from the track: passes, timing points, sector times and
//! bouncing sensors.

use super::*;

impl Session {
    /// Applies an event from the track's main device; its time is on the
    /// controller clock.
    #[cfg(test)]
    pub fn track_event(&mut self, event: TrackEvent) {
        let main = self.track.main_device().id;
        self.device_event(&main, event);
    }

    /// Applies an event that device `device` of the track reported; its
    /// time is on the main device's clock.
    pub fn device_event(&mut self, device: &DeviceId, event: TrackEvent) {
        let device = *device;
        if let TrackEvent::Chaos { lanes, .. } = event {
            if let Some(lanes) = self.known_lanes(lanes) {
                self.chaos_button(lanes, device);
            }
            return;
        }
        if let TrackEvent::ChaosSwitch { lanes, on, .. } = event {
            if let Some(lanes) = self.known_lanes(lanes) {
                self.chaos_switch(device, lanes, on);
            }
            return;
        }
        // E.g. a pace car on a digital system, or a lane wired but left
        // out of the track profile.
        if event
            .lane()
            .is_some_and(|lane| lane >= self.track.lanes.len())
        {
            return;
        }
        let event = match event {
            // The app starts by button, through race control's commands,
            // and follows a controller's keys likewise.
            TrackEvent::StartButton { .. } | TrackEvent::Key { .. } => return,
            TrackEvent::Ready { lane, .. } => return self.ready_pressed(lane),
            TrackEvent::StartLights { red, at } => return self.controller_lights(red, at),
            TrackEvent::LightsOut { at } => return self.controller_lights_out(at),
            TrackEvent::FalseStart { lane, at } => return self.controller_false_start(lane, at),
            TrackEvent::FuelMode { mode, pit_lane, .. } => {
                return self.control_unit_mode(mode, pit_lane);
            }
            TrackEvent::Fuel { lane, level, .. } => return self.control_unit_fuel(lane, level),
            // The Control Unit's pit lane is the run's refuel point, if
            // the run stops there: entering and leaving it as a refuel
            // sensor's.
            TrackEvent::PitLane { lane, in_pit, at } => {
                self.control_unit_pit(lane, in_pit);
                if self.run.is_none() || !self.stops_in_pit_lane() {
                    return;
                }
                if in_pit {
                    TrackEvent::RefuelEnter { lane, at }
                } else {
                    TrackEvent::RefuelExit { lane, at }
                }
            }
            event => event,
        };
        let event = match event {
            TrackEvent::Pass { lane, at } => TrackEvent::Pass {
                lane,
                at: self.shifted(at),
            },
            TrackEvent::Leave { lane, at } => TrackEvent::Leave {
                lane,
                at: self.shifted(at),
            },
            TrackEvent::Sector { lane, sector, at } => TrackEvent::Sector {
                lane,
                sector,
                at: self.shifted(at),
            },
            TrackEvent::SpeedTrap { lane, entered, at } => TrackEvent::SpeedTrap {
                lane,
                entered: self.shifted(entered),
                at: self.shifted(at),
            },
            TrackEvent::RefuelEnter { lane, at } => TrackEvent::RefuelEnter {
                lane,
                at: self.shifted(at),
            },
            TrackEvent::RefuelExit { lane, at } => TrackEvent::RefuelExit {
                lane,
                at: self.shifted(at),
            },
            TrackEvent::Chaos { .. }
            | TrackEvent::ChaosSwitch { .. }
            | TrackEvent::StartButton { .. }
            | TrackEvent::Ready { .. }
            | TrackEvent::StartLights { .. }
            | TrackEvent::LightsOut { .. }
            | TrackEvent::FalseStart { .. }
            | TrackEvent::Key { .. }
            | TrackEvent::FuelMode { .. }
            | TrackEvent::Fuel { .. }
            | TrackEvent::PitLane { .. } => return,
        };
        let at = event.at();
        self.advance(at);
        let free = self.drives_free();
        if let TrackEvent::Pass { lane, at } = event {
            self.false_start(lane, at);
        }
        self.check_power(at, false);
        if free {
            self.free_event(event, device);
        }
        if self.heat.is_some() {
            let device = Some(device);
            self.journal(match event {
                TrackEvent::Pass { lane, at } => JournalEntry::Pass {
                    lane,
                    at_ms: at.as_millis(),
                    device,
                },
                TrackEvent::Leave { lane, at } => JournalEntry::Leave {
                    lane,
                    at_ms: at.as_millis(),
                    device,
                },
                TrackEvent::Sector { lane, sector, at } => JournalEntry::Sector {
                    lane,
                    sector,
                    at_ms: at.as_millis(),
                    device,
                },
                TrackEvent::SpeedTrap { lane, entered, at } => JournalEntry::SpeedTrap {
                    lane,
                    entered_ms: entered.as_millis(),
                    at_ms: at.as_millis(),
                    device,
                },
                TrackEvent::RefuelEnter { lane, at } => JournalEntry::RefuelEnter {
                    lane,
                    at_ms: at.as_millis(),
                    device,
                },
                TrackEvent::RefuelExit { lane, at } => JournalEntry::RefuelExit {
                    lane,
                    at_ms: at.as_millis(),
                    device,
                },
                TrackEvent::Chaos { .. }
                | TrackEvent::ChaosSwitch { .. }
                | TrackEvent::StartButton { .. }
                | TrackEvent::Ready { .. }
                | TrackEvent::StartLights { .. }
                | TrackEvent::LightsOut { .. }
                | TrackEvent::FalseStart { .. }
                | TrackEvent::Key { .. }
                | TrackEvent::FuelMode { .. }
                | TrackEvent::Fuel { .. }
                | TrackEvent::PitLane { .. } => return,
            });
        }
        self.apply_event(event, Some(device));
    }

    /// Those of a chaos input's `lanes` that the track profile has; `None`
    /// if it has none of them, so that the input is ignored.
    fn known_lanes(&self, lanes: Lanes) -> Option<Lanes> {
        let known = lanes.of_track(self.track.lanes.len());
        (lanes.is_empty() || !known.is_empty()).then_some(known)
    }

    /// Who drives on track lane `lane` in the run under way, for sector
    /// times and top speeds, and how many laps they have driven as timed:
    /// the lane, in practice the stint, in qualifying the participant.
    pub(super) fn driving(&self, lane: usize) -> Option<(lap_timing::Driver, usize)> {
        match self.heat.as_ref()? {
            Heat::Practice { practice, .. } => {
                let stint = practice.stint_on(lane)?;
                Some(((None, stint), practice.laps(lane).len()))
            }
            Heat::Race { race, .. } => Some(((None, lane), race.raw_laps(lane).len())),
            Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            } => {
                let participant = qualifying.participant_on(lane)?;
                let run = qualifying.current_run()?;
                let drive = Drive {
                    participant,
                    run,
                    lane,
                };
                let laps = qualifying.raw_laps_in(participant, run).len();
                Some((qualifiers.place(drive), laps))
            }
            Heat::Meeting { meeting, .. } => {
                let heat = meeting.current_heat()?;
                let seat = current_seats(meeting)
                    .iter()
                    .position(|seat| seat.lane == lane)?;
                let race = meeting.heat_race()?;
                Some(((Some(heat), lane), race.raw_laps(seat).len()))
            }
        }
    }

    /// A pass on track lane `lane` was rejected as too soon while
    /// `driving` (who, with their laps before it): logs the lane's sensor
    /// as bouncing when that makes too many, as the track profile says.
    fn watch_bounce(
        &mut self,
        lane: usize,
        driving: Option<(lap_timing::Driver, usize)>,
        moment: &Moment,
    ) {
        let Some((driver, laps)) = driving else {
            return;
        };
        if !self.profile().sensor_bounce_notice {
            return;
        }
        let rule = self.track.sensor_bounce;
        let watch = self
            .bounces
            .entry(driver)
            .or_insert_with(|| BounceWatch::new(rule));
        if watch.too_soon(laps) {
            self.log.sensor_bounce(lane, moment);
        }
    }

    /// The track lanes whose sensor bounces as race control is told.
    pub(super) fn bouncing_lanes(&self, state: RaceStatus) -> Vec<usize> {
        if state == RaceStatus::Setup || !self.profile().sensor_bounce_notice {
            return Vec::new();
        }
        (0..self.track.lanes.len())
            .filter(|&lane| {
                self.driving(lane).is_some_and(|(driver, laps)| {
                    self.bounces
                        .get(&driver)
                        .is_some_and(|watch| watch.bouncing(laps))
                })
            })
            .collect()
    }

    /// The standings row that race events name for `driver`, who drives on
    /// track lane `lane`: in qualifying the lane whose driver it is.
    pub(super) fn row_of_driver(&self, driver: lap_timing::Driver, lane: usize) -> usize {
        match &self.heat {
            Some(Heat::Practice { .. }) => lane,
            _ => driver.1,
        }
    }

    /// Logs sector times and speeds just measured on track lane `lane`,
    /// and announces the highest speed of the run (of the heat) when it
    /// beats an earlier one.
    fn measured(
        &mut self,
        lane: usize,
        driver: lap_timing::Driver,
        measured: Vec<Measured>,
        moment: &Moment,
    ) {
        self.measured_by(lane, driver, measured, None, moment);
    }

    /// Logs what was measured as [`Self::measured`] does; a speed as
    /// timed by `device`, which timed both sensors of its trap.
    fn measured_by(
        &mut self,
        lane: usize,
        driver: lap_timing::Driver,
        measured: Vec<Measured>,
        device: Option<ResultDevice>,
        moment: &Moment,
    ) {
        for measure in measured {
            match measure {
                Measured::Sector { lap, sector, time } => {
                    self.log.sector_time(lane, lap, sector, time, moment);
                }
                Measured::Speed { lap, mm_per_s } => {
                    self.log.speed(lane, lap, mm_per_s, device.clone(), moment);
                    if self.timing.beats_best_speed(driver.0, mm_per_s) {
                        let row = self.row_of_driver(driver, lane);
                        let car = self.entry_of_row(row).and_then(|entry| entry.car);
                        let scale = self.profile().scale.or(car.and_then(|car| car.scale));
                        self.say(
                            AnnouncementDto::TopSpeed {
                                lane: row,
                                speed_mm_s: mm_per_s,
                                scale,
                            },
                            moment.at,
                        );
                    }
                }
            }
        }
    }

    /// Applies an event from the track at its time on the race clock, as
    /// `device` reported it (`None` in journals written before passes
    /// named their device).
    pub(super) fn apply_event(&mut self, event: TrackEvent, device: Option<DeviceId>) {
        self.give_lane_greens(event.at());
        let device = device.and_then(|id| self.result_device(id));
        match event {
            TrackEvent::Pass { lane, at } => {
                let mut ended = None;
                let penalty = |moment: &Moment| moment.penalties.get(lane).copied();
                let before = self.heat.is_some().then(|| self.moment(at));
                let driving = self.driving(lane);
                let on_lane = self.on_lane(lane);
                let outcome = match &mut self.heat {
                    None => return,
                    Some(Heat::Practice { practice, .. }) => race_pass(practice.record(lane, at)),
                    Some(Heat::Qualifying { qualifying, .. }) => {
                        qualifying_pass(qualifying.record(lane, at))
                    }
                    Some(Heat::Race { race, .. }) => race_pass(race.record(lane, at)),
                    Some(Heat::Meeting {
                        meeting,
                        announcer,
                        entrants,
                    }) => {
                        let seats = current_seats(meeting);
                        let heat = meeting.current_heat();
                        let before = meeting.heat_race().cloned();
                        let outcome = meeting_pass(meeting.record(lane, at));
                        if let Some(mut last) = before
                            && meeting.heat_race().is_none()
                        {
                            // The pass ended the heat; let its announcer see
                            // the end on a copy of the race. Between heats
                            // and after the last, a pass ends nothing.
                            if let Some(seat) = seats.iter().position(|s| s.lane == lane) {
                                last.record(seat, at);
                            }
                            ended = Some((
                                heat_ended(Some(last), announcer.take(), at),
                                seats,
                                end_of_heat(meeting, entrants, heat),
                            ));
                        }
                        outcome
                    }
                };
                // Passes between qualifying runs or heats belong to none.
                if let Some(pass) = outcome {
                    let PassLog {
                        mut status,
                        lap,
                        off_pace,
                    } = pass;
                    let moment = self.moment(at);
                    // Without power a car on the line has stopped for good.
                    let rolls_out = self.heat.as_ref().is_some_and(|h| h.time_ran_out(at));
                    if status == PassStatus::Lap
                        && before.as_ref().and_then(penalty) < penalty(&moment)
                    {
                        status = PassStatus::Penalty;
                    }
                    self.log.passed(lane, status, lap, device.clone(), &moment);
                    let passed = Passed {
                        lane,
                        status,
                        time: lap,
                        off_pace,
                        device: device.as_ref(),
                        moment: &moment,
                    };
                    self.note_pass(&passed, on_lane);
                    if status == PassStatus::TooSoon {
                        self.watch_bounce(lane, driving, &moment);
                    }
                    if status == PassStatus::BeforeGreen {
                        self.early(lane, at);
                    }
                    if self.refuel_place(lane) == Some(RefuelPlace::StartFinish) {
                        self.log
                            .arrived(lane, RefuelPlace::StartFinish, device, &moment);
                    }
                    let drives_on = matches!(
                        status,
                        PassStatus::Started
                            | PassStatus::Lap
                            | PassStatus::Penalty
                            | PassStatus::TooSoon
                            | PassStatus::OutOfOrder
                            | PassStatus::EmptyTank
                    );
                    if !self.pits_apart(lane) && drives_on && !rolls_out {
                        self.pit_arrive(lane, at);
                    }
                    if !off_pace {
                        self.reacted(lane, at, &moment);
                    }
                    if let Some((driver, laps)) = driving {
                        let counted = !off_pace
                            && matches!(
                                status,
                                PassStatus::Lap | PassStatus::Finished | PassStatus::Penalty
                            );
                        // A lap off pace has no sectors and was not timed
                        // whole.
                        let starts = !matches!(
                            status,
                            PassStatus::TooSoon | PassStatus::OutOfOrder | PassStatus::BeforeGreen
                        );
                        let measured = self.timing.start_finish(
                            lane,
                            at,
                            driver,
                            counted.then_some(laps + 1),
                            starts,
                        );
                        self.measured(lane, driver, measured, &moment);
                    }
                }
                if let Some((events, seats, end)) = ended {
                    self.announce_heat(events, &seats, Some(end), at);
                }
                self.observe(at);
                self.check_track_record(at);
                self.check_power(at, false);
            }
            TrackEvent::Leave { lane, at } => {
                if !self.pits_apart(lane) {
                    self.pit_leave(lane, at);
                }
                match &mut self.heat {
                    Some(Heat::Practice { practice, .. }) => practice.leave(lane, at),
                    Some(Heat::Race { race, .. }) => race.leave(lane, at),
                    Some(Heat::Meeting { meeting, .. }) => meeting.leave(lane, at),
                    _ => return,
                }
                self.observe(at);
                if self.refuel_place(lane) == Some(RefuelPlace::StartFinish) {
                    let moment = self.moment(at);
                    self.log
                        .departed(lane, RefuelPlace::StartFinish, device, &moment);
                }
            }
            TrackEvent::Sector { lane, sector, at } => {
                // Passes between qualifying runs or heats belong to none,
                // nor those after the time ran out for the metre lap; one
                // from before it that is reported late does.
                if self.heat.as_ref().is_none_or(|heat| {
                    heat.status() == RaceStatus::BetweenRuns || heat.time_ran_out(at)
                }) {
                    return;
                }
                let moment = self.moment(at);
                // Reported late by its device, after a later pass.
                let behind = self.timing.is_behind(lane, at);
                let ignored = behind.then_some(PassStatus::OutOfOrder);
                self.log.sector(lane, sector, ignored, device, &moment);
                if behind {
                    return;
                }
                self.reacted(lane, at, &moment);
                if let Some((driver, laps)) = self.driving(lane) {
                    let measured = self.timing.timing_point(lane, sector, at, driver, laps + 1);
                    self.measured(lane, driver, measured, &moment);
                }
            }
            TrackEvent::SpeedTrap { lane, entered, at } => {
                if self.heat.as_ref().is_none_or(|heat| !heat.counts_at(at)) {
                    return;
                }
                if let Some((driver, laps)) = self.driving(lane) {
                    let moment = self.moment(at);
                    let measured = self.timing.speed_trap(lane, entered, at, driver, laps + 1);
                    let measured = measured.into_iter().collect();
                    self.measured_by(lane, driver, measured, device, &moment);
                }
            }
            TrackEvent::RefuelEnter { lane, at } | TrackEvent::RefuelExit { lane, at } => {
                let Some(place) = self
                    .refuel_place(lane)
                    .filter(|place| *place != RefuelPlace::StartFinish)
                else {
                    return;
                };
                let entered = matches!(event, TrackEvent::RefuelEnter { .. });
                if entered && !self.lane_done(lane) {
                    self.pit_arrive(lane, at);
                } else if !entered {
                    self.pit_leave(lane, at);
                }
                match &mut self.heat {
                    Some(Heat::Practice { practice, .. }) if entered => {
                        practice.enter_refuel_point(lane, at);
                    }
                    Some(Heat::Practice { practice, .. }) => practice.leave_refuel_point(lane, at),
                    Some(Heat::Race { race, .. }) if entered => race.enter_refuel_point(lane, at),
                    Some(Heat::Race { race, .. }) => race.leave_refuel_point(lane, at),
                    Some(Heat::Meeting { meeting, .. }) if entered => {
                        meeting.enter_refuel_point(lane, at);
                    }
                    Some(Heat::Meeting { meeting, .. }) => meeting.leave_refuel_point(lane, at),
                    _ => return,
                }
                self.observe(at);
                let moment = self.moment(at);
                if entered {
                    self.log.arrived(lane, place, device, &moment);
                } else {
                    self.log.departed(lane, place, device, &moment);
                }
            }
            // Handled before, as a command.
            TrackEvent::Chaos { .. }
            | TrackEvent::ChaosSwitch { .. }
            | TrackEvent::StartButton { .. }
            | TrackEvent::Ready { .. }
            | TrackEvent::StartLights { .. }
            | TrackEvent::LightsOut { .. }
            | TrackEvent::FalseStart { .. }
            | TrackEvent::Key { .. }
            | TrackEvent::FuelMode { .. }
            | TrackEvent::Fuel { .. }
            | TrackEvent::PitLane { .. } => {}
        }
    }
}

/// What became of a pass.
struct PassLog {
    status: PassStatus,
    /// The lap time it counted.
    lap: Option<Duration>,
    /// It counted a lap whose time says nothing about the driving.
    off_pace: bool,
}

impl PassLog {
    fn new(status: PassStatus, lap: Option<Duration>) -> Self {
        Self {
            status,
            lap,
            off_pace: false,
        }
    }

    fn off_pace(lap: Duration) -> Self {
        Self {
            off_pace: true,
            ..Self::new(PassStatus::Lap, Some(lap))
        }
    }
}

fn race_pass(pass: RacePass) -> Option<PassLog> {
    Some(match pass {
        RacePass::Started => PassLog::new(PassStatus::Started, None),
        RacePass::Lap(lap) => PassLog::new(PassStatus::Lap, Some(lap)),
        RacePass::LapOffPace(lap) => PassLog::off_pace(lap),
        RacePass::Finished(lap) => PassLog::new(PassStatus::Finished, Some(lap)),
        RacePass::Rejected(why) => PassLog::new(
            match why {
                RaceRejection::Lane(why) => lane_rejection(why),
                RaceRejection::AlreadyFinished => PassStatus::AfterFinish,
                RaceRejection::Paused => PassStatus::Paused,
                RaceRejection::Over => PassStatus::Over,
                RaceRejection::UnknownLane => PassStatus::NotInRun,
                RaceRejection::EmptyTank => PassStatus::EmptyTank,
                RaceRejection::Disqualified => PassStatus::Disqualified,
                RaceRejection::WornTires => PassStatus::WornTires,
                RaceRejection::KnockedOut => PassStatus::KnockedOut,
                RaceRejection::BeforeGreen => PassStatus::BeforeGreen,
            },
            None,
        ),
    })
}

/// `None` between qualifying runs.
fn qualifying_pass(pass: QualifyingPass) -> Option<PassLog> {
    Some(match pass {
        QualifyingPass::Started => PassLog::new(PassStatus::Started, None),
        QualifyingPass::Lap(lap) => PassLog::new(PassStatus::Lap, Some(lap)),
        QualifyingPass::Finished(lap) => PassLog::new(PassStatus::Finished, Some(lap)),
        QualifyingPass::Rejected(why) => PassLog::new(
            match why {
                QualifyingRejection::Lane(why) => lane_rejection(why),
                QualifyingRejection::AlreadyFinished => PassStatus::AfterFinish,
                QualifyingRejection::Paused => PassStatus::Paused,
                QualifyingRejection::NoRun => return None,
                QualifyingRejection::LaneNotInRun => PassStatus::NotInRun,
                QualifyingRejection::Over => PassStatus::Over,
                QualifyingRejection::Disqualified => PassStatus::Disqualified,
            },
            None,
        ),
    })
}

/// `None` between heats.
fn meeting_pass(pass: MeetingPass) -> Option<PassLog> {
    Some(match pass {
        MeetingPass::Started => PassLog::new(PassStatus::Started, None),
        MeetingPass::Lap(lap) => PassLog::new(PassStatus::Lap, Some(lap)),
        MeetingPass::LapOffPace(lap) => PassLog::off_pace(lap),
        MeetingPass::Finished(lap) => PassLog::new(PassStatus::Finished, Some(lap)),
        MeetingPass::Rejected(why) => PassLog::new(
            match why {
                MeetingRejection::Lane(why) => lane_rejection(why),
                MeetingRejection::AlreadyFinished => PassStatus::AfterFinish,
                MeetingRejection::Paused => PassStatus::Paused,
                MeetingRejection::NoHeat => return None,
                MeetingRejection::LaneNotInHeat => PassStatus::NotInRun,
                MeetingRejection::Over => PassStatus::Over,
                MeetingRejection::EmptyTank => PassStatus::EmptyTank,
                MeetingRejection::Disqualified => PassStatus::Disqualified,
                MeetingRejection::WornTires => PassStatus::WornTires,
                MeetingRejection::KnockedOut => PassStatus::KnockedOut,
            },
            None,
        ),
    })
}

fn lane_rejection(why: Rejection) -> PassStatus {
    match why {
        Rejection::TooSoon => PassStatus::TooSoon,
        Rejection::OutOfOrder => PassStatus::OutOfOrder,
    }
}
