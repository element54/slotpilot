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
