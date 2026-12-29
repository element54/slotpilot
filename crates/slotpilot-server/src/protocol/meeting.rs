//! Races with more drivers than lanes: heats, seats, tournament brackets
//! and their standings.

use super::*;

/// A race with more drivers than lanes, driven in heats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Meeting)]
pub struct MeetingDto {
    pub format: MeetingFormatFile,
    pub order: StartOrder,
    /// Whether a qualifying result exists to take the start order from.
    pub qualifying_result: bool,
    /// Who drives: in setup in start order, during the race in the order
    /// it was started with.
    pub entrants: Vec<EntrantDto>,
    /// The heats planned so far, in driving order; in setup, the plan for
    /// the current start order. The final is added once the heats are
    /// over.
    pub heats: Vec<HeatDto>,
    /// The heat under way, or the next to start; `None` in setup and once
    /// the race is over.
    #[schema(required = true)]
    pub current_heat: Option<usize>,
    /// The heat `track.lanes` and `standings` show, which penalties and
    /// corrections go to that name no heat: the one under way; between
    /// heats and once the race is over the last one driven. From the
    /// moment the start lights count down to the next heat it is that one,
    /// also if they were called off or the heat was discarded; it takes no
    /// penalties or corrections until it starts. `None` in setup, where
    /// the lanes show the first heat.
    #[schema(required = true)]
    pub shown_heat: Option<usize>,
    /// The result so far, best first. Finalists come first, by the final.
    pub standings: Vec<MeetingStandingDto>,
    /// The figures of each round alone, best first: the heats, and the
    /// final once it is planned.
    pub rounds: Vec<RoundStandingsDto>,
    /// In a tournament bracket, the bracket as it stands (in setup as it
    /// would begin); missing in any other format.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub bracket: Option<BracketDto>,
    /// In a race ending with the metre lap, while it is under way: who
    /// would have no metre lap should it end now, in start order, for
    /// `end` with their `metre_laps`. In a tournament bracket only the
    /// drivers of a duel in its second run, as no other can be decided.
    /// Missing if there is nobody.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub open_metre_laps: Vec<OpenMetreLapDto>,
}

/// A driver without a metre lap for the distance they drove so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = OpenMetreLap)]
pub struct OpenMetreLapDto {
    /// The driver's id, as in `entrants`.
    pub driver: i64,
    /// Where race control last noted their car, in marks along the track;
    /// missing if it never did.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub position: Option<u32>,
    /// They have driven since `position` was noted, so the car stands
    /// elsewhere now.
    pub outdated: bool,
}

/// A tournament bracket as it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Bracket)]
pub struct BracketDto {
    /// How many rounds it has, the final's included.
    pub rounds: usize,
    /// Every duel, round by round from the top of the bracket, the match
    /// for third place last.
    pub duels: Vec<DuelDto>,
    /// The track lane (counting from 0) the bracket leaves unused, with an
    /// odd number of lanes: the last. Without power while the bracket is
    /// under way, if it has a relay of its own.
    #[schema(required = true)]
    pub unused_lane: Option<usize>,
    /// Whether the unused lane is switched off while the bracket is under
    /// way: it has a relay of its own.
    pub unused_lane_off: bool,
}

/// A duel of a tournament bracket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = BracketDuel)]
pub struct DuelDto {
    /// Counting from 0; the last round is the final's.
    pub round: usize,
    /// The match for third place.
    pub third_place: bool,
    /// Both sides; the first begins its first run on the first lane of
    /// the duel's pair.
    pub sides: Vec<DuelSideDto>,
    /// The heats (indices into `heats`) of its two runs, once planned;
    /// empty for a duel won without a race.
    pub heats: Vec<usize>,
    /// Which of `sides` won, once decided.
    #[schema(required = true)]
    pub winner: Option<usize>,
}

/// Who is on one side of a duel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = BracketDuelSide)]
pub enum DuelSideDto {
    /// A driver (or team), by the driver's id as in `entrants`, with the
    /// figures of the duel's runs so far.
    Entrant {
        driver: i64,
        /// Counting from 1.
        seed: usize,
        /// Laps of both runs added up, but a run disqualified in.
        laps: usize,
        /// The race clocks of the last laps of both runs added up, in ms.
        time_ms: u64,
        /// Disqualified in a run, which loses the duel.
        disqualified: bool,
    },
    /// Nobody: a bye.
    Bye,
    /// Not known until a duel before it is decided.
    Open,
}

/// A driver with their car.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = Entrant)]
pub struct EntrantDto {
    /// The driver, or the one of a team who starts each heat; entrants go
    /// by this driver's id.
    pub driver: DriverRef,
    #[schema(required = true)]
    pub car: Option<CarRef>,
    /// The team, if a team enters.
    #[schema(required = true)]
    pub team: Option<TeamRef>,
    /// Every driver of a team, the starter first; empty for one driver.
    pub drivers: Vec<DriverRef>,
}

impl From<EntrantDto> for LaneEntry {
    fn from(entrant: EntrantDto) -> Self {
        LaneEntry {
            driver: Some(entrant.driver),
            car: entrant.car,
            team: entrant.team,
            drivers: entrant.drivers,
        }
    }
}

/// Someone in the field, the one list of drivers for every kind of run,
/// with their lane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = FieldEntry)]
pub struct FieldEntryDto {
    #[serde(flatten)]
    pub entrant: EntrantDto,
    /// The lane of the chosen track (counting from 0) they have in every
    /// run but a race in heats, which seats everyone in turn; `null`: they
    /// wait without one.
    #[schema(required = true)]
    pub lane: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = Round)]
pub enum RoundDto {
    Heats,
    Final,
    /// A heat of a duel of a tournament bracket.
    Bracket,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Heat)]
pub struct HeatDto {
    pub round: RoundDto,
    /// Who drives on which lane; lanes left empty have no seat.
    pub seats: Vec<SeatDto>,
    /// Whether the heat has been driven.
    pub driven: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Seat)]
pub struct SeatDto {
    pub lane: usize,
    /// The driver's id, as in `entrants`.
    pub driver: i64,
    /// Between heats, for the next heat: the tank the driver will start it
    /// with, if the race profile has drivers take their fuel from heat to
    /// heat; else `None`.
    #[schema(required = true)]
    pub fuel: Option<FuelDto>,
    /// The same for the tires, if the race profile has drivers take them
    /// from heat to heat; missing otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub tires: Option<TiresDto>,
    /// In a race under way that ends with the metre lap, what race control
    /// enters for this driver once the time of the heat is up; missing in
    /// any other.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub metre_lap: Option<SeatMetreLap>,
    /// Where the car stood after this heat, in marks along the track, as
    /// race control entered it; missing if it did not.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub position: Option<u32>,
    /// The car starts this heat within a lap, where it stopped in its
    /// driver's heat before; missing where it starts from the grid, and as
    /// long as its driver has another heat to drive before this one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    pub starts_within_lap: bool,
    /// The mark along the track it then starts from, if race control noted
    /// it after that heat; missing otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub start_position: Option<u32>,
}

/// What is entered for a driver after a heat ending with the metre lap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeatMetreLap {
    /// Their metre lap, which counts: it is their last heat of the
    /// distance, by the plan as it is now.
    Owed,
    /// At most where their car stands, to start their next heat from
    /// there; it counts for nothing.
    Position,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = MeetingStanding)]
pub struct MeetingStandingDto {
    pub driver: i64,
    /// Completed laps, added up over the heats.
    pub laps: usize,
    /// When the last lap of each heat was completed, added up, in ms.
    pub time_ms: u64,
    #[schema(required = true)]
    pub best_lap_ms: Option<u64>,
    /// Whether the driver drives or drove the final.
    pub finalist: bool,
    /// How many heats the driver has driven.
    pub heats: usize,
    /// How evenly the driver laps over the heats counted; only in a
    /// consistency race, which places by it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub consistency: Option<ConsistencyDto>,
    /// In a tournament bracket, the place, shared by everyone out in the
    /// same round; missing in any other format.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub place: Option<PlaceDto>,
    /// In a race ending with the metre lap, the metre lap after the
    /// driver's last heat, in marks: on the same laps more come first.
    /// Missing until it is entered, and in any other race. A race begun
    /// with 0.3.0 or older adds those of all its heats up.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub metre_laps: Option<u64>,
}

/// A place from `from` to `to` (both counting from 1 and included), shared
/// when they differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = SharedPlace)]
pub struct PlaceDto {
    pub from: usize,
    pub to: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = RoundStandings)]
pub struct RoundStandingsDto {
    pub round: RoundDto,
    pub standings: Vec<MeetingStandingDto>,
}
