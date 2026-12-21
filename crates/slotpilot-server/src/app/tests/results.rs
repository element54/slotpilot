//! Tests of saved results: the names of runs, saving and deleting, the
//! track record and the series a race goes to.

use super::*;

#[test]
fn a_start_names_its_run() {
    let (app, _events, _folder) = app();
    let db = || app.roster().db();
    app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
        .unwrap();
    let long = format!(r#"{{"type":"start","name":"{}"}}"#, "x".repeat(61));
    assert_eq!(app.handle(&long, STAFF), Err(ErrorCode::Invalid));
    assert!(app.in_setup());
    app.handle(r#"{"type":"start","name":"  Club practice "}"#, STAFF)
        .unwrap();
    let run = app.run_id().unwrap();
    assert_eq!(
        db().run_name(&run).unwrap().as_deref(),
        Some("Club practice")
    );
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    let results = db().results().unwrap();
    assert_eq!(results[0].name.as_deref(), Some("Club practice"));
    // Discarded, the run takes its name along.
    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    assert_eq!(db().run_name(&run).unwrap(), None);
    // A start without a name names nothing once the name of the next
    // run is taken away.
    app.handle(r#"{"type":"name_next_run","name":""}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"start","name":"  "}"#, STAFF)
        .unwrap();
    let next = app.run_id().unwrap();
    assert_ne!(next, run);
    assert_eq!(db().run_name(&next).unwrap(), None);
}

#[test]
fn the_name_of_the_next_run_is_shared_with_every_display() {
    let (app, _events, _folder) = app();
    let db = || app.roster().db();
    app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
        .unwrap();
    let name = r#"{"type":"name_next_run","name":"  Club practice "}"#;
    assert_eq!(app.handle(name, None), Err(ErrorCode::Unauthorized));
    let long = format!(r#"{{"type":"name_next_run","name":"{}"}}"#, "x".repeat(61));
    assert_eq!(app.handle(&long, STAFF), Err(ErrorCode::Invalid));
    assert_eq!(snapshot(&app).get("next_run_name"), None);
    let mut updates = app.subscribe();
    app.handle(name, STAFF).unwrap();
    let sent: Vec<Value> = std::iter::from_fn(|| updates.try_recv().ok())
        .map(|text| serde_json::from_str::<Value>(&text).unwrap())
        .filter(|message| message["type"] == "snapshot")
        .collect();
    assert_eq!(sent.last().unwrap()["next_run_name"], "Club practice");

    // A start without a name of its own, as the buttons over a race
    // view give it, names the run with it.
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    let run = app.run_id().unwrap();
    assert_eq!(
        db().run_name(&run).unwrap().as_deref(),
        Some("Club practice")
    );
    assert_eq!(snapshot(&app)["next_run_name"], "Club practice");
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
    assert_eq!(snapshot(&app).get("next_run_name"), None);

    // A start's own name wins and becomes the name of the next run.
    app.handle(r#"{"type":"name_next_run","name":"Warm-up"}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"start","name":"Final"}"#, STAFF)
        .unwrap();
    let run = app.run_id().unwrap();
    assert_eq!(db().run_name(&run).unwrap().as_deref(), Some("Final"));
    assert_eq!(snapshot(&app)["next_run_name"], "Final");
    // One refused keeps the name as it was.
    assert_eq!(
        app.handle(r#"{"type":"start","name":"Other"}"#, STAFF),
        Err(ErrorCode::NotAllowed)
    );
    assert_eq!(snapshot(&app)["next_run_name"], "Final");
    // Taken away with nothing in it, also while a run is under way.
    app.handle(r#"{"type":"name_next_run"}"#, STAFF).unwrap();
    assert_eq!(snapshot(&app).get("next_run_name"), None);
    assert_eq!(db().run_name(&run).unwrap().as_deref(), Some("Final"));
}

#[test]
fn the_name_of_the_next_run_survives_a_restart_of_the_service() {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, _events) = app_on(&folder, db.clone());
    app.handle(r#"{"type":"name_next_run","name":"Club race"}"#, STAFF)
        .unwrap();
    drop(app);
    let (app, _events) = app_on(&folder, db.clone());
    assert_eq!(snapshot(&app)["next_run_name"], "Club race");
    app.handle(r#"{"type":"name_next_run","name":""}"#, STAFF)
        .unwrap();
    drop(app);
    let (app, _events) = app_on(&folder, db);
    assert_eq!(snapshot(&app).get("next_run_name"), None);
}

#[test]
fn finished_runs_are_saved_and_discarded_ones_deleted() {
    let (app, _events, _folder) = app();
    app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    let results = app.roster().db().results().unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(
        results[0].result.kind,
        slotpilot_store::ResultKind::Practice
    );
    // Discarding the ended practice throws its result away.
    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    assert!(app.roster().db().results().unwrap().is_empty());
}

#[test]
fn the_session_learns_the_track_record_from_the_saved_results() {
    let (app, _events, _folder) = app();
    app.publish();
    assert_eq!(app.session().wants_track_record(), None);
    assert_eq!(app.session().track_record_ms(), None);
    // A practice on the chosen track, saved as it ends, with laps.
    app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    let mut saved = app.roster().db().results().unwrap().remove(0);
    saved.result.entries.push(slotpilot_store::ResultEntry {
        reaction_s: None,
        start_gap_s: None,
        metre_lap: None,
        levels: None,
        shared_place: None,
        knocked_out: None,
        tires: None,
        position: 1,
        lane: Some(1),
        driver: None,
        car: None,
        laps: 2,
        time_s: None,
        best_lap_s: Some(3.456),
        penalty_s: 0.0,
        finished: false,
        heats: None,
        lap_times_s: vec![4.0, 3.456],
        timed_laps: Vec::new(),
        laps_deducted: 0,
        disqualified: false,
        lap_timing: Vec::new(),
        scale: None,
        pit_stops: Vec::new(),
        team: None,
        drivers: Vec::new(),
        driver_changes: Vec::new(),
        lap_drivers: Vec::new(),
    });
    app.roster()
        .db()
        .update_result(saved.id, &saved.result)
        .unwrap();
    // The session asks again after a result was saved or another track
    // was chosen.
    app.session().set_track_record("elsewhere", None);
    app.publish();
    assert_eq!(app.session().track_record_ms(), Some(3_456));
}

#[test]
fn a_race_saved_goes_to_the_series_chosen_and_shows_its_table() {
    use slotpilot_store::{PointsScheme, RoundInput, SeriesId, SeriesInput};
    let (app, events, _folder) = app();
    let anna = add_driver(&app, "Anna");
    let (series, round) = {
        let db = app.roster().db();
        let series = db
            .create_series(&SeriesInput {
                name: "Cup".to_owned(),
                scheme: PointsScheme::f1(),
                ..SeriesInput::default()
            })
            .unwrap();
        let round = db
            .add_round(SeriesId(series.id), &RoundInput::default())
            .unwrap();
        (series.id, round.0)
    };
    app.set_series_choice(Some(SeriesChoice {
        series,
        round: Some(round),
    }));
    assert_eq!(
        snapshot(&app)["series_choice"],
        json!({"series": series, "round": round})
    );
    let assign = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
    app.handle(&assign.to_string(), STAFF).unwrap();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    for lane in [0, 0] {
        let pass = json!({"type": "sim_pass", "lane": lane});
        app.handle(&pass.to_string(), STAFF).unwrap();
        app.main_event(events.try_recv().unwrap());
    }
    app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    let last = snapshot(&app);
    assert_eq!(last["state"], "over");
    let table = &last["podium"]["series"];
    assert_eq!(table["name"], "Cup");
    assert_eq!(table["kind"], "drivers");
    assert_eq!(table["round_number"], 1);
    assert_eq!(table["rows"][0]["name"], "Anna");
    assert_eq!(table["rows"][0]["points"], 25);
    assert_eq!(table["rows"][0]["gained"], 25);
    // The round chosen has its race: the next result goes to the next.
    assert_eq!(
        last["series_choice"],
        json!({"series": series, "round": null})
    );
    assert_eq!(app.series_choice().unwrap().round, None);
    let rounds = app
        .roster()
        .db()
        .series(SeriesId(series))
        .unwrap()
        .unwrap()
        .rounds;
    assert!(rounds[0].race.is_some());
}
