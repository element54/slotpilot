//! The winner screen: the classification, a track record beaten, and the
//! table of the series.

use super::*;

/// The table of a series after the run on the winner screen, best first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PodiumSeries)]
pub struct PodiumSeriesDto {
    /// The series' id.
    pub series: i64,
    pub name: String,
    /// Whom it ranks, and so whose ids the rows' `id` are: drivers' or
    /// saved teams'.
    pub kind: SeriesKind,
    /// The round the run counts for, counting from 1, and its name (may
    /// be empty).
    pub round_number: usize,
    pub round_name: String,
    pub rows: Vec<PodiumSeriesRowDto>,
}

/// A row of the series' table on the winner screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PodiumSeriesRow)]
pub struct PodiumSeriesRowDto {
    pub place: usize,
    /// The driver's or saved team's id.
    pub id: i64,
    pub name: String,
    pub short_name: String,
    /// The driver's year of birth, as the series' table shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub birth_year: Option<i32>,
    /// The points now.
    pub points: u32,
    /// The points of this round; `None` if the competitor did not drive it.
    #[schema(required = true)]
    pub gained: Option<u32>,
}

/// The classification of a run that is over, as the winner screen shows
/// it, or of a heat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Podium)]
pub struct PodiumDto {
    /// `qualifying`: ranked by best lap, the first on pole;
    /// `consistency`: a consistency race, placed by the spread of the lap
    /// times, so there is no gap to the winner.
    pub ranking: PodiumRanking,
    /// In classification order.
    pub entries: Vec<PodiumEntryDto>,
    /// The track record, if a lap of the run beat it.
    #[schema(required = true)]
    pub track_record: Option<RecordBeatenDto>,
    /// The table of the series the run was assigned to, after it; left
    /// out unless it counts for a series.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub series: Option<PodiumSeriesDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PodiumRanking {
    Race,
    Qualifying,
    Consistency,
}

/// One driver of a classification; times in ms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PodiumEntry)]
pub struct PodiumEntryDto {
    /// Counting from 1.
    pub position: usize,
    /// Counting from 0; `None` in the overall result of a race in heats.
    #[schema(required = true)]
    pub lane: Option<usize>,
    #[schema(required = true)]
    pub driver: Option<DriverRef>,
    /// The team's name, if a team drove; `driver` then started.
    #[schema(required = true)]
    pub team: Option<String>,
    /// Where the winner melody of the entry is served: the team's if a
    /// team drove (none for a team without one, never the starting
    /// driver's), else the driver's; `None` without one. Race views play
    /// it instead of the fanfare when the entry wins.
    #[schema(required = true)]
    pub melody: Option<String>,
    /// The car driven, with its image.
    #[schema(required = true)]
    pub car: Option<CarRef>,
    pub laps: usize,
    /// When the last counted lap was completed, penalties included; the
    /// heats added up in a race in heats. `None` before the first lap and
    /// in qualifying.
    #[schema(required = true)]
    pub time_ms: Option<u64>,
    #[schema(required = true)]
    pub best_lap_ms: Option<u64>,
    pub disqualified: bool,
    /// In a race ending with the metre lap, how far the entry got on its
    /// last lap, in marks (the heats added up in a race in heats); on the
    /// same laps more come first. Missing without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub metre_lap: Option<u64>,
    /// In the replay of a result brought by a data import: whether the
    /// driver is not known. The winner screen then shows the team, if one
    /// drove, else that the driver is unknown, not the lane. Missing
    /// otherwise.
    #[serde(skip_serializing_if = "is_false")]
    #[schema(required = false)]
    pub driver_unknown: bool,
}

/// A track record beaten in a run: the fastest lap of the run and the
/// record it beat; times in ms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = RecordBeaten)]
pub struct RecordBeatenDto {
    /// Counting from 0; `None` in the overall result of a race in heats and
    /// in a qualifying by turns.
    #[schema(required = true)]
    pub lane: Option<usize>,
    #[schema(required = true)]
    pub driver: Option<DriverRef>,
    pub time_ms: u64,
    /// The record before the run.
    pub previous_ms: u64,
}
