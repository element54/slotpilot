//! Taking an import back: what it alone brought goes, what other imports
//! bring too stays as they have it, and what is used by something else or
//! was changed since stays and is named.

use std::collections::{BTreeSet, HashSet};

use rusqlite::{OptionalExtension, params};

use crate::cars::CarId;
use crate::db::{Database, DbError};
use crate::drivers::DriverId;
use crate::entrants::EntrantInput;
use crate::profile_dir::ProfileKind;
use crate::teams::TeamId;

use super::convert::FORMER_TRACK;
use super::{
    DataImportError, ImportFiles, ImportKind, Kept, KeptBecause, Report, Status, Target, hash,
};

/// The kinds of objects made one by one, in the order to take them back:
/// what refers to another first.
const MADE: [(&str, ImportKind); 6] = [
    ("points", ImportKind::PointsTables),
    ("template", ImportKind::Templates),
    ("track", ImportKind::Tracks),
    ("team", ImportKind::Names),
    ("driver", ImportKind::Names),
    ("car", ImportKind::Cars),
];

/// A hash of the row `id` of an object made here, as the user can change
/// it; empty if it is gone.
pub(super) fn row_hash(db: &Database, kind: &str, id: i64) -> Result<String, DbError> {
    let sql = match kind {
        "driver" => {
            "SELECT json_array(first_name, last_name, short_name, spoken_name, birth_date,
                 guest, preferred_car_id) FROM drivers WHERE id = ?1"
        }
        "team" => {
            "SELECT json_array(name, short_name, spoken_name,
                 (SELECT group_concat(driver_id) FROM team_members WHERE team_id = teams.id))
             FROM teams WHERE id = ?1"
        }
        "car" => "SELECT json_array(name, maker, model, class, scale) FROM cars WHERE id = ?1",
        "points" => "SELECT json_array(name, scheme) FROM points_schemes WHERE id = ?1",
        "series" => {
            // As before a series had drivers and a plan while it has none,
            // so that one imported then is not taken for changed.
            "SELECT CASE WHEN entrants = '[]' AND plan = '[]'
                 THEN json_array(name, kind, scheme, drop_results, tie_break)
                 ELSE json_array(name, kind, scheme, drop_results, tie_break, entrants, plan) END
             FROM series WHERE id = ?1"
        }
        _ => {
            // The same while nothing but its race is known of its evening.
            "SELECT CASE WHEN EXISTS (SELECT 1 FROM evenings WHERE round_id = series_rounds.id
                     AND (started_at IS NOT NULL OR entrants IS NOT NULL OR plan IS NOT NULL
                         OR cancelled))
                 THEN json_array(name, date, track_id, 'planned')
                 ELSE json_array(name, date, track_id) END
             FROM series_rounds WHERE id = ?1"
        }
    };
    let row: Option<String> = db
        .conn()
        .prepare_cached(sql)?
        .query_row([id], |row| row.get(0))
        .optional()?;
    Ok(row.map(|row| hash(&row)).unwrap_or_default())
}

/// Who and what the results left, and the series and evenings, name.
#[derive(Default)]
struct InResults {
    drivers: HashSet<i64>,
    teams: HashSet<i64>,
    cars: HashSet<i64>,
    tracks: HashSet<String>,
    race_profiles: HashSet<String>,
    /// One of them cannot be read, so it may name anybody and anything.
    unread: bool,
}

impl Database {
    /// What [`undo_import`](Self::undo_import) would do.
    pub fn preview_undo(
        &self,
        import: i64,
        files: ImportFiles<'_>,
    ) -> Result<Report, DataImportError> {
        self.try_out(|db| Ok(db.take_back(import, files, &|_, _| ())?.0))
    }

    /// Takes `import` back: all of it or nothing.
    pub fn undo_import(
        &self,
        import: i64,
        files: ImportFiles<'_>,
        progress: &dyn Fn(usize, usize),
    ) -> Result<Report, DataImportError> {
        let (report, profiles) = self.atomically(|db| db.take_back(import, files, progress))?;
        for (kind, id) in profiles {
            if let Err(error) = files.profiles.delete(kind, &id) {
                tracing::error!("the profile {id} of an import taken back stays: {error}");
            }
        }
        Ok(report)
    }

    /// Does it, but for the profile files to delete once it is certain.
    #[allow(clippy::type_complexity)]
    fn take_back(
        &self,
        import: i64,
        files: ImportFiles<'_>,
        progress: &dyn Fn(usize, usize),
    ) -> Result<(Report, Vec<(ProfileKind, String)>), DataImportError> {
        let before = self.laps_in_all()?;
        // Its records go with it.
        let gone = self
            .conn()
            .execute("DELETE FROM imports WHERE id = ?1", [import])?;
        if gone == 0 {
            return Err(DataImportError::UnknownImport);
        }
        let mut report = Report::default();
        let left = self.rebuild(&BTreeSet::new(), &mut report, progress)?;
        // Back to what other imports have of them.
        let less: BTreeSet<&str> = left
            .iter()
            .filter(|(key, status)| *status == Status::Completed && !key.ends_with("/day"))
            .filter_map(|(key, _)| key.split('/').next())
            .collect();
        less.iter()
            .for_each(|_| report.count(ImportKind::Races, Status::Completed));
        // Only what changes is news here.
        report.kinds.retain(|_, tally| {
            tally.there = 0;
            *tally != Default::default()
        });
        let mut used = self.in_results()?;
        self.add_planned(&mut used)?;
        let mut profiles = Vec::new();
        for (kind, shown) in MADE {
            for (key, target) in self.unneeded(kind)? {
                let Some(name) = self.name_of(kind, &target, files)? else {
                    self.forget_import_target(kind, &key)?;
                    continue;
                };
                let because = if self.is_used(kind, &target, &used, files)? {
                    Some(KeptBecause::Used)
                } else if self.is_changed(kind, &target, files)? {
                    Some(KeptBecause::Changed)
                } else {
                    None
                };
                if let Some(because) = because {
                    report.kept.push(Kept {
                        kind: shown,
                        name,
                        because,
                    });
                    continue;
                }
                match kind {
                    "driver" => self.delete_driver(DriverId(target.number()), files.photos)?,
                    "team" => self.delete_team(TeamId(target.number()))?,
                    "car" => self.delete_car(CarId(target.number()), &files.photos.cars())?,
                    "points" => {
                        self.delete_scheme_template(crate::series::SchemeId(target.number()))?;
                    }
                    "track" => profiles.push((ProfileKind::Track, target.id.clone())),
                    _ => profiles.push((ProfileKind::Race, target.id.clone())),
                }
                report.count(shown, Status::Removed);
                self.forget_import_target(kind, &key)?;
            }
        }
        report.laps = self.laps_in_all()? - before;
        Ok((report, profiles))
    }

    /// The objects of `kind` imports made that no import needs any more.
    fn unneeded(&self, kind: &str) -> Result<Vec<(String, Target)>, DbError> {
        let targets = self
            .conn()
            .prepare(
                "SELECT key, target, records, written FROM import_targets AS made
                 WHERE kind = ?1 AND NOT EXISTS (SELECT 1 FROM import_records AS needed
                     WHERE needed.kind = made.kind AND needed.key = made.key)
                 ORDER BY CAST(target AS INTEGER), target",
            )?
            .query_map([kind], |row| {
                Ok((
                    row.get(0)?,
                    Target {
                        id: row.get(1)?,
                        records: row.get(2)?,
                        written: row.get(3)?,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(targets)
    }

    /// Its name now; `None` if it is not there any more.
    fn name_of(
        &self,
        kind: &str,
        target: &Target,
        files: ImportFiles<'_>,
    ) -> Result<Option<String>, DbError> {
        let sql = match kind {
            "driver" => {
                "SELECT trim(first_name || ' ' || coalesce(last_name, '')) FROM drivers
                 WHERE id = ?1"
            }
            "team" => "SELECT name FROM teams WHERE id = ?1",
            "car" => "SELECT name FROM cars WHERE id = ?1",
            "points" => "SELECT name FROM points_schemes WHERE id = ?1",
            _ => {
                let profiles = files.profiles.load();
                let mut tracks = profiles.tracks.into_iter();
                let mut races = profiles.races.into_iter();
                let (name, of) = if kind == "track" {
                    let track = tracks.find(|own| own.id == target.id);
                    (track.map(|own| own.name), ProfileKind::Track)
                } else {
                    let race = races.find(|own| own.id == target.id);
                    (race.map(|own| own.name), ProfileKind::Race)
                };
                // One that cannot be read is there too.
                let there = || files.profiles.exists(of, &target.id);
                return Ok(name.or_else(|| there().then(|| target.id.clone())));
            }
        };
        Ok(self
            .conn()
            .query_row(sql, [target.number()], |row| row.get(0))
            .optional()?)
    }

    fn is_changed(
        &self,
        kind: &str,
        target: &Target,
        files: ImportFiles<'_>,
    ) -> Result<bool, DataImportError> {
        let id = target.number();
        let io = DataImportError::Io;
        let beside = match kind {
            "driver" => {
                files.photos.find(DriverId(id)).map_err(io)?.is_some()
                    || files.melodies.find(DriverId(id)).map_err(io)?.is_some()
            }
            "team" => {
                let melodies = files.melodies.teams();
                melodies.find(TeamId(id)).map_err(io)?.is_some()
            }
            "car" => files.photos.cars().find(CarId(id)).map_err(io)?.is_some(),
            "track" => {
                let logo = crate::photos::TrackLogo::of(&target.id);
                match logo {
                    Some(logo) => (files.profiles.track_logos().find(logo).map_err(io)?).is_some(),
                    None => false,
                }
            }
            _ => false,
        };
        if beside {
            return Ok(true);
        }
        let profiles = || files.profiles.load();
        // A profile without its UUID: one imported by 0.3.0 got it later.
        let written = match kind {
            "track" => (profiles().tracks.iter())
                .find(|own| own.id == target.id)
                .map(|own| hash(&own.content())),
            "template" => (profiles().races.iter())
                .find(|own| own.id == target.id)
                .map(|own| hash(&own.content())),
            _ => Some(row_hash(self, kind, id)?),
        };
        Ok(written.as_ref() != Some(&target.written))
    }

    fn is_used(
        &self,
        kind: &str,
        target: &Target,
        results: &InResults,
        files: ImportFiles<'_>,
    ) -> Result<bool, DbError> {
        if results.unread && kind != "points" {
            return Ok(true);
        }
        let id = target.number();
        let any = |sql: &str| {
            self.conn()
                .query_row(&format!("SELECT EXISTS ({sql})"), params![id], |row| {
                    row.get::<_, bool>(0)
                })
        };
        // A profile is named in JSON by its id.
        let named = |sql: &str| {
            let name = serde_json::Value::from(target.id.as_str()).to_string();
            self.conn().query_row(
                &format!("SELECT EXISTS ({sql})"),
                params![target.id, name],
                |row| row.get::<_, bool>(0),
            )
        };
        Ok(match kind {
            "driver" => {
                results.drivers.contains(&id)
                    || files.field.drivers.contains(&id)
                    || any("SELECT 1 FROM team_members WHERE driver_id = ?1
                         UNION ALL SELECT 1 FROM signups WHERE driver_id = ?1
                         UNION ALL SELECT 1 FROM laps WHERE driver = ?1")?
            }
            "team" => {
                results.teams.contains(&id)
                    || files.field.teams.contains(&id)
                    || any("SELECT 1 FROM laps WHERE team = ?1")?
            }
            "car" => {
                results.cars.contains(&id)
                    || files.field.cars.contains(&id)
                    || any("SELECT 1 FROM drivers WHERE preferred_car_id = ?1
                            UNION ALL SELECT 1 FROM signups WHERE car_id = ?1
                            UNION ALL SELECT 1 FROM laps WHERE car = ?1")?
            }
            "track" => {
                files.chosen.0 == target.id
                    || results.tracks.contains(&target.id)
                    || named(
                        "SELECT 1 FROM lap_drives WHERE track = ?1 AND ?2 = ?2
                         UNION ALL SELECT 1 FROM series_rounds WHERE track_id = ?1
                         UNION ALL SELECT 1 FROM evenings WHERE track_id = ?1
                         UNION ALL SELECT 1 FROM lap_day_totals WHERE track = ?1",
                    )?
            }
            "template" => {
                files.chosen.1 == target.id
                    || results.race_profiles.contains(&target.id)
                    || named(
                        "SELECT 1 FROM lap_drives WHERE race_profile = ?1
                         UNION ALL SELECT 1 FROM evening_templates WHERE instr(sections, ?2)
                         UNION ALL SELECT 1 FROM series WHERE instr(plan, ?2)
                         UNION ALL SELECT 1 FROM evenings
                             WHERE instr(state, ?2) OR instr(plan, ?2)",
                    )?
            }
            _ => false,
        })
    }

    /// Adds who is planned to drive in series and evenings.
    fn add_planned(&self, used: &mut InResults) -> Result<(), DbError> {
        let lists = self
            .conn()
            .prepare(
                "SELECT entrants FROM series
                 UNION ALL SELECT entrants FROM evenings WHERE entrants IS NOT NULL",
            )?
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        for list in lists {
            let Ok(entrants) = serde_json::from_str::<Vec<EntrantInput>>(&list) else {
                used.unread = true;
                continue;
            };
            for entrant in entrants {
                used.drivers.extend(entrant.drivers());
                used.teams.extend(entrant.team);
                used.cars.extend(entrant.car);
            }
        }
        Ok(())
    }

    fn in_results(&self) -> Result<InResults, DbError> {
        let results = self.results()?;
        let all: i64 =
            (self.conn()).query_row("SELECT count(*) FROM results", [], |row| row.get(0))?;
        let mut used = InResults {
            unread: results.len() as i64 != all,
            ..InResults::default()
        };
        for saved in results {
            let result = saved.result;
            if !saved.imported {
                if !result.track.id.starts_with(FORMER_TRACK) {
                    used.tracks.insert(result.track.id);
                }
                used.race_profiles.insert(result.race_profile.id);
            }
            for entry in result.entries.iter().chain(&result.standings_after) {
                let drivers = entry.driver.iter().chain(&entry.drivers);
                used.drivers.extend(drivers.map(|driver| driver.id));
                used.teams
                    .extend(entry.team.as_ref().and_then(|team| team.id));
                used.cars.extend(entry.car.as_ref().map(|car| car.id));
            }
        }
        Ok(used)
    }
}
