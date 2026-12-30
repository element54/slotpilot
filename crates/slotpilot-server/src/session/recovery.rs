//! The journal of the run under way, and recovering an interrupted
//! run from it.

use super::*;

/// The rules version of the journal `entries` if it is older than
/// [`OLDEST_RULES_VERSION`].
fn too_old(entries: &[JournalEntry]) -> Option<u32> {
    entries.iter().find_map(|entry| match entry {
        JournalEntry::Begin { rules_version, .. } if *rules_version < OLDEST_RULES_VERSION => {
            Some(*rules_version)
        }
        _ => None,
    })
}

impl Session {
    /// The changes to the journal since the last call, oldest first.
    pub fn take_journal_changes(&mut self) -> Vec<JournalChange> {
        std::mem::take(&mut self.journal_changes)
    }

    /// The race clock in milliseconds while a run is under way, for the
    /// journal: after a crash the run continues from there.
    pub fn journal_clock(&self) -> Option<u64> {
        self.heat.as_ref().map(|_| self.now().as_millis())
    }

    pub(super) fn journal(&mut self, entry: JournalEntry) {
        if self.replay.is_none() {
            self.journal_changes
                .push(JournalChange::Append(Box::new(entry)));
        }
    }

    /// Journals `entry` now, or, while no run is under way, once the next
    /// run begins.
    pub(super) fn journal_or_hold(&mut self, entry: JournalEntry) {
        if self.replay.is_some() {
            return;
        }
        if self.run.is_none() {
            self.pending_journal.push(entry);
        } else {
            self.journal(entry);
        }
    }

    /// What a run begins with, as the journal records it.
    pub(super) fn begin_entry(&self) -> JournalEntry {
        JournalEntry::Begin {
            kind: self.kind,
            track_id: self.track.id.clone(),
            track: self.track.to_json(),
            race_id: self.profile().id.clone(),
            race: self.profile().to_json(),
            lanes: self.lane_entries.clone(),
            entrants: self.field.entrants().cloned().collect(),
            places: Some(self.field.places()),
            order: self.order,
            draw: self.draw.clone(),
            qualifying_result: self.qualifying_result.clone(),
            heat_plan: HEAT_PLAN_VERSION,
            rules_version: RULES_VERSION,
            track_record_ms: self.track_record_ms(),
            start_gaps_ms: self
                .start_gaps
                .iter()
                .map(|&gap| saturating_millis(gap))
                .collect(),
            control_unit: self.control_unit_run,
            qualifying_draw: self.qualifying_draw_begun(),
        }
    }

    /// Takes the choices of a `Begin` entry.
    fn restore(&mut self, entry: &JournalEntry) -> Result<(), SessionError> {
        let JournalEntry::Begin {
            kind,
            track_id,
            track,
            race_id,
            race,
            lanes,
            entrants,
            places,
            order,
            draw,
            qualifying_result,
            heat_plan: _,
            rules_version,
            track_record_ms,
            start_gaps_ms,
            control_unit,
            qualifying_draw,
        } = entry
        else {
            return Err(SessionError::NotAllowed);
        };
        let broken = |_| SessionError::NoProfiles;
        let mut track = TrackProfile::from_json(track_id, track).map_err(broken)?;
        // Begun before profiles had UUIDs: the file of that id has it now.
        track.uuid = track.uuid.or_else(|| {
            let mut stored = self.tracks.iter();
            stored.find(|stored| stored.id == *track_id)?.uuid
        });
        self.set_track(track);
        if *kind == SessionKind::Mini {
            // A mini race's profile has no name, which a profile file must.
            let mut file: serde_json::Value =
                serde_json::from_str(race).map_err(|_| SessionError::NoProfiles)?;
            file["name"] = "Mini".into();
            let profile = RaceProfile::from_json(race_id, &file.to_string())
                .map_err(|_| SessionError::NoProfiles)?;
            self.mini = MiniRace::of_profile(&profile);
            self.mini_profile = self.mini.profile().map_err(|_| SessionError::NoProfiles)?;
        } else {
            let mut profile = RaceProfile::from_json(race_id, race).map_err(broken)?;
            profile.uuid = profile.uuid.or_else(|| {
                let mut stored = self.races.iter();
                stored.find(|stored| stored.id == *race_id)?.uuid
            });
            if *rules_version < 7
                && profile
                    .rules
                    .tires
                    .as_ref()
                    .is_some_and(|tires| !tires.wear)
            {
                // Raced without tires: rain alone was only weather.
                profile.rules.tires = None;
            }
            if *rules_version < 11
                && let Some(rain) = &mut profile.rules.rain
            {
                // Its rain was drawn on the grid the file gives.
                rain.grid = rain_grid_of(race);
            }
            if profile.id != self.race_profile.id {
                // Lengths set in setup for another profile, e.g. while the
                // run was offered, are not this profile's: back in setup it
                // is chosen with its own.
                self.lengths = Lengths::default();
            }
            self.race_profile = profile;
        }
        self.rules_version = *rules_version;
        self.kind = *kind;
        let count = self.track.lanes.len();
        self.field = match places {
            Some(places) => self.field_of(lanes, entrants, places),
            // Begun when a race in heats had drivers of its own: the field
            // is who drives in the run.
            None if self.heats_next() => {
                let mut field = Field::new(count);
                field.set(entrants.clone())?;
                field
            }
            None => Field::of_lanes(lanes.clone(), count),
        };
        // As they were, whatever the field makes of them.
        self.lane_entries = lanes.clone();
        self.order = *order;
        self.draw = draw.clone();
        self.qualifying_result = qualifying_result.clone();
        self.start_gaps = start_gaps_ms
            .iter()
            .map(|&gap| Duration::from_millis(gap))
            .collect();
        self.control_unit_run = *control_unit;
        if let Some(draw) = qualifying_draw {
            self.qualifying_draw = draw.clone();
        }
        if let Some(replay) = &mut self.replay {
            replay.by_run = qualifying_draw.is_some();
        }
        if let Some(record) = track_record_ms
            && let Some(replay) = &mut self.replay
        {
            self.track_record = Some((track_id.clone(), Some(*record)));
            replay.track_record = true;
        }
        Ok(())
    }

    /// The field of `entrants` on their `places`, with the cars of the
    /// `lanes` nobody has, as journaled.
    fn field_of(
        &self,
        lanes: &[LaneEntry],
        entrants: &[EntrantDto],
        places: &[Option<usize>],
    ) -> Field {
        let cars = lanes
            .iter()
            .map(|entry| entry.car.clone().filter(|_| entry.driver.is_none()))
            .collect();
        Field::restored(entrants.to_vec(), places, cars, self.track.lanes.len())
    }

    /// Rebuilds a run from its journal, without new journal entries,
    /// results or race events. Returns the latest time on the race clock
    /// the journal knows of.
    fn replay(
        &mut self,
        entries: &[JournalEntry],
        clock_ms: Option<u64>,
    ) -> Result<Timestamp, SessionError> {
        self.replay = Some(Replay {
            runs: entries
                .iter()
                .filter_map(|entry| match entry {
                    JournalEntry::Run { id, utc } => Some((id.clone(), utc.clone())),
                    _ => None,
                })
                .collect(),
            utc: (self.wall_clock)(),
            by_run: false,
            track_record: false,
        });
        let mut last = Timestamp::from_millis(clock_ms.unwrap_or(0));
        let mut outcome = Ok(());
        let earlier = std::mem::take(&mut self.result_changes);
        for entry in entries {
            match entry {
                JournalEntry::Begin { .. } => {
                    outcome = self.restore(entry);
                    if outcome.is_err() {
                        break;
                    }
                }
                JournalEntry::Run { .. } => {}
                JournalEntry::Command {
                    command,
                    at_ms,
                    utc,
                    by,
                } => {
                    if let Some(replay) = &mut self.replay {
                        replay.utc = utc.clone();
                    }
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    // It was accepted then, so it is again.
                    let _ = self.acting_as(by.clone(), |s| s.command_at(*command, at));
                    if *command == Command::Start {
                        // What waited for it was given then: it follows as
                        // penalties of its own.
                        self.pending_penalties.clear();
                    }
                }
                JournalEntry::Pass {
                    lane,
                    at_ms,
                    device,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    self.apply_event(TrackEvent::Pass { lane: *lane, at }, *device);
                }
                JournalEntry::Leave {
                    lane,
                    at_ms,
                    device,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    self.apply_event(TrackEvent::Leave { lane: *lane, at }, *device);
                }
                JournalEntry::Sector {
                    lane,
                    sector,
                    at_ms,
                    device,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    let event = TrackEvent::Sector {
                        lane: *lane,
                        sector: *sector,
                        at,
                    };
                    self.apply_event(event, *device);
                }
                JournalEntry::SpeedTrap {
                    lane,
                    entered_ms,
                    at_ms,
                    device,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    let event = TrackEvent::SpeedTrap {
                        lane: *lane,
                        entered: Timestamp::from_millis(*entered_ms),
                        at,
                    };
                    self.apply_event(event, *device);
                }
                JournalEntry::RefuelEnter {
                    lane,
                    at_ms,
                    device,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    self.apply_event(TrackEvent::RefuelEnter { lane: *lane, at }, *device);
                }
                JournalEntry::RefuelExit {
                    lane,
                    at_ms,
                    device,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    self.apply_event(TrackEvent::RefuelExit { lane: *lane, at }, *device);
                }
                JournalEntry::Chaos {
                    lane,
                    lanes,
                    at_ms,
                    device,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    let lanes = Lanes::written(*lane, lanes);
                    self.say_by(AnnouncementDto::chaos_called(lanes), at, *device);
                }
                JournalEntry::ConnectionLost { at_ms, device } => {
                    let at = Timestamp::from_millis(*at_ms);
                    self.say_by(AnnouncementDto::ConnectionLost, at, *device);
                }
                JournalEntry::Penalty {
                    lane,
                    heat,
                    penalty,
                    name,
                    source,
                    at_ms,
                    by,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    if let Some(penalty) = penalty_of(*penalty) {
                        let _ = self.acting_as(by.clone(), |s| {
                            s.penalize(*lane, *heat, penalty, name.clone(), *source, at)
                        });
                    }
                }
                JournalEntry::PenaltyWaits {
                    lane,
                    penalty,
                    source,
                    shared,
                    at_ms,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    if let Some(penalty) = penalty_of(*penalty) {
                        let pending = PendingPenalty {
                            lane: *lane,
                            penalty,
                            source: *source,
                            shared: *shared,
                        };
                        self.wait_for_start(pending, at);
                    }
                }
                JournalEntry::PenaltyRevoked {
                    heat,
                    id,
                    at_ms,
                    by,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    let _ = self.acting_as(by.clone(), |s| s.revoke_at(*heat, *id, at));
                }
                JournalEntry::Correction {
                    lane,
                    heat,
                    correction,
                    at_ms,
                    by,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    let _ = self.acting_as(by.clone(), |s| {
                        s.correct_at(*lane, *heat, correction_of(*correction), at)
                    });
                }
                JournalEntry::CorrectionRevoked {
                    heat,
                    id,
                    at_ms,
                    by,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    let _ = self.acting_as(by.clone(), |s| s.revoke_correction_at(*heat, *id, at));
                }
                JournalEntry::MetreLaps { marks, at_ms, by } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    let _ = self.acting_as(by.clone(), |s| s.enter_metre_laps_at(marks, at));
                }
                JournalEntry::Positions {
                    heat,
                    marks,
                    at_ms,
                    by,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    let _ = self.acting_as(by.clone(), |s| s.note_positions_at(*heat, marks, at));
                }
                JournalEntry::EndWithMetreLaps {
                    metre_laps,
                    at_ms,
                    utc,
                    by,
                } => {
                    if let Some(replay) = &mut self.replay {
                        replay.utc = utc.clone();
                    }
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    let _ = self.acting_as(by.clone(), |s| {
                        s.ending_with(metre_laps, |s| s.command_at(Command::End, at))
                    });
                }
                JournalEntry::HeatRolledOut { at_ms } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    self.observe(at);
                }
                JournalEntry::DriverChange {
                    lane,
                    driver,
                    at_ms,
                    by,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    let _ = self.acting_as(by.clone(), |s| s.change_driver_at(*lane, *driver, at));
                }
                JournalEntry::PracticeLanes {
                    lanes,
                    entrants,
                    places,
                    changed,
                    at_ms,
                    by,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    self.field = self.field_of(lanes, entrants, places);
                    // As they were, whatever the field makes of them.
                    self.lane_entries = lanes.clone();
                    self.acting_as(by.clone(), |s| s.hand_over_lanes(changed, at));
                }
                JournalEntry::Logged {
                    kind,
                    lane,
                    lanes,
                    device,
                    at_ms,
                    by,
                } => {
                    let at = Timestamp::from_millis(*at_ms);
                    last = last.max(at);
                    if *kind == ResultEventKind::Countdown {
                        self.call_up_next_heat();
                    }
                    let moment = self.acting_as(by.clone(), |s| s.log_moment(at));
                    let device = device.and_then(|id| self.result_device(id));
                    let lanes = Lanes::written(*lane, lanes);
                    self.log.note_device(*kind, lanes, device, &moment);
                }
            }
        }
        self.replay = None;
        // Its best start was announced before the crash, or comes too late.
        self.reactions.settle();
        // Race events of the replay were announced before the crash, and
        // its results saved, unless the crash came between writing the
        // journal and saving them: they go to be saved where missing.
        self.collect_results();
        let rebuilt = rebuilt_results(std::mem::replace(&mut self.result_changes, earlier));
        self.result_changes.extend(rebuilt);
        self.announcements.clear();
        self.new_runs.clear();
        outcome.map(|()| last)
    }

    /// Looks at the journal found on start: if it holds a run that is not
    /// over, race control is asked whether to continue it. Otherwise the
    /// journal is cleared, also one of a version before 0.1.0, whose run
    /// is not continued. Only in setup.
    pub fn offer_recovery(&mut self, entries: Vec<JournalEntry>, clock_ms: Option<u64>) {
        if entries.is_empty() || !self.in_setup() {
            return;
        }
        if let Some(version) = too_old(&entries) {
            tracing::warn!(
                "the journal of the last run was written by a version before 0.1.0 \
                 (rules version {version}); its run is not continued"
            );
            self.journal_changes.push(JournalChange::Clear);
            return;
        }
        let mut rebuilt = Vec::new();
        let interrupted = Session::new(
            self.devices.clone(),
            self.tracks.clone(),
            self.races.clone(),
        )
        .ok()
        .and_then(|mut scratch| {
            let last = scratch.replay(&entries, clock_ms).ok()?;
            if scratch.heat.is_none() || scratch.planned_otherwise(&entries) {
                return None;
            }
            if scratch.is_over() {
                // Nothing to continue, but its results may be missing.
                rebuilt = scratch.take_result_changes();
                return None;
            }
            scratch.clock = Some(ClockShift {
                controller_at: scratch.devices.now(),
                session_at: last,
            });
            let snapshot = scratch.snapshot();
            let command_run = scratch.command_run(CommandAction::RecoverRun);
            let unsaved = scratch.unsaved_laps();
            let run = scratch.run.as_ref()?;
            Some(Recovery {
                info: RecoveryDto {
                    kind: scratch.kind,
                    track: scratch.track.name.clone(),
                    race_profile: scratch.profile().name.clone(),
                    started_at: run.info.started_at.clone(),
                    elapsed_ms: snapshot.elapsed_ms,
                },
                run: Some(run.id.clone()),
                entries,
                clock_ms,
                command_run,
                unsaved,
            })
        });
        match interrupted {
            Some(recovery) => self.recovery = Some(recovery),
            None => {
                self.result_changes.extend(rebuilt);
                self.journal_changes.push(JournalChange::Clear);
            }
        }
    }

    /// Whether the run of the journal `entries` is a race in heats, or a
    /// qualifying of everyone on every lane, that an earlier version put
    /// into other heats: replaying it here would give laps to the wrong
    /// drivers.
    fn planned_otherwise(&self, entries: &[JournalEntry]) -> bool {
        let rotates = match &self.heat {
            Some(Heat::Meeting { meeting, .. }) => match meeting.rules().format {
                MeetingFormat::Rotation { .. } => true,
                MeetingFormat::HeatsAndFinal { heat_rotation, .. } => heat_rotation.is_some(),
                MeetingFormat::Bracket => true,
            },
            Some(Heat::Qualifying { qualifiers, .. }) => {
                qualifiers.by_run() && self.profile().qualifying.style == QualifyingStyle::EveryLane
            }
            _ => false,
        };
        rotates
            && entries.iter().any(|entry| match entry {
                JournalEntry::Begin { heat_plan, .. } => *heat_plan != HEAT_PLAN_VERSION,
                _ => false,
            })
    }

    /// Continues the interrupted run, paused where it stopped.
    pub fn recover(&mut self) -> Result<(), SessionError> {
        // The commands of the run name those who gave them; nobody
        // commanded the pause it stopped in.
        self.unattended(Self::recover_run)
    }

    fn recover_run(&mut self) -> Result<(), SessionError> {
        self.ensure_setup()?;
        let recovery = self.recovery.take().ok_or(SessionError::NotAllowed)?;
        self.cut_free_laps();
        self.log = RunLog::default();
        // What waited for a start in setup was for another run.
        self.pending_journal.clear();
        self.pending_penalties.clear();
        let last = match self.replay(&recovery.entries, recovery.clock_ms) {
            Ok(last) => last,
            Err(error) => {
                self.heat = None;
                self.run = None;
                self.choose_stored_race();
                self.journal_changes.push(JournalChange::Clear);
                return Err(error);
            }
        };
        self.clock = Some(ClockShift {
            controller_at: self.devices.now(),
            session_at: last,
        });
        if self.snapshot().state == RaceStatus::Running
            && self.command_at(Command::Pause, last).is_ok()
        {
            let utc = self.utc();
            self.journal(JournalEntry::Command {
                command: Command::Pause,
                at_ms: last.as_millis(),
                utc,
                by: None,
            });
        }
        Ok(())
    }

    /// Throws the interrupted run away, with what was saved of it.
    pub fn discard_recovery(&mut self) -> Result<(), SessionError> {
        let recovery = self.recovery.take().ok_or(SessionError::NotAllowed)?;
        if let Some(run) = recovery.run {
            self.result_changes.push(ResultChange::Forget {
                run,
                state: thrown_away(true),
                unsaved: recovery.unsaved,
            });
        }
        self.journal_changes.push(JournalChange::Clear);
        Ok(())
    }
}
