//! What the other program was set up with: drivers, cars, tracks and, in one
//! table of objects told apart by a number, templates, points tables and
//! race series.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use roxmltree::Node;

use super::{rows, series};
use crate::error::ImportError;
use crate::key::{Key, KeyMaker, settle};
use crate::model::*;
use crate::suggest::Suggestion;
use crate::table::Tables;
use crate::text::clean_name;
use crate::xml;

/// More lanes than any track has.
pub(super) const MOST_LANES: u32 = 64;

pub(super) fn drivers(tables: &dyn Tables, model: &mut Model) -> Result<(), ImportError> {
    const TABLE: &str = "DriverItems";
    let mut seen = HashSet::new();
    let columns = ["Driver", "FullName", "ShortName", "NameSprachausgabe"];
    rows(tables, model, TABLE, &columns, &mut |row, model| {
        let Some(name) = row.name("Driver") else {
            return model.warn(WarningKind::RowsUnreadable, Some(TABLE), 1);
        };
        if !seen.insert(name.clone()) {
            return model.warn(WarningKind::RowsTwice, Some(TABLE), 1);
        }
        model.names.push(Name {
            full_name: row.name("FullName"),
            short_name: row.name("ShortName"),
            spoken_name: row.name("NameSprachausgabe"),
            ..new_name(name, true)
        });
    })?;
    let mut short: HashMap<String, usize> = HashMap::new();
    let of = |name: &Name| name.short_name.as_ref().map(|s| s.to_lowercase());
    for name in &model.names {
        *short.entry(of(name).unwrap_or_default()).or_default() += 1;
    }
    let shared = |name: &&Name| of(name).is_some_and(|s| short[&s] > 1);
    let count = model.names.iter().filter(shared).count();
    model.warn(WarningKind::ShortNamesShared, None, count);
    Ok(())
}

fn new_name(name: String, listed: bool) -> Name {
    Name {
        key: KeyMaker::new("name").text(&name).finish(),
        name,
        full_name: None,
        short_name: None,
        spoken_name: None,
        listed,
        starts: 0,
        laps: 0,
        days: None,
        suggestion: Suggestion::default(),
    }
}

pub(super) fn cars(tables: &dyn Tables, model: &mut Model) -> Result<(), ImportError> {
    const TABLE: &str = "CarItems";
    let mut seen = HashSet::new();
    rows(tables, model, TABLE, &["Car"], &mut |row, model| {
        let Some(name) = row.name("Car") else {
            return model.warn(WarningKind::RowsUnreadable, Some(TABLE), 1);
        };
        if !seen.insert(name.clone()) {
            return model.warn(WarningKind::RowsTwice, Some(TABLE), 1);
        }
        model.cars.push(new_car(name, true));
    })
}

fn new_car(name: String, listed: bool) -> Car {
    Car {
        key: KeyMaker::new("car").text(&name).finish(),
        name,
        listed,
    }
}

pub(super) fn tracks(tables: &dyn Tables, model: &mut Model) -> Result<(), ImportError> {
    const TABLE: &str = "CourseItems";
    let mut seen = HashSet::new();
    let columns = [
        "Course",
        "CourseTyp",
        "CountOfSlots",
        "XMLData",
        "XMLDeviceList",
    ];
    rows(tables, model, TABLE, &columns, &mut |row, model| {
        let Some(name) = row.name("Course") else {
            return model.warn(WarningKind::RowsUnreadable, Some(TABLE), 1);
        };
        // Results name their track; two of a name cannot be told apart.
        if !seen.insert(name.clone()) {
            return model.warn(WarningKind::RowsTwice, Some(TABLE), 1);
        }
        let mut track = Track {
            kind: row.int("CourseTyp").map(|kind| match kind {
                0 => TrackKind::Analog,
                _ => TrackKind::Digital,
            }),
            lanes: row
                .count("CountOfSlots")
                .filter(|n| (1..=MOST_LANES).contains(n)),
            ..new_track(name, true)
        };
        let mut unreadable = 0;
        for (column, take) in [
            ("XMLData", take_sizes as fn(Node, &mut Track)),
            ("XMLDeviceList", take_wiring),
        ] {
            let text = row.text(column);
            match text.as_deref().map(xml::parse) {
                Some(Some(doc)) => take(doc.root_element(), &mut track),
                Some(None) => unreadable += 1,
                None => unreadable += usize::from(row.is_unreadable(column)),
            }
        }
        model.warn(WarningKind::DetailsUnreadable, Some(TABLE), unreadable);
        model.tracks.push(track);
    })
}

fn new_track(name: String, listed: bool) -> Track {
    Track {
        key: KeyMaker::new("track").text(&name).finish(),
        name,
        listed,
        kind: None,
        lanes: None,
        lap_length_mm: None,
        min_lap_ms: None,
        inputs: Vec::new(),
        outputs: Vec::new(),
        races: 0,
        laps: 0,
    }
}

fn take_sizes(root: Node, track: &mut Track) {
    // In centimetres: only then the average speed the program stored with
    // each lap (in km/h at the scale `Relation`) fits the lap's time.
    let length: Option<u32> = xml::number(root, "Len");
    track.lap_length_mm = length
        .and_then(|cm| cm.checked_mul(10))
        .filter(|&mm| mm > 0);
    track.min_lap_ms = xml::number(root, "SecurityTime").filter(|ms| (1..3_600_000).contains(ms));
}

fn take_wiring(root: Node, track: &mut Track) {
    let is = |node: Node, name| xml::attribute_number::<i64>(node, name).is_some_and(|n| n != 0);
    for node in root.descendants() {
        let Some(number) = xml::attribute_number(node, "Nr") else {
            continue;
        };
        let lane = lane(node, "Slot");
        if node.has_tag_name("Eingang") {
            let uses = [
                (is(node, "StartZiel"), InputUse::StartFinish),
                (is(node, "TankenEinfahrt"), InputUse::PitEntry),
                (is(node, "TankenAusfahrt"), InputUse::PitExit),
                (is(node, "TasterInputs"), InputUse::Other),
            ];
            let mut set = uses
                .into_iter()
                .filter(|(set, _)| *set)
                .map(|(_, use_)| use_);
            track.inputs.push(Input {
                number,
                lane,
                inverted: xml::yes(node, "Invertieren"),
                use_: match (set.next(), set.next()) {
                    (Some(use_), None) => use_,
                    _ => InputUse::Other,
                },
            });
        } else if node.has_tag_name("Ausgang")
            && xml::yes(node, "Aktiv")
            && let Some(code) = xml::attribute_number(node, "dig")
        {
            track.outputs.push(Output {
                number,
                lane,
                inverted: xml::yes(node, "Invertierung"),
                code,
            });
        }
    }
}

/// A lane by its number in an attribute; 0 stands for none.
pub(super) fn lane(node: Node, name: &str) -> Option<u32> {
    xml::attribute_number(node, name).filter(|n| (1..=MOST_LANES).contains(n))
}

/// Adds what results or laps name but the lists do not have.
pub(super) fn add_unlisted<'a>(
    model: &mut Model,
    names: impl Iterator<Item = &'a String>,
    cars: impl Iterator<Item = &'a String>,
    tracks: impl Iterator<Item = &'a String>,
) {
    fn new<'a>(known: Vec<&String>, used: impl Iterator<Item = &'a String>) -> Vec<String> {
        let known: HashSet<&String> = known.into_iter().collect();
        let new: BTreeSet<_> = used.filter(|name| !known.contains(name)).collect();
        new.into_iter().cloned().collect()
    }

    let names = new(model.names.iter().map(|n| &n.name).collect(), names);
    model.warn(WarningKind::NamesNotListed, None, names.len());
    let names = names.into_iter().map(|name| new_name(name, false));
    model.names.extend(names);
    let cars = new(model.cars.iter().map(|c| &c.name).collect(), cars);
    let cars = cars.into_iter().map(|car| new_car(car, false));
    model.cars.extend(cars);
    let tracks = new(model.tracks.iter().map(|t| &t.name).collect(), tracks);
    let tracks = tracks.into_iter().map(|track| new_track(track, false));
    model.tracks.extend(tracks);
}

pub(super) fn not_taken(model: &mut Model, what: NotTakenKind, count: u32) {
    if count > 0 {
        model.not_taken.push(NotTaken { what, count });
    }
}

/// Templates, points tables and race series.
pub(super) fn objects(tables: &dyn Tables, model: &mut Model) -> Result<(), ImportError> {
    const TABLE: &str = "Objects";
    const TEMPLATE: i64 = 2;
    const POINTS: i64 = 4;
    const SERIES: i64 = 5;
    const FUEL: i64 = 7;
    let (mut fuel, mut settings) = (0, 0);
    let mut groups: BTreeMap<String, Vec<Day>> = BTreeMap::new();
    let columns = ["Typ", "Name", "XMLData"];
    rows(tables, model, TABLE, &columns, &mut |row, model| {
        let kind = match row.int("Typ") {
            Some(kind @ (TEMPLATE | POINTS | SERIES)) => kind,
            Some(FUEL) => return fuel += 1,
            _ => return settings += 1,
        };
        let text = row.text("XMLData").unwrap_or_default();
        let name = row.name("Name").unwrap_or_default();
        let Some(doc) = xml::parse(&text) else {
            return model.warn(WarningKind::RowsUnreadable, Some(TABLE), 1);
        };
        let root = doc.root_element();
        match kind {
            TEMPLATE => {
                let (template, unclear) = template(name, root);
                model.warn(WarningKind::DetailsUnreadable, Some(TABLE), unclear);
                model.templates.push(template);
            }
            POINTS => match points(root) {
                Some((points, unclear)) => {
                    model.warn(WarningKind::DetailsUnreadable, Some(TABLE), unclear);
                    model.points_tables.push(PointsTable {
                        key: points_key(&name, &points),
                        name,
                        points,
                    });
                }
                None => model.warn(WarningKind::RowsUnreadable, Some(TABLE), 1),
            },
            _ => {
                let (days, unreadable) = series::days(&name, root);
                model.warn(WarningKind::DetailsUnreadable, Some(TABLE), unreadable);
                groups.entry(name).or_default().extend(days);
            }
        }
    })?;
    not_taken(model, NotTakenKind::FuelProfiles, fuel);
    not_taken(model, NotTakenKind::Settings, settings);
    let mut twice = settle(
        &mut model.templates,
        |t| KeyMaker::new("template").text(&t.name).finish(),
        |t| t.content.clone(),
        |t, key| t.key = key,
    );
    // Tables of one name with other points are others.
    let mut seen = HashSet::new();
    let before = model.points_tables.len();
    model
        .points_tables
        .retain(|table| seen.insert(table.key.clone()));
    twice += before - model.points_tables.len();
    for (name, mut days) in groups {
        twice += series::settle_days(&name, &mut days);
        model.groups.push(Group {
            key: KeyMaker::new("group").text(&name).finish(),
            name,
            days,
        });
    }
    model.warn(WarningKind::RowsTwice, Some(TABLE), twice);
    Ok(())
}

/// A template, and how much of it is not clear.
fn template(name: String, root: Node) -> (Template, usize) {
    let mut unclear = 0;
    let mut lanes: Vec<u32> = xml::children(root, "AktiveSlots")
        .flat_map(|node| node.attributes())
        .filter_map(|a| a.value().trim().parse().ok())
        .filter(|lane| (1..=MOST_LANES).contains(lane))
        .collect();
    lanes.sort_unstable();
    lanes.dedup();
    let mut drivers: Vec<(u32, String)> = xml::children(root, "Fahrer")
        .flat_map(|node| node.attributes())
        .filter_map(|a| {
            Some((
                a.name().strip_prefix('F')?.parse().ok()?,
                clean_name(a.value()),
            ))
        })
        .filter(|(_, name)| !name.is_empty())
        .collect();
    drivers.sort_unstable();
    let (end, part_laps) = match xml::children(root, "Rennen").next() {
        Some(node) => heat_end(node),
        None => (HeatEnd::default(), false),
    };
    unclear += usize::from(end == HeatEnd::default());
    // 0 is none; 2 a number of laps each. Others the exports never showed.
    let qualifying = match xml::number::<u32>(root, "QualiModus") {
        None | Some(0) => None,
        Some(2) => xml::number(root, "QualiRunden")
            .filter(|laps| *laps > 0)
            .map(|laps| Qualifying {
                laps,
                lane: xml::text(root, "QualiAufEinerSpur")
                    .is_some_and(|one| one.eq_ignore_ascii_case("true"))
                    .then(|| xml::number(root, "QualiSpur"))
                    .flatten()
                    .filter(|lane| (1..=MOST_LANES).contains(lane)),
            }),
        Some(_) => {
            unclear += 1;
            None
        }
    };
    let points = points(root).map(|(points, unclear_points)| {
        unclear += unclear_points;
        points
    });
    let mut template = Template {
        key: KeyMaker::new("").finish(),
        content: KeyMaker::new("").finish(),
        name,
        track: xml::text(root, "RennbahnName").map(clean_name),
        lanes,
        end,
        part_laps,
        qualifying,
        points,
        drivers: drivers.into_iter().map(|(_, name)| name).collect(),
    };
    template.content = content(&template);
    (template, unclear)
}

fn content(template: &Template) -> Key {
    let mut key = KeyMaker::new("template content")
        .text(&template.name)
        .text(template.track.as_deref().unwrap_or_default())
        .maybe(template.end.laps)
        .maybe(template.end.time_ms)
        .number(template.part_laps)
        .maybe(template.qualifying.map(|q| q.laps))
        .maybe(template.qualifying.and_then(|q| q.lane));
    for lane in &template.lanes {
        key = key.text("lane").number(*lane);
    }
    for driver in &template.drivers {
        key = key.text("driver").text(driver);
    }
    if let Some(points) = &template.points {
        key = key.key(&points_key("", points));
    }
    key.finish()
}

/// When a heat ends: one of two sets of fields, by which is chosen. In the
/// second the part of the last lap counts.
fn heat_end(node: Node) -> (HeatEnd, bool) {
    let yes = |name: &str| xml::yes(node, name);
    let time = |value: &str, in_seconds: &str| {
        let unit = if yes(in_seconds) { 1000 } else { 60_000 };
        xml::attribute_number::<u32>(node, value)
            .and_then(|n| n.checked_mul(unit))
            .filter(|&ms| ms > 0)
    };
    if yes("rbRennenTeilStrecke") {
        let end = HeatEnd {
            laps: None,
            time_ms: time(
                "TeilStreckeAuswertungedRennZeit",
                "TeilStreckeAuswertungrbZeitSek",
            ),
        };
        (end, true)
    } else {
        let laps = xml::attribute_number(node, "ZeitAuswertungedRennRunden");
        let end = HeatEnd {
            laps: laps.filter(|&laps| laps > 0),
            time_ms: time("ZeitAuswertungedRennZeit", "ZeitAuswertungrbZeitSek"),
        };
        (end, false)
    }
}

/// The points table right below `root`, if there is one, and how much of it
/// is not clear.
fn points(root: Node) -> Option<(Points, usize)> {
    let table = xml::children(root, "PunkteTabelle").next()?;
    let mut places = BTreeMap::new();
    for node in xml::children(table, "Platz") {
        let place: u32 = node.text()?.trim().parse().ok()?;
        places.insert(place, xml::attribute_number(node, "Punkte")?);
    }
    // Every place from the first on, or the table is not one.
    let whole = places.keys().zip(1..).all(|(place, n)| *place == n);
    if places.is_empty() || !whole {
        return None;
    }
    let other_way = xml::number::<i64>(table, "Punkteberechnung").is_some_and(|n| n != 0);
    let points = Points {
        places: places.into_values().collect(),
        fastest_lap: xml::number(table, "ZpSchnellsteRunde").unwrap_or(0),
        pole: xml::number(table, "ZpPoleQuali").unwrap_or(0),
    };
    Some((points, usize::from(other_way)))
}

fn points_key(name: &str, points: &Points) -> Key {
    let mut key = KeyMaker::new("points table")
        .text(name)
        .number(points.fastest_lap)
        .number(points.pole);
    for points in &points.places {
        key = key.number(*points);
    }
    key.finish()
}
