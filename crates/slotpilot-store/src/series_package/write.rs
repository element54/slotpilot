//! Writing the package of a series.
//!
//! What the package says is read from the database in one go, so it is of
//! one moment. The database is then free while the results are read and the
//! files packed, which takes long on a small computer; only the versions
//! ([`crate::identity`]) are written at the end.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io::{self, Seek, Write};
use std::ops::Deref;

use serde::Serialize;
use tempfile::TempDir;
use zip::ZipWriter;

use super::document;
use super::here::{About, Here, sha256};
use super::{
    CarContent, DayContent, DriverContent, Item, MAX_PACKAGE_BYTES, MAX_PACKAGE_FILES,
    PACKAGE_FILE, PACKAGE_FORMAT, PACKAGE_VERSION, PackageEntrant, PackageRaceProfile,
    PackageTrack, ResultContent, SeriesContent, SeriesPackage, TeamContent, melody_file,
    most_bytes, photo_file, race_profile_file, result_file, track_logo_file,
};
use crate::backup::{BACKUP_PREFIX, options};
use crate::cars::Car;
use crate::db::{Database, DbError};
use crate::drivers::Driver;
use crate::evening::EveningId;
use crate::foreign_tracks::{ForeignTrack, ForeignTrackError, ForeignTrackLogo};
use crate::identity::{ItemKind, Versions, content_hash};
use crate::melodies::{Melodies, Melody};
use crate::photos::{Photo, PhotoOwner, Photos, TrackLogo};
use crate::profile_dir::{ProfileDir, ProfileKind, Profiles};
use crate::result_bounds::track_fits;
use crate::result_track::{OwnTracks, ResultTrack};
use crate::results::{ResultId, SavedResult, UnreadResult};
use crate::series::SeriesId;
use crate::teams::Team;
use crate::uuids::Uuid;

/// Why there is no package.
#[derive(Debug)]
pub enum PackageError {
    UnknownSeries,
    /// A race day of the series is under way, or a run of one: it would go
    /// half driven.
    UnderWay,
    /// More than a package may have.
    TooLarge,
    Db(DbError),
    Io(io::Error),
    Zip(zip::result::ZipError),
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PackageError::UnknownSeries => f.write_str("no such series"),
            PackageError::UnderWay => f.write_str("a race day of the series is under way"),
            PackageError::TooLarge => f.write_str("the series is too large for a package"),
            PackageError::Db(error) => write!(f, "{error}"),
            PackageError::Io(error) => write!(f, "{error}"),
            PackageError::Zip(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for PackageError {}

impl From<DbError> for PackageError {
    fn from(error: DbError) -> Self {
        PackageError::Db(error)
    }
}

impl From<io::Error> for PackageError {
    fn from(error: io::Error) -> Self {
        PackageError::Io(error)
    }
}

impl From<zip::result::ZipError> for PackageError {
    fn from(error: zip::result::ZipError) -> Self {
        PackageError::Zip(error)
    }
}

impl From<ForeignTrackError> for PackageError {
    fn from(error: ForeignTrackError) -> Self {
        match error {
            ForeignTrackError::Db(error) => PackageError::Db(error),
            ForeignTrackError::Io(error) => PackageError::Io(error),
        }
    }
}

/// What a package says of its making.
#[derive(Debug, Clone, Copy)]
pub struct PackageStamp<'a> {
    /// The SlotPilot version.
    pub app_version: &'a str,
    /// Now, in UTC, as [`utc_timestamp`](crate::utc_timestamp) writes it.
    pub created_at: &'a str,
}

/// Writes the package of `series` to `out`. The database, which `db` hands
/// out twice for a short time, is that of the data folder of `files`.
///
/// Two packages of a series without a change in between have the same
/// versions. Only one may be written or read at a time.
pub fn write_series_package<W: Write + Seek, D: Deref<Target = Database>>(
    files: &ProfileDir,
    db: impl Fn() -> D,
    series: SeriesId,
    stamp: PackageStamp<'_>,
    out: W,
) -> Result<W, PackageError> {
    let profiles = files.load();
    let taken = Taken::from(&db(), files, &profiles, series)?;
    let mut writer = Writer {
        files,
        profiles: &profiles,
        taken: &taken,
        zip: ZipWriter::new(out),
        packed: HashSet::new(),
        bytes: 0,
    };
    let package = writer.items(stamp)?;
    if !package.counts_fit() {
        return Err(PackageError::TooLarge);
    }
    let package = db().atomically(|db| package.with_versions(db))?;
    writer.pack(PACKAGE_FILE, package.to_json().as_bytes())?;
    Ok(writer.zip.finish()?)
}

/// Everything the package is made of, as the database had it at one moment.
struct Taken {
    here: Here,
    series: (About, SeriesContent),
    days: Vec<(About, DayContent)>,
    drivers: HashMap<i64, Driver>,
    cars: HashMap<i64, Car>,
    teams: HashMap<i64, Team>,
    foreign: Vec<ForeignTrack>,
    /// The names of the profiles that are or were here.
    names: HashMap<Uuid, String>,
    /// The results in the order they were saved, their documents as files
    /// in `documents`.
    results: Vec<UnreadResult>,
    documents: TempDir,
}

/// The file of result `id` among the documents taken.
fn taken_document(id: ResultId) -> String {
    format!("{}.json", id.0)
}

impl Taken {
    fn from(
        db: &Database,
        files: &ProfileDir,
        profiles: &Profiles,
        id: SeriesId,
    ) -> Result<Self, PackageError> {
        let logos = Photos::new(files.root()).foreign_tracks();
        db.note_profiles(profiles, &logos)?;
        db.atomically(|db| {
            let here = Here::read(db, profiles)?;
            let series = db.series(id)?.ok_or(PackageError::UnknownSeries)?;
            let about = |about: Option<&About>| about.cloned().ok_or(PackageError::UnknownSeries);

            let mut days = Vec::with_capacity(series.rounds.len());
            let mut runs = BTreeSet::new();
            for round in &series.rounds {
                let evening = round.evening.map(|id| db.evening(EveningId(id)));
                let Some(evening) = evening.transpose()?.flatten() else {
                    tracing::error!("round {} has no evening, left out", round.id);
                    continue;
                };
                if evening.is_open() || evening.running.is_some() {
                    return Err(PackageError::UnderWay);
                }
                let id = EveningId(evening.id);
                let day = here.day(&evening, round, db.planned_date(id)?);
                if let Some(driven) = &day.driven {
                    runs.extend(driven.sections.iter().filter_map(|s| s.run.clone()));
                    let counted = driven.counted.iter();
                    runs.extend(
                        counted
                            .flat_map(|c| [&c.race, &c.qualifying])
                            .flatten()
                            .cloned(),
                    );
                }
                for result in [round.race, round.qualifying].into_iter().flatten() {
                    runs.extend(db.run_of_result(ResultId(result))?);
                }
                days.push((about(here.about(id))?, day));
            }

            let documents = tempfile::Builder::new()
                .prefix(BACKUP_PREFIX)
                .tempdir_in(files.root())?;
            let mut results = Vec::new();
            for run in &runs {
                db.unread_run(run, |mut result| {
                    let document = result.take_document();
                    let file = documents.path().join(taken_document(result.id()));
                    fs::write(file, document)?;
                    results.push(result);
                    Ok::<_, PackageError>(())
                })?;
            }
            results.sort_by_key(UnreadResult::id);
            let known = db.known_profiles()?.into_iter();
            Ok(Taken {
                series: (about(here.about(id))?, here.series(&series)),
                days,
                drivers: db.drivers()?.into_iter().map(|d| (d.id.0, d)).collect(),
                cars: db.cars()?.into_iter().map(|c| (c.id.0, c)).collect(),
                teams: db.teams()?.into_iter().map(|t| (t.id.0, t)).collect(),
                foreign: db.foreign_tracks()?,
                names: known.map(|profile| (profile.uuid, profile.name)).collect(),
                results,
                documents,
                here,
            })
        })
    }
}

/// The drivers, cars and teams a package names, by their UUIDs.
#[derive(Default)]
struct Wanted {
    drivers: BTreeSet<Uuid>,
    cars: BTreeSet<Uuid>,
    teams: BTreeSet<Uuid>,
}

impl Wanted {
    fn entrants<'a>(&mut self, entrants: impl IntoIterator<Item = &'a PackageEntrant>) {
        for entrant in entrants {
            self.drivers.insert(entrant.driver);
            self.drivers.extend(&entrant.co_drivers);
            self.cars.extend(entrant.car);
            self.teams.extend(entrant.team);
        }
    }

    fn result(&mut self, content: &ResultContent) {
        self.drivers.extend(content.drivers.iter().flatten());
        self.cars.extend(content.cars.iter().flatten());
        self.teams.extend(content.teams.iter().flatten());
    }
}

struct Writer<'a, W: Write + Seek> {
    files: &'a ProfileDir,
    profiles: &'a Profiles,
    taken: &'a Taken,
    zip: ZipWriter<W>,
    /// The files in the package.
    packed: HashSet<String>,
    bytes: u64,
}

impl<W: Write + Seek> Writer<'_, W> {
    /// Adds the file `name` unless it is there already.
    fn pack(&mut self, name: &str, bytes: &[u8]) -> Result<(), PackageError> {
        if !self.packed.insert(name.to_owned()) {
            return Ok(());
        }
        let size = bytes.len() as u64;
        self.bytes += size;
        if most_bytes(name).is_none_or(|most| size > most)
            || self.bytes > MAX_PACKAGE_BYTES
            || self.packed.len() > MAX_PACKAGE_FILES
        {
            return Err(PackageError::TooLarge);
        }
        self.zip.start_file(name, options(name, size))?;
        self.zip.write_all(bytes)?;
        Ok(())
    }

    /// Packs every file but [`PACKAGE_FILE`] and answers what that one says,
    /// still without the versions of the items.
    fn items(&mut self, stamp: PackageStamp<'_>) -> Result<SeriesPackage, PackageError> {
        let taken = self.taken;
        let mut wanted = Wanted::default();
        let mut tracks = BTreeMap::new();

        let (about, series) = &taken.series;
        wanted.entrants(&series.entrants);
        let mut plans: Vec<Option<Uuid>> = series
            .plan
            .iter()
            .map(|section| section.race_profile)
            .collect();
        for (_, day) in &taken.days {
            wanted.entrants(day.entrants.iter().flatten());
            plans.extend(
                day.plan
                    .iter()
                    .flatten()
                    .map(|section| section.race_profile),
            );
            let driven = day.driven.iter().flat_map(|driven| &driven.sections);
            plans.extend(driven.map(|section| section.race_profile));
            if let Some(track) = day.track {
                tracks.entry(track).or_insert(None);
            }
        }
        let series = item(about, series.clone());
        let days = taken.days.iter();
        let days = days.map(|(about, day)| item(about, day.clone())).collect();

        let mut results = Vec::with_capacity(taken.results.len());
        for result in &taken.results {
            if let Some((result, track)) = self.result(result)? {
                wanted.result(&result.content);
                if let Some(uuid) = track.uuid {
                    // The later result knows better.
                    tracks.insert(uuid, Some(track));
                }
                results.push(result);
            }
        }

        // Teams bring drivers along, and drivers their cars.
        let teams = self.teams(&mut wanted)?;
        let drivers = self.drivers(&mut wanted)?;
        let cars = self.cars(&wanted)?;
        let tracks = self.tracks(tracks, stamp)?;
        let race_profiles = self.race_profiles(plans)?;
        Ok(SeriesPackage {
            format: PACKAGE_FORMAT.to_owned(),
            version: PACKAGE_VERSION,
            app_version: stamp.app_version.to_owned(),
            created_at: stamp.created_at.to_owned(),
            series,
            days,
            drivers,
            cars,
            teams,
            results,
            tracks,
            race_profiles,
        })
    }

    /// Packs the document of `unread` and answers the result and its track;
    /// `None` if nobody can read it, as everywhere.
    fn result(
        &mut self,
        unread: &UnreadResult,
    ) -> Result<Option<(Item<ResultContent>, ResultTrack)>, PackageError> {
        let here = &self.taken.here;
        let id = unread.id();
        let file = self.taken.documents.path().join(taken_document(id));
        let document = fs::read_to_string(file)?;
        let (Some(mut saved), Some(about)) = (unread.read(document), here.about(id)) else {
            tracing::error!("cannot read result {}, left out of the package", id.0);
            return Ok(None);
        };
        self.place(&mut saved);
        let race_profile = match saved.imported {
            // Its id is of another installation, or its UUID.
            true => crate::uuids::parse_uuid(&saved.result.race_profile.id),
            false => here.profile(ProfileKind::Race, &saved.result.race_profile.id),
        };
        let track = saved.result.track.uuid;
        let uuid_of = |named, id| here.uuid(named, id);
        let names = document::pack(&mut saved.result, uuid_of, track, race_profile);
        let json = saved.result.to_json();
        self.pack(&result_file(about.uuid), json.as_bytes())?;
        let content = ResultContent {
            run: saved.run,
            name: saved.name,
            certificate: saved.certificate,
            drivers: names.drivers,
            cars: names.cars,
            teams: names.teams,
            sha256: sha256(json.as_bytes()),
        };
        Ok(Some((item(about, content), saved.result.track)))
    }

    /// Gives the track of a result driven here the UUID it has now, or had
    /// when its profile was deleted, and one of before 0.4.0 the lanes of
    /// its profile.
    fn place(&self, saved: &mut SavedResult) {
        let own = OwnTracks::of(&self.profiles.tracks);
        own.place(saved);
        let imported = saved.imported;
        let track = &mut saved.result.track;
        if track.uuid.is_none() && !imported {
            track.uuid = self.taken.here.profile(ProfileKind::Track, &track.id);
        }
        let profile = track
            .uuid
            .and_then(|uuid| self.profiles.track_with_uuid(uuid));
        if let Some(profile) = profile
            && track.lanes.is_empty()
        {
            track.lanes = ResultTrack::of(profile).lanes;
            // The track had more lanes then: nobody would take the result.
            if !track_fits(&saved.result) {
                saved.result.track.lanes.clear();
            }
        }
    }

    fn drivers(&mut self, wanted: &mut Wanted) -> Result<Vec<Item<DriverContent>>, PackageError> {
        let taken = self.taken;
        let photos = Photos::new(self.files.root());
        let melodies = Melodies::new(self.files.root());
        let mut items = Vec::new();
        for (about, driver) in listed(taken.drivers.values(), &wanted.drivers, |d| {
            taken.here.about(d.id)
        }) {
            let photo = self.photo(&photos, driver.id)?;
            let melody = self.melody(melodies.read(driver.id)?)?;
            let content = taken.here.driver(driver, photo, melody);
            wanted.cars.extend(content.preferred_car);
            items.push(item(about, content));
        }
        Ok(items)
    }

    fn cars(&mut self, wanted: &Wanted) -> Result<Vec<Item<CarContent>>, PackageError> {
        let taken = self.taken;
        let photos = Photos::new(self.files.root()).cars();
        let mut items = Vec::new();
        for (about, car) in listed(taken.cars.values(), &wanted.cars, |c| {
            taken.here.about(c.id)
        }) {
            let photo = self.photo(&photos, car.id)?;
            items.push(item(about, taken.here.car(car, photo)));
        }
        Ok(items)
    }

    fn teams(&mut self, wanted: &mut Wanted) -> Result<Vec<Item<TeamContent>>, PackageError> {
        let taken = self.taken;
        let melodies = Melodies::new(self.files.root()).teams();
        let mut items = Vec::new();
        for (about, team) in listed(taken.teams.values(), &wanted.teams, |t| {
            taken.here.about(t.id)
        }) {
            let melody = self.melody(melodies.read(team.id)?)?;
            let content = taken.here.team(team, melody);
            wanted.drivers.extend(&content.members);
            items.push(item(about, content));
        }
        Ok(items)
    }

    fn photo<Id: PhotoOwner + Copy>(
        &mut self,
        photos: &Photos<Id>,
        owner: Id,
    ) -> Result<Option<String>, PackageError> {
        let Some(Photo { image_type, bytes }) = photos.read(owner)? else {
            return Ok(None);
        };
        let name = photo_file(&sha256(&bytes), image_type);
        self.pack(&name, &bytes)?;
        Ok(Some(name))
    }

    fn melody(&mut self, melody: Option<Melody>) -> Result<Option<String>, PackageError> {
        let Some(Melody { audio_type, bytes }) = melody else {
            return Ok(None);
        };
        let name = melody_file(&sha256(&bytes), audio_type);
        self.pack(&name, &bytes)?;
        Ok(Some(name))
    }

    /// The tracks `named`, some with what a result says of them: as the
    /// profile here has it, else as its own installation said last, else as
    /// the result has it, and one deleted here at least by its name.
    fn tracks(
        &mut self,
        named: BTreeMap<Uuid, Option<ResultTrack>>,
        stamp: PackageStamp<'_>,
    ) -> Result<Vec<PackageTrack>, PackageError> {
        let taken = self.taken;
        let own_logos = self.files.track_logos();
        let foreign_logos = Photos::new(self.files.root()).foreign_tracks();
        let mut tracks = Vec::with_capacity(named.len());
        for (uuid, result) in named {
            let profile = self.profiles.track_with_uuid(uuid);
            let foreign = taken.foreign.iter().find(|track| track.uuid == uuid);
            let (track, logo) = if let Some(profile) = profile {
                let logo = TrackLogo::of(&profile.id).map(|id| own_logos.read(id));
                let track = ForeignTrack {
                    uuid,
                    name: profile.name.clone(),
                    lanes: ResultTrack::of(profile).lanes,
                    as_of: Some(stamp.created_at.to_owned()),
                };
                (track, logo.transpose()?.flatten())
            } else if let Some(foreign) = foreign {
                (foreign.clone(), foreign_logos.read(ForeignTrackLogo(uuid))?)
            } else {
                let known = taken.names.get(&uuid).cloned();
                let (name, lanes) = match result {
                    Some(result) => (result.name, result.lanes),
                    None => (known.unwrap_or_default(), Vec::new()),
                };
                let as_of = None;
                (
                    ForeignTrack {
                        uuid,
                        name,
                        lanes,
                        as_of,
                    },
                    None,
                )
            };
            let logo = match logo {
                Some(Photo { image_type, bytes }) => {
                    let name = track_logo_file(uuid, image_type);
                    self.pack(&name, &bytes)?;
                    Some(name)
                }
                None => None,
            };
            tracks.push(PackageTrack {
                uuid,
                name: track.name,
                as_of: track.as_of,
                lanes: track.lanes,
                logo,
            });
        }
        Ok(tracks)
    }

    fn race_profiles(
        &mut self,
        named: Vec<Option<Uuid>>,
    ) -> Result<Vec<PackageRaceProfile>, PackageError> {
        let mut packed = Vec::new();
        for uuid in named.into_iter().flatten().collect::<BTreeSet<_>>() {
            let Some(profile) = self.profiles.race_with_uuid(uuid) else {
                continue;
            };
            self.pack(&race_profile_file(uuid), profile.to_json().as_bytes())?;
            packed.push(PackageRaceProfile {
                uuid,
                name: profile.name.clone(),
            });
        }
        Ok(packed)
    }
}

/// What of `there` has one of the UUIDs `wanted`, in their order.
fn listed<'a, T>(
    there: impl Iterator<Item = &'a T>,
    wanted: &BTreeSet<Uuid>,
    about: impl Fn(&T) -> Option<&'a About>,
) -> Vec<(&'a About, &'a T)> {
    let mut listed: Vec<_> = there
        .filter_map(|thing| Some((about(thing)?, thing)))
        .filter(|(about, _)| wanted.contains(&about.uuid))
        .collect();
    listed.sort_by_key(|(about, _)| about.uuid);
    listed
}

/// An item without versions yet.
fn item<T>(about: &About, content: T) -> Item<T> {
    Item {
        uuid: about.uuid,
        further_uuids: about.further.clone(),
        versions: Versions::default(),
        changed_at: about.changed_at.clone(),
        content,
    }
}

impl SeriesPackage {
    /// Gives every item the versions to send with it.
    fn with_versions(mut self, db: &Database) -> Result<Self, PackageError> {
        fn send<T: Serialize>(
            db: &Database,
            kind: ItemKind,
            items: &mut [Item<T>],
        ) -> Result<(), DbError> {
            for item in items {
                let hash = content_hash(&item.content);
                item.versions = db.versions_to_send_of(kind, item.uuid, &hash)?;
            }
            Ok(())
        }
        send(db, ItemKind::Series, std::slice::from_mut(&mut self.series))?;
        send(db, ItemKind::RaceDay, &mut self.days)?;
        send(db, ItemKind::Driver, &mut self.drivers)?;
        send(db, ItemKind::Car, &mut self.cars)?;
        send(db, ItemKind::Team, &mut self.teams)?;
        send(db, ItemKind::Result, &mut self.results)?;
        Ok(self)
    }
}

#[cfg(test)]
pub(super) mod tests;
