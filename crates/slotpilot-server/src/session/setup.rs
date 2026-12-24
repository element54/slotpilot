//! Setup: what runs next, the profiles, the entrants and their start
//! order, and the choices kept across a restart.

use slotpilot_store::show_needed_years;

use super::*;

impl Session {
    /// Names the run the next start begins `name` (none: no name), e.g.
    /// "Club race December": asked for as a [`ResultChange::Name`] once the
    /// run begins (when the start lights go out). It stays for the run a
    /// restart begins again and is emptied by [`Command::BackToSetup`]; a
    /// start that begins no new run (the next heat) leaves it unused. Part
    /// of the setup choices; it changes nothing of a run under way. Answers
    /// the name it replaces, to put back if a start naming it is refused.
    pub fn name_next_run(&mut self, name: Option<String>) -> Option<String> {
        std::mem::replace(&mut self.next_run_name, name)
    }

    /// Chooses what the next start begins. Only in setup.
    pub fn select_kind(&mut self, kind: SessionKind) -> Result<(), SessionError> {
        self.ensure_setup()?;
        if kind != self.kind {
            self.forget_pending();
        }
        self.restart_next &= kind == self.kind;
        self.kind = kind;
        self.seats_changed();
        Ok(())
    }

    /// Sets up the mini race. Only in setup.
    pub fn set_mini(&mut self, mini: MiniRace) -> Result<(), SessionError> {
        self.ensure_setup()?;
        let profile = mini.profile().map_err(|_| SessionError::Invalid)?;
        if mini != self.mini && self.kind == SessionKind::Mini {
            self.forget_pending();
            self.restart_next = false;
        }
        self.mini = mini;
        self.mini_profile = profile;
        self.seats_changed();
        Ok(())
    }

    /// Sets who drives what on each lane, as the browsers should show it.
    pub fn set_lane_entries(&mut self, entries: Vec<LaneEntry>) {
        self.lane_entries = entries;
        self.name_lanes();
        self.seats_changed();
    }

    /// Shows the years of birth of the drivers on the track's lanes who
    /// share their name with another there; entries of lanes the track
    /// does not have are in no run.
    pub(super) fn name_lanes(&mut self) {
        let lanes = self.track.lanes.len();
        show_needed_years(
            self.lane_entries
                .iter_mut()
                .take(lanes)
                .flat_map(|entry| entry.drivers.iter_mut().chain(&mut entry.driver)),
        );
    }

    /// Chooses who drives in a race in heats, in race control's order.
    /// Only in setup; nobody twice.
    pub fn set_entrants(&mut self, entrants: Vec<EntrantDto>) -> Result<(), SessionError> {
        self.ensure_setup()?;
        self.forget_pending();
        let mut ids: Vec<i64> = entrants
            .iter()
            .flat_map(|entrant| {
                std::iter::once(entrant.driver.id).chain(
                    entrant
                        .drivers
                        .iter()
                        .map(|d| d.id)
                        .filter(|&id| id != entrant.driver.id),
                )
            })
            .collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        let twice = ids.len() != count;
        if twice {
            return Err(SessionError::NotAllowed);
        }
        self.entrants = entrants;
        let drawn = |entrant: &EntrantDto| self.draw.contains(&entrant.driver.id);
        if self.order == StartOrder::Random && !self.entrants.iter().all(drawn) {
            self.draw();
        }
        self.seats_changed();
        Ok(())
    }

    /// The entrants as they are chosen, by id, e.g. to read their names
    /// again after a change.
    pub fn entrant_ids(&self) -> Vec<EntrantInput> {
        self.entrants
            .iter()
            .map(|entrant| EntrantInput {
                driver: entrant.driver.id,
                car: entrant.car.as_ref().map(|car| car.id),
                team: entrant.team.as_ref().and_then(|team| team.id),
                co_drivers: entrant
                    .drivers
                    .iter()
                    .map(|d| d.id)
                    .filter(|&id| id != entrant.driver.id)
                    .collect(),
            })
            .collect()
    }

    /// Replaces the entrants with fresh copies of themselves, e.g. after a
    /// driver was renamed or deleted. A race under way keeps its own.
    pub fn refresh_entrants(&mut self, entrants: Vec<EntrantDto>) {
        self.entrants = entrants;
        self.seats_changed();
    }

    /// Chooses how the start order is decided. Only in setup.
    pub fn set_start_order(&mut self, order: StartOrder) -> Result<(), SessionError> {
        self.ensure_setup()?;
        self.forget_pending();
        if order == StartOrder::Random && self.order != StartOrder::Random {
            self.draw();
        }
        self.order = order;
        self.seats_changed();
        Ok(())
    }

    /// Draws a new random start order. Only in setup.
    pub fn draw_start_order(&mut self) -> Result<(), SessionError> {
        self.ensure_setup()?;
        self.forget_pending();
        self.order = StartOrder::Random;
        self.draw();
        self.seats_changed();
        Ok(())
    }

    fn draw(&mut self) {
        self.draw = self.entrants.iter().map(|e| e.driver.id).collect();
        shuffle(&mut self.draw);
    }

    /// The entrants in start order.
    pub(super) fn start_order(&self) -> Vec<EntrantDto> {
        let ranking = match self.order {
            StartOrder::Manual => None,
            StartOrder::Random => Some(self.draw.as_slice()),
            StartOrder::Qualifying => self.qualifying_result.as_deref(),
        };
        let mut entrants = self.entrants.clone();
        if let Some(ranking) = ranking {
            // A stable sort: drivers not ranked keep race control's order.
            entrants.sort_by_key(|entrant| {
                ranking
                    .iter()
                    .position(|&id| id == entrant.driver.id)
                    .unwrap_or(usize::MAX)
            });
        }
        entrants
    }

    /// Chooses the track profile for the next race. Only in setup.
    pub fn select_track(&mut self, id: &str) -> Result<(), SessionError> {
        self.ensure_setup()?;
        if id != self.track.id {
            self.forget_pending();
        }
        self.restart_next &= id == self.track.id;
        let track = find(&self.tracks, id, |p| &p.id)?.clone();
        self.set_track(track);
        Ok(())
    }

    /// Chooses the race profile for the next race. Only in setup. Another
    /// profile than the chosen one drops the lengths set in its place.
    pub fn select_race(&mut self, id: &str) -> Result<(), SessionError> {
        self.ensure_setup()?;
        let stored = find(&self.races, id, |p| &p.id)?.clone();
        if id != self.race_profile.id {
            self.forget_pending();
            self.lengths = Lengths::default();
        }
        self.restart_next &= id == self.race_profile.id;
        self.take_race(stored);
        self.seats_changed();
        Ok(())
    }

    /// Sets the length of `kind` for the next runs in place of the race
    /// profile's (`None`: the profile's again): the race's laps or
    /// duration, practice's time limit or qualifying's laps or duration,
    /// of the profile's kind. It holds until another race profile is
    /// chosen; the profile itself stays as it is stored. Only in setup, so
    /// a run under way, also a race in heats between its heats, keeps the
    /// length it began with; `Invalid` for a mini race, a kind without
    /// such a length or a length that does not fit.
    pub fn set_length(
        &mut self,
        kind: SessionKind,
        length: Option<RunLength>,
    ) -> Result<(), SessionError> {
        self.ensure_setup()?;
        let of = length_of(kind).ok_or(SessionError::Invalid)?;
        let stored = self.stored_race().clone();
        stored.length(of).ok_or(SessionError::Invalid)?;
        if let Some(length) = length {
            stored
                .with_length(of, length)
                .ok_or(SessionError::Invalid)?;
        }
        let before = self.lengths;
        self.lengths.set(of, length);
        self.take_race(stored);
        // Only the chosen kind's length changes the next start.
        if self.lengths != before && kind == self.kind {
            self.forget_pending();
            self.restart_next = false;
        }
        Ok(())
    }

    /// The length of the chosen kind race control may change in setup,
    /// and what it set in place of the race profile's.
    pub(super) fn setup_length(&self) -> Option<SetupLengthDto> {
        let of = length_of(self.kind)?;
        Some(SetupLengthDto {
            kind: self.kind,
            profile: self.stored_race().length(of)?,
            changed: self.lengths.get(of),
        })
    }

    /// The chosen race profile as it is stored, without the lengths set
    /// in setup; the one in use if it is stored no more.
    fn stored_race(&self) -> &RaceProfile {
        find(&self.races, &self.race_profile.id, |p| &p.id).unwrap_or(&self.race_profile)
    }

    /// Chooses race profile `stored`, as it is stored, with the lengths set
    /// in setup that fit it in place of its own.
    pub(super) fn take_race(&mut self, stored: RaceProfile) {
        (self.race_profile, self.lengths) = stored.with_lengths(&self.lengths);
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
        let track = find(&tracks, &self.track.id, |p| &p.id)
            .unwrap_or(first_track)
            .clone();
        self.set_track(track);
        let race = find(&races, &self.race_profile.id, |p| &p.id).unwrap_or(first_race);
        if race.id != self.race_profile.id {
            self.lengths = Lengths::default();
        }
        self.take_race(race.clone());
        self.tracks = tracks;
        self.races = races;
        self.seats_changed();
        Ok(())
    }

    /// The ids of the track profiles there are, the chosen one's included.
    pub fn track_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.tracks.iter().map(|track| track.id.clone()).collect();
        if !ids.contains(&self.track.id) {
            ids.push(self.track.id.clone());
        }
        ids
    }

    /// Where the logos of the track profiles are served, by profile id;
    /// without those that have none. Only shown, so at any time.
    pub fn set_track_logos(&mut self, logos: HashMap<String, String>) {
        self.track_logos = logos;
    }

    /// The chosen track profile.
    pub fn track(&self) -> &TrackProfile {
        &self.track
    }

    /// The chosen race profile.
    pub fn race_profile(&self) -> &RaceProfile {
        &self.race_profile
    }

    /// Everyone on the lanes and among the entrants, as lanes' entries.
    pub fn everyone(&self) -> Vec<LaneEntry> {
        let entrants = self.entrants.iter().map(|entrant| LaneEntry {
            driver: Some(entrant.driver.clone()),
            car: None,
            team: entrant.team.clone(),
            drivers: entrant.drivers.clone(),
        });
        self.lane_entries.iter().cloned().chain(entrants).collect()
    }

    /// The track profile `id`, if there is one.
    pub fn track_profile(&self, id: &str) -> Option<&TrackProfile> {
        std::iter::once(&self.track)
            .chain(&self.tracks)
            .find(|track| track.id == id)
    }

    /// The ids of the chosen track and race profile.
    pub fn chosen_profiles(&self) -> (&str, &str) {
        (&self.track.id, &self.race_profile.id)
    }

    /// What race control chose in setup, to keep across a restart.
    pub fn setup_choices(&self) -> SetupChoices {
        SetupChoices {
            track: self.track.id.clone(),
            race: self.race_profile.id.clone(),
            kind: self.kind,
            mini: self.mini,
            entrants: self.entrant_ids(),
            order: self.order,
            draw: self.draw.clone(),
            qualifying_result: self.qualifying_result.clone(),
            qualifying_best: self.qualifying_best.clone(),
            series: self.series_choice,
            next_run_name: self.next_run_name.clone(),
            lengths: self.lengths,
        }
    }

    /// The name of race profile `id`, if there is one.
    pub fn race_profile_name(&self, id: &str) -> Option<String> {
        self.races
            .iter()
            .find(|profile| profile.id == id)
            .map(|profile| profile.name.clone())
    }

    /// The series and round the results saved go to, if race control
    /// chose one.
    pub fn series_choice(&self) -> Option<SeriesChoice> {
        self.series_choice
    }

    /// Chooses the series and round the results saved go to, or none. It
    /// changes nothing of the run, so it may change at any time.
    pub fn set_series_choice(&mut self, choice: Option<SeriesChoice>) {
        self.series_choice = choice;
    }

    /// Takes the choices kept from before a restart, with `entrants` as
    /// the drivers and cars of `choices` still exist. Profiles that are
    /// gone stay as chosen now. Only in setup.
    pub fn restore_choices(
        &mut self,
        choices: &SetupChoices,
        entrants: Vec<EntrantDto>,
    ) -> Result<(), SessionError> {
        self.ensure_setup()?;
        if let Ok(track) = find(&self.tracks, &choices.track, |p| &p.id) {
            self.set_track(track.clone());
        }
        if let Ok(race) = find(&self.races, &choices.race, |p| &p.id) {
            self.lengths = choices.lengths;
            self.take_race(race.clone());
        }
        if let Ok(profile) = choices.mini.profile() {
            self.mini = choices.mini;
            self.mini_profile = profile;
        }
        self.kind = choices.kind;
        self.order = choices.order;
        self.draw = choices.draw.clone();
        self.qualifying_result = choices.qualifying_result.clone();
        self.qualifying_best = choices.qualifying_best.clone();
        self.series_choice = choices.series;
        // A name no start would take, e.g. edited by hand, is dropped.
        self.next_run_name = checked_run_name(choices.next_run_name.as_deref())
            .ok()
            .flatten();
        self.seats_changed();
        self.set_entrants(entrants)
    }

    /// Whether nothing runs, so profiles and lanes may change.
    pub fn in_setup(&self) -> bool {
        self.heat.is_none() && self.countdown.is_none()
    }

    /// Whether the session waits in setup: no run under way, no start
    /// lights counting down and no interrupted run offered.
    pub fn waits_in_setup(&self) -> bool {
        self.in_setup() && self.recovery.is_none()
    }

    /// Whether a data import holds the session in setup: nothing starts.
    pub fn importing(&self) -> bool {
        self.importing
    }

    /// Holds the session in setup for a data import, or lets go of it.
    pub fn set_importing(&mut self, importing: bool) {
        self.importing = importing;
    }

    /// Whether the start lights count down to a start or resume.
    pub fn counting_down(&self) -> bool {
        self.countdown.is_some()
    }

    pub(super) fn ensure_setup(&self) -> Result<(), SessionError> {
        if self.in_setup() {
            Ok(())
        } else {
            Err(SessionError::NotAllowed)
        }
    }
}

/// The length of a race profile that the length of `kind` is; none for a
/// mini race, which has its own.
fn length_of(kind: SessionKind) -> Option<LengthOf> {
    match kind {
        SessionKind::Race => Some(LengthOf::Race),
        SessionKind::Practice => Some(LengthOf::Practice),
        SessionKind::Qualifying => Some(LengthOf::Qualifying),
        SessionKind::Mini => None,
    }
}
