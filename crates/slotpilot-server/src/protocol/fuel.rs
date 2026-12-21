//! Fuel, tires and weather, as the race views show them.

use super::*;

/// A tank as the race views show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Fuel)]
pub struct FuelDto {
    /// Percent of a full tank, rounded up: 0 only when empty.
    pub percent: u8,
    /// Fuel is flowing in right now.
    pub refuelling: bool,
    /// At or below the race profile's low level, but not empty.
    pub low: bool,
    pub empty: bool,
    /// How many more laps count with this fuel, the lap that empties the
    /// tank included; by driving style an estimate from the last laps.
    pub laps_left: u32,
    /// The race profile's low level, in whole percent.
    pub low_level: u8,
    /// By driving style, once a lap was driven; missing otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub consumption: Option<ConsumptionDto>,
}

/// Fuel or tire wear by driving style: what the last lap used and how
/// long it lasts at the pace of the last laps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Consumption)]
pub struct ConsumptionDto {
    /// What the last lap used, in tenths of a percent of a full tank (of
    /// new tires).
    pub last_lap_permille: u32,
    /// The last lap against the normal amount.
    pub thirst: ThirstDto,
    /// About how many more laps the fuel lasts (the lap that empties the
    /// tank included), or the tires are driven on before they are worn,
    /// at the average of the last laps without a pit stop or a pause.
    pub laps_left: u32,
}

/// A lap against the normal amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = Thirst)]
pub enum ThirstDto {
    /// Less than the normal amount.
    Economical,
    Normal,
    /// More than the normal amount.
    Thirsty,
}

/// Tires as the race views show them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Tires)]
pub struct TiresDto {
    /// Percent of new tires, rounded up: 0 only when worn down entirely.
    pub percent: u8,
    /// Rain tires; else slicks.
    pub rain: bool,
    /// Below the race profile's worn level.
    pub worn: bool,
    /// The car stands for a change: how long so far, in ms, until the
    /// tires are changed; `null` otherwise.
    #[schema(required = true)]
    pub changing_ms: Option<u64>,
    /// How often the tires were changed in the run (the heat).
    pub changes: u32,
    /// By driving style, once a lap was driven; missing otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub consumption: Option<ConsumptionDto>,
}

/// The race profile's tire rules, as the race views need them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TireRules)]
pub struct TireRulesDto {
    /// Whether tires wear; false for tires that only have a type (rain
    /// without tire wear): always at 100 %, never worn, no reminders.
    pub wear: bool,
    /// The levels (percent) at which drivers are reminded to change tires.
    pub reminders: Vec<u8>,
    /// Below this level (whole percent) tires are worn.
    pub worn_level: u8,
    /// How long a car stands at its refuel point to change tires, in ms.
    pub change_ms: u64,
}

/// The weather of the run (the heat) under way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Weather)]
pub struct WeatherDto {
    /// It rains.
    pub rain: bool,
    /// A change coming: rain or dry weather, and in how long; `null`
    /// while nothing is coming.
    #[schema(required = true)]
    pub coming: Option<WeatherComingDto>,
}

/// A change of weather coming.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = WeatherComing)]
pub struct WeatherComingDto {
    /// Rain comes; else dry weather.
    pub rain: bool,
    /// In how long on the race clock, in ms.
    pub in_ms: u64,
}
