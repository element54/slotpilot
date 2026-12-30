use super::*;
use crate::calendar::tests::{at, berlin, day};
use crate::db::Database;
use crate::lap_log::{
    DriveState, DrivenLap, FreeLap, FreeLaps, LAP_ROWS_STEP, LapFilter, LapNotes, LapStint,
    LapTotals,
};
use crate::results::tests::sample;
use crate::results::{RaceResult, ResultEntry, ResultHeat, ResultId, ResultRound, ResultTeam};
use crate::statistics::{overview, run_facts};

/// An evening in winter, 19:00 at the track.
pub(crate) const EVENING: &str = "2026-12-06T18:00:00Z";

const NAMES: [&str; 12] = [
    "Anna", "Ben", "Cleo", "Dora", "Emil", "Finn", "Gina", "Hugo", "Ida", "Jan", "Kim", "Leo",
];

/// Driver 1 is Anna, 2 Ben and so on.
pub(crate) fn driver(id: i64) -> ResultDriver {
    let name = NAMES[id as usize - 1];
    ResultDriver {
        id,
        name: name.to_owned(),
        short_name: format!("{name}X")[..3].to_uppercase(),
        birth_year: None,
    }
}

/// `who` on the lane of the place `place` with laps of 6 s, as many as
/// `laps`.
pub(crate) fn entry(place: usize, who: i64, laps: usize) -> ResultEntry {
    ResultEntry {
        position: place,
        lane: Some(place),
        driver: Some(driver(who)),
        car: None,
        laps,
        time_s: Some(6.0 * laps as f64),
        lap_times_s: vec![6.0; laps],
        ..sample().entries[0].clone()
    }
}

/// A race won by the first of `who`, with ten laps each.
pub(crate) fn race(started_at: &str, who: &[i64]) -> RaceResult {
    let entries = (1..).zip(who).map(|(place, &who)| entry(place, who, 10));
    run(ResultKind::Race, started_at, entries.collect())
}

pub(crate) fn run(kind: ResultKind, started_at: &str, entries: Vec<ResultEntry>) -> RaceResult {
    RaceResult {
        kind,
        started_at: started_at.to_owned(),
        ended_at: utc_text(at(started_at) + 600),
        entries,
        events: Vec::new(),
        ..sample()
    }
}

/// A race in heats: the first heat an hour before the second, and the
/// overall result.
pub(crate) fn meeting(starts: &[&str], who: &[i64]) -> Vec<RaceResult> {
    let heat = |(index, started_at): (usize, &&str)| RaceResult {
        kind: ResultKind::Heat,
        heat: Some(ResultHeat {
            number: index + 1,
            round: ResultRound::Heats,
        }),
        ..race(started_at, who)
    };
    let mut results: Vec<_> = starts.iter().enumerate().map(heat).collect();
    let mut overall = race(starts[0], who);
    overall.kind = ResultKind::Meeting;
    for entry in &mut overall.entries {
        entry.lane = None;
        entry.laps *= starts.len();
        entry.time_s = entry.time_s.map(|time| time * starts.len() as f64);
        entry.lap_times_s.clear();
    }
    results.push(overall);
    results
}

/// The laps of `result` one after the other from its start on lanes of
/// `lengths` mm.
fn notes(result: &RaceResult, lengths: &[Option<u32>]) -> LapNotes {
    let begun = at(&result.started_at) * 1_000;
    let stints = result.entries.iter().enumerate().map(|(index, entry)| {
        let mut clock = 0;
        let laps = entry.lap_times_s.iter().enumerate().map(|(index, time)| {
            let time = (time * 1_000.0) as u64;
            clock += time;
            DrivenLap {
                number: index + 1,
                time_ms: Some(time),
                clock_ms: Some(clock),
                ended_ms: Some(begun + clock as i64),
                ..DrivenLap::default()
            }
        });
        LapStint {
            entry: index + 1,
            lane: entry.lane,
            driver: entry.driver.as_ref().map(|driver| driver.id),
            laps: laps.collect(),
            ..LapStint::default()
        }
    });
    LapNotes {
        lane_lengths_mm: lengths.to_vec(),
        stints: stints.collect(),
        passes: Vec::new(),
    }
}

pub(crate) struct Track {
    pub db: Database,
    /// Its clocks. The database goes by those of the computer for the days
    /// of laps deleted, so tests of these take the same.
    pub time: LocalTime,
    pub lengths: LaneLengths,
}

pub(crate) const LANES: [Option<u32>; 4] = [Some(10_000), Some(12_000), Some(14_000), None];

impl Track {
    /// With lanes of 10, 12 and 14 m, and one never measured.
    pub fn new() -> Self {
        Self {
            db: Database::open_in_memory().unwrap(),
            time: berlin(),
            lengths: [("home".to_owned(), LANES.to_vec())].into_iter().collect(),
        }
    }

    /// The same by the clocks of this computer.
    fn on_this_computer() -> Self {
        Self {
            time: LocalTime::of_this_computer(),
            ..Self::new()
        }
    }

    pub fn save_on(&self, run: &str, result: &RaceResult, lengths: &[Option<u32>]) -> ResultId {
        let noted = notes(result, lengths);
        let saved = self.db.save_run_result(run, result, Some(&noted)).unwrap();
        saved.laps.unwrap();
        saved.id
    }

    pub fn save(&self, run: &str, result: &RaceResult) -> ResultId {
        self.save_on(run, result, &LANES)
    }

    /// Races won by the first of each, a day apart from the first of March.
    fn races(&self, races: &[&[i64]]) {
        for (index, who) in races.iter().enumerate() {
            let started_at = format!("2026-03-{:02}T18:00:00Z", index + 1);
            self.save(&format!("race-{index}"), &race(&started_at, who));
        }
    }

    /// Laps on lane 1, ended at each of `ends`.
    pub fn free(&self, ends: &[&str]) {
        for end in ends {
            let lap = FreeLap {
                lane: 1,
                ended_ms: at(end) * 1_000,
                time_ms: 6_000,
                device: None,
            };
            let free = FreeLaps {
                track: ("home".into(), "Home".into()),
                lane_lengths_mm: LANES.to_vec(),
                laps: vec![lap],
                passes: Vec::new(),
            };
            self.db.log_free_laps(&free).unwrap();
        }
    }

    pub fn source(&self) -> ActivitySource {
        let laps = self.db.lap_sums(&self.time).unwrap();
        let facts = run_facts(
            &self.db.results().unwrap(),
            50,
            &laps.usual,
            &crate::OwnTracks::default(),
        );
        ActivitySource::new(Arc::new(facts), laps, &self.time)
    }

    fn ask(&self, query: &ActivityQuery) -> Activity {
        self.source().activity(query, &self.lengths, &self.time)
    }

    /// Of `period` at `now`.
    fn of(&self, period: Period, now: &str) -> Activity {
        let (from, to) = period.instants(at(now), &self.time);
        self.ask(&ActivityQuery {
            filter: StatisticsFilter {
                from: Some(from),
                to,
                ..StatisticsFilter::default()
            },
            period: Some(period),
            now: at(now),
        })
    }

    fn all(&self) -> Activity {
        self.filtered(StatisticsFilter::default())
    }

    fn filtered(&self, filter: StatisticsFilter) -> Activity {
        self.ask(&ActivityQuery {
            filter,
            period: None,
            now: at("2026-12-24T12:00:00Z"),
        })
    }
}

fn series(runs: &[&str]) -> StatisticsFilter {
    StatisticsFilter {
        runs: Some(runs.iter().map(|&run| run.to_owned()).collect()),
        ..StatisticsFilter::default()
    }
}

/// Laps, races, race days and drivers.
fn numbers(totals: &Totals) -> (u64, usize, usize, usize) {
    (totals.laps, totals.races, totals.race_days, totals.drivers)
}

fn metres(distance: &Distance) -> (Option<u64>, bool, u64) {
    let mm = distance.mm.map(|mm| mm / 1_000);
    (mm, distance.approximate, distance.laps_without)
}

fn points(course: &Course) -> Vec<(&str, u64, u64, u64)> {
    let points = course.points.iter();
    points
        .map(|p| (p.period.as_str(), p.training, p.races, p.free))
        .collect()
}

#[test]
fn nothing_driven_is_nothing_to_tell() {
    let track = Track::new();
    let all = track.all();
    assert_eq!(numbers(&all.totals), (0, 0, 0, 0));
    assert_eq!(metres(&all.totals.distance), (Some(0), false, 0));
    assert_eq!(all.before, None);
    assert_eq!(all.course.points, []);
    assert_eq!(all.busiest_day, None);
    assert_eq!((all.most_starters, all.closest_finish), (None, None));
    let year = track.of(Period::ThisYear, "2026-12-24T12:00:00Z");
    assert_eq!(numbers(&year.before.unwrap().totals), (0, 0, 0, 0));
    assert_eq!(year.course.points, []);
}

#[test]
fn the_track_counts_every_lap_and_a_driver_those_of_the_results() {
    let track = Track::new();
    // Anna loses three laps, which stay laps of the track.
    let mut penalised = race(EVENING, &[1, 2]);
    penalised.entries[0].laps = 7;
    track.save("race", &penalised);
    // Known only as a number, on no known lane.
    let mut counted = run(ResultKind::Race, EVENING, vec![entry(1, 1, 0)]);
    counted.entries[0].laps = 30;
    counted.entries[0].lane = None;
    track.save("numbers", &counted);
    let training = vec![entry(1, 3, 5)];
    track.save("practice", &run(ResultKind::Practice, EVENING, training));
    let qualifying = vec![entry(1, 1, 4)];
    track.save("quali", &run(ResultKind::Qualifying, EVENING, qualifying));
    let discarded = race(EVENING, &[4, 1]);
    let kept = track.db.forget_run(
        "gone",
        DriveState::Discarded,
        Some((&discarded, &notes(&discarded, &LANES))),
    );
    kept.unwrap().laps.unwrap();
    let deleted = track.save("deleted", &race(EVENING, &[5]));
    track.db.delete_result(deleted).unwrap();
    track.free(&["2026-12-06T20:00:00Z", "2026-12-06T20:00:06Z"]);

    let all = track.all();
    // 20 + 30 + 5 + 4 + 20 + 10 + 2.
    assert_eq!(numbers(&all.totals), (91, 2, 1, 3));
    assert_eq!(points(&all.course), [("2026-12", 9, 80, 2)]);
    let laps: Vec<_> = (all.most_laps.iter())
        .map(|row| (row.place, row.driver.name.as_str(), row.laps))
        .collect();
    assert_eq!(laps, [(1, "Anna", 41), (2, "Ben", 10), (3, "Cleo", 5)]);
    // Lane 1: 10 + 5 + 4 + 10 + 10 + 2 laps of 10 m, lane 2: 20 of 12 m,
    // and 30 of the mean, 12 m.
    assert_eq!(metres(&all.totals.distance), (Some(1_010), true, 0));
    assert_eq!(metres(&all.most_laps[0].distance), (Some(470), true, 0));
    assert_eq!(metres(&all.most_laps[1].distance), (Some(120), false, 0));
    assert_eq!(
        all.busiest_day,
        Some(BusiestDay {
            day: day("2026-12-06"),
            laps: 91
        })
    );
}

#[test]
fn laps_count_by_when_they_ended_and_runs_by_when_they_began() {
    let track = Track::new();
    // Five laps before midnight of the new year there, one at midnight and
    // four after.
    track.save("race", &race("2026-12-31T22:59:24Z", &[1]));
    let new = track.of(Period::ThisYear, "2027-01-01T12:00:00Z");
    // The lap that ended at midnight is of the new day.
    assert_eq!(numbers(&new.totals), (5, 0, 0, 0));
    let last = track.of(Period::LastYear, "2027-01-01T12:00:00Z");
    assert_eq!(numbers(&last.totals), (5, 1, 1, 1));
    assert_eq!(last.most_laps[0].laps, 10);
    assert_eq!(points(&last.course), [("2026-12", 0, 5, 0)]);
    assert_eq!(points(&new.course), [("2027-01", 0, 5, 0)]);
    let days = |days: Days| (days.first.unwrap(), days.last.unwrap());
    assert_eq!(days(last.days), (day("2026-01-01"), day("2026-12-31")));
    assert_eq!(days(new.days), (day("2027-01-01"), day("2027-01-01")));
    // One day of the year has begun, so one of the year before counts.
    let before = new.before.unwrap();
    assert_eq!(days(before.days), (day("2026-01-01"), day("2026-01-01")));
}

#[test]
fn days_are_as_long_as_the_clocks_make_them() {
    let track = Track::new();
    // The 25 hours of 2026-10-25, and a lap either side.
    track.free(&[
        "2026-10-24T21:59:59Z",
        "2026-10-24T22:00:00Z",
        "2026-10-25T22:59:59Z",
        "2026-10-25T23:00:00Z",
        "2026-10-31T22:59:59Z",
        "2026-10-31T23:00:00Z",
    ]);
    let october = track.of(Period::LastMonth, "2026-11-10T12:00:00Z");
    assert_eq!(october.totals.laps, 5);
    let busiest = october.busiest_day.unwrap();
    assert_eq!((busiest.day, busiest.laps), (day("2026-10-25"), 2));
}

#[test]
fn a_period_is_compared_with_as_much_of_the_one_before() {
    let track = Track::new();
    for (index, date) in [
        "2027-02-28",
        "2028-01-31",
        "2028-02-01",
        "2028-02-28",
        "2028-02-29",
        "2028-03-01",
        "2028-03-29",
    ]
    .iter()
    .enumerate()
    {
        track.save(
            &format!("run-{index}"),
            &race(&format!("{date}T18:00:00Z"), &[1, 2]),
        );
    }
    let races = |activity: Activity| {
        let before = activity.before.unwrap();
        let days = (
            before.days.first.unwrap().to_string(),
            before.days.last.unwrap().to_string(),
        );
        (activity.totals.races, before.totals.races, days)
    };
    let expect =
        |now, before, first: &str, last: &str| (now, before, (first.to_owned(), last.to_owned()));
    // 29 days of March against the 29 of February in a leap year.
    assert_eq!(
        races(track.of(Period::ThisMonth, "2028-03-29T20:00:00Z")),
        expect(2, 3, "2028-02-01", "2028-02-29")
    );
    // 28 days, without the leap day.
    assert_eq!(
        races(track.of(Period::ThisMonth, "2028-03-28T20:00:00Z")),
        expect(2, 2, "2028-02-01", "2028-02-28")
    );
    assert_eq!(
        races(track.of(Period::LastMonth, "2028-03-28T20:00:00Z")),
        expect(3, 1, "2028-01-01", "2028-01-31")
    );
    // 60 days with the leap day, to the first of March the year before.
    assert_eq!(
        races(track.of(Period::ThisYear, "2028-02-29T20:00:00Z")),
        expect(6, 1, "2027-01-01", "2027-03-01")
    );
    let custom = |from: &str, to: Option<&str>, now: &str| {
        track.ask(&ActivityQuery {
            filter: StatisticsFilter {
                from: Some(from.to_owned()),
                to: to.map(str::to_owned),
                ..StatisticsFilter::default()
            },
            period: None,
            now: at(now),
        })
    };
    // Whole days there: 29 February and 1 March, and the two before.
    let two_days = custom(
        "2028-02-28T23:00:00Z",
        Some("2028-03-01T23:00:00Z"),
        "2028-04-01T12:00:00Z",
    );
    assert_eq!(races(two_days), expect(2, 1, "2028-02-27", "2028-02-28"));
    // The same while its first day runs: one day of the two before.
    let running = custom(
        "2028-02-28T23:00:00Z",
        Some("2028-03-01T23:00:00Z"),
        "2028-02-29T12:00:00Z",
    );
    assert_eq!(races(running), expect(2, 0, "2028-02-27", "2028-02-27"));
    // Over the change of the clocks on 2028-03-26, whole days all the same.
    let march = custom("2028-03-25T23:00:00Z", None, "2028-03-29T20:00:00Z");
    assert_eq!(races(march), expect(1, 0, "2028-03-22", "2028-03-25"));
    // An hour, and the one before.
    let hours = custom(
        "2028-03-01T18:30:00Z",
        Some("2028-03-01T19:30:00Z"),
        "2028-04-01T12:00:00Z",
    );
    assert_eq!(races(hours), expect(0, 1, "2028-03-01", "2028-03-01"));
    // Nothing of it has passed, it ends before it begins, or has no begin.
    for (from, to) in [
        ("2028-05-01T00:00:00Z", None),
        ("2028-03-01T00:00:00Z", Some("2028-02-01T00:00:00Z")),
    ] {
        assert_eq!(custom(from, to, "2028-04-01T12:00:00Z").before, None);
    }
    assert_eq!(track.all().before, None);
}

#[test]
fn the_way_takes_the_length_then_else_todays_else_the_mean() {
    let mut track = Track::new();
    let kilometres = |track: &Track| {
        let all = track.all();
        assert_eq!(all.totals.distance, all.most_laps[0].distance);
        metres(&all.totals.distance)
    };
    // 20 m then, whatever the lane is today.
    let one = race(EVENING, &[1]);
    track.save_on("then", &one, &[Some(20_000)]);
    assert_eq!(kilometres(&track), (Some(200), false, 0));
    // Not known then: 10 m today.
    track.save_on("today", &one, &[]);
    assert_eq!(kilometres(&track), (Some(300), false, 0));
    // Lane 4 was never measured, and lane 5 is no longer there: 12 m, the
    // mean of the others.
    for lane in [4, 5] {
        let mut result = one.clone();
        result.entries[0].lane = Some(lane);
        track.save_on(&format!("mean {lane}"), &result, &[]);
    }
    assert_eq!(kilometres(&track), (Some(540), true, 0));
    // The mean of then, if the log has one: 16 m.
    let mut nowhere = one.clone();
    nowhere.entries[0].lane = None;
    track.save_on("mean then", &nowhere, &[Some(15_000), None, Some(17_000)]);
    assert_eq!(kilometres(&track), (Some(700), true, 0));
    // Without any length, only what was known then.
    track.lengths = LaneLengths::default();
    assert_eq!(kilometres(&track), (Some(360), true, 30));

    let unknown = Track {
        lengths: [("home".to_owned(), vec![None, None])]
            .into_iter()
            .collect(),
        ..Track::new()
    };
    unknown.save_on("run", &one, &[]);
    assert_eq!(kilometres(&unknown), (None, false, 10));
}

#[test]
fn laps_deleted_stay_in_the_totals() {
    let track = Track::on_this_computer();
    track.save("race", &race(EVENING, &[1, 2]));
    track.save("other", &race("2026-12-07T18:00:00Z", &[1, 2, 3]));
    track.save_on("unmeasured", &race("2026-12-08T18:00:00Z", &[3]), &[]);
    let mut discarded = race(EVENING, &[3]);
    discarded.kind = ResultKind::Qualifying;
    discarded.entries[0].lane = Some(3);
    let noted = notes(&discarded, &LANES);
    let kept = track
        .db
        .forget_run("race", DriveState::Discarded, Some((&discarded, &noted)));
    kept.unwrap().laps.unwrap();
    track.save("race", &race(EVENING, &[1, 2]));
    track.free(&["2026-12-06T21:00:00Z"]);
    let before = track.all();
    let of_series = track.filtered(series(&["race", "other"]));
    let gone = |from: &str, to: &str| {
        let gone = (track.db).delete_laps(at(from) * 1_000, at(to) * 1_000, 10_000);
        gone.unwrap().unwrap()
    };
    let (from, to) = ("2026-12-06T00:00:00Z", "2026-12-07T00:00:00Z");
    assert_eq!(gone(from, to).laps, 50);
    assert_eq!(gone(from, to).laps, 1);
    assert_eq!(track.all(), before);
    let day_only = track.filtered(StatisticsFilter {
        from: Some("2026-12-05T23:00:00Z".to_owned()),
        to: Some("2026-12-06T23:00:00Z".to_owned()),
        track: Some("home".to_owned()),
        ..StatisticsFilter::default()
    });
    assert_eq!(day_only.totals.laps, 51);
    // The day totals do not tell the runs of a series; its results have
    // the laps that counted, not those thrown away.
    let after = track.filtered(series(&["race", "other"]));
    assert_eq!(of_series.totals.laps, 80);
    assert_eq!(after.totals.laps, 50);
    assert_eq!(metres(&after.totals.distance), (Some(580), false, 0));
    assert_eq!(after.most_laps, of_series.most_laps);
    // Of those whose length was not known, today's counts here too.
    gone("2026-12-08T00:00:00Z", "2026-12-09T00:00:00Z");
    assert_eq!(track.all(), before);
}

#[test]
fn only_what_was_driven_on_this_track_counts() {
    let track = Track::new();
    track.save("here", &race(EVENING, &[1, 2]));
    // On the simulator, also a race in heats, whose overall result is left
    // out of the log like any.
    for (index, result) in meeting(&["2026-12-10T18:00:00Z"], &[1, 2, 3])
        .iter()
        .chain([&race("2026-12-09T18:00:00Z", &[1, 2, 3])])
        .enumerate()
    {
        let run = if index < 2 {
            "simulated heats"
        } else {
            "simulated"
        };
        track.db.save_run_result(run, result, None).unwrap();
    }
    // Of another installation, on a track of the same id.
    let foreign = race("2026-12-08T18:00:00Z", &[1, 2, 3, 4]);
    track.db.save_imported_result("foreign", &foreign).unwrap();
    while track.db.take_over_results(1_000, |_| false).unwrap().more {}
    let all = track.all();
    assert_eq!(numbers(&all.totals), (20, 1, 1, 2));
    assert_eq!(all.most_starters.unwrap().starters, 2);
    assert_eq!(all.most_race_days[0].races, 1);
    assert_eq!(all.winning_streaks, []);
    // On another track nothing was driven.
    let other = track.filtered(StatisticsFilter {
        track: Some("foreign:Home".to_owned()),
        ..StatisticsFilter::default()
    });
    assert_eq!(numbers(&other.totals), (0, 0, 0, 0));
}

#[test]
fn a_race_in_heats_is_one_race_on_the_days_of_its_heats() {
    let track = Track::new();
    for result in meeting(&["2026-12-06T22:30:00Z", "2026-12-06T23:30:00Z"], &[1, 2]) {
        track.save("heats", &result);
    }
    let all = track.all();
    // Its overall result repeats the laps of the heats.
    assert_eq!(numbers(&all.totals), (40, 1, 2, 2));
    assert_eq!(all.most_laps[0].laps, 20);
    let days = &all.most_race_days[0];
    assert_eq!((days.race_days, days.races), (2, 1));
    let tomorrow = track.filtered(StatisticsFilter {
        from: Some("2026-12-06T23:00:00Z".to_owned()),
        ..StatisticsFilter::default()
    });
    assert_eq!(numbers(&tomorrow.totals), (20, 0, 1, 2));
    // Heats of a race never ended as a whole were a race day too.
    let track = Track::new();
    track.save("heats", &meeting(&[EVENING], &[1, 2])[0]);
    assert_eq!(numbers(&track.all().totals), (20, 0, 1, 2));
}

#[test]
fn a_series_counts_its_runs_alone() {
    let track = Track::new();
    track.save("cup", &race(EVENING, &[1, 2]));
    track.save("other", &race(EVENING, &[3, 4, 5]));
    track.free(&["2026-12-06T21:00:00Z"]);
    let cup = track.filtered(series(&["cup"]));
    assert_eq!(numbers(&cup.totals), (20, 1, 1, 2));
    assert_eq!(points(&cup.course), [("2026-12", 0, 20, 0)]);
    assert_eq!(cup.most_starters.unwrap().starters, 2);
    assert_eq!(numbers(&track.filtered(series(&[])).totals), (0, 0, 0, 0));
}

#[test]
fn the_course_goes_by_month_and_after_three_years_by_year() {
    let track = Track::new();
    track.free(&["2024-01-15T12:00:00Z", "2024-04-15T12:00:00Z"]);
    let all = track.all();
    assert_eq!(all.course.unit, Unit::Month);
    assert_eq!(
        points(&all.course),
        [
            ("2024-01", 0, 0, 1),
            ("2024-02", 0, 0, 0),
            ("2024-03", 0, 0, 0),
            ("2024-04", 0, 0, 1)
        ]
    );
    // Not before the first lap ever, and until today.
    let year = track.of(Period::ThisYear, "2024-05-01T12:00:00Z");
    assert_eq!(year.course.points.len(), 5);
    let next = track.of(Period::ThisYear, "2025-02-01T12:00:00Z");
    assert_eq!(
        points(&next.course),
        [("2025-01", 0, 0, 0), ("2025-02", 0, 0, 0)]
    );
    let long_ago = track.filtered(StatisticsFilter {
        from: Some("1999-12-31T23:00:00Z".to_owned()),
        to: Some("2024-06-30T22:00:00Z".to_owned()),
        ..StatisticsFilter::default()
    });
    assert_eq!(long_ago.course.points.len(), 6);
    assert_eq!(long_ago.course.points[0].period, "2024-01");
    // 36 months are three years, one more is more.
    track.free(&["2026-12-15T12:00:00Z"]);
    assert_eq!(track.all().course.points.len(), 36);
    track.free(&["2027-01-15T12:00:00Z"]);
    let all = track.all();
    assert_eq!(all.course.unit, Unit::Year);
    assert_eq!(
        points(&all.course),
        [
            ("2024", 0, 0, 2),
            ("2025", 0, 0, 0),
            ("2026", 0, 0, 1),
            ("2027", 0, 0, 1)
        ]
    );
    // A clock that was wrong.
    track.free(&["9000-01-15T12:00:00Z"]);
    assert_eq!(track.all().course.points.len(), 4);
}

#[test]
fn equal_numbers_share_a_place_and_go_by_name() {
    let track = Track::new();
    // Twelve drivers: the first three have a day more, Anna another.
    track.races(&[
        &[12, 11, 10, 9],
        &[8, 7, 6, 5],
        &[4, 3, 2, 1],
        &[1, 2, 3],
        &[1],
    ]);
    let all = track.all();
    let days: Vec<_> = (all.most_race_days.iter())
        .map(|row| (row.place, row.driver.name.as_str(), row.race_days))
        .collect();
    assert_eq!(
        days,
        [
            (1, "Anna", 3),
            (2, "Ben", 2),
            (2, "Cleo", 2),
            (4, "Dora", 1),
            (4, "Emil", 1),
            (4, "Finn", 1),
            (4, "Gina", 1),
            (4, "Hugo", 1),
            (4, "Ida", 1),
            (4, "Jan", 1),
        ]
    );
    assert_eq!(all.totals.drivers, 12);
}

#[test]
fn a_winning_streak_goes_over_the_races_a_driver_took_part_in() {
    let track = Track::new();
    let streaks = |track: &Track| -> Vec<(usize, String, usize, usize, i64, i64, bool)> {
        let rows = track.all().winning_streaks.into_iter();
        rows.map(|row| {
            let day = |day: Day| day.civil().2;
            let StreakRow { place, streak, .. } = row;
            (
                place,
                row.driver.name,
                streak.wins,
                streak.wins_in_team,
                day(streak.first),
                day(streak.last),
                streak.running,
            )
        })
        .collect()
    };
    let row = |place, name: &str, wins, first, last, running| {
        (place, name.to_owned(), wins, 0, first, last, running)
    };
    // Anna wins on the 1st, 3rd and 6th; between them others race without
    // her, or she drives alone. Ben wins once, Cleo twice after a defeat.
    track.races(&[
        &[1, 2],
        &[3, 2],
        &[1, 2],
        &[1],
        &[2],
        &[1, 3],
        &[3, 2],
        &[3, 2],
    ]);
    assert_eq!(
        streaks(&track),
        [row(1, "Anna", 3, 1, 6, true), row(2, "Cleo", 2, 7, 8, true)]
    );
    // A defeat ends it, and as many later do not take its place.
    let track = Track::new();
    track.races(&[&[1, 2], &[1, 2], &[2, 1], &[1, 2], &[1, 2]]);
    assert_eq!(streaks(&track), [row(1, "Anna", 2, 1, 2, false)]);
    // So does being disqualified, which makes the next the winner.
    let track = Track::new();
    let mut disqualified = race("2026-03-03T18:00:00Z", &[2, 1]);
    disqualified.entries[1].disqualified = true;
    track.races(&[&[1, 2], &[1, 2]]);
    track.save("race-2", &disqualified);
    track.save("race-3", &race("2026-03-04T18:00:00Z", &[2, 1]));
    assert_eq!(
        streaks(&track),
        [row(1, "Anna", 2, 1, 2, false), row(1, "Ben", 2, 3, 4, true)]
    );
}

#[test]
fn wins_in_a_team_count_for_everyone_in_it_and_are_told_apart() {
    let track = Track::new();
    let mut team = race("2026-03-02T18:00:00Z", &[1, 3]);
    team.entries[0].drivers = vec![driver(1), driver(2)];
    team.entries[0].team = Some(ResultTeam {
        id: None,
        name: "Red".to_owned(),
        short_name: "RED".to_owned(),
    });
    team.entries[0].lap_drivers = vec![1; 10];
    track.save("one", &race("2026-03-01T18:00:00Z", &[1, 3]));
    track.save("two", &team);
    team.started_at = "2026-03-03T18:00:00Z".to_owned();
    team.entries[1].time_s = Some(60.25);
    track.save("three", &team);
    let all = track.all();
    let streaks: Vec<_> = (all.winning_streaks.iter())
        .map(|row| {
            let streak = row.streak;
            (row.driver.name.as_str(), streak.wins, streak.wins_in_team)
        })
        .collect();
    assert_eq!(streaks, [("Anna", 3, 2), ("Ben", 2, 2)]);
    // Ben drove no lap, but in two races.
    assert_eq!(all.totals.drivers, 3);
    assert!(all.most_laps.iter().all(|row| row.driver.name != "Ben"));
    assert_eq!(all.most_race_days[1].race_days, 3);
    // The gap of the first two races is 0 s: they were equal.
    let finish = all.closest_finish.unwrap();
    assert_eq!((finish.gap_s, finish.first.team), (0.0, None));
    let last = track.filtered(series(&["three"])).closest_finish.unwrap();
    assert_eq!(
        (last.gap_s, last.first.team.as_deref()),
        (0.25, Some("Red"))
    );
}

#[test]
fn streaks_go_by_when_the_races_were_driven() {
    let track = Track::new();
    // Taken over from another program later than the races driven here.
    track.save("now", &race("2026-03-05T18:00:00Z", &[1, 2]));
    track.save("lost", &race("2026-03-06T18:00:00Z", &[2, 1]));
    let id = track.save("past", &race("2020-03-05T18:00:00Z", &[1, 2]));
    (track.db.conn())
        .execute("UPDATE results SET import = 1 WHERE id = ?1", [id.0])
        .unwrap();
    let all = track.all();
    let anna = all.winning_streaks[0].streak;
    assert_eq!((anna.wins, anna.running), (2, false));
    assert_eq!(
        (anna.first, anna.last),
        (day("2020-03-05"), day("2026-03-05"))
    );
}

#[test]
fn the_most_the_track_has_seen_is_the_first_of_equals() {
    let track = Track::new();
    let finish = |started_at: &str, first: (usize, f64), second: (usize, f64)| {
        let mut result = race(started_at, &[1, 2]);
        for (entry, (laps, time)) in result.entries.iter_mut().zip([first, second]) {
            entry.laps = laps;
            entry.time_s = Some(time);
        }
        result
    };
    assert_eq!(track.all().busiest_day, None);
    track.save("alone", &race("2026-03-01T18:00:00Z", &[1]));
    assert_eq!(track.all().most_starters, None);
    let close = track.save(
        "close",
        &finish("2026-03-02T18:00:00Z", (10, 60.1), (10, 60.35)),
    );
    track.save(
        "as close",
        &finish("2026-03-03T18:00:00Z", (10, 50.0), (10, 50.25)),
    );
    // A lap less, the order of a penalty of another kind, no times.
    for (index, (first, second)) in [
        ((10, 60.0), (9, 60.01)),
        ((10, 60.02), (10, 60.0)),
        ((0, 0.0), (0, 0.0)),
    ]
    .into_iter()
    .enumerate()
    {
        let result = finish("2026-03-04T18:00:00Z", first, second);
        track.save(&format!("not {index}"), &result);
    }
    let mut untimed = finish("2026-03-04T18:00:00Z", (10, 60.0), (10, 60.0));
    untimed.entries[1].time_s = None;
    track.save("untimed", &untimed);
    // Not decided by laps and time.
    let mut other = finish("2026-03-04T18:00:00Z", (10, 60.0), (10, 60.0));
    other.ranking = crate::results::ResultRanking::Consistency;
    track.save("consistency", &other);
    let mut metre = finish("2026-03-04T18:00:00Z", (10, 60.0), (10, 60.0));
    metre.entries[0].metre_lap = Some(7);
    track.save("metre lap", &metre);
    let heats = meeting(&["2026-03-05T18:00:00Z"], &[1, 2, 3]);
    track.save("heats", &heats[0]);
    track.save("more", &race("2026-03-06T18:00:00Z", &[1, 2, 3]));
    let first = track.save("most", &race("2026-03-07T18:00:00Z", &[4, 3, 2, 1]));
    track.save("as many", &race("2026-03-08T18:00:00Z", &[1, 2, 3, 4]));

    let found = track.filtered(StatisticsFilter {
        to: Some("2026-03-05T00:00:00Z".to_owned()),
        ..StatisticsFilter::default()
    });
    let closest = found.closest_finish.unwrap();
    assert_eq!(closest.race.result, close.0);
    assert_eq!((closest.gap_s, closest.laps), (0.25, 10));
    assert_eq!(closest.first.driver, Some(driver(1)));
    assert_eq!(closest.second.driver, Some(driver(2)));
    let most = track.all().most_starters.unwrap();
    assert_eq!((most.race.result, most.starters), (first.0, 4));
    assert_eq!(most.race.started_at, "2026-03-07T18:00:00Z");
    let busiest = track.filtered(StatisticsFilter {
        from: Some("2026-03-06T23:00:00Z".to_owned()),
        ..StatisticsFilter::default()
    });
    assert_eq!(
        busiest.busiest_day,
        Some(BusiestDay {
            day: day("2026-03-07"),
            laps: 40
        })
    );
}

#[test]
fn it_agrees_with_the_lap_log_and_the_statistics() {
    let mut seed = 0x5eed_u64;
    let mut below = |most: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % most
    };
    let track = Track::on_this_computer();
    let begun = at("2026-03-20T12:00:00Z");
    let mut text = |hours: u64| utc_text(begun + below(hours) as i64 * 3_600);
    let starts: Vec<String> = (0..60).map(|_| text(24 * 20)).collect();
    let bounds: Vec<String> = (0..40).map(|_| text(24 * 20)).collect();
    for (index, started_at) in starts.iter().enumerate() {
        let entries = (1..=1 + below(4) as usize)
            .map(|place| {
                let mut entry = entry(place, 1 + below(8) as i64, below(12) as usize);
                // Laps taken off, or known only as a number.
                entry.laps = (entry.laps + below(5) as usize).saturating_sub(2);
                entry
            })
            .collect();
        let kinds = [
            ResultKind::Race,
            ResultKind::Practice,
            ResultKind::Qualifying,
        ];
        let result = run(kinds[below(3) as usize], started_at, entries);
        let name = format!("run-{index}");
        let id = track.save(&name, &result);
        match below(8) {
            0 => {
                track.db.delete_result(id).unwrap();
            }
            1 => {
                let gone = track.db.forget_run(&name, DriveState::Restarted, None);
                gone.unwrap().laps.unwrap();
            }
            2 => track.free(&[started_at]),
            _ => {}
        }
    }
    let agree = |when: &str| {
        let source = track.source();
        let facts = run_facts(
            &track.db.results().unwrap(),
            50,
            &track.db.usual_laps(),
            &crate::OwnTracks::default(),
        );
        for pair in bounds.chunks(2) {
            let (from, to) = (pair[0].clone().min(pair[1].clone()), pair[1].clone());
            let filter = StatisticsFilter {
                from: Some(from.clone()),
                to: Some(to.clone().max(pair[0].clone())),
                ..StatisticsFilter::default()
            };
            let laps = LapFilter {
                from: utc_millis(filter.from.as_ref().unwrap()),
                to: utc_millis(filter.to.as_ref().unwrap()),
                ..LapFilter::default()
            };
            let (mut lanes, mut next) = (BTreeMap::new(), None);
            loop {
                next = track.db.add_lap_totals(&laps, next, &mut lanes).unwrap();
                if next.is_none() {
                    break;
                }
            }
            let mut expected = LapTotals::default();
            lanes.into_values().for_each(|lane| expected += lane);
            expected += track.db.deleted_lap_totals(&laps).unwrap().unwrap();
            let query = ActivityQuery {
                filter: filter.clone(),
                period: None,
                now: begun,
            };
            let activity = source.activity(&query, &track.lengths, &track.time);
            let totals = &activity.totals;
            assert_eq!(totals.laps as i64, expected.laps, "{when} {filter:?}");
            // Lane 4 counts with the mean of the others.
            assert_eq!(
                totals.distance.mm.unwrap() as i64,
                expected.distance_mm + expected.without_length * 12_000
            );
            assert_eq!(totals.distance.approximate, expected.without_length > 0);
            let course = activity.course.points.iter();
            let course: u64 = course.map(|p| p.training + p.races + p.free).sum();
            assert_eq!(course, totals.laps);

            let mut known = overview(&facts, &filter).drivers;
            known.retain(|row| row.figures.laps > 0 || row.figures.races > 0);
            assert_eq!(totals.drivers, known.len());
            let mut drivers = source.drivers(&filter, &LaneLengths::default());
            known.sort_by_key(|row| row.driver.id);
            drivers.sort_by_key(|row| row.driver.id);
            for (own, known) in drivers.iter().zip(&known) {
                assert_eq!(own.driver, known.driver);
                assert_eq!(own.laps as usize, known.figures.laps);
                assert_eq!(own.races, known.figures.races);
            }
        }
    };
    agree("kept");
    let month = 30 * 24 * 3_600;
    while (track.db)
        .delete_laps((begun + 5 * 86_400) * 1_000, (begun + month) * 1_000, 50)
        .unwrap()
        .is_some()
    {}
    // The days deleted count whole, as in the totals of the lap log.
    agree("deleted");
}

#[test]
#[ignore = "measures, checks nothing"]
fn measure_the_activity_of_many_laps() {
    for races in [500, 2_500] {
        let folder = tempfile::tempdir().unwrap();
        let track = Track {
            db: Database::open(&folder.path().join("slotpilot.db")).unwrap(),
            ..Track::new()
        };
        track
            .db
            .atomically(|db| {
                for index in 0..races {
                    let started = at("2010-01-01T18:00:00Z") + index * 2 * 86_400;
                    let entries = (1..=4)
                        .map(|place| entry(place, 1 + (index + place as i64) % 12, 50))
                        .collect();
                    let result = run(ResultKind::Race, &utc_text(started), entries);
                    let noted = notes(&result, &LANES);
                    let saved = db.save_run_result(&format!("run-{index}"), &result, Some(&noted));
                    saved?.laps?;
                }
                Ok::<_, crate::db::DbError>(())
            })
            .unwrap();
        for round in 0..3 {
            let time = LocalTime::of_this_computer();
            let begun = std::time::Instant::now();
            let (mut sums, mut longest) = (crate::lap_log::SumUp::default(), 0.0_f64);
            loop {
                let step = std::time::Instant::now();
                let rows = track.db.lap_rows(sums.last(), LAP_ROWS_STEP).unwrap();
                longest = longest.max(step.elapsed().as_secs_f64() * 1_000.0);
                if !sums.add(rows) {
                    break;
                }
            }
            let rows = begun.elapsed();
            let step = std::time::Instant::now();
            let drives = track.db.lap_drives().unwrap();
            let of_drives = step.elapsed();
            let laps = sums.finish(drives, &time);
            let kept = laps.laps.len();
            let read = begun.elapsed();
            let step = std::time::Instant::now();
            let facts = Arc::new(run_facts(
                &track.db.results().unwrap(),
                50,
                &laps.usual,
                &crate::OwnTracks::default(),
            ));
            let of_facts = step.elapsed();
            let step = std::time::Instant::now();
            let source = ActivitySource::new(facts, laps, &time);
            let made = step.elapsed();
            let step = std::time::Instant::now();
            let (from, _) = Period::ThisYear.instants(at("2012-06-01T12:00:00Z"), &time);
            let activity = source.activity(
                &ActivityQuery {
                    filter: StatisticsFilter {
                        from: Some(from),
                        ..StatisticsFilter::default()
                    },
                    period: Some(Period::ThisYear),
                    now: at("2012-06-01T12:00:00Z"),
                },
                &track.lengths,
                &time,
            );
            println!(
                "{round}: {} laps in {} runs: read in {read:?} (rows {rows:?}, the longest step \
                 {longest:.1} ms, drives {of_drives:?}) into {kept} sums; facts {of_facts:?}, \
                 put together {made:?}, answered in {:?} ({} laps)",
                races * 200,
                races,
                step.elapsed(),
                activity.totals.laps,
            );
        }
    }
}
