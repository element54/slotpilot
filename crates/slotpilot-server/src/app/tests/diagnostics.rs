//! Tests of the page for testing the track profile, and of measuring how
//! long passes take to show.

use super::*;

#[test]
fn diagnostics_carry_the_names_of_the_pins() {
    let (app, _events, _folder) = app();
    app.attach(&main_id(&app), Arc::new(NamedPins));
    let info = app.diagnostics().devices[0].info.clone().unwrap();
    assert_eq!(info.device_id.as_deref(), Some("F00D"));
    assert_eq!(info.pins[0].label, "DI1");
}

#[test]
fn passes_send_no_probe_until_an_administrator_switches_measuring_on() {
    let (app, _events, _folder) = app();
    assert!(!app.diagnostics().latency_on);
    let mut updates = app.subscribe();
    let at = app.session().devices().now();
    app.main_event(TrackEvent::Pass { lane: 1, at });
    let first: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
    assert_eq!(first["type"], "snapshot");
    assert!(updates.try_recv().is_err());

    // Switched off again, answers to the probes sent meanwhile no
    // longer count.
    app.set_latency(true);
    assert!(app.diagnostics().latency_on);
    app.main_event(TrackEvent::Pass { lane: 1, at });
    let _snapshot = updates.try_recv().unwrap();
    let probe: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
    app.set_latency(false);
    let ack = json!({"type": "probe_ack", "id": probe["id"], "display": "tv"}).to_string();
    app.handle(&ack, None).unwrap();
    assert!(app.diagnostics().latency.is_empty());
    assert!(!app.diagnostics().latency_on);
}

#[test]
fn a_pass_is_followed_by_a_probe_that_browsers_answer() {
    let (app, _events, _folder) = app();
    app.set_latency(true);
    let mut updates = app.subscribe();
    let at = app.session().devices().now();
    app.main_event(TrackEvent::Pass { lane: 1, at });
    let first: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
    assert_eq!(first["type"], "snapshot");
    let probe: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
    assert_eq!(probe["type"], "probe");
    let id = probe["id"].as_u64().unwrap();
    // Other changes send no probe.
    app.tick();
    let _snapshot = updates.try_recv().unwrap();
    assert!(updates.try_recv().is_err());

    // Any browser answers, also without a login.
    let ack = json!({"type": "probe_ack", "id": id, "display": "tv"}).to_string();
    app.handle(&ack, None).unwrap();
    let latency = app.diagnostics().latency;
    assert_eq!(latency.len(), 1);
    assert_eq!(latency[0].display, "tv");
    assert_eq!(latency[0].count, 1);
    assert_eq!(latency[0].last.lane, 1);
    // An unknown probe changes nothing and is no error.
    let unknown = json!({"type": "probe_ack", "id": id + 7, "display": "tv"}).to_string();
    app.handle(&unknown, None).unwrap();
    assert_eq!(app.diagnostics().latency[0].count, 1);

    app.clear_latency();
    assert!(app.diagnostics().latency.is_empty());
}

#[test]
fn diagnostics_show_the_track_the_controller_and_its_clock() {
    let (app, _events, _folder) = app();
    let diagnostics = app.diagnostics();
    assert_eq!(diagnostics.track.id, "standard");
    let [main] = &diagnostics.devices[..] else {
        panic!("one device: {:?}", diagnostics.devices);
    };
    assert_eq!(main.device.kind, ControllerKind::Simulator);
    assert_eq!(main.device.state, DeviceState::Connected);
    assert!(main.clock_ms.is_some());
    assert!(main.info.is_some());
    // The simulator has no inputs or outputs, the track no relays.
    assert_eq!(main.io, None);
    assert_eq!(diagnostics.power, vec![true, true]);
    assert!(!diagnostics.can_switch);
}

/// A simulated track with a second device that nothing is wired to.
const TWO_DEVICES_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Two devices",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}},
                    {"id": "relays", "name": "Relays", "on_failure": "warn",
                     "connection": {"kind": "osrp_tcp", "host": "10.0.0.5"}}],
        "lanes": [{"color": "#3b82f6", "min_lap_s": 0.05},
                  {"color": "#ef4444", "min_lap_s": 0.05}]
    }"##;

#[test]
fn further_devices_of_the_track_are_listed_with_their_connections() {
    let (app, _events, folder) = app();
    fs::write(folder.path().join("tracks/two.json"), TWO_DEVICES_TRACK).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"two"}"#, STAFF)
        .unwrap();
    let devices = &status(&app)["devices"];
    assert_eq!(devices[0]["id"], "sim");
    assert_eq!(devices[0]["state"], "connected");
    assert_eq!(
        devices[1],
        json!({
            "id": "relays", "name": "Relays", "kind": "osrp_tcp", "main": false,
            "on_failure": "warn", "state": "connecting", "error": null, "detail": null,
            "port": null, "box_number": null, "address": "10.0.0.5:7350", "uid": null,
            "clock": "syncing", "timing_inputs": false, "accuracy_ms": null,
            "interruption": null, "found_config": null, "start_lights": [], "control_unit": null
        })
    );
    // A device that only warns when it fails does not hold the start.
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();

    let diagnostics = app.diagnostics();
    let [main, relays] = &diagnostics.devices[..] else {
        panic!("two devices: {:?}", diagnostics.devices);
    };
    assert!(main.device.main && main.clock_ms.is_some() && main.info.is_some());
    assert_eq!(relays.device.state, DeviceState::Connecting);
    assert_eq!(
        (relays.clock_ms, &relays.io, &relays.info),
        (None, &None, &None)
    );
}

#[test]
fn diagnostics_show_the_inputs_and_outputs_of_the_cockpitxp_due() {
    let (app, _events, folder) = app();
    let (opener, boards) = crate::connector::tests::fake_cockpitxp_due_opener();
    let (sim, simulator) = Simulator::new(SIMULATOR_LANES);
    let thread_app = app.clone();
    let thread = std::thread::spawn(move || {
        crate::connector::run(
            &thread_app.link(),
            &thread_app,
            &sim,
            &simulator.into(),
            opener,
            Duration::from_millis(50),
        );
    });
    choose_cockpitxp_due_track(&app, &folder);
    let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
    wait_for_status(&app, |s| s["devices"][0]["state"] == "connected");
    board.lock().unwrap().inputs = slotpilot_cc_cockpitxp::due::fake::IDLE & !0b10;
    assert_eq!(app.set_lane_power(1, false), Ok(()));
    wait_for_cockpitxp_due(&board, |b| b.outputs.last() == Some(&0b0100));
    let deadline = Instant::now() + Duration::from_secs(5);
    let io = loop {
        let io = app.diagnostics().devices[0].io.clone().unwrap();
        if !io.inputs[1] && !io.outputs[3] {
            break io;
        }
        assert!(Instant::now() < deadline, "inputs not shown: {io:?}");
        std::thread::sleep(Duration::from_millis(2));
    };
    assert_eq!((io.inputs.len(), io.outputs.len()), (32, 15));
    assert_eq!(io.outputs[..4], [false, false, true, false]);
    app.link().stop();
    thread.join().unwrap();
}

#[test]
fn the_diagnostics_package_gets_the_chosen_profiles_and_everyone_known() {
    let (app, _events, _folder) = app();
    let driver = app
        .roster()
        .db()
        .create_driver(&DriverInput {
            first_name: "Anna".to_owned(),
            short_name: "ANN".to_owned(),
            ..DriverInput::default()
        })
        .unwrap();
    let facts = app.package_facts().unwrap();
    let (track, race) = {
        let session = app.session();
        (session.track().clone(), session.race_profile().clone())
    };
    assert_eq!(facts.track["name"], track.name);
    assert_eq!(facts.track["format"], "slotpilot.track");
    assert_eq!(facts.race["name"], race.name);
    assert_eq!(facts.devices.len(), track.devices.len());
    let names = |placeholder: String| {
        let mut people = facts.known.people.iter();
        people.find(|person| person.placeholder == placeholder)
    };
    let anna = names(format!("Driver {}", driver.id.0)).unwrap();
    assert!(anna.names.contains(&"ANN".to_owned()));
    assert!(names("this-computer".to_owned()).is_some());
}
