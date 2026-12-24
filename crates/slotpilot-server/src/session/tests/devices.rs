//! Tests of chaos buttons and switches and of the track's devices.

use super::*;

#[test]
fn a_chaos_button_pauses_and_names_its_lane() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    setup.session.take_journal_changes();
    chaos(&mut setup, 1, 3_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    let events = setup.session.take_announcements();
    assert!(
        events.contains(&AnnouncementDto::ChaosCalled { lane: Some(1) }),
        "{events:?}"
    );
    // Journaled as the pause it is.
    let journaled = setup.session.take_journal_changes();
    assert!(journaled.iter().any(|change| matches!(
        change,
        JournalChange::Append(entry) if matches!(**entry, JournalEntry::Command { command: Command::Pause, at_ms: 3_000, .. })
    )), "{journaled:?}");

    // Already paused: nothing more.
    chaos(&mut setup, 0, 4_000);
    assert_eq!(setup.session.take_announcements(), []);
    // Only race control resumes.
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
}

#[test]
fn the_track_power_and_chaos_buttons_show_if_the_controller_has_them() {
    let setup = Setup::new(RaceMode::Laps(10));
    let track = setup.session.snapshot().track;
    assert!(track.power_relays && track.chaos_buttons);
    let session = Session::new(
        main_device(Arc::new(Bare)),
        vec![track_profile("a", 2)],
        vec![race_profile("r", RaceMode::Laps(10))],
    )
    .unwrap();
    let track = session.snapshot().track;
    assert!(!track.power_relays && !track.chaos_buttons);
    // A controller that halts every car at once also stops the track.
    setup.sim.configure(slotpilot_cc_sim::SimOptions {
        halts: true,
        ..Default::default()
    });
    assert!(setup.session.snapshot().track.power_relays);
}

#[test]
fn events_of_lanes_the_track_does_not_have_are_ignored() {
    // A digital controller reports cars the track profile has no lane
    // for, such as a pace car; the simulator here has eight lanes, the
    // track two.
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    setup.session.take_journal_changes();
    setup.pass(5, 3_000);
    setup.leave(5, 3_010);
    chaos(&mut setup, 7, 4_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(setup.session.take_announcements(), []);
    assert_eq!(setup.session.take_journal_changes(), []);
    let (_, result) = setup.session.run_result().unwrap();
    assert!(
        result
            .events
            .iter()
            .all(|event| event.lane.is_none_or(|lane| lane <= 2)),
        "{:?}",
        result.events
    );
}

#[test]
fn a_chaos_button_without_a_lane_pauses_too() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    chaos(&mut setup, None, 3_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    assert!(
        setup
            .session
            .take_announcements()
            .contains(&AnnouncementDto::ChaosCalled { lane: None })
    );
}

fn switch(setup: &mut Setup, lane: impl Into<Option<usize>>, on: bool, millis: u64) {
    setup.at(millis);
    setup.sim.chaos_switch(lane.into(), on).unwrap();
    let event = setup.events.try_recv().unwrap();
    setup.session.track_event(event);
    // As the service does, with every device ready.
    if setup.session.take_resume_due() {
        setup.session.command(Command::Resume).unwrap();
    }
}

#[test]
fn chaos_switches_pause_until_the_last_is_off() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    switch(&mut setup, 1, true, 3_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Paused);
    assert_eq!(snapshot.chaos_switches, [Some(1)]);
    assert!(
        setup
            .session
            .take_announcements()
            .contains(&AnnouncementDto::ChaosCalled { lane: Some(1) })
    );
    switch(&mut setup, None, true, 3_500);
    // Race control cannot resume while one is on.
    setup.at(4_000);
    assert_eq!(
        setup.session.command(Command::Resume),
        Err(SessionError::ChaosSwitchOn)
    );
    switch(&mut setup, 1, false, 5_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    switch(&mut setup, None, false, 6_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Running);
    assert_eq!(snapshot.chaos_switches, []);
    let kinds: Vec<_> = setup
        .session
        .run_result()
        .unwrap()
        .1
        .events
        .iter()
        .map(|event| (event.kind, event.lane))
        .filter(|(kind, _)| {
            matches!(
                kind,
                ResultEventKind::Chaos | ResultEventKind::ChaosOff | ResultEventKind::Resume
            )
        })
        .collect();
    assert_eq!(
        kinds,
        [
            (ResultEventKind::Chaos, Some(2)),
            (ResultEventKind::ChaosOff, Some(2)),
            (ResultEventKind::ChaosOff, None),
            (ResultEventKind::Resume, None),
        ]
    );
}

#[test]
fn switching_the_last_off_leaves_the_resume_to_the_service() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    for (on, millis) in [(true, 3_000), (false, 4_000)] {
        setup.at(millis);
        setup.sim.chaos_switch(Some(0), on).unwrap();
        let event = setup.events.try_recv().unwrap();
        setup.session.track_event(event);
    }
    // The service checks the devices first.
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    assert!(setup.session.take_resume_due());
    assert!(!setup.session.take_resume_due());
}

#[test]
fn switching_off_resumes_only_a_pause_a_switch_made() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(2_000, Command::Pause).unwrap();
    switch(&mut setup, 0, true, 3_000);
    switch(&mut setup, 0, false, 4_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    // A button's pause, too, waits for race control.
    setup.command_at(5_000, Command::Resume).unwrap();
    chaos(&mut setup, 0, 6_000);
    switch(&mut setup, 1, true, 7_000);
    switch(&mut setup, 1, false, 8_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
}

#[test]
fn a_switch_on_in_setup_holds_the_start_and_the_power() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    switch(&mut setup, 0, true, 1_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Setup);
    assert!(!snapshot.track_power);
    assert_eq!(
        setup.command_at(2_000, Command::Start),
        Err(SessionError::ChaosSwitchOn)
    );
    switch(&mut setup, 0, false, 3_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Setup, "it does not start");
    assert!(snapshot.track_power);
    setup.command_at(4_000, Command::Start).unwrap();
}

#[test]
fn switching_off_resumes_through_the_start_lights() {
    let mut setup = with_lights(FalseStart::Report);
    setup.command_at(0, Command::Start).unwrap();
    tick_at(&mut setup, 4_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    switch(&mut setup, 0, true, 6_000);
    switch(&mut setup, 0, false, 7_000);
    // The countdown to resuming begins.
    assert_eq!(shown_lights(&setup), red(1));
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    tick_at(&mut setup, 11_200);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
}

#[test]
fn a_new_controller_reports_its_switches_again() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    switch(&mut setup, 0, true, 1_000);
    let (_sim, connection) = Simulator::new(2);
    let main = setup.session.track().main_device().id;
    setup.session.attach_device(main, connection.controller);
    assert_eq!(setup.session.snapshot().chaos_switches, []);
}

#[test]
fn a_new_controller_continues_the_race_clock() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.at(5_000);
    // The new controller's clock began again, e.g. after reconnecting.
    let time = Arc::new(Mutex::new(Duration::from_millis(200)));
    let reader = time.clone();
    let (sim, connection) = Simulator::with_clock(8, Arc::new(move || *reader.lock().unwrap()));
    let main = setup.session.track().main_device().id;
    setup.session.attach_device(main, connection.controller);
    assert_eq!(setup.session.snapshot().elapsed_ms, 5_000);
    *time.lock().unwrap() = Duration::from_millis(1_200);
    assert_eq!(setup.session.snapshot().elapsed_ms, 6_000);
    sim.pass(0).unwrap();
    let event = connection.events.try_recv().unwrap();
    setup.session.track_event(event);
    // The pass is at 6 s on the race clock.
    let standing = &setup.session.snapshot().standings[0];
    assert_eq!(standing.last_lap_ms, Some(6_000));
}

#[test]
fn a_lost_connection_pauses_the_run_and_is_announced() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.connection_lost();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    assert_eq!(setup.session.take_announcements(), []);
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    setup.at(3_000);
    setup.session.connection_lost();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    let events = setup.session.take_announcements();
    assert!(
        events.contains(&AnnouncementDto::ConnectionLost),
        "{events:?}"
    );
}

#[test]
fn a_chaos_button_does_nothing_in_setup_or_after_the_end() {
    let mut setup = Setup::new(RaceMode::Laps(1));
    chaos(&mut setup, 0, 1_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    assert_eq!(setup.session.take_announcements(), []);
    setup.command_at(2_000, Command::Start).unwrap();
    setup.pass(0, 5_000);
    setup.pass(1, 6_000);
    setup.session.take_announcements();
    chaos(&mut setup, 0, 7_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Over);
    assert_eq!(setup.session.take_announcements(), []);
}

#[test]
fn a_chaos_button_calls_the_start_lights_off() {
    let mut setup = with_lights(FalseStart::Abort);
    setup.command_at(0, Command::Start).unwrap();
    chaos(&mut setup, 0, 2_000);
    tick_at(&mut setup, 5_000);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    assert!(!setup.session.counting_down());
    assert!(
        setup
            .session
            .take_announcements()
            .contains(&AnnouncementDto::ChaosCalled { lane: Some(0) })
    );
}

#[test]
fn a_lost_and_restored_connection_is_logged() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.at(5_000);
    setup.session.connection_lost();
    let (_, connection) = Simulator::new(8);
    let main = setup.session.track().main_device().id;
    setup.session.attach_device(main, connection.controller);
    let kinds: Vec<_> = log_of(&setup).iter().map(|e| e.0).collect();
    use ResultEventKind as K;
    assert_eq!(
        kinds,
        [
            K::Start,
            K::ConnectionLost,
            K::PowerOff,
            K::ConnectionRestored
        ]
    );
}

/// A two-lane track of a main device and a second one, `relays`, that
/// does `on_failure` when it fails; both connected, the second played
/// by a simulator.
fn two_devices(on_failure: OnFailure) -> (Setup, DeviceId, Simulator) {
    let mut track = track_profile("a", 2);
    let relays = DeviceId::new("relays").unwrap();
    track.devices.push(DeviceProfile {
        on_failure,
        ..DeviceProfile::new(
            relays,
            "Relay board",
            slotpilot_store::ControllerChoice::OsrpSerial {
                port: "/dev/ttyUSB1".into(),
            },
        )
    });
    let mut setup = Setup::with(vec![track], vec![race_profile("r", RaceMode::Laps(10))]);
    let (sim, connection) = Simulator::new(2);
    assert!(setup.session.attach_device(relays, connection.controller));
    (setup, relays, sim)
}

/// A chaos switch of `device` on `lane` switched at `millis`.
fn device_switch(
    setup: &mut Setup,
    device: DeviceId,
    lane: impl Into<Option<usize>>,
    on: bool,
    millis: u64,
) {
    setup.at(millis);
    setup.session.device_event(
        &device,
        TrackEvent::ChaosSwitch {
            lane: lane.into(),
            on,
            at: Timestamp::from_millis(millis),
        },
    );
    // As the service does, with every device ready.
    if setup.session.take_resume_due() {
        setup.session.command(Command::Resume).unwrap();
    }
}

#[test]
fn a_lost_warning_device_is_logged_without_a_pause() {
    let (mut setup, relays, _sim) = two_devices(OnFailure::Warn);
    let mut journal = Vec::new();
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    setup.at(3_000);
    setup
        .session
        .device_lost(&relays, Timestamp::from_millis(3_000));
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    assert_eq!(setup.session.take_announcements(), []);
    assert_eq!(
        device_events(&setup, ResultEventKind::ConnectionLost),
        [(None, named(relays, "Relay board"))]
    );
    journal_of(&mut setup, &mut journal);
    assert!(journal.contains(&JournalEntry::Logged {
        kind: ResultEventKind::ConnectionLost,
        lane: None,
        device: Some(relays),
        at_ms: 3_000,
        by: None,
    }));
}

#[test]
fn an_interrupted_device_is_logged_and_the_run_goes_on() {
    let (mut setup, relays, _sim) = two_devices(OnFailure::Pause);
    let main = setup.session.track().main_device().id;
    // Not outside a run.
    setup.session.device_interrupted(&relays, true);
    setup.session.device_interrupted(&relays, false);
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    let mut journal = Vec::new();
    setup.at(3_000);
    setup.session.device_interrupted(&relays, true);
    setup.session.device_interrupted(&main, true);
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    setup.at(5_000);
    setup.session.device_interrupted(&relays, false);
    // Nothing is announced: no sound, no speech.
    assert_eq!(setup.session.take_announcements(), []);
    assert_eq!(
        device_events(&setup, ResultEventKind::ConnectionInterrupted),
        [
            (None, named(relays, "Relay board")),
            (None, named(main, "Simulator"))
        ]
    );
    assert_eq!(
        device_events(&setup, ResultEventKind::ConnectionRestored),
        [(None, named(relays, "Relay board"))]
    );
    // Kept for a run recovered after a crash.
    journal_of(&mut setup, &mut journal);
    assert!(journal.contains(&JournalEntry::Logged {
        kind: ResultEventKind::ConnectionInterrupted,
        lane: None,
        device: Some(relays),
        at_ms: 3_000,
        by: None,
    }));
}

#[test]
fn a_lost_pausing_device_pauses_as_the_main_device_does() {
    let (mut setup, relays, _sim) = two_devices(OnFailure::Pause);
    let mut journal = Vec::new();
    setup.command_at(0, Command::Start).unwrap();
    setup.session.take_announcements();
    setup.at(3_000);
    setup
        .session
        .device_lost(&relays, Timestamp::from_millis(3_000));
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    assert!(
        setup
            .session
            .take_announcements()
            .contains(&AnnouncementDto::ConnectionLost)
    );
    journal_of(&mut setup, &mut journal);
    assert!(journal.contains(&JournalEntry::ConnectionLost {
        at_ms: 3_000,
        device: Some(relays),
    }));
    // Back again, the restored connection names it too.
    let (_sim, connection) = Simulator::new(2);
    setup.session.attach_device(relays, connection.controller);
    assert_eq!(
        device_events(&setup, ResultEventKind::ConnectionLost),
        [(None, named(relays, "Relay board"))]
    );
    assert_eq!(
        device_events(&setup, ResultEventKind::ConnectionRestored),
        [(None, named(relays, "Relay board"))]
    );
}

#[test]
fn the_main_device_lost_pauses_whatever_its_profile_says() {
    let mut track = track_profile("a", 2);
    track.main_device_mut().on_failure = OnFailure::Warn;
    let mut setup = Setup::with(vec![track], vec![race_profile("r", RaceMode::Laps(10))]);
    setup.command_at(0, Command::Start).unwrap();
    setup.at(3_000);
    let main = setup.session.track().main_device().id;
    setup
        .session
        .device_lost(&main, Timestamp::from_millis(3_000));
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    assert_eq!(
        device_events(&setup, ResultEventKind::ConnectionLost),
        [(None, named(main, "Simulator"))]
    );
}

#[test]
fn a_chaos_switch_stays_on_while_another_device_connects() {
    let (mut setup, relays, _sim) = two_devices(OnFailure::Pause);
    device_switch(&mut setup, relays, 1, true, 1_000);
    let main = setup.session.track().main_device().id;
    let (_main_sim, connection) = Simulator::new(2);
    setup.session.attach_device(main, connection.controller);
    assert_eq!(setup.session.snapshot().chaos_switches, [Some(1)]);
    assert_eq!(
        setup.command_at(2_000, Command::Start),
        Err(SessionError::ChaosSwitchOn)
    );
    // The same lane's switch of another device is a switch of its own.
    device_switch(&mut setup, main, 1, true, 2_500);
    device_switch(&mut setup, main, 1, false, 2_600);
    assert_eq!(setup.session.snapshot().chaos_switches, [Some(1)]);
    // Only the device itself reports it again as it connects.
    let (_sim, connection) = Simulator::new(2);
    setup.session.attach_device(relays, connection.controller);
    assert_eq!(setup.session.snapshot().chaos_switches, []);
    setup.command_at(3_000, Command::Start).unwrap();
}

#[test]
fn a_lost_devices_chaos_switch_holds_the_start_until_it_returns() {
    let (mut setup, relays, _sim) = two_devices(OnFailure::Warn);
    device_switch(&mut setup, relays, None, true, 1_000);
    setup
        .session
        .device_lost(&relays, Timestamp::from_millis(1_500));
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.chaos_switches, [None]);
    assert!(!snapshot.track_power);
    assert_eq!(
        setup.command_at(2_000, Command::Start),
        Err(SessionError::ChaosSwitchOn)
    );
}

#[test]
fn chaos_events_name_their_device() {
    let (mut setup, relays, _sim) = two_devices(OnFailure::Pause);
    setup.command_at(0, Command::Start).unwrap();
    device_switch(&mut setup, relays, 0, true, 1_000);
    device_switch(&mut setup, relays, 0, false, 2_000);
    assert_eq!(
        device_events(&setup, ResultEventKind::Chaos),
        [(Some(1), named(relays, "Relay board"))]
    );
    assert_eq!(
        device_events(&setup, ResultEventKind::ChaosOff),
        [(Some(1), named(relays, "Relay board"))]
    );
}

#[test]
fn device_failures_and_chaos_are_logged_again_after_a_crash() {
    let (mut before, relays, _sim) = two_devices(OnFailure::Warn);
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    device_switch(&mut before, relays, 0, true, 1_000);
    device_switch(&mut before, relays, 0, false, 2_000);
    before
        .session
        .device_lost(&relays, Timestamp::from_millis(3_000));
    let (_sim, connection) = Simulator::new(2);
    before.at(4_000);
    before.session.attach_device(relays, connection.controller);
    before.at(5_000);
    before.session.connection_lost();
    before.take_result_changes_and_announcements();
    journal_of(&mut before, &mut journal);
    use ResultEventKind as K;
    let events = |setup: &Setup| {
        let (_, result) = setup.session.run_result().unwrap();
        // The track power switched off by a switch is logged after
        // its chaos live and before it on replay.
        result
            .events
            .iter()
            .filter(|e| !matches!(e.kind, K::PowerOn | K::PowerOff))
            .map(|e| (e.kind, e.at_s, e.device.clone()))
            .collect::<Vec<_>>()
    };
    let expected = events(&before);

    let (mut after, _, _sim) = two_devices(OnFailure::Warn);
    after.session.offer_recovery(journal, Some(5_000));
    after.session.recover().unwrap();
    assert_eq!(events(&after)[..expected.len()], expected[..]);
    let main = after.session.track().main_device().id;
    assert!(expected.contains(&(K::ConnectionLost, 5.0, named(main, "Simulator"))));
    assert!(expected.contains(&(K::ConnectionLost, 3.0, named(relays, "Relay board"))));
    assert!(expected.contains(&(K::ConnectionRestored, 4.0, named(relays, "Relay board"))));
    assert!(expected.contains(&(K::Chaos, 1.0, named(relays, "Relay board"))));
}

#[test]
fn a_journal_written_before_devices_were_named_still_replays() {
    let mut before = Setup::new(RaceMode::Laps(10));
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    chaos(&mut before, 1, 1_000);
    before.command_at(2_000, Command::Resume).unwrap();
    before.pass(0, 2_500);
    before.at(3_000);
    before.session.connection_lost();
    journal_of(&mut before, &mut journal);
    // As a journal written before entries named their device.
    let old: Vec<JournalEntry> = journal
        .iter()
        .map(|entry| {
            let mut json = serde_json::to_value(entry).unwrap();
            json.as_object_mut().unwrap().remove("device");
            serde_json::from_value(json).unwrap()
        })
        .collect();
    assert_ne!(old, journal);

    let mut after = Setup::new(RaceMode::Laps(10));
    after.session.offer_recovery(old, Some(3_000));
    after.session.recover().unwrap();
    let kinds: Vec<_> = log_of(&after).iter().map(|e| e.0).collect();
    use ResultEventKind as K;
    assert!(kinds.contains(&K::Chaos) && kinds.contains(&K::ConnectionLost));
    assert!(
        device_events(&after, K::ConnectionLost)
            .iter()
            .all(|(_, device)| device.is_none())
    );
    assert_eq!(device_events(&after, K::Pass), [(Some(1), None)]);
}
