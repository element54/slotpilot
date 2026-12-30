//! Qualifying: who takes part and who drives where, by run.
//!
//! The core numbers the participants; [`Qualifiers`] says who they are.
//! Everything else in the session knows them by their standings row, so the
//! numbers go no further than the places that ask the core. By run
//! ([`Session::qualifies_by_run`]), a run is treated as a heat of a race in
//! heats is.

use super::*;

/// The number of run `run` for results and the log: only a qualifying of
/// several numbers its runs.
pub(super) fn numbered(qualifying: &Qualifying, run: Option<usize>) -> Option<usize> {
    run.filter(|_| qualifying.run_count() > 1)
}

/// The run that what happens now belongs to: the one under way, else the
/// last one driven, else the first.
pub(super) fn latest_run(qualifying: &Qualifying) -> Option<usize> {
    qualifying.latest_run().or(qualifying.current_run())
}

/// The track lanes with who drives there in run `run`.
pub(super) fn run_lane_entries(
    qualifying: &Qualifying,
    qualifiers: &Qualifiers,
    run: Option<usize>,
) -> Vec<LaneEntry> {
    let mut lanes = Vec::new();
    for seat in run.map_or_else(Vec::new, |run| qualifying.seats(run)) {
        if lanes.len() <= seat.lane {
            lanes.resize(seat.lane + 1, LaneEntry::default());
        }
        lanes[seat.lane] = qualifiers
            .entry(seat.participant)
            .cloned()
            .unwrap_or_default();
    }
    lanes
}

/// `entry` as one of the list; `None` without a driver.
fn entrant(entry: &LaneEntry) -> Option<EntrantDto> {
    Some(EntrantDto {
        driver: entry.driver.clone()?,
        car: entry.car.clone(),
        team: entry.team.clone(),
        drivers: entry.drivers.clone(),
    })
}

impl Session {
    /// Everyone who qualifies: the field, and whether they all have a lane
    /// of the track.
    fn qualifying_list(&self) -> (Vec<LaneEntry>, bool) {
        let field = self.field_entries();
        let placed = field.iter().all(|entry| entry.lane.is_some());
        let entries = field.into_iter().map(|entry| entry.entrant.into());
        (entries.collect(), placed)
    }

    /// Whether the drivers of a qualifying take turns on the lanes, so that
    /// each run is told apart: not all of them have a lane, or
    /// everyone drives on every lane. Else everyone drives once and is
    /// known by the lane whose driver they are.
    pub(super) fn qualifies_by_run(&self) -> bool {
        if let Some(replay) = &self.replay {
            return replay.by_run;
        }
        let (list, placed) = self.qualifying_list();
        let everywhere = self.race_profile.qualifying.style == QualifyingStyle::EveryLane;
        !list.is_empty() && (!placed || everywhere)
    }

    /// Everyone who qualifies in the order drawn or set by hand.
    fn qualifying_order(&self) -> Vec<LaneEntry> {
        let (mut list, _) = self.qualifying_list();
        list.sort_by_key(|entry| {
            let id = entry.driver.as_ref().map(|driver| driver.id);
            let mut drawn = self.qualifying_draw.iter();
            drawn
                .position(|&drawn| Some(drawn) == id)
                .unwrap_or(usize::MAX)
        });
        list
    }

    /// The order in which the drivers of a qualifying take turns, by id, as
    /// its journal keeps it; `None` for any other run.
    pub(super) fn qualifying_draw_begun(&self) -> Option<Vec<i64>> {
        if self.kind != SessionKind::Qualifying || !self.qualifies_by_run() {
            return None;
        }
        let order = self.qualifying_order().into_iter();
        Some(order.filter_map(|entry| Some(entry.driver?.id)).collect())
    }

    /// Before a qualifying whose drivers take turns, puts those not drawn
    /// yet at a random place in the order; the others stay as they are.
    pub(super) fn keep_qualifying_draw(&mut self) {
        let Some(everyone) = self
            .qualifying_draw_begun()
            .filter(|_| self.heat.is_none() && self.replay.is_none())
        else {
            return;
        };
        self.qualifying_draw.retain(|id| everyone.contains(id));
        let mut new: Vec<i64> = everyone;
        new.retain(|id| !self.qualifying_draw.contains(id));
        for id in new {
            let places = self.qualifying_draw.len() as u64 + 1;
            let at = u64::from_le_bytes(random_bytes()) % places;
            self.qualifying_draw.insert(at as usize, id);
        }
    }

    /// A qualifying by the chosen profiles for everyone who qualifies, no
    /// run started yet, with who its participants are.
    pub(super) fn plan_qualifying(&self) -> Result<(Qualifying, Qualifiers), SessionError> {
        let lanes = self.track.lanes.len();
        let profile = self.profile();
        let qualifiers = if self.qualifies_by_run() {
            Qualifiers::in_turn(self.qualifying_order())
        } else {
            Qualifiers::of_lanes(&self.lane_entries, lanes)
        };
        let format = qualifiers.format(profile.qualifying.style, lanes);
        Qualifying::new(self.track_settings(), profile.qualifying_rules(), format)
            .map(|qualifying| (qualifying, qualifiers))
            .map_err(|_| SessionError::UnknownLane)
    }

    /// Begins a qualifying, with the first run under way from `now`.
    pub(super) fn begin_qualifying(
        &mut self,
        now: Timestamp,
        restart: bool,
    ) -> Result<Heat, SessionError> {
        let (mut qualifying, qualifiers) = self.plan_qualifying()?;
        qualifying.start_run(now).map_err(refused)?;
        self.run_begins(qualifying.current_run(), qualifiers.by_run());
        let (announcer, events) = if restart {
            QualifyingAnnouncer::restart(&qualifying)
        } else {
            QualifyingAnnouncer::start(&qualifying)
        };
        for event in events
            .into_iter()
            .filter_map(|event| qualifying_announcement_dto(event, &qualifying, &qualifiers))
        {
            self.say(event, now);
        }
        Ok(Heat::Qualifying {
            qualifying: Box::new(qualifying),
            qualifiers,
            announcer,
        })
    }

    /// Remembers that run `run` of the qualifying begins now; `by_run`: its
    /// drivers show from now on.
    pub(super) fn run_begins(&mut self, run: Option<usize>, by_run: bool) {
        let utc = self.utc();
        if let (Some(record), Some(run)) = (&mut self.run, run) {
            record.heat_started.push((run, utc));
        }
        if by_run {
            self.called_up = run;
        }
    }

    /// The run of a qualifying of several under way, which race control may
    /// throw away, with where its drivers stand; `None` otherwise.
    pub(super) fn run_to_discard(&self) -> Option<(usize, Vec<lap_timing::Driver>)> {
        let (qualifying, qualifiers) = self.heat.as_ref()?.qualifying()?;
        let run = numbered(qualifying, qualifying.current_run())?;
        let place = |seat: Seat| {
            qualifiers.place(Drive {
                participant: seat.participant,
                run,
                lane: seat.lane,
            })
        };
        Some((run, qualifying.seats(run).into_iter().map(place).collect()))
    }

    /// Forgets what was kept of run `run` of the qualifying, thrown away to
    /// be driven again: of its drivers, who stood at `places`, and in the
    /// log.
    pub(super) fn drop_run(&mut self, run: usize, places: &[lap_timing::Driver]) {
        let gone = |driver| places.contains(&driver);
        self.log.drop_run(run);
        self.timing.drop(gone);
        self.pits.drop(gone);
        self.reactions.drop(gone);
        self.bounces.retain(|driver, _| !gone(*driver));
        self.lap_notes.drop_run(run);
    }

    /// The qualifying for the browsers where its drivers take turns: who
    /// drives when, and where they stand over all runs; run `shown` is on
    /// the track lanes. `None` for any other.
    pub(super) fn qualifying_plan_dto(&self, shown: Option<usize>) -> Option<QualifyingPlanDto> {
        let planned;
        let (qualifying, qualifiers) = match &self.heat {
            Some(heat) => heat.qualifying()?,
            None if self.kind == SessionKind::Qualifying => {
                planned = self.plan_qualifying().ok()?;
                (&planned.0, &planned.1)
            }
            None => return None,
        };
        if !qualifiers.by_run() {
            return None;
        }
        let begun = self.heat.is_some();
        let driver = |participant| qualifiers.driver(participant).unwrap_or_default();
        Some(QualifyingPlanDto {
            entrants: qualifiers.entries().filter_map(entrant).collect(),
            runs: (0..qualifying.run_count())
                .map(|run| QualifyingRunDto {
                    seats: qualifying
                        .seats(run)
                        .into_iter()
                        .map(|seat| QualifyingSeatDto {
                            lane: seat.lane,
                            driver: driver(seat.participant),
                        })
                        .collect(),
                    driven: qualifying.run_driven(run),
                })
                .collect(),
            current_run: qualifying.current_run().filter(|_| begun),
            shown_run: shown,
            standings: if begun {
                qualifying
                    .standings()
                    .iter()
                    .map(|s| QualifyingStandingDto {
                        driver: driver(s.participant),
                        laps: s.laps,
                        best_lap_ms: s.best_lap.map(saturating_millis),
                        lane: s.best_lap.map(|_| s.lane),
                        finished: s.finished,
                        laps_deducted: s.struck_laps,
                        disqualified: s.disqualified,
                    })
                    .collect()
            } else {
                Vec::new()
            },
        })
    }

    /// The chaos button of `lanes` paused the run, with who drives there.
    pub(super) fn chaos_called(&self, lanes: Lanes) -> AnnouncementDto {
        let mut called = AnnouncementDto::chaos_called(lanes);
        if let AnnouncementDto::ChaosCalled { rows, .. } = &mut called {
            let on: Vec<usize> = lanes.iter().collect();
            *rows = self.rows_named(&on);
        }
        called
    }

    /// The standings rows of who drives on the track lanes `lanes`; empty
    /// where each is the lane.
    pub(super) fn rows_named(&self, lanes: &[usize]) -> Vec<usize> {
        let rows: Vec<usize> = lanes.iter().map(|&lane| self.row_named(lane)).collect();
        if rows == lanes { Vec::new() } else { rows }
    }

    /// The standings row of whoever drives on track lane `lane` now: the
    /// lane, in qualifying the participant's of the run under way or next
    /// to start.
    pub(super) fn row_of_lane(&self, lane: usize) -> Option<usize> {
        match &self.heat {
            Some(Heat::Race { .. } | Heat::Meeting { .. }) => Some(lane),
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) => qualifiers.row_on(qualifying, qualifying.current_run(), lane),
            _ => None,
        }
    }

    /// The standings row of whoever drives on track lane `lane`, or drove
    /// there last while nobody does: the lane, in qualifying the
    /// participant's.
    pub(super) fn row_logged(&self, lane: usize) -> Option<usize> {
        match &self.heat {
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) => qualifiers.row_on(qualifying, qualifying.latest_run(), lane),
            _ => Some(lane),
        }
    }

    /// The standings row that race events name for whoever drives on track
    /// lane `lane`, or will at the next start; the lane itself if nobody
    /// does.
    pub(super) fn row_named(&self, lane: usize) -> usize {
        let row = match (&self.heat, self.kind) {
            (None, SessionKind::Qualifying) => {
                self.plan_qualifying()
                    .ok()
                    .and_then(|(qualifying, qualifiers)| {
                        qualifiers.row_on(&qualifying, qualifying.current_run(), lane)
                    })
            }
            _ => self.row_of_lane(lane),
        };
        row.unwrap_or(lane)
    }

    /// Who standings row `row` is in what the log is of (between heats the
    /// last one driven).
    pub(super) fn entry_of_row(&self, row: usize) -> Option<LaneEntry> {
        let heat = self.heat_logged();
        match self.heat.as_ref().and_then(Heat::qualifying) {
            Some((qualifying, qualifiers)) => qualifiers.entry_at(qualifying, (heat, row)).cloned(),
            None => self.shown_lane_entries(heat).get(row).cloned(),
        }
    }
}
