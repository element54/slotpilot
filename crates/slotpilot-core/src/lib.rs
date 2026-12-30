//! Race logic: modes, laps, times, fuel, tires, rain, qualifying, heats and scoring, free of hardware and network code.

pub mod announce;
pub mod bounce;
pub mod bracket;
pub mod consistency;
pub mod correction;
pub mod device_id;
pub mod driving_style;
pub mod figures;
pub mod fuel;
pub mod heats;
pub mod knockout;
pub mod lap;
pub mod meeting;
pub mod penalty;
pub mod practice;
pub mod practice_announce;
pub mod pursuit;
pub mod qualifying;
pub mod qualifying_announce;
pub mod race;
pub mod reaction;
pub mod start_lights;
pub mod sync;
pub mod time;
pub mod tires;
pub mod weather;

/// Most lanes a track can have: the one limit that track profiles, wiring
/// configs, lane assignments and the file schemas share.
pub const MAX_LANES: usize = 16;

pub use announce::{Announcement, Announcer};
pub use bounce::{BounceRule, BounceWatch};
pub use bracket::{Bracket, BracketDuel, Feed, Outcome, Place, Side, seed_order};
pub use consistency::{
    Consistency, DEFAULT_OUTLIER_PERCENT, RATED_LAPS, RaceSpread, RatedLap, consistency,
    race_spread,
};
pub use correction::{
    Correction, CorrectionBook, CorrectionError, CorrectionId, CorrectionRecord,
    MAX_LAP_ADJUSTMENT, TimedLap,
};
pub use driving_style::{
    Consumption, DrivingStyle, ESTIMATED_FROM_LAPS, LapUse, Pace, StyleReference, Thirst,
};
pub use figures::{Adding, Figures, HeatFigures};
pub use fuel::{EmptyTank, FULL_TANK, FuelGauge, FuelRules, Inflow, Refuelling, Tank};
pub use heats::{GroupSeeding, HEAT_PLAN_VERSION, LaneRotation, Seat, group_heats, rotation_heats};
pub use knockout::{
    Knockout, KnockoutDue, KnockoutEvent, KnockoutInterval, KnockoutRules, KnockoutState,
};
pub use lap::{FirstPass, LaneTimer, PassOutcome, Rejection};
pub use meeting::{
    BracketView, DuelEntrant, DuelSide, DuelView, Heat, HeatResult, HeatStanding, Meeting,
    MeetingControlError, MeetingFormat, MeetingPass, MeetingRejection, MeetingRules,
    MeetingSetupError, MeetingStanding, MeetingState, OpenMetreLap, Round,
};
pub use penalty::{
    MAX_PENALTY_LAPS, MAX_PENALTY_NAME_CHARS, Penalty, PenaltyBook, PenaltyError, PenaltyId,
    PenaltyRecord, PenaltyStatus, StopAndGoDue, StopAndGoRules,
};
pub use practice::{Practice, PracticeEnd, PracticeRanking, PracticeRules, PracticeStanding};
pub use practice_announce::PracticeAnnouncer;
pub use pursuit::{PursuitOrder, PursuitRules};
pub use qualifying::{
    Drive, ParticipantId, Qualifying, QualifyingControlError, QualifyingFormat, QualifyingLength,
    QualifyingPass, QualifyingRejection, QualifyingRules, QualifyingSetupError, QualifyingStanding,
    QualifyingState,
};
pub use qualifying_announce::{QualifyingAnnouncement, QualifyingAnnouncer};
pub use race::{
    ClockInflow, ControlError, FinishRule, Gap, LaneLevels, LaneSettings, LapLevel,
    LiveConsistency, PauseRules, ROLL_OUT, Race, RaceClockOnPause, RaceMode, RacePass,
    RaceRejection, RaceRules, RaceState, Ranking, RefuelPoint, RunningLapOnPause, Standing,
    TimeEnd, TrackSettings,
};
pub use reaction::Reactions;
pub use start_lights::{LightType, Lights, StartLights, StartMode};
pub use sync::{CondvarExt, LockExt, RwLockExt};
pub use time::Timestamp;
pub use tires::{NEW_TIRES, TireChange, TireGauge, TireLap, TireRules, TireType, Tires, WornTires};
pub use weather::{RainGrid, RainRules, RandomRain, Weather, WeatherChange, WeatherEvent};
