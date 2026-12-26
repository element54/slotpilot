//! Tests of restoring a backup and of the backups made before.

use super::*;
use crate::speech_prepare::Preparer;
use crate::speech_table::SpeechTable;

fn driver_names(db: &Mutex<Database>) -> Vec<String> {
    let drivers = db.lock().unwrap().drivers().unwrap();
    drivers
        .into_iter()
        .map(|driver| driver.name.full())
        .collect()
}

#[test]
fn the_status_tells_of_changed_presets_and_of_a_restore() {
    let folder = tempfile::tempdir().unwrap();
    let (app, _db) = app_with_db_file(&folder);
    let first = app.presets_revision();
    assert_eq!(status(&app)["presets_revision"], json!(first));
    app.presets_changed();
    let changed = app.presets_revision();
    assert_ne!(changed, first);
    assert_eq!(status(&app)["presets_revision"], json!(changed));
    let saved = backup(&app);
    app.restore(stage(&folder, saved), SystemTime::now())
        .unwrap();
    assert_ne!(app.presets_revision(), changed);
    assert_eq!(
        status(&app)["presets_revision"],
        json!(app.presets_revision())
    );
}

#[test]
fn a_backup_is_restored_in_setup_and_the_service_goes_on_with_it() {
    let folder = tempfile::tempdir().unwrap();
    let (app, db) = app_with_db_file(&folder);
    let anna = add_driver(&app, "Anna");
    let message = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
    app.handle(&message.to_string(), STAFF).unwrap();
    let first_race = race_names(&app)[0].clone();
    let zip = backup(&app);

    add_driver(&app, "Bert");
    let message = json!({"type": "assign_lane", "lane": 0, "driver": null, "car": null});
    app.handle(&message.to_string(), STAFF).unwrap();
    let chosen = snapshot(&app)["race_profile"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    rename_race(&app, &chosen, "Renamed");
    fs::create_dir_all(folder.path().join("speech-cache")).unwrap();

    let staged = stage(&folder, zip);
    let mut updates = app.subscribe();
    let safety = app.restore(staged, SystemTime::now()).unwrap();

    assert_eq!(driver_names(&db), ["Anna"]);
    assert!(
        updates.try_recv().is_ok(),
        "the browsers see the restored data"
    );
    let state = snapshot(&app);
    assert_eq!(state["track"]["lanes"][0]["driver"]["name"], "Anna");
    assert!(race_names(&app).contains(&first_race));
    assert!(!race_names(&app).contains(&"Renamed".to_owned()));
    assert!(!folder.path().join("speech-cache").exists());

    // The safety backup holds what was there before.
    assert!(safety.starts_with("backups"));
    let other = tempfile::tempdir().unwrap();
    let before = slotpilot_store::stage_restore(
        other.path(),
        fs::File::open(folder.path().join(&safety)).unwrap(),
        &slotpilot_store::Limits::default(),
    )
    .unwrap();
    before.apply(other.path()).unwrap();
    let old = Database::open(&other.path().join(db::FILE_NAME)).unwrap();
    assert_eq!(old.drivers().unwrap().len(), 2);
}

#[test]
fn a_restored_backup_brings_its_theme_choice_and_a_new_revision() {
    let folder = tempfile::tempdir().unwrap();
    let (app, _db) = app_with_db_file(&folder);
    choose(&app, Some("slotpilot-neon"), None);
    let zip = backup(&app);
    choose(&app, Some("slotpilot-scanner"), Some("slotpilot-neon"));
    let before = status(&app)["appearance"].clone();
    assert_eq!(before["display"], "slotpilot-scanner");

    let mut updates = app.subscribe();
    app.restore(stage(&folder, zip), SystemTime::now()).unwrap();
    let after = status(&app)["appearance"].clone();
    assert_eq!(after["display"], "slotpilot-neon");
    assert_eq!(after["interface"], Value::Null);
    assert_ne!(after["revision"], before["revision"]);
    let told = sent_status(&mut updates).expect("the browsers hear of it");
    assert_eq!(told["appearance"], after);
}

/// Settings of a version before the speech table come with a backup like
/// any others, and the preparation follows them without being told.
#[test]
fn a_restored_backup_brings_its_speech_settings() {
    let folder = tempfile::tempdir().unwrap();
    let (app, _db) = app_with_db_file(&folder);
    let former = json!({"output": "browser", "muted": [], "short": [], "prepare": false,
                        "voices": {"de": "de_DE-a"}, "pronunciations": {}});
    rusqlite::Connection::open(folder.path().join(db::FILE_NAME))
        .unwrap()
        .execute(
            "INSERT INTO settings (key, value) VALUES ('speech', ?1)",
            [former.to_string()],
        )
        .unwrap();
    let zip = backup(&app);
    app.set_speech_settings(SpeechSettings::default()).unwrap();
    let (speech, _, speech_folder) = crate::speech::tests::speech(false, true);
    let settings = app.clone();
    let table = SpeechTable::new(speech, move || settings.speech_settings());
    let preparer = Preparer::new(table.clone(), speech_folder.path());
    assert!(preparer.status().enabled);
    assert!(table.voice_to_prepare("de").is_some());

    app.restore(stage(&folder, zip), SystemTime::now()).unwrap();
    assert!(!preparer.status().enabled);
    assert!(table.voice_to_prepare("de").is_none());
    let speech = status(&app)["speech"].clone();
    assert_eq!(
        speech["entries"],
        json!([{"id": "browser", "kind": "browser", "language": null, "speaks": null}])
    );
    let entries = app.speech_settings().entries;
    let ids: Vec<_> = entries.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids, ["browser", "piper-de", "piper", "espeak-ng"]);
}

/// The last status sent to every browser since the last call.
fn sent_status(updates: &mut broadcast::Receiver<String>) -> Option<Value> {
    std::iter::from_fn(|| updates.try_recv().ok())
        .map(|text| serde_json::from_str::<Value>(&text).unwrap())
        .filter(|message| message["type"] == "status")
        .last()
}

#[test]
fn a_backup_is_not_restored_while_something_runs() {
    let folder = tempfile::tempdir().unwrap();
    let (app, db) = app_with_db_file(&folder);
    let zip = backup(&app);
    add_driver(&app, "Bert");
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    let staged = stage(&folder, zip);
    assert!(matches!(
        app.restore(staged, SystemTime::now()),
        Err(RestoreError::NotInSetup)
    ));
    assert_eq!(driver_names(&db), ["Bert"]);
    assert!(!folder.path().join(BACKUPS_FOLDER).exists());
}

#[test]
fn safety_backups_made_in_the_same_second_get_their_own_names() {
    let folder = tempfile::tempdir().unwrap();
    let (app, _db) = app_with_db_file(&folder);
    let now = SystemTime::now();
    let first = app.restore(stage(&folder, backup(&app)), now).unwrap();
    let second = app.restore(stage(&folder, backup(&app)), now).unwrap();
    assert_ne!(first, second);
    assert!(folder.path().join(first).is_file());
    assert!(folder.path().join(second).is_file());
}
