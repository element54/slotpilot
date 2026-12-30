use std::collections::BTreeMap;
use std::fs;
use std::io::Write;

use serde_json::json;
use tempfile::NamedTempFile;

use super::*;
use crate::evening::SectionKind;
use crate::evening_plan::EveningInput;
use crate::overall::{OverallAfter, fits};
use crate::result_corrections::ResultCorrectionKind;
use crate::results::{PenaltyTarget, ResultKind, ResultPenaltyKind};
use crate::series::SeriesKind;
use crate::series_package::answers::{
    ItemStatus, KeptReason, PackageField, PackageItemKind, PackageNoteKind, PreviewItem, Side,
};
use crate::series_package::read::tests::{every_path, is_result, zip_of};
use crate::series_package::write::PackageStamp;
use crate::series_package::write::tests::{Club, NOW, Package, Season, heat, photo, result};
use crate::series_table::Table;
use crate::uuids::{new_uuid, parse_uuid};

/// Another installation: its ids are others, and so are the UUIDs of its
/// profiles, which have the same names and contents.
fn other_club() -> Club {
    let club = Club::new();
    for number in 0..7 {
        let driver = club.driver(&format!("Local{number}"));
        let car = club.car(&format!("Local car {number}"));
        if number == 3 {
            let photos = Photos::new(club.folder.path());
            photos.put(driver, &photo("somebody here")).unwrap();
            photos.cars().put(car, &photo("a car here")).unwrap();
        }
    }
    for table in ["evenings", "series", "series_rounds", "results"] {
        let sql = "UPDATE sqlite_sequence SET seq = seq + 20 WHERE name = ?1";
        club.db.conn().execute(sql, [table]).unwrap();
    }
    club
}

struct Upload {
    _file: NamedTempFile,
    read: ReadPackage,
}

fn upload(package: &Package) -> Upload {
    let mut file = NamedTempFile::new().unwrap();
    file.write_all(&zip_of(&package.files)).unwrap();
    let read = ReadPackage::open(file.path(), &is_result).unwrap();
    Upload { _file: file, read }
}

impl Club {
    fn preview(&self, package: &Package, choices: &PackageChoices) -> PackagePreview {
        self.preview_of(&upload(package).read, choices)
    }

    fn preview_of(&self, read: &ReadPackage, choices: &PackageChoices) -> PackagePreview {
        let before = dump(self);
        let preview = self.db.preview_package(&self.files, read, choices);
        assert_eq!(dump(self), before, "a preview changes nothing");
        preview.unwrap()
    }

    fn take(&self, package: &Package) -> SeriesId {
        self.take_with(package, &PackageChoices::default())
    }

    fn take_with(&self, package: &Package, choices: &PackageChoices) -> SeriesId {
        let upload = upload(package);
        let state = self.preview_of(&upload.read, choices).state;
        let done = self
            .db
            .take_over_package(&self.files, &upload.read, choices, &state)
            .unwrap();
        let folder = fs::read_dir(self.folder.path()).unwrap();
        let hidden = folder.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let hidden: Vec<_> = hidden.filter(|name| name.starts_with('.')).collect();
        assert_eq!(hidden, Vec::<String>::new());
        SeriesId(done.series.id)
    }

    fn table(&self, series: SeriesId) -> Vec<(usize, String, i64)> {
        let series = self.db.series(series).unwrap().unwrap();
        let table: Table = self.db.table_of(&series).unwrap();
        let rows = table.rows.into_iter();
        rows.map(|row| (row.place, row.competitor.name, i64::from(row.total)))
            .collect()
    }

    fn days(&self, series: SeriesId) -> Vec<EveningId> {
        let series = self.db.series(series).unwrap().unwrap();
        let rounds = series.rounds.iter();
        rounds.map(|r| EveningId(r.evening.unwrap())).collect()
    }

    /// Drives day `id` with a race of `drivers`, of whom the first wins.
    fn race(&self, id: EveningId, run: &str, drivers: &[DriverId]) {
        let drivers: Vec<_> = drivers.iter().map(|driver| (*driver, None)).collect();
        let race = result(ResultKind::Race, &drivers);
        self.db.save_result(run, &race).unwrap();
        self.drive(id, &[(SectionKind::Race, "file-of-race", run)]);
    }

    fn named(&self, first: &str) -> DriverId {
        let drivers = self.db.drivers().unwrap();
        let mut named = drivers.iter().filter(|driver| driver.name.first == first);
        let found = named.next().unwrap_or_else(|| panic!("no {first}")).id;
        assert_eq!(named.next(), None, "{first} is here twice");
        found
    }
}

/// Everything in the tables of `club` and every file of its data folder
/// besides.
fn dump(club: &Club) -> BTreeMap<String, Vec<u8>> {
    let mut all = BTreeMap::new();
    let conn = club.db.conn();
    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for table in tables {
        let mut statement = conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let columns = statement.column_count();
        let rows: Vec<String> = statement
            .query_map([], |row| {
                let values = (0..columns).map(|index| row.get::<_, rusqlite::types::Value>(index));
                Ok(format!("{:?}", values.collect::<Result<Vec<_>, _>>()?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        all.insert(format!("table {table}"), rows.join("\n").into_bytes());
    }
    let mut folders = vec![club.folder.path().to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.display().to_string();
            if path.is_dir() {
                folders.push(path);
            } else if !name.contains(crate::db::FILE_NAME) {
                all.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    all
}

fn at(created_at: &str) -> PackageStamp<'_> {
    PackageStamp { created_at, ..NOW }
}

/// Each item of `preview` that is not unchanged.
fn changed(preview: &PackagePreview) -> Vec<(String, ItemStatus)> {
    let people = [&preview.drivers, &preview.cars, &preview.teams];
    let days = [&preview.days, &preview.results, &preview.race_profiles];
    std::iter::once(&preview.series)
        .chain(days.into_iter().chain(people).flatten())
        .filter(|item| item.status != ItemStatus::Unchanged)
        .map(|item| (item.name.clone(), item.status))
        .collect()
}

#[test]
fn a_new_series_comes_to_another_installation_as_it_is() {
    let season = Season::new();
    let package = season.write();
    let there = other_club();
    let preview = there.preview(&package, &PackageChoices::default());
    assert_eq!(preview.series.status, ItemStatus::New);
    let count = |kind| preview.counts[&kind];
    assert_eq!(count(PackageItemKind::Days).new, 4);
    assert_eq!(
        count(PackageItemKind::Results).new,
        package.says.results.len()
    );
    assert_eq!(count(PackageItemKind::Drivers).new, 3);
    assert_eq!(count(PackageItemKind::RaceProfiles).unchanged, 2);
    assert!(preview.drivers.iter().all(|driver| driver.required));

    let series = there.take(&package);
    assert_eq!(there.table(series), season.club.table(season.series));
    let driven = there.db.evening(there.days(series)[0]).unwrap().unwrap();
    assert_eq!(driven.day.track, None);
    assert_eq!(driven.day.foreign_track.unwrap().name, "Club track");
    assert!(driven.finished_at.is_some());
    assert_eq!(driven.day.entrants.len(), 2);

    // The results are of another installation, and name who is here.
    let runs = there.db.run_results("race-run").unwrap();
    assert_eq!(runs.len(), 3);
    let anna = there.named("Anna");
    for saved in &runs {
        assert!(saved.imported);
        let driver = saved.result.entries[0].driver.as_ref().unwrap();
        assert_eq!(driver.id, anna.0);
        assert_eq!(saved.name.as_deref(), Some("The final"));
    }
    // So do the photos and the logo.
    let photos = Photos::new(there.folder.path());
    assert_eq!(photos.read(anna).unwrap(), Some(photo("face")));
    let melodies = Melodies::new(there.folder.path());
    assert!(melodies.read(anna).unwrap().is_some());
    let logos = photos.foreign_tracks();
    let logo = crate::foreign_tracks::ForeignTrackLogo(season.there);
    assert_eq!(logos.read(logo).unwrap(), Some(photo("their logo")));

    // Written again it is the same, but for the race profile, which is one
    // of here.
    let again = there.write_at(series, NOW).unwrap();
    for (mine, theirs) in again.says.days.iter().zip(&package.says.days) {
        assert_eq!(mine.uuid, theirs.uuid);
        assert_eq!(mine.versions, theirs.versions);
        assert_eq!(mine.changed_at, theirs.changed_at);
    }
    assert_eq!(again.says.drivers, package.says.drivers);
    assert_eq!(again.says.cars, package.says.cars);
    assert_eq!(again.says.results, package.says.results);
    assert_eq!(again.says.tracks, package.says.tracks);
    // Neither side has anything to do with what the other has.
    let nothing = Vec::<(String, ItemStatus)>::new();
    let choices = PackageChoices::default();
    assert_eq!(changed(&there.preview(&package, &choices)), nothing);
    assert_eq!(changed(&season.club.preview(&again, &choices)), nothing);
    let before = there.table(series);
    assert_eq!(there.take(&package), series);
    assert_eq!(there.table(series), before);
}

fn none() -> PackageChoices {
    PackageChoices::default()
}

fn item<'a>(items: &'a [PreviewItem], name: &str) -> &'a PreviewItem {
    let mut found = items.iter().filter(|item| item.name == name);
    let item = found.next().unwrap_or_else(|| panic!("no {name}"));
    assert_eq!(found.next(), None, "{name} is there twice");
    item
}

fn fields(item: &PreviewItem) -> Vec<PackageField> {
    item.differences.iter().map(|other| other.field).collect()
}

#[test]
fn a_day_driven_elsewhere_comes_back_and_on_to_a_third_club() {
    let season = Season::new();
    let (home, away, third) = (&season.club, other_club(), other_club());
    let series = away.take(&season.write());
    third.take(&season.write());
    let own_results = |club: &Club| {
        let conn = club.db.conn();
        let mut statement = conn
            .prepare("SELECT document FROM results WHERE NOT imported ORDER BY id")
            .unwrap();
        let documents = statement.query_map([], |row| row.get::<_, String>(0));
        documents.unwrap().collect::<Result<Vec<_>, _>>().unwrap()
    };
    let before = own_results(home);

    // Somebody new wins there.
    let carla = away.driver("Carla");
    let open = away.days(series)[2];
    away.race(open, "away-run", &[carla, away.named("Anna")]);
    let package = away.write_at(series, at("2026-12-31T10:00:00Z")).unwrap();

    let preview = home.preview(&package, &none());
    let expected = [
        (String::new(), ItemStatus::Updated),
        ("Race".to_owned(), ItemStatus::New),
        ("Carla".to_owned(), ItemStatus::New),
    ];
    let mut got = changed(&preview);
    got[1].0 = "Race".to_owned();
    assert_eq!(got, expected);
    let day = &preview.days[2];
    assert!(day.taken && day.driven == Some(true));
    assert!(fields(day).contains(&PackageField::Driven));
    assert!(item(&preview.drivers, "Carla").required);

    assert_eq!(home.take(&package), season.series);
    assert_eq!(home.table(season.series), away.table(series));
    assert_eq!(home.db.series_runs(season.series).unwrap().len(), 4);
    assert_eq!(own_results(home), before, "what was driven here stays");
    let day = home.db.evening(season.days[2]).unwrap().unwrap();
    assert_eq!(day.status(), crate::evening::EveningStatus::Done);
    assert_eq!(day.day.track, None);
    assert!(day.day.foreign_track.is_some());
    assert_eq!(home.db.drivers().unwrap().len(), 5);

    // From the first on to the third, which never met the second.
    let on = home.write_at(season.series, at("2027-01-01T10:00:00Z"));
    let theirs = third.take(&on.unwrap());
    assert_eq!(third.table(theirs), away.table(series));
    let on = third.write_at(theirs, at("2027-01-02T10:00:00Z")).unwrap();
    assert_eq!(changed(&away.preview(&on, &none())), []);
}

#[test]
fn a_driver_here_already_is_the_one_of_the_package() {
    let season = Season::new();
    let (home, away) = (&season.club, other_club());
    let anna = away.driver("Anna");
    let photos = Photos::new(away.folder.path());
    let gustav = away.driver("Gustav");
    photos.put(gustav, &photo("another picture")).unwrap();
    let package = season.write();
    let preview = away.preview(&package, &none());
    // One says what the other leaves open.
    let shown = item(&preview.drivers, "Anna");
    assert_eq!(shown.status, ItemStatus::Updated);
    assert_eq!(shown.id, Some(anna.0));
    assert!(fields(shown).contains(&PackageField::BirthDate));
    // A guest there, a regular driver here, with a photo.
    let shown = item(&preview.drivers, "Gustav");
    assert_eq!(shown.status, ItemStatus::Kept);

    let series = away.take(&package);
    assert_eq!(away.named("Anna"), anna);
    let driver = away.db.driver(anna).unwrap().unwrap();
    assert!(driver.birth_date.is_some());
    assert_eq!(photos.read(anna).unwrap(), Some(photo("face")));
    assert_eq!(photos.read(gustav).unwrap(), Some(photo("another picture")));
    assert!(!away.db.driver(gustav).unwrap().unwrap().guest);
    let further = away.db.further_uuids(anna).unwrap();
    assert_eq!(further, [season.uuid(season.anna)]);

    // At home they are known by both UUIDs from now on, and nobody asks.
    let back = away.write_at(series, at("2026-12-31T10:00:00Z")).unwrap();
    let content = home.db.package_content(&upload(&back).read).unwrap();
    assert!(content.drivers.is_empty() && content.cars.is_empty());
    let preview = home.preview(&back, &none());
    let status = item(&preview.drivers, "Gustav").status;
    assert_eq!(status, ItemStatus::Updated);
    home.take(&back);
    let further = home.db.further_uuids(season.anna).unwrap();
    assert_eq!(further, [away.db.uuid(anna).unwrap().unwrap()]);
    let photos = Photos::new(home.folder.path());
    let theirs = photos.read(season.guest).unwrap();
    assert_eq!(theirs, Some(photo("another picture")));
    let again = home.write_at(season.series, at("2027-01-01T10:00:00Z"));
    assert_eq!(changed(&away.preview(&again.unwrap(), &none())), []);
}

#[test]
fn whoever_is_chosen_takes_the_uuids_along() {
    let season = Season::new();
    let away = other_club();
    let (one, other) = (away.driver("Anna"), away.driver("Anna"));
    let package = season.write();
    let uuid = season.uuid(season.anna);
    let failed = away
        .db
        .preview_package(&away.files, &upload(&package).read, &none());
    assert!(matches!(failed, Err(TakeOverError::Choice(error)) if error.uuid == uuid));
    let mut choices = none();
    choices.drivers.insert(uuid, Some(other.0));
    away.take_with(&package, &choices);
    assert_eq!(away.db.item_of_uuid(uuid).unwrap(), Some(other));

    // Taken back and chosen anew, as a new one.
    away.db.disconnect(other).unwrap();
    choices.drivers.insert(uuid, None);
    let series = away.take_with(&package, &choices);
    let new = away.db.item_of_uuid::<DriverId>(uuid).unwrap().unwrap();
    assert!(new != one && new != other);
    assert_eq!(away.db.uuid(new).unwrap(), Some(uuid));
    assert_eq!(away.table(series), season.club.table(season.series));
}

/// Asserts that `package` asks at `club` about one driver alone, who may be
/// `driver`, and gives the UUID of that one there.
fn asks_about(club: &Club, package: &Package, driver: DriverId) -> Uuid {
    let read = &upload(package).read;
    let content = club.db.package_content(read).unwrap();
    assert!(content.cars.is_empty() && content.teams.is_empty());
    let [asked] = content.drivers.as_slice() else {
        panic!("{:?}", content.drivers);
    };
    assert!(asked.open && asked.suggested.is_none());
    let may_be: Vec<_> = asked
        .candidates
        .iter()
        .map(|one| (one.id, one.known))
        .collect();
    assert_eq!(may_be, [(driver.0, true)]);
    let failed = club.db.preview_package(&club.files, read, &none());
    assert!(matches!(failed, Err(TakeOverError::Choice(error)) if error.uuid == asked.uuid));
    asked.uuid
}

fn asks_nobody(club: &Club, package: &Package) -> bool {
    let content = club.db.package_content(&upload(package).read).unwrap();
    content.drivers.is_empty() && content.cars.is_empty() && content.teams.is_empty()
}

/// Who won the race of `run`.
fn winner(club: &Club, run: &str) -> i64 {
    let saved = club.db.run_results(run).unwrap().pop().unwrap();
    saved.result.entries[0].driver.as_ref().unwrap().id
}

/// The Anna of the second club was taken for the one of the first, which
/// has learned of it over a third one: their package names her by both
/// UUIDs.
#[test]
fn a_match_taken_back_is_asked_about_again_whoever_learned_of_it() {
    let season = Season::new();
    let (first, second, third) = (&season.club, other_club(), other_club());
    let anna = second.driver("Anna");
    let series = second.take(&season.write());
    let own = second.db.uuid(anna).unwrap().unwrap();
    let theirs = season.uuid(season.anna);
    let there = third.take(&second.write_at(series, at("2026-12-31T10:00:00Z")).unwrap());
    first.take(&third.write_at(there, at("2026-12-31T11:00:00Z")).unwrap());
    assert_eq!(first.db.further_uuids(season.anna).unwrap(), [own]);
    let package = first
        .write_at(season.series, at("2026-12-31T12:00:00Z"))
        .unwrap();
    assert!(asks_nobody(&second, &package));

    // The same after all: as it was.
    second.db.disconnect(anna).unwrap();
    assert!(!second.db.is_connected(anna).unwrap());
    let before = second.table(series);
    let asked = asks_about(&second, &package, anna);
    assert_eq!(asked, theirs);
    let mut choices = none();
    choices.drivers.insert(asked, Some(anna.0));
    assert_eq!(changed(&second.preview(&package, &choices)), []);
    second.take_with(&package, &choices);
    assert_eq!(second.db.further_uuids(anna).unwrap(), [theirs]);
    assert_eq!(second.table(series), before);
    assert!(asks_nobody(&second, &package));

    // Another one: she drives there from now on, and what the package names
    // is her, though it has the UUID of the one here as well.
    second.db.disconnect(anna).unwrap();
    first.race(season.days[2], "later-run", &[season.anna, season.guest]);
    let package = first
        .write_at(season.series, at("2027-01-01T10:00:00Z"))
        .unwrap();
    assert_eq!(asks_about(&second, &package, anna), theirs);
    choices.drivers.insert(theirs, None);
    second.take_with(&package, &choices);
    let new = second.db.item_of_uuid::<DriverId>(theirs).unwrap().unwrap();
    assert_ne!(new, anna);
    assert_eq!(second.db.uuid(anna).unwrap(), Some(own));
    assert_eq!(second.db.uuid(new).unwrap(), Some(theirs));
    assert!(!second.db.is_connected(anna).unwrap());
    assert_eq!(winner(&second, "later-run"), new.0);
    // So she does where the one of here was taken for her.
    assert_eq!(winner(&second, "race-run"), new.0);
    assert!(asks_nobody(&second, &package));

    // Nothing of the series is about the other one any more, so the first
    // is asked nothing.
    let back = second.write_at(series, at("2027-01-02T10:00:00Z")).unwrap();
    assert!(back.says.drivers.iter().all(|driver| driver.uuid != own));
    assert!(asks_nobody(first, &back));
    first.take(&back);
    assert_eq!(first_of(first, "race-run"), [season.anna.0]);
    assert_eq!(winner(first, "later-run"), season.anna.0);
}

/// The third club has the one of here as its own, and she won there.
#[test]
fn a_match_taken_back_is_asked_about_by_the_uuid_of_here_too() {
    let season = Season::new();
    let (home, other, third) = (&season.club, other_club(), other_club());
    let own = season.uuid(season.anna);
    let anna = other.driver("Anna");
    let theirs = other.db.uuid(anna).unwrap().unwrap();
    let series = other.take(&season.write());
    home.take(&other.write_at(series, at("2026-12-31T10:00:00Z")).unwrap());
    let package = home
        .write_at(season.series, at("2026-12-31T11:00:00Z"))
        .unwrap();
    let there = third.take(&package);
    let of_third = third.db.item_of_uuid::<DriverId>(own).unwrap().unwrap();
    assert_eq!(third.db.uuid(of_third).unwrap(), Some(own));
    third.race(third.days(there)[2], "their-run", &[of_third]);
    let package = third.write_at(there, at("2027-01-01T10:00:00Z")).unwrap();

    home.db.disconnect(season.anna).unwrap();
    assert_eq!(asks_about(home, &package, season.anna), own);
    let mut choices = none();
    choices.drivers.insert(own, None);
    home.take_with(&package, &choices);
    let new = home.db.item_of_uuid::<DriverId>(theirs).unwrap().unwrap();
    assert_ne!(new, season.anna);
    assert_eq!(home.db.uuid(season.anna).unwrap(), Some(own));
    assert_eq!(home.db.uuid(new).unwrap(), Some(theirs));
    assert_eq!(winner(home, "their-run"), new.0);
    assert_eq!(winner(home, "race-run"), season.anna.0);
    assert!(asks_nobody(home, &package));

    // Or somebody else who is here.
    home.db.disconnect(new).unwrap();
    let gone = home.db.delete_driver(new, &Photos::new(home.folder.path()));
    gone.unwrap();
    let gustav = season.guest;
    choices.drivers.insert(own, Some(gustav.0));
    let failed = home
        .db
        .preview_package(&home.files, &upload(&package).read, &choices);
    // Gustav is there as himself.
    assert!(matches!(failed, Err(TakeOverError::Choice(error)) if error.uuid == own));
    let carla = home.driver("Carla");
    choices.drivers.insert(own, Some(carla.0));
    home.take_with(&package, &choices);
    assert_eq!(home.db.further_uuids(carla).unwrap(), [theirs]);
    assert!(asks_nobody(home, &package));
}

/// Somebody deleted who came back under the UUID there keeps the id, which
/// no new one may get.
#[test]
fn whoever_came_back_and_is_disconnected_keeps_the_id() {
    let season = Season::new();
    let away = other_club();
    let anna = away.driver("Anna");
    let series = away.take(&season.write());
    let home = &season.club;
    home.take(&away.write_at(series, at("2026-12-31T10:00:00Z")).unwrap());
    let package = home
        .write_at(season.series, at("2026-12-31T11:00:00Z"))
        .unwrap();
    let photos = Photos::new(away.folder.path());
    away.db.delete_driver(anna, &photos).unwrap();
    let theirs = season.uuid(season.anna);
    let mut choices = none();
    choices.take_deleted.insert(theirs);
    away.take_with(&package, &choices);
    assert_eq!(away.db.item_of_uuid(theirs).unwrap(), Some(anna));

    away.db.disconnect(anna).unwrap();
    assert_eq!(asks_about(&away, &package, anna), theirs);
    let mut choices = none();
    choices.drivers.insert(theirs, None);
    away.take_with(&package, &choices);
    let drivers = away.db.drivers().unwrap();
    let annas = drivers.iter().filter(|driver| driver.name.first == "Anna");
    assert_eq!(annas.count(), 2);
    assert!(asks_nobody(&away, &package));
}

fn rename(club: &Club, series: SeriesId, name: &str) {
    let before = club.db.series(series).unwrap().unwrap();
    let input = SeriesInput {
        name: name.to_owned(),
        kind: before.kind,
        scheme: before.scheme,
        drop_results: before.drop_results,
        tie_break: before.tie_break,
    };
    club.db.update_series(series, &input).unwrap();
}

#[test]
fn of_two_states_one_is_chosen_and_the_other_side_takes_it_unasked() {
    for side in [Side::Here, Side::There] {
        let season = Season::new();
        let (home, away) = (&season.club, other_club());
        let series = away.take(&season.write());
        rename(home, season.series, "Cup of home");
        rename(&away, series, "Cup of away");
        let (first, last) = (Some("2026-12-30T08:00:00Z"), Some("2026-12-30T09:00:00Z"));
        home.db.set_changed_at(season.series, first).unwrap();
        away.db.set_changed_at(series, last).unwrap();
        let package = away.write_at(series, at("2026-12-31T10:00:00Z")).unwrap();

        let preview = home.preview(&package, &none());
        assert_eq!(preview.series.status, ItemStatus::Conflict);
        let conflict = preview.series.conflict.unwrap();
        assert_eq!(conflict.preselected, Side::There, "changed last");
        assert_eq!(conflict.here_changed_at.as_deref(), first);
        assert_eq!(conflict.there_changed_at.as_deref(), last);
        let [name] = preview.series.differences.as_slice() else {
            panic!("{:?}", preview.series.differences);
        };
        assert_eq!(name.here.as_deref(), Some("Cup of home"));
        assert_eq!(name.there.as_deref(), Some("Cup of away"));

        let mut choices = none();
        choices.conflicts.insert(season.uuid(season.series), side);
        home.take_with(&package, &choices);
        let wanted = match side {
            Side::Here => "Cup of home",
            Side::There => "Cup of away",
        };
        let name = |club: &Club, id| club.db.series(id).unwrap().unwrap().name;
        assert_eq!(name(home, season.series), wanted);
        let back = home.write_at(season.series, at("2027-01-01T10:00:00Z"));
        let preview = away.preview(&back.unwrap(), &none());
        let expected = match side {
            Side::Here => ItemStatus::Updated,
            Side::There => ItemStatus::Unchanged,
        };
        assert_eq!(preview.series.status, expected);
    }
}

#[test]
fn a_day_driven_here_stays_beside_a_package_that_only_plans_it() {
    let season = Season::new();
    let (home, away) = (&season.club, other_club());
    let series = away.take(&season.write());
    let day = EveningInput {
        name: "Moved".to_owned(),
        date: Some("2027-02-01".to_owned()),
        ..EveningInput::default()
    };
    away.db.update_day(away.days(series)[2], &day).unwrap();
    let package = away.write_at(series, at("2026-12-31T10:00:00Z")).unwrap();
    let shown = &home.preview(&package, &none()).days;
    assert_eq!(item(shown, "Moved").status, ItemStatus::Updated);

    home.race(season.days[2], "home-run", &[season.anna]);
    let preview = home.preview(&package, &none());
    let moved = item(&preview.days, "Moved");
    assert_eq!(moved.reason, Some(KeptReason::DrivenHere));
    assert!(!moved.taken);
    home.take(&package);
    let day = home.db.evening(season.days[2]).unwrap().unwrap();
    assert!(day.has_begun() && day.name.is_empty());
}

/// Deletes the result that counts as the race of day `day` of `series`.
fn delete_race(club: &Club, series: SeriesId, day: usize) {
    let id = race_of(club, series, day).expect("a race counts");
    assert!(club.db.delete_result(id).unwrap());
}

fn race_of(club: &Club, series: SeriesId, day: usize) -> Option<ResultId> {
    let series = club.db.series(series).unwrap().unwrap();
    series.rounds[day].race.map(ResultId)
}

/// How many results deleted there `preview` says go on counting here.
fn still_counting(preview: &PackagePreview) -> usize {
    let mut notes = preview.notes.iter();
    let note = notes.find(|note| note.what == PackageNoteKind::StillCount);
    note.map_or(0, |note| note.count)
}

/// Nobody is asked, and nothing changes.
fn assert_settled(club: &Club, package: &Package) {
    let preview = club.preview(package, &none());
    let left = changed(&preview).into_iter();
    let left: Vec<_> = left
        .filter(|(_, status)| !matches!(status, ItemStatus::Kept | ItemStatus::Deleted))
        .collect();
    assert_eq!(left, []);
}

#[test]
fn a_race_deleted_at_another_club_stays_where_it_was_driven() {
    let season = Season::new();
    let (home, away, third) = (&season.club, other_club(), other_club());
    home.race(season.days[2], "home-run", &[season.zora, season.anna]);
    let full = home.table(season.series);
    let first = home.write_at(season.series, at("2027-01-01T10:00:00Z"));
    let first = first.unwrap();
    let series = away.take(&first);
    let at_third = third.take(&first);
    delete_race(&away, series, 2);
    let less = away.table(series);
    assert_ne!(less, full);

    // Where it was driven, and at a third club, which has it from there.
    let package = away.write_at(series, at("2027-01-02T10:00:00Z")).unwrap();
    for (club, series) in [(home, season.series), (&third, at_third)] {
        for _ in 0..2 {
            let preview = club.preview(&package, &none());
            let day = &preview.days[2];
            assert_eq!(day.status, ItemStatus::Kept);
            assert_eq!(day.reason, Some(KeptReason::DeletedThere));
            assert_eq!(fields(day), [PackageField::Race]);
            assert!(!day.taken);
            assert_eq!(changed(&preview).len(), 1);
            assert_eq!(still_counting(&preview), 1);
            club.take(&package);
            assert_eq!(club.table(series), full);
        }
    }

    // The other club keeps to it as well, however often they go round.
    for (club, own, round) in [(home, season.series, 3), (&third, at_third, 4)] {
        let stamp = format!("2027-01-0{round}T10:00:00Z");
        let on = club.write_at(own, at(&stamp)).unwrap();
        let preview = away.preview(&on, &none());
        assert_eq!(
            changed(&preview),
            [("10 laps".to_owned(), ItemStatus::Deleted)]
        );
        away.take(&on);
        let stamp = format!("2027-01-0{round}T20:00:00Z");
        let back = away.write_at(series, at(&stamp)).unwrap();
        assert_eq!(away.table(series), less);
        assert_settled(club, &back);
        club.take(&back);
        assert_eq!(club.table(own), full);
    }

    // Something else of the day changes on both sides all the same.
    let day = EveningInput {
        name: "Night race".to_owned(),
        ..EveningInput::default()
    };
    away.db.update_day(away.days(series)[2], &day).unwrap();
    let package = away.write_at(series, at("2027-01-05T10:00:00Z")).unwrap();
    let preview = home.preview(&package, &none());
    let day = item(&preview.days, "Night race");
    assert_eq!(day.status, ItemStatus::Updated);
    assert!(fields(day).contains(&PackageField::Name));
    assert!(!fields(day).contains(&PackageField::Race));
    assert_eq!(still_counting(&preview), 1);
    home.take(&package);
    assert_eq!(home.table(season.series), full);

    // Until they want it back.
    let on = home.write_at(season.series, at("2027-01-06T10:00:00Z"));
    let on = on.unwrap();
    let preview = away.preview(&on, &none());
    let deleted = preview.results.iter();
    let deleted = deleted.filter(|item| item.status == ItemStatus::Deleted);
    let choices = PackageChoices {
        take_deleted: deleted.map(|item| item.uuid).collect(),
        ..none()
    };
    away.take_with(&on, &choices);
    assert_eq!(away.table(series), full);
    let package = away.write_at(series, at("2027-01-07T10:00:00Z")).unwrap();
    assert_eq!(changed(&home.preview(&package, &none())), []);
}

#[test]
fn of_several_races_the_one_deleted_elsewhere_goes_on_counting() {
    let season = Season::new();
    let (home, away) = (&season.club, other_club());
    let sections = [("sprint-run", season.anna), ("main-run", season.zora)];
    for (run, winner) in sections {
        let race = result(ResultKind::Race, &[(winner, None), (season.guest, None)]);
        home.db.save_result(run, &race).unwrap();
    }
    let sections = sections.map(|(run, _)| (SectionKind::Race, "file-of-race", run));
    home.drive(season.days[2], &sections);
    let full = home.table(season.series);
    let first = home.write_at(season.series, at("2027-01-01T10:00:00Z"));
    let series = away.take(&first.unwrap());

    // The one that does not count.
    let sprint = away.db.run_results("sprint-run").unwrap()[0].id;
    away.db.delete_result(sprint).unwrap();
    let package = away.write_at(series, at("2027-01-02T10:00:00Z")).unwrap();
    assert_eq!(changed(&home.preview(&package, &none())), []);

    // The one that does, for which another one counts there.
    let choices = home.write_at(season.series, at("2027-01-03T10:00:00Z"));
    let choices = choices.unwrap();
    let back = PackageChoices {
        take_deleted: [season.uuid(home.db.run_results("sprint-run").unwrap()[0].id)].into(),
        ..none()
    };
    away.take_with(&choices, &back);
    delete_race(&away, series, 2);
    let sprint = away.db.run_results("sprint-run").unwrap()[0].id;
    let round = away.db.series(series).unwrap().unwrap().rounds[2].id;
    let sql = "UPDATE series_rounds SET race_result = ?2 WHERE id = ?1";
    away.db.conn().execute(sql, [round, sprint.0]).unwrap();
    let package = away.write_at(series, at("2027-01-04T10:00:00Z")).unwrap();
    let preview = home.preview(&package, &none());
    assert_eq!(preview.days[2].reason, Some(KeptReason::DeletedThere));
    home.take(&package);
    assert_eq!(home.table(season.series), full);
    assert_ne!(away.table(series), full);
    assert_settled(home, &package);
    let on = home.write_at(season.series, at("2027-01-05T10:00:00Z"));
    away.take(&on.unwrap());
    let package = away.write_at(series, at("2027-01-06T10:00:00Z")).unwrap();
    assert_settled(home, &package);
    home.take(&package);
    assert_eq!(home.table(season.series), full);
}

#[test]
fn a_race_deleted_where_it_was_driven_goes_everywhere() {
    // Deleted elsewhere before, or not.
    for before in [false, true] {
        let season = Season::new();
        let (home, away, third) = (&season.club, other_club(), other_club());
        home.race(season.days[2], "home-run", &[season.zora, season.anna]);
        let first = home.write_at(season.series, at("2027-01-01T10:00:00Z"));
        let first = first.unwrap();
        let (series, at_third) = (away.take(&first), third.take(&first));
        if before {
            delete_race(&away, series, 2);
            let package = away.write_at(series, at("2027-01-02T10:00:00Z")).unwrap();
            third.take(&package);
            assert!(race_of(&third, at_third, 2).is_some());
        }
        delete_race(home, season.series, 2);
        let less = home.table(season.series);
        let package = home.write_at(season.series, at("2027-01-03T10:00:00Z"));
        let package = package.unwrap();
        for (club, series) in [(&away, series), (&third, at_third)] {
            let preview = club.preview(&package, &none());
            assert_ne!(preview.days[2].status, ItemStatus::Conflict);
            club.take(&package);
            assert_eq!(race_of(club, series, 2), None);
            assert_eq!(club.table(series), less, "deleted before: {before}");
            assert_settled(club, &package);
        }
        // What was written before it brings nothing back.
        third.take(&first);
        assert_eq!(race_of(&third, at_third, 2), None);
    }
}

#[test]
fn which_race_counts_is_no_question_where_the_name_of_the_day_is_one() {
    let rename = |club: &Club, day, name: &str| {
        let input = EveningInput {
            name: name.to_owned(),
            ..EveningInput::default()
        };
        club.db.update_day(day, &input).unwrap();
    };
    // Deleted where it was driven, or elsewhere.
    for (at_home, side) in [
        (true, Side::Here),
        (true, Side::There),
        (false, Side::Here),
        (false, Side::There),
    ] {
        let season = Season::new();
        let (home, away) = (&season.club, other_club());
        home.race(season.days[2], "home-run", &[season.zora, season.anna]);
        let first = home.write_at(season.series, at("2027-01-01T10:00:00Z"));
        let series = away.take(&first.unwrap());
        let mine = (home, season.series, season.days[2]);
        let theirs = (&away, series, away.days(series)[2]);
        let (from, to) = match at_home {
            true => (mine, theirs),
            false => (theirs, mine),
        };
        delete_race(from.0, from.1, 2);
        rename(from.0, from.2, "Theirs");
        rename(to.0, to.2, "Ours");
        let package = from.0.write_at(from.1, at("2027-01-02T10:00:00Z")).unwrap();
        let mut choices = none();
        choices.conflicts.insert(package.says.days[2].uuid, side);
        let mut preview = to.0.preview(&package, &choices);
        assert_eq!(still_counting(&preview), usize::from(!at_home));
        let day = preview.days.swap_remove(2);
        assert_eq!(day.status, ItemStatus::Conflict);
        assert!(fields(&day).contains(&PackageField::Name));
        assert!(!fields(&day).contains(&PackageField::Race));
        assert_eq!(day.conflict.unwrap().side, side);
        to.0.take_with(&package, &choices);
        assert_eq!(race_of(to.0, to.1, 2).is_none(), at_home);
        let name = to.0.db.evening(to.2).unwrap().unwrap().name;
        assert_eq!(name, if side == Side::Here { "Ours" } else { "Theirs" });
        // The other side takes the answer unasked.
        let back = to.0.write_at(to.1, at("2027-01-03T10:00:00Z")).unwrap();
        let answered = from.0.preview(&back, &none());
        assert_ne!(answered.days[2].status, ItemStatus::Conflict);
        from.0.take(&back);
        assert_eq!(from.0.db.evening(from.2).unwrap().unwrap().name, name);
        assert_eq!(race_of(from.0, from.1, 2), None);
        assert_settled(from.0, &back);
    }
}

#[test]
fn a_club_new_to_the_series_gets_a_race_deleted_on_the_way_from_where_it_was_driven() {
    let season = Season::new();
    let (home, away, third) = (&season.club, other_club(), other_club());
    home.race(season.days[2], "home-run", &[season.zora, season.anna]);
    let first = home.write_at(season.series, at("2027-01-01T10:00:00Z"));
    let series = away.take(&first.unwrap());
    delete_race(&away, series, 2);
    let package = away.write_at(series, at("2027-01-02T10:00:00Z")).unwrap();
    let at_third = third.take(&package);
    assert_eq!(race_of(&third, at_third, 2), None);
    home.take(&package);
    let on = home.write_at(season.series, at("2027-01-03T10:00:00Z"));
    let on = on.unwrap();
    third.take(&on);
    assert!(race_of(&third, at_third, 2).is_some());
    assert_eq!(third.table(at_third), home.table(season.series));
    assert_eq!(changed(&third.preview(&on, &none())), []);
}

#[test]
fn a_race_assigned_by_hand_stays_where_it_was_driven() {
    let season = Season::new();
    let (home, away) = (&season.club, other_club());
    let race = result(
        ResultKind::Race,
        &[(season.zora, None), (season.anna, None)],
    );
    let race = home.db.save_result("free-run", &race).unwrap();
    let round = home.db.series(season.series).unwrap().unwrap().rounds[2].id;
    let sql = "UPDATE series_rounds SET race_result = ?2 WHERE id = ?1";
    home.db.conn().execute(sql, [round, race.0]).unwrap();
    let full = home.table(season.series);
    let first = home.write_at(season.series, at("2027-01-01T10:00:00Z"));
    let series = away.take(&first.unwrap());
    assert_eq!(away.table(series), full);
    delete_race(&away, series, 2);
    let package = away.write_at(series, at("2027-01-02T10:00:00Z")).unwrap();
    let preview = home.preview(&package, &none());
    assert_eq!(preview.days[2].reason, Some(KeptReason::DeletedThere));
    home.take(&package);
    assert_eq!(home.table(season.series), full);
}

/// Three clubs that each drive a race day, delete results and pass packages
/// on as it happens. In the end a race counts at a club unless it was
/// deleted there or where it was driven, and nobody is ever asked.
#[test]
fn whoever_deletes_a_race_only_the_club_that_drove_it_decides_for_all() {
    for seed in 1..=2_u64 {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut dice = |limit: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % limit as u64) as usize
        };
        let season = Season::new();
        let sections = EveningInput::default();
        season.club.plan(season.series, sections.clone());
        season.club.plan(season.series, sections);
        let mut hour = 0;
        let mut write = |club: &Club, series| {
            hour += 1;
            let stamp = format!("2027-01-{:02}T{:02}:00:00Z", 1 + hour / 24, hour % 24);
            club.write_at(series, at(&stamp)).unwrap()
        };
        let first = write(&season.club, season.series);
        let (away, third) = (other_club(), other_club());
        let clubs = [
            (&season.club, season.series),
            (&away, away.take(&first)),
            (&third, third.take(&first)),
        ];
        // Day 2, 4 and 5 are open: one for each club.
        let days = [2, 4, 5];
        for ((club, series), day) in clubs.iter().zip(days) {
            let drivers = [club.named("Anna"), club.named("Bert")];
            club.race(club.days(*series)[day], &format!("run-{day}"), &drivers);
        }
        let pass = |from: usize, to: usize, package: &Package| {
            let (club, _) = clubs[to];
            let preview = club.preview(package, &none());
            let mut asked = preview.days.iter();
            assert!(
                asked.all(|day| day.status != ItemStatus::Conflict),
                "seed {seed}: {from} to {to}"
            );
            club.take(package);
        };
        let everywhere = |write: &mut dyn FnMut(&Club, SeriesId) -> Package| {
            for (from, (club, series)) in clubs.iter().enumerate() {
                let package = write(club, *series);
                for to in (0..3).filter(|to| *to != from) {
                    pass(from, to, &package);
                }
            }
        };
        everywhere(&mut write);
        everywhere(&mut write);

        let mut deleted = [[false; 3]; 3];
        for _ in 0..8 {
            let (by, of) = (dice(3), dice(3));
            if race_of(clubs[by].0, clubs[by].1, days[of]).is_some() {
                delete_race(clubs[by].0, clubs[by].1, days[of]);
                deleted[by][of] = true;
            }
            let from = dice(3);
            let package = write(clubs[from].0, clubs[from].1);
            pass(from, (from + 1 + dice(2)) % 3, &package);
        }
        everywhere(&mut write);
        everywhere(&mut write);
        for (at, (club, series)) in clubs.iter().enumerate() {
            for (of, day) in days.into_iter().enumerate() {
                let counts = !deleted[at][of] && !deleted[of][of];
                assert_eq!(
                    race_of(club, *series, day).is_some(),
                    counts,
                    "seed {seed}: the race of {of} at {at}, {deleted:?}"
                );
            }
        }
        for (from, (club, series)) in clubs.iter().enumerate() {
            let package = write(club, *series);
            for to in (0..3).filter(|to| *to != from) {
                assert_settled(clubs[to].0, &package);
            }
        }
    }
}

#[test]
fn what_was_deleted_here_comes_back_only_if_chosen() {
    let season = Season::new();
    let away = other_club();
    let series = away.take(&season.write());
    let gustav = away.named("Gustav");
    let photos = Photos::new(away.folder.path());
    away.db.delete_driver(gustav, &photos).unwrap();
    away.db.delete_day(away.days(series)[2]).unwrap();
    let practice = away.db.run_results("practice-run").unwrap()[0].id;
    away.db.delete_result(practice).unwrap();
    let race = away.db.run_results("race-run").unwrap().pop().unwrap().id;
    away.db.delete_result(race).unwrap();
    let package = season.write();
    let preview = away.preview(&package, &none());
    let deleted: Vec<_> = changed(&preview);
    assert_eq!(deleted.len(), 4, "{deleted:?}");
    assert!(
        deleted
            .iter()
            .all(|(_, status)| *status == ItemStatus::Deleted)
    );
    let driver = item(&preview.drivers, "Gustav");
    assert!(driver.deleted_at.is_some() && !driver.taken);
    away.take(&package);
    assert_eq!(away.days(series).len(), 3);
    assert_ne!(away.table(series), season.club.table(season.series));

    let mut choices = none();
    let days = &preview.days;
    let results = preview.results.iter();
    let gone = results.chain(&preview.drivers).chain(days);
    let gone = gone.filter(|item| item.status == ItemStatus::Deleted);
    choices.take_deleted = gone.map(|item| item.uuid).collect();
    // Each may be left where it is again.
    let ticked = away.preview(&package, &choices);
    let results = ticked.results.iter().chain(&ticked.drivers);
    let ticked = results
        .chain(&ticked.days)
        .filter(|item| item.status == ItemStatus::Deleted)
        .map(|item| (item.taken, item.required))
        .collect::<Vec<_>>();
    assert_eq!(ticked, [(true, false); 4]);
    away.take_with(&package, &choices);
    assert_eq!(away.days(series).len(), 4);
    assert_eq!(away.table(series), season.club.table(season.series));
    away.named("Gustav");
    assert_eq!(away.db.run_results("practice-run").unwrap().len(), 1);
    assert_eq!(changed(&away.preview(&package, &none())), []);
}

#[test]
fn a_day_left_out_leaves_its_results_and_whoever_only_drove_there() {
    let season = Season::new();
    let away = other_club();
    let package = season.write();
    let mut choices = none();
    let opening = season.uuid(season.days[0]);
    let bert = package.driver("Bert").uuid;
    choices.leave_out.extend([opening, bert]);
    let preview = away.preview(&package, &choices);
    assert!(!item(&preview.days, "Opening").taken);
    let of_day = preview.results.iter().filter(|r| r.day == Some(opening));
    assert_eq!(of_day.clone().count(), 7);
    assert!(of_day.into_iter().all(|result| !result.taken));
    assert!(
        item(&preview.drivers, "Bert").taken,
        "the series needs them"
    );
    let series = away.take_with(&package, &choices);
    assert_eq!(away.days(series).len(), 3);
    assert_eq!(away.db.run_results("race-run").unwrap().len(), 0);
}

#[test]
fn a_correction_made_elsewhere_comes_home() {
    let season = Season::new();
    let (home, away) = (&season.club, other_club());
    let series = away.take(&season.write());
    let whole = away.db.run_results("race-run").unwrap().pop().unwrap();
    let mut corrected = whole.result.clone();
    let penalty = json!({
        "id": 1, "lane": null, "driver": corrected.entries[0].driver,
        "penalty": {"kind": "disqualified"}, "status": "active", "lap": 1, "at_s": 9.0,
        "name": "Rough driving", "source": "race_control",
    });
    corrected.penalties = vec![serde_json::from_value(penalty).unwrap()];
    corrected.entries.swap(0, 1);
    corrected.entries[0].position = 1;
    corrected.entries[1].position = 2;
    away.db.replace_document(whole.id, &corrected).unwrap();
    let package = away.write_at(series, at("2026-12-31T10:00:00Z")).unwrap();

    let own = home.db.run_results("race-run").unwrap().pop().unwrap();
    let preview = home.preview(&package, &none());
    let uuid = season.uuid(own.id);
    let shown = preview.results.iter().find(|result| result.uuid == uuid);
    let shown = shown.unwrap();
    assert_eq!(shown.status, ItemStatus::Updated);
    assert_eq!(fields(shown), [PackageField::Penalties]);
    home.take(&package);
    assert_eq!(home.table(season.series), away.table(series));
    let now = home.db.result(own.id).unwrap().unwrap();
    assert!(!now.imported, "it was driven here");
    assert_eq!(now.result.track.id, "file-of-track");
    assert_eq!(now.result.race_profile.id, "file-of-race");
    assert_eq!(now.result.events, own.result.events, "with who said so");
    let first = now.result.entries[0].driver.as_ref().unwrap();
    assert_eq!(first.id, season.guest.0);
}

#[test]
fn a_result_brought_in_alone_before_is_found_again() {
    let season = Season::new();
    let away = other_club();
    let package = season.write();
    // As 0.3.0 did: a run of its own with whoever is here.
    let whole = season.club.db.run_results("race-run").unwrap();
    let mut alone = whole.last().unwrap().result.clone();
    let local = away.named("Local1").0;
    map_ids(&mut alone, &mut |_, _| local);
    alone.track.uuid = None;
    let known = away.db.save_imported_result("import-1", &alone).unwrap();
    // The practice began in the same second, but had another end.
    let practice = &season.club.db.run_results("practice-run").unwrap()[0];
    let mut other = practice.result.clone();
    other.entries[0].best_lap_s = Some(3.999);
    let similar = away.db.save_imported_result("import-2", &other).unwrap();

    let preview = away.preview(&package, &none());
    let notes: Vec<_> = (preview.notes.iter())
        .map(|note| (note.what, note.count))
        .collect();
    use crate::series_package::answers::PackageNoteKind::{ResultsReplaced, SimilarResults};
    assert_eq!(notes, [(ResultsReplaced, 1), (SimilarResults, 1)]);
    let series = away.take(&package);
    let runs = away.db.run_results("race-run").unwrap();
    assert!(runs.iter().any(|saved| saved.id == known));
    assert_eq!(runs.len(), 3);
    assert!(away.db.run_results("import-1").unwrap().is_empty());
    assert!(away.db.result(similar).unwrap().is_some());
    assert_eq!(away.table(series), season.club.table(season.series));
    assert_eq!(changed(&away.preview(&package, &none())), []);
}

#[test]
fn a_race_profile_of_another_content_is_a_new_one() {
    let season = Season::new();
    let away = other_club();
    let mut race = away.files.load().races.remove(1);
    assert_eq!(race.name, "Ten laps");
    race.rules.mode = slotpilot_core::RaceMode::Laps(77);
    away.files.update_race(&race).unwrap();
    let package = season.write();
    let uuid = item_uuid(&package, "Ten laps");

    let mut choices = none();
    choices.leave_out.insert(uuid);
    let series = away.take_with(&package, &choices);
    let plan = |series| away.db.series(series).unwrap().unwrap().plan;
    assert_eq!(plan(series)[0].race_profile, uuid.to_string());
    let preview = away.preview(&package, &none());
    let expected = [("Ten laps".to_owned(), ItemStatus::New)];
    assert_eq!(changed(&preview), expected);

    away.take(&package);
    let id = plan(series)[0].race_profile.clone();
    let races = away.files.load().races;
    let new = races.iter().find(|race| race.id == id).unwrap();
    assert_eq!(new.name, "Ten laps (2)");
    assert_eq!(new.uuid, Some(uuid));
    assert_eq!(races.len(), 3);
    assert_eq!(changed(&away.preview(&package, &none())), []);

    // Changed here it stays as it is.
    let mut own = new.clone();
    own.rules.mode = slotpilot_core::RaceMode::Laps(5);
    away.files.update_race(&own).unwrap();
    let preview = away.preview(&package, &none());
    let kept = item(&preview.race_profiles, "Ten laps");
    assert_eq!(kept.reason, Some(KeptReason::OwnProfile));
    away.take(&package);
    assert_eq!(away.files.load().races.len(), 3);
}

/// What is stored names it by its UUID, and so does a package made of it;
/// what is shown has the id here.
#[test]
fn the_race_profile_of_a_result_taken_over_is_the_one_here() {
    let season = Season::new();
    let away = other_club();
    let package = season.write();
    let series = away.take(&package);
    let stored = away.db.run_results("race-run").unwrap().pop().unwrap();
    let uuid = item_uuid(&package, "Ten laps");
    assert_eq!(stored.result.race_profile.id, uuid.to_string());
    let shown = || {
        let profiles = away.files.load();
        let own = crate::OwnTracks::of(&profiles.tracks);
        let own = own.with_races(&profiles.races, away.db.profile_aliases().unwrap());
        let mut shown = stored.clone();
        own.place(&mut shown);
        shown.result.race_profile
    };
    // The same content under another UUID.
    let profiles = away.files.load();
    let here = |race: &&crate::RaceProfile| race.id == "file-of-race";
    let own = profiles.races.iter().find(here).unwrap();
    assert_ne!(own.uuid, Some(uuid));
    assert_eq!(shown().id, own.id);
    assert_eq!(shown().name, stored.result.race_profile.name);

    assert_eq!(changed(&away.preview(&package, &none())), []);
    let again = away.write_at(series, NOW).unwrap();
    assert_eq!(again.says.results, package.says.results);

    fs::remove_file(away.folder.path().join("races/file-of-race.json")).unwrap();
    assert_eq!(shown(), stored.result.race_profile);
    assert_eq!(changed(&away.preview(&package, &none())).len(), 1);
}

fn item_uuid(package: &Package, race_profile: &str) -> Uuid {
    let mut profiles = package.says.race_profiles.iter();
    let named = profiles.find(|profile| profile.name == race_profile);
    named.unwrap().uuid
}

#[test]
fn a_series_under_way_and_an_outdated_preview_are_refused() {
    let season = Season::new();
    let (home, away) = (&season.club, other_club());
    let series = away.take(&season.write());
    let package = away.write_at(series, at("2026-12-31T10:00:00Z")).unwrap();
    let upload = upload(&package);
    let state = home.preview_of(&upload.read, &none()).state;
    let import = |choices: &PackageChoices, state: &str| {
        let before = dump(home);
        let done = (home.db).take_over_package(&home.files, &upload.read, choices, state);
        assert_eq!(dump(home), before);
        done.unwrap_err()
    };
    let mut others = none();
    others.leave_out.insert(season.uuid(season.zora));
    let error = import(&others, &state);
    assert!(matches!(error, TakeOverError::Outdated), "{error}");
    rename(home, season.series, "Another");
    let error = import(&none(), &state);
    assert!(matches!(error, TakeOverError::Outdated), "{error}");
    home.begin(season.days[2], &[(SectionKind::Race, "file-of-race", "x")]);
    let error = import(&none(), &state);
    assert!(matches!(error, TakeOverError::UnderWay), "{error}");
}

#[test]
fn a_failure_on_the_way_leaves_everything_as_it_was() {
    let season = Season::new();
    let package = season.write();
    let upload = upload(&package);
    for (table, what) in [
        ("cars", "INSERT"),
        ("drivers", "INSERT"),
        ("foreign_tracks", "INSERT"),
        ("results", "INSERT"),
        ("evenings", "UPDATE"),
        ("item_versions", "INSERT"),
        ("pending_files", "INSERT"),
    ] {
        let away = other_club();
        let state = away.preview_of(&upload.read, &none()).state;
        let fail = format!(
            "CREATE TEMP TRIGGER fails BEFORE {what} ON main.{table}
             BEGIN SELECT RAISE(ABORT, 'full'); END"
        );
        away.db.conn().execute_batch(&fail).unwrap();
        let before = dump(&away);
        let done = (away.db).take_over_package(&away.files, &upload.read, &none(), &state);
        assert!(done.is_err(), "{table}");
        assert!(dump(&away) == before, "{table}");
    }
}

#[test]
fn files_not_in_their_place_yet_get_there_at_the_next_start() {
    let season = Season::new();
    let away = other_club();
    let package = season.write();
    let upload = upload(&package);
    let state = away.preview_of(&upload.read, &none()).state;
    // As if the service ended before the last one.
    let logos = away.folder.path().join("photos/tracks");
    fs::write(&logos, "in the way").unwrap();
    (away.db)
        .take_over_package(&away.files, &upload.read, &none(), &state)
        .unwrap();
    let photos = Photos::new(away.folder.path());
    let logo = || {
        let track = crate::foreign_tracks::ForeignTrackLogo(season.there);
        photos.foreign_tracks().read(track)
    };
    assert!(!matches!(logo(), Ok(Some(_))));

    fs::remove_file(&logos).unwrap();
    assert!(finish_pending_files(&away.db, &away.files).unwrap() > 0);
    assert_eq!(logo().unwrap(), Some(photo("their logo")));
    assert_eq!(finish_pending_files(&away.db, &away.files).unwrap(), 0);
    assert_eq!(changed(&away.preview(&package, &none())), []);
}

#[test]
fn of_a_data_folder_copied_before_there_were_uuids_the_series_is_found() {
    let season = Season::new();
    let package = season.write();
    let copy = Season::new();
    // The same runs, but everything has a UUID of its own.
    let preview = copy.club.preview(&package, &none());
    assert_eq!(preview.series.id, Some(copy.series.0));
    let days: Vec<_> = preview.days.iter().map(|day| day.id).collect();
    assert_eq!(days, copy.days.map(|day| Some(day.0)));
    copy.club.take(&package);
    assert_eq!(copy.club.days(copy.series).len(), 4);
    assert_eq!(copy.club.db.run_results("race-run").unwrap().len(), 3);
    assert_eq!(copy.club.db.series_list().unwrap().len(), 1);
}

/// Packages that are as the format says but do not fit together: names of
/// others, of nobody, and things left out. Each is taken over whole or not
/// at all, and what is here can be read and sent on after it. Tries some:
/// every one takes half a minute (`EVERY` = 1).
#[test]
fn a_package_that_does_not_fit_together_does_no_harm() {
    let season = Season::new();
    let package = season.write();
    let says: serde_json::Value = serde_json::from_slice(&package.files["package.json"]).unwrap();
    let mut paths = Vec::new();
    every_path(&says, String::new(), &mut paths);
    let uuids = [
        season.uuid(season.anna),
        season.uuid(season.days[1]),
        new_uuid(),
    ];
    let clubs = [Season::new().club, other_club()];
    const EVERY: usize = 17;
    let (mut taken, mut tried) = (0, 0);
    for path in &paths {
        let value = says.pointer(path).unwrap();
        let is_uuid = value.as_str().and_then(parse_uuid).is_some();
        let mut others = vec![None];
        if is_uuid {
            others.extend(uuids.map(|uuid| Some(json!(uuid.to_string()))));
        }
        for other in others {
            tried += 1;
            if tried % EVERY != 0 {
                continue;
            }
            let mut says = says.clone();
            let (parent, key) = path.rsplit_once('/').unwrap_or_default();
            match (says.pointer_mut(parent), other) {
                (Some(parent), Some(other)) => {
                    let index = key.parse::<usize>();
                    match index {
                        Ok(index) => parent[index] = other,
                        Err(_) => parent[key] = other,
                    }
                }
                (Some(serde_json::Value::Object(fields)), None) => {
                    fields.remove(key);
                }
                (Some(serde_json::Value::Array(items)), None) => {
                    items.remove(key.parse().unwrap());
                }
                _ => continue,
            }
            let mut files = package.files.clone();
            files.insert("package.json".to_owned(), says.to_string().into_bytes());
            let mut file = NamedTempFile::new().unwrap();
            file.write_all(&zip_of(&files)).unwrap();
            let Ok(read) = ReadPackage::open(file.path(), &is_result) else {
                continue;
            };
            for club in &clubs {
                let Ok(preview) = club.db.preview_package(&club.files, &read, &none()) else {
                    continue;
                };
                taken += 1;
                // Tried only.
                let undone: Result<(), DbError> = club.db.atomically(|db| {
                    let state = &preview.state;
                    let done = db.take_over_package(&club.files, &read, &none(), state);
                    let series = SeriesId(done.unwrap_or_else(|e| panic!("{path}: {e}")).series.id);
                    club.table(series);
                    db.all_evenings()?;
                    let now = db.preview_package(&club.files, &read, &none()).unwrap();
                    let left = changed(&now);
                    assert!(
                        left.iter().all(|(_, status)| *status != ItemStatus::New),
                        "{path}: {left:?}"
                    );
                    Err(DbError::Sqlite(rusqlite::Error::InvalidQuery))
                });
                assert!(undone.is_err());
            }
        }
    }
    assert!(taken > 10, "{taken}");
}

/// Whom the results of `run` name first, each once.
fn first_of(club: &Club, run: &str) -> Vec<i64> {
    let results = club.db.run_results(run).unwrap().into_iter();
    let mut ids: Vec<_> = results
        .map(|saved| saved.result.entries[0].driver.as_ref().unwrap().id)
        .collect();
    ids.dedup();
    ids
}

fn entrants_of(club: &Club, day: EveningId) -> Vec<i64> {
    let evening = club.db.evening(day).unwrap().unwrap();
    let entrants = evening.day.entrants.iter();
    entrants.map(|entrant| entrant.driver).collect()
}

/// Gives the last result of `run` a penalty.
fn penalize(club: &Club, run: &str) -> ResultId {
    let saved = club.db.run_results(run).unwrap().pop().unwrap();
    let mut result = saved.result;
    let penalty = json!({
        "id": 1, "lane": null, "driver": result.entries[1].driver,
        "penalty": {"kind": "time", "time_ms": 5}, "status": "active", "lap": 1, "at_s": 9.0,
        "name": "Rough driving", "source": "race_control",
    });
    result.penalties = vec![serde_json::from_value(penalty).unwrap()];
    club.db.update_result(saved.id, &result).unwrap();
    saved.id
}

fn choose_driver(uuid: Uuid, driver: Option<DriverId>) -> PackageChoices {
    let mut choices = none();
    choices.drivers.insert(uuid, driver.map(|driver| driver.0));
    choices
}

fn difference(item: &PreviewItem, field: PackageField) -> (Vec<String>, Vec<String>) {
    let mut found = item.differences.iter().filter(|other| other.field == field);
    let found = found.next().unwrap_or_else(|| panic!("{item:?}"));
    (found.only_here.clone(), found.only_there.clone())
}

/// The day was driven at the first club, and one of its results corrected
/// there after the match was taken back.
#[test]
fn what_was_taken_over_follows_who_somebody_is_said_to_be() {
    let season = Season::new();
    let (home, away) = (&season.club, other_club());
    let anna = away.driver("Anna");
    let series = away.take(&season.write());
    let theirs = season.uuid(season.anna);
    let runs = ["practice-run", "race-run", "their-run"];
    for run in runs {
        assert_eq!(first_of(&away, run), [anna.0]);
    }
    away.db.disconnect(anna).unwrap();
    penalize(home, "race-run");
    let package = home
        .write_at(season.series, at("2026-12-31T10:00:00Z"))
        .unwrap();

    // The same again: only what was corrected changes.
    let same = away.preview(&package, &choose_driver(theirs, Some(anna)));
    let results = same.results.iter();
    let changed_results = results.filter(|item| item.status != ItemStatus::Unchanged);
    let changed_results: Vec<_> = changed_results.map(fields).collect();
    assert_eq!(changed_results, [[PackageField::Penalties]]);

    // Somebody else: every result says who it was and who it is.
    let carla = away.driver("Carla");
    let choices = choose_driver(theirs, Some(carla));
    let preview = away.preview(&package, &choices);
    let people = |names: &str| vec![names.to_owned()];
    for item in &preview.results {
        let head = package.says.results.iter().find(|r| r.uuid == item.uuid);
        let named = head.unwrap().content.drivers.contains(&Some(theirs));
        assert_eq!(item.conflict, None);
        if !named {
            assert_eq!(item.status, ItemStatus::Unchanged);
            continue;
        }
        assert_eq!((item.status, item.taken), (ItemStatus::Updated, true));
        let (before, after) = difference(item, PackageField::Drivers);
        assert_eq!((before, after), (people("Anna"), people("Carla")));
    }
    let penalized = preview.results.iter().map(fields);
    let both = [PackageField::Drivers, PackageField::Penalties];
    assert_eq!(penalized.filter(|fields| *fields == both).count(), 1);
    // The entrants of the series too.
    let (before, after) = difference(&preview.series, PackageField::Entrants);
    assert_eq!((before, after), (people("Anna"), people("Carla")));

    away.take_with(&package, &choices);
    for run in runs {
        assert_eq!(first_of(&away, run), [carla.0]);
    }
    let table = away.table(series);
    assert_eq!(table.len(), home.table(season.series).len());
    assert!(table.iter().all(|(_, name, _)| !name.starts_with("Anna")));
    let entrants = away.db.series(series).unwrap().unwrap().entrants;
    assert_eq!(entrants[0].driver, carla.0);
    assert_eq!(entrants_of(&away, away.days(series)[0])[0], carla.0);

    // Later ones find it done, here and where it came from. Carla is
    // called otherwise here.
    let kept = [("Anna".to_owned(), ItemStatus::Kept)];
    assert_eq!(changed(&away.preview(&package, &none())), kept);
    let back = away.write_at(series, at("2027-01-01T10:00:00Z")).unwrap();
    home.take(&back);
    assert_eq!(first_of(home, "race-run"), [season.anna.0]);
    assert_eq!(home.table(season.series).len(), table.len());
}

/// The day was driven at the second club, which got the correction of the
/// first after it took the match back.
#[test]
fn whoever_drove_here_stays_whoever_the_package_means() {
    let season = Season::new();
    let (home, away, third) = (&season.club, other_club(), other_club());
    let anna = away.driver("Anna");
    let series = away.take(&season.write());
    let gustav = away.named("Gustav");
    let day = away.days(series)[2];
    away.race(day, "away-run", &[anna, gustav]);
    let sent = away.write_at(series, at("2026-12-31T10:00:00Z")).unwrap();
    home.take(&sent);
    let there = third.take(&sent);
    assert_eq!(first_of(home, "away-run"), [season.anna.0]);

    away.db.disconnect(anna).unwrap();
    penalize(home, "away-run");
    let package = home
        .write_at(season.series, at("2026-12-31T11:00:00Z"))
        .unwrap();
    let theirs = season.uuid(season.anna);
    let asked = asks_about(&away, &package, anna);
    let choices = choose_driver(asked, None);
    let preview = away.preview(&package, &choices);
    let own = away.db.run_results("away-run").unwrap().pop().unwrap();
    let uuid = away.db.uuid(own.id).unwrap().unwrap();
    let shown = preview.results.iter().find(|item| item.uuid == uuid);
    assert_eq!(fields(shown.unwrap()), [PackageField::Penalties]);

    away.take_with(&package, &choices);
    let new = away.db.item_of_uuid::<DriverId>(theirs).unwrap().unwrap();
    assert_ne!(new, anna);
    assert_eq!(first_of(&away, "away-run"), [anna.0]);
    let penalties = away.db.result(own.id).unwrap().unwrap().result.penalties;
    assert_eq!(penalties.len(), 1);
    assert_eq!(first_of(&away, "race-run"), [new.0]);
    // Whoever drove a day of the series here stays among its entrants.
    let entrants = away.db.series(series).unwrap().unwrap().entrants;
    assert!(entrants.iter().any(|entrant| entrant.driver == anna.0));
    assert!(entrants_of(&away, day).contains(&anna.0));
    // A day driven elsewhere has whoever drove there.
    let elsewhere = entrants_of(&away, away.days(series)[0]);
    assert!(elsewhere.contains(&new.0) && !elsewhere.contains(&anna.0));
    assert_eq!(changed(&away.preview(&package, &none())), []);

    // Back at the first and at the third nobody loses what they drove.
    let back = away.write_at(series, at("2027-01-01T10:00:00Z")).unwrap();
    let own = away.db.uuid(anna).unwrap().unwrap();
    let choices = choose_driver(own, None);
    home.take_with(&back, &choices);
    let other = home.db.item_of_uuid::<DriverId>(own).unwrap().unwrap();
    assert_ne!(other, season.anna);
    assert_eq!(first_of(home, "race-run"), [season.anna.0]);
    assert_eq!(first_of(home, "away-run"), [other.0]);
    assert_eq!(changed(&home.preview(&back, &none())), []);

    let content = third.db.package_content(&upload(&back).read).unwrap();
    let [asked] = content.drivers.as_slice() else {
        panic!("{:?}", content.drivers);
    };
    third.take_with(&back, &choose_driver(asked.uuid, None));
    let by = |uuid| third.db.item_of_uuid::<DriverId>(uuid).unwrap().unwrap();
    assert_eq!(first_of(&third, "away-run"), [by(own).0]);
    assert_eq!(first_of(&third, "race-run"), [by(theirs).0]);

    // And on from there: the first is asked nothing and changes nothing.
    let on = third.write_at(there, at("2027-01-02T10:00:00Z")).unwrap();
    assert!(asks_nobody(home, &on) && asks_nobody(&away, &on));
    away.take(&on);
    home.take(&on);
    assert_eq!(first_of(&away, "away-run"), [anna.0]);
    assert_eq!(first_of(home, "race-run"), [season.anna.0]);
}

/// Cars and teams: whom a team has, what somebody usually drives and what
/// a result names.
#[test]
fn cars_and_teams_follow_as_drivers_do() {
    let (home, away) = (Club::new(), other_club());
    let (anna, gt3) = (home.driver("Anna"), home.car("GT3"));
    home.db.set_preferred_car(anna, Some(gt3)).unwrap();
    let team = |club: &Club, member: DriverId| {
        let input = TeamInput {
            name: "Blue".to_owned(),
            short_name: "BLU".to_owned(),
            members: vec![member],
            ..TeamInput::default()
        };
        club.db.create_team(&input).unwrap().id
    };
    let blue = team(&home, anna);
    let series = home.series(SeriesKind::Teams);
    let entrant = EntrantInput {
        driver: anna.0,
        car: Some(gt3.0),
        team: Some(blue.0),
        co_drivers: Vec::new(),
    };
    home.db.set_series_entrants(series, &[entrant]).unwrap();
    let days = [(); 2].map(|()| home.plan(series, EveningInput::default()));
    let race = |club: &Club, id, run: &str, who: DriverId, car: CarId, team: TeamId| {
        let mut race = result(ResultKind::Race, &[(who, Some(car))]);
        race.entries[0].team = Some(crate::results::ResultTeam {
            id: Some(team.0),
            name: "Blue".to_owned(),
            short_name: "BLU".to_owned(),
        });
        club.db.save_result(run, &race).unwrap();
        club.drive(id, &[(SectionKind::Race, "file-of-race", run)]);
    };
    race(&home, days[0], "home-run", anna, gt3, blue);
    let car_uuid = home.db.uuid(gt3).unwrap().unwrap();
    let team_uuid = home.db.uuid(blue).unwrap().unwrap();

    let (car, driver) = (away.car("GT3"), away.driver("Anna"));
    let theirs = team(&away, driver);
    let package = home.write_at(series, NOW).unwrap();
    let there = away.take(&package);
    race(&away, away.days(there)[1], "away-run", driver, car, theirs);
    away.db.disconnect(car).unwrap();
    away.db.disconnect(theirs).unwrap();
    home.take(&away.write_at(there, at("2026-12-31T10:00:00Z")).unwrap());

    let mut choices = none();
    choices.cars.insert(car_uuid, None);
    choices.teams.insert(team_uuid, None);
    let package = home.write_at(series, at("2026-12-31T11:00:00Z")).unwrap();
    let preview = away.preview(&package, &choices);
    let changed_results = preview.results.iter().map(fields).collect::<Vec<_>>();
    let both = vec![PackageField::Cars, PackageField::Teams];
    assert!(changed_results.contains(&both), "{changed_results:?}");
    assert!(changed_results.contains(&Vec::new()));
    away.take_with(&package, &choices);
    let named = |run: &str| {
        let saved = away.db.run_results(run).unwrap().pop().unwrap();
        let entry = &saved.result.entries[0];
        let team = entry.team.as_ref().and_then(|team| team.id);
        (entry.car.as_ref().unwrap().id, team.unwrap())
    };
    let new_car = away.db.item_of_uuid::<CarId>(car_uuid).unwrap().unwrap();
    let new_team = away.db.item_of_uuid::<TeamId>(team_uuid).unwrap().unwrap();
    assert!(new_car != car && new_team != theirs);
    assert_eq!(named("home-run"), (new_car.0, new_team.0));
    assert_eq!(named("away-run"), (car.0, theirs.0));
    // What was driven here with them says who usually drives what.
    assert_eq!(away.db.preferred_car(driver).unwrap(), Some(car));
    assert_eq!(changed(&away.preview(&package, &none())), []);
}

/// A race in three heats of `drivers`, who drive each a tenth slower than
/// the one before, saved as run `run` with its overall result and driven on
/// day `id`.
fn race_in_heats(club: &Club, id: EveningId, run: &str, drivers: &[DriverId]) {
    let drivers: Vec<_> = drivers.iter().map(|driver| (*driver, None)).collect();
    let with_heats = |mut result: RaceResult, heats: usize| {
        for (index, entry) in result.entries.iter_mut().enumerate() {
            entry.laps = 3 * heats;
            entry.time_s = Some(heats as f64 * (12.0 + index as f64 / 10.0));
            entry.best_lap_s = Some(4.0);
            entry.penalty_s = 0.0;
            entry.finished = true;
            entry.heats = Some(heats);
            entry.seed = Some(index + 1);
            entry.lap_times_s.clear();
            entry.timed_laps.clear();
            // Whoever drove, by name.
            let id = entry.driver.as_ref().unwrap().id;
            entry.driver.as_mut().unwrap().name = format!("Driver {id}");
        }
        result
    };
    for number in 1..=3 {
        let plain = heat(number, result(ResultKind::Heat, &drivers));
        let mut driven = with_heats(plain.clone(), 1);
        driven.standings_after = with_heats(plain, number).entries;
        for (index, entry) in driven.entries.iter_mut().enumerate() {
            entry.lane = Some(index + 1);
            entry.heats = None;
            entry.seed = None;
            entry.timed_laps = (1..=3)
                .map(|lap| {
                    let end_s = 4.0 * f64::from(lap) + index as f64 / 10.0 * f64::from(lap) / 3.0;
                    serde_json::from_value(json!({"time_s": 4.0, "end_s": end_s})).unwrap()
                })
                .collect();
            entry.lap_times_s = vec![4.0; 3];
        }
        club.db.save_result(run, &driven).unwrap();
    }
    let mut whole = with_heats(result(ResultKind::Meeting, &drivers), 3);
    // The race counted finer than the heats are saved.
    whole.entries[1].time_s = Some(36.302);
    club.db.save_result(run, &whole).unwrap();
    club.drive(id, &[(SectionKind::Race, "file-of-race", run)]);
}

/// Gives `driver` a penalty in heat `number` of run `run`, as race control
/// does afterwards.
fn penalize_in_heat(
    club: &Club,
    run: &str,
    number: usize,
    driver: DriverId,
    kind: ResultPenaltyKind,
) -> Option<OverallAfter> {
    let runs = club.db.run_results(run).unwrap();
    let mut heats = runs.into_iter();
    let heat = heats.find(|saved| saved.result.heat.is_some_and(|heat| heat.number == number));
    let mut heat = heat.unwrap();
    let mut entries = heat.result.entries.iter();
    let entry = entries.find(|entry| entry.driver.as_ref().is_some_and(|of| of.id == driver.0));
    let target = PenaltyTarget {
        lane: entry.unwrap().lane,
        driver: Some(driver.0),
        run: None,
    };
    heat.result.give_penalty(target, kind, None).unwrap();
    club.db.save_changed_result(heat.id, &heat.result).unwrap()
}

const A_LAP: ResultPenaltyKind = ResultPenaltyKind::Laps { laps: 1 };

/// The overall result of run `run`: who with how many laps, by name.
fn overall_of(club: &Club, run: &str) -> Vec<(String, usize)> {
    let runs = club.db.run_results(run).unwrap();
    let mut overall = runs.into_iter();
    let overall = overall.find(|saved| saved.result.kind == ResultKind::Meeting);
    let entries = overall.unwrap().result.entries.into_iter();
    entries
        .map(|entry| (entry.driver.unwrap().name, entry.laps))
        .collect()
}

/// The laps in the overall result, from its winner on.
fn laps_of(club: &Club) -> Vec<usize> {
    let overall = overall_of(club, "heats-run").into_iter();
    overall.map(|(_, laps)| laps).collect()
}

/// The documents and what is said of the results of `package`.
fn results_in(package: &Package) -> Vec<(ResultContent, RaceResult)> {
    let results = package.says.results.iter();
    results
        .map(|item| (item.content.clone(), package.document(item)))
        .collect()
}

/// Two clubs with a race in heats of a day driven at the first.
struct TwoClubs {
    season: Season,
    away: Club,
    series: SeriesId,
    drivers: [DriverId; 3],
}

impl TwoClubs {
    fn new() -> Self {
        let season = Season::new();
        let drivers = [season.anna, season.guest, season.zora];
        race_in_heats(&season.club, season.days[2], "heats-run", &drivers);
        let away = other_club();
        let series = away.take(&season.write());
        Self {
            season,
            away,
            series,
            drivers,
        }
    }

    fn home(&self) -> &Club {
        &self.season.club
    }

    /// Driver `index` at the other club.
    fn there(&self, index: usize) -> DriverId {
        let name = self.home().db.driver(self.drivers[index]).unwrap().unwrap();
        self.away.named(&name.name.first)
    }

    fn home_package(&self) -> Package {
        self.home().write_at(self.season.series, NOW).unwrap()
    }

    fn away_package(&self) -> Package {
        self.away.write_at(self.series, NOW).unwrap()
    }

    /// Neither has anything to do with what the other has.
    fn assert_same(&self) {
        let (home, away) = (self.home_package(), self.away_package());
        assert_eq!(results_in(&home), results_in(&away));
        assert_eq!(changed(&self.home().preview(&away, &none())), []);
        assert_eq!(changed(&self.away.preview(&home, &none())), []);
        assert_eq!(
            self.home().table(self.season.series),
            self.away.table(self.series)
        );
    }
}

/// How many of the results of `preview` are of each status, unchanged ones
/// left out.
fn results_by_status(preview: &PackagePreview) -> Vec<(Option<usize>, ItemStatus)> {
    let results = preview.results.iter();
    results
        .filter(|item| item.status != ItemStatus::Unchanged)
        .map(|item| (item.heat, item.status))
        .collect()
}

#[test]
fn a_penalty_in_a_heat_brings_its_overall_result_along() {
    let clubs = TwoClubs::new();
    let given = penalize_in_heat(&clubs.away, "heats-run", 2, clubs.there(0), A_LAP);
    assert!(matches!(given, Some(OverallAfter::WorkedOut(_))));
    let package = clubs.away_package();
    let preview = clubs.home().preview(&package, &none());
    let updated = ItemStatus::Updated;
    assert_eq!(
        results_by_status(&preview),
        [(Some(2), updated), (Some(3), updated), (None, updated)]
    );
    clubs.home().take(&package);
    assert_eq!(laps_of(clubs.home()), [9, 9, 8]);
    clubs.assert_same();
}

#[test]
fn two_clubs_change_two_heats_and_nobody_is_asked_about_the_overall_result() {
    for crossing in [false, true] {
        let clubs = TwoClubs::new();
        penalize_in_heat(clubs.home(), "heats-run", 1, clubs.drivers[0], A_LAP);
        penalize_in_heat(&clubs.away, "heats-run", 2, clubs.there(1), A_LAP);
        let (home, away) = (clubs.home_package(), clubs.away_package());
        let preview = clubs.home().preview(&away, &none());
        let updated = ItemStatus::Updated;
        assert_eq!(
            results_by_status(&preview),
            [
                (Some(1), ItemStatus::Kept),
                (Some(2), updated),
                (Some(3), updated),
                (None, updated)
            ]
        );
        let overall = preview
            .results
            .iter()
            .rfind(|item| item.heat.is_none() && item.status == updated);
        assert_eq!(fields(overall.unwrap()), [PackageField::Standings]);
        clubs.home().take(&away);
        // Both cost their driver a lap, and the third one wins.
        assert_eq!(laps_of(clubs.home()), [9, 8, 8], "crossing: {crossing}");
        clubs
            .away
            .take(&if crossing { home } else { clubs.home_package() });
        clubs.assert_same();
    }
}

#[test]
fn who_was_asked_about_a_heat_gets_the_overall_result_of_the_answer() {
    for side in [Side::Here, Side::There] {
        let clubs = TwoClubs::new();
        penalize_in_heat(clubs.home(), "heats-run", 1, clubs.drivers[0], A_LAP);
        penalize_in_heat(&clubs.away, "heats-run", 1, clubs.there(1), A_LAP);
        let package = clubs.away_package();
        let preview = clubs.home().preview(&package, &none());
        let conflicts: Vec<_> = (preview.results.iter())
            .filter(|item| item.status == ItemStatus::Conflict)
            .collect();
        assert_eq!(conflicts.len(), 1, "only the heat");
        assert_eq!(conflicts[0].heat, Some(1));
        let choices = PackageChoices {
            conflicts: [(conflicts[0].uuid, side)].into(),
            ..none()
        };
        clubs.home().take_with(&package, &choices);
        let last = overall_of(clubs.home(), "heats-run").pop().unwrap();
        let penalized = clubs.drivers[usize::from(side == Side::There)];
        assert_eq!(last, (format!("Driver {}", penalized.0), 8));
        clubs.away.take(&clubs.home_package());
        clubs.assert_same();
    }
}

#[test]
fn a_disqualification_in_the_overall_result_meets_a_penalty_in_a_heat() {
    let clubs = TwoClubs::new();
    let runs = clubs.home().db.run_results("heats-run").unwrap();
    let mut overall = runs
        .into_iter()
        .find(|saved| saved.result.kind == ResultKind::Meeting)
        .unwrap();
    let target = PenaltyTarget {
        lane: None,
        driver: Some(clubs.drivers[2].0),
        run: None,
    };
    let kind = ResultPenaltyKind::Disqualified {};
    overall.result.give_penalty(target, kind, None).unwrap();
    clubs
        .home()
        .db
        .save_changed_result(overall.id, &overall.result)
        .unwrap();
    penalize_in_heat(&clubs.away, "heats-run", 3, clubs.there(0), A_LAP);
    let home = clubs.home_package();
    let package = clubs.away_package();
    let preview = clubs.home().preview(&package, &none());
    assert!(
        preview
            .results
            .iter()
            .all(|item| item.status != ItemStatus::Conflict)
    );
    clubs.home().take(&package);
    let expected = [(1, 9), (0, 8), (2, 9)];
    let expected = expected
        .map(|(index, laps): (usize, usize)| (format!("Driver {}", clubs.drivers[index].0), laps));
    assert_eq!(overall_of(clubs.home(), "heats-run"), expected);
    clubs.away.take(&home);
    clubs.assert_same();
}

#[test]
fn a_penalty_taken_back_comes_back_too() {
    let clubs = TwoClubs::new();
    penalize_in_heat(
        &clubs.away,
        "heats-run",
        1,
        clubs.there(0),
        ResultPenaltyKind::Disqualified {},
    );
    clubs.home().take(&clubs.away_package());
    clubs.assert_same();
    let runs = clubs.home().db.run_results("heats-run").unwrap();
    let mut first = runs.into_iter().next().unwrap();
    let id = first.result.penalties[0].id;
    first.result.revoke_penalty(id).unwrap();
    clubs
        .home()
        .db
        .save_changed_result(first.id, &first.result)
        .unwrap();
    clubs.away.take(&clubs.home_package());
    assert_eq!(laps_of(&clubs.away), [9, 9, 9]);
    clubs.assert_same();
}

#[test]
fn a_heat_deleted_at_one_club_keeps_the_overall_result_of_the_other_right() {
    let clubs = TwoClubs::new();
    let runs = clubs.away.db.run_results("heats-run").unwrap();
    clubs.away.db.delete_result(runs[1].id).unwrap();
    // Not all heats are there: its overall result stays as it was.
    let kept = penalize_in_heat(&clubs.away, "heats-run", 1, clubs.there(0), A_LAP);
    assert!(matches!(kept, Some(OverallAfter::Kept(..))));
    let package = clubs.away_package();
    clubs.home().take(&package);
    assert_eq!(laps_of(clubs.home()), [9, 9, 8]);
    let ours = results_in(&clubs.home_package());
    clubs.away.take(&clubs.home_package());
    for theirs in results_in(&clubs.away_package()) {
        assert!(ours.contains(&theirs), "{:?}", theirs.1.heat);
    }
}

/// Gives or takes back something in one of the results of the race in
/// heats at `club`, whose drivers are `drivers`.
fn change_anything(club: &Club, drivers: &[DriverId], dice: &mut impl FnMut(usize) -> usize) {
    let mut runs = club.db.run_results("heats-run").unwrap();
    let mut saved = runs.swap_remove(dice(runs.len()));
    let result = &mut saved.result;
    let (penalties, corrections) = (result.penalties.clone(), result.corrections.clone());
    let driver = drivers[dice(drivers.len())];
    let entries = &result.entries;
    let entry = entries
        .iter()
        .find(|entry| entry.driver.as_ref().unwrap().id == driver.0);
    let target = PenaltyTarget {
        lane: entry.unwrap().lane,
        driver: Some(driver.0),
        run: None,
    };
    let _ = match dice(6) {
        0 if !penalties.is_empty() => result
            .revoke_penalty(penalties[dice(penalties.len())].id)
            .map(|_| ()),
        1 if !corrections.is_empty() => {
            let _ = result.revoke_correction(corrections.last().unwrap().id);
            Ok(())
        }
        2 => {
            let laps = [-1, 1, 2][dice(3)];
            let _ = result.correct(target, ResultCorrectionKind::AdjustLaps { laps });
            Ok(())
        }
        3 => result
            .give_penalty(target, ResultPenaltyKind::Time { time_ms: 100 }, None)
            .map(|_| ()),
        4 => result
            .give_penalty(target, ResultPenaltyKind::Disqualified {}, None)
            .map(|_| ()),
        _ => result.give_penalty(target, A_LAP, None).map(|_| ()),
    };
    club.db
        .save_changed_result(saved.id, &saved.result)
        .unwrap();
}

#[test]
fn whatever_two_clubs_change_they_end_up_with_the_same() {
    for seed in 1..=3_u64 {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut dice = |limit: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % limit as u64) as usize
        };
        let clubs = TwoClubs::new();
        let there = [0, 1, 2].map(|index| clubs.there(index));
        for _ in 0..4 {
            for _ in 0..=dice(3) {
                match dice(2) {
                    0 => change_anything(clubs.home(), &clubs.drivers, &mut dice),
                    _ => change_anything(&clubs.away, &there, &mut dice),
                }
            }
            let (home, away) = (clubs.home_package(), clubs.away_package());
            let choices = |preview: PackagePreview, side| PackageChoices {
                conflicts: (preview.results.iter())
                    .filter(|item| item.status == ItemStatus::Conflict)
                    .map(|item| (item.uuid, side))
                    .collect(),
                ..none()
            };
            let side = [Side::Here, Side::There][dice(2)];
            let chosen = choices(clubs.home().preview(&away, &none()), side);
            clubs.home().take_with(&away, &chosen);
            match dice(2) {
                0 => {
                    clubs.away.take(&clubs.home_package());
                }
                // Both at once, and the conflicts answered alike.
                _ => {
                    let other = [Side::There, Side::Here][usize::from(side == Side::There)];
                    let chosen = choices(clubs.away.preview(&home, &none()), other);
                    clubs.away.take_with(&home, &chosen);
                    // Of two new versions of the same one is the latest.
                    clubs.home().take(&clubs.away_package());
                    clubs.away.take(&clubs.home_package());
                }
            }
            clubs.assert_same();
            let runs = clubs.home().db.run_results("heats-run").unwrap();
            let runs: Vec<_> = runs.into_iter().map(|saved| saved.result).collect();
            for index in 0..runs.len() {
                assert!(fits(&runs, index), "seed {seed}: {index}");
            }
        }
    }
}
