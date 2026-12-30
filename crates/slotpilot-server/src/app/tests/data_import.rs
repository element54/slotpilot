use slotpilot_store::data_import::DataImportError;

use super::*;
use crate::app::ImportFailure;

#[test]
fn nothing_starts_while_an_import_runs() {
    let (app, _events, folder) = app();
    app.session().set_importing(true);
    assert_eq!(
        app.handle(r#"{"type":"start"}"#, STAFF),
        Err(ErrorCode::ImportRunning)
    );
    let zip = backup(&app);
    let refused = app.restore(stage(&folder, zip), SystemTime::now());
    assert!(matches!(refused, Err(RestoreError::NotInSetup)));
    let second = app.undo_data_import(1, SystemTime::now());
    assert!(matches!(second, Err(ImportFailure::Running)));
    app.session().set_importing(false);
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
}

#[test]
fn a_failed_import_lets_races_start_again() {
    let (app, _events, _folder) = app();
    let failed = app.undo_data_import(7, SystemTime::now());
    assert!(matches!(
        failed,
        Err(ImportFailure::Import(DataImportError::UnknownImport))
    ));
    assert!(!app.import_progress().0);
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
}

/// An app on a database in a file, as the service has it.
fn app_on_disk() -> (App, std::sync::mpsc::Receiver<TrackEvent>, TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let db = Database::open(&folder.path().join(slotpilot_store::db::FILE_NAME)).unwrap();
    let (app, events) = app_on(&folder, Arc::new(Mutex::new(db)));
    (app, events, folder)
}

#[test]
fn a_race_starts_and_runs_while_an_import_is_tried_out() {
    let (app, _events, folder) = app_on_disk();
    add_driver(&app, "Anna");
    let tried = app.on_a_copy::<_, DataImportError>(|db, _| {
        db.create_driver(&DriverInput::named("Bert", "BER"))
            .unwrap();
        // Would wait for the trial for ever if it held the database.
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        add_driver(&app, "Carl");
        Ok(db.drivers().unwrap().len())
    });
    assert_eq!(tried.unwrap(), 2);
    let drivers = app.roster().db().drivers().unwrap();
    let names: Vec<_> = drivers.iter().map(|d| d.name.first.as_str()).collect();
    assert_eq!(names, ["Anna", "Carl"]);
    assert!(!app.waits_in_setup());
    // Nothing of the copy stays, and none is made while the race runs.
    let hidden = || {
        let entries = fs::read_dir(folder.path()).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name());
        names
            .filter(|name| name.to_string_lossy().starts_with('.'))
            .count()
    };
    assert_eq!(hidden(), 0);
    let refused = app.preview_data_import(&club(), &[&everything()]);
    assert!(matches!(refused, Err(ImportFailure::NotInSetup)));
    assert_eq!(hidden(), 0);
}

#[test]
fn a_trial_says_what_the_import_does_and_changes_nothing() {
    let (app, _events, _folder) = app_on_disk();
    let (club, choice) = (club(), everything());
    let tried = app.preview_data_import(&club, &[&choice, &choice]).unwrap();
    assert_eq!(tried[0], tried[1]);
    assert!(app.roster().db().drivers().unwrap().is_empty());
    let head = slotpilot_store::data_import::ImportHead::default();
    let done = app.import_data(&club, &choice, head, SystemTime::now());
    let done = done.unwrap();
    assert_eq!(done.report, tried[0].report);
    let undone = app.preview_import_undo(done.import).unwrap();
    assert!(!app.roster().db().drivers().unwrap().is_empty());
    let report = app.undo_data_import(done.import, SystemTime::now());
    assert_eq!(report.unwrap(), undone);
}

/// What the import reads of a made-up club.
fn club() -> slotpilot_import::Model {
    let files = tempfile::tempdir().unwrap();
    let mut source = slotpilot_import::Source::new(files.path(), Default::default());
    for (name, bytes) in slotpilot_import::fake::sqlite_files() {
        source.add(&name, bytes.as_slice()).unwrap();
    }
    slotpilot_import::read("cxp-sqlite", &source).unwrap()
}

/// All kinds of data.
fn everything() -> slotpilot_store::data_import::Choice {
    use slotpilot_store::data_import::{Choice, ImportKind as K};
    Choice {
        kinds: [
            K::Names,
            K::Cars,
            K::Tracks,
            K::Templates,
            K::PointsTables,
            K::Races,
            K::Laps,
        ]
        .into(),
        ..Choice::default()
    }
}
