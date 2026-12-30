//! Replays of saved results, and the replay race control plays on every
//! display.

use slotpilot_store::{ResultLane, ResultTrack};

use super::*;

impl App {
    /// A saved result as the race views replay it, with its run's other
    /// results (the heats of a race in heats) and the drivers, cars, teams
    /// and lanes as known now; `unknown_result` without such a result,
    /// `nothing_to_replay` for an overall result without its heats.
    pub fn replay_of(&self, id: i64) -> Result<Replay, ErrorCode> {
        let (mut chosen, run) = {
            let db = self.roster.db();
            let chosen = db
                .result(slotpilot_store::ResultId(id))
                .map_err(|error| {
                    tracing::error!("cannot read result {id} for a replay: {error}");
                    ErrorCode::NotAllowed
                })?
                .ok_or(ErrorCode::UnknownResult)?;
            let run = db.run_results(&chosen.run).unwrap_or_else(|error| {
                tracing::error!("cannot read the run of result {id} for a replay: {error}");
                Vec::new()
            });
            (chosen, run)
        };
        let own = self.own_tracks.now();
        own.place(&mut chosen);
        let run = own.placed(run);
        // A track of another installation may have the id of one here.
        let track = own.track_of(&chosen);
        let logo = track.and_then(|track| track_logo_url(&self.profile_dir, track));
        let mut known = Known {
            lanes: self.lanes_of(&chosen.result.track, track),
            logo,
            ..Known::default()
        };
        // An imported result's ids are another installation's.
        if !chosen.imported {
            let results = run
                .iter()
                .map(|saved| &saved.result)
                .chain(std::iter::once(&chosen.result));
            let (drivers, cars, teams) = people_of(results);
            let db = self.roster.db();
            known.drivers = drivers
                .into_iter()
                .filter_map(|id| db.driver(DriverId(id)).ok().flatten())
                .map(|driver| self.roster.driver_ref(&driver))
                .collect();
            known.cars = cars
                .into_iter()
                .filter_map(|id| db.car(CarId(id)).ok().flatten())
                .map(|car| CarRef {
                    id: car.id.0,
                    name: car.name.clone(),
                    scale: car.scale,
                    photo: self.roster.car_photo(car.id),
                })
                .collect();
            known.teams = teams
                .into_iter()
                .filter_map(|id| db.team(TeamId(id)).ok().flatten())
                .map(|team| self.roster.team_ref(&team))
                .collect();
        }
        let run = if run.iter().any(|saved| saved.id == chosen.id) {
            run
        } else {
            vec![chosen.clone()]
        };
        Replay::new(&chosen, &run, known).ok_or(ErrorCode::NothingToReplay)
    }

    /// The lanes a result was driven on: as it keeps them, else as the
    /// track profile `here` has them now; none without either.
    fn lanes_of(&self, track: &ResultTrack, here: Option<&str>) -> Vec<KnownLane> {
        if track.lanes.is_empty() {
            let profile = here.and_then(|here| self.session().track_profile(here).cloned());
            return profile.map_or_else(Vec::new, |profile| {
                known_lanes(ResultTrack::of(&profile).lanes)
            });
        }
        known_lanes(track.lanes.clone())
    }

    /// What a display replays for itself as result `id`: the sample race
    /// for 0 ([`sample::SAMPLE_RESULT`], which no saved result has), else
    /// the saved result ([`App::replay_of`]).
    pub fn own_replay(&self, id: i64) -> Result<Arc<Replay>, ErrorCode> {
        if id == sample::SAMPLE_RESULT {
            return Ok(sample::replay());
        }
        self.replay_of(id).map(Arc::new)
    }

    /// Plays saved result `id` on every display from its beginning, while
    /// no run is under way.
    pub(super) fn start_replay(&self, id: i64) -> Result<(), ErrorCode> {
        if !self.replay_may_run() {
            return Err(ErrorCode::NotAllowed);
        }
        let replay = self.replay_of(id)?;
        let player = ReplayPlayer::new(Arc::new(replay), Instant::now());
        *self.replay.lock_or_recover() = Some(player);
        self.send_replay(Vec::new());
        Ok(())
    }

    /// Whether a replay may play on every display: no run under way and no
    /// start lights counting down.
    fn replay_may_run(&self) -> bool {
        let session = self.session();
        !session.counting_down()
            && matches!(
                session.snapshot().state,
                RaceStatus::Setup | RaceStatus::Over
            )
    }

    /// Steers the replay on every display; `not_allowed` without one.
    pub(super) fn control_replay(&self, change: ReplayChange) -> Result<(), ErrorCode> {
        {
            let mut replay = self.replay.lock_or_recover();
            let player = replay.as_mut().ok_or(ErrorCode::NotAllowed)?;
            player.change(change, Instant::now())?;
        }
        self.send_replay(Vec::new());
        Ok(())
    }

    /// Ends the replay on every display, if one plays.
    pub(super) fn end_replay(&self) {
        let ended = self.replay.lock_or_recover().take().is_some();
        if ended {
            let _ = self.updates.send(self.replay_json());
        }
    }

    /// Moves the replay on every display on, sends it with what it
    /// announces, and ends it once it has played to its end. Called ten
    /// times a second.
    pub fn tick_replay(&self) {
        let (events, over) = {
            let mut replay = self.replay.lock_or_recover();
            let Some(player) = replay.as_mut() else {
                return;
            };
            if player.paused() {
                return;
            }
            let events = player.advance(Instant::now());
            (events, player.at_end())
        };
        self.send_replay(events);
        if over {
            self.end_replay();
        }
    }

    /// Sends the replay on every display with `events`, what it announced
    /// since the last message.
    fn send_replay(&self, events: Vec<crate::protocol::AnnouncementDto>) {
        let replay = self
            .replay
            .lock_or_recover()
            .as_ref()
            .map(|player| Box::new(player.dto(ReplayScope::All, events)));
        let _ = self
            .updates
            .send(to_json(&ServerMessage::Replay { replay }));
    }

    /// The replay on every display as JSON, `null` without one.
    pub fn replay_json(&self) -> String {
        let replay = self
            .replay
            .lock_or_recover()
            .as_ref()
            .map(|player| Box::new(player.dto(ReplayScope::All, Vec::new())));
        to_json(&ServerMessage::Replay { replay })
    }
}

fn known_lanes(lanes: Vec<ResultLane>) -> Vec<KnownLane> {
    let lanes = lanes.into_iter().map(|lane| KnownLane {
        name: lane.name,
        color: lane.color,
        length_cm: lane.length_cm,
    });
    lanes.collect()
}
