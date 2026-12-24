//! Single laps. The table has them in the order they were driven, each with
//! the number of the session it belongs to; what belongs together within a
//! session shows in the counting of the laps on each lane.

use std::collections::HashMap;

use super::master::MOST_LANES;
use super::rows;
use crate::error::ImportError;
use crate::key::{Key, KeyMaker, settle};
use crate::model::*;
use crate::table::{Row, Tables};
use crate::time::{LocalDateTime, time_from_clock};
use crate::xml;

pub(super) const LAPS: &str = "EinzelRunden";
const SESSIONS: &str = "EinzelRundenDef";

/// How many laps [`Stint::beginning`] is made of.
const BEGINNING: usize = 8;

/// A row of the table of laps, small: there are many.
struct RawLap {
    session: i64,
    id: i64,
    /// Places in the list of names and of cars.
    name: Option<u32>,
    car: Option<u32>,
    slot: Option<u32>,
    number: u32,
    time_ms: u32,
    total_ms: Option<u32>,
    clock: Option<u32>,
    place: Option<u8>,
}

/// Each text once, by its place.
#[derive(Default)]
struct Texts {
    places: HashMap<String, u32>,
    texts: Vec<String>,
}

impl Texts {
    fn place(&mut self, text: Option<String>) -> Option<u32> {
        let text = text?;
        if let Some(&place) = self.places.get(&text) {
            return Some(place);
        }
        let place = u32::try_from(self.texts.len()).ok()?;
        self.places.insert(text.clone(), place);
        self.texts.push(text);
        Some(place)
    }

    fn text(&self, place: Option<u32>) -> Option<String> {
        Some(self.texts[place? as usize].clone())
    }
}

/// What the table of sessions says of one.
struct Head {
    kind: Option<RunKind>,
    track: Option<String>,
    started_at: LocalDateTime,
    analog: Option<bool>,
}

pub(super) fn read(tables: &dyn Tables, model: &mut Model) -> Result<(), ImportError> {
    let heads = heads(tables, model)?;
    let mut names = Texts::default();
    let mut cars = Texts::default();
    let mut laps = Vec::new();
    let columns = [
        "ID",
        "DEF_ID",
        "Fahrer",
        "Runden",
        "Rundenzeit",
        "Gesamtzeit",
        "XMLData",
    ];
    rows(
        tables,
        model,
        LAPS,
        &columns,
        &mut |row, model| match raw_lap(row, &mut names, &mut cars, model) {
            Some(lap) => laps.push(lap),
            None => model.warn(WarningKind::RowsUnreadable, Some(LAPS), 1),
        },
    )?;
    laps.sort_by_key(|lap| (lap.session, lap.id));
    let without_name = laps.iter().filter(|lap| lap.name.is_none()).count();
    let kinds: HashMap<String, TrackKind> = (model.tracks.iter())
        .filter_map(|track| Some((track.name.clone(), track.kind?)))
        .collect();
    let mut twice = 0;
    for laps in laps.chunk_by(|a, b| a.session == b.session) {
        let head = heads.get(&laps[0].session);
        if head.is_none() {
            model.warn(WarningKind::LapsWithoutSession, Some(LAPS), laps.len());
        }
        let analog = head.and_then(|head| {
            head.analog
                .or_else(|| Some(*kinds.get(head.track.as_ref()?)? == TrackKind::Analog))
        });
        let mut stints = Vec::new();
        for raw in stints_of(laps, &mut twice) {
            let slot = match (raw.slot, analog) {
                (Some(n), Some(true)) => Slot::Lane(n),
                (Some(n), Some(false)) => Slot::Car(n),
                (Some(n), None) => Slot::Unclear(n),
                (None, _) => Slot::Unknown,
            };
            let mut clock = head.map(|head| head.started_at);
            let laps = raw.laps.iter().map(|lap| {
                let ended_at = clock.zip(lap.clock).and_then(|(from, ms)| from.next_at(ms));
                clock = ended_at.or(clock);
                Lap {
                    number: lap.number,
                    time_ms: lap.time_ms,
                    total_ms: lap.total_ms,
                    ended_at,
                    place: lap.place,
                }
            });
            let mut stint = Stint {
                key: KeyMaker::new("").finish(),
                beginning: KeyMaker::new("").finish(),
                laps: laps.collect(),
                name: names.text(raw.name),
                car: cars.text(raw.car),
                slot,
                crossed_start_ms: raw.crossed_start_ms,
            };
            stint.beginning = laps_key("beginning", &stint, BEGINNING);
            stints.push(stint);
        }
        if !stints.is_empty() {
            model.sessions.push(Session {
                key: KeyMaker::new("").finish(),
                kind: head.and_then(|head| head.kind),
                track: head.and_then(|head| head.track.clone()),
                started_at: head.map(|head| head.started_at),
                stints,
            });
        }
    }
    twice += set_keys(&mut model.sessions);
    model.warn(WarningKind::RowsTwice, Some(LAPS), twice);
    model.warn(WarningKind::LapsWithoutName, Some(LAPS), without_name);
    Ok(())
}

fn heads(tables: &dyn Tables, model: &mut Model) -> Result<HashMap<i64, Head>, ImportError> {
    let mut heads = HashMap::new();
    let columns = ["ID", "Datum", "Uhrzeit", "RennMode", "Course", "AnalogBahn"];
    rows(tables, model, SESSIONS, &columns, &mut |row, model| {
        let at = row.date("Datum").zip(row.time("Uhrzeit"));
        let at = at.and_then(|(date, ms)| LocalDateTime::new(date, ms));
        let (Some(id), Some(at)) = (row.int("ID"), at) else {
            return model.warn(WarningKind::RowsUnreadable, Some(SESSIONS), 1);
        };
        let kind = match row.name("RennMode").as_deref() {
            Some("t") => Some(RunKind::Practice),
            Some("q") => Some(RunKind::Qualifying),
            Some("r") => Some(RunKind::Race),
            _ => {
                model.warn(WarningKind::DetailsUnreadable, Some(SESSIONS), 1);
                None
            }
        };
        let head = Head {
            kind,
            track: row.name("Course"),
            started_at: at.to_second(),
            analog: row.int("AnalogBahn").map(|analog| analog != 0),
        };
        if heads.insert(id, head).is_some() {
            model.warn(WarningKind::RowsTwice, Some(SESSIONS), 1);
        }
    })?;
    Ok(heads)
}

fn raw_lap(row: &Row, names: &mut Texts, cars: &mut Texts, model: &mut Model) -> Option<RawLap> {
    let number = row.count("Runden")?;
    let time_ms = row.count("Rundenzeit")?;
    // Only the first crossing of the line, not counted as a lap, has none.
    if time_ms == 0 && number != 0 {
        return None;
    }
    let mut lap = RawLap {
        session: row.int("DEF_ID")?,
        id: row.int("ID")?,
        name: names.place(row.name("Fahrer")),
        car: None,
        slot: None,
        number,
        time_ms,
        total_ms: row.count("Gesamtzeit"),
        clock: None,
        place: None,
    };
    let text = row.text("XMLData").unwrap_or_default();
    let doc = xml::parse(&text);
    let data = doc
        .as_ref()
        .and_then(|doc| xml::children(doc.root_element(), "data").next());
    match data {
        Some(data) => {
            let car = xml::attribute(data, "Fahrzeug").map(crate::text::clean_name);
            lap.car = cars.place(car);
            lap.slot = xml::attribute_number(data, "Slot").filter(|n| (1..=MOST_LANES).contains(n));
            lap.total_ms = xml::attribute_number(data, "GesamtZeit").or(lap.total_ms);
            lap.clock = xml::attribute(data, "Uhrzeit").and_then(time_from_clock);
            lap.place = xml::attribute_number(data, "Position").filter(|&place| place > 0);
        }
        None => model.warn(WarningKind::DetailsUnreadable, Some(LAPS), 1),
    }
    Some(lap)
}

struct RawStint<'a> {
    name: Option<u32>,
    car: Option<u32>,
    slot: Option<u32>,
    crossed_start_ms: Option<u32>,
    laps: Vec<&'a RawLap>,
}

impl RawStint<'_> {
    /// Whether `lap` is the next of this stint, or one after it if some are
    /// missing. The time driven has to fit too: after a heat aborted early
    /// the counting may look as if it went on.
    fn goes_on_with(&self, lap: &RawLap) -> bool {
        let (number, total_ms) = match self.laps.last() {
            Some(last) => (last.number, last.total_ms),
            None => (0, self.crossed_start_ms),
        };
        let time_fits = match (total_ms, lap.total_ms) {
            (Some(before), Some(now)) => match before.checked_add(lap.time_ms) {
                Some(next) if lap.number == number.saturating_add(1) => now == next,
                Some(next) => now >= next,
                None => false,
            },
            _ => true,
        };
        lap.number > number && time_fits && (lap.name == self.name || lap.name.is_none())
    }
}

/// Puts the laps of a session together: a stint ends where the driver of a
/// lane changes or the counting begins anew.
fn stints_of<'a>(laps: &'a [RawLap], twice: &mut usize) -> Vec<RawStint<'a>> {
    let mut stints: Vec<RawStint> = Vec::new();
    // The stint under way on each lane; without a lane, of each driver.
    let mut under_way: HashMap<(Option<u32>, Option<u32>), usize> = HashMap::new();
    for lap in laps {
        let on = (lap.slot, lap.name.filter(|_| lap.slot.is_none()));
        if let Some(&stint) = under_way.get(&on) {
            let stint = &mut stints[stint];
            let same = |last: &&RawLap| {
                (last.number, last.time_ms, last.total_ms, last.name)
                    == (lap.number, lap.time_ms, lap.total_ms, lap.name)
            };
            if stint.laps.last().is_some_and(same) {
                *twice += 1;
                continue;
            }
            if stint.goes_on_with(lap) {
                stint.car = stint.car.or(lap.car);
                stint.laps.push(lap);
                continue;
            }
        }
        let crossing = lap.number == 0;
        under_way.insert(on, stints.len());
        stints.push(RawStint {
            name: lap.name,
            car: lap.car,
            slot: lap.slot,
            crossed_start_ms: lap.total_ms.filter(|_| crossing),
            laps: if crossing { Vec::new() } else { vec![lap] },
        });
    }
    stints.retain(|stint| !stint.laps.is_empty());
    stints
}

fn laps_key(what: &str, stint: &Stint, most: usize) -> Key {
    let mut key = KeyMaker::new(what)
        .maybe(stint.slot.number())
        .text(stint.name.as_deref().unwrap_or_default());
    for lap in stint.laps.iter().take(most) {
        key = key
            .number(lap.number)
            .number(lap.time_ms)
            .maybe(lap.total_ms);
    }
    key.finish()
}

/// Gives sessions and stints their keys; returns how many laps were there
/// twice.
fn set_keys(sessions: &mut Vec<Session>) -> usize {
    let count = |sessions: &[Session]| {
        let stints = sessions.iter().flat_map(|session| &session.stints);
        stints.map(|stint| stint.laps.len()).sum::<usize>()
    };
    let before = count(sessions);
    let content = |session: &Session| {
        let stints = session.stints.iter();
        stints
            .fold(KeyMaker::new("stints"), |key, stint| {
                key.key(&laps_key("laps", stint, usize::MAX))
            })
            .finish()
    };
    settle(
        sessions,
        |session| match session.started_at {
            Some(at) => KeyMaker::new("session")
                .text(session.track.as_deref().unwrap_or_default())
                .time(Some(at))
                .maybe(session.kind.map(|kind| kind as u8))
                .finish(),
            // Nothing but its laps tells what it is.
            None => KeyMaker::new("session without day")
                .key(&content(session))
                .finish(),
        },
        content,
        |session, key| session.key = key,
    );
    for session in sessions.iter_mut() {
        let of = session.key.clone();
        settle(
            &mut session.stints,
            |stint| {
                KeyMaker::new("stint")
                    .key(&of)
                    .key(&laps_key("first lap", stint, 1))
                    .finish()
            },
            |stint| laps_key("laps", stint, usize::MAX),
            |stint, key| stint.key = key,
        );
    }
    before - count(sessions)
}
