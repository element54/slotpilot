//! What this installation has, in the form a package gives it. The hash of
//! an item is that of this form, so whoever compares an item here with one
//! of a package makes its content here too.

use std::cell::RefCell;
use std::collections::HashMap;

use rusqlite::params;
use sha2::{Digest, Sha256};

use super::document::{self, Named};
use super::in_heats::given;
use super::{
    CarContent, CountedRuns, DayContent, DrivenDay, DrivenSection, DriverContent, PackageEntrant,
    PlanSection, ResultContent, SeriesContent, TeamContent, melody_file, photo_file,
};
use crate::cars::Car;
use crate::db::{Database, DbError};
use crate::drivers::Driver;
use crate::entrants::EntrantInput;
use crate::evening::{Evening, EveningId, SectionStatus, TemplateSection};
use crate::identity::{Item, ItemKind, content_hash};
use crate::melodies::Melody;
use crate::photos::Photo;
use crate::profile_dir::{ProfileKind, Profiles};
use crate::result_bounds::track_fits;
use crate::result_track::{OwnTracks, ResultTrack};
use crate::results::{RaceResult, SavedResult};
use crate::series::{Series, SeriesRound};
use crate::teams::Team;
use crate::uuids::{Uuid, parse_uuid};

/// What is said of an item beside its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct About {
    pub uuid: Uuid,
    pub further: Vec<Uuid>,
    pub changed_at: Option<String>,
}

/// The names other installations know everything here by, as they were when
/// it was read.
#[derive(Debug, Default)]
pub(crate) struct Here {
    items: HashMap<(String, i64), About>,
    former: HashMap<(String, i64), Uuid>,
    profiles: HashMap<(ProfileKind, String), Uuid>,
    /// The car each driver usually drives.
    preferred: HashMap<i64, i64>,
}

impl Here {
    /// Reads them. `profiles` are the files now; the ones deleted since are
    /// known by what [`Database::note_profiles`] noted.
    pub fn read(db: &Database, profiles: &Profiles) -> Result<Self, DbError> {
        let mut here = Here {
            former: db.former_uuids()?,
            ..Here::default()
        };
        let mut statement = db.conn().prepare(
            "SELECT items.kind, items.id, item_uuids.uuid, item_uuids.own, items.changed_at
             FROM items JOIN item_uuids
                 ON item_uuids.kind = items.kind AND item_uuids.item = items.id
             ORDER BY item_uuids.own DESC, item_uuids.uuid",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let item = (row.get(0)?, row.get(1)?);
            let Some(uuid) = parse_uuid(&row.get::<_, String>(2)?) else {
                continue;
            };
            // The own one comes first.
            if row.get(3)? {
                let about = About {
                    uuid,
                    further: Vec::new(),
                    changed_at: row.get(4)?,
                };
                here.items.insert(item, about);
            } else if let Some(about) = here.items.get_mut(&item) {
                about.further.push(uuid);
            }
        }
        for known in db.known_profiles()? {
            here.profiles.insert((known.kind, known.id), known.uuid);
        }
        let tracks = (profiles.tracks.iter()).map(|p| (ProfileKind::Track, &p.id, p.uuid));
        let races = (profiles.races.iter()).map(|p| (ProfileKind::Race, &p.id, p.uuid));
        for (kind, id, uuid) in tracks.chain(races) {
            if let Some(uuid) = uuid {
                here.profiles.insert((kind, id.clone()), uuid);
            }
        }
        for (driver, car) in db.preferred_cars()? {
            here.preferred.insert(driver.0, car.0);
        }
        Ok(here)
    }

    pub fn about<I: Item>(&self, item: I) -> Option<&About> {
        self.items
            .get(&(I::KIND.as_str().to_owned(), item.number()))
    }

    /// The UUID of a driver, car or team, also of one deleted since.
    pub fn uuid(&self, named: Named, id: i64) -> Option<Uuid> {
        let kind = match named {
            Named::Driver => ItemKind::Driver,
            Named::Car => ItemKind::Car,
            Named::Team => ItemKind::Team,
        };
        let item = (kind.as_str().to_owned(), id);
        let there = self.items.get(&item).map(|about| about.uuid);
        there.or_else(|| self.former.get(&item).copied())
    }

    /// The UUID of the profile `id` of `kind`, also of one deleted since. One
    /// that never was here, of a day brought in, has its UUID as id.
    pub fn profile(&self, kind: ProfileKind, id: &str) -> Option<Uuid> {
        let known = self.profiles.get(&(kind, id.to_owned())).copied();
        known.or_else(|| parse_uuid(id))
    }

    fn entrants(&self, entrants: &[EntrantInput]) -> Vec<PackageEntrant> {
        let driver = |id| self.uuid(Named::Driver, id);
        let entrants = entrants.iter().filter_map(|entrant| {
            Some(PackageEntrant {
                driver: driver(entrant.driver)?,
                car: entrant.car.and_then(|id| self.uuid(Named::Car, id)),
                team: entrant.team.and_then(|id| self.uuid(Named::Team, id)),
                co_drivers: (entrant.co_drivers.iter())
                    .filter_map(|&id| driver(id))
                    .collect(),
            })
        });
        entrants.collect()
    }

    fn plan(&self, plan: &[TemplateSection]) -> Vec<PlanSection> {
        let sections = plan.iter().map(|section| PlanSection {
            kind: section.kind,
            race_profile: self.profile(ProfileKind::Race, &section.race_profile),
        });
        sections.collect()
    }

    pub fn series(&self, series: &Series) -> SeriesContent {
        SeriesContent {
            name: series.name.clone(),
            kind: series.kind,
            scheme: series.scheme.clone(),
            drop_results: series.drop_results,
            tie_break: series.tie_break,
            closed: series.closed,
            entrants: self.entrants(&series.entrants),
            plan: self.plan(&series.plan),
        }
    }

    /// The race day `evening`, which is `round`; `date` is the day planned
    /// ([`Database::planned_date`]).
    pub fn day(&self, evening: &Evening, round: &SeriesRound, date: Option<String>) -> DayContent {
        let day = &evening.day;
        let of_result = |id: Option<i64>| {
            let about = self.about(crate::ResultId(id?))?;
            Some(about.uuid)
        };
        let own_track = day.track.as_deref();
        let own_track = own_track.and_then(|id| self.profile(ProfileKind::Track, id));
        DayContent {
            name: round.name.clone(),
            date,
            track: own_track.or(day.foreign_track.as_ref().map(|track| track.uuid)),
            entrants: day.own_entrants.then(|| self.entrants(&day.entrants)),
            plan: (day.own_plan && !evening.has_begun()).then(|| self.plan(&day.plan)),
            cancelled: day.cancelled,
            driven: self.driven(evening),
            race: of_result(round.race),
            qualifying: of_result(round.qualifying),
        }
    }

    fn driven(&self, evening: &Evening) -> Option<DrivenDay> {
        let sections = evening.sections.iter().map(|section| DrivenSection {
            kind: section.kind,
            race_profile: self.profile(ProfileKind::Race, &section.race_profile),
            profile_name: section.profile_name.clone(),
            status: section.status,
            run: (section.status == SectionStatus::Done)
                .then(|| section.run.clone())
                .flatten(),
        });
        let counted = evening.series.as_ref().map(|counted| CountedRuns {
            race: counted.race.clone(),
            qualifying: counted.qualifying.clone(),
        });
        Some(DrivenDay {
            started_at: evening.started_at.clone()?,
            finished_at: evening.finished_at.clone()?,
            sections: sections.collect(),
            counted: counted.filter(|runs| runs.race.is_some() || runs.qualifying.is_some()),
        })
    }

    /// The driver, whose files have the names `photo` and `melody`.
    pub fn driver(
        &self,
        driver: &Driver,
        photo: Option<String>,
        melody: Option<String>,
    ) -> DriverContent {
        let car = self.preferred.get(&driver.id.0);
        DriverContent {
            first_name: driver.name.first.clone(),
            last_name: driver.name.last.clone(),
            short_name: driver.short_name.clone(),
            spoken_name: driver.spoken_name.clone(),
            birth_date: driver
                .birth_date
                .as_ref()
                .map(|date| date.as_str().to_owned()),
            guest: driver.guest,
            preferred_car: car.and_then(|&id| self.uuid(Named::Car, id)),
            photo,
            melody,
        }
    }

    /// The result `saved`, one of here or brought in, as a package has it.
    pub fn result(&self, profiles: &Profiles, mut saved: SavedResult) -> PackedResult {
        self.place(profiles, &mut saved);
        let race_profile = match saved.imported {
            // Its id is of another installation, or its UUID.
            true => parse_uuid(&saved.result.race_profile.id),
            false => self.profile(ProfileKind::Race, &saved.result.race_profile.id),
        };
        let track = saved.result.track.uuid;
        let ids = RefCell::new(HashMap::<Named, Vec<i64>>::new());
        let uuid_of = |named, id| {
            ids.borrow_mut().entry(named).or_default().push(id);
            self.uuid(named, id)
        };
        let names = document::pack(&mut saved.result, uuid_of, track, race_profile);
        let json = saved.result.to_json();
        let content = ResultContent {
            run: saved.run,
            name: saved.name,
            certificate: saved.certificate,
            drivers: names.drivers,
            cars: names.cars,
            teams: names.teams,
            sha256: sha256(json.as_bytes()),
        };
        PackedResult {
            content,
            json,
            document: saved.result,
            ids: ids.into_inner(),
        }
    }

    /// Gives the track of a result driven here the UUID it has now, or had
    /// when its profile was deleted, and one of before 0.4.0 the lanes of
    /// its profile.
    fn place(&self, profiles: &Profiles, saved: &mut SavedResult) {
        OwnTracks::of(&profiles.tracks).place(saved);
        let imported = saved.imported;
        let track = &mut saved.result.track;
        if track.uuid.is_none() && !imported {
            track.uuid = self.profile(ProfileKind::Track, &track.id);
        }
        let profile = track.uuid.and_then(|uuid| profiles.track_with_uuid(uuid));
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

    pub fn car(&self, car: &Car, photo: Option<String>) -> CarContent {
        CarContent {
            name: car.name.clone(),
            maker: car.maker.clone(),
            model: car.model.clone(),
            scale: car.scale,
            class: car.class.clone(),
            photo,
        }
    }

    pub fn team(&self, team: &Team, melody: Option<String>) -> TeamContent {
        let members = team.members.iter();
        TeamContent {
            name: team.name.clone(),
            short_name: team.short_name.clone(),
            spoken_name: team.spoken_name.clone(),
            members: members
                .filter_map(|id| self.uuid(Named::Driver, id.0))
                .collect(),
            melody,
        }
    }
}

/// A result as a package has it.
#[derive(Debug)]
pub(crate) struct PackedResult {
    pub content: ResultContent,
    /// Its document, also as the bytes of its file.
    pub document: RaceResult,
    pub json: String,
    /// The ids here of who the numbers of the document are: the first is
    /// number 1.
    pub ids: HashMap<Named, Vec<i64>>,
}

impl PackedResult {
    /// The hash its versions go by.
    pub fn given_hash(&self) -> String {
        content_hash(&given(&self.content, &self.document))
    }
}

/// The name of `photo` in a package.
pub(crate) fn photo_name(photo: &Photo) -> String {
    photo_file(&sha256(&photo.bytes), photo.image_type)
}

/// The name of `melody` in a package.
pub(crate) fn melody_name(melody: &Melody) -> String {
    melody_file(&sha256(&melody.bytes), melody.audio_type)
}

impl Database {
    /// The day planned for evening `id`; `None` if nobody planned one, also
    /// if it was driven since.
    pub(crate) fn planned_date(&self, id: EveningId) -> Result<Option<String>, DbError> {
        Ok(self.conn().query_row(
            "SELECT coalesce(evenings.date, round.date) FROM evenings
             LEFT JOIN series_rounds AS round ON round.id = evenings.round_id
             WHERE evenings.id = ?1",
            params![id.0],
            |row| row.get(0),
        )?)
    }
}

/// The SHA-256 of `bytes` in lower-case hex, as a package names its files.
pub fn sha256(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}
