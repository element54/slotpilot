//! Team races: who drives on each lane, and driver changes with
//! their plan and rules.

use super::*;

impl Session {
    /// The driver changes of heat `heat` of a race in heats (`None`: of the
    /// run).
    pub(super) fn crews_of(&self, heat: Option<usize>) -> &Crews {
        heat.and_then(|heat| self.past_crews.get(&heat))
            .unwrap_or(&self.crews)
    }

    /// Under which number `crews` keeps the driver changes on track lane
    /// `lane`: the lane, in practice the stint under way there.
    pub(super) fn crew_row(&self, lane: usize) -> usize {
        match &self.heat {
            Some(Heat::Practice { practice, .. }) => practice.stint_on(lane).unwrap_or(lane),
            _ => lane,
        }
    }

    /// Who drives on track lane `lane` in the run or heat under way, as it
    /// (in practice their stint) began: the starting driver of a team.
    pub(super) fn team_entry(&self, lane: usize) -> Option<LaneEntry> {
        match &self.heat {
            Some(Heat::Meeting {
                meeting, entrants, ..
            }) => heat_lane_entries(meeting, entrants, latest_heat(meeting))
                .get(lane)
                .cloned(),
            _ => self
                .run
                .as_ref()
                .and_then(|run| run.lanes.get(lane))
                .cloned(),
        }
    }

    /// The race team drivers change in: a race, or the heat of a race in
    /// heats under way; with how its lanes map to track lanes.
    pub(super) fn team_race(&self) -> Option<(&Race, Option<&Meeting>)> {
        match &self.heat {
            Some(Heat::Race { race, .. }) => Some((race, None)),
            Some(Heat::Meeting { meeting, .. }) => {
                meeting.heat_race().map(|race| (race, Some(&**meeting)))
            }
            _ => None,
        }
    }

    /// The lane of the team race (`team_race`) that track lane `lane` is.
    pub(super) fn race_lane(&self, lane: usize) -> Option<usize> {
        match self.team_race()? {
            (_, None) => Some(lane),
            (_, Some(meeting)) => {
                let index = meeting.current_heat()?;
                meeting.heats()[index]
                    .seats
                    .iter()
                    .position(|seat| seat.lane == lane)
            }
        }
    }

    /// How the race profile has team drivers change, in a race or the heat
    /// of a race in heats under way (`team_race`); `None` otherwise, where
    /// race control changes them by hand and no rule applies.
    fn change_settings(&self) -> Option<DriverChangeSettings> {
        self.team_race().map(|_| self.profile().driver_changes)
    }

    /// The race profile's plan of driver changes, in a race or the heat of
    /// a race in heats under way: `every` on the race clock after its last
    /// change (in a heat, counted from the heat's start), each team car not
    /// done goes to the next driver.
    fn change_plan(&self) -> Option<ChangePlan> {
        self.change_settings().and_then(|settings| settings.plan)
    }

    /// The car on `lane` made a pit stop at `at`: a planned change due
    /// waits for it if the race profile says so; never in a replay, which
    /// takes the change from the journal.
    pub(super) fn change_at_pit(&mut self, lane: usize, at: Timestamp) {
        if self.replay.is_some()
            || self.change_settings().map(|s| s.procedure) != Some(ChangeProcedure::Pit)
        {
            return;
        }
        let Some(plan) = self.change_plan() else {
            return;
        };
        let Some((race, _)) = self.team_race() else {
            return;
        };
        let clock = race.elapsed(at);
        let Some(entry) = self.team_entry(lane) else {
            return;
        };
        if let Some(next) = self.crews.planned(lane, &entry, plan.every)
            && clock >= next.at
        {
            let _ = self.change_driver_at(lane, next.driver, at);
        }
    }

    /// Checks the race profile's rules of driver changes: a stint too long
    /// while the race runs, too few changes and too small a share of a
    /// driver once a team's car is done. Each breach is logged, also in a
    /// replay, and warned of or punished.
    pub(super) fn check_change_rules(&mut self, now: Timestamp) {
        let Some(settings) = self.change_settings() else {
            return;
        };
        if settings.min_changes.is_none()
            && settings.max_stint.is_none()
            && settings.min_share.is_none()
        {
            return;
        }
        let Some((race, _)) = self.team_race() else {
            return;
        };
        let (clock, running) = (race.elapsed(now), race.state() == RaceState::Running);
        let heat_over = race.is_over();
        let snapshot = self.snapshot_at(now);
        let over = heat_over || snapshot.state == RaceStatus::Over;
        let mut breaches = Vec::new();
        for standing in &snapshot.standings {
            let lane = standing.lane;
            let Some(entry) = self.team_entry(lane) else {
                continue;
            };
            if entry.drivers.len() < 2 || standing.disqualified || standing.laps == 0 {
                continue;
            }
            let done = over || standing.finished;
            if let Some(rule) = settings.max_stint
                && running
                && !done
            {
                let start = self.crews.stint_start(lane);
                if clock.saturating_sub(start) > rule.limit
                    && self.crews.first(Notice::LongStint, lane, start)
                {
                    let driver = self
                        .crews
                        .current(lane, entry.driver.as_ref().map(|d| d.id));
                    breaches.push((lane, ChangeRuleDto::MaxStint, driver, rule.then));
                }
            }
            if !done || !self.crews.first(Notice::Done, lane, Duration::ZERO) {
                continue;
            }
            let end = match (self.team_race(), self.race_lane(lane)) {
                (Some((race, _)), Some(index)) if standing.finished => {
                    race.lap_clocks(index).last().copied().unwrap_or(clock)
                }
                _ => clock,
            };
            if let Some(rule) = settings.min_changes
                && self.crews.of(lane).len() < rule.limit as usize
            {
                breaches.push((lane, ChangeRuleDto::MinChanges, None, rule.then));
            }
            if let Some(rule) = settings.min_share {
                for (driver, time) in self.crews.driving_times(lane, &entry, end) {
                    if time.as_millis() * 100 < end.as_millis() * u128::from(rule.limit) {
                        breaches.push((lane, ChangeRuleDto::MinShare, Some(driver), rule.then));
                    }
                }
            }
        }
        for (lane, rule, driver, then) in breaches {
            self.breach(lane, rule, driver, then, now);
        }
    }

    /// The team on `lane` broke `rule` at `at`: logged, and warned of or
    /// punished as the race profile says (not again in a replay, which
    /// takes the penalty from the journal).
    fn breach(
        &mut self,
        lane: usize,
        rule: ChangeRuleDto,
        driver: Option<i64>,
        then: RuleBreach,
        at: Timestamp,
    ) {
        let kind = match rule {
            ChangeRuleDto::MinChanges => ResultEventKind::TooFewChanges,
            ChangeRuleDto::MaxStint => ResultEventKind::StintTooLong,
            ChangeRuleDto::MinShare => ResultEventKind::DrivingShareShort,
        };
        let moment = self.moment(at);
        self.log.note_driver(kind, lane, driver, &moment);
        match then {
            RuleBreach::Warn => {
                let driver = driver.and_then(|id| {
                    self.team_entry(lane)
                        .and_then(|entry| crews::team_driver(&entry, id).cloned())
                });
                self.say_now(AnnouncementDto::DriverChangeRule { lane, rule, driver });
            }
            RuleBreach::Penalty(penalty) if self.replay.is_none() => {
                let _ = self.penalize(lane, None, penalty, None, PenaltySource::DriverChanges, at);
            }
            RuleBreach::Penalty(_) => {}
        }
    }

    /// Warns of and makes the planned driver changes that are due; never
    /// in a replay, which takes them from the journal.
    pub(super) fn follow_change_plan(&mut self, now: Timestamp) {
        if self.replay.is_some() {
            return;
        }
        let Some(plan) = self.change_plan() else {
            return;
        };
        let clock = match self.team_race() {
            Some((race, _)) if race.state() == RaceState::Running => race.elapsed(now),
            _ => return,
        };
        for lane in 0..self.track.lanes.len() {
            let Some(entry) = self.team_entry(lane) else {
                continue;
            };
            let Some(next) = self.crews.planned(lane, &entry, plan.every) else {
                continue;
            };
            if self.lane_done(lane) {
                continue;
            }
            let pit = self.change_settings().map(|s| s.procedure) == Some(ChangeProcedure::Pit);
            if clock >= next.at && pit {
                if self.crews.first(Notice::Due, lane, next.at)
                    && let Some(driver) = crews::team_driver(&entry, next.driver).cloned()
                    && let Some(team) = entry.team.clone()
                {
                    self.say_now(AnnouncementDto::DriverChangeDue { lane, team, driver });
                }
            } else if clock >= next.at {
                let _ = self.change_driver_at(lane, next.driver, now);
            } else if !plan.warn.is_zero()
                && clock + plan.warn >= next.at
                && self.crews.first(Notice::Warning, lane, next.at)
                && let Some(driver) = crews::team_driver(&entry, next.driver).cloned()
                && let Some(team) = entry.team.clone()
            {
                let left = next.at - clock;
                self.say_now(AnnouncementDto::DriverChangeSoon {
                    lane,
                    team,
                    driver,
                    in_s: left.as_millis().div_ceil(1_000) as u64,
                });
            }
        }
    }

    /// `standings` with the planned driver change of each team lane.
    pub(super) fn with_next_changes(
        &self,
        mut standings: Vec<StandingDto>,
        state: RaceStatus,
        elapsed_ms: u64,
    ) -> Vec<StandingDto> {
        let Some(plan) = self.change_plan() else {
            return standings;
        };
        if !matches!(state, RaceStatus::Running | RaceStatus::Paused) {
            return standings;
        }
        let clock = Duration::from_millis(elapsed_ms);
        for standing in &mut standings {
            if standing.finished || standing.disqualified {
                continue;
            }
            let Some(entry) = self.team_entry(standing.lane) else {
                continue;
            };
            standing.next_change = self
                .crews
                .planned(standing.lane, &entry, plan.every)
                .and_then(|next| {
                    Some(NextChangeDto {
                        driver: crews::team_driver(&entry, next.driver)?.clone(),
                        in_ms: saturating_millis(next.at.saturating_sub(clock)),
                    })
                });
        }
        standings
    }

    /// Hands the car of the team on `lane` (from 0) to `driver`, one of the
    /// lane's drivers, during practice, a race or a mini race under way.
    pub fn change_driver(&mut self, lane: usize, driver: i64) -> Result<(), SessionError> {
        let now = self.now();
        self.change_driver_at(lane, driver, now)
    }

    pub(super) fn change_driver_at(
        &mut self,
        lane: usize,
        driver: i64,
        at: Timestamp,
    ) -> Result<(), SessionError> {
        let driven = match &self.heat {
            Some(Heat::Practice { practice, .. }) if practice.state() != RaceState::Over => {
                practice.laps(lane).len()
            }
            Some(Heat::Race { .. } | Heat::Meeting { .. }) => {
                let (race, _) = self.team_race().ok_or(SessionError::NotAllowed)?;
                // The cars stand once the time ran out for the metre lap.
                if matches!(race.state(), RaceState::Over | RaceState::TimeUp) {
                    return Err(SessionError::NotAllowed);
                }
                let index = self.race_lane(lane).ok_or(SessionError::UnknownLane)?;
                race.raw_laps(index).len()
            }
            _ => return Err(SessionError::NotAllowed),
        };
        let entry = self.team_entry(lane).ok_or(SessionError::UnknownLane)?;
        let entry = &entry;
        let starting = entry.driver.as_ref().map(|d| d.id);
        let Some(taking_over) = crews::team_driver(entry, driver).cloned() else {
            return Err(SessionError::UnknownDriver);
        };
        let row = self.crew_row(lane);
        if self.crews.current(row, starting) == Some(driver) {
            return Err(SessionError::NotAllowed);
        }
        let moment = self.moment(at);
        self.crews.change(
            row,
            DriverChange {
                at: Duration::from_millis(moment.elapsed_ms),
                lap: driven + 1,
                driver,
            },
        );
        self.journal(JournalEntry::DriverChange {
            lane,
            driver,
            at_ms: at.as_millis(),
            by: self.giver(),
        });
        self.concerns(Concern {
            lane: Some(lane + 1),
            driver: Some(taking_over.name.clone()),
            team: entry.team.as_ref().map(|team| team.name.clone()),
            ..Concern::default()
        });
        self.log
            .note_driver(ResultEventKind::DriverChange, lane, Some(driver), &moment);
        if let Some(ChangeProcedure::PowerOff { off }) = self.change_settings().map(|s| s.procedure)
        {
            self.crews
                .cut(lane, Duration::from_millis(moment.elapsed_ms) + off);
        }
        self.say_now(AnnouncementDto::DriverChange {
            lane,
            driver: taking_over,
        });
        Ok(())
    }
}
