use slotpilot_import::{
    Car as SourceCar, Day, Entry, Group, Heat, HeatEnd, HeatEntry, HeatResult, Key, Lap, LocalDate,
    LocalDateTime, Model, Name, Points, PointsTable, Race, Role, RunKind, Session, Slot, Standing,
    StartIs, Stint, Suggestion, Template, Track, TrackKind,
};

use super::convert::{
    EntryRecord, LapRecord, LooseStint, RunRecord, SessionRecord, StintRecord, TrackRef, Who,
};
use super::rebuild::{RoundRecord, SeriesRecord};
use super::*;
use std::fs;
use std::sync::Arc;

use crate::activity::{ActivityQuery, ActivitySource, LaneLengths};
use crate::calendar::LocalTime;
use crate::drivers::DriverId;
use crate::lap_log::UsualLaps;
use crate::results::{
    RaceResult, ResultCar, ResultDriver, ResultId, ResultKind, ResultTeam, SavedResult,
};
use crate::series::{PointsScheme, RoundInput, SeriesId, SeriesInput, SeriesKind};
use crate::{PenaltyTarget, ResultCorrectionKind, StatisticsFilter, overview, with_practice};

/// A key made of `what`.
fn key(what: &str) -> Key {
    Key::parse(&hash(what)).expect("a hash is a key")
}

fn date(month: u8, day: u8) -> LocalDate {
    LocalDate::new(2021, month, day).expect("a day")
}

fn at(month: u8, day: u8, hour: u32, minute: u32) -> LocalDateTime {
    LocalDateTime::new(date(month, day), (hour * 60 + minute) * 60_000).expect("a time")
}

fn name(name: &str, role: Role) -> Name {
    Name {
        key: key(name),
        name: name.to_owned(),
        full_name: None,
        short_name: None,
        spoken_name: None,
        listed: false,
        starts: 1,
        laps: 1,
        days: None,
        suggestion: Suggestion {
            role,
            hints: Vec::new(),
        },
    }
}

/// `count` laps of `ms`, each a little slower.
fn stint(name: &str, what: &str, count: u32, ms: u32) -> Stint {
    let mut total = 0;
    let laps = (0..count).map(|index| {
        total += ms + index;
        Lap {
            number: index + 1,
            time_ms: ms + index,
            total_ms: Some(total),
            ended_at: None,
            place: Some(1),
        }
    });
    Stint {
        key: key(what),
        beginning: key(what),
        name: Some(name.to_owned()),
        car: Some("Red One".to_owned()),
        slot: Slot::Lane(1),
        crossed_start_ms: None,
        laps: laps.collect(),
    }
}

fn entry(race: &str, name: &str, place: u32, laps: u32) -> Entry {
    Entry {
        key: key(&format!("{race} {name}")),
        kind: RunKind::Race,
        name: Some(name.to_owned()),
        car: (place == 1).then(|| "Red One".to_owned()),
        lane: None,
        place: Some(place),
        laps,
        corrected_laps: None,
        total_ms: Some(laps * 10_100),
        best_ms: Some(10_000),
        stint: None,
    }
}

fn race(what: &str, ended_at: LocalDateTime, names: &[&str]) -> Race {
    let entries = (1..)
        .zip(names)
        .map(|(place, name)| entry(what, name, place, 11 - place));
    Race {
        key: key(what),
        track: Some("Oval".to_owned()),
        started_at: ended_at.minus_ms(120_000).expect("in range"),
        start_is: StartIs::Estimated,
        ended_at,
        entries: entries.collect(),
    }
}

fn track() -> Track {
    Track {
        key: key("Oval"),
        name: "Oval".to_owned(),
        listed: true,
        kind: Some(TrackKind::Analog),
        lanes: Some(2),
        lap_length_mm: Some(13_000),
        min_lap_ms: Some(3_000),
        inputs: Vec::new(),
        outputs: Vec::new(),
        races: 2,
        laps: 40,
    }
}

/// Two races, without lanes and single laps, and practice.
fn plain() -> Model {
    Model {
        names: vec![
            name("Ada Lap", Role::Driver),
            name("Bo", Role::Driver),
            name("Team Fast", Role::Team),
            name("Lane 1", Role::LeaveOut),
        ],
        cars: vec![SourceCar {
            key: key("Red One"),
            name: "Red One".to_owned(),
            listed: true,
        }],
        tracks: vec![track()],
        templates: vec![Template {
            key: key("ten laps"),
            content: key("ten laps content"),
            name: "Ten Laps".to_owned(),
            track: Some("Oval".to_owned()),
            lanes: vec![1, 2],
            end: HeatEnd {
                laps: Some(10),
                time_ms: None,
            },
            part_laps: false,
            qualifying: None,
            points: None,
            drivers: Vec::new(),
        }],
        points_tables: vec![PointsTable {
            key: key("points"),
            name: "Our points".to_owned(),
            points: Points {
                places: vec![7, 5],
                fastest_lap: 0,
                pole: 0,
            },
        }],
        races: vec![
            race("first", at(3, 6, 20, 0), &["Ada Lap", "Bo"]),
            race("second", at(7, 10, 20, 0), &["Bo", "Team Fast", "Lane 1"]),
        ],
        sessions: vec![Session {
            key: key("evening"),
            kind: Some(RunKind::Practice),
            track: Some("Oval".to_owned()),
            started_at: Some(at(3, 6, 18, 0)),
            stints: vec![stint("Ada Lap", "practice of Ada", 5, 9_000)],
        }],
        ..Model::default()
    }
}

/// The first race with its lanes and laps, and laps of nobody known.
fn detailed() -> Model {
    let mut model = plain();
    model.names.truncate(2);
    model.races.truncate(1);
    model.templates.clear();
    let entries = &mut model.races[0].entries;
    entries[0].lane = Some(1);
    entries[0].stint = Some(stint("Ada Lap", "race of Ada", 10, 10_000));
    entries[1].lane = Some(2);
    model.sessions.push(Session {
        key: key("thrown away"),
        kind: Some(RunKind::Race),
        track: Some("Oval".to_owned()),
        started_at: Some(at(3, 6, 19, 0)),
        stints: vec![stint("Bo", "thrown away of Bo", 3, 12_000)],
    });
    model
}

fn with_series(mut model: Model) -> Model {
    let standing = |name: &str, place, points| Standing {
        name: name.to_owned(),
        place: Some(place),
        laps: 11 - place,
        total_ms: Some(100_000),
        points,
    };
    let driven = |name: &str| HeatEntry {
        name: Some(name.to_owned()),
        car: None,
        lane: None,
        result: Some(HeatResult {
            finished: true,
            place: Some(1),
            laps: 10,
            total_ms: Some(100_000),
            best_ms: Some(10_000),
        }),
    };
    model.groups.push(Group {
        key: key("cup"),
        name: "Cup".to_owned(),
        days: vec![Day {
            key: key("cup day"),
            date: date(3, 6),
            heats: vec![Heat {
                group: 1,
                number: 1,
                race: Some(key("first")),
                entries: vec![driven("Ada Lap"), driven("Bo")],
            }],
            standings: vec![standing("Ada Lap", 1, 7), standing("Bo", 2, 5)],
        }],
    });
    model
}

fn everything() -> Choice {
    use ImportKind::*;
    Choice {
        kinds: [Names, Cars, Tracks, Templates, PointsTables, Races, Laps].into(),
        ..Choice::default()
    }
}

struct Club {
    dir: tempfile::TempDir,
    db: Database,
    profiles: ProfileDir,
    photos: Photos,
    melodies: Melodies,
    field: InField,
}

impl Club {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let profiles = ProfileDir::new(dir.path());
        profiles.create_defaults().expect("the first profiles");
        Self {
            db: Database::open(&dir.path().join("slotpilot.db")).expect("a database"),
            photos: Photos::new(dir.path()),
            melodies: Melodies::new(dir.path()),
            profiles,
            field: InField::default(),
            dir,
        }
    }

    fn files(&self) -> ImportFiles<'_> {
        ImportFiles {
            profiles: &self.profiles,
            photos: &self.photos,
            melodies: &self.melodies,
            chosen: ("standard", "laps-10"),
            field: &self.field,
        }
    }

    /// Imports, after making sure the preview says the same.
    fn import_as(&self, model: &Model, choice: &Choice) -> Applied {
        let before = self.state();
        let preview = self
            .db
            .preview_import(model, choice, self.files())
            .expect("a preview");
        assert_eq!(self.state(), before, "a preview leaves nothing");
        let applied = self
            .db
            .apply_import(
                model,
                choice,
                &ImportHead::default(),
                self.files(),
                &|_, _| {},
            )
            .expect("an import");
        assert_eq!(preview.report, applied.report);
        assert_eq!(preview.races, applied.races);
        applied
    }

    fn import(&self, model: &Model) -> Applied {
        self.import_as(model, &everything())
    }

    fn undo(&self, import: i64) -> Report {
        let preview = self
            .db
            .preview_undo(import, self.files())
            .expect("a preview");
        let report = self
            .db
            .undo_import(import, self.files(), &|_, _| {})
            .expect("taken back");
        assert_eq!(preview, report);
        report
    }

    /// All that imports may touch, without numbers given by chance.
    fn state(&self) -> Vec<String> {
        let mut state = Vec::new();
        for sql in [
            "SELECT 'driver', first_name, last_name FROM drivers",
            "SELECT 'team', name, '' FROM teams",
            "SELECT 'car', name, '' FROM cars",
            "SELECT 'points', name, scheme FROM points_schemes",
            "SELECT 'series', name, kind FROM series",
            "SELECT 'round', date, track_id FROM series_rounds",
            "SELECT 'drive', run, state || origin FROM lap_drives",
            "SELECT 'lap', d.run, json_array(entry, lane, number, l.laps, counted, time_ms,
                 clock_ms, l.ended_at) FROM laps AS l JOIN lap_drives AS d ON d.id = l.drive",
            "SELECT 'total', day, laps FROM lap_day_totals",
            "SELECT 'target', kind, key FROM import_targets",
        ] {
            let mut statement = self.db.conn().prepare(sql).expect("a query");
            let rows = statement
                .query_map([], |row| {
                    Ok((0..3)
                        .map(|column| format!("{:?}", row.get_ref(column)))
                        .collect::<String>())
                })
                .expect("rows");
            state.extend(rows.map(|row| row.expect("a row")));
        }
        for saved in self.db.results().expect("results") {
            let mut result = saved.result;
            for entry in &mut result.entries {
                entry.driver.iter_mut().for_each(|driver| driver.id = 0);
                entry.team.iter_mut().for_each(|team| team.id = None);
                entry.car.iter_mut().for_each(|car| car.id = 0);
            }
            state.push(json(&result));
        }
        for folder in ["tracks", "races"] {
            let files = std::fs::read_dir(self.dir.path().join(folder)).expect("a folder");
            state.extend(files.map(|file| format!("{:?}", file.expect("a file").file_name())));
        }
        state.sort();
        state
    }

    fn race_of(&self, what: &str) -> SavedResult {
        let run = rebuild::run_of(&format!("{}/race", key(what)));
        let runs: Option<i64> = self
            .db
            .conn()
            .query_row("SELECT id FROM results WHERE run = ?1", [run], |row| {
                row.get(0)
            })
            .ok();
        let id = crate::ResultId(runs.expect("the race is there"));
        self.db.result(id).expect("read").expect("there")
    }

    fn give_away_a_lap(&self, saved: &SavedResult) {
        let mut result = saved.result.clone();
        let entry = &result.entries[0];
        let target = PenaltyTarget {
            run: None,
            driver: entry.driver.as_ref().map(|driver| driver.id),
            lane: entry.lane,
        };
        result
            .correct(target, ResultCorrectionKind::AdjustLaps { laps: -2 })
            .expect("corrected");
        self.db.update_result(saved.id, &result).expect("saved");
    }

    fn laps_in_statistics(&self) -> usize {
        let results = self.db.results().expect("results");
        let facts = crate::with_practice(
            crate::run_facts(
                &results,
                20,
                &self.db.usual_laps(),
                &crate::OwnTracks::default(),
            ),
            self.db.past_practice().expect("practice"),
        );
        let all = overview(&facts, &StatisticsFilter::default());
        all.drivers.iter().map(|driver| driver.figures.laps).sum()
    }
}

fn tally(applied: &Applied, kind: ImportKind) -> Tally {
    applied.report.kinds.get(&kind).copied().unwrap_or_default()
}

fn laps_of(result: &RaceResult) -> Vec<usize> {
    result.entries.iter().map(|entry| entry.laps).collect()
}

#[test]
fn an_import_brings_drivers_teams_tracks_and_races() {
    let club = Club::new();
    let applied = club.import(&plain());
    assert_eq!(tally(&applied, ImportKind::Races).new, 2);
    assert_eq!(tally(&applied, ImportKind::Names).new, 3);
    assert_eq!(tally(&applied, ImportKind::Tracks).new, 1);
    let drivers = club.db.drivers().expect("drivers");
    let names: Vec<_> = drivers.iter().map(|driver| driver.name.full()).collect();
    assert_eq!(names, ["Ada Lap", "Bo"]);
    let teams = club.db.teams().expect("teams");
    assert_eq!(teams.len(), 1);
    assert!(teams[0].members.is_empty());

    let second = club.race_of("second").result;
    assert_eq!(laps_of(&second), [10, 9, 8]);
    assert!(second.entries[1].team.is_some() && second.entries[1].driver.is_none());
    let nobody = &second.entries[2];
    assert!(nobody.driver.is_none() && nobody.team.is_none());
    assert!(
        !json(&second).contains("Lane 1"),
        "a name left out is not kept"
    );
    let track = (club.profiles.load().tracks.into_iter())
        .find(|track| track.name == "Oval")
        .expect("a new track profile");
    assert_eq!(second.track.id, track.id);
    assert_eq!(track.lanes.len(), 2);
    assert!(
        track
            .devices
            .iter()
            .all(|device| device.id.as_str() == "simulator")
    );
}

#[test]
fn results_without_single_laps_count_their_laps_everywhere() {
    let club = Club::new();
    club.import(&plain());
    // 10 + 9, 10 + 9 + 8, and 5 of practice; a team's and nobody's laps are
    // of no driver.
    assert_eq!(club.db.laps_in_all().expect("laps"), 51);
    assert_eq!(club.laps_in_statistics(), 10 + 9 + 10 + 5);
}

#[test]
fn both_formats_make_the_same_in_either_order() {
    let (one, other) = (Club::new(), Club::new());
    one.import(&plain());
    let applied = one.import(&detailed());
    assert_eq!(tally(&applied, ImportKind::Races).completed, 1);
    assert_eq!(tally(&applied, ImportKind::Races).new, 0);
    other.import(&detailed());
    let applied = other.import(&plain());
    assert_eq!(tally(&applied, ImportKind::Races).there, 1);
    assert_eq!(tally(&applied, ImportKind::Races).new, 1);
    assert_eq!(one.state(), other.state());
    let first = one.race_of("first").result;
    assert_eq!(first.entries[0].lane, Some(1));
    assert_eq!(first.entries[0].lap_times_s.len(), 10);
}

#[test]
fn a_repeated_import_changes_nothing() {
    let club = Club::new();
    club.import(&plain());
    club.import(&detailed());
    let state = club.state();
    for model in [plain(), detailed(), plain()] {
        let applied = club.import(&model);
        assert_eq!(applied.report.laps, 0);
        assert!(
            applied
                .races
                .values()
                .all(|status| *status == Status::There)
        );
    }
    assert_eq!(club.state(), state);
}

/// What is imported has UUIDs as if made by hand; imported again, nothing of
/// it is changed, and taken back it is deleted here.
#[test]
fn an_import_keeps_the_uuids_consistent() {
    let club = Club::new();
    let first = club.import(&with_series(plain()));
    crate::identity::tests::assert_all_have_one(&club.db);
    let uuids = crate::identity::tests::uuids(&club.db);
    let result = club.db.results().expect("results")[0].id;
    let result = club.db.uuid(result).expect("a UUID").expect("a result");
    let long_ago = "UPDATE items SET changed_at = '2020-01-01T00:00:00Z'";
    club.db.conn().execute(long_ago, []).expect("set back");
    let second = club.import(&with_series(plain()));
    assert_eq!(crate::identity::tests::uuids(&club.db), uuids);
    let changed: i64 = club
        .db
        .conn()
        .query_row(
            "SELECT count(*) FROM items WHERE changed_at > '2021'",
            [],
            |row| row.get(0),
        )
        .expect("a count");
    assert_eq!(changed, 0);
    // The second one still brings it.
    club.undo(first.import);
    let deleted = || club.db.deleted_here(crate::ItemKind::Result, result);
    assert_eq!(deleted().expect("read"), None);
    club.undo(second.import);
    crate::identity::tests::assert_all_have_one(&club.db);
    assert!(deleted().expect("read").is_some());
}

#[test]
fn imports_are_taken_back_in_any_order() {
    let club = Club::new();
    let empty = club.state();
    for last_first in [true, false] {
        let first = club.import(&plain());
        let of_plain = club.state();
        let second = club.import(&detailed());
        let both = club.state();
        if last_first {
            club.undo(second.import);
            assert_eq!(club.state(), of_plain);
            club.undo(first.import);
        } else {
            club.undo(first.import);
            let left = club.state();
            assert_ne!(left, both);
            let alone = Club::new();
            alone.import(&detailed());
            assert_eq!(left, alone.state());
            club.undo(second.import);
        }
        assert_eq!(club.state(), empty);
        assert!(club.db.imports().expect("imports").is_empty());
    }
}

#[test]
fn a_corrected_result_is_not_overwritten() {
    let club = Club::new();
    club.import(&plain());
    club.give_away_a_lap(&club.race_of("first"));
    let applied = club.import(&detailed());
    assert_eq!(applied.races[key("first").as_str()], Status::Changed);
    let kept = club.race_of("first").result;
    assert_eq!(kept.entries.iter().map(|entry| entry.laps).max(), Some(9));
    assert!(kept.entries[0].lap_times_s.is_empty());
}

#[test]
fn a_penalty_taken_back_keeps_a_named_best_lap_and_the_result_changed() {
    let club = Club::new();
    let first = club.import(&plain());
    let again = club.import(&plain());
    assert_eq!(again.races[key("first").as_str()], Status::There);
    let saved = club.race_of("first");
    let mut result = saved.result.clone();
    let entry = &result.entries[0];
    let target = PenaltyTarget {
        run: None,
        driver: entry.driver.as_ref().map(|driver| driver.id),
        lane: entry.lane,
    };
    let out = crate::ResultPenaltyKind::Disqualified {};
    let id = result.give_penalty(target, out, None).expect("given");
    result.revoke_penalty(id).expect("taken back");
    assert_eq!(result.entries, saved.result.entries);
    club.db.update_result(saved.id, &result).expect("saved");
    // The penalty is still told of, so the result is not what was brought.
    let applied = club.import(&detailed());
    assert_eq!(applied.races[key("first").as_str()], Status::Changed);
    assert_eq!(club.race_of("first").result, result);
    for import in [applied.import, again.import, first.import] {
        club.undo(import);
    }
    assert!(club.db.results().expect("results").is_empty());
    // Brought again, it is as it was at first.
    let applied = club.import(&plain());
    assert_eq!(applied.races[key("first").as_str()], Status::New);
    assert_eq!(
        club.race_of("first").result.entries[0].best_lap_s,
        Some(10.0)
    );
    let applied = club.import(&plain());
    assert_eq!(applied.races[key("first").as_str()], Status::There);
}

#[test]
fn taking_back_tells_of_corrections_that_go() {
    let club = Club::new();
    let first = club.import(&plain());
    club.give_away_a_lap(&club.race_of("first"));
    let report = club.undo(first.import);
    let races = report.kinds[&ImportKind::Races];
    assert_eq!((races.removed, races.changed), (2, 1));
}

#[test]
fn a_deleted_result_stays_deleted_unless_chosen_again() {
    let club = Club::new();
    club.import(&plain());
    let first = club.race_of("first");
    club.db.delete_result(first.id).expect("deleted");
    let applied = club.import(&detailed());
    assert_eq!(applied.races[key("first").as_str()], Status::Deleted);
    let choice = Choice {
        again: [key("first").to_string()].into(),
        ..everything()
    };
    let applied = club.import_as(&plain(), &choice);
    assert_eq!(applied.races[key("first").as_str()], Status::New);
    assert_eq!(club.race_of("first").result.entries.len(), 2);
}

#[test]
fn profiles_imported_before_they_had_uuids_are_still_taken_back() {
    let club = Club::new();
    let import = club.import(&plain()).import;
    // As 0.3.0 left them: files without a UUID, and a hash of those.
    let mut targets = 0;
    for (kind, folder) in [("track", "tracks"), ("template", "races")] {
        let mut made = (club.db.conn())
            .prepare("SELECT target, written FROM import_targets WHERE kind = ?1")
            .expect("a query");
        let made = made.query_map([kind], |row| Ok((row.get(0)?, row.get(1)?)));
        let made: Vec<(String, String)> =
            made.expect("rows").map(|row| row.expect("one")).collect();
        for (id, written) in made {
            let path = club.dir.path().join(folder).join(format!("{id}.json"));
            let text = fs::read_to_string(&path).expect("its file");
            let old: String = (text.split_inclusive('\n'))
                .filter(|line| !line.contains("\"uuid\""))
                .collect();
            assert_ne!(old, text);
            assert_eq!(hash(&old), written);
            fs::write(&path, old).expect("written");
            targets += 1;
        }
    }
    assert!(targets > 0);
    club.profiles.load();
    let report = club.undo(import);
    assert!(report.kept.is_empty(), "{:?}", report.kept);
}

#[test]
fn a_renamed_driver_keeps_the_name() {
    let club = Club::new();
    club.import(&plain());
    let ada = club.db.drivers().expect("drivers").remove(0);
    let mut input = driver_named("Ada", Some("Lovelap"));
    input.short_name.clone_from(&ada.short_name);
    club.db.update_driver(ada.id, &input).expect("renamed");
    let applied = club.import(&detailed());
    assert_eq!(tally(&applied, ImportKind::Names).new, 0);
    let drivers = club.db.drivers().expect("drivers");
    assert_eq!(drivers.len(), 2);
    assert!(
        drivers
            .iter()
            .any(|driver| driver.name.full() == "Ada Lovelap")
    );
}

fn driver_named(first: &str, last: Option<&str>) -> crate::DriverInput {
    crate::DriverInput {
        first_name: first.to_owned(),
        last_name: last.map(str::to_owned),
        short_name: "ABC".to_owned(),
        spoken_name: None,
        birth_date: None,
        guest: Some(false),
    }
}

#[test]
fn what_is_used_or_changed_since_stays_and_is_named() {
    let club = Club::new();
    let first = club.import(&plain());
    let drivers = club.db.drivers().expect("drivers");
    let bo = drivers.iter().find(|driver| driver.name.full() == "Bo");
    let bo: DriverId = bo.expect("Bo").id;
    club.db
        .create_team(&crate::TeamInput {
            name: "Our own".to_owned(),
            short_name: "OWN".to_owned(),
            spoken_name: None,
            members: vec![bo],
        })
        .expect("a team");
    let ada = drivers.iter().find(|driver| driver.id != bo).expect("Ada");
    club.db
        .update_driver(ada.id, &driver_named("Ada", Some("Lovelap")))
        .expect("renamed");
    let report = club.undo(first.import);
    let kept: Vec<_> = report
        .kept
        .iter()
        .map(|kept| (kept.name.as_str(), kept.because))
        .collect();
    assert_eq!(
        kept,
        [
            ("Ada Lovelap", KeptBecause::Changed),
            ("Bo", KeptBecause::Used)
        ]
    );
    assert_eq!(club.db.drivers().expect("drivers").len(), 2);
    // Imported again, they are recognised.
    let again = club.import(&plain());
    assert_eq!(tally(&again, ImportKind::Names).there, 2);
    assert_eq!(club.db.drivers().expect("drivers").len(), 2);
}

#[test]
fn names_are_mapped_as_chosen_and_proposed_so_again() {
    let club = Club::new();
    let own = club
        .db
        .create_driver(&driver_named("Beau", None))
        .expect("a driver");
    let bo = key("Bo").to_string();
    let choice = Choice {
        names: [
            (bo.clone(), NameTarget::ExistingDriver { driver: own.id.0 }),
            (
                key("Team Fast").to_string(),
                NameTarget::SameAs { name: bo.clone() },
            ),
        ]
        .into(),
        ..everything()
    };
    let first = club.import_as(&plain(), &choice);
    let second = club.race_of("second").result;
    let driver = |index: usize| second.entries[index].driver.as_ref().map(|d| d.id);
    assert_eq!((driver(0), driver(1)), (Some(own.id.0), Some(own.id.0)));
    assert!(club.db.teams().expect("teams").is_empty());
    let model = plain();
    let drivers = club.db.drivers().expect("drivers");
    let proposal = club
        .db
        .propose_name(&model.names[1], &model, &drivers, &[])
        .expect("a proposal");
    assert!(proposal.known);
    assert_eq!(
        proposal.target,
        NameTarget::ExistingDriver { driver: own.id.0 }
    );
    // A driver the import did not make stays, unnamed.
    let report = club.undo(first.import);
    assert!(report.kept.is_empty());
    assert_eq!(club.db.drivers().expect("drivers").len(), 1);
}

#[test]
fn a_choice_that_makes_no_sense_is_refused_and_leaves_nothing() {
    let club = Club::new();
    let before = club.state();
    let same = |of: &str, name: &str| {
        (
            key(of).to_string(),
            NameTarget::SameAs {
                name: key(name).to_string(),
            },
        )
    };
    let oval = key("Oval").to_string();
    let choices = [
        (
            Choice {
                names: [same("Bo", "Ada Lap"), same("Ada Lap", "Bo")].into(),
                ..everything()
            },
            ChoiceProblem::NameCircle,
        ),
        (
            Choice {
                names: [same("Nobody", "Bo")].into(),
                ..everything()
            },
            ChoiceProblem::UnknownKey,
        ),
        (
            Choice {
                from: Some("2021-02-30".to_owned()),
                ..everything()
            },
            ChoiceProblem::NoDay,
        ),
        (
            Choice {
                tracks: [(oval.clone(), TrackTarget::NameOnly {})].into(),
                records: [(oval.clone(), 3_000)].into(),
                ..everything()
            },
            ChoiceProblem::Records,
        ),
        (
            Choice {
                tracks: [(
                    oval,
                    TrackTarget::Existing {
                        track: "nowhere".to_owned(),
                    },
                )]
                .into(),
                ..everything()
            },
            ChoiceProblem::UnknownTrack,
        ),
    ];
    for (choice, expected) in choices {
        let head = ImportHead::default();
        let refused = club
            .db
            .apply_import(&plain(), &choice, &head, club.files(), &|_, _| {});
        assert!(
            matches!(refused, Err(DataImportError::Choice(problem)) if problem == expected),
            "{expected:?}"
        );
        assert_eq!(club.state(), before);
    }
}

#[test]
fn period_drivers_and_single_races_narrow_the_choice() {
    let first = key("first").to_string();
    let second = key("second").to_string();
    for (choice, expected) in [
        (
            Choice {
                from: Some("2021-03-07".to_owned()),
                ..everything()
            },
            &second,
        ),
        (
            Choice {
                to: Some("2021-03-06".to_owned()),
                ..everything()
            },
            &first,
        ),
        (
            Choice {
                without: [second.clone()].into(),
                ..everything()
            },
            &first,
        ),
        (
            Choice {
                drivers: [key("Ada Lap").to_string()].into(),
                ..everything()
            },
            &first,
        ),
    ] {
        let club = Club::new();
        let applied = club.import_as(&plain(), &choice);
        assert_eq!(applied.races.keys().collect::<Vec<_>>(), [expected]);
    }
}

#[test]
fn laps_count_for_records_only_as_chosen() {
    let model = detailed();
    let record_of = |choice: &Choice| {
        let club = Club::new();
        club.import_as(&model, choice);
        let track = club.race_of("first").result.track.id;
        let results = club.db.results().expect("results");
        crate::track_record(&results, &track)
    };
    assert_eq!(record_of(&everything()), None);
    let with = |ms| Choice {
        records: [(key("Oval").to_string(), ms)].into(),
        ..everything()
    };
    // Practice was faster, but never counts.
    assert_eq!(record_of(&with(3_000)), Some(10.0));
    assert_eq!(record_of(&with(10_005)), Some(10.005));
}

#[test]
fn a_best_lap_counts_without_lap_times() {
    let club = Club::new();
    let choice = Choice {
        records: [(key("Oval").to_string(), 3_000)].into(),
        ..everything()
    };
    club.import_as(&plain(), &choice);
    let race = club.race_of("first");
    let entry = &race.result.entries[0];
    assert!(entry.lap_times_s.is_empty());
    let (driver, best) = (entry.driver.as_ref().expect("a driver").id, 10.0);
    assert_eq!(entry.best_lap_s, Some(best));
    let results = club.db.results().expect("results");
    let track = &race.result.track.id;
    assert_eq!(crate::track_record(&results, track), Some(best));
    let runs = crate::run_facts(
        &results,
        50,
        &UsualLaps::default(),
        &crate::OwnTracks::default(),
    );
    let all = crate::StatisticsFilter::default();
    let page = crate::driver_statistics(&runs, &all, driver, None).expect("the driver");
    let laps = page.best_laps.iter();
    let on_track: Vec<f64> = laps
        .filter(|lap| lap.track.id == *track)
        .map(|lap| lap.time_s)
        .collect();
    assert_eq!(on_track, [best]);
}

#[test]
fn records_can_be_chosen_later_and_taken_back_alone() {
    let club = Club::new();
    let model = detailed();
    club.import(&model);
    let counts = || club.race_of("first").counts_for_records();
    assert!(!counts());
    let choice = Choice {
        records: [(key("Oval").to_string(), 3_000)].into(),
        ..everything()
    };
    let second = club.import_as(&model, &choice);
    assert!(counts());
    club.undo(second.import);
    assert!(!counts());
}

#[test]
fn day_totals_of_deleted_laps_go_with_their_import() {
    let club = Club::new();
    club.import(&plain());
    let kept = club.db.laps_in_all().expect("laps");
    let second = club.import(&detailed());
    let run: String = rebuild::run_of(key("thrown away").as_str());
    let begun: i64 = club
        .db
        .conn()
        .query_row(
            "SELECT started_at FROM lap_drives WHERE run = ?1",
            [run],
            |row| row.get(0),
        )
        .expect("the drive");
    let gone = club
        .db
        .delete_laps(begun, begun + 1, 1_000)
        .expect("deleted");
    assert_eq!(gone.map(|gone| gone.laps), Some(3));
    assert_eq!(club.db.laps_in_all().expect("laps"), kept + 3);
    club.undo(second.import);
    assert_eq!(club.db.laps_in_all().expect("laps"), kept);
}

#[test]
fn a_race_day_becomes_a_round_only_if_the_points_fit() {
    let series = |model: &Model| {
        let club = Club::new();
        let mut choice = everything();
        choice.kinds.insert(ImportKind::Series);
        let applied = club.import_as(model, &choice);
        let all = club.db.series_list().expect("series");
        let empty = club.undo(applied.import);
        assert!(empty.kept.is_empty());
        assert!(club.db.series_list().expect("series").is_empty());
        (all, applied.report.notes)
    };
    let fits = with_series(plain());
    let (made, _) = series(&fits);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].rounds.len(), 1);
    assert_eq!(made[0].rounds[0].date.as_deref(), Some("2021-03-06"));

    let mut other = fits.clone();
    other.groups[0].days[0].standings[1].points = 6;
    let (made, notes) = series(&other);
    assert!(made.is_empty());
    assert!(notes.iter().any(|note| note.what == Misfit::DayPoints));

    // Not asked for, not made.
    let club = Club::new();
    club.import(&fits);
    assert!(club.db.series_list().expect("series").is_empty());
}

#[test]
fn the_overall_result_of_a_day_counts_no_laps_of_its_own() {
    let club = Club::new();
    let mut choice = everything();
    choice.kinds.insert(ImportKind::Series);
    club.import_as(&with_series(plain()), &choice);
    let days = club.db.results().expect("results");
    assert!(
        days.iter()
            .any(|saved| saved.result.kind == ResultKind::Meeting)
    );
    assert_eq!(club.db.laps_in_all().expect("laps"), 51);
    assert_eq!(club.laps_in_statistics(), 34);

    // Its series counts the heats: 10 and 9 laps of the first race.
    let series = club.db.series_list().expect("series")[0].id;
    let runs = club.db.series_runs(SeriesId(series)).expect("runs");
    let filter = crate::StatisticsFilter {
        runs: Some(runs.into_iter().collect()),
        ..crate::StatisticsFilter::default()
    };
    let drivers = crate::overview(
        &crate::run_facts(
            &days,
            50,
            &UsualLaps::default(),
            &crate::OwnTracks::default(),
        ),
        &filter,
    )
    .drivers;
    let laps: Vec<usize> = drivers.iter().map(|row| row.figures.laps).collect();
    assert_eq!(laps, [10, 9]);
}

#[test]
fn the_past_is_activity_of_the_track() {
    let club = Club::new();
    // The track is known only by its name, and that its laps were 13 m.
    let mut choice = everything();
    choice.kinds.remove(&ImportKind::Tracks);
    let time = LocalTime::of_this_computer();
    let activity = |club: &Club| {
        let facts = with_practice(
            crate::run_facts(
                &club.db.results().expect("results"),
                20,
                &club.db.usual_laps(),
                &crate::OwnTracks::default(),
            ),
            club.db.past_practice().expect("practice"),
        );
        let laps = club.db.lap_sums(&time).expect("laps");
        let source = ActivitySource::new(Arc::new(facts), laps, &time);
        source.activity(&ActivityQuery::default(), &LaneLengths::default(), &time)
    };
    club.import_as(&detailed(), &choice);
    let past = activity(&club);
    // 10 + 9 of the race, 5 of practice and 3 thrown away.
    let totals = past.totals;
    let numbers = (totals.laps, totals.races, totals.race_days, totals.drivers);
    assert_eq!(numbers, (27, 1, 1, 2));
    assert_eq!(totals.distance.mm, Some(27 * 13_000));
    assert!(!totals.distance.approximate);
    let laps: Vec<_> = past.most_laps.iter().map(|row| row.laps).collect();
    assert_eq!(laps, [15, 9]);
    assert_eq!(past.course.points.len(), 1);
    assert_eq!(past.course.points[0].period, "2021-03");
    assert_eq!(past.course.points[0].training, 5);
    assert_eq!(past.course.points[0].races, 22);

    // Without lanes the length is only about right, also of laps deleted.
    let club = Club::new();
    club.import_as(&plain(), &choice);
    let past = activity(&club);
    assert_eq!(past.totals.laps, 51);
    assert_eq!(past.totals.races, 2);
    assert_eq!(past.totals.distance.mm, Some(51 * 13_000));
    assert!(past.totals.distance.approximate);
    while (club.db.delete_laps(0, i64::MAX, 1_000).expect("deleted")).is_some() {}
    assert_eq!(activity(&club).totals.distance, past.totals.distance);
}

#[test]
fn laps_whose_day_is_lost_are_told_not_taken() {
    let club = Club::new();
    let mut model = plain();
    model.sessions[0].started_at = None;
    let applied = club.import(&model);
    let lost = (applied.report.notes.iter()).find(|note| note.what == Misfit::LapsWithoutSession);
    assert_eq!(lost.map(|note| note.count), Some(5));
    assert_eq!(club.db.laps_in_all().expect("laps"), 46);
}

#[test]
fn a_failure_leaves_neither_rows_nor_files() {
    let club = Club::new();
    let before = club.state();
    club.db
        .conn()
        .execute_batch(
            "CREATE TEMP TRIGGER fail BEFORE INSERT ON results
             BEGIN SELECT RAISE(ABORT, 'no'); END",
        )
        .expect("a trigger");
    let failed = club.db.apply_import(
        &plain(),
        &everything(),
        &ImportHead::default(),
        club.files(),
        &|_, _| {},
    );
    assert!(failed.is_err());
    assert_eq!(club.state(), before);
}

/// Makes the record of `key` that `import` brought unreadable.
fn damage(club: &Club, import: i64, kind: &str, key: &str) {
    let damaged = club.db.conn().execute(
        "UPDATE import_records SET content = '{\"old\":1}'
         WHERE import = ?1 AND kind = ?2 AND key = ?3",
        params![import, kind, key],
    );
    assert_eq!(damaged.expect("an update"), 1, "{kind}");
}

#[test]
fn a_damaged_record_stops_everything_but_taking_back_its_import() {
    let with_series_too = Choice {
        kinds: [everything().kinds, [ImportKind::Series].into()]
            .into_iter()
            .flatten()
            .collect(),
        ..everything()
    };
    let mut later = detailed();
    later.templates = plain().templates;
    later.templates[0].key = key("another");
    later.templates[0].name = "Another".to_owned();
    later.templates[0].content = key("another content");
    let race = |what: &str| format!("{}/race", key(what));
    for (kind, of) in [
        ("result", race("second")),
        ("result", format!("{}/day", key("cup day"))),
        ("session", key("evening").to_string()),
        ("series", key("cup").to_string()),
        ("round", key("cup day").to_string()),
    ] {
        let club = Club::new();
        let first = club.import_as(&with_series(plain()), &with_series_too);
        let second = club.import(&detailed());
        damage(&club, first.import, kind, &of);
        let before = club.state();
        let head = ImportHead::default();
        let files = club.files();
        let outcomes = [
            club.db
                .preview_import(&later, &everything(), files)
                .map(drop),
            club.db
                .apply_import(&later, &everything(), &head, files, &|_, _| {})
                .map(drop),
            club.db.preview_undo(second.import, files).map(drop),
            club.db
                .undo_import(second.import, files, &|_, _| {})
                .map(drop),
        ];
        for outcome in outcomes {
            assert!(
                matches!(&outcome, Err(DataImportError::Damaged { import, .. })
                    if *import == first.import),
                "{kind}: {outcome:?}"
            );
        }
        assert_eq!(club.state(), before, "{kind}");
        // Its own records are gone before the others are read.
        let races = club.undo(first.import).kinds[&ImportKind::Races];
        assert_eq!((races.removed, races.changed), (1, 0), "{kind}");
        club.undo(second.import);
        assert_eq!(club.state(), Club::new().state(), "{kind}");
    }
}

#[test]
fn a_result_that_cannot_be_read_is_left_alone_and_told_of() {
    let club = Club::new();
    let first = club.import(&plain());
    let saved = club.race_of("first");
    let document = |id: i64| -> String {
        let sql = "SELECT document FROM results WHERE id = ?1";
        let row = club.db.conn().query_row(sql, [id], |row| row.get(0));
        row.expect("a result")
    };
    let sql = "UPDATE results SET document = '{\"old\":1}' WHERE id = ?1";
    club.db.conn().execute(sql, [saved.id.0]).expect("damaged");
    let choice = Choice {
        again: [key("first").to_string()].into(),
        ..everything()
    };
    let second = club.import_as(&detailed(), &choice);
    assert_eq!(second.races[key("first").as_str()], Status::Changed);
    assert_eq!(document(saved.id.0), "{\"old\":1}");
    club.undo(second.import);
    let races = club.undo(first.import).kinds[&ImportKind::Races];
    assert_eq!((races.removed, races.changed), (2, 1));
}

#[test]
fn who_and_what_is_chosen_for_the_next_run_stays() {
    let mut club = Club::new();
    let first = club.import(&plain());
    let drivers = club.db.drivers().expect("drivers");
    let bo = drivers.iter().find(|driver| driver.name.full() == "Bo");
    let team = &club.db.teams().expect("teams")[0];
    let car = &club.db.cars().expect("cars")[0];
    club.field = InField {
        drivers: [bo.expect("Bo").id.0].into(),
        teams: [team.id.0].into(),
        cars: [car.id.0].into(),
    };
    let kept: Vec<_> = (club.undo(first.import).kept.into_iter())
        .map(|kept| (kept.kind, kept.name, kept.because))
        .collect();
    for (kind, name) in [
        (ImportKind::Names, "Bo"),
        (ImportKind::Names, team.name.as_str()),
        (ImportKind::Cars, car.name.as_str()),
    ] {
        let expected = (kind, name.to_owned(), KeptBecause::Used);
        assert!(kept.contains(&expected), "{expected:?} in {kept:?}");
    }
}

#[test]
fn who_and_what_is_planned_for_a_series_or_an_evening_stays() {
    use crate::entrants::EntrantInput;
    use crate::evening::{SectionKind, TemplateSection};
    use crate::evening_plan::EveningInput;
    // All of it with the series, or with an evening of its own.
    for of_series in [true, false] {
        let club = Club::new();
        let first = club.import(&plain());
        let drivers = club.db.drivers().expect("drivers");
        let bo = drivers.iter().find(|driver| driver.name.full() == "Bo");
        let team = &club.db.teams().expect("teams")[0];
        let car = &club.db.cars().expect("cars")[0];
        let target = |kind: &str, what: &str| {
            let target = club.db.import_target(kind, key(what).as_str());
            target.expect("a query").expect("made").id
        };
        let entrants = vec![EntrantInput {
            driver: bo.expect("Bo").id.0,
            car: Some(car.id.0),
            team: Some(team.id.0),
            co_drivers: Vec::new(),
        }];
        let plan = vec![TemplateSection {
            kind: SectionKind::Race,
            race_profile: target("template", "ten laps"),
        }];
        let mut evening = EveningInput {
            name: "Tomorrow".to_owned(),
            track: Some(target("track", "Oval")),
            ..EveningInput::default()
        };
        if of_series {
            let input = SeriesInput {
                name: "Ours".to_owned(),
                kind: crate::series::SeriesKind::Teams,
                ..SeriesInput::default()
            };
            let series = SeriesId(club.db.create_series(&input).expect("a series").id);
            club.db
                .set_series_entrants(series, &entrants)
                .expect("entrants");
            club.db.set_series_plan(series, &plan).expect("a plan");
            club.db
                .plan_evenings(Some(series), &[evening])
                .expect("planned");
        } else {
            evening.entrants = Some(entrants);
            evening.plan = Some(plan);
            club.db.plan_evenings(None, &[evening]).expect("planned");
        }
        let kept: Vec<_> = (club.undo(first.import).kept.into_iter())
            .map(|kept| (kept.name, kept.because))
            .collect();
        for name in ["Bo", &team.name, &car.name, "Oval", "Ten Laps"] {
            let expected = (name.to_owned(), KeptBecause::Used);
            assert!(kept.contains(&expected), "{expected:?} in {kept:?}");
        }
    }
}

#[test]
fn an_imported_series_planned_further_is_changed() {
    let mut choice = everything();
    choice.kinds.insert(ImportKind::Series);
    let club = Club::new();
    let first = club.import_as(&with_series(plain()), &choice);
    let series = club.db.series_list().expect("series").remove(0);
    let round = series.rounds[0].id;
    // Known by the same hash as before there were planned evenings.
    for (kind, id, sql) in [
        (
            "series",
            series.id,
            "SELECT json_array(name, kind, scheme, drop_results, tie_break) FROM series",
        ),
        (
            "round",
            round,
            "SELECT json_array(name, date, track_id) FROM series_rounds",
        ),
    ] {
        let row: String = (club.db.conn())
            .query_row(sql, [], |row| row.get(0))
            .expect("a row");
        assert_eq!(
            undo::row_hash(&club.db, kind, id).expect("a hash"),
            hash(&row)
        );
    }
    let plan = [crate::evening::TemplateSection {
        kind: crate::evening::SectionKind::Race,
        race_profile: "laps-10".to_owned(),
    }];
    club.db
        .set_series_plan(SeriesId(series.id), &plan)
        .expect("a plan");
    let report = club.undo(first.import);
    let kept = Kept {
        kind: ImportKind::Series,
        name: "Cup".to_owned(),
        because: KeptBecause::Changed,
    };
    assert!(report.kept.contains(&kept), "{:?}", report.kept);
    // Its round went with the day, and the evening with the round.
    assert!(club.db.all_evenings().expect("evenings").is_empty());
}

#[test]
fn whoever_a_result_that_cannot_be_read_may_name_stays() {
    let club = Club::new();
    let first = club.import(&plain());
    let own = club.race_of("first").result;
    let own = club.db.save_result("own", &own).expect("a result");
    let sql = "UPDATE results SET document = '{\"old\":1}' WHERE id = ?1";
    club.db.conn().execute(sql, [own.0]).expect("damaged");
    let report = club.undo(first.import);
    let kept: Vec<_> = (report.kept.iter())
        .map(|kept| (kept.kind, kept.name.as_str(), kept.because))
        .collect();
    for (kind, name) in [
        (ImportKind::Names, "Ada Lap"),
        (ImportKind::Names, "Bo"),
        (ImportKind::Names, "Team Fast"),
        (ImportKind::Cars, "Red One"),
        (ImportKind::Tracks, "Oval"),
        (ImportKind::Templates, "Ten Laps"),
    ] {
        let expected = (kind, name, KeptBecause::Used);
        assert!(kept.contains(&expected), "{name}: {kept:?}");
    }
}

#[test]
fn a_profile_that_cannot_be_read_stays_and_is_named() {
    let club = Club::new();
    let first = club.import(&plain());
    let target = (club.db.import_target("track", key("Oval").as_str()))
        .expect("a query")
        .expect("a track");
    let file = club.dir.path().join(format!("tracks/{}.json", target.id));
    std::fs::write(&file, "{").expect("damaged");
    let report = club.undo(first.import);
    let kept = Kept {
        kind: ImportKind::Tracks,
        name: target.id,
        because: KeptBecause::Changed,
    };
    assert_eq!(report.kept, [kept]);
    assert!(file.exists());
}

#[test]
fn taking_back_tells_of_rounds_that_lose_their_result() {
    let with_series_too = Choice {
        kinds: [ImportKind::Races, ImportKind::Series].into(),
        ..everything()
    };
    let day = format!("{}/day", key("cup day"));
    for (own, changed) in [(None, 0), (Some("race"), 1), (Some("day"), 1)] {
        let club = Club::new();
        let first = club.import_as(&with_series(plain()), &with_series_too);
        let series = own.map(|own| {
            let result = if own == "race" {
                club.race_of("first").id
            } else {
                let day = club.db.import_target("result", &day).expect("a query");
                ResultId(day.expect("a day").number())
            };
            let input = SeriesInput {
                name: "Ours".to_owned(),
                ..SeriesInput::default()
            };
            let series = SeriesId(club.db.create_series(&input).expect("a series").id);
            let round = RoundInput {
                name: "Our round".to_owned(),
                date: None,
                track: None,
            };
            let round = club.db.add_round(series, &round).expect("a round");
            club.db
                .assign_result(series, Some(round), result)
                .expect("assigned");
            series
        });
        let races = club.undo(first.import).kinds[&ImportKind::Races];
        assert_eq!((races.removed, races.changed), (2, changed), "{own:?}");
        // The series and its round stay, without the result.
        let left = club.db.series_list().expect("series");
        assert_eq!(left.len(), usize::from(series.is_some()));
        for left in left {
            assert_eq!(left.name, "Ours");
            assert_eq!(left.rounds.len(), 1);
            assert_eq!(
                (left.rounds[0].race, left.rounds[0].qualifying),
                (None, None)
            );
        }
    }
}

/// Records as they are in the databases of users, which every later version
/// has to read: **never change these texts**. A new field needs a default
/// and to be left out where it has it, so that they stay the same. That
/// goes for all types in them, also those of results and series.
#[test]
fn records_stored_before_stay_readable() {
    fn pin<T>(stored: &str, record: &T)
    where
        T: serde::de::DeserializeOwned + Serialize + PartialEq + std::fmt::Debug,
    {
        let read: T = serde_json::from_str(stored).expect("readable");
        assert_eq!(&read, record);
        // What is made of it is known by a hash of this text.
        assert_eq!(json(record), stored);
    }
    let who = Who {
        driver: Some(ResultDriver {
            id: 3,
            name: "Ada Lap".to_owned(),
            short_name: "ADA".to_owned(),
            birth_year: Some(1990),
        }),
        team: Some(ResultTeam {
            id: Some(4),
            name: "Team Fast".to_owned(),
            short_name: "FAST".to_owned(),
        }),
    };
    let car = ResultCar {
        id: 5,
        name: "Red One".to_owned(),
    };
    let nobody = EntryRecord {
        key: "e2".to_owned(),
        who: Who::default(),
        car: None,
        lane: None,
        place: None,
        laps: 0,
        corrected: None,
        total_ms: None,
        best_ms: None,
        heats: None,
        stint: None,
    };
    let run = RunRecord {
        kind: ResultKind::Race,
        track: TrackRef {
            id: "oval".to_owned(),
            name: "Oval".to_owned(),
            lap_length_mm: Some(13_000),
            records_from_ms: Some(3_000),
        },
        started_ms: 1_000,
        start_measured: true,
        ended_ms: 21_000,
        entries: vec![
            EntryRecord {
                key: "e1".to_owned(),
                who: who.clone(),
                car: Some(car.clone()),
                lane: Some(1),
                place: Some(2),
                laps: 2,
                corrected: Some(1),
                total_ms: Some(20_100),
                best_ms: Some(10_000),
                heats: Some(6),
                stint: Some(StintRecord {
                    key: "s1".to_owned(),
                    laps: vec![
                        LapRecord(7, 10_000, Some(10_050), Some(11_050), Some(2)),
                        LapRecord(8, 10_100, None, None, None),
                    ],
                }),
            },
            nobody,
        ],
    };
    pin(
        concat!(
            r#"{"kind":"race","track":{"id":"oval","name":"Oval","lap_length_mm":13000,"#,
            r#""records_from_ms":3000},"started_ms":1000,"start_measured":true,"#,
            r#""ended_ms":21000,"entries":[{"key":"e1","who":{"driver":{"id":3,"#,
            r#""name":"Ada Lap","short_name":"ADA","birth_year":1990},"team":{"id":4,"#,
            r#""name":"Team Fast","short_name":"FAST"}},"car":{"id":5,"name":"Red One"},"#,
            r#""lane":1,"place":2,"laps":2,"corrected":1,"total_ms":20100,"#,
            r#""best_ms":10000,"heats":6,"stint":{"key":"s1","#,
            r#""laps":[[7,10000,10050,11050,2],[8,10100,null,null,null]]}},"#,
            r#"{"key":"e2","who":{},"car":null,"lane":null,"place":null,"laps":0,"#,
            r#""corrected":null,"total_ms":null,"best_ms":null,"heats":null,"stint":null}]}"#,
        ),
        &run,
    );
    let session = SessionRecord {
        kind: ResultKind::Practice,
        track: TrackRef::by_name("Oval", None),
        started_ms: 1_000,
        stints: vec![LooseStint {
            who: Who {
                driver: None,
                ..who
            },
            car: Some(car),
            lane: Some(1),
            stint: StintRecord {
                key: "s1".to_owned(),
                laps: Vec::new(),
            },
        }],
    };
    pin(
        concat!(
            r#"{"kind":"practice","track":{"id":"former:Oval","name":"Oval","#,
            r#""lap_length_mm":null,"records_from_ms":null},"started_ms":1000,"#,
            r#""stints":[{"who":{"team":{"id":4,"name":"Team Fast","short_name":"FAST"}},"#,
            r#""car":{"id":5,"name":"Red One"},"lane":1,"stint":{"key":"s1","laps":[]}}]}"#,
        ),
        &session,
    );
    for (kind, stored) in [
        (ResultKind::Practice, r#""practice""#),
        (ResultKind::Qualifying, r#""qualifying""#),
        (ResultKind::Race, r#""race""#),
        (ResultKind::Meeting, r#""meeting""#),
    ] {
        pin(stored, &kind);
    }
    for (kind, stored) in [
        (SeriesKind::Drivers, r#""drivers""#),
        (SeriesKind::Teams, r#""teams""#),
    ] {
        pin(stored, &kind);
    }
    pin(
        concat!(
            r#"{"name":"Cup","kind":"drivers","scheme":{"points":[7,5],"linear":false,"#,
            r#""fastest_lap":1,"pole":2,"participation":3}}"#,
        ),
        &SeriesRecord {
            name: "Cup".to_owned(),
            kind: SeriesKind::Drivers,
            scheme: PointsScheme {
                points: vec![7, 5],
                linear: false,
                fastest_lap: 1,
                pole: 2,
                participation: 3,
            },
        },
    );
    let round = |track: Option<&str>| RoundRecord {
        series: "k1".to_owned(),
        date: "2021-03-06".to_owned(),
        track: track.map(str::to_owned),
    };
    pin(
        r#"{"series":"k1","date":"2021-03-06","track":"oval"}"#,
        &round(Some("oval")),
    );
    pin(
        r#"{"series":"k1","date":"2021-03-06","track":null}"#,
        &round(None),
    );
}

/// The time zone is of the whole process, so this looks at it from one of
/// its own.
#[test]
fn local_times_follow_the_clocks_of_summer_and_winter() {
    const INNER: &str = "SLOTPILOT_TEST_ZONE_INNER";
    if std::env::var_os(INNER).is_none() {
        let own = std::env::current_exe().expect("this test");
        let name = "data_import::tests::local_times_follow_the_clocks_of_summer_and_winter";
        let status = std::process::Command::new(own)
            .args([name, "--exact"])
            .env(INNER, "1")
            .env("TZ", "CET-1CEST,M3.5.0,M10.5.0/3")
            .status()
            .expect("it runs");
        assert!(status.success());
        return;
    }
    let club = Club::new();
    let mut model = plain();
    // Over the change of the clocks on 2021-03-28 at 2:00.
    model.races.push(Race {
        started_at: at(3, 28, 1, 50),
        ..race("over the change", at(3, 28, 3, 10), &["Bo"])
    });
    club.import(&model);
    let times = |what: &str| {
        let result = club.race_of(what).result;
        (result.started_at, result.ended_at)
    };
    assert_eq!(times("first").1, "2021-03-06T19:00:00Z");
    assert_eq!(times("second").1, "2021-07-10T18:00:00Z");
    assert_eq!(times("over the change").1, "2021-03-28T01:10:00Z");
}

#[test]
fn an_unknown_import_is_not_taken_back() {
    let club = Club::new();
    let refused = club.db.undo_import(7, club.files(), &|_, _| {});
    assert!(matches!(refused, Err(DataImportError::UnknownImport)));
    let none: BTreeSet<String> = BTreeSet::new();
    assert!(
        club.db
            .imports()
            .expect("imports")
            .iter()
            .all(|_| none.is_empty())
    );
}
