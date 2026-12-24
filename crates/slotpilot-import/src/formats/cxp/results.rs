//! Races, from the table of results: a line for each driver and one for the
//! race, held together by the race's number and its time.

use std::collections::HashMap;

use super::rows;
use crate::error::ImportError;
use crate::key::{Key, KeyMaker, settle};
use crate::model::*;
use crate::table::Tables;
use crate::time::LocalDateTime;

const TABLE: &str = "StRennResults";

pub(super) fn read(tables: &dyn Tables, model: &mut Model) -> Result<(), ImportError> {
    let columns = [
        "MasterID",
        "RennArt",
        "Fahrer",
        "Fahrzeug",
        "Runden",
        "Gesamtzeit",
        "BesteRunde",
        "Platz",
        "RennStrecke",
        "Datum",
        "Uhrzeit",
    ];
    let mut index = HashMap::new();
    let mut races: Vec<Race> = Vec::new();
    rows(tables, model, TABLE, &columns, &mut |row, model| {
        let at = row.date("Datum").zip(row.time("Uhrzeit"));
        // To the second, as the later format has it.
        let at = at.and_then(|(date, ms)| LocalDateTime::new(date, ms));
        let kind = match row.int("RennArt") {
            // The line of the race itself.
            Some(-1) => Some(None),
            Some(2) => Some(Some(RunKind::Practice)),
            Some(3) => Some(Some(RunKind::Qualifying)),
            Some(4) => Some(Some(RunKind::Race)),
            _ => None,
        };
        let (Some(at), Some(kind)) = (at.map(LocalDateTime::to_second), kind) else {
            return model.warn(WarningKind::RowsUnreadable, Some(TABLE), 1);
        };
        let track = row.name("RennStrecke");
        let of = (row.int("MasterID"), at, track.clone());
        let race = *index.entry(of).or_insert_with(|| {
            races.push(Race {
                key: race_key(track.as_deref(), at),
                track,
                started_at: at,
                start_is: StartIs::Estimated,
                ended_at: at,
                entries: Vec::new(),
            });
            races.len() - 1
        });
        let Some(kind) = kind else { return };
        let Some(laps) = row.count("Runden") else {
            return model.warn(WarningKind::RowsUnreadable, Some(TABLE), 1);
        };
        let some = |column| row.count(column).filter(|&n| n > 0);
        races[race].entries.push(Entry {
            key: KeyMaker::new("").finish(),
            kind,
            name: row.name("Fahrer"),
            car: row.name("Fahrzeug"),
            lane: None,
            place: some("Platz"),
            laps,
            corrected_laps: None,
            total_ms: some("Gesamtzeit"),
            best_ms: some("BesteRunde"),
            stint: None,
        });
    })?;
    let before = races.len();
    races.retain(|race| !race.entries.is_empty());
    model.warn(WarningKind::RacesEmpty, Some(TABLE), before - races.len());
    for race in &mut races {
        race.started_at = estimated_start(race);
        race.entries
            .sort_by(|a, b| (a.kind, a.place, &a.name).cmp(&(b.kind, b.place, &b.name)));
    }
    let mut twice = settle(
        &mut races,
        |race| race_key(race.track.as_deref(), race.ended_at),
        |race| {
            let entries = race.entries.iter();
            entries
                .fold(KeyMaker::new("entries"), |key, entry| key.key(&line(entry)))
                .finish()
        },
        |race, key| race.key = key,
    );
    for race in &mut races {
        let of = race.key.clone();
        twice += settle(
            &mut race.entries,
            |entry| {
                KeyMaker::new("entry")
                    .key(&of)
                    .number(entry.kind as u8)
                    .text(entry.name.as_deref().unwrap_or_default())
                    .finish()
            },
            line,
            |entry, key| entry.key = key,
        );
    }
    model.warn(WarningKind::RowsTwice, Some(TABLE), twice);
    model.races = races;
    Ok(())
}

fn race_key(track: Option<&str>, ended_at: LocalDateTime) -> Key {
    KeyMaker::new("race")
        .text(track.unwrap_or_default())
        .time(Some(ended_at))
        .finish()
}

fn line(entry: &Entry) -> Key {
    KeyMaker::new("line")
        .number(entry.kind as u8)
        .text(entry.name.as_deref().unwrap_or_default())
        .text(entry.car.as_deref().unwrap_or_default())
        .maybe(entry.place)
        .number(entry.laps)
        .maybe(entry.total_ms)
        .maybe(entry.best_ms)
        .finish()
}

/// The stored time is that of the end; the race began as long before as its
/// longest entry drove.
fn estimated_start(race: &Race) -> LocalDateTime {
    let longest = |kind| {
        let entries = race.entries.iter().filter(move |e| e.kind == kind);
        entries.filter_map(|e| e.total_ms).max()
    };
    [RunKind::Race, RunKind::Qualifying, RunKind::Practice]
        .into_iter()
        .find_map(longest)
        .and_then(|ms| race.ended_at.minus_ms(ms.into()))
        .unwrap_or(race.ended_at)
}
