//! What this installation knows of the tracks of others: their UUID, name,
//! lanes with colours and lengths, and logo, so that a race day or a result
//! of one can be shown and handed on without a profile of it here. They come
//! with the packages of series ([`crate::series_package`]).
//!
//! A race day on such a track names it by its UUID, beside `track_id`, which
//! names a profile here and nothing else: "standard" is on every
//! installation and another track on each. A day has one or the other.
//!
//! The profiles here are noted too ([`Database::note_profiles`]): one with
//! the UUID of a foreign track takes its place, and which UUID a profile had
//! stays known once it is deleted, so that a series that names it says the
//! same as before to other installations.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io;

use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use crate::db::{Database, DbError};
use crate::evening::EveningId;
use crate::photos::{PhotoOwner, Photos};
use crate::profile_dir::{ProfileKind, Profiles};
use crate::result_track::ResultLane;
use crate::uuids::{Uuid, parse_uuid};

/// The tables of this module, the columns that say on which foreign track a
/// day is, and which UUID a deleted driver, car or team had: saved results
/// go on naming them by the id.
///
/// The triggers that note a race day as changed name the new columns, so
/// they are made again.
pub(crate) const FOREIGN_TRACKS: &str = concat!(
    "
CREATE TABLE foreign_tracks (
    uuid TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    -- A list of lanes, JSON.
    lanes TEXT NOT NULL,
    -- When its own installation said so, by the clock there.
    as_of TEXT
) STRICT;
ALTER TABLE evenings ADD COLUMN foreign_track TEXT
    REFERENCES foreign_tracks (uuid) ON DELETE SET NULL;
ALTER TABLE series_rounds ADD COLUMN foreign_track TEXT
    REFERENCES foreign_tracks (uuid) ON DELETE SET NULL;

-- The profiles here as they were last, also those deleted since.
CREATE TABLE known_profiles (
    kind TEXT NOT NULL CHECK (kind IN ('track', 'race')),
    id TEXT NOT NULL,
    uuid TEXT NOT NULL,
    name TEXT NOT NULL,
    PRIMARY KEY (kind, id)
) STRICT;

CREATE TABLE former_items (
    kind TEXT NOT NULL,
    id INTEGER NOT NULL,
    uuid TEXT NOT NULL,
    PRIMARY KEY (kind, id)
) STRICT;
CREATE TRIGGER items_deleted BEFORE DELETE ON items
WHEN old.kind IN ('driver', 'car', 'team') BEGIN
    INSERT OR REPLACE INTO former_items (kind, id, uuid)
        SELECT kind, item, uuid FROM item_uuids
        WHERE kind = old.kind AND item = old.id AND own;
END;

DROP TRIGGER evenings_changed;
",
    crate::identity::changed!(
        "race_day",
        "evenings",
        "name",
        "started_at",
        "finished_at",
        "state",
        "date",
        "track_id",
        "foreign_track",
        "entrants",
        "plan",
        "cancelled",
        "round_id"
    ),
    "DROP TRIGGER series_rounds_changed;
",
    crate::identity::part!(
        "series_rounds_changed",
        "UPDATE ON series_rounds
WHEN (old.name, old.date, old.track_id, old.foreign_track, old.race_result, old.qualifying_result)
    IS NOT (new.name, new.date, new.track_id, new.foreign_track, new.race_result,
        new.qualifying_result)",
        "race_day",
        "SELECT id FROM evenings WHERE round_id = new.id"
    ),
);

/// A track of another installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignTrack {
    pub uuid: Uuid,
    pub name: String,
    /// Its lanes in order, the first is lane 1; empty if not known.
    pub lanes: Vec<ResultLane>,
    /// When its own installation said so, in UTC by the clock there: of two
    /// states of a track the later one holds. `None`: not known, older than
    /// any other.
    pub as_of: Option<String>,
}

/// The track of another installation a race day is on, as the API names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ForeignTrack))]
pub struct DayTrack {
    /// Its UUID, by which every installation knows it.
    #[serde(with = "crate::uuids::as_text")]
    #[cfg_attr(feature = "openapi", schema(value_type = String))]
    pub uuid: Uuid,
    pub name: String,
}

impl DayTrack {
    /// The one in columns `index` (its UUID) and the next (its name) of
    /// `row`, if any.
    pub(crate) fn in_row(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<Option<Self>> {
        let uuid: Option<String> = row.get(index)?;
        let Some(uuid) = uuid.as_deref().and_then(parse_uuid) else {
            return Ok(None);
        };
        let name = row.get(index + 1)?;
        Ok(Some(DayTrack { uuid, name }))
    }
}

/// A foreign track as the owner of its logo:
/// `photos/tracks/<uuid>.<extension>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForeignTrackLogo(pub Uuid);

impl PhotoOwner for ForeignTrackLogo {
    fn photo_key(&self) -> String {
        self.0.to_string()
    }

    fn is_photo_key(key: &str) -> bool {
        parse_uuid(key).is_some_and(|uuid| uuid.to_string() == key)
    }
}

/// The logos of the foreign tracks in a data folder.
pub type ForeignTrackLogos = Photos<ForeignTrackLogo>;

/// The folder of the foreign tracks' logos in the photo folder.
pub const FOREIGN_TRACK_LOGOS_FOLDER: &str = "tracks";

impl Photos {
    /// The logos of the foreign tracks, in the folder `tracks/` of this one
    /// (so a backup of the photo folder holds them too).
    pub fn foreign_tracks(&self) -> ForeignTrackLogos {
        Photos::in_folder(self.folder().join(FOREIGN_TRACK_LOGOS_FOLDER))
    }
}

/// Why what is known of foreign tracks was not brought up to date.
#[derive(Debug)]
pub enum ForeignTrackError {
    Db(DbError),
    /// A logo could not be removed.
    Io(io::Error),
}

impl fmt::Display for ForeignTrackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ForeignTrackError::Db(error) => write!(f, "{error}"),
            ForeignTrackError::Io(error) => write!(f, "the logo of a foreign track: {error}"),
        }
    }
}

impl std::error::Error for ForeignTrackError {}

impl From<DbError> for ForeignTrackError {
    fn from(error: DbError) -> Self {
        ForeignTrackError::Db(error)
    }
}

impl From<rusqlite::Error> for ForeignTrackError {
    fn from(error: rusqlite::Error) -> Self {
        ForeignTrackError::Db(error.into())
    }
}

fn foreign_track_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ForeignTrack> {
    let not_read = |index, error: Box<dyn std::error::Error + Send + Sync>| {
        rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, error)
    };
    let uuid: String = row.get(0)?;
    let lanes: String = row.get(2)?;
    Ok(ForeignTrack {
        uuid: parse_uuid(&uuid).ok_or_else(|| not_read(0, "not a UUID".into()))?,
        name: row.get(1)?,
        lanes: serde_json::from_str(&lanes).map_err(|error| not_read(2, error.into()))?,
        as_of: row.get(3)?,
    })
}

impl ProfileKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            ProfileKind::Track => "track",
            ProfileKind::Race => "race",
        }
    }
}

/// A profile that is or was here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownProfile {
    pub kind: ProfileKind,
    pub id: String,
    pub uuid: Uuid,
    pub name: String,
}

impl Database {
    /// The foreign tracks known here, in the order of their UUIDs.
    pub fn foreign_tracks(&self) -> Result<Vec<ForeignTrack>, DbError> {
        let tracks = self
            .conn()
            .prepare("SELECT uuid, name, lanes, as_of FROM foreign_tracks ORDER BY uuid")?
            .query_map([], foreign_track_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(tracks)
    }

    pub fn foreign_track(&self, uuid: Uuid) -> Result<Option<ForeignTrack>, DbError> {
        let track = self
            .conn()
            .prepare_cached("SELECT uuid, name, lanes, as_of FROM foreign_tracks WHERE uuid = ?1")?
            .query_row([uuid.to_string()], foreign_track_from_row)
            .optional()?;
        Ok(track)
    }

    /// Keeps `track` unless what is known of it here is as new. Answers
    /// whether it was kept: its logo then takes the place of the one here.
    /// Not for a track with a profile here.
    pub fn keep_foreign_track(&self, track: &ForeignTrack) -> Result<bool, DbError> {
        let lanes = serde_json::to_string(&track.lanes).expect("lanes serialize");
        // The times are in one form, which sorts as text.
        let kept = self.conn().execute(
            "INSERT INTO foreign_tracks (uuid, name, lanes, as_of) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (uuid) DO UPDATE
                 SET name = excluded.name, lanes = excluded.lanes, as_of = excluded.as_of
                 WHERE coalesce(excluded.as_of, '') > coalesce(as_of, '')",
            params![track.uuid.to_string(), track.name, lanes, track.as_of],
        )?;
        Ok(kept > 0)
    }

    /// Notes the profiles as their files have them now. A foreign track with
    /// a profile here is foreign no more: its days are on the profile, and
    /// what was known of it goes with its logo in `logos`.
    ///
    /// To be called whenever the profiles were read anew; it writes only
    /// what is new.
    pub fn note_profiles(
        &self,
        profiles: &Profiles,
        logos: &ForeignTrackLogos,
    ) -> Result<(), ForeignTrackError> {
        let tracks = profiles.tracks.iter().map(|track| {
            let kind = ProfileKind::Track;
            (kind, &track.id, track.uuid, &track.name)
        });
        let races = profiles.races.iter().map(|race| {
            let kind = ProfileKind::Race;
            (kind, &race.id, race.uuid, &race.name)
        });
        self.atomically(|db| {
            for (kind, id, uuid, name) in tracks.chain(races) {
                let Some(uuid) = uuid else { continue };
                db.conn()
                    .prepare_cached(
                        "INSERT INTO known_profiles (kind, id, uuid, name) VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT (kind, id) DO UPDATE
                             SET uuid = excluded.uuid, name = excluded.name
                             WHERE (uuid, name) IS NOT (excluded.uuid, excluded.name)",
                    )?
                    .execute(params![kind.as_str(), id, uuid.to_string(), name])?;
                if kind == ProfileKind::Track && db.foreign_track(uuid)?.is_some() {
                    db.make_own(uuid, id)?;
                    let gone = logos.remove(ForeignTrackLogo(uuid));
                    gone.map_err(ForeignTrackError::Io)?;
                }
            }
            Ok(())
        })
    }

    /// Puts the days on the foreign track `uuid` on the profile `id`, which
    /// is that track, and forgets the foreign one. For the days nothing
    /// changed by it.
    fn make_own(&self, uuid: Uuid, id: &str) -> Result<(), DbError> {
        let uuid = uuid.to_string();
        let days = self
            .conn()
            .prepare(
                "SELECT id FROM evenings WHERE foreign_track = ?1
                     OR round_id IN (SELECT id FROM series_rounds WHERE foreign_track = ?1)",
            )?
            .query_map([&uuid], |row| row.get(0).map(EveningId))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut before = Vec::with_capacity(days.len());
        for day in days {
            before.push((day, self.changed_at(day)?));
        }
        for table in ["evenings", "series_rounds"] {
            self.conn().execute(
                &format!(
                    "UPDATE {table} SET track_id = ?2, foreign_track = NULL
                     WHERE foreign_track = ?1"
                ),
                [uuid.as_str(), id],
            )?;
        }
        for (day, at) in before {
            self.set_changed_at(day, at.as_deref())?;
        }
        self.conn()
            .execute("DELETE FROM foreign_tracks WHERE uuid = ?1", [&uuid])?;
        Ok(())
    }

    /// Every profile that is or was here, as noted last
    /// ([`note_profiles`](Self::note_profiles)).
    pub fn known_profiles(&self) -> Result<Vec<KnownProfile>, DbError> {
        let rows = self
            .conn()
            .prepare("SELECT kind, id, uuid, name FROM known_profiles ORDER BY kind, id")?
            .query_map([], |row| {
                let kind: String = row.get(0)?;
                let uuid: String = row.get(2)?;
                let kind = match kind.as_str() {
                    "track" => ProfileKind::Track,
                    _ => ProfileKind::Race,
                };
                let id = row.get(1)?;
                let name = row.get(3)?;
                Ok(parse_uuid(&uuid).map(|uuid| KnownProfile {
                    kind,
                    id,
                    uuid,
                    name,
                }))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().flatten().collect())
    }

    /// Which UUID the drivers, cars and teams deleted here had, by the kind
    /// and the id they had. An id given again since is not among them for
    /// good: what is there now comes before it.
    pub fn former_uuids(&self) -> Result<HashMap<(String, i64), Uuid>, DbError> {
        let rows = self
            .conn()
            .prepare("SELECT kind, id, uuid FROM former_items")?
            .query_map([], |row| {
                let uuid: String = row.get(2)?;
                Ok(((row.get(0)?, row.get(1)?), parse_uuid(&uuid)))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let known = rows.into_iter();
        Ok(known
            .filter_map(|(item, uuid)| Some((item, uuid?)))
            .collect())
    }

    /// Forgets the foreign tracks no race day and no saved result is on any
    /// more, with their logos in `logos`. Answers how many. Reads every
    /// saved result if there may be one to forget.
    pub fn forget_unused_foreign_tracks(
        &self,
        logos: &ForeignTrackLogos,
    ) -> Result<usize, ForeignTrackError> {
        let texts = |sql: &str| -> Result<HashSet<String>, DbError> {
            let texts = self
                .conn()
                .prepare(sql)?
                .query_map([], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            Ok(texts)
        };
        let without_day = texts(
            "SELECT uuid FROM foreign_tracks
             WHERE uuid NOT IN (SELECT foreign_track FROM evenings
                     WHERE foreign_track IS NOT NULL)
                 AND uuid NOT IN (SELECT foreign_track FROM series_rounds
                     WHERE foreign_track IS NOT NULL)",
        )?;
        if without_day.is_empty() {
            return Ok(0);
        }
        let driven = texts(
            "SELECT DISTINCT lower(track) FROM (
                 SELECT CASE WHEN json_valid(document)
                     THEN json_extract(document, '$.track.uuid') END AS track
                 FROM results)
             WHERE typeof(track) = 'text'",
        )?;
        let mut forgotten = 0;
        for uuid in without_day.difference(&driven) {
            if let Some(uuid) = parse_uuid(uuid) {
                let gone = logos.remove(ForeignTrackLogo(uuid));
                gone.map_err(ForeignTrackError::Io)?;
            }
            forgotten += self
                .conn()
                .execute("DELETE FROM foreign_tracks WHERE uuid = ?1", [uuid])?;
        }
        Ok(forgotten)
    }
}

#[cfg(test)]
mod tests;
