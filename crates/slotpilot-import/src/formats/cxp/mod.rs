//! Cockpit-XP, which kept its data in Paradox tables first and in SQLite
//! files later: two formats, whose tables have the same names and nearly the
//! same columns, so everything after reading rows is shared.
//!
//! What is known of the tables comes from exported data alone. This is the
//! only file of the program that names the other program; everything else
//! calls it by the ids below.
//!
//! - `master`: drivers, cars, tracks, templates, points tables.
//! - `results`: races.
//! - `laps`: single laps, put together to stints and sessions.
//! - `series`: race days with their heats.
//! - `matching`: which laps and heats belong to which race.

#[cfg(any(test, feature = "fake"))]
pub(crate) mod club;
mod laps;
mod master;
mod matching;
mod results;
mod series;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::{DataKind, Format, JOURNALS, NeededFile};
use crate::error::ImportError;
use crate::model::{Model, NotTakenKind, RunKind, Stint, WarningKind};
use crate::paradox::ParadoxTable;
use crate::source::Source;
use crate::sqlite::{self, SqliteFile};
use crate::suggest;
use crate::table::{Row, Tables};
use crate::time::LocalDate;

pub(super) const SQLITE: Format = Format {
    id: "cxp-sqlite",
    name: "Cockpit-XP (SQLite)",
    older_versions: false,
    folder: "Database.sqlite",
    files: &[alone("cpv2stamm"), alone("cpv2statistik")],
    preview: true,
    delivers: DELIVERS,
    recognises: |source, folder| {
        SQLITE.files.iter().any(|file| {
            source
                .path(folder, file.name)
                .is_some_and(sqlite::looks_like_one)
        })
    },
    read: read_sqlite,
};

pub(super) const PARADOX: Format = Format {
    id: "cxp-paradox",
    name: "Cockpit-XP (Paradox)",
    older_versions: true,
    folder: "Database",
    files: &[
        with_texts("CarItems.DB", "CarItems.MB"),
        with_texts("CourseItems.DB", "CourseItems.MB"),
        with_texts("DriverItems.DB", "DriverItems.MB"),
        with_texts("EinzelRunden.DB", "EinzelRunden.MB"),
        alone("EinzelRundenDef.DB"),
        with_texts("Objects.DB", "Objects.MB"),
        alone("StRennResults.DB"),
        alone("StRennCounter.DB"),
        alone("StRoundTime.DB"),
        alone("StrafpunkteItems.DB"),
    ],
    preview: true,
    delivers: DELIVERS,
    recognises: |source, folder| {
        PARADOX.files.iter().any(|file| {
            source
                .path(folder, &file.name.to_lowercase())
                .is_some_and(|path| ParadoxTable::open(path, None, file.name).is_ok())
        })
    },
    read: read_paradox,
};

/// How the files of its designs end.
pub(super) const SKIN: &str = ".asz";

const DELIVERS: &[DataKind] = &[
    DataKind::Names,
    DataKind::Cars,
    DataKind::Tracks,
    DataKind::Templates,
    DataKind::PointsTables,
    DataKind::Races,
    DataKind::Laps,
    DataKind::Groups,
];

const fn alone(name: &'static str) -> NeededFile {
    NeededFile { name, with: None }
}

const fn with_texts(name: &'static str, texts: &'static str) -> NeededFile {
    NeededFile {
        name,
        with: Some(texts),
    }
}

fn read_sqlite(source: &Source, folder: &str) -> Result<Model, ImportError> {
    struct Files(Vec<SqliteFile>);

    impl Tables for Files {
        fn rows(
            &self,
            table: &str,
            columns: &[&str],
            each: &mut dyn FnMut(&Row),
        ) -> Result<bool, ImportError> {
            for file in &self.0 {
                if file.rows(table, columns, each)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }

    let mut files = Vec::new();
    for NeededFile { name, .. } in SQLITE.files {
        let Some(path) = source.path(folder, name) else {
            continue;
        };
        let open = |end: &str| source.path(folder, &format!("{name}{end}"));
        if JOURNALS
            .into_iter()
            .filter_map(open)
            .any(sqlite::holds_changes)
        {
            return Err(ImportError::StillInUse {
                file: (*name).to_owned(),
            });
        }
        files.push(SqliteFile::open(path, name)?);
    }
    assemble(&Files(files), source.skins())
}

fn read_paradox(source: &Source, folder: &str) -> Result<Model, ImportError> {
    struct Files<'a>(&'a Source, &'a str);

    impl Tables for Files<'_> {
        fn rows(
            &self,
            table: &str,
            columns: &[&str],
            each: &mut dyn FnMut(&Row),
        ) -> Result<bool, ImportError> {
            let path = |end| {
                self.0
                    .path(self.1, &format!("{table}.{end}").to_lowercase())
            };
            let Some(rows) = path("db") else {
                return Ok(false);
            };
            ParadoxTable::open(rows, path("mb"), &format!("{table}.DB"))?.rows(columns, each)?;
            Ok(true)
        }
    }

    assemble(&Files(source, folder), source.skins())
}

/// Puts the model together from the tables, in whichever files they are.
fn assemble(tables: &dyn Tables, skins: u32) -> Result<Model, ImportError> {
    let mut model = Model::default();
    master::drivers(tables, &mut model)?;
    master::cars(tables, &mut model)?;
    master::tracks(tables, &mut model)?;
    results::read(tables, &mut model)?;
    laps::read(tables, &mut model)?;
    master::objects(tables, &mut model)?;
    matching::laps_to_races(&mut model);
    matching::heats_to_races(&mut model);
    model.races.sort_by_key(|race| race.ended_at);
    model
        .sessions
        .sort_by_key(|s| (s.started_at.is_none(), s.started_at));
    for (table, what) in [
        ("StrafpunkteItems", NotTakenKind::Penalties),
        ("StRoundTime", NotTakenKind::BestLapsOfDays),
        ("StRennCounter", NotTakenKind::DistanceCounters),
    ] {
        let mut count = 0;
        tables.rows(table, &["ID"], &mut |_| count += 1)?;
        master::not_taken(&mut model, what, count);
    }
    master::not_taken(&mut model, NotTakenKind::Skins, skins);
    model.not_taken.sort_by_key(|not| not.what);
    tally(&mut model);
    suggest::suggest(&mut model);
    Ok(model)
}

/// The most rows of any table but that of the laps, which is the only one
/// that grows with every lap.
const MOST_ROWS: usize = 200_000;

/// Reads a table every source should have; warns if it is not there.
fn rows(
    tables: &dyn Tables,
    model: &mut Model,
    table: &str,
    columns: &[&str],
    each: &mut dyn FnMut(&Row, &mut Model),
) -> Result<(), ImportError> {
    let mut count = 0;
    let there = tables.rows(table, columns, &mut |row| {
        count += 1;
        each(row, model);
    })?;
    if count > MOST_ROWS && table != laps::LAPS {
        return Err(ImportError::TooLarge {
            what: format!("rows of {table}"),
        });
    }
    model.warn(WarningKind::TableMissing, Some(table), usize::from(!there));
    Ok(())
}

/// Works out what the names, cars and tracks were used for, and adds those
/// only results or laps know.
fn tally(model: &mut Model) {
    #[derive(Default)]
    struct Used {
        starts: u32,
        laps: u32,
        days: BTreeSet<LocalDate>,
    }
    let names: RefCell<HashMap<String, Used>> = RefCell::default();
    let tracks: RefCell<HashMap<String, (u32, u32)>> = RefCell::default();
    let mut cars = BTreeSet::new();
    let drove = |name: &Option<String>, starts, laps: usize, day: Option<LocalDate>| {
        if let Some(name) = name {
            let mut names = names.borrow_mut();
            let used = names.entry(name.clone()).or_default();
            used.starts += starts;
            used.laps += u32::try_from(laps).unwrap_or(u32::MAX);
            used.days.extend(day);
        }
    };
    let on = |track: &Option<String>, races, laps: usize| {
        if let Some(track) = track {
            let mut tracks = tracks.borrow_mut();
            let used = tracks.entry(track.clone()).or_default();
            used.0 += races;
            used.1 += u32::try_from(laps).unwrap_or(u32::MAX);
        }
    };
    for race in &model.races {
        on(&race.track, 1, 0);
        for entry in &race.entries {
            let laps = entry.stint.as_ref().map_or(0, |s| s.laps.len());
            let day = Some(race.ended_at.date());
            drove(
                &entry.name,
                u32::from(entry.kind == RunKind::Race),
                laps,
                day,
            );
            on(&race.track, 0, laps);
            cars.extend(entry.car.clone());
        }
    }
    for session in &model.sessions {
        for stint in &session.stints {
            let day = session.started_at.map(|at| at.date());
            drove(&stint.name, 0, stint.laps.len(), day);
            on(&session.track, 0, stint.laps.len());
            cars.extend(stint.car.clone());
        }
    }
    for day in model.groups.iter().flat_map(|group| &group.days) {
        for heat in day.heats.iter().filter(|heat| heat.race.is_none()) {
            for entry in heat.entries.iter().filter(|e| e.result.is_some()) {
                drove(&entry.name, 0, 0, Some(day.date));
                cars.extend(entry.car.clone());
            }
        }
    }
    let (names, tracks) = (names.into_inner(), tracks.into_inner());
    master::add_unlisted(model, names.keys(), cars.iter(), tracks.keys());
    for name in &mut model.names {
        if let Some(used) = names.get(&name.name) {
            name.starts = used.starts;
            name.laps = used.laps;
            name.days = used.days.first().copied().zip(used.days.last().copied());
        }
    }
    let mut limits = HashMap::new();
    for track in &mut model.tracks {
        if let Some((races, laps)) = tracks.get(&track.name) {
            (track.races, track.laps) = (*races, *laps);
        }
        if let Some(min) = track.min_lap_ms {
            limits.insert(track.name.as_str(), min + min / 100);
        }
    }
    let mut at_minimum: BTreeMap<String, usize> = BTreeMap::new();
    let mut look = |track: &Option<String>, stint: &Stint| {
        let Some(track) = track else { return };
        let Some(limit) = limits.get(track.as_str()) else {
            return;
        };
        let count = stint.laps.iter().filter(|l| l.time_ms <= *limit).count();
        *at_minimum.entry(track.clone()).or_default() += count;
    };
    for race in &model.races {
        let stints = race.entries.iter().filter_map(|e| e.stint.as_ref());
        stints.for_each(|stint| look(&race.track, stint));
    }
    for session in &model.sessions {
        let stints = session.stints.iter();
        stints.for_each(|stint| look(&session.track, stint));
    }
    for (track, count) in at_minimum {
        model.warn(WarningKind::LapsAtMinimum, Some(&track), count);
    }
}
