//! Race days, as a series holds them: heat by heat who drove on which lane.

use std::collections::HashMap;

use roxmltree::Node;

use super::master::lane;
use crate::key::{Key, KeyMaker, settle};
use crate::model::*;
use crate::text::clean_name;
use crate::time::LocalDate;
use crate::xml;

/// The race days below `root`, and how many cannot be read.
pub(super) fn days(series: &str, root: Node) -> (Vec<Day>, usize) {
    let mut unreadable = 0;
    let mut days = Vec::new();
    for node in xml::children(root, "Durchgang") {
        let date = xml::attribute(node, "Renntag").and_then(LocalDate::from_german);
        match date {
            Some(date) => days.push(day(series, date, node)),
            None => unreadable += 1,
        }
    }
    (days, unreadable)
}

fn day(series: &str, date: LocalDate, node: Node) -> Day {
    // On a digital track the number is that of the car.
    let analog = xml::attribute_number::<i64>(node, "CourseTyp").is_none_or(|kind| kind == 0);
    let mut heats: Vec<Heat> = Vec::new();
    let mut places = HashMap::new();
    for row in xml::children(node, "RennNummer") {
        let number = |name| xml::attribute_number::<u32>(row, name);
        let some = |name| number(name).filter(|&n| n > 0);
        let (group, heat) = (
            number("Gruppe").unwrap_or(0),
            number("RennNummerAktuell").unwrap_or(0),
        );
        // Older versions have only one time, which is the time driven
        // in races over a number of laps.
        let total_ms = match row.attribute("Gesamtzeit") {
            Some(_) => some("Gesamtzeit"),
            None => some("Restzeit"),
        };
        let entry = HeatEntry {
            name: name(row, "FahrerName"),
            car: name(row, "FahrzeugName"),
            lane: lane(row, "Slot").filter(|_| analog),
            result: some("Runden").map(|laps| HeatResult {
                finished: xml::yes(row, "Gefahren"),
                place: some("Platz"),
                laps,
                total_ms,
                best_ms: some("SchnellsteRunde"),
            }),
        };
        let place = *places.entry((group, heat)).or_insert_with(|| {
            heats.push(Heat {
                group,
                number: heat,
                race: None,
                entries: Vec::new(),
            });
            heats.len() - 1
        });
        heats[place].entries.push(entry);
    }
    let standings = xml::children(node, "ErgebnisSet").filter_map(|row| {
        let number = |name| xml::attribute_number::<u32>(row, name);
        Some(Standing {
            name: name(row, "FahrerName")?,
            place: number("Platz").filter(|&place| place > 0),
            laps: number("Runden")?,
            total_ms: number("RestZeit").filter(|&ms| ms > 0),
            points: xml::attribute_number(row, "Punkte").unwrap_or(0),
        })
    });
    let mut day = Day {
        key: KeyMaker::new("").finish(),
        date,
        standings: standings.collect(),
        heats,
    };
    day.key = planned(series, &day);
    day
}

fn name(node: Node, attribute: &str) -> Option<String> {
    Some(clean_name(node.attribute(attribute)?)).filter(|name| !name.is_empty())
}

/// What makes a day: who was to drive when on which lane. Results come
/// later and would change the key of a day under way.
fn planned(series: &str, day: &Day) -> Key {
    let mut key = KeyMaker::new("day")
        .text(series)
        .text(&day.date.to_string());
    for heat in &day.heats {
        key = key.text("heat").number(heat.group).number(heat.number);
        for entry in &heat.entries {
            key = key
                .maybe(entry.lane)
                .text(entry.name.as_deref().unwrap_or_default());
        }
    }
    key.finish()
}

/// Gives the days of a series their keys; returns how many were there twice.
pub(super) fn settle_days(series: &str, days: &mut Vec<Day>) -> usize {
    let content = |day: &Day| {
        let mut key = KeyMaker::new("results of day");
        for entry in day.heats.iter().flat_map(|heat| &heat.entries) {
            key = key
                .maybe(entry.result.map(|r| r.laps))
                .maybe(entry.result.and_then(|r| r.total_ms))
                .maybe(entry.result.and_then(|r| r.best_ms));
        }
        key.finish()
    };
    days.sort_by_key(|day| day.date);
    settle(
        days,
        |day| planned(series, day),
        content,
        |day, key| day.key = key,
    )
}
