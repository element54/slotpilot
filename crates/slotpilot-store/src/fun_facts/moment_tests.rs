//! The facts of races driven with SlotPilot, with what their events and
//! gauges say made up.

use super::tests::{Club, DAY, called, nobody, team};
use super::*;
use crate::activity::tests::{driver, entry, run};
use crate::calendar::tests::{at, day};
use crate::calendar::utc_text;
use crate::results::{
    RaceResult, ResultEntry, ResultEvent, ResultEventKind as Event, ResultHeat, ResultKind,
    ResultLapLevel, ResultLevel, ResultLevels, ResultPitStop, ResultRain, ResultRanking,
    ResultRefuel, ResultRound, ResultTimedLap, ResultTireChange, ResultTires, TireKind,
};

const FROM: &str = "2026-10-01T18:00:00Z";

fn event(kind: Event, at_s: f64, lane: Option<usize>) -> ResultEvent {
    ResultEvent {
        run: None,
        lanes: Vec::new(),
        kind,
        at_s,
        lap: 1,
        lane,
        time_s: None,
        duration_s: None,
        position: None,
        pass: None,
        place: None,
        penalty: None,
        correction: None,
        sector: None,
        speed_m_s: None,
        driver: None,
        device: None,
        by: None,
        tires: None,
    }
}

/// A pause that went on after 5 s.
fn paused(kind: Event, at_s: f64) -> ResultEvent {
    ResultEvent {
        duration_s: Some(5.0),
        ..event(kind, at_s, None)
    }
}

/// `who` on `place`, whose first lap took `first` seconds and ten others
/// 6 s each.
fn driven(place: usize, who: i64, first: f64) -> ResultEntry {
    laps(entry(place, who, 11), first)
}

fn laps(entry: ResultEntry, first: f64) -> ResultEntry {
    let ends = (0..entry.laps).map(|lap| first + 6.0 * lap as f64);
    let timed = ends.map(|end_s| ResultTimedLap {
        time_s: if end_s == first { first } else { 6.0 },
        end_s,
        off_pace: false,
    });
    ResultEntry {
        lane: Some(entry.driver.as_ref().map_or(9, |driver| driver.id as usize)),
        timed_laps: timed.collect(),
        ..entry
    }
}

/// A race of `entries` with the event every run begins with and `events`.
fn with_events(entries: Vec<ResultEntry>, events: Vec<ResultEvent>) -> RaceResult {
    let start = event(Event::Start, 0.0, None);
    RaceResult {
        events: [start].into_iter().chain(events).collect(),
        ..run(ResultKind::Race, FROM, entries)
    }
}

/// `race` with lap times as they came and 40 events, for measuring.
pub(super) fn eventful(mut race: RaceResult) -> RaceResult {
    let entries = std::mem::take(&mut race.entries).into_iter();
    race.entries = entries
        .enumerate()
        .map(|(lane, entry)| with_fuel(laps(entry, 6.0 + lane as f64 / 10.0), 3.0))
        .collect();
    let events = (0..39).map(|index| match index % 3 {
        0 => paused(Event::Chaos, f64::from(index)),
        1 => paused(Event::Pause, f64::from(index)),
        _ => event(Event::LeadChange, f64::from(index), Some(1)),
    });
    race.events = [event(Event::Start, 0.0, None)]
        .into_iter()
        .chain(events)
        .collect();
    race
}

impl Club {
    /// `count` races like `result`, one a day from the first of October on,
    /// after those saved before.
    fn like(&self, count: usize, result: &RaceResult) {
        for _ in 0..count {
            let day = self.saved() as i64;
            self.save(&RaceResult {
                started_at: utc_text(at(FROM) + day * DAY),
                ended_at: utc_text(at(FROM) + day * DAY + 600),
                ..result.clone()
            });
        }
    }
}

fn plain() -> RaceResult {
    with_events(vec![driven(1, 1, 6.0), driven(2, 2, 6.5)], Vec::new())
}

fn anna() -> Starter {
    Starter {
        driver: Some(driver(1)),
        team: None,
    }
}

#[test]
fn catching_up_goes_from_the_first_lap_to_the_result() {
    let club = Club::new();
    // Anna last of four after the first lap, then faster than all.
    let mut climbed = vec![
        driven(1, 1, 9.0),
        driven(2, 2, 6.0),
        driven(3, 3, 7.0),
        driven(4, 4, 8.0),
    ];
    for (index, lap) in climbed[0].timed_laps.iter_mut().enumerate() {
        lap.end_s = 9.0 + 5.0 * index as f64;
    }
    club.like(8, &plain());
    let climb = with_events(climbed.clone(), Vec::new());
    club.like(1, &climb);
    assert_eq!(club.of("catch_up"), [], "nine races");
    // Corrected afterwards, the laps as timed do not tell the way there.
    let mut corrected = climb.clone();
    corrected.entries[0].laps_deducted = 1;
    club.like(1, &corrected);
    assert_eq!(club.of("catch_up"), [], "still nine");
    club.like(1, &plain());
    let fact = |who: Starter, on: &str| FunFact::CatchUp {
        who,
        day: day(on),
        heat: false,
        from: 4,
        to: 1,
    };
    assert_eq!(club.of("catch_up"), [fact(anna(), "2026-10-09")]);
    // Only two places: no more than others do.
    let mut short = climbed.clone();
    short.swap(0, 1);
    short[0].position = 1;
    short[1].position = 2;
    club.like(1, &with_events(short, Vec::new()));
    assert_eq!(club.of("catch_up").len(), 1);
    // A team as good shares the place, by its name.
    climbed[0] = team("Rockets", climbed[0].clone(), &[1, 2]);
    club.like(1, &with_events(climbed.clone(), Vec::new()));
    let rockets = Starter {
        driver: None,
        team: Some("Rockets".to_owned()),
    };
    let both = [fact(anna(), "2026-10-09"), fact(rockets, "2026-10-13")];
    assert_eq!(club.of("catch_up"), both);
    // Nobody known, nobody told of.
    climbed[0] = nobody(climbed[0].clone());
    climbed[0].team = None;
    club.like(1, &with_events(climbed, Vec::new()));
    assert_eq!(club.of("catch_up"), both);
}

#[test]
fn a_climb_of_five_places_beats_one_of_three() {
    let club = Club::new();
    let climb = |from: usize| {
        let mut entries = vec![driven(1, 1, 20.0)];
        entries.extend((2..=from).map(|place| driven(place, place as i64, 5.0 + place as f64)));
        with_events(entries, Vec::new())
    };
    club.like(10, &climb(4));
    assert_eq!(club.of("catch_up").len(), 10);
    club.like(1, &climb(6));
    let [FunFact::CatchUp { from: 6, to: 1, .. }] = club.of("catch_up")[..] else {
        panic!("{:?}", club.of("catch_up"));
    };
}

fn leads(count: usize) -> Vec<ResultEvent> {
    let leads = (0..count).map(|index| {
        let lane = Some(1 + index % 2);
        event(Event::LeadChange, 10.0 + index as f64, lane)
    });
    leads.collect()
}

#[test]
fn the_most_lead_changes_are_those_of_one_race_alone() {
    let club = Club::new();
    let changed = |count: usize| with_events(plain().entries, leads(count));
    club.like(18, &plain());
    let mut heat = changed(6);
    heat.kind = ResultKind::Heat;
    heat.heat = Some(ResultHeat {
        number: 1,
        round: ResultRound::Heats,
    });
    club.like(1, &heat);
    assert_eq!(club.of("lead_changes"), [], "19 races");
    club.like(1, &changed(4));
    let fact = FunFact::LeadChanges {
        day: day("2026-10-19"),
        heat: true,
        changes: 6,
        starters: 2,
    };
    assert_eq!(club.of("lead_changes"), [fact]);
    // A knock-out race has its own way to lead.
    let mut knockout = changed(9);
    knockout.ranking = ResultRanking::Knockout;
    club.like(1, &knockout);
    assert_eq!(club.of("lead_changes").len(), 1);
    club.like(1, &changed(6));
    assert_eq!(club.of("lead_changes"), [], "two with as many");
}

#[test]
fn a_win_from_start_to_finish_leads_every_lap() {
    let club = Club::new();
    // Ben wins, but Anna led once.
    let mut back = vec![driven(1, 2, 6.0), driven(2, 1, 6.5)];
    back[1].timed_laps[0].end_s = 5.9;
    // The event alone says it as well, such as for a lead by a penalty.
    let changed = with_events(vec![driven(1, 2, 6.0), driven(2, 1, 6.5)], leads(2));
    club.like(9, &with_events(back, Vec::new()));
    club.like(8, &changed);
    club.like(2, &plain());
    assert_eq!(club.of("start_to_finish"), []);
    club.like(1, &plain());
    let fact = FunFact::StartToFinish {
        driver: driver(1),
        wins: 3,
    };
    assert_eq!(club.of("start_to_finish"), [fact]);
    // One driver alone, or a race ended early, is no such win.
    let ben = || vec![driven(1, 2, 6.0), driven(2, 1, 6.5)];
    club.like(1, &with_events(vec![driven(1, 2, 6.0)], Vec::new()));
    let mut ended = ben();
    ended[0].finished = false;
    club.like(1, &with_events(ended, Vec::new()));
    club.like(2, &with_events(ben(), Vec::new()));
    assert_eq!(club.of("start_to_finish").len(), 1);
    club.like(1, &with_events(ben(), Vec::new()));
    assert_eq!(club.of("start_to_finish"), [], "both three");
}

#[test]
fn a_false_start_is_no_fast_reaction() {
    let club = Club::new();
    let reacted = |anna: f64, ben: f64, events: Vec<ResultEvent>| {
        let mut result = with_events(plain().entries, events);
        result.entries[0].reaction_s = Some(anna);
        result.entries[1].reaction_s = Some(ben);
        result
    };
    club.like(9, &reacted(0.5, 0.6, Vec::new()));
    // Ben went early in the countdown before; a guess, and a lap.
    let early = vec![event(Event::FalseStart, -3.0, Some(2))];
    club.like(1, &reacted(0.412, 0.2, early));
    club.like(1, &reacted(0.05, 7.1, Vec::new()));
    assert_eq!(club.of("fastest_reaction"), [], "19 reactions");
    club.like(1, &reacted(0.45, 0.413, Vec::new()));
    let fact = FunFact::FastestReaction {
        driver: driver(1),
        day: day("2026-10-10"),
        track: None,
        time_s: 0.412,
    };
    assert_eq!(club.of("fastest_reaction"), [fact]);
    club.like(1, &reacted(0.45, 0.412, Vec::new()));
    assert_eq!(club.of("fastest_reaction"), [], "both as fast");
}

#[test]
fn the_most_turbulent_race_names_nobody() {
    let club = Club::new();
    let calm = |count: usize| {
        let pauses = (0..count).map(|index| paused(Event::Pause, 5.0 + index as f64));
        with_events(plain().entries, pauses.collect())
    };
    club.like(18, &plain());
    let mut chaos = calm(3);
    chaos.events.push(paused(Event::Chaos, 20.0));
    chaos.events.push(paused(Event::Chaos, 30.0));
    // Pressed again meanwhile, in the countdown, and a pause never left.
    chaos.events.push(event(Event::Chaos, 31.0, Some(1)));
    chaos.events.push(paused(Event::Chaos, -2.0));
    chaos.events.push(event(Event::Pause, 40.0, None));
    club.like(1, &chaos);
    assert_eq!(club.of("chaos_record"), [], "19 races");
    club.like(1, &calm(4));
    let fact = FunFact::ChaosRecord {
        day: day("2026-10-19"),
        heat: false,
        pauses: 5,
        chaos: 2,
    };
    assert_eq!(club.of("chaos_record"), [fact]);
    club.like(1, &calm(5));
    assert_eq!(club.of("chaos_record"), [], "two with as many");
    club.like(1, &calm(6));
    assert_eq!(club.of("chaos_record"), [], "no chaos in it");
}

#[test]
fn a_race_without_a_pause_is_special_only_where_others_have_one() {
    let club = Club::new();
    // 101 laps of 6 s end at 6 + 600 s.
    let lasting = |count: usize| {
        let entries = [(1, 1, 6.0), (2, 2, 6.5)];
        let entries = entries.map(|(place, who, first)| laps(entry(place, who, count), first));
        with_events(entries.to_vec(), Vec::new())
    };
    let stopped = |kind: Event| with_events(plain().entries, vec![event(kind, 9.0, None)]);
    club.like(15, &lasting(99));
    club.like(4, &stopped(Event::Chaos));
    assert_eq!(club.of("undisturbed_race"), []);
    club.like(1, &stopped(Event::ConnectionLost));
    assert_eq!(club.of("undisturbed_race"), [], "594.5 s are too short");
    club.like(1, &lasting(101));
    let fact = FunFact::UndisturbedRace {
        day: day("2026-10-21"),
        heat: false,
        seconds: 606,
    };
    assert_eq!(club.of("undisturbed_race"), std::slice::from_ref(&fact));
    // Longer, but whether anything stopped it is not known.
    let mut old = lasting(200);
    old.events.clear();
    club.like(1, &old);
    assert_eq!(club.of("undisturbed_race"), [fact]);
}

/// `entry` with a stand of `stood_s` 20 s into the race, in which it took
/// `fuel` percent, and new tires if `tires`.
fn stopped(entry: ResultEntry, stood_s: f64, fuel: f64, tires: bool) -> ResultEntry {
    let refuel = ResultRefuel {
        from_s: 20.5,
        to_s: 20.0 + stood_s,
        from: 10.0,
        to: 10.0 + fuel,
    };
    let change = ResultTireChange {
        lap: 3,
        at_s: 20.0 + stood_s,
        tires: TireKind::Slick,
    };
    ResultEntry {
        pit_stops: vec![ResultPitStop {
            lap: 3,
            at_s: 20.0,
            stood_s,
        }],
        levels: Some(ResultLevels {
            start: ResultLevel {
                fuel: Some(100.0),
                tires: None,
            },
            laps: Vec::new(),
            refuels: if fuel > 0.0 { vec![refuel] } else { Vec::new() },
        }),
        tires: Some(ResultTires {
            changes: if tires { vec![change] } else { Vec::new() },
            penalty_s: 0.0,
            worn_laps: 0,
            wrong_type_laps: 0,
        }),
        ..entry
    }
}

#[test]
fn a_pit_stop_counts_if_it_did_the_car_good() {
    let club = Club::new();
    let two = |anna: ResultEntry, ben: ResultEntry| with_events(vec![anna, ben], Vec::new());
    let (a, b) = (driven(1, 1, 6.0), driven(2, 2, 6.5));
    let slow = |entry: &ResultEntry| stopped(entry.clone(), 8.0, 80.0, false);
    club.like(4, &two(slow(&a), slow(&b)));
    // A stop-and-go and a splash of fuel are quick, but no such stop.
    club.like(1, &two(a.clone(), stopped(b.clone(), 1.2, 0.0, false)));
    club.like(1, &two(a.clone(), stopped(b.clone(), 1.5, 49.9, false)));
    club.like(1, &two(a.clone(), stopped(b.clone(), 4.2, 0.0, true)));
    assert_eq!(club.of("fastest_pit_stop"), [], "nine stops");
    let half = stopped(a.clone(), 3.456, 50.0, false);
    club.like(1, &two(half.clone(), b.clone()));
    let fact = FunFact::FastestPitStop {
        who: anna(),
        day: day("2026-10-08"),
        stood_s: 3.456,
        fuel: 50,
        tires: false,
    };
    assert_eq!(club.of("fastest_pit_stop"), [fact]);
    club.like(1, &two(a.clone(), stopped(b.clone(), 3.456, 0.0, true)));
    assert_eq!(club.of("fastest_pit_stop"), [], "two as fast");
    // The fastest of a stand-in: nobody else is told to be it.
    let mut guest = stopped(b, 3.0, 60.0, true);
    guest.driver = Some(called(3, "Guest 2"));
    club.like(1, &two(a, guest));
    assert_eq!(club.of("fastest_pit_stop"), []);
}

/// `entry` that refuelled and has `left` percent after its last lap.
fn with_fuel(entry: ResultEntry, left: f64) -> ResultEntry {
    let mut entry = stopped(entry, 5.0, 60.0, false);
    let ends = entry.timed_laps.iter().map(|lap| lap.end_s);
    let count = entry.timed_laps.len();
    let laps = ends.enumerate().map(|(lap, at_s)| ResultLapLevel {
        at_s,
        fuel: Some(left + (count - 1 - lap) as f64),
        tires: None,
        pace: None,
    });
    let mut laps: Vec<_> = laps.collect();
    // A lap that did not count, after the finish.
    laps.push(ResultLapLevel {
        at_s: 99.0,
        fuel: Some(0.1),
        tires: None,
        pace: None,
    });
    entry.levels.as_mut().unwrap().laps = laps;
    entry
}

#[test]
fn an_almost_empty_tank_is_one_at_the_finish_that_never_ran_dry() {
    let club = Club::new();
    let two = |anna: f64, ben: f64, events: Vec<ResultEvent>| {
        let entries = vec![
            with_fuel(driven(1, 1, 6.0), anna),
            with_fuel(driven(2, 2, 6.5), ben),
        ];
        with_events(entries, events)
    };
    club.like(4, &two(20.0, 5.1, Vec::new()));
    club.like(
        1,
        &two(1.24, 0.3, vec![event(Event::FuelEmpty, 60.0, Some(2))]),
    );
    assert_eq!(club.of("last_drop"), [], "nine finishes");
    // Empty is not almost empty.
    club.like(1, &two(30.0, 0.0, Vec::new()));
    let fact = |on: &str| FunFact::LastDrop {
        who: anna(),
        day: day(on),
        heat: false,
        percent: 1.2,
    };
    assert_eq!(club.of("last_drop"), [fact("2026-10-05")]);
    club.like(1, &two(1.2, 9.0, Vec::new()));
    let both = [fact("2026-10-05"), fact("2026-10-07")];
    assert_eq!(club.of("last_drop"), both);
    // A race so short that nobody had to refuel, and one given up.
    let mut short = two(0.5, 9.0, Vec::new());
    let levels = short.entries[0].levels.as_mut().unwrap();
    levels.refuels.clear();
    club.like(1, &short);
    let mut ended = two(0.5, 9.0, Vec::new());
    ended.entries[0].finished = false;
    club.like(1, &ended);
    assert_eq!(club.of("last_drop"), both);
}

#[test]
fn the_rain_king_won_most_races_it_rained_in() {
    let club = Club::new();
    let rain = |winner: i64| {
        let entries = vec![driven(1, winner, 6.0), driven(2, 3 - winner, 6.5)];
        let rain = vec![ResultRain {
            from_s: 10.0,
            to_s: None,
        }];
        RaceResult {
            rain,
            ..with_events(entries, Vec::new())
        }
    };
    club.like(5, &plain());
    club.like(3, &rain(1));
    club.like(1, &rain(2));
    assert_eq!(club.of("rain_king"), [], "four in the rain");
    club.like(1, &rain(2));
    let fact = FunFact::RainKing {
        driver: driver(1),
        wins: 3,
        races: 5,
    };
    assert_eq!(club.of("rain_king"), [fact]);
    // The place as in the result, so without whoever was disqualified.
    let mut out = rain(1);
    out.entries[0].disqualified = true;
    out.entries[0].position = 2;
    out.entries[1].position = 1;
    club.like(1, &out);
    assert_eq!(club.of("rain_king"), [], "both three");
}

#[test]
fn results_of_elsewhere_tell_nothing_of_it() {
    let club = Club::new();
    let mut result = plain();
    result.events.extend(leads(9));
    club.like(1, &result);
    let mut saved = club.track.db.results().unwrap().remove(0);
    assert!(crate::race_moments::race_moments(&saved).is_some());
    saved.imported = true;
    assert_eq!(crate::race_moments::race_moments(&saved), None);
    saved.imported = false;
    saved.past = Some(crate::results::Past {
        import: 1,
        records_from_ms: None,
    });
    assert_eq!(crate::race_moments::race_moments(&saved), None);
    saved.past = None;
    saved.result.kind = ResultKind::Practice;
    assert_eq!(crate::race_moments::race_moments(&saved), None);
}
