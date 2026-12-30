//! Events in a race worth announcing ([`AnnouncementDto`]).

use slotpilot_cc::Lanes;

use super::*;

/// An event in a race worth announcing. `lane` counts from 0; times are
/// milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = Announcement)]
pub enum AnnouncementDto {
    /// A car passed start/finish while the start lights were red;
    /// `aborted`: the countdown stopped, else the start goes ahead.
    FalseStart {
        lane: usize,
        aborted: bool,
    },
    /// The controller's own start lights caught a car moving early, but
    /// the controller does not say which (a Carrera Control Unit): the
    /// countdown was called off and counts down again, without a penalty.
    FalseStartRestart,
    RaceStarted,
    RaceRestarted,
    /// A Le Mans start counts down: the drivers go to their start
    /// positions, away from their controllers, until the green.
    ToStartPositions,
    /// A chaos button paused the race: the one of `lane`, or one without
    /// a lane (`None`), e.g. a marshal's.
    ChaosCalled {
        #[schema(required = true)]
        lane: Option<usize>,
        /// Every lane of a button that several lanes share, in order;
        /// `lane` is the first of them. Missing for one of a single lane
        /// or of none.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        #[schema(required = false)]
        lanes: Vec<usize>,
        /// The standings rows of who drives on the lanes, in the same
        /// order; missing where each is the lane, which is always so but
        /// in a qualifying one at a time.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        #[schema(required = false)]
        rows: Vec<usize>,
    },
    /// The connection to the track controller broke, which paused the
    /// race.
    ConnectionLost,
    /// A start button at the track was held, but nothing could start or
    /// resume: `reason` says why.
    StartRefused {
        reason: StartRefusal,
    },
    /// Every lane that must be ready to start the race or the next heat
    /// now is, by its ready button or race control.
    AllReady,
    RacePaused,
    RaceResumed,
    RaceDiscarded,
    TimeUp,
    RaceOver {
        #[schema(required = true)]
        winner: Option<usize>,
    },
    /// A heat of a race in heats is over; `heat` counts from 1.
    HeatOver {
        heat: usize,
    },
    /// A heat (or a run of a qualifying of several) was dropped without a
    /// result and is driven again; `heat` counts from 1.
    HeatDiscarded {
        heat: usize,
    },
    /// A race in heats is over; `winner` leads the overall standings. Also
    /// a qualifying whose drivers take turns (`qualifying.plan` of the
    /// snapshot), with whoever is on pole, and a practice whose best driver
    /// has no lane at the end.
    MeetingOver {
        #[schema(required = true)]
        winner: Option<DriverRef>,
    },
    LapCompleted {
        lane: usize,
        lap: usize,
        time_ms: u64,
    },
    PersonalBest {
        lane: usize,
        time_ms: u64,
    },
    FastestLap {
        lane: usize,
        time_ms: u64,
    },
    /// The fastest lap ever driven on the track profile, of all saved
    /// runs, beaten by the driver of `lane`.
    TrackRecord {
        lane: usize,
        time_ms: u64,
    },
    /// The driver of `lane` went faster through their speed trap than
    /// anyone before in the run (in the heat), at `speed_mm_s` (the
    /// model's own speed). The first speed only sets the mark.
    TopSpeed {
        lane: usize,
        speed_mm_s: u32,
        /// The scale of the car (the race profile's, else the car's), to
        /// scale the speed up; `None` if unknown.
        #[schema(required = true)]
        scale: Option<u32>,
    },
    /// The car of `lane` made a pit stop: it stood `stood_ms` at its
    /// refuel point.
    PitStop {
        lane: usize,
        stood_ms: u64,
    },
    /// The team car of `lane` went to `driver`, by race control or as
    /// planned.
    DriverChange {
        lane: usize,
        driver: DriverRef,
    },
    /// The planned change of the team car of `lane` to `driver` is due;
    /// it is made at the car's next pit stop.
    DriverChangeDue {
        lane: usize,
        team: TeamRef,
        driver: DriverRef,
    },
    /// The team on `lane` broke `rule` (of the driver `driver`, if about
    /// one); race control decides.
    DriverChangeRule {
        lane: usize,
        rule: ChangeRuleDto,
        #[schema(required = true)]
        driver: Option<DriverRef>,
    },
    /// The plan hands the team car of `lane` to `driver` in `in_s`
    /// seconds.
    DriverChangeSoon {
        lane: usize,
        team: TeamRef,
        driver: DriverRef,
        in_s: u64,
    },
    LeadChange {
        lane: usize,
    },
    FinalLap {
        lane: usize,
    },
    Finished {
        lane: usize,
        position: usize,
    },
    /// The tank of `lane` dropped to `percent`, one of the race profile's
    /// reminder levels.
    FuelLow {
        lane: usize,
        percent: u8,
    },
    FuelEmpty {
        lane: usize,
    },
    /// The tires of `lane` wore down to `percent`, one of the race
    /// profile's reminder levels.
    TiresLow {
        lane: usize,
        percent: u8,
    },
    /// The tires of `lane` wore below the race profile's worn level.
    TiresWorn {
        lane: usize,
    },
    /// The car of `lane` got new tires: rain tires (`rain`) or slicks.
    TiresChanged {
        lane: usize,
        rain: bool,
    },
    /// Rain begins in `in_ms`.
    RainComing {
        in_ms: u64,
    },
    /// Rain ends in `in_ms`.
    RainEnding {
        in_ms: u64,
    },
    /// Rain began.
    RainStarted,
    /// Rain ended.
    RainStopped,
    /// In a knock-out race the section ends soon, and the driver of
    /// `lane` is last.
    KnockoutWarning {
        lane: usize,
    },
    /// In a knock-out race the driver of `lane` is out: their lane loses
    /// power.
    KnockedOut {
        lane: usize,
    },
    /// The driver of `lane` got `penalty`.
    Penalty {
        lane: usize,
        penalty: PenaltyDto,
    },
    /// The driver of `lane` served a stop-and-go.
    StopAndGoServed {
        lane: usize,
    },
    /// In a qualifying one at a time, the run of the driver of `lane` is
    /// over; they stand in this position (from 1) for now.
    QualifyingRunOver {
        lane: usize,
        position: usize,
    },
    /// In a qualifying in groups, group `group` (counting from 1) is done,
    /// also the last; `leader` leads the qualifying for now, if anyone has
    /// a lap.
    QualifyingGroupOver {
        group: usize,
        #[schema(required = true)]
        leader: Option<DriverRef>,
    },
    /// The best start of a start through a start mode: the driver of
    /// `lane` reacted fastest, in `reaction_ms` from the green to their
    /// first pass at start/finish or a timing point. Once per start, as
    /// soon as every driver taking part reacted, at the latest 10 s after
    /// the (last) green; of drivers on exactly the same time, the one on
    /// the first track lane. In qualifying `lane` is the lane whose driver
    /// it is.
    BestStart {
        lane: usize,
        reaction_ms: u32,
    },
    /// In a pursuit race, `lane` got its own green, after its start gap:
    /// its track power comes on and its passes count. Not for the lanes
    /// that start with the first green.
    LaneGo {
        lane: usize,
    },
}

impl AnnouncementDto {
    /// A chaos button or switch of `lanes` paused the race.
    pub fn chaos_called(lanes: impl Into<Lanes>) -> AnnouncementDto {
        let lanes = lanes.into();
        AnnouncementDto::ChaosCalled {
            lane: lanes.first(),
            lanes: lanes.several(),
            rows: Vec::new(),
        }
    }
}
