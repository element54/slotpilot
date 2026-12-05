//! Race logic: modes, laps, times, fuel, qualifying and scoring, free of hardware and network code.

pub mod lap;
pub mod time;

pub use lap::{FirstPass, LaneTimer, PassOutcome, Rejection};
pub use time::Timestamp;
