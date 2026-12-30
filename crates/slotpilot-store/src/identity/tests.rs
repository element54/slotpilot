use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::json;

use super::*;
use crate::db::{FILE_NAME, OLDEST_VERSION, write_version};
use crate::entrants::EntrantInput;
use crate::evening::{Evening, EveningSection, SectionKind, SectionStatus, TemplateSection};
use crate::evening_plan::{EveningInput, EveningStart};
use crate::lap_log::DriveState;
use crate::results::RaceResult;
use crate::results::tests::sample;
use crate::roster_file::DriversFile;
use crate::series::{PointsScheme, RoundId, RoundInput, SeriesInput, TieBreak};
use crate::signups::{Decision, SignupCar, SignupInput};
use crate::{
    CarInput, CarsFile, CertificateTexts, DriverInput, DriverName, Melodies, Photos, Replace,
    TeamInput,
};

/// Long ago, so that a change since is told from it.
const BEFORE: &str = "2020-01-01T00:00:00Z";

/// A database with one item of each kind; the race day is a round of the
/// series, planned.
struct Club {
    db: Database,
    driver: DriverId,
    car: CarId,
    team: TeamId,
    series: SeriesId,
    day: EveningId,
    result: ResultId,
    folder: tempfile::TempDir,
}

fn cup() -> SeriesInput {
    SeriesInput {
        name: "Cup".to_owned(),
        scheme: PointsScheme::club(),
        ..SeriesInput::default()
    }
}

fn red(members: &[DriverId]) -> TeamInput {
    TeamInput {
        name: "Red".to_owned(),
        short_name: "RED".to_owned(),
        spoken_name: None,
        members: members.to_vec(),
    }
}

fn car(name: &str) -> CarInput {
    CarInput {
        name: name.to_owned(),
        ..CarInput::default()
    }
}

fn named(name: &str) -> EveningInput {
    EveningInput {
        name: name.to_owned(),
        ..EveningInput::default()
    }
}

fn race_section() -> EveningSection {
    EveningSection {
        kind: SectionKind::Race,
        race_profile: "laps-10".to_owned(),
        profile_name: "10 laps".to_owned(),
        status: SectionStatus::Pending,
        run: None,
    }
}

fn club() -> Club {
    let db = Database::open_in_memory().unwrap();
    let driver = db
        .create_driver(&DriverInput::named("Anna", "ANN"))
        .unwrap()
        .id;
    let series = SeriesId(db.create_series(&cup()).unwrap().id);
    Club {
        driver,
        car: db.create_car(&car("GT3")).unwrap().id,
        team: db.create_team(&red(&[driver])).unwrap().id,
        series,
        day: db.plan_evenings(Some(series), &[named("")]).unwrap()[0],
        result: db.save_result("r1", &sample()).unwrap(),
        db,
        folder: tempfile::tempdir().unwrap(),
    }
}

impl Club {
    fn photos(&self) -> Photos {
        Photos::new(self.folder.path())
    }

    fn uuid(&self, item: impl Item) -> Uuid {
        self.db.uuid(item).unwrap().expect("an item has a UUID")
    }

    fn round(&self) -> RoundId {
        let evening = self.db.evening(self.day).unwrap().unwrap();
        RoundId(evening.day.round.unwrap().round)
    }

    /// Puts the last change of `item` far back.
    fn age<I: Item>(&self, item: I) -> I {
        self.db.set_changed_at(item, Some(BEFORE)).unwrap();
        item
    }

    /// Whether `item` was changed since [`age`](Self::age).
    fn changed(&self, item: impl Item) -> bool {
        self.db.changed_at(item).unwrap().as_deref() != Some(BEFORE)
    }

    fn begin(&self, day: EveningId) -> Evening {
        let mut evening = self.db.evening(day).unwrap().unwrap();
        let start = EveningStart {
            at: "2026-12-30T18:00:00Z".to_owned(),
            sections: vec![race_section()],
            ..EveningStart::default()
        };
        self.db.begin_evening(&mut evening, start).unwrap();
        evening
    }

    fn finish(&self, mut evening: Evening) {
        evening.finish("2026-12-30T21:00:00Z".to_owned()).unwrap();
        self.db.save_evening(&evening).unwrap();
    }
}

/// Every UUID of its own in the database by kind and item.
pub(crate) fn uuids(db: &Database) -> HashMap<(String, i64), Uuid> {
    let mut statement = db
        .conn()
        .prepare("SELECT kind, item, uuid FROM item_uuids WHERE own")
        .unwrap();
    let rows = statement
        .query_map([], |row| {
            Ok(((row.get(0)?, row.get(1)?), uuid_column(row, 2)?))
        })
        .unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

/// How many drivers, cars, teams, series, evenings and results there are.
fn count_of_all(db: &Database) -> usize {
    let tables = ["drivers", "cars", "teams", "series", "evenings", "results"];
    let count = |table: &&str| -> usize {
        let sql = format!("SELECT count(*) FROM {table}");
        db.conn().query_row(&sql, [], |row| row.get(0)).unwrap()
    };
    tables.iter().map(count).sum()
}

pub(crate) fn assert_all_have_one(db: &Database) {
    let uuids = uuids(db);
    assert_eq!(uuids.len(), count_of_all(db));
    let distinct: HashSet<_> = uuids.values().collect();
    assert_eq!(distinct.len(), uuids.len());
    for uuid in uuids.values() {
        assert_eq!(uuid.get_version_num(), 4, "{uuid}");
        assert_eq!(uuid.get_variant(), ::uuid::Variant::RFC4122, "{uuid}");
    }
}

#[test]
fn whatever_is_made_has_a_random_uuid_of_its_own() {
    let club = club();
    let db = &club.db;
    db.save_imported_result("r2", &sample()).unwrap();
    db.plan_evenings(None, &[named("Alone")]).unwrap();
    let mut begun = Evening::new("Now", "2026-12-30T18:00:00Z".to_owned(), {
        vec![race_section()]
    });
    db.create_evening(&mut begun).unwrap();
    // A race without a round left makes one.
    let round = db.assign_result(club.series, None, club.result).unwrap();
    assert_eq!(round, club.round());
    let another = db.save_result("r3", &sample()).unwrap();
    db.assign_result(club.series, None, another).unwrap();
    assert_all_have_one(db);
    // Enough of them that a wrong digit would show.
    for index in 0..300 {
        db.create_car(&car(&format!("{index}"))).unwrap();
    }
    assert_all_have_one(db);
    assert!(db.changed_at(club.driver).unwrap().unwrap().as_str() > BEFORE);
    assert_eq!(db.uuid(DriverId(99)).unwrap(), None);
    assert_eq!(db.changed_at(DriverId(99)).unwrap(), None);
}

/// Every way a user changes an item: it is noted as changed, and nothing
/// else is but what is named; the UUID stays.
#[test]
fn every_change_is_noted_and_leaves_the_uuid() {
    type Change = fn(&Club);
    let driver: &[Change] = &[
        |club| {
            let guest = DriverInput {
                guest: Some(true),
                ..DriverInput::named("Anna", "ANN")
            };
            club.db.update_driver(club.driver, &guest).unwrap();
        },
        |club| {
            let date = DriverInput {
                birth_date: Some(Some("1987-05-03".to_owned())),
                ..DriverInput::named("Anna", "ANN")
            };
            club.db.update_driver(club.driver, &date).unwrap();
        },
        |club| {
            let car = Some(club.car);
            club.db.set_preferred_car(club.driver, car).unwrap();
        },
        |club| club.db.mark_changed(club.driver).unwrap(),
        |club| import_drivers(club, "Anna"),
    ];
    let car: &[Change] = &[
        |club| {
            club.db.update_car(club.car, &self::car("GT4")).unwrap();
        },
        |club| import_cars(club, "GT3"),
    ];
    let team: &[Change] = &[
        |club| {
            let blue = TeamInput {
                name: "Blue".to_owned(),
                ..red(&[club.driver])
            };
            club.db.update_team(club.team, &blue).unwrap();
        },
        |club| {
            club.db.update_team(club.team, &red(&[])).unwrap();
        },
    ];
    let series: &[Change] = &[
        |club| {
            let input = SeriesInput {
                tie_break: TieBreak::Shared,
                ..cup()
            };
            club.db.update_series(club.series, &input).unwrap();
        },
        |club| {
            club.db.set_series_closed(club.series, true).unwrap();
        },
        |club| {
            let plan = [TemplateSection {
                kind: SectionKind::Race,
                race_profile: "laps-10".to_owned(),
            }];
            club.db.set_series_plan(club.series, &plan).unwrap();
        },
        |club| {
            let anna = EntrantInput {
                driver: club.driver.0,
                car: None,
                team: None,
                co_drivers: Vec::new(),
            };
            club.db.set_series_entrants(club.series, &[anna]).unwrap();
        },
    ];
    let day: &[Change] = &[
        // Of the round only.
        |club| {
            club.db.update_day(club.day, &named("Final")).unwrap();
        },
        |club| {
            let input = RoundInput {
                date: Some("2027-01-08".to_owned()),
                ..RoundInput::default()
            };
            club.db.update_round(club.round(), &input).unwrap();
        },
        |club| {
            let round = Some(club.round());
            club.db
                .assign_result(club.series, round, club.result)
                .unwrap();
        },
        // Of the evening.
        |club| {
            let plan = EveningInput {
                plan: Some(Vec::new()),
                ..named("")
            };
            club.db.update_day(club.day, &plan).unwrap();
        },
        |club| club.db.set_evening_cancelled(club.day, true).unwrap(),
        |club| {
            club.begin(club.day);
        },
        |club| {
            club.db.take_out_of_series(club.day).unwrap();
        },
    ];
    let result: &[Change] = &[
        |club| {
            let corrected = RaceResult {
                ended_at: "2026-12-30T21:00:00Z".to_owned(),
                ..sample()
            };
            club.db.update_result(club.result, &corrected).unwrap();
        },
        |club| {
            club.db.set_run_name("r1", Some("Final")).unwrap();
        },
        |club| {
            let texts = CertificateTexts {
                event: "Winter cup".to_owned(),
                location: String::new(),
                date: String::new(),
                signature: String::new(),
            };
            club.db
                .set_result_certificate(club.result, Some(&texts))
                .unwrap();
        },
    ];
    let kinds = [driver, car, team, series, day, result];
    for (kind, changes) in kinds.iter().enumerate() {
        for (index, change) in changes.iter().enumerate() {
            let club = club();
            let before = uuids(&club.db);
            club.age(club.driver);
            club.age(club.car);
            club.age(club.team);
            club.age(club.series);
            club.age(club.day);
            club.age(club.result);
            change(&club);
            let changed = [
                club.changed(club.driver),
                club.changed(club.car),
                club.changed(club.team),
                club.changed(club.series),
                club.changed(club.day),
                club.changed(club.result),
            ];
            let wanted: [bool; 6] = std::array::from_fn(|other| other == kind);
            assert_eq!(changed, wanted, "change {index} of kind {kind}");
            assert_eq!(uuids(&club.db), before);
        }
    }
}

fn import_drivers(club: &Club, name: &str) {
    let file = json!({"format": "slotpilot.drivers", "version": 4,
        "drivers": [{"first_name": name, "short_name": "ANN"}]});
    let counts = club.db.import_drivers(
        &DriversFile::from_json(&file.to_string()).unwrap(),
        &Replace::new([name]),
        &HashMap::new(),
        &club.photos(),
        &Melodies::new(club.folder.path()),
    );
    assert_eq!(counts.unwrap().replaced, 1);
}

fn import_cars(club: &Club, name: &str) {
    let file = json!({"format": "slotpilot.cars", "version": 1, "cars": [{"name": name}]});
    let file = CarsFile::from_json(&file.to_string()).unwrap();
    let photos = club.photos().cars();
    let counts = club
        .db
        .import_cars(&file, &Replace::new([name]), &photos)
        .unwrap();
    assert_eq!(counts.replaced, 1);
}

#[test]
fn what_changes_nothing_is_no_change() {
    let club = club();
    club.db.set_run_name("r1", Some("Final")).unwrap();
    club.age(club.driver);
    club.age(club.team);
    club.age(club.series);
    club.age(club.day);
    club.age(club.result);
    let same = DriverInput::named("Anna", "ANN");
    club.db.update_driver(club.driver, &same).unwrap();
    club.db
        .update_team(club.team, &red(&[club.driver]))
        .unwrap();
    club.db.update_series(club.series, &cup()).unwrap();
    club.db.update_day(club.day, &named("")).unwrap();
    club.db.set_run_name("r1", Some("Final")).unwrap();
    // The lap log's own notes on a result.
    club.db.take_over_results(10, |_| false).unwrap();
    assert!(!club.changed(club.driver) && !club.changed(club.team));
    assert!(!club.changed(club.series) && !club.changed(club.day));
    assert!(!club.changed(club.result));
}

#[test]
fn what_goes_changes_what_it_was_part_of() {
    let club = club();
    let db = &club.db;
    db.set_preferred_car(club.driver, Some(club.car)).unwrap();
    let round = Some(club.round());
    db.assign_result(club.series, round, club.result).unwrap();
    club.age(club.driver);
    club.age(club.team);
    club.age(club.day);
    db.delete_car(club.car, &club.photos().cars()).unwrap();
    db.delete_result(club.result).unwrap();
    assert!(club.changed(club.driver) && club.changed(club.day));
    assert!(!club.changed(club.team));
    db.delete_driver(club.driver, &club.photos()).unwrap();
    assert!(club.changed(club.team));
}

#[test]
fn a_guest_who_becomes_a_driver_stays_who_they_are() {
    let club = club();
    let photos = club.photos();
    let desk = |name: &str, spoken: Option<&str>| {
        let token = format!("{name} {spoken:?}");
        let input = SignupInput {
            first_name: name.to_owned(),
            last_name: None,
            spoken_name: spoken.map(str::to_owned),
            car: SignupCar::None,
        };
        club.db.create_signup(&input, &token, 100).unwrap().id
    };
    let decide = |id, decision| {
        let signups = photos.signups();
        let made = club
            .db
            .decide_signup(id, decision, 200, &signups, &photos, &photos.cars());
        made.unwrap().unwrap()
    };
    let guest = decide(desk("Bert", None), Decision::Accept);
    let uuid = club.uuid(guest);
    let regular = DriverInput {
        guest: Some(false),
        ..DriverInput::named("Bert", "BER")
    };
    club.db.update_driver(guest, &regular).unwrap();
    assert_eq!(club.uuid(guest), uuid);
    // Merged with a driver there is, the driver gets what they lacked.
    let anna = club.uuid(club.age(club.driver));
    let merged = decide(desk("Anna", Some("Anni")), Decision::Merge(club.driver));
    assert_eq!((merged, club.uuid(merged)), (club.driver, anna));
    assert!(club.changed(club.driver));
    // Their photo too, which the database does not see.
    club.age(club.driver);
    let signup = desk("Anna", None);
    let png = crate::photos::tests::png();
    let owner = crate::signups::SignupPhoto::guest(signup);
    photos.signups().save(owner, &png).unwrap();
    decide(signup, Decision::Merge(club.driver));
    assert!(photos.find(club.driver).unwrap().is_some());
    assert!(club.changed(club.driver));
}

#[test]
fn an_item_made_from_another_installations_takes_its_uuid() {
    let club = club();
    let theirs = Uuid::from_u128(1);
    club.db.give_uuid(club.driver, theirs).unwrap();
    assert_eq!(club.uuid(club.driver), theirs);
    assert_eq!(club.db.item_of_uuid(theirs).unwrap(), Some(club.driver));
    assert!(club.db.further_uuids(club.driver).unwrap().is_empty());
    // Once more changes nothing; no other driver may have it.
    club.db.give_uuid(club.driver, theirs).unwrap();
    let bert = club.db.create_driver(&DriverInput::named("Bert", "BER"));
    let bert = bert.unwrap().id;
    let own = club.uuid(bert);
    let refused = club.db.give_uuid(bert, theirs);
    assert!(matches!(refused, Err(UuidError::Taken(id)) if id == club.driver.0));
    assert_eq!(club.uuid(bert), own, "refused: it keeps its own");
    // Another kind is something else.
    club.db.give_uuid(club.car, theirs).unwrap();
    assert_eq!(club.db.item_of_uuid(theirs).unwrap(), Some(club.car));
    assert_eq!(
        club.db.item_of_uuid::<TeamId>(theirs).unwrap(),
        None::<TeamId>
    );
    assert!(matches!(
        club.db.give_uuid(DriverId(99), Uuid::from_u128(2)),
        Err(UuidError::UnknownItem)
    ));
    // Every kind can be made so.
    let two = Uuid::from_u128(2);
    club.db.give_uuid(club.team, two).unwrap();
    club.db.give_uuid(club.series, two).unwrap();
    club.db.give_uuid(club.day, two).unwrap();
    club.db.give_uuid(club.result, two).unwrap();
    assert_eq!(club.uuid(club.day), two);
    assert_all_have_one_each(&club.db);
}

fn assert_all_have_one_each(db: &Database) {
    assert_eq!(uuids(db).len(), count_of_all(db));
}

#[test]
fn an_item_is_found_by_every_uuid_it_is_known_by() {
    let club = club();
    let db = &club.db;
    let bert = db
        .create_driver(&DriverInput::named("Bert", "BER"))
        .unwrap()
        .id;
    let own = club.uuid(club.driver);
    let [b, c, unknown] = [1, 2, 3].map(Uuid::from_u128);
    db.add_uuid(club.driver, b).unwrap();
    db.add_uuid(club.driver, c).unwrap();
    db.add_uuid(club.driver, c).unwrap();
    db.add_uuid(club.driver, own).unwrap();
    assert_eq!(db.further_uuids(club.driver).unwrap(), [b, c]);
    for known in [own, b, c] {
        assert_eq!(db.item_of_uuid(known).unwrap(), Some(club.driver));
    }
    assert_eq!(db.item_of_uuid::<DriverId>(unknown).unwrap(), None);
    let found = |uuids: &[Uuid]| db.items_of_uuids::<DriverId>(uuids).unwrap();
    assert_eq!(found(&[unknown, c, b, own]), [club.driver]);
    assert_eq!(found(&[c, club.uuid(bert)]), [club.driver, bert]);
    assert!(found(&[unknown]).is_empty());
    // One UUID is of one driver.
    for taken in [b, own] {
        let refused = db.add_uuid(bert, taken);
        assert!(matches!(refused, Err(UuidError::Taken(id)) if id == club.driver.0));
    }
    assert!(matches!(
        db.add_uuid(DriverId(99), unknown),
        Err(UuidError::UnknownItem)
    ));
    // Untied, it can be somebody else's; its own one stays.
    assert!(db.remove_uuid(club.driver, b).unwrap());
    assert!(!db.remove_uuid(club.driver, b).unwrap());
    assert!(!db.remove_uuid(club.driver, own).unwrap());
    db.add_uuid(bert, b).unwrap();
    assert_eq!(db.item_of_uuid(b).unwrap(), Some(bert));
    assert_eq!(
        db.dropped_from::<DriverId>(b, false).unwrap(),
        [club.driver]
    );
    assert!(db.dropped_from::<DriverId>(b, true).unwrap().is_empty());
    assert_eq!(db.deleted_here(ItemKind::Driver, b).unwrap(), None);
}

#[test]
fn a_dropped_uuid_is_remembered_until_it_is_one_again() {
    let club = club();
    let db = &club.db;
    let own = club.uuid(club.driver);
    let theirs = Uuid::from_u128(1);
    let dropped = || db.dropped_from::<DriverId>(theirs, true).unwrap();
    db.add_uuid(club.driver, theirs).unwrap();
    assert!(db.is_connected(club.driver).unwrap() && dropped().is_empty());
    for _ in 0..2 {
        db.disconnect(club.driver).unwrap();
        assert!(!db.is_connected(club.driver).unwrap());
        assert_eq!(db.item_of_uuid::<DriverId>(theirs).unwrap(), None);
        assert_eq!(db.uuid(club.driver).unwrap(), Some(own));
        assert_eq!(dropped(), [club.driver]);
    }
    db.add_uuid(club.driver, theirs).unwrap();
    assert!(dropped().is_empty());
    // It goes with the driver.
    db.disconnect(club.driver).unwrap();
    db.delete_driver(club.driver, &club.photos()).unwrap();
    assert!(dropped().is_empty());
}

#[test]
fn what_is_deleted_here_is_known_by_all_its_uuids() {
    let club = club();
    let db = &club.db;
    let own = club.uuid(club.driver);
    let further = Uuid::from_u128(1);
    db.add_uuid(club.driver, further).unwrap();
    db.delete_driver(club.driver, &club.photos()).unwrap();
    for uuid in [own, further] {
        assert!(db.deleted_here(ItemKind::Driver, uuid).unwrap().is_some());
        assert_eq!(db.deleted_here(ItemKind::Car, uuid).unwrap(), None);
        assert_eq!(db.item_of_uuid::<DriverId>(uuid).unwrap(), None);
    }
    // Made again from the other installation's, it is here again.
    let anna = db
        .create_driver(&DriverInput::named("Anna", "ANN"))
        .unwrap()
        .id;
    db.give_uuid(anna, own).unwrap();
    assert_eq!(db.deleted_here(ItemKind::Driver, own).unwrap(), None);
    assert!(
        db.deleted_here(ItemKind::Driver, further)
            .unwrap()
            .is_some()
    );

    let team = club.uuid(club.team);
    db.delete_team(club.team).unwrap();
    assert!(db.deleted_here(ItemKind::Team, team).unwrap().is_some());
    let car = club.uuid(club.car);
    db.delete_car(club.car, &club.photos().cars()).unwrap();
    assert!(db.deleted_here(ItemKind::Car, car).unwrap().is_some());
    // A run thrown away with its results.
    let result = club.uuid(club.result);
    db.forget_run("r1", DriveState::Discarded, None).unwrap();
    assert!(db.deleted_here(ItemKind::Result, result).unwrap().is_some());
    // A series with the days only planned; one that began stays.
    let more = [named("Second"), named("Third")];
    let days = db.plan_evenings(Some(club.series), &more).unwrap();
    club.finish(club.begin(days[0]));
    let [series, first, second] = [
        club.uuid(club.series),
        club.uuid(club.day),
        club.uuid(days[0]),
    ];
    let third = club.uuid(days[1]);
    db.delete_day(days[1]).unwrap();
    db.delete_series(club.series).unwrap();
    assert!(db.deleted_here(ItemKind::Series, series).unwrap().is_some());
    let day = |uuid| db.deleted_here(ItemKind::RaceDay, uuid).unwrap();
    assert!(day(first).is_some() && day(third).is_some());
    assert_eq!(day(second), None);
    assert_eq!(club.uuid(days[0]), second);
    assert_all_have_one_each(db);
}

#[test]
fn a_round_and_its_evening_are_one_race_day() {
    let club = club();
    let db = &club.db;
    // Out of the series and back in again.
    let uuid = club.uuid(club.day);
    db.update_day(club.day, &named("Opening")).unwrap();
    db.take_out_of_series(club.day).unwrap();
    db.put_in_series(club.day, club.series, None).unwrap();
    assert_eq!(club.uuid(club.day), uuid);
    let further = |day: EveningId| db.further_uuids(day).unwrap();
    assert!(further(club.day).is_empty(), "nobody else was there");
    assert_eq!(uuids(db).len(), count_of_all(db));

    // Another evening in the place of the one planned: whoever knows that
    // one finds it.
    let other = db.plan_evenings(None, &[named("Other")]).unwrap()[0];
    let own = club.uuid(other);
    let round = club.round();
    let sent = db.versions_to_send(club.day, "planned").unwrap();
    db.put_in_series(other, club.series, Some(round)).unwrap();
    assert_eq!(club.uuid(other), own);
    assert_eq!(further(other), [uuid]);
    // It went on from the one planned, so it is the newer one.
    let compared = db.changed_where(other, "other", &sent, "planned");
    assert_eq!(compared.unwrap(), ChangedWhere::Here);
    assert_eq!(db.item_of_uuid(uuid).unwrap(), Some(other));
    assert_eq!(db.deleted_here(ItemKind::RaceDay, uuid).unwrap(), None);

    // In the place of one that began, which stays with its own.
    club.finish(club.begin(other));
    let third = db.plan_evenings(None, &[named("Third")]).unwrap()[0];
    db.put_in_series(third, club.series, Some(round)).unwrap();
    assert!(further(third).is_empty());
    assert_eq!(db.item_of_uuid(own).unwrap(), Some(other));
    assert_eq!(db.item_of_uuid(uuid).unwrap(), Some(other));
    let of_round = db.evening_of_round(round).unwrap().unwrap();
    assert_eq!(of_round.id, third.0);
}

#[test]
fn a_step_that_fails_leaves_no_uuid_behind() {
    let club = club();
    let before = uuids(&club.db);
    let uuid = club.uuid(club.driver);
    let refused: Result<(), crate::RecordError> = club.db.atomically(|db| {
        db.create_car(&car("New"))?;
        db.delete_driver(club.driver, &club.photos())?;
        Err(crate::RecordError::NotFound)
    });
    assert!(refused.is_err());
    assert_eq!(uuids(&club.db), before);
    let deleted = club.db.deleted_here(ItemKind::Driver, uuid).unwrap();
    assert_eq!(deleted, None);
}

/// Opens the database of schema version `version` with data in it.
fn migrated(path: &Path, version: usize) -> Database {
    let fill = include_str!("../../tests/data/series-and-evenings.sql");
    let more = "INSERT INTO drivers (id, first_name, short_name) VALUES
            (1, 'Anna', 'ANN'), (2, 'Bert', 'BER');
        INSERT INTO cars (id, name) VALUES (3, 'GT3');
        INSERT INTO teams (id, name, short_name) VALUES (1, 'Red', 'RED');
        INSERT INTO team_members (team_id, position, driver_id) VALUES (1, 0, 1);";
    write_version(path, version, &format!("{fill}{more}"));
    Database::open(path).unwrap()
}

#[test]
fn everything_of_every_schema_version_gets_a_uuid() {
    let before = crate::db::tests::version_before(UUIDS);
    for version in OLDEST_VERSION..=before {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        let db = migrated(&path, version);
        assert_all_have_one(&db);
        assert!(uuids(&db).len() > 20, "{version}");
        // Nobody knows when it was changed, until it is changed again.
        let anna = DriverId(1);
        assert_eq!(db.changed_at(anna).unwrap(), None);
        db.update_driver(anna, &DriverInput::named("Anna Bo", "ANN"))
            .unwrap();
        assert!(db.changed_at(anna).unwrap().is_some());
        let given = uuids(&db);
        drop(db);
        let db = Database::open(&path).unwrap();
        assert_eq!(uuids(&db), given, "opened again they stay");
        assert_eq!(
            db.driver(anna).unwrap().unwrap().name,
            DriverName::new("Anna", Some("Bo"))
        );
        db.create_driver(&DriverInput::named("Cleo", "CLE"))
            .unwrap();
        assert_all_have_one(&db);
    }
}
