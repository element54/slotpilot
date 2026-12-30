//! Starts: the start lights and their countdown, false starts, the
//! greens of a pursuit race, and reaction times.

use super::*;

impl Session {
    /// `standings` with each driver's reaction of the heat `heat` shown
    /// (`None` outside a race in heats), the best of them marked.
    pub(super) fn with_reactions(
        &self,
        mut standings: Vec<StandingDto>,
        heat: Option<usize>,
    ) -> Vec<StandingDto> {
        if self.heat.is_none() {
            return standings;
        }
        for standing in &mut standings {
            let driver = (heat, standing.lane);
            if let Some(reaction) = self.reactions.of(driver) {
                standing.reaction_ms = Some(reaction_ms(reaction.time));
                standing.reaction_at_ms = self
                    .reactions
                    .in_latest_start(driver)
                    .then_some(reaction.clock_ms);
            }
        }
        let best = standings.iter().filter_map(|s| s.reaction_ms).min();
        for standing in &mut standings {
            standing.best_reaction = best.is_some() && standing.reaction_ms == best;
        }
        standings
    }

    /// A start through a start mode went green at `go`: every driver of
    /// the run under way starts timing their reaction from it; in a
    /// pursuit race a lane with a start gap from its own green
    /// (`give_lane_greens`). A car that starts within a lap, where it
    /// stopped in the heat before, is not timed: how far it is from there
    /// to the line or a timing point says nothing about its driver.
    pub(super) fn begin_reactions(&mut self, go: Timestamp) {
        let lanes = self.track.lanes.len();
        let greens: Vec<_> = (0..lanes)
            .filter(|&lane| self.takes_part(lane) && !self.starts_within_lap(lane))
            .filter_map(|lane| {
                let green = self.start_gap(lane).is_zero().then_some(go);
                Some((lane, self.driving(lane)?.0, green))
            })
            .collect();
        self.reactions.start(lanes, greens);
    }

    /// Whether the car on track lane `lane` started the heat under way
    /// within a lap.
    fn starts_within_lap(&self, lane: usize) -> bool {
        match &self.heat {
            Some(Heat::Meeting { meeting, .. }) => meeting
                .current_heat()
                .is_some_and(|heat| meeting.starts_within_lap(heat, lane)),
            _ => false,
        }
    }

    /// Whether the next start begins a pursuit race: a race (not a mini
    /// race) under a race profile with a pursuit start, on a track that
    /// can switch each lane's power (not on a Control Unit, which stops
    /// every car at once: there everyone starts together).
    fn pursuit_next(&self) -> bool {
        self.kind == SessionKind::Race
            && self.profile().meeting.is_none()
            && self.profile().pursuit.is_some()
            && !self.on_control_unit()
    }

    /// Whether the track's main device is a Carrera Digital Control Unit:
    /// it runs the start lights itself (every start and resume counts down
    /// on them, whatever the race profile's start modes), stops every car
    /// at once and switches no single lane's power.
    pub(super) fn on_control_unit(&self) -> bool {
        self.track.on_control_unit()
    }

    /// The start gap of every track lane for a pursuit race about to
    /// begin, from the best laps of the last qualifying of the drivers at
    /// the controllers and the laps of the race (lanes without a driver
    /// none); empty for any other run.
    pub(super) fn pursuit_gaps(&self) -> Vec<Duration> {
        let profile = self.profile();
        let (Some(rules), RaceMode::Laps(laps)) = (profile.pursuit, profile.rules.mode) else {
            return Vec::new();
        };
        if !self.pursuit_next() {
            return Vec::new();
        }
        let lanes = self.track.lanes.len();
        let driven: Vec<(usize, i64)> = (0..lanes)
            .filter_map(|lane| Some((lane, self.lane_entries.get(lane)?.driver.as_ref()?.id)))
            .collect();
        let best: Vec<Option<Duration>> = driven
            .iter()
            .map(|(_, id)| {
                self.qualifying_best
                    .get(id)
                    .map(|&ms| Duration::from_millis(ms))
            })
            .collect();
        let mut gaps = vec![Duration::ZERO; lanes];
        for ((lane, _), gap) in driven.iter().zip(pursuit::gaps(&best, laps, &rules)) {
            gaps[*lane] = gap;
        }
        gaps
    }

    /// Whether race control is told that the next start, a pursuit race,
    /// has no best lap from a qualifying for any driver at the
    /// controllers, so everyone starts together.
    pub(super) fn pursuit_without_qualifying(&self) -> bool {
        self.in_setup()
            && self.pursuit_next()
            && !self.lane_entries.iter().any(|entry| {
                entry
                    .driver
                    .as_ref()
                    .is_some_and(|driver| self.qualifying_best.contains_key(&driver.id))
            })
    }

    /// In setup before a pursuit race, the start gap each lane with a
    /// driver would get if it started now, from `pursuit_gaps` as the
    /// start takes them, with the driver's best qualifying lap; empty
    /// otherwise.
    pub(super) fn pursuit_preview(&self) -> Vec<PursuitGapDto> {
        if !self.in_setup() {
            return Vec::new();
        }
        self.pursuit_gaps()
            .into_iter()
            .enumerate()
            .filter_map(|(lane, gap)| {
                let driver = self.lane_entries.get(lane)?.driver.as_ref()?;
                Some(PursuitGapDto {
                    lane,
                    gap_ms: saturating_millis(gap),
                    best_ms: self.qualifying_best.get(&driver.id).copied(),
                })
            })
            .collect()
    }

    /// How long after the first green, in running time, track lane `lane`
    /// of a pursuit race under way gets its own; zero otherwise.
    fn start_gap(&self, lane: usize) -> Duration {
        match &self.heat {
            Some(Heat::Race { race, .. }) => race.start_gap(lane),
            _ => Duration::ZERO,
        }
    }

    /// The running time left at `now` until track lane `lane` of a pursuit
    /// race under way gets its own green; `None` once it has, and
    /// otherwise.
    pub(super) fn green_in(&self, lane: usize, now: Timestamp) -> Option<Duration> {
        match &self.heat {
            Some(Heat::Race { race, .. }) if !race.is_over() => {
                Some(race.green_in(lane, now)).filter(|left| !left.is_zero())
            }
            _ => None,
        }
    }

    /// In a pursuit race, gives each lane whose own green came by `now` its
    /// green, in the order they came: announced (`lane_go`), logged
    /// (`lane_green`) at the green, and its reaction timed from it. Called
    /// before anything else at `now`, live and in a replay alike, so both
    /// give the same greens at the same times.
    pub(super) fn give_lane_greens(&mut self, now: Timestamp) {
        let Some(Heat::Race { race, .. }) = &self.heat else {
            return;
        };
        let mut due: Vec<(Timestamp, usize)> = (0..self.track.lanes.len())
            .filter(|&lane| !race.start_gap(lane).is_zero() && !self.greens_given.contains(&lane))
            .filter_map(|lane| Some((race.green_at(lane).filter(|&at| at <= now)?, lane)))
            .collect();
        due.sort_unstable();
        for (green, lane) in due {
            self.greens_given.push(lane);
            self.log_event(ResultEventKind::LaneGreen, Some(lane), green, false);
            self.say(AnnouncementDto::LaneGo { lane }, green);
            self.reactions.go(lane, green);
        }
    }

    /// In a pursuit race, the car on track lane `lane` passed at `at`
    /// before its own green, after the first: a false start. The race is
    /// under way, so it is reported, not called off, with the race
    /// profile's false-start penalty unless the lane has one from the
    /// countdown already; once per lane. The pass does not count.
    pub(super) fn early(&mut self, lane: usize, at: Timestamp) {
        if self.early_lanes.contains(&lane) {
            return;
        }
        self.early_lanes.push(lane);
        self.log_event(ResultEventKind::FalseStart, Some(lane), at, false);
        self.say(
            AnnouncementDto::FalseStart {
                lane,
                aborted: false,
            },
            at,
        );
        // A replay takes the penalty from the journal.
        let Some(penalty) = self.profile().penalties.false_start else {
            return;
        };
        let had_one = self.penalty_views().iter().any(|view| {
            view.lane == lane
                && self
                    .penalty_meta
                    .get(&(view.heat, view.record.id.0))
                    .is_some_and(|meta| meta.source == PenaltySource::FalseStart)
        });
        if self.replay.is_none()
            && !had_one
            && let Some(row) = self.row_of_lane(lane)
        {
            let _ = self.penalize(row, None, penalty, None, PenaltySource::FalseStart, at);
        }
    }

    /// Whether someone drives on track lane `lane` in the run, heat or
    /// qualifying run under way, so the start waits for their reaction.
    fn takes_part(&self, lane: usize) -> bool {
        match &self.heat {
            Some(Heat::Race { race, .. }) => !race.left_out(lane),
            Some(Heat::Meeting { .. } | Heat::Qualifying { .. }) => self.driving(lane).is_some(),
            Some(Heat::Practice { .. }) | None => false,
        }
    }

    /// The car on track lane `lane` passed start/finish or a timing point
    /// at `at` (`moment`): the reaction of its driver, if it is their
    /// first pass after the green, is kept and logged.
    pub(super) fn reacted(&mut self, lane: usize, at: Timestamp, moment: &Moment) {
        let Some((driver, time)) = self.reactions.pass(lane, at) else {
            return;
        };
        self.reactions.keep(
            driver,
            Reaction {
                time,
                clock_ms: moment.elapsed_ms,
            },
        );
        // Named as other race events: in qualifying by the lane whose
        // driver it is.
        self.log.reaction(driver.1, time, moment);
    }

    /// Announces the best start of the latest start once it is due at
    /// `now`.
    pub(super) fn announce_best_start(&mut self, now: Timestamp) {
        if self.heat.is_none() {
            return;
        }
        if let Some(Some((driver, time))) = self.reactions.best_start_due(now) {
            self.say(
                AnnouncementDto::BestStart {
                    lane: driver.1,
                    reaction_ms: reaction_ms(time),
                },
                now,
            );
        }
    }

    /// The countdown of the start lights was called off at `at`.
    pub(super) fn countdown_aborted(&mut self, at: Timestamp) {
        self.log_event(ResultEventKind::CountdownAborted, None, at, true);
        self.check_power(at, true);
    }

    /// The start mode `command` waits for under the race profile, if any.
    /// On a Control Unit every start but practice's and every resume counts
    /// down on its own start lights, shown as five-light start lights.
    pub(super) fn start_mode(&self, command: Command) -> Option<StartMode> {
        if self.on_control_unit() {
            return match (command, &self.heat) {
                (Command::Start, None) => {
                    (self.kind != SessionKind::Practice).then_some(StartMode::F1)
                }
                (Command::Start, Some(Heat::Meeting { .. } | Heat::Qualifying { .. }))
                | (Command::Resume, Some(_)) => Some(StartMode::F1),
                _ => None,
            };
        }
        let lights = self.profile().start_lights?;
        match (command, &self.heat) {
            (Command::Start, None) => match self.kind {
                SessionKind::Race | SessionKind::Mini => lights.race,
                SessionKind::Qualifying => lights.qualifying,
                SessionKind::Practice => None,
            },
            (Command::Start, Some(Heat::Meeting { .. })) => lights.race,
            (Command::Start, Some(Heat::Qualifying { .. })) => lights.qualifying,
            (Command::Resume, Some(heat)) if heat.kind() != SessionKind::Practice => lights.resume,
            _ => None,
        }
    }

    /// Whether `command`, a start or resume, would be accepted now, so it
    /// is refused before the countdown rather than after it.
    pub(super) fn check_start(&self, command: Command) -> Result<(), SessionError> {
        let state = self.snapshot().state;
        match (command, &self.heat) {
            (Command::Start, None) => match self.kind {
                SessionKind::Qualifying => self.plan_qualifying().map(drop),
                SessionKind::Race if self.profile().meeting.is_some() => {
                    match self.start_order().len() {
                        0 => Err(SessionError::NoEntrants),
                        count => self.plan_meeting(count).map(drop),
                    }
                }
                SessionKind::Race | SessionKind::Mini | SessionKind::Practice => Ok(()),
            },
            (Command::Start, Some(_)) if state == RaceStatus::BetweenRuns => Ok(()),
            (Command::Resume, Some(_)) if state == RaceStatus::Paused => Ok(()),
            _ => Err(SessionError::NotAllowed),
        }
    }

    /// Lets the start lights go out once their time has come at `now`:
    /// the waiting command takes effect when they went out.
    pub(super) fn advance(&mut self, now: Timestamp) {
        let Some(go) = self.countdown.as_ref().and_then(|c| c.lights.out_by(now)) else {
            return;
        };
        let Some(countdown) = self.countdown.take() else {
            return;
        };
        if !countdown.false_starts.is_empty() {
            self.false_starts_shown = Some((countdown.false_starts, go + FALSE_START_SHOWN));
        }
        // It was checked when the countdown began, and nothing that could
        // change that is allowed while it runs.
        let _ = self.lights_go_out(countdown.command, countdown.by, go);
    }

    /// The start lights went out (or race control started at once) at
    /// `go`: `command`, given by `by`, takes effect then.
    pub(super) fn lights_go_out(
        &mut self,
        command: Command,
        by: Option<CommandGiver>,
        go: Timestamp,
    ) -> Result<(), SessionError> {
        self.lights_out = Some(go);
        self.log_event(ResultEventKind::LightsOut, None, go, true);
        let outcome = self.acting_as(by, |session| session.execute(command, go));
        if outcome.is_ok() && command == Command::Start {
            self.unattended(|session| session.give_pending_penalties(go));
        }
        outcome
    }

    /// A car passed start/finish on `lane` at `at`: a false start while
    /// the service's own start lights count down, unless they just went
    /// out. A controller with start lights of its own says so itself.
    ///
    /// A countdown to resume may begin while the cars still roll out, e.g.
    /// after a chaos switch that was on only for a moment: for as long
    /// after the pause began as the race profile says, a pass is none.
    pub(super) fn false_start(&mut self, lane: usize, at: Timestamp) {
        let roll_out = self
            .profile()
            .start_lights
            .map_or(Duration::ZERO, |lights| lights.roll_out);
        let rolling_out = self
            .paused_at
            .and_then(|paused| at.since(paused))
            .is_some_and(|since| since < roll_out);
        if self.countdown.as_ref().is_some_and(|c| {
            matches!(c.lights, Sequence::Own(_)) && !(c.command == Command::Resume && rolling_out)
        }) {
            self.judge_false_start(lane, at);
        }
    }

    /// The car on `lane` moved at `at` before the start lights went out.
    fn judge_false_start(&mut self, lane: usize, at: Timestamp) {
        let named = self.row_named(lane);
        let false_start_penalty = self.profile().penalties.false_start;
        let rule = self
            .profile()
            .start_lights
            .map_or(FalseStart::Abort, |lights| lights.false_start);
        let counting = self.countdown.as_ref();
        let Some((command, known)) = counting
            .filter(|c| c.lights.out_by(at).is_none())
            .map(|c| (c.command, c.false_starts.contains(&lane)))
        else {
            return;
        };
        // Only before a start, and once per lane.
        if let Some(penalty) = false_start_penalty
            && command == Command::Start
            && !self.pending_penalties.iter().any(|p| p.lane == lane)
        {
            let pending = PendingPenalty {
                lane,
                penalty,
                source: PenaltySource::FalseStart,
                shared: false,
            };
            self.wait_for_start(pending, at);
        }
        match rule {
            FalseStart::Abort => {
                self.countdown = None;
                self.false_starts_shown = Some((vec![lane], at + FALSE_START_SHOWN));
                self.log_event(ResultEventKind::FalseStart, Some(lane), at, true);
                self.say(
                    AnnouncementDto::FalseStart {
                        lane: named,
                        aborted: true,
                    },
                    at,
                );
                self.countdown_aborted(at);
            }
            FalseStart::Report if !known => {
                if let Some(countdown) = &mut self.countdown {
                    countdown.false_starts.push(lane);
                }
                self.log_event(ResultEventKind::FalseStart, Some(lane), at, true);
                self.say(
                    AnnouncementDto::FalseStart {
                        lane: named,
                        aborted: false,
                    },
                    at,
                );
            }
            FalseStart::Report => {}
        }
    }

    /// The controller's own start lights show `red` red lights.
    pub(super) fn controller_lights(&mut self, red: u8, at: Timestamp) {
        let at = self.shifted(at);
        if let Some(Countdown {
            lights: Sequence::Controller { red: shown, out },
            ..
        }) = &mut self.countdown
            && out.is_none_or(|out| at < out)
        {
            *shown = red.min(slotpilot_core::start_lights::RED_LIGHTS);
        }
    }

    /// The controller's own start lights went out at `at`: the start.
    pub(super) fn controller_lights_out(&mut self, at: Timestamp) {
        let at = self.shifted(at);
        if let Some(Countdown {
            lights: Sequence::Controller { out, .. },
            ..
        }) = &mut self.countdown
        {
            out.get_or_insert(at);
        }
        let now = self.now().max(at);
        self.advance(now);
        self.check_power(now, false);
    }

    /// The controller's own start lights caught the car of `lane` moving
    /// early. One that does not say which car (a Control Unit) calls the
    /// countdown off and counts down again, without a penalty
    /// ([`Self::count_down_again`]).
    pub(super) fn controller_false_start(&mut self, lane: Option<usize>, at: Timestamp) {
        let at = self.shifted(at);
        let Some(lane) = lane else {
            self.count_down_again(at);
            return;
        };
        if self
            .countdown
            .as_ref()
            .is_some_and(|c| matches!(c.lights, Sequence::Controller { .. }))
        {
            self.judge_false_start(lane, at);
            self.check_power(at, false);
        }
    }

    /// The controller's own start lights caught a car moving early at `at`
    /// without saying which: the countdown is called off and begins again
    /// at once, as the controller's lights begin again (a Control Unit's,
    /// pressed back to all reds and on to the countdown by its start key).
    /// Nobody is penalized: race control may still give a penalty by hand.
    fn count_down_again(&mut self, at: Timestamp) {
        let Some(countdown) = self.countdown.as_mut().filter(|countdown| {
            matches!(countdown.lights, Sequence::Controller { .. })
                && countdown.lights.out_by(at).is_none()
        }) else {
            return;
        };
        countdown.lights = Sequence::Controller { red: 0, out: None };
        self.log_event(ResultEventKind::FalseStart, None, at, true);
        self.say(AnnouncementDto::FalseStartRestart, at);
        self.countdown_aborted(at);
        self.log_event(ResultEventKind::Countdown, None, at, true);
    }

    /// The lamps of the start lights at the track right now, for each
    /// type of light: each shows the start mode as far as its type can
    /// (else it stays dark), the pause with yellow flashing unless the
    /// track profile wants it steady. All off when the track has none.
    pub fn lamps(&self) -> Lights {
        // Whether yellow flashes is as the first light says, the main
        // device's if it has one.
        let main = self.track.main_device();
        let others = self.track.devices.iter().filter(|device| !device.main);
        let first = std::iter::once(main)
            .chain(others)
            .find_map(|device| device.start_lights.first());
        // The light its connection names (a Bepfe-Impulselektronik's) has
        // no yellow.
        let own =
            |device: &slotpilot_store::DeviceProfile| device.connection.own_start_light().is_some();
        let yellow_blinks = match first {
            Some(light) => light.yellow_blinks(),
            None if self.track.devices.iter().any(own) => false,
            None => return Lights::default(),
        };
        let now = self.now();
        let state = self.heat.as_ref().map_or(RaceStatus::Setup, Heat::status);
        let Some(shown) = self.lights_shown(state, now) else {
            return Lights::default();
        };
        let flash_on = (now.since_origin().as_millis() / FLASH_MS).is_multiple_of(2);
        let pause = shown.pause && (!yellow_blinks || flash_on);
        Lights {
            f1: shown.lamps(LightType::F1, pause),
            traffic_light: shown.lamps(LightType::TrafficLight, pause),
            drag_tree: shown.lamps(LightType::DragTree, pause),
        }
    }

    /// The start lights while they count down, show green after a start
    /// or false starts red, or yellow during a pause; `None` otherwise and
    /// when the race profile has none.
    pub(super) fn start_lights_dto(
        &self,
        state: RaceStatus,
        now: Timestamp,
    ) -> Option<StartLightsDto> {
        let shown = self.lights_shown(state, now)?;
        let false_start_rows = self.rows_named(&shown.false_starts);
        Some(StartLightsDto {
            false_start_rows,
            ..shown.dto()
        })
    }

    /// What the start lights show at `now`, see [`Self::start_lights_dto`].
    fn lights_shown(&self, state: RaceStatus, now: Timestamp) -> Option<LightsShown> {
        // A Control Unit's lights are there whatever the race profile says.
        if !self.on_control_unit() {
            self.profile().start_lights?;
        }
        if let Some(countdown) = &self.countdown {
            // Green from the moment the lights go out, even before the
            // start is applied.
            return Some(LightsShown {
                mode: countdown.lights.shown_mode(countdown.mode),
                phase: Some(countdown.lights.phase(now)),
                counting: countdown.lights.out_by(now).is_none(),
                pause: false,
                false_starts: countdown.false_starts.clone(),
            });
        }
        let out = self
            .lights_out
            .filter(|&out| state == RaceStatus::Running && green(out, now));
        let pause = state == RaceStatus::Paused
            && self
                .heat
                .as_ref()
                .is_some_and(|heat| heat.kind() != SessionKind::Practice);
        let false_starts = match &self.false_starts_shown {
            Some((lanes, until)) if now < *until => lanes.clone(),
            _ => Vec::new(),
        };
        if out.is_none() && !pause && false_starts.is_empty() {
            return None;
        }
        let mode = if pause {
            self.paused_mode()
        } else {
            self.lights_mode
        };
        let phase = out
            .and_then(|out| now.since(out))
            .map(|since| Phase::Go { since });
        Some(LightsShown {
            mode,
            phase,
            counting: false,
            pause,
            false_starts,
        })
    }

    /// The start mode a pause shows: the one the run was started with,
    /// else the one it resumes with, else the five-light start. A
    /// controller's own start lights show as five-light start lights.
    fn paused_mode(&self) -> StartMode {
        let Some(lights) = self.profile().start_lights else {
            return StartMode::F1;
        };
        if self.devices.features().own_start_lights || self.on_control_unit() {
            return StartMode::F1;
        }
        let started = match self.heat.as_ref().map(Heat::kind) {
            Some(SessionKind::Qualifying) => lights.qualifying,
            Some(SessionKind::Practice) | None => None,
            Some(SessionKind::Race | SessionKind::Mini) => lights.race,
        };
        started.or(lights.resume).unwrap_or(StartMode::F1)
    }
}
