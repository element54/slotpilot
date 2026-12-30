use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, Instant};

use super::distance::compared;
use super::*;
use crate::activity::ActivityQuery;
use crate::activity::tests::{LANES, Track, driver, entry, meeting, race, run};
use crate::calendar::tests::{at, berlin, day};
use crate::calendar::{Period, utc_text};
use crate::results::{RaceResult, ResultEntry, ResultKind, ResultTeam};
use crate::statistics::{StatisticsFilter, driver_statistics, duel};

pub(super) const NOON: &str = "2026-12-24T12:00:00Z";
pub(super) const HOUR: i64 = 3_600;
pub(super) const DAY: i64 = 24 * HOUR;

/// A track with races on it, looked at on a day.
pub(super) struct Club {
    pub track: Track,
    pub scale: Option<u32>,
    pub now: i64,
    runs: std::cell::Cell<usize>,
}

impl Club {
    pub fn new() -> Self {
        Self {
            track: Track::new(),
            scale: None,
            now: at(NOON),
            runs: 0.into(),
        }
    }

    pub fn save(&self, result: &RaceResult) {
        self.runs.set(self.runs.get() + 1);
        let name = format!("run-{}", self.runs.get());
        self.track.save(&name, result);
    }

    pub fn saved(&self) -> usize {
        self.runs.get()
    }

    /// `count` races, `apart` seconds apart from `from` on, of `entries`.
    pub fn races(&self, from: &str, count: i64, apart: i64, entries: &[ResultEntry]) {
        for index in 0..count {
            let started = utc_text(at(from) + index * apart);
            self.save(&run(ResultKind::Race, &started, entries.to_vec()));
        }
    }

    pub fn with<T>(&self, work: impl FnOnce(&FactSource) -> T) -> T {
        let time = berlin();
        work(&FactSource {
            activity: &self.track.source(),
            lengths: &self.track.lengths,
            scale: self.scale,
            now: self.now,
            time: &time,
            laps_in_minute: &|at| self.track.db.laps_in_minute(at).unwrap(),
        })
    }

    /// Every fact of `kind`, not only those of the day.
    pub fn of(&self, kind: &str) -> Vec<FunFact> {
        let (_, find) = KINDS.iter().find(|(name, _)| *name == kind).unwrap();
        self.with(|source| {
            let facts = find(&Known::new(source)).into_iter();
            facts.map(|(_, fact)| fact).collect()
        })
    }

    pub fn on(&mut self, now: &str) -> &Self {
        self.now = at(now);
        self
    }
}

/// `who` on `place` and its lane, with `laps` of `time` seconds.
pub(super) fn timed(place: usize, who: i64, laps: usize, time: f64) -> ResultEntry {
    ResultEntry {
        lap_times_s: vec![time; laps],
        time_s: Some(time * laps as f64),
        ..entry(place, who, laps)
    }
}

pub(super) fn on_lane(lane: usize, entry: ResultEntry) -> ResultEntry {
    ResultEntry {
        lane: Some(lane),
        ..entry
    }
}

pub(super) fn nobody(entry: ResultEntry) -> ResultEntry {
    ResultEntry {
        driver: None,
        ..entry
    }
}

pub(super) fn called(id: i64, name: &str) -> ResultDriver {
    ResultDriver {
        name: name.to_owned(),
        ..driver(id)
    }
}

/// `drivers` as a team.
pub(super) fn team(name: &str, entry: ResultEntry, drivers: &[i64]) -> ResultEntry {
    ResultEntry {
        team: Some(ResultTeam {
            id: None,
            name: name.to_owned(),
            short_name: "TEA".to_owned(),
        }),
        drivers: drivers.iter().map(|&id| driver(id)).collect(),
        ..entry
    }
}

#[test]
fn a_way_is_compared_with_what_fits_into_it() {
    let places = |metres: u64| -> Vec<(ComparisonPlace, f64)> {
        let all = (0..8).filter_map(|chance| compared(metres, chance));
        let mut places = Vec::new();
        for comparison in all {
            let found = (comparison.place, comparison.times);
            if !places.contains(&found) {
                places.push(found);
            }
        }
        places
    };
    assert_eq!(places(3_336), []);
    assert_eq!(places(3_337), [(ComparisonPlace::Monaco, 1.0)]);
    // 84,390 m: 25.29 laps of Monaco, 6.19 of Le Mans, 4.05 of the
    // Nordschleife, 2.0 marathons and 1.67 tunnels.
    assert_eq!(
        places(84_390),
        [
            (ComparisonPlace::Monaco, 25.0),
            (ComparisonPlace::LeMans, 6.2),
            (ComparisonPlace::Nordschleife, 4.1),
            (ComparisonPlace::Marathon, 2.0),
            (ComparisonPlace::ChannelTunnel, 1.7),
        ]
    );
    // 60,000 km: 15.2 times Route 66, 1.5 around the Earth.
    assert_eq!(
        places(60_000_000),
        [
            (ComparisonPlace::Route66, 15.0),
            (ComparisonPlace::Earth, 1.5)
        ]
    );
}

#[test]
fn the_way_counts_as_driven_with_that_at_the_size_of_the_original_beside_it() {
    let mut club = Club::new();
    // 10 races of 50 laps on lanes of 10 and 12 m: 11 km, all last year.
    let entries = [timed(1, 1, 50, 6.0), timed(2, 2, 50, 6.0)];
    club.races("2025-03-01T18:00:00Z", 9, DAY, &entries);
    assert_eq!(club.of("distance"), [], "900 laps are too few");
    club.races("2025-04-01T18:00:00Z", 1, DAY, &entries);
    club.scale = Some(32);
    let [
        FunFact::Distance {
            driver: None,
            year: None,
            metres: 11_000,
            approximate: false,
            comparison,
            scaled: Some(scaled),
        },
        FunFact::Distance {
            driver: Some(anna),
            metres: 5_000,
            ..
        },
        FunFact::Distance {
            driver: Some(ben),
            metres: 6_000,
            ..
        },
    ] = &club.of("distance")[..]
    else {
        panic!("{:?}", club.of("distance"));
    };
    assert_eq!((anna.name.as_str(), ben.name.as_str()), ("Anna", "Ben"));
    assert_eq!(
        (comparison.place, comparison.times),
        (ComparisonPlace::Monaco, 3.3)
    );
    assert_eq!((scaled.scale, scaled.metres), (32, 352_000));
    club.scale = None;
    for fact in club.of("distance") {
        assert!(matches!(fact, FunFact::Distance { scaled: None, .. }));
    }

    // This year apart from the years before; lane 4 was never measured, so
    // its laps take the mean of 12 m.
    club.races(
        "2026-03-01T18:00:00Z",
        20,
        DAY,
        &[on_lane(4, timed(1, 3, 50, 6.0))],
    );
    let facts = club.of("distance");
    let of_track = |year: Option<i64>| {
        facts.iter().find_map(|fact| match fact {
            FunFact::Distance {
                driver: None,
                year: of,
                metres,
                approximate,
                ..
            } if *of == year => Some((*metres, *approximate)),
            _ => None,
        })
    };
    assert_eq!(of_track(None), Some((23_000, true)));
    assert_eq!(of_track(Some(2026)), Some((12_000, true)));

    // Without any length there is no way.
    let unmeasured = Club::new();
    let lengths = [None; 4];
    let result = run(
        ResultKind::Race,
        "2026-03-01T18:00:00Z",
        vec![timed(1, 1, 2_000, 6.0)],
    );
    unmeasured.track.save_on("long", &result, &lengths);
    let unmeasured = Club {
        track: Track {
            lengths: LaneLengths::default(),
            ..unmeasured.track
        },
        ..Club::new()
    };
    assert_eq!(unmeasured.of("distance"), []);
}

#[test]
fn one_scale_is_known_only_if_all_have_the_same() {
    assert_eq!(one_scale([]), None);
    assert_eq!(one_scale([None, None]), None);
    assert_eq!(one_scale([None, Some(32), Some(32)]), Some(32));
    assert_eq!(one_scale([Some(32), None, Some(24)]), None);
}

/// Of the milestones: whose, of what, which, when and how many are left.
fn milestones(facts: &[FunFact]) -> Vec<(String, MilestoneOf, u64, Option<String>, u64)> {
    let facts = facts.iter().map(|fact| match fact {
        FunFact::Milestone {
            of,
            driver,
            number,
            day,
            remaining,
        } => {
            let who = driver.as_ref().map_or("track", |driver| &driver.name);
            let day = day.map(|day| day.to_string());
            (who.to_owned(), *of, *number, day, *remaining)
        }
        other => panic!("{other:?}"),
    });
    facts.collect()
}

#[test]
fn round_numbers_are_told_when_just_reached_or_soon_to_come() {
    let mut club = Club::new();
    let entries = [timed(1, 1, 43, 6.0), timed(2, 2, 10, 6.0)];
    // One a day from the first of December on.
    club.races("2026-12-01T18:00:00Z", 21, DAY, &entries);
    club.now = at("2026-12-21T20:00:00Z");
    // Of 25 races four are left; Anna has 21 * 43 = 903 laps, and only 980
    // are close to 1,000. The first ten were wins too.
    let on = |day: &str| Some(day.to_owned());
    let anna = || "Anna".to_owned();
    let tenth = (anna(), MilestoneOf::Wins, 10, on("2026-12-10"), 0);
    assert_eq!(milestones(&club.of("milestone")), vec![tenth.clone()]);
    club.races("2026-12-22T18:00:00Z", 1, DAY, &entries);
    club.now = at("2026-12-22T20:00:00Z");
    let soon: Vec<_> = milestones(&club.of("milestone"));
    assert_eq!(
        soon,
        [
            (anna(), MilestoneOf::Races, 25, None, 3),
            (anna(), MilestoneOf::Wins, 25, None, 3),
            tenth,
            ("Ben".to_owned(), MilestoneOf::Races, 25, None, 3),
            ("track".to_owned(), MilestoneOf::Races, 25, None, 3),
        ]
    );
    club.races("2026-12-23T18:00:00Z", 3, DAY, &entries);
    club.now = at("2026-12-26T20:00:00Z");
    // 25 * 43 = 1,075 laps; the 1,000th came with the 24th race, 1,032.
    assert_eq!(
        milestones(&club.of("milestone")),
        [
            (anna(), MilestoneOf::Laps, 1_000, on("2026-12-24"), 0),
            (anna(), MilestoneOf::Races, 25, on("2026-12-25"), 0),
            (anna(), MilestoneOf::Wins, 25, on("2026-12-25"), 0),
            (
                "Ben".to_owned(),
                MilestoneOf::Races,
                25,
                on("2026-12-25"),
                0
            ),
            (
                "track".to_owned(),
                MilestoneOf::Races,
                25,
                on("2026-12-25"),
                0
            ),
        ]
    );
    // Old news after a month, and nothing comes soon if nobody drives.
    assert_eq!(
        milestones(&club.on("2027-01-26T12:00:00Z").of("milestone")),
        []
    );
    club.races("2026-12-26T18:00:00Z", 23, DAY, &entries);
    club.now = at("2027-01-18T12:00:00Z");
    let soon = milestones(&club.of("milestone"));
    assert!(
        soon.contains(&(anna(), MilestoneOf::Races, 50, None, 2)),
        "{soon:?}"
    );
    assert_eq!(
        milestones(&club.on("2027-04-18T12:00:00Z").of("milestone")),
        []
    );
}

#[test]
fn round_numbers_go_on_in_steps() {
    use milestones::last_round;
    let laps = |count| last_round(MilestoneOf::Laps, count);
    assert_eq!(laps(999), None);
    assert_eq!(laps(1_000), Some(1_000));
    assert_eq!(laps(99_999), Some(75_000));
    assert_eq!(laps(149_999), Some(100_000));
    assert_eq!(laps(150_000), Some(150_000));
    assert_eq!(laps(1_049_999), Some(1_000_000));
    assert_eq!(last_round(MilestoneOf::Wins, 9), None);
    assert_eq!(last_round(MilestoneOf::Races, 760), Some(750));
}

#[test]
fn a_race_day_has_its_anniversary_by_the_calendar_there() {
    let mut club = Club::new();
    // 24 December there already, though 23:30 the day before in UTC.
    club.save(&race("2021-12-23T23:30:00Z", &[1, 2]));
    club.save(&race("2021-12-24T18:00:00Z", &[1, 2, 3]));
    club.save(&race("2021-12-24T19:00:00Z", &[2, 1]));
    club.save(&race("2023-12-24T19:00:00Z", &[2, 1]));
    club.save(&race("2023-12-24T20:00:00Z", &[1, 2]));
    // Alone, on another day, and today.
    club.save(&race("2022-12-24T19:00:00Z", &[1]));
    club.save(&race("2023-12-25T19:00:00Z", &[1, 2]));
    club.save(&race("2026-12-24T11:00:00Z", &[1, 2]));
    let first = FunFact::OnThisDay {
        day: day("2021-12-24"),
        years: 5,
        races: 3,
        laps: 70,
        winner: Some(driver(1)),
        wins: 2,
        first: true,
    };
    // One win each.
    let later = FunFact::OnThisDay {
        day: day("2023-12-24"),
        years: 3,
        races: 2,
        laps: 40,
        winner: None,
        wins: 0,
        first: false,
    };
    assert_eq!(club.of("on_this_day"), [first, later]);
    assert_eq!(club.on("2026-12-23T12:00:00Z").of("on_this_day"), []);
}

#[test]
fn nobody_won_most_on_a_day_of_which_another_winner_is_not_known() {
    let club = Club::new();
    club.save(&race("2023-12-24T18:00:00Z", &[1, 2]));
    let unknown = vec![nobody(entry(1, 2, 5)), entry(2, 1, 5)];
    club.save(&run(ResultKind::Race, "2023-12-24T19:00:00Z", unknown));
    let winner = |club: &Club| match &club.of("on_this_day")[..] {
        [FunFact::OnThisDay { winner, .. }] => winner.as_ref().map(|driver| driver.id),
        other => panic!("{other:?}"),
    };
    assert_eq!(winner(&club), None);
    club.save(&race("2023-12-24T20:00:00Z", &[1, 2]));
    assert_eq!(winner(&club), Some(1));
}

#[test]
fn a_leap_day_has_its_anniversary_on_leap_days_only() {
    let mut club = Club::new();
    club.save(&race("2024-02-29T18:00:00Z", &[1, 2]));
    for not in [
        "2025-02-28T12:00:00Z",
        "2025-03-01T12:00:00Z",
        "2028-02-28T12:00:00Z",
    ] {
        assert_eq!(club.on(not).of("on_this_day"), [], "{not}");
    }
    let facts = club.on("2028-02-29T12:00:00Z").of("on_this_day");
    assert!(
        matches!(facts[..], [FunFact::OnThisDay { years: 4, .. }]),
        "{facts:?}"
    );
}

#[test]
fn a_driver_has_the_anniversary_of_the_first_race() {
    let club = Club::new();
    club.save(&race("2024-12-24T18:00:00Z", &[1, 2]));
    club.races(
        "2025-01-01T18:00:00Z",
        8,
        DAY,
        &[entry(1, 1, 5), entry(2, 2, 5)],
    );
    assert_eq!(club.of("first_race"), [], "nine races are too few");
    club.races("2025-02-01T18:00:00Z", 1, DAY, &[entry(1, 1, 5)]);
    assert_eq!(
        club.of("first_race"),
        [FunFact::FirstRace {
            driver: driver(1),
            day: day("2024-12-24"),
            years: 2,
            races: 10
        }]
    );
}

#[test]
fn the_busiest_day_needs_days_to_choose_from_and_real_laps() {
    let club = Club::new();
    club.races("2026-03-01T18:00:00Z", 19, DAY, &[timed(1, 1, 30, 6.0)]);
    // Midnight there comes at 22:00 in UTC on the day the clocks change.
    club.races("2026-03-29T19:00:00Z", 1, DAY, &[timed(1, 1, 501, 6.0)]);
    assert_eq!(
        club.of("busiest_day"),
        [FunFact::BusiestDay {
            day: day("2026-03-29"),
            laps: 501
        }]
    );
    // More laps on another day, a tenth of them a sensor that bounced.
    let mut bounced = timed(1, 1, 600, 6.0);
    bounced.lap_times_s[..60].fill(0.5);
    club.races("2026-05-01T12:00:00Z", 1, DAY, &[bounced]);
    assert_eq!(club.of("busiest_day"), []);

    let few = Club::new();
    few.races("2026-03-01T18:00:00Z", 19, DAY, &[timed(1, 1, 600, 6.0)]);
    assert_eq!(few.of("busiest_day"), []);
}

#[test]
fn the_most_starters_are_those_of_the_activity() {
    let club = Club::new();
    club.races(
        "2026-03-01T18:00:00Z",
        18,
        DAY,
        &[entry(1, 1, 5), entry(2, 2, 5)],
    );
    club.save(&race("2026-04-01T18:00:00Z", &[1, 2, 3, 4, 5]));
    assert_eq!(club.of("most_starters"), []);
    // A team is one starter; the first of equals counts.
    let entries = (1..=5).map(|place| team("Aces", entry(place, place as i64, 5), &[1, 2]));
    let entries: Vec<_> = entries.collect();
    club.races("2026-04-02T18:00:00Z", 1, DAY, &entries);
    assert_eq!(
        club.of("most_starters"),
        [FunFact::MostStarters {
            day: day("2026-04-01"),
            starters: 5
        }]
    );
}

#[test]
fn a_streak_is_told_of_the_one_who_alone_has_it() {
    let club = Club::new();
    let duel = |won: i64, other: i64| [entry(1, won, 5), entry(2, other, 5)];
    club.races("2026-03-01T18:00:00Z", 2, DAY, &duel(1, 2));
    assert_eq!(club.of("winning_streak"), [], "two are too few");
    club.races("2026-03-03T18:00:00Z", 1, DAY, &duel(1, 2));
    let fact = FunFact::WinningStreak {
        driver: driver(1),
        wins: 3,
        first: day("2026-03-01"),
        last: day("2026-03-03"),
        running: true,
    };
    assert_eq!(club.of("winning_streak"), [fact]);
    club.races("2026-03-04T18:00:00Z", 3, DAY, &duel(2, 1));
    assert_eq!(club.of("winning_streak"), [], "two share it");
}

#[test]
fn whoever_goes_by_a_stand_in_is_never_named() {
    let club = Club::new();
    let guest = ResultEntry {
        driver: Some(called(9, "Gast 2")),
        ..timed(1, 9, 60, 6.0)
    };
    let unknown = nobody(timed(3, 1, 60, 6.0));
    let entries = [guest, timed(2, 2, 50, 6.0), unknown];
    club.races("2024-12-24T18:00:00Z", 60, 7 * DAY, &entries);
    club.with(|source| {
        for (kind, find) in KINDS {
            for (about, fact) in find(&Known::new(source)) {
                let told = serde_json::to_string(&fact).unwrap();
                assert!(!told.contains("Gast"), "{kind}/{about}: {told}");
            }
        }
    });
    // Guest 2 won them all, but the others may be told of.
    assert_eq!(club.of("winning_streak"), []);
    assert_eq!(club.of("nemesis"), []);
    assert_eq!(club.of("most_laps_in_a_day"), []);
    let facts = club.of("on_this_day");
    assert!(
        matches!(facts[..], [FunFact::OnThisDay { winner: None, .. }]),
        "{facts:?}"
    );
}

#[test]
fn the_most_laps_in_a_day_are_those_of_one_driver() {
    let club = Club::new();
    club.races("2026-03-01T18:00:00Z", 18, DAY, &[entry(1, 1, 5)]);
    club.races("2026-04-01T17:00:00Z", 2, HOUR, &[entry(1, 2, 100)]);
    assert_eq!(club.of("most_laps_in_a_day"), [], "19 days");
    club.races("2026-04-02T17:00:00Z", 1, HOUR, &[entry(1, 3, 199)]);
    assert_eq!(
        club.of("most_laps_in_a_day"),
        [FunFact::MostLapsInADay {
            driver: driver(2),
            day: day("2026-04-01"),
            laps: 200
        }]
    );
    club.races("2026-04-03T17:00:00Z", 1, HOUR, &[entry(1, 3, 200)]);
    assert_eq!(club.of("most_laps_in_a_day"), []);
}

#[test]
fn a_photo_finish_names_both_or_nobody() {
    let finish = |first: ResultEntry, second: ResultEntry, gap: f64| {
        let time_s = first.time_s.map(|time| time + gap);
        [first, ResultEntry { time_s, ..second }]
    };
    let club = Club::new();
    let apart = finish(entry(1, 1, 10), entry(2, 2, 10), 5.0);
    club.races("2026-03-01T18:00:00Z", 18, DAY, &apart);
    let close = finish(entry(1, 3, 10), entry(2, 1, 10), 0.012);
    club.races("2026-04-01T18:00:00Z", 1, DAY, &close);
    assert_eq!(club.of("photo_finish"), [], "19 races");
    club.races("2026-04-02T18:00:00Z", 1, DAY, &apart);
    let starter = |id| Starter {
        driver: Some(driver(id)),
        team: None,
    };
    assert_eq!(
        club.of("photo_finish"),
        [FunFact::PhotoFinish {
            day: day("2026-04-01"),
            gap_s: 0.012,
            laps: 10,
            first: Some(starter(3)),
            second: Some(starter(1)),
        }]
    );
    // Closer, of a team and somebody unknown.
    let aces = team("Aces", entry(1, 1, 10), &[1, 2]);
    club.races(
        "2026-04-03T18:00:00Z",
        1,
        DAY,
        &finish(aces.clone(), nobody(entry(2, 1, 10)), 0.01),
    );
    let facts = club.of("photo_finish");
    let [
        FunFact::PhotoFinish {
            first: None,
            second: None,
            gap_s: 0.01,
            ..
        },
    ] = facts[..]
    else {
        panic!("{facts:?}");
    };
    club.races(
        "2026-04-04T18:00:00Z",
        1,
        DAY,
        &finish(aces, entry(2, 3, 10), 0.005),
    );
    let facts = club.of("photo_finish");
    let [
        FunFact::PhotoFinish {
            first: Some(first), ..
        },
    ] = &facts[..]
    else {
        panic!("{facts:?}");
    };
    assert_eq!(
        (&first.driver, first.team.as_deref()),
        (&None, Some("Aces"))
    );
    // At the very same time: perhaps a time copied.
    club.races(
        "2026-04-05T18:00:00Z",
        1,
        DAY,
        &finish(entry(1, 1, 10), entry(2, 3, 10), 0.0),
    );
    assert_eq!(club.of("photo_finish"), []);
}

#[test]
fn rivals_met_often_and_were_ahead_about_as_often() {
    let club = Club::new();
    let duel = |won: i64, other: i64| [entry(1, won, 5), entry(2, other, 5)];
    // 6 to 4, the last race exactly a year after the first.
    club.races("2025-03-01T18:00:00Z", 5, DAY, &duel(2, 1));
    club.races("2025-05-01T18:00:00Z", 4, DAY, &duel(1, 2));
    assert_eq!(club.of("rivals"), [], "nine races");
    club.races("2026-03-01T18:00:00Z", 1, DAY, &duel(2, 1));
    assert_eq!(
        club.of("rivals"),
        [FunFact::Rivals {
            first: driver(2),
            second: driver(1),
            races: 10,
            first_ahead: 6,
            second_ahead: 4,
            since: day("2025-03-01"),
        }]
    );
    // As the statistics compare them.
    let usual = club.track.db.usual_laps();
    let facts = crate::statistics::run_facts(
        &club.track.db.results().unwrap(),
        50,
        &usual,
        &crate::OwnTracks::default(),
    );
    let compared = duel_of(&facts, 2, 1);
    assert_eq!(compared, (10, 6, 4));
    // 7 to 4 is no even match any more.
    club.races("2026-03-02T18:00:00Z", 1, DAY, &duel(2, 1));
    assert_eq!(club.of("rivals"), []);
}

fn duel_of(facts: &[crate::statistics::RunFacts], a: i64, b: i64) -> (usize, usize, usize) {
    let duel = duel(facts, &StatisticsFilter::default(), a, b);
    (duel.races, duel.first_ahead, duel.second_ahead)
}

#[test]
fn a_nemesis_is_told_only_of_somebody_who_wins_too() {
    let club = Club::new();
    let duel = |won: i64, other: i64| [entry(1, won, 5), entry(2, other, 5)];
    club.races("2026-03-01T18:00:00Z", 10, DAY, &duel(1, 2));
    club.races("2026-04-01T18:00:00Z", 2, DAY, &duel(2, 1));
    assert_eq!(club.of("nemesis"), [], "Ben has won two races only");
    // Three with one against others; Dora beats nobody ever.
    club.races("2026-05-01T18:00:00Z", 1, DAY, &duel(2, 4));
    club.races("2026-06-01T18:00:00Z", 15, DAY, &duel(3, 4));
    assert_eq!(
        club.of("nemesis"),
        [FunFact::Nemesis {
            winner: driver(1),
            other: driver(2),
            races: 12,
            winner_ahead: 10,
            other_wins: 3,
        }]
    );
}

/// In a qualifying each lap counts for the lane it was driven on, not for
/// that of the best lap.
#[test]
fn a_qualifying_on_every_lane_favours_none() {
    let club = Club::new();
    let mut everywhere = on_lane(3, entry(1, 1, 600));
    everywhere.runs = vec![drive(1, 1, 200), drive(2, 2, 200), drive(3, 3, 200)];
    let others = vec![everywhere, entry(2, 2, 5), on_lane(1, entry(3, 3, 5))];
    let of = |entries| run(ResultKind::Qualifying, "2026-03-01T18:00:00Z", entries);
    club.save(&of(others.clone()));
    assert_eq!(club.of("favourite_lane"), []);

    let club = Club::new();
    let mut others = others;
    others[0].runs.clear();
    club.save(&of(others));
    assert_eq!(club.of("favourite_lane").len(), 1, "on lane 3 alone");
}

fn drive(run: usize, lane: usize, laps: usize) -> crate::results::ResultRun {
    crate::results::ResultRun {
        run,
        lane,
        laps,
        timed_laps: laps,
        car: None,
        without_car: false,
    }
}

#[test]
fn a_favourite_lane_stands_out() {
    let club = Club::new();
    // Three lanes on which somebody drives.
    club.save(&run(
        ResultKind::Practice,
        "2026-03-01T18:00:00Z",
        vec![entry(1, 1, 50), entry(2, 2, 100), entry(3, 3, 100)],
    ));
    club.races(
        "2026-03-02T18:00:00Z",
        1,
        DAY,
        &[on_lane(3, entry(1, 1, 249))],
    );
    assert_eq!(club.of("favourite_lane"), [], "299 laps");
    club.races(
        "2026-03-03T18:00:00Z",
        1,
        DAY,
        &[on_lane(2, entry(1, 1, 51))],
    );
    // 249 of 350.
    assert_eq!(
        club.of("favourite_lane"),
        [FunFact::FavouriteLane {
            driver: driver(1),
            track: None,
            lane: 3,
            percent: 71
        }]
    );
    // Of 400, 40 are on no known lane.
    let mut unknown = entry(1, 1, 50);
    unknown.lane = None;
    club.races("2026-03-04T18:00:00Z", 1, DAY, &[unknown]);
    assert_eq!(club.of("favourite_lane"), []);
}

#[test]
fn facts_of_lanes_name_the_track_if_there_are_several() {
    let club = Club::new();
    let on = |id: &str, name: &str, lane: usize| {
        let mut result = race("2026-03-01T18:00:00Z", &[1]);
        result.track.id = id.to_owned();
        result.track.name = name.to_owned();
        result.entries = vec![
            on_lane(lane, entry(1, 1, 700)),
            on_lane(3, entry(2, 2, 400)),
        ];
        club.save(&result);
    };
    on("home", "Home", 1);
    let lanes = || {
        let facts = club.of("most_driven_lane").into_iter();
        let facts = facts.map(|fact| match fact {
            FunFact::MostDrivenLane {
                track,
                lane,
                laps,
                percent,
            } => (track.map(|track| track.name), lane, laps, percent),
            other => panic!("{other:?}"),
        });
        facts.collect::<Vec<_>>()
    };
    // 700 of 1,100.
    assert_eq!(lanes(), [(None, 1, 700, 64)]);
    on("former:Old", "Old", 2);
    let named = |name: &str| Some(name.to_owned());
    assert_eq!(
        lanes(),
        [(named("Old"), 2, 700, 64), (named("Home"), 1, 700, 64)]
    );
}

#[test]
fn the_most_improved_of_the_month_got_better_on_the_same_track() {
    let mut club = Club::new();
    let best = |who: i64, laps: usize, best: f64| {
        let mut entry = timed(1, who, laps, 8.0);
        entry.lap_times_s[1] = best;
        entry
    };
    club.races(
        "2026-11-10T18:00:00Z",
        1,
        DAY,
        &[
            best(1, 100, 7.0),
            best(2, 100, 7.0),
            best(3, 99, 7.0),
            best(4, 100, 7.0),
        ],
    );
    // Anna by 10 %, Ben by 5 %, Cleo by more but with too few laps before,
    // Dora with a lap too short to be real.
    club.races(
        "2026-12-05T18:00:00Z",
        1,
        DAY,
        &[
            best(1, 20, 6.3),
            best(2, 20, 6.65),
            best(3, 20, 5.6),
            best(4, 20, 1.0),
        ],
    );
    let fact = FunFact::MostImproved {
        driver: driver(1),
        track: None,
        month: "2026-12".to_owned(),
        before_s: 7.0,
        now_s: 6.3,
    };
    assert_eq!(club.of("most_improved"), std::slice::from_ref(&fact));
    // An imported result that keeps the best lap but no lap times: Anna was
    // faster years ago, so nothing is left of the step.
    let mut faster = entry(1, 1, 100);
    faster.lap_times_s.clear();
    faster.untimed_laps = 100;
    faster.best_lap_s = Some(6.2);
    let other = Club::new();
    for (now, entries) in [
        ("2020-12-05T18:00:00Z", vec![faster]),
        ("2026-11-10T18:00:00Z", vec![best(1, 100, 7.0)]),
        ("2026-12-05T18:00:00Z", vec![best(1, 20, 6.3)]),
    ] {
        other.races(now, 1, DAY, &entries);
    }
    assert_eq!(other.of("most_improved"), []);
    // The next month still tells of the last; then it is old.
    assert_eq!(club.on("2027-01-31T12:00:00Z").of("most_improved"), [fact]);
    assert_eq!(club.on("2027-02-01T12:00:00Z").of("most_improved"), []);
    // Ben as good as Anna.
    club.now = at(NOON);
    club.races("2026-12-06T18:00:00Z", 1, DAY, &[best(2, 20, 6.3)]);
    assert_eq!(club.of("most_improved"), []);
    // By a fifth: rather a lap cut short than a better driver.
    club.races("2026-12-07T18:00:00Z", 1, DAY, &[best(2, 20, 5.6)]);
    let facts = club.of("most_improved");
    let [
        FunFact::MostImproved {
            driver: ref anna, ..
        },
    ] = facts[..]
    else {
        panic!("{facts:?}");
    };
    assert_eq!(anna.id, 1);
}

#[test]
fn a_comeback_is_after_a_break_in_which_others_raced() {
    let mut club = Club::new();
    let day_of = |date: &str, who: i64| club.races(date, 1, DAY, &[entry(1, who, 5)]);
    for date in ["2023-01-01", "2023-01-08", "2023-01-15"] {
        day_of(&format!("{date}T18:00:00Z"), 1);
        day_of(&format!("{date}T19:00:00Z"), 3);
    }
    day_of("2026-12-01T18:00:00Z", 1);
    day_of("2026-12-01T19:00:00Z", 3);
    club.races("2024-01-01T18:00:00Z", 4, DAY, &[entry(1, 2, 5)]);
    assert_eq!(club.of("comeback"), [], "four race days missed");
    club.races("2024-02-01T18:00:00Z", 1, DAY, &[entry(1, 2, 5)]);
    let fact = |who: i64, race_days: usize| FunFact::Comeback {
        driver: driver(who),
        left: day("2023-01-15"),
        back: day("2026-12-01"),
        race_days,
    };
    assert_eq!(club.of("comeback"), [fact(1, 1), fact(3, 1)]);
    // Later only of whoever stayed.
    club.races("2026-12-08T18:00:00Z", 2, DAY, &[entry(1, 3, 5)]);
    club.now = at("2027-06-01T12:00:00Z");
    assert_eq!(club.of("comeback"), [fact(3, 3)]);
}

#[test]
fn the_most_loyal_was_there_more_often_than_anyone() {
    let mut club = Club::new();
    let (anna, both) = (vec![entry(1, 1, 5)], vec![entry(1, 1, 5), entry(2, 2, 5)]);
    // Two races on one day are one race day.
    club.races("2026-03-01T17:00:00Z", 2, HOUR, &both);
    club.races("2026-03-02T18:00:00Z", 8, DAY, &both);
    assert_eq!(club.of("most_loyal"), []);
    club.races("2026-04-02T18:00:00Z", 1, DAY, &anna);
    let loyal = |race_days: usize, of: usize, last_year: bool| FunFact::MostLoyal {
        driver: driver(1),
        race_days,
        of,
        last_year,
    };
    assert_eq!(club.of("most_loyal"), [loyal(10, 10, true)]);
    club.races("2026-04-03T18:00:00Z", 10, DAY, &[entry(1, 3, 5)]);
    assert_eq!(club.of("most_loyal"), []);
    club.races("2026-05-03T18:00:00Z", 11, DAY, &anna);
    // 21 of 31.
    assert_eq!(
        club.of("most_loyal"),
        [loyal(21, 31, true), loyal(21, 31, false)]
    );
    club.now = at("2027-12-01T12:00:00Z");
    assert_eq!(club.of("most_loyal"), [loyal(21, 31, false)]);
}

#[test]
fn lap_twins_have_the_same_best_lap_to_the_thousandth() {
    let club = Club::new();
    let best = |who: i64, laps: usize, best: f64| {
        let mut entry = timed(who as usize, who, laps, 8.0);
        entry.lap_times_s[1] = best;
        entry
    };
    let entries = [best(1, 50, 6.123), best(2, 50, 6.123), best(3, 49, 6.123)];
    club.races("2026-03-01T18:00:00Z", 1, DAY, &entries);
    let twins = |who: &[i64]| FunFact::LapTwins {
        drivers: who.iter().map(|&id| driver(id)).collect(),
        track: None,
        time_s: 6.123,
    };
    assert_eq!(club.of("lap_twins"), [twins(&[1, 2])]);
    club.races("2026-03-02T18:00:00Z", 1, DAY, &[best(3, 1 + 1, 6.123)]);
    assert_eq!(club.of("lap_twins"), [twins(&[1, 2, 3])]);
    club.races("2026-03-03T18:00:00Z", 1, DAY, &[best(2, 10, 6.122)]);
    assert_eq!(club.of("lap_twins"), [twins(&[1, 3])]);
    // Too short to be real, for both.
    let short = [best(1, 10, 0.5), best(3, 10, 0.5)];
    club.races("2026-03-04T18:00:00Z", 1, DAY, &short);
    assert_eq!(club.of("lap_twins"), []);
}

#[test]
fn the_lucky_lane_wins_more_often_than_the_others() {
    let club = Club::new();
    let won_on =
        |won: usize, other: usize| [on_lane(won, entry(1, 1, 5)), on_lane(other, entry(2, 2, 5))];
    club.races("2026-03-01T18:00:00Z", 19, DAY, &won_on(2, 1));
    club.races("2026-04-01T18:00:00Z", 10, DAY, &won_on(1, 2));
    // Alone, or with somebody on no known lane, nothing is won.
    club.races(
        "2026-05-01T18:00:00Z",
        5,
        DAY,
        &[on_lane(1, entry(1, 1, 5))],
    );
    let mut unknown = won_on(1, 2);
    unknown[1].lane = None;
    club.races("2026-06-01T18:00:00Z", 5, DAY, &unknown);
    assert_eq!(club.of("lucky_lane"), [], "29 races");
    club.races("2026-07-01T18:00:00Z", 1, DAY, &won_on(2, 1));
    // 20 of 30 against an even half.
    assert_eq!(
        club.of("lucky_lane"),
        [FunFact::LuckyLane {
            track: None,
            lane: 2,
            wins: 20,
            races: 30
        }]
    );
    // 20 of 34 is no more than a fifth above.
    club.races("2026-08-01T18:00:00Z", 4, DAY, &won_on(1, 2));
    assert_eq!(club.of("lucky_lane"), []);
}

#[test]
fn the_time_driven_leaves_out_cars_that_stood() {
    let club = Club::new();
    // 6,000 laps of 6 s are 10 hours, less one lap.
    club.races("2026-03-01T18:00:00Z", 5, DAY, &[timed(1, 1, 1_000, 6.0)]);
    let mut stood = timed(1, 1, 1_000, 6.0);
    stood.lap_times_s[0] = 3_600.0;
    club.races("2026-04-01T12:00:00Z", 1, DAY, &[stood]);
    assert_eq!(club.of("driving_time"), []);
    club.races("2026-04-02T12:00:00Z", 1, DAY, &[timed(1, 1, 2, 6.0)]);
    let time = [FunFact::DrivingTime { seconds: 36_006 }];
    assert_eq!(club.of("driving_time"), time);
    // Laps deleted for good stay in it.
    let (from, to) = (at("2026-03-01T00:00:00Z"), at("2026-03-05T00:00:00Z"));
    while (club.track.db)
        .delete_laps(from * 1_000, to * 1_000, 50)
        .unwrap()
        .is_some()
    {}
    assert_eq!(club.of("driving_time"), time);
}

#[test]
fn the_busiest_time_goes_by_the_clocks_there() {
    let club = Club::new();
    // Fridays from 20:00 there, in summer as in winter: 27 February to
    // 17 April 2026 without the change on 29 March, a hundred laps of 6 s.
    for week in 0..10 {
        let friday = at("2026-02-27T19:00:00Z") + week * 7 * DAY;
        let friday = friday - if week > 4 { HOUR } else { 0 };
        club.races(&utc_text(friday), 1, DAY, &[timed(1, 1, 120, 6.0)]);
    }
    club.races("2026-06-01T18:00:00Z", 9, 7 * DAY, &[timed(1, 1, 100, 6.0)]);
    assert_eq!(club.of("busiest_time"), [], "19 days");
    club.races("2026-09-07T18:00:00Z", 1, DAY, &[timed(1, 1, 100, 6.0)]);
    // 1,200 of 2,200 laps, 12 minutes each.
    let friday = |hour| FunFact::BusiestTime {
        weekday: 5,
        percent: 55,
        hour,
    };
    assert_eq!(club.of("busiest_time"), [friday(Some(20))]);
    // Laps whose clock is not known are of their day alone.
    let mut result = run(
        ResultKind::Race,
        "2026-05-08T03:00:00Z",
        vec![entry(1, 1, 0)],
    );
    result.entries[0].laps = 1_201;
    club.save(&result);
    let facts = club.of("busiest_time");
    assert!(
        matches!(
            facts[..],
            [FunFact::BusiestTime {
                weekday: 5,
                percent: 71,
                hour: None
            }]
        ),
        "{facts:?}"
    );
}

#[test]
fn the_speed_needs_a_scale_and_a_length() {
    let mut club = Club::new();
    club.scale = Some(32);
    // Ten metres in five seconds, twelve in six.
    let entries = [timed(1, 1, 99, 5.0), timed(2, 2, 99, 6.0)];
    club.races("2026-03-01T18:00:00Z", 5, DAY, &entries);
    assert_eq!(club.of("scaled_speed"), [], "990 laps");
    club.races("2026-04-01T18:00:00Z", 1, DAY, &entries);
    let speed = |approximate| FunFact::ScaledSpeed {
        metres_per_s: 2.0,
        scale: 32,
        approximate,
    };
    assert_eq!(club.of("scaled_speed"), [speed(false)]);
    // The mean of the lanes, 12 m, on one never measured.
    let unmeasured = [on_lane(4, timed(1, 1, 10, 6.0))];
    club.races("2026-04-02T18:00:00Z", 1, DAY, &unmeasured);
    assert_eq!(club.of("scaled_speed"), [speed(true)]);
    club.scale = None;
    assert_eq!(club.of("scaled_speed"), []);
}

#[test]
fn sixty_seconds_are_the_mean_of_whole_minutes_of_races() {
    let club = Club::new();
    // From 18:00:00 on a lap of 10 m ends every 6 s and one of 12 m every
    // 10 s: in a whole minute ten and six.
    let entries = [timed(1, 1, 520, 6.0), timed(2, 2, 312, 10.0)];
    club.races("2026-03-01T18:00:00Z", 1, DAY, &entries);
    // 52 minutes and the lap that ends on the full one: 51 whole ones.
    assert_eq!(club.of("sixty_seconds"), []);
    club.races("2026-03-02T18:00:00Z", 1, DAY, &entries);
    assert_eq!(
        club.of("sixty_seconds"),
        [FunFact::SixtySeconds {
            laps: 16.0,
            metres: Some(172),
            approximate: false
        }]
    );
    // Practice has other laps.
    let practice = vec![timed(1, 1, 500, 12.0)];
    club.save(&run(ResultKind::Practice, "2026-03-03T18:00:00Z", practice));
    assert_eq!(club.of("sixty_seconds").len(), 1);
    let other = Club {
        track: Track {
            lengths: LaneLengths::default(),
            ..Track::new()
        },
        ..Club::new()
    };
    let result = run(
        ResultKind::Race,
        "2026-03-01T18:00:00Z",
        vec![timed(1, 1, 1_100, 6.0)],
    );
    other.track.save_on("race", &result, &[]);
    let facts = other.of("sixty_seconds");
    assert!(
        matches!(facts[..], [FunFact::SixtySeconds { metres: None, .. }]),
        "{facts:?}"
    );
}

#[test]
fn a_round_lap_has_its_day_and_its_lane_if_the_order_is_known() {
    let club = Club::new();
    club.races("2026-03-01T06:00:00Z", 9, DAY, &[timed(1, 1, 1_111, 6.0)]);
    // 9,999 laps before; lane 2 ends the next one first.
    let entries = [timed(1, 1, 5, 6.0), timed(2, 2, 5, 5.5)];
    club.races("2026-03-20T18:00:00Z", 1, DAY, &entries);
    let round = |lane| FunFact::RoundLap {
        number: 10_000,
        day: day("2026-03-20"),
        lane,
        track: None,
    };
    assert_eq!(club.of("round_lap"), [round(Some(2))]);
    // One more before: lane 1 ends the second.
    club.races("2026-03-10T18:00:00Z", 1, DAY, &[timed(1, 1, 1, 6.0)]);
    let facts = club.of("round_lap");
    assert!(
        matches!(facts[..], [FunFact::RoundLap { lane: Some(1), .. }]),
        "{facts:?}"
    );

    // With laps known as a number that day, only the day is.
    let club = Club::new();
    club.races("2026-03-01T06:00:00Z", 9, DAY, &[timed(1, 1, 1_111, 6.0)]);
    club.races("2026-03-20T18:00:00Z", 1, DAY, &entries);
    let mut counted = run(
        ResultKind::Race,
        "2026-03-20T20:00:00Z",
        vec![entry(1, 1, 0)],
    );
    counted.entries[0].laps = 3;
    club.save(&counted);
    let facts = club.of("round_lap");
    assert!(
        matches!(
            facts[..],
            [FunFact::RoundLap {
                number: 10_000,
                lane: None,
                ..
            }]
        ),
        "{facts:?}"
    );
}

#[test]
fn a_round_lap_counts_those_deleted_and_changes_with_the_log() {
    let club = Club::new();
    club.races("2026-03-01T06:00:00Z", 9, DAY, &[timed(1, 1, 1_111, 6.0)]);
    club.races("2026-03-20T18:00:00Z", 1, DAY, &[timed(1, 1, 5, 6.0)]);
    let (from, to) = (at("2026-03-01T00:00:00Z"), at("2026-03-05T00:00:00Z"));
    while (club.track.db)
        .delete_laps(from * 1_000, to * 1_000, 50)
        .unwrap()
        .is_some()
    {}
    let facts = club.of("round_lap");
    assert!(
        matches!(
            facts[..],
            [FunFact::RoundLap {
                number: 10_000,
                lane: Some(1),
                ..
            }]
        ),
        "{facts:?}"
    );
    // A log that changed since it was summed up knows no lane.
    let time = berlin();
    let changed = FactSource {
        activity: &club.track.source(),
        lengths: &club.track.lengths,
        scale: None,
        now: club.now,
        time: &time,
        laps_in_minute: &|_| Vec::new(),
    };
    let facts = laps::round_lap(&Known::new(&changed));
    assert!(
        matches!(facts[..], [(_, FunFact::RoundLap { lane: None, .. })]),
        "{facts:?}"
    );
}

#[test]
fn the_busiest_minute_is_of_one_run_and_real_laps() {
    let club = Club::new();
    // From 18:00:00 a lap every 6 s: nine end in the first minute and ten
    // in each after it. Two lanes have 20.
    let entries = [timed(1, 1, 1_250, 6.0), timed(2, 2, 1_249, 6.0)];
    club.races("2026-03-01T10:00:00Z", 2, DAY, &entries);
    assert_eq!(club.of("busiest_minute"), [], "4,998 laps");
    club.races("2026-03-01T10:00:00Z", 1, DAY, &[timed(1, 3, 2, 6.0)]);
    let busiest = |at: &str, laps| FunFact::BusiestMinute {
        at: at.to_owned(),
        laps,
        lanes: 2,
    };
    // Another run in the same minute is not added: its clock may differ.
    assert_eq!(
        club.of("busiest_minute"),
        [busiest("2026-03-01T10:01:00Z", 20)]
    );
    // Thirty laps in a minute from a sensor that bounced are none.
    let mut bounced = timed(1, 1, 60, 6.0);
    bounced.lap_times_s[10..40].fill(1.0);
    club.races("2026-03-05T10:00:00Z", 1, DAY, &[bounced]);
    assert_eq!(
        club.of("busiest_minute"),
        [busiest("2026-03-01T10:01:00Z", 20)]
    );
    let faster = [timed(1, 1, 100, 4.0), timed(2, 2, 100, 4.0)];
    club.races("2026-03-06T10:00:00Z", 1, DAY, &faster);
    assert_eq!(
        club.of("busiest_minute"),
        [busiest("2026-03-06T10:01:00Z", 30)]
    );
}

#[test]
fn the_longest_drive_has_no_minute_off() {
    let club = Club::new();
    // Laps end from 18:00:06 to 18:15:00: from the first minute to the
    // 15th after it.
    club.races("2026-03-01T18:00:00Z", 1, DAY, &[timed(1, 1, 150, 6.0)]);
    let drive = |date: &str, lane, minutes, laps| FunFact::LongestDrive {
        day: day(date),
        track: None,
        lane,
        minutes,
        laps,
    };
    assert_eq!(club.of("longest_drive"), [drive("2026-03-01", 1, 15, 150)]);
    // Longer, but the car stood for two minutes in between.
    let mut stood = timed(1, 1, 200, 6.0);
    stood.lap_times_s[100] = 126.0;
    club.races("2026-03-02T18:00:00Z", 1, DAY, &[stood]);
    assert_eq!(club.of("longest_drive"), [drive("2026-03-01", 1, 15, 150)]);
    // Over midnight, by the day it began.
    let late = [on_lane(3, timed(1, 1, 200, 6.0))];
    club.races("2026-03-03T22:50:00Z", 1, DAY, &late);
    assert_eq!(club.of("longest_drive"), [drive("2026-03-03", 3, 20, 200)]);
}

/// Races of some years: of everything something.
fn busy_club() -> Club {
    let club = Club::new();
    let begun = at("2023-12-24T18:00:00Z");
    for race in 0..160_i64 {
        let started = utc_text(begun + race * 6 * DAY + race % 3 * HOUR);
        let entries = (0..4).map(|place| {
            let who = 1 + (race * race + place * 3 + race % 5) % 6;
            let time = 6.0 + (who as f64) / 10.0 + (race % 4) as f64 / 100.0;
            let lane = 1 + (place + race) % 4;
            on_lane(lane as usize, timed(place as usize + 1, who, 40, time))
        });
        club.save(&run(ResultKind::Race, &started, entries.collect()));
    }
    for result in meeting(&["2026-11-01T18:00:00Z", "2026-11-01T19:00:00Z"], &[1, 2]) {
        club.track.save("meeting", &result);
    }
    club
}

#[test]
fn the_facts_agree_with_the_activity_and_the_statistics() {
    let club = busy_club();
    let source = club.track.source();
    let all = source.activity(
        &ActivityQuery {
            now: club.now,
            ..ActivityQuery::default()
        },
        &club.track.lengths,
        &berlin(),
    );
    let usual = club.track.db.usual_laps();
    let facts = crate::statistics::run_facts(
        &club.track.db.results().unwrap(),
        50,
        &usual,
        &crate::OwnTracks::default(),
    );
    let everything = StatisticsFilter::default();
    club.with(|source| {
        let known = Known::new(source);
        for row in source.activity.drivers(&everything, source.lengths) {
            let id = row.driver.id;
            let career = known.career(id).unwrap();
            assert_eq!(career.laps, row.laps);
            assert_eq!(career.races, row.races);
            assert_eq!(career.race_days.len(), row.race_days);
            let figures = driver_statistics(&facts, &everything, id, None).unwrap();
            assert_eq!(career.wins, figures.figures.wins);
        }
    });
    let days = club.of("busiest_day");
    let busiest = all.busiest_day.unwrap();
    assert!(busiest.laps < 500 && days.is_empty());
    for kind in ["rivals", "nemesis"] {
        for fact in club.of(kind) {
            let (a, b, races, ahead) = match fact {
                FunFact::Rivals {
                    first,
                    second,
                    races,
                    first_ahead,
                    ..
                } => (first, second, races, first_ahead),
                FunFact::Nemesis {
                    winner,
                    other,
                    races,
                    winner_ahead,
                    ..
                } => (winner, other, races, winner_ahead),
                other => panic!("{other:?}"),
            };
            let (met, first, _) = duel_of(&facts, a.id, b.id);
            assert_eq!((met, first), (races, ahead));
        }
    }
    let year = Period::ThisYear.instants(club.now, &berlin()).0;
    assert!(year.starts_with("2025-12-31"));
}

#[test]
fn a_day_has_its_own_order_and_few_facts_of_a_kind() {
    let mut club = busy_club();
    let ids = |club: &Club| -> Vec<String> {
        let facts = club.with(fun_facts);
        facts.into_iter().map(|found| found.id).collect()
    };
    let today = ids(&club);
    assert!(today.len() > 10, "{today:?}");
    let once: HashSet<_> = today.iter().collect();
    assert_eq!(once.len(), today.len());
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for id in &today {
        *kinds.entry(id.split_once('/').unwrap().0).or_default() += 1;
    }
    assert!(kinds.values().all(|&count| count <= A_DAY), "{kinds:?}");
    club.now += HOUR;
    assert_eq!(ids(&club), today);
    club.now += DAY;
    assert_ne!(ids(&club), today);
}

#[test]
fn nothing_driven_gives_no_facts() {
    assert_eq!(Club::new().with(fun_facts), []);
}

#[test]
fn a_run_on_the_simulator_and_other_installations_give_no_facts() {
    let club = Club::new();
    for index in 0..60 {
        let started = utc_text(at("2025-12-24T18:00:00Z") + index * DAY);
        let result = race(&started, &[1, 2]);
        let db = &club.track.db;
        db.save_run_result(&format!("simulated-{index}"), &result, None)
            .unwrap();
    }
    assert_eq!(club.with(fun_facts), []);
}

/// Facts of `kinds`, each with a number.
fn found(kinds: &[&'static str]) -> Vec<Found> {
    let facts = kinds.iter().enumerate();
    facts
        .map(|(index, kind)| Found {
            kind,
            id: format!("{kind}/{index}"),
            fact: FunFact::DrivingTime { seconds: 1 },
            quiz: None,
        })
        .collect()
}

const HOLD: Duration = Duration::from_secs(55);

const BOTH: Wanted = Wanted {
    fact: true,
    quiz: true,
};

/// The fact on with the slide of the quiz switched off.
fn fact_on<'a>(rotation: &mut FactRotation, found: &'a [Found], now: Instant) -> Option<&'a Found> {
    let wanted = Wanted {
        quiz: false,
        ..BOTH
    };
    let round = rotation.turn(found, now, |_| HOLD, wanted);
    assert_eq!(round.quiz, None);
    round.fact
}

/// The ids a display gets that asks every 60 seconds from `begin` on.
fn asked(rotation: &mut FactRotation, facts: &[Found], begin: Instant, rounds: u64) -> Vec<String> {
    let rounds = 0..rounds;
    rounds
        .map(|round| {
            let now = begin + Duration::from_secs(60 * round);
            fact_on(rotation, facts, now).unwrap().id.clone()
        })
        .collect()
}

#[test]
fn every_fact_has_its_turn_before_one_comes_again() {
    let facts = found(&["a", "a", "b", "c", "d", "e", "a"]);
    let mut rotation = FactRotation::default();
    let begin = Instant::now();
    let shown = asked(&mut rotation, &facts, begin, 14);
    let first: HashSet<_> = shown[..7].iter().collect();
    let second: HashSet<_> = shown[7..].iter().collect();
    assert_eq!((first.len(), second.len()), (7, 7), "{shown:?}");
    assert!(shown.windows(2).all(|pair| pair[0] != pair[1]));
    // The second of kind `a` waits until three others were on.
    assert_eq!(shown[..5], ["a/0", "b/2", "c/3", "d/4", "a/1"]);
}

#[test]
fn displays_get_the_same_fact_and_each_all_in_turn() {
    let facts = found(&["a", "b", "c", "d"]);
    let mut rotation = FactRotation::default();
    let begin = Instant::now();
    let mut ask = |seconds: u64| {
        let now = begin + Duration::from_secs(seconds);
        fact_on(&mut rotation, &facts, now).map(|found| found.kind)
    };
    // One display asks at 0, 60, 120, one a second later, one half a round
    // later.
    let mut shown = Vec::new();
    for round in 0..4 {
        shown.push([0, 1, 30].map(|late| ask(round * 60 + late).unwrap()));
    }
    assert_eq!(shown, [["a"; 3], ["b"; 3], ["c"; 3], ["d"; 3]]);
}

#[test]
fn facts_that_come_and_go_do_not_bring_back_those_shown() {
    let mut facts = found(&["a", "b", "c", "d"]);
    let mut rotation = FactRotation::default();
    let begin = Instant::now();
    assert_eq!(asked(&mut rotation, &facts, begin, 2), ["a/0", "b/1"]);
    // After a race the one on is gone and another is new.
    facts.remove(1);
    facts.insert(0, found(&["e"]).remove(0));
    let later = begin + Duration::from_secs(61);
    let shown = asked(&mut rotation, &facts, later, 4);
    assert_eq!(shown, ["e/0", "c/2", "d/3", "a/0"]);
    let begin = later + Duration::from_secs(600);
    assert_eq!(asked(&mut rotation, &facts[..1], begin, 2), ["e/0", "e/0"]);
    assert_eq!(fact_on(&mut rotation, &[], begin), None);
}

/// `found` with a question about each.
fn asked_of(mut found: Vec<Found>) -> Vec<Found> {
    for found in &mut found {
        found.quiz = Some(Quiz {
            fact: found.fact.clone(),
            answers: Vec::new(),
            right: 0,
        });
    }
    found
}

/// The kinds of the fact and the question of the rounds of a minute each,
/// from `begin` on.
fn rounds(
    rotation: &mut FactRotation,
    found: &[Found],
    begin: Instant,
    count: u64,
) -> Vec<(&'static str, &'static str)> {
    let kind = |found: Option<&Found>| found.map_or("-", |found| found.kind);
    let rounds = (0..count).map(|round| {
        let now = begin + Duration::from_secs(60 * round);
        let first = rotation.turn(found, now, |_| HOLD, BOTH);
        // Another display a little later has the same.
        let later = now + Duration::from_secs(20);
        assert_eq!(rotation.turn(found, later, |_| HOLD, BOTH), first);
        (kind(first.fact), kind(first.quiz))
    });
    rounds.collect()
}

#[test]
fn no_round_asks_for_what_its_fact_tells() {
    let found = asked_of(found(&["a", "b", "c", "d", "a", "b"]));
    let mut rotation = FactRotation::default();
    let begin = Instant::now();
    let shown = rounds(&mut rotation, &found, begin, 24);
    assert!(shown.iter().all(|(fact, quiz)| fact != quiz), "{shown:?}");
    assert!(
        shown
            .iter()
            .all(|(fact, quiz)| *fact != "-" && *quiz != "-")
    );
    for kind in ["a", "b", "c", "d"] {
        assert!(shown.iter().any(|(_, quiz)| *quiz == kind), "{shown:?}");
    }
    // Facts found anew within a round, that on gone: the question stays,
    // and the new fact is of another kind.
    let now = begin + Duration::from_secs(60 * 24);
    let round = rotation.turn(&found, now, |_| HOLD, BOTH);
    let (fact, quiz) = (round.fact.unwrap(), round.quiz.unwrap());
    let left: Vec<Found> = found.iter().filter(|f| f.id != fact.id).cloned().collect();
    let next = rotation.turn(&left, now, |_| HOLD, BOTH);
    assert_eq!(next.quiz.unwrap().id, quiz.id);
    assert_ne!(next.fact.unwrap().kind, quiz.kind);
}

#[test]
fn without_another_kind_to_ask_for_there_is_no_question() {
    let same = asked_of(found(&["a", "a"]));
    let mut rotation = FactRotation::default();
    let begin = Instant::now();
    assert_eq!(rounds(&mut rotation, &same, begin, 2), [("a", "-"); 2]);
    // The slide of the facts switched off, both have their turn.
    let mut rotation = FactRotation::default();
    let wanted = Wanted {
        fact: false,
        ..BOTH
    };
    let mut ask = |minute: u64| {
        let now = begin + Duration::from_secs(60 * minute);
        let round = rotation.turn(&same, now, |_| HOLD, wanted);
        assert_eq!(round.fact, None);
        round.quiz.unwrap().id.clone()
    };
    assert_eq!([ask(0), ask(1), ask(2)], ["a/0", "a/1", "a/0"]);
}

#[test]
fn a_round_lasts_as_long_as_what_is_on() {
    // A question shows longer than a fact, so a round with one does too.
    let hold = |on: Wanted| Duration::from_secs(if on.quiz { 90 } else { 30 });
    let mut rotation = FactRotation::default();
    let begin = Instant::now();
    let found = asked_of(found(&["a", "b", "c"]));
    let mut ask = |seconds: u64, wanted: Wanted| {
        let now = begin + Duration::from_secs(seconds);
        rotation.turn(&found, now, hold, wanted).fact.unwrap().kind
    };
    assert_eq!([ask(0, BOTH), ask(89, BOTH)], ["a", "a"]);
    assert_eq!(ask(90, BOTH), "b");
    let alone = Wanted {
        quiz: false,
        ..BOTH
    };
    assert_eq!([ask(100, alone), ask(119, alone)], ["b", "b"]);
    assert_eq!(ask(120, alone), "c");
}

#[test]
#[ignore = "measures, checks nothing"]
fn measure_the_facts_of_many_laps() {
    let folder = tempfile::tempdir().unwrap();
    let club = Club {
        track: Track {
            db: crate::db::Database::open(&folder.path().join("slotpilot.db")).unwrap(),
            ..Track::new()
        },
        scale: Some(32),
        ..Club::new()
    };
    let runs = (club.track.db).atomically(|_| {
        for race in 0..3_250_i64 {
            let started = at("2009-01-01T18:00:00Z") + race / 5 * 10 * DAY + race % 5 * 900;
            let entries = (0..4).map(|place| {
                let who = 1 + (race + place * 5) % 12;
                timed(place as usize + 1, who, 10, 6.0 + who as f64 / 10.0)
            });
            let race = run(ResultKind::Race, &utc_text(started), entries.collect());
            club.save(&super::moment_tests::eventful(race));
        }
        Ok::<_, crate::db::DbError>(club.runs.get())
    });
    println!("{} runs of 40 laps, lanes {LANES:?}", runs.unwrap());
    let results = club.track.db.results().unwrap();
    let begun = Instant::now();
    let told = results.iter().filter_map(crate::race_moments::race_moments);
    println!("moments of {} runs in {:?}", told.count(), begun.elapsed());
    let begun = Instant::now();
    let source = club.track.source();
    println!("everything read in {:?}", begun.elapsed());
    let time = LocalTime::of_this_computer();
    for _ in 0..3 {
        let begun = Instant::now();
        let facts = fun_facts(&FactSource {
            activity: &source,
            lengths: &club.track.lengths,
            scale: club.scale,
            now: club.now,
            time: &time,
            laps_in_minute: &|at| club.track.db.laps_in_minute(at).unwrap(),
        });
        println!("{} facts in {:?}", facts.len(), begun.elapsed());
    }
}
