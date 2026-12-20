//! Tests of tournament brackets.

use super::*;

/// Drivers 1, 2, 3 in a bracket of one lap per run on three lanes:
/// driver 1 has a bye, 2 v 3 is driven on lanes 1 and 2, lane 3 stays
/// unused. Driver 3 wins the duel (6.5 s against 7 s).
fn bracket_after_its_first_duel() -> Setup {
    let mut setup = meeting(3, 1, MeetingFormat::Bracket, &[1, 2, 3]);
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 3_000);
    setup.pass(1, 4_000);
    setup.command_at(10_000, Command::Start).unwrap();
    setup.pass(0, 12_500);
    setup.pass(1, 14_000);
    setup
}

#[test]
fn a_bracket_shows_its_duels_and_leaves_an_odd_lane_unused() {
    let mut setup = meeting(3, 1, MeetingFormat::Bracket, &[1, 2, 3]);
    let snapshot = setup.session.snapshot();
    let bracket = snapshot.meeting.as_ref().unwrap().bracket.clone().unwrap();
    assert_eq!(bracket.unused_lane, Some(2));
    assert!(
        bracket.unused_lane_off,
        "the simulator has a relay per lane"
    );
    assert_eq!(bracket.rounds, 2);
    assert_eq!(
        plan(&snapshot),
        [vec![(0, 2), (1, 3)], vec![(0, 3), (1, 2)]]
    );
    assert_eq!(bracket.duels[0].sides[1], DuelSideDto::Bye);
    assert_eq!(bracket.duels[0].winner, Some(0));
    assert!(snapshot.power_cut.is_empty(), "not in setup");
    setup.command_at(0, Command::Start).unwrap();
    assert_eq!(setup.session.snapshot().power_cut, [2]);
    setup.pass(2, 3_000);
    setup.pass(0, 3_000);
    setup.pass(1, 4_000);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::BetweenRuns);
    assert_eq!(snapshot.power_cut, [2], "also between duels");
    assert_eq!(
        meeting(2, 1, MeetingFormat::Bracket, &[1, 2])
            .session
            .snapshot()
            .meeting
            .unwrap()
            .bracket
            .unwrap()
            .unused_lane,
        None
    );
}

#[test]
fn a_bracket_is_driven_to_its_final_and_saved_with_its_duels() {
    let mut setup = bracket_after_its_first_duel();
    let snapshot = setup.session.snapshot();
    // The final: driver 1 against driver 3.
    assert_eq!(
        plan(&snapshot)[2..],
        [vec![(0, 1), (1, 3)], vec![(0, 3), (1, 1)]]
    );
    let bracket = snapshot.meeting.unwrap().bracket.unwrap();
    assert_eq!(bracket.duels[1].winner, Some(1));
    assert_eq!(
        bracket.duels[1].sides[1],
        DuelSideDto::Entrant {
            driver: 3,
            seed: 3,
            laps: 2,
            time_ms: 6_500,
            disqualified: false,
        }
    );
    setup.command_at(20_000, Command::Start).unwrap();
    setup.pass(0, 23_000);
    setup.pass(1, 24_000);
    setup.command_at(30_000, Command::Start).unwrap();
    setup.session.take_announcements();
    setup.pass(0, 33_000);
    setup.pass(1, 33_500);
    let snapshot = setup.session.snapshot();
    assert_eq!(snapshot.state, RaceStatus::Over);
    assert!(snapshot.power_cut.is_empty());
    let places: Vec<_> = snapshot
        .meeting
        .unwrap()
        .standings
        .iter()
        .map(|s| (s.driver, s.place.map(|p| (p.from, p.to))))
        .collect();
    assert_eq!(
        places,
        [(1, Some((1, 1))), (3, Some((2, 2))), (2, Some((3, 3)))]
    );
    let winner = setup
        .session
        .take_announcements()
        .into_iter()
        .find_map(|e| match e {
            AnnouncementDto::MeetingOver { winner } => Some(winner.map(|d| d.id)),
            _ => None,
        });
    assert_eq!(winner, Some(Some(1)));
    let (saved, _) = results(&mut setup);
    let heats = saved.iter().filter(|r| r.kind == ResultKind::Heat);
    assert!(
        heats
            .clone()
            .all(|r| r.heat.unwrap().round == slotpilot_store::ResultRound::Bracket)
    );
    assert_eq!(heats.count(), 4);
    let overall = saved
        .iter()
        .find(|r| r.kind == ResultKind::Meeting)
        .unwrap();
    assert_eq!(overall.ranking, slotpilot_store::ResultRanking::Bracket);
    let order: Vec<_> = overall
        .entries
        .iter()
        .map(|e| e.driver.as_ref().unwrap().id)
        .collect();
    assert_eq!(order, [1, 3, 2]);
    let bracket = overall.bracket.as_ref().unwrap();
    assert_eq!(bracket.duels.len(), 4);
    assert_eq!(bracket.duels[2].heats, [3, 4]);
    assert_eq!(bracket.duels[2].winner, Some(0));
    assert!(bracket.duels[3].third_place);
    assert_eq!(bracket.duels[3].heats, Vec::<usize>::new());
    let podium = setup.session.snapshot().podium.unwrap();
    assert_eq!(podium.entries[0].driver.as_ref().map(|d| d.id), Some(1));
}

#[test]
fn a_bracket_under_way_survives_a_crash() {
    let mut before = bracket_after_its_first_duel();
    let mut journal = Vec::new();
    before.command_at(20_000, Command::Start).unwrap();
    before.pass(0, 23_000);
    journal_of(&mut before, &mut journal);
    let mut after = meeting(3, 1, MeetingFormat::Bracket, &[1, 2, 3]);
    after.session.offer_recovery(journal, Some(23_500));
    after.session.recover().unwrap();
    let a = before.session.snapshot();
    let b = after.session.snapshot();
    assert_eq!(plan(&a), plan(&b));
    assert_eq!(
        a.meeting.unwrap().bracket,
        b.meeting.as_ref().unwrap().bracket
    );
    assert_eq!(b.power_cut, [2]);
}
