//! Race logic: modes, laps, times, fuel, qualifying and scoring, free of hardware and network code.

pub mod lap;
pub mod race;
pub mod time;

pub use lap::{FirstPass, LaneTimer, PassOutcome, Rejection};
pub use race::{
    FinishRule, Gap, LaneSettings, Race, RaceMode, RacePass, RaceRejection, RaceSettings, Standing,
};
pub use time::Timestamp;
