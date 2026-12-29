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

/// Three guests: two drivers named Jonas Keller born 1987 and 2001 and Anna Berg born
/// 1990, on the first three lanes.
fn same_named_drivers(app: &App, folder: &TempDir) {
    choose_three_lanes(app, folder);
    for (lane, (name, date)) in [
        ("Jonas Keller", "1987-05-03"),
        ("Jonas Keller", "2001-11-30"),
        ("Anna Berg", "1990-07-14"),
    ]
    .into_iter()
    .enumerate()
    {
        let id = app
            .roster()
            .db()
            .create_driver(&DriverInput {
                birth_date: Some(Some(date.to_owned())),
                guest: Some(true),
                ..DriverInput::named(name, "DRV")
            })
            .unwrap()
            .id;
        let assign = json!({"type": "assign_lane", "lane": lane, "driver": id.0, "car": null});
        app.handle(&assign.to_string(), STAFF).unwrap();
    }
}

/// What nothing public may have: the full dates, Anna's year, and that
/// the drivers are guests.
const HIDDEN: [&str; 9] = [
    "1987-05-03",
    "2001-11-30",
    "1990-07-14",
    "(1990)",
    "year\":1990",
    "year\": 1990",
    "birth_date",
    "known_year",
    "guest\":",
];

/// Neither a full birth date nor the year of anyone but the two of the
/// same name is in `text`, whose names are said to be those of `what`.
fn assert_only_needed_years(what: &str, text: &str) {
    assert!(text.contains("Jonas Keller"), "{what} names nobody: {text}");
    for hidden in HIDDEN {
        assert!(!text.contains(hidden), "{hidden} in {what}: {text}");
    }
    for year in ["1987", "2001"] {
        assert!(text.contains(year), "no {year} in {what}: {text}");
    }
}

#[test]
fn what_is_public_has_at_most_the_years_of_namesakes() {
    let (app, _events, folder) = app();
    same_named_drivers(&app, &folder);
    app.handle(r#"{"type":"select_kind","kind":"race"}"#, STAFF)
        .unwrap();
    let mut updates = app.subscribe();
    assert_only_needed_years("setup", &snapshot(&app).to_string());
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    for lane in [0, 1, 2] {
        let pass = json!({"type": "sim_pass", "lane": lane}).to_string();
        app.handle(&pass, STAFF).unwrap();
    }
    let running = snapshot(&app);
    assert_only_needed_years("race", &running.to_string());
    let shown: Vec<_> = (0..3)
        .map(|lane| &running["track"]["lanes"][lane]["driver"]["birth_year"])
        .collect();
    assert_eq!(shown, [&json!(1987), &json!(2001), &Value::Null]);
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    // Every message the displays and plugins got, announcements among them.
    while let Ok(message) = updates.try_recv() {
        for hidden in HIDDEN {
            assert!(!message.contains(hidden), "{hidden} in {message}");
        }
    }
    assert_only_needed_years("winner screen", &snapshot(&app)["podium"].to_string());
    let saved = app.roster().db().results().unwrap().remove(0);
    assert_only_needed_years("result file", &saved.result.to_file_json(None));
    assert_only_needed_years("result CSV", &saved.result.to_csv(&[]));
    // A driver renamed since: the result stays as it was at the run, and
    // the replay shows it so.
    {
        let db = app.roster().db();
        let mut driver = DriverInput::named("Jo Other", "JOO");
        driver.birth_date = Some(Some("1987-05-03".to_owned()));
        db.update_driver(DriverId(1), &driver).unwrap();
    }
    app.refresh_field();
    app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
    let setup = snapshot(&app)["track"].to_string();
    assert!(
        !setup.contains("birth_year"),
        "nobody shares a name: {setup}"
    );
    let again = app.roster().db().results().unwrap().remove(0);
    assert_eq!(again.result, saved.result);
}

#[test]
fn a_driver_who_waits_without_a_lane_needs_no_year() {
    let (app, _events, folder) = app();
    same_named_drivers(&app, &folder);
    let wait = r#"{"type":"place_entrant","driver":2,"lane":null}"#;
    app.handle(wait, STAFF).unwrap();
    let setup = snapshot(&app)["track"].to_string();
    assert!(setup.contains("Jonas Keller"));
    assert!(!setup.contains("birth_year"), "{setup}");
    // The field lists both, and tells them apart.
    let years: Vec<_> = status(&app)["field"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["driver"]["birth_year"].as_i64())
        .collect();
    assert_eq!(years, [Some(1987), Some(2001), None]);
}

#[test]
fn drivers_of_a_race_in_heats_and_of_teams_show_the_years_they_need() {
    let (app, _events, folder) = app();
    same_named_drivers(&app, &folder);
    let entrant = |driver, co_drivers| EntrantInput {
        driver,
        car: None,
        team: None,
        co_drivers,
    };
    let years = |wanted: &[EntrantInput]| -> Vec<Vec<Option<i32>>> {
        app.roster()
            .entrants(wanted, false)
            .unwrap()
            .iter()
            .map(|entrant| {
                std::iter::once(&entrant.driver)
                    .chain(&entrant.drivers)
                    .map(|driver| driver.birth_year)
                    .collect()
            })
            .collect()
    };
    assert_eq!(
        years(&[entrant(1, vec![]), entrant(3, vec![])]),
        [[None], [None]]
    );
    // The namesake is a member of another team.
    assert_eq!(
        years(&[entrant(1, vec![]), entrant(3, vec![2])]),
        [vec![Some(1987)], vec![None, None, Some(2001)]]
    );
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
        runs: Vec::new(),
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
        laps_off_pace: Vec::new(),
        named_best_lap_s: None,
        untimed_laps: 0,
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
fn the_snapshot_carries_the_track_record_as_it_stands() {
    let (app, events, folder) = app();
    let track = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Quick",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}}],
        "lanes": [{"color": "#3b82f6", "min_lap_s": 0.01}]}"##;
    fs::write(folder.path().join("tracks/quick.json"), track).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"quick"}"#, STAFF)
        .unwrap();
    let practice = |app: &App| {
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        // One lap, longer than the shortest one counted.
        std::thread::sleep(Duration::from_millis(30));
        app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
    };
    // Without a saved lap there is none, also not once laps are driven.
    assert!(snapshot(&app).get("track_record_ms").is_none());
    practice(&app);
    assert!(snapshot(&app)["standings"][0]["best_lap_ms"].is_u64());
    assert!(snapshot(&app).get("track_record_ms").is_none());
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    // The run saved, its best lap is the record.
    let mut saved = app.roster().db().results().unwrap().remove(0);
    let record = |app: &App| snapshot(app)["track_record_ms"].as_u64();
    assert!(record(&app).is_some());
    // As the saved result is corrected, though nothing else happens.
    let keep = |saved: &slotpilot_store::SavedResult| {
        app.roster()
            .db()
            .update_result(saved.id, &saved.result)
            .unwrap();
    };
    saved.result.entries[0].lap_times_s = vec![9_000.0];
    keep(&saved);
    assert_eq!(record(&app), Some(9_000_000));
    app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
    assert_eq!(record(&app), Some(9_000_000));
    // A faster lap of the run under way is the record at once, and no
    // longer once the run is thrown away.
    practice(&app);
    let best = snapshot(&app)["standings"][0]["best_lap_ms"].as_u64();
    assert!(best.is_some_and(|best| best < 9_000_000));
    assert_eq!(record(&app), best);
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    assert_eq!(record(&app), best);
    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    assert_eq!(record(&app), Some(9_000_000));
    // The last result deleted, no record is left.
    app.roster().db().delete_result(saved.id).unwrap();
    assert_eq!(record(&app), None);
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
