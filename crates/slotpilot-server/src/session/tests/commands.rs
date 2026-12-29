//! Tests of race control commands and of who gave them.

use super::*;

#[test]
fn commands_that_do_not_fit_are_refused() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    for command in [
        Command::Pause,
        Command::Resume,
        Command::End,
        Command::Discard,
        Command::Restart,
    ] {
        assert_eq!(
            setup.command_at(0, command),
            Err(SessionError::NotAllowed),
            "{command:?}"
        );
    }
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(
        setup.command_at(1, Command::Start),
        Err(SessionError::NotAllowed)
    );
    assert_eq!(
        setup.command_at(1, Command::Resume),
        Err(SessionError::NotAllowed)
    );
}

#[test]
fn race_control_pauses_resumes_and_ends() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(1_000, Command::Pause).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Paused);
    setup.command_at(2_000, Command::Resume).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Running);
    setup.pass(1, 4_000);
    setup.command_at(5_000, Command::End).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    assert_eq!(snapshot.standings[0].lane, 1);
    assert!(!snapshot.standings[0].finished);
}

#[test]
fn discard_goes_back_to_setup() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.command_at(5_000, Command::Discard).unwrap();
    assert_eq!(setup.session.snapshot().state, RaceStatus::Setup);
    assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    assert_eq!(setup.command_at(6_000, Command::Start), Ok(()));
}

#[test]
fn restart_waits_for_the_next_start() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 4_000);
    setup.command_at(5_000, Command::Restart).unwrap();
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Setup);
    assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    assert_eq!(snapshot.track.lanes[0].driver, driver(0).driver);
    // Passes before the start count for nothing.
    setup.pass(1, 6_000);
    assert_eq!(setup.laps(), [(0, 0), (1, 0)]);
    setup.session.take_announcements();
    setup.command_at(7_000, Command::Start).unwrap();
    assert_eq!(
        setup.session.take_announcements(),
        [AnnouncementDto::RaceRestarted]
    );
    setup.pass(1, 11_200);
    assert_eq!(
        setup.session.snapshot().standings[0].last_lap_ms,
        Some(4_200)
    );
}

#[test]
fn a_start_after_new_choices_is_a_new_race() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.command_at(0, Command::Start).unwrap();
    setup.command_at(1_000, Command::Restart).unwrap();
    setup.session.select_kind(SessionKind::Practice).unwrap();
    setup.session.take_announcements();
    setup.command_at(2_000, Command::Start).unwrap();
    assert!(
        !setup
            .session
            .take_announcements()
            .contains(&AnnouncementDto::RaceRestarted)
    );
}

fn giver(name: &str) -> Option<CommandGiver> {
    Some(CommandGiver {
        name: name.into(),
        token: false,
    })
}

impl Setup {
    /// `command` by `name` at `millis`, as the service passes it on.
    fn by(&mut self, name: &str, millis: u64, action: CommandAction, command: Command) {
        self.at(millis);
        self.session
            .given_by(giver(name), action, |session| session.command(command))
            .unwrap();
    }

    /// The commands taken since the last look: what was done by whom.
    fn commands(&mut self) -> Vec<(CommandAction, Option<String>)> {
        self.session
            .take_commands()
            .into_iter()
            .map(|command| (command.action, command.by.map(|by| by.name)))
            .collect()
    }
}

/// Who the events a command makes name, of the run's log.
fn givers(setup: &Setup) -> Vec<(ResultEventKind, Option<String>)> {
    let (_, result) = setup.session.run_result().unwrap();
    result
        .events
        .into_iter()
        .filter(|event| event.kind.is_command() || event.by.is_some())
        .map(|event| (event.kind, event.by.map(|by| by.name)))
        .collect()
}

fn some(name: &str) -> Option<String> {
    Some(name.to_owned())
}

#[test]
fn the_event_log_names_who_gave_each_command_also_after_a_crash() {
    use CommandAction as A;
    use ResultEventKind as K;
    let mut setup = with_lights(FalseStart::Report);
    let mut journal = Vec::new();
    setup.session.set_lane_entries(vec![driver(0), driver(1)]);
    // Called off by another, then started again: the start names who
    // started the countdown, though the lights go out by themselves.
    setup.by("Anna", 0, A::Start, Command::Start);
    setup.by("Bea", 1_000, A::Pause, Command::Pause);
    setup.by("Anna", 2_000, A::Start, Command::Start);
    tick_at(&mut setup, 6_200);
    // A chaos button is no command.
    chaos(&mut setup, 1, 7_000);
    setup.by("Bea", 8_000, A::Resume, Command::Resume);
    tick_at(&mut setup, 12_200);
    setup
        .session
        .given_by(giver("Cleo"), A::GivePenalty, |session| {
            session.give_penalty(1, None, PenaltyDto::Time { time_ms: 2_000 }, None)
        })
        .unwrap();
    setup
        .session
        .given_by(giver("Anna"), A::RevokePenalty, |session| {
            session.revoke_penalty(None, 0)
        })
        .unwrap();
    // Without a login: chaos called in a race view.
    setup.at(13_000);
    setup
        .session
        .given_by(None, A::Chaos, |session| session.command(Command::Pause))
        .unwrap();
    let expected = vec![
        (K::Countdown, some("Anna")),
        (K::CountdownAborted, some("Bea")),
        (K::Countdown, some("Anna")),
        (K::Start, some("Anna")),
        (K::Countdown, some("Bea")),
        (K::Resume, some("Bea")),
        (K::Penalty, some("Cleo")),
        (K::PenaltyRevoked, some("Anna")),
        (K::Pause, None),
    ];
    assert_eq!(givers(&setup), expected);
    journal_of(&mut setup, &mut journal);

    let mut after = with_lights(FalseStart::Report);
    after.session.offer_recovery(journal, Some(13_000));
    after
        .session
        .given_by(giver("Dora"), A::RecoverRun, Session::recover)
        .unwrap();
    assert_eq!(givers(&after), expected);
    // Continuing it is the only command since the crash.
    assert_eq!(after.commands(), [(A::RecoverRun, some("Dora"))]);
}

#[test]
fn the_pause_a_crash_made_names_nobody() {
    let mut before = Setup::new(RaceMode::Laps(10));
    let mut journal = Vec::new();
    before.by("Anna", 0, CommandAction::Start, Command::Start);
    journal_of(&mut before, &mut journal);
    let mut after = Setup::new(RaceMode::Laps(10));
    after.session.offer_recovery(journal, Some(5_000));
    after
        .session
        .given_by(giver("Bea"), CommandAction::RecoverRun, Session::recover)
        .unwrap();
    assert_eq!(
        givers(&after),
        [
            (ResultEventKind::Start, some("Anna")),
            (ResultEventKind::Pause, None)
        ]
    );
}

#[test]
fn penalties_of_the_race_profile_name_nobody() {
    let mut profile = race_profile("r", RaceMode::Laps(10));
    profile.start_lights = Some(lights(FalseStart::Report));
    profile.penalties.false_start = Some(Penalty::Laps(1));
    let mut setup = with_profile(profile);
    setup.session.hold = || 0.0;
    setup.by("Anna", 0, CommandAction::Start, Command::Start);
    setup.pass(1, 1_000);
    tick_at(&mut setup, 4_200);
    assert_eq!(
        givers(&setup),
        [
            (ResultEventKind::Countdown, some("Anna")),
            (ResultEventKind::Start, some("Anna")),
            (ResultEventKind::Penalty, None),
        ]
    );
    assert_eq!(setup.commands(), [(CommandAction::Start, some("Anna"))]);
}

#[test]
fn only_commands_that_take_effect_are_kept_with_their_run() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    let refused = setup
        .session
        .given_by(giver("Anna"), CommandAction::Pause, |session| {
            session.command(Command::Pause)
        });
    assert_eq!(refused, Err(SessionError::NotAllowed));
    assert!(setup.commands().is_empty());
    setup.by("Anna", 0, CommandAction::Start, Command::Start);
    let run = setup.session.run_id();
    setup.by("Bea", 1_000, CommandAction::Discard, Command::Discard);
    let commands = setup.session.take_commands();
    // Both name the run, though it is gone after the second.
    for command in &commands {
        assert_eq!(command.run.id, run);
        assert!(command.run.started_at.is_some());
        assert_eq!(
            (command.run.kind, command.run.track.as_str()),
            (ResultKind::Race, "Track a")
        );
    }
    assert_eq!(commands.len(), 2);
    // What the tests or the service do without a giver is kept nowhere.
    setup.command_at(2_000, Command::Start).unwrap();
    assert!(setup.commands().is_empty());
}

#[test]
fn penalties_and_corrections_are_kept_with_lane_driver_and_details() {
    let mut setup = Setup::new(RaceMode::Laps(10));
    setup.session.set_lane_entries(vec![driver(0), team(1)]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 1_000);
    setup.pass(0, 5_000);
    let mut give = |action, change: &dyn Fn(&mut Session) -> Result<(), SessionError>| {
        setup
            .session
            .given_by(giver("Anna"), action, change)
            .unwrap();
        setup.session.take_commands().remove(0)
    };
    let penalty = give(CommandAction::GivePenalty, &|session| {
        session.give_penalty(
            0,
            None,
            PenaltyDto::Laps { laps: 1 },
            Some(" Cutting ".into()),
        )
    });
    assert_eq!((penalty.lane, penalty.team), (Some(1), None));
    assert_eq!(penalty.driver, driver(0).driver.map(|d| d.name));
    let details = Some(CommandPenalty {
        penalty: ResultPenaltyKind::Laps { laps: 1 },
        name: Some("Cutting".into()),
    });
    assert_eq!(penalty.penalty, details);
    let revoked = give(CommandAction::RevokePenalty, &|session| {
        session.revoke_penalty(None, 0)
    });
    assert_eq!((revoked.lane, revoked.penalty), (Some(1), details));
    // A team goes by its name.
    let correction = give(CommandAction::Correct, &|session| {
        session.correct(1, None, CorrectionDto::AdjustLaps { laps: 2 })
    });
    assert_eq!((correction.lane, correction.driver), (Some(2), None));
    assert_eq!(correction.team, team(1).team.map(|team| team.name));
    assert_eq!(
        correction.correction,
        Some(ResultCorrectionKind::AdjustLaps { laps: 2 })
    );
    let change = give(CommandAction::ChangeDriver, &|session| {
        session.change_driver(1, 12)
    });
    assert_eq!(change.lane, Some(2));
    assert_eq!(change.team, team(1).team.map(|team| team.name));
    assert!(change.driver.is_some());
}

#[test]
fn commands_in_a_race_in_heats_name_the_heat() {
    use CommandAction as A;
    let mut setup = meeting(2, 1, rotation(), &[1, 2, 3]);
    setup.by("Anna", 0, A::Start, Command::Start);
    setup.pass(0, 4_000);
    setup.pass(1, 5_000);
    setup.by("Anna", 6_000, A::Start, Command::Start);
    setup.by("Anna", 7_000, A::DiscardHeat, Command::DiscardHeat);
    // For the heat driven before.
    setup
        .session
        .given_by(giver("Anna"), A::GivePenalty, |session| {
            session.give_penalty(0, Some(0), PenaltyDto::Time { time_ms: 1_000 }, None)
        })
        .unwrap();
    setup.by("Anna", 8_000, A::Discard, Command::Discard);
    let commands = setup.session.take_commands();
    let heats: Vec<_> = commands.iter().map(|c| (c.action, c.run.heat)).collect();
    assert_eq!(
        heats,
        [
            (A::Start, Some(1)),
            (A::Start, Some(2)),
            (A::DiscardHeat, Some(2)),
            (A::GivePenalty, Some(1)),
            (A::Discard, None),
        ]
    );
    assert!(commands.iter().all(|c| c.run.kind == ResultKind::Meeting));
    assert!(commands[3].driver.is_some());
}

#[test]
fn throwing_an_interrupted_run_away_names_that_run() {
    let mut before = Setup::new(RaceMode::Laps(10));
    let mut journal = Vec::new();
    before.command_at(0, Command::Start).unwrap();
    journal_of(&mut before, &mut journal);
    let mut after = Setup::new(RaceMode::Laps(10));
    after.session.offer_recovery(journal, Some(5_000));
    after
        .session
        .given_by(
            giver("Anna"),
            CommandAction::DiscardRecovery,
            Session::discard_recovery,
        )
        .unwrap();
    let command = after.session.take_commands().remove(0);
    assert_eq!(command.run.id, before.session.run_id());
}
