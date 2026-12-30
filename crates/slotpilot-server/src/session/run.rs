//! The run under way: its rules, beginning a run or heat, and time
//! passing.

use super::*;

impl Session {
    /// The rules of a race (or mini race) under the chosen profile.
    /// Off for a run whose fuel is a Control Unit's.
    fn race_rules(&self) -> RaceRules {
        let mut rules = self.profile().rules.clone();
        (rules.tires, rules.rain) = self.simulation(rules.tires, rules.rain);
        if self.fuel_from_control_unit() {
            rules.fuel = None;
        }
        rules
    }

    pub(super) fn is_over(&self) -> bool {
        match &self.heat {
            None => false,
            Some(Heat::Practice { practice, .. }) => practice.is_over(),
            Some(Heat::Qualifying { qualifying, .. }) => qualifying.is_over(),
            Some(Heat::Race { race, .. }) => race.is_over(),
            Some(Heat::Meeting { meeting, .. }) => meeting.is_over(),
        }
    }

    /// A new run record for `kind`, beginning now with the chosen profiles.
    fn new_run(&mut self, kind: SessionKind) -> RunRecord {
        let replayed = self
            .replay
            .as_mut()
            .and_then(|replay| replay.runs.pop_front());
        let name = self.next_run_name.clone().filter(|_| replayed.is_none());
        let (id, started_at) = replayed.unwrap_or_else(|| (run_id(), self.utc()));
        self.new_runs.push((id.clone(), started_at.clone()));
        if let Some(name) = name {
            self.result_changes.push(ResultChange::Name {
                run: id.clone(),
                name,
            });
        }
        self.log = std::mem::take(&mut self.log).next_run();
        self.timing = LapTiming::new(&self.track);
        self.lap_notes = LapNoter::default();
        self.pits = PitStops::default();
        self.reactions.reset();
        self.greens_given.clear();
        self.early_lanes.clear();
        self.bounces.clear();
        self.crews.reset();
        self.crews_heat = None;
        self.past_crews.clear();
        self.called_up = None;
        self.penalty_meta.clear();
        self.penalty_seen.clear();
        self.correction_at.clear();
        let profile = self.profile();
        let length = match kind {
            SessionKind::Practice => match profile.practice.end {
                PracticeEnd::Open => None,
                PracticeEnd::TimeLimit(limit) => Some(ResultLength::Time {
                    duration_s: limit.as_millis() as f64 / 1_000.0,
                }),
            },
            SessionKind::Qualifying => Some(match profile.qualifying.length {
                QualifyingLength::Laps(laps) => ResultLength::Laps { laps },
                QualifyingLength::Time(duration) => ResultLength::Time {
                    duration_s: duration.as_millis() as f64 / 1_000.0,
                },
            }),
            SessionKind::Race | SessionKind::Mini => Some(results::length_of(profile.rules.mode)),
        };
        RunRecord {
            id,
            info: RunInfo {
                started_at,
                track: ResultProfile {
                    id: self.track.id.clone(),
                    name: self.track.name.clone(),
                },
                race_profile: ResultProfile {
                    id: profile.id.clone(),
                    name: profile.name.clone(),
                },
                mini: kind == SessionKind::Mini,
                scale: profile.scale,
                marks_per_lap: self.track.marks_per_lap,
            },
            lanes: self.lane_entries.clone(),
            stints: match kind {
                SessionKind::Practice => (self.lane_entries.iter().cloned().enumerate())
                    .map(|(lane, entry)| PracticeStint::first(lane, entry))
                    .collect(),
                _ => Vec::new(),
            },
            length,
            saved: false,
            heats_saved: Vec::new(),
            heat_started: Vec::new(),
            record: None,
            record_of: None,
            logs_laps: self.logs_laps(),
        }
    }

    /// The race profile the chosen kind runs under: the mini race's for a
    /// mini race, else the chosen one.
    pub(super) fn profile(&self) -> &RaceProfile {
        if self.kind == SessionKind::Mini {
            &self.mini_profile
        } else {
            &self.race_profile
        }
    }

    /// The race events since the last call, oldest first.
    pub fn take_announcements(&mut self) -> Vec<AnnouncementDto> {
        std::mem::take(&mut self.announcements)
    }

    /// Lets time pass: a time race may run out without a pass.
    pub fn tick(&mut self) {
        let now = self.now();
        self.check_power(now, false);
        self.advance(now);
        self.give_lane_greens(now);
        self.observe(now);
        self.check_power(now, false);
    }

    /// Collects what happened since the last look: race events, and the
    /// result of a qualifying that is over.
    pub(super) fn observe(&mut self, now: Timestamp) {
        self.unattended(|session| session.observe_run(now));
    }

    /// Whether the practice under way is over by `now` though no pass ended
    /// it: its time ran out after all who drove had made way.
    pub(super) fn runs_out_undriven(&self, now: Timestamp) -> bool {
        matches!(&self.heat, Some(Heat::Practice { practice, .. })
            if practice.over_without_drivers(now).is_some())
    }

    fn observe_run(&mut self, now: Timestamp) {
        let driving = self.heat_under_way();
        let ran_out = self.runs_out_undriven(now);
        // The weather, the tire changes and the knock-outs up to now,
        // whenever looked at.
        match &mut self.heat {
            Some(Heat::Race { race, .. }) => race.advance(now),
            Some(Heat::Practice { practice, .. }) => practice.advance(now),
            Some(Heat::Meeting { meeting, .. }) => meeting.advance(now),
            _ => {}
        }
        // A practice whose time ran out with nobody left who drove is over
        // without a pass.
        if let Some(Heat::Practice { practice, .. }) = &self.heat
            && ran_out
            && practice.is_over()
        {
            self.journal(JournalEntry::HeatRolledOut {
                at_ms: now.as_millis(),
            });
        }
        // The last knock-out of a knock-out final ends its heat, and so do
        // the cars rolled out after the time, if nobody owes a metre lap.
        if let Some(Heat::Meeting { meeting, .. }) = &self.heat
            && let Some((heat, _)) = &driving
            && meeting.heat_race().is_none()
            && meeting
                .heat_race_of(*heat)
                .is_some_and(|race| race.rules().ends_with_metre_lap())
        {
            self.journal(JournalEntry::HeatRolledOut {
                at_ms: now.as_millis(),
            });
        }
        self.announce_end_of(driving, now);
        let (events, seats) = match &mut self.heat {
            Some(Heat::Race { race, announcer }) => (announcer.observe(race, now), Vec::new()),
            Some(Heat::Meeting {
                meeting,
                announcer: Some(announcer),
                ..
            }) => match meeting.heat_race() {
                Some(race) => (announcer.observe(race, now), current_seats(meeting)),
                None => (Vec::new(), Vec::new()),
            },
            Some(Heat::Practice {
                practice,
                announcer,
            }) => {
                let mut events = announcer.observe(practice, now);
                let unnamed = Announcement::RaceOver { winner: None };
                if events.contains(&unnamed)
                    && let Some(first) = self.first_without_lane()
                {
                    events.retain(|event| *event != unnamed);
                    self.announce(events, &[], now);
                    let winner = Some(first);
                    self.say(AnnouncementDto::MeetingOver { winner }, now);
                    events = Vec::new();
                }
                (events, Vec::new())
            }
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                announcer,
            }) => {
                let events = announcer.observe(qualifying);
                if qualifying.is_over() {
                    let driver = |participant| qualifiers.driver(participant);
                    self.qualifying_result =
                        Some(qualifying.grid().into_iter().filter_map(driver).collect());
                    self.qualifying_run = self.run.as_ref().map(|run| run.id.clone());
                    self.qualifying_best = qualifying
                        .standings()
                        .iter()
                        .filter(|s| !s.disqualified)
                        .filter_map(|s| Some((driver(s.participant)?, s.best_lap?)))
                        .map(|(id, best)| (id, saturating_millis(best)))
                        .collect();
                }
                let events: Vec<_> = events
                    .into_iter()
                    .filter_map(|event| qualifying_announcement_dto(event, qualifying, qualifiers))
                    .collect();
                for event in events {
                    self.say(event, now);
                }
                (Vec::new(), Vec::new())
            }
            _ => (Vec::new(), Vec::new()),
        };
        self.announce(events, &seats, now);
        self.watch_penalties(now);
        self.check_pit_minimum(now);
        self.follow_change_plan(now);
        self.check_change_rules(now);
        self.announce_best_start(now);
    }

    /// Begins `kind` at `now` with the chosen profiles; `restart` if it
    /// replaces one of the same kind. Refused, it leaves no run behind.
    pub(super) fn begin(
        &mut self,
        kind: SessionKind,
        now: Timestamp,
        restart: bool,
    ) -> Result<Heat, SessionError> {
        self.run = Some(self.new_run(kind));
        let heat = self.begin_heat(kind, now, restart);
        if heat.is_err() {
            // The run never began: nothing of it is kept, not its name.
            if let Some(run) = self.run.take() {
                self.result_changes.retain(|change| {
                    !matches!(change, ResultChange::Name { run: named, .. } if *named == run.id)
                });
            }
            self.new_runs.clear();
        }
        heat
    }

    /// The heat `begin` starts, for the run it made.
    fn begin_heat(
        &mut self,
        kind: SessionKind,
        now: Timestamp,
        restart: bool,
    ) -> Result<Heat, SessionError> {
        let track = self.track_settings();
        Ok(match kind {
            SessionKind::Practice => {
                let mut rules = self.profile().practice_rules();
                (rules.tires, rules.rain) = self.simulation(rules.tires, rules.rain);
                if self.fuel_from_control_unit() {
                    rules.fuel = None;
                }
                let practice = Practice::start(track, rules, now);
                let (announcer, events) = if restart {
                    PracticeAnnouncer::restart(&practice)
                } else {
                    PracticeAnnouncer::start(&practice)
                };
                self.announce(events, &[], now);
                Heat::Practice {
                    practice,
                    announcer,
                }
            }
            SessionKind::Qualifying => self.begin_qualifying(now, restart)?,
            SessionKind::Race if self.profile().meeting.is_some() => {
                self.begin_meeting(self.start_order(), now, restart)?
            }
            SessionKind::Race | SessionKind::Mini => {
                let rules = self.race_rules();
                // Lanes nobody drives on are not waited for and take no
                // part in knock-outs.
                let mut race = Race::start(track, rules, now);
                for (lane, entry) in self.lane_entries.iter().enumerate() {
                    if entry.driver.is_none() {
                        race.leave_out(lane);
                    }
                }
                if kind == SessionKind::Race && !self.start_gaps.is_empty() {
                    race.stagger(&self.start_gaps);
                }
                if self.rules_version < 5 {
                    // Begun when laps added by hand counted at the last pass.
                    race.rank_added_laps_by_last_pass();
                }
                if self.rules_version < 6 {
                    // Begun when a car on a lane without a driver could lead.
                    race.let_lanes_left_out_lead();
                }
                if self.rules_version < 9 {
                    // Begun when no car rolling out completed a lap.
                    race.stop_dead_at_its_time();
                }
                let (announcer, events) = if restart {
                    Announcer::restart(&race)
                } else {
                    Announcer::start(&race)
                };
                self.announce(events, &[], now);
                Heat::Race { race, announcer }
            }
        })
    }
}
