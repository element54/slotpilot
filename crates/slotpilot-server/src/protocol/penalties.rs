//! Penalties and corrections: as race control gives them, and as the
//! snapshot and the status show them.

use super::*;

/// A correction of a lane's laps; laps count from 1 as the corrected laps
/// stand, times in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = Correction)]
pub enum CorrectionDto {
    /// The lap held a pass the sensor missed: it becomes two laps.
    SplitLap { lap: usize },
    /// The lap was no lap: its time goes into the next.
    RemoveLap { lap: usize },
    /// The lap took `time_ms`; the next lap gets the difference.
    SetLapTime { lap: usize, time_ms: u64 },
    /// Laps added (taken off, if negative) without times; at most 10000
    /// at once, else refused as `invalid`.
    AdjustLaps {
        #[schema(minimum = -10_000, maximum = 10_000)]
        laps: i64,
    },
}

/// A correction made in the run under way or just over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = CorrectionEntry)]
pub struct CorrectionEntryDto {
    pub id: usize,
    /// The heat, counting from 0, in a race in heats, or the run in a
    /// qualifying whose drivers take turns (`qualifying.plan`).
    #[schema(required = true)]
    pub heat: Option<usize>,
    /// The standings row it is for: the lane, in qualifying the
    /// participant.
    pub lane: usize,
    pub correction: CorrectionDto,
    /// Taken back; it has no effect.
    pub revoked: bool,
}

/// A penalty; times in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = Penalty)]
pub enum PenaltyDto {
    /// Added to the driver's total time.
    Time {
        time_ms: u64,
    },
    /// Taken off the driver's laps; in qualifying, the best laps struck.
    /// At most 10000 at once, else refused as `invalid`.
    Laps {
        #[schema(maximum = 10_000)]
        laps: usize,
    },
    /// Stand still at the lane's refuel point, or over start/finish.
    StopAndGo,
    Disqualified,
}

/// A rule of driver changes in the race profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ChangeRule)]
pub enum ChangeRuleDto {
    /// Too few changes.
    MinChanges,
    /// A driver too long at a stretch.
    MaxStint,
    /// A driver drove too little of the team's time.
    MinShare,
}

/// A penalty given in the run under way or just over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PenaltyEntry)]
pub struct PenaltyEntryDto {
    pub id: usize,
    /// The heat, counting from 0, in a race in heats, or the run in a
    /// qualifying whose drivers take turns (`qualifying.plan`).
    #[schema(required = true)]
    pub heat: Option<usize>,
    /// The standings row it is for: the lane, in qualifying the
    /// participant.
    pub lane: usize,
    pub penalty: PenaltyDto,
    pub status: ResultPenaltyStatus,
    /// The driver's laps when it was given.
    pub lap: usize,
    #[schema(required = true)]
    pub name: Option<String>,
    pub source: PenaltySource,
}

/// The penalties of the chosen race profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PenaltyRules)]
pub struct PenaltyRulesDto {
    pub catalog: Vec<NamedPenaltyDto>,
    pub stop_and_go: StopAndGoRulesDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = NamedPenalty)]
pub struct NamedPenaltyDto {
    pub name: String,
    pub penalty: PenaltyDto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = StopAndGoRules)]
pub struct StopAndGoRulesDto {
    pub stand_ms: u64,
    pub within_laps: usize,
    pub replacement_ms: u64,
}

/// A stop-and-go a driver still has to serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = StopAndGo)]
pub struct StopAndGoDto {
    /// Laps the driver may still complete before it is replaced; 0: it
    /// must be served on the lap under way.
    pub laps_left: usize,
    /// How long the car has stood still for it so far; `None` while it
    /// does not stand there.
    #[schema(required = true)]
    pub stand_ms: Option<u64>,
}
