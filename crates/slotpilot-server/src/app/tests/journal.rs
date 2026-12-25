//! Tests of the journal and the setup choices: what survives a restart
//! of the service.

use super::*;

#[test]
fn changes_from_many_threads_reach_the_journal_and_the_browsers_in_order() {
    let (app, _events, _folder) = app();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    let mut updates = app.subscribe();
    let watcher = std::thread::spawn(move || {
        // The penalties each snapshot shows: never fewer than before.
        let mut shown = Vec::new();
        loop {
            match updates.blocking_recv() {
                Ok(text) => {
                    let message: Value = serde_json::from_str(&text).unwrap();
                    if message["type"] == "snapshot" {
                        shown.push(message["penalties"].as_array().unwrap().len());
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return shown,
            }
        }
    });
    let threads: Vec<_> = (0..6)
        .map(|thread| {
            let app = app.clone();
            std::thread::spawn(move || {
                for n in 0..20 {
                    let penalty = json!({"type": "give_penalty", "lane": thread % 2,
                        "name": format!("{thread}-{n}"),
                        "penalty": {"kind": "time", "time_ms": 1000}});
                    app.handle(&penalty.to_string(), STAFF).unwrap();
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    // In the order the session gave them.
    let given: Vec<String> = snapshot(&app)["penalties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|penalty| penalty["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(given.len(), 120);
    let journaled: Vec<String> = app
        .roster()
        .db()
        .journal()
        .unwrap()
        .iter()
        .map(|entry| serde_json::from_str::<Value>(entry).unwrap())
        .filter(|entry| entry["type"] == "penalty")
        .map(|entry| entry["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(journaled, given);
    drop(app);
    let shown = watcher.join().unwrap();
    assert!(
        shown.is_sorted(),
        "a snapshot showed fewer penalties than one before it: {shown:?}"
    );
    assert_eq!(shown.last(), Some(&120));
}

#[test]
fn a_race_survives_a_restart_of_the_service() {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, events) = app_on(&folder, db.clone());
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"sim_pass","lane":1}"#, STAFF)
        .unwrap();
    app.main_event(events.try_recv().unwrap());
    app.tick();
    assert!(db.lock().unwrap().journal().unwrap().len() >= 4);
    assert!(db.lock().unwrap().journal_clock().unwrap().is_some());
    drop(app);

    let (app, _events) = app_on(&folder, db.clone());
    let offer = &status(&app)["recovery"];
    assert_eq!(offer["kind"], "race");
    assert_eq!(
        app.handle(r#"{"type":"recover_run"}"#, None),
        Err(ErrorCode::Unauthorized)
    );
    app.handle(r#"{"type":"recover_run"}"#, STAFF).unwrap();
    assert_eq!(snapshot(&app)["state"], "paused");
    assert_eq!(status(&app)["recovery"], Value::Null);
    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    assert!(db.lock().unwrap().journal().unwrap().is_empty());

    // Nothing to continue: no question.
    let (app, _events) = app_on(&folder, db);
    assert_eq!(status(&app)["recovery"], Value::Null);
}

#[test]
fn a_race_begun_before_the_connectors_were_renamed_is_continued() {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, _events) = app_on(&folder, db.clone());
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    drop(app);

    // The journal as 0.2.0 wrote it on a track of the Due.
    {
        let db = db.lock().unwrap();
        let entries = db.journal().unwrap();
        db.clear_journal().unwrap();
        for entry in entries {
            let mut entry: Value = serde_json::from_str(&entry).unwrap();
            if entry.get("track").is_some() {
                entry["track_id"] = "club".into();
                entry["track"] = COCKPITXP_DUE_TRACK
                    .replace("cockpitxp_arduino_due", "legacy_arduino_due")
                    .into();
            }
            db.append_journal(&entry.to_string()).unwrap();
        }
        let journal = db.journal().unwrap().concat();
        assert!(journal.contains("legacy_arduino_due"), "{journal}");
        db.set_journal_clock(1_000).unwrap();
    }

    let (app, _events) = app_on(&folder, db);
    assert_eq!(status(&app)["recovery"]["kind"], "race");
    app.handle(r#"{"type":"recover_run"}"#, STAFF).unwrap();
    assert_eq!(snapshot(&app)["state"], "paused");
    assert_eq!(
        app.session().track().main_device().connection.kind(),
        ControllerKind::CockpitXpDue
    );
}

#[test]
fn a_result_lost_after_the_journal_was_written_is_saved_on_the_next_start() {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, events) = app_on(&folder, db.clone());
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"sim_pass","lane":1}"#, STAFF)
        .unwrap();
    app.main_event(events.try_recv().unwrap());
    app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    let saved = db.lock().unwrap().results().unwrap();
    assert_eq!(saved.len(), 1);
    drop(app);

    // Saved before the service stopped: kept as it is.
    let (app, _events) = app_on(&folder, db.clone());
    assert_eq!(status(&app)["recovery"], Value::Null);
    let results = db.lock().unwrap().results().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, saved[0].id);
    drop(app);

    // As if the service had stopped between the journal and the result.
    let (app, events) = app_on(&folder, db.clone());
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
        .unwrap();
    app.main_event(events.try_recv().unwrap());
    app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    let run = app.run_id().unwrap();
    let lost = db
        .lock()
        .unwrap()
        .run_results(&run)
        .unwrap()
        .remove(0)
        .result;
    db.lock()
        .unwrap()
        .forget_run(&run, slotpilot_store::lap_log::DriveState::Deleted, None)
        .unwrap()
        .laps
        .unwrap();
    drop(app);

    let (app, _events) = app_on(&folder, db.clone());
    assert_eq!(status(&app)["recovery"], Value::Null);
    let results = db.lock().unwrap().run_results(&run).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].result.entries, lost.entries);
    assert!(db.lock().unwrap().journal().unwrap().is_empty());
    assert_eq!(db.lock().unwrap().results().unwrap().len(), 2);
    drop(app);
}

#[test]
fn a_penalty_lost_after_the_journal_was_written_is_saved_on_the_next_start() {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, events) = app_on(&folder, db.clone());
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
        .unwrap();
    app.main_event(events.try_recv().unwrap());
    app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    let run = app.run_id().unwrap();
    let unpenalized = db.lock().unwrap().run_results(&run).unwrap().remove(0);
    // A penalty after the end saves the result again.
    let penalty = json!({"type": "give_penalty", "lane": 0, "name": "Pushing",
                         "penalty": {"kind": "time", "time_ms": 5000}});
    app.handle(&penalty.to_string(), STAFF).unwrap();
    let penalized = db.lock().unwrap().run_results(&run).unwrap().remove(0);
    assert_eq!(penalized.result.penalties.len(), 1);
    // As if the service had stopped between the journal and the result.
    db.lock()
        .unwrap()
        .update_result(unpenalized.id, &unpenalized.result)
        .unwrap();
    drop(app);

    let (app, _events) = app_on(&folder, db.clone());
    let results = db.lock().unwrap().run_results(&run).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, unpenalized.id);
    let penalty = |result: &slotpilot_store::RaceResult| {
        let penalty = &result.penalties[0];
        (penalty.id, penalty.penalty, penalty.name.clone())
    };
    assert_eq!(results[0].result.penalties.len(), 1);
    assert_eq!(penalty(&results[0].result), penalty(&penalized.result));
    drop(app);
}

#[test]
fn setup_choices_survive_a_restart_of_the_service() {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, _events) = app_on(&folder, db.clone());
    choose_heats(&app, &folder);
    let anna = add_driver(&app, "Anna");
    let bert = add_driver(&app, "Bert");
    let carl = add_driver(&app, "Carl");
    let set = json!({"type": "set_entrants", "entrants": [
        {"driver": carl, "car": null},
        {"driver": anna, "car": null},
        {"driver": bert, "car": null},
    ]});
    app.handle(&set.to_string(), STAFF).unwrap();
    app.handle(r#"{"type":"set_start_order","order":"manual"}"#, STAFF)
        .unwrap();
    drop(app);

    // Bert was deleted while the service was down.
    let photos = Photos::new(folder.path());
    db.lock()
        .unwrap()
        .delete_driver(DriverId(bert), &photos)
        .unwrap();
    let (app, _events) = app_on(&folder, db.clone());
    let state = snapshot(&app);
    assert_eq!(state["race_profile"]["id"], "heats");
    assert_eq!(state["meeting"]["order"], "manual");
    assert_eq!(entrant_names(&app), ["Carl", "Anna"]);

    app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
        .unwrap();
    drop(app);
    let (app, _events) = app_on(&folder, db);
    assert_eq!(snapshot(&app)["kind"], "practice");
}

#[test]
fn a_changed_length_survives_a_restart_and_leaves_the_profile_file_alone() {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, _events) = app_on(&folder, db.clone());
    app.handle(r#"{"type":"select_race","id":"laps-10"}"#, STAFF)
        .unwrap();
    let file = fs::read_to_string(folder.path().join("races/laps-10.json")).unwrap();
    let set = json!({"type": "set_length", "kind": "race", "length": {"kind": "laps", "laps": 15}});
    assert_eq!(
        app.handle(&set.to_string(), None),
        Err(ErrorCode::Unauthorized)
    );
    app.handle(&set.to_string(), STAFF).unwrap();
    let wrong =
        json!({"type": "set_length", "kind": "race", "length": {"kind": "time", "duration_s": 60}});
    assert_eq!(
        app.handle(&wrong.to_string(), STAFF),
        Err(ErrorCode::Invalid)
    );
    assert_eq!(
        status(&app)["setup_length"],
        json!({
            "kind": "race",
            "profile": {"kind": "laps", "laps": 10},
            "changed": {"kind": "laps", "laps": 15},
        })
    );
    assert_eq!(snapshot(&app)["mode"], json!({"kind": "laps", "laps": 15}));
    // The profile edited meanwhile keeps it, its file stays its own.
    rename_race(&app, "laps-10", "Club race");
    assert_eq!(snapshot(&app)["mode"], json!({"kind": "laps", "laps": 15}));
    let edited = fs::read_to_string(folder.path().join("races/laps-10.json")).unwrap();
    assert_eq!(
        edited,
        file.replace(r#""name": "10 laps""#, r#""name": "Club race""#)
    );
    drop(app);

    let (app, _events) = app_on(&folder, db.clone());
    assert_eq!(snapshot(&app)["mode"], json!({"kind": "laps", "laps": 15}));
    assert_eq!(
        status(&app)["setup_length"]["changed"],
        json!({"kind": "laps", "laps": 15})
    );
    // While a race runs it stays.
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    assert_eq!(
        app.handle(&set.to_string(), STAFF),
        Err(ErrorCode::NotAllowed)
    );
    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    // Another profile drops it.
    choose_heats(&app, &folder);
    assert_eq!(status(&app)["setup_length"]["changed"], Value::Null);
    drop(app);
    let (app, _events) = app_on(&folder, db);
    assert_eq!(status(&app)["setup_length"]["changed"], Value::Null);
}

#[test]
fn a_mini_race_is_set_up_by_race_control_and_survives_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, _events) = app_on(&folder, db.clone());
    let set = json!({"type": "set_mini", "mini": {
        "length": {"kind": "time", "duration_s": 120},
        "fuel_per_lap": 4,
        "start_lights": false,
    }});
    assert_eq!(
        app.handle(&set.to_string(), None),
        Err(ErrorCode::Unauthorized)
    );
    app.handle(&set.to_string(), STAFF).unwrap();
    app.handle(r#"{"type":"select_kind","kind":"mini"}"#, STAFF)
        .unwrap();
    let zero = json!({"type": "set_mini", "mini": {"length": {"kind": "laps", "laps": 0}}});
    assert_eq!(
        app.handle(&zero.to_string(), STAFF),
        Err(ErrorCode::Invalid)
    );
    drop(app);

    let (app, _events) = app_on(&folder, db);
    let state = snapshot(&app);
    assert_eq!(state["kind"], "mini");
    assert_eq!(
        state["mode"],
        json!({"kind": "time", "duration_ms": 120_000})
    );
    assert_eq!(state["fuel"], true);
    assert_eq!(status(&app)["mini"]["fuel_per_lap"], 4.0);
}
