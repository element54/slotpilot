//! Races in heats (tournament brackets among them) and knock-out
//! races.

use super::*;

impl Session {
    /// Where the knock-out race (a race, or the knock-out final of a race
    /// in heats under way) stands at `now`, also once it is over; before
    /// the start of a knock-out race as it will begin. `None` in any other
    /// run.
    pub(super) fn knockout_dto(&self, now: Timestamp) -> Option<KnockoutDto> {
        let race = match &self.heat {
            Some(Heat::Race { race, .. }) => race,
            Some(Heat::Meeting { meeting, .. }) => meeting.heat_race()?,
            Some(_) => return None,
            None => return self.coming_knockout_dto(),
        };
        let rules = race.rules().knockout?;
        let state = race.knockout_state(now)?;
        let (laps_left, in_ms) = match state.due {
            KnockoutDue::Laps(laps) => (Some(laps), None),
            KnockoutDue::Time(time) => (None, Some(saturating_millis(time))),
        };
        Some(KnockoutDto {
            every: knockout_every(rules.every),
            section: state.section,
            remaining: state.remaining,
            laps_left,
            in_ms,
        })
    }

    /// The knock-out race chosen in setup as it will begin: everyone with
    /// a driver in, the first section whole.
    fn coming_knockout_dto(&self) -> Option<KnockoutDto> {
        let profile = self.profile();
        if self.kind != SessionKind::Race || profile.meeting.is_some() {
            return None;
        }
        let every = profile.rules.knockout?.every;
        let (laps_left, in_ms) = match every {
            KnockoutInterval::Laps(laps) => (Some(laps), None),
            KnockoutInterval::Time(time) => (None, Some(saturating_millis(time))),
        };
        Some(KnockoutDto {
            every: knockout_every(every),
            section: 1,
            remaining: (0..self.track.lanes.len())
                .filter(|&lane| {
                    self.lane_entries
                        .get(lane)
                        .is_some_and(|entry| entry.driver.is_some())
                })
                .count(),
            laps_left,
            in_ms,
        })
    }

    /// Remembers that the heat `index` of the run begins now.
    fn heat_begins(&mut self, index: Option<usize>) {
        let utc = self.utc();
        if let (Some(run), Some(index)) = (&mut self.run, index) {
            run.heat_started.push((index, utc));
        }
        if let Some(previous) = self.crews_heat.take() {
            self.past_crews
                .insert(previous, std::mem::take(&mut self.crews));
        }
        self.crews.reset();
        self.crews_heat = index;
        self.called_up = index;
    }

    /// Between heats, the start lights count down to the next one: its
    /// drivers show from now on.
    pub(super) fn call_up_next_heat(&mut self) {
        if let Some(Heat::Meeting { meeting, .. }) = &self.heat
            && meeting.state() == MeetingState::BetweenHeats
        {
            self.called_up = meeting.current_heat();
        }
        if let Some((qualifying, qualifiers)) = self.heat.as_ref().and_then(Heat::qualifying)
            && qualifiers.by_run()
            && qualifying.state() == QualifyingState::BetweenRuns
        {
            self.called_up = qualifying.current_run();
        }
    }

    /// The heat of a race in heats the browsers see: the one under way, or
    /// the next one once it was called up, else the last one driven, so
    /// that its result can be read; likewise the run of a qualifying by
    /// run. `None` in any other run.
    pub(super) fn heat_on_show(&self) -> Option<usize> {
        let current = match &self.heat {
            Some(Heat::Meeting { meeting, .. }) => meeting.current_heat(),
            Some(Heat::Qualifying { qualifying, .. }) => qualifying.current_run(),
            _ => None,
        };
        let latest = self.heat_logged()?;
        let called_up = self.called_up.filter(|_| current == self.called_up);
        Some(called_up.unwrap_or(latest))
    }

    /// The heat [`latest_heat`] of a race in heats, or the run
    /// [`latest_run`] of a qualifying by run; `None` in any other run.
    pub(super) fn heat_logged(&self) -> Option<usize> {
        match &self.heat {
            Some(Heat::Meeting { meeting, .. }) => latest_heat(meeting),
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) if qualifiers.by_run() => latest_run(qualifying),
            _ => None,
        }
    }

    /// Queues the events of a heat. A heat's race being over is not the
    /// end of the race: `end`, if given, replaces it with the end of the
    /// heat or of the whole race.
    pub(super) fn announce_heat(
        &mut self,
        mut events: Vec<Announcement>,
        seats: &[Seat],
        end: Option<AnnouncementDto>,
        at: Timestamp,
    ) {
        events.retain(|event| !matches!(event, Announcement::RaceOver { .. }));
        self.announce(events, seats, at);
        self.announcements.extend(end);
    }

    /// The heat of a race in heats under way, with its seats.
    pub(super) fn heat_under_way(&self) -> Option<(usize, Vec<Seat>)> {
        let Some(Heat::Meeting { meeting, .. }) = &self.heat else {
            return None;
        };
        meeting.heat_race()?;
        Some((meeting.current_heat()?, current_seats(meeting)))
    }

    /// Announces the end of heat `driving`, as [`Self::heat_under_way`]
    /// gave it, if a penalty or correction at `at` just ended it: e.g. the
    /// last driver still racing was disqualified.
    pub(super) fn announce_end_of(&mut self, driving: Option<(usize, Vec<Seat>)>, at: Timestamp) {
        let Some((heat, seats)) = driving else {
            return;
        };
        let Some(Heat::Meeting {
            meeting,
            entrants,
            announcer,
        }) = &mut self.heat
        else {
            return;
        };
        if meeting.heat_race().is_some() {
            return;
        }
        let last = meeting.heat_race_of(heat).cloned();
        let events = heat_ended(last, announcer.take(), at);
        let end = end_of_heat(meeting, entrants, Some(heat));
        self.announce_heat(events, &seats, Some(end), at);
    }

    /// Applies a race control command to the race in heats under way.
    pub(super) fn meeting_command(
        &mut self,
        command: Command,
        now: Timestamp,
    ) -> Result<(), SessionError> {
        let Some(Heat::Meeting {
            meeting,
            entrants,
            announcer,
        }) = &mut self.heat
        else {
            return Err(SessionError::NotAllowed);
        };
        let seats = current_seats(meeting);
        // How the end of a heat or of the whole race is announced.
        let mut end = None;
        let events = match command {
            Command::Restart => {
                self.restart();
                return Ok(());
            }
            Command::Discard => {
                let events = announcer.take().map(Announcer::discard);
                self.forget_run(true);
                self.heat = None;
                events.unwrap_or_default()
            }
            Command::Start => {
                // `seats` are those of the heat that starts now.
                meeting.start_heat(now).map_err(refused)?;
                let heat = meeting.current_heat();
                let race = meeting.heat_race().ok_or(SessionError::NotAllowed)?;
                let (heat_announcer, events) = Announcer::start(race);
                *announcer = Some(heat_announcer);
                self.heat_begins(heat);
                events
            }
            Command::Pause => {
                meeting.pause(now).map_err(refused)?;
                return Ok(());
            }
            Command::Resume => {
                let heat = meeting.current_heat();
                meeting.resume(now).map_err(refused)?;
                if meeting.heat_race().is_some() {
                    return Ok(());
                }
                // A knock-out due in the pause ended a knock-out final.
                let last = heat.and_then(|heat| meeting.heat_race_of(heat).cloned());
                let events = heat_ended(last, announcer.take(), now);
                end = Some(end_of_heat(meeting, entrants, heat));
                events
            }
            Command::EndRun => {
                let last = meeting.heat_race().cloned();
                let heat = meeting.current_heat();
                meeting.end_heat(now).map_err(refused)?;
                if meeting.heat_race().is_some() {
                    // It waits for its metre laps, as after its time.
                    return Ok(());
                }
                let events = heat_ended(last, announcer.take(), now);
                end = Some(end_of_heat(meeting, entrants, heat));
                events
            }
            Command::End => {
                let last = meeting.heat_race().cloned();
                let heat = meeting.current_heat();
                match &self.end_metre_laps {
                    Some(given) => {
                        let marks = metre_laps_of(entrants, given);
                        meeting.end_with_metre_laps(&marks, now).map_err(refused)?;
                    }
                    None => meeting.end(now).map_err(refused)?,
                }
                let events = heat_ended(last, announcer.take(), now);
                end = Some(end_of_heat(meeting, entrants, heat));
                events
            }
            Command::Weather { rain } => {
                meeting.call_weather(rain, now).map_err(refused)?;
                return Ok(());
            }
            Command::DiscardHeat => {
                let heat = meeting.current_heat();
                meeting.discard_heat().map_err(refused)?;
                announcer.take();
                end = heat.map(|heat| AnnouncementDto::HeatDiscarded { heat: heat + 1 });
                Vec::new()
            }
            Command::BackToSetup => return Err(SessionError::NotAllowed),
        };
        self.announce_heat(events, &seats, end, now);
        Ok(())
    }

    /// Begins a race in heats for `entrants` in start order, with the first
    /// heat under way from `now`.
    pub(super) fn begin_meeting(
        &mut self,
        entrants: Vec<EntrantDto>,
        now: Timestamp,
        restart: bool,
    ) -> Result<Heat, SessionError> {
        if entrants.is_empty() {
            return Err(SessionError::NoEntrants);
        }
        let mut meeting = self.plan_meeting(entrants.len())?;
        meeting.start_heat(now).map_err(refused)?;
        self.heat_begins(meeting.current_heat());
        let race = meeting.heat_race().ok_or(SessionError::NotAllowed)?;
        let (announcer, events) = if restart {
            Announcer::restart(race)
        } else {
            Announcer::start(race)
        };
        self.announce(events, &current_seats(&meeting), now);
        Ok(Heat::Meeting {
            meeting: Box::new(meeting),
            entrants,
            announcer: Some(announcer),
        })
    }

    /// A race in heats by the chosen profiles for `count` drivers, none
    /// started yet.
    pub(super) fn plan_meeting(&self, count: usize) -> Result<Meeting, SessionError> {
        let mut rules = self
            .race_profile
            .meeting_rules()
            .ok_or(SessionError::NotAllowed)?;
        (rules.race.tires, rules.race.rain) = self.simulation(rules.race.tires, rules.race.rain);
        if self.fuel_from_control_unit() {
            rules.race.fuel = None;
        }
        let lanes = (0..self.track.lanes.len()).collect();
        let participants = (0..count).map(|i| ParticipantId(i as u32)).collect();
        let mut meeting =
            Meeting::new(self.track_settings(), rules, lanes, participants).map_err(refused)?;
        if self.rules_version < 5 {
            // Begun when laps added by hand counted at the last pass.
            meeting.rank_added_laps_by_last_pass();
        }
        if self.rules_version < 9 {
            // Begun when no car rolling out completed a lap.
            meeting.stop_dead_at_its_time();
        }
        if self.rules_version < 10 {
            // Begun when every heat had metre laps of its own.
            meeting.add_up_metre_laps();
        }
        if self.rules_version < 12 {
            // Begun when a heat ended early never asked for metre laps.
            meeting.end_heats_without_metre_laps();
        }
        Ok(meeting)
    }
}

/// `given` by participant; `entrants` are in their order.
fn metre_laps_of(
    entrants: &[EntrantDto],
    given: &[DriverMetreLapDto],
) -> Vec<(ParticipantId, u32)> {
    let participant = |driver| {
        let at = entrants.iter().position(|e| e.driver.id == driver)?;
        Some(ParticipantId(at as u32))
    };
    given
        .iter()
        .filter_map(|lap| Some((participant(lap.driver?)?, lap.marks)))
        .collect()
}

/// The seats of the heat under way or next to start; empty once the race
/// is over.
pub(super) fn current_seats(meeting: &Meeting) -> Vec<Seat> {
    meeting
        .current_heat()
        .and_then(|index| meeting.heats().get(index))
        .map(|heat| heat.seats.clone())
        .unwrap_or_default()
}

/// How the end of `heat` (an index; `None`: no heat was under way) is
/// announced: the end of the whole race with its overall winner once
/// `meeting` is over, else the end of that heat.
pub(super) fn end_of_heat(
    meeting: &Meeting,
    entrants: &[EntrantDto],
    heat: Option<usize>,
) -> AnnouncementDto {
    match heat {
        Some(heat) if !meeting.is_over() => AnnouncementDto::HeatOver { heat: heat + 1 },
        _ => AnnouncementDto::MeetingOver {
            winner: meeting
                .standings()
                .first()
                .and_then(|s| entrants.get(s.participant.0 as usize))
                .map(|entrant| entrant.driver.clone()),
        },
    }
}

/// What `announcer` has to say about the end of a heat, seen on `last`, a
/// copy of the heat's race that is ended at `at` if it is not over yet.
pub(super) fn heat_ended(
    last: Option<Race>,
    announcer: Option<Announcer>,
    at: Timestamp,
) -> Vec<Announcement> {
    let (Some(mut race), Some(mut announcer)) = (last, announcer) else {
        return Vec::new();
    };
    if !race.is_over() {
        let _ = race.end(at);
    }
    announcer.observe(&race, at)
}

/// The heat that what happens now belongs to: the one under way, else the
/// last one driven, else the next one. The log, penalties of the race
/// profile and the run's result go by it; what the browsers show may be a
/// heat further, see [`Session::heat_on_show`].
pub(super) fn latest_heat(meeting: &Meeting) -> Option<usize> {
    if matches!(
        meeting.state(),
        MeetingState::Running | MeetingState::Paused | MeetingState::TimeUp
    ) {
        return meeting.current_heat();
    }
    (0..meeting.heats().len())
        .rev()
        .find(|&index| meeting.heat_driven(index))
        .or(meeting.current_heat())
}

/// The track lanes with the drivers of heat `heat`.
pub(super) fn heat_lane_entries(
    meeting: &Meeting,
    entrants: &[EntrantDto],
    heat: Option<usize>,
) -> Vec<LaneEntry> {
    let mut lanes = Vec::new();
    let Some(heat) = heat.and_then(|index| meeting.heats().get(index)) else {
        return lanes;
    };
    for seat in &heat.seats {
        let Some(entrant) = entrants.get(seat.participant.0 as usize) else {
            continue;
        };
        if lanes.len() <= seat.lane {
            lanes.resize(seat.lane + 1, LaneEntry::default());
        }
        lanes[seat.lane] = LaneEntry {
            driver: Some(entrant.driver.clone()),
            car: entrant.car.clone(),
            team: entrant.team.clone(),
            drivers: entrant.drivers.clone(),
        };
    }
    lanes
}

/// `standing` with the laps on its track lane in the heat under way.
fn with_heat_laps(standing: StandingDto, meeting: &Meeting) -> StandingDto {
    let (Some(race), Some(index)) = (meeting.heat_race(), meeting.current_heat()) else {
        return standing;
    };
    let seats = &meeting.heats()[index].seats;
    match seats.iter().position(|seat| seat.lane == standing.lane) {
        Some(seat) => with_race_laps(standing, race, seat),
        None => standing,
    }
}

/// The standings of heat `heat`, by track lane: live while a heat runs,
/// else its result, or nothing driven yet for the next heat.
pub(super) fn shown_standings(
    meeting: &Meeting,
    heat: Option<usize>,
    timing: &LapTiming,
    now: Timestamp,
) -> Vec<StandingDto> {
    if matches!(
        meeting.state(),
        MeetingState::Running | MeetingState::Paused | MeetingState::TimeUp
    ) {
        let current = meeting.current_heat();
        return meeting
            .heat_standings()
            .iter()
            .map(|heat| {
                let lane = heat.standing.lane;
                let standing = with_heat_laps(standing_dto(&heat.standing), meeting);
                let standing = with_race_lap_clock(
                    standing,
                    timing,
                    ((current, lane), lane),
                    meeting.lap_under_way(lane, now),
                    now,
                );
                let standing = with_stand(standing, meeting.stop_and_go_stand(lane, now));
                let standing = with_tires(standing, meeting.tires(lane, now));
                with_fuel(standing, meeting.fuel(lane, now))
            })
            .collect();
    }
    let Some(index) = heat else {
        return Vec::new();
    };
    let mut results: Vec<_> = meeting
        .heat_results(index)
        .unwrap_or_default()
        .iter()
        .enumerate()
        .collect();
    // A consistency race and a knock-out final place by their race's
    // standings.
    let ranked = ranked_standings(meeting, index);
    results.sort_by_key(|(seat, result)| {
        (
            result.disqualified,
            ranked.iter().position(|standing| standing.lane == *seat),
            Reverse(result.laps),
            Reverse(result.metre_lap.unwrap_or(0)),
            result.last_lap_completed,
            *seat,
        )
    });
    // Whoever waits for the start sees the tank they will start with, and
    // the tires if they take them along.
    let next = meeting.current_heat() == Some(index);
    let carries_tires = meeting
        .rules()
        .race
        .tires
        .as_ref()
        .is_some_and(|tires| tires.carry_between_heats);
    results
        .into_iter()
        .map(|(seat, result)| {
            let ranked = ranked
                .iter()
                .find(|standing| standing.lane == seat)
                .map(standing_dto);
            let standing = StandingDto {
                consistency: ranked.as_ref().and_then(|ranked| ranked.consistency),
                knocked_out: ranked.as_ref().and_then(|ranked| ranked.knocked_out),
                laps: result.laps,
                last_lap_ms: result.last_lap.map(saturating_millis),
                best_lap_ms: result.best_lap.map(saturating_millis),
                finished: result.finished,
                penalty_ms: saturating_millis(result.penalty),
                laps_deducted: result.laps_deducted,
                disqualified: result.disqualified,
                metre_lap: result.metre_lap,
                ..empty_standing(result.lane)
            };
            let fuel = meeting.fuel_at_start(index, result.lane);
            let tires = meeting.tires_at_start(index, result.lane);
            let standing = with_tires(standing, tires.filter(|_| next && carries_tires));
            with_fuel(
                with_laps(standing, &result.lap_times, &result.laps_off_pace),
                fuel.filter(|_| next),
            )
        })
        .collect()
}

/// The standings of heat `heat`'s race, seats by their places, if it is a
/// consistency race or a knock-out final, which place by their own order;
/// empty for any other.
fn ranked_standings(meeting: &Meeting, heat: usize) -> Vec<Standing> {
    meeting
        .heat_race_of(heat)
        .filter(|race| {
            race.rules().ranking == Ranking::Consistency || race.rules().knockout.is_some()
        })
        .map_or_else(Vec::new, Race::standings)
}
