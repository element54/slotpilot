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

    /// Takes who drives what on each lane as the field, in place of the one
    /// before: as versions up to 0.3.0 kept it.
    pub fn set_lane_entries(&mut self, entries: Vec<LaneEntry>) {
        self.field = Field::of_lanes(entries, self.track.lanes.len());
        self.show_field();
    }

    /// Whether the next start begins a race in heats.
    pub fn heats_next(&self) -> bool {
        self.kind == SessionKind::Race && self.profile().meeting.is_some()
    }

    /// Shows the field on the lanes, after it changed.
    pub(super) fn show_field(&mut self) {
        self.lane_entries = self.field.lane_entries();
        self.name_lanes();
        self.seats_changed();
    }

    /// Shows the years of birth of the drivers on the track's lanes who
    /// share their name with another there; who waits without a lane is in
    /// no run.
    fn name_lanes(&mut self) {
        show_needed_years(
            self.lane_entries
                .iter_mut()
                .flat_map(|entry| entry.drivers.iter_mut().chain(&mut entry.driver)),
        );
    }

    /// Makes `change` to who is in the field or in which order. Only in
    /// setup, and while a practice is driven.
    fn change_field(
        &mut self,
        change: impl FnOnce(&mut Field) -> Result<(), SessionError>,
    ) -> Result<(), SessionError> {
        if self.heat.is_some() {
            return self.change_practice_field(change);
        }
        self.ensure_setup()?;
        let before = self.drivers_next();
        change(&mut self.field)?;
        self.draw_newcomers();
        self.show_field();
        self.forget_pending_of_others(&before);
        Ok(())
    }

    /// Who the next start is for: who starts on each lane, and where the
    /// drivers take turns everyone in their order, by id.
    fn drivers_next(&self) -> (Vec<Option<i64>>, Vec<i64>) {
        let seats = self.shown_lane_entries(None).into_iter();
        let ids = seats.map(|entry| entry.driver.map(|driver| driver.id));
        let turns = self.heats_next() || self.qualifying_draw_begun().is_some();
        let everyone = self.field.entrants().filter(|_| turns);
        (ids.collect(), everyone.map(|e| e.driver.id).collect())
    }

    /// Forgets what waits for the next start, as the penalty for a false
    /// start, if that is for other drivers than `before`: they had no part
    /// in it.
    fn forget_pending_of_others(&mut self, before: &(Vec<Option<i64>>, Vec<i64>)) {
        if self.in_setup() && self.drivers_next() != *before {
            self.forget_pending();
        }
    }

    /// Draws the random start order again if someone in the field is not in
    /// it.
    fn draw_newcomers(&mut self) {
        let drawn = |entrant: &EntrantDto| self.draw.contains(&entrant.driver.id);
        if self.order == StartOrder::Random && !self.field.entrants().all(drawn) {
            self.draw();
        }
    }

    /// Chooses who drives, in race control's order; nobody twice. Who was
    /// in the field keeps their lane, the others get the free ones; while a
    /// practice is driven they wait. Only in setup and then.
    pub fn set_entrants(&mut self, entrants: Vec<EntrantDto>) -> Result<(), SessionError> {
        self.change_field(|field| field.set(entrants))
    }

    /// Adds `entrants` at the end of the field; drivers who are in it stay
    /// as they are. Only in setup and while a practice is driven, when they
    /// wait.
    pub fn add_entrants(&mut self, entrants: Vec<EntrantDto>) -> Result<(), SessionError> {
        self.change_field(|field| field.add(entrants))
    }

    /// Takes driver `id`, or the team they start for, out of the field.
    /// Only in setup and while a practice is driven, which keeps what they
    /// drove.
    pub fn remove_entrant(&mut self, id: i64) -> Result<(), SessionError> {
        self.change_field(|field| field.remove(id))
    }

    /// Puts driver `id`, or the team they start for, at place `to` of the
    /// field, from 0. Only in setup and while a practice is driven.
    pub fn move_entrant(&mut self, id: i64, to: usize) -> Result<(), SessionError> {
        self.change_field(|field| field.reorder(id, to))
    }

    /// Gives driver `id` of the field, or the team they start for, `lane`,
    /// changing places with who has it; without one they wait. Only in
    /// setup, and while a practice is driven.
    pub fn place_entrant(&mut self, id: i64, lane: Option<usize>) -> Result<(), SessionError> {
        self.change_field(|field| field.place(id, lane))
    }

    /// Puts `entrant` on `lane`, or only `car` for nobody, which changes the
    /// field with it ([`Field::assign`]). Only in setup, and while a
    /// practice is driven.
    pub fn assign_lane(
        &mut self,
        lane: usize,
        entrant: Option<EntrantDto>,
        car: Option<CarRef>,
    ) -> Result<(), SessionError> {
        self.change_field(|field| field.assign(lane, entrant, car))
    }

    /// The field as the browsers see it: drivers who share their name with
    /// another in it show their years of birth.
    pub(super) fn field_entries(&self) -> Vec<FieldEntryDto> {
        let mut entries = self.field.entries();
        show_needed_years(entries.iter_mut().flat_map(|entry| {
            let entrant = &mut entry.entrant;
            entrant.drivers.iter_mut().chain([&mut entrant.driver])
        }));
        entries
    }

    /// Who of the field keeps the next start from beginning: those without
    /// a lane, where the chosen kind is driven by those on the lanes and
    /// nobody else. Practice goes on without them; in a qualifying they
    /// take turns, and a race in heats seats everyone.
    pub fn drivers_without_lane(&self) -> Vec<EntrantDto> {
        let everyone_drives = self.kind == SessionKind::Qualifying || self.heats_next();
        if !self.in_setup() || self.kind == SessionKind::Practice || everyone_drives {
            return Vec::new();
        }
        self.field.waiting().cloned().collect()
    }

    /// The field, by id, e.g. to read the names again after a change.
    pub fn entrant_ids(&self) -> Vec<EntrantInput> {
        self.field
            .entrants()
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

    /// The car on each lane nobody is on, by lane and id.
    pub fn lane_car_ids(&self) -> BTreeMap<usize, i64> {
        self.field
            .lane_cars()
            .iter()
            .enumerate()
            .filter_map(|(lane, car)| Some((lane, car.as_ref()?.id)))
            .collect()
    }

    /// Replaces the field with fresh copies of its entries and cars, e.g.
    /// after a driver was renamed or deleted. A race under way keeps its
    /// own.
    pub fn refresh_field(&mut self, entrants: Vec<EntrantDto>, lane_cars: Vec<Option<CarRef>>) {
        let before = self.drivers_next();
        self.field.refresh(entrants, lane_cars);
        self.show_field();
        self.forget_pending_of_others(&before);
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
        self.draw = self.field.entrants().map(|e| e.driver.id).collect();
        shuffle(&mut self.draw);
    }

    /// Draws anew in which order the drivers of a qualifying take turns,
    /// and so the groups and their lanes. Only in setup, and only where
    /// they do ([`Self::qualifies_by_run`]).
    pub fn draw_qualifying_order(&mut self) -> Result<(), SessionError> {
        let mut order = self.qualifying_ids()?;
        shuffle(&mut order);
        self.take_qualifying_order(order);
        Ok(())
    }

    /// Sets the order in which the drivers of a qualifying take turns:
    /// everyone who qualifies, by id, once. Two who change places in it
    /// change their groups and lanes. Only in setup, and only where they
    /// take turns.
    pub fn set_qualifying_order(&mut self, order: Vec<i64>) -> Result<(), SessionError> {
        let mut everyone = self.qualifying_ids()?;
        let mut named = order.clone();
        everyone.sort_unstable();
        named.sort_unstable();
        if named != everyone {
            return Err(SessionError::Invalid);
        }
        self.take_qualifying_order(order);
        Ok(())
    }

    /// Who qualifies by turns, by id, as far as the order may change now.
    fn qualifying_ids(&self) -> Result<Vec<i64>, SessionError> {
        self.ensure_setup()?;
        self.qualifying_draw_begun()
            .filter(|_| self.kind == SessionKind::Qualifying)
            .ok_or(SessionError::NotAllowed)
    }

    fn take_qualifying_order(&mut self, order: Vec<i64>) {
        self.forget_pending();
        self.qualifying_draw = order;
        self.seats_changed();
    }

    /// The entrants in start order.
    pub(super) fn start_order(&self) -> Vec<EntrantDto> {
        let ranking = match self.order {
            StartOrder::Manual => None,
            StartOrder::Random => Some(self.draw.as_slice()),
            StartOrder::Qualifying => self.qualifying_result.as_deref(),
        };
        let mut entrants: Vec<EntrantDto> = self.field.entrants().cloned().collect();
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

    /// Everyone in the field and on the lanes, as lanes' entries.
    pub fn everyone(&self) -> Vec<LaneEntry> {
        let field = self.field.entrants().cloned().map(LaneEntry::from);
        self.lane_entries.iter().cloned().chain(field).collect()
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
            lanes: Some(LaneChoices {
                places: self.field.places(),
                cars: self.lane_car_ids(),
            }),
            order: self.order,
            draw: self.draw.clone(),
            qualifying_result: self.qualifying_result.clone(),
            qualifying_run: self.qualifying_run.clone(),
            qualifying_best: self.qualifying_best.clone(),
            qualifying_draw: self.qualifying_draw.clone(),
            series: None,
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

    /// Takes the choices kept from before a restart, with `entrants` as
    /// the drivers and cars of `choices` still exist, on the lanes they
    /// had. Profiles that are gone stay as chosen now. Only in setup.
    ///
    /// In choices kept up to 0.3.0 the entrants were those of a race in
    /// heats; if anything else is chosen, the field is who was on the lanes
    /// ([`Self::set_lane_entries`]), which only the database has.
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
        self.qualifying_run = choices.qualifying_run.clone();
        self.qualifying_best = choices.qualifying_best.clone();
        self.qualifying_draw = choices.qualifying_draw.clone();
        // A name no start would take, e.g. edited by hand, is dropped.
        self.next_run_name = checked_run_name(choices.next_run_name.as_deref())
            .ok()
            .flatten();
        self.forget_pending();
        let lanes = self.track.lanes.len();
        match &choices.lanes {
            Some(kept) => {
                let places = places_of(&entrants, &choices.entrants, &kept.places);
                self.field = Field::restored(entrants, &places, Vec::new(), lanes);
            }
            None => {
                self.field = Field::new(lanes);
                self.field.set(entrants)?;
            }
        }
        self.draw_newcomers();
        self.show_field();
        Ok(())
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

/// The lane each of `entrants` has: that of the entry of `kept`, on its
/// lane of `places`, one of its drivers was in. Who was deleted since is
/// missing among them, or their team starts with another driver.
fn places_of(
    entrants: &[EntrantDto],
    kept: &[EntrantInput],
    places: &[Option<usize>],
) -> Vec<Option<usize>> {
    entrants
        .iter()
        .map(|entrant| {
            let id = entrant.driver.id;
            let index = kept
                .iter()
                .position(|kept| kept.driver == id || kept.co_drivers.contains(&id))?;
            places.get(index).copied().flatten()
        })
        .collect()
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
