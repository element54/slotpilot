//! Trying out and taking over the package of a series: what [`plan`] says,
//! all of it or nothing.
//!
//! Everything in the database is one transaction. The files beside it are
//! staged before it ends and put in their place after it ([`Staged`]). The
//! versions are noted last, of what is here by then, and the times of the
//! changes after everything else, as every change sets them.

use std::collections::{HashMap, HashSet, VecDeque};

use rusqlite::{OptionalExtension, params};

use super::answers::{NamedItem, PackageChoices, PackageDone, PackagePreview};
use super::check::car_input;
use super::document::{Named, map_ids};
use super::here::{Here, melody_name, photo_name};
use super::in_heats::called;
use super::matching::Who;
use super::pending::{Owner, Staged, finish_pending_files};
use super::plan::{Plan, ProfileMatch, Step, TakeOverError, plan};
use super::read::{PackageFiles, ReadPackage};
use super::{DayContent, Item, PackageEntrant, PlanSection, ResultContent, SeriesPackage};
use crate::cars::CarId;
use crate::db::{Database, DbError};
use crate::drivers::{DriverId, DriverInput};
use crate::entrants::EntrantInput;
use crate::evening::{Evening, EveningId, EveningSection, EveningSeries, TemplateSection};
use crate::foreign_tracks::ForeignTrack;
use crate::identity::{self, Taken, UuidError, content_hash};
use crate::melodies::{Melodies, Melody};
use crate::photos::{Photo, PhotoOwner, Photos};
use crate::profile_dir::{ProfileDir, ProfileKind, Profiles};
use crate::results::{RaceResult, ResultEvent, ResultId, results_touched};
use crate::roster_file::name_key;
use crate::series::{RoundId, SeriesId, SeriesInput};
use crate::teams::{TeamId, TeamInput};
use crate::uuids::Uuid;

/// The race profile of a section nobody knows any more. It is no id a
/// profile can have.
const NO_PROFILE: &str = "?";

impl Database {
    /// What taking `read` over with `choices` would do. Changes nothing;
    /// `files` are the profiles, photos and melodies here.
    pub fn preview_package(
        &self,
        files: &ProfileDir,
        read: &ReadPackage,
        choices: &PackageChoices,
    ) -> Result<PackagePreview, TakeOverError> {
        Ok(plan(self, files, &files.load(), read, choices)?.preview)
    }

    /// Takes `read` over with `choices`, whose preview had the `state`: all
    /// of it, or on an error nothing. Whoever calls it reads the profiles
    /// and the roster anew.
    pub fn take_over_package(
        &self,
        files: &ProfileDir,
        read: &ReadPackage,
        choices: &PackageChoices,
        state: &str,
    ) -> Result<PackageDone, TakeOverError> {
        // Else those of one before would be lost with their folder.
        finish_pending_files(self, files)?;
        let profiles = files.load();
        let plan = plan(self, files, &profiles, read, choices)?;
        if plan.preview.state != state {
            return Err(TakeOverError::Outdated);
        }
        let mut staged = Staged::new(files)?;
        let series = self.atomically(|_| {
            let mut writer = Writer {
                db: self,
                files,
                profiles: &profiles,
                package: &read.package,
                plan: &plan,
                archive: read.files()?,
                staged: &mut staged,
                race_profiles: HashMap::new(),
                stored: HashMap::new(),
                people: People::read(self)?,
            };
            let series = writer.write()?;
            staged.note(self)?;
            Ok::<_, TakeOverError>(series)
        })?;
        staged.keep();
        results_touched();
        // It is taken over by now, whatever happens to the files: they are
        // put there at the next start at the latest.
        if let Err(error) = finish_pending_files(self, files) {
            tracing::error!("cannot put the files of a package in their place: {error}");
        }
        let logos = Photos::new(files.root()).foreign_tracks();
        if let Err(error) = self.forget_unused_foreign_tracks(&logos) {
            tracing::warn!("cannot forget the tracks of no race day: {error}");
        }
        let name = self.series(series)?.map(|series| series.name);
        Ok(PackageDone {
            series: NamedItem {
                id: series.0,
                name: name.unwrap_or_default(),
            },
            counts: plan.preview.counts,
            notes: plan.preview.notes,
        })
    }
}

/// Writes a plan, within a transaction.
struct Writer<'a> {
    db: &'a Database,
    files: &'a ProfileDir,
    profiles: &'a Profiles,
    package: &'a SeriesPackage,
    plan: &'a Plan,
    archive: PackageFiles,
    staged: &'a mut Staged,
    /// The id here of each race profile, by the UUID it has here.
    race_profiles: HashMap<Uuid, String>,
    /// What the photos and melodies of the package are called as they are
    /// stored here, where an old one is made as those of today.
    stored: HashMap<String, String>,
    people: People,
}

/// Every UUID of `item`, its own one first.
fn uuids<T>(item: &Item<T>) -> impl Iterator<Item = Uuid> {
    std::iter::once(item.uuid).chain(item.further_uuids.iter().copied())
}

impl Writer<'_> {
    fn write(&mut self) -> Result<SeriesId, TakeOverError> {
        let (db, package, plan) = (self.db, self.package, self.plan);
        self.free_uuids::<DriverId, _, _>(&package.drivers, &plan.who.drivers, &plan.drivers)?;
        self.free_uuids::<CarId, _, _>(&package.cars, &plan.who.cars, &plan.cars)?;
        self.free_uuids::<TeamId, _, _>(&package.teams, &plan.who.teams, &plan.teams)?;
        let cars = self.cars()?;
        let drivers = self.drivers()?;
        let teams = self.teams()?;
        self.new_race_profiles()?;
        self.tracks()?;
        let series = self.series()?;
        let results = self.results()?;
        let days = self.days(series)?;

        // What is here now, for the versions.
        let here = Here::read(db, self.profiles)?;
        let is_series = std::slice::from_ref(&package.series);
        let step = std::slice::from_ref(&plan.series);
        self.settle(is_series, step, &[Some(series)], |id, _| {
            let series = db.series(id)?.ok_or_else(gone)?;
            Ok(content_hash(&here.series(&series)))
        })?;
        let written = db.series(series)?.ok_or_else(gone)?;
        self.settle(&package.days, &plan.days, &days, |id, _| {
            let evening = db.evening(id)?.ok_or_else(gone)?;
            let mut rounds = written.rounds.iter();
            let round = rounds.find(|round| round.evening == Some(id.0));
            let day = here.day(&evening, round.ok_or_else(gone)?, db.planned_date(id)?);
            Ok(content_hash(&day))
        })?;
        self.settle(&package.results, &plan.results, &results, |id, _| {
            let saved = db.result(id)?.ok_or_else(gone)?;
            Ok(here.result(self.profiles, saved).given_hash())
        })?;
        let stored = |name: &Option<String>| {
            let name = name.as_ref()?;
            Some(self.stored.get(name).unwrap_or(name).clone())
        };
        self.settle(&package.drivers, &plan.drivers, &drivers, |id, content| {
            let driver = db.driver(id)?.ok_or_else(gone)?;
            let (photo, melody) = (stored(&content.photo), stored(&content.melody));
            Ok(content_hash(&here.driver(&driver, photo, melody)))
        })?;
        self.settle(&package.cars, &plan.cars, &cars, |id, content| {
            let car = db.car(id)?.ok_or_else(gone)?;
            Ok(content_hash(&here.car(&car, stored(&content.photo))))
        })?;
        self.settle(&package.teams, &plan.teams, &teams, |id, content| {
            let team = db.team(id)?.ok_or_else(gone)?;
            Ok(content_hash(&here.team(&team, stored(&content.melody))))
        })?;

        self.date(is_series, step, &[Some(series)])?;
        self.date(&package.days, &plan.days, &days)?;
        self.date(&package.results, &plan.results, &results)?;
        self.date(&package.drivers, &plan.drivers, &drivers)?;
        self.date(&package.cars, &plan.cars, &cars)?;
        self.date(&package.teams, &plan.teams, &teams)?;
        Ok(series)
    }

    /// Takes the UUIDs of whoever was chosen to be somebody else from
    /// whomever they were a further one of.
    fn free_uuids<I: identity::Item, C, T>(
        &self,
        items: &[Item<C>],
        who: &[Who],
        steps: &[Step<T>],
    ) -> Result<(), DbError> {
        for ((item, who), step) in items.iter().zip(who).zip(steps) {
            if !who.chosen || who.id.is_none() && !step.taken {
                continue;
            }
            for uuid in uuids(item) {
                if let Some(holder) = self.db.item_of_uuid::<I>(uuid)?
                    && Some(holder.number()) != who.id
                {
                    self.db.remove_uuid(holder, uuid)?;
                }
            }
        }
        Ok(())
    }

    /// Makes `id` known by every UUID of `item` nobody else has; `own`: that
    /// is its own one, as it is new.
    fn name<I: identity::Item, C>(
        &self,
        id: I,
        item: &Item<C>,
        own: Option<Uuid>,
    ) -> Result<(), UuidError> {
        if let Some(own) = own {
            self.db.give_uuid(id, own)?;
        }
        for uuid in uuids(item) {
            if self.db.item_of_uuid::<I>(uuid)?.is_none() {
                self.db.add_uuid(id, uuid)?;
            }
        }
        Ok(())
    }

    fn cars(&mut self) -> Result<Vec<Option<CarId>>, TakeOverError> {
        let (db, package, plan) = (self.db, self.package, self.plan);
        let photos = Photos::new(self.files.root()).cars();
        let mut ids = Vec::with_capacity(plan.cars.len());
        for ((item, step), who) in package.cars.iter().zip(&plan.cars).zip(&plan.who.cars) {
            let mut id = step.id.map(CarId);
            let own = id.is_none().then_some(who.own);
            if let Some(content) = &step.write {
                let car = match id {
                    Some(id) => db.update_car(id, &car_input(content))?.id,
                    None => {
                        db.create_car_as(
                            self.people.former(db, Named::Car, item)?.map(CarId),
                            &car_input(content),
                        )?
                        .id
                    }
                };
                id = Some(car);
                self.photo(&photos, car, Owner::CarPhoto(car), &content.photo)?;
            }
            if let Some(id) = id {
                self.name(id, item, own)?;
            }
            ids.push(id);
        }
        Ok(ids)
    }

    fn drivers(&mut self) -> Result<Vec<Option<DriverId>>, TakeOverError> {
        let (db, package, plan) = (self.db, self.package, self.plan);
        let photos = Photos::new(self.files.root());
        let melodies = Melodies::new(self.files.root());
        let mut ids = Vec::with_capacity(plan.drivers.len());
        for ((item, step), who) in package
            .drivers
            .iter()
            .zip(&plan.drivers)
            .zip(&plan.who.drivers)
        {
            let mut id = step.id.map(DriverId);
            let own = id.is_none().then_some(who.own);
            if let Some(content) = &step.write {
                let input = DriverInput {
                    first_name: content.first_name.clone(),
                    last_name: content.last_name.clone(),
                    short_name: content.short_name.clone(),
                    spoken_name: content.spoken_name.clone(),
                    birth_date: Some(content.birth_date.clone()),
                    guest: Some(content.guest),
                };
                let driver = match id {
                    Some(id) => db.update_driver(id, &input)?.id,
                    None => {
                        let former = self.people.former(db, Named::Driver, item)?;
                        db.create_driver_as(former.map(DriverId), &input)?.id
                    }
                };
                id = Some(driver);
                let car = content.preferred_car.map(|car| db.item_of_uuid(car));
                db.set_preferred_car(driver, car.transpose()?.flatten())?;
                let owner = Owner::DriverPhoto(driver);
                self.photo(&photos, driver, owner, &content.photo)?;
                let owner = Owner::DriverMelody(driver);
                self.melody(&melodies, driver, owner, &content.melody)?;
            }
            if let Some(id) = id {
                self.name(id, item, own)?;
            }
            ids.push(id);
        }
        Ok(ids)
    }

    fn teams(&mut self) -> Result<Vec<Option<TeamId>>, TakeOverError> {
        let (db, package, plan) = (self.db, self.package, self.plan);
        let melodies = Melodies::new(self.files.root()).teams();
        let mut ids = Vec::with_capacity(plan.teams.len());
        for ((item, step), who) in package.teams.iter().zip(&plan.teams).zip(&plan.who.teams) {
            let mut id = step.id.map(TeamId);
            let own = id.is_none().then_some(who.own);
            if let Some(content) = &step.write {
                let mut members = Vec::with_capacity(content.members.len());
                for member in &content.members {
                    members.extend(db.item_of_uuid::<DriverId>(*member)?);
                }
                let input = TeamInput {
                    name: content.name.clone(),
                    short_name: content.short_name.clone(),
                    spoken_name: content.spoken_name.clone(),
                    members,
                };
                let team = match id {
                    Some(id) => db.update_team(id, &input)?.id,
                    None => {
                        let former = self.people.former(db, Named::Team, item)?;
                        db.create_team_as(former.map(TeamId), &input)?.id
                    }
                };
                id = Some(team);
                self.melody(&melodies, team, Owner::TeamMelody(team), &content.melody)?;
            }
            if let Some(id) = id {
                self.name(id, item, own)?;
            }
            ids.push(id);
        }
        Ok(ids)
    }

    /// Stages the photo `wanted` of `id`, unless it is the one here.
    fn photo<Id: PhotoOwner + Copy>(
        &mut self,
        photos: &Photos<Id>,
        id: Id,
        owner: Owner,
        wanted: &Option<String>,
    ) -> Result<(), TakeOverError> {
        let here = photos.read(id)?.as_ref().map(photo_name);
        if here == *wanted {
            return Ok(());
        }
        let Some(name) = wanted else {
            self.staged.remove(owner);
            return Ok(());
        };
        let photo: Photo = self.archive.image(name)?.ok_or_else(gone)?;
        self.stored.insert(name.clone(), photo_name(&photo));
        self.staged.put(owner, &photo.bytes)?;
        Ok(())
    }

    /// As [`photo`](Self::photo).
    fn melody<Id: PhotoOwner + Copy>(
        &mut self,
        melodies: &Melodies<Id>,
        id: Id,
        owner: Owner,
        wanted: &Option<String>,
    ) -> Result<(), TakeOverError> {
        let here = melodies.read(id)?.as_ref().map(melody_name);
        if here == *wanted {
            return Ok(());
        }
        let Some(name) = wanted else {
            self.staged.remove(owner);
            return Ok(());
        };
        let melody: Melody = self.archive.sound(name)?.ok_or_else(gone)?;
        self.staged.put(owner, &melody.bytes)?;
        Ok(())
    }

    /// Stages the race profiles that are new here, under a name and an id
    /// nothing has, and learns the id of every one.
    fn new_race_profiles(&mut self) -> Result<(), TakeOverError> {
        let db = self.db;
        let known = db.known_profiles()?;
        let known = known.iter().filter(|p| p.kind == ProfileKind::Race);
        for profile in known.clone() {
            self.race_profiles.insert(profile.uuid, profile.id.clone());
        }
        // Not that of one deleted either: plans still name it.
        let mut ids: HashSet<String> = known.map(|profile| profile.id.clone()).collect();
        let mut names = HashSet::new();
        for profile in &self.profiles.races {
            names.insert(name_key(&profile.name));
            ids.insert(profile.id.clone());
            if let Some(uuid) = profile.uuid {
                self.race_profiles.insert(uuid, profile.id.clone());
            }
        }
        let (package, plan) = (self.package, self.plan);
        let matches = plan.race_profiles.iter().zip(&plan.profile_matches);
        for (item, (step, is)) in package.race_profiles.iter().zip(matches) {
            if let ProfileMatch::Joined(own) = is {
                db.join_profile(item.uuid, *own)?;
            }
            if !step.taken {
                continue;
            }
            let mut profile = self.archive.race_profile(item)?;
            for number in 1.. {
                let name = match number {
                    1 => item.name.clone(),
                    _ => format!("{} ({number})", item.name),
                };
                let id = self.files.free_id(ProfileKind::Race, &name);
                if !names.contains(&name_key(&name)) && !ids.contains(&id) {
                    (profile.name, profile.id) = (name, id);
                    break;
                }
            }
            names.insert(name_key(&profile.name));
            ids.insert(profile.id.clone());
            let owner = Owner::RaceProfile(profile.id.clone());
            self.staged.put(owner, profile.to_json().as_bytes())?;
            db.note_race_profile(&profile.id, item.uuid, &profile.name)?;
            db.use_race_profile(item.uuid, &profile.id)?;
            self.race_profiles.insert(item.uuid, profile.id);
        }
        Ok(())
    }

    fn race_profile(&self, uuid: Option<Uuid>) -> String {
        let Some(uuid) = uuid else {
            return NO_PROFILE.to_owned();
        };
        let id = self.race_profiles.get(&uuid).cloned();
        id.unwrap_or_else(|| uuid.to_string())
    }

    /// Keeps what the package says of the tracks that have no profile here.
    fn tracks(&mut self) -> Result<(), TakeOverError> {
        for track in &self.package.tracks {
            if self.profiles.track_with_uuid(track.uuid).is_some() {
                continue;
            }
            let kept = self.db.keep_foreign_track(&ForeignTrack {
                uuid: track.uuid,
                name: track.name.clone(),
                lanes: track.lanes.clone(),
                as_of: track.as_of.clone(),
            })?;
            if !kept {
                continue;
            }
            let owner = Owner::TrackLogo(track.uuid);
            match &track.logo {
                None => self.staged.remove(owner),
                Some(name) => {
                    let logo = self.archive.image(name)?.ok_or_else(gone)?;
                    self.staged.put(owner, &logo.bytes)?;
                }
            }
        }
        Ok(())
    }

    /// The profile here and the foreign track a race day on `track` names,
    /// one of them at most.
    fn track(&self, track: Option<Uuid>) -> Result<(Option<String>, Option<String>), DbError> {
        let Some(uuid) = track else {
            return Ok((None, None));
        };
        if let Some(profile) = self.profiles.track_with_uuid(uuid) {
            return Ok((Some(profile.id.clone()), None));
        }
        if self.db.foreign_track(uuid)?.is_some() {
            return Ok((None, Some(uuid.to_string())));
        }
        // One deleted here.
        let known = self.db.known_profiles()?.into_iter();
        let mut known = known.filter(|p| p.kind == ProfileKind::Track && p.uuid == uuid);
        Ok((known.next().map(|profile| profile.id), None))
    }

    fn entrants(&self, entrants: &[PackageEntrant]) -> Result<Vec<EntrantInput>, DbError> {
        fn id<I: identity::Item>(db: &Database, uuid: Uuid) -> Result<Option<i64>, DbError> {
            Ok(db.item_of_uuid::<I>(uuid)?.map(|item| item.number()))
        }
        let db = self.db;
        let mut found = Vec::with_capacity(entrants.len());
        for entrant in entrants {
            let Some(driver) = id::<DriverId>(db, entrant.driver)? else {
                continue;
            };
            let mut co_drivers = Vec::with_capacity(entrant.co_drivers.len());
            for driver in &entrant.co_drivers {
                co_drivers.extend(id::<DriverId>(db, *driver)?);
            }
            let car = entrant.car.map(|car| id::<CarId>(db, car)).transpose()?;
            let team = entrant
                .team
                .map(|team| id::<TeamId>(db, team))
                .transpose()?;
            found.push(EntrantInput {
                driver,
                car: car.flatten(),
                team: team.flatten(),
                co_drivers,
            });
        }
        Ok(found)
    }

    fn sections(&self, plan: &[PlanSection]) -> Vec<TemplateSection> {
        let sections = plan.iter().map(|section| TemplateSection {
            kind: section.kind,
            race_profile: self.race_profile(section.race_profile),
        });
        sections.collect()
    }

    fn series(&self) -> Result<SeriesId, TakeOverError> {
        let step = &self.plan.series;
        let mut id = step.id.map(SeriesId);
        let new = id.is_none();
        if let Some(content) = &step.write {
            let input = SeriesInput {
                name: content.name.clone(),
                kind: content.kind,
                scheme: content.scheme.clone(),
                drop_results: content.drop_results,
                tie_break: content.tie_break,
            };
            let entrants = self.entrants(&content.entrants)?;
            let plan = self.sections(&content.plan);
            let written = self
                .db
                .write_series(id, &input, content.closed, &entrants, &plan);
            id = Some(written.map_err(|error| TakeOverError::Record(error.to_string()))?);
        }
        let id = id.ok_or_else(gone)?;
        self.name(
            id,
            &self.package.series,
            new.then_some(self.package.series.uuid),
        )?;
        Ok(id)
    }

    fn results(&mut self) -> Result<Vec<Option<ResultId>>, TakeOverError> {
        let (package, plan) = (self.package, self.plan);
        let here = Here::read(self.db, self.profiles)?;
        let mut people = std::mem::take(&mut self.people);
        let mut ids = Vec::with_capacity(plan.results.len());
        for (item, step) in package.results.iter().zip(&plan.results) {
            let mut id = step.id.map(ResultId);
            let new = id.is_none();
            match (&step.write, id) {
                (Some(content), Some(id)) if step.ours => {
                    self.rename(id, content, &here, &mut people)?;
                }
                (Some(content), _) => {
                    let document = match &step.document {
                        Some(document) => document.as_ref().clone(),
                        None => self.archive.result(item)?,
                    };
                    id = Some(self.result(id, content, document, &here, &mut people)?);
                }
                (None, _) => {}
            }
            if let Some(id) = id {
                self.name(id, item, new.then_some(item.uuid))?;
            }
            ids.push(id);
        }
        for (id, settled) in &plan.further_results {
            let changed_at = self.db.changed_at(*id)?;
            let document = settled.document.clone();
            self.result(Some(*id), &settled.content, document, &here, &mut people)?;
            self.db.set_changed_at(*id, changed_at.as_deref())?;
        }
        Ok(ids)
    }

    /// Lets result `id` name whom `content` has, and leaves the rest.
    fn rename(
        &self,
        id: ResultId,
        content: &ResultContent,
        here: &Here,
        people: &mut People,
    ) -> Result<(), TakeOverError> {
        let db = self.db;
        let mut saved = db.result(id)?.ok_or_else(gone)?;
        let packed = here.result(self.profiles, saved.clone());
        let mut to = HashMap::new();
        for (named, ids) in packed.ids {
            for (id, uuid) in ids.into_iter().zip(content.list(named)) {
                if let Some(uuid) = uuid {
                    to.insert((named, id), people.of(db, named, *uuid)?);
                }
            }
        }
        map_ids(&mut saved.result, &mut |named, id| {
            to.get(&(named, id)).copied().unwrap_or(id)
        });
        db.replace_document(id, &saved.result)?;
        Ok(())
    }

    /// Writes a result, whose `document` names by numbers whom `content`
    /// lists.
    fn result(
        &self,
        id: Option<ResultId>,
        content: &ResultContent,
        mut document: RaceResult,
        here: &Here,
        people: &mut People,
    ) -> Result<ResultId, TakeOverError> {
        let db = self.db;
        let before = id.map(|id| db.result(id)).transpose()?.flatten();
        let own = match id {
            Some(id) => !db.is_imported(id),
            None => false,
        };
        let packed = before
            .clone()
            .map(|before| here.result(self.profiles, before));
        // Of nobody known the name says who it is here.
        let names = called(&document);
        let names_here = (packed.as_ref()).map(|packed| called(&packed.document));
        let mut numbers: HashMap<Named, Vec<i64>> = HashMap::new();
        for (named, list) in [
            (Named::Driver, &content.drivers),
            (Named::Car, &content.cars),
            (Named::Team, &content.teams),
        ] {
            let ids_here = packed.as_ref().and_then(|packed| packed.ids.get(&named));
            let mut ids = Vec::with_capacity(list.len());
            for (number, uuid) in (1..).zip(list) {
                let same = ids_here.into_iter().flatten().zip(1..).find(|(id, there)| {
                    here.uuid(named, **id).is_none()
                        && !ids.contains(*id)
                        && names_here
                            .as_ref()
                            .and_then(|names| names.get(&(named, *there)))
                            == names.get(&(named, number))
                });
                let same = same.map(|(id, _)| *id);
                ids.push(match (uuid, same) {
                    (Some(uuid), _) => people.of(db, named, *uuid)?,
                    (None, Some(id)) => id,
                    (None, None) => people.nobody(db, named)?,
                });
            }
            numbers.insert(named, ids);
        }
        if own && let (Some(before), Some(packed)) = (&before, &packed) {
            let commands = packed.document.events.iter().zip(&before.result.events);
            give_back_commands(&mut document.events, commands);
            document.track.id.clone_from(&before.result.track.id);
            let profile = &before.result.race_profile.id;
            document.race_profile.id.clone_from(profile);
        }
        map_ids(&mut document, &mut |named, number| {
            let index = usize::try_from(number - 1).ok();
            let id = index.and_then(|index| numbers[&named].get(index));
            id.copied().unwrap_or(0)
        });

        let id = match id {
            None => db.save_imported_result(&content.run, &document)?,
            Some(id) if own => {
                db.update_result(id, &document)?;
                id
            }
            Some(id) => {
                db.replace_document(id, &document)?;
                if self.plan.replaced.contains(&id.0) {
                    db.move_result(id, &content.run)?;
                }
                id
            }
        };
        db.set_run_name(&content.run, content.name.as_deref())?;
        db.set_result_certificate(id, content.certificate.as_ref())?;
        Ok(id)
    }

    fn days(&self, series: SeriesId) -> Result<Vec<Option<EveningId>>, TakeOverError> {
        let (package, plan) = (self.package, self.plan);
        let mut ids = Vec::with_capacity(plan.days.len());
        for (item, step) in package.days.iter().zip(&plan.days) {
            let mut id = step.id.map(EveningId);
            let new = id.is_none();
            if let Some(content) = &step.write {
                id = Some(self.day(series, id, content)?);
            }
            if let Some(id) = id {
                self.name(id, item, new.then_some(item.uuid))?;
            }
            ids.push(id);
        }
        Ok(ids)
    }

    /// Writes a race day of `series`: its round and its evening.
    fn day(
        &self,
        series: SeriesId,
        id: Option<EveningId>,
        content: &DayContent,
    ) -> Result<EveningId, TakeOverError> {
        let conn = self.db.conn();
        let evening = id.map(|id| self.db.evening(id)).transpose()?.flatten();
        let round = evening.and_then(|evening| evening.day.round);
        let round = match round {
            Some(round) => RoundId(round.round),
            None => {
                conn.execute(
                    "INSERT INTO series_rounds (series_id, name) VALUES (?1, '')",
                    [series.0],
                )?;
                RoundId(conn.last_insert_rowid())
            }
        };
        let id = match id {
            Some(id) => id,
            None => {
                self.db.add_evening_of_round(round)?;
                EveningId(conn.last_insert_rowid())
            }
        };
        let (track, foreign) = self.track(content.track)?;
        let result = |uuid: Option<Uuid>| {
            let id = uuid.map(|uuid| self.db.item_of_uuid::<ResultId>(uuid));
            Ok::<_, DbError>(id.transpose()?.flatten().map(|id| id.0))
        };
        conn.execute(
            "UPDATE series_rounds SET name = ?2, date = ?3, track_id = ?4, foreign_track = ?5,
                 race_result = ?6, qualifying_result = ?7 WHERE id = ?1",
            params![
                round.0,
                content.name,
                content.date,
                track,
                foreign,
                result(content.race)?,
                result(content.qualifying)?,
            ],
        )?;
        let driven = content.driven.as_ref();
        let state = driven.map(|driven| {
            let sections = driven.sections.iter().map(|section| EveningSection {
                kind: section.kind,
                race_profile: self.race_profile(section.race_profile),
                profile_name: section.profile_name.clone(),
                status: section.status,
                run: section.run.clone(),
            });
            let mut evening = Evening::new("", driven.started_at.clone(), sections.collect());
            evening.current = None;
            evening.series = driven.counted.as_ref().map(|counted| EveningSeries {
                series: series.0,
                round: round.0,
                race: counted.race.clone(),
                qualifying: counted.qualifying.clone(),
            });
            evening.state_json()
        });
        let json = |value: serde_json::Result<String>| value.expect("a plan serializes");
        let entrants = content.entrants.as_deref();
        let entrants = entrants
            .map(|entrants| self.entrants(entrants))
            .transpose()?;
        let plan = content.plan.as_deref().map(|plan| self.sections(plan));
        conn.execute(
            "UPDATE evenings SET name = '', date = NULL, track_id = NULL, foreign_track = NULL,
                 started_at = ?2, finished_at = ?3, state = ?4, entrants = ?5, plan = ?6,
                 cancelled = ?7, round_id = ?8 WHERE id = ?1",
            params![
                id.0,
                driven.map(|driven| &driven.started_at),
                driven.map(|driven| &driven.finished_at),
                state.unwrap_or_else(|| "{}".to_owned()),
                entrants.map(|entrants| json(serde_json::to_string(&entrants))),
                plan.map(|plan| json(serde_json::to_string(&plan))),
                content.cancelled,
                round.0,
            ],
        )?;
        Ok(id)
    }

    /// Notes what became of the versions of `items`; `hash` is of what was
    /// written of one, which is here now.
    fn settle<I: identity::Item, C, T>(
        &self,
        items: &[Item<C>],
        steps: &[Step<T>],
        ids: &[Option<I>],
        hash: impl Fn(I, &T) -> Result<String, TakeOverError>,
    ) -> Result<(), TakeOverError> {
        for ((item, step), id) in items.iter().zip(steps).zip(ids) {
            let (Some(id), Some(taken)) = (id, step.settle) else {
                continue;
            };
            let now = match (&step.write, &step.now) {
                (Some(content), _) => hash(*id, content)?,
                (None, Some(now)) => now.clone(),
                (None, None) => continue,
            };
            self.db.settle_versions(*id, &now, &item.versions, taken)?;
        }
        Ok(())
    }

    /// Says when `items` were changed last: what is theirs when they did,
    /// what stayed when it was, and what was put together of both now.
    fn date<I: identity::Item, C, T>(
        &self,
        items: &[Item<C>],
        steps: &[Step<T>],
        ids: &[Option<I>],
    ) -> Result<(), DbError> {
        for ((item, step), id) in items.iter().zip(steps).zip(ids) {
            let Some(id) = id else { continue };
            let at = match (&step.write, step.settle) {
                (Some(_), Some(Taken::Theirs)) => &item.changed_at,
                // Only who is meant changed, which is no news to anybody.
                (Some(_), Some(Taken::Same)) => &step.changed_at,
                // Only what follows from the heats did, as in them.
                (Some(_), _) if step.only_follows => &step.changed_at,
                (Some(_), _) => continue,
                (None, _) => &step.changed_at,
            };
            self.db.set_changed_at(*id, at.as_deref())?;
        }
        Ok(())
    }
}

/// What was there when the plan was made is not any more, which cannot be.
fn gone() -> TakeOverError {
    TakeOverError::Record("something of the package is gone".to_owned())
}

/// Says again who gave the commands of a run driven here and which device
/// they came from, which no package does: `ours` are its events without and
/// with that.
fn give_back_commands<'a>(
    theirs: &mut [ResultEvent],
    ours: impl Iterator<Item = (&'a ResultEvent, &'a ResultEvent)>,
) {
    let text = |event: &ResultEvent| serde_json::to_string(event).unwrap_or_default();
    let mut known: HashMap<String, VecDeque<&ResultEvent>> = HashMap::new();
    for (packed, event) in ours {
        if event.by.is_some() || event.device.is_some() {
            known.entry(text(packed)).or_default().push_back(event);
        }
    }
    if known.is_empty() {
        return;
    }
    for event in theirs {
        let same = known.get_mut(&text(event)).and_then(VecDeque::pop_front);
        if let Some(same) = same {
            event.by.clone_from(&same.by);
            event.device.clone_from(&same.device);
        }
    }
}

/// The ids by which results name somebody, also who is not here.
#[derive(Default)]
struct People {
    /// By kind and UUID the id a deleted one had.
    former: HashMap<(String, Uuid), i64>,
}

impl People {
    fn read(db: &Database) -> Result<Self, DbError> {
        let former = db.former_uuids()?.into_iter();
        let former = former.map(|((kind, id), uuid)| ((kind, uuid), id));
        Ok(Self {
            former: former.collect(),
        })
    }

    /// The id `item`, which is not here, had when it was deleted, or got when
    /// a result named it.
    fn former<T>(
        &self,
        db: &Database,
        named: Named,
        item: &Item<T>,
    ) -> Result<Option<i64>, DbError> {
        for uuid in uuids(item) {
            if let Some(id) = self.free(db, named, uuid)? {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    /// The id whoever had `uuid` had, unless somebody with that id is here:
    /// one that came back under another UUID and was disconnected since.
    fn free(&self, db: &Database, named: Named, uuid: Uuid) -> Result<Option<i64>, DbError> {
        let (kind, _) = kind_of(named);
        let Some(id) = self.former.get(&(kind.to_owned(), uuid)) else {
            return Ok(None);
        };
        let here: bool = db
            .conn()
            .prepare_cached("SELECT EXISTS (SELECT 1 FROM items WHERE kind = ?1 AND id = ?2)")?
            .query_row(params![kind, id], |row| row.get(0))?;
        Ok((!here).then_some(*id))
    }

    /// Whoever has `uuid`; one not here gets an id nobody else ever has.
    fn of(&mut self, db: &Database, named: Named, uuid: Uuid) -> Result<i64, DbError> {
        fn here<I: identity::Item>(db: &Database, uuid: Uuid) -> Result<Option<i64>, DbError> {
            Ok(db.item_of_uuid::<I>(uuid)?.map(|item| item.number()))
        }
        let here = match named {
            Named::Driver => here::<DriverId>(db, uuid)?,
            Named::Car => here::<CarId>(db, uuid)?,
            Named::Team => here::<TeamId>(db, uuid)?,
        };
        if let Some(id) = here {
            return Ok(id);
        }
        let (kind, _) = kind_of(named);
        if let Some(id) = self.free(db, named, uuid)? {
            return Ok(id);
        }
        let id = self.nobody(db, named)?;
        db.conn().execute(
            "INSERT OR REPLACE INTO former_items (kind, id, uuid) VALUES (?1, ?2, ?3)",
            params![kind, id, uuid.to_string()],
        )?;
        self.former.insert((kind.to_owned(), uuid), id);
        Ok(id)
    }

    /// An id of nobody, which nobody will get either.
    fn nobody(&self, db: &Database, named: Named) -> Result<i64, DbError> {
        let (_, table) = kind_of(named);
        let conn = db.conn();
        let bumped = conn
            .prepare_cached(
                "UPDATE sqlite_sequence SET seq = seq + 1 WHERE name = ?1 RETURNING seq",
            )?
            .query_row([table], |row| row.get(0))
            .optional()?;
        if let Some(id) = bumped {
            return Ok(id);
        }
        // There was none yet.
        conn.execute(
            "INSERT INTO sqlite_sequence (name, seq) VALUES (?1, 1)",
            [table],
        )?;
        Ok(1)
    }
}

/// The kind of an item and its table.
fn kind_of(named: Named) -> (&'static str, &'static str) {
    match named {
        Named::Driver => (identity::ItemKind::Driver.as_str(), "drivers"),
        Named::Car => (identity::ItemKind::Car.as_str(), "cars"),
        Named::Team => (identity::ItemKind::Team.as_str(), "teams"),
    }
}

impl Database {
    /// Notes the race profile `id`, whose file is about to be written.
    fn note_race_profile(&self, id: &str, uuid: Uuid, name: &str) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT OR REPLACE INTO known_profiles (kind, id, uuid, name)
             VALUES (?1, ?2, ?3, ?4)",
            params![ProfileKind::Race.as_str(), id, uuid.to_string(), name],
        )?;
        Ok(())
    }

    /// Names the race profile `uuid`, which was not here, by its `id` in
    /// every plan that named it by its UUID.
    fn use_race_profile(&self, uuid: Uuid, id: &str) -> Result<(), DbError> {
        let (uuid, id) = (format!("\"{uuid}\""), format!("\"{id}\""));
        for (table, column) in [
            ("series", "plan"),
            ("evenings", "plan"),
            ("evenings", "state"),
        ] {
            let sql = format!(
                "UPDATE {table} SET {column} = replace({column}, ?1, ?2)
                 WHERE instr({column}, ?1) > 0"
            );
            self.conn().execute(&sql, [&uuid, &id])?;
        }
        Ok(())
    }

    /// Makes result `id`, the only one of its run, one of `run`.
    fn move_result(&self, id: ResultId, run: &str) -> Result<(), DbError> {
        let before = self.run_of_result(id)?;
        self.conn().execute(
            "UPDATE results SET run = ?2 WHERE id = ?1",
            params![id.0, run],
        )?;
        if let Some(before) = before {
            self.forget_unused_run_name(&before)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
