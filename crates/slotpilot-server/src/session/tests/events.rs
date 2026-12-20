//! Tests of logged passes and bouncing sensors.

use super::*;

#[test]
fn every_pass_is_logged_with_what_became_of_it() {
    let mut setup = Setup::new(RaceMode::Laps(2));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    // A bouncing sensor.
    setup.pass(0, 4_100);
    setup.command_at(5_000, Command::Pause).unwrap();
    setup.pass(1, 5_500);
    setup.command_at(6_000, Command::Resume).unwrap();
    setup.pass(0, 8_000);
    setup.pass(0, 12_000);
    use PassStatus as P;
    assert_eq!(
        passes_of(&setup),
        [
            (4.0, Some(1), Some(P::Lap), Some(4.0)),
            (4.1, Some(1), Some(P::TooSoon), None),
            (5.5, Some(2), Some(P::Paused), None),
            (8.0, Some(1), Some(P::Finished), Some(4.0)),
            (12.0, Some(1), Some(P::AfterFinish), None),
        ]
    );
}

/// The notices of a bouncing sensor in the log: race clock, lane, lap.
fn bounces_of(setup: &Setup) -> Vec<(f64, Option<usize>, usize)> {
    let (_, result) = setup.session.run_result().unwrap();
    result
        .events
        .iter()
        .filter(|e| e.kind == ResultEventKind::SensorBounce)
        .map(|e| (e.at_s, e.lane, e.lap))
        .collect()
}

#[test]
fn a_bouncing_sensor_is_noticed_once_per_bout() {
    let mut setup = Setup::new(RaceMode::Laps(20));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.pass(1, 4_500);
    setup.session.take_announcements();
    setup.pass(0, 4_100);
    setup.pass(0, 4_200);
    assert_eq!(bounces_of(&setup), []);
    assert_eq!(setup.session.snapshot().sensor_bounce, Vec::<usize>::new());
    setup.pass(0, 4_300);
    assert_eq!(bounces_of(&setup), [(4.3, Some(1), 1)]);
    assert_eq!(setup.session.snapshot().sensor_bounce, [0]);
    // Race control only: nothing for the race views.
    assert_eq!(setup.session.take_announcements(), []);
    setup.pass(0, 4_400);
    assert_eq!(bounces_of(&setup).len(), 1);
    // Five calm laps end the bout.
    for (lap, at) in [8_000, 12_000, 16_000, 20_000].into_iter().enumerate() {
        setup.pass(0, at);
        assert_eq!(
            setup.session.snapshot().sensor_bounce,
            [0],
            "lap {}",
            lap + 2
        );
    }
    setup.pass(0, 24_000);
    assert_eq!(setup.session.snapshot().sensor_bounce, Vec::<usize>::new());
    for at in [24_100, 24_200, 24_300] {
        setup.pass(0, at);
    }
    assert_eq!(bounces_of(&setup), [(4.3, Some(1), 1), (24.3, Some(1), 6)]);
    assert_eq!(setup.session.snapshot().sensor_bounce, [0]);
}

#[test]
fn the_race_profile_may_turn_the_bounce_notice_off() {
    let mut profile = race_profile("r", RaceMode::Laps(20));
    profile.sensor_bounce_notice = false;
    let mut setup = Setup::with(vec![track_profile("a", 2)], vec![profile]);
    setup.command_at(0, Command::Start).unwrap();
    for at in [4_000, 4_100, 4_200, 4_300, 4_400] {
        setup.pass(0, at);
    }
    assert_eq!(bounces_of(&setup), []);
    assert_eq!(setup.session.snapshot().sensor_bounce, Vec::<usize>::new());
}

#[test]
fn the_track_profile_says_when_a_sensor_bounces() {
    let mut track = track_profile("a", 2);
    track.sensor_bounce = slotpilot_core::BounceRule {
        rejections: 0,
        laps: 2,
    };
    let mut setup = Setup::with(vec![track], vec![race_profile("r", RaceMode::Laps(20))]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(1, 4_000);
    setup.pass(1, 4_100);
    assert_eq!(bounces_of(&setup), [(4.1, Some(2), 1)]);
    assert_eq!(setup.session.snapshot().sensor_bounce, [1]);
    setup.pass(1, 8_000);
    setup.pass(1, 12_000);
    assert_eq!(setup.session.snapshot().sensor_bounce, Vec::<usize>::new());
}

#[test]
fn bouncing_sensors_are_noticed_in_practice_qualifying_and_mini_races() {
    for kind in [
        SessionKind::Practice,
        SessionKind::Qualifying,
        SessionKind::Mini,
    ] {
        let mut setup = Setup::new(RaceMode::Laps(20));
        setup.session.select_kind(kind).unwrap();
        if kind == SessionKind::Mini {
            setup.session.set_mini(mini(10, None, false)).unwrap();
        }
        setup.command_at(0, Command::Start).unwrap();
        for at in [4_000, 4_100, 4_200, 4_300] {
            setup.pass(0, at);
        }
        assert_eq!(bounces_of(&setup).len(), 1, "{kind:?}");
        assert_eq!(setup.session.snapshot().sensor_bounce, [0], "{kind:?}");
    }
}

#[test]
fn a_new_run_starts_without_the_notice() {
    let mut setup = Setup::new(RaceMode::Laps(20));
    setup.command_at(0, Command::Start).unwrap();
    for at in [4_000, 4_100, 4_200, 4_300] {
        setup.pass(0, at);
    }
    assert_eq!(setup.session.snapshot().sensor_bounce, [0]);
    setup.command_at(5_000, Command::Discard).unwrap();
    assert_eq!(setup.session.snapshot().sensor_bounce, Vec::<usize>::new());
    setup.command_at(6_000, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().sensor_bounce, Vec::<usize>::new());
    assert_eq!(bounces_of(&setup), []);
}

#[test]
fn a_recovered_run_has_its_bounce_notice_again() {
    let mut before = Setup::new(RaceMode::Laps(20));
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    for at in [4_000, 4_100, 4_200, 4_300] {
        before.pass(0, at);
    }
    journal_of(&mut before, &mut journal);
    let expected = bounces_of(&before);
    assert_eq!(expected.len(), 1);

    let mut after = Setup::new(RaceMode::Laps(20));
    after.session.offer_recovery(journal, Some(4_300));
    after.session.recover().unwrap();
    assert_eq!(bounces_of(&after), expected);
    assert_eq!(after.session.snapshot().sensor_bounce, [0]);
}
