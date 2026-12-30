//! Penalties and lap corrections: giving, serving and taking them
//! back.

use super::*;

impl Session {
    /// Logs (and announces) stop-and-gos served or replaced since the
    /// last look.
    pub(super) fn watch_penalties(&mut self, now: Timestamp) {
        for view in self.penalty_views() {
            let key = (view.heat, view.record.id.0);
            let status = view.record.status;
            let was = self.penalty_seen.insert(key, status);
            // Replaced when the time ran out for the metre lap, but served
            // before, as was reported late.
            let served_after_all =
                (was, status) == (Some(PenaltyStatus::Replaced), PenaltyStatus::Served);
            if served_after_all {
                self.log.drop_replaced(view.record.id.0, view.heat);
            } else if !matches!(was, Some(PenaltyStatus::Pending { .. })) || was == Some(status) {
                continue;
            }
            let kind = match status {
                PenaltyStatus::Served => ResultEventKind::StopAndGoServed,
                PenaltyStatus::Replaced => ResultEventKind::StopAndGoReplaced,
                _ => continue,
            };
            if self.run.is_some() {
                let moment = self.moment(now);
                let on = (view.row, view.lane);
                self.log
                    .penalty(kind, on, view.record.id.0, view.heat, &moment);
            }
            if status == PenaltyStatus::Served {
                self.announcements
                    .push(AnnouncementDto::StopAndGoServed { lane: view.lane });
            }
        }
    }

    /// Every penalty of the run under way or just over.
    pub(super) fn penalty_views(&self) -> Vec<PenaltyView> {
        match &self.heat {
            Some(Heat::Race { race, .. }) => race
                .penalties()
                .records()
                .iter()
                .map(|record| PenaltyView {
                    heat: None,
                    row: record.lane,
                    run: None,
                    lane: record.lane,
                    record: *record,
                })
                .collect(),
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) => qualifying
                .penalties()
                .into_iter()
                .map(|(drive, record)| {
                    let (heat, row) = qualifiers.place(drive);
                    PenaltyView {
                        heat,
                        row,
                        run: numbered(qualifying, Some(drive.run)),
                        lane: drive.lane,
                        record,
                    }
                })
                .collect(),
            Some(Heat::Meeting { meeting, .. }) => (0..meeting.heats().len())
                .flat_map(|heat| {
                    meeting
                        .penalties(heat)
                        .into_iter()
                        .map(move |(_, lane, record)| PenaltyView {
                            heat: Some(heat),
                            row: lane,
                            run: None,
                            lane,
                            record,
                        })
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Gives `penalty` to standings row `lane` (in qualifying the
    /// participant), in heat `heat` of a race in heats (run `heat` of a
    /// qualifying by run) or the heat on show, now. For race control. More laps taken off at once than
    /// `MAX_PENALTY_LAPS` are refused as invalid, and so is a name longer
    /// than `MAX_PENALTY_NAME_CHARS` unless the race profile's catalog has
    /// it (from a file written before the limit).
    pub fn give_penalty(
        &mut self,
        lane: usize,
        heat: Option<usize>,
        penalty: PenaltyDto,
        name: Option<String>,
    ) -> Result<(), SessionError> {
        if let PenaltyDto::Laps { laps } = penalty
            && laps > MAX_PENALTY_LAPS
        {
            return Err(SessionError::Invalid);
        }
        let now = self.now();
        let penalty = penalty_of(penalty).ok_or(SessionError::NotAllowed)?;
        let name = name
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty());
        if name.as_deref().is_some_and(|name| {
            name.chars().count() > MAX_PENALTY_NAME_CHARS
                && !self
                    .profile()
                    .penalties
                    .catalog
                    .iter()
                    .any(|named| named.name == name)
        }) {
            return Err(SessionError::Invalid);
        }
        // A heat called up but not started takes none, rather than the
        // driver of the same lane in the heat before getting it.
        let heat = heat.or(self.heat_on_show());
        self.penalize(lane, heat, penalty, name, PenaltySource::RaceControl, now)
    }

    /// Gives `penalty` at `at`: journals, logs and announces it, and asks
    /// to save the result again if it was saved.
    pub(super) fn penalize(
        &mut self,
        row: usize,
        heat: Option<usize>,
        penalty: Penalty,
        name: Option<String>,
        source: PenaltySource,
        at: Timestamp,
    ) -> Result<(), SessionError> {
        let driving = self.heat_under_way();
        let (heat, id) = match &mut self.heat {
            Some(Heat::Race { race, .. }) => (None, race.penalize(row, penalty, at)),
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) => {
                let drive = qualifiers
                    .at(qualifying, (heat, row))
                    .ok_or(SessionError::NotAllowed)?;
                let id = qualifying.penalize_in(drive.participant, Some(drive.run), penalty, at);
                (qualifiers.place(drive).0, id)
            }
            Some(Heat::Meeting { meeting, .. }) => {
                let heat = heat
                    .or_else(|| latest_heat(meeting))
                    .ok_or(SessionError::NotAllowed)?;
                (Some(heat), meeting.penalize(heat, row, penalty, at))
            }
            _ => return Err(SessionError::NotAllowed),
        };
        let id = id.map_err(refused)?;
        let (on, run) = self.penalty_place(heat, id);
        self.journal(JournalEntry::Penalty {
            lane: row,
            heat,
            penalty: penalty_dto(penalty),
            name: name.clone(),
            source,
            at_ms: at.as_millis(),
            by: self.giver(),
        });
        self.penalty_meta.insert(
            (heat, id.0),
            PenaltyMeta {
                name,
                source,
                at_ms: self.run_clock_ms(run.or(heat), at),
            },
        );
        self.concerns_penalty(heat, id);
        if self.run.is_some() {
            let moment = self.moment_in(heat, run, at);
            self.log
                .penalty(ResultEventKind::Penalty, on, id.0, heat, &moment);
        }
        self.say_now(AnnouncementDto::Penalty {
            lane: on.0,
            penalty: penalty_dto(penalty),
        });
        self.save_again(heat);
        self.announce_end_of(driving, at);
        self.observe(at);
        Ok(())
    }

    /// The standings row and the track lane of penalty `id` (of heat
    /// `heat`), and its run in a qualifying of several.
    fn penalty_place(&self, heat: Option<usize>, id: PenaltyId) -> ((usize, usize), Option<usize>) {
        self.penalty_views()
            .into_iter()
            .find(|view| view.heat == heat && view.record.id == id)
            .map_or(((0, 0), None), |view| ((view.row, view.lane), view.run))
    }

    /// Takes penalty `id` (of heat `heat` in a race in heats) back. For
    /// race control.
    pub fn revoke_penalty(&mut self, heat: Option<usize>, id: usize) -> Result<(), SessionError> {
        let now = self.now();
        self.revoke_at(heat, id, now)
    }

    pub(super) fn revoke_at(
        &mut self,
        heat: Option<usize>,
        id: usize,
        at: Timestamp,
    ) -> Result<(), SessionError> {
        let id = PenaltyId(id);
        // Numbered over the whole qualifying: its run follows from the id.
        let mut views = self.penalty_views().into_iter();
        let of_run = views.find(|view| view.record.id == id);
        let of_run = of_run.and_then(|view| view.heat);
        let heat = match &mut self.heat {
            Some(Heat::Race { race, .. }) => race.revoke_penalty(id).map(|_| None),
            Some(Heat::Qualifying { qualifying, .. }) => {
                qualifying.revoke_penalty(id).map(|_| of_run)
            }
            Some(Heat::Meeting { meeting, .. }) => {
                let heat = heat.ok_or(SessionError::NotAllowed)?;
                meeting.revoke_penalty(heat, id).map(|_| Some(heat))
            }
            _ => return Err(SessionError::NotAllowed),
        }
        .map_err(refused)?;
        self.journal(JournalEntry::PenaltyRevoked {
            heat,
            id: id.0,
            at_ms: at.as_millis(),
            by: self.giver(),
        });
        self.penalty_seen
            .insert((heat, id.0), PenaltyStatus::Revoked);
        self.concerns_penalty(heat, id);
        let (on, run) = self.penalty_place(heat, id);
        if self.run.is_some() {
            let moment = self.moment_in(heat, run, at);
            self.log
                .penalty(ResultEventKind::PenaltyRevoked, on, id.0, heat, &moment);
        }
        self.save_again(heat);
        self.observe(at);
        Ok(())
    }

    /// Every correction of the run under way or just over.
    pub(super) fn correction_views(&self) -> Vec<CorrectionView> {
        match &self.heat {
            Some(Heat::Race { race, .. }) => race
                .corrections()
                .records()
                .iter()
                .map(|record| CorrectionView {
                    heat: None,
                    row: record.lane,
                    run: None,
                    lane: record.lane,
                    record: *record,
                })
                .collect(),
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) => qualifying
                .corrections()
                .into_iter()
                .map(|(drive, record)| {
                    let (heat, row) = qualifiers.place(drive);
                    CorrectionView {
                        heat,
                        row,
                        run: numbered(qualifying, Some(drive.run)),
                        lane: drive.lane,
                        record,
                    }
                })
                .collect(),
            Some(Heat::Meeting { meeting, .. }) => (0..meeting.heats().len())
                .flat_map(|heat| {
                    meeting
                        .corrections(heat)
                        .into_iter()
                        .map(move |(_, lane, record)| CorrectionView {
                            heat: Some(heat),
                            row: lane,
                            run: None,
                            lane,
                            record,
                        })
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Corrects the laps of standings row `lane` (in qualifying the
    /// participant), in heat `heat` of a race in heats (run `heat` of a
    /// qualifying by run) or the heat on show, now. For race control. More laps added or taken off at once
    /// than `MAX_LAP_ADJUSTMENT` are refused as invalid.
    pub fn correct(
        &mut self,
        lane: usize,
        heat: Option<usize>,
        correction: CorrectionDto,
    ) -> Result<(), SessionError> {
        if let CorrectionDto::AdjustLaps { laps } = correction
            && laps.abs_diff(0) > MAX_LAP_ADJUSTMENT as u64
        {
            return Err(SessionError::Invalid);
        }
        let now = self.now();
        // As for a penalty: refused for a heat called up but not started.
        let heat = heat.or(self.heat_on_show());
        self.correct_at(lane, heat, correction_of(correction), now)
    }

    /// Makes `correction` at `at`: journals and logs it, and asks to save
    /// the result again if it was saved.
    pub(super) fn correct_at(
        &mut self,
        row: usize,
        heat: Option<usize>,
        correction: Correction,
        at: Timestamp,
    ) -> Result<(), SessionError> {
        let driving = self.heat_under_way();
        let (heat, id) = match &mut self.heat {
            Some(Heat::Race { race, .. }) => (None, race.correct(row, correction, at)),
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) => {
                let drive = qualifiers
                    .at(qualifying, (heat, row))
                    .ok_or(SessionError::NotAllowed)?;
                let id = qualifying.correct_in(drive.participant, Some(drive.run), correction, at);
                (qualifiers.place(drive).0, id)
            }
            Some(Heat::Meeting { meeting, .. }) => {
                let heat = heat
                    .or_else(|| latest_heat(meeting))
                    .ok_or(SessionError::NotAllowed)?;
                (Some(heat), meeting.correct(heat, row, correction, at))
            }
            _ => return Err(SessionError::NotAllowed),
        };
        let id = id.map_err(refused)?;
        self.journal(JournalEntry::Correction {
            lane: row,
            heat,
            correction: correction_dto(correction),
            at_ms: at.as_millis(),
            by: self.giver(),
        });
        let mut views = self.correction_views().into_iter();
        let run = views
            .find(|view| view.heat == heat && view.record.id == id)
            .and_then(|view| view.run);
        self.correction_at
            .insert((heat, id.0), self.run_clock_ms(run.or(heat), at));
        self.concerns_correction(heat, id);
        self.log_correction(ResultEventKind::Correction, heat, id, at);
        self.save_again(heat);
        self.announce_end_of(driving, at);
        self.observe(at);
        Ok(())
    }

    /// Takes correction `id` (of heat `heat` in a race in heats) back; only
    /// the latest of its lane. For race control.
    pub fn revoke_correction(
        &mut self,
        heat: Option<usize>,
        id: usize,
    ) -> Result<(), SessionError> {
        let now = self.now();
        self.revoke_correction_at(heat, id, now)
    }

    pub(super) fn revoke_correction_at(
        &mut self,
        heat: Option<usize>,
        id: usize,
        at: Timestamp,
    ) -> Result<(), SessionError> {
        let id = CorrectionId(id);
        // As with penalties, its run in a qualifying follows from the id.
        let mut views = self.correction_views().into_iter();
        let of_run = views.find(|view| view.record.id == id);
        let of_run = of_run.and_then(|view| view.heat);
        let heat = match &mut self.heat {
            Some(Heat::Race { race, .. }) => race.revoke_correction(id).map(|_| None),
            Some(Heat::Qualifying { qualifying, .. }) => {
                qualifying.revoke_correction(id).map(|_| of_run)
            }
            Some(Heat::Meeting { meeting, .. }) => {
                let heat = heat.ok_or(SessionError::NotAllowed)?;
                meeting.revoke_correction(heat, id).map(|_| Some(heat))
            }
            _ => return Err(SessionError::NotAllowed),
        }
        .map_err(refused)?;
        self.journal(JournalEntry::CorrectionRevoked {
            heat,
            id: id.0,
            at_ms: at.as_millis(),
            by: self.giver(),
        });
        self.concerns_correction(heat, id);
        self.log_correction(ResultEventKind::CorrectionRevoked, heat, id, at);
        self.save_again(heat);
        self.observe(at);
        Ok(())
    }

    /// Logs that correction `id` (of heat `heat`) was made or taken back.
    fn log_correction(
        &mut self,
        kind: ResultEventKind,
        heat: Option<usize>,
        id: CorrectionId,
        at: Timestamp,
    ) {
        if self.run.is_none() {
            return;
        }
        let (on, run) = self
            .correction_views()
            .into_iter()
            .find(|view| view.heat == heat && view.record.id == id)
            .map_or(((0, 0), None), |view| ((view.row, view.lane), view.run));
        let moment = self.moment_in(heat, run, at);
        self.log.correction(kind, on, id.0, heat, &moment);
    }

    /// Keeps `pending`, due since `at`, for the next start. While a run is
    /// under way the journal keeps it too: the next heat has its drivers by
    /// then, so after a crash its start costs the same one. Before a run
    /// there is no journal, and nothing to continue.
    pub(super) fn wait_for_start(&mut self, pending: PendingPenalty, at: Timestamp) {
        if self.run.is_some() {
            self.journal(JournalEntry::PenaltyWaits {
                lane: pending.lane,
                penalty: penalty_dto(pending.penalty),
                source: pending.source,
                shared: pending.shared,
                at_ms: at.as_millis(),
            });
        }
        self.pending_penalties.push(pending);
    }

    /// Gives the penalties the race profile holds for the run that just
    /// started (e.g. for a false start) at `at`.
    pub(super) fn give_pending_penalties(&mut self, at: Timestamp) {
        for pending in std::mem::take(&mut self.pending_penalties) {
            if pending.shared && self.is_left_out(pending.lane) {
                continue;
            }
            if let Some(row) = self.row_of_lane(pending.lane) {
                let _ = self.penalize(row, None, pending.penalty, None, pending.source, at);
            }
        }
    }

    /// Gives `penalty` for a chaos button of `lanes` pressed at `at`, once
    /// to each lane; `running`: while the run ran, not during a countdown.
    ///
    /// A button of one lane costs whoever has that lane next, if nobody
    /// drives on it. One that several share costs only those who drive:
    /// the others had no part in it, and most are never at the track then.
    pub(super) fn penalize_chaos(
        &mut self,
        lanes: Lanes,
        penalty: Penalty,
        running: bool,
        at: Timestamp,
    ) {
        let shared = lanes.len() > 1;
        // The next heat of a race in heats (or run of a qualifying by run),
        // not the one driven before.
        let before_heat = match &self.heat {
            Some(Heat::Meeting { meeting, .. }) => meeting.heat_race().is_none(),
            Some(Heat::Qualifying {
                qualifying,
                qualifiers,
                ..
            }) => qualifiers.by_run() && qualifying.state() == QualifyingState::BetweenRuns,
            _ => false,
        };
        let at_once = self.heat.is_some() && self.run.is_some() && !before_heat;
        // All before the first: a penalty may end the run, and then others
        // drive on the lanes.
        let rows: Vec<_> = lanes
            .iter()
            .map(|lane| (lane, self.row_of_lane(lane).filter(|_| at_once)))
            .collect();
        for (lane, row) in rows {
            match row {
                Some(_) if shared && self.is_left_out(lane) => {}
                Some(row) => {
                    let _ = self.penalize(row, None, penalty, None, PenaltySource::Chaos, at);
                }
                None if shared && running => {}
                // During the countdown before a start: at the start.
                None => {
                    let pending = PendingPenalty {
                        lane,
                        penalty,
                        source: PenaltySource::Chaos,
                        shared,
                    };
                    self.wait_for_start(pending, at);
                }
            }
        }
    }

    /// Whether nobody drives on track lane `lane` in the race under way,
    /// though others do on theirs.
    fn is_left_out(&self, lane: usize) -> bool {
        matches!(&self.heat, Some(Heat::Race { race, .. }) if race.left_out(lane))
    }
}
