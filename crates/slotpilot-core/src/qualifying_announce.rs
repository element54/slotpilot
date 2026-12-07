//! Which moments of a qualifying are worth announcing: the start of each
//! run, pauses, a new best time, the end of each run when drivers go one
//! at a time, and the end with the driver on pole.

use std::time::Duration;

use crate::qualifying::{ParticipantId, Qualifying, QualifyingStanding, QualifyingState};

/// Something that happened in a qualifying and may be announced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualifyingAnnouncement {
    /// A run started: the first, or the next when drivers go one at a
    /// time.
    Started,
    /// Race control began the qualifying again from scratch; takes the
    /// place of [`QualifyingAnnouncement::Started`] for its first run.
    Restarted,
    Paused,
    Resumed,
    /// Race control threw the qualifying away without a result.
    Discarded,
    /// `participant` set the best time of the qualifying so far and is
    /// provisionally on pole.
    FastestLap {
        participant: ParticipantId,
        time: Duration,
    },
    /// The run of `participant`, who drove alone, is over; they stand in
    /// this position (from 1) of the standings at that moment.
    RunOver {
        participant: ParticipantId,
        position: usize,
    },
    /// The whole qualifying is over; `pole` tops the standings, if anyone
    /// set a time.
    Over {
        pole: Option<ParticipantId>,
    },
}

/// Finds the announcements a qualifying calls for by comparing it with
/// what it saw last time, like [`crate::Announcer`] does for a race. Call
/// [`QualifyingAnnouncer::observe`] after each pass and race control
/// command.
///
/// Decisions:
/// - The start of every run, pauses, resuming and discarding are
///   announced as in a race.
/// - No lap times and no personal bests: a qualifying is about the grid.
/// - [`QualifyingAnnouncement::FastestLap`]: a lap strictly faster than
///   every lap of the qualifying so far. The very first lap only sets the
///   mark, but a later driver's first lap may beat it.
/// - [`QualifyingAnnouncement::RunOver`]: only when drivers go one at a
///   time (more than one run), for every run that ends, also the last one
///   and one race control ends early.
/// - [`QualifyingAnnouncement::Over`] once, when the qualifying is over.
#[derive(Debug, Clone)]
pub struct QualifyingAnnouncer {
    /// The laps last seen of each participant.
    laps: Vec<(ParticipantId, usize)>,
    fastest_lap: Option<Duration>,
    /// Who drives in the run under way, as last seen; empty between runs.
    run: Vec<ParticipantId>,
    state: QualifyingState,
    over: bool,
}

impl QualifyingAnnouncer {
    /// An announcer for a qualifying whose first run has just started.
    pub fn start(qualifying: &Qualifying) -> (Self, Vec<QualifyingAnnouncement>) {
        (Self::new(qualifying), vec![QualifyingAnnouncement::Started])
    }

    /// An announcer for a qualifying that race control has just begun
    /// again from scratch, its first run started.
    pub fn restart(qualifying: &Qualifying) -> (Self, Vec<QualifyingAnnouncement>) {
        (
            Self::new(qualifying),
            vec![QualifyingAnnouncement::Restarted],
        )
    }

    fn new(qualifying: &Qualifying) -> Self {
        let mut announcer = Self {
            laps: Vec::new(),
            fastest_lap: None,
            run: Vec::new(),
            state: qualifying.state(),
            over: false,
        };
        announcer.see_run(qualifying);
        announcer
    }

    /// The qualifying is thrown away; nothing is observed after this.
    pub fn discard(self) -> Vec<QualifyingAnnouncement> {
        vec![QualifyingAnnouncement::Discarded]
    }

    /// What happened in `qualifying` since the last call.
    pub fn observe(&mut self, qualifying: &Qualifying) -> Vec<QualifyingAnnouncement> {
        let mut events = Vec::new();
        if self.over {
            return events;
        }
        let was = self.state;
        let state = qualifying.state();
        self.state = state;
        use QualifyingState::{BetweenRuns, Paused, Running};
        match (was, state) {
            (BetweenRuns, Running | Paused) => events.push(QualifyingAnnouncement::Started),
            (Paused, Running) => events.push(QualifyingAnnouncement::Resumed),
            _ => {}
        }
        let standings = qualifying.standings();
        for standing in &standings {
            self.lap(standing, &mut events);
        }
        if was == Running && state == Paused {
            events.push(QualifyingAnnouncement::Paused);
        }
        let running = matches!(
            qualifying.state(),
            QualifyingState::Running | QualifyingState::Paused
        );
        if !running && qualifying.run_count() > 1 {
            for participant in std::mem::take(&mut self.run) {
                if let Some(index) = standings.iter().position(|s| s.participant == participant) {
                    events.push(QualifyingAnnouncement::RunOver {
                        participant,
                        position: index + 1,
                    });
                }
            }
        }
        self.see_run(qualifying);
        if qualifying.is_over() {
            self.over = true;
            let pole = standings
                .iter()
                .find(|s| s.best_lap.is_some() && !s.disqualified)
                .map(|s| s.participant);
            events.push(QualifyingAnnouncement::Over { pole });
        }
        events
    }

    /// Notes who drives in the run under way.
    fn see_run(&mut self, qualifying: &Qualifying) {
        self.run = match qualifying.state() {
            QualifyingState::Running | QualifyingState::Paused => qualifying.run_participants(),
            QualifyingState::BetweenRuns | QualifyingState::Over => Vec::new(),
        };
    }

    fn lap(&mut self, standing: &QualifyingStanding, events: &mut Vec<QualifyingAnnouncement>) {
        let participant = standing.participant;
        let seen = match self.laps.iter_mut().find(|(p, _)| *p == participant) {
            Some((_, laps)) => laps,
            None => {
                self.laps.push((participant, 0));
                &mut self.laps.last_mut().expect("just pushed").1
            }
        };
        if standing.laps <= *seen {
            return;
        }
        *seen = standing.laps;
        let Some(time) = standing.last_lap else {
            return;
        };
        if self.fastest_lap.is_some_and(|fastest| time < fastest) {
            events.push(QualifyingAnnouncement::FastestLap { participant, time });
        }
        self.fastest_lap = Some(self.fastest_lap.map_or(time, |f| f.min(time)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lap::FirstPass;
    use crate::penalty::Penalty;
    use crate::qualifying::{QualifyingFormat, QualifyingLength, QualifyingRules};
    use crate::race::{
        LaneSettings, PauseRules, RaceClockOnPause, RunningLapOnPause, TrackSettings,
    };
    use crate::time::Timestamp;

    const START: Timestamp = Timestamp::from_millis(10_000);
    const A: ParticipantId = ParticipantId(0);
    const B: ParticipantId = ParticipantId(1);
    const C: ParticipantId = ParticipantId(2);

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn t(millis: u64) -> Timestamp {
        START + ms(millis)
    }

    fn qualifying(format: QualifyingFormat, laps: usize) -> Qualifying {
        let track = TrackSettings {
            first_pass: FirstPass::CompletesLap,
            lanes: vec![LaneSettings::new(ms(1_500)); 3],
        };
        let rules = QualifyingRules {
            length: QualifyingLength::Laps(laps),
            pause: PauseRules {
                running_lap: RunningLapOnPause::Continue,
                race_clock: RaceClockOnPause::Runs,
            },
        };
        Qualifying::new(track, rules, format).unwrap()
    }

    fn simultaneous(laps: usize) -> Qualifying {
        let format = QualifyingFormat::Simultaneous {
            lanes: vec![Some(A), Some(B), Some(C)],
        };
        let mut q = qualifying(format, laps);
        q.start_run(START).unwrap();
        q
    }

    /// One at a time on lane 2, in the order A, B, C; no run started yet.
    fn one_at_a_time(laps: usize) -> Qualifying {
        qualifying(
            QualifyingFormat::OneAtATime {
                lane: 2,
                order: vec![A, B, C],
            },
            laps,
        )
    }

    fn pass(
        q: &mut Qualifying,
        announcer: &mut QualifyingAnnouncer,
        lane: usize,
        millis: u64,
    ) -> Vec<QualifyingAnnouncement> {
        q.record(lane, t(millis));
        announcer.observe(q)
    }

    fn fastest(participant: ParticipantId, millis: u64) -> QualifyingAnnouncement {
        QualifyingAnnouncement::FastestLap {
            participant,
            time: ms(millis),
        }
    }

    #[test]
    fn announces_a_new_best_time_but_not_the_first() {
        let mut q = simultaneous(5);
        let (mut a, _) = QualifyingAnnouncer::start(&q);
        assert_eq!(pass(&mut q, &mut a, 0, 4_000), []);
        // Slower: nothing; a lane's own improvement is no news either.
        assert_eq!(pass(&mut q, &mut a, 1, 4_200), []);
        assert_eq!(pass(&mut q, &mut a, 1, 8_300), []);
        assert_eq!(pass(&mut q, &mut a, 2, 3_900), [fastest(C, 3_900)]);
        assert_eq!(pass(&mut q, &mut a, 0, 7_800), [fastest(A, 3_800)]);
    }

    #[test]
    fn everyone_at_once_ends_with_pole_and_no_run_over() {
        let mut q = simultaneous(1);
        let (mut a, _) = QualifyingAnnouncer::start(&q);
        pass(&mut q, &mut a, 0, 4_000);
        pass(&mut q, &mut a, 1, 3_500);
        assert_eq!(
            pass(&mut q, &mut a, 2, 3_700),
            [QualifyingAnnouncement::Over { pole: Some(B) }]
        );
        assert_eq!(a.observe(&q), []);
    }

    #[test]
    fn one_at_a_time_announces_each_run_with_the_position() {
        let mut q = one_at_a_time(2);
        q.start_run(START).unwrap();
        let (mut a, _) = QualifyingAnnouncer::start(&q);
        pass(&mut q, &mut a, 2, 4_000);
        // Improving on the best time of the qualifying, even one's own, is
        // news.
        assert_eq!(
            pass(&mut q, &mut a, 2, 7_900),
            [
                fastest(A, 3_900),
                QualifyingAnnouncement::RunOver {
                    participant: A,
                    position: 1
                }
            ]
        );
        // Between runs nothing happens.
        assert_eq!(a.observe(&q), []);

        q.start_run(t(20_000)).unwrap();
        assert_eq!(a.observe(&q), [QualifyingAnnouncement::Started]);
        // B's first lap beats A's best.
        assert_eq!(pass(&mut q, &mut a, 2, 23_800), [fastest(B, 3_800)]);
        assert_eq!(
            pass(&mut q, &mut a, 2, 28_000),
            [QualifyingAnnouncement::RunOver {
                participant: B,
                position: 1
            }]
        );

        // The last run: its end and the end of the qualifying.
        q.start_run(t(30_000)).unwrap();
        a.observe(&q);
        pass(&mut q, &mut a, 2, 34_500);
        assert_eq!(
            pass(&mut q, &mut a, 2, 39_000),
            [
                QualifyingAnnouncement::RunOver {
                    participant: C,
                    position: 3
                },
                QualifyingAnnouncement::Over { pole: Some(B) },
            ]
        );
    }

    #[test]
    fn a_run_ended_by_race_control_is_announced() {
        let mut q = one_at_a_time(5);
        q.start_run(START).unwrap();
        let (mut a, _) = QualifyingAnnouncer::start(&q);
        pass(&mut q, &mut a, 2, 4_000);
        q.end_run(t(5_000)).unwrap();
        assert_eq!(
            a.observe(&q),
            [QualifyingAnnouncement::RunOver {
                participant: A,
                position: 1
            }]
        );
        // Ending the whole qualifying between runs: only the end.
        q.end(t(6_000)).unwrap();
        assert_eq!(
            a.observe(&q),
            [QualifyingAnnouncement::Over { pole: Some(A) }]
        );
    }

    #[test]
    fn announces_the_start_of_each_run_or_a_restart() {
        let mut q = one_at_a_time(1);
        q.start_run(START).unwrap();
        let (mut a, events) = QualifyingAnnouncer::start(&q);
        assert_eq!(events, [QualifyingAnnouncement::Started]);
        assert_eq!(
            QualifyingAnnouncer::restart(&q).1,
            [QualifyingAnnouncement::Restarted]
        );
        pass(&mut q, &mut a, 2, 4_000);
        q.start_run(t(10_000)).unwrap();
        assert_eq!(a.observe(&q), [QualifyingAnnouncement::Started]);
    }

    #[test]
    fn announces_pauses_resumes_and_discarding() {
        let mut q = simultaneous(5);
        let (mut a, _) = QualifyingAnnouncer::start(&q);
        q.pause(t(1_000)).unwrap();
        assert_eq!(a.observe(&q), [QualifyingAnnouncement::Paused]);
        assert_eq!(a.observe(&q), []);
        q.resume(t(2_000)).unwrap();
        assert_eq!(a.observe(&q), [QualifyingAnnouncement::Resumed]);
        assert_eq!(a.discard(), [QualifyingAnnouncement::Discarded]);
    }

    #[test]
    fn ending_a_paused_run_announces_no_resume() {
        let mut q = one_at_a_time(5);
        q.start_run(START).unwrap();
        let (mut a, _) = QualifyingAnnouncer::start(&q);
        q.pause(t(1_000)).unwrap();
        a.observe(&q);
        q.end_run(t(2_000)).unwrap();
        assert_eq!(
            a.observe(&q),
            [QualifyingAnnouncement::RunOver {
                participant: A,
                position: 1
            }]
        );
    }

    #[test]
    fn pole_skips_the_disqualified_and_needs_a_time() {
        let mut q = simultaneous(5);
        let (mut a, _) = QualifyingAnnouncer::start(&q);
        pass(&mut q, &mut a, 0, 4_000);
        q.penalize(A, Penalty::Disqualified, t(5_000)).unwrap();
        q.end(t(6_000)).unwrap();
        assert_eq!(a.observe(&q), [QualifyingAnnouncement::Over { pole: None }]);
    }
}
