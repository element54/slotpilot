//! What taking a package over keeps in the database beside the items, and
//! how files change together with it.
//!
//! The database changes all at once or not at all; photos, melodies, logos
//! and profiles are files beside it. So the new ones are first written to a
//! folder of their own, and the change of the database says where they go
//! ([`Staged`]). Once it is made, they are put there
//! ([`finish_pending_files`]), and again at the next start if the service
//! ended in between. If the change is not made, the folder goes, and no
//! file was touched.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::params;

use super::plan::TakeOverError;
use crate::atomic_file::{sync_tree, write_synced};
use crate::cars::CarId;
use crate::db::{Database, DbError};
use crate::drivers::DriverId;
use crate::foreign_tracks::ForeignTrackLogo;
use crate::melodies::{Melodies, MelodyError};
use crate::photos::{ImageType, Photo, PhotoOwner, Photos};
use crate::profile::RaceProfile;
use crate::profile_dir::{ProfileDir, SaveError};
use crate::teams::TeamId;
use crate::uuids::{Uuid, parse_uuid};

/// Under which UUID of here a race profile of another installation is
/// known, as both had the same content when they met; the files still to be
/// put in their place; and which UUIDs of others a driver, car or team had
/// until race control said that they are not the same
/// ([`Database::disconnect`]).
pub(crate) const PACKAGES_TAKEN_OVER: &str = "
CREATE TABLE profile_aliases (
    uuid TEXT PRIMARY KEY,
    -- That of the profile here.
    own TEXT NOT NULL
) STRICT;
CREATE TABLE pending_files (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    -- Whose file it is.
    owner TEXT NOT NULL,
    -- Its name in the folder of the staged ones; none: the owner has none
    -- any more.
    file TEXT
) STRICT;
CREATE TABLE dropped_uuids (
    kind TEXT NOT NULL,
    item INTEGER NOT NULL,
    uuid TEXT NOT NULL,
    -- Whoever comes with it is asked about. If not, somebody else has it
    -- since: a choice said who that is.
    asks INTEGER NOT NULL CHECK (asks IN (0, 1)),
    PRIMARY KEY (kind, item, uuid),
    FOREIGN KEY (kind, item) REFERENCES items (kind, id) ON DELETE CASCADE
) STRICT;
";

/// The folder of the staged files in the data folder.
const FOLDER: &str = ".series-package-files";

/// Whose file it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Owner {
    DriverPhoto(DriverId),
    CarPhoto(CarId),
    DriverMelody(DriverId),
    TeamMelody(TeamId),
    TrackLogo(Uuid),
    /// By the id of the new profile.
    RaceProfile(String),
}

impl Owner {
    /// As the database has it.
    fn columns(&self) -> (&'static str, String) {
        match self {
            Owner::DriverPhoto(id) => ("driver_photo", id.0.to_string()),
            Owner::CarPhoto(id) => ("car_photo", id.0.to_string()),
            Owner::DriverMelody(id) => ("driver_melody", id.0.to_string()),
            Owner::TeamMelody(id) => ("team_melody", id.0.to_string()),
            Owner::TrackLogo(uuid) => ("track_logo", uuid.to_string()),
            Owner::RaceProfile(id) => ("race_profile", id.clone()),
        }
    }

    fn of(kind: &str, owner: &str) -> Option<Self> {
        let id = || owner.parse().ok();
        Some(match kind {
            "driver_photo" => Owner::DriverPhoto(DriverId(id()?)),
            "car_photo" => Owner::CarPhoto(CarId(id()?)),
            "driver_melody" => Owner::DriverMelody(DriverId(id()?)),
            "team_melody" => Owner::TeamMelody(TeamId(id()?)),
            "track_logo" => Owner::TrackLogo(parse_uuid(owner)?),
            "race_profile" => Owner::RaceProfile(owner.to_owned()),
            _ => return None,
        })
    }

    /// Puts `bytes` in place, or takes away what is there. Doing it twice
    /// changes nothing.
    fn put(&self, files: &ProfileDir, bytes: Option<Vec<u8>>) -> io::Result<()> {
        fn photo<Id: PhotoOwner + Copy>(
            photos: &Photos<Id>,
            owner: Id,
            bytes: Option<Vec<u8>>,
        ) -> io::Result<()> {
            let Some(bytes) = bytes else {
                return photos.remove(owner);
            };
            let image_type = ImageType::detect(&bytes).ok_or(io::ErrorKind::InvalidData)?;
            photos.put(owner, &Photo { image_type, bytes })
        }
        fn melody<Id: PhotoOwner + Copy>(
            melodies: &Melodies<Id>,
            owner: Id,
            bytes: Option<Vec<u8>>,
        ) -> io::Result<()> {
            let Some(bytes) = bytes else {
                return melodies.remove(owner);
            };
            match melodies.save(owner, &bytes) {
                Ok(_) => Ok(()),
                Err(MelodyError::Io(error)) => Err(error),
                Err(_) => Err(io::ErrorKind::InvalidData.into()),
            }
        }
        let photos = Photos::new(files.root());
        let melodies = Melodies::new(files.root());
        match self {
            Owner::DriverPhoto(id) => photo(&photos, *id, bytes),
            Owner::CarPhoto(id) => photo(&photos.cars(), *id, bytes),
            Owner::DriverMelody(id) => melody(&melodies, *id, bytes),
            Owner::TeamMelody(id) => melody(&melodies.teams(), *id, bytes),
            Owner::TrackLogo(uuid) => {
                photo(&photos.foreign_tracks(), ForeignTrackLogo(*uuid), bytes)
            }
            Owner::RaceProfile(id) => {
                let Some(bytes) = bytes else { return Ok(()) };
                let json = String::from_utf8(bytes).map_err(|_| io::ErrorKind::InvalidData)?;
                let profile = RaceProfile::from_json(id, &json)
                    .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
                match files.create_race(&profile) {
                    // It was put there before the service ended.
                    Ok(_) | Err(SaveError::Exists) => Ok(()),
                    Err(SaveError::Io(error)) => Err(error),
                    Err(_) => Err(io::ErrorKind::InvalidData.into()),
                }
            }
        }
    }
}

/// New files, written but not in their place, and the ones to take away.
/// Dropped before the database says so, they are gone again.
#[derive(Debug)]
pub(super) struct Staged {
    folder: PathBuf,
    files: Vec<(Owner, Option<String>)>,
    kept: bool,
}

impl Staged {
    /// For the data folder of `files`, where nothing may be pending.
    pub fn new(files: &ProfileDir) -> io::Result<Self> {
        let folder = files.root().join(FOLDER);
        remove_folder(&folder)?;
        fs::create_dir_all(&folder)?;
        Ok(Self {
            folder,
            files: Vec::new(),
            kept: false,
        })
    }

    pub fn put(&mut self, owner: Owner, bytes: &[u8]) -> io::Result<()> {
        let name = self.files.len().to_string();
        write_synced(&self.folder.join(&name), bytes)?;
        self.files.push((owner, Some(name)));
        Ok(())
    }

    pub fn remove(&mut self, owner: Owner) {
        self.files.push((owner, None));
    }

    /// Says in the database what is to be done with them: with the change
    /// it is made in, that is certain.
    pub fn note(&self, db: &Database) -> Result<(), TakeOverError> {
        sync_tree(&self.folder)?;
        for (owner, file) in &self.files {
            let (kind, owner) = owner.columns();
            db.conn().execute(
                "INSERT INTO pending_files (kind, owner, file) VALUES (?1, ?2, ?3)",
                params![kind, owner, file],
            )?;
        }
        Ok(())
    }

    /// The change is made: they stay until they are in their place.
    pub fn keep(mut self) {
        self.kept = true;
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.kept
            && let Err(error) = remove_folder(&self.folder)
        {
            tracing::warn!("cannot remove the files of a package not taken over: {error}");
        }
    }
}

fn remove_folder(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Puts the files of a package taken over in their place, as far as the
/// service ended before: at the start, before anything reads them. Answers
/// how many.
pub fn finish_pending_files(db: &Database, files: &ProfileDir) -> Result<usize, TakeOverError> {
    let folder = files.root().join(FOLDER);
    let pending: Vec<(i64, String, String, Option<String>)> = db
        .conn()
        .prepare("SELECT id, kind, owner, file FROM pending_files ORDER BY id")?
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<Result<_, _>>()?;
    for (id, kind, owner, file) in &pending {
        let bytes = match file {
            None => Some(None),
            Some(file) => match fs::read(folder.join(file)) {
                Ok(bytes) => Some(Some(bytes)),
                // In a backup restored: it holds the database only.
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error.into()),
            },
        };
        match (Owner::of(kind, owner), bytes) {
            (Some(owner), Some(bytes)) => match owner.put(files, bytes) {
                Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                    tracing::error!("cannot use the {kind} of a package: {error}");
                }
                put => put?,
            },
            _ => tracing::warn!("the {kind} of a package taken over is missing"),
        }
        db.conn()
            .execute("DELETE FROM pending_files WHERE id = ?1", [id])?;
    }
    remove_folder(&folder)?;
    Ok(pending.len())
}

/// Race profiles known by another UUID.
impl Database {
    /// By the UUID of another installation that of the race profile here.
    pub(super) fn profile_aliases(&self) -> Result<HashMap<Uuid, Uuid>, DbError> {
        let rows = self
            .conn()
            .prepare("SELECT uuid, own FROM profile_aliases")?
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let read = |(uuid, own): (String, String)| Some((parse_uuid(&uuid)?, parse_uuid(&own)?));
        Ok(rows.into_iter().filter_map(read).collect())
    }

    /// Notes that the race profile `own` here is `uuid` elsewhere.
    pub(super) fn join_profile(&self, uuid: Uuid, own: Uuid) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT OR REPLACE INTO profile_aliases (uuid, own) VALUES (?1, ?2)",
            params![uuid.to_string(), own.to_string()],
        )?;
        Ok(())
    }
}
