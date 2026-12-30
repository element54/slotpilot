//! The same change to a heat while the race is still here and in its saved
//! results gives the same overall result and standings, in every kind of
//! race in heats: the race logic works out the one, the store the other.

use super::*;
use crate::protocol::TeamRef;
use slotpilot_core::{KnockoutInterval, KnockoutRules, Ranking, TimeEnd};
use slotpilot_store::{
    Database, NotWorkedOut, OverallAfter, PenaltyTarget, ResultCorrectionKind, SavedResult,
};

/// Numbers that look random and are the same every time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }
}

fn heats_and_final(finalists: usize, rotation: Option<LaneRotation>) -> MeetingFormat {
    MeetingFormat::HeatsAndFinal {
        seeding: GroupSeeding::Spread,
        heat_rotation: rotation,
        finalists: Some(finalists),
        final_rotation: rotation,
    }
}

/// A race in heats on two lanes for `drivers` drivers.
fn race(format: MeetingFormat, drivers: i64, rules: impl Fn(&mut RaceRules)) -> Setup {
    let drivers: Vec<i64> = (1..=drivers).collect();
    let mut setup = meeting(2, 7, format, &drivers);
    let mut profile = race_profile("r", RaceMode::Laps(7));
    profile.meeting = Some(format);
    rules(&mut profile.rules);
    let tracks = vec![track_profile("a", 2)];
    setup.session.set_profiles(tracks, vec![profile]).unwrap();
    setup
}

/// The kinds of race in heats there are.
fn races() -> Vec<(&'static str, Setup)> {
    let turns = Some(LaneRotation::Sequential);
    let by_spread = |rules: &mut RaceRules| rules.ranking = Ranking::Consistency;
    let metre_laps = |rules: &mut RaceRules| {
        rules.mode = RaceMode::Time(Duration::from_secs(12));
        rules.time_end = TimeEnd::MetreLap;
    };
    let knockout = |rules: &mut RaceRules| {
        rules.knockout = Some(KnockoutRules::new(KnockoutInterval::Laps(2)));
    };
    let mut teams = race(rotation(), 3, |_| {});
    let entrants = (1..=3).map(|id| EntrantDto {
        team: Some(TeamRef {
            id: Some(id),
            name: format!("Team {id}"),
            short_name: format!("T{id}"),
            spoken_name: None,
            melody: None,
        }),
        drivers: vec![entrant(id).driver, entrant(id + 10).driver],
        ..entrant(id)
    });
    teams.session.set_entrants(entrants.collect()).unwrap();
    vec![
        ("rotation", race(rotation(), 3, |_| {})),
        ("teams", teams),
        ("heats and final", race(heats_and_final(2, None), 5, |_| {})),
        (
            "heats and final with turns",
            race(heats_and_final(2, turns), 4, |_| {}),
        ),
        (
            "knock-out final",
            race(heats_and_final(2, None), 4, knockout),
        ),
        ("consistency", race(rotation(), 3, by_spread)),
        (
            "consistency with a final",
            race(heats_and_final(2, turns), 4, by_spread),
        ),
        ("metre laps", race(rotation(), 3, metre_laps)),
        (
            "metre laps with a final",
            race(heats_and_final(2, turns), 4, metre_laps),
        ),
        ("bracket", race(MeetingFormat::Bracket, 5, |_| {})),
        (
            "bracket with metre laps",
            race(MeetingFormat::Bracket, 4, metre_laps),
        ),
    ]
}

/// Drives the race to its end or through its first `heats` heats, with laps
/// by `dice` that end at `fine` microseconds of a millisecond, and answers
/// what it saved and when it was over.
fn drive_heats(
    setup: &mut Setup,
    dice: &mut Dice,
    heats: usize,
    fine: u64,
) -> (Vec<RaceResult>, u64) {
    let mut saved = Vec::new();
    let mut at = 0;
    for _ in 0..heats {
        if setup.session.snapshot().state == RaceStatus::Over {
            break;
        }
        at += 20_000;
        setup.command_at(at, Command::Start).unwrap();
        let mut next = [0, 1].map(|lane| at + 1_600 + lane * 7 + dice.below(400));
        let start = at;
        loop {
            match setup.session.snapshot().state {
                RaceStatus::Running if next.iter().min().unwrap() - start < 60_000 => {
                    let lane = usize::from(next[1] < next[0]);
                    at = next[lane];
                    let micros = at * 1_000 + dice.below(fine + 1);
                    *setup.time.lock().unwrap() = Duration::from_micros(micros);
                    setup.sim.pass(lane).unwrap();
                    let event = setup.events.try_recv().unwrap();
                    setup.session.track_event(event);
                    next[lane] += 1_600 + dice.below(900);
                }
                RaceStatus::Running => panic!("the heat does not end"),
                RaceStatus::MetreLaps => {
                    at += 5_000;
                    tick_at(setup, at);
                    // Nobody's last heat ends by itself.
                    if setup.session.snapshot().state == RaceStatus::MetreLaps {
                        let marks = [0, 1].map(|_| Some(dice.below(90) as u32));
                        setup.session.enter_metre_laps(&marks).unwrap();
                    }
                }
                _ => break,
            }
        }
        saved.extend(results(setup).0);
    }
    (saved, at)
}

/// [`drive_heats`] of all heats, by whole milliseconds.
fn drive(setup: &mut Setup, dice: &mut Dice) -> (Vec<RaceResult>, u64) {
    drive_heats(setup, dice, usize::MAX, 0)
}

/// A change to a heat, given to the driver of a lane.
#[derive(Debug, Clone, Copy)]
enum Change {
    Penalty(PenaltyDto),
    Correction(CorrectionDto),
    TakePenaltyBack(usize),
    TakeCorrectionBack(usize),
}

fn while_racing(setup: &mut Setup, heat: usize, lane: usize, change: Change) -> bool {
    let session = &mut setup.session;
    let heat = Some(heat);
    match change {
        Change::Penalty(penalty) => session.give_penalty(lane, heat, penalty, None).is_ok(),
        Change::Correction(correction) => session.correct(lane, heat, correction).is_ok(),
        Change::TakePenaltyBack(id) => session.revoke_penalty(heat, id).is_ok(),
        Change::TakeCorrectionBack(id) => session.revoke_correction(heat, id).is_ok(),
    }
}

fn in_the_result(result: &mut RaceResult, lane: usize, change: Change) -> bool {
    let target = |result: &RaceResult| {
        let entry = result.entries.iter().find(|e| e.lane == Some(lane + 1));
        PenaltyTarget {
            lane: Some(lane + 1),
            driver: entry.and_then(|entry| entry.driver.as_ref().map(|d| d.id)),
            run: None,
        }
    };
    match change {
        Change::Penalty(penalty) => {
            let penalty = match penalty {
                PenaltyDto::Time { time_ms } => ResultPenaltyKind::Time { time_ms },
                PenaltyDto::Laps { laps } => ResultPenaltyKind::Laps { laps },
                PenaltyDto::StopAndGo => ResultPenaltyKind::StopAndGo {
                    replacement_ms: 20_000,
                },
                PenaltyDto::Disqualified => ResultPenaltyKind::Disqualified {},
            };
            let to = target(result);
            result.give_penalty(to, penalty, None).is_ok()
        }
        Change::Correction(correction) => {
            let correction = match correction {
                CorrectionDto::SplitLap { lap } => ResultCorrectionKind::SplitLap { lap },
                CorrectionDto::RemoveLap { lap } => ResultCorrectionKind::RemoveLap { lap },
                CorrectionDto::SetLapTime { lap, time_ms } => {
                    ResultCorrectionKind::SetLapTime { lap, time_ms }
                }
                CorrectionDto::AdjustLaps { laps } => ResultCorrectionKind::AdjustLaps { laps },
            };
            let to = target(result);
            result.correct(to, correction).is_ok()
        }
        Change::TakePenaltyBack(id) => result.revoke_penalty(id).is_ok(),
        Change::TakeCorrectionBack(id) => result.revoke_correction(id).is_ok(),
    }
}

/// The results of a run in a database, kept in step with those of the
/// session.
struct Saved {
    db: Database,
}

impl Saved {
    fn new(results: &[RaceResult]) -> Self {
        let db = Database::open_in_memory().unwrap();
        for result in results {
            db.save_or_replace_result("run", result).unwrap();
        }
        Self { db }
    }

    fn all(&self) -> Vec<SavedResult> {
        self.db.run_results("run").unwrap()
    }

    fn heat(&self, heat: usize) -> SavedResult {
        let number = |saved: &SavedResult| saved.result.heat.map(|heat| heat.number);
        let mut all = self.all().into_iter();
        all.find(|saved| number(saved) == Some(heat + 1)).unwrap()
    }

    fn overall(&self) -> SavedResult {
        let mut all = self.all().into_iter();
        all.find(|saved| saved.result.kind == ResultKind::Meeting)
            .unwrap()
    }

    fn change(&self, heat: usize, lane: usize, change: Change) -> bool {
        let mut saved = self.heat(heat);
        let done = in_the_result(&mut saved.result, lane, change);
        if done {
            let after = self.db.save_changed_result(saved.id, &saved.result);
            let overall = OverallAfter::WorkedOut(self.overall().id);
            assert_eq!(after.unwrap(), Some(overall));
        }
        done
    }
}

/// What has to be the same: all of the overall result and the standings
/// and order of the heats.
fn alike(result: &RaceResult) -> RaceResult {
    let mut result = result.clone();
    result.ended_at = String::new();
    if result.kind == ResultKind::Heat {
        result.events = Vec::new();
        result.penalties = Vec::new();
        result.corrections = Vec::new();
        for entry in &mut result.entries {
            // Kept only once a result is changed after the race.
            entry.timed_laps = Vec::new();
        }
    }
    result
}

fn some_change(dice: &mut Dice, given: &mut [usize; 2]) -> Change {
    let lap = dice.below(5) as usize + 1;
    match dice.below(12) {
        0 | 1 => Change::Penalty(PenaltyDto::Time {
            time_ms: 1 + dice.below(9_000),
        }),
        2 => Change::Penalty(PenaltyDto::Laps {
            laps: 1 + dice.below(2) as usize,
        }),
        3 => Change::Penalty(PenaltyDto::StopAndGo),
        4 | 5 => Change::Penalty(PenaltyDto::Disqualified),
        6 => Change::Correction(CorrectionDto::SplitLap { lap }),
        7 => Change::Correction(CorrectionDto::RemoveLap { lap }),
        8 => Change::Correction(CorrectionDto::SetLapTime {
            lap,
            time_ms: 1_700,
        }),
        9 => Change::Correction(CorrectionDto::AdjustLaps {
            laps: dice.below(5) as i64 - 2,
        }),
        10 => Change::TakePenaltyBack(dice.below(given[0] as u64 + 1) as usize),
        _ => Change::TakeCorrectionBack(dice.below(given[1] as u64 + 1) as usize),
    }
}

#[test]
fn a_change_after_the_race_gives_what_it_gives_while_racing() {
    let mut made = 0;
    for seed in 1..=3 {
        for (name, mut setup) in races() {
            let mut dice = Dice(seed * 7_919);
            let (mut racing, at) = drive(&mut setup, &mut dice);
            let saved = Saved::new(&racing);
            let heats = racing.len() - 1;
            let mut given = vec![[0, 0]; heats];
            let mut story = Vec::new();
            for step in 1..=12 {
                let heat = dice.below(heats as u64) as usize;
                let lane = dice.below(2) as usize;
                let change = some_change(&mut dice, &mut given[heat]);
                setup.at(at + step * 1_000);
                let done = while_racing(&mut setup, heat, lane, change);
                let after = saved.change(heat, lane, change);
                assert_eq!(done, after, "{name} {seed}: {change:?} in {heat} {story:?}");
                if !done {
                    continue;
                }
                made += 1;
                match change {
                    Change::Penalty(_) => given[heat][0] += 1,
                    Change::Correction(_) => given[heat][1] += 1,
                    _ => {}
                }
                story.push((heat, lane, change));
                saved_again(&mut setup, &mut racing);
                assert_alike(&racing, &saved, &format!("{name} {seed}: {story:?}"));
            }
        }
    }
    assert!(made > 150, "{made}");
}

/// Puts what `setup` saves again in place of what `racing` has of it.
fn saved_again(setup: &mut Setup, racing: &mut [RaceResult]) {
    for changed in results(setup).0 {
        let of = (changed.kind, changed.heat);
        let same = racing.iter_mut().find(|r| (r.kind, r.heat) == of);
        *same.unwrap() = changed;
    }
}

fn assert_alike(racing: &[RaceResult], saved: &Saved, of: &str) {
    for (racing, saved) in racing.iter().zip(saved.all()) {
        assert_eq!(alike(racing), alike(&saved.result), "{of}");
    }
}

fn without_seeds(results: &mut [RaceResult]) {
    let entries = results.iter_mut().flat_map(|result| &mut result.entries);
    entries.for_each(|entry| entry.seed = None);
}

const OUT: Change = Change::Penalty(PenaltyDto::Disqualified);

#[test]
fn a_race_ended_early_is_worked_out_anew_as_far_as_it_was_driven() {
    let turns = Some(LaneRotation::Sequential);
    let two_heats = heats_and_final(2, None);
    for (name, mut setup, heats) in [
        ("before the final", race(two_heats, 4, |_| {}), 2),
        (
            "in the final",
            race(heats_and_final(2, turns), 4, |_| {}),
            5,
        ),
        ("in the heats", race(rotation(), 3, |_| {}), 2),
        (
            "in the last duels",
            race(MeetingFormat::Bracket, 4, |_| {}),
            7,
        ),
        (
            "in the first duels",
            race(MeetingFormat::Bracket, 4, |_| {}),
            3,
        ),
    ] {
        let mut dice = Dice(4_711);
        let (mut racing, at) = drive_heats(&mut setup, &mut dice, heats, 0);
        setup.command_at(at + 1_000, Command::End).unwrap();
        racing.extend(results(&mut setup).0);
        assert_eq!(racing.len(), heats + 1, "{name}");
        let saved = Saved::new(&racing);
        for (heat, lane) in [(heats - 1, 0), (0, 1), (heats - 1, 1)] {
            assert!(while_racing(&mut setup, heat, lane, OUT));
            assert!(saved.change(heat, lane, OUT));
            saved_again(&mut setup, &mut racing);
            assert_alike(&racing, &saved, name);
        }
    }
}

#[test]
fn a_change_an_older_version_kept_from_the_overall_result_comes_with_the_next() {
    for (name, mut setup) in races() {
        let mut dice = Dice(99);
        let (mut racing, at) = drive(&mut setup, &mut dice);
        // Given in the race, and taken back after it.
        let stop = Change::Penalty(PenaltyDto::StopAndGo);
        let more = Change::Correction(CorrectionDto::AdjustLaps { laps: 1 });
        setup.at(at + 1_000);
        assert!(while_racing(&mut setup, 0, 0, stop));
        assert!(while_racing(&mut setup, 0, 1, more));
        saved_again(&mut setup, &mut racing);
        // Which did not save the seeds either.
        without_seeds(&mut racing);
        let saved = Saved::new(&racing);
        for (heat, lane, change) in [
            (0, 0, Change::TakePenaltyBack(0)),
            (0, 1, Change::TakeCorrectionBack(0)),
            (1, 0, OUT),
            (
                1,
                1,
                Change::Correction(CorrectionDto::RemoveLap { lap: 2 }),
            ),
        ] {
            assert!(while_racing(&mut setup, heat, lane, change));
            let mut changed = saved.heat(heat);
            assert!(in_the_result(&mut changed.result, lane, change));
            saved.db.update_result(changed.id, &changed.result).unwrap();
        }
        let time = Change::Penalty(PenaltyDto::Time { time_ms: 700 });
        assert!(while_racing(&mut setup, 0, 0, time));
        assert!(saved.change(0, 0, time));
        saved_again(&mut setup, &mut racing);
        without_seeds(&mut racing);
        assert_alike(&racing, &saved, name);
    }
}

#[test]
fn whoever_a_change_does_not_concern_keeps_figures_and_place() {
    // The race counts finer than results keep, so that adding up what they
    // keep gives other sums.
    for seed in 1..=8 {
        for (name, mut setup) in races() {
            let mut dice = Dice(seed * 104_729);
            let (racing, _) = drive_heats(&mut setup, &mut dice, usize::MAX, 999);
            let saved = Saved::new(&racing);
            let before = saved.overall().result;
            let id = |entry: &slotpilot_store::ResultEntry| entry.driver.as_ref().unwrap().id;
            let entries = saved.heat(0).result.entries;
            let concerned = id(entries.iter().find(|entry| entry.lane == Some(1)).unwrap());
            assert!(saved.change(0, 0, OUT));
            let others = |result: &RaceResult| {
                let others = result.entries.iter().filter(|entry| id(entry) != concerned);
                let figures = others.map(|e| (id(e), e.laps, e.time_s, e.penalty_s, e.metre_lap));
                figures.collect::<Vec<_>>()
            };
            assert_eq!(others(&before), others(&saved.overall().result), "{name}");
            // Taken back, everything is as it was.
            assert!(saved.change(0, 0, Change::TakePenaltyBack(0)));
            assert_eq!(
                others(&before),
                others(&saved.overall().result),
                "{name} {seed}"
            );
        }
    }
}

#[test]
fn a_disqualification_in_the_overall_result_stays_until_it_is_taken_back() {
    for (name, mut setup) in races() {
        let mut dice = Dice(31);
        let (mut racing, at) = drive(&mut setup, &mut dice);
        let saved = Saved::new(&racing);
        let mut overall = saved.overall();
        let best = overall.result.entries[0].driver.as_ref().unwrap().id;
        let target = PenaltyTarget {
            lane: None,
            driver: Some(best),
            run: None,
        };
        let penalty = ResultPenaltyKind::Disqualified {};
        overall.result.give_penalty(target, penalty, None).unwrap();
        let after = saved.db.save_changed_result(overall.id, &overall.result);
        assert_eq!(after.unwrap(), None, "said of heats only");

        setup.at(at + 1_000);
        let laps = Change::Penalty(PenaltyDto::Laps { laps: 1 });
        for lane in [0, 1] {
            assert!(while_racing(&mut setup, 0, lane, laps));
            assert!(saved.change(0, lane, laps));
        }
        let mut overall = saved.overall();
        let last = overall.result.entries.last().unwrap();
        assert!(last.disqualified, "{name}");
        assert_eq!(last.driver.as_ref().unwrap().id, best);
        assert_eq!(overall.result.penalties.len(), 1);

        // Back where the heats put them.
        overall.result.revoke_penalty(0).unwrap();
        let after = saved.db.save_changed_result(overall.id, &overall.result);
        assert_eq!(after.unwrap(), None);
        let mut overall = saved.overall();
        overall.result.penalties = Vec::new();
        overall.result.events = Vec::new();
        saved_again(&mut setup, &mut racing);
        let raced = racing.last().unwrap();
        assert_eq!(alike(raced), alike(&overall.result), "{name}");
    }
}

#[test]
fn an_overall_result_its_heats_do_not_give_stays_as_it_is() {
    for (name, mut setup) in races() {
        let mut dice = Dice(5);
        let (racing, _) = drive(&mut setup, &mut dice);
        let change = |saved: &Saved, heat: usize| {
            let before = saved.overall().result;
            let mut changed = saved.heat(heat);
            assert!(in_the_result(&mut changed.result, 0, OUT));
            let after = saved.db.save_changed_result(changed.id, &changed.result);
            let heat = saved.heat(heat).result;
            assert_eq!(heat.penalties.len(), 1, "changed all the same");
            assert_eq!(saved.overall().result, before, "{name}");
            after.unwrap().unwrap()
        };
        let saved = Saved::new(&racing);
        saved.db.delete_result(saved.heat(1).id).unwrap();
        let kept = OverallAfter::Kept(saved.overall().id, NotWorkedOut::HeatsMissing);
        assert_eq!(change(&saved, 0), kept, "{name}");
        // The standings after it need only the heats up to it.
        let heat = saved.heat(0).result;
        let out = heat.entries.iter().find(|entry| entry.disqualified);
        let mut standings = heat.standings_after.iter();
        let standing = standings.find(|entry| entry.driver == out.unwrap().driver);
        assert!(standing.is_none_or(|standing| standing.laps == 0));

        let saved = Saved::new(&racing);
        let mut overall = saved.overall();
        overall.result.entries[1].laps += 1;
        saved.db.update_result(overall.id, &overall.result).unwrap();
        let kept = OverallAfter::Kept(overall.id, NotWorkedOut::DoesNotFit);
        assert_eq!(change(&saved, 0), kept, "{name}");
    }
}
