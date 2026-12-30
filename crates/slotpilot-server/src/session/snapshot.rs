//! The race as the browsers see it: the snapshot, the status, the
//! podium and the race in heats.

use super::*;

impl Session {
    /// The race as the browsers see it, at the controller's current time.
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot_of(self.heat_on_show(), self.now())
    }

    /// The race at `now` on the race clock as the log, the race profile's
    /// rules and the records go by it: unlike for the browsers, between
    /// heats always with the last heat driven.
    pub(super) fn snapshot_at(&self, now: Timestamp) -> Snapshot {
        self.snapshot_of(self.heat_logged(), now)
    }

    /// The race at `now` on the race clock, a race in heats (or a
    /// qualifying by run) with the lanes and standings of heat (run)
    /// `heat`.
    pub(super) fn snapshot_of(&self, heat: Option<usize>, now: Timestamp) -> Snapshot {
        let state = self.heat.as_ref().map_or(RaceStatus::Setup, Heat::status);
        let features = self.devices.features();
        let (elapsed_ms, standings) = match &self.heat {
            None => (0, (0..self.track.lanes.len()).map(empty_standing).collect()),
            Some(Heat::Practice { practice, .. }) => (
                saturating_millis(practice.elapsed(now)),
                practice
                    .standings()
                    .iter()
                    .map(|s| {
                        let standing = StandingDto {
                            lane: s.lane,
                            laps: s.laps,
                            last_lap_ms: s.last_lap.map(saturating_millis),
                            best_lap_ms: s.best_lap.map(saturating_millis),
                            finished: s.finished,
                            ..empty_standing(s.lane)
                        };
                        // The laps of all their stints; the lap under way
                        // is of the last, the best sectors of the best.
                        let race = practice.race();
                        let laps: Vec<Duration> = (practice.stints_of(s.driver).into_iter())
                            .flat_map(|stint| race.laps(stint))
                            .collect();
                        let standing = with_laps(standing, &laps, &[]);
                        let running = (now, state == RaceStatus::Running);
                        let ghost_of = |stint: usize, lane: Option<usize>| {
                            let driver = (None, stint);
                            let laps = race.laps(stint);
                            let standing = standing.clone();
                            with_ghost(standing, &self.timing, driver, &laps, lane, running)
                        };
                        let now_on = practice.stint_on(s.lane).unwrap_or(s.lane);
                        let standing = StandingDto {
                            best_sectors_ms: ghost_of(s.best_stint.unwrap_or(now_on), None)
                                .best_sectors_ms,
                            ..ghost_of(now_on, Some(s.lane))
                        };
                        let standing = with_tires(standing, practice.tires(s.lane, now));
                        with_fuel(standing, practice.fuel(s.lane, now))
                    })
                    .collect(),
            ),
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) => (
                saturating_millis(qualifying.run_elapsed(now)),
                match heat {
                    Some(run) => qualifying.run_standings(run),
                    None => qualifying.standings(),
                }
                .iter()
                .map(|s| {
                    let row = match heat {
                        Some(_) => s.lane,
                        None => qualifiers
                            .row_now(qualifying, s.participant)
                            .unwrap_or(s.lane),
                    };
                    let standing = StandingDto {
                        laps: s.laps,
                        last_lap_ms: s.last_lap.map(saturating_millis),
                        best_lap_ms: s.best_lap.map(saturating_millis),
                        finished: s.finished,
                        laps_deducted: s.struck_laps,
                        disqualified: s.disqualified,
                        ..empty_standing(row)
                    };
                    let (laps, raw) = match heat {
                        Some(run) => (
                            qualifying.lap_times_in(s.participant, run),
                            qualifying.raw_laps_in(s.participant, run),
                        ),
                        None => (
                            qualifying.lap_times(s.participant),
                            qualifying.raw_laps(s.participant),
                        ),
                    };
                    let standing = with_laps(standing, &laps, &[]);
                    let raw: Vec<Duration> = raw.iter().map(|lap| lap.time).collect();
                    let on = (0..self.track.lanes.len())
                        .find(|&on| qualifying.participant_on(on) == Some(s.participant));
                    let running = (now, state == RaceStatus::Running);
                    with_ghost(standing, &self.timing, (heat, row), &raw, on, running)
                })
                .collect(),
            ),
            Some(Heat::Race { race, .. }) => (
                saturating_millis(race.elapsed(now)),
                race.standings()
                    .iter()
                    .map(|s| {
                        let standing = with_race_laps(standing_dto(s), race, s.lane);
                        let standing = with_race_lap_clock(
                            standing,
                            &self.timing,
                            ((None, s.lane), s.lane),
                            race.lap_under_way(s.lane, now),
                            now,
                        );
                        let standing = with_stand(standing, race.stop_and_go_stand(s.lane, now));
                        let standing = with_tires(standing, race.tires(s.lane, now));
                        with_fuel(standing, race.fuel(s.lane, now))
                    })
                    .collect(),
            ),
            Some(Heat::Meeting { meeting, .. }) => (
                saturating_millis(meeting.heat_elapsed(now)),
                shown_standings(meeting, heat, &self.timing, now),
            ),
        };
        let standings = self.with_pit_stops(standings, heat, state);
        let standings = self.with_next_changes(standings, state, elapsed_ms);
        let standings = self.with_reactions(standings, heat);
        let standings = self.with_control_unit_fuel(standings);
        let profile = self.profile();
        let lane_entries = self.shown_lane_entries(heat);
        let knockout = self.knockout_dto(now);
        Snapshot {
            knockout,
            kind: self.kind,
            state,
            track: TrackDto {
                id: self.track.id.clone(),
                name: self.track.name.clone(),
                logo: self.track_logos.get(&self.track.id).cloned(),
                lanes: self
                    .track
                    .lanes
                    .iter()
                    .enumerate()
                    .map(|(index, lane)| {
                        let entry = lane_entries.get(index).cloned().unwrap_or_default();
                        let scale = profile
                            .scale
                            .or(entry.car.as_ref().and_then(|car| car.scale));
                        LaneDto {
                            name: lane.name.clone(),
                            color: lane.color.clone(),
                            driver: entry.driver,
                            car: entry.car,
                            team: entry.team,
                            drivers: entry.drivers,
                            refuel: match self.refuel_place(index) {
                                Some(RefuelPlace::StartFinish) => RefuelDto::StartFinish,
                                Some(RefuelPlace::Sensor) => RefuelDto::Sensor,
                                Some(RefuelPlace::Zone) => RefuelDto::Zone,
                                None => RefuelDto::None,
                            },
                            length_cm: lane.length_cm,
                            scale,
                            green_in_ms: self
                                .green_in(index, now)
                                .map(|left| u32::try_from(left.as_millis()).unwrap_or(u32::MAX)),
                            driver_unknown: false,
                        }
                    })
                    .collect(),
                power_relays: features.lane_power || features.halts,
                chaos_buttons: features.chaos,
                shared_chaos: self.track.shared_chaos_lanes(),
                marks_per_lap: self.track.marks_per_lap,
            },
            race_profile: profile_ref(&self.race_profile.id, &self.race_profile.name),
            mode: mode(profile.rules.mode),
            fuel: profile.rules.fuel.is_some() || self.fuel_from_control_unit(),
            fuel_reminders: profile
                .rules
                .fuel
                .as_ref()
                .filter(|_| !self.fuel_from_control_unit())
                .map_or_else(Vec::new, |fuel| fuel.reminders.clone()),
            tires: self.tire_rules_dto(),
            weather: self.weather_dto(now),
            elapsed_ms,
            race_clock_running: match &self.heat {
                None => false,
                Some(Heat::Practice { practice, .. }) => practice.clock_runs(),
                Some(Heat::Qualifying { qualifying, .. }) => qualifying.clock_runs(),
                Some(Heat::Race { race, .. }) => race.clock_runs(),
                Some(Heat::Meeting { meeting, .. }) => meeting.clock_runs(),
            },
            // Filled in by the app, which has the saved results.
            track_record_ms: None,
            standings,
            practice: PracticeDto {
                ranking: match profile.practice.ranking {
                    PracticeRanking::BestLap => RankingDto::BestLap,
                    PracticeRanking::Laps => RankingDto::Laps,
                },
                time_limit_ms: match profile.practice.end {
                    PracticeEnd::Open => None,
                    PracticeEnd::TimeLimit(limit) => Some(saturating_millis(limit)),
                },
                standings: self.practice_standings(),
            },
            qualifying: QualifyingDto {
                length: match profile.qualifying.length {
                    QualifyingLength::Laps(laps) => Mode::Laps { laps },
                    QualifyingLength::Time(duration) => Mode::Time {
                        duration_ms: saturating_millis(duration),
                    },
                },
                lane: match profile.qualifying.style {
                    QualifyingStyle::Simultaneous | QualifyingStyle::EveryLane => None,
                    QualifyingStyle::OneAtATime { lane } => Some(lane),
                },
                run: match self.heat.as_ref().and_then(Heat::qualifying) {
                    // By run the rows are those on show.
                    Some((qualifying, _)) if heat.is_some() => qualifying
                        .current_run()
                        .filter(|_| qualifying.current_run() == heat)
                        .map_or_else(Vec::new, |run| qualifying.seats(run))
                        .into_iter()
                        .map(|seat| seat.lane)
                        .collect(),
                    Some((qualifying, qualifiers)) => qualifying
                        .run_participants()
                        .into_iter()
                        .filter_map(|participant| qualifiers.row_now(qualifying, participant))
                        .collect(),
                    None => Vec::new(),
                },
                plan: self.qualifying_plan_dto(heat),
            },
            meeting: self.meeting_dto(heat),
            start_lights: self.start_lights_dto(state, now),
            power_cut: self.power_cut(state, now),
            pursuit_without_qualifying: self.pursuit_without_qualifying(),
            pursuit_preview: self.pursuit_preview(),
            track_power: self.recovery.is_none()
                && self.chaos_switches.is_empty()
                && if let Some(countdown) = &self.countdown {
                    // The drivers of a Le Mans start get ready without; a
                    // Control Unit holds the cars itself, the track has power.
                    self.on_control_unit()
                        || countdown.mode != StartMode::LeMans
                            && self
                                .profile()
                                .start_lights
                                .is_some_and(|lights| lights.power)
                } else {
                    matches!(
                        state,
                        RaceStatus::Setup | RaceStatus::BetweenRuns | RaceStatus::Running
                    )
                },
            ready: self.ready_dto(),
            drivers_without_lane: self.drivers_without_lane(),
            open_metre_lap_lanes: match &self.heat {
                Some(Heat::Race { race, .. }) => race.open_metre_laps(),
                _ => Vec::new(),
            },
            chaos_switches: {
                // One that several lanes share shows for each of them.
                let mut on: Vec<Option<usize>> = Vec::new();
                for (_, lanes) in &self.chaos_switches {
                    on.extend(lanes.iter().map(Some));
                    if lanes.is_empty() {
                        on.push(None);
                    }
                }
                on.sort();
                on.dedup();
                on
            },
            sensor_bounce: self.bouncing_lanes(state),
            penalties: self.penalty_entries(),
            corrections: self
                .correction_views()
                .into_iter()
                .map(|view| CorrectionEntryDto {
                    id: view.record.id.0,
                    heat: view.heat,
                    lane: view.row,
                    correction: correction_dto(view.record.correction),
                    revoked: view.record.revoked,
                })
                .collect(),
            podium: self.podium(),
            heat_podium: self.heat_podium(heat),
            series_choice: None,
            next_run_name: self.next_run_name.clone(),
            evening: None,
        }
    }

    /// What changes rarely, with the track's devices (each connection as
    /// its link in `links` says it stands) and the speech settings the
    /// service keeps.
    pub fn status(&self, links: &[(DeviceId, LinkStatus)], speech: SpeechDto) -> Status {
        let profile = self.profile();
        Status {
            backup: None,
            lap_log_failing: false,
            signups: Default::default(),
            appearance: Default::default(),
            views_revision: 0,
            presets_revision: 0,
            roster_revision: 0,
            control_unit: self.control_unit_now().map(|run| ControlUnitRunDto {
                fuel: if run.fuel {
                    FuelSourceDto::ControlUnit
                } else {
                    FuelSourceDto::RaceProfile
                },
                pit_lane: run.pit_lane,
                changed: self.control_unit_switched(),
            }),
            speech,
            devices: crate::devices::device_list(&self.track, links, &self.devices),
            recovery: self.recovery.as_ref().map(|r| r.info.clone()),
            mini: self.mini,
            setup_length: self.setup_length(),
            field: self.field_entries(),
            penalty_rules: PenaltyRulesDto {
                catalog: profile
                    .penalties
                    .catalog
                    .iter()
                    .map(|named| NamedPenaltyDto {
                        name: named.name.clone(),
                        penalty: penalty_dto(named.penalty),
                    })
                    .collect(),
                stop_and_go: StopAndGoRulesDto {
                    stand_ms: saturating_millis(profile.rules.stop_and_go.stand),
                    within_laps: profile.rules.stop_and_go.within_laps,
                    replacement_ms: saturating_millis(profile.rules.stop_and_go.replacement),
                },
            },
            profiles: ProfileLists {
                tracks: self
                    .tracks
                    .iter()
                    .map(|p| profile_ref(&p.id, &p.name))
                    .collect(),
                races: self
                    .races
                    .iter()
                    .map(|p| profile_ref(&p.id, &p.name))
                    .collect(),
            },
        }
    }

    /// The final classification for the winner screen, once a run that
    /// has one is over: a race or mini race, a qualifying, or a race in
    /// heats as a whole.
    fn podium(&self) -> Option<PodiumDto> {
        let (run, heat) = (self.run.as_ref()?, self.heat.as_ref()?);
        if heat.status() != RaceStatus::Over {
            return None;
        }
        let mut drivers: Vec<DriverRef> = run
            .lanes
            .iter()
            .filter_map(|entry| entry.driver.clone())
            .collect();
        let mut cars: Vec<CarRef> = run
            .lanes
            .iter()
            .filter_map(|entry| entry.car.clone())
            .collect();
        let mut record = run.record.clone();
        let (ranking, result) = match heat {
            Heat::Practice { .. } => return None,
            Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            } => {
                drivers.extend(qualifiers.entries().filter_map(|e| e.driver.clone()));
                cars.extend(qualifiers.entries().filter_map(|e| e.car.clone()));
                (
                    PodiumRanking::Qualifying,
                    results::qualifying_result(
                        &run.info,
                        qualifying,
                        qualifiers,
                        None,
                        run.length?,
                        self.measurements(),
                    ),
                )
            }
            Heat::Race { race, .. } => (
                PodiumRanking::Race,
                results::race_result(&run.info, race, &run.lanes, self.measurements()),
            ),
            Heat::Meeting {
                meeting, entrants, ..
            } => {
                drivers.extend(entrants.iter().map(|entrant| entrant.driver.clone()));
                cars.extend(entrants.iter().filter_map(|entrant| entrant.car.clone()));
                // Drivers changed lanes from heat to heat.
                if let Some(record) = &mut record {
                    record.lane = None;
                }
                (
                    PodiumRanking::Race,
                    results::meeting_result(&run.info, meeting, entrants),
                )
            }
        };
        let teams: Vec<TeamRef> = run
            .lanes
            .iter()
            .filter_map(|entry| entry.team.clone())
            .chain(self.entrant_teams())
            .collect();
        let known = podium::Known {
            drivers: &drivers,
            cars: &cars,
            teams: &teams,
        };
        Some(podium::podium(ranking, &result, known, record))
    }

    /// The teams among the entrants of a race in heats or a qualifying, if
    /// one is under way.
    fn entrant_teams(&self) -> impl Iterator<Item = TeamRef> + '_ {
        let entrants = match &self.heat {
            Some(Heat::Meeting { entrants, .. }) => entrants.as_slice(),
            _ => &[],
        };
        let qualifying = self.heat.as_ref().and_then(Heat::qualifying);
        let qualifiers = qualifying.into_iter().flat_map(|(_, of)| of.entries());
        entrants
            .iter()
            .filter_map(|entrant| entrant.team.clone())
            .chain(qualifiers.filter_map(|entry| entry.team.clone()))
    }

    /// The classification of run `shown`, just driven, of a qualifying by
    /// turns, as [`Self::heat_podium`].
    fn run_podium(
        &self,
        run: &RunRecord,
        qualifying: &Qualifying,
        qualifiers: &Qualifiers,
        shown: usize,
    ) -> Option<PodiumDto> {
        let between = qualifying.state() == QualifyingState::BetweenRuns;
        if !between || !qualifying.run_driven(shown) {
            return None;
        }
        let result = results::qualifying_result(
            &run.info,
            qualifying,
            qualifiers,
            Some(shown),
            run.length?,
            self.measurements(),
        );
        let drivers: Vec<DriverRef> = qualifiers
            .entries()
            .filter_map(|e| e.driver.clone())
            .collect();
        let cars: Vec<CarRef> = qualifiers.entries().filter_map(|e| e.car.clone()).collect();
        let teams: Vec<TeamRef> = self.entrant_teams().collect();
        let known = podium::Known {
            drivers: &drivers,
            cars: &cars,
            teams: &teams,
        };
        let mut podium = podium::podium(PodiumRanking::Qualifying, &result, known, None);
        podium.track_record = record_in(&podium, run.record.as_ref());
        Some(podium)
    }

    /// The classification of heat `shown`, just driven, for the finish
    /// screen between the heats of a race in heats; `None` once the next
    /// heat was called up, and after the last, when [`Self::podium`] has
    /// the overall result.
    fn heat_podium(&self, shown: Option<usize>) -> Option<PodiumDto> {
        let (run, shown) = (self.run.as_ref()?, shown?);
        if let Some((qualifying, qualifiers)) = self.heat.as_ref().and_then(Heat::qualifying) {
            return self.run_podium(run, qualifying, qualifiers, shown);
        }
        let Some(Heat::Meeting {
            meeting, entrants, ..
        }) = &self.heat
        else {
            return None;
        };
        if meeting.state() != MeetingState::BetweenHeats || !meeting.heat_driven(shown) {
            return None;
        }
        let measured = results::Measurements {
            crews: self.crews_of(Some(shown)),
            ..self.measurements()
        };
        let info = run.heat_info(shown);
        let result = results::heat_result(&info, meeting, shown, entrants, measured);
        let drivers: Vec<DriverRef> = entrants.iter().map(|e| e.driver.clone()).collect();
        let cars: Vec<CarRef> = entrants.iter().filter_map(|e| e.car.clone()).collect();
        let teams: Vec<TeamRef> = self.entrant_teams().collect();
        let known = podium::Known {
            drivers: &drivers,
            cars: &cars,
            teams: &teams,
        };
        let mut podium = podium::podium(PodiumRanking::Race, &result, known, None);
        // The run's record only if it was driven in this heat.
        podium.track_record = record_in(&podium, run.record.as_ref());
        Some(podium)
    }

    /// The penalties of the run for the browsers.
    fn penalty_entries(&self) -> Vec<PenaltyEntryDto> {
        self.penalty_views()
            .into_iter()
            .map(|view| {
                let meta = self.penalty_meta.get(&(view.heat, view.record.id.0));
                PenaltyEntryDto {
                    id: view.record.id.0,
                    heat: view.heat,
                    lane: view.row,
                    penalty: penalty_dto(view.record.penalty),
                    status: result_penalty_status(view.record.status),
                    lap: view.record.lap,
                    name: meta.and_then(|meta| meta.name.clone()),
                    source: meta.map_or(PenaltySource::RaceControl, |meta| meta.source),
                }
            })
            .collect()
    }

    /// Who the track lanes show: the drivers of heat `heat` in a race in
    /// heats or of run `heat` in a qualifying by run (in setup, of the
    /// first), else the lane assignments.
    pub(super) fn shown_lane_entries(&self, heat: Option<usize>) -> Vec<LaneEntry> {
        match &self.heat {
            Some(Heat::Meeting {
                meeting, entrants, ..
            }) => {
                let entries = heat_lane_entries(meeting, entrants, heat);
                // The changes are of this heat, and it was not thrown away
                // since: driven again, it begins with the starters.
                let begun = heat.is_some_and(|heat| meeting.heat_race_of(heat).is_some());
                if begun && heat == self.crews_heat {
                    (entries.iter().enumerate())
                        .map(|(lane, entry)| self.crews.applied(lane, entry))
                        .collect()
                } else {
                    entries
                }
            }
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) if qualifiers.by_run() => run_lane_entries(qualifying, qualifiers, heat),
            None if self.kind == SessionKind::Qualifying && self.qualifies_by_run() => self
                .plan_qualifying()
                .map(|(qualifying, qualifiers)| {
                    run_lane_entries(&qualifying, &qualifiers, qualifying.current_run())
                })
                .unwrap_or_default(),
            None if self.heats_next() => {
                let entrants = self.start_order();
                self.plan_meeting(entrants.len())
                    .map(|meeting| heat_lane_entries(&meeting, &entrants, latest_heat(&meeting)))
                    .unwrap_or_default()
            }
            _ if self.run.is_some() => self
                .run
                .as_ref()
                .map(|run| {
                    (run.lanes.iter().enumerate())
                        .map(|(lane, entry)| self.crews.applied(self.crew_row(lane), entry))
                        .collect()
                })
                .unwrap_or_default(),
            _ => self.lane_entries.clone(),
        }
    }

    /// The race in heats for the browsers, if the race profile drives one,
    /// with heat `shown_heat` on the track lanes.
    fn meeting_dto(&self, shown_heat: Option<usize>) -> Option<MeetingDto> {
        let format = self.profile().meeting?;
        let preview;
        let (meeting, entrants, running) = match &self.heat {
            Some(Heat::Meeting {
                meeting, entrants, ..
            }) => (Some(&**meeting), entrants.clone(), true),
            _ => {
                let entrants = self.start_order();
                preview = self.plan_meeting(entrants.len()).ok();
                (preview.as_ref(), entrants, false)
            }
        };
        let driver = |participant: ParticipantId| {
            entrants
                .get(participant.0 as usize)
                .map_or(0, |entrant| entrant.driver.id)
        };
        let standing = |s: &MeetingStanding| MeetingStandingDto {
            driver: driver(s.participant),
            laps: s.laps,
            time_ms: saturating_millis(s.time),
            best_lap_ms: s.best_lap.map(saturating_millis),
            finalist: s.finalist,
            heats: s.heats,
            consistency: s
                .spread
                .map(|spread| ConsistencyDto::new(spread, s.penalty, None)),
            place: s.place.map(|place| PlaceDto {
                from: place.from,
                to: place.to,
            }),
            metre_laps: s.metre_laps,
        };
        let heats = meeting.map_or_else(Vec::new, |meeting| {
            // The next heat, between heats whose drivers keep their fuel.
            let fuel = meeting.rules().race.fuel.as_ref();
            let carries = meeting
                .current_heat()
                .filter(|_| running && meeting.state() == MeetingState::BetweenHeats)
                .filter(|_| fuel.is_some_and(|fuel| fuel.carry_between_heats));
            let tires = meeting.rules().race.tires.as_ref();
            let carries_tires = meeting
                .current_heat()
                .filter(|_| running && meeting.state() == MeetingState::BetweenHeats)
                .filter(|_| tires.is_some_and(|tires| tires.carry_between_heats));
            meeting
                .heats()
                .iter()
                .enumerate()
                .map(|(index, heat)| HeatDto {
                    round: round_dto(heat.round),
                    seats: heat
                        .seats
                        .iter()
                        .map(|seat| SeatDto {
                            lane: seat.lane,
                            driver: driver(seat.participant),
                            fuel: carries
                                .filter(|next| *next == index)
                                .and_then(|next| meeting.fuel_at_start(next, seat.lane))
                                .map(fuel_dto),
                            tires: carries_tires
                                .filter(|next| *next == index)
                                .and_then(|next| meeting.tires_at_start(next, seat.lane))
                                .map(tires_dto),
                            metre_lap: running
                                .then(|| seat_metre_lap(meeting, index, seat.lane))
                                .flatten(),
                            position: meeting.position(index, seat.lane),
                            starts_within_lap: goes_on(meeting, index, seat),
                            start_position: goes_on(meeting, index, seat)
                                .then(|| meeting.start_position(index, seat.lane))
                                .flatten(),
                        })
                        .collect(),
                    driven: meeting.heat_driven(index),
                })
                .collect()
        });
        let (current_heat, standings, rounds) = match meeting.filter(|_| running) {
            Some(meeting) => {
                let mut rounds = vec![RoundStandingsDto {
                    round: RoundDto::Heats,
                    standings: meeting
                        .round_standings(Round::Heats)
                        .iter()
                        .map(standing)
                        .collect(),
                }];
                if meeting
                    .heats()
                    .iter()
                    .any(|heat| heat.round == Round::Final)
                {
                    rounds.push(RoundStandingsDto {
                        round: RoundDto::Final,
                        standings: meeting
                            .round_standings(Round::Final)
                            .iter()
                            .map(standing)
                            .collect(),
                    });
                }
                (
                    meeting.current_heat(),
                    meeting.standings().iter().map(standing).collect(),
                    rounds,
                )
            }
            None => (None, Vec::new(), Vec::new()),
        };
        let bracket = meeting
            .and_then(Meeting::bracket)
            .map(|bracket| BracketDto {
                rounds: bracket.rounds,
                duels: bracket
                    .duels
                    .iter()
                    .map(|duel| DuelDto {
                        round: duel.round,
                        third_place: duel.third_place,
                        sides: duel
                            .sides
                            .iter()
                            .map(|side| match side {
                                DuelSide::Entrant(e) => DuelSideDto::Entrant {
                                    driver: driver(e.participant),
                                    seed: e.seed + 1,
                                    laps: e.laps,
                                    time_ms: saturating_millis(e.time),
                                    disqualified: e.disqualified,
                                },
                                DuelSide::Bye => DuelSideDto::Bye,
                                DuelSide::Open => DuelSideDto::Open,
                            })
                            .collect(),
                        heats: duel.runs.map_or_else(Vec::new, Vec::from),
                        winner: duel.winner,
                    })
                    .collect(),
                unused_lane: self.unused_lane(),
                unused_lane_off: self.unused_lane().is_some_and(|lane| {
                    self.has_lane_relay(lane) && !self.track.shares_relay(lane)
                }),
            });
        let open_metre_laps = meeting
            .map(Meeting::open_metre_laps)
            .unwrap_or_default()
            .into_iter()
            .map(|open| OpenMetreLapDto {
                driver: driver(open.participant),
                position: open.position,
                outdated: open.outdated,
            })
            .collect();
        Some(MeetingDto {
            bracket,
            open_metre_laps,
            format: format.into(),
            order: self.order,
            qualifying_result: self.qualifying_result.is_some(),
            entrants,
            heats,
            current_heat,
            shown_heat,
            standings,
            rounds,
        })
    }
}

/// The track record a run beat, if somebody of `podium` drove it: who was on
/// its lane, or its driver where the record names no lane, as in a
/// qualifying by turns.
fn record_in(podium: &PodiumDto, record: Option<&RecordBeatenDto>) -> Option<RecordBeatenDto> {
    let record = record?;
    let id = |driver: &Option<DriverRef>| driver.as_ref().map(|driver| driver.id);
    let mut entries = podium.entries.iter();
    entries
        .any(|entry| {
            let who = match record.lane {
                Some(lane) => entry.lane == Some(lane),
                None => id(&entry.driver) == id(&record.driver),
            };
            who && entry.best_lap_ms == Some(record.time_ms)
        })
        .then(|| record.clone())
}

/// Whether the car of `seat` starts heat `heat` within its lap. Of the
/// heats to come only in its driver's next: from which mark the later ones
/// start is not known yet.
fn goes_on(meeting: &Meeting, heat: usize, seat: &Seat) -> bool {
    let drives_before = (0..heat)
        .filter(|&before| !meeting.heat_driven(before))
        .any(|before| {
            let seats = &meeting.heats()[before].seats;
            seats
                .iter()
                .any(|other| other.participant == seat.participant)
        });
    !drives_before && meeting.starts_within_lap(heat, seat.lane)
}

/// What race control enters after heat `heat` for the driver on track lane
/// `lane`; `None` if the heat does not end with the metre lap.
fn seat_metre_lap(meeting: &Meeting, heat: usize, lane: usize) -> Option<SeatMetreLap> {
    if meeting.owes_metre_lap(heat, lane) {
        Some(SeatMetreLap::Owed)
    } else {
        meeting
            .takes_position(heat, lane)
            .then_some(SeatMetreLap::Position)
    }
}
