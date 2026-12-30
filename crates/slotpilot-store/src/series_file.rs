//! A series' table as a file of its own: the `slotpilot.series` format
//! (described by `schemas/slotpilot.series.v1.schema.json`), with the
//! series' rules, its rounds and the table as it stands, for other
//! programs; and as CSV for spreadsheets. Written only, never read back.

use serde::Serialize;

use crate::csv::csv_field;
use crate::namesakes::with_year;
use crate::series::{PointsScheme, Series, SeriesKind, TieBreak};
use crate::series_table::{Cell, Competitor, Table};

pub const SERIES_FORMAT: &str = "slotpilot.series";
pub const SERIES_VERSION: u32 = 1;

/// The file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SeriesFile {
    pub format: &'static str,
    pub version: u32,
    /// When the file was written, in UTC.
    pub exported_at: String,
    pub name: String,
    pub kind: SeriesKind,
    pub scheme: PointsScheme,
    pub drop_results: u32,
    pub tie_break: TieBreak,
    pub closed: bool,
    pub rounds: Vec<FileRound>,
    pub table: Vec<FileRow>,
}

/// A round as the file has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileRound {
    /// Counting from 1, in the order of the table's cells.
    pub number: usize,
    pub name: String,
    pub date: Option<String>,
    pub track: Option<String>,
    /// The id of the race result in the installation that wrote the file.
    pub race_result: Option<i64>,
    pub qualifying_result: Option<i64>,
}

/// A row of the table as the file has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileRow {
    pub place: usize,
    pub competitor: Competitor,
    pub total: u32,
    pub cells: Vec<Cell>,
}

impl SeriesFile {
    pub fn new(series: &Series, table: &Table, exported_at: String) -> Self {
        SeriesFile {
            format: SERIES_FORMAT,
            version: SERIES_VERSION,
            exported_at,
            name: series.name.clone(),
            kind: series.kind,
            scheme: series.scheme.clone(),
            drop_results: series.drop_results,
            tie_break: series.tie_break,
            closed: series.closed,
            rounds: series
                .rounds
                .iter()
                .enumerate()
                .map(|(index, round)| FileRound {
                    number: index + 1,
                    name: round.name.clone(),
                    date: round.date.clone(),
                    track: round.track.clone(),
                    race_result: round.race,
                    qualifying_result: round.qualifying,
                })
                .collect(),
            table: table
                .rows
                .iter()
                .map(|row| FileRow {
                    place: row.place,
                    competitor: row.competitor.clone(),
                    total: row.total,
                    cells: row.cells.clone(),
                })
                .collect(),
        }
    }

    pub fn to_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(self).expect("a series serializes");
        json.push('\n');
        json
    }
}

/// The table as CSV: place, name, short name, total, then one column per
/// round (named by the round, else `Day <n>`) with its points, empty for
/// a round not driven; a dropped result in parentheses, a missed round
/// `-`, a disqualification `DSQ`.
pub fn series_csv(series: &Series, table: &Table) -> String {
    let mut csv = String::from("place,name,short_name,total");
    for (index, round) in series.rounds.iter().enumerate() {
        let name = if round.name.is_empty() {
            format!("Day {}", index + 1)
        } else {
            round.name.clone()
        };
        csv.push(',');
        csv.push_str(&csv_field(&name));
    }
    csv.push('\n');
    for row in &table.rows {
        csv.push_str(&format!(
            "{},{},{},{}",
            row.place,
            csv_field(&with_year(&row.competitor.name, row.competitor.birth_year)),
            csv_field(&row.competitor.short_name),
            row.total
        ));
        for cell in &row.cells {
            csv.push(',');
            csv.push_str(&cell_text(cell));
        }
        csv.push('\n');
    }
    csv
}

fn cell_text(cell: &Cell) -> String {
    let Some(points) = cell.points else {
        return String::new();
    };
    let text = if cell.missed {
        "-".to_owned()
    } else if cell.disqualified {
        "DSQ".to_owned()
    } else {
        points.to_string()
    };
    if cell.dropped {
        format!("({text})")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::series::SeriesRound;
    use crate::series_table::Row;

    fn sample() -> (Series, Table) {
        let series = Series {
            id: 1,
            name: "Winter, Cup".to_owned(),
            kind: SeriesKind::Drivers,
            scheme: PointsScheme::club(),
            drop_results: 1,
            tie_break: TieBreak::Places,
            closed: false,
            entrants: Vec::new(),
            plan: Vec::new(),
            rounds: vec![
                SeriesRound {
                    id: 1,
                    name: String::new(),
                    date: Some("2026-12-01".to_owned()),
                    track: Some("home".to_owned()),
                    foreign_track: None,
                    race: Some(5),
                    qualifying: None,
                    evening: None,
                    cancelled: false,
                },
                SeriesRound {
                    id: 2,
                    name: "Finale".to_owned(),
                    date: None,
                    track: None,
                    foreign_track: None,
                    race: None,
                    qualifying: None,
                    evening: None,
                    cancelled: false,
                },
            ],
        };
        let table = Table {
            rows: vec![Row {
                place: 1,
                competitor: Competitor {
                    id: 7,
                    name: "Anna".to_owned(),
                    short_name: "ANN".to_owned(),
                    birth_year: None,
                },
                total: 0,
                cells: vec![
                    Cell {
                        points: Some(10),
                        place: Some(1),
                        dropped: true,
                        ..Cell::default()
                    },
                    Cell::default(),
                ],
            }],
        };
        (series, table)
    }

    #[test]
    fn the_csv_has_a_column_per_round() {
        let (series, table) = sample();
        assert_eq!(
            series_csv(&series, &table),
            "place,name,short_name,total,Day 1,Finale\n1,Anna,ANN,0,(10),\n"
        );
    }

    #[test]
    fn names_a_spreadsheet_would_run_are_made_text() {
        let (series, mut table) = sample();
        table.rows[0].competitor.name = "=HYPERLINK(\"x\")".to_owned();
        assert!(
            series_csv(&series, &table).contains("\n1,\"'=HYPERLINK(\"\"x\"\")\",ANN,"),
            "{}",
            series_csv(&series, &table)
        );
    }

    #[test]
    fn the_file_names_its_format() {
        let (series, table) = sample();
        let file = SeriesFile::new(&series, &table, "2026-12-16T20:00:00Z".to_owned());
        let json: serde_json::Value = serde_json::from_str(&file.to_json()).unwrap();
        assert_eq!(json["format"], "slotpilot.series");
        assert_eq!(json["rounds"][1]["number"], 2);
        assert_eq!(json["table"][0]["cells"][0]["dropped"], true);
    }
}
