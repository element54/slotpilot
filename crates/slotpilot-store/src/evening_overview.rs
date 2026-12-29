//! The overview of a race evening, worked out from the results of its
//! sections whenever asked, so a correction or a penalty shows at once:
//! one row per driver (or team) with the place in the final race, a cell
//! per section driven, the pole and the fastest lap of the evening. Also
//! as a file of its own, the `slotpilot.evening` format (described by
//! `schemas/slotpilot.evening.v1.schema.json`), and as CSV.
//!
//! Rules:
//! - The final race is the evening's ([`Evening::final_race`]); while it
//!   is not driven, the last race driven stands in for it.
//! - A place is the result's position, or the first of a place shared in a
//!   tournament bracket ([`ResultEntry::shared_place`]); a disqualified
//!   entry keeps the place it was classified at and is marked.
//! - The pole is the first of the last qualifying before the final race,
//!   unless disqualified.
//! - The fastest lap of the evening is the best lap of every section
//!   driven, practice included, of entries not disqualified; every row with
//!   that time has it.
//! - Rows: by place in the final race; those not in it after, by their
//!   best lap, then by name.

use std::cmp::Ordering;
use std::collections::HashMap;

use serde::Serialize;

use crate::csv::csv_field;
use crate::evening::{Evening, SectionKind, SectionStatus};
use crate::namesakes::{show_needed_years, with_year};
use crate::results::{RaceResult, ResultEntry};

pub const EVENING_FORMAT: &str = "slotpilot.evening";
pub const EVENING_VERSION: u32 = 1;

/// A section as the overview shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct OverviewSection {
    pub kind: SectionKind,
    pub race_profile: String,
    pub profile_name: String,
    pub status: SectionStatus,
    /// The id of the result that counts (of the whole run, not of a heat);
    /// `None` while not driven, or if it was deleted since.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub result: Option<i64>,
    /// When its run began, in UTC.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub started_at: Option<String>,
    /// The name race control gave its run, if any.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub name: Option<String>,
}

/// Who a row is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = EveningCompetitor))]
pub struct OverviewCompetitor {
    /// Tells rows apart: `d<id>` a driver, `t<id>` a saved team,
    /// `n<id>+<id>…` a team put together for a race, by its drivers.
    pub key: String,
    pub name: String,
    pub short_name: String,
    /// The driver's id; `None` for a team.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub driver: Option<i64>,
    pub team: bool,
    /// The driver's year of birth, only where another driver of the
    /// evening has the same name and a result gives it; missing otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = false))]
    pub birth_year: Option<i32>,
}

/// What a row got in one section.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = EveningCell))]
pub struct OverviewCell {
    /// Counting from 1; the first of a shared place.
    pub place: usize,
    /// The last place shared, for a place shared in a tournament bracket.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub place_to: Option<usize>,
    pub laps: usize,
    /// In seconds.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub best_lap_s: Option<f64>,
    pub disqualified: bool,
}

/// One row of the overview.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = EveningRow))]
pub struct OverviewRow {
    pub competitor: OverviewCompetitor,
    /// The place in the final race; `None` if not in it.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub place: Option<usize>,
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub place_to: Option<usize>,
    /// Disqualified in the final race.
    pub disqualified: bool,
    /// One per section, in the order of the sections; `None` where the
    /// section was not driven or not with this competitor.
    pub cells: Vec<Option<OverviewCell>>,
    /// First of the qualifying before the final race.
    pub pole: bool,
    /// The best lap of the evening, in seconds.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub best_lap_s: Option<f64>,
    /// Holds the fastest lap of the evening.
    pub fastest_lap: bool,
}

/// The overview of an evening.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EveningOverview {
    pub sections: Vec<OverviewSection>,
    /// The final race's section, counting from 0 (or the last race driven
    /// while it is not); `None` before any race.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub final_race: Option<usize>,
    /// Whether `final_race` is the evening's final race and not only the
    /// last race driven so far.
    pub final_decided: bool,
    /// The qualifying the pole comes from.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub pole_from: Option<usize>,
    /// The fastest lap of the evening, in seconds.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub fastest_lap_s: Option<f64>,
    pub rows: Vec<OverviewRow>,
}

/// Who an entry is, if anyone.
fn competitor_of(entry: &ResultEntry) -> Option<OverviewCompetitor> {
    if let Some(team) = &entry.team {
        let key = match team.id {
            Some(id) => format!("t{id}"),
            // By its drivers: two such teams may have the same name.
            None if !entry.drivers.is_empty() => {
                let ids: Vec<String> = entry.drivers.iter().map(|d| d.id.to_string()).collect();
                format!("n{}", ids.join("+"))
            }
            None => format!("n{}", team.name),
        };
        return Some(OverviewCompetitor {
            key,
            name: entry.shown_team_name().unwrap_or_default(),
            short_name: team.short_name.clone(),
            driver: None,
            team: true,
            birth_year: None,
        });
    }
    entry.driver.as_ref().map(|driver| OverviewCompetitor {
        key: format!("d{}", driver.id),
        name: driver.name.clone(),
        short_name: driver.short_name.clone(),
        driver: Some(driver.id),
        team: false,
        birth_year: driver.birth_year,
    })
}

fn cell_of(entry: &ResultEntry) -> OverviewCell {
    OverviewCell {
        place: entry
            .shared_place
            .map_or(entry.position, |shared| shared.from),
        place_to: entry.shared_place.map(|shared| shared.to),
        laps: entry.laps,
        best_lap_s: entry.best_lap_s,
        disqualified: entry.disqualified,
    }
}

fn less(a: Option<f64>, b: Option<f64>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.total_cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// The overview of `evening` with `results`, the result that counts for
/// each run (its id and document); the names of the runs are left to
/// [`crate::Database::evening_overview`].
pub fn evening_overview(
    evening: &Evening,
    results: &HashMap<String, (i64, RaceResult)>,
) -> EveningOverview {
    let found: Vec<Option<&(i64, RaceResult)>> = evening
        .runs()
        .into_iter()
        .map(|run| run.and_then(|run| results.get(run)))
        .collect();
    let sections = evening
        .sections
        .iter()
        .zip(&found)
        .map(|(section, result)| OverviewSection {
            kind: section.kind,
            race_profile: section.race_profile.clone(),
            profile_name: section.profile_name.clone(),
            status: section.status,
            result: result.map(|(id, _)| *id),
            started_at: result.map(|(_, result)| result.started_at.clone()),
            name: None,
        })
        .collect();
    let decided = evening.final_race();
    let final_race = decided.or_else(|| evening.last_race_done());
    let pole_from = match final_race {
        Some(index) => evening.qualifying_before(index),
        None => evening.sections.iter().rposition(|section| {
            section.kind == SectionKind::Qualifying && section.status == SectionStatus::Done
        }),
    };

    let mut rows: Vec<OverviewRow> = Vec::new();
    for (index, result) in found.iter().enumerate() {
        let Some((_, result)) = result else { continue };
        for entry in &result.entries {
            let Some(competitor) = competitor_of(entry) else {
                continue;
            };
            let at = match rows
                .iter()
                .position(|row| row.competitor.key == competitor.key)
            {
                Some(at) => at,
                None => {
                    rows.push(OverviewRow {
                        competitor: competitor.clone(),
                        place: None,
                        place_to: None,
                        disqualified: false,
                        cells: vec![None; found.len()],
                        pole: false,
                        best_lap_s: None,
                        fastest_lap: false,
                    });
                    rows.len() - 1
                }
            };
            let row = &mut rows[at];
            // Named as in the latest section.
            let known_year = row.competitor.birth_year;
            row.competitor = competitor;
            row.competitor.birth_year = row.competitor.birth_year.or(known_year);
            let cell = cell_of(entry);
            if !cell.disqualified
                && let Some(best) = cell.best_lap_s
                && row.best_lap_s.is_none_or(|held| best < held)
            {
                row.best_lap_s = Some(best);
            }
            if Some(index) == final_race {
                row.place = Some(cell.place);
                row.place_to = cell.place_to;
                row.disqualified = cell.disqualified;
            }
            if Some(index) == pole_from && cell.place == 1 && !cell.disqualified {
                row.pole = true;
            }
            row.cells[index] = Some(cell);
        }
    }
    show_needed_years(rows.iter_mut().map(|row| &mut row.competitor));
    let fastest_lap_s = rows
        .iter()
        .filter_map(|row| row.best_lap_s)
        .min_by(f64::total_cmp);
    for row in &mut rows {
        row.fastest_lap = fastest_lap_s.is_some() && row.best_lap_s == fastest_lap_s;
    }
    rows.sort_by(|a, b| {
        match (a.place, b.place) {
            (Some(a), Some(b)) => a.cmp(&b),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        }
        .then_with(|| less(a.best_lap_s, b.best_lap_s))
        .then_with(|| a.competitor.name.cmp(&b.competitor.name))
    });
    EveningOverview {
        sections,
        final_race,
        final_decided: decided.is_some(),
        pole_from,
        fastest_lap_s,
        rows,
    }
}

/// The evening's overview as a file of its own.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EveningFile {
    pub format: &'static str,
    pub version: u32,
    /// When the file was written, in UTC.
    pub exported_at: String,
    pub name: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub sections: Vec<FileSection>,
    /// The final race's number, counting from 1.
    pub final_race: Option<usize>,
    pub final_decided: bool,
    pub fastest_lap_s: Option<f64>,
    pub rows: Vec<OverviewRow>,
}

/// A section as the file has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileSection {
    /// Counting from 1, in the order of the rows' cells.
    pub number: usize,
    pub kind: SectionKind,
    pub race_profile: String,
    pub profile_name: String,
    pub status: SectionStatus,
    /// The id of the result in the installation that wrote the file.
    pub result: Option<i64>,
}

impl EveningFile {
    pub fn new(evening: &Evening, overview: &EveningOverview, exported_at: String) -> Self {
        EveningFile {
            format: EVENING_FORMAT,
            version: EVENING_VERSION,
            exported_at,
            name: evening.name.clone(),
            // Only a begun one is exported.
            started_at: evening.started_at.clone().unwrap_or_default(),
            finished_at: evening.finished_at.clone(),
            sections: overview
                .sections
                .iter()
                .enumerate()
                .map(|(index, section)| FileSection {
                    number: index + 1,
                    kind: section.kind,
                    race_profile: section.race_profile.clone(),
                    profile_name: section.profile_name.clone(),
                    status: section.status,
                    result: section.result,
                })
                .collect(),
            final_race: overview.final_race.map(|index| index + 1),
            final_decided: overview.final_decided,
            fastest_lap_s: overview.fastest_lap_s,
            rows: overview.rows.clone(),
        }
    }

    pub fn to_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(self).expect("an evening serializes");
        json.push('\n');
        json
    }
}

fn seconds(value: Option<f64>) -> String {
    value.map(|s| format!("{s:.3}")).unwrap_or_default()
}

fn place_text(place: usize, to: Option<usize>, disqualified: bool) -> String {
    if disqualified {
        return "DSQ".to_owned();
    }
    match to {
        Some(to) if to != place => format!("{place}-{to}"),
        _ => place.to_string(),
    }
}

/// The overview as CSV: place in the final race, name, short name, pole,
/// best lap, fastest lap, then a column per section driven (named by its
/// number, kind and race profile): a race's place, a qualifying's place
/// and best lap, a practice's best lap. Places shared as `5-8`, a
/// disqualification `DSQ`, a section without the competitor empty.
pub fn evening_csv(overview: &EveningOverview) -> String {
    let driven: Vec<usize> = overview
        .sections
        .iter()
        .enumerate()
        .filter(|(_, section)| section.result.is_some())
        .map(|(index, _)| index)
        .collect();
    let mut csv = String::from("place,name,short_name,pole,best_lap_s,fastest_lap");
    for &index in &driven {
        let section = &overview.sections[index];
        let kind = match section.kind {
            SectionKind::Practice => "practice",
            SectionKind::Qualifying => "qualifying",
            SectionKind::Race => "race",
        };
        csv.push(',');
        csv.push_str(&csv_field(&format!(
            "{} {kind} {}",
            index + 1,
            section.profile_name
        )));
    }
    csv.push('\n');
    for row in &overview.rows {
        let place = row
            .place
            .map(|place| place_text(place, row.place_to, row.disqualified))
            .unwrap_or_default();
        csv.push_str(&format!(
            "{place},{},{},{},{},{}",
            csv_field(&with_year(&row.competitor.name, row.competitor.birth_year)),
            csv_field(&row.competitor.short_name),
            u8::from(row.pole),
            seconds(row.best_lap_s),
            u8::from(row.fastest_lap),
        ));
        for &index in &driven {
            csv.push(',');
            let Some(cell) = &row.cells[index] else {
                continue;
            };
            let text = match overview.sections[index].kind {
                SectionKind::Race => place_text(cell.place, cell.place_to, cell.disqualified),
                SectionKind::Qualifying => format!(
                    "{} {}",
                    place_text(cell.place, cell.place_to, cell.disqualified),
                    seconds(cell.best_lap_s)
                )
                .trim()
                .to_owned(),
                SectionKind::Practice => seconds(cell.best_lap_s),
            };
            csv.push_str(&csv_field(&text));
        }
        csv.push('\n');
    }
    csv
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evening::{EveningSection, SectionStatus};
    use crate::results::tests::sample;
    use crate::results::{ResultDriver, ResultKind, ResultSharedPlace, ResultTeam};

    fn section(kind: SectionKind) -> EveningSection {
        EveningSection {
            kind,
            race_profile: "p".to_owned(),
            profile_name: "Profile".to_owned(),
            status: SectionStatus::Pending,
            run: None,
        }
    }

    /// A result of `kind` with drivers `ids` placed in this order, each
    /// with the best lap given.
    fn result(kind: ResultKind, drivers: &[(i64, f64)]) -> RaceResult {
        let mut result = sample();
        result.kind = kind;
        let template = result.entries[0].clone();
        result.entries = drivers
            .iter()
            .enumerate()
            .map(|(index, &(id, best))| ResultEntry {
                reaction_s: None,
                start_gap_s: None,
                metre_lap: None,
                position: index + 1,
                driver: Some(ResultDriver {
                    id,
                    name: format!("Driver {id}"),
                    short_name: format!("D{id:02}"),
                    birth_year: None,
                }),
                best_lap_s: Some(best),
                ..template.clone()
            })
            .collect();
        result
    }

    /// An evening of practice, qualifying and two races, with the runs
    /// `p`, `q`, `r1`, `r2` driven as far as `driven`.
    fn evening(driven: usize) -> Evening {
        let mut evening = Evening::new(
            "Night",
            "2026-12-16T18:00:00Z".to_owned(),
            vec![
                section(SectionKind::Practice),
                section(SectionKind::Qualifying),
                section(SectionKind::Race),
                section(SectionKind::Race),
            ],
        );
        for (index, run) in ["p", "q", "r1", "r2"].iter().take(driven).enumerate() {
            let kind = evening.sections[index].kind;
            assert!(evening.run_began(run, Some(kind)));
            evening.run_saved(run);
        }
        evening
    }

    fn results() -> HashMap<String, (i64, RaceResult)> {
        let mut found = HashMap::new();
        found.insert(
            "p".to_owned(),
            (
                1,
                result(ResultKind::Practice, &[(2, 3.9), (1, 4.2), (4, 4.4)]),
            ),
        );
        found.insert(
            "q".to_owned(),
            (
                2,
                result(ResultKind::Qualifying, &[(1, 4.0), (2, 4.1), (3, 4.3)]),
            ),
        );
        found.insert(
            "r1".to_owned(),
            (
                3,
                result(ResultKind::Race, &[(2, 4.05), (1, 4.1), (3, 4.2)]),
            ),
        );
        found.insert(
            "r2".to_owned(),
            (
                4,
                result(ResultKind::Race, &[(3, 4.15), (1, 4.12), (2, 4.0)]),
            ),
        );
        found
    }

    #[test]
    fn rows_follow_the_final_race_with_pole_and_fastest_lap() {
        let overview = evening_overview(&evening(4), &results());
        assert_eq!(overview.final_race, Some(3));
        assert!(overview.final_decided);
        assert_eq!(overview.pole_from, Some(1));
        assert_eq!(overview.fastest_lap_s, Some(3.9));
        let keys: Vec<_> = overview
            .rows
            .iter()
            .map(|row| row.competitor.key.as_str())
            .collect();
        // Driver 4 drove only the practice.
        assert_eq!(keys, ["d3", "d1", "d2", "d4"]);
        let first = &overview.rows[0];
        assert_eq!(first.place, Some(1));
        assert!(!first.pole);
        let second = &overview.rows[1];
        assert!(second.pole);
        assert_eq!(second.cells[1].as_ref().unwrap().best_lap_s, Some(4.0));
        assert_eq!(second.cells[2].as_ref().unwrap().place, 2);
        let third = &overview.rows[2];
        assert!(third.fastest_lap);
        assert_eq!(third.best_lap_s, Some(3.9));
        assert_eq!(overview.rows[3].place, None);
        assert_eq!(overview.rows[3].cells[2], None);
        assert_eq!(
            overview
                .sections
                .iter()
                .map(|s| s.result)
                .collect::<Vec<_>>(),
            [Some(1), Some(2), Some(3), Some(4)]
        );
    }

    #[test]
    fn the_last_race_driven_stands_in_for_the_final() {
        let overview = evening_overview(&evening(3), &results());
        assert_eq!(overview.final_race, Some(2));
        assert!(!overview.final_decided);
        assert_eq!(overview.rows[0].competitor.key, "d2");
        assert_eq!(overview.sections[3].result, None);
        assert_eq!(overview.sections[3].status, SectionStatus::Pending);
        // Before any race, the pole of the last qualifying.
        let overview = evening_overview(&evening(2), &results());
        assert_eq!(overview.final_race, None);
        assert_eq!(overview.pole_from, Some(1));
        assert!(overview.rows.iter().any(|row| row.pole));
    }

    #[test]
    fn shared_places_teams_and_disqualified_entries() {
        let mut found = results();
        let mut bracket = result(ResultKind::Meeting, &[(1, 4.1), (2, 4.2), (3, 3.0)]);
        bracket.entries[1].shared_place = Some(ResultSharedPlace { from: 2, to: 3 });
        bracket.entries[2].shared_place = Some(ResultSharedPlace { from: 2, to: 3 });
        bracket.entries[2].disqualified = true;
        bracket.entries[0].team = Some(ResultTeam {
            id: None,
            name: "Blue".to_owned(),
            short_name: "BLU".to_owned(),
        });
        found.insert("r2".to_owned(), (4, bracket));
        let overview = evening_overview(&evening(4), &found);
        let row = |key: &str| {
            overview
                .rows
                .iter()
                .find(|row| row.competitor.key == key)
                .unwrap()
        };
        assert_eq!(row("nBlue").place, Some(1));
        assert!(row("nBlue").competitor.team);
        assert_eq!(row("d2").place, Some(2));
        assert_eq!(row("d2").place_to, Some(3));
        assert!(row("d3").disqualified);
        // A disqualified entry's lap is no fastest lap.
        assert_eq!(overview.fastest_lap_s, Some(3.9));
        let csv = evening_csv(&overview);
        let lines: Vec<_> = csv.lines().collect();
        assert_eq!(
            lines[0],
            "place,name,short_name,pole,best_lap_s,fastest_lap,1 practice Profile,\
             2 qualifying Profile,3 race Profile,4 race Profile"
        );
        assert!(lines.contains(&"2-3,Driver 2,D02,0,3.900,1,3.900,2 4.100,1,2-3"));
        assert!(lines.iter().any(|line| line.starts_with("DSQ,Driver 3")));
    }

    #[test]
    fn drivers_of_the_same_name_show_the_year_a_result_gives() {
        let mut results = results();
        for (_, result) in results.values_mut() {
            for entry in &mut result.entries {
                let driver = entry.driver.as_mut().unwrap();
                if driver.id < 3 {
                    driver.name = "Jonas Keller".to_owned();
                }
            }
        }
        // Only the oldest run needed the years; driver 3 shares no name.
        let (_, first) = results.get_mut("p").unwrap();
        for entry in &mut first.entries {
            let driver = entry.driver.as_mut().unwrap();
            driver.birth_year = Some(1980 + driver.id as i32);
        }
        let overview = evening_overview(&evening(3), &results);
        for row in &overview.rows {
            let expected = match row.competitor.driver.unwrap() {
                1 => Some(1981),
                2 => Some(1982),
                _ => None,
            };
            assert_eq!(row.competitor.birth_year, expected, "{row:?}");
        }
        assert!(evening_csv(&overview).contains("Jonas Keller (1981),D01"));
    }
}
