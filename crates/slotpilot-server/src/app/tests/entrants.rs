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
    app.refresh_lanes();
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

#[test]
fn the_snapshot_shows_assignments_made_before_the_service_started() {
    let (app, _events, _folder) = app();
    let anna = add_driver(&app, "Anna");
    app.roster()
        .db()
        .set_lane_assignment(0, &LaneAssignment::single(Some(DriverId(anna)), None))
        .unwrap();
    // Changes made outside the WebSocket show up after a refresh.
    assert_eq!(snapshot(&app)["track"]["lanes"][0]["driver"], Value::Null);
    app.refresh_lanes();
    assert_eq!(
        snapshot(&app)["track"]["lanes"][0]["driver"]["name"],
        "Anna"
    );
}
