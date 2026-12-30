//! Tests of choosing, reloading and changing the profile files.

use super::*;

#[test]
fn profiles_are_chosen_by_message_and_published() {
    let (app, _events, _folder) = app();
    let mut updates = app.subscribe();
    assert_eq!(
        app.handle(r#"{"type":"select_race","id":"time-5min"}"#, STAFF),
        Ok(())
    );
    assert_eq!(snapshot(&app)["race_profile"]["id"], "time-5min");
    assert!(updates.try_recv().is_ok());
    assert_eq!(
        app.handle(r#"{"type":"select_track","id":"nope"}"#, STAFF),
        Err(ErrorCode::UnknownProfile)
    );
}

#[test]
fn reloading_reads_the_profile_files_again() {
    let (app, _events, folder) = app();
    let mut extra = slotpilot_store::RaceProfile::from_json(
        "x",
        &fs::read_to_string(folder.path().join("races/laps-10.json")).unwrap(),
    )
    .unwrap();
    extra.name = "3 laps".into();
    extra.rules.mode = slotpilot_core::RaceMode::Laps(3);
    fs::write(folder.path().join("races/laps-3.json"), extra.to_json()).unwrap();
    fs::write(folder.path().join("races/broken.json"), "{").unwrap();

    assert_eq!(app.handle(r#"{"type":"reload_profiles"}"#, STAFF), Ok(()));
    let races = status(&app)["profiles"]["races"].clone();
    assert!(
        races
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == "laps-3")
    );
}

#[test]
fn changed_profiles_reach_the_browsers_at_once_in_setup() {
    let (app, _events, _folder) = app();
    let mut updates = app.subscribe();
    let chosen = rename_race(&app, "laps-10", "Ten laps");
    assert_eq!(
        chosen,
        Chosen {
            track: "standard".into(),
            race: "laps-10".into()
        }
    );
    assert!(updates.try_recv().is_ok());
    assert!(race_names(&app).contains(&"Ten laps".to_owned()));
    assert_eq!(snapshot(&app)["race_profile"]["name"], "Ten laps");
}

#[test]
fn profiles_changed_during_a_race_apply_back_in_setup() {
    let (app, _events, _folder) = app();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    rename_race(&app, "laps-10", "Ten laps");
    assert_eq!(snapshot(&app)["race_profile"]["name"], "10 laps");
    assert!(!race_names(&app).contains(&"Ten laps".to_owned()));
    app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
    assert!(!race_names(&app).contains(&"Ten laps".to_owned()));

    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    assert!(race_names(&app).contains(&"Ten laps".to_owned()));
    assert_eq!(snapshot(&app)["race_profile"]["name"], "Ten laps");
}

#[test]
fn failed_profile_changes_change_nothing() {
    let (app, _events, _folder) = app();
    let mut updates = app.subscribe();
    let result: Result<(), &str> = app.change_profiles(|_, _| Err("refused"));
    assert_eq!(result, Err("refused"));
    assert!(updates.try_recv().is_err());
}

#[test]
fn reloading_during_a_race_is_refused() {
    let (app, _events, _folder) = app();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    assert_eq!(
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF),
        Err(ErrorCode::NotAllowed)
    );
}

#[test]
fn own_results_stay_on_a_track_whose_profile_was_replaced() {
    let (app, _events, folder) = app();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
    let mut saved = app.roster().db().results().unwrap().remove(0);
    let tracks = || app.profile_dir.load().tracks;
    let before = tracks()
        .into_iter()
        .find(|track| track.id == saved.result.track.id)
        .unwrap();
    assert_eq!(saved.result.track.uuid, before.uuid);
    // Changed in the service, during a run too.
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    let uuid = Some(slotpilot_store::new_uuid());
    app.change_profiles(|_, _| {
        let path = folder.path().join(format!("tracks/{}.json", before.id));
        let replaced = slotpilot_store::TrackProfile {
            uuid,
            ..before.clone()
        };
        fs::write(path, replaced.to_json())
    })
    .unwrap();
    app.own_tracks().now().place(&mut saved);
    assert_eq!(saved.result.track.id, before.id);
    assert_eq!(saved.result.track.uuid, uuid);
    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    // The file was given another name, and the profiles read again.
    let stamp = app.roster().db().results_stamp();
    let file = |id: &str| folder.path().join(format!("tracks/{id}.json"));
    fs::rename(file(&before.id), file("renamed")).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    assert_ne!(app.roster().db().results_stamp(), stamp);
    app.own_tracks().now().place(&mut saved);
    assert_eq!(saved.result.track.id, "renamed");
}
