//! Tests of the drivers and cars on the lanes and of the drivers of a
//! race in heats.

use super::*;

#[test]
fn race_control_assigns_drivers_and_cars_to_lanes() {
    let (app, _events, _folder) = app();
    let anna = add_driver(&app, "Anna");
    let car = app
        .roster()
        .db()
        .create_car(&CarInput {
            name: "BMW M4".into(),
            ..CarInput::default()
        })
        .unwrap()
        .id
        .0;
    let mut updates = app.subscribe();
    let message = json!({"type": "assign_lane", "lane": 1, "driver": anna, "car": car});
    assert_eq!(app.handle(&message.to_string(), STAFF), Ok(()));
    assert!(updates.try_recv().is_ok());
    let lane = snapshot(&app)["track"]["lanes"][1].clone();
    assert_eq!(lane["driver"]["name"], "Anna");
    assert_eq!(lane["car"]["name"], "BMW M4");

    // Clearing the lane again.
    let message = json!({"type": "assign_lane", "lane": 1, "driver": null, "car": null});
    assert_eq!(app.handle(&message.to_string(), STAFF), Ok(()));
    assert_eq!(snapshot(&app)["track"]["lanes"][1]["driver"], Value::Null);
}

#[test]
fn race_control_chooses_the_drivers_of_a_race_in_heats() {
    let (app, _events, folder) = app();
    assert_eq!(snapshot(&app)["meeting"], Value::Null);
    choose_heats(&app, &folder);
    let anna = add_driver(&app, "Anna");
    let bert = add_driver(&app, "Bert");
    let carl = add_driver(&app, "Carl");
    let set = json!({"type": "set_entrants", "entrants": [
        {"driver": carl, "car": null},
        {"driver": anna, "car": null},
        {"driver": bert, "car": null},
    ]})
    .to_string();
    assert_eq!(app.handle(&set, None), Err(ErrorCode::Unauthorized));
    assert_eq!(app.handle(&set, STAFF), Ok(()));
    let manual = r#"{"type":"set_start_order","order":"manual"}"#;
    assert_eq!(app.handle(manual, STAFF), Ok(()));
    assert_eq!(entrant_names(&app), ["Carl", "Anna", "Bert"]);
    assert_eq!(snapshot(&app)["meeting"]["order"], "manual");
    assert_eq!(app.handle(r#"{"type":"draw_start_order"}"#, STAFF), Ok(()));
    assert_eq!(snapshot(&app)["meeting"]["order"], "random");
    assert_eq!(entrant_names(&app).len(), 3);

    let unknown = json!({"type": "set_entrants", "entrants": [{"driver": 99, "car": null}]});
    assert_eq!(
        app.handle(&unknown.to_string(), STAFF),
        Err(ErrorCode::UnknownDriver)
    );
    let unknown = json!({"type": "set_entrants", "entrants": [{"driver": anna, "car": 99}]});
    assert_eq!(
        app.handle(&unknown.to_string(), STAFF),
        Err(ErrorCode::UnknownCar)
    );

    // Renamed and deleted drivers show up at the next refresh.
    app.roster()
        .db()
        .update_driver(DriverId(anna), &DriverInput::named("Anna Berg", "BER"))
        .unwrap();
    app.roster()
        .db()
        .delete_driver(DriverId(bert), app.roster().photos())
        .unwrap();
    app.refresh_field();
    let mut names = entrant_names(&app);
    names.sort();
    assert_eq!(names, ["Anna Berg", "Carl"]);

    assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
    assert_eq!(snapshot(&app)["meeting"]["current_heat"], 0);
    assert_eq!(app.handle(r#"{"type":"discard_heat"}"#, STAFF), Ok(()));
    assert_eq!(snapshot(&app)["state"], "between_runs");
    assert_eq!(app.handle(&set, STAFF), Err(ErrorCode::NotAllowed));
}

#[test]
fn a_heat_that_is_nobodys_last_ends_live_once_the_cars_rolled_out() {
    let (app, _events, folder) = app();
    choose_heats(&app, &folder);
    let mut race = app.session().race_profile().clone();
    race.rules.mode = slotpilot_core::RaceMode::Time(std::time::Duration::from_secs(1));
    race.rules.time_end = slotpilot_core::TimeEnd::MetreLap;
    fs::write(folder.path().join("races/heats.json"), race.to_json()).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    // Everyone drives on every lane, so the first heat is nobody's last.
    let entrants: Vec<_> = ["Anna", "Bert", "Carl"]
        .map(|name| json!({"driver": add_driver(&app, name)}))
        .into();
    let set = json!({"type": "set_entrants", "entrants": entrants});
    assert_eq!(app.handle(&set.to_string(), STAFF), Ok(()));
    assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
    // As the service does: a tick now and then for as long as it is live.
    let mut states = Vec::new();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.is_live() && std::time::Instant::now() < end {
        app.tick();
        let state = snapshot(&app)["state"].as_str().unwrap().to_owned();
        if states.last() != Some(&state) {
            states.push(state);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(states, ["running", "metre_laps", "between_runs"]);
}

#[test]
fn a_race_in_heats_without_drivers_is_refused() {
    let (app, _events, folder) = app();
    choose_heats(&app, &folder);
    assert_eq!(
        app.handle(r#"{"type":"start"}"#, STAFF),
        Err(ErrorCode::NoEntrants)
    );
}

#[test]
fn assigning_unknown_drivers_cars_or_lanes_is_refused() {
    let (app, _events, _folder) = app();
    let assign = |lane: usize, driver: Option<i64>, car: Option<i64>| {
        let message = json!({"type": "assign_lane", "lane": lane, "driver": driver, "car": car});
        app.handle(&message.to_string(), STAFF)
    };
    assert_eq!(assign(0, Some(9), None), Err(ErrorCode::UnknownDriver));
    assert_eq!(assign(0, None, Some(9)), Err(ErrorCode::UnknownCar));
    assert_eq!(
        assign(slotpilot_store::MAX_LANES, None, None),
        Err(ErrorCode::UnknownLane)
    );
}

#[test]
fn lanes_are_assigned_only_before_the_start_and_by_race_control() {
    let (app, _events, _folder) = app();
    let anna = add_driver(&app, "Anna");
    let message = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
    assert_eq!(
        app.handle(&message.to_string(), None),
        Err(ErrorCode::Unauthorized)
    );
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    assert_eq!(
        app.handle(&message.to_string(), STAFF),
        Err(ErrorCode::NotAllowed)
    );
}

/// Who is in the field, by name, each with their lane.
fn field(app: &App) -> Vec<(String, Option<u64>)> {
    status(app)["field"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let name = entry["driver"]["name"].as_str().unwrap().to_owned();
            (name, entry["lane"].as_u64())
        })
        .collect()
}

fn at(name: &str, lane: impl Into<Option<u64>>) -> (String, Option<u64>) {
    (name.to_owned(), lane.into())
}

fn command(app: &App, message: Value) -> Result<(), ErrorCode> {
    app.handle(&message.to_string(), STAFF)
}

#[test]
fn race_control_fills_and_changes_the_field() {
    let (app, _events, _folder) = app();
    let lanes = snapshot(&app)["track"]["lanes"].as_array().unwrap().len() as u64;
    let names: Vec<String> = (0..=lanes).map(|n| format!("Driver {n}")).collect();
    let ids: Vec<i64> = names.iter().map(|name| add_driver(&app, name)).collect();
    let all: Vec<Value> = ids
        .iter()
        .map(|id| json!({"driver": id, "car": null}))
        .collect();
    let mut updates = app.subscribe();
    command(&app, json!({"type": "add_entrants", "entrants": all})).unwrap();
    assert!(sent(&mut updates).contains(&"status".to_owned()));
    // More than lanes: the last waits, and no race starts without them.
    assert_eq!(field(&app).last(), Some(&at(&names[lanes as usize], None)));
    let start = json!({"type": "start"});
    assert_eq!(
        command(&app, start.clone()),
        Err(ErrorCode::DriversWithoutLane)
    );
    let left_out = &snapshot(&app)["drivers_without_lane"];
    assert_eq!(
        left_out[0]["driver"]["name"],
        names[lanes as usize].as_str()
    );

    let place = json!({"type": "place_entrant", "driver": ids[lanes as usize], "lane": 0});
    command(&app, place).unwrap();
    assert_eq!(field(&app)[0], at(&names[0], None));
    command(&app, json!({"type": "remove_entrant", "driver": ids[0]})).unwrap();
    assert!(snapshot(&app).get("drivers_without_lane").is_none());
    let last = ids[lanes as usize];
    command(
        &app,
        json!({"type": "move_entrant", "driver": last, "to": 0}),
    )
    .unwrap();
    assert_eq!(field(&app)[0], at(&names[lanes as usize], 0));
    assert_eq!(
        command(&app, json!({"type": "remove_entrant", "driver": ids[0]})),
        Err(ErrorCode::UnknownDriver)
    );
    assert_eq!(command(&app, start), Ok(()));
}

#[test]
fn a_field_with_someone_or_something_unknown_is_refused() {
    let (app, _events, _folder) = app();
    let anna = add_driver(&app, "Anna");
    let bert = add_driver(&app, "Bert");
    let assign = |rest: Value| {
        let mut message = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
        for (key, value) in rest.as_object().unwrap() {
            message[key] = value.clone();
        }
        command(&app, message)
    };
    assert_eq!(assign(json!({"team": 9})), Err(ErrorCode::UnknownTeam));
    assert_eq!(
        assign(json!({"co_drivers": [bert, bert]})),
        Err(ErrorCode::DriverTwice)
    );
    assert_eq!(
        assign(json!({"driver": null, "co_drivers": [bert]})),
        Err(ErrorCode::UnknownDriver)
    );
    let lanes = snapshot(&app)["track"]["lanes"].as_array().unwrap().len();
    assert_eq!(assign(json!({"lane": lanes})), Err(ErrorCode::UnknownLane));
    let twice = json!([{"driver": anna, "car": null}, {"driver": anna, "car": null}]);
    assert_eq!(
        command(&app, json!({"type": "set_entrants", "entrants": twice})),
        Err(ErrorCode::DriverTwice)
    );
    assert_eq!(
        command(
            &app,
            json!({"type": "add_entrants", "entrants": [{"driver": 99, "car": null}]})
        ),
        Err(ErrorCode::UnknownDriver)
    );
    assert!(field(&app).is_empty());
}

#[test]
fn a_team_whose_starter_was_deleted_starts_with_the_next() {
    let (app, _events, _folder) = app();
    let [anna, bert, carl] = ["Anna", "Bert", "Carl"].map(|name| add_driver(&app, name));
    let team = json!({"type": "assign_lane", "lane": 1, "driver": anna, "car": null, "co_drivers": [bert]});
    command(&app, team).unwrap();
    let single = json!({"type": "assign_lane", "lane": 0, "driver": carl, "car": null});
    command(&app, single).unwrap();
    for (gone, left) in [
        (anna, vec![at("Bert", 1), at("Carl", 0)]),
        (carl, vec![at("Bert", 1)]),
    ] {
        app.roster()
            .db()
            .delete_driver(DriverId(gone), app.roster().photos())
            .unwrap();
        app.refresh_field();
        assert_eq!(field(&app), left);
    }
}

/// The database of 0.3.0 with Anna and Bert on lanes 1 and 3 (and Emil on
/// one the track does not have), and Carl, Dora and Anna chosen for a race
/// in heats; `heats` was chosen last.
fn installed(folder: &TempDir, heats: bool) -> Arc<Mutex<Database>> {
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, _events) = app_on(folder, db.clone());
    choose_three_lanes(&app, folder);
    choose_heats(&app, folder);
    let [anna, bert, carl, dora, emil] =
        ["Anna", "Bert", "Carl", "Dora", "Emil"].map(|name| add_driver(&app, name));
    let lanes = snapshot(&app)["track"]["lanes"].as_array().unwrap().len();
    if !heats {
        command(&app, json!({"type": "select_kind", "kind": "practice"})).unwrap();
    }
    drop(app);
    let held = db.lock().unwrap();
    for (lane, driver) in [(0, anna), (2, bert), (lanes, emil)] {
        let assignment = slotpilot_store::LaneAssignment::single(Some(DriverId(driver)), None);
        held.set_lane_assignment(lane, &assignment).unwrap();
    }
    let mut choices: Value = serde_json::from_str(&held.setup_choices().unwrap().unwrap()).unwrap();
    choices.as_object_mut().unwrap().remove("lanes");
    choices["order"] = "manual".into();
    choices["entrants"] = [carl, dora, anna]
        .map(|driver| json!({"driver": driver, "car": null}))
        .to_vec()
        .into();
    held.set_setup_choices(&choices.to_string()).unwrap();
    drop(held);
    db
}

#[test]
fn an_update_from_0_3_0_takes_over_the_list_of_what_was_chosen_last() {
    let folder = tempfile::tempdir().unwrap();
    let db = installed(&folder, true);
    let (app, _events) = app_on(&folder, db.clone());
    let heats = [at("Carl", 0), at("Dora", 1), at("Anna", 2)];
    assert_eq!(field(&app), heats);
    assert_eq!(entrant_names(&app), ["Carl", "Dora", "Anna"]);

    // Taken over once: from then on the field is kept with the choices.
    let away = json!({"type": "place_entrant", "driver": 3, "lane": null});
    command(&app, away).unwrap();
    drop(app);
    let (app, _events) = app_on(&folder, db);
    assert_eq!(
        field(&app),
        [at("Carl", None), at("Dora", 1), at("Anna", 2)]
    );

    let folder = tempfile::tempdir().unwrap();
    let db = installed(&folder, false);
    let (app, _events) = app_on(&folder, db.clone());
    assert_eq!(field(&app), [at("Anna", 0), at("Bert", 2)]);
    assert!(snapshot(&app).get("drivers_without_lane").is_none());
    let clear = json!({"type": "assign_lane", "lane": 0, "driver": null, "car": null});
    command(&app, clear).unwrap();
    drop(app);
    let (app, _events) = app_on(&folder, db);
    assert_eq!(field(&app), [at("Bert", 2)]);
}

#[test]
fn a_car_on_a_lane_without_a_driver_is_kept_across_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, _events) = app_on(&folder, db.clone());
    let car = |name: &str| CarInput {
        name: name.into(),
        ..CarInput::default()
    };
    let gt3 = app.roster().db().create_car(&car("GT3")).unwrap().id.0;
    let assign = json!({"type": "assign_lane", "lane": 1, "driver": null, "car": gt3});
    command(&app, assign).unwrap();
    drop(app);
    let (app, _events) = app_on(&folder, db);
    let shown = |app: &App| snapshot(app)["track"]["lanes"][1]["car"]["name"].clone();
    assert_eq!(shown(&app), "GT3");
    app.roster()
        .db()
        .delete_car(CarId(gt3), app.roster().car_photos())
        .unwrap();
    app.refresh_field();
    assert_eq!(shown(&app), Value::Null);
}

#[test]
fn a_change_of_the_field_while_it_is_read_again_is_kept() {
    let (app, _events, _folder) = app();
    let drivers: Vec<i64> = ["Anna", "Bert"].map(|name| add_driver(&app, name)).into();
    let done = std::sync::atomic::AtomicBool::new(false);
    let ordering = std::sync::atomic::Ordering::Relaxed;
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(ordering) {
                app.refresh_field();
            }
        });
        let mut lost = 0;
        for round in 0..200 {
            let chosen = &drivers[..1 + round % 2];
            let entrants: Vec<_> = chosen.iter().map(|id| json!({"driver": id})).collect();
            let set = json!({"type": "set_entrants", "entrants": entrants});
            app.handle(&set.to_string(), STAFF).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1));
            lost += usize::from(app.session().entrant_ids().len() != chosen.len());
        }
        done.store(true, ordering);
        assert_eq!(lost, 0);
    });
}
