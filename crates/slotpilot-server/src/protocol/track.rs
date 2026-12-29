//! The chosen track and its lanes.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Track)]
pub struct TrackDto {
    pub id: String,
    pub name: String,
    /// Where the track's logo is served, with a version so browsers reload
    /// a new one; `None` without a logo.
    #[schema(required = true)]
    pub logo: Option<String>,
    pub lanes: Vec<LaneDto>,
    /// Whether the controller can switch the track power, as it says
    /// (`Features`), so it is worth showing; the simulator can.
    pub power_relays: bool,
    /// Whether the controller has chaos buttons, as it says; the simulator
    /// has.
    pub chaos_buttons: bool,
    /// The lanes of each chaos button or switch that several lanes share,
    /// for announcements prepared ahead. Missing without one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub shared_chaos: Vec<Vec<usize>>,
    /// How many marks a lap has along the track, for the metre lap
    /// (`metre_lap` of the standings): the largest mark is one less, and
    /// `enter_metre_laps` takes no larger one. Missing where the track
    /// profile does not say; any may be entered then.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    pub marks_per_lap: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Lane)]
pub struct LaneDto {
    /// `None`: the UI shows the lane number in its language.
    #[schema(required = true)]
    pub name: Option<String>,
    /// `#rrggbb`.
    pub color: String,
    /// Who drives on this lane, if race control has assigned someone; with
    /// a team, the driver at the controller.
    #[schema(required = true)]
    pub driver: Option<DriverRef>,
    #[schema(required = true)]
    pub car: Option<CarRef>,
    /// The team on this lane, if a team drives.
    #[schema(required = true)]
    pub team: Option<TeamRef>,
    /// Every driver of the team, in the order offered; empty for a single
    /// driver.
    pub drivers: Vec<DriverRef>,
    /// Where the car refuels in a race with fuel.
    pub refuel: RefuelDto,
    /// The length of one lap on this lane in centimetres, if the track
    /// profile gives it.
    #[schema(required = true)]
    pub length_cm: Option<u32>,
    /// The scale of the car on this lane as the denominator of 1:n, for
    /// speeds scaled up: the race profile's, else the car's own, if any.
    #[schema(required = true)]
    pub scale: Option<u32>,
    /// In a pursuit race under way, the running time left until the lane
    /// gets its own green, in ms; it stands still in a pause. Missing once
    /// the lane is green, for a lane that starts with the first green and
    /// in any other run.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub green_in_ms: Option<u32>,
    /// In the replay of a result brought by a data import: whether the
    /// driver on the lane is not known. Race views then show the team, if
    /// one drove, else that the driver is unknown, not the lane's name.
    /// Missing otherwise.
    #[serde(skip_serializing_if = "is_false")]
    #[schema(required = false)]
    pub driver_unknown: bool,
}

/// Where the car of a lane refuels, from the track profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = Refuel)]
pub enum RefuelDto {
    /// Standing over the start/finish sensor.
    StartFinish,
    /// Standing over a refuel sensor of its own.
    Sensor,
    /// In a refuel zone, between its entry and exit sensor.
    Zone,
    /// The lane does not refuel.
    None,
}
