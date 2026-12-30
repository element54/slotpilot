//! What `package.json` says, checked: every text by the limits of where it
//! goes, every date, every UUID one of its own, every file it names. A UUID
//! may name what the package does not have; whoever takes it over goes by
//! what is known there.

use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use super::{
    CarContent, DayContent, DrivenDay, DriverContent, Item, PackageEntrant, PackageTrack,
    PlanSection, ResultContent, SeriesContent, SeriesPackage, TeamContent, race_profile_file,
    result_file,
};
use crate::birth_date::BirthDate;
use crate::cars::CarInput;
use crate::evening::{MAX_EVENING_NAME_CHARS, MAX_EVENING_SECTIONS};
use crate::profile::{MAX_LANES, color};
use crate::record::{required_name, short_name};
use crate::result_track::{MAX_RESULT_LANE_NAME_CHARS, ResultLane};
use crate::run_names::checked_run_name;
use crate::series::{SeriesInput, entrant_fits, valid_date};
use crate::uuids::Uuid;

/// The longest name of a driver, car, team, track or profile, and of what
/// else has no limit of its own: far longer than any is.
const MAX_TEXT_CHARS: usize = 1_000;
/// The longest id of a run; one made here has 32 characters.
const MAX_RUN_CHARS: usize = 100;
/// The most UUIDs other installations know one item by.
const MAX_FURTHER_UUIDS: usize = 1_000;
/// The most drivers of a team, and entrants of a day or a series.
const MAX_LIST: usize = 1_000;

/// What is wrong, in English and without a name of anybody.
type Checked = Result<(), &'static str>;

fn ensure(holds: bool, what: &'static str) -> Checked {
    if holds { Ok(()) } else { Err(what) }
}

/// Whether `text` is a time as `2026-12-24T18:00:00Z`.
fn is_utc(text: &str) -> bool {
    let bytes = text.as_bytes();
    let shape = |(index, byte): (usize, &u8)| match index {
        4 | 7 => *byte == b'-',
        10 => *byte == b'T',
        13 | 16 => *byte == b':',
        19 => *byte == b'Z',
        _ => byte.is_ascii_digit(),
    };
    bytes.len() == 20
        && bytes.iter().enumerate().all(shape)
        && valid_date(&text[..10])
        && &text[11..13] < "24"
        && &text[14..16] < "60"
        && &text[17..19] < "61"
}

fn is_text(text: &str) -> bool {
    text.chars().count() <= MAX_TEXT_CHARS
}

fn is_run(run: &str) -> bool {
    let shown = |c: char| c.is_ascii_graphic();
    (1..=MAX_RUN_CHARS).contains(&run.len()) && run.chars().all(shown)
}

/// Every file `package` names, with what it says of its bytes: a hash for
/// those that have one.
pub(super) type Files = HashMap<String, Option<String>>;

/// Checks `package` and answers the files it names.
pub(super) fn check(package: &SeriesPackage) -> Result<Files, &'static str> {
    ensure(is_text(&package.app_version), "its version")?;
    ensure(is_utc(&package.created_at), "when it was written")?;
    let mut uuids = Uuids::default();
    uuids.item(&package.series)?;
    check_series(&package.series.content)?;
    uuids.items(&package.days)?;
    for day in &package.days {
        check_day(&day.content)?;
    }
    uuids.items(&package.drivers)?;
    uuids.items(&package.cars)?;
    uuids.items(&package.teams)?;
    uuids.items(&package.results)?;

    let mut files = Files::new();
    for driver in &package.drivers {
        check_driver(&driver.content)?;
        named(&mut files, "photos", driver.content.photo.as_deref())?;
        named(&mut files, "melodies", driver.content.melody.as_deref())?;
    }
    for car in &package.cars {
        check_car(&car.content)?;
        named(&mut files, "photos", car.content.photo.as_deref())?;
    }
    for team in &package.teams {
        check_team(&team.content)?;
        named(&mut files, "melodies", team.content.melody.as_deref())?;
    }
    for result in &package.results {
        check_result(&result.content)?;
        let hash = result.content.sha256.clone();
        files.insert(result_file(result.uuid), Some(hash));
    }
    let mut tracks = HashSet::new();
    for track in &package.tracks {
        ensure(tracks.insert(track.uuid), "a track twice")?;
        check_track(track)?;
        if let Some(logo) = &track.logo {
            let of_track = logo.strip_prefix("track-logos/");
            let of_track = of_track.and_then(|name| name.split_once('.'));
            ensure(
                of_track.is_some_and(|(uuid, _)| uuid == track.uuid.to_string()),
                "the logo of a track",
            )?;
            files.insert(logo.clone(), None);
        }
    }
    let mut profiles = HashSet::new();
    for profile in &package.race_profiles {
        ensure(profiles.insert(profile.uuid), "a race profile twice")?;
        ensure(is_text(&profile.name), "the name of a race profile")?;
        files.insert(race_profile_file(profile.uuid), None);
    }
    Ok(files)
}

/// Notes `file` of `folder`, which is called by the hash of its bytes.
fn named(files: &mut Files, folder: &str, file: Option<&str>) -> Checked {
    let Some(file) = file else { return Ok(()) };
    let hash = file
        .strip_prefix(folder)
        .and_then(|file| file.strip_prefix('/'))
        .and_then(|file| file.split_once('.'))
        .map(|(hash, _)| hash)
        .filter(|hash| is_hash(hash));
    let hash = hash.ok_or("the name of a photo or melody")?;
    files.insert(file.to_owned(), Some(hash.to_owned()));
    Ok(())
}

fn is_hash(text: &str) -> bool {
    text.len() == 64
        && (text.bytes()).all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// The UUIDs of all items, each of one only.
#[derive(Default)]
struct Uuids(HashSet<Uuid>);

impl Uuids {
    fn items<T>(&mut self, items: &[Item<T>]) -> Checked {
        items.iter().try_for_each(|item| self.item(item))
    }

    fn item<T>(&mut self, item: &Item<T>) -> Checked {
        ensure(
            item.further_uuids.len() <= MAX_FURTHER_UUIDS,
            "the UUIDs of something",
        )?;
        for uuid in std::iter::once(&item.uuid).chain(&item.further_uuids) {
            ensure(self.0.insert(*uuid), "a UUID twice")?;
        }
        ensure(
            item.versions.latest().is_some(),
            "the versions of something",
        )?;
        let changed_at = item.changed_at.as_deref();
        ensure(
            changed_at.is_none_or(is_utc),
            "when something was changed last",
        )
    }
}

fn check_series(series: &SeriesContent) -> Checked {
    let input = SeriesInput {
        name: series.name.clone(),
        kind: series.kind,
        scheme: series.scheme.clone(),
        drop_results: series.drop_results,
        tie_break: series.tie_break,
    };
    ensure(input.checked().is_ok(), "the series")?;
    ensure(
        (series.entrants.iter()).all(|entrant| {
            let several = !entrant.co_drivers.is_empty();
            entrant_fits(series.kind, entrant.team.is_some(), several)
        }),
        "who enters the series",
    )?;
    check_entrants(&series.entrants)?;
    ensure(
        series.plan.len() <= MAX_EVENING_SECTIONS,
        "the plan of the series",
    )
}

/// Nobody enters twice.
fn check_entrants(entrants: &[PackageEntrant]) -> Checked {
    let mut drivers = HashSet::new();
    let mut teams = HashSet::new();
    let once = entrants.iter().all(|entrant| {
        let mut crew = std::iter::once(&entrant.driver).chain(&entrant.co_drivers);
        crew.all(|driver| drivers.insert(*driver))
            && entrant.team.is_none_or(|team| teams.insert(team))
    });
    ensure(once && drivers.len() <= MAX_LIST, "who enters")
}

fn check_day(day: &DayContent) -> Checked {
    let name = &day.name;
    ensure(
        name.chars().count() <= MAX_EVENING_NAME_CHARS && !name.chars().any(char::is_control),
        "the name of a race day",
    )?;
    let date = day.date.as_deref();
    ensure(date.is_none_or(valid_date), "the date of a race day")?;
    check_entrants(day.entrants.as_deref().unwrap_or_default())?;
    let sections = |plan: &Vec<PlanSection>| plan.len() <= MAX_EVENING_SECTIONS;
    ensure(
        day.plan.as_ref().is_none_or(sections),
        "the plan of a race day",
    )?;
    day.driven.as_ref().map_or(Ok(()), check_driven)
}

fn check_driven(driven: &DrivenDay) -> Checked {
    ensure(
        is_utc(&driven.started_at) && is_utc(&driven.finished_at),
        "when a race day was driven",
    )?;
    let runs = driven.sections.iter().filter_map(|s| s.run.as_ref());
    let counted = driven.counted.iter();
    let counted = counted.flat_map(|counted| counted.race.iter().chain(&counted.qualifying));
    ensure(
        (1..=MAX_EVENING_SECTIONS).contains(&driven.sections.len())
            && (driven.sections.iter()).all(|section| is_text(&section.profile_name))
            && runs.chain(counted).all(|run| is_run(run)),
        "the sections of a race day",
    )
}

fn check_driver(driver: &DriverContent) -> Checked {
    let texts = [&driver.last_name, &driver.spoken_name];
    ensure(
        required_name(&driver.first_name).is_ok()
            && is_text(&driver.first_name)
            && texts.into_iter().flatten().all(|text| is_text(text))
            && short_name(&driver.short_name).is_ok(),
        "the name of a driver",
    )?;
    let date = driver.birth_date.as_deref();
    ensure(
        date.is_none_or(|date| BirthDate::parse(date, SystemTime::now()).is_some()),
        "the birth date of a driver",
    )
}

/// The input that makes the car.
pub(super) fn car_input(car: &CarContent) -> CarInput {
    CarInput {
        name: car.name.clone(),
        maker: car.maker.clone(),
        model: car.model.clone(),
        scale: car.scale,
        class: car.class.clone(),
    }
}

fn check_car(car: &CarContent) -> Checked {
    let texts = [&car.maker, &car.model, &car.class];
    let fits = car_input(car).checked().is_ok()
        && is_text(&car.name)
        && texts.into_iter().flatten().all(|text| is_text(text));
    ensure(fits, "a car")
}

fn check_team(team: &TeamContent) -> Checked {
    let mut members = HashSet::new();
    ensure(
        required_name(&team.name).is_ok()
            && is_text(&team.name)
            && team.spoken_name.as_deref().is_none_or(is_text)
            && short_name(&team.short_name).is_ok()
            && team.members.len() <= MAX_LIST
            && team.members.iter().all(|driver| members.insert(driver)),
        "a team",
    )
}

fn check_result(result: &ResultContent) -> Checked {
    let name = result.name.as_deref();
    let certificate = result.certificate.as_ref();
    ensure(
        is_run(&result.run)
            && checked_run_name(name).is_ok_and(|checked| checked.as_deref() == name)
            && certificate.is_none_or(|texts| texts.fits())
            && is_hash(&result.sha256),
        "a result",
    )
}

fn check_track(track: &PackageTrack) -> Checked {
    let lane = |lane: &ResultLane| {
        let name = lane.name.as_deref().unwrap_or_default();
        color(&lane.color).is_some()
            && name.chars().count() <= MAX_RESULT_LANE_NAME_CHARS
            && lane.length_cm != Some(0)
    };
    ensure(
        is_text(&track.name)
            && track.as_of.as_deref().is_none_or(is_utc)
            && track.lanes.len() <= MAX_LANES
            && track.lanes.iter().all(lane),
        "a track",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_in_one_form_only() {
        assert!(is_utc("2026-12-24T18:00:00Z"));
        for other in [
            "2026-12-24 18:00:00Z",
            "2026-12-24T18:00:00.5Z",
            "2026-13-24T18:00:00Z",
            "2026-12-24T24:00:00Z",
            "2026-12-24T18:00:00",
            "2026-12-24T18:00:0éZ",
            "",
        ] {
            assert!(!is_utc(other), "{other}");
        }
    }

    #[test]
    fn a_file_is_called_by_the_hash_of_its_bytes() {
        let hash = "a".repeat(64);
        let mut files = Files::new();
        let mut note = |file: &str| named(&mut files, "photos", Some(file)).is_ok();
        assert!(note(&format!("photos/{hash}.jpg")));
        for other in [
            format!("photos/{hash}"),
            format!("melodies/{hash}.jpg"),
            format!("photos/../{hash}.jpg"),
            format!("photos/{}.jpg", "A".repeat(64)),
            "photos/x.jpg".to_owned(),
        ] {
            assert!(!note(&other), "{other}");
        }
        assert_eq!(files.len(), 1);
    }
}
