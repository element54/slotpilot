//! Tests of the ready buttons: who is asked, when, and how the race
//! profile's rule holds the start buttons back.

use slotpilot_store::{CommandButton, StartRefusal, TrackButton};

use super::*;
use crate::protocol::ReadyDto;
use crate::session::ButtonPress;

/// A track of `lanes` lanes, each with a ready button on the simulator.
fn ready_track(lanes: usize) -> TrackProfile {
    let mut track = track_profile("a", lanes);
    let sim = track.main_device().id;
    track.buttons = (0..lanes)
        .map(|lane| TrackButton::ready(sim, 9 + lane as u8, slotpilot_store::Level::Low, lane))
        .collect();
    track
}

/// A race of 10 laps on a three-lane track with ready buttons, drivers on
/// lanes 1 and 2; the race profile waits for everyone if `required`.
fn ready_race(required: bool) -> Setup {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.start_when_ready = required;
    let mut setup = Setup::with(vec![ready_track(3)], vec![profile]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup
}

impl Setup {
    /// The ready button of `lane` pressed at `millis`.
    fn press_ready(&mut self, lane: usize, millis: u64) {
        self.at(millis);
        self.sim.ready(lane).unwrap();
        let event = self.events.try_recv().unwrap();
        self.session.track_event(event);
    }
}

fn asked(setup: &Setup) -> Option<(Vec<usize>, Vec<usize>, bool)> {
    setup.session.snapshot().ready.map(
        |ReadyDto {
             lanes,
             ready,
             required,
         }| (lanes, ready, required),
    )
}

fn all_ready_said(setup: &mut Setup) -> usize {
    setup
        .session
        .take_announcements()
        .iter()
        .filter(|event| **event == AnnouncementDto::AllReady)
        .count()
}

#[test]
fn nothing_is_asked_on_a_track_without_ready_buttons() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    assert_eq!(asked(&setup), None);
    setup.press_ready(0, 100);
    assert_eq!(asked(&setup), None);
    assert_eq!(setup.session.button_press(), ButtonPress::Start);
}

#[test]
fn a_race_asks_the_lanes_with_a_driver_and_a_ready_button() {
    let setup = ready_race(false);
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![], false)));
    // Without a ready button a lane is not asked.
    let mut track = ready_track(3);
    track.buttons.remove(0);
    let mut setup = Setup::with(vec![track], vec![race_profile("r", RaceMode::Laps(10))]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    assert_eq!(asked(&setup), Some((vec![1], vec![], false)));
    // A race without any driver asks every lane, as all of them race.
    let setup = Setup::with(
        vec![ready_track(3)],
        vec![race_profile("r", RaceMode::Laps(10))],
    );
    assert_eq!(asked(&setup), Some((vec![0, 1, 2], vec![], false)));
}

#[test]
fn a_ready_button_toggles_its_lane_and_all_ready_is_said_once() {
    let mut setup = ready_race(false);
    setup.press_ready(0, 100);
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![0], false)));
    assert_eq!(all_ready_said(&mut setup), 0);
    setup.press_ready(1, 200);
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![0, 1], false)));
    assert_eq!(all_ready_said(&mut setup), 1);
    // Pressed again: waits again, and once ready again it is said again.
    setup.press_ready(1, 300);
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![0], false)));
    assert_eq!(all_ready_said(&mut setup), 0);
    setup.press_ready(1, 400);
    assert_eq!(all_ready_said(&mut setup), 1);
    // A lane without a driver is not asked; its button changes nothing.
    setup.press_ready(2, 500);
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![0, 1], false)));
    assert_eq!(all_ready_said(&mut setup), 0);
}

#[test]
fn practice_qualifying_and_mini_races_ask_nobody() {
    for kind in [
        SessionKind::Practice,
        SessionKind::Qualifying,
        SessionKind::Mini,
    ] {
        let mut setup = ready_race(true);
        setup.session.select_kind(kind).unwrap();
        assert_eq!(asked(&setup), None, "{kind:?}");
        setup.press_ready(0, 100);
        assert_eq!(setup.session.button_press(), ButtonPress::Start, "{kind:?}");
        assert_eq!(
            setup.session.set_ready(0, true),
            Err(SessionError::NotAllowed)
        );
        setup.session.select_kind(SessionKind::Race).unwrap();
        assert_eq!(asked(&setup), Some((vec![0, 1], vec![], true)), "{kind:?}");
    }
}

#[test]
fn the_start_buttons_wait_for_everyone_if_the_race_profile_says_so() {
    let refused = ButtonPress::Refused(CommandAction::Start, StartRefusal::NotReady);
    let mut setup = ready_race(true);
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![], true)));
    assert_eq!(setup.session.button_press(), refused);
    setup.press_ready(0, 100);
    assert_eq!(setup.session.button_press(), refused);
    setup.press_ready(1, 200);
    assert_eq!(setup.session.button_press(), ButtonPress::Start);
    // Without the rule a start button starts all the same.
    let setup = ready_race(false);
    assert_eq!(setup.session.button_press(), ButtonPress::Start);
}

#[test]
fn a_refused_start_by_button_is_logged_with_its_reason() {
    let mut setup = ready_race(true);
    let button = CommandButton {
        device: "Main".into(),
        input: Some(12),
        refused: None,
    };
    setup
        .session
        .button_refused(button, CommandAction::Start, StartRefusal::NotReady);
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::StartRefused {
            reason: StartRefusal::NotReady
        }]
    );
    let logged = setup.session.take_commands();
    let pressed = logged[0].button.as_ref().unwrap();
    assert_eq!(pressed.refused, Some(StartRefusal::NotReady));
}

#[test]
fn race_control_starts_without_everyone_ready_only_when_it_says_so() {
    let mut setup = ready_race(true);
    setup.press_ready(1, 100);
    let start = |setup: &mut Setup, anyway: bool| {
        setup
            .session
            .given_by(None, CommandAction::Start, |session| {
                session.check_ready(anyway)?;
                session.command(Command::Start)
            })
    };
    assert_eq!(start(&mut setup, false), Err(SessionError::NotReady));
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    assert!(setup.session.take_commands().is_empty());
    start(&mut setup, true).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    let logged = setup.session.take_commands();
    assert_eq!(logged[0].action, CommandAction::Start);
    assert_eq!(logged[0].not_ready, [1]);
    // With everyone ready, or without the rule, nothing to say.
    let mut setup = ready_race(false);
    start(&mut setup, false).unwrap();
    assert!(setup.session.take_commands()[0].not_ready.is_empty());
}

#[test]
fn race_control_marks_a_lane_ready_or_waiting() {
    let mut setup = ready_race(true);
    setup.session.set_ready(1, true).unwrap();
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![1], true)));
    setup.session.set_ready(0, true).unwrap();
    assert_eq!(all_ready_said(&mut setup), 1);
    setup.session.set_ready(1, false).unwrap();
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![0], true)));
    // Again what it is changes nothing.
    setup.session.set_ready(0, true).unwrap();
    assert_eq!(all_ready_said(&mut setup), 0);
    assert_eq!(
        setup.session.set_ready(2, true),
        Err(SessionError::NotAllowed),
        "no driver"
    );
    assert_eq!(
        setup.session.set_ready(3, true),
        Err(SessionError::UnknownLane)
    );
    // The log of commands names the lane and its driver.
    setup
        .session
        .given_by(None, CommandAction::MarkReady, |session| {
            session.set_ready(1, true)
        })
        .unwrap();
    let logged = setup.session.take_commands();
    assert_eq!(logged[0].action, CommandAction::MarkReady);
    assert_eq!(logged[0].lane, Some(2));
    assert_eq!(logged[0].driver.as_deref(), Some("Driver 1"));
}

#[test]
fn everyone_waits_again_once_the_race_starts() {
    let mut setup = ready_race(true);
    setup.press_ready(0, 100);
    setup.press_ready(1, 200);
    setup.command_at(1_000, Command::Start).unwrap();
    assert_eq!(asked(&setup), None, "running");
    setup.press_ready(0, 1_500);
    setup.command_at(2_000, Command::Pause).unwrap();
    // A resume is never held back.
    assert_eq!(setup.session.button_press(), ButtonPress::Resume);
    assert_eq!(asked(&setup), None, "paused");
    setup.command_at(3_000, Command::Resume).unwrap();
    setup.command_at(4_000, Command::End).unwrap();
    assert_eq!(asked(&setup), None, "over");
    setup.command_at(5_000, Command::BackToSetup).unwrap();
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![], true)));
}

#[test]
fn a_lane_waits_again_when_its_driver_or_car_changes() {
    let mut setup = ready_race(true);
    setup.press_ready(0, 100);
    setup.press_ready(1, 200);
    let mut other = driver(1);
    other.car = Some(CarRef {
        id: 7,
        name: "Car 7".into(),
        scale: None,
        photo: None,
    });
    setup
        .session
        .set_lane_entries(vec![driver(0), other.clone()]);
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![0], true)));
    setup.press_ready(1, 300);
    // The same assignment again, e.g. after a driver was renamed, keeps it.
    setup.session.set_lane_entries(vec![driver(0), other]);
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![0, 1], true)));
    setup.session.set_lane_entries(vec![driver(0), driver(2)]);
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![0], true)));
}

#[test]
fn a_lane_given_another_driver_and_back_waits_again() {
    let mut setup = ready_race(true);
    setup.press_ready(0, 100);
    setup.session.set_lane_entries(vec![driver(2), driver(1)]);
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![], true)));
    // Back to the driver who pressed: nobody pressed since.
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![], true)));
}

#[test]
fn another_start_order_of_a_race_in_heats_and_back_makes_its_lanes_wait_again() {
    let mut profile = race_profile("r", RaceMode::Laps(5));
    profile.meeting = Some(rotation());
    profile.start_when_ready = true;
    let mut setup = Setup::with(vec![ready_track(2)], vec![profile]);
    setup
        .session
        .set_entrants([1, 2, 3].map(entrant).to_vec())
        .unwrap();
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    let first = plan(&setup.session.snapshot())[0].clone();
    for (lane, _) in &first {
        setup.press_ready(*lane, 100);
    }
    // Drawn until the first heat has others on all its lanes: a draw that
    // keeps a lane's driver rightly keeps that lane ready.
    let mut drawn = 0;
    while plan(&setup.session.snapshot())[0]
        .iter()
        .any(|seat| first.contains(seat))
    {
        assert!(drawn < 100, "every draw kept a driver of the first heat");
        setup.session.draw_start_order().unwrap();
        drawn += 1;
    }
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    assert_eq!(plan(&setup.session.snapshot())[0], first);
    let lanes: Vec<usize> = first.iter().map(|(lane, _)| *lane).collect();
    assert_eq!(asked(&setup), Some((lanes, vec![], true)));
}

#[test]
fn the_start_lights_ask_nobody_and_a_countdown_called_off_keeps_who_is_ready() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.start_lights = Some(lights(FalseStart::Report));
    profile.start_when_ready = true;
    let mut setup = Setup::with(vec![ready_track(2)], vec![profile]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.press_ready(0, 100);
    setup.press_ready(1, 200);
    setup.command_at(1_000, Command::Start).unwrap();
    assert!(setup.session.counting_down());
    assert_eq!(asked(&setup), None);
    setup.press_ready(0, 1_500);
    setup.command_at(2_000, Command::Pause).unwrap();
    assert!(!setup.session.counting_down());
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![0, 1], true)));
}

#[test]
fn a_race_in_heats_asks_the_drivers_of_each_heat_before_it() {
    let mut profile = race_profile("r", RaceMode::Laps(5));
    profile.meeting = Some(rotation());
    profile.start_when_ready = true;
    let mut setup = Setup::with(vec![ready_track(2)], vec![profile]);
    setup
        .session
        .set_entrants([1, 2, 3].map(entrant).to_vec())
        .unwrap();
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    let first = plan(&setup.session.snapshot())[0].clone();
    let lanes: Vec<usize> = first.iter().map(|(lane, _)| *lane).collect();
    assert_eq!(asked(&setup), Some((lanes.clone(), vec![], true)));
    for (lane, _) in &first {
        setup.press_ready(*lane, 100);
    }
    assert_eq!(setup.session.button_press(), ButtonPress::Start);
    setup.command_at(1_000, Command::Start).unwrap();
    assert_eq!(asked(&setup), None, "a heat runs");
    setup.command_at(6_000, Command::EndRun).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    setup.session.take_announcements();
    let second = plan(&setup.session.snapshot())[1].clone();
    let lanes: Vec<usize> = second.iter().map(|(lane, _)| *lane).collect();
    assert_eq!(asked(&setup), Some((lanes, vec![], true)));
    assert_eq!(
        setup.session.button_press(),
        ButtonPress::Refused(CommandAction::Start, StartRefusal::NotReady)
    );
    for (lane, _) in &second {
        setup.press_ready(*lane, 7_000);
    }
    assert_eq!(all_ready_said(&mut setup), 1);
    assert_eq!(setup.session.button_press(), ButtonPress::Start);
}

#[test]
fn qualifying_runs_one_after_another_ask_nobody_between_them() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.qualifying = QualifyingSettings {
        length: QualifyingLength::Laps(1),
        style: QualifyingStyle::OneAtATime { lane: 0 },
    };
    profile.start_when_ready = true;
    let mut setup = Setup::with(vec![ready_track(2)], vec![profile]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.session.select_kind(SessionKind::Qualifying).unwrap();
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(5_000, Command::EndRun).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    assert_eq!(asked(&setup), None);
    assert_eq!(setup.session.button_press(), ButtonPress::Start);
}

#[test]
fn another_track_forgets_who_was_ready() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.start_when_ready = true;
    let mut other = ready_track(2);
    other.id = "b".into();
    let mut setup = Setup::with(vec![ready_track(2), other], vec![profile]);
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.press_ready(0, 100);
    setup.session.select_track("b").unwrap();
    setup.session.select_track("a").unwrap();
    assert_eq!(asked(&setup), Some((vec![0, 1], vec![], true)));
}
