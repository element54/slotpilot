use super::tests::{Club, DAY, HOUR, on_lane, timed};
use super::*;
use crate::activity::tests::run;
use crate::calendar::tests::at;
use crate::calendar::utc_text;
use crate::results::ResultKind;

impl Club {
    fn questions(&self, kind: &str) -> Vec<Quiz> {
        self.with(|source| {
            let found = fun_facts(source).into_iter();
            found
                .filter(|found| found.kind == kind)
                .filter_map(|found| found.quiz)
                .collect()
        })
    }
}

fn names(quiz: &Quiz) -> Vec<&str> {
    let names = quiz.answers.iter().map(|answer| match answer {
        QuizAnswer::Driver { driver } => driver.name.as_str(),
        other => panic!("{other:?}"),
    });
    names.collect()
}

/// Four who race each other, Anna winning three in a row and once more.
fn club() -> Club {
    let club = Club::new();
    let race = |who: [i64; 4]| {
        let entries = (1..)
            .zip(who)
            .map(|(place, who)| timed(place, who, 30, 6.0));
        entries.collect::<Vec<_>>()
    };
    club.races("2026-11-01T18:00:00Z", 3, DAY, &race([1, 2, 3, 4]));
    club.races("2026-11-05T18:00:00Z", 2, DAY, &race([2, 1, 3, 4]));
    club
}

#[test]
fn wrong_answers_are_others_who_raced_enough() {
    let mut club = club();
    let quizzes = club.questions("winning_streak");
    let [quiz] = &quizzes[..] else {
        panic!("{quizzes:?}");
    };
    assert!(matches!(&quiz.fact, FunFact::WinningStreak { driver, .. } if driver.id == 1));
    let mut all = names(quiz);
    assert_eq!(all[quiz.right], "Anna");
    all.sort_unstable();
    assert_eq!(all, ["Anna", "Ben", "Cleo", "Dora"]);
    // The same all day, so on all displays, and not in the same place
    // every day.
    let evening = club.now + 6 * HOUR;
    let noon = std::mem::replace(&mut club.now, evening);
    assert_eq!(club.questions("winning_streak"), quizzes);
    let places: std::collections::BTreeSet<usize> = (0..20)
        .map(|days| {
            club.now = noon + days * DAY;
            club.questions("winning_streak")[0].right
        })
        .collect();
    assert_eq!(places, (0..4).collect());
}

#[test]
fn a_question_needs_two_wrong_answers() {
    let club = Club::new();
    let entries = [1, 2].map(|who| timed(who as usize, who, 40, 6.0));
    club.races("2026-11-01T18:00:00Z", 4, DAY, &entries);
    // Cleo raced twice.
    let mut cleo = timed(3, 3, 60, 6.0);
    let race = |third: crate::results::ResultEntry| {
        let mut entries = entries.to_vec();
        entries.push(third);
        entries
    };
    club.races("2026-11-10T18:00:00Z", 2, DAY, &race(cleo.clone()));
    assert_eq!(club.of("winning_streak").len(), 1);
    assert_eq!(club.questions("winning_streak"), []);
    // The third time makes three answers.
    cleo.laps = 10;
    cleo.lap_times_s.truncate(10);
    club.races("2026-11-13T18:00:00Z", 1, DAY, &race(cleo));
    let quizzes = club.questions("winning_streak");
    assert_eq!(quizzes[0].answers.len(), 3);
}

#[test]
fn a_stand_in_is_no_answer() {
    let club = club();
    let mut guest = timed(2, 5, 60, 6.0);
    guest.driver = Some(super::tests::called(5, "Guest 1"));
    let anna = [timed(1, 1, 60, 6.0), guest];
    club.races("2026-11-15T18:00:00Z", 4, DAY, &anna);
    let quizzes = club.questions("winning_streak");
    assert!(!names(&quizzes[0]).contains(&"Guest 1"));
}

#[test]
fn numbers_lie_around_the_right_one_and_lanes_are_of_the_track() {
    let club = Club::new();
    // 60 races of 4 on lanes 1 to 4, most laps on lane 2: 60 * 100 laps.
    let entries: Vec<_> = (1..=4)
        .map(|lane| {
            let laps = if lane == 2 { 40 } else { 20 };
            on_lane(lane, timed(lane, lane as i64, laps, 6.0))
        })
        .collect();
    for week in 0..10 {
        let from = at("2026-09-04T16:00:00Z") + week * 7 * DAY;
        club.races(&utc_text(from), 6, 1_800, &entries);
    }
    let lane = &club.questions("most_driven_lane")[0];
    assert_eq!(lane.answers[lane.right], QuizAnswer::Lane { lane: 2 });
    assert_eq!(lane.answers.len(), 4);
    let time = &club.questions("driving_time")[0];
    let numbers: Vec<f64> = (time.answers.iter())
        .map(|answer| match answer {
            QuizAnswer::Number { value } => *value,
            other => panic!("{other:?}"),
        })
        .collect();
    // 6,000 laps of 6 s.
    assert_eq!(numbers[time.right], 36_000.0);
    assert!(numbers.windows(2).all(|pair| pair[1] >= pair[0] * 1.59));
    // What has several answers, or tells too little, asks nothing.
    assert!(!club.of("sixty_seconds").is_empty());
    assert_eq!(club.questions("sixty_seconds"), []);
}

#[test]
fn whoever_reacted_as_fast_in_qualifying_is_no_wrong_answer() {
    use crate::results::ResultEventKind;
    let club = Club::new();
    let mut entries: Vec<_> = (1..=4)
        .map(|who| timed(who as usize, who, 30, 6.0))
        .collect();
    for (index, entry) in entries.iter_mut().enumerate() {
        entry.reaction_s = Some(0.4 + index as f64 / 10.0);
    }
    let race = |started: i64, entries: &[crate::results::ResultEntry]| {
        let mut result = run(ResultKind::Race, &utc_text(started), entries.to_vec());
        let start = r#"{"kind":"start","at_s":0.0,"lap":1,"lane":null,"time_s":null,
            "duration_s":null,"position":null}"#;
        result.events = vec![serde_json::from_str(start).unwrap()];
        assert_eq!(result.events[0].kind, ResultEventKind::Start);
        result
    };
    let begin = at("2026-11-01T18:00:00Z");
    for index in 0..6 {
        let mut entries = entries.clone();
        entries[0].reaction_s = Some(0.4 + index as f64 / 1_000.0);
        club.save(&race(begin + index * DAY, &entries));
    }
    let quiz = &club.questions("fastest_reaction")[0];
    assert_eq!((names(quiz)[quiz.right], quiz.answers.len()), ("Anna", 4));
    // Ben was faster in qualifying.
    let mut qualifying = race(begin + 9 * DAY, &entries);
    qualifying.kind = ResultKind::Qualifying;
    qualifying.entries[1].reaction_s = Some(0.3);
    club.save(&qualifying);
    let quiz = &club.questions("fastest_reaction")[0];
    assert_eq!(quiz.answers.len(), 3);
    assert!(!names(quiz).contains(&"Ben"));
}
