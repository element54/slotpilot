//! Tests of what a start button at the track does in each state.

use slotpilot_store::{CommandButton, StartRefusal};

use super::*;
use crate::session::ButtonPress;

fn press(setup: &Setup) -> ButtonPress {
    setup.session.button_press()
}

fn button() -> CommandButton {
    CommandButton {
        device: "Main".into(),
        input: Some(9),
        refused: None,
    }
}

#[test]
fn a_start_button_starts_in_setup_resumes_a_pause_and_leaves_a_run_alone() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    assert_eq!(press(&setup), ButtonPress::Start);
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(press(&setup), ButtonPress::Ignored, "running");
    setup.command_at(1_000, Command::Pause).unwrap();
    assert_eq!(press(&setup), ButtonPress::Resume);
    setup.command_at(2_000, Command::Resume).unwrap();
    setup.command_at(3_000, Command::End).unwrap();
    assert_eq!(
        press(&setup),
        ButtonPress::Refused(CommandAction::Start, StartRefusal::RunOver),
        "never a restart"
    );
}

#[test]
fn a_start_button_starts_the_next_heat() {
    let mut setup = meeting(2, 5, rotation(), &[1, 2, 3]);
    assert_eq!(press(&setup), ButtonPress::Start);
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(6_000, Command::EndRun).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::BetweenRuns);
    assert_eq!(press(&setup), ButtonPress::Start);
}

#[test]
fn a_start_button_is_ignored_while_the_start_lights_count_down() {
    let mut setup = with_lights(FalseStart::Report);
    setup.command_at(0, Command::Start).unwrap();
    assert!(setup.session.counting_down());
    assert_eq!(press(&setup), ButtonPress::Ignored);
}

#[test]
fn a_start_button_throws_no_run_away_that_waits_to_be_recovered() {
    let mut before = Setup::new(RaceMode::Laps(10));
    let mut journal = Vec::new();
    before.command_at(1_000, Command::Start).unwrap();
    before.pass(0, 5_000);
    journal_of(&mut before, &mut journal);
    let mut after = Setup::new(RaceMode::Laps(10));
    after.session.offer_recovery(journal, Some(6_000));
    assert_eq!(
        press(&after),
        ButtonPress::Refused(CommandAction::Start, StartRefusal::RecoveryOffered)
    );
}

#[test]
fn a_start_by_button_is_logged_with_the_button_and_no_giver() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup
        .session
        .given_by_button(button(), CommandAction::Start, |session| {
            session.command(Command::Start)
        })
        .unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    let logged = setup.session.take_commands();
    assert_eq!(logged.len(), 1);
    assert_eq!(logged[0].action, CommandAction::Start);
    assert_eq!(logged[0].by, None);
    assert_eq!(logged[0].button, Some(button()));
    // A command that does not take effect is not logged.
    let refused = setup
        .session
        .given_by_button(button(), CommandAction::Start, |session| {
            session.command(Command::Start)
        });
    assert_eq!(refused, Err(SessionError::NotAllowed));
    assert!(setup.session.take_commands().is_empty());
}

#[test]
fn a_refused_press_is_announced_and_logged_with_why() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.take_announcements();
    setup
        .session
        .button_refused(button(), CommandAction::Start, StartRefusal::NotConnected);
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::StartRefused {
            reason: StartRefusal::NotConnected
        }]
    );
    let logged = setup.session.take_commands();
    assert_eq!(logged.len(), 1);
    assert_eq!(logged[0].action, CommandAction::Start);
    assert_eq!(
        logged[0].button,
        Some(CommandButton {
            refused: Some(StartRefusal::NotConnected),
            ..button()
        })
    );
    assert_eq!(logged[0].run.track, "Track a");
    // Nothing runs, so the run's event log has nothing of it.
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
}
