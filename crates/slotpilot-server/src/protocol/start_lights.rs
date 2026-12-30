//! The start lights as the snapshot shows them, and their lamps.

use super::*;

/// Which start lights are on, as the start lights of `mode` show them.
/// `counting` says whether they count down; `red > 0` no longer does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = StartLights)]
pub struct StartLightsDto {
    /// The start mode shown: of the countdown, of the start it led to
    /// while green shows and false starts stay red, and during a pause
    /// the one the run was started with. `f1` while a controller with
    /// start lights of its own counts down, whose reds are shown.
    pub mode: StartModeDto,
    /// Whether the lights count down to a start or resume.
    pub counting: bool,
    /// The countdown steps reached, one tone each: the reds on (`f1`, 1
    /// to 5), the traffic light's step (1 to 3), the drag sportsman's
    /// amber lit (1 to 3), 1 once the drag pro's ambers are on. 0 while
    /// dark (a drag hold, a Le Mans start getting ready) and when not
    /// counting.
    pub step: u8,
    /// The red lamps on in the light of `mode`: `f1` 0 to 5 (above 0 only
    /// during a countdown); the traffic light's one during its
    /// countdown; the drag tree's one while a false start shows.
    pub red: u8,
    /// Green, for 3 s from the start.
    pub green: bool,
    /// A pause: every light shows its yellow (a drag tree its three
    /// ambers).
    pub yellow: bool,
    /// The ambers on during a countdown, bit `n` for the `n`th amber from
    /// the top: the traffic light's yellow is bit 0, the drag tree's
    /// three are bits 0 to 2.
    pub ambers: u8,
    /// The track lanes (from 0) whose false start shows red: during the
    /// countdown, until 3 s after the start it went ahead with, or 3 s
    /// after it was called off.
    pub false_starts: Vec<usize>,
    /// The standings rows of who drives on the lanes `false_starts`, in the
    /// same order; missing where each is the lane, which is always so but
    /// in a qualifying one at a time.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub false_start_rows: Vec<usize>,
}

/// How a start is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = StartMode)]
pub enum StartModeDto {
    /// Five reds one per second, a random hold, lights out.
    F1,
    /// Red, red and yellow twice, one second each, then green.
    TrafficLight,
    /// A random hold, the three ambers one after the other, then green.
    DragSportsman,
    /// A random hold, the three ambers together, then green.
    DragPro,
    /// Green at once, when race control starts.
    RaceControl,
    /// A random time to get ready, dark and without track power, then
    /// green.
    LeMans,
}

impl From<StartMode> for StartModeDto {
    fn from(mode: StartMode) -> Self {
        match mode {
            StartMode::F1 => StartModeDto::F1,
            StartMode::TrafficLight => StartModeDto::TrafficLight,
            StartMode::DragSportsman => StartModeDto::DragSportsman,
            StartMode::DragPro => StartModeDto::DragPro,
            StartMode::RaceControl => StartModeDto::RaceControl,
            StartMode::LeMans => StartModeDto::LeMans,
        }
    }
}

/// The type of a start light at the track, which decides the start
/// modes it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = LightType)]
pub enum LightTypeDto {
    /// Up to five reds, a yellow and a green: the five-light start.
    F1,
    /// A red, a yellow and a green: the traffic light start.
    TrafficLight,
    /// A red, three ambers and a green: both drag starts.
    DragTree,
}

impl From<LightType> for LightTypeDto {
    fn from(light_type: LightType) -> Self {
        match light_type {
            LightType::F1 => LightTypeDto::F1,
            LightType::TrafficLight => LightTypeDto::TrafficLight,
            LightType::DragTree => LightTypeDto::DragTree,
        }
    }
}

/// A lamp of a start light by its place: `red_1` to `red_5` (the one red
/// of a traffic light or a drag tree is `red_1`), `green`, `yellow` and a
/// drag tree's ambers `amber_1` to `amber_3`, from the top. The status
/// lists a light's wired lamps with it; the lamp test lights one alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = Lamp)]
pub enum LampDto {
    #[serde(rename = "red_1")]
    Red1,
    #[serde(rename = "red_2")]
    Red2,
    #[serde(rename = "red_3")]
    Red3,
    #[serde(rename = "red_4")]
    Red4,
    #[serde(rename = "red_5")]
    Red5,
    Green,
    Yellow,
    #[serde(rename = "amber_1")]
    Amber1,
    #[serde(rename = "amber_2")]
    Amber2,
    #[serde(rename = "amber_3")]
    Amber3,
}

impl LampDto {
    /// The reds in the order they come on.
    pub const REDS: [LampDto; 5] = [
        LampDto::Red1,
        LampDto::Red2,
        LampDto::Red3,
        LampDto::Red4,
        LampDto::Red5,
    ];
    /// A drag tree's ambers, from the top.
    pub const AMBERS: [LampDto; 3] = [LampDto::Amber1, LampDto::Amber2, LampDto::Amber3];
}

/// A start light the track profile gives a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = DeviceStartLight)]
pub struct DeviceStartLightDto {
    /// Its type, which decides the start modes it may show.
    #[serde(rename = "type")]
    pub light_type: LightTypeDto,
    /// The lamps it has wired (outputs, or LEDs with cells), in the order
    /// `red_1` to `red_5`, `green`, `yellow`, `amber_1` to `amber_3`; a
    /// lamp of its type that is missing is not wired, so it cannot show
    /// what needs it.
    pub lamps: Vec<LampDto>,
}
