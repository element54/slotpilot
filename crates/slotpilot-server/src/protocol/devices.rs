//! The devices of the chosen track profile and how the connection to
//! each stands.

use super::*;

/// A device of the chosen track profile and how the connection to it
/// stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct DeviceDto {
    /// The id the track profile gives it.
    pub id: DeviceId,
    /// As the track profile names it.
    pub name: String,
    pub kind: ControllerKind,
    /// Whether it is the main device, whose clock times the race.
    pub main: bool,
    /// What its failure during a race does; without effect on the main
    /// device, whose failure always pauses the race.
    pub on_failure: OnFailure,
    pub state: DeviceState,
    /// A break of the connection the service is bridging right now: the
    /// device does not answer and is being reached again. The state stays
    /// `connected` and a run goes on; only if the device does not come
    /// back within some seconds the connection counts as lost (`failed`).
    /// `null` while nothing is amiss, and during a break so short that
    /// there is nothing to tell.
    #[schema(required = true)]
    pub interruption: Option<InterruptionDto>,
    /// Why it is not connected, if it failed.
    #[schema(required = true)]
    pub error: Option<ControllerError>,
    /// The system's own words about the failure, for finding the cause.
    #[schema(required = true)]
    pub detail: Option<String>,
    /// The serial port of a controller that has one.
    #[schema(required = true)]
    pub port: Option<String>,
    /// The box number of a USB box: the one the track profile names, or
    /// the one found once connected.
    #[schema(required = true)]
    pub box_number: Option<u8>,
    /// The network address of a device on the network: the one the track
    /// profile names, or the one found once connected.
    #[schema(required = true)]
    pub address: Option<String>,
    /// The uid of a device the track profile names by it.
    #[schema(required = true)]
    pub uid: Option<String>,
    /// How its clock is matched to the main device's.
    pub clock: DeviceClock,
    /// Whether it has timing inputs (start/finish, refuel, timing point or
    /// speed trap sensors), whose times depend on its clock.
    pub timing_inputs: bool,
    /// How closely its times are put on the main device's clock, in ms
    /// (plus or minus), once its clock is matched: its own error and the
    /// main device's added; `None` for the main device and for a device
    /// whose clock is not matched.
    #[schema(required = true)]
    pub accuracy_ms: Option<u32>,
    /// What an OSRP device held when the service connected to it, if it
    /// was not the configuration the track profile gives it: another
    /// program's, or SlotPilot's for another wiring. The service set up
    /// its own; the device may be wired for something else.
    #[schema(required = true)]
    pub found_config: Option<FoundConfig>,
    /// The start lights the track profile gives it, in its order, each
    /// with its type and the lamps wired; empty if it has none. A light
    /// shows only the start modes of its type, and green for race control
    /// and a Le Mans start, and only with the lamps they need wired.
    pub start_lights: Vec<DeviceStartLightDto>,
    /// A Carrera Control Unit's state while it is connected: its firmware,
    /// start lights, fuel mode switch and pit lane adapter; `null` for any
    /// other device and before its first status.
    #[schema(required = true)]
    pub control_unit: Option<ControlUnitDto>,
    /// Whether the track has power past the device's relays, so that
    /// neither a pause nor chaos can stop the cars: a
    /// Bepfe-Impulselektronik whose bridge is on. Known only while it is
    /// connected. Missing: false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schema(required = false)]
    pub power_bypassed: bool,
}

/// A break of the connection to a device that the service is bridging.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = Interruption)]
pub struct InterruptionDto {
    /// Whether the device keeps the passes meanwhile with their times, so
    /// that they are added once it is back. `false` for a device that does
    /// not, that has no timing inputs or whose clock is not matched.
    pub passes_follow: bool,
}

/// What a connected Carrera Control Unit reports of itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[schema(as = ControlUnit)]
pub struct ControlUnitDto {
    /// Its firmware version as it gives it, e.g. `5337` (3.37).
    pub firmware: String,
    /// Its start lights, 0 to 9: 0 the cars drive, 1 every car stopped
    /// with all reds on (also a pause), 2 to 6 the countdown with 1 to 5
    /// reds, 7 lights out, 8 and 9 a false start.
    pub lights: u8,
    /// Where its fuel mode switch stands.
    pub fuel_mode: FuelModeDto,
    /// Whether a pit lane adapter is connected, which reports the cars'
    /// fuel and their stops in the pit lane.
    pub pit_lane: bool,
}

/// Where a Carrera Control Unit's fuel mode switch stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = FuelMode)]
pub enum FuelModeDto {
    /// The cars use no fuel.
    Off,
    /// The cars use fuel.
    On,
    /// The cars use fuel and drive as heavy as their tank is full.
    Real,
}

impl From<slotpilot_cc::FuelMode> for FuelModeDto {
    fn from(mode: slotpilot_cc::FuelMode) -> FuelModeDto {
        match mode {
            slotpilot_cc::FuelMode::Off => FuelModeDto::Off,
            slotpilot_cc::FuelMode::On => FuelModeDto::On,
            slotpilot_cc::FuelMode::Real => FuelModeDto::Real,
        }
    }
}

/// A configuration an OSRP device held that was not the one the track
/// profile gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FoundConfig {
    /// Not SlotPilot's: another program's.
    Foreign,
    /// SlotPilot's, but for another wiring, e.g. of another track profile
    /// or another service.
    OtherWiring,
}

/// How a device's clock is matched to the main device's, whose clock
/// times the race.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeviceClock {
    /// It is the main device.
    Main,
    /// Its times are put on the main device's clock.
    Synced,
    /// Its clock is being matched (a few seconds after it connects, or
    /// while it is not connected); its events count as of when they
    /// arrive until then.
    Syncing,
    /// Its clock cannot be matched, as it (or the main device) gives no
    /// clock samples: its events count as of when they arrive.
    Unsynced,
    /// It has none and reports no events: an LED start light.
    None,
}

/// How the connection to a device stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeviceState {
    Connecting,
    Connected,
    /// It failed and is tried again every few seconds.
    Failed,
    /// An administrator tests a connector, which may need the port; the
    /// service connects again when the test is over.
    Testing,
    /// Its firmware is being updated on a connection of its own; the
    /// service connects again when the update is over.
    Updating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ControllerError {
    /// The serial port cannot be opened, e.g. it does not exist or is busy.
    Port,
    /// No USB box with the wanted box number is plugged in.
    NotFound,
    /// Several USB boxes are plugged in and the track profile names none.
    SeveralBoxes,
    /// The service may not open the device, e.g. on Linux a serial port
    /// while its user is not in the port's group, or a USB box without a
    /// udev rule.
    Access,
    /// Reading or writing the port failed.
    Io,
    /// The controller does not answer.
    NoAnswer,
    /// The controller reports a board this service does not know.
    UnknownBoard,
    /// The wiring in the track profile does not fit the controller.
    Wiring,
    /// The connection broke.
    Lost,
    /// No TCP connection to the device could be made.
    Unreachable,
    /// No device with the uid asked for announces itself on the network.
    NotAnnounced,
    /// Another device answered than the one asked for.
    WrongDevice,
    /// Bluetooth is not available: no adapter, switched off, or the
    /// service may not use it.
    BluetoothUnavailable,
    /// The device refused the encrypted Bluetooth LE connection: it is not
    /// paired with this computer in the operating system, or its bond was
    /// cleared at the device.
    NotPaired,
    /// No device with the uid asked for answered over Bluetooth LE: out of
    /// range, switched off, or (while a run is under way, when the service
    /// does not scan) not where it was last.
    NotInRange,
    /// The OSRP device runs a firmware of an older OSRP: it has to be
    /// updated over USB first.
    OldFirmware,
    /// The service does not run on a Raspberry Pi, or its system shows no
    /// GPIO pins.
    GpioMissing,
    /// The service may not open the device file of the GPIO pins, e.g. its
    /// user is not in the group `gpio`.
    GpioAccess,
    /// Another program or a driver uses a GPIO pin of the wiring; the
    /// detail names it.
    GpioInUse,
}
