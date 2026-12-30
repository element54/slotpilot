use std::io::{Cursor, Read};

use serde_json::{Value, json};
use zip::ZipArchive;

use super::*;
use crate::entrants::EntrantInput;
use crate::evening::{Evening, EveningSection, SectionKind, SectionStatus, TemplateSection};
use crate::evening_plan::{EveningInput, EveningStart};
use crate::photo_image::tests::image_bytes;
use crate::photos::ImageType;
use crate::profile::{RaceProfile, TrackProfile};
use crate::profile_dir::ProfileKind;
use crate::result_bounds::foreign_result_fits;
use crate::results::tests::sample;
use crate::results::{
    RaceResult, ResultCar, ResultDriver, ResultHeat, ResultKind, ResultRound, ResultTeam,
};
use crate::series::{PointsScheme, RoundId, SeriesInput, SeriesKind};
use crate::series_package::MAX_PACKAGE_DAYS;
use crate::series_package::{document, sha256};
use crate::uuids::new_uuid;
use crate::{CarId, CarInput, CertificateTexts, DriverId, DriverInput, TeamInput};

/// What ids begin at here, so that one is recognised wherever it is.
const FIRST_ID: i64 = 73_000_000;
pub(in crate::series_package) const NOW: PackageStamp<'static> = PackageStamp {
    app_version: "0.4.0",
    created_at: "2026-12-30T10:00:00Z",
};

/// An installation with a data folder. No id of its database and no name of
/// a profile file is one another text could have by chance.
pub(in crate::series_package) struct Club {
    pub(in crate::series_package) db: Database,
    pub(in crate::series_package) files: ProfileDir,
    pub(in crate::series_package) folder: TempDir,
}

/// The files of a package.
pub(in crate::series_package) struct Package {
    pub(in crate::series_package) files: BTreeMap<String, Vec<u8>>,
    pub(in crate::series_package) says: SeriesPackage,
}

impl Package {
    pub(in crate::series_package) fn text(&self, name: &str) -> &str {
        std::str::from_utf8(&self.files[name]).unwrap()
    }

    pub(in crate::series_package) fn document(&self, result: &Item<ResultContent>) -> RaceResult {
        serde_json::from_str(self.text(&result_file(result.uuid))).unwrap()
    }

    pub(in crate::series_package) fn driver(&self, name: &str) -> &Item<DriverContent> {
        let mut drivers = self.says.drivers.iter();
        let found = drivers.find(|driver| driver.content.first_name == name);
        found.unwrap_or_else(|| panic!("no {name}"))
    }

    pub(in crate::series_package) fn first_names(&self) -> BTreeSet<&str> {
        let drivers = self.says.drivers.iter();
        drivers.map(|d| d.content.first_name.as_str()).collect()
    }
}

impl Club {
    pub(in crate::series_package) fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let db = Database::open(&folder.path().join(crate::db::FILE_NAME)).unwrap();
        let tables = [
            "drivers",
            "cars",
            "teams",
            "series",
            "series_rounds",
            "evenings",
            "results",
        ];
        for (index, table) in tables.iter().enumerate() {
            let first = FIRST_ID + 1_000 * index as i64;
            db.conn()
                .execute("DELETE FROM sqlite_sequence WHERE name = ?1", [table])
                .unwrap();
            db.conn()
                .execute(
                    "INSERT INTO sqlite_sequence (name, seq) VALUES (?1, ?2)",
                    rusqlite::params![table, first],
                )
                .unwrap();
        }
        let files = ProfileDir::new(folder.path());
        let track = include_str!("../../../../../schemas/examples/track.v2.minimal.json");
        let mut track = TrackProfile::from_json("file-of-track", track).unwrap();
        track.name = "Club track".to_owned();
        track.lanes[0].length_cm = Some(1_240);
        files.create_track(&track).unwrap();
        let defaults = tempfile::tempdir().unwrap();
        let defaults = ProfileDir::new(defaults.path());
        defaults.create_defaults().unwrap();
        let race = defaults.load().races.remove(0);
        for (id, name) in [("file-of-race", "Ten laps"), ("file-of-quali", "Quali")] {
            let mut race = race.clone();
            race.id = id.to_owned();
            race.name = name.to_owned();
            race.uuid = None;
            files.create_race(&race).unwrap();
        }
        Self { db, files, folder }
    }

    pub(in crate::series_package) fn driver(&self, name: &str) -> DriverId {
        let short = name[..3].to_uppercase();
        let input = DriverInput::named(name, &short);
        self.db.create_driver(&input).unwrap().id
    }

    pub(in crate::series_package) fn car(&self, name: &str) -> CarId {
        let input = CarInput {
            name: name.to_owned(),
            ..CarInput::default()
        };
        self.db.create_car(&input).unwrap().id
    }

    pub(in crate::series_package) fn series(&self, kind: SeriesKind) -> SeriesId {
        let input = SeriesInput {
            name: "Cup".to_owned(),
            kind,
            scheme: PointsScheme::club(),
            ..SeriesInput::default()
        };
        SeriesId(self.db.create_series(&input).unwrap().id)
    }

    pub(in crate::series_package) fn plan(&self, series: SeriesId, day: EveningInput) -> EveningId {
        self.db.plan_evenings(Some(series), &[day]).unwrap()[0]
    }

    /// Drives day `id` with the sections `driven`, each with its run, and
    /// ends it.
    pub(in crate::series_package) fn drive(
        &self,
        id: EveningId,
        driven: &[(SectionKind, &str, &str)],
    ) {
        let mut evening = self.begin(id, driven);
        for (section, (_, _, run)) in evening.sections.iter_mut().zip(driven) {
            section.status = SectionStatus::Done;
            section.run = Some((*run).to_owned());
        }
        evening.finish("2026-12-20T21:00:00Z".to_owned()).unwrap();
        self.db.assign_evening_series(&mut evening).unwrap();
        self.db.save_evening(&evening).unwrap();
    }

    pub(in crate::series_package) fn begin(
        &self,
        id: EveningId,
        sections: &[(SectionKind, &str, &str)],
    ) -> Evening {
        let mut evening = self.db.evening(id).unwrap().unwrap();
        let sections = sections.iter().map(|(kind, profile, _)| EveningSection {
            kind: *kind,
            race_profile: (*profile).to_owned(),
            profile_name: "As it was".to_owned(),
            status: SectionStatus::Pending,
            run: None,
        });
        let start = EveningStart {
            at: "2026-12-20T18:00:00Z".to_owned(),
            sections: sections.collect(),
            track: Some("file-of-track".to_owned()),
            entrants: None,
        };
        self.db.begin_evening(&mut evening, start).unwrap();
        evening
    }

    pub(in crate::series_package) fn write(
        &self,
        series: SeriesId,
    ) -> Result<Package, PackageError> {
        self.write_at(series, NOW)
    }

    pub(in crate::series_package) fn write_at(
        &self,
        series: SeriesId,
        now: PackageStamp<'_>,
    ) -> Result<Package, PackageError> {
        let out = Cursor::new(Vec::new());
        let written = write_series_package(&self.files, || &self.db, series, now, out);
        let left: Vec<_> = fs::read_dir(self.folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with(BACKUP_PREFIX))
            .collect();
        assert_eq!(left, Vec::<String>::new(), "nothing is left behind");
        let mut zip = ZipArchive::new(written?).unwrap();
        let mut files = BTreeMap::new();
        for index in 0..zip.len() {
            let mut file = zip.by_index(index).unwrap();
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            files.insert(file.name().unwrap().into_owned(), bytes);
        }
        let package = Package {
            says: serde_json::from_slice(&files[PACKAGE_FILE]).unwrap(),
            files,
        };
        check(&package);
        Ok(package)
    }
}

pub(in crate::series_package) fn result(
    kind: ResultKind,
    drivers: &[(DriverId, Option<CarId>)],
) -> RaceResult {
    let mut result = sample();
    result.kind = kind;
    result.track = ResultTrack::named("file-of-track", "Club track");
    result.race_profile.id = "file-of-race".to_owned();
    result.entries.truncate(1);
    let mut entry = result.entries.remove(0);
    entry.lane = None;
    for (index, (driver, car)) in drivers.iter().enumerate() {
        entry.position = index + 1;
        entry.driver = Some(ResultDriver {
            id: driver.0,
            name: "Somebody".to_owned(),
            short_name: "SOM".to_owned(),
            birth_year: None,
        });
        entry.car = car.map(|car| ResultCar {
            id: car.0,
            name: "A car".to_owned(),
        });
        result.entries.push(entry.clone());
    }
    let by = json!({"name": "secret-login"});
    result.events[0].by = Some(serde_json::from_value(by).unwrap());
    result
}

pub(in crate::series_package) fn heat(number: usize, mut result: RaceResult) -> RaceResult {
    let round = ResultRound::Heats;
    result.heat = Some(ResultHeat { number, round });
    result
}

/// What holds for every package: it is of the format, names nothing by an
/// id or a file of the installation it is of, and has every file it names
/// and no other.
fn check(package: &Package) {
    let schema = |json: &str| {
        let schema: Value = serde_json::from_str(json).unwrap();
        jsonschema::draft202012::new(&schema).unwrap()
    };
    let says: Value = serde_json::from_slice(&package.files[PACKAGE_FILE]).unwrap();
    let of_package = schema(include_str!(
        "../../../../../schemas/slotpilot.series-package.v1.schema.json"
    ));
    let errors: Vec<_> = of_package
        .iter_errors(&says)
        .map(|e| e.to_string())
        .collect();
    assert_eq!(errors, Vec::<String>::new());
    let of_result = schema(include_str!(
        "../../../../../schemas/slotpilot.result.v1.schema.json"
    ));
    let mut named = BTreeSet::from([PACKAGE_FILE.to_owned()]);
    for result in &package.says.results {
        let name = result_file(result.uuid);
        let document: Value = serde_json::from_str(package.text(&name)).unwrap();
        assert!(of_result.is_valid(&document), "{document:#}");
        let read = package.document(result);
        assert!(foreign_result_fits(&read), "{document:#}");
        assert!(document::numbers_fit(&read, &result.content));
        assert_eq!(result.content.sha256, sha256(&package.files[&name]));
        named.insert(name);
    }
    for profile in &package.says.race_profiles {
        let name = race_profile_file(profile.uuid);
        let read = RaceProfile::from_json("any", package.text(&name)).unwrap();
        assert_eq!(read.uuid, Some(profile.uuid));
        named.insert(name);
    }
    let drivers = package.says.drivers.iter().map(|item| &item.content);
    named.extend(
        drivers
            .flat_map(|d| [&d.photo, &d.melody])
            .flatten()
            .cloned(),
    );
    let cars = package.says.cars.iter();
    named.extend(cars.filter_map(|item| item.content.photo.clone()));
    let teams = package.says.teams.iter();
    named.extend(teams.filter_map(|item| item.content.melody.clone()));
    named.extend(package.says.tracks.iter().filter_map(|t| t.logo.clone()));
    let there: BTreeSet<String> = package.files.keys().cloned().collect();
    assert_eq!(there, named);

    for (name, bytes) in &package.files {
        if !name.ends_with(".json") {
            continue;
        }
        let text = std::str::from_utf8(bytes).unwrap();
        for secret in ["secret", "file-of-", "/tmp", "slotpilot.db"] {
            assert!(!text.contains(secret), "{secret} in {name}: {text}");
        }
        nothing_of_here(&serde_json::from_str(text).unwrap(), name);
    }
}

fn nothing_of_here(value: &Value, at: &str) {
    let is_id = |number: i64| (FIRST_ID..FIRST_ID + 10_000).contains(&number);
    match value {
        Value::Number(number) => {
            assert!(!number.as_i64().is_some_and(is_id), "{number} in {at}");
        }
        Value::String(text) => {
            assert!(!text.parse().is_ok_and(is_id), "{text} in {at}");
        }
        Value::Array(items) => items.iter().for_each(|item| nothing_of_here(item, at)),
        Value::Object(fields) => {
            for (name, value) in fields {
                nothing_of_here(value, &format!("{at}/{name}"));
            }
        }
        Value::Null | Value::Bool(_) => {}
    }
}

pub(in crate::series_package) fn photo(name: &str) -> Photo {
    Photo {
        image_type: ImageType::Png,
        // Another width, another picture.
        bytes: image_bytes(name.len() as u32, 1, image::ImageFormat::Png),
    }
}

/// A series with everything a series of drivers can have.
pub(in crate::series_package) struct Season {
    pub(in crate::series_package) club: Club,
    pub(in crate::series_package) series: SeriesId,
    pub(in crate::series_package) anna: DriverId,
    pub(in crate::series_package) guest: DriverId,
    /// Not in the series.
    pub(in crate::series_package) zora: DriverId,
    pub(in crate::series_package) gt3: CarId,
    /// A track of somebody else, with a day planned on it.
    pub(in crate::series_package) there: Uuid,
    /// The days in their order: driven, imported, open, cancelled.
    pub(in crate::series_package) days: [EveningId; 4],
    /// The result of another installation.
    pub(in crate::series_package) imported: ResultId,
}

impl Season {
    pub(in crate::series_package) fn new() -> Self {
        let club = Club::new();
        let db = &club.db;
        let (anna, bert) = (club.driver("Anna"), club.driver("Bert"));
        let (guest, zora) = (club.driver("Gustav"), club.driver("Zora"));
        let (gt3, unused) = (club.car("GT3"), club.car("Unused"));
        let mut input = DriverInput::named("Anna", "ANN");
        input.birth_date = Some(Some("1990-05-17".to_owned()));
        db.update_driver(anna, &input).unwrap();
        let mut input = DriverInput::named("Gustav", "GUS");
        input.guest = Some(true);
        db.update_driver(guest, &input).unwrap();
        db.set_preferred_car(anna, Some(gt3)).unwrap();
        db.set_preferred_car(zora, Some(unused)).unwrap();
        let photos = Photos::new(club.folder.path());
        photos.put(anna, &photo("face")).unwrap();
        photos.put(zora, &photo("other face")).unwrap();
        photos.cars().put(gt3, &photo("face")).unwrap();
        let melodies = Melodies::new(club.folder.path());
        melodies.save(anna, b"ID3 tune").unwrap();
        let logos = club.files.track_logos();
        let logo = TrackLogo::of("file-of-track").unwrap();
        logos.put(logo, &photo("own logo")).unwrap();

        let there = new_uuid();
        let foreign = ForeignTrack {
            uuid: there,
            name: "Over there".to_owned(),
            lanes: ResultTrack::of(&club.files.load().tracks[0]).lanes,
            as_of: Some("2026-12-01T00:00:00Z".to_owned()),
        };
        db.keep_foreign_track(&foreign).unwrap();
        (photos.foreign_tracks())
            .put(ForeignTrackLogo(there), &photo("their logo"))
            .unwrap();

        let series = club.series(SeriesKind::Drivers);
        let entrant = |driver: DriverId, car: Option<CarId>| EntrantInput {
            driver: driver.0,
            car: car.map(|car| car.0),
            team: None,
            co_drivers: Vec::new(),
        };
        db.set_series_entrants(series, &[entrant(anna, Some(gt3)), entrant(bert, None)])
            .unwrap();
        let race = TemplateSection {
            kind: SectionKind::Race,
            race_profile: "file-of-race".to_owned(),
        };
        db.set_series_plan(series, std::slice::from_ref(&race))
            .unwrap();

        // Practice, qualifying in two groups and a race in two heats.
        let driven = club.plan(
            series,
            EveningInput {
                name: "Opening".to_owned(),
                date: Some("2026-12-20".to_owned()),
                ..EveningInput::default()
            },
        );
        let both = [(anna, Some(gt3)), (guest, None)];
        db.save_result("practice-run", &result(ResultKind::Practice, &both))
            .unwrap();
        for group in [&both[..1], &both[1..], &both[..]] {
            db.save_result("quali-run", &result(ResultKind::Qualifying, group))
                .unwrap();
        }
        for number in [1, 2] {
            let result = heat(number, result(ResultKind::Heat, &both));
            db.save_result("race-run", &result).unwrap();
        }
        let whole = result(ResultKind::Meeting, &both);
        let whole = db.save_result("race-run", &whole).unwrap();
        db.set_run_name("race-run", Some("The final")).unwrap();
        let texts = CertificateTexts {
            event: "Opening".to_owned(),
            location: String::new(),
            date: String::new(),
            signature: String::new(),
        };
        db.set_result_certificate(whole, Some(&texts)).unwrap();
        club.drive(
            driven,
            &[
                (SectionKind::Practice, "file-of-quali", "practice-run"),
                (SectionKind::Qualifying, "file-of-quali", "quali-run"),
                (SectionKind::Race, "file-of-race", "race-run"),
            ],
        );

        // The race of another installation, a bracket, assigned by hand.
        let mut elsewhere = result(ResultKind::Meeting, &both);
        elsewhere.track = ResultTrack {
            uuid: Some(new_uuid()),
            ..ResultTrack::named("standard", "Far away")
        };
        elsewhere.race_profile.id = "standard-too".to_owned();
        elsewhere.bracket = serde_json::from_value(json!({"rounds": 1, "duels": [{
            "round": 1,
            "sides": [
                {"kind": "entrant", "driver": anna.0, "seed": 1, "laps": 2, "time_s": 8.1},
                {"kind": "entrant", "driver": guest.0, "seed": 2, "laps": 2, "time_s": 8.2},
            ],
            "winner": 0,
        }]}))
        .ok();
        assert!(elsewhere.bracket.is_some());
        let imported = db.save_imported_result("their-run", &elsewhere).unwrap();
        let assigned = club.plan(
            series,
            EveningInput {
                date: Some("2026-12-27".to_owned()),
                ..EveningInput::default()
            },
        );
        let round = db.evening(assigned).unwrap().unwrap().day.round.unwrap();
        db.assign_result(series, Some(RoundId(round.round)), imported)
            .unwrap();

        // Planned: one that follows the series, and one on a track of
        // somebody else that does not take place.
        let open = club.plan(
            series,
            EveningInput {
                date: Some("2027-01-10".to_owned()),
                ..EveningInput::default()
            },
        );
        let cancelled = club.plan(
            series,
            EveningInput {
                name: "Away".to_owned(),
                foreign_track: Some(Some(there.to_string())),
                entrants: Some(vec![entrant(bert, None)]),
                plan: Some(vec![race.clone(), race]),
                ..EveningInput::default()
            },
        );
        db.set_evening_cancelled(cancelled, true).unwrap();
        Self {
            series,
            anna,
            guest,
            zora,
            gt3,
            there,
            days: [driven, assigned, open, cancelled],
            imported,
            club,
        }
    }

    pub(in crate::series_package) fn write(&self) -> Package {
        self.club.write(self.series).unwrap()
    }

    pub(in crate::series_package) fn uuid(&self, item: impl crate::identity::Item) -> Uuid {
        self.club.db.uuid(item).unwrap().unwrap()
    }
}

/// The versions of everything in a package by its UUID.
fn versions(package: &Package) -> BTreeMap<Uuid, Versions> {
    fn of<T>(items: &[Item<T>]) -> impl Iterator<Item = (Uuid, Versions)> + '_ {
        items.iter().map(|item| (item.uuid, item.versions.clone()))
    }
    let says = &package.says;
    of(std::slice::from_ref(&says.series))
        .chain(of(&says.days))
        .chain(of(&says.drivers))
        .chain(of(&says.cars))
        .chain(of(&says.teams))
        .chain(of(&says.results))
        .collect()
}

#[test]
fn a_package_has_the_series_with_its_days_and_everybody_they_name() {
    let season = Season::new();
    let package = season.write();
    let says = &package.says;
    assert_eq!(says.series.uuid, season.uuid(season.series));
    let race = &says.series.content.plan[0];
    let (anna, guest) = (season.uuid(season.anna), season.uuid(season.guest));
    assert_eq!(says.series.content.entrants[0].driver, anna);
    assert_eq!(
        package.first_names(),
        BTreeSet::from(["Anna", "Bert", "Gustav"])
    );
    assert_eq!(says.cars.len(), 1, "not that of somebody else");
    assert_eq!(says.teams, []);

    let days: Vec<Uuid> = says.days.iter().map(|day| day.uuid).collect();
    let expected = season.days.map(|day| season.uuid(day));
    assert_eq!(days, expected);
    let [driven, assigned, open, cancelled] = &says.days[..] else {
        panic!("{} days", says.days.len());
    };
    let own = says.tracks.iter().find(|t| t.name == "Club track").unwrap();
    let day = &driven.content;
    assert_eq!(
        (day.name.as_str(), day.date.as_deref()),
        ("Opening", Some("2026-12-20"))
    );
    assert_eq!(day.track, Some(own.uuid));
    assert_eq!(day.plan, None, "its sections say it");
    let went = day.driven.as_ref().unwrap();
    let runs: Vec<_> = went
        .sections
        .iter()
        .map(|s| s.run.as_deref().unwrap())
        .collect();
    assert_eq!(runs, ["practice-run", "quali-run", "race-run"]);
    assert_eq!(went.sections[2].race_profile, race.race_profile);
    assert_eq!(went.sections[2].profile_name, "As it was");
    let counted = went.counted.as_ref().unwrap();
    assert_eq!(counted.race.as_deref(), Some("race-run"));
    let result = |uuid: Option<Uuid>| {
        let mut results = says.results.iter();
        results.find(|result| Some(result.uuid) == uuid).unwrap()
    };
    let final_race = result(day.race);
    assert_eq!(package.document(final_race).kind, ResultKind::Meeting);
    assert_eq!(final_race.content.name.as_deref(), Some("The final"));
    assert_eq!(
        final_race.content.certificate.as_ref().unwrap().event,
        "Opening"
    );
    assert_eq!(result(day.qualifying).content.run, "quali-run");

    assert_eq!(assigned.content.driven, None);
    assert_eq!(result(assigned.content.race).content.run, "their-run");
    assert_eq!(
        open.content,
        DayContent {
            name: String::new(),
            date: Some("2027-01-10".to_owned()),
            track: None,
            entrants: None,
            plan: None,
            cancelled: false,
            driven: None,
            race: None,
            qualifying: None,
        }
    );
    let day = &cancelled.content;
    assert!(day.cancelled);
    assert_eq!(day.track, Some(season.there));
    assert_eq!(day.plan.as_ref().unwrap().len(), 2);
    assert_eq!(
        day.entrants.as_ref().unwrap()[0].driver,
        package.driver("Bert").uuid
    );

    let anna_says = &package.driver("Anna").content;
    assert_eq!(anna_says.birth_date.as_deref(), Some("1990-05-17"));
    assert_eq!(anna_says.preferred_car, Some(season.uuid(season.gt3)));
    let face = anna_says.photo.as_ref().unwrap();
    assert_eq!(package.files[face], photo("face").bytes);
    assert_eq!(says.cars[0].content.photo.as_ref(), Some(face), "once");
    assert_eq!(
        package.files[anna_says.melody.as_ref().unwrap()],
        b"ID3 tune"
    );
    assert_eq!(package.driver("Gustav").uuid, guest);
    assert!(package.driver("Gustav").content.guest);
}

#[test]
fn every_run_of_a_day_goes_along_as_it_was_saved() {
    let season = Season::new();
    let package = season.write();
    let results = &package.says.results;
    let runs: Vec<_> = results.iter().map(|r| r.content.run.as_str()).collect();
    assert_eq!(
        runs,
        [
            "practice-run",
            "quali-run",
            "quali-run",
            "quali-run",
            "race-run",
            "race-run",
            "race-run",
            "their-run"
        ]
    );
    let heats: Vec<_> = results[4..7]
        .iter()
        .map(|r| package.document(r).heat.map(|heat| heat.number))
        .collect();
    assert_eq!(heats, [Some(1), Some(2), None]);
    let (anna, guest) = (season.uuid(season.anna), season.uuid(season.guest));
    let race = &results[6];
    assert_eq!(race.content.drivers, [Some(anna), Some(guest)]);
    assert_eq!(race.content.cars, [Some(season.uuid(season.gt3))]);
    let document = package.document(race);
    let ids: Vec<_> = document
        .entries
        .iter()
        .map(|e| e.driver.as_ref().unwrap().id)
        .collect();
    assert_eq!(ids, [1, 2]);
    // Saved without UUID and lanes, as 0.3.0 did: those of its profile.
    let own = package.says.days[0].content.track;
    assert_eq!(document.track.uuid, own);
    assert_eq!(document.track.lanes[0].length_cm, Some(1_240));

    let theirs = package.document(&results[7]);
    assert_eq!(theirs.track.name, "Far away");
    assert_eq!(theirs.track.id, theirs.track.uuid.unwrap().to_string());
    assert_eq!(theirs.track.lanes, []);
    assert_eq!(theirs.race_profile.id, "", "its id says nothing here");
    let bracket = serde_json::to_value(theirs.bracket.unwrap()).unwrap();
    assert_eq!(bracket["duels"][0]["sides"][1]["driver"], 2);
}

/// A result of before 0.4.0 says nothing of the lanes, and its track may
/// have fewer now: with those of today nobody would take the result.
#[test]
fn a_result_on_a_lane_the_track_has_no_more_gets_no_lanes() {
    let season = Season::new();
    let db = &season.club.db;
    let mut long_ago = result(ResultKind::Practice, &[(season.anna, None)]);
    long_ago.entries[0].lane = Some(6);
    let saved = db.run_results("practice-run").unwrap().remove(0);
    db.update_result(saved.id, &long_ago).unwrap();
    let package = season.write();
    let document = package.document(&package.says.results[0]);
    assert_eq!(document.track.lanes, []);
    assert_eq!(document.track.uuid, package.says.days[0].content.track);
}

#[test]
fn a_track_is_shown_as_its_own_installation_said_last() {
    let season = Season::new();
    let package = season.write();
    let track = |name: &str| {
        let mut tracks = package.says.tracks.iter();
        tracks.find(|track| track.name == name).unwrap()
    };
    assert_eq!(package.says.tracks.len(), 3);
    let own = track("Club track");
    assert_eq!(own.as_of.as_deref(), Some(NOW.created_at));
    assert_eq!(own.lanes[0].length_cm, Some(1_240));
    assert_eq!(
        package.files[own.logo.as_ref().unwrap()],
        photo("own logo").bytes
    );
    let there = track("Over there");
    assert_eq!(there.uuid, season.there);
    assert_eq!(there.as_of.as_deref(), Some("2026-12-01T00:00:00Z"));
    assert_eq!(
        package.files[there.logo.as_ref().unwrap()],
        photo("their logo").bytes
    );
    let far = track("Far away");
    assert_eq!((&far.as_of, &far.logo), (&None, &None));
}

#[test]
fn a_second_package_without_a_change_has_the_same_versions() {
    let season = Season::new();
    let first = season.write();
    let later = PackageStamp {
        app_version: "0.4.1",
        created_at: "2026-12-31T10:00:00Z",
    };
    let second = season.club.write_at(season.series, later).unwrap();
    assert_eq!(versions(&first), versions(&second));
    let names = |package: &Package| package.files.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&first), names(&second));

    // Only what was changed has a version more.
    let photos = Photos::new(season.club.folder.path());
    photos.put(season.anna, &photo("new face")).unwrap();
    let third = season.write();
    let changed: Vec<_> = versions(&third)
        .into_iter()
        .filter(|(uuid, now)| versions(&first)[uuid] != *now)
        .map(|(uuid, _)| uuid)
        .collect();
    assert_eq!(changed, [season.uuid(season.anna)]);
}

/// What a series names goes on being the same when it is deleted here: no
/// day and no result counts as changed by it.
#[test]
fn deleting_a_driver_or_a_profile_changes_nothing_that_names_it() {
    let season = Season::new();
    let first = season.write();
    let guest = season.uuid(season.guest);
    let club = &season.club;
    let photos = Photos::new(club.folder.path());
    club.db.delete_driver(season.guest, &photos).unwrap();
    club.files
        .delete(ProfileKind::Race, "file-of-quali")
        .unwrap();
    club.files
        .delete(ProfileKind::Track, "file-of-track")
        .unwrap();
    let second = season.write();
    assert!(!second.first_names().contains("Gustav"));
    assert_eq!(second.says.results[6].content.drivers[1], Some(guest));
    assert_eq!(second.says.race_profiles.len(), 1);
    let names: BTreeSet<_> = second.says.tracks.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        BTreeSet::from(["Club track", "Far away", "Over there"])
    );
    let days = |package: &Package| {
        let days = package.says.days.iter();
        days.map(|day| day.versions.clone()).collect::<Vec<_>>()
    };
    assert_eq!(days(&first), days(&second));
    assert_eq!(first.says.series.versions, second.says.series.versions);
}

#[test]
fn a_series_of_teams_brings_the_teams_with_their_drivers() {
    let club = Club::new();
    let (anna, bert, cleo) = (
        club.driver("Anna"),
        club.driver("Bert"),
        club.driver("Cleo"),
    );
    let team = TeamInput {
        name: "Red".to_owned(),
        short_name: "RED".to_owned(),
        spoken_name: Some("Rett".to_owned()),
        members: vec![bert, anna],
    };
    let red = club.db.create_team(&team).unwrap().id;
    let melodies = Melodies::new(club.folder.path()).teams();
    melodies.save(red, b"ID3 hymn").unwrap();
    let series = club.series(SeriesKind::Teams);
    let entrant = EntrantInput {
        driver: anna.0,
        car: None,
        team: Some(red.0),
        co_drivers: vec![cleo.0],
    };
    club.db.set_series_entrants(series, &[entrant]).unwrap();
    let day = club.plan(series, EveningInput::default());
    let mut race = result(ResultKind::Race, &[(anna, None)]);
    race.entries[0].team = Some(ResultTeam {
        id: Some(red.0),
        name: "Red".to_owned(),
        short_name: "RED".to_owned(),
    });
    club.db.save_result("race-run", &race).unwrap();
    club.drive(day, &[(SectionKind::Race, "file-of-race", "race-run")]);

    let package = club.write(series).unwrap();
    assert_eq!(
        package.first_names(),
        BTreeSet::from(["Anna", "Bert", "Cleo"])
    );
    let team = &package.says.teams[0];
    let uuid = |name: &str| package.driver(name).uuid;
    assert_eq!(team.content.members, [uuid("Bert"), uuid("Anna")]);
    assert_eq!(
        package.files[team.content.melody.as_ref().unwrap()],
        b"ID3 hymn"
    );
    let entrant = &package.says.series.content.entrants[0];
    assert_eq!(
        (entrant.team, &entrant.co_drivers[..]),
        (Some(team.uuid), &[uuid("Cleo")][..])
    );
    assert_eq!(package.says.results[0].content.teams, [Some(team.uuid)]);
}

#[test]
fn a_series_with_a_race_day_under_way_is_refused() {
    let season = Season::new();
    let open = season.days[2];
    let sections = [(SectionKind::Race, "file-of-race", "")];
    let mut evening = season.club.begin(open, &sections);
    let refused = season.club.write(season.series);
    assert!(matches!(refused, Err(PackageError::UnderWay)));
    evening.finish("2026-12-20T21:00:00Z".to_owned()).unwrap();
    season.club.db.save_evening(&evening).unwrap();
    season.write();
    let unknown = season.club.write(SeriesId(1));
    assert!(matches!(unknown, Err(PackageError::UnknownSeries)));
}

#[test]
fn a_result_nobody_can_read_is_left_out() {
    let season = Season::new();
    let db = &season.club.db;
    db.conn()
        .execute(
            "UPDATE results SET document = '{' WHERE id = ?1",
            [season.imported.0],
        )
        .unwrap();
    let package = season.write();
    assert_eq!(package.says.results.len(), 7);
    let race = package.says.days[1].content.race;
    assert_eq!(race, Some(season.uuid(season.imported)));
}

#[test]
fn a_series_with_too_much_is_refused() {
    let club = Club::new();
    let series = club.series(SeriesKind::Drivers);
    let days = vec![EveningInput::default(); 100];
    for _ in 0..=MAX_PACKAGE_DAYS / days.len() {
        club.db.plan_evenings(Some(series), &days).unwrap();
    }
    assert!(matches!(club.write(series), Err(PackageError::TooLarge)));
    // A photo larger than any saved here.
    let season = Season::new();
    let photos = Photos::new(season.club.folder.path());
    let large = Photo {
        image_type: ImageType::Png,
        bytes: vec![0; crate::photos::MAX_PHOTO_BYTES + 1],
    };
    photos.put(season.zora, &large).unwrap();
    season.write();
    photos.put(season.anna, &large).unwrap();
    let refused = season.club.write(season.series);
    assert!(matches!(refused, Err(PackageError::TooLarge)));
}
