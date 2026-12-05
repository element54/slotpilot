//! The race session: holds the current race, applies race control commands
//! and track events, and describes the race for the browsers.

use std::sync::Arc;
use std::time::Duration;

use slotpilot_cc::{Controller, TrackEvent};
use slotpilot_core::{Gap, Race, RaceMode, RaceRules, RaceState, Standing, TrackSettings};

use crate::protocol::{GapDto, Mode, RaceStatus, Snapshot, StandingDto};

/// A race control command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Start,
    Pause,
    Resume,
    /// End the race with a result.
    End,
    /// Throw the race away without a result and go back to setup.
    Discard,
    /// Begin the same race from scratch.
    Restart,
}

/// The command does not fit the current race state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAllowed;

pub struct Session {
    controller: Arc<dyn Controller>,
    track: TrackSettings,
    rules: RaceRules,
    race: Option<Race>,
}

impl Session {
    pub fn new(controller: Arc<dyn Controller>, track: TrackSettings, rules: RaceRules) -> Self {
        Self {
            controller,
            track,
            rules,
            race: None,
        }
    }

    /// Applies a race control command at the controller's current time.
    pub fn command(&mut self, command: Command) -> Result<(), NotAllowed> {
        let now = self.controller.now();
        match (command, &mut self.race) {
            (Command::Start, None) => {
                self.race = Some(Race::start(self.track.clone(), self.rules.clone(), now));
                Ok(())
            }
            (Command::Start, Some(_)) => Err(NotAllowed),
            (_, None) => Err(NotAllowed),
            (Command::Pause, Some(race)) => race.pause(now).map_err(|_| NotAllowed),
            (Command::Resume, Some(race)) => race.resume(now).map_err(|_| NotAllowed),
            (Command::End, Some(race)) => race.end(now).map_err(|_| NotAllowed),
            (Command::Restart, Some(race)) => {
                *race = race.restart(now);
                Ok(())
            }
            (Command::Discard, Some(_)) => {
                self.race = None;
                Ok(())
            }
        }
    }

    pub fn track_event(&mut self, event: TrackEvent) {
        match event {
            TrackEvent::Pass { lane, at } => {
                if let Some(race) = &mut self.race {
                    race.record(lane, at);
                }
            }
        }
    }

    /// The race as the browsers see it, at the controller's current time.
    pub fn snapshot(&self) -> Snapshot {
        let mode = match self.rules.mode {
            RaceMode::Laps(laps) => Mode::Laps { laps },
            RaceMode::Time(duration) => Mode::Time {
                duration_ms: millis(duration),
            },
        };
        let lanes = self.track.lanes.len();
        let Some(race) = &self.race else {
            return Snapshot {
                state: RaceStatus::Setup,
                mode,
                lanes,
                elapsed_ms: 0,
                standings: (0..lanes).map(empty_standing).collect(),
            };
        };
        Snapshot {
            state: match race.state() {
                RaceState::Running => RaceStatus::Running,
                RaceState::Paused => RaceStatus::Paused,
                RaceState::Over => RaceStatus::Over,
            },
            mode,
            lanes,
            elapsed_ms: millis(race.elapsed(self.controller.now())),
            standings: race.standings().iter().map(standing_dto).collect(),
        }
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

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use slotpilot_cc_sim::Simulator;
    use slotpilot_core::{
        FinishRule, FirstPass, LaneSettings, PauseRules, RaceClockOnPause, RunningLapOnPause,
    };

    use super::*;

    struct Setup {
        session: Session,
        sim: Simulator,
        events: std::sync::mpsc::Receiver<TrackEvent>,
        time: Arc<Mutex<Duration>>,
    }

    impl Setup {
        fn new(mode: RaceMode) -> Self {
            let time = Arc::new(Mutex::new(Duration::ZERO));
            let reader = time.clone();
            let (sim, connection) =
                Simulator::with_clock(2, Arc::new(move || *reader.lock().unwrap()));
            let track = TrackSettings {
                first_pass: FirstPass::CompletesLap,
                lanes: vec![
                    LaneSettings {
                        min_lap: Duration::from_millis(1_500)
                    };
                    2
                ],
            };
            let rules = RaceRules {
                mode,
                finish_rule: FinishRule::EachDriver,
                pause: PauseRules {
                    running_lap: RunningLapOnPause::Continue,
                    race_clock: RaceClockOnPause::Runs,
                },
            };
            let session = Session::new(connection.controller, track, rules);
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

        fn command_at(&mut self, millis: u64, command: Command) -> Result<(), NotAllowed> {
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
    fn a_new_session_waits_for_the_start_and_lists_every_lane() {
        let setup = Setup::new(RaceMode::Laps(10));
        let snapshot = setup.session.snapshot();
        assert_eq!(snapshot.state, RaceStatus::Setup);
        assert_eq!(snapshot.mode, Mode::Laps { laps: 10 });
        assert_eq!(snapshot.lanes, 2);
        assert_eq!(snapshot.elapsed_ms, 0);
        assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    }

    #[test]
    fn time_races_report_their_duration() {
        let setup = Setup::new(RaceMode::Time(Duration::from_secs(300)));
        assert_eq!(
            setup.session.snapshot().mode,
            Mode::Time {
                duration_ms: 300_000
            }
        );
    }

    #[test]
    fn passes_before_the_start_are_ignored() {
        let mut setup = Setup::new(RaceMode::Laps(10));
        setup.pass(0, 4_000);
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
            assert_eq!(setup.command_at(0, command), Err(NotAllowed), "{command:?}");
        }
        setup.command_at(0, Command::Start).unwrap();
        assert_eq!(setup.command_at(1, Command::Start), Err(NotAllowed));
        assert_eq!(setup.command_at(1, Command::Resume), Err(NotAllowed));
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
