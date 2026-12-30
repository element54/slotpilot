//! A race meeting with more drivers than lanes: heats driven one after the
//! other on top of [`Race`], with results added up across heats.

use std::cmp::Reverse;
use std::time::Duration;

use crate::bracket::{Bracket, Outcome, Place, Side};
use crate::consistency::{RaceSpread, race_spread};
use crate::correction::{Correction, CorrectionError, CorrectionId, CorrectionRecord};
use crate::fuel::{FULL_TANK, FuelGauge, Tank};
use crate::heats::{GroupSeeding, LaneRotation, Seat, group_heats, rotation_heats};
use crate::lap::Rejection;
use crate::penalty::{Penalty, PenaltyError, PenaltyId, PenaltyRecord};
use crate::qualifying::ParticipantId;
use crate::race::{
    ControlError, Race, RaceMode, RacePass, RaceRejection, RaceRules, RaceState, Ranking, Standing,
    TimeEnd, TrackSettings,
};
use crate::time::Timestamp;
use crate::tires::{NEW_TIRES, TireGauge, Tires};

/// How the drivers of a meeting are put into heats, from the race profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeetingFormat {
    /// Every driver drives once on every lane; the result adds up all
    /// heats.
    Rotation { rotation: LaneRotation },
    /// Drivers drive heats in groups; the best of the heats drive a final,
    /// which decides their places.
    HeatsAndFinal {
        seeding: GroupSeeding,
        /// Whether each group drives once (`None`) or once on every lane.
        heat_rotation: Option<LaneRotation>,
        /// How many drivers reach the final; `None` for one per lane. Never
        /// more than the lanes or the drivers.
        finalists: Option<usize>,
        /// Whether the final is one heat (`None`) or one heat per lane.
        final_rotation: Option<LaneRotation>,
    },
    /// A tournament bracket: single elimination in duels of two runs with
    /// the lanes swapped, a match for third place, see [`Bracket`]. The
    /// lanes are taken in pairs, one duel on each pair at a time; with an
    /// odd number of lanes the last stays unused.
    Bracket,
}

/// The rules of a meeting, from the race profile.
#[derive(Debug, Clone, PartialEq)]
pub struct MeetingRules {
    /// How each heat is raced.
    pub race: RaceRules,
    pub format: MeetingFormat,
}

/// The part of a meeting a heat belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Round {
    Heats,
    Final,
    /// A run of a duel of a tournament bracket.
    Bracket,
}

/// One heat of the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heat {
    pub round: Round,
    /// Who drives on which lane; lanes left empty have no seat.
    pub seats: Vec<Seat>,
}

/// Why a meeting could not be set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeetingSetupError {
    /// No lane to drive on.
    NoLanes,
    /// The track has no such lane.
    UnknownLane(usize),
    /// The lane appears more than once.
    DuplicateLane(usize),
    /// The participant appears more than once.
    DuplicateParticipant(ParticipantId),
    /// A final for nobody.
    NoFinalists,
    /// A tournament bracket needs two lanes for a duel.
    TooFewLanes,
    /// A tournament bracket needs two drivers.
    TooFewEntrants,
}

/// Where a meeting stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeetingState {
    /// No heat is under way; nothing is timed until race control starts the
    /// next heat.
    BetweenHeats,
    Running,
    Paused,
    /// The time of the heat under way ran out, and race control enters its
    /// metre laps ([`Meeting::enter_metre_laps`]) before it is over.
    TimeUp,
    /// Every heat has been driven, or race control ended the meeting.
    Over,
}

/// Why a race control command was refused during a meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeetingControlError {
    /// A heat is already under way.
    HeatInProgress,
    /// No heat is under way.
    NoHeat,
    /// Only a running heat can be paused.
    NotRunning,
    /// Only a paused heat can be resumed.
    NotPaused,
    /// The meeting is over.
    Over,
    /// The race has no rain.
    NoRain,
    /// Metre laps are only entered once the time of the heat ran out.
    NotTimeUp,
    /// The heat waits for the metre laps of its drivers.
    MetreLapsOwed,
}

/// What happened to a pass reported during a meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeetingPass {
    /// The first pass: timing starts, no lap is completed yet.
    Started,
    /// A lap was completed in the given time.
    Lap(Duration),
    /// A lap was completed that counts, but whose time says nothing, see
    /// [`RacePass::LapOffPace`].
    LapOffPace(Duration),
    /// The last lap of the heat was completed in the given time; this
    /// driver's heat is over.
    Finished(Duration),
    /// The pass was not counted.
    Rejected(MeetingRejection),
}

/// Why a pass was not counted during a meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeetingRejection {
    /// Rejected by the lane's timer.
    Lane(Rejection),
    /// The driver on this lane has already finished the heat.
    AlreadyFinished,
    /// The heat is paused.
    Paused,
    /// No heat is under way.
    NoHeat,
    /// Nobody drives on this lane in the heat under way, or there is no
    /// such lane.
    LaneNotInHeat,
    /// The meeting is over.
    Over,
    /// The lap was driven on an empty tank and does not count.
    EmptyTank,
    /// The driver on this lane is disqualified.
    Disqualified,
    /// The lap was driven on worn tires and does not count.
    WornTires,
    /// The driver on this lane was knocked out of a knock-out final.
    KnockedOut,
}

/// What one participant drove in one heat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeatResult {
    pub participant: ParticipantId,
    pub lane: usize,
    pub laps: usize,
    /// When the last counted lap was completed, on the heat's race clock:
    /// from the start signal, without pauses if the clock stops during
    /// them. Unlike the sum of the lap times, it includes the way to the
    /// line before timing starts.
    pub last_lap_completed: Option<Duration>,
    pub last_lap: Option<Duration>,
    pub best_lap: Option<Duration>,
    /// Whether the participant reached the end of the heat.
    pub finished: bool,
    /// Every counted lap, in order.
    pub lap_times: Vec<Duration>,
    /// The laps of `lap_times`, counted from 1, whose times say nothing
    /// ([`Race::laps_off_pace`]).
    pub laps_off_pace: Vec<usize>,
    /// Penalty time included in `last_lap_completed`.
    pub penalty: Duration,
    /// Laps taken off by penalties; `laps` is without them.
    pub laps_deducted: usize,
    /// A participant disqualified in a heat counts nothing from it.
    pub disqualified: bool,
    /// Race control added laps by hand (more than it took off), which
    /// have no time: `last_lap_completed` is the last pass before them.
    pub laps_added: bool,
    /// In a race ending with the metre lap, the participant's metre lap in
    /// marks, once race control entered it: after their last heat of the
    /// distance only ([`Meeting::owes_metre_lap`]).
    pub metre_lap: Option<u32>,
}

/// A participant without a metre lap for the distance they drove, should
/// the meeting end now ([`Meeting::open_metre_laps`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenMetreLap {
    pub participant: ParticipantId,
    /// The last position noted for them on this distance, in marks; `None`
    /// if none was.
    pub position: Option<u32>,
    /// Whether they have driven since it was noted, so that their car
    /// stands elsewhere now; `false` without a position.
    pub outdated: bool,
}

/// One row of the live standings of the heat under way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeatStanding {
    pub participant: ParticipantId,
    /// As in a race; `lane` is the track lane.
    pub standing: Standing,
}

/// One row of the meeting result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeetingStanding {
    pub participant: ParticipantId,
    /// Whether the participant drives or drove the final. A finalist's
    /// figures are those of the final; everyone else's are those of the
    /// heats.
    pub finalist: bool,
    /// Completed laps, added up over the heats.
    pub laps: usize,
    /// When the last counted lap of each heat was completed (see
    /// [`HeatResult::last_lap_completed`]), added up over the heats.
    pub time: Duration,
    pub best_lap: Option<Duration>,
    /// How many heats the participant has finished driving.
    pub heats: usize,
    /// In a consistency race, the spread of the laps of the heats counted,
    /// each without its first lap and none of a heat the participant was
    /// disqualified in; `None` in any other race.
    pub spread: Option<RaceSpread>,
    /// The time penalties of the heats counted, but those the participant
    /// was disqualified in.
    pub penalty: Duration,
    /// In a tournament bracket, the place, shared by everyone out in the
    /// same round; `None` in any other race.
    pub place: Option<Place>,
    /// In a heat counted, laps were added by hand, so `time` lacks when
    /// they were completed: on the same laps, those whose laps were all
    /// driven come first.
    pub untimed: bool,
    /// In a race ending with the metre lap, how far the participant got on
    /// their last lap of the heats counted, in marks, which places
    /// participants on the same laps; `None` until it was entered after
    /// their last heat. In a race of before, the metre laps of all heats
    /// added up ([`Meeting::add_up_metre_laps`]).
    pub metre_laps: Option<u64>,
}

/// A duel of a tournament bracket as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuelView {
    /// The round, counting from 0; the last is the final's.
    pub round: usize,
    /// The match for third place.
    pub third_place: bool,
    pub sides: [DuelSide; 2],
    /// The heats of its two runs, once planned; never for a duel won
    /// without a race.
    pub runs: Option<[usize; 2]>,
    /// The side that won, once decided (also without a race).
    pub winner: Option<usize>,
}

/// Who is on one side of a duel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuelSide {
    Entrant(DuelEntrant),
    /// Nobody: a bye.
    Bye,
    /// Not known until a duel before it is decided.
    Open,
}

/// A driver in a duel, with the figures of its runs so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DuelEntrant {
    pub participant: ParticipantId,
    /// Counting from 0, the best first.
    pub seed: usize,
    /// Laps of both runs added up, but a run disqualified in.
    pub laps: usize,
    /// The times of the last laps of both runs added up (see
    /// [`HeatResult::last_lap_completed`]), but a run disqualified in.
    pub time: Duration,
    /// Disqualified in either run, which loses the duel.
    pub disqualified: bool,
    /// In either run, laps were added by hand, so `time` lacks when they
    /// were completed: on the same laps, that loses the duel.
    pub untimed: bool,
    /// The metre lap after the second run, in marks: on the same laps, more
    /// win; 0 until entered. In a race of before, those of both runs added
    /// up.
    pub metre_laps: u64,
}

/// A tournament bracket as it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BracketView {
    /// How many rounds the bracket has, the final's included.
    pub rounds: usize,
    /// Round by round, from the top of the bracket; the match for third
    /// place last.
    pub duels: Vec<DuelView>,
}

/// How far a tournament bracket is driven.
#[derive(Debug, Clone)]
struct BracketPlan {
    bracket: Bracket,
    /// Per duel: the heats of its two runs, once planned.
    runs: Vec<Option<[usize; 2]>>,
    /// Per duel: the side that won, fixed once the round after it is
    /// planned, so a penalty given later changes no pairing.
    fixed: Vec<Option<usize>>,
    /// How many rounds have been planned.
    planned: usize,
}

/// A meeting: more drivers than lanes, in heats that race control starts
/// one by one.
///
/// Each heat is a race by the meeting's race rules, on the lanes of its
/// drivers only. Between heats nothing is timed. A heat ends when all its
/// drivers have finished, or early when race control ends it with a result.
/// Results add up across heats: more laps first, then the smaller sum of
/// the times at which each heat's last counted lap was completed, then the
/// seeding order. Within one heat this is the race's own order: more laps,
/// then whoever completed their last lap first. In the heats-and-final
/// format, the final is planned when the last heat is over: the best of the
/// heats in that order, the best on the first lane.
///
/// With fuel, a tank belongs to its driver, not to the lane: unless the
/// rules say otherwise ([`FuelRules::carry_between_heats`]), each driver
/// starts a heat with what they had left at the end of their last one, or
/// at its finish. Every heat of the final starts with full tanks.
///
/// In a race ending with the metre lap, each driver drives one distance
/// over their heats: a car starts a heat where it stopped in the driver's
/// last one ([`Race::start_within_lap`]), and only after a driver's last
/// heat does race control enter how far it got ([`Meeting::owes_metre_lap`]).
/// The laps and that metre lap are the distance. The final is a distance of
/// its own from the line, and so is each duel of a tournament bracket, over
/// its two runs, as their laps together decide it.
///
/// [`FuelRules::carry_between_heats`]: crate::fuel::FuelRules::carry_between_heats
#[derive(Debug, Clone)]
pub struct Meeting {
    track: TrackSettings,
    rules: MeetingRules,
    lanes: Vec<usize>,
    /// In seeding order.
    participants: Vec<ParticipantId>,
    heats: Vec<Heat>,
    /// Parallel to `heats`, one entry per seat.
    results: Vec<Vec<HeatResult>>,
    /// Parallel to `heats`: whether the heat has been driven to its end.
    driven: Vec<bool>,
    /// The heat under way, or the next to start.
    next_heat: usize,
    /// The race of the heat under way; its lanes are the heat's seats.
    current: Option<Race>,
    /// Parallel to `heats`: the race of each heat driven, kept for
    /// penalties given afterwards.
    races: Vec<Option<Race>>,
    /// Indices into `participants`, best first, once the final is seeded.
    finalists: Option<Vec<usize>>,
    /// Race control ended the whole meeting.
    ended: bool,
    /// The tournament bracket, in that format.
    bracket: Option<BracketPlan>,
    /// Laps added by hand count as completed at the last pass before them
    /// (see [`Meeting::rank_added_laps_by_last_pass`]).
    added_laps_at_last_pass: bool,
    /// No pass counts after the time of a heat ran out (see
    /// [`Meeting::stop_dead_at_its_time`]).
    stops_dead: bool,
    /// Every heat begins at the line and ends with metre laps, which are
    /// added up (see [`Meeting::add_up_metre_laps`]).
    adds_up_metre_laps: bool,
    /// A heat race control ends is over at once, also where metre laps are
    /// owed (see [`Meeting::end_heats_without_metre_laps`]).
    ends_without_metre_laps: bool,
    /// Parallel to `heats`, one entry per seat: where the car stopped, in
    /// marks, if race control noted it.
    positions: Vec<Vec<Option<u32>>>,
}

impl Meeting {
    /// A meeting on `lanes` of `track` (track lanes in the order the
    /// seeding fills them) for `participants` in seeding order, e.g. the
    /// qualifying result. No heat is started yet.
    pub fn new(
        track: TrackSettings,
        rules: MeetingRules,
        lanes: Vec<usize>,
        participants: Vec<ParticipantId>,
    ) -> Result<Self, MeetingSetupError> {
        if lanes.is_empty() {
            return Err(MeetingSetupError::NoLanes);
        }
        for (i, &lane) in lanes.iter().enumerate() {
            if lane >= track.lanes.len() {
                return Err(MeetingSetupError::UnknownLane(lane));
            }
            if lanes[..i].contains(&lane) {
                return Err(MeetingSetupError::DuplicateLane(lane));
            }
        }
        for (i, participant) in participants.iter().enumerate() {
            if participants[..i].contains(participant) {
                return Err(MeetingSetupError::DuplicateParticipant(*participant));
            }
        }
        let seats = match rules.format {
            MeetingFormat::Rotation { rotation } => rotation_heats(&participants, &lanes, rotation),
            MeetingFormat::HeatsAndFinal {
                finalists: Some(0), ..
            } => return Err(MeetingSetupError::NoFinalists),
            MeetingFormat::HeatsAndFinal {
                seeding,
                heat_rotation,
                ..
            } => group_heats(&participants, &lanes, seeding, heat_rotation),
            MeetingFormat::Bracket if lanes.len() < 2 => {
                return Err(MeetingSetupError::TooFewLanes);
            }
            MeetingFormat::Bracket if participants.len() < 2 => {
                return Err(MeetingSetupError::TooFewEntrants);
            }
            MeetingFormat::Bracket => Vec::new(),
        };
        let bracket = (rules.format == MeetingFormat::Bracket).then(|| {
            let bracket = Bracket::new(participants.len());
            let duels = bracket.duels().len();
            BracketPlan {
                bracket,
                runs: vec![None; duels],
                fixed: vec![None; duels],
                planned: 0,
            }
        });
        let mut meeting = Self {
            track,
            rules,
            lanes,
            participants,
            heats: Vec::new(),
            results: Vec::new(),
            driven: Vec::new(),
            next_heat: 0,
            current: None,
            races: Vec::new(),
            finalists: None,
            ended: false,
            bracket,
            added_laps_at_last_pass: false,
            stops_dead: false,
            adds_up_metre_laps: false,
            ends_without_metre_laps: false,
            positions: Vec::new(),
        };
        meeting.plan(Round::Heats, seats);
        meeting.plan_bracket();
        Ok(meeting)
    }

    fn plan(&mut self, round: Round, heats: Vec<Vec<Seat>>) {
        for seats in heats {
            self.results.push(seats.iter().map(empty_result).collect());
            self.positions.push(vec![None; seats.len()]);
            self.driven.push(false);
            self.races.push(None);
            self.heats.push(Heat { round, seats });
        }
    }

    /// Takes laps added by hand to a participant who completed laps of
    /// their own in a heat as completed at their last pass, as SlotPilot
    /// did before, in the heats' races as in the standings, the seeding
    /// of the final and a duel. Only for a run begun so, whose journal
    /// must replay as it was raced: anything else places them after the
    /// laps driven.
    pub fn rank_added_laps_by_last_pass(&mut self) {
        self.added_laps_at_last_pass = true;
        if let Some(race) = &mut self.current {
            race.rank_added_laps_by_last_pass();
        }
        for race in self.races.iter_mut().flatten() {
            race.rank_added_laps_by_last_pass();
        }
    }

    /// Counts no pass after the time of a heat ending with the metre lap ran
    /// out, see [`Race::stop_dead_at_its_time`]. Only for a run begun so.
    /// Call it before the first heat.
    pub fn stop_dead_at_its_time(&mut self) {
        self.stops_dead = true;
    }

    /// Has every heat ending with the metre lap begin at the line and end
    /// with a metre lap of each of its drivers, which are added up, as
    /// SlotPilot did before. Only for a run begun so. Call it before the
    /// first heat.
    pub fn add_up_metre_laps(&mut self) {
        self.adds_up_metre_laps = true;
    }

    /// Has [`Meeting::end_heat`] end every heat at once, without the metre
    /// laps its drivers owe, as SlotPilot did before. Only for a run begun
    /// so. Call it before the first heat.
    pub fn end_heats_without_metre_laps(&mut self) {
        self.ends_without_metre_laps = true;
    }

    /// Whether `result` holds laps not all completed at a known time, as
    /// when race control added laps by hand.
    fn untimed(&self, result: &HeatResult) -> bool {
        if result.laps == 0 {
            return false;
        }
        result.last_lap_completed.is_none() || (result.laps_added && !self.added_laps_at_last_pass)
    }

    /// The rules this meeting runs by.
    pub fn rules(&self) -> &MeetingRules {
        &self.rules
    }

    /// All heats planned so far, in driving order. The final is added once
    /// the heats are over.
    pub fn heats(&self) -> &[Heat] {
        &self.heats
    }

    /// What each driver of heat `index` drove, live for the heat under way;
    /// all zero for heats not driven yet.
    pub fn heat_results(&self, index: usize) -> Option<&[HeatResult]> {
        self.results.get(index).map(Vec::as_slice)
    }

    /// Whether heat `index` has been driven to its end, or was under way
    /// when race control ended the meeting.
    pub fn heat_driven(&self, index: usize) -> bool {
        self.driven.get(index).copied().unwrap_or(false)
    }

    /// The heat under way, or the next to start; `None` once the meeting is
    /// over.
    pub fn current_heat(&self) -> Option<usize> {
        (!self.is_over()).then_some(self.next_heat)
    }

    /// The race of the heat under way, e.g. for announcements. Its lane `i`
    /// is seat `i` of the heat, not track lane `i`.
    pub fn heat_race(&self) -> Option<&Race> {
        self.current.as_ref()
    }

    pub fn state(&self) -> MeetingState {
        if self.is_over() {
            return MeetingState::Over;
        }
        match self.current.as_ref().map(Race::state) {
            None => MeetingState::BetweenHeats,
            Some(RaceState::Paused) => MeetingState::Paused,
            Some(RaceState::TimeUp) => MeetingState::TimeUp,
            Some(_) => MeetingState::Running,
        }
    }

    /// Whether every heat has been driven or race control ended the
    /// meeting.
    pub fn is_over(&self) -> bool {
        self.ended || self.next_heat >= self.heats.len()
    }

    /// Starts the next heat with the start signal at `at` (controller time).
    pub fn start_heat(&mut self, at: Timestamp) -> Result<(), MeetingControlError> {
        self.work_out_time_up(at);
        match self.state() {
            MeetingState::Over => return Err(MeetingControlError::Over),
            MeetingState::Running | MeetingState::Paused | MeetingState::TimeUp => {
                return Err(MeetingControlError::HeatInProgress);
            }
            MeetingState::BetweenHeats => {}
        }
        let track = TrackSettings {
            first_pass: self.track.first_pass,
            lanes: self.heats[self.next_heat]
                .seats
                .iter()
                .map(|seat| self.track.lanes[seat.lane])
                .collect(),
        };
        let fuel = self.fuel_left_for(self.next_heat);
        let tires = self.tires_left_for(self.next_heat);
        let mut rules = self.rules.race.clone();
        // Only the final of heats and a final knocks out.
        if self.heats[self.next_heat].round != Round::Final {
            rules.knockout = None;
        }
        // Every heat has a weather of its own, beginning dry.
        if let Some(rain) = &mut rules.rain {
            *rain = rain.for_part(self.next_heat as u64);
        }
        let mut race = Race::start_with(track, rules, at, &fuel, &tires);
        if self.added_laps_at_last_pass {
            race.rank_added_laps_by_last_pass();
        }
        if self.stops_dead {
            race.stop_dead_at_its_time();
        }
        let within: Vec<bool> = self.heats[self.next_heat]
            .seats
            .iter()
            .map(|seat| self.starts_within_lap(self.next_heat, seat.lane))
            .collect();
        race.start_within_lap(&within);
        self.current = Some(race);
        self.owe_metre_laps();
        Ok(())
    }

    /// Whether the heats of `round` end with the metre lap: only a final
    /// that knocks out does not where the others do.
    fn metre_lap_in(&self, round: Round) -> bool {
        let rules = &self.rules.race;
        matches!(rules.mode, RaceMode::Time(_))
            && rules.time_end == TimeEnd::MetreLap
            && (rules.knockout.is_none() || round != Round::Final)
    }

    /// Whether the drivers drive one distance over the heats of `round`,
    /// going on where their cars stopped.
    fn goes_on_in(&self, round: Round) -> bool {
        self.metre_lap_in(round) && !self.adds_up_metre_laps
    }

    /// The other heats of the distance heat `heat` belongs to, as planned
    /// now, in driving order: those of the heats, those of the final, and
    /// in a tournament bracket the other run of its duel.
    fn same_distance(&self, heat: usize) -> Vec<usize> {
        match self.heats[heat].round {
            Round::Bracket => self
                .bracket
                .iter()
                .flat_map(|plan| plan.runs.iter().flatten())
                .find(|runs| runs.contains(&heat))
                .map(|runs| runs.iter().copied().filter(|&run| run != heat).collect())
                .unwrap_or_default(),
            round => (0..self.heats.len())
                .filter(|&other| other != heat && self.heats[other].round == round)
                .collect(),
        }
    }

    /// The seat of `participant` in heat `heat`, if they drive in it.
    fn seat_of(&self, heat: usize, participant: ParticipantId) -> Option<usize> {
        self.heats[heat]
            .seats
            .iter()
            .position(|seat| seat.participant == participant)
    }

    /// Whether heat `heat` is the last of its distance for `participant`,
    /// as planned now.
    fn last_of_distance(&self, heat: usize, participant: ParticipantId) -> bool {
        !self
            .same_distance(heat)
            .into_iter()
            .any(|other| other > heat && self.seat_of(other, participant).is_some())
    }

    /// The heat `participant` drove last before heat `heat` on the same
    /// distance, with their seat in it.
    fn driven_before(&self, heat: usize, participant: ParticipantId) -> Option<(usize, usize)> {
        self.same_distance(heat)
            .into_iter()
            .rev()
            .filter(|&other| other < heat && self.driven[other])
            .find_map(|other| Some((other, self.seat_of(other, participant)?)))
    }

    /// Whether the driver on track lane `lane` of heat `heat` owes a metre
    /// lap once its time ran out: in a race ending with it, when it is
    /// their last heat of the distance. The plan as it is now tells, so a
    /// heat added later is another one to drive. `false` if nobody drives
    /// there.
    pub fn owes_metre_lap(&self, heat: usize, lane: usize) -> bool {
        let Some(planned) = self.heats.get(heat) else {
            return false;
        };
        let Some(seat) = planned.seats.iter().find(|seat| seat.lane == lane) else {
            return false;
        };
        self.metre_lap_in(planned.round)
            && (self.adds_up_metre_laps || self.last_of_distance(heat, seat.participant))
    }

    /// Whether a driver of the heat under way owes a metre lap for it.
    fn metre_laps_owed(&self) -> bool {
        let heat = self.next_heat;
        self.heats.get(heat).is_some_and(|planned| {
            let mut seats = planned.seats.iter();
            seats.any(|seat| self.owes_metre_lap(heat, seat.lane))
        })
    }

    /// Whether race control may note where the car on track lane `lane` of
    /// heat `heat` stopped ([`Meeting::note_positions`]): its driver drives
    /// on from there in a later heat, so they owe no metre lap for this one.
    pub fn takes_position(&self, heat: usize, lane: usize) -> bool {
        self.heats.get(heat).is_some_and(|planned| {
            self.goes_on_in(planned.round) && planned.seats.iter().any(|seat| seat.lane == lane)
        }) && !self.owes_metre_lap(heat, lane)
    }

    /// Tells the race of the heat under way which of its drivers owe a
    /// metre lap, by the plan as it is now.
    fn owe_metre_laps(&mut self) {
        let heat = self.next_heat;
        let Some(seats) = self.heats.get(heat).map(|heat| &heat.seats) else {
            return;
        };
        let owe: Vec<bool> = seats
            .iter()
            .map(|seat| self.owes_metre_lap(heat, seat.lane))
            .collect();
        if let Some(race) = &mut self.current {
            race.owe_metre_laps(&owe);
        }
    }

    /// Works out the end of the heat under way if it ends with the metre
    /// lap and its time ran out by `at`: with nobody owing one, it is over
    /// once the cars have rolled out.
    fn work_out_time_up(&mut self, at: Timestamp) {
        let ends_so = |race: &Race| race.rules().ends_with_metre_lap() && race.time_ran_out(at);
        if self.current.as_ref().is_some_and(ends_so) {
            self.advance(at);
        }
    }

    /// Whether the car on track lane `lane` starts heat `heat` within a
    /// lap, where it stopped in its driver's last heat of the distance, as
    /// far as the heats before are driven. `false` where it starts from the
    /// grid: in a driver's first heat of a distance, in a race not ending
    /// with the metre lap, if the car never crossed the line before, or if
    /// nobody drives there.
    pub fn starts_within_lap(&self, heat: usize, lane: usize) -> bool {
        self.stopped_before(heat, lane).is_some()
    }

    /// The mark at which the car on track lane `lane` starts heat `heat`,
    /// if it starts within a lap ([`Meeting::starts_within_lap`]) and race
    /// control noted where it stopped.
    pub fn start_position(&self, heat: usize, lane: usize) -> Option<u32> {
        let (before, seat) = self.stopped_before(heat, lane)?;
        self.positions[before][seat]
    }

    /// The heat (and seat) after which the car on track lane `lane` of heat
    /// `heat` stood within a lap, to start from there.
    fn stopped_before(&self, heat: usize, lane: usize) -> Option<(usize, usize)> {
        let planned = self.heats.get(heat)?;
        let seat = planned.seats.iter().find(|seat| seat.lane == lane)?;
        if !self.goes_on_in(planned.round) {
            return None;
        }
        let (before, there) = self.driven_before(heat, seat.participant)?;
        self.races[before]
            .as_ref()?
            .within_lap(there)
            .then_some((before, there))
    }

    /// Where the car on track lane `lane` stopped in heat `heat`, in marks,
    /// as race control noted it; `None` if it did not.
    pub fn position(&self, heat: usize, lane: usize) -> Option<u32> {
        let seats = &self.heats.get(heat)?.seats;
        let seat = seats.iter().position(|seat| seat.lane == lane)?;
        self.positions[heat][seat]
    }

    /// Notes where the cars of heat `heat`, which is driven, stopped, in
    /// marks by track lane; `None` takes a note back, and lanes left out
    /// keep theirs. Only for drivers who do not owe a metre lap for it:
    /// theirs stands as entered. A position is where the car starts the
    /// driver's next heat and never counts.
    pub fn note_positions(
        &mut self,
        heat: usize,
        marks: &[Option<u32>],
    ) -> Result<(), MeetingControlError> {
        if self.is_over() {
            return Err(MeetingControlError::Over);
        }
        if !self.heat_driven(heat) || !self.goes_on_in(self.heats[heat].round) {
            return Err(MeetingControlError::NotTimeUp);
        }
        for seat in 0..self.heats[heat].seats.len() {
            let lane = self.heats[heat].seats[seat].lane;
            if let Some(&mark) = marks.get(lane)
                && !self.owes_metre_lap(heat, lane)
            {
                self.positions[heat][seat] = mark;
            }
        }
        Ok(())
    }

    /// Those without a metre lap for the distance they drove, should the
    /// meeting end now, in seeding order, each with the last position
    /// noted: whoever drives or drove in the round of the heat under way
    /// (else of the last one driven) and has more heats to come, or whose
    /// last one ended without it. In a tournament bracket only the drivers
    /// of a duel in its second run, as no other can be decided. Empty in a
    /// race not ending with the metre lap, and once the meeting is over.
    pub fn open_metre_laps(&self) -> Vec<OpenMetreLap> {
        self.open_seats()
            .into_iter()
            .map(|(heat, seat)| {
                let participant = self.heats[heat].seats[seat].participant;
                let noted = self.positions[heat][seat];
                let before = || {
                    let mut heat = heat;
                    while let Some((before, seat)) = self.driven_before(heat, participant) {
                        if let Some(position) = self.positions[before][seat] {
                            return Some(position);
                        }
                        heat = before;
                    }
                    None
                };
                let position = noted.or_else(before);
                OpenMetreLap {
                    participant,
                    position,
                    outdated: noted.is_none() && position.is_some(),
                }
            })
            .collect()
    }

    /// Of each participant in [`Meeting::open_metre_laps`], the last heat
    /// they drive or drove, with their seat in it.
    fn open_seats(&self) -> Vec<(usize, usize)> {
        let under_way = self.current.is_some().then_some(self.next_heat);
        let Some(latest) = under_way.or_else(|| self.driven.iter().rposition(|&driven| driven))
        else {
            return Vec::new();
        };
        let round = self.heats[latest].round;
        if self.is_over() || !self.goes_on_in(round) {
            return Vec::new();
        }
        let begun = |heat: &usize| self.driven[*heat] || Some(*heat) == under_way;
        self.participants
            .iter()
            .filter_map(|&participant| {
                let (heat, seat) = (0..=latest)
                    .rev()
                    .filter(begun)
                    .filter(|&heat| self.heats[heat].round == round)
                    .find_map(|heat| Some((heat, self.seat_of(heat, participant)?)))?;
                let open = self
                    .heat_race_of(heat)
                    .is_some_and(|race| race.metre_lap(seat).is_none());
                let decides = round != Round::Bracket || self.second_run_of_open_duel(heat);
                (open && decides).then_some((heat, seat))
            })
            .collect()
    }

    /// Whether heat `heat` is the second run of duels no later round was
    /// planned by yet.
    fn second_run_of_open_duel(&self, heat: usize) -> bool {
        self.bracket.as_ref().is_some_and(|plan| {
            plan.runs
                .iter()
                .zip(&plan.fixed)
                .any(|(runs, fixed)| runs.is_some_and(|runs| runs[1] == heat) && fixed.is_none())
        })
    }

    /// The heats before heat `heat` whose fuel and tires its drivers may
    /// take into it, the latest first: every heat before it in the heats,
    /// none in the final, and in a tournament bracket the first run of the
    /// same duel for the second, so each duel begins full.
    fn carried_from(&self, heat: usize) -> Vec<usize> {
        match self.heats[heat].round {
            Round::Heats => (0..heat).rev().collect(),
            Round::Final => Vec::new(),
            Round::Bracket => self
                .bracket
                .iter()
                .flat_map(|plan| plan.runs.iter().flatten())
                .find(|runs| runs[1] == heat)
                .map(|runs| vec![runs[0]])
                .unwrap_or_default(),
        }
    }

    /// The tires (percent) each driver of heat `heat` starts it with, seat
    /// by seat, as slicks: what they had left after their last heat before
    /// it, else new ones. The final always starts on new tires.
    fn tires_left_for(&self, heat: usize) -> Vec<f64> {
        let carries = self
            .rules
            .race
            .tires
            .as_ref()
            .is_some_and(|tires| tires.carry_between_heats);
        let before = self.carried_from(heat);
        self.heats[heat]
            .seats
            .iter()
            .map(|seat| {
                before
                    .iter()
                    .copied()
                    .filter(|_| carries)
                    .find_map(|index| {
                        let of = |s: &Seat| s.participant == seat.participant;
                        let before = self.heats[index].seats.iter().position(of)?;
                        self.races[index].as_ref()?.tires_left(before)
                    })
                    .unwrap_or(NEW_TIRES)
            })
            .collect()
    }

    /// The tires the driver on track lane `lane` starts heat `heat` with,
    /// as far as the heats before it are driven; `None` without tire wear
    /// or if nobody drives there.
    pub fn tires_at_start(&self, heat: usize, lane: usize) -> Option<TireGauge> {
        let rules = self.rules.race.tires.clone()?;
        let seats = &self.heats.get(heat)?.seats;
        let seat = seats.iter().position(|seat| seat.lane == lane)?;
        let level = self.tires_left_for(heat)[seat];
        Some(Tires::worn_to(rules, level).gauge(Timestamp::from_millis(0)))
    }

    /// The fuel (percent) each driver of heat `heat` starts it with, seat
    /// by seat: what they had left after their last heat before it, else a
    /// full tank. The final always starts with full tanks.
    fn fuel_left_for(&self, heat: usize) -> Vec<f64> {
        let carries = self
            .rules
            .race
            .fuel
            .as_ref()
            .is_some_and(|fuel| fuel.carry_between_heats);
        let before = self.carried_from(heat);
        self.heats[heat]
            .seats
            .iter()
            .map(|seat| {
                before
                    .iter()
                    .copied()
                    .filter(|_| carries)
                    .find_map(|index| {
                        let of = |s: &Seat| s.participant == seat.participant;
                        let before = self.heats[index].seats.iter().position(of)?;
                        self.races[index].as_ref()?.fuel_left(before)
                    })
                    .unwrap_or(FULL_TANK)
            })
            .collect()
    }

    /// The tank the driver on track lane `lane` starts heat `heat` with,
    /// as far as the heats before it are driven; `None` without fuel or if
    /// nobody drives there.
    pub fn fuel_at_start(&self, heat: usize, lane: usize) -> Option<FuelGauge> {
        let rules = self.rules.race.fuel.clone()?;
        let seats = &self.heats.get(heat)?.seats;
        let seat = seats.iter().position(|seat| seat.lane == lane)?;
        let level = self.fuel_left_for(heat)[seat];
        Some(Tank::filled_to(rules, level).gauge(Timestamp::from_millis(0)))
    }

    /// Pauses the heat under way at `at`, e.g. for chaos.
    pub fn pause(&mut self, at: Timestamp) -> Result<(), MeetingControlError> {
        let race = self.race_mut(MeetingControlError::NotRunning)?;
        race.pause(at).map_err(map_control_error)
    }

    pub fn resume(&mut self, at: Timestamp) -> Result<(), MeetingControlError> {
        let race = self.race_mut(MeetingControlError::NotPaused)?;
        race.resume(at).map_err(map_control_error)?;
        // A knock-out due in the pause may end a knock-out final.
        self.finish_heat_if_over();
        Ok(())
    }

    /// Finishes the heat under way if its race is over, e.g. by the last
    /// knock-out of a knock-out final.
    fn finish_heat_if_over(&mut self) {
        if self.current.as_ref().is_some_and(Race::is_over) {
            self.sync(self.next_heat);
            self.finish_heat();
        }
    }

    /// Ends the heat under way at `at` with a result: its drivers keep the
    /// laps they have. Ending the last heat ends the meeting. If one of its
    /// drivers owes a metre lap ([`Meeting::owes_metre_lap`]), the heat
    /// waits for the entry instead, as if its time had run out at `at`;
    /// while it waits, only the entry ends it.
    pub fn end_heat(&mut self, at: Timestamp) -> Result<(), MeetingControlError> {
        self.work_out_time_up(at);
        let waits = !self.ends_without_metre_laps && self.metre_laps_owed();
        let race = self.race_mut(MeetingControlError::NoHeat)?;
        if waits {
            if race.state() == RaceState::TimeUp {
                return Err(MeetingControlError::MetreLapsOwed);
            }
            race.end_time(at).map_err(map_control_error)?;
            self.sync(self.next_heat);
            return Ok(());
        }
        race.end(at).map_err(map_control_error)?;
        self.sync(self.next_heat);
        self.finish_heat();
        Ok(())
    }

    /// Race control enters how far the cars of the heat under way got,
    /// whose time ran out, in marks by track lane, at `at`: the heat is
    /// over then, as if its last driver had finished. For those who owe
    /// their metre lap ([`Meeting::owes_metre_lap`]) it counts, a lane
    /// missing or `None` as 0; for the others it is the position their car
    /// starts from in their next heat, if given.
    pub fn enter_metre_laps(
        &mut self,
        marks: &[Option<u32>],
        at: Timestamp,
    ) -> Result<(), MeetingControlError> {
        self.work_out_time_up(at);
        self.race_mut(MeetingControlError::NoHeat)?;
        self.owe_metre_laps();
        let heat = self.next_heat;
        let given: Vec<Option<u32>> = self.heats[heat]
            .seats
            .iter()
            .map(|seat| marks.get(seat.lane).copied().flatten())
            .collect();
        let seats: Vec<u32> = given.iter().map(|marks| marks.unwrap_or(0)).collect();
        let race = self.race_mut(MeetingControlError::NoHeat)?;
        race.enter_metre_laps(&seats, at)
            .map_err(map_control_error)?;
        self.positions[heat] = given
            .into_iter()
            .enumerate()
            .map(|(seat, given)| {
                let race = self.current.as_ref();
                race.and_then(|race| race.metre_lap(seat)).or(given)
            })
            .collect();
        self.sync(heat);
        self.finish_heat();
        Ok(())
    }

    /// Drops the heat under way without a result, e.g. after a false start.
    /// The same heat is next to start again.
    pub fn discard_heat(&mut self) -> Result<(), MeetingControlError> {
        self.race_mut(MeetingControlError::NoHeat)?;
        self.current = None;
        let heat = &self.heats[self.next_heat];
        self.results[self.next_heat] = heat.seats.iter().map(empty_result).collect();
        self.positions[self.next_heat] = vec![None; heat.seats.len()];
        Ok(())
    }

    /// [`Meeting::end`] with the metre laps of [`Meeting::open_metre_laps`]
    /// in `marks`, whoever is missing with 0. Marks of others do not count.
    pub fn end_with_metre_laps(
        &mut self,
        marks: &[(ParticipantId, u32)],
        at: Timestamp,
    ) -> Result<(), MeetingControlError> {
        self.work_out_time_up(at);
        let open = self.open_seats();
        self.end(at)?;
        for (heat, seat) in open {
            let participant = self.heats[heat].seats[seat].participant;
            let given = marks.iter().find(|(of, _)| *of == participant);
            let given = given.map_or(0, |&(_, marks)| marks);
            if let Some(race) = &mut self.races[heat] {
                race.give_metre_lap(seat, given);
            }
            self.positions[heat][seat] = Some(given);
            self.sync(heat);
        }
        Ok(())
    }

    /// Ends the whole meeting at `at`. The heat under way keeps its result;
    /// heats not driven yet count nothing. Nobody gets a metre lap by it,
    /// see [`Meeting::end_with_metre_laps`].
    pub fn end(&mut self, at: Timestamp) -> Result<(), MeetingControlError> {
        self.work_out_time_up(at);
        if self.is_over() {
            return Err(MeetingControlError::Over);
        }
        if let Some(race) = &mut self.current {
            race.end(at).map_err(map_control_error)?;
            self.driven[self.next_heat] = true;
            self.sync(self.next_heat);
        }
        if let Some(race) = self.current.take() {
            self.races[self.next_heat] = Some(race);
        }
        self.ended = true;
        Ok(())
    }

    fn race_mut(&mut self, between: MeetingControlError) -> Result<&mut Race, MeetingControlError> {
        if self.is_over() {
            return Err(MeetingControlError::Over);
        }
        self.current.as_mut().ok_or(between)
    }

    /// Time of the heat under way at `now`, as a race clock would show it;
    /// zero between heats.
    pub fn heat_elapsed(&self, now: Timestamp) -> Duration {
        self.current
            .as_ref()
            .map_or(Duration::ZERO, |race| race.elapsed(now))
    }

    /// Whether the race clock of the heat under way runs now, see
    /// [`Race::clock_runs`]; not between heats.
    pub fn clock_runs(&self) -> bool {
        self.current.as_ref().is_some_and(Race::clock_runs)
    }

    /// Live standings of the heat under way, leader first; empty between
    /// heats.
    pub fn heat_standings(&self) -> Vec<HeatStanding> {
        let Some(race) = &self.current else {
            return Vec::new();
        };
        let seats = &self.heats[self.next_heat].seats;
        race.standings()
            .into_iter()
            .map(|mut standing| {
                let seat = seats[standing.lane];
                standing.lane = seat.lane;
                HeatStanding {
                    participant: seat.participant,
                    standing,
                }
            })
            .collect()
    }

    /// The tank on track lane `lane` in the heat under way, at `now`;
    /// `None` without fuel, between heats, or if nobody drives there.
    pub fn fuel(&self, lane: usize, now: Timestamp) -> Option<FuelGauge> {
        let race = self.current.as_ref()?;
        let seats = &self.heats[self.next_heat].seats;
        let seat = seats.iter().position(|seat| seat.lane == lane)?;
        race.fuel(seat, now)
    }

    /// The tires on track lane `lane` in the heat under way, at `now`;
    /// `None` without tire wear, between heats, or if nobody drives there.
    pub fn tires(&self, lane: usize, now: Timestamp) -> Option<TireGauge> {
        let race = self.current.as_ref()?;
        let seats = &self.heats[self.next_heat].seats;
        let seat = seats.iter().position(|seat| seat.lane == lane)?;
        race.tires(seat, now)
    }

    /// Works out the weather and tire changes of the heat under way up to
    /// `now`, see [`Race::advance`]. A heat ending with the metre lap in
    /// which nobody owes one ends by it, once the cars have rolled out.
    pub fn advance(&mut self, now: Timestamp) {
        self.owe_metre_laps();
        if let Some(race) = &mut self.current {
            race.advance(now);
        }
        self.finish_heat_if_over();
    }

    /// Race control calls rain or dry weather in the heat under way, see
    /// [`Race::call_weather`].
    pub fn call_weather(&mut self, rain: bool, at: Timestamp) -> Result<(), MeetingControlError> {
        let race = self.race_mut(MeetingControlError::NoHeat)?;
        race.call_weather(rain, at).map_err(map_control_error)
    }

    /// The car on track lane `lane` left the start/finish sensor at `at`.
    pub fn leave(&mut self, lane: usize, at: Timestamp) {
        if let Some((race, seat)) = self.seat_race(lane) {
            race.leave(seat, at);
        }
    }

    /// The car on track lane `lane` reached its refuel point apart from
    /// start/finish at `at`, see [`Race::enter_refuel_point`].
    pub fn enter_refuel_point(&mut self, lane: usize, at: Timestamp) {
        if let Some((race, seat)) = self.seat_race(lane) {
            race.enter_refuel_point(seat, at);
        }
    }

    /// The car on track lane `lane` left its refuel point apart from
    /// start/finish at `at`.
    pub fn leave_refuel_point(&mut self, lane: usize, at: Timestamp) {
        if let Some((race, seat)) = self.seat_race(lane) {
            race.leave_refuel_point(seat, at);
        }
    }

    /// From `at` on the car on track lane `lane` gets no more fuel in the
    /// heat under way, see [`Race::bar_refuel`].
    pub fn bar_refuel(&mut self, lane: usize, at: Timestamp) {
        if let Some((race, seat)) = self.seat_race(lane) {
            race.bar_refuel(seat, at);
        }
    }

    /// Whether the car on track lane `lane` stands at its refuel point in
    /// the heat under way.
    pub fn at_refuel_point(&self, lane: usize) -> bool {
        let Some(race) = &self.current else {
            return false;
        };
        let seats = &self.heats[self.next_heat].seats;
        seats
            .iter()
            .position(|seat| seat.lane == lane)
            .is_some_and(|seat| race.at_refuel_point(seat))
    }

    /// How long the car on track lane `lane` has stood still for a
    /// stop-and-go due in the heat under way, see
    /// [`Race::stop_and_go_stand`].
    pub fn stop_and_go_stand(&self, lane: usize, now: Timestamp) -> Option<Duration> {
        let race = self.current.as_ref()?;
        let seats = &self.heats[self.next_heat].seats;
        let seat = seats.iter().position(|seat| seat.lane == lane)?;
        race.stop_and_go_stand(seat, now)
    }

    /// How long the lap under way on track lane `lane` in the heat under
    /// way has run at `now`, see [`Race::lap_under_way`]; `None` between
    /// heats and for a lane nobody drives on in it.
    pub fn lap_under_way(&self, lane: usize, now: Timestamp) -> Option<Duration> {
        let race = self.current.as_ref()?;
        let seats = &self.heats[self.next_heat].seats;
        let seat = seats.iter().position(|seat| seat.lane == lane)?;
        race.lap_under_way(seat, now)
    }

    /// The race of the heat under way and the seat on track lane `lane`
    /// in it, if anyone drives there.
    fn seat_race(&mut self, lane: usize) -> Option<(&mut Race, usize)> {
        let race = self.current.as_mut()?;
        let seats = &self.heats[self.next_heat].seats;
        let seat = seats.iter().position(|seat| seat.lane == lane)?;
        Some((race, seat))
    }

    /// Records a pass at start/finish on track lane `lane` (counting from 0).
    pub fn record(&mut self, lane: usize, at: Timestamp) -> MeetingPass {
        self.work_out_time_up(at);
        if self.is_over() {
            return MeetingPass::Rejected(MeetingRejection::Over);
        }
        let Some(race) = &mut self.current else {
            return MeetingPass::Rejected(MeetingRejection::NoHeat);
        };
        let seats = &self.heats[self.next_heat].seats;
        let Some(seat) = seats.iter().position(|seat| seat.lane == lane) else {
            return MeetingPass::Rejected(MeetingRejection::LaneNotInHeat);
        };
        let pass = match race.record(seat, at) {
            RacePass::Started => MeetingPass::Started,
            RacePass::Rejected(why) => return MeetingPass::Rejected(map_rejection(why)),
            RacePass::Lap(lap) => MeetingPass::Lap(lap),
            RacePass::LapOffPace(lap) => MeetingPass::LapOffPace(lap),
            RacePass::Finished(lap) => MeetingPass::Finished(lap),
        };
        let over = race.is_over();
        self.sync(self.next_heat);
        if over {
            self.finish_heat();
        }
        pass
    }

    /// The race of heat `heat`: the one under way or one driven.
    fn heat_race_mut(&mut self, heat: usize) -> Option<&mut Race> {
        if heat == self.next_heat && self.current.is_some() {
            return self.current.as_mut();
        }
        self.races.get_mut(heat)?.as_mut()
    }

    /// The race of heat `heat`, under way or driven; its lane `i` is seat
    /// `i` of the heat.
    pub fn heat_race_of(&self, heat: usize) -> Option<&Race> {
        if heat == self.next_heat && self.current.is_some() {
            return self.current.as_ref();
        }
        self.races.get(heat)?.as_ref()
    }

    /// Brings the figures of heat `heat` in line with its race: laps as
    /// corrected, time and penalties.
    fn sync(&mut self, heat: usize) {
        let Some(race) = self.heat_race_of(heat) else {
            return;
        };
        let standings = race.standings();
        let totals: Vec<Option<Duration>> = (0..self.results[heat].len())
            .map(|seat| race.total_time(seat))
            .collect();
        let mut laps: Vec<Vec<Duration>> = (0..self.results[heat].len())
            .map(|seat| race.laps(seat))
            .collect();
        let mut off_pace: Vec<Vec<usize>> = (0..self.results[heat].len())
            .map(|seat| race.laps_off_pace(seat))
            .collect();
        let added: Vec<bool> = (0..self.results[heat].len())
            .map(|seat| race.laps_added(seat))
            .collect();
        for standing in standings {
            let result = &mut self.results[heat][standing.lane];
            result.lap_times = std::mem::take(&mut laps[standing.lane]);
            result.laps_off_pace = std::mem::take(&mut off_pace[standing.lane]);
            result.last_lap = standing.last_lap;
            result.best_lap = standing.best_lap;
            result.laps = standing.laps;
            result.last_lap_completed = totals[standing.lane];
            result.penalty = standing.penalty;
            result.finished = standing.finished;
            result.laps_deducted = standing.laps_deducted;
            result.disqualified = standing.disqualified;
            result.laps_added = added[standing.lane];
            result.metre_lap = standing.metre_lap;
        }
    }

    /// Gives `penalty` to whoever drives on track lane `lane` in heat
    /// `heat`, at `at`: the heat under way or one already driven.
    pub fn penalize(
        &mut self,
        heat: usize,
        lane: usize,
        penalty: Penalty,
        at: Timestamp,
    ) -> Result<PenaltyId, PenaltyError> {
        let seat = self
            .heats
            .get(heat)
            .ok_or(PenaltyError::NoPenalties)?
            .seats
            .iter()
            .position(|seat| seat.lane == lane);
        let race = self.heat_race_mut(heat).ok_or(PenaltyError::NoPenalties)?;
        let id = race.penalize(seat.ok_or(PenaltyError::UnknownLane)?, penalty, at)?;
        let over = race.is_over();
        self.sync(heat);
        if over && heat == self.next_heat && self.current.is_some() {
            self.finish_heat();
        }
        Ok(id)
    }

    /// Takes back the penalty `id` of heat `heat`.
    pub fn revoke_penalty(
        &mut self,
        heat: usize,
        id: PenaltyId,
    ) -> Result<PenaltyRecord, PenaltyError> {
        let race = self.heat_race_mut(heat).ok_or(PenaltyError::NoPenalties)?;
        let record = race.revoke_penalty(id)?;
        self.sync(heat);
        Ok(record)
    }

    /// Corrects the laps of whoever drives on track lane `lane` in heat
    /// `heat`, at `at`: the heat under way or one already driven.
    pub fn correct(
        &mut self,
        heat: usize,
        lane: usize,
        correction: Correction,
        at: Timestamp,
    ) -> Result<CorrectionId, CorrectionError> {
        let seat = self
            .heats
            .get(heat)
            .ok_or(CorrectionError::NotAllowed)?
            .seats
            .iter()
            .position(|seat| seat.lane == lane);
        let race = self
            .heat_race_mut(heat)
            .ok_or(CorrectionError::NotAllowed)?;
        let id = race.correct(seat.ok_or(CorrectionError::UnknownLane)?, correction, at)?;
        let over = race.is_over();
        self.sync(heat);
        if over && heat == self.next_heat && self.current.is_some() {
            self.finish_heat();
        }
        Ok(id)
    }

    /// Takes back the correction `id` of heat `heat`.
    pub fn revoke_correction(
        &mut self,
        heat: usize,
        id: CorrectionId,
    ) -> Result<CorrectionRecord, CorrectionError> {
        let race = self
            .heat_race_mut(heat)
            .ok_or(CorrectionError::NotAllowed)?;
        let record = race.revoke_correction(id)?;
        self.sync(heat);
        Ok(record)
    }

    /// The corrections of heat `heat` in order, each with its participant
    /// and track lane.
    pub fn corrections(&self, heat: usize) -> Vec<(ParticipantId, usize, CorrectionRecord)> {
        let Some(race) = self.heat_race_of(heat) else {
            return Vec::new();
        };
        let seats = &self.heats[heat].seats;
        race.corrections()
            .records()
            .iter()
            .map(|record| {
                let seat = seats[record.lane];
                (seat.participant, seat.lane, *record)
            })
            .collect()
    }

    /// The penalties of heat `heat` in order, each with its participant
    /// and track lane.
    pub fn penalties(&self, heat: usize) -> Vec<(ParticipantId, usize, PenaltyRecord)> {
        let Some(race) = self.heat_race_of(heat) else {
            return Vec::new();
        };
        let seats = &self.heats[heat].seats;
        race.penalties()
            .records()
            .iter()
            .map(|record| {
                let seat = seats[record.lane];
                (seat.participant, seat.lane, *record)
            })
            .collect()
    }

    fn finish_heat(&mut self) {
        self.races[self.next_heat] = self.current.take();
        self.driven[self.next_heat] = true;
        self.next_heat += 1;
        if self.next_heat < self.heats.len() {
            return;
        }
        self.plan_bracket();
        let MeetingFormat::HeatsAndFinal {
            finalists,
            final_rotation,
            ..
        } = self.rules.format
        else {
            return;
        };
        if self.finalists.is_some() {
            return;
        }
        let all: Vec<usize> = (0..self.participants.len()).collect();
        let count = finalists
            .unwrap_or(self.lanes.len())
            .min(self.lanes.len())
            .min(self.participants.len());
        let mut seeded = self.rank(Round::Heats, &all);
        seeded.truncate(count);
        let drivers: Vec<ParticipantId> = seeded.iter().map(|&i| self.participants[i]).collect();
        let heats = group_heats(
            &drivers,
            &self.lanes,
            GroupSeeding::Consecutive,
            final_rotation,
        );
        self.finalists = Some(seeded);
        self.plan(Round::Final, heats);
    }

    /// The figures of participant `index` over all heats of `round`.
    fn totals(&self, round: Round, index: usize) -> MeetingStanding {
        self.totals_until(round, index, self.heats.len())
    }

    /// The figures of participant `index` over the heats of `round` before
    /// heat `until`.
    fn totals_until(&self, round: Round, index: usize, until: usize) -> MeetingStanding {
        let participant = self.participants[index];
        let mut total = MeetingStanding {
            participant,
            finalist: self
                .finalists
                .as_ref()
                .is_some_and(|finalists| finalists.contains(&index)),
            laps: 0,
            time: Duration::ZERO,
            best_lap: None,
            heats: 0,
            spread: None,
            penalty: Duration::ZERO,
            place: None,
            untimed: false,
            metre_laps: None,
        };
        let heats = self
            .heats
            .iter()
            .zip(&self.results)
            .zip(&self.driven)
            .enumerate()
            .take(until);
        let mut laps: Vec<Vec<Duration>> = Vec::new();
        for (index, ((_, results), &driven)) in
            heats.filter(|(_, ((heat, _), _))| heat.round == round)
        {
            let Some(seat) = results.iter().position(|r| r.participant == participant) else {
                continue;
            };
            let result = &results[seat];
            if self.adds_up_metre_laps {
                if let Some(marks) = result.metre_lap.filter(|_| !result.disqualified) {
                    total.metre_laps = Some(total.metre_laps.unwrap_or(0) + u64::from(marks));
                }
            } else if self.driven[index] {
                total.metre_laps = self.final_metre_lap(index, result);
            }
            if !result.disqualified {
                total.laps += result.laps;
                total.time += result.last_lap_completed.unwrap_or_default();
                total.untimed |= self.untimed(result);
                total.penalty += result.penalty;
                if let Some(race) = self.heat_race_of(index) {
                    laps.push(race.laps_at_pace(seat));
                }
                total.best_lap = match (total.best_lap, result.best_lap) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
            }
            total.heats += usize::from(driven);
        }
        if self.rules.race.ranking == Ranking::Consistency {
            total.spread = Some(race_spread(laps.iter().map(Vec::as_slice)));
        }
        total
    }

    /// The metre lap of `result` in heat `heat` as it counts for the
    /// distance: only that of the participant's last heat, which it is as
    /// planned now or because the meeting ended.
    fn final_metre_lap(&self, heat: usize, result: &HeatResult) -> Option<u64> {
        let last = self.ended || self.last_of_distance(heat, result.participant);
        let counts = last && !result.disqualified;
        result.metre_lap.filter(|_| counts).map(u64::from)
    }

    /// `among` (indices into the participants) ranked by their figures in
    /// `round`: more laps, then less time, then their order in `among`.
    fn rank(&self, round: Round, among: &[usize]) -> Vec<usize> {
        self.rank_until(round, among, self.heats.len())
    }

    /// `among` ranked by their figures in the heats of `round` before heat
    /// `until`.
    fn rank_until(&self, round: Round, among: &[usize], until: usize) -> Vec<usize> {
        if let Some(order) = self.knockout_final_order(round, among, until) {
            return order;
        }
        let mut order: Vec<(usize, usize)> = among.iter().copied().enumerate().collect();
        order.sort_by_cached_key(|&(position, index)| {
            let total = self.totals_until(round, index, until);
            // By distance there is no score: the same for all.
            let score = total.spread.map(|spread| spread.score(total.penalty));
            let unrated = score.is_some_and(|score| score.is_none());
            (
                unrated,
                score,
                Reverse(total.laps),
                Reverse(total.metre_laps.unwrap_or(0)),
                total.untimed,
                total.time,
                position,
            )
        });
        order.into_iter().map(|(_, index)| index).collect()
    }

    /// `among` in the order of a knock-out final before heat `until`, the
    /// order its race places them in; `None` unless the final is a
    /// knock-out race and under way or driven.
    fn knockout_final_order(
        &self,
        round: Round,
        among: &[usize],
        until: usize,
    ) -> Option<Vec<usize>> {
        if round != Round::Final || self.rules.race.knockout.is_none() {
            return None;
        }
        let heat = self
            .heats
            .iter()
            .take(until)
            .position(|heat| heat.round == Round::Final)?;
        let race = self.heat_race_of(heat)?;
        let seats = &self.heats[heat].seats;
        let placed: Vec<ParticipantId> = race
            .standings()
            .iter()
            .map(|standing| seats[standing.lane].participant)
            .collect();
        let mut order = among.to_vec();
        order.sort_by_key(|&index| {
            let participant = self.participants[index];
            placed
                .iter()
                .position(|&p| p == participant)
                .unwrap_or(usize::MAX)
        });
        Some(order)
    }

    /// The figures of `round` alone, best first: everyone for the heats,
    /// only the finalists for the final (empty until it is seeded), and
    /// for a tournament bracket everyone by their places.
    pub fn round_standings(&self, round: Round) -> Vec<MeetingStanding> {
        if round == Round::Bracket {
            return self.bracket_standings();
        }
        let among = match round {
            Round::Heats | Round::Bracket => (0..self.participants.len()).collect(),
            Round::Final => self.finalists.clone().unwrap_or_default(),
        };
        self.rank(round, &among)
            .into_iter()
            .map(|index| self.totals(round, index))
            .collect()
    }

    /// The standings of the round of heat `heat` (counting from 0) right
    /// after it: its heats up to and including it added up, best first;
    /// everyone for the heats, the finalists for the final. Empty for a
    /// heat that does not exist.
    pub fn standings_after(&self, heat: usize) -> Vec<MeetingStanding> {
        let Some(round) = self.heats.get(heat).map(|heat| heat.round) else {
            return Vec::new();
        };
        let among = match round {
            Round::Heats => (0..self.participants.len()).collect(),
            Round::Final => self.finalists.clone().unwrap_or_default(),
            // A bracket has places, not standings after each run.
            Round::Bracket => return Vec::new(),
        };
        self.rank_until(round, &among, heat + 1)
            .into_iter()
            .map(|index| self.totals_until(round, index, heat + 1))
            .collect()
    }

    /// The meeting result so far, best first. Once the final is seeded, the
    /// finalists come first in the order of the final, then everyone else
    /// in the order of the heats.
    pub fn standings(&self) -> Vec<MeetingStanding> {
        if self.bracket.is_some() {
            return self.bracket_standings();
        }
        let mut standings = self.round_standings(Round::Final);
        let finalists = self.finalists.clone().unwrap_or_default();
        let rest: Vec<usize> = (0..self.participants.len())
            .filter(|index| !finalists.contains(index))
            .collect();
        standings.extend(
            self.rank(Round::Heats, &rest)
                .into_iter()
                .map(|index| self.totals(Round::Heats, index)),
        );
        standings
    }
}

impl Meeting {
    /// Plans the next rounds of a tournament bracket until one has a duel
    /// to drive or the bracket is planned to its end; nothing in any other
    /// format.
    fn plan_bracket(&mut self) {
        while let Some(plan) = &self.bracket {
            if plan.planned >= plan.bracket.rounds() || self.plan_bracket_round() {
                return;
            }
        }
    }

    /// Plans the duels of the next round that have a driver on both sides,
    /// each its two runs with the lanes of its pair swapped, as many duels
    /// at once as there are pairs of lanes; whether any was planned. Fixes
    /// who won each duel before it.
    fn plan_bracket_round(&mut self) -> bool {
        let Some(plan) = &self.bracket else {
            return false;
        };
        let round = plan.planned;
        let fixed: Vec<Option<usize>> = (0..plan.bracket.duels().len())
            .map(|duel| {
                (plan.bracket.duels()[duel].round < round)
                    .then(|| self.duel_won(duel))
                    .flatten()
            })
            .collect();
        let won = |duel: usize| self.duel_won(duel);
        let mut duels: Vec<(usize, usize, usize)> = plan
            .bracket
            .duels()
            .iter()
            .enumerate()
            .filter(|(_, duel)| duel.round == round)
            .filter_map(|(index, _)| match plan.bracket.sides(index, &won) {
                [Side::Entrant(a), Side::Entrant(b)] => Some((index, a, b)),
                _ => None,
            })
            .collect();
        let pairs: Vec<(usize, usize)> = self
            .lanes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[left, right]| (left, right))
            .collect();
        // Driven one after the other, the match for third place comes
        // before the final; side by side the final has the first pair.
        if pairs.len() == 1 {
            duels.sort_by_key(|&(index, _, _)| !plan.bracket.duels()[index].third_place);
        }
        let mut runs: Vec<(usize, [usize; 2])> = Vec::new();
        let mut heats: Vec<Vec<Seat>> = Vec::new();
        for group in duels.chunks(pairs.len()) {
            let first = self.heats.len() + heats.len();
            let mut there = Vec::new();
            let mut back = Vec::new();
            for (&(index, a, b), &(left, right)) in group.iter().zip(&pairs) {
                let (a, b) = (self.participants[a], self.participants[b]);
                there.push(Seat {
                    lane: left,
                    participant: a,
                });
                there.push(Seat {
                    lane: right,
                    participant: b,
                });
                back.push(Seat {
                    lane: left,
                    participant: b,
                });
                back.push(Seat {
                    lane: right,
                    participant: a,
                });
                runs.push((index, [first, first + 1]));
            }
            heats.push(there);
            heats.push(back);
        }
        let planned = !heats.is_empty();
        self.plan(Round::Bracket, heats);
        if let Some(plan) = &mut self.bracket {
            for (duel, won) in fixed.into_iter().enumerate() {
                plan.fixed[duel] = plan.fixed[duel].or(won);
            }
            for (duel, heats) in runs {
                plan.runs[duel] = Some(heats);
            }
            plan.planned += 1;
        }
        planned
    }

    /// The side that won duel `duel`, which has a driver on both sides:
    /// fixed once the next round is planned, else from its figures once
    /// both runs are driven. Disqualified loses; then more laps, then the
    /// smaller sum of the times of the last laps, then the better seed.
    fn duel_won(&self, duel: usize) -> Option<usize> {
        let plan = self.bracket.as_ref()?;
        if let Some(side) = plan.fixed[duel] {
            return Some(side);
        }
        let runs = plan.runs[duel]?;
        if !runs.iter().all(|&heat| self.heat_driven(heat)) {
            return None;
        }
        let [a, b] = self.duel_entrants(duel)?;
        let key = |e: &DuelEntrant| {
            (
                e.disqualified,
                Reverse(e.laps),
                Reverse(e.metre_laps),
                e.untimed,
                e.time,
                e.seed,
            )
        };
        Some(usize::from(key(&b) < key(&a)))
    }

    /// The drivers of duel `duel` with their figures, once both sides are
    /// known.
    fn duel_entrants(&self, duel: usize) -> Option<[DuelEntrant; 2]> {
        let plan = self.bracket.as_ref()?;
        let won = |duel: usize| self.duel_won(duel);
        match plan.bracket.sides(duel, &won) {
            [Side::Entrant(a), Side::Entrant(b)] => {
                Some([self.duel_entrant(duel, a), self.duel_entrant(duel, b)])
            }
            _ => None,
        }
    }

    /// The figures of seed `seed` in the runs of duel `duel` so far.
    fn duel_entrant(&self, duel: usize, seed: usize) -> DuelEntrant {
        let participant = self.participants[seed];
        let mut entrant = DuelEntrant {
            participant,
            seed,
            laps: 0,
            time: Duration::ZERO,
            disqualified: false,
            untimed: false,
            metre_laps: 0,
        };
        let runs = self.bracket.as_ref().and_then(|plan| plan.runs[duel]);
        for heat in runs.into_iter().flatten() {
            let Some(result) = self.results[heat]
                .iter()
                .find(|r| r.participant == participant)
            else {
                continue;
            };
            if result.disqualified {
                entrant.disqualified = true;
                continue;
            }
            entrant.laps += result.laps;
            entrant.time += result.last_lap_completed.unwrap_or_default();
            entrant.untimed |= self.untimed(result);
            let marks = u64::from(result.metre_lap.unwrap_or(0));
            if self.adds_up_metre_laps {
                entrant.metre_laps += marks;
            } else {
                // The runs are in order: that of the second stands.
                entrant.metre_laps = marks;
            }
        }
        entrant
    }

    /// The tournament bracket as it stands; `None` in any other format.
    pub fn bracket(&self) -> Option<BracketView> {
        let plan = self.bracket.as_ref()?;
        let won = |duel: usize| self.duel_won(duel);
        let duels = plan
            .bracket
            .duels()
            .iter()
            .enumerate()
            .map(|(index, duel)| {
                let sides = plan.bracket.sides(index, &won);
                let side = |side: Side| match side {
                    Side::Entrant(seed) => DuelSide::Entrant(self.duel_entrant(index, seed)),
                    Side::Bye => DuelSide::Bye,
                    Side::Open => DuelSide::Open,
                };
                let winner = match plan.bracket.outcome(index, &won) {
                    Outcome::Won { winner, .. } | Outcome::Walkover(winner) => {
                        sides.iter().position(|&s| s == Side::Entrant(winner))
                    }
                    Outcome::Open | Outcome::Empty => None,
                };
                DuelView {
                    round: duel.round,
                    third_place: duel.third_place,
                    sides: [side(sides[0]), side(sides[1])],
                    runs: plan.runs[index],
                    winner,
                }
            })
            .collect();
        Some(BracketView {
            rounds: plan.bracket.rounds(),
            duels,
        })
    }

    /// Everyone of a tournament bracket by their places (see
    /// [`Bracket::places`]), the better seed first among those who share
    /// one, with the figures of all their runs.
    fn bracket_standings(&self) -> Vec<MeetingStanding> {
        let Some(plan) = &self.bracket else {
            return Vec::new();
        };
        let won = |duel: usize| self.duel_won(duel);
        let places = plan.bracket.places(&won);
        let mut order: Vec<usize> = (0..self.participants.len()).collect();
        order.sort_by_key(|&seed| (places[seed].from, seed));
        order
            .into_iter()
            .map(|seed| MeetingStanding {
                place: Some(places[seed]),
                ..self.totals(Round::Bracket, seed)
            })
            .collect()
    }
}

fn empty_result(seat: &Seat) -> HeatResult {
    HeatResult {
        participant: seat.participant,
        lane: seat.lane,
        laps: 0,
        last_lap_completed: None,
        last_lap: None,
        best_lap: None,
        finished: false,
        lap_times: Vec::new(),
        laps_off_pace: Vec::new(),
        penalty: Duration::ZERO,
        laps_deducted: 0,
        disqualified: false,
        laps_added: false,
        metre_lap: None,
    }
}

fn map_control_error(error: ControlError) -> MeetingControlError {
    match error {
        ControlError::NotRunning => MeetingControlError::NotRunning,
        ControlError::NotPaused => MeetingControlError::NotPaused,
        ControlError::Over => MeetingControlError::Over,
        ControlError::NoRain => MeetingControlError::NoRain,
        ControlError::NotTimeUp => MeetingControlError::NotTimeUp,
    }
}

fn map_rejection(rejection: RaceRejection) -> MeetingRejection {
    match rejection {
        RaceRejection::Lane(why) => MeetingRejection::Lane(why),
        RaceRejection::AlreadyFinished => MeetingRejection::AlreadyFinished,
        RaceRejection::Paused => MeetingRejection::Paused,
        RaceRejection::Over => MeetingRejection::Over,
        RaceRejection::UnknownLane => MeetingRejection::LaneNotInHeat,
        RaceRejection::EmptyTank => MeetingRejection::EmptyTank,
        RaceRejection::Disqualified => MeetingRejection::Disqualified,
        RaceRejection::WornTires => MeetingRejection::WornTires,
        RaceRejection::KnockedOut => MeetingRejection::KnockedOut,
        // Heats start every lane together.
        RaceRejection::BeforeGreen => MeetingRejection::LaneNotInHeat,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lap::FirstPass;
    use crate::race::{FinishRule, LaneSettings, PauseRules, RaceClockOnPause, RunningLapOnPause};

    const MIN_LAP: Duration = Duration::from_millis(1_500);
    const START: Timestamp = Timestamp::from_millis(10_000);

    const A: ParticipantId = ParticipantId(10);
    const B: ParticipantId = ParticipantId(20);
    const C: ParticipantId = ParticipantId(30);
    const D: ParticipantId = ParticipantId(40);
    const E: ParticipantId = ParticipantId(50);

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    /// `millis` after `START`.
    fn t(millis: u64) -> Timestamp {
        START + ms(millis)
    }

    fn track(lanes: usize) -> TrackSettings {
        TrackSettings {
            first_pass: FirstPass::CompletesLap,
            lanes: vec![LaneSettings::new(MIN_LAP); lanes],
        }
    }

    fn rules(laps: usize, format: MeetingFormat) -> MeetingRules {
        MeetingRules {
            race: RaceRules {
                driving_style: None,
                tires: None,
                rain: None,
                stop_and_go: Default::default(),
                ranking: Default::default(),
                knockout: None,
                mode: RaceMode::Laps(laps),
                finish_rule: FinishRule::EachDriver,
                time_end: Default::default(),
                pause: PauseRules {
                    running_lap: RunningLapOnPause::Continue,
                    race_clock: RaceClockOnPause::Runs,
                },
                fuel: None,
            },
            format,
        }
    }

    const ROTATION: MeetingFormat = MeetingFormat::Rotation {
        rotation: LaneRotation::Sequential,
    };

    fn heats_and_final(finalists: Option<usize>) -> MeetingFormat {
        MeetingFormat::HeatsAndFinal {
            seeding: GroupSeeding::Consecutive,
            heat_rotation: None,
            finalists,
            final_rotation: None,
        }
    }

    fn seats(heat: &Heat) -> Vec<(usize, ParticipantId)> {
        heat.seats
            .iter()
            .map(|seat| (seat.lane, seat.participant))
            .collect()
    }

    /// Drives the next heat: each `(lane, lap times)` completes those laps,
    /// lane by lane, all timed from a start at `start` ms after `START`.
    fn drive(meeting: &mut Meeting, start: u64, lanes: &[(usize, &[u64])]) {
        meeting.start_heat(t(start)).unwrap();
        for &(lane, laps) in lanes {
            let mut at = start;
            for lap in laps {
                at += lap;
                let pass = meeting.record(lane, t(at));
                assert!(
                    matches!(pass, MeetingPass::Lap(_) | MeetingPass::Finished(_)),
                    "{pass:?}"
                );
            }
        }
    }

    fn order(standings: &[MeetingStanding]) -> Vec<ParticipantId> {
        standings.iter().map(|s| s.participant).collect()
    }

    // Consistency races.

    /// Drives the next heat with each participant's lap times.
    fn drive_each(meeting: &mut Meeting, start: u64, laps: &[(ParticipantId, &[u64])]) {
        let seats = meeting.heats()[meeting.current_heat().unwrap_or(0)]
            .seats
            .clone();
        let lanes: Vec<(usize, &[u64])> = seats
            .iter()
            .map(|seat| {
                let (_, times) = laps.iter().find(|(p, _)| *p == seat.participant).unwrap();
                (seat.lane, *times)
            })
            .collect();
        drive(meeting, start, &lanes);
    }

    #[test]
    fn a_consistency_race_in_heats_places_by_the_spread_over_all_heats() {
        let mut rules = rules(4, ROTATION);
        rules.race.ranking = Ranking::Consistency;
        let mut meeting = Meeting::new(track(2), rules, vec![0, 1], vec![A, B]).unwrap();
        drive_each(
            &mut meeting,
            0,
            &[
                (A, &[3_000, 3_000, 3_500, 3_000]),
                (B, &[4_000, 4_000, 4_100, 4_000]),
            ],
        );
        // One heat: three laps counted each, none rated yet; A has driven
        // its laps sooner.
        assert_eq!(order(&meeting.standings()), [A, B]);
        drive_each(
            &mut meeting,
            100_000,
            &[
                (A, &[3_000, 3_500, 3_000, 3_500]),
                (B, &[4_000, 4_100, 4_000, 4_100]),
            ],
        );
        let standings = meeting.standings();
        assert_eq!(order(&standings), [B, A]);
        let spread = standings[0].spread.unwrap();
        assert_eq!((spread.counted, spread.spread), (6, Some(ms(50))));
        assert_eq!(standings[1].spread.unwrap().spread, Some(ms(250)));
    }

    #[test]
    fn a_race_in_heats_by_distance_has_no_spread() {
        let mut meeting = two_heats();
        drive(
            &mut meeting,
            0,
            &[(0, &[4_000, 4_000]), (1, &[4_500, 4_500])],
        );
        assert!(meeting.standings().iter().all(|s| s.spread.is_none()));
    }

    // Penalties.

    fn two_heats() -> Meeting {
        Meeting::new(track(2), rules(2, ROTATION), vec![0, 1], vec![A, B]).unwrap()
    }

    #[test]
    fn penalties_in_the_heat_under_way_change_its_result() {
        let mut meeting = two_heats();
        meeting.start_heat(START).unwrap();
        meeting.record(0, t(4_000));
        meeting.record(1, t(4_500));
        let heat = meeting.current_heat().unwrap();
        assert_eq!(
            meeting.penalize(heat, 0, Penalty::Time(ms(1_000)), t(5_000)),
            Ok(PenaltyId(0))
        );
        let result = &meeting.heat_results(heat).unwrap()[0];
        assert_eq!(result.penalty, ms(1_000));
        assert_eq!(result.last_lap_completed, Some(ms(5_000)));
        assert_eq!(meeting.penalties(heat)[0].0, A);
        assert_eq!(meeting.heat_standings()[0].participant, B);
    }

    #[test]
    fn penalties_in_a_driven_heat_change_the_totals() {
        let mut meeting = two_heats();
        drive(
            &mut meeting,
            0,
            &[(0, &[4_000, 4_000]), (1, &[4_500, 4_500])],
        );
        assert_eq!(meeting.state(), MeetingState::BetweenHeats);
        meeting.penalize(0, 0, Penalty::Laps(1), t(20_000)).unwrap();
        assert_eq!(meeting.heat_results(0).unwrap()[0].laps, 1);
        assert_eq!(order(&meeting.standings()), [B, A]);
    }

    #[test]
    fn disqualified_heat_counts_nothing() {
        let mut meeting = two_heats();
        drive(
            &mut meeting,
            0,
            &[(0, &[4_000, 4_000]), (1, &[4_500, 4_500])],
        );
        let id = meeting
            .penalize(0, 0, Penalty::Disqualified, t(20_000))
            .unwrap();
        assert!(meeting.heat_results(0).unwrap()[0].disqualified);
        let a = meeting
            .standings()
            .into_iter()
            .find(|s| s.participant == A)
            .unwrap();
        assert_eq!((a.laps, a.time), (0, Duration::ZERO));
        meeting.revoke_penalty(0, id).unwrap();
        assert_eq!(order(&meeting.standings()), [A, B]);
    }

    #[test]
    fn stop_and_go_stand_is_by_track_lane() {
        let mut meeting =
            Meeting::new(track(3), rules(5, ROTATION), vec![2, 0], vec![A, B]).unwrap();
        meeting.start_heat(START).unwrap();
        meeting.record(2, t(4_000));
        meeting
            .penalize(0, 2, Penalty::StopAndGo, t(4_500))
            .unwrap();
        meeting.record(2, t(8_000));
        assert_eq!(meeting.stop_and_go_stand(2, t(9_000)), Some(ms(1_000)));
        assert_eq!(meeting.stop_and_go_stand(0, t(9_000)), None);
    }

    #[test]
    fn the_lap_under_way_is_by_track_lane() {
        let mut meeting =
            Meeting::new(track(3), rules(1, ROTATION), vec![2, 0], vec![A, B]).unwrap();
        assert_eq!(meeting.lap_under_way(2, t(1_000)), None, "not started");
        meeting.start_heat(START).unwrap();
        meeting.record(2, t(4_000));
        assert_eq!(meeting.lap_under_way(2, t(5_000)), None, "finished");
        assert_eq!(meeting.lap_under_way(0, t(5_000)), Some(ms(5_000)));
        assert_eq!(meeting.lap_under_way(1, t(5_000)), None, "nobody drives");
        meeting.record(0, t(6_000));
        assert_eq!(meeting.lap_under_way(0, t(7_000)), None, "between heats");
    }

    #[test]
    fn corrections_change_a_heat_under_way_or_driven() {
        let mut meeting = two_heats();
        drive(
            &mut meeting,
            0,
            &[(0, &[4_000, 4_000]), (1, &[4_500, 4_500])],
        );
        assert_eq!(order(&meeting.standings()), [A, B]);
        let id = meeting
            .correct(0, 0, Correction::RemoveLap { lap: 2 }, t(20_000))
            .unwrap();
        assert_eq!(meeting.heat_results(0).unwrap()[0].laps, 1);
        assert_eq!(order(&meeting.standings()), [B, A]);
        assert_eq!(meeting.corrections(0)[0].0, A);
        assert_eq!(meeting.corrections(0)[0].1, 0);
        meeting.revoke_correction(0, id).unwrap();
        assert_eq!(order(&meeting.standings()), [A, B]);
        assert_eq!(
            meeting.correct(1, 0, Correction::AdjustLaps(1), t(0)),
            Err(CorrectionError::NotAllowed)
        );
        assert_eq!(
            meeting.correct(0, 3, Correction::AdjustLaps(1), t(0)),
            Err(CorrectionError::UnknownLane)
        );
    }

    #[test]
    fn laps_set_by_hand_alone_come_after_as_many_laps_driven() {
        let mut meeting = two_heats();
        meeting.start_heat(START).unwrap();
        meeting.record(1, t(4_000));
        meeting.record(1, t(8_000));
        // A's laps are all set by hand: none completed at any time.
        meeting
            .correct(0, 0, Correction::AdjustLaps(2), t(9_000))
            .unwrap();
        if meeting.state() != MeetingState::BetweenHeats {
            meeting.end_heat(t(10_000)).unwrap();
        }
        assert_eq!(meeting.heat_results(0).unwrap()[0].laps, 2);
        assert_eq!(order(&meeting.standings()), [B, A]);
        assert_eq!(order(&meeting.standings_after(0)), [B, A]);
    }

    #[test]
    fn laps_set_by_hand_alone_lose_a_duel_on_the_same_laps() {
        let mut meeting = bracket(2, &[A, B]);
        meeting.start_heat(START).unwrap();
        meeting.record(1, t(4_000));
        meeting
            .correct(0, 0, Correction::AdjustLaps(1), t(5_000))
            .unwrap();
        if meeting.state() != MeetingState::BetweenHeats {
            meeting.end_heat(t(6_000)).unwrap();
        }
        duel_run(&mut meeting, &[(A, 1, 3_000), (B, 1, 3_000)]);
        assert!(meeting.is_over());
        assert_eq!(meeting.bracket().unwrap().duels[0].winner, Some(1));
    }

    #[test]
    fn laps_added_by_hand_come_after_as_many_laps_driven() {
        let mut meeting = two_heats();
        meeting.start_heat(START).unwrap();
        // The sensor misses A's second pass; the car stops after it.
        meeting.record(0, t(3_000));
        meeting.record(1, t(4_000));
        meeting.record(1, t(8_000));
        meeting
            .correct(0, 0, Correction::AdjustLaps(1), t(9_000))
            .unwrap();
        if meeting.state() != MeetingState::BetweenHeats {
            meeting.end_heat(t(10_000)).unwrap();
        }
        let results = meeting.heat_results(0).unwrap();
        assert_eq!((results[0].laps, results[0].laps_added), (2, true));
        assert!(!results[1].laps_added);
        assert_eq!(order(&meeting.standings()), [B, A]);
        assert_eq!(order(&meeting.standings_after(0)), [B, A]);
        // A run begun by a version that took them as completed at the
        // last pass.
        meeting.rank_added_laps_by_last_pass();
        assert_eq!(order(&meeting.standings()), [A, B]);
    }

    #[test]
    fn laps_added_by_hand_lose_a_duel_on_the_same_laps() {
        let mut meeting = bracket(2, &[A, B]);
        meeting.start_heat(START).unwrap();
        meeting.record(0, t(3_000));
        meeting.record(1, t(4_000));
        meeting.record(1, t(8_000));
        meeting
            .correct(0, 0, Correction::AdjustLaps(1), t(9_000))
            .unwrap();
        meeting.end_heat(t(10_000)).unwrap();
        duel_run(&mut meeting, &[(A, 1, 3_000), (B, 1, 3_000)]);
        assert!(meeting.is_over());
        assert_eq!(meeting.bracket().unwrap().duels[0].winner, Some(1));
    }

    #[test]
    fn a_heat_result_keeps_the_laps_as_corrected() {
        let mut meeting =
            Meeting::new(track(2), rules(3, ROTATION), vec![0, 1], vec![A, B]).unwrap();
        // A false pulse on lane 0 makes a lap of 1.6 s.
        drive(
            &mut meeting,
            0,
            &[(0, &[4_000, 1_600, 2_400]), (1, &[4_500, 4_500, 4_500])],
        );
        meeting
            .correct(0, 0, Correction::RemoveLap { lap: 2 }, t(20_000))
            .unwrap();
        let result = &meeting.heat_results(0).unwrap()[0];
        assert_eq!(result.lap_times, [ms(4_000), ms(4_000)]);
        assert_eq!(result.last_lap, Some(ms(4_000)));
        assert_eq!(result.best_lap, Some(ms(4_000)));
        let a = meeting
            .standings()
            .into_iter()
            .find(|s| s.participant == A)
            .unwrap();
        assert_eq!(a.best_lap, Some(ms(4_000)));
    }

    #[test]
    fn a_best_lap_of_a_heat_disqualified_in_does_not_count() {
        let mut meeting = two_heats();
        drive(
            &mut meeting,
            0,
            &[(0, &[3_000, 3_000]), (1, &[4_500, 4_500])],
        );
        meeting
            .penalize(0, 0, Penalty::Disqualified, t(10_000))
            .unwrap();
        // A drives on lane 1 in the second heat.
        drive(
            &mut meeting,
            20_000,
            &[(1, &[4_000, 4_000]), (0, &[5_000, 5_000])],
        );
        let a = meeting
            .standings()
            .into_iter()
            .find(|s| s.participant == A)
            .unwrap();
        assert_eq!(a.best_lap, Some(ms(4_000)));
    }

    #[test]
    fn heats_not_driven_take_no_penalties() {
        let mut meeting = two_heats();
        assert_eq!(
            meeting.penalize(1, 0, Penalty::Laps(1), t(0)),
            Err(PenaltyError::NoPenalties)
        );
        meeting.start_heat(START).unwrap();
        assert_eq!(
            meeting.penalize(0, 3, Penalty::Laps(1), t(0)),
            Err(PenaltyError::UnknownLane)
        );
    }

    #[test]
    fn rotation_plans_every_driver_on_every_lane() {
        let meeting =
            Meeting::new(track(2), rules(2, ROTATION), vec![0, 1], vec![A, B, C]).unwrap();
        let plan: Vec<_> = meeting.heats().iter().map(seats).collect();
        assert_eq!(
            plan,
            [
                vec![(0, A), (1, B)],
                vec![(0, C), (1, A)],
                vec![(0, B), (1, C)],
            ]
        );
        assert!(meeting.heats().iter().all(|h| h.round == Round::Heats));
        assert_eq!(meeting.state(), MeetingState::BetweenHeats);
        assert_eq!(meeting.current_heat(), Some(0));
    }

    #[test]
    fn nothing_is_timed_between_heats() {
        let mut meeting =
            Meeting::new(track(2), rules(2, ROTATION), vec![0, 1], vec![A, B, C]).unwrap();
        assert_eq!(
            meeting.record(0, t(3_000)),
            MeetingPass::Rejected(MeetingRejection::NoHeat)
        );
        assert_eq!(
            meeting.pause(t(3_000)),
            Err(MeetingControlError::NotRunning)
        );
        assert_eq!(meeting.end_heat(t(3_000)), Err(MeetingControlError::NoHeat));
        assert_eq!(meeting.start_heat(t(5_000)), Ok(()));
        assert_eq!(meeting.state(), MeetingState::Running);
        assert_eq!(
            meeting.start_heat(t(5_000)),
            Err(MeetingControlError::HeatInProgress)
        );
        assert_eq!(meeting.record(0, t(9_000)), MeetingPass::Lap(ms(4_000)));
    }

    #[test]
    fn a_lane_without_a_driver_in_the_heat_is_ignored() {
        let mut meeting =
            Meeting::new(track(3), rules(2, ROTATION), vec![0, 1], vec![A, B, C]).unwrap();
        meeting.start_heat(START).unwrap();
        assert_eq!(
            meeting.record(2, t(4_000)),
            MeetingPass::Rejected(MeetingRejection::LaneNotInHeat)
        );
        assert_eq!(
            meeting.record(7, t(4_000)),
            MeetingPass::Rejected(MeetingRejection::LaneNotInHeat)
        );
    }

    #[test]
    fn a_heat_ends_when_all_its_drivers_have_finished() {
        let mut meeting =
            Meeting::new(track(2), rules(2, ROTATION), vec![0, 1], vec![A, B, C]).unwrap();
        meeting.start_heat(START).unwrap();
        assert_eq!(meeting.record(0, t(4_000)), MeetingPass::Lap(ms(4_000)));
        assert_eq!(
            meeting.record(0, t(8_000)),
            MeetingPass::Finished(ms(4_000))
        );
        assert_eq!(
            meeting.record(0, t(12_000)),
            MeetingPass::Rejected(MeetingRejection::AlreadyFinished)
        );
        assert_eq!(meeting.state(), MeetingState::Running);
        meeting.record(1, t(5_000));
        meeting.record(1, t(10_000));
        assert_eq!(meeting.state(), MeetingState::BetweenHeats);
        assert_eq!(meeting.current_heat(), Some(1));
        assert_eq!(
            meeting.heat_results(0).unwrap()[0],
            HeatResult {
                participant: A,
                lane: 0,
                laps: 2,
                last_lap_completed: Some(ms(8_000)),
                last_lap: Some(ms(4_000)),
                best_lap: Some(ms(4_000)),
                finished: true,
                lap_times: vec![ms(4_000), ms(4_000)],
                laps_off_pace: Vec::new(),
                penalty: Duration::ZERO,
                laps_deducted: 0,
                disqualified: false,
                laps_added: false,
                metre_lap: None,
            }
        );
    }

    fn metre_rules(format: MeetingFormat) -> MeetingRules {
        let mut rules = rules(1, format);
        rules.race.mode = RaceMode::Time(ms(60_000));
        rules.race.time_end = crate::race::TimeEnd::MetreLap;
        rules
    }

    /// Drives a heat of a race ending with the metre lap: a lap on each of
    /// `lanes` at the times given, then the time runs out.
    fn drive_to_time_up(meeting: &mut Meeting, lanes: &[(usize, u64)]) {
        meeting.start_heat(t(0)).unwrap();
        for &(lane, at) in lanes {
            meeting.record(lane, t(at));
        }
        meeting.advance(t(60_500));
    }

    #[test]
    fn heats_of_before_ending_with_the_metre_lap_add_up_laps_then_metre_laps() {
        let mut meeting =
            Meeting::new(track(2), metre_rules(ROTATION), vec![0, 1], vec![A, B]).unwrap();
        meeting.add_up_metre_laps();
        assert_eq!(seats(&meeting.heats()[0]), [(0, A), (1, B)]);
        assert_eq!(seats(&meeting.heats()[1]), [(0, B), (1, A)]);
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 19_000)]);
        assert_eq!(meeting.state(), MeetingState::TimeUp);
        assert_eq!(
            meeting.record(0, t(63_001)),
            MeetingPass::Rejected(MeetingRejection::Over)
        );
        assert_eq!(
            meeting.start_heat(t(61_000)),
            Err(MeetingControlError::HeatInProgress)
        );
        meeting
            .enter_metre_laps(&[Some(10), Some(3)], t(65_000))
            .unwrap();
        assert_eq!(meeting.state(), MeetingState::BetweenHeats);
        assert_eq!(meeting.heat_results(0).unwrap()[0].metre_lap, Some(10));
        // B completed the lap first, but A got further on the last one.
        assert_eq!(order(&meeting.standings()), [A, B]);
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 20_000)]);
        assert_eq!(
            meeting.enter_metre_laps(&[Some(4), Some(3)], t(10_000)),
            Ok(()),
            "entered once the time ran out"
        );
        assert!(meeting.is_over());
        let standings = meeting.standings();
        assert_eq!(order(&standings), [A, B]);
        assert_eq!(standings[0].metre_laps, Some(13));
        assert_eq!(standings[1].metre_laps, Some(7));
    }

    #[test]
    fn a_lap_completed_rolling_out_counts_in_the_heat() {
        let mut meeting =
            Meeting::new(track(2), metre_rules(ROTATION), vec![0, 1], vec![A, B]).unwrap();
        let mut old = meeting.clone();
        old.stop_dead_at_its_time();
        for meeting in [&mut meeting, &mut old] {
            drive_to_time_up(meeting, &[(0, 20_000), (1, 19_000)]);
        }
        assert_eq!(
            old.record(0, t(61_000)),
            MeetingPass::Rejected(MeetingRejection::Over)
        );
        assert_eq!(
            meeting.record(0, t(61_000)),
            MeetingPass::LapOffPace(ms(41_000))
        );
        assert_eq!(meeting.state(), MeetingState::TimeUp);
        meeting
            .enter_metre_laps(&[Some(1), Some(100)], t(62_000))
            .unwrap();
        assert_eq!(order(&meeting.standings()), [A, B]);
        let result = &meeting.heat_results(0).unwrap()[0];
        assert_eq!((result.laps, result.metre_lap), (2, None));
        assert_eq!(result.best_lap, Some(ms(20_000)));
        assert_eq!(result.last_lap, Some(ms(20_000)));
        assert_eq!(result.laps_off_pace, [2]);
        assert_eq!(result.last_lap_completed, Some(ms(61_000)));
    }

    // One distance over the heats.

    /// A meeting of `participants` on lanes 0 and 1, whose heats of 60 s end
    /// with the metre lap.
    fn metre_meeting(format: MeetingFormat, participants: Vec<ParticipantId>) -> Meeting {
        Meeting::new(track(2), metre_rules(format), vec![0, 1], participants).unwrap()
    }

    fn metre_laps(meeting: &Meeting) -> Vec<(ParticipantId, usize, Option<u64>)> {
        let standings = meeting.standings();
        standings
            .iter()
            .map(|s| (s.participant, s.laps, s.metre_laps))
            .collect()
    }

    /// Which track lanes owe a metre lap in heat `heat`.
    fn owing(meeting: &Meeting, heat: usize) -> Vec<usize> {
        (0..4)
            .filter(|&lane| meeting.owes_metre_lap(heat, lane))
            .collect()
    }

    #[test]
    fn only_the_metre_lap_after_the_last_heat_counts() {
        let mut meeting = metre_meeting(ROTATION, vec![A, B]);
        assert_eq!(owing(&meeting, 0), []);
        assert_eq!(owing(&meeting, 1), [0, 1]);
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 19_000)]);
        assert_eq!(meeting.state(), MeetingState::TimeUp);
        // Given all the same, they are where the cars go on from.
        meeting
            .enter_metre_laps(&[Some(10), Some(3)], t(61_000))
            .unwrap();
        assert_eq!(meeting.state(), MeetingState::BetweenHeats);
        assert_eq!(meeting.heat_results(0).unwrap()[0].metre_lap, None);
        assert_eq!(metre_laps(&meeting), [(B, 1, None), (A, 1, None)]);
        assert_eq!(meeting.position(0, 0), Some(10));
        // The lanes change: B on 0, A on 1.
        assert_eq!(meeting.start_position(1, 0), Some(3));
        assert_eq!(meeting.start_position(1, 1), Some(10));
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 20_000)]);
        meeting.advance(t(70_000));
        assert_eq!(meeting.state(), MeetingState::TimeUp, "both owe theirs");
        // Missing counts 0.
        meeting.enter_metre_laps(&[Some(4)], t(70_000)).unwrap();
        assert_eq!(meeting.position(1, 1), Some(0));
        assert_eq!(metre_laps(&meeting), [(B, 2, Some(4)), (A, 2, Some(0))]);
    }

    #[test]
    fn a_car_goes_on_within_its_lap_whatever_the_grid() {
        for first_pass in [FirstPass::CompletesLap, FirstPass::StartsTiming] {
            let mut track = track(2);
            track.first_pass = first_pass;
            let format = metre_rules(ROTATION);
            let mut meeting = Meeting::new(track, format, vec![0, 1], vec![A, B]).unwrap();
            assert!(!meeting.starts_within_lap(0, 0));
            // B never gets to the line.
            drive_to_time_up(&mut meeting, &[(0, 5_000), (0, 58_000)]);
            meeting.advance(t(63_001));
            assert_eq!(meeting.state(), MeetingState::BetweenHeats);
            let laps = usize::from(first_pass == FirstPass::CompletesLap);
            assert_eq!(meeting.heat_results(0).unwrap()[0].laps, 1 + laps);
            // On the grid before the line, B still has to pass it first.
            assert!(meeting.starts_within_lap(1, 1));
            assert_eq!(meeting.starts_within_lap(1, 0), laps == 1);
            meeting.start_heat(t(100_000)).unwrap();
            // Sooner than the minimum lap time, faster than any lap.
            assert_eq!(
                meeting.record(1, t(100_400)),
                MeetingPass::LapOffPace(ms(400))
            );
            assert_eq!(
                meeting.record(1, t(100_410)),
                MeetingPass::Rejected(MeetingRejection::Lane(Rejection::TooSoon))
            );
            assert_eq!(meeting.record(1, t(109_400)), MeetingPass::Lap(ms(9_000)));
            let b = meeting.record(0, t(110_000));
            if laps == 1 {
                assert_eq!(b, MeetingPass::LapOffPace(ms(10_000)));
            } else {
                assert_eq!(b, MeetingPass::Started);
            }
            let a = &meeting.heat_results(1).unwrap()[1];
            assert_eq!((a.laps, a.best_lap), (2, Some(ms(9_000))));
            assert_eq!(a.laps_off_pace, [1]);
            assert_eq!(a.lap_times, [ms(400), ms(9_000)]);
        }
    }

    #[test]
    fn a_short_lap_carried_over_is_no_best_lap_nor_a_reference_and_not_in_the_spread() {
        let mut rules = metre_rules(ROTATION);
        rules.race.ranking = Ranking::Consistency;
        rules.race.driving_style = Some(crate::driving_style::DrivingStyle::default());
        rules.race.fuel = Some(crate::fuel::FuelRules {
            consumption_per_lap: 1.0,
            ..Default::default()
        });
        let mut meeting = Meeting::new(track(2), rules, vec![0, 1], vec![A, B]).unwrap();
        let laps: Vec<(usize, u64)> = (1..=6).map(|lap| (0, lap * 9_000)).collect();
        drive_to_time_up(&mut meeting, &laps);
        meeting.advance(t(64_000));
        meeting.start_heat(t(100_000)).unwrap();
        // A on lane 1: 4 s to the line, then laps of 9 s.
        for lap in 0..6 {
            meeting.record(1, t(104_000 + lap * 9_000));
            meeting.leave(1, t(104_010 + lap * 9_000));
        }
        let race = meeting.heat_race().unwrap();
        // It used fuel as any lap, by its normal amount.
        let levels = race.levels(1).unwrap();
        assert_eq!(
            levels.laps[0].fuel,
            levels.start_fuel.map(|fuel| fuel - 1.0)
        );
        assert_eq!(levels.laps[0].pace, None);
        assert_eq!(levels.laps[1].pace, Some(1.0), "the first lap judged");
        let standing = race.standings().into_iter().find(|s| s.lane == 1).unwrap();
        assert_eq!(standing.best_lap, Some(ms(9_000)));
        assert_eq!(standing.last_lap, Some(ms(9_000)));
        let a = &meeting.standings()[0];
        assert_eq!((a.participant, a.laps), (A, 12));
        assert_eq!(a.best_lap, Some(ms(9_000)));
        let spread = a.spread.unwrap();
        assert_eq!((spread.counted, spread.spread), (10, Some(Duration::ZERO)));
    }

    #[test]
    fn a_heat_in_which_nobody_owes_a_metre_lap_ends_once_the_cars_rolled_out() {
        let mut meeting = metre_meeting(ROTATION, vec![A, B, C]);
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        meeting.advance(t(63_000));
        assert_eq!(meeting.state(), MeetingState::TimeUp);
        let waiting = meeting.clone();
        meeting.advance(t(63_001));
        assert_eq!(meeting.state(), MeetingState::BetweenHeats);
        assert!(meeting.heat_driven(0));
        assert_eq!(meeting.heat_results(0).unwrap()[0].laps, 1);
        // What is reported now came too late.
        assert_eq!(
            meeting.record(0, t(59_990)),
            MeetingPass::Rejected(MeetingRejection::NoHeat)
        );
        // Whatever comes first ends it, also without a tick between.
        let mut next = waiting.clone();
        next.start_heat(t(80_000)).unwrap();
        assert_eq!(next.current_heat(), Some(1));
        let mut passed = waiting.clone();
        assert_eq!(
            passed.record(0, t(63_500)),
            MeetingPass::Rejected(MeetingRejection::NoHeat)
        );
        assert_eq!(passed.state(), MeetingState::BetweenHeats);
        let mut ended = waiting;
        assert_eq!(ended.end_heat(t(64_000)), Err(MeetingControlError::NoHeat));
        assert_eq!(ended.current_heat(), Some(1));
        // Also when nobody looked since before the time ran out.
        let mut unseen = metre_meeting(ROTATION, vec![A, B, C]);
        unseen.start_heat(t(0)).unwrap();
        unseen.record(0, t(20_000));
        unseen.advance(t(90_000));
        assert_eq!(unseen.state(), MeetingState::BetweenHeats);
    }

    #[test]
    fn a_driver_sitting_out_goes_on_where_they_stopped() {
        // Three drivers on two lanes: heat 1 A and B, heat 2 C and A,
        // heat 3 B and C.
        let mut meeting = metre_meeting(ROTATION, vec![A, B, C]);
        assert_eq!(seats(&meeting.heats()[1]), [(0, C), (1, A)]);
        assert_eq!(seats(&meeting.heats()[2]), [(0, B), (1, C)]);
        assert_eq!(owing(&meeting, 0), []);
        assert_eq!(owing(&meeting, 1), [1]);
        assert_eq!(owing(&meeting, 2), [0, 1]);
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        meeting.advance(t(64_000));
        // Noted between the heats.
        meeting.note_positions(0, &[None, Some(47)]).unwrap();
        assert_eq!(meeting.start_position(2, 0), Some(47));
        assert_eq!(meeting.start_position(1, 1), None);
        assert!(meeting.starts_within_lap(1, 1));
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        meeting
            .enter_metre_laps(&[None, Some(8)], t(64_000))
            .unwrap();
        assert_eq!(meeting.heat_results(1).unwrap()[1].metre_lap, Some(8));
        assert_eq!(meeting.position(1, 0), None);
        // A's metre lap is no position to change.
        meeting.note_positions(1, &[Some(5), Some(99)]).unwrap();
        assert_eq!(meeting.position(1, 1), Some(8));
        assert_eq!(meeting.start_position(2, 1), Some(5));
        assert_eq!(meeting.start_position(2, 0), Some(47), "B sat out");
        // Taken back.
        meeting.note_positions(1, &[None]).unwrap();
        assert_eq!(meeting.start_position(2, 1), None);
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        meeting
            .enter_metre_laps(&[Some(1), Some(2)], t(64_000))
            .unwrap();
        assert_eq!(
            metre_laps(&meeting),
            [(A, 2, Some(8)), (C, 2, Some(2)), (B, 2, Some(1))]
        );
        assert_eq!(
            meeting.note_positions(0, &[]),
            Err(MeetingControlError::Over)
        );
    }

    #[test]
    fn discarding_a_heat_brings_back_the_positions_from_before_it() {
        let mut meeting = metre_meeting(ROTATION, vec![A, B, C]);
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        meeting
            .enter_metre_laps(&[Some(11), Some(12)], t(61_000))
            .unwrap();
        for _ in 0..2 {
            assert_eq!(meeting.start_position(1, 1), Some(11));
            assert_eq!(meeting.start_position(1, 0), None);
            // Heat 2, with a lap carried by A.
            meeting.start_heat(t(100_000)).unwrap();
            assert_eq!(
                meeting.record(1, t(101_000)),
                MeetingPass::LapOffPace(ms(1_000))
            );
            assert_eq!(meeting.record(0, t(102_000)), MeetingPass::Lap(ms(2_000)));
            meeting.advance(t(160_500));
            assert_eq!(meeting.state(), MeetingState::TimeUp);
            meeting.discard_heat().unwrap();
            assert_eq!(meeting.position(1, 0), None);
        }
        assert_eq!(meeting.heat_results(1).unwrap()[1].laps, 0);
    }

    #[test]
    fn a_heat_planned_later_makes_the_one_before_not_the_last() {
        let mut meeting = metre_meeting(ROTATION, vec![A, B]);
        drive_to_time_up(&mut meeting, &[]);
        meeting.advance(t(64_000));
        meeting.start_heat(t(100_000)).unwrap();
        assert_eq!(owing(&meeting, 1), [0, 1]);
        // One more heat for A alone, while heat 2 runs.
        let seat = Seat {
            lane: 0,
            participant: A,
        };
        meeting.plan(Round::Heats, vec![vec![seat]]);
        assert_eq!(owing(&meeting, 1), [0]);
        meeting.advance(t(160_500));
        meeting
            .enter_metre_laps(&[Some(5), Some(6)], t(161_000))
            .unwrap();
        assert_eq!(metre_laps(&meeting), [(B, 0, Some(5)), (A, 0, None)]);
        assert_eq!(meeting.start_position(2, 0), Some(6));
        // And one for B, whose metre lap was entered: only a position now.
        let seat = Seat {
            lane: 1,
            participant: B,
        };
        meeting.plan(Round::Heats, vec![vec![seat]]);
        assert_eq!(metre_laps(&meeting), [(A, 0, None), (B, 0, None)]);
        assert_eq!(meeting.start_position(3, 1), Some(5));
    }

    #[test]
    fn a_final_begins_a_new_distance_at_the_line() {
        let format = MeetingFormat::HeatsAndFinal {
            seeding: GroupSeeding::Consecutive,
            heat_rotation: None,
            finalists: None,
            final_rotation: Some(LaneRotation::Sequential),
        };
        let mut meeting = metre_meeting(format, vec![A, B]);
        // One heat, then a final of two.
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        assert_eq!(owing(&meeting, 0), [0, 1]);
        meeting
            .enter_metre_laps(&[Some(30), Some(40)], t(61_000))
            .unwrap();
        assert_eq!(meeting.heats().len(), 3);
        // B got further, and the final forgets it.
        assert_eq!(seats(&meeting.heats()[1]), [(0, B), (1, A)]);
        assert_eq!(metre_laps(&meeting), [(B, 0, None), (A, 0, None)]);
        assert!(!meeting.starts_within_lap(1, 0));
        assert_eq!(meeting.start_position(1, 0), None);
        assert_eq!(owing(&meeting, 1), []);
        assert_eq!(owing(&meeting, 2), [0, 1]);
        meeting.start_heat(t(100_000)).unwrap();
        assert_eq!(
            meeting.record(0, t(100_500)),
            MeetingPass::Rejected(MeetingRejection::Lane(Rejection::TooSoon))
        );
        assert_eq!(meeting.record(0, t(104_000)), MeetingPass::Lap(ms(4_000)));
        meeting.advance(t(164_000));
        // Within the final the cars go on.
        meeting.start_heat(t(200_000)).unwrap();
        assert_eq!(
            meeting.record(1, t(200_500)),
            MeetingPass::LapOffPace(ms(500))
        );
        meeting.advance(t(261_000));
        meeting
            .enter_metre_laps(&[Some(3), Some(2)], t(262_000))
            .unwrap();
        assert!(meeting.is_over());
        assert_eq!(metre_laps(&meeting), [(B, 2, Some(2)), (A, 0, Some(3))]);
        // The heats' own are untouched.
        let heats = meeting.round_standings(Round::Heats);
        assert_eq!(heats[0].metre_laps, Some(40));
    }

    #[test]
    fn a_knock_out_final_owes_no_metre_lap_but_its_heats_do() {
        let mut rules = metre_rules(heats_and_final(None));
        rules.race.knockout = Some(crate::knockout::KnockoutRules::new(
            crate::knockout::KnockoutInterval::Time(ms(20_000)),
        ));
        let mut meeting = Meeting::new(track(2), rules, vec![0, 1], vec![A, B]).unwrap();
        assert_eq!(owing(&meeting, 0), [0, 1]);
        drive_to_time_up(&mut meeting, &[(0, 20_000)]);
        meeting
            .enter_metre_laps(&[Some(30), Some(40)], t(61_000))
            .unwrap();
        assert_eq!(owing(&meeting, 1), []);
        meeting.start_heat(t(100_000)).unwrap();
        meeting.advance(t(119_000));
        assert_eq!(meeting.state(), MeetingState::Running);
        meeting.advance(t(120_100));
        assert!(meeting.is_over());
    }

    #[test]
    fn a_duel_is_one_distance_over_its_two_runs() {
        let mut meeting = metre_meeting(MeetingFormat::Bracket, vec![A, B, C, D]);
        // Two duels one after the other on two lanes, then the match for
        // third place and the final.
        assert_eq!(meeting.heats().len(), 4);
        assert_eq!(owing(&meeting, 0), []);
        assert_eq!(owing(&meeting, 1), [0, 1]);
        assert_eq!(owing(&meeting, 2), [], "the other duel begins");
        assert_eq!(owing(&meeting, 3), [0, 1]);
        for heat in [0, 2] {
            assert!(!meeting.starts_within_lap(heat, 0));
            drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
            // The marks of the first run decide nothing.
            meeting
                .enter_metre_laps(&[Some(90), Some(1)], t(61_000))
                .unwrap();
            assert!(meeting.starts_within_lap(heat + 1, 0));
            assert_eq!(meeting.start_position(heat + 1, 1), Some(90));
            drive_to_time_up(&mut meeting, &[(0, 1_000), (1, 21_000)]);
            meeting
                .enter_metre_laps(&[Some(7), Some(2)], t(61_000))
                .unwrap();
        }
        let bracket = meeting.bracket().unwrap();
        assert_eq!(bracket.duels[0].winner, Some(1));
        let DuelSide::Entrant(winner) = bracket.duels[0].sides[1] else {
            panic!("driven");
        };
        assert_eq!((winner.laps, winner.metre_laps), (2, 7));
        // The next round begins at the line for everyone.
        assert_eq!(meeting.heats().len(), 8);
        for heat in [4, 6] {
            assert!(!meeting.starts_within_lap(heat, 0));
            assert_eq!(owing(&meeting, heat), []);
            assert_eq!(owing(&meeting, heat + 1), [0, 1]);
        }
    }

    #[test]
    fn ending_early_takes_a_metre_lap_of_everyone_without_one() {
        let mut meeting = metre_meeting(ROTATION, vec![A, B, C]);
        assert_eq!(meeting.open_metre_laps(), []);
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        meeting
            .enter_metre_laps(&[Some(11), Some(12)], t(61_000))
            .unwrap();
        let open = |participant, position, outdated| OpenMetreLap {
            participant,
            position,
            outdated,
        };
        // C has not driven at all.
        assert_eq!(
            meeting.open_metre_laps(),
            [open(A, Some(11), false), open(B, Some(12), false)]
        );
        // In heat 2, C and A.
        meeting.start_heat(t(100_000)).unwrap();
        meeting.record(0, t(120_000));
        meeting.record(1, t(120_000));
        assert_eq!(
            meeting.open_metre_laps(),
            [
                open(A, Some(11), true),
                open(B, Some(12), false),
                open(C, None, false)
            ]
        );
        let mut plain = meeting.clone();
        plain.end(t(130_000)).unwrap();
        assert_eq!(
            metre_laps(&plain),
            [(A, 2, None), (C, 1, None), (B, 1, None)]
        );
        meeting
            .end_with_metre_laps(&[(C, 13), (A, 5), (E, 9)], t(130_000))
            .unwrap();
        assert!(meeting.is_over());
        assert_eq!(meeting.open_metre_laps(), []);
        assert_eq!(
            metre_laps(&meeting),
            [(A, 2, Some(5)), (C, 1, Some(13)), (B, 1, Some(0))]
        );
        // A penalty given afterwards leaves them.
        meeting
            .penalize(1, 0, Penalty::Time(ms(1_000)), t(200_000))
            .unwrap();
        assert_eq!(meeting.standings()[1].metre_laps, Some(13));
        assert_eq!(
            meeting.end_with_metre_laps(&[], t(200_000)),
            Err(MeetingControlError::Over)
        );
    }

    #[test]
    fn ending_early_leaves_the_metre_laps_entered() {
        let mut meeting = metre_meeting(ROTATION, vec![A, B, C]);
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        meeting.advance(t(64_000));
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        // While A's is awaited, it is open as C's is.
        let open = |meeting: &Meeting| -> Vec<ParticipantId> {
            let open = meeting.open_metre_laps();
            open.iter().map(|open| open.participant).collect()
        };
        assert_eq!(open(&meeting), [A, B, C]);
        meeting
            .enter_metre_laps(&[None, Some(8)], t(61_000))
            .unwrap();
        assert_eq!(open(&meeting), [B, C]);
        meeting
            .end_with_metre_laps(&[(A, 99), (B, 3)], t(70_000))
            .unwrap();
        assert_eq!(
            metre_laps(&meeting),
            [(A, 2, Some(8)), (B, 1, Some(3)), (C, 1, Some(0))]
        );
    }

    #[test]
    fn ending_a_bracket_early_only_asks_the_duels_it_decides() {
        let mut meeting = metre_meeting(MeetingFormat::Bracket, vec![A, B, C, D]);
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        assert_eq!(meeting.open_metre_laps(), [], "the duel stays open");
        meeting.advance(t(64_000));
        assert_eq!(meeting.open_metre_laps(), []);
        meeting.start_heat(t(100_000)).unwrap();
        // The best seed meets the last.
        assert_eq!(seats(&meeting.heats()[1]), [(0, D), (1, A)]);
        let open: Vec<_> = meeting.open_metre_laps();
        assert_eq!(
            open.iter().map(|o| o.participant).collect::<Vec<_>>(),
            [A, D]
        );
        meeting
            .end_with_metre_laps(&[(D, 3), (A, 2)], t(110_000))
            .unwrap();
        assert_eq!(meeting.bracket().unwrap().duels[0].winner, Some(1));
    }

    #[test]
    fn a_heat_ended_early_waits_for_the_metre_laps_owed() {
        // Heat 1 of three is nobody's last: it ends at once.
        let mut meeting = metre_meeting(ROTATION, vec![A, B, C]);
        meeting.start_heat(t(0)).unwrap();
        meeting.record(0, t(20_000));
        meeting.record(1, t(21_000));
        meeting.end_heat(t(30_000)).unwrap();
        assert_eq!(meeting.state(), MeetingState::BetweenHeats);
        assert_eq!(meeting.current_heat(), Some(1));
        // Heat 2 is the last of one of its drivers.
        let owes = owing(&meeting, 1);
        assert_eq!(owes.len(), 1);
        let (last, other) = (owes[0], 1 - owes[0]);
        meeting.start_heat(t(100_000)).unwrap();
        meeting.record(last, t(110_000));
        meeting.end_heat(t(130_000)).unwrap();
        assert_eq!(meeting.state(), MeetingState::TimeUp);
        assert_eq!(meeting.heat_race().unwrap().elapsed(t(150_000)), ms(30_000));
        // As after its time: the cars roll out for 3 s.
        assert!(matches!(
            meeting.record(last, t(132_000)),
            MeetingPass::LapOffPace(_)
        ));
        assert!(matches!(
            meeting.record(other, t(133_001)),
            MeetingPass::Rejected(_)
        ));
        // A pass from before the end that is reported late counts.
        assert!(matches!(
            meeting.record(other, t(129_000)),
            MeetingPass::Lap(_) | MeetingPass::LapOffPace(_) | MeetingPass::Started
        ));
        // It waits however long it takes, and ending it again skips nothing.
        meeting.advance(t(300_000));
        assert_eq!(meeting.state(), MeetingState::TimeUp);
        assert_eq!(
            meeting.end_heat(t(300_000)),
            Err(MeetingControlError::MetreLapsOwed)
        );
        let mut marks = vec![None; 2];
        marks[last] = Some(40);
        marks[other] = Some(7);
        meeting.enter_metre_laps(&marks, t(301_000)).unwrap();
        assert_eq!(meeting.current_heat(), Some(2));
        assert_eq!(meeting.position(1, other), Some(7));
        // So does the last heat of the race.
        meeting.start_heat(t(400_000)).unwrap();
        meeting.end_heat(t(410_000)).unwrap();
        assert_eq!(meeting.state(), MeetingState::TimeUp);
        meeting
            .enter_metre_laps(&[Some(1), Some(2)], t(411_000))
            .unwrap();
        assert!(meeting.is_over());
        assert!(metre_laps(&meeting).iter().all(|row| row.2.is_some()));
    }

    #[test]
    fn a_heat_ended_in_a_pause_waits_for_the_metre_laps_but_no_car_rolls_out() {
        for race_clock in [RaceClockOnPause::Stops, RaceClockOnPause::Runs] {
            let mut rules = metre_rules(ROTATION);
            rules.race.pause.race_clock = race_clock;
            let mut meeting = Meeting::new(track(2), rules, vec![0, 1], vec![A, B]).unwrap();
            drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
            meeting.advance(t(64_000));
            meeting.start_heat(t(100_000)).unwrap();
            meeting.record(0, t(110_000));
            meeting.pause(t(120_000)).unwrap();
            meeting.end_heat(t(125_000)).unwrap();
            assert_eq!(meeting.state(), MeetingState::TimeUp);
            assert!(matches!(
                meeting.record(0, t(126_000)),
                MeetingPass::Rejected(_)
            ));
            let end = if race_clock == RaceClockOnPause::Stops {
                20_000
            } else {
                25_000
            };
            assert_eq!(meeting.heat_race().unwrap().elapsed(t(130_000)), ms(end));
        }
    }

    #[test]
    fn a_duel_ended_early_in_its_second_run_waits_for_the_metre_laps() {
        let mut meeting = metre_meeting(MeetingFormat::Bracket, vec![A, B]);
        meeting.start_heat(t(0)).unwrap();
        meeting.end_heat(t(30_000)).unwrap();
        assert_eq!(meeting.state(), MeetingState::BetweenHeats);
        meeting.start_heat(t(100_000)).unwrap();
        meeting.end_heat(t(130_000)).unwrap();
        assert_eq!(meeting.state(), MeetingState::TimeUp);
        meeting
            .enter_metre_laps(&[Some(5), Some(9)], t(131_000))
            .unwrap();
        assert!(meeting.is_over());
    }

    #[test]
    fn a_heat_begun_by_the_rules_before_ends_early_without_metre_laps() {
        let mut meeting = metre_meeting(ROTATION, vec![A, B]);
        meeting.end_heats_without_metre_laps();
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        meeting.advance(t(64_000));
        meeting.start_heat(t(100_000)).unwrap();
        meeting.record(0, t(120_000));
        meeting.end_heat(t(130_000)).unwrap();
        assert!(meeting.is_over());
        assert!(metre_laps(&meeting).iter().all(|row| row.2.is_none()));
        // Also while it waits for them.
        let mut meeting = metre_meeting(ROTATION, vec![A, B]);
        meeting.end_heats_without_metre_laps();
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        meeting.advance(t(64_000));
        meeting.start_heat(t(100_000)).unwrap();
        meeting.advance(t(161_000));
        assert_eq!(meeting.state(), MeetingState::TimeUp);
        meeting.end_heat(t(162_000)).unwrap();
        assert!(meeting.is_over());
    }

    #[test]
    fn a_race_not_ending_with_the_metre_lap_carries_no_laps() {
        for mode in [RaceMode::Time(ms(60_000)), RaceMode::Laps(2)] {
            let mut rules = rules(2, ROTATION);
            rules.race.mode = mode;
            let mut meeting = Meeting::new(track(2), rules, vec![0, 1], vec![A, B]).unwrap();
            assert_eq!(owing(&meeting, 1), []);
            meeting.start_heat(t(0)).unwrap();
            meeting.record(0, t(20_000));
            assert_eq!(meeting.open_metre_laps(), []);
            meeting.end_heat(t(30_000)).unwrap();
            assert!(!meeting.starts_within_lap(1, 1));
            assert_eq!(
                meeting.note_positions(0, &[Some(3)]),
                Err(MeetingControlError::NotTimeUp)
            );
            meeting.start_heat(t(100_000)).unwrap();
            assert_eq!(
                meeting.record(1, t(100_400)),
                MeetingPass::Rejected(MeetingRejection::Lane(Rejection::TooSoon))
            );
        }
    }

    /// Numbers that look random, the same in every run.
    struct Dice(u64);

    impl Dice {
        /// One of `0..below`.
        fn roll(&mut self, below: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (self.0 >> 33) % below
        }
    }

    /// Marks along the track of the simulated drive.
    const MARKS: i64 = 137;
    /// Thousandths of a mark, in which the cars' places are kept.
    const PLACE: i64 = 1_000;

    /// The car on `lane`, `place` thousandths of a mark past the line of
    /// its first lap, drives for `millis` from `start` on at `speed`
    /// thousandths of a mark per ms; the passes go to `passes`.
    fn roll_on(place: i64, start: u64, millis: u64, speed: i64, passes: &mut Vec<u64>) -> i64 {
        let lap = MARKS * PLACE;
        let end = place + millis as i64 * speed;
        let mut line = place.div_euclid(lap) * lap + lap;
        while line <= end {
            passes.push(start + ((line - place) as u64).div_ceil(speed as u64));
            line += lap;
        }
        end
    }

    #[test]
    fn laps_and_the_last_metre_lap_are_the_distance_driven() {
        let mut carried_short = 0;
        let mut rolled_over = 0;
        for seed in 0..60 {
            let mut dice = Dice(seed);
            // On the grid just before the line, or just past it.
            let (first_pass, grid) = if seed % 2 == 0 {
                (FirstPass::StartsTiming, -PLACE)
            } else {
                (FirstPass::CompletesLap, 1)
            };
            let mut track = track(3);
            track.first_pass = first_pass;
            // Five drivers on three lanes: each sits out two heats.
            let drivers = vec![A, B, C, D, E];
            let rules = metre_rules(ROTATION);
            let mut meeting = Meeting::new(track, rules, vec![0, 1, 2], drivers.clone()).unwrap();
            let mut places: Vec<i64> = vec![grid; drivers.len()];
            let mut fastest: Vec<Option<u64>> = vec![None; drivers.len()];
            let mut start = 0;
            while let Some(heat) = meeting.current_heat() {
                start += 100_000;
                meeting.start_heat(t(start)).unwrap();
                let planned = meeting.heats()[heat].seats.clone();
                let mut passes: Vec<(u64, usize)> = Vec::new();
                let mut stopped = places.clone();
                let mut best = fastest.clone();
                for seat in &planned {
                    let driver = drivers.iter().position(|&d| d == seat.participant).unwrap();
                    // Laps of 3.4 to 9.1 s.
                    let speed = 15 + dice.roll(26) as i64;
                    let mut own = Vec::new();
                    let up = roll_on(places[driver], start, 60_000, speed, &mut own);
                    let in_time = own.len();
                    // Without power it gets up to 7 marks further, slowly.
                    let rolls = 500 + dice.roll(2_400);
                    let end = roll_on(up, start + 60_000, rolls, 3, &mut own);
                    rolled_over += own.len() - in_time;
                    let timed = own[..in_time].windows(2).map(|w| w[1] - w[0]);
                    best[driver] = best[driver].into_iter().chain(timed).min();
                    if places[driver] == 1 {
                        // From just past the line, the first lap is whole.
                        let first = own[..in_time].first().map(|at| at - start);
                        best[driver] = best[driver].into_iter().chain(first).min();
                    } else if own.first().is_some_and(|at| at - start < 1_500) {
                        carried_short += 1;
                    }
                    passes.extend(own.into_iter().map(|at| (at, seat.lane)));
                    stopped[driver] = end;
                }
                passes.sort_unstable();
                for (at, lane) in passes {
                    let pass = meeting.record(lane, t(at));
                    assert!(!matches!(pass, MeetingPass::Rejected(_)), "{pass:?}");
                }
                meeting.advance(t(start + 60_010));
                // Now and then the heat is thrown away and driven again.
                if dice.roll(4) == 0 {
                    meeting.discard_heat().unwrap();
                    continue;
                }
                fastest = best;
                let marks: Vec<Option<u32>> = (0..3)
                    .map(|lane| {
                        let seat = planned.iter().find(|seat| seat.lane == lane)?;
                        let driver = drivers.iter().position(|&d| d == seat.participant)?;
                        // Whole marks, as race control reads them; the car
                        // is put there on its next lane.
                        let place = &mut stopped[driver];
                        *place = place.div_euclid(PLACE) * PLACE;
                        Some((*place / PLACE).rem_euclid(MARKS) as u32)
                    })
                    .collect();
                places = stopped;
                if owing(&meeting, heat).is_empty() {
                    meeting.advance(t(start + 63_001));
                } else {
                    meeting.enter_metre_laps(&marks, t(start + 64_000)).unwrap();
                }
            }
            for standing in meeting.standings() {
                let driver = drivers.iter().position(|&d| d == standing.participant);
                let driver = driver.unwrap();
                let marks = standing.laps as i64 * MARKS + standing.metre_laps.unwrap() as i64;
                assert_eq!(marks * PLACE, places[driver], "seed {seed}, {standing:?}");
                assert_eq!(standing.best_lap, fastest[driver].map(ms), "seed {seed}");
            }
        }
        // The cases that matter came up.
        assert!(carried_short > 10, "{carried_short}");
        assert!(rolled_over > 10, "{rolled_over}");
    }

    #[test]
    fn a_car_stopped_past_the_line_drives_a_whole_lap_next() {
        let mut meeting = metre_meeting(ROTATION, vec![A, B]);
        // It rolls over the line a second after the end.
        drive_to_time_up(&mut meeting, &[(0, 30_000)]);
        assert_eq!(
            meeting.record(0, t(61_000)),
            MeetingPass::LapOffPace(ms(31_000))
        );
        meeting.advance(t(63_001));
        meeting.start_heat(t(100_000)).unwrap();
        assert_eq!(
            meeting.record(1, t(130_000)),
            MeetingPass::LapOffPace(ms(30_000))
        );
        meeting.advance(t(160_500));
        meeting
            .enter_metre_laps(&[None, Some(2)], t(161_000))
            .unwrap();
        assert_eq!(metre_laps(&meeting)[0], (A, 3, Some(2)));
    }

    #[test]
    fn a_disqualified_driver_goes_on_where_they_stopped_and_owes_the_metre_lap() {
        let mut meeting = metre_meeting(ROTATION, vec![A, B]);
        drive_to_time_up(&mut meeting, &[(0, 30_000), (1, 31_000)]);
        let id = meeting
            .penalize(0, 0, Penalty::Disqualified, t(61_000))
            .unwrap();
        meeting.advance(t(64_000));
        assert!(meeting.starts_within_lap(1, 1));
        drive_to_time_up(&mut meeting, &[(0, 30_000), (1, 31_000)]);
        meeting
            .penalize(1, 1, Penalty::Disqualified, t(61_000))
            .unwrap();
        assert_eq!(owing(&meeting, 1), [0, 1]);
        meeting
            .enter_metre_laps(&[Some(1), Some(50)], t(62_000))
            .unwrap();
        // Nothing of a heat disqualified in counts.
        assert_eq!(metre_laps(&meeting), [(B, 2, Some(1)), (A, 0, None)]);
        meeting.revoke_penalty(0, id).unwrap();
        assert_eq!(metre_laps(&meeting), [(B, 2, Some(1)), (A, 1, None)]);
    }

    #[test]
    fn metre_laps_decide_a_duel_on_the_same_laps() {
        let mut meeting = Meeting::new(
            track(2),
            metre_rules(MeetingFormat::Bracket),
            vec![0, 1],
            vec![A, B],
        )
        .unwrap();
        // A is the better seed and completes its laps first in both runs.
        drive_to_time_up(&mut meeting, &[(0, 20_000), (1, 21_000)]);
        meeting
            .enter_metre_laps(&[Some(2), Some(5)], t(61_000))
            .unwrap();
        drive_to_time_up(&mut meeting, &[(1, 20_000), (0, 21_000)]);
        meeting
            .enter_metre_laps(&[Some(5), Some(2)], t(61_000))
            .unwrap();
        assert!(meeting.is_over());
        assert_eq!(meeting.bracket().unwrap().duels[0].winner, Some(1));
    }

    #[test]
    fn a_heat_ended_while_its_metre_laps_are_entered_counts_without_them() {
        let mut meeting =
            Meeting::new(track(2), metre_rules(ROTATION), vec![0, 1], vec![A, B]).unwrap();
        meeting.start_heat(t(0)).unwrap();
        assert_eq!(
            meeting.enter_metre_laps(&[Some(1), Some(1)], t(1_000)),
            Err(MeetingControlError::NotTimeUp)
        );
        meeting.record(1, t(19_000));
        meeting.advance(t(60_500));
        meeting.end_heat(t(62_000)).unwrap();
        assert_eq!(meeting.state(), MeetingState::BetweenHeats);
        let standings = meeting.standings();
        assert_eq!(order(&standings), [B, A]);
        assert_eq!(standings[0].metre_laps, None);
    }

    #[test]
    fn rotation_adds_up_laps_and_finishing_times_across_heats() {
        let mut meeting =
            Meeting::new(track(2), rules(9, ROTATION), vec![0, 1], vec![A, B, C]).unwrap();
        // Heat 1: A on 0, B on 1. Heat 2: C on 0, A on 1. Heat 3: B on 0, C on 1.
        drive(
            &mut meeting,
            0,
            &[(0, &[4_000, 4_000]), (1, &[3_000, 3_000])],
        );
        meeting.end_heat(t(9_000)).unwrap();
        drive(&mut meeting, 0, &[(0, &[4_000]), (1, &[3_000, 3_000])]);
        meeting.end_heat(t(9_000)).unwrap();
        drive(
            &mut meeting,
            0,
            &[(0, &[2_000, 2_000]), (1, &[2_000, 2_000, 2_000])],
        );
        meeting.end_heat(t(9_000)).unwrap();
        assert!(meeting.is_over());
        assert_eq!(meeting.state(), MeetingState::Over);
        let standings = meeting.standings();
        // A: 4 laps, finishing times adding up to 14 s; B and C: 4 laps and
        // 10 s each, B before C only by seeding order.
        assert_eq!(order(&standings), [B, C, A]);
        assert_eq!(
            standings[0],
            MeetingStanding {
                participant: B,
                finalist: false,
                laps: 4,
                time: ms(10_000),
                best_lap: Some(ms(2_000)),
                heats: 2,
                spread: None,
                penalty: Duration::ZERO,
                place: None,
                untimed: false,
                metre_laps: None,
            }
        );
        assert_eq!(standings[2].time, ms(14_000));
    }

    #[test]
    fn the_standings_after_a_heat_add_up_the_heats_until_it() {
        let mut meeting =
            Meeting::new(track(2), rules(9, ROTATION), vec![0, 1], vec![A, B, C]).unwrap();
        drive(
            &mut meeting,
            0,
            &[(0, &[4_000, 4_000, 4_000]), (1, &[3_000, 3_000])],
        );
        meeting.end_heat(t(13_000)).unwrap();
        let after = meeting.standings_after(0);
        assert_eq!(order(&after), [A, B, C]);
        assert_eq!(
            after.iter().map(|s| (s.laps, s.heats)).collect::<Vec<_>>(),
            [(3, 1), (2, 1), (0, 0)]
        );
        drive(
            &mut meeting,
            0,
            &[(0, &[2_000, 2_000, 2_000]), (1, &[3_000])],
        );
        meeting.end_heat(t(9_000)).unwrap();
        // C on lane 0 drove 3 laps, A on lane 1 one more.
        let after = meeting.standings_after(1);
        assert_eq!(order(&after), [A, C, B]);
        assert_eq!(after[0].laps, 4);
        // The first heat's standings stay as they were.
        assert_eq!(order(&meeting.standings_after(0)), [A, B, C]);
        assert_eq!(meeting.standings_after(1), meeting.standings());
        assert!(meeting.standings_after(9).is_empty());
    }

    #[test]
    fn ties_go_to_who_completed_the_last_lap_first_not_to_the_lap_times() {
        // The first pass only starts timing, so the run-up to the line is in
        // the finishing time but not in any lap time.
        let mut track = track(2);
        track.first_pass = FirstPass::StartsTiming;
        let mut meeting = Meeting::new(track, rules(9, ROTATION), vec![0, 1], vec![A, B]).unwrap();
        meeting.start_heat(START).unwrap();
        // A: run-up 3 s, then two laps of 2 s: done at 7 s, lap times 4 s.
        for at in [3_000, 5_000, 7_000] {
            meeting.record(0, t(at));
        }
        // B: run-up 1 s, then two laps of 2.5 s: done at 6 s, lap times 5 s.
        for at in [1_000, 3_500, 6_000] {
            meeting.record(1, t(at));
        }
        meeting.end_heat(t(8_000)).unwrap();
        assert_eq!(
            meeting.heat_results(0).unwrap()[0].last_lap_completed,
            Some(ms(7_000))
        );
        let standings = meeting.standings();
        assert_eq!(order(&standings), [B, A]);
        assert_eq!(
            (standings[0].time, standings[1].time),
            (ms(6_000), ms(7_000))
        );
    }

    #[test]
    fn a_stopped_heat_clock_leaves_pauses_out_of_the_finishing_time() {
        let mut rules = rules(9, ROTATION);
        rules.race.pause.race_clock = RaceClockOnPause::Stops;
        let mut meeting = Meeting::new(track(2), rules, vec![0, 1], vec![A, B]).unwrap();
        meeting.start_heat(START).unwrap();
        meeting.pause(t(1_000)).unwrap();
        meeting.resume(t(3_000)).unwrap();
        meeting.record(0, t(6_000));
        assert_eq!(
            meeting.heat_results(0).unwrap()[0].last_lap_completed,
            Some(ms(4_000))
        );
    }

    #[test]
    fn a_running_heat_clock_keeps_pauses_in_the_finishing_time() {
        let mut meeting =
            Meeting::new(track(2), rules(9, ROTATION), vec![0, 1], vec![A, B]).unwrap();
        meeting.start_heat(START).unwrap();
        meeting.pause(t(1_000)).unwrap();
        meeting.resume(t(3_000)).unwrap();
        meeting.record(0, t(6_000));
        assert_eq!(
            meeting.heat_results(0).unwrap()[0].last_lap_completed,
            Some(ms(6_000))
        );
    }

    #[test]
    fn a_discarded_heat_is_driven_again_from_scratch() {
        let mut meeting =
            Meeting::new(track(2), rules(3, ROTATION), vec![0, 1], vec![A, B, C]).unwrap();
        meeting.start_heat(START).unwrap();
        meeting.record(0, t(4_000));
        assert_eq!(meeting.discard_heat(), Ok(()));
        assert_eq!(meeting.state(), MeetingState::BetweenHeats);
        assert_eq!(meeting.current_heat(), Some(0));
        assert_eq!(meeting.heat_results(0).unwrap()[0].laps, 0);
        assert_eq!(meeting.discard_heat(), Err(MeetingControlError::NoHeat));
        meeting.start_heat(t(10_000)).unwrap();
        assert_eq!(meeting.record(0, t(14_000)), MeetingPass::Lap(ms(4_000)));
    }

    #[test]
    fn heats_can_be_paused_and_resumed() {
        let mut meeting =
            Meeting::new(track(2), rules(3, ROTATION), vec![0, 1], vec![A, B, C]).unwrap();
        meeting.start_heat(START).unwrap();
        assert_eq!(meeting.pause(t(1_000)), Ok(()));
        assert_eq!(meeting.state(), MeetingState::Paused);
        assert_eq!(
            meeting.record(0, t(4_000)),
            MeetingPass::Rejected(MeetingRejection::Paused)
        );
        assert_eq!(meeting.resume(t(1_000)), Ok(()));
        assert_eq!(
            meeting.resume(t(1_000)),
            Err(MeetingControlError::NotPaused)
        );
        assert_eq!(meeting.heat_elapsed(t(2_500)), ms(2_500));
        assert_eq!(meeting.record(0, t(4_000)), MeetingPass::Lap(ms(4_000)));
    }

    #[test]
    fn heat_standings_show_track_lanes_and_drivers() {
        let mut meeting =
            Meeting::new(track(4), rules(3, ROTATION), vec![3, 1], vec![A, B, C]).unwrap();
        assert!(meeting.heat_standings().is_empty());
        meeting.start_heat(START).unwrap();
        meeting.record(1, t(4_000));
        let standings = meeting.heat_standings();
        assert_eq!(standings[0].participant, B);
        assert_eq!(standings[0].standing.lane, 1);
        assert_eq!(standings[1].participant, A);
        assert_eq!(standings[1].standing.lane, 3);
        assert_eq!(meeting.heat_race().unwrap().standings().len(), 2);
    }

    #[test]
    fn the_best_of_the_heats_drive_the_final() {
        let mut meeting = Meeting::new(
            track(2),
            rules(9, heats_and_final(None)),
            vec![0, 1],
            vec![A, B, C, D, E],
        )
        .unwrap();
        let plan: Vec<_> = meeting.heats().iter().map(seats).collect();
        assert_eq!(
            plan,
            [vec![(0, A), (1, B)], vec![(0, C), (1, D)], vec![(0, E)],]
        );
        drive(&mut meeting, 0, &[(0, &[3_000; 3]), (1, &[3_000; 2])]);
        meeting.end_heat(t(10_000)).unwrap();
        drive(&mut meeting, 0, &[(0, &[2_500; 3]), (1, &[3_000])]);
        meeting.end_heat(t(10_000)).unwrap();
        assert_eq!(meeting.round_standings(Round::Final), []);
        drive(&mut meeting, 0, &[(0, &[2_000; 4])]);
        meeting.end_heat(t(10_000)).unwrap();
        // Heats: E 4 laps, C 3 laps in 7.5 s, A 3 laps in 9 s, B 2, D 1.
        assert_eq!(
            order(&meeting.round_standings(Round::Heats)),
            [E, C, A, B, D]
        );
        assert!(!meeting.is_over());
        assert_eq!(meeting.heats().len(), 4);
        let last = &meeting.heats()[3];
        assert_eq!(last.round, Round::Final);
        assert_eq!(seats(last), [(0, E), (1, C)]);
        let standings = meeting.standings();
        assert_eq!(order(&standings), [E, C, A, B, D]);
        assert!(standings[0].finalist && standings[1].finalist && !standings[2].finalist);
        assert_eq!(standings[0].laps, 0, "finalists count the final only");

        drive(&mut meeting, 0, &[(0, &[3_000; 2]), (1, &[2_800; 3])]);
        meeting.end_heat(t(9_000)).unwrap();
        assert!(meeting.is_over());
        assert_eq!(order(&meeting.standings()), [C, E, A, B, D]);
        assert_eq!(order(&meeting.round_standings(Round::Final)), [C, E]);
    }

    #[test]
    fn the_final_holds_at_most_one_driver_per_lane() {
        let mut meeting = Meeting::new(
            track(2),
            rules(1, heats_and_final(Some(5))),
            vec![0, 1],
            vec![A, B, C],
        )
        .unwrap();
        drive(&mut meeting, 0, &[(0, &[3_000]), (1, &[3_000])]);
        drive(&mut meeting, 0, &[(0, &[2_000])]);
        assert_eq!(seats(&meeting.heats()[2]), [(0, C), (1, A)]);
    }

    #[test]
    fn a_smaller_final_and_a_rotated_final() {
        let format = MeetingFormat::HeatsAndFinal {
            seeding: GroupSeeding::Consecutive,
            heat_rotation: None,
            finalists: Some(2),
            final_rotation: Some(LaneRotation::Sequential),
        };
        let mut meeting =
            Meeting::new(track(3), rules(1, format), vec![0, 1, 2], vec![A, B, C, D]).unwrap();
        drive(&mut meeting, 0, &[(0, &[3_000]), (1, &[2_000])]);
        drive(&mut meeting, 0, &[(0, &[4_000]), (1, &[2_500])]);
        let finals: Vec<_> = meeting.heats()[2..].iter().map(seats).collect();
        assert_eq!(
            finals,
            [
                vec![(0, B), (1, D)],
                vec![(1, B), (2, D)],
                vec![(0, D), (2, B)],
            ]
        );
    }

    #[test]
    fn ending_the_meeting_keeps_the_heat_under_way() {
        let mut meeting =
            Meeting::new(track(2), rules(9, ROTATION), vec![0, 1], vec![A, B, C]).unwrap();
        meeting.start_heat(START).unwrap();
        meeting.record(1, t(3_000));
        assert_eq!(meeting.end(t(5_000)), Ok(()));
        assert!(meeting.is_over());
        assert_eq!(meeting.current_heat(), None);
        assert_eq!(meeting.start_heat(t(6_000)), Err(MeetingControlError::Over));
        assert_eq!(meeting.end(t(6_000)), Err(MeetingControlError::Over));
        assert_eq!(
            meeting.record(0, t(6_000)),
            MeetingPass::Rejected(MeetingRejection::Over)
        );
        let standings = meeting.standings();
        assert_eq!(order(&standings), [B, A, C]);
        assert_eq!((standings[0].heats, standings[2].heats), (1, 0));
    }

    #[test]
    fn the_plan_tells_which_heats_have_been_driven() {
        let mut meeting =
            Meeting::new(track(2), rules(1, ROTATION), vec![0, 1], vec![A, B, C]).unwrap();
        assert!(!meeting.heat_driven(0));
        drive(&mut meeting, 0, &[(0, &[3_000]), (1, &[3_000])]);
        assert!(meeting.heat_driven(0));
        meeting.start_heat(t(10_000)).unwrap();
        meeting.discard_heat().unwrap();
        assert!(!meeting.heat_driven(1));
        meeting.start_heat(t(20_000)).unwrap();
        meeting.end(t(21_000)).unwrap();
        // Ended with the meeting: driven; never started: not driven.
        assert!(meeting.heat_driven(1));
        assert!(!meeting.heat_driven(2));
        assert!(!meeting.heat_driven(9));
    }

    #[test]
    fn setup_is_checked() {
        let new = |lanes: Vec<usize>, drivers: Vec<ParticipantId>, format| {
            Meeting::new(track(2), rules(3, format), lanes, drivers).map(|_| ())
        };
        assert_eq!(
            new(vec![], vec![A], ROTATION),
            Err(MeetingSetupError::NoLanes)
        );
        assert_eq!(
            new(vec![0, 2], vec![A], ROTATION),
            Err(MeetingSetupError::UnknownLane(2))
        );
        assert_eq!(
            new(vec![1, 1], vec![A], ROTATION),
            Err(MeetingSetupError::DuplicateLane(1))
        );
        assert_eq!(
            new(vec![0, 1], vec![A, B, A], ROTATION),
            Err(MeetingSetupError::DuplicateParticipant(A))
        );
        assert_eq!(
            new(vec![0, 1], vec![A, B, C], heats_and_final(Some(0))),
            Err(MeetingSetupError::NoFinalists)
        );
    }

    #[test]
    fn a_meeting_without_drivers_is_over_at_once() {
        let meeting = Meeting::new(track(2), rules(3, ROTATION), vec![0, 1], vec![]).unwrap();
        assert!(meeting.is_over());
        assert!(meeting.standings().is_empty());
    }

    #[test]
    fn a_heat_refuels_at_the_refuel_points_of_its_track_lanes() {
        let mut track = track(3);
        track.lanes[2].refuel_point = crate::race::RefuelPoint::Apart;
        let mut rules = rules(9, ROTATION);
        rules.race.fuel = Some(crate::fuel::FuelRules {
            consumption_per_lap: 40.0,
            low_level: 20.0,
            reminders: vec![20],
            refuelling: crate::fuel::Refuelling::Rate { per_second: 10.0 },
            delay: ms(0),
            empty_tank: crate::fuel::EmptyTank::LapsDoNotCount,
            carry_between_heats: true,
        });
        // Driven on track lanes 1 and 2 (counting from 0).
        let mut meeting = Meeting::new(track, rules, vec![1, 2], vec![A, B]).unwrap();
        meeting.start_heat(t(0)).unwrap();
        meeting.record(2, t(4_000)); // 60 left
        meeting.leave(2, t(4_010));
        meeting.enter_refuel_point(2, t(5_000));
        assert!(meeting.at_refuel_point(2));
        assert!(!meeting.at_refuel_point(1));
        assert_eq!(meeting.fuel(2, t(7_000)).unwrap().level, 80.0);
        meeting.leave_refuel_point(2, t(7_000));
        assert!(!meeting.at_refuel_point(2));
        assert_eq!(meeting.fuel(2, t(9_000)).unwrap().level, 80.0);
        meeting.bar_refuel(2, t(9_000));
        meeting.enter_refuel_point(2, t(10_000));
        assert_eq!(meeting.fuel(2, t(12_000)).unwrap().level, 80.0);
    }

    // Fuel taken from one heat to the next.

    /// Rules with fuel: 10 % a lap, refuelling at once by 10 % a second.
    fn fuel_rules(laps: usize, format: MeetingFormat) -> MeetingRules {
        let mut rules = rules(laps, format);
        rules.race.fuel = Some(crate::fuel::FuelRules {
            consumption_per_lap: 10.0,
            refuelling: crate::fuel::Refuelling::Rate { per_second: 10.0 },
            delay: ms(0),
            ..Default::default()
        });
        rules
    }

    /// Completes `laps` laps of 4 s on each lane of the heat under way,
    /// which began at `start`, without stopping.
    fn lap(meeting: &mut Meeting, start: u64, lanes: &[(usize, u64)]) {
        for &(lane, laps) in lanes {
            for number in 1..=laps {
                let at = start + number * 4_000;
                meeting.record(lane, t(at));
                meeting.leave(lane, t(at));
            }
        }
    }

    /// The level each seat of heat `heat` begins with.
    fn levels(meeting: &Meeting, heat: usize) -> Vec<(ParticipantId, f64)> {
        let seats = &meeting.heats()[heat].seats;
        seats
            .iter()
            .map(|seat| {
                let gauge = meeting.fuel_at_start(heat, seat.lane).unwrap();
                (seat.participant, gauge.level)
            })
            .collect()
    }

    #[test]
    fn drivers_take_their_fuel_to_their_next_heat() {
        // Three drivers on two lanes: everyone sits out one of three heats.
        let mut meeting =
            Meeting::new(track(2), fuel_rules(9, ROTATION), vec![0, 1], vec![A, B, C]).unwrap();
        let mut left: std::collections::HashMap<ParticipantId, f64> =
            [(A, 100.0), (B, 100.0), (C, 100.0)].into();
        let mut start = 0;
        while let Some(heat) = meeting.current_heat() {
            let expected: Vec<_> = meeting.heats()[heat]
                .seats
                .iter()
                .map(|seat| (seat.participant, left[&seat.participant]))
                .collect();
            assert_eq!(levels(&meeting, heat), expected);
            meeting.start_heat(t(start)).unwrap();
            for (seat, (_, level)) in meeting.heats()[heat].seats.iter().zip(&expected) {
                assert_eq!(meeting.fuel(seat.lane, t(start)).unwrap().level, *level);
            }
            let laps = [2, 3];
            let seats = meeting.heats()[heat].seats.clone();
            for (seat, laps) in seats.iter().zip(laps) {
                lap(&mut meeting, start, &[(seat.lane, laps)]);
                *left.get_mut(&seat.participant).unwrap() -= laps as f64 * 10.0;
            }
            meeting.end_heat(t(start + 20_000)).unwrap();
            start += 60_000;
        }
        assert_eq!(meeting.heats().len(), 3);
        // Everyone drove two heats, on both lanes.
        assert!(left.values().all(|level| *level < 81.0));
    }

    #[test]
    fn without_the_setting_every_heat_starts_full() {
        let mut rules = fuel_rules(9, ROTATION);
        rules.race.fuel.as_mut().unwrap().carry_between_heats = false;
        let mut meeting = Meeting::new(track(2), rules, vec![0, 1], vec![A, B]).unwrap();
        meeting.start_heat(t(0)).unwrap();
        lap(&mut meeting, 0, &[(0, 3), (1, 2)]);
        meeting.end_heat(t(20_000)).unwrap();
        assert!(levels(&meeting, 1).iter().all(|(_, level)| *level == 100.0));
        meeting.start_heat(t(60_000)).unwrap();
        assert_eq!(meeting.fuel(0, t(60_000)).unwrap().level, 100.0);
    }

    #[test]
    fn nobody_refuels_after_the_finish_or_between_heats() {
        let mut meeting =
            Meeting::new(track(2), fuel_rules(2, ROTATION), vec![0, 1], vec![A, B]).unwrap();
        meeting.start_heat(t(0)).unwrap();
        lap(&mut meeting, 0, &[(0, 1)]);
        meeting.record(0, t(8_000)); // at the finish, and stays there
        lap(&mut meeting, 0, &[(1, 1)]);
        meeting.record(1, t(20_000));
        assert_eq!(meeting.state(), MeetingState::BetweenHeats);
        meeting.leave(0, t(30_000));
        assert!(levels(&meeting, 1).iter().all(|(_, level)| *level == 80.0));
    }

    #[test]
    fn a_heat_driven_again_begins_with_the_same_fuel() {
        let mut meeting =
            Meeting::new(track(2), fuel_rules(9, ROTATION), vec![0, 1], vec![A, B]).unwrap();
        meeting.start_heat(t(0)).unwrap();
        lap(&mut meeting, 0, &[(0, 3), (1, 2)]);
        meeting.end_heat(t(20_000)).unwrap();
        let before = levels(&meeting, 1);
        meeting.start_heat(t(60_000)).unwrap();
        lap(&mut meeting, 60_000, &[(0, 4), (1, 4)]);
        meeting.discard_heat().unwrap();
        assert_eq!(levels(&meeting, 1), before);
        meeting.start_heat(t(120_000)).unwrap();
        for (seat, (_, level)) in meeting.heats()[1].seats.iter().zip(&before) {
            assert_eq!(meeting.fuel(seat.lane, t(120_000)).unwrap().level, *level);
        }
    }

    #[test]
    fn penalties_and_corrections_change_no_tank() {
        let mut meeting =
            Meeting::new(track(2), fuel_rules(9, ROTATION), vec![0, 1], vec![A, B]).unwrap();
        meeting.start_heat(t(0)).unwrap();
        lap(&mut meeting, 0, &[(0, 3), (1, 2)]);
        meeting.end_heat(t(20_000)).unwrap();
        let before = levels(&meeting, 1);
        meeting
            .penalize(0, 0, Penalty::Disqualified, t(21_000))
            .unwrap();
        meeting
            .correct(0, 1, Correction::AdjustLaps(2), t(22_000))
            .unwrap();
        assert_eq!(levels(&meeting, 1), before);
    }

    #[test]
    fn every_heat_of_the_final_starts_full() {
        let format = MeetingFormat::HeatsAndFinal {
            seeding: GroupSeeding::Consecutive,
            heat_rotation: None,
            finalists: None,
            final_rotation: Some(LaneRotation::Sequential),
        };
        let mut meeting =
            Meeting::new(track(2), fuel_rules(9, format), vec![0, 1], vec![A, B]).unwrap();
        let mut finals = 0;
        let mut start = 0;
        while let Some(heat) = meeting.current_heat() {
            assert!(
                levels(&meeting, heat)
                    .iter()
                    .all(|(_, level)| *level == 100.0)
            );
            finals += usize::from(meeting.heats()[heat].round == Round::Final);
            meeting.start_heat(t(start)).unwrap();
            lap(&mut meeting, start, &[(0, 3), (1, 2)]);
            meeting.end_heat(t(start + 20_000)).unwrap();
            start += 60_000;
        }
        assert_eq!(finals, 2);
    }

    /// Rules with tires: 10 % a lap, and rain race control calls.
    fn tire_rules(laps: usize, carry: bool) -> MeetingRules {
        let mut rules = rules(laps, ROTATION);
        rules.race.tires = Some(crate::tires::TireRules {
            wear_per_lap: 10.0,
            carry_between_heats: carry,
            ..Default::default()
        });
        rules.race.rain = Some(crate::weather::RainRules {
            random: None,
            grid: None,
            warning: ms(0),
            seed: 3,
        });
        rules
    }

    #[test]
    fn without_wear_heats_change_only_the_wrong_tires_and_start_on_slicks() {
        let mut rules = tire_rules(9, true);
        rules.race.tires = Some(crate::tires::TireRules::without_wear(ms(5_000), ms(1_000)));
        let mut meeting = Meeting::new(track(2), rules, vec![0, 1], vec![A, B]).unwrap();
        meeting.start_heat(t(0)).unwrap();
        // Both stop: lane 0 leaves before the rain, lane 1 stays for it.
        meeting.record(0, t(2_000));
        meeting.record(1, t(2_000));
        meeting.leave(0, t(9_000));
        meeting.call_weather(true, t(10_000)).unwrap();
        meeting.advance(t(12_000));
        let changing = |lane| meeting.tires(lane, t(12_000)).unwrap().changing;
        assert_eq!((changing(0), changing(1)), (None, Some(ms(2_000))));
        meeting.leave(1, t(20_000));
        let race = meeting.heat_race().unwrap();
        assert!(race.tire_changes(0).is_empty());
        assert_eq!(race.tire_changes(1)[0].at, t(15_000));
        meeting.end_heat(t(30_000)).unwrap();
        // The next heat starts dry on slicks, so a stop there changes none.
        let heat = meeting.current_heat().unwrap();
        for lane in [0, 1] {
            let gauge = meeting.tires_at_start(heat, lane).unwrap();
            assert_eq!(
                (gauge.level, gauge.tire_type, gauge.changing),
                (100.0, crate::TireType::Slick, None)
            );
        }
        meeting.start_heat(t(60_000)).unwrap();
        meeting.record(0, t(62_000));
        meeting.advance(t(80_000));
        let race = meeting.heat_race().unwrap();
        assert!(race.tire_changes(0).is_empty());
    }

    #[test]
    fn drivers_take_their_tires_to_their_next_heat_as_slicks_on_a_dry_track() {
        let mut meeting =
            Meeting::new(track(2), tire_rules(9, true), vec![0, 1], vec![A, B]).unwrap();
        meeting.start_heat(t(0)).unwrap();
        meeting.call_weather(true, t(1_000)).unwrap();
        // Lane 0 changes to rain tires at once, then drives 3 laps.
        meeting.record(0, t(2_000));
        meeting.advance(t(7_000));
        meeting.leave(0, t(7_000));
        let rain = meeting.tires(0, t(7_000)).unwrap();
        assert_eq!((rain.level, rain.tire_type), (100.0, crate::TireType::Rain));
        lap(&mut meeting, 7_000, &[(0, 3), (1, 2)]);
        meeting.end_heat(t(30_000)).unwrap();
        let heat = meeting.current_heat().unwrap();
        let start: Vec<_> = meeting.heats()[heat]
            .seats
            .iter()
            .map(|seat| {
                let gauge = meeting.tires_at_start(heat, seat.lane).unwrap();
                (seat.participant, gauge.level, gauge.tire_type)
            })
            .collect();
        assert!(
            start.contains(&(A, 70.0, crate::TireType::Slick)),
            "{start:?}"
        );
        meeting.start_heat(t(60_000)).unwrap();
        assert!(!meeting.heat_race().unwrap().wet());
        let levels: Vec<_> = meeting.heats()[heat]
            .seats
            .iter()
            .map(|seat| meeting.tires(seat.lane, t(60_000)).unwrap().level)
            .collect();
        assert!(
            levels.contains(&70.0) && levels.contains(&80.0),
            "{levels:?}"
        );
    }

    #[test]
    fn without_the_setting_every_heat_starts_on_new_tires() {
        let mut meeting =
            Meeting::new(track(2), tire_rules(9, false), vec![0, 1], vec![A, B]).unwrap();
        meeting.start_heat(t(0)).unwrap();
        lap(&mut meeting, 0, &[(0, 3), (1, 2)]);
        meeting.end_heat(t(20_000)).unwrap();
        meeting.start_heat(t(60_000)).unwrap();
        assert_eq!(meeting.tires(0, t(60_000)).unwrap().level, 100.0);
        assert_eq!(meeting.tires(1, t(60_000)).unwrap().level, 100.0);
    }

    #[test]
    fn only_the_final_knocks_out_and_it_places_the_finalists() {
        use crate::knockout::{KnockoutInterval, KnockoutRules};
        let mut rules = rules(9, heats_and_final(None));
        rules.race.knockout = Some(KnockoutRules::new(KnockoutInterval::Laps(1)));
        let mut meeting = Meeting::new(track(3), rules, vec![0, 1, 2], vec![A, B, C, D]).unwrap();
        // Heats knock nobody out: every lap counts.
        drive_each(&mut meeting, 0, &[(A, &[3_000; 3]), (B, &[3_000; 2])]);
        meeting.end_heat(t(10_000)).unwrap();
        drive_each(&mut meeting, 0, &[(C, &[3_000]), (D, &[2_000; 4])]);
        meeting.end_heat(t(10_000)).unwrap();
        let last = &meeting.heats()[2];
        assert_eq!(seats(last), [(0, D), (1, A), (2, B)]);

        meeting.start_heat(t(0)).unwrap();
        meeting.record(1, t(3_000));
        // B is out at the end of the first section.
        assert_eq!(
            meeting.record(2, t(3_100)),
            MeetingPass::Rejected(MeetingRejection::KnockedOut)
        );
        meeting.record(0, t(3_100));
        meeting.record(0, t(6_000));
        assert!(meeting.is_over());
        assert_eq!(order(&meeting.round_standings(Round::Final)), [D, A, B]);
        // Laps taken off later do not change who went out first.
        meeting.penalize(2, 0, Penalty::Laps(2), t(7_000)).unwrap();
        assert_eq!(order(&meeting.standings()), [D, A, B, C]);
    }

    /// A meeting of two in its knock-out final with a section every 60 s:
    /// the knock-out at 60 s leaves one and ends it. B leads, and the final
    /// was last worked out just before the knock-out fell due.
    fn meeting_before_the_last_knock_out_of_its_final() -> Meeting {
        use crate::knockout::{KnockoutInterval, KnockoutRules};
        let mut rules = rules(9, heats_and_final(None));
        rules.race.knockout = Some(KnockoutRules::new(KnockoutInterval::Time(ms(60_000))));
        let mut meeting = Meeting::new(track(2), rules, vec![0, 1], vec![A, B]).unwrap();
        drive_each(&mut meeting, 0, &[(A, &[3_000; 2]), (B, &[3_000; 3])]);
        meeting.end_heat(t(10_000)).unwrap();
        assert_eq!(meeting.heats()[1].round, Round::Final);
        let lane_of_b = meeting.heats()[1]
            .seats
            .iter()
            .find(|seat| seat.participant == B)
            .unwrap()
            .lane;
        meeting.start_heat(t(0)).unwrap();
        meeting.record(lane_of_b, t(3_000));
        meeting.advance(t(59_900));
        assert_eq!(meeting.state(), MeetingState::Running);
        meeting
    }

    #[test]
    fn ending_a_final_after_its_last_knock_out_fell_due_hands_over_its_result() {
        let mut meeting = meeting_before_the_last_knock_out_of_its_final();
        assert_eq!(meeting.end_heat(t(60_500)), Ok(()));
        assert!(meeting.is_over());
        assert_eq!(order(&meeting.round_standings(Round::Final)), [B, A]);

        let mut meeting = meeting_before_the_last_knock_out_of_its_final();
        assert_eq!(meeting.end(t(60_500)), Ok(()));
        assert!(meeting.is_over());
        assert_eq!(order(&meeting.round_standings(Round::Final)), [B, A]);
    }

    #[test]
    fn a_pause_after_the_last_knock_out_of_a_final_fell_due_is_taken() {
        let mut meeting = meeting_before_the_last_knock_out_of_its_final();
        assert_eq!(meeting.pause(t(60_500)), Ok(()));
        // The next tick hands the final over.
        meeting.advance(t(61_000));
        assert!(meeting.is_over());
    }

    // Tournament brackets.

    const F: ParticipantId = ParticipantId(60);

    /// Drives the next heat: each participant completes `laps` laps of
    /// `lap` ms, then race control ends it.
    fn duel_run(meeting: &mut Meeting, laps: &[(ParticipantId, usize, u64)]) {
        let start = 1_000_000 * meeting.current_heat().unwrap() as u64;
        drive_each(
            meeting,
            start,
            &laps
                .iter()
                .map(|&(p, count, lap)| (p, vec![lap; count]))
                .collect::<Vec<_>>()
                .iter()
                .map(|(p, laps)| (*p, laps.as_slice()))
                .collect::<Vec<_>>(),
        );
        meeting.end_heat(t(start + 500_000)).unwrap();
    }

    fn bracket(lanes: usize, participants: &[ParticipantId]) -> Meeting {
        let lanes_used = (0..lanes).collect();
        Meeting::new(
            track(lanes),
            rules(99, MeetingFormat::Bracket),
            lanes_used,
            participants.to_vec(),
        )
        .unwrap()
    }

    fn places(meeting: &Meeting) -> Vec<(ParticipantId, usize, usize)> {
        meeting
            .standings()
            .iter()
            .map(|s| {
                let place = s.place.unwrap();
                (s.participant, place.from, place.to)
            })
            .collect()
    }

    #[test]
    fn a_bracket_drives_each_duel_twice_with_the_lanes_swapped() {
        let meeting = bracket(2, &[A, B, C, D]);
        let plan: Vec<_> = meeting.heats().iter().map(seats).collect();
        assert_eq!(
            plan,
            [
                vec![(0, A), (1, D)],
                vec![(0, D), (1, A)],
                vec![(0, B), (1, C)],
                vec![(0, C), (1, B)],
            ]
        );
        assert!(meeting.heats().iter().all(|h| h.round == Round::Bracket));
        let view = meeting.bracket().unwrap();
        assert_eq!(view.rounds, 2);
        assert_eq!(view.duels.len(), 4);
        assert_eq!(view.duels[0].runs, Some([0, 1]));
        assert_eq!(view.duels[2].sides, [DuelSide::Open, DuelSide::Open]);
    }

    #[test]
    fn duels_on_more_lanes_run_side_by_side_and_an_odd_lane_stays_unused() {
        let meeting = bracket(5, &[A, B, C, D]);
        let plan: Vec<_> = meeting.heats().iter().map(seats).collect();
        assert_eq!(
            plan,
            [
                vec![(0, A), (1, D), (2, B), (3, C)],
                vec![(0, D), (1, A), (2, C), (3, B)],
            ]
        );
    }

    #[test]
    fn the_laps_of_both_runs_decide_and_the_winners_drive_the_final() {
        let mut meeting = bracket(2, &[A, B, C, D]);
        // D beats A over both runs (3 + 3 against 4 + 1).
        duel_run(&mut meeting, &[(A, 4, 3_000), (D, 3, 3_000)]);
        duel_run(&mut meeting, &[(D, 3, 3_000), (A, 1, 3_000)]);
        duel_run(&mut meeting, &[(B, 3, 3_000), (C, 2, 3_000)]);
        duel_run(&mut meeting, &[(C, 2, 3_000), (B, 2, 3_000)]);
        // Third place first, then the final; each twice.
        let plan: Vec<_> = meeting.heats()[4..].iter().map(seats).collect();
        assert_eq!(
            plan,
            [
                vec![(0, A), (1, C)],
                vec![(0, C), (1, A)],
                vec![(0, D), (1, B)],
                vec![(0, B), (1, D)],
            ]
        );
        let view = meeting.bracket().unwrap();
        assert_eq!(view.duels[0].winner, Some(1));
        let DuelSide::Entrant(d) = view.duels[0].sides[1] else {
            panic!("D")
        };
        assert_eq!((d.participant, d.seed, d.laps), (D, 3, 6));
        duel_run(&mut meeting, &[(A, 3, 3_000), (C, 3, 3_000)]);
        duel_run(&mut meeting, &[(C, 3, 3_000), (A, 3, 3_100)]);
        duel_run(&mut meeting, &[(D, 3, 3_000), (B, 3, 3_000)]);
        assert!(!meeting.is_over());
        duel_run(&mut meeting, &[(B, 3, 3_000), (D, 4, 3_000)]);
        assert!(meeting.is_over());
        // Equal laps: C completed them sooner over both runs.
        assert_eq!(
            places(&meeting),
            [(D, 1, 1), (B, 2, 2), (C, 3, 3), (A, 4, 4)]
        );
    }

    #[test]
    fn a_disqualified_driver_loses_the_duel() {
        let mut meeting = bracket(2, &[A, B]);
        duel_run(&mut meeting, &[(A, 5, 3_000), (B, 3, 3_000)]);
        meeting
            .penalize(0, 0, Penalty::Disqualified, t(600_000))
            .unwrap();
        duel_run(&mut meeting, &[(B, 3, 3_000), (A, 5, 3_000)]);
        assert!(meeting.is_over());
        assert_eq!(places(&meeting), [(B, 1, 1), (A, 2, 2)]);
    }

    #[test]
    fn a_full_tie_goes_to_the_better_seed() {
        let mut meeting = bracket(2, &[A, B]);
        duel_run(&mut meeting, &[(A, 3, 3_000), (B, 3, 3_000)]);
        duel_run(&mut meeting, &[(B, 3, 3_000), (A, 3, 3_000)]);
        assert_eq!(places(&meeting), [(A, 1, 1), (B, 2, 2)]);
    }

    #[test]
    fn byes_go_to_the_best_and_those_out_early_share_their_places() {
        let mut meeting = bracket(2, &[A, B, C, D, E, F]);
        // First round: A and B have byes; D v E and C v F are driven.
        let plan: Vec<_> = meeting.heats().iter().step_by(2).map(seats).collect();
        assert_eq!(plan, [vec![(0, D), (1, E)], vec![(0, C), (1, F)]]);
        for _ in 0..2 {
            duel_run(&mut meeting, &[(D, 3, 3_000), (E, 2, 3_000)]);
        }
        for _ in 0..2 {
            duel_run(&mut meeting, &[(C, 3, 3_000), (F, 2, 3_000)]);
        }
        // Semi-finals: A v D and B v C.
        let plan: Vec<_> = meeting.heats()[4..].iter().step_by(2).map(seats).collect();
        assert_eq!(plan, [vec![(0, A), (1, D)], vec![(0, B), (1, C)]]);
        let standings = places(&meeting);
        assert_eq!(&standings[4..], [(E, 5, 6), (F, 5, 6)]);
        assert_eq!(standings[0], (A, 1, 4));
    }

    #[test]
    fn ending_a_bracket_early_shares_the_places_of_those_still_in() {
        let mut meeting = bracket(2, &[A, B, C]);
        // A has a bye; B v C.
        duel_run(&mut meeting, &[(B, 3, 3_000), (C, 4, 3_000)]);
        duel_run(&mut meeting, &[(C, 3, 3_000), (B, 3, 3_000)]);
        meeting.end(t(9_000_000)).unwrap();
        assert_eq!(places(&meeting), [(A, 1, 2), (C, 1, 2), (B, 3, 3)]);
    }

    #[test]
    fn three_drivers_have_no_match_for_third_place() {
        let mut meeting = bracket(2, &[A, B, C]);
        duel_run(&mut meeting, &[(B, 3, 3_000), (C, 4, 3_000)]);
        duel_run(&mut meeting, &[(C, 3, 3_000), (B, 3, 3_000)]);
        // Only the final is left: A v C.
        assert_eq!(meeting.heats().len(), 4);
        duel_run(&mut meeting, &[(A, 3, 3_000), (C, 4, 3_000)]);
        duel_run(&mut meeting, &[(C, 3, 3_000), (A, 3, 3_000)]);
        assert!(meeting.is_over());
        assert_eq!(places(&meeting), [(C, 1, 1), (A, 2, 2), (B, 3, 3)]);
    }

    #[test]
    fn a_penalty_after_the_next_round_is_planned_changes_no_pairing() {
        let mut meeting = bracket(2, &[A, B, C, D]);
        duel_run(&mut meeting, &[(A, 4, 3_000), (D, 3, 3_000)]);
        duel_run(&mut meeting, &[(D, 3, 3_000), (A, 3, 3_000)]);
        duel_run(&mut meeting, &[(B, 3, 3_000), (C, 2, 3_000)]);
        duel_run(&mut meeting, &[(C, 2, 3_000), (B, 2, 3_000)]);
        meeting
            .penalize(0, 0, Penalty::Disqualified, t(9_000_000))
            .unwrap();
        let view = meeting.bracket().unwrap();
        assert_eq!(view.duels[0].winner, Some(0));
        assert_eq!(seats(&meeting.heats()[6]), [(0, A), (1, B)]);
    }

    #[test]
    fn fuel_is_taken_only_within_a_duel() {
        let mut rules = fuel_rules(99, MeetingFormat::Bracket);
        rules.race.fuel.as_mut().unwrap().carry_between_heats = true;
        let mut meeting = Meeting::new(track(2), rules, vec![0, 1], vec![A, B, C, D]).unwrap();
        meeting.start_heat(t(0)).unwrap();
        lap(&mut meeting, 0, &[(0, 3), (1, 2)]);
        meeting.end_heat(t(20_000)).unwrap();
        // The second run: A on lane 1 with 70, D on lane 0 with 80.
        assert_eq!(levels(&meeting, 1), [(D, 80.0), (A, 70.0)]);
        meeting.start_heat(t(60_000)).unwrap();
        lap(&mut meeting, 60_000, &[(0, 1), (1, 1)]);
        meeting.end_heat(t(80_000)).unwrap();
        // The next duel begins full.
        assert_eq!(levels(&meeting, 2), [(B, 100.0), (C, 100.0)]);
        for heat in 2..4 {
            meeting.start_heat(t(100_000 * heat)).unwrap();
            lap(&mut meeting, 100_000 * heat, &[(0, 2), (1, 1)]);
            meeting.end_heat(t(100_000 * heat + 20_000)).unwrap();
        }
        // So does each duel of the next round.
        assert!(levels(&meeting, 4).iter().all(|(_, level)| *level == 100.0));
        assert!(levels(&meeting, 6).iter().all(|(_, level)| *level == 100.0));
    }

    #[test]
    fn a_bracket_needs_two_lanes_and_two_drivers() {
        let one_lane = Meeting::new(
            track(1),
            rules(5, MeetingFormat::Bracket),
            vec![0],
            vec![A, B],
        );
        assert_eq!(one_lane.unwrap_err(), MeetingSetupError::TooFewLanes);
        let one_driver = Meeting::new(
            track(2),
            rules(5, MeetingFormat::Bracket),
            vec![0, 1],
            vec![A],
        );
        assert_eq!(one_driver.unwrap_err(), MeetingSetupError::TooFewEntrants);
    }

    #[test]
    fn a_bracket_has_no_standings_after_a_run() {
        let mut meeting = bracket(2, &[A, B]);
        duel_run(&mut meeting, &[(A, 3, 3_000), (B, 2, 3_000)]);
        assert!(meeting.standings_after(0).is_empty());
    }
}
