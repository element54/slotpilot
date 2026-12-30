//! Tests of what the session hands to the lap log: whatever is driven and
//! decided, its counted laps are those of the results saved, and no lap is
//! lost or there twice.

use slotpilot_store::lap_log::LapBatch;
use slotpilot_store::{
    CarInput, ControllerChoice, Database, DriverId, DriverInput, TeamInput, db::FILE_NAME,
};

use super::*;
use crate::app::is_replaced;

/// Numbers that look random and are the same at every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % below
    }
}

/// `track_profile("a", lanes)` with a main device that is no simulator.
pub(super) fn real_track(lanes: usize) -> TrackProfile {
    let mut track = track_profile("a", lanes);
    track.devices[0].connection = ControllerChoice::CockpitXpDue {
        port: "/dev/none".into(),
    };
    let device = track.main_device().id;
    for (lane, profile) in track.lanes.iter_mut().enumerate() {
        profile.sensor = Some(slotpilot_store::InputPin {
            device,
            input: lane as u8 + 1,
            active: slotpilot_store::Level::Low,
        });
    }
    // It could not be continued from its journal otherwise.
    let read = TrackProfile::from_json(&track.id, &track.to_json());
    assert_eq!(read.as_ref(), Ok(&track));
    track
}

/// The lap log as the service keeps it, beside a session.
struct Log {
    _folder: tempfile::TempDir,
    db: Database,
    /// The same database, to look into its tables.
    tables: rusqlite::Connection,
    waiting: Vec<LapBatch>,
    journal: Vec<JournalEntry>,
}

impl Log {
    /// An empty log with drivers, cars and a team of the ids the tests
    /// use.
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE_NAME);
        let db = Database::open(&path).unwrap();
        db.atomically(|db| {
            for id in 1..=20 {
                let name = format!("Driver {id}");
                db.create_driver(&DriverInput::named(&name, &format!("D{id:02}")))
                    .unwrap();
            }
            for id in 1..=60 {
                db.create_car(&CarInput {
                    name: format!("Car {id}"),
                    ..CarInput::default()
                })
                .unwrap();
            }
            db.create_team(&TeamInput {
                name: "Team".into(),
                short_name: "TEA".into(),
                spoken_name: None,
                members: vec![DriverId(1), DriverId(11)],
            })
            .unwrap();
            Ok::<_, slotpilot_store::DbError>(())
        })
        .unwrap();
        Self {
            tables: rusqlite::Connection::open(&path).unwrap(),
            _folder: folder,
            db,
            waiting: Vec::new(),
            journal: Vec::new(),
        }
    }

    /// Takes what the session asks for, as a publish does, and answers
    /// whether results changed.
    fn follow(&mut self, setup: &mut Setup) -> bool {
        journal_of(setup, &mut self.journal);
        let changes = setup.session.take_result_changes();
        let batches = setup.session.take_lap_batches();
        self.waiting.retain(|batch| !is_replaced(batch, &changes));
        self.waiting.extend(batches);
        let changed = !changes.is_empty();
        for change in changes {
            match change {
                ResultChange::Save { run, result, laps }
                | ResultChange::SaveIfMissing { run, result, laps } => {
                    let saved = self.db.save_run_result(&run, &result, laps.as_deref());
                    saved.unwrap().laps.unwrap();
                }
                ResultChange::Forget {
                    run,
                    state,
                    unsaved,
                } => {
                    let unsaved = unsaved.as_ref().map(|u| (&*u.result, &*u.laps));
                    self.db
                        .forget_run(&run, state, unsaved)
                        .unwrap()
                        .laps
                        .unwrap();
                }
                ResultChange::ForgetHeat { run, unsaved } => self
                    .db
                    .discard_heat_laps(&run, &unsaved.result, &unsaved.laps)
                    .unwrap(),
                ResultChange::Name { .. } => {}
            }
        }
        changed
    }

    /// Writes the laps waiting, as the service does every few seconds.
    fn write(&mut self) {
        for batch in std::mem::take(&mut self.waiting) {
            self.db.log_laps(&batch).unwrap();
        }
    }

    fn rows<T>(
        &self,
        sql: &str,
        read: impl Fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    ) -> Vec<T> {
        let mut statement = self.tables.prepare_cached(sql).unwrap();
        let rows = statement.query_map([], |row| read(row)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    fn number(&self, sql: &str) -> i64 {
        self.rows(sql, |row| row.get(0))[0]
    }

    /// The counted laps are those of the results, one by one with their
    /// times and drivers.
    #[track_caller]
    fn check(&self, what: &str) {
        let mut expected = Vec::new();
        for saved in self.db.results().unwrap() {
            for entry in &saved.result.entries {
                if saved.result.kind == ResultKind::Meeting {
                    continue;
                }
                if !entry.runs.is_empty() {
                    expected.extend(laps_of_runs(saved.id.0, &saved.result, entry));
                    continue;
                }
                let timed = entry.laps.min(entry.lap_times_s.len());
                for lap in 0..timed {
                    let time = (entry.lap_times_s[lap] * 1_000.0).round() as i64;
                    let driver = entry.lap_driver(lap).map(|driver| driver.id);
                    expected.push((saved.id.0, entry.lane, Some(time), 1, driver));
                }
                if entry.laps > timed {
                    let more = (entry.laps - timed) as i64;
                    let driver = match entry.lap_times_s.len() {
                        0 => entry.driver.as_ref(),
                        driven => entry.lap_driver(driven - 1),
                    };
                    let driver = driver.map(|driver| driver.id);
                    expected.push((saved.id.0, entry.lane, None, more, driver));
                }
            }
        }
        let mut logged = self.rows(
            "SELECT result, lane, time_ms, laps, driver FROM lap_log WHERE state = 'counted'",
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        );
        expected.sort();
        logged.sort();
        assert_eq!(logged, expected, "{what}");
    }
}

/// A row of the lap log: result, lane, time, laps and driver.
type Counted = (i64, Option<usize>, Option<i64>, i64, Option<i64>);

/// The counted laps of `entry` in a qualifying of several runs or a
/// practice whose drivers changed, whose laps count run by run.
fn laps_of_runs(
    id: i64,
    result: &RaceResult,
    entry: &slotpilot_store::ResultEntry,
) -> Vec<Counted> {
    let driver = entry.driver.as_ref().map(|driver| driver.id);
    let mut rows = Vec::new();
    let mut before = 0;
    for run in &entry.runs {
        let by_hand: i64 = result
            .corrections
            .iter()
            .filter(|c| !c.revoked && c.run == Some(run.run))
            .filter(|c| c.driver.as_ref().map(|driver| driver.id) == driver)
            .map(|c| match c.correction {
                ResultCorrectionKind::AdjustLaps { laps } => laps,
                _ => 0,
            })
            .sum();
        let laps = (run.laps as i64 + by_hand).max(0);
        for time in entry.lap_times_s[before..before + run.laps]
            .iter()
            .take(laps as usize)
        {
            let time = (time * 1_000.0).round() as i64;
            rows.push((id, Some(run.lane), Some(time), 1, driver));
        }
        if laps > run.laps as i64 {
            rows.push((id, Some(run.lane), None, laps - run.laps as i64, driver));
        }
        before += run.laps;
    }
    let counted: i64 = rows.iter().map(|row| row.3).sum();
    assert_eq!(counted, entry.laps as i64);
    rows
}

/// The session may refuse what does not fit just now.
fn ignored(_: Result<(), SessionError>) {}

/// What the random runs are of.
const KINDS: [&str; 10] = [
    "practice",
    "practice in turns",
    "qualifying",
    "groups",
    "every lane",
    "one at a time",
    "race",
    "teams",
    "mini",
    "heats",
];

fn setup_of(kind: &str) -> Setup {
    let mut profile = race_profile("r", RaceMode::Laps(6));
    if kind == "one at a time" {
        profile.qualifying = QualifyingSettings {
            length: QualifyingLength::Laps(3),
            style: QualifyingStyle::OneAtATime { lane: 1 },
        };
    }
    if kind == "groups" || kind == "every lane" {
        profile.qualifying = QualifyingSettings {
            length: QualifyingLength::Laps(3),
            style: match kind {
                "groups" => QualifyingStyle::Simultaneous,
                _ => QualifyingStyle::EveryLane,
            },
        };
    }
    if kind == "heats" {
        profile.meeting = Some(rotation());
    }
    let mut setup = Setup::with(vec![real_track(3)], vec![profile]);
    let session = &mut setup.session;
    // Passes would be false starts in its countdown.
    session.mini_profile.start_lights = None;
    match kind {
        "heats" => {
            session
                .set_entrants((1..=4).map(entrant).collect())
                .unwrap();
        }
        "groups" | "every lane" => {
            let drivers = if kind == "groups" { 5 } else { 3 };
            session
                .set_entrants((1..=drivers).map(entrant).collect())
                .unwrap();
        }
        "practice in turns" => {
            session
                .set_entrants((1..=5).map(entrant).collect())
                .unwrap();
        }
        "teams" => session.set_lane_entries(vec![team(0), driver(1), team(2)]),
        _ => session.set_lane_entries(vec![driver(0), driver(1), driver(2)]),
    }
    session
        .select_kind(match kind {
            "practice" | "practice in turns" => SessionKind::Practice,
            "qualifying" | "groups" | "every lane" | "one at a time" => SessionKind::Qualifying,
            "mini" => SessionKind::Mini,
            _ => SessionKind::Race,
        })
        .unwrap();
    setup
}

/// How many passes the race events of heat `heat` (of the run, if it has
/// none) say counted a lap.
fn passes_counted(session: &Session, heat: Option<usize>) -> i64 {
    let events = session.log.events(heat);
    let counted = events.iter().filter(|event| {
        matches!(
            event.pass,
            Some(PassStatus::Lap | PassStatus::Finished | PassStatus::Penalty)
        )
    });
    counted.count() as i64
}

#[test]
fn the_counted_laps_are_those_of_the_results_whatever_happens_in_a_run() {
    let mut dice = Dice(0x5107_0002);
    let mut seen = std::collections::BTreeSet::new();
    for round in 0..100 {
        let kind = KINDS[round % KINDS.len()];
        let mut log = Log::new();
        let mut setup = setup_of(kind);
        let (mut now, mut counted) = (1_000, 0);
        for step in 0..120 {
            now += 100 + dice.below(1_500);
            let lane = dice.below(3) as usize;
            tick_at(&mut setup, now);
            let what = format!("{kind}, round {round}, step {step}");
            if setup.session.heat.is_none() {
                ignored(setup.session.command(Command::Start));
            }
            let heat = setup.session.heat_logged();
            // A qualifying has one log for all its runs.
            let logged = heat.filter(|_| kind == "heats");
            if kind == "practice in turns" && dice.below(8) == 0 {
                let driver = 1 + dice.below(6) as i64;
                let to = [None, Some(lane)][dice.below(4).min(1) as usize];
                ignored(setup.session.place_entrant(driver, to));
            }
            match dice.below(60) {
                0 => ignored(setup.session.command(Command::Pause)),
                1..=4 => ignored(setup.session.command(Command::Resume)),
                5..=7 => ignored(setup.session.command(Command::Start)),
                8 => ignored(setup.session.command(Command::EndRun)),
                9 => ignored(setup.session.command(Command::DiscardHeat)),
                10 if dice.below(3) == 0 => ignored(setup.session.command(Command::Discard)),
                11 if dice.below(3) == 0 => ignored(setup.session.command(Command::Restart)),
                12 if dice.below(3) == 0 => ignored(setup.session.command(Command::End)),
                13 | 14 => ignored(setup.session.command(Command::BackToSetup)),
                15 | 16 => {
                    let lap = 1 + dice.below(4) as usize;
                    let correction = match dice.below(4) {
                        0 => CorrectionDto::SplitLap { lap },
                        1 => CorrectionDto::RemoveLap { lap },
                        2 => CorrectionDto::SetLapTime {
                            lap,
                            time_ms: 1_600 + dice.below(500),
                        },
                        _ => CorrectionDto::AdjustLaps {
                            laps: dice.below(5) as i64 - 2,
                        },
                    };
                    ignored(setup.session.correct(lane, heat, correction));
                }
                17 => {
                    let penalty = match dice.below(3) {
                        0 => PenaltyDto::Laps { laps: 1 },
                        1 => PenaltyDto::Time { time_ms: 5_000 },
                        _ => PenaltyDto::Disqualified {},
                    };
                    ignored(setup.session.give_penalty(lane, heat, penalty, None));
                }
                18 | 19 => {
                    let driver = [lane as i64 + 1, lane as i64 + 11][dice.below(2) as usize];
                    ignored(setup.session.change_driver(lane, driver));
                }
                20 => {
                    // The service crashes; what was not written is gone.
                    log.waiting.clear();
                    setup = setup_of(kind);
                    setup.at(now);
                    let clock = log.journal.last().map(|_| now);
                    setup
                        .session
                        .offer_recovery(std::mem::take(&mut log.journal), clock);
                    log.follow(&mut setup);
                    log.check(&what);
                    let run = setup.session.interrupted_run().map(str::to_owned);
                    log.db.discard_unfinished_laps(run.as_deref()).unwrap();
                    if run.is_some() && dice.below(4) == 0 {
                        setup.session.discard_recovery().unwrap();
                    } else if run.is_some() {
                        let journal = setup.session.recovery.as_ref().unwrap().entries.clone();
                        setup.session.recover().unwrap();
                        log.journal = journal;
                        ignored(setup.session.command(Command::Resume));
                    }
                }
                _ => {
                    let before = passes_counted(&setup.session, logged);
                    setup.pass(lane, now);
                    counted += passes_counted(&setup.session, logged) - before;
                }
            }
            if log.follow(&mut setup) {
                log.check(&what);
            }
            if dice.below(4) == 0 {
                log.write();
                // Every lap driven is there once, whatever became of it.
                let laps = log.number("SELECT count(driven) FROM laps")
                    + log.number("SELECT count(driven) FROM lap_passes");
                assert_eq!(laps, counted, "{what}");
            }
        }
        assert!(counted > 0, "{kind}");
        seen.extend(log.rows("SELECT DISTINCT state FROM lap_log", |row| {
            row.get::<_, String>(0)
        }));
        seen.extend(log.rows("SELECT DISTINCT reason FROM lap_passes", |row| {
            row.get::<_, String>(0)
        }));
    }
    // It came across all of this.
    for what in [
        "under_way",
        "counted",
        "deducted",
        "discarded",
        "restarted",
        "removed",
        "too_soon",
        "paused",
        "after_finish",
        "disqualified",
    ] {
        assert!(seen.contains(what), "never {what}: {seen:?}");
    }
}

#[test]
fn a_lap_is_noted_with_all_the_session_knows_at_once() {
    let mut setup = Setup::with(
        vec![real_track(2)],
        vec![race_profile("r", RaceMode::Laps(3))],
    );
    setup.session.wall_clock = || "2026-12-24T18:00:00Z".into();
    setup.session.set_lane_entries(vec![team(0), driver(1)]);
    setup.command_at(1_000, Command::Start).unwrap();
    setup.pass(1, 5_100);
    setup.at(5_200);
    setup.session.change_driver(0, 11).unwrap();
    setup.pass(0, 6_000);
    setup.pass(0, 6_300);
    let batches = setup.session.take_lap_batches();
    assert_eq!(batches.len(), 1);
    let batch = &batches[0];
    let started = slotpilot_store::lap_log::utc_millis("2026-12-24T18:00:00Z").unwrap();
    assert!(batch.first);
    assert_eq!(batch.head.started_ms, Some(started));
    assert_eq!(batch.head.kind, "race");
    assert_eq!(batch.notes.lane_lengths_mm, [Some(12_350), None]);
    let stint = batch.notes.stints.iter().find(|s| s.entry == 1).unwrap();
    assert_eq!(
        (stint.lane, stint.driver, stint.team),
        (Some(1), Some(1), Some(1))
    );
    let main = setup.session.track().main_device().id.to_string();
    let lap = slotpilot_store::lap_log::DrivenLap {
        off_pace: false,
        number: 1,
        time_ms: Some(5_000),
        clock_ms: Some(5_000),
        ended_ms: Some(started + 5_000),
        place: Some(2),
        device: Some(main.clone()),
        penalised: false,
        driver: Some(11),
    };
    assert_eq!(stint.laps, [lap]);
    let pass = &batch.notes.passes[..];
    assert!(matches!(pass, [pass] if pass.entry == Some(1)
        && pass.gap_ms == Some(300)
        && pass.device.as_deref() == Some(&*main)
        && pass.reason.name() == "too_soon"));
    // Only what is new the next time.
    setup.pass(1, 8_100);
    let batches = setup.session.take_lap_batches();
    assert!(!batches[0].first);
    assert_eq!(batches[0].notes.stints[0].laps[0].number, 2);
    assert!(setup.session.take_lap_batches().is_empty());
}

#[test]
fn a_run_on_the_simulator_leaves_no_laps() {
    let mut setup = Setup::new(RaceMode::Laps(1));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 2_000);
    setup.pass(0, 5_000);
    assert!(setup.session.take_lap_batches().is_empty());
    setup.command_at(6_000, Command::Pause).unwrap();
    setup.command_at(6_000, Command::End).unwrap();
    let changes = setup.session.take_result_changes();
    assert!(matches!(
        changes[..],
        [ResultChange::Save { laps: None, .. }]
    ));
    let mut setup = Setup::new(RaceMode::Laps(1));
    setup.command_at(0, Command::Start).unwrap();
    setup.pass(0, 2_000);
    setup.command_at(6_000, Command::Discard).unwrap();
    let changes = setup.session.take_result_changes();
    assert!(matches!(
        changes[..],
        [ResultChange::Forget { unsaved: None, .. }]
    ));
}

#[test]
fn laps_after_a_crash_ended_at_the_time_of_day_they_did() {
    let setup = || {
        Setup::with(
            vec![real_track(2)],
            vec![race_profile("r", RaceMode::Laps(9))],
        )
    };
    let utc = |text| slotpilot_store::lap_log::utc_millis(text).unwrap();
    let (mut before, mut journal) = (setup(), Vec::new());
    before.session.wall_clock = || "2026-12-24T18:00:00Z".into();
    before.command_at(1_000, Command::Start).unwrap();
    before.pass(0, 6_000);
    journal_of(&mut before, &mut journal);
    // An hour later, on a controller whose clock began again.
    let mut after = setup();
    after.session.wall_clock = || "2026-12-24T19:00:00Z".into();
    after.at(100);
    after.session.offer_recovery(journal, Some(6_000));
    after.session.recover().unwrap();
    after.command_at(200, Command::Resume).unwrap();
    after.pass(0, 5_200);
    let batches = after.session.take_lap_batches();
    assert_eq!(batches.len(), 1);
    assert!(batches[0].first, "it replaces what was written before");
    let ended: Vec<_> = batches[0].notes.stints[0]
        .laps
        .iter()
        .map(|lap| lap.ended_ms.unwrap())
        .collect();
    // The clocks are matched again as the run is recovered, at 0.1 s.
    let again = utc("2026-12-24T19:00:05Z") + 100;
    assert_eq!(ended, [utc("2026-12-24T18:00:05Z"), again]);
}
