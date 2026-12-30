//! Tests of the lap log beside the run: written in the background, through
//! crashes, failures, backups and updates.

use super::*;
use slotpilot_store::lap_log::DriveState;

/// An app on the Cockpit-XP controller's track, whose laps are logged, with
/// its database in a file, and a second connection to look into it.
fn logging_app(folder: &TempDir) -> (App, Arc<Mutex<Database>>, rusqlite::Connection) {
    let (app, db) = app_with_db_file(folder);
    choose_cockpitxp_due_track(&app, folder);
    let tables = rusqlite::Connection::open(folder.path().join(db::FILE_NAME)).unwrap();
    (app, db, tables)
}

/// Starts a run without the controller, which is not there. The run starts
/// by the real clock, so `at`, the time of the last pass, moves up to it:
/// the passes driven next lie after the start, however slow the computer.
fn start(app: &App, at: &mut u64) {
    app.change(|session| session.command(Command::Start))
        .unwrap();
    *at = (*at).max(app.session().devices().now().as_millis());
}

/// Drives `laps` laps on lane 1, each a second after the last.
fn drive(app: &App, laps: u64, at: &mut u64) {
    for _ in 0..laps {
        *at += 1_000;
        app.main_event(TrackEvent::Pass {
            lane: 0,
            at: slotpilot_core::Timestamp::from_millis(*at),
        });
    }
}

fn end(app: &App) {
    app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
}

/// The laps in the log by state.
fn laps(db: &Mutex<Database>) -> Vec<(String, u64)> {
    let counts = db.lock().unwrap().lap_counts().unwrap();
    counts.into_iter().collect()
}

fn state(name: DriveState, laps: u64) -> Vec<(String, u64)> {
    vec![(name.name().to_owned(), laps)]
}

#[test]
fn laps_are_written_in_the_background_and_then_with_the_result() {
    let folder = tempfile::tempdir().unwrap();
    let (app, db, _tables) = logging_app(&folder);
    let mut at = 0;
    start(&app, &mut at);
    drive(&app, 2, &mut at);
    assert!(laps(&db).is_empty(), "not in the way of the race");
    app.tend_lap_log();
    assert_eq!(laps(&db), state(DriveState::UnderWay, 2));
    drive(&app, 1, &mut at);
    end(&app);
    assert_eq!(laps(&db), state(DriveState::Counted, 3));
    app.tend_lap_log();
    assert_eq!(laps(&db), state(DriveState::Counted, 3));
}

#[test]
fn a_crash_neither_loses_laps_nor_doubles_them() {
    for goes_on in [true, false] {
        let folder = tempfile::tempdir().unwrap();
        let (app, db, tables) = logging_app(&folder);
        let mut at = 0;
        start(&app, &mut at);
        drive(&app, 2, &mut at);
        app.tend_lap_log();
        // Not written yet as the service stops.
        drive(&app, 2, &mut at);
        drop(app);
        let (app, _events) = app_on(&folder, db.clone());
        assert_eq!(laps(&db), state(DriveState::UnderWay, 2));
        if goes_on {
            app.handle(r#"{"type":"recover_run"}"#, STAFF).unwrap();
            app.tend_lap_log();
            assert_eq!(laps(&db), state(DriveState::UnderWay, 4));
            app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
            assert_eq!(laps(&db), state(DriveState::Counted, 4));
        } else {
            app.handle(r#"{"type":"discard_recovery"}"#, STAFF).unwrap();
            assert_eq!(laps(&db), state(DriveState::Discarded, 4));
        }
        let drives: i64 = tables
            .query_row("SELECT count(*) FROM lap_drives", [], |row| row.get(0))
            .unwrap();
        assert_eq!(drives, 1);
    }
}

#[test]
fn laps_of_a_run_that_cannot_be_continued_are_discarded_at_the_start() {
    let folder = tempfile::tempdir().unwrap();
    let (app, db, tables) = logging_app(&folder);
    let mut at = 0;
    start(&app, &mut at);
    drive(&app, 2, &mut at);
    app.tend_lap_log();
    drop(app);
    tables
        .execute("UPDATE journal SET entry = 'broken'", [])
        .unwrap();
    let (_app, _events) = app_on(&folder, db.clone());
    assert_eq!(laps(&db), state(DriveState::Discarded, 2));
}

#[test]
fn a_race_goes_on_while_the_lap_log_fails_and_race_control_is_told() {
    let folder = tempfile::tempdir().unwrap();
    let (app, db, tables) = logging_app(&folder);
    let mut at = 0;
    start(&app, &mut at);
    drive(&app, 2, &mut at);
    assert_eq!(status(&app)["lap_log_failing"], false);
    tables
        .execute_batch("ALTER TABLE laps RENAME TO away")
        .unwrap();
    let mut updates = app.subscribe();
    app.tend_lap_log();
    assert_eq!(status(&app)["lap_log_failing"], true);
    assert!(updates.try_recv().is_ok(), "the browsers are told");
    app.tend_lap_log();
    assert!(updates.try_recv().is_err(), "once");
    drive(&app, 1, &mut at);
    end(&app);
    assert_eq!(db.lock().unwrap().results().unwrap().len(), 1);
    // Written after all once it works again.
    tables
        .execute_batch("ALTER TABLE away RENAME TO laps")
        .unwrap();
    app.tend_lap_log();
    assert_eq!(laps(&db), state(DriveState::Counted, 3));
    assert_eq!(status(&app)["lap_log_failing"], false);
}

#[test]
fn a_backup_made_during_a_run_has_its_laps() {
    let folder = tempfile::tempdir().unwrap();
    let (app, db, tables) = logging_app(&folder);
    drop(tables);
    let mut at = 0;
    start(&app, &mut at);
    drive(&app, 2, &mut at);
    let zip = backup(&app);
    let other = tempfile::tempdir().unwrap();
    stage(&folder, zip).apply(other.path()).unwrap();
    let copy = Database::open(&other.path().join(db::FILE_NAME)).unwrap();
    assert_eq!(copy.lap_counts().unwrap()["under_way"], 2);
    // Restored, that run is not under way any more.
    let zip = backup(&app);
    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    app.restore(stage(&folder, zip), SystemTime::now()).unwrap();
    assert_eq!(laps(&db), state(DriveState::Discarded, 2));
}

#[test]
fn restoring_a_backup_of_before_the_lap_log_takes_its_results_over() {
    let folder = tempfile::tempdir().unwrap();
    let (app, db, tables) = logging_app(&folder);
    let mut at = 0;
    start(&app, &mut at);
    drive(&app, 3, &mut at);
    end(&app);
    app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
    // As the database was before there was a lap log, or UUIDs with their
    // triggers.
    let triggers: Vec<String> = tables
        .prepare("SELECT 'DROP TRIGGER ' || name FROM sqlite_master WHERE type = 'trigger'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for drop in triggers {
        tables.execute_batch(&drop).unwrap();
    }
    let before = "ALTER TABLE evenings DROP COLUMN foreign_track;
         ALTER TABLE series_rounds DROP COLUMN foreign_track; DROP TABLE foreign_tracks;
         DROP TABLE dropped_uuids; DROP TABLE profile_aliases; DROP TABLE pending_files; DROP TABLE known_profiles; DROP TABLE former_items;
         DROP TABLE item_uuids; DROP TABLE items; DROP TABLE deleted_items;
         DROP TABLE item_versions; DROP TABLE import_records; DROP TABLE import_targets;
         DROP TABLE import_mappings; DROP TABLE imports; DROP VIEW lap_log; DROP TABLE laps; DROP TABLE lap_passes;
         DROP TABLE lap_drives; DROP TABLE lap_day_totals; DROP INDEX results_lap_log_due;
         ALTER TABLE results DROP COLUMN lap_log; ALTER TABLE results DROP COLUMN import;
         ALTER TABLE results DROP COLUMN records_from_ms;
         ALTER TABLE series DROP COLUMN entrants; ALTER TABLE series DROP COLUMN plan;
         PRAGMA user_version = 14;";
    tables.execute_batch(before).unwrap();
    let old = backup(&app);
    drop(tables);
    app.restore(stage(&folder, old), SystemTime::now()).unwrap();
    assert!(laps(&db).is_empty());
    app.tend_lap_log();
    assert_eq!(laps(&db), state(DriveState::Counted, 3));
    // One of today brings its laps along, and nothing is taken over twice.
    let new = backup(&app);
    app.restore(stage(&folder, new), SystemTime::now()).unwrap();
    app.tend_lap_log();
    assert_eq!(laps(&db), state(DriveState::Counted, 3));
}

#[test]
fn results_are_taken_over_only_while_nothing_runs_and_not_of_the_simulator() {
    let folder = tempfile::tempdir().unwrap();
    let (app, db, tables) = logging_app(&folder);
    let mut at = 0;
    start(&app, &mut at);
    drive(&app, 3, &mut at);
    end(&app);
    app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
    // The same race as one on the simulator, and both as before the update.
    tables
        .execute_batch(
            "DELETE FROM lap_drives;
             INSERT INTO results (run, document)
                 SELECT 'simulated', replace(replace(document, '\"id\":\"club\"',
                     '\"id\":\"standard\"'), '\"id\":\"due\"', '\"id\":\"simulator\"')
                 FROM results;
             UPDATE results SET lap_log = 0;",
        )
        .unwrap();
    start(&app, &mut at);
    app.tend_lap_log();
    assert!(laps(&db).is_empty());
    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    app.tend_lap_log();
    assert_eq!(laps(&db), state(DriveState::Counted, 3));
    assert!(!db.lock().unwrap().results_to_take_over().unwrap());
}

#[test]
fn laps_of_what_is_thrown_away_while_the_lap_log_fails_are_not_lost() {
    let folder = tempfile::tempdir().unwrap();
    let (app, db, tables) = logging_app(&folder);
    let mut at = 0;
    start(&app, &mut at);
    drive(&app, 2, &mut at);
    app.tend_lap_log();
    drive(&app, 1, &mut at);
    let breaks = |broken: bool| {
        let (from, to) = if broken {
            ("laps", "away")
        } else {
            ("away", "laps")
        };
        tables
            .execute_batch(&format!("ALTER TABLE {from} RENAME TO {to}"))
            .unwrap();
    };
    breaks(true);
    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    assert_eq!(status(&app)["lap_log_failing"], true);
    // The notice stays as long as they are not written.
    app.tend_lap_log();
    assert_eq!(status(&app)["lap_log_failing"], true);
    // A run whose result was saved without its laps, thrown away as well.
    start(&app, &mut at);
    drive(&app, 4, &mut at);
    end(&app);
    assert_eq!(db.lock().unwrap().results().unwrap().len(), 1);
    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    assert!(db.lock().unwrap().results().unwrap().is_empty());
    app.tend_lap_log();
    assert_eq!(status(&app)["lap_log_failing"], true);
    breaks(false);
    app.tend_lap_log();
    assert_eq!(status(&app)["lap_log_failing"], false);
    assert_eq!(laps(&db), state(DriveState::Discarded, 7));
}

#[test]
fn free_driving_is_logged_unless_it_is_switched_off_or_the_track_tested() {
    let folder = tempfile::tempdir().unwrap();
    let (app, db, tables) = logging_app(&folder);
    let mut at = 0;
    let free = |laps| state(DriveState::Free, laps);
    drive(&app, 3, &mut at);
    assert!(laps(&db).is_empty(), "not in the way of anything");
    app.tend_lap_log();
    assert_eq!(laps(&db), free(2));
    // While someone tests the sensors.
    app.track_is_tested();
    drive(&app, 3, &mut at);
    app.tend_lap_log();
    assert_eq!(laps(&db), free(2));
    *app.track_tested.lock().unwrap() = None;
    drive(&app, 3, &mut at);
    app.tend_lap_log();
    assert_eq!(laps(&db), free(4));
    app.set_free_driving_counts(false).unwrap();
    drive(&app, 3, &mut at);
    drop(app);
    // Kept through a restart.
    let (app, _events) = app_on(&folder, db.clone());
    assert!(!app.free_driving_counts().unwrap());
    drive(&app, 3, &mut at);
    app.tend_lap_log();
    assert_eq!(laps(&db), free(4));
    let drives: i64 = tables
        .query_row("SELECT count(*) FROM lap_drives", [], |row| row.get(0))
        .unwrap();
    assert_eq!(drives, 1);
    let known: i64 = tables
        .query_row(
            "SELECT count(*) FROM laps WHERE driver IS NOT NULL OR team IS NOT NULL
                 OR car IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(known, 0);
}

#[test]
fn laps_not_written_yet_are_deleted_too_but_not_those_of_the_run_under_way() {
    let folder = tempfile::tempdir().unwrap();
    let (app, db, tables) = logging_app(&folder);
    let mut at = 0;
    start(&app, &mut at);
    drive(&app, 4, &mut at);
    end(&app);
    // As if an update had just brought the log.
    tables
        .execute_batch("DELETE FROM lap_drives; UPDATE results SET lap_log = 0")
        .unwrap();
    app.handle(r#"{"type":"back_to_setup"}"#, STAFF).ok();
    drive(&app, 3, &mut at);
    start(&app, &mut at);
    drive(&app, 5, &mut at);
    let deleted = app.delete_laps(0, i64::MAX).unwrap();
    assert_eq!((deleted.laps, deleted.runs), (4 + 2, 1));
    assert_eq!(laps(&db), state(DriveState::UnderWay, 5));
    end(&app);
    app.tend_lap_log();
    assert_eq!(laps(&db), state(DriveState::Counted, 5));
}
