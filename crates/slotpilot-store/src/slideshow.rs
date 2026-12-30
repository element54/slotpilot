//! The slide show of idle race views: what race control sets for it
//! ([`SlideshowSettings`], kept as JSON in the settings), and what its
//! slides show that is worked out from the saved results: the latest races
//! with their podium ([`recent_results`]) and highlights of the statistics
//! ([`highlights`]). The records and the series tables come from
//! [`crate::records`] and [`crate::series_table`]; the own images are
//! [`crate::photos::SlideImages`].

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::calendar::{LocalTime, Period};
use crate::db::{Database, DbError};
use crate::results::{ResultDriver, ResultKind, ResultProfile, SavedResult};
use crate::statistics::{DriverRow, Figures, RunFacts, StatisticsFilter, overview};

const SETTINGS_KEY: &str = "slideshow";

/// How many of the latest races the slide of results shows.
pub const RECENT_RESULTS: usize = 3;
/// How many places of each race it shows.
pub const PODIUM_PLACES: usize = 3;
/// How long a slide may show, in seconds.
pub const SLIDE_SECONDS: std::ops::RangeInclusive<u32> = 3..=300;
/// How long a display may wait in setup before the slide show begins, in
/// seconds.
pub const WAIT_SECONDS: std::ops::RangeInclusive<u32> = 0..=3600;
/// How long a question of the quiz shows at least before its answer, and
/// how long that does at least, in seconds: so long it takes to read them
/// from afar. On long slides nobody waits longer than the most.
const QUESTION_SECONDS: std::ops::RangeInclusive<u32> = 8..=20;
const ANSWER_SECONDS: u32 = 6;
/// The most own images the slide show may have.
pub const MAX_SLIDE_IMAGES: usize = 50;

/// What a slide shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SlideKind {
    /// The track record and the best lap of each lane of the track chosen.
    Records,
    /// The latest races with their podium and best lap.
    Results,
    /// The table of each open series, one slide each.
    Series,
    /// Highlights of the statistics: most wins, the most consistent driver.
    Statistics,
    /// A fun fact, another one each round ([`crate::fun_facts`]).
    FunFacts,
    /// A question about a fun fact, with its answer after some seconds
    /// ([`crate::fun_facts::Quiz`]), another one each round.
    Quiz,
    /// The own images, one slide each.
    Images,
    /// The QR codes of the guests' sign-up (the Wi-Fi and the sign-up
    /// page), only while it is open.
    Signup,
}

impl SlideKind {
    /// Every kind, in the order a new installation shows them.
    pub const ALL: [SlideKind; 8] = [
        SlideKind::Records,
        SlideKind::Results,
        SlideKind::Series,
        SlideKind::Statistics,
        SlideKind::FunFacts,
        SlideKind::Quiz,
        SlideKind::Images,
        SlideKind::Signup,
    ];
}

/// A kind of slide in the slide show, and whether it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct SlideChoice {
    pub kind: SlideKind,
    pub on: bool,
}

/// The slide show of every display, as race control sets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(deny_unknown_fields)]
pub struct SlideshowSettings {
    /// Every kind of slide once, in the order shown, each on or off.
    pub slides: Vec<SlideChoice>,
    /// How long each slide shows, in seconds: 3 to 300, 10 by default.
    pub slide_s: u32,
    /// How long a display waits in setup, with nothing under way, before
    /// the slide show begins, in seconds: 0 to 3600, 60 by default.
    pub wait_s: u32,
}

impl Default for SlideshowSettings {
    fn default() -> Self {
        SlideshowSettings {
            slides: SlideKind::ALL
                .into_iter()
                .map(|kind| SlideChoice { kind, on: true })
                .collect(),
            slide_s: 10,
            wait_s: 60,
        }
    }
}

/// Why slide show settings are refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlideshowProblem {
    /// A kind of slide twice.
    SlideTwice,
    /// A slide's time outside [`SLIDE_SECONDS`].
    SlideTime,
    /// A wait outside [`WAIT_SECONDS`].
    WaitTime,
}

impl SlideshowSettings {
    /// Checks the settings; a kind of slide left out is added, off, at the
    /// end.
    pub fn checked(self) -> Result<Self, SlideshowProblem> {
        let mut seen = Vec::new();
        for choice in &self.slides {
            if seen.contains(&choice.kind) {
                return Err(SlideshowProblem::SlideTwice);
            }
            seen.push(choice.kind);
        }
        if !SLIDE_SECONDS.contains(&self.slide_s) {
            return Err(SlideshowProblem::SlideTime);
        }
        if !WAIT_SECONDS.contains(&self.wait_s) {
            return Err(SlideshowProblem::WaitTime);
        }
        Ok(self.completed(false))
    }

    /// The settings with every kind of slide once: later ones of a kind
    /// twice dropped, a kind missing added at the end, `on` as given.
    fn completed(mut self, on: bool) -> Self {
        let mut slides: Vec<SlideChoice> = Vec::new();
        for choice in self.slides {
            if !slides.iter().any(|seen| seen.kind == choice.kind) {
                slides.push(choice);
            }
        }
        for kind in SlideKind::ALL {
            if !slides.iter().any(|seen| seen.kind == kind) {
                slides.push(SlideChoice { kind, on });
            }
        }
        self.slides = slides;
        self
    }

    /// How long the question of the quiz shows, and then its answer, in
    /// seconds: together as long as any slide, the question about three
    /// fifths of it, but never too short to read, so longer than a short
    /// slide.
    pub fn quiz_seconds(&self) -> (u32, u32) {
        let (least, most) = QUESTION_SECONDS.into_inner();
        let question_s = (self.slide_s * 3).div_ceil(5).clamp(least, most);
        let answer_s = self.slide_s.saturating_sub(question_s);
        (question_s, answer_s.max(ANSWER_SECONDS))
    }

    /// Whether slides of `kind` are shown.
    pub fn shows(&self, kind: SlideKind) -> bool {
        self.slides
            .iter()
            .any(|choice| choice.kind == kind && choice.on)
    }
}

/// The settings `stored`, each field missing or out of range taken from
/// the defaults; `None` if they cannot be read at all. A kind of slide
/// unknown when they were stored (added by a later version) is shown.
fn over_defaults(stored: serde_json::Value) -> Option<SlideshowSettings> {
    let serde_json::Value::Object(mut stored) = stored else {
        return None;
    };
    let defaults = SlideshowSettings::default();
    let slides = stored
        .remove("slides")
        .and_then(|slides| serde_json::from_value::<Vec<serde_json::Value>>(slides).ok())
        .map(|slides| {
            slides
                .into_iter()
                .filter_map(|choice| serde_json::from_value::<SlideChoice>(choice).ok())
                .collect()
        })
        .unwrap_or(defaults.slides);
    let seconds = |key: &str, range: std::ops::RangeInclusive<u32>, default: u32| {
        stored
            .get(key)
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .filter(|value| range.contains(value))
            .unwrap_or(default)
    };
    Some(
        SlideshowSettings {
            slides,
            slide_s: seconds("slide_s", SLIDE_SECONDS, defaults.slide_s),
            wait_s: seconds("wait_s", WAIT_SECONDS, defaults.wait_s),
        }
        .completed(true),
    )
}

impl Database {
    /// The slide show's settings; the defaults (every slide, 10 s each,
    /// after 60 s) unless set or if what is stored cannot be read, and for
    /// each field missing from what is stored.
    pub fn slideshow_settings(&self) -> Result<SlideshowSettings, DbError> {
        Ok(self
            .setting(SETTINGS_KEY)?
            .and_then(|json| serde_json::from_str(&json).ok())
            .and_then(over_defaults)
            .unwrap_or_default())
    }

    /// Keeps `settings`, which [`SlideshowSettings::checked`] passed.
    pub fn set_slideshow_settings(&mut self, settings: &SlideshowSettings) -> Result<(), DbError> {
        let json = serde_json::to_string(settings).expect("slide show settings serialize");
        self.set_setting(SETTINGS_KEY, &json)
    }
}

/// A place on the podium of a race.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PodiumPlace {
    /// The place, from 1.
    pub place: usize,
    /// The team's name for a team, else the driver's; `null` for a lane
    /// without a driver.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub name: Option<String>,
    /// The driver, the starter of a team.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub driver: Option<ResultDriver>,
    /// The lane, counting from 1; `null` in the overall result of a race
    /// in heats.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub lane: Option<usize>,
    pub laps: usize,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub best_lap_s: Option<f64>,
}

/// One of the latest races, as the slide show shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct RecentResult {
    /// The saved result's id.
    pub id: i64,
    /// A race or the overall result of a race in heats.
    pub kind: ResultKind,
    /// A mini race, set up without a race profile.
    pub mini: bool,
    /// When the run began, in UTC.
    pub started_at: String,
    /// The name race control gave the run, if any.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub name: Option<String>,
    pub track: ResultProfile,
    pub race_profile: ResultProfile,
    /// The first places, at most three, those disqualified left out.
    pub podium: Vec<PodiumPlace>,
    /// The fastest lap of the race and who drove it, if any.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub best_lap: Option<PodiumPlace>,
}

/// The latest `count` races of `results` (newest first, as the database
/// gives them): races, mini races and races in heats as a whole, not
/// practice, qualifying or single heats, nor results imported from another
/// installation or taken over from another race program (they may be old),
/// and none without a driver placed.
pub fn recent_results(results: &[SavedResult], count: usize) -> Vec<RecentResult> {
    let mut races: Vec<&SavedResult> = results
        .iter()
        .filter(|saved| {
            !saved.imported
                && saved.past.is_none()
                && matches!(saved.result.kind, ResultKind::Race | ResultKind::Meeting)
        })
        .collect();
    races.sort_by(|a, b| {
        b.result
            .started_at
            .cmp(&a.result.started_at)
            .then(b.id.cmp(&a.id))
    });
    races
        .into_iter()
        .filter_map(|saved| {
            let result = &saved.result;
            let mut placed: Vec<_> = result
                .entries
                .iter()
                .filter(|entry| !entry.disqualified && entry.laps > 0)
                .collect();
            placed.sort_by_key(|entry| entry.position);
            let place = |entry: &crate::results::ResultEntry, place: usize| PodiumPlace {
                place,
                name: entry
                    .team
                    .as_ref()
                    .map(|team| team.name.clone())
                    .or_else(|| entry.driver.as_ref().map(|driver| driver.name.clone())),
                driver: entry.driver.clone(),
                lane: entry.lane,
                laps: entry.laps,
                best_lap_s: entry.best_lap_s,
            };
            let podium: Vec<PodiumPlace> = placed
                .iter()
                .enumerate()
                .take(PODIUM_PLACES)
                .map(|(index, entry)| place(entry, index + 1))
                .collect();
            if podium.is_empty() {
                return None;
            }
            let best_lap = placed
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.best_lap_s.is_some())
                .min_by(|(_, a), (_, b)| a.best_lap_s.unwrap().total_cmp(&b.best_lap_s.unwrap()))
                .map(|(index, entry)| place(entry, index + 1));
            Some(RecentResult {
                id: saved.id.0,
                kind: result.kind,
                mini: result.mini,
                started_at: result.started_at.clone(),
                name: saved.name.clone(),
                track: result.track.clone().into(),
                race_profile: result.race_profile.clone(),
                podium,
                best_lap,
            })
        })
        .take(count)
        .collect()
}

/// What a highlight of the statistics is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum HighlightKind {
    /// The most wins this year.
    MostWins,
    /// The most podiums this year.
    MostPodiums,
    /// The most laps driven this month.
    MostLaps,
    /// The smallest mean spread of lap times this month, of the runs a
    /// driver drove alone and that were rated.
    MostConsistent,
}

/// A highlight of the statistics: who leads in what.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Highlight {
    pub kind: HighlightKind,
    pub driver: ResultDriver,
    /// How many wins, podiums or laps; for the most consistent driver the
    /// mean spread in seconds.
    pub value: f64,
    /// For the most consistent driver, of how many rated runs.
    pub runs: usize,
}

/// The highlights of the statistics of `runs`: most wins and podiums since
/// `year_from`, most laps and the most consistent driver since
/// `month_from` (instants in UTC as results keep them). A highlight nobody
/// has (no wins, say) is left out.
pub fn highlights(runs: &[RunFacts], year_from: &str, month_from: &str) -> Vec<Highlight> {
    let since = |from: &str| StatisticsFilter {
        from: Some(from.to_owned()),
        ..StatisticsFilter::default()
    };
    let year = overview(runs, &since(year_from)).drivers;
    let month = overview(runs, &since(month_from)).drivers;
    let mut highlights = Vec::new();
    // The overview has the most successful first; of equal ones the first
    // keeps the highlight.
    let mut leader = |kind: HighlightKind, rows: &[DriverRow], of: fn(&Figures) -> usize| {
        let best = rows
            .iter()
            .fold(None, |best: Option<&DriverRow>, row| match best {
                Some(best) if of(&best.figures) >= of(&row.figures) => Some(best),
                _ => Some(row),
            });
        if let Some(row) = best.filter(|row| of(&row.figures) > 0) {
            highlights.push(Highlight {
                kind,
                driver: row.driver.clone(),
                value: of(&row.figures) as f64,
                runs: 0,
            });
        }
    };
    leader(HighlightKind::MostWins, &year, |figures| figures.wins);
    leader(HighlightKind::MostPodiums, &year, |figures| figures.podiums);
    leader(HighlightKind::MostLaps, &month, |figures| figures.laps);
    if let Some(consistent) = most_consistent(runs, &since(month_from)) {
        highlights.push(consistent);
    }
    highlights
}

/// The driver with the smallest mean spread of the rated runs `filter`
/// lets through that they drove alone; of equal ones, the one with more
/// runs, then by name.
fn most_consistent(runs: &[RunFacts], filter: &StatisticsFilter) -> Option<Highlight> {
    // By driver: the newest name, the sum of spreads and how many.
    let mut drivers: BTreeMap<i64, (&str, &ResultDriver, f64, usize)> = BTreeMap::new();
    for run in runs.iter().filter(|run| filter.includes(run)) {
        for entry in &run.entries {
            let (Some(spread), Some(driver)) = (entry.spread_s, &entry.driver) else {
                continue;
            };
            if !entry.members.is_empty() {
                continue;
            }
            let tally =
                drivers
                    .entry(driver.id)
                    .or_insert((run.started_at.as_str(), driver, 0.0, 0));
            if run.started_at.as_str() > tally.0 {
                tally.0 = run.started_at.as_str();
                tally.1 = driver;
            }
            tally.2 += spread;
            tally.3 += 1;
        }
    }
    drivers
        .into_values()
        .map(|(_, driver, sum, count)| (driver, sum / count as f64, count))
        .min_by(|a, b| {
            a.1.total_cmp(&b.1)
                .then(b.2.cmp(&a.2))
                .then(a.0.name.cmp(&b.0.name))
        })
        .map(|(driver, mean, count)| Highlight {
            kind: HighlightKind::MostConsistent,
            driver: driver.clone(),
            value: (mean * 1_000_000.0).round() / 1_000_000.0,
            runs: count,
        })
}

/// When the current local year and month began, as UTC instants in the
/// form results keep their start in (`YYYY-MM-DDTHH:MM:SSZ`), for `now`
/// in Unix seconds, by the computer's time zone (the C library's, through
/// SQLite); without one, in UTC.
pub fn period_starts(now: i64) -> (String, String) {
    let time = LocalTime::of_this_computer();
    let begins = |period: Period| period.instants(now, &time).0;
    (begins(Period::ThisYear), begins(Period::ThisMonth))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lap_log::UsualLaps;
    use crate::results::tests::sample;
    use crate::results::{RaceResult, ResultCar, ResultEntry, ResultId, ResultTeam};
    use crate::statistics::run_facts;

    fn driver(id: i64, name: &str) -> ResultDriver {
        ResultDriver {
            id,
            name: name.to_owned(),
            short_name: name[..3].to_uppercase(),
            birth_year: None,
        }
    }

    fn entry(position: usize, who: ResultDriver, laps: &[f64]) -> ResultEntry {
        let mut entry = sample().entries[0].clone();
        entry.position = position;
        entry.lane = Some(position);
        entry.driver = Some(who);
        entry.car = Some(ResultCar {
            id: position as i64,
            name: format!("Car {position}"),
        });
        entry.lap_times_s = laps.to_vec();
        entry.laps = laps.len();
        entry.time_s = Some(laps.iter().sum());
        entry.best_lap_s = laps.iter().copied().min_by(f64::total_cmp);
        entry.disqualified = false;
        entry.team = None;
        entry.drivers = Vec::new();
        entry.lap_drivers = Vec::new();
        entry
    }

    fn race(kind: ResultKind, started_at: &str, entries: Vec<ResultEntry>) -> RaceResult {
        let mut result = sample();
        result.kind = kind;
        result.started_at = started_at.to_owned();
        result.events = Vec::new();
        result.penalties = Vec::new();
        result.corrections = Vec::new();
        result.entries = entries;
        result
    }

    /// Saved with ids from 1, the newest (the last) first, as the database
    /// gives them.
    fn saved(results: Vec<RaceResult>) -> Vec<SavedResult> {
        let mut saved: Vec<SavedResult> = results
            .into_iter()
            .enumerate()
            .map(|(index, result)| SavedResult {
                id: ResultId(index as i64 + 1),
                run: format!("run-{index}"),
                result,
                certificate: None,
                imported: false,
                past: None,
                name: None,
            })
            .collect();
        saved.reverse();
        saved
    }

    fn anna() -> ResultDriver {
        driver(1, "Anna")
    }
    fn ben() -> ResultDriver {
        driver(2, "Ben")
    }
    fn cleo() -> ResultDriver {
        driver(3, "Cleo")
    }
    fn dora() -> ResultDriver {
        driver(4, "Dora")
    }

    const EVEN: [f64; 8] = [9.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0];
    const UNEVEN: [f64; 8] = [9.0, 5.0, 5.4, 5.0, 5.4, 5.0, 5.4, 5.0];

    #[test]
    fn the_defaults_show_every_slide_for_ten_seconds_after_a_minute() {
        let settings = SlideshowSettings::default();
        assert_eq!(settings.slide_s, 10);
        assert_eq!(settings.wait_s, 60);
        assert!(SlideKind::ALL.iter().all(|&kind| settings.shows(kind)));
        let kinds: Vec<SlideKind> = settings.slides.iter().map(|choice| choice.kind).collect();
        assert_eq!(kinds, SlideKind::ALL);
    }

    #[test]
    fn settings_are_kept_and_unset_ones_are_the_defaults() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(
            db.slideshow_settings().unwrap(),
            SlideshowSettings::default()
        );
        let settings = SlideshowSettings {
            slides: vec![
                SlideChoice {
                    kind: SlideKind::Images,
                    on: true,
                },
                SlideChoice {
                    kind: SlideKind::Records,
                    on: false,
                },
            ],
            slide_s: 15,
            wait_s: 0,
        }
        .checked()
        .unwrap();
        let kinds: Vec<(SlideKind, bool)> = settings
            .slides
            .iter()
            .map(|choice| (choice.kind, choice.on))
            .collect();
        assert_eq!(
            kinds,
            [
                (SlideKind::Images, true),
                (SlideKind::Records, false),
                (SlideKind::Results, false),
                (SlideKind::Series, false),
                (SlideKind::Statistics, false),
                (SlideKind::FunFacts, false),
                (SlideKind::Quiz, false),
                (SlideKind::Signup, false),
            ]
        );
        db.set_slideshow_settings(&settings).unwrap();
        assert_eq!(db.slideshow_settings().unwrap(), settings);
    }

    #[test]
    fn what_is_stored_is_read_over_the_defaults() {
        let mut db = Database::open_in_memory().unwrap();
        db.set_setting(
            SETTINGS_KEY,
            r#"{"slides": [{"kind": "series", "on": false}, {"kind": "later", "on": true}], "slide_s": 1}"#,
        )
        .unwrap();
        let settings = db.slideshow_settings().unwrap();
        assert_eq!(settings.slide_s, 10, "out of range");
        assert_eq!(settings.wait_s, 60, "missing");
        assert_eq!(settings.slides[0].kind, SlideKind::Series);
        assert!(!settings.shows(SlideKind::Series));
        // Kinds the stored settings did not know yet are shown.
        assert!(settings.shows(SlideKind::Records));
        assert_eq!(settings.slides.len(), SlideKind::ALL.len());
        db.set_setting(SETTINGS_KEY, "not json").unwrap();
        assert_eq!(
            db.slideshow_settings().unwrap(),
            SlideshowSettings::default()
        );
    }

    #[test]
    fn a_quiz_question_shows_long_enough_to_read_it() {
        let times = |slide_s: u32| {
            let settings = SlideshowSettings {
                slide_s,
                ..SlideshowSettings::default()
            };
            settings.quiz_seconds()
        };
        assert_eq!([times(3), times(10)], [(8, 6), (8, 6)]);
        assert_eq!([times(14), times(15), times(20)], [(9, 6), (9, 6), (12, 8)]);
        assert_eq!(times(300), (20, 280));
    }

    #[test]
    fn fun_facts_are_on_after_an_update_unless_turned_off() {
        let mut db = Database::open_in_memory().unwrap();
        // Everything off, by a version without fun facts.
        let before = r#"{"slides": [{"kind": "statistics", "on": false}, {"kind": "images", "on": false}], "slide_s": 10, "wait_s": 60}"#;
        db.set_setting(SETTINGS_KEY, before).unwrap();
        let mut settings = db.slideshow_settings().unwrap();
        assert!(settings.shows(SlideKind::FunFacts));
        assert!(settings.shows(SlideKind::Quiz));
        assert!(!settings.shows(SlideKind::Statistics));
        for choice in &mut settings.slides {
            choice.on &= !matches!(choice.kind, SlideKind::FunFacts | SlideKind::Quiz);
        }
        db.set_slideshow_settings(&settings).unwrap();
        let kept = db.slideshow_settings().unwrap();
        assert!(!kept.shows(SlideKind::FunFacts) && !kept.shows(SlideKind::Quiz));
    }

    #[test]
    fn settings_out_of_range_or_with_a_slide_twice_are_refused() {
        let with = |change: fn(&mut SlideshowSettings)| {
            let mut settings = SlideshowSettings::default();
            change(&mut settings);
            settings.checked()
        };
        assert_eq!(with(|s| s.slide_s = 2), Err(SlideshowProblem::SlideTime));
        assert_eq!(with(|s| s.slide_s = 301), Err(SlideshowProblem::SlideTime));
        assert_eq!(with(|s| s.wait_s = 3601), Err(SlideshowProblem::WaitTime));
        assert_eq!(
            with(|s| s.slides[1].kind = SlideKind::Records),
            Err(SlideshowProblem::SlideTwice)
        );
        assert!(with(|s| s.wait_s = 0).is_ok());
    }

    #[test]
    fn the_latest_races_show_with_their_podium_and_best_lap() {
        let mut dsq = entry(1, dora(), &[4.0, 4.0, 4.0]);
        dsq.disqualified = true;
        let mut team = entry(3, cleo(), &[5.5, 5.5]);
        team.team = Some(ResultTeam {
            id: Some(4),
            name: "Blue".into(),
            short_name: "BLU".into(),
        });
        let results = saved(vec![
            race(
                ResultKind::Race,
                "2026-03-01T18:00:00Z",
                vec![entry(1, anna(), &[5.0])],
            ),
            race(
                ResultKind::Race,
                "2026-03-02T18:00:00Z",
                vec![
                    dsq,
                    entry(2, anna(), &[5.0, 5.2, 5.1]),
                    entry(3, ben(), &[4.9, 5.3]),
                    team,
                    entry(5, dora(), &[]),
                ],
            ),
            race(
                ResultKind::Practice,
                "2026-03-03T18:00:00Z",
                vec![entry(1, ben(), &[5.0])],
            ),
            race(
                ResultKind::Qualifying,
                "2026-03-03T19:00:00Z",
                vec![entry(1, ben(), &[5.0])],
            ),
            race(
                ResultKind::Heat,
                "2026-03-04T18:00:00Z",
                vec![entry(1, ben(), &[5.0])],
            ),
            race(
                ResultKind::Meeting,
                "2026-03-04T18:00:00Z",
                vec![entry(1, cleo(), &[5.0])],
            ),
            race(
                ResultKind::Race,
                "2026-03-05T18:00:00Z",
                vec![entry(1, dora(), &[])],
            ),
        ]);
        let recent = recent_results(&results, 3);
        let ids: Vec<i64> = recent.iter().map(|result| result.id).collect();
        assert_eq!(
            ids,
            [6, 2, 1],
            "newest first, races only, none without laps"
        );
        let second = &recent[1];
        let names: Vec<Option<&str>> = second
            .podium
            .iter()
            .map(|place| place.name.as_deref())
            .collect();
        assert_eq!(names, [Some("Anna"), Some("Ben"), Some("Blue")]);
        let places: Vec<usize> = second.podium.iter().map(|place| place.place).collect();
        assert_eq!(places, [1, 2, 3], "the disqualified left out");
        let best = second.best_lap.as_ref().unwrap();
        assert_eq!(
            (best.name.as_deref(), best.best_lap_s),
            (Some("Ben"), Some(4.9))
        );
        assert_eq!(best.place, 2);
    }

    #[test]
    fn a_latest_race_carries_the_name_of_its_run() {
        let mut results = saved(vec![race(
            ResultKind::Race,
            "2026-03-01T18:00:00Z",
            vec![entry(1, anna(), &[5.0])],
        )]);
        results[0].name = Some("Club race".to_owned());
        let recent = recent_results(&results, 3);
        assert_eq!(recent[0].name.as_deref(), Some("Club race"));
    }

    #[test]
    fn imported_results_are_no_latest_races() {
        let mut results = saved(vec![race(
            ResultKind::Race,
            "2026-03-01T18:00:00Z",
            vec![entry(1, anna(), &[5.0])],
        )]);
        results[0].imported = true;
        assert_eq!(recent_results(&results, 3), []);
    }

    #[test]
    fn highlights_name_who_leads_this_year_and_this_month() {
        const LAST_YEAR: &str = "2025-12-20T18:00:00Z";
        const THIS_YEAR: &str = "2026-02-10T18:00:00Z";
        const THIS_MONTH: &str = "2026-03-05T18:00:00Z";
        let results = saved(vec![
            // Last year Dora won a lot, which counts for nothing now.
            race(
                ResultKind::Race,
                LAST_YEAR,
                vec![entry(1, dora(), &EVEN), entry(2, ben(), &EVEN)],
            ),
            race(
                ResultKind::Race,
                LAST_YEAR,
                vec![entry(1, dora(), &EVEN), entry(2, ben(), &EVEN)],
            ),
            race(
                ResultKind::Race,
                THIS_YEAR,
                vec![entry(1, ben(), &UNEVEN), entry(2, anna(), &EVEN)],
            ),
            race(
                ResultKind::Race,
                THIS_MONTH,
                vec![entry(1, anna(), &UNEVEN), entry(2, cleo(), &EVEN)],
            ),
            race(
                ResultKind::Race,
                THIS_MONTH,
                vec![entry(1, anna(), &UNEVEN), entry(2, cleo(), &EVEN)],
            ),
            race(
                ResultKind::Practice,
                THIS_MONTH,
                vec![entry(1, ben(), &[5.0; 30])],
            ),
        ]);
        let runs = run_facts(
            &results,
            50,
            &UsualLaps::default(),
            &crate::OwnTracks::default(),
        );
        let highlights = highlights(&runs, "2026-01-01T00:00:00Z", "2026-03-01T00:00:00Z");
        let shown: Vec<(HighlightKind, &str, f64, usize)> = highlights
            .iter()
            .map(|h| (h.kind, h.driver.name.as_str(), h.value, h.runs))
            .collect();
        assert_eq!(
            shown,
            [
                (HighlightKind::MostWins, "Anna", 2.0, 0),
                (HighlightKind::MostPodiums, "Anna", 3.0, 0),
                (HighlightKind::MostLaps, "Ben", 30.0, 0),
                (HighlightKind::MostConsistent, "Cleo", 0.0, 2),
            ]
        );
    }

    #[test]
    fn highlights_nobody_has_are_left_out() {
        let results = saved(vec![race(
            ResultKind::Race,
            "2026-03-05T18:00:00Z",
            vec![entry(1, anna(), &[5.0, 5.0])],
        )]);
        let runs = run_facts(
            &results,
            50,
            &UsualLaps::default(),
            &crate::OwnTracks::default(),
        );
        // One driver alone wins nothing and is not rated with two laps.
        let kinds: Vec<HighlightKind> =
            highlights(&runs, "2026-01-01T00:00:00Z", "2026-03-01T00:00:00Z")
                .iter()
                .map(|h| h.kind)
                .collect();
        assert_eq!(kinds, [HighlightKind::MostLaps]);
        assert_eq!(
            highlights(&[], "2026-01-01T00:00:00Z", "2026-03-01T00:00:00Z"),
            []
        );
    }

    #[test]
    fn the_year_and_month_begin_before_now() {
        // 2026-03-15T12:00:00Z
        let now = 1_773_576_000;
        let (year, month) = period_starts(now);
        assert!(crate::statistics::utc_instant(&year).is_some(), "{year}");
        assert!(crate::statistics::utc_instant(&month).is_some(), "{month}");
        assert!(year <= month, "{year} {month}");
        assert!(month.as_str() <= "2026-03-15T12:00:00Z", "{month}");
        // A day either side of midnight, whatever the time zone.
        assert!(year.as_str() >= "2025-12-31T00:00:00Z", "{year}");
        assert!(month.as_str() >= "2026-02-28T00:00:00Z", "{month}");
    }
}
