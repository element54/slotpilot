//! The race session: holds the profiles and what runs (practice,
//! qualifying or a race), applies race control commands and track events,
//! and describes it all for the browsers.

use std::sync::Arc;
use std::time::Duration;

use slotpilot_cc::{Controller, TrackEvent};
use slotpilot_core::{
    Announcement, Announcer, Gap, ParticipantId, Practice, PracticeEnd, PracticeRanking,
    Qualifying, QualifyingFormat, QualifyingLength, QualifyingState, Race, RaceMode, RaceState,
    Standing, Timestamp,
};
use slotpilot_store::{QualifyingStyle, RaceProfile, TrackProfile};

use crate::protocol::{
    AnnouncementDto, GapDto, LaneDto, LaneEntry, Mode, PracticeDto, ProfileLists, ProfileRef,
    QualifyingDto, RaceStatus, RankingDto, SessionKind, Snapshot, StandingDto, TrackDto,
};

/// A race control command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Start the chosen kind; in qualifying between runs, the next run.
    Start,
    Pause,
    Resume,
    /// End with a result.
    End,
    /// End the current qualifying run early.
    EndRun,
    /// Throw the race away without a result and go back to setup.
    Discard,
    /// Begin the same race from scratch.
    Restart,
}

/// Why the session refused a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionError {
    /// The request does not fit the current race state.
    NotAllowed,
    /// No profile with that identifier.
    UnknownProfile,
    /// At least one track and one race profile are needed.
    NoProfiles,
    /// The race profile names a lane the track does not have.
    UnknownLane,
}

/// What runs.
enum Heat {
    Practice(Practice),
    Qualifying(Qualifying),
    Race { race: Race, announcer: Announcer },
}

impl Heat {
    fn kind(&self) -> SessionKind {
        match self {
            Heat::Practice(_) => SessionKind::Practice,
            Heat::Qualifying(_) => SessionKind::Qualifying,
            Heat::Race { .. } => SessionKind::Race,
        }
    }
}

pub struct Session {
    controller: Arc<dyn Controller>,
    tracks: Vec<TrackProfile>,
    races: Vec<RaceProfile>,
    /// The chosen profiles, used by the current or next race.
    track: TrackProfile,
    race_profile: RaceProfile,
    /// What the next start begins.
    kind: SessionKind,
    /// What runs; `None` in setup.
    heat: Option<Heat>,
    /// Drivers and cars by lane; lanes past the end have none.
    lane_entries: Vec<LaneEntry>,
    /// Race events not yet sent to the browsers.
    announcements: Vec<AnnouncementDto>,
}

impl Session {
    /// A session in setup, with the first profile of each list chosen.
    pub fn new(
        controller: Arc<dyn Controller>,
        tracks: Vec<TrackProfile>,
        races: Vec<RaceProfile>,
    ) -> Result<Self, SessionError> {
        let (Some(track), Some(race_profile)) = (tracks.first(), races.first()) else {
            return Err(SessionError::NoProfiles);
        };
        Ok(Self {
            track: track.clone(),
            race_profile: race_profile.clone(),
            controller,
            tracks,
            races,
            kind: SessionKind::Race,
            heat: None,
            lane_entries: Vec::new(),
            announcements: Vec::new(),
        })
    }

    /// Chooses what the next start begins. Only in setup.
    pub fn select_kind(&mut self, kind: SessionKind) -> Result<(), SessionError> {
        self.ensure_setup()?;
        self.kind = kind;
        Ok(())
    }

    /// The race events since the last call, oldest first.
    pub fn take_announcements(&mut self) -> Vec<AnnouncementDto> {
        std::mem::take(&mut self.announcements)
    }

    /// Lets time pass: a time race may run out without a pass.
    pub fn tick(&mut self) {
        self.observe(self.controller.now());
    }

    /// Collects what happened in a race since the last look.
    fn observe(&mut self, now: Timestamp) {
        if let Some(Heat::Race { race, announcer }) = &mut self.heat {
            let events = announcer.observe(race, now);
            self.announcements
                .extend(events.into_iter().map(announcement_dto));
        }
    }

    /// Sets who drives what on each lane, as the browsers should show it.
    pub fn set_lane_entries(&mut self, entries: Vec<LaneEntry>) {
        self.lane_entries = entries;
    }

    /// Chooses the track profile for the next race. Only in setup.
    pub fn select_track(&mut self, id: &str) -> Result<(), SessionError> {
        self.ensure_setup()?;
        self.track = find(&self.tracks, id, |p| &p.id)?.clone();
        Ok(())
    }

    /// Chooses the race profile for the next race. Only in setup.
    pub fn select_race(&mut self, id: &str) -> Result<(), SessionError> {
        self.ensure_setup()?;
        self.race_profile = find(&self.races, id, |p| &p.id)?.clone();
        Ok(())
    }

    /// Replaces the profiles, e.g. after reading the files again. Only in
    /// setup. The chosen profiles stay chosen if they still exist.
    pub fn set_profiles(
        &mut self,
        tracks: Vec<TrackProfile>,
        races: Vec<RaceProfile>,
    ) -> Result<(), SessionError> {
        self.ensure_setup()?;
        let (Some(first_track), Some(first_race)) = (tracks.first(), races.first()) else {
            return Err(SessionError::NoProfiles);
        };
        self.track = find(&tracks, &self.track.id, |p| &p.id)
            .unwrap_or(first_track)
            .clone();
        self.race_profile = find(&races, &self.race_profile.id, |p| &p.id)
            .unwrap_or(first_race)
            .clone();
        self.tracks = tracks;
        self.races = races;
        Ok(())
    }

    /// The ids of the chosen track and race profile.
    pub fn chosen_profiles(&self) -> (&str, &str) {
        (&self.track.id, &self.race_profile.id)
    }

    /// Whether nothing runs, so profiles and lanes may change.
    pub fn in_setup(&self) -> bool {
        self.heat.is_none()
    }

    fn ensure_setup(&self) -> Result<(), SessionError> {
        if self.in_setup() {
            Ok(())
        } else {
            Err(SessionError::NotAllowed)
        }
    }

    /// Applies a race control command at the controller's current time.
    pub fn command(&mut self, command: Command) -> Result<(), SessionError> {
        let now = self.controller.now();
        let Some(heat) = &mut self.heat else {
            return match command {
                Command::Start => {
                    self.heat = Some(self.begin(self.kind, now, false)?);
                    Ok(())
                }
                _ => Err(SessionError::NotAllowed),
            };
        };
        match (command, heat) {
            (Command::Restart, heat) => {
                let kind = heat.kind();
                self.heat = Some(self.begin(kind, now, true)?);
                return Ok(());
            }
            (Command::Discard, _) => {
                if let Some(Heat::Race { announcer, .. }) = self.heat.take() {
                    let events = announcer.discard();
                    self.announcements
                        .extend(events.into_iter().map(announcement_dto));
                }
                return Ok(());
            }
            (Command::Start, Heat::Qualifying(q)) => q.start_run(now).map_err(refused)?,
            (Command::Pause, Heat::Qualifying(q)) => q.pause(now).map_err(refused)?,
            (Command::Resume, Heat::Qualifying(q)) => q.resume(now).map_err(refused)?,
            (Command::EndRun, Heat::Qualifying(q)) => q.end_run(now).map_err(refused)?,
            (Command::End, Heat::Qualifying(q)) => q.end(now).map_err(refused)?,
            (Command::Pause, Heat::Practice(p)) => p.pause(now).map_err(refused)?,
            (Command::Resume, Heat::Practice(p)) => p.resume(now).map_err(refused)?,
            (Command::End, Heat::Practice(p)) => p.end(now).map_err(refused)?,
            (Command::Pause, Heat::Race { race, .. }) => race.pause(now).map_err(refused)?,
            (Command::Resume, Heat::Race { race, .. }) => race.resume(now).map_err(refused)?,
            (Command::End, Heat::Race { race, .. }) => race.end(now).map_err(refused)?,
            (Command::Start | Command::EndRun, _) => return Err(SessionError::NotAllowed),
        }
        self.observe(now);
        Ok(())
    }

    /// Begins `kind` at `now` with the chosen profiles; `restart` if it
    /// replaces one of the same kind.
    fn begin(
        &mut self,
        kind: SessionKind,
        now: Timestamp,
        restart: bool,
    ) -> Result<Heat, SessionError> {
        let track = self.track.settings();
        Ok(match kind {
            SessionKind::Practice => Heat::Practice(Practice::start(
                track,
                self.race_profile.practice_rules(),
                now,
            )),
            SessionKind::Qualifying => {
                let mut qualifying = Qualifying::new(
                    track,
                    self.race_profile.qualifying_rules(),
                    self.qualifying_format()?,
                )
                .map_err(|_| SessionError::UnknownLane)?;
                qualifying
                    .start_run(now)
                    .map_err(|_| SessionError::NotAllowed)?;
                Heat::Qualifying(qualifying)
            }
            SessionKind::Race => {
                let race = Race::start(track, self.race_profile.rules.clone(), now);
                let (announcer, events) = if restart {
                    Announcer::restart(&race)
                } else {
                    Announcer::start(&race)
                };
                self.announcements
                    .extend(events.into_iter().map(announcement_dto));
                Heat::Race { race, announcer }
            }
        })
    }

    /// Who drives in qualifying. Participants are named by the lane whose
    /// driver they are: everyone at once on their own lane, or one after
    /// another the lanes that have a driver (every lane if none has).
    fn qualifying_format(&self) -> Result<QualifyingFormat, SessionError> {
        let lanes = self.track.lanes.len();
        let participant = |lane: usize| ParticipantId(lane as u32);
        Ok(match self.race_profile.qualifying.style {
            QualifyingStyle::Simultaneous => QualifyingFormat::Simultaneous {
                lanes: (0..lanes).map(|lane| Some(participant(lane))).collect(),
            },
            QualifyingStyle::OneAtATime { lane } => {
                if lane >= lanes {
                    return Err(SessionError::UnknownLane);
                }
                let with_driver: Vec<usize> = (0..lanes)
                    .filter(|&lane| {
                        self.lane_entries
                            .get(lane)
                            .is_some_and(|entry| entry.driver.is_some())
                    })
                    .collect();
                let order = if with_driver.is_empty() {
                    (0..lanes).collect()
                } else {
                    with_driver
                };
                QualifyingFormat::OneAtATime {
                    lane,
                    order: order.into_iter().map(participant).collect(),
                }
            }
        })
    }

    pub fn track_event(&mut self, event: TrackEvent) {
        match event {
            TrackEvent::Pass { lane, at } => {
                match &mut self.heat {
                    None => return,
                    Some(Heat::Practice(practice)) => {
                        practice.record(lane, at);
                    }
                    Some(Heat::Qualifying(qualifying)) => {
                        qualifying.record(lane, at);
                    }
                    Some(Heat::Race { race, .. }) => {
                        race.record(lane, at);
                    }
                }
                self.observe(at);
            }
        }
    }

    /// The race as the browsers see it, at the controller's current time.
    pub fn snapshot(&self) -> Snapshot {
        let now = self.controller.now();
        let (state, elapsed_ms, standings) = match &self.heat {
            None => (
                RaceStatus::Setup,
                0,
                (0..self.track.lanes.len()).map(empty_standing).collect(),
            ),
            Some(Heat::Practice(practice)) => (
                status(practice.state()),
                millis(practice.elapsed(now)),
                practice
                    .standings()
                    .iter()
                    .map(|s| StandingDto {
                        lane: s.lane,
                        laps: s.laps,
                        last_lap_ms: s.last_lap.map(millis),
                        best_lap_ms: s.best_lap.map(millis),
                        finished: s.finished,
                        gap: None,
                    })
                    .collect(),
            ),
            Some(Heat::Qualifying(qualifying)) => (
                match qualifying.state() {
                    QualifyingState::BetweenRuns => RaceStatus::BetweenRuns,
                    QualifyingState::Running => RaceStatus::Running,
                    QualifyingState::Paused => RaceStatus::Paused,
                    QualifyingState::Over => RaceStatus::Over,
                },
                millis(qualifying.run_elapsed(now)),
                qualifying
                    .standings()
                    .iter()
                    .map(|s| StandingDto {
                        lane: s.participant.0 as usize,
                        laps: s.laps,
                        last_lap_ms: s.last_lap.map(millis),
                        best_lap_ms: s.best_lap.map(millis),
                        finished: false,
                        gap: None,
                    })
                    .collect(),
            ),
            Some(Heat::Race { race, .. }) => (
                status(race.state()),
                millis(race.elapsed(now)),
                race.standings().iter().map(standing_dto).collect(),
            ),
        };
        let profile = &self.race_profile;
        Snapshot {
            kind: self.heat.as_ref().map_or(self.kind, Heat::kind),
            state,
            track: TrackDto {
                id: self.track.id.clone(),
                name: self.track.name.clone(),
                lanes: self
                    .track
                    .lanes
                    .iter()
                    .enumerate()
                    .map(|(index, lane)| {
                        let entry = self.lane_entries.get(index).cloned().unwrap_or_default();
                        LaneDto {
                            name: lane.name.clone(),
                            color: lane.color.clone(),
                            driver: entry.driver,
                            car: entry.car,
                        }
                    })
                    .collect(),
            },
            race_profile: profile_ref(&self.race_profile.id, &self.race_profile.name),
            mode: mode(self.race_profile.rules.mode),
            elapsed_ms,
            standings,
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
            practice: PracticeDto {
                ranking: match profile.practice.ranking {
                    PracticeRanking::BestLap => RankingDto::BestLap,
                    PracticeRanking::Laps => RankingDto::Laps,
                },
                time_limit_ms: match profile.practice.end {
                    PracticeEnd::Open => None,
                    PracticeEnd::TimeLimit(limit) => Some(millis(limit)),
                },
            },
            qualifying: QualifyingDto {
                length: match profile.qualifying.length {
                    QualifyingLength::Laps(laps) => Mode::Laps { laps },
                    QualifyingLength::Time(duration) => Mode::Time {
                        duration_ms: millis(duration),
                    },
                },
                lane: match profile.qualifying.style {
                    QualifyingStyle::Simultaneous => None,
                    QualifyingStyle::OneAtATime { lane } => Some(lane),
                },
                run: match &self.heat {
                    Some(Heat::Qualifying(qualifying)) => qualifying
                        .run_participants()
                        .iter()
                        .map(|p| p.0 as usize)
                        .collect(),
                    _ => Vec::new(),
                },
            },
        }
    }
}

/// A command the race logic refused, whatever its reason.
fn refused<E>(_: E) -> SessionError {
    SessionError::NotAllowed
}

fn find<'a, T>(
    profiles: &'a [T],
    id: &str,
    id_of: impl Fn(&T) -> &String,
) -> Result<&'a T, SessionError> {
    profiles
        .iter()
        .find(|profile| id_of(profile) == id)
        .ok_or(SessionError::UnknownProfile)
}

fn profile_ref(id: &str, name: &str) -> ProfileRef {
    ProfileRef {
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

fn empty_standing(lane: usize) -> StandingDto {
    StandingDto {
        lane,
        laps: 0,
        last_lap_ms: None,
        best_lap_ms: None,
        finished: false,
        gap: None,
    }
}

fn standing_dto(standing: &Standing) -> StandingDto {
    StandingDto {
        lane: standing.lane,
        laps: standing.laps,
        last_lap_ms: standing.last_lap.map(millis),
        best_lap_ms: standing.best_lap.map(millis),
        finished: standing.finished,
        gap: standing.gap.map(|gap| match gap {
            Gap::Laps(laps) => GapDto::Laps { laps },
            Gap::Time(time) => GapDto::Time { ms: millis(time) },
        }),
    }
}

fn mode(mode: RaceMode) -> Mode {
    match mode {
        RaceMode::Laps(laps) => Mode::Laps { laps },
        RaceMode::Time(duration) => Mode::Time {
            duration_ms: millis(duration),
        },
    }
}

fn announcement_dto(event: Announcement) -> AnnouncementDto {
    match event {
        Announcement::RaceStarted => AnnouncementDto::RaceStarted,
        Announcement::RaceRestarted => AnnouncementDto::RaceRestarted,
        Announcement::RacePaused => AnnouncementDto::RacePaused,
        Announcement::RaceResumed => AnnouncementDto::RaceResumed,
        Announcement::RaceDiscarded => AnnouncementDto::RaceDiscarded,
        Announcement::TimeUp => AnnouncementDto::TimeUp,
        Announcement::RaceOver { winner } => AnnouncementDto::RaceOver { winner },
        Announcement::LapCompleted { lane, lap, time } => AnnouncementDto::LapCompleted {
            lane,
            lap,
            time_ms: millis(time),
        },
        Announcement::PersonalBest { lane, time } => AnnouncementDto::PersonalBest {
            lane,
            time_ms: millis(time),
        },
        Announcement::FastestLap { lane, time } => AnnouncementDto::FastestLap {
            lane,
            time_ms: millis(time),
        },
        Announcement::LeadChange { lane } => AnnouncementDto::LeadChange { lane },
        Announcement::FinalLap { lane } => AnnouncementDto::FinalLap { lane },
        Announcement::Finished { lane, position } => AnnouncementDto::Finished { lane, position },
    }
}

fn status(state: RaceState) -> RaceStatus {
    match state {
        RaceState::Running => RaceStatus::Running,
        RaceState::Paused => RaceStatus::Paused,
        RaceState::Over => RaceStatus::Over,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use slotpilot_cc_sim::Simulator;
    use slotpilot_core::{
        FinishRule, PauseRules, QualifyingLength, RaceClockOnPause, RaceRules, RunningLapOnPause,
    };
    use slotpilot_store::{
        Grid, LaneProfile, PracticeSettings, QualifyingSettings, QualifyingStyle,
    };

    use super::*;
    use crate::protocol::{
        AnnouncementDto, CarRef, DriverRef, PracticeDto, RankingDto, SessionKind,
    };

    fn track_profile(id: &str, lanes: usize) -> TrackProfile {
        TrackProfile {
            id: id.into(),
            name: format!("Track {id}"),
            grid: Grid::PastLine,
            lanes: (0..lanes)
                .map(|lane| LaneProfile {
                    name: (lane == 0).then(|| "Left".into()),
                    color: format!("#00000{lane}"),
                    min_lap: Duration::from_millis(1_500),
                })
                .collect(),
        }
    }

    fn race_profile(id: &str, mode: RaceMode) -> RaceProfile {
        RaceProfile {
            id: id.into(),
            name: format!("Race {id}"),
            rules: RaceRules {
                mode,
                finish_rule: FinishRule::EachDriver,
                pause: PauseRules {
                    running_lap: RunningLapOnPause::Continue,
                    race_clock: RaceClockOnPause::Runs,
                },
            },
            practice: PracticeSettings::default(),
            qualifying: QualifyingSettings::default(),
        }
    }

    fn driver(lane: usize) -> LaneEntry {
        LaneEntry {
            driver: Some(DriverRef {
                id: lane as i64 + 1,
                name: format!("Driver {lane}"),
                short_name: "DRV".into(),
                spoken_name: None,
                photo: None,
            }),
            car: None,
        }
    }

    /// A session whose race profile is `profile`, on a two-lane track.
    fn with_profile(profile: RaceProfile) -> Setup {
        Setup::with(vec![track_profile("a", 2)], vec![profile])
    }

    fn best_laps(snapshot: &Snapshot) -> Vec<(usize, Option<u64>)> {
        snapshot
            .standings
            .iter()
            .map(|s| (s.lane, s.best_lap_ms))
            .collect()
    }

    #[test]
    fn the_kind_is_chosen_before_the_start() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        assert_eq!(setup.session.snapshot().kind, SessionKind::Race);
        setup.session.select_kind(SessionKind::Practice).unwrap();
        assert_eq!(setup.session.snapshot().kind, SessionKind::Practice);
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.session.select_kind(SessionKind::Race),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn practice_ranks_by_best_lap_and_runs_until_race_control_ends_it() {
        let mut setup = with_profile(race_profile("r", RaceMode::Laps(2)));
        setup.session.select_kind(SessionKind::Practice).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 5_000);
        setup.pass(1, 4_000);
        setup.pass(0, 8_000);
        // More laps than the race profile's goal: practice goes on.
        setup.pass(0, 11_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.kind, SessionKind::Practice);
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(best_laps(&snapshot), [(0, Some(3_000)), (1, Some(4_000))]);
        assert_eq!(
            snapshot.practice,
            PracticeDto {
                ranking: RankingDto::BestLap,
                time_limit_ms: None
            }
        );
        setup.command_at(12_000, Command::End).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
        // Practice has nothing to announce.
        assert_eq!(setup.session.take_announcements(), []);
    }

    #[test]
    fn simultaneous_qualifying_ranks_everyone_by_best_lap() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.qualifying.run, [0, 1]);
        assert_eq!(snapshot.qualifying.lane, None);
        setup.pass(0, 5_000);
        setup.pass(1, 4_500);
        setup.at(6_000);
        assert_eq!(setup.session.snapshot().elapsed_ms, 6_000);
        setup.command_at(6_000, Command::EndRun).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Over);
        assert_eq!(best_laps(&snapshot), [(1, Some(4_500)), (0, Some(5_000))]);
    }

    #[test]
    fn qualifying_one_at_a_time_runs_the_drivers_after_another_on_one_lane() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.qualifying = QualifyingSettings {
            length: QualifyingLength::Laps(1),
            style: QualifyingStyle::OneAtATime { lane: 0 },
        };
        let mut setup = with_profile(profile);
        setup.session.set_lane_entries(vec![driver(0), driver(1)]);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        assert_eq!(setup.session.snapshot().qualifying.lane, Some(0));

        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().qualifying.run, [0]);
        setup.pass(0, 4_000);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
        assert_eq!(snapshot.qualifying.run, [1]);
        assert_eq!(snapshot.elapsed_ms, 0);

        // The second driver also drives on lane 0.
        setup.command_at(10_000, Command::Start).unwrap();
        setup.pass(1, 13_000);
        setup.pass(0, 13_500);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Over);
        assert_eq!(best_laps(&snapshot), [(1, Some(3_500)), (0, Some(4_000))]);
    }

    #[test]
    fn qualifying_one_at_a_time_without_drivers_runs_every_lane() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.qualifying.style = QualifyingStyle::OneAtATime { lane: 1 };
        let mut setup = with_profile(profile);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.session.snapshot().qualifying.run, [0]);
    }

    #[test]
    fn qualifying_on_a_lane_the_track_does_not_have_is_refused() {
        let mut profile = race_profile("r", RaceMode::Laps(10));
        profile.qualifying.style = QualifyingStyle::OneAtATime { lane: 5 };
        let mut setup = with_profile(profile);
        setup.session.select_kind(SessionKind::Qualifying).unwrap();
        assert_eq!(
            setup.command_at(0, Command::Start),
            Err(SessionError::UnknownLane)
        );
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    }

    #[test]
    fn ending_a_run_is_only_for_qualifying() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.command_at(1, Command::EndRun),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn races_collect_announcements_until_they_are_taken() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        assert_eq!(
            setup.session.take_announcements(),
            [
                AnnouncementDto::RaceStarted,
                AnnouncementDto::LapCompleted {
                    lane: 0,
                    lap: 1,
                    time_ms: 4_000
                }
            ]
        );
        assert_eq!(setup.session.take_announcements(), []);
        setup.command_at(5_000, Command::Discard).unwrap();
        assert_eq!(
            setup.session.take_announcements(),
            [AnnouncementDto::RaceDiscarded]
        );
    }

    #[test]
    fn the_end_of_a_time_race_is_announced_as_time_passes() {
        let mut setup = Setup::new(RaceMode::Time(Duration::from_secs(60)));
        setup.command_at(0, Command::Start).unwrap();
        setup.session.take_announcements();
        setup.at(60_100);
        setup.session.tick();
        assert_eq!(
            setup.session.take_announcements().first(),
            Some(&AnnouncementDto::TimeUp)
        );
    }

    struct Setup {
        session: Session,
        sim: Simulator,
        events: std::sync::mpsc::Receiver<TrackEvent>,
        time: Arc<Mutex<Duration>>,
    }

    impl Setup {
        /// A session with a two-lane track and a race in `mode`.
        fn new(mode: RaceMode) -> Self {
            Self::with(vec![track_profile("a", 2)], vec![race_profile("r", mode)])
        }

        fn with(tracks: Vec<TrackProfile>, races: Vec<RaceProfile>) -> Self {
            let time = Arc::new(Mutex::new(Duration::ZERO));
            let reader = time.clone();
            let (sim, connection) =
                Simulator::with_clock(8, Arc::new(move || *reader.lock().unwrap()));
            let session = Session::new(connection.controller, tracks, races).unwrap();
            Setup {
                session,
                sim,
                events: connection.events,
                time,
            }
        }

        fn at(&self, millis: u64) -> &Self {
            *self.time.lock().unwrap() = Duration::from_millis(millis);
            self
        }

        /// A pass on `lane` at `millis`, delivered to the session.
        fn pass(&mut self, lane: usize, millis: u64) {
            self.at(millis);
            self.sim.pass(lane).unwrap();
            let event = self.events.try_recv().unwrap();
            self.session.track_event(event);
        }

        fn command_at(&mut self, millis: u64, command: Command) -> Result<(), SessionError> {
            self.at(millis);
            self.session.command(command)
        }

        fn laps(&self) -> Vec<(usize, usize)> {
            let snapshot = self.session.snapshot();
            snapshot
                .standings
                .iter()
                .map(|s| (s.lane, s.laps))
                .collect()
        }
    }

    #[test]
    fn a_session_needs_profiles() {
        let (_sim, connection) = Simulator::new(2);
        let controller = connection.controller;
        let none = Session::new(
            controller.clone(),
            vec![],
            vec![race_profile("r", RaceMode::Laps(1))],
        );
        assert!(matches!(none, Err(SessionError::NoProfiles)));
        let none = Session::new(controller, vec![track_profile("a", 2)], vec![]);
        assert!(matches!(none, Err(SessionError::NoProfiles)));
    }

    #[test]
    fn a_new_session_waits_for_the_start_and_lists_every_lane() {
        let setup = Setup::new(RaceMode::Laps(10));
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Setup);
        assert_eq!(snapshot.mode, Mode::Laps { laps: 10 });
        assert_eq!(snapshot.elapsed_ms, 0);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    }

    #[test]
    fn snapshot_shows_who_drives_on_each_lane() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        let anna = DriverRef {
            id: 7,
            name: "Anna".into(),
            short_name: "ANN".into(),
            spoken_name: None,
            photo: Some("/api/drivers/7/photo?v=1".into()),
        };
        let car = CarRef {
            id: 3,
            name: "GT3".into(),
        };
        // An entry for every possible lane; the track has two.
        let mut entries = vec![LaneEntry::default(); 8];
        entries[1] = LaneEntry {
            driver: Some(anna.clone()),
            car: Some(car.clone()),
        };
        setup.session.set_lane_entries(entries);
        let lanes = setup.session.snapshot().track.lanes;
        assert_eq!(lanes.len(), 2);
        assert_eq!((&lanes[0].driver, &lanes[0].car), (&None, &None));
        assert_eq!((&lanes[1].driver, &lanes[1].car), (&Some(anna), &Some(car)));

        // Fewer entries than lanes: the rest have nobody.
        setup.session.set_lane_entries(Vec::new());
        assert_eq!(setup.session.snapshot().track.lanes[1].driver, None);
    }

    #[test]
    fn snapshot_describes_the_chosen_profiles_and_the_choice() {
        let setup = Setup::with(
            vec![track_profile("a", 2), track_profile("b", 4)],
            vec![race_profile("r", RaceMode::Laps(10))],
        );
        let snapshot = setup.session.snapshot();
        assert_eq!(
            snapshot.track,
            TrackDto {
                id: "a".into(),
                name: "Track a".into(),
                lanes: vec![
                    LaneDto {
                        name: Some("Left".into()),
                        color: "#000000".into(),
                        driver: None,
                        car: None,
                    },
                    LaneDto {
                        name: None,
                        color: "#000001".into(),
                        driver: None,
                        car: None,
                    },
                ],
            }
        );
        assert_eq!(
            snapshot.race_profile,
            ProfileRef {
                id: "r".into(),
                name: "Race r".into()
            }
        );
        let tracks: Vec<_> = snapshot
            .profiles
            .tracks
            .iter()
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(tracks, ["a", "b"]);
        assert_eq!(snapshot.profiles.races.len(), 1);
    }

    #[test]
    fn profiles_are_chosen_before_the_start() {
        let mut setup = Setup::with(
            vec![track_profile("a", 2), track_profile("b", 4)],
            vec![
                race_profile("short", RaceMode::Laps(10)),
                race_profile("timed", RaceMode::Time(Duration::from_secs(300))),
            ],
        );
        assert_eq!(setup.session.select_track("b"), Ok(()));
        assert_eq!(setup.session.select_race("timed"), Ok(()));
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.track.id, "b");
        assert_eq!(snapshot.standings.len(), 4);
        assert_eq!(
            snapshot.mode,
            Mode::Time {
                duration_ms: 300_000
            }
        );
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(3, 4_000);
        assert_eq!(setup.session.snapshot().standings[0].lane, 3);
    }

    #[test]
    fn unknown_profiles_cannot_be_chosen() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        assert_eq!(
            setup.session.select_track("x"),
            Err(SessionError::UnknownProfile)
        );
        assert_eq!(
            setup.session.select_race("x"),
            Err(SessionError::UnknownProfile)
        );
    }

    #[test]
    fn profiles_cannot_change_once_a_race_exists() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.session.select_track("a"),
            Err(SessionError::NotAllowed)
        );
        assert_eq!(
            setup.session.select_race("r"),
            Err(SessionError::NotAllowed)
        );
        assert_eq!(
            setup.session.set_profiles(
                vec![track_profile("a", 2)],
                vec![race_profile("r", RaceMode::Laps(3))]
            ),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn reloaded_profiles_keep_the_choice_if_it_still_exists() {
        let mut setup = Setup::with(
            vec![track_profile("a", 2), track_profile("b", 4)],
            vec![race_profile("r", RaceMode::Laps(10))],
        );
        setup.session.select_track("b").unwrap();
        assert_eq!(setup.session.chosen_profiles(), ("b", "r"));
        let reloaded = setup.session.set_profiles(
            vec![track_profile("a", 2), track_profile("b", 3)],
            vec![race_profile("s", RaceMode::Laps(5))],
        );
        assert_eq!(reloaded, Ok(()));
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.track.id, "b");
        assert_eq!(
            snapshot.track.lanes.len(),
            3,
            "the reloaded content is used"
        );
        assert_eq!(
            snapshot.race_profile.id, "s",
            "a vanished choice falls back to the first"
        );
        assert_eq!(setup.session.chosen_profiles(), ("b", "s"));
    }

    #[test]
    fn reloading_without_profiles_is_refused_and_keeps_the_old_ones() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        assert_eq!(
            setup
                .session
                .set_profiles(vec![], vec![race_profile("s", RaceMode::Laps(5))]),
            Err(SessionError::NoProfiles)
        );
        assert_eq!(setup.session.snapshot().race_profile.id, "r");
    }

    #[test]
    fn passes_before_the_start_are_ignored() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.pass(0, 4_000);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    }

    #[test]
    fn passes_on_lanes_the_track_does_not_have_are_ignored() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(5, 4_000);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    }

    #[test]
    fn the_race_starts_at_the_controller_time() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        assert_eq!(setup.command_at(10_000, Command::Start), Ok(()));
        setup.pass(0, 14_000);
        setup.at(15_500);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Running);
        assert_eq!(snapshot.elapsed_ms, 5_500);
        let leader = &snapshot.standings[0];
        assert_eq!((leader.lane, leader.laps), (0, 1));
        assert_eq!(leader.last_lap_ms, Some(4_000));
        assert_eq!(leader.best_lap_ms, Some(4_000));
        assert_eq!(snapshot.standings[1].gap, Some(GapDto::Laps { laps: 1 }));
    }

    #[test]
    fn gaps_on_the_same_lap_are_times() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.pass(1, 4_700);
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.standings[1].gap, Some(GapDto::Time { ms: 700 }));
    }

    #[test]
    fn commands_that_do_not_fit_are_refused() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        for command in [
            Command::Pause,
            Command::Resume,
            Command::End,
            Command::Discard,
            Command::Restart,
        ] {
            assert_eq!(
                setup.command_at(0, command),
                Err(SessionError::NotAllowed),
                "{command:?}"
            );
        }
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(
            setup.command_at(1, Command::Start),
            Err(SessionError::NotAllowed)
        );
        assert_eq!(
            setup.command_at(1, Command::Resume),
            Err(SessionError::NotAllowed)
        );
    }

    #[test]
    fn race_control_pauses_resumes_and_ends() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.command_at(1_000, Command::Pause).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
        setup.command_at(2_000, Command::Resume).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
        setup.pass(1, 4_000);
        setup.command_at(5_000, Command::End).unwrap();
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Over);
        assert_eq!(snapshot.standings[0].lane, 1);
        assert!(!snapshot.standings[0].finished);
    }

    #[test]
    fn discard_goes_back_to_setup() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.command_at(5_000, Command::Discard).unwrap();
        assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
        assert_eq!(setup.command_at(6_000, Command::Start), Ok(()));
    }

    #[test]
    fn restart_begins_again_at_the_controller_time() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        setup.command_at(5_000, Command::Restart).unwrap();
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
        setup.pass(1, 9_200);
        assert_eq!(
            setup.session.snapshot().standings[0].last_lap_ms,
            Some(4_200)
        );
    }

    #[test]
    fn finished_drivers_are_marked() {
        let mut setup = Setup::new(RaceMode::Laps(1));
        setup.command_at(0, Command::Start).unwrap();
        setup.pass(0, 4_000);
        let snapshot = setup.session.snapshot();
        assert!(snapshot.standings[0].finished);
        assert_eq!(snapshot.state, RaceStatus::Running);
    }
}
