//! Announcing race events, and logging what happens for the event
//! log of the run.

use super::*;

impl Session {
    /// Queues an announcement that the log keeps elsewhere.
    pub(super) fn say_now(&mut self, event: AnnouncementDto) {
        self.announcements.push(event);
    }

    /// Queues race events for the browsers. `seats` maps the lanes of a
    /// heat's race to track lanes; empty for a race on the whole track.
    pub(super) fn announce(&mut self, events: Vec<Announcement>, seats: &[Seat], at: Timestamp) {
        let lane = |index: usize| seats.get(index).map_or(index, |seat| seat.lane);
        for event in events {
            let Some(dto) = announcement_dto(event, &lane) else {
                continue;
            };
            // The log keeps when the tank ran empty; the passes after it
            // say themselves that they were on an empty tank.
            if matches!(event, Announcement::FuelEmpty { again: true, .. }) {
                self.announcements.push(dto);
            } else {
                // The weather and tire changes may be noticed a little
                // after they happened, and are logged when they did.
                self.say(dto, event.at().unwrap_or(at));
            }
        }
    }

    /// Queues a race event for the browsers that happened at `at` on the
    /// race clock, and keeps it for the analysis.
    pub(super) fn say(&mut self, event: AnnouncementDto, at: Timestamp) {
        self.say_by(event, at, None);
    }

    /// Announces `event` at `at`, caused by device `device` if any, which
    /// the log names: a chaos input or a lost connection.
    pub(super) fn say_by(
        &mut self,
        event: AnnouncementDto,
        at: Timestamp,
        device: Option<DeviceId>,
    ) {
        if RunLog::wants(&event) {
            // A chaos button or a lost connection may also call off the
            // countdown to a start.
            let moment = match event {
                AnnouncementDto::ChaosCalled { .. } | AnnouncementDto::ConnectionLost => {
                    Some(self.log_moment(at))
                }
                _ => self.run.is_some().then(|| self.moment(at)),
            };
            if let Some(moment) = moment {
                let device = device.and_then(|id| self.result_device(id));
                self.log.announced(&event, device, &moment);
            }
        }
        self.announcements.push(event);
    }

    /// Where the run stands at `at` for the log: before the start of what
    /// comes next while nothing runs, or between qualifying runs or heats.
    pub(super) fn log_moment(&self, at: Timestamp) -> Moment {
        if self.run.is_none() || self.snapshot_at(at).state == RaceStatus::BetweenRuns {
            Moment {
                by: self.giver(),
                ..Moment::pending(at)
            }
        } else {
            self.moment(at)
        }
    }

    /// Logs `kind` at `at`, on `lane` or the whole race. `journaled` if a
    /// replay of the journal cannot rebuild it, e.g. what the start lights
    /// do. Whatever is logged while no run is under way is journaled once
    /// the next run begins, as a replay begins with it.
    pub(super) fn log_event(
        &mut self,
        kind: ResultEventKind,
        lane: Option<usize>,
        at: Timestamp,
        journaled: bool,
    ) {
        self.log_device_event(kind, lane.into(), None, at, journaled);
    }

    /// Logs `kind` as [`Self::log_event`] does, on `lanes` if any (several
    /// for a chaos switch they share) and about device `device` of the
    /// track profile if any.
    pub(super) fn log_device_event(
        &mut self,
        kind: ResultEventKind,
        lanes: Lanes,
        device: Option<DeviceId>,
        at: Timestamp,
        journaled: bool,
    ) {
        let moment = self.log_moment(at);
        let named = device.and_then(|id| self.result_device(id));
        self.log.note_device(kind, lanes, named, &moment);
        if self.run.is_none() || journaled {
            self.journal_or_hold(JournalEntry::Logged {
                kind,
                lane: lanes.first(),
                lanes: lanes.several(),
                device,
                at_ms: at.as_millis(),
                by: self.giver().filter(|_| kind.is_command()),
            });
        }
    }

    /// Forgets what was logged for the next start, e.g. a run thrown away
    /// before, since race control changed the choices.
    pub(super) fn forget_pending(&mut self) {
        self.log.drop_pending();
        self.pending_journal.clear();
        self.pending_penalties.clear();
    }

    /// Where the run stands at `at`, for the analysis.
    pub(super) fn moment(&self, at: Timestamp) -> Moment {
        let heat = self.heat_logged();
        let run = self.heat.as_ref().and_then(Heat::qualifying);
        let run = run.and_then(|(qualifying, _)| numbered(qualifying, latest_run(qualifying)));
        self.moment_in(heat, run, at)
    }

    /// [`Self::moment`], for heat `heat` of a race in heats, or run `run` of
    /// a qualifying of several (also `heat`, if its rows are by run), which
    /// may have been driven before: on its race clock, with its laps.
    pub(super) fn moment_in(
        &self,
        heat: Option<usize>,
        run: Option<usize>,
        at: Timestamp,
    ) -> Moment {
        let snapshot = self.snapshot_of(heat, at);
        let lanes = snapshot.track.lanes.len();
        // A qualifying, whose rows may be more than the lanes, has neither
        // fuel nor time penalties.
        let rows = snapshot.standings.iter().map(|standing| standing.lane + 1);
        let rows = rows.max().unwrap_or(0).max(lanes);
        let mut row_laps = vec![0; rows];
        let mut fuel = vec![None; rows];
        let mut penalties = vec![0; rows];
        for standing in &snapshot.standings {
            row_laps[standing.lane] = standing.laps;
            fuel[standing.lane] = standing.fuel.map(|f| f.percent);
            penalties[standing.lane] = standing.penalty_ms;
        }
        let mut stints = Vec::new();
        if let Some(Heat::Practice { practice, .. }) = &self.heat {
            // A driver's rows count all their stints; what is logged
            // belongs to a lap of the one under way.
            for (lane, laps) in row_laps.iter_mut().enumerate() {
                *laps = practice.laps(lane).len();
            }
            stints = (0..lanes)
                .map_while(|lane| practice.stint_on(lane))
                .collect();
        }
        let laps = (0..lanes)
            .map(|lane| {
                let row = self.row_logged(lane);
                row.and_then(|row| row_laps.get(row).copied()).unwrap_or(0)
            })
            .collect();
        Moment {
            at,
            elapsed_ms: self.run_clock_ms(run.or(heat), at),
            // Of a qualifying the run says it.
            heat: heat.filter(|_| matches!(self.heat, Some(Heat::Meeting { .. }))),
            run,
            stints,
            laps,
            row_laps,
            fuel,
            penalties,
            pending: false,
            by: self.giver(),
        }
    }

    /// The race clock at `at` of what is logged: of heat `heat` (the latest
    /// one if not given) in a race in heats, or run `heat` of a qualifying,
    /// or of the run. Unlike the clock the browsers see, which is zero between
    /// heats and qualifying runs, it stays where the last one ended, so
    /// that the pass that ends it is logged at its time.
    pub(super) fn run_clock_ms(&self, heat: Option<usize>, at: Timestamp) -> u64 {
        saturating_millis(match &self.heat {
            None => Duration::ZERO,
            Some(Heat::Practice { practice, .. }) => practice.elapsed(at),
            Some(Heat::Qualifying { qualifying, .. }) => match heat {
                Some(run) => qualifying.elapsed_in(run, at),
                None => qualifying.last_run_elapsed(at),
            },
            Some(Heat::Race { race, .. }) => race.elapsed(at),
            Some(Heat::Meeting { meeting, .. }) => heat
                .or_else(|| latest_heat(meeting))
                .and_then(|heat| meeting.heat_race_of(heat))
                .map_or(Duration::ZERO, |race| race.elapsed(at)),
        })
    }
}
