//! A practice with changes of drivers, a qualifying by turns and a race
//! ending with the metre lap, driven at random: whatever race control does
//! and whenever the service stops, it goes on as if it had not.

use serde_json::Value;

use super::lap_notes::real_track;
use super::*;
use crate::protocol::DriverMetreLapDto;

/// How many practices are driven and replayed.
const REPLAYS: u64 = 30;

struct Dice(u64);

impl Dice {
    fn below(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % below
    }

    fn one_in(&mut self, of: u64) -> bool {
        self.below(of) == 0
    }

    fn of<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u64) as usize]
    }
}

/// What may happen, all of it at a time given.
#[derive(Debug, Clone)]
enum Step {
    Tick,
    Pass(usize),
    Chaos(usize),
    Do(Command),
    Place(i64, Option<usize>),
    Assign(usize, Option<i64>),
    Add(i64),
    Remove(i64),
    Penalty(usize, Option<usize>, PenaltyDto),
    Revoke(usize),
    Correct(usize, Option<usize>, CorrectionDto),
    RevokeCorrection(usize),
    MetreLaps(Vec<Option<u32>>),
    EndWith(Vec<DriverMetreLapDto>),
}

fn take(setup: &mut Setup, at: u64, step: &Step) -> Result<(), SessionError> {
    setup.at(at);
    let session = &mut setup.session;
    match step.clone() {
        Step::Tick => session.tick(),
        Step::Pass(lane) => setup.pass(lane, at),
        Step::Chaos(lane) => chaos(setup, lane, at),
        Step::Do(command) => return session.command(command),
        Step::Place(driver, lane) => return session.place_entrant(driver, lane),
        Step::Assign(lane, driver) => {
            return session.assign_lane(lane, driver.map(entrant), None);
        }
        Step::Add(driver) => return session.add_entrants(vec![entrant(driver)]),
        Step::Remove(driver) => return session.remove_entrant(driver),
        Step::Penalty(row, run, penalty) => {
            return session.give_penalty(row, run, penalty, None);
        }
        Step::Revoke(which) => {
            let penalties = session.snapshot().penalties;
            if let Some(penalty) = penalties.get(which) {
                return session.revoke_penalty(penalty.heat, penalty.id);
            }
        }
        Step::Correct(row, run, correction) => return session.correct(row, run, correction),
        Step::RevokeCorrection(which) => {
            let corrections = session.snapshot().corrections;
            if let Some(correction) = corrections.get(which) {
                return session.revoke_correction(correction.heat, correction.id);
            }
        }
        Step::MetreLaps(marks) => return session.enter_metre_laps(&marks),
        Step::EndWith(given) => return session.end_with_metre_laps(&given),
    }
    Ok(())
}

fn profile_of(dice: &mut Dice) -> RaceProfile {
    let mut profile = race_profile("r", RaceMode::Laps(5));
    if dice.one_in(3) {
        profile.rules.fuel = fuel_profile().rules.fuel;
        let fuel = profile.rules.fuel.as_mut().unwrap();
        fuel.consumption_per_lap = 12.0;
        fuel.carry_between_heats = false;
    }
    profile.rules.pause = PauseRules {
        running_lap: dice.of(&[RunningLapOnPause::Continue, RunningLapOnPause::Restart]),
        race_clock: dice.of(&[RaceClockOnPause::Runs, RaceClockOnPause::Stops]),
    };
    let time = Duration::from_millis(20_000 + dice.below(60_000));
    profile.practice = PracticeSettings {
        ranking: dice.of(&[
            slotpilot_core::PracticeRanking::BestLap,
            slotpilot_core::PracticeRanking::Laps,
        ]),
        end: dice.of(&[PracticeEnd::Open, PracticeEnd::TimeLimit(time)]),
    };
    let laps = 1 + dice.below(4) as usize;
    let time = Duration::from_millis(8_000 + dice.below(20_000));
    profile.qualifying = QualifyingSettings {
        length: dice.of(&[QualifyingLength::Laps(laps), QualifyingLength::Time(time)]),
        style: dice.of(&[
            QualifyingStyle::Simultaneous,
            QualifyingStyle::EveryLane,
            QualifyingStyle::OneAtATime { lane: 1 },
        ]),
    };
    if dice.one_in(3) {
        let false_start = dice.of(&[FalseStart::Report, FalseStart::Abort]);
        profile.start_lights = Some(lights(false_start));
        profile.penalties.false_start = Some(Penalty::Laps(1));
        profile.penalties.chaos = Some(Penalty::Time(Duration::from_secs(1)));
    }
    profile
}

fn session_of(profile: &RaceProfile, lanes: usize, drivers: &[i64], kind: SessionKind) -> Setup {
    let mut setup = Setup::with(vec![real_track(lanes)], vec![profile.clone()]);
    setup.session.hold = || 0.0;
    let entrants = drivers.iter().copied().map(entrant).collect();
    setup.session.set_entrants(entrants).unwrap();
    setup.session.select_kind(kind).unwrap();
    setup.session.set_start_order(StartOrder::Manual).unwrap();
    if kind == SessionKind::Qualifying {
        let _ = setup.session.set_qualifying_order(drivers.to_vec());
    }
    setup
}

/// A time race ending with the metre lap, of one run or in heats.
fn metre_profile_of(dice: &mut Dice) -> RaceProfile {
    let mut profile = profile_of(dice);
    profile.rules.mode = RaceMode::Time(Duration::from_millis(20_000 + dice.below(40_000)));
    profile.rules.time_end = slotpilot_core::TimeEnd::MetreLap;
    profile.meeting = dice.of(&[None, Some(rotation())]);
    profile
}

/// What may happen in it: now and then it ends early with the metre laps
/// missing, by lane or by driver whether that fits or not.
fn metre_step_of(dice: &mut Dice, lanes: usize) -> Step {
    let mut marks = |_| (!dice.one_in(3)).then(|| dice.below(50) as u32);
    match (0..8).map(&mut marks).collect::<Vec<_>>() {
        given if dice.one_in(12) => Step::MetreLaps(given[..lanes].to_vec()),
        given if dice.one_in(40) => {
            let by_lane = dice.one_in(2);
            let given = given.into_iter().take(if by_lane { lanes } else { 6 });
            let given = given.enumerate().filter_map(|(index, marks)| {
                Some(DriverMetreLapDto {
                    driver: (!by_lane).then_some(index as i64 + 1),
                    lane: by_lane.then_some(index),
                    marks: marks?,
                })
            });
            Step::EndWith(given.collect())
        }
        _ => match step_of(dice, lanes) {
            Step::Place(..) | Step::Assign(..) | Step::Add(_) | Step::Remove(_) => Step::Tick,
            step => step,
        },
    }
}

fn step_of(dice: &mut Dice, lanes: usize) -> Step {
    let lane = dice.below(lanes as u64) as usize;
    let driver = 1 + dice.below(7) as i64;
    let row = dice.below(6) as usize;
    let run = dice.of(&[None, Some(0), Some(1), Some(2)]);
    match dice.below(40) {
        0..20 => Step::Pass(lane),
        20..23 => Step::Tick,
        23 => Step::Chaos(lane),
        24..29 => Step::Do(dice.of(&[
            Command::Start,
            Command::Start,
            Command::Start,
            Command::Pause,
            Command::Resume,
            Command::Resume,
            Command::Resume,
            Command::EndRun,
            Command::DiscardHeat,
            Command::Restart,
        ])),
        29..32 => Step::Place(driver, (!dice.one_in(4)).then_some(lane)),
        32 => Step::Assign(lane, (!dice.one_in(3)).then_some(driver)),
        33 => Step::Add(driver),
        34 => Step::Remove(driver),
        35..37 => {
            let penalty = match dice.below(4) {
                0 => PenaltyDto::Disqualified {},
                1 => PenaltyDto::Time { time_ms: 1_500 },
                2 => PenaltyDto::StopAndGo {},
                _ => PenaltyDto::Laps { laps: 1 },
            };
            Step::Penalty(row, run, penalty)
        }
        37 => Step::Revoke(dice.below(3) as usize),
        38 => {
            let lap = 1 + dice.below(4) as usize;
            let correction = match dice.below(4) {
                0 => CorrectionDto::SplitLap { lap },
                1 => CorrectionDto::RemoveLap { lap },
                2 => CorrectionDto::SetLapTime {
                    lap,
                    time_ms: 2_345,
                },
                _ => CorrectionDto::AdjustLaps { laps: 1 },
            };
            Step::Correct(row, run, correction)
        }
        _ => Step::RevokeCorrection(dice.below(3) as usize),
    }
}

/// The result as far as it does not depend on the wall clock, nor on the
/// pause a recovered run stands in. The tick that ends the time for the metre
/// lap is not journaled, so a replay notes the end with what comes next: what
/// is logged from the end on is left out.
fn result_shown(mut result: RaceResult) -> Value {
    result.started_at = String::new();
    result.ended_at = String::new();
    result.events.retain(|event| event.lane.is_some());
    if result.metre_lap_end
        && let Some(slotpilot_store::ResultLength::Time { duration_s }) = result.length
    {
        result.events.retain(|event| event.at_s < duration_s);
        for correction in &mut result.corrections {
            correction.at_s = correction.at_s.map(|at| at.min(duration_s));
        }
    }
    serde_json::to_value(result).unwrap()
}

fn shown(setup: &Setup) -> Vec<(String, Value)> {
    let mut snapshot = serde_json::to_value(setup.session.snapshot()).unwrap();
    let mut parts: Vec<(String, Value)> = Vec::new();
    if let Some(fields) = snapshot.as_object_mut() {
        // What the lights showed at the start is not kept over a stop.
        fields.remove("start_lights");
        for (name, value) in std::mem::take(fields) {
            parts.push((name, value));
        }
    }
    let field = setup.session.status_now().field;
    parts.push(("field".into(), serde_json::to_value(field).unwrap()));
    if let Some((_, result)) = setup.session.run_result() {
        parts.push(("result".into(), result_shown(result)));
    }
    parts
}

fn first_difference(a: &[(String, Value)], b: &[(String, Value)]) -> Option<String> {
    for ((name, a), (_, b)) in a.iter().zip(b) {
        if a != b {
            return Some(format!("{name}\n was {a}\n now {b}"));
        }
    }
    (a.len() != b.len()).then(|| "parts".into())
}

/// What is driven: its profile and what may happen, by the dice.
struct Course {
    kind: SessionKind,
    profile: fn(&mut Dice) -> RaceProfile,
    step: fn(&mut Dice, usize) -> Step,
}

impl Course {
    fn of(kind: SessionKind) -> Self {
        Course {
            kind,
            profile: profile_of,
            step: step_of,
        }
    }
}

fn rounds(course: &Course, count: u64) {
    let kind = course.kind;
    let (mut crashed, mut waited) = (0, 0);
    for round in 0..count {
        let mut dice = Dice(0x5107_1230 + round * 7_919);
        dice.below(3);
        let profile = (course.profile)(&mut dice);
        let lanes = 2 + dice.below(2) as usize;
        let mut drivers: Vec<i64> = (1..=1 + dice.below(6) as i64).collect();
        if kind == SessionKind::Race && profile.meeting.is_none() {
            drivers.truncate(lanes);
        }
        // Never stopped, and stopped every now and then.
        let mut steady = session_of(&profile, lanes, &drivers, kind);
        let mut other = session_of(&profile, lanes, &drivers, kind);
        let mut journal = Vec::new();
        let mut now = 1_000;
        let mut told = Vec::new();
        take(&mut steady, now, &Step::Do(Command::Start)).ok();
        take(&mut other, now, &Step::Do(Command::Start)).ok();
        // Nobody starts too early into the first run: that would call it off.
        now += 5_000;
        for _ in 0..120 {
            now += 100 + dice.below(2_500);
            let step = (course.step)(&mut dice, lanes);
            told.push((now, step.clone()));
            let context = |what: &str| {
                format!(
                    "round {round}, {what}, {lanes} lanes, {} drivers, {:?} {:?} {:?}\n{told:?}",
                    drivers.len(),
                    profile.meeting,
                    profile.qualifying,
                    profile.practice
                )
            };
            for setup in [&mut steady, &mut other] {
                setup.at(now);
                setup.session.tick();
            }
            let was = take(&mut steady, now, &step);
            assert_eq!(was, take(&mut other, now, &step), "{}", context("answer"));
            journal_of(&mut other, &mut journal);
            if let Some(difference) = first_difference(&shown(&steady), &shown(&other)) {
                panic!("{}\n{difference}", context("after a step"));
            }
            let (saved, _) = results(&mut steady);
            let (kept, _) = results(&mut other);
            if steady.session.is_over() {
                // Stopped before the result was saved, it is rebuilt.
                let text = serde_json::to_string(&journal).unwrap();
                let mut again = session_of(&profile, lanes, &drivers, kind);
                again
                    .session
                    .offer_recovery(serde_json::from_str(&text).unwrap(), Some(now));
                assert!(again.session.status_now().recovery.is_none());
                let rebuilt = again.session.take_result_changes().into_iter();
                let rebuilt: Vec<_> = rebuilt
                    .filter_map(|change| match change {
                        ResultChange::SaveIfMissing { result, .. } => Some(result_shown(*result)),
                        _ => None,
                    })
                    .collect();
                let saved = saved.into_iter().chain(kept).last();
                if let Some(saved) = saved {
                    let saved = result_shown(saved);
                    assert_eq!(rebuilt.last(), Some(&saved), "{}", context("rebuilt"));
                }
                break;
            }
            let state = steady.session.snapshot().state;
            if state == RaceStatus::Setup {
                // Called off by a restart with start lights: newcomers are
                // drawn into the order by chance from here on.
                break;
            }
            let counting = shown_lights(&steady).is_some_and(|lights| lights.counting);
            let stoppable = matches!(
                state,
                RaceStatus::Running
                    | RaceStatus::Paused
                    | RaceStatus::MetreLaps
                    | RaceStatus::BetweenRuns
            );
            if !stoppable || counting || !dice.one_in(8) {
                continue;
            }
            // Something is journaled at the very moment.
            for setup in [&mut steady, &mut other] {
                let _ = take(setup, now, &Step::Pass(0));
                if setup.session.snapshot().state == RaceStatus::Running {
                    take(setup, now, &Step::Do(Command::Pause)).unwrap();
                }
            }
            if steady.session.is_over() {
                break;
            }
            journal_of(&mut other, &mut journal);
            crashed += 1;
            waited += usize::from(!steady.session.pending_penalties.is_empty());
            told.push((now, Step::Do(Command::BackToSetup)));
            let text = serde_json::to_string(&journal).unwrap();
            let mut again = session_of(&profile, lanes, &drivers, kind);
            again.at(now);
            again
                .session
                .offer_recovery(serde_json::from_str(&text).unwrap(), Some(now));
            again.session.recover().unwrap();
            // It stands where it was last heard of.
            journal_of(&mut again, &mut Vec::new());
            again.session.take_result_changes();
            other = again;
            for setup in [&mut steady, &mut other] {
                setup.at(now);
                setup.session.tick();
            }
            if let Some(difference) = first_difference(&shown(&steady), &shown(&other)) {
                panic!("round {round}, after a stop at {now}\n{told:?}\n{difference}");
            }
        }
    }
    assert!(crashed > count / 2);
    // Now and then a penalty waited for the next heat meanwhile.
    assert!(waited > 0 || kind != SessionKind::Race);
}

#[test]
fn a_practice_with_changes_goes_on_after_every_stop() {
    rounds(&Course::of(SessionKind::Practice), 12);
}

#[test]
fn a_qualifying_goes_on_after_every_stop() {
    rounds(&Course::of(SessionKind::Qualifying), 12);
}

#[test]
fn a_race_ending_with_the_metre_lap_goes_on_after_every_stop() {
    let course = Course {
        kind: SessionKind::Race,
        profile: metre_profile_of,
        step: metre_step_of,
    };
    rounds(&course, 40);
}

/// What a view shows of a practice: who is on the lanes with how many laps
/// and the best one, and everyone with laps.
fn practice_shown(snapshot: &Snapshot) -> Value {
    let drivers = lane_drivers(snapshot);
    let mut lanes: Vec<_> = (snapshot.standings.iter())
        .filter(|row| drivers[row.lane].is_some())
        .map(|row| (row.lane, row.laps, row.best_lap_ms, &row.recent_laps_ms))
        .collect();
    lanes.sort();
    let everyone: Vec<_> = (snapshot.practice.standings.iter())
        .filter(|row| row.laps > 0 && row.driver.is_some())
        .map(|row| {
            let driver = row.driver.as_ref().map(|driver| driver.id);
            (driver, row.on_lane, row.laps, row.best_lap_ms, row.lane)
        })
        .collect();
    serde_json::json!([drivers, snapshot.state, lanes, everyone])
}

#[test]
fn a_replay_shows_a_practice_as_it_was() {
    for round in 0..REPLAYS {
        let mut dice = Dice(0x0730_1230 + round * 7_919);
        dice.below(3);
        let mut profile = profile_of(&mut dice);
        profile.start_lights = None;
        // The result does not say by what else they were placed.
        profile.practice.ranking = slotpilot_core::PracticeRanking::BestLap;
        // The replay goes by the race clock.
        profile.rules.pause.race_clock = RaceClockOnPause::Runs;
        let lanes = 2 + dice.below(2) as usize;
        let drivers: Vec<i64> = (1..=1 + dice.below(6) as i64).collect();
        let mut setup = session_of(&profile, lanes, &drivers, SessionKind::Practice);
        setup.command_at(0, Command::Start).unwrap();
        let (mut now, mut seen, mut told) = (0, Vec::new(), Vec::new());
        while told.len() < 80 && !setup.session.is_over() {
            now += 200 + dice.below(2_500);
            let step = step_of(&mut dice, lanes);
            // What the replay leaves out or shows from the start on.
            let left_out = matches!(
                step,
                Step::Do(Command::Restart)
                    | Step::Penalty(..)
                    | Step::Correct(..)
                    | Step::Revoke(_)
                    | Step::RevokeCorrection(_)
            );
            if left_out {
                continue;
            }
            told.push((now, step.clone()));
            let _ = take(&mut setup, now, &step);
            tick_at(&mut setup, now + 50);
            seen.push((now + 50, practice_shown(&setup.session.snapshot())));
        }
        if !setup.session.is_over() {
            setup.command_at(now + 100, Command::End).unwrap();
        }
        let result = results(&mut setup).0.remove(0);
        let replay = replay_of(result, lanes);
        for (at, live) in seen.into_iter().filter(|(at, _)| *at < replay.length_ms()) {
            let replayed = practice_shown(&replay.snapshot(at));
            assert_eq!(
                replayed, live,
                "round {round} at {at}, {:?}\n{told:?}",
                profile.practice
            );
        }
    }
}
