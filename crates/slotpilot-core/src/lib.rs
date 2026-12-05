//! Race logic: modes, laps, times, fuel, qualifying and scoring, free of hardware and network code.

pub mod lap;
pub mod race;
pub mod time;

pub use lap::{FirstPass, LaneTimer, PassOutcome, Rejection};
pub use race::{
    ControlError, FinishRule, Gap, LaneSettings, PauseRules, Race, RaceClockOnPause, RaceMode,
    RacePass, RaceRejection, RaceRules, RaceState, RunningLapOnPause, Standing, TrackSettings,
};
pub use time::Timestamp;
