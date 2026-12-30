//! Tests of the devices of the track: connecting them, losing them,
//! renaming them, their chaos switches, what a start waits for, and the
//! pins they name.

use super::*;

#[test]
fn the_pins_of_a_device_are_known_after_it_connected() {
    let (app, _events, _folder) = app();
    assert_eq!(app.known_pins(Some("standard"), None), None);
    app.attach(&main_id(&app), Arc::new(NamedPins));
    let by_track = app.known_pins(Some("standard"), None).unwrap();
    assert_eq!(by_track.device_id, "F00D");
    assert_eq!(by_track.pins[0].label, "DI1");
    assert_eq!(app.known_pins(None, Some("F00D")), Some(by_track.clone()));
    assert_eq!(app.known_pins(None, Some("BEEF")), None);
    // So is the device of the track profile's device.
    let main = main_id(&app);
    assert_eq!(
        app.known_pins(Some("standard"), Some(main.as_str())),
        Some(by_track.clone())
    );
    // The simulator names none and changes nothing.
    app.attach(&main, Simulator::new(2).1.controller);
    assert!(app.known_pins(Some("standard"), None).is_some());
}

/// A track with its main device on the simulator and an OSRP device
/// `relays` on the serial port `port`.
fn choose_track_with_serial_relays(app: &App, folder: &TempDir, port: &str) -> DeviceId {
    let mut track: Value = serde_json::from_str(COCKPITXP_DUE_TRACK).unwrap();
    track["devices"].as_array_mut().unwrap().push(json!({
        "id": "relays", "name": "Relays",
        "connection": {"kind": "osrp_serial", "port": port},
    }));
    fs::write(folder.path().join("tracks/club.json"), track.to_string()).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"club"}"#, STAFF)
        .unwrap();
    DeviceId::new("relays").unwrap()
}

#[test]
fn a_serial_device_a_track_connected_is_known_by_its_port_to_other_profiles() {
    let (app, _events, folder) = app();
    let relays = choose_track_with_serial_relays(&app, &folder, "/dev/ttyTEST7");
    let port = "/dev/ttyTEST7";
    assert_eq!(app.known_pins_on_port(port, None, None), None);
    app.attach(&relays, Arc::new(NamedPins));
    let known = app.known_pins_on_port(port, None, None).unwrap();
    assert_eq!(known.device_id, "F00D");
    assert_eq!(app.known_pins_on_port("/dev/ttyTEST8", None, None), None);
}

#[test]
fn a_device_connected_before_its_port_was_kept_is_known_by_its_saved_track() {
    let (app, _events, folder) = app();
    let port = "/dev/ttyTEST7";
    let relays = choose_track_with_serial_relays(&app, &folder, port);
    // As an earlier version kept it: the pins and the track's device only.
    app.remember_pins(&NamedPins.info(), None);
    app.roster()
        .db()
        .remember_track_device("club", relays, "F00D")
        .unwrap();
    let ask = |port, track, device| {
        app.known_pins_on_port(port, track, device)
            .map(|known| known.device_id)
    };
    assert_eq!(
        ask(port, Some("club"), Some("relays")).as_deref(),
        Some("F00D")
    );
    // Not for another port, another device or no saved track.
    assert_eq!(ask("/dev/ttyTEST8", Some("club"), Some("relays")), None);
    assert_eq!(ask(port, Some("club"), Some("due")), None);
    assert_eq!(ask(port, Some("club"), None), None);
    assert_eq!(ask(port, None, None), None);
}

#[test]
fn the_pins_of_a_cockpitxp_controller_are_known_after_it_connected() {
    use slotpilot_cc_cockpitxp::{due, usbbox};
    use slotpilot_cc_wiring::WiringConfig;
    let (app, _events, _folder) = app();
    // A USB box with 12 inputs and 4 outputs, box number 3.
    let (fake, state) = usbbox::fake::FakeBox::new();
    {
        let mut state = state.lock().unwrap();
        state.kind = 11;
        state.box_number = 3;
    }
    let timing = usbbox::Timing {
        idle_poll: std::time::Duration::from_millis(1),
        max_missed: 3,
    };
    let usb_box = usbbox::start(fake, WiringConfig::new(vec![]), timing).unwrap();
    app.attach(&main_id(&app), usb_box.controller.clone());
    let known = app.known_pins(Some("standard"), None).unwrap();
    assert_eq!(known.device_id, "cockpitxp-usb-box:3");
    assert_eq!(known.pins.len(), 12);
    let outputs: Vec<u8> = known
        .pins
        .iter()
        .filter(|pin| pin.output)
        .map(|pin| pin.number)
        .collect();
    assert_eq!(outputs, [1, 2, 3, 4]);
    assert!(
        known
            .pins
            .iter()
            .all(|pin| pin.input && pin.label.is_empty())
    );
    assert_eq!(
        app.known_pins(None, Some("cockpitxp-usb-box:3")),
        Some(known)
    );
    // The Arduino Due with 47 inputs, by its port; the track now uses it.
    let (board, state) = due::fake::FakeBoard::new();
    state.lock().unwrap().board = [0x0E, 0x0E];
    let cockpitxp = due::start_at(
        "/dev/ttyACM0",
        board,
        WiringConfig::new(vec![]),
        due::Timing::default(),
    )
    .unwrap();
    app.attach(&main_id(&app), cockpitxp.controller.clone());
    let known = app.known_pins(Some("standard"), None).unwrap();
    assert_eq!(known.device_id, "cockpitxp-due:/dev/ttyACM0");
    assert_eq!(known.pins.len(), 47);
    assert!(known.pins.iter().all(|pin| pin.input && !pin.output));
    assert_eq!(known.pins.last().map(|pin| pin.number), Some(48));
    // With outputs, each direction has its own name.
    let (board, _) = due::fake::FakeBoard::new();
    let wiring = WiringConfig::new(vec![]);
    let with_outputs = due::start_at("COM3", board, wiring, due::Timing::default()).unwrap();
    app.attach(&main_id(&app), with_outputs.controller.clone());
    let known = app.known_pins(None, Some("cockpitxp-due:COM3")).unwrap();
    assert_eq!(
        serde_json::to_value(&known.pins[2]).unwrap(),
        json!({"number": 3, "label": "D8", "output_label": "D27", "input": true, "output": true})
    );
    assert_eq!(
        serde_json::to_value(&known.pins[31]).unwrap(),
        json!({"number": 32, "label": "D43", "input": true, "output": false})
    );
}

#[test]
fn a_track_on_the_cockpitxp_due_needs_it_connected() {
    let (app, _events, folder) = app();
    assert_eq!(status(&app)["devices"][0]["kind"], "simulator");
    choose_cockpitxp_due_track(&app, &folder);
    assert_eq!(
        status(&app)["devices"],
        json!([{
            "id": "due",
            "name": "Due",
            "kind": "cockpitxp_arduino_due",
            "main": true,
            "on_failure": "pause",
            "state": "connecting",
            "error": null,
            "detail": null,
            "port": "/dev/ttyACM0",
            "box_number": null,
            "address": null,
            "uid": null,
            "clock": "main",
            "timing_inputs": true,
            "accuracy_ms": null,
            "interruption": null,
            "found_config": null,
            "start_lights": [],
            "control_unit": null
        }])
    );
    assert_eq!(
        app.handle(r#"{"type":"start"}"#, STAFF),
        Err(ErrorCode::NotConnected)
    );
    assert_eq!(
        app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF),
        Err(ErrorCode::NotSimulated)
    );
    app.handle(r#"{"type":"select_track","id":"standard"}"#, STAFF)
        .unwrap();
    assert_eq!(status(&app)["devices"][0]["kind"], "simulator");
}

/// A car passes on `lane`'s sensor (inputs 1 and 2) a while after the
/// last event, and leaves it.
fn fake_pass(board: &Arc<Mutex<slotpilot_cc_cockpitxp::due::fake::FakeState>>, lane: u32) {
    use slotpilot_cc_cockpitxp::due::fake::IDLE;
    let mut board = board.lock().unwrap();
    board.now += 200;
    board.event(IDLE & !(1 << lane));
    board.now += 20;
    board.event(IDLE);
}

#[test]
fn a_race_runs_on_the_cockpitxp_due_and_survives_a_lost_connection() {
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
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    // Power on while the race runs.
    wait_for_cockpitxp_due(&board, |b| b.outputs.last() == Some(&0b1100));
    fake_pass(&board, 0);
    wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 1);

    // Unplugged: the race pauses and race control sees why.
    let mut updates = app.subscribe();
    board.lock().unwrap().unplugged = true;
    wait_for_snapshot(&app, |s| s["state"] == "paused");
    let controller = &status(&app)["devices"][0];
    assert_eq!(controller["state"], "failed");
    assert_eq!(controller["error"], "lost");
    // The snapshot polled may be ahead of the messages sent out.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match updates.try_recv() {
            Ok(message) if message.contains(r#""kind":"connection_lost""#) => break,
            Ok(_) => {}
            Err(_) => {
                assert!(
                    Instant::now() < deadline,
                    "the lost connection is announced"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    // Plugged in again: a new board, whose clock began again. The power
    // stays off until race control resumes.
    let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
    wait_for_status(&app, |s| s["devices"][0]["state"] == "connected");
    wait_for_cockpitxp_due(&board, |b| b.outputs.last() == Some(&0));
    app.handle(r#"{"type":"resume"}"#, STAFF).unwrap();
    wait_for_cockpitxp_due(&board, |b| b.outputs.last() == Some(&0b1100));
    fake_pass(&board, 0);
    let snapshot = wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 2);
    // The lap goes on from the race clock, not from the new board's.
    let lap = snapshot["standings"][0]["last_lap_ms"].as_u64().unwrap();
    assert!((200..5_000).contains(&lap), "lap of {lap} ms");

    app.link().stop();
    thread.join().unwrap();
}

/// A track on three Cockpit-XP controllers: the main one with the
/// sensors and lane 1's relay (output 3), "relays" (pausing the race
/// when it fails) with lane 2's relay (output 4), and "lights" (only
/// warning) with a start light's red lamps on outputs 1 to 5.
const THREE_DUES_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Three devices",
        "grid": "past_line",
        "devices": [
            {"id": "due", "name": "Due", "main": true,
             "connection": {"kind": "cockpitxp_arduino_due", "port": "/dev/ttyACM0"}},
            {"id": "relays", "name": "Relays",
             "connection": {"kind": "cockpitxp_arduino_due", "port": "/dev/ttyACM1"}},
            {"id": "lights", "name": "Lights", "on_failure": "warn",
             "connection": {"kind": "cockpitxp_arduino_due", "port": "/dev/ttyACM2"},
             "start_lights": [{"kind": "outputs",
                               "red": [{"output": 1, "on": "high"}, {"output": 2, "on": "high"},
                                       {"output": 3, "on": "high"}, {"output": 4, "on": "high"},
                                       {"output": 5, "on": "high"}]}]}
        ],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 1, "active": "low"},
             "power": {"device": "due", "output": 3, "on": "high"}},
            {"color": "#ef4444", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 2, "active": "low"},
             "power": {"device": "relays", "output": 4, "on": "high"}}
        ]
    }"##;

type Board = Arc<Mutex<slotpilot_cc_cockpitxp::due::fake::FakeState>>;

/// `app` with a thread per device as the service has, each opening
/// fake Cockpit-XP controllers, whose ports and states come out of the
/// channel.
fn spawn_fake_dues(app: &App) -> std::sync::mpsc::Receiver<(String, Board)> {
    let (sender, boards) = std::sync::mpsc::channel();
    let thread_app = app.clone();
    app.links().spawn_with(move |_id, link| {
        let (app, link) = (thread_app.clone(), link.clone());
        let open = crate::connector::tests::fake_cockpitxp_due_opener_to(sender.clone());
        std::thread::spawn(move || {
            let (sim, simulator) = Simulator::new(SIMULATOR_LANES);
            crate::connector::run(
                &link,
                &app,
                &sim,
                &simulator.into(),
                open,
                Duration::from_millis(50),
            );
        });
    });
    boards
}

/// The boards of `count` devices, by port.
fn boards_by_port(
    boards: &std::sync::mpsc::Receiver<(String, Board)>,
    count: usize,
) -> std::collections::HashMap<String, Board> {
    (0..count)
        .map(|_| boards.recv_timeout(Duration::from_secs(5)).unwrap())
        .collect()
}

fn choose_three_dues_track(app: &App, folder: &TempDir) {
    fs::write(folder.path().join("tracks/three.json"), THREE_DUES_TRACK).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
        .unwrap();
}

#[test]
fn every_device_of_the_track_is_connected_and_switched() {
    let (app, _events, folder) = app();
    let boards = spawn_fake_dues(&app);
    choose_three_dues_track(&app, &folder);
    let board = boards_by_port(&boards, 3);
    let status = wait_for_status(&app, all_connected);
    let ids: Vec<&str> = status["devices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|device| device["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["due", "relays", "lights"]);
    let diagnostics = app.diagnostics();
    assert!(
        diagnostics
            .devices
            .iter()
            .all(|device| device.clock_ms.is_some() && device.io.is_some())
    );

    // The start lights count down on the lights' device.
    let races = folder.path().join("races");
    fs::write(
        races.join("lights.json"),
        r#"{"format": "slotpilot.race", "version": 1, "name": "Lights",
                "mode": {"kind": "laps", "laps": 10}, "finish": "each_driver",
                "pause": {"running_lap": "continue", "race_clock": "runs"},
                "start_lights": {}}"#,
    )
    .unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_race","id":"lights"}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_cockpitxp_due(&board["/dev/ttyACM2"], |b| {
        b.outputs.last().is_some_and(|mask| mask & 1 != 0)
    });
    app.handle(r#"{"type":"chaos"}"#, STAFF).unwrap();
    wait_for_cockpitxp_due(&board["/dev/ttyACM2"], |b| b.outputs.last() == Some(&0));
    app.handle(r#"{"type":"select_race","id":"laps-10"}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    // Each lane gets power from the device that has its relay.
    wait_for_cockpitxp_due(&board["/dev/ttyACM0"], |b| b.outputs.last() == Some(&0b100));
    wait_for_cockpitxp_due(&board["/dev/ttyACM1"], |b| {
        b.outputs.last() == Some(&0b1000)
    });
    fake_pass(&board["/dev/ttyACM0"], 0);
    wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 1);
    app.links().stop();
}

#[test]
fn a_device_that_warns_does_not_pause_the_race_but_one_that_pauses_does() {
    let (app, _events, folder) = app();
    let boards = spawn_fake_dues(&app);
    choose_three_dues_track(&app, &folder);
    let board = boards_by_port(&boards, 3);
    wait_for_status(&app, all_connected);
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(&app, |s| s["state"] == "running");

    board["/dev/ttyACM2"].lock().unwrap().unplugged = true;
    wait_for_status(&app, |s| s["devices"][2]["state"] == "failed");
    assert_eq!(snapshot(&app)["state"], "running");

    board["/dev/ttyACM1"].lock().unwrap().unplugged = true;
    wait_for_snapshot(&app, |s| s["state"] == "paused");
    assert_eq!(status(&app)["devices"][1]["error"], "lost");
    app.links().stop();
}

#[test]
fn a_connector_test_takes_only_the_device_it_tests() {
    use crate::connector_test::{ConnectorTest, TestSpec, TestTiming};
    let (app, _events, folder) = app();
    let boards = spawn_fake_dues(&app);
    choose_three_dues_track(&app, &folder);
    boards_by_port(&boards, 3);
    wait_for_status(&app, all_connected);
    let test = ConnectorTest::new(
        app.links().clone(),
        crate::connector_test::tests::fake_cockpitxp_due_test_opener(),
        TestTiming::default(),
    );
    let states = |status: &Value| -> Vec<String> {
        status["devices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|device| device["state"].as_str().unwrap().to_owned())
            .collect()
    };
    let spec = |port: &str| TestSpec::Hardware {
        device: crate::connector::Device::CockpitXpDue(port.into()),
    };

    // The relays' device pauses the race when it fails, so nothing
    // starts while it is tested.
    test.start(spec("/dev/ttyACM1"), false, None).unwrap();
    let status = wait_for_status(&app, |s| s["devices"][1]["state"] == "testing");
    assert_eq!(states(&status), ["connected", "testing", "connected"]);
    assert_eq!(
        app.handle(r#"{"type":"start"}"#, STAFF),
        Err(ErrorCode::NotConnected)
    );
    test.stop().unwrap();
    wait_for_status(&app, all_connected);

    // The lights' device only warns: the race may start without it.
    test.start(spec("/dev/ttyACM2"), false, None).unwrap();
    let status = wait_for_status(&app, |s| s["devices"][2]["state"] == "testing");
    assert_eq!(states(&status), ["connected", "connected", "testing"]);
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    test.stop().unwrap();

    // A simulator of its own takes no device.
    test.start(
        TestSpec::Simulator {
            lanes: 2,
            options: slotpilot_cc_sim::SimOptions::default(),
        },
        false,
        None,
    )
    .unwrap();
    assert_eq!(
        states(&wait_for_status(&app, all_connected)),
        ["connected"; 3]
    );
    test.stop().unwrap();
    app.links().stop();
}

#[test]
fn a_device_renamed_by_another_track_stays_connected() {
    let (app, _events, folder) = app();
    let boards = spawn_fake_dues(&app);
    choose_three_dues_track(&app, &folder);
    boards_by_port(&boards, 3);
    wait_for_status(&app, all_connected);
    // The same controllers, the relays as "power" and without the
    // lights.
    let renamed = THREE_DUES_TRACK
        .replace("\"Three devices\"", "\"Renamed\"")
        .replace("\"relays\"", "\"power\"")
        .replace(
            r#"{"id": "lights", "name": "Lights", "on_failure": "warn",
             "connection": {"kind": "cockpitxp_arduino_due", "port": "/dev/ttyACM2"},
             "start_lights": [{"kind": "outputs",
                               "red": [{"output": 1, "on": "high"}, {"output": 2, "on": "high"},
                                       {"output": 3, "on": "high"}, {"output": 4, "on": "high"},
                                       {"output": 5, "on": "high"}]}]}"#,
            "",
        )
        .replace(
            r#""port": "/dev/ttyACM1"}},"#,
            r#""port": "/dev/ttyACM1"}}"#,
        );
    fs::write(folder.path().join("tracks/renamed.json"), renamed).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"renamed"}"#, STAFF)
        .unwrap();
    let status = wait_for_status(&app, |s| s["devices"].as_array().unwrap().len() == 2);
    assert_eq!(status["devices"][1]["id"], "power");
    assert!(all_connected(&status));
    // Neither is opened again.
    assert!(boards.recv_timeout(Duration::from_millis(300)).is_err());
    app.links().stop();
}

/// `track`, then the same devices with `from` named `to`, chosen and
/// connected without any of them opened again.
fn renamed_track(
    track: &str,
    (from, to): (&str, &str),
    before: impl FnOnce(&App, &std::collections::HashMap<String, Board>),
) -> (App, TempDir, std::collections::HashMap<String, Board>) {
    let (app, _events, folder) = app();
    let boards = spawn_fake_dues(&app);
    let renamed = track
        .replace("\"Three devices\"", "\"Renamed\"")
        .replace(&format!("\"{from}\""), &format!("\"{to}\""));
    fs::write(folder.path().join("tracks/three.json"), track).unwrap();
    fs::write(folder.path().join("tracks/renamed.json"), renamed).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
        .unwrap();
    let board = boards_by_port(&boards, 3);
    wait_for_status(&app, all_connected);
    before(&app, &board);
    app.handle(r#"{"type":"select_track","id":"renamed"}"#, STAFF)
        .unwrap();
    assert!(boards.recv_timeout(Duration::from_millis(100)).is_err());
    (app, folder, board)
}

#[test]
fn a_renamed_device_that_warns_still_does_not_pause_the_race() {
    let (app, _folder, board) = renamed_track(THREE_DUES_TRACK, ("lights", "lamps"), |_, _| {});
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    board["/dev/ttyACM2"].lock().unwrap().unplugged = true;
    wait_for_status(&app, |s| s["devices"][2]["state"] == "failed");
    // Time for the loss to reach the race.
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(snapshot(&app)["state"], "running");
    app.links().stop();
}

#[test]
fn passes_of_a_renamed_device_stay_on_the_main_devices_clock() {
    // Lane 2's sensor is on the relays' device, whose clock is far
    // ahead of the main device's from the start: one that jumped while
    // connected could leave the matching a sample from before.
    let track = THREE_DUES_TRACK
        .replace(
            r#""sensor": {"device": "due", "input": 2"#,
            r#""sensor": {"device": "relays", "input": 2"#,
        )
        .replace("/dev/ttyACM1", "/dev/ttyACM1-ahead");
    assert_ne!(track, THREE_DUES_TRACK);
    let (app, _folder, board) = renamed_track(&track, ("relays", "power"), |_, _| {});
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.handle(r#"{"type":"start"}"#, STAFF).is_err() {
        assert!(Instant::now() < deadline, "not ready: {}", status(&app));
        app.sync_clocks();
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(200));
    fake_pass(&board["/dev/ttyACM1-ahead"], 1);
    let snapshot = wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 1);
    assert_eq!(snapshot["standings"][0]["lane"], 1);
    let lap = snapshot["standings"][0]["last_lap_ms"].as_u64().unwrap();
    assert!(lap < 10_000, "lap of {lap} ms");
    app.links().stop();
}

#[test]
fn switching_the_last_chaos_switch_off_resumes_only_when_race_control_could() {
    use slotpilot_cc_cockpitxp::due::fake::IDLE;
    let (app, _events, folder) = app();
    let boards = spawn_fake_dues(&app);
    // A switch on the relays' device; the main device stays lost.
    let track = THREE_DUES_TRACK
        .replacen(
            r#""lanes": ["#,
            r#""buttons": [{"device": "relays", "input": 7, "active": "low",
                                      "kind": "switch", "action": "chaos"}],
        "lanes": ["#,
            1,
        )
        .replace("/dev/ttyACM0", "/dev/ttyACM0-once");
    fs::write(folder.path().join("tracks/three.json"), track).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
        .unwrap();
    let board = boards_by_port(&boards, 3);
    wait_for_status(&app, all_connected);
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(&app, |s| s["state"] == "running");
    let switch = |on: bool| {
        let inputs = if on { IDLE & !(1 << 6) } else { IDLE };
        board["/dev/ttyACM1"].lock().unwrap().event(inputs);
    };
    switch(true);
    wait_for_snapshot(&app, |s| s["state"] == "paused");
    switch(false);
    wait_for_snapshot(&app, |s| s["state"] == "running");

    // The main device is lost during the switch's pause.
    switch(true);
    wait_for_snapshot(&app, |s| s["state"] == "paused");
    board["/dev/ttyACM0-once"].lock().unwrap().unplugged = true;
    wait_for_status(&app, |s| s["devices"][0]["state"] == "failed");
    switch(false);
    wait_for_snapshot(&app, |s| s["chaos_switches"] == json!([]));
    // Time for a resume to reach the race.
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(snapshot(&app)["state"], "paused");
    assert_eq!(
        app.handle(r#"{"type":"resume"}"#, STAFF),
        Err(ErrorCode::NotConnected)
    );
    app.links().stop();
}

#[test]
fn switching_the_last_chaos_switch_off_resumes_no_race_during_a_firmware_update() {
    let (app, events, folder) = app();
    fs::write(folder.path().join("tracks/switch.json"), SWITCH_TRACK).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"switch"}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"sim_chaos","lane":0}"#, STAFF)
        .unwrap();
    app.main_event(events.try_recv().unwrap());
    assert_eq!(snapshot(&app)["state"], "paused");
    app.firmware_updating().store(true, Ordering::SeqCst);
    app.handle(r#"{"type":"sim_chaos","lane":0}"#, STAFF)
        .unwrap();
    app.main_event(events.try_recv().unwrap());
    let shown = snapshot(&app);
    assert_eq!(shown["chaos_switches"], json!([]));
    assert_eq!(shown["state"], "paused");
    app.firmware_updating().store(false, Ordering::SeqCst);
    app.handle(r#"{"type":"resume"}"#, STAFF).unwrap();
}

/// One input of the relays' device is the chaos button of both lanes, from
/// the wire to the saved result and its replay.
#[test]
fn a_chaos_button_of_two_lanes_is_one_chaos_with_a_penalty_for_each() {
    use slotpilot_cc_cockpitxp::due::fake::IDLE;
    let (app, _events, folder) = app();
    let boards = spawn_fake_dues(&app);
    let track = THREE_DUES_TRACK.replacen(
        r#""lanes": ["#,
        r#""buttons": [{"device": "relays", "input": 7, "active": "low",
                                  "action": "chaos", "lane": 2},
                     {"device": "relays", "input": 7, "active": "low",
                                  "action": "chaos", "lane": 1}],
        "lanes": ["#,
        1,
    );
    assert_ne!(track, THREE_DUES_TRACK);
    fs::write(folder.path().join("tracks/three.json"), track).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
        .unwrap();
    app.change_profiles(|dir, chosen| {
        let mut races = dir.load().races.into_iter();
        let mut race = races.find(|race| race.id == chosen.race).unwrap();
        race.penalties.chaos = Some(slotpilot_core::Penalty::Time(Duration::from_secs(5)));
        dir.update_race(&race).map(|_| chosen.clone())
    })
    .unwrap();
    let board = boards_by_port(&boards, 3);
    wait_for_status(&app, all_connected);
    let mut updates = app.subscribe();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(&app, |s| s["state"] == "running");
    board["/dev/ttyACM1"]
        .lock()
        .unwrap()
        .event(IDLE & !(1 << 6));
    let paused = wait_for_snapshot(&app, |s| s["state"] == "paused");
    let penalties = paused["penalties"].as_array().unwrap().iter();
    let lanes: Vec<_> = penalties
        .map(|penalty| (&penalty["lane"], &penalty["source"]))
        .collect();
    assert_eq!(
        lanes,
        [(&json!(0), &json!("chaos")), (&json!(1), &json!("chaos"))]
    );
    board["/dev/ttyACM1"].lock().unwrap().event(IDLE);
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    let called = json!({"kind": "chaos_called", "lane": 0, "lanes": [0, 1]});
    let announced = std::iter::from_fn(|| updates.try_recv().ok())
        .map(|text| serde_json::from_str::<Value>(&text).unwrap())
        .filter(|message| message["type"] == "announcements")
        .flat_map(|message| message["events"].as_array().unwrap().clone())
        .filter(|event| event["kind"] == "chaos_called");
    assert_eq!(announced.collect::<Vec<_>>(), [called]);
    let saved = app.roster().db().results().unwrap();
    let chaos: Vec<_> = saved[0]
        .result
        .events
        .iter()
        .filter(|event| event.kind == slotpilot_store::ResultEventKind::Chaos)
        .map(|event| (event.lane, event.lanes.clone()))
        .collect();
    assert_eq!(chaos, [(Some(1), vec![1, 2])]);
    let known = crate::replay::Known::default();
    let replay = crate::replay::Replay::new(&saved[0], &saved, known).unwrap();
    let cues = replay.cues(0, replay.length_ms());
    let called = crate::protocol::AnnouncementDto::chaos_called([0, 1]);
    assert_eq!(cues.iter().filter(|cue| **cue == called).count(), 1);
    app.links().stop();
}

#[test]
fn a_chaos_switch_on_while_its_device_is_renamed_can_be_switched_off() {
    use slotpilot_cc_cockpitxp::due::fake::IDLE;
    let track = THREE_DUES_TRACK.replacen(
        r#""lanes": ["#,
        r#""buttons": [{"device": "relays", "input": 7, "active": "low",
                                  "kind": "switch", "action": "chaos"}],
        "lanes": ["#,
        1,
    );
    assert_ne!(track, THREE_DUES_TRACK);
    let (app, _folder, board) = renamed_track(&track, ("relays", "power"), |app, board| {
        board["/dev/ttyACM1"]
            .lock()
            .unwrap()
            .event(IDLE & !(1 << 6));
        wait_for_snapshot(app, |s| s["chaos_switches"] == json!([null]));
    });
    assert_eq!(snapshot(&app)["chaos_switches"], json!([null]));
    board["/dev/ttyACM1"].lock().unwrap().event(IDLE);
    wait_for_snapshot(&app, |s| s["chaos_switches"] == json!([]));
    app.links().stop();
}

#[test]
fn start_waits_for_the_main_and_pausing_devices_but_not_for_one_that_warns() {
    let (app, _events, folder) = app();
    let boards = spawn_fake_dues(&app);
    // Nothing answers where the relays should be.
    let track = THREE_DUES_TRACK.replace("/dev/ttyACM1", "missing");
    fs::write(folder.path().join("tracks/three.json"), track).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
        .unwrap();
    boards_by_port(&boards, 2);
    wait_for_status(&app, |s| {
        s["devices"][0]["state"] == "connected"
            && s["devices"][1]["state"] == "failed"
            && s["devices"][2]["state"] == "connected"
    });
    assert_eq!(
        app.handle(r#"{"type":"start"}"#, STAFF),
        Err(ErrorCode::NotConnected)
    );
    // Relays are switched for a test only where their device is there.
    assert_eq!(app.set_lane_power(0, false), Ok(()));
    assert_eq!(
        app.set_lane_power(1, false),
        Err(PowerTestError::NotConnected)
    );

    // Nothing answers where the lights should be: a run starts all the
    // same.
    let track = THREE_DUES_TRACK.replace("/dev/ttyACM2", "missing");
    fs::write(folder.path().join("tracks/three.json"), track).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    boards_by_port(&boards, 1);
    wait_for_status(&app, |s| {
        s["devices"][1]["state"] == "connected" && s["devices"][2]["state"] == "failed"
    });
    assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
    app.links().stop();
}

/// A start right after another track was chosen: its devices are not
/// connected yet, and those of the track before do not count for it.
#[test]
fn a_start_right_after_a_track_was_chosen_is_refused_until_it_is_connected() {
    let (app, _events, folder) = app();
    let boards = spawn_fake_dues(&app);
    fs::write(folder.path().join("tracks/three.json"), THREE_DUES_TRACK).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    wait_for_status(&app, |s| s["devices"][0]["state"] == "connected");
    // Another browser's choice, before anybody was told of it.
    app.session().select_track("three").unwrap();
    assert_eq!(
        app.handle(r#"{"type":"start"}"#, STAFF),
        Err(ErrorCode::NotConnected)
    );
    assert_eq!(snapshot(&app)["state"], "setup");
    boards_by_port(&boards, 3);
    wait_for_status(&app, all_connected);
    assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
    app.links().stop();
}

#[test]
fn start_waits_for_a_device_refused_for_its_wiring() {
    let (app, _events, folder) = app();
    // The lights' board has too few outputs for its lamps.
    let track = THREE_DUES_TRACK.replacen("/dev/ttyACM2", "/dev/small", 1);
    fs::write(folder.path().join("tracks/three.json"), track).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
        .unwrap();
    let boards = spawn_fake_dues(&app);
    boards_by_port(&boards, 3);
    let status = wait_for_status(&app, |s| {
        s["devices"][0]["state"] == "connected"
            && s["devices"][1]["state"] == "connected"
            && s["devices"][2]["state"] == "failed"
    });
    assert_eq!(status["devices"][2]["error"], "wiring");
    assert_eq!(
        app.handle(r#"{"type":"start"}"#, STAFF),
        Err(ErrorCode::NotConnected)
    );
    app.links().stop();
}

#[test]
fn start_waits_until_devices_with_timing_inputs_are_synced() {
    let (app, _events, folder) = app();
    // Lane 2's sensor is on the relays' board.
    let track = THREE_DUES_TRACK.replacen(
        r#""sensor": {"device": "due", "input": 2"#,
        r#""sensor": {"device": "relays", "input": 2"#,
        1,
    );
    fs::write(folder.path().join("tracks/three.json"), track).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
        .unwrap();
    let boards = spawn_fake_dues(&app);
    boards_by_port(&boards, 3);
    let connected = wait_for_status(&app, all_connected);
    assert_eq!(connected["devices"][1]["timing_inputs"], true);
    assert_eq!(connected["devices"][1]["clock"], "syncing");
    assert_eq!(
        app.handle(r#"{"type":"start"}"#, STAFF),
        Err(ErrorCode::NotConnected)
    );
    // The lights' device has no timing inputs, so its clock does not
    // hold the start.
    assert_eq!(connected["devices"][2]["timing_inputs"], false);
    let deadline = Instant::now() + Duration::from_secs(10);
    while status(&app)["devices"][1]["clock"] != "synced" {
        assert!(Instant::now() < deadline, "not synced: {}", status(&app));
        app.sync_clocks();
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(status(&app)["devices"][1]["accuracy_ms"].as_u64().is_some());
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    app.links().stop();
}

/// A track on two OSRP devices: the main one, "box", with the sensors, and
/// "relays" (pausing the race when it fails) with the lanes' relays.
const TWO_OSRP_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Two devices",
        "grid": "past_line",
        "devices": [
            {"id": "box", "name": "Box", "main": true,
             "connection": {"kind": "osrp_serial", "port": "/dev/ttyACM0"}},
            {"id": "relays", "name": "Relays",
             "connection": {"kind": "osrp_serial", "port": "/dev/ttyACM1"}}
        ],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "sensor": {"device": "box", "input": 1, "active": "low"},
             "power": {"device": "relays", "output": 5, "on": "high"}},
            {"color": "#ef4444", "min_lap_s": 0.05,
             "sensor": {"device": "box", "input": 2, "active": "low"},
             "power": {"device": "relays", "output": 6, "on": "high"}}
        ]
    }"##;

#[test]
fn a_race_goes_on_through_a_break_and_pauses_only_if_it_is_not_healed() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let (app, _events, folder) = app();
    // Each device by its port, and whether it can be reached.
    let devices = [("/dev/ttyACM0", "F00D"), ("/dev/ttyACM1", "BEEF")].map(|(port, uid)| {
        let (_, fake) = slotpilot_cc_osrp::fake::FakeDevice::new();
        fake.lock().unwrap().uid = uid.into();
        (port, fake, Arc::new(AtomicBool::new(true)))
    });
    let (thread_app, openers) = (app.clone(), devices.clone());
    app.links().spawn_with(move |_id, link| {
        let (app, link, devices) = (thread_app.clone(), link.clone(), openers.clone());
        std::thread::spawn(move || {
            let (sim, simulator) = Simulator::new(SIMULATOR_LANES);
            let open: crate::connector::Opener = Box::new(move |device, config| {
                let (_, fake, reachable) = devices
                    .iter()
                    .find(|(port, ..)| device.port() == Some(port))
                    .expect("one of the two");
                let within = Duration::from_secs(4);
                crate::connector::tests::broken_osrp_opener(
                    fake.clone(),
                    reachable.clone(),
                    within,
                )(device, config)
            });
            let retry = Duration::from_millis(50);
            crate::connector::run(&link, &app, &sim, &simulator.into(), open, retry);
        });
    });
    fs::write(folder.path().join("tracks/two.json"), TWO_OSRP_TRACK).unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"select_track","id":"two"}"#, STAFF)
        .unwrap();
    wait_for_status(&app, all_connected);
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    wait_for_snapshot(&app, |s| s["state"] == "running");
    let interruptions = |status: &Value| {
        let of = |device: usize| status["devices"][device]["interruption"].clone();
        (of(0), of(1))
    };
    let pass = |lane: u8| {
        use slotpilot_cc_wiring::Level;
        let mut fake = devices[0].1.lock().unwrap();
        fake.now += 200_000;
        fake.set_input(lane + 1, Level::Low);
        fake.now += 20_000;
        fake.set_input(lane + 1, Level::High);
    };

    // The relays' device: only it is named, it brings no passes, and the
    // main device's still count.
    let (_, relays, relays_reachable) = &devices[1];
    relays_reachable.store(false, Ordering::Relaxed);
    relays.lock().unwrap().cut();
    let broken = wait_for_status(&app, |s| !s["devices"][1]["interruption"].is_null());
    assert_eq!(
        interruptions(&broken),
        (Value::Null, json!({"passes_follow": false}))
    );
    assert!(all_connected(&broken));
    pass(0);
    wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 1);
    relays_reachable.store(true, Ordering::Relaxed);
    wait_for_status(&app, |s| s["devices"][1]["interruption"].is_null());
    assert_eq!(snapshot(&app)["state"], "running");

    // The main device: a pass of the break is added once it is back.
    let (_, main, main_reachable) = &devices[0];
    main_reachable.store(false, Ordering::Relaxed);
    main.lock().unwrap().cut();
    let broken = wait_for_status(&app, |s| !s["devices"][0]["interruption"].is_null());
    assert_eq!(
        interruptions(&broken),
        (json!({"passes_follow": true}), Value::Null)
    );
    pass(0);
    assert_eq!(snapshot(&app)["standings"][0]["laps"], 1);
    main_reachable.store(true, Ordering::Relaxed);
    wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 2);
    wait_for_status(&app, |s| s["devices"][0]["interruption"].is_null());
    assert_eq!(snapshot(&app)["state"], "running");

    // Not back in time: the race pauses as at any lost connection.
    main_reachable.store(false, Ordering::Relaxed);
    main.lock().unwrap().cut();
    wait_for_status(&app, |s| !s["devices"][0]["interruption"].is_null());
    assert_eq!(snapshot(&app)["state"], "running");
    let deadline = Instant::now() + Duration::from_secs(10);
    while snapshot(&app)["state"] != "paused" {
        assert!(Instant::now() < deadline, "the race does not pause");
        std::thread::sleep(Duration::from_millis(5));
    }
    let status = status(&app);
    assert_eq!(status["devices"][0]["state"], "failed");
    assert_eq!(status["devices"][0]["error"], "lost");
    assert_eq!(interruptions(&status), (Value::Null, Value::Null));
    app.links().stop();
}
