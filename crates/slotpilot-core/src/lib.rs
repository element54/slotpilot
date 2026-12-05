//! Race logic: modes, laps, times, fuel, qualifying and scoring, free of hardware and network code.

pub mod announce;
pub mod lap;
pub mod practice;
pub mod qualifying;
pub mod race;
pub mod time;

pub use announce::{Announcement, Announcer};
pub use lap::{FirstPass, LaneTimer, PassOutcome, Rejection};
pub use practice::{Practice, PracticeEnd, PracticeRanking, PracticeRules, PracticeStanding};
pub use qualifying::{
    ParticipantId, Qualifying, QualifyingControlError, QualifyingFormat, QualifyingLength,
    QualifyingPass, QualifyingRejection, QualifyingRules, QualifyingSetupError, QualifyingStanding,
    QualifyingState,
};
pub use race::{
    ControlError, FinishRule, Gap, LaneSettings, PauseRules, Race, RaceClockOnPause, RaceMode,
    RacePass, RaceRejection, RaceRules, RaceState, RunningLapOnPause, Standing, TrackSettings,
};
pub use time::Timestamp;
