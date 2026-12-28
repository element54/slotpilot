//! The page for testing the track profile: what it shows of the devices,
//! the relays and lamps it switches for a test, and how long passes take
//! to show.

use serde_json::Value;
use slotpilot_store::DbError;

use super::*;
use crate::diagnostics_package::{self, Facts};

/// What the page for testing the track profile shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Diagnostics {
    pub track: ProfileRef,
    /// The devices of the track profile, in its order.
    pub devices: Vec<DeviceDiagnosticsDto>,
    /// The track power per lane, as last switched.
    pub power: Vec<bool>,
    /// Whether relays may be switched now: in setup, with a relay on a
    /// connected device.
    pub can_switch: bool,
    /// Whether the lamps of an LED start light may be lit now: in setup,
    /// with one connected.
    pub can_test_lamps: bool,
    /// How long passes took to show, per display.
    pub latency: Vec<DisplayLatency>,
    /// Whether passes are measured: off until an administrator switches it
    /// on, and after a restart.
    pub latency_on: bool,
}

/// A device of the track profile as the page for testing it shows it. Only
/// a connected device has a clock, levels and information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct DeviceDiagnosticsDto {
    pub device: DeviceDto,
    /// The device's clock, in ms.
    #[schema(required = true)]
    pub clock_ms: Option<u64>,
    /// The levels of the device's inputs and outputs; `None` if it has
    /// none to show, such as the simulator, or is not connected.
    #[schema(required = true)]
    pub io: Option<IoDto>,
    /// What the device is and can do; `None` while not connected.
    #[schema(required = true)]
    pub info: Option<ControllerInfoDto>,
    /// The lamp of an LED start light lit for a test; `None` if none is.
    #[schema(required = true)]
    pub test_lamp: Option<LampDto>,
}

impl From<LampDto> for Lamp {
    fn from(lamp: LampDto) -> Lamp {
        match lamp {
            LampDto::Red1 => Lamp::Red(1),
            LampDto::Red2 => Lamp::Red(2),
            LampDto::Red3 => Lamp::Red(3),
            LampDto::Red4 => Lamp::Red(4),
            LampDto::Red5 => Lamp::Red(5),
            LampDto::Green => Lamp::Green,
            LampDto::Yellow => Lamp::Yellow,
            LampDto::Amber1 => Lamp::Amber(1),
            LampDto::Amber2 => Lamp::Amber(2),
            LampDto::Amber3 => Lamp::Amber(3),
        }
    }
}

impl LampDto {
    const ALL: [LampDto; 10] = [
        LampDto::Red1,
        LampDto::Red2,
        LampDto::Red3,
        LampDto::Red4,
        LampDto::Red5,
        LampDto::Green,
        LampDto::Yellow,
        LampDto::Amber1,
        LampDto::Amber2,
        LampDto::Amber3,
    ];

    fn of(lamp: Lamp) -> Option<LampDto> {
        LampDto::ALL
            .into_iter()
            .find(|&test| Lamp::from(test) == lamp)
    }
}

/// What a controller is and can do, as it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ControllerInfoDto {
    #[schema(required = true)]
    pub firmware: Option<String>,
    #[schema(required = true)]
    pub inputs: Option<usize>,
    #[schema(required = true)]
    pub outputs: Option<usize>,
    pub features: FeaturesDto,
    /// The device's own id, e.g. an OSRP device's uid.
    #[schema(required = true)]
    pub device_id: Option<String>,
    /// The pins it offers with their names; empty if it names none.
    pub pins: Vec<PinNameDto>,
}

/// A pin a controller offers; see `slotpilot_cc::PinName`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct PinNameDto {
    pub number: u8,
    pub label: String,
    /// The name of output `number` where that is another line than input
    /// `number`, which `label` names then (the Cockpit-XP Arduino Due);
    /// missing where `label` is the name of both.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub output_label: Option<String>,
    pub input: bool,
    pub output: bool,
}

impl From<slotpilot_cc::PinName> for PinNameDto {
    fn from(pin: slotpilot_cc::PinName) -> Self {
        PinNameDto {
            number: pin.number,
            label: pin.label,
            output_label: pin.output_label,
            input: pin.input,
            output: pin.output,
        }
    }
}

impl From<DevicePin> for PinNameDto {
    fn from(pin: DevicePin) -> Self {
        PinNameDto {
            number: pin.number,
            label: pin.label,
            output_label: pin.output_label,
            input: pin.input,
            output: pin.output,
        }
    }
}

/// The pins of a device as last seen, for the track profile editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct KnownPinsDto {
    pub device_id: String,
    pub pins: Vec<PinNameDto>,
    /// When the device was connected last, in seconds since the Unix epoch.
    pub seen_at_s: i64,
}

/// What a controller can switch and report; see `slotpilot_cc::Features`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct FeaturesDto {
    pub lane_power: bool,
    pub halts: bool,
    pub start_lights: bool,
    pub own_start_lights: bool,
    pub sectors: bool,
    pub speed_trap: bool,
    pub refuel_points: bool,
    pub chaos: bool,
}

impl From<slotpilot_cc::ControllerInfo> for ControllerInfoDto {
    fn from(info: slotpilot_cc::ControllerInfo) -> Self {
        let features = info.features;
        ControllerInfoDto {
            firmware: info.firmware,
            inputs: info.inputs,
            outputs: info.outputs,
            device_id: info.device_id,
            pins: info.pins.into_iter().map(PinNameDto::from).collect(),
            features: FeaturesDto {
                lane_power: features.lane_power,
                halts: features.halts,
                start_lights: features.start_lights,
                own_start_lights: features.own_start_lights,
                sectors: features.sectors,
                speed_trap: features.speed_trap,
                refuel_points: features.refuel_points,
                chaos: features.chaos,
            },
        }
    }
}

/// The levels of a controller's inputs and outputs: `true` is high; input
/// or output `n` is entry `n - 1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct IoDto {
    pub inputs: Vec<bool>,
    pub outputs: Vec<bool>,
}

/// Why a relay cannot be switched for a test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerTestError {
    /// Only in setup, not while a run is under way or offered for recovery.
    NotInSetup,
    NotConnected,
    UnknownLane,
    /// The lane has no relay in the track profile.
    NoRelay,
}

/// Why a lamp cannot be lit for a test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LampTestError {
    /// Only in setup, not while a run is under way or offered for recovery.
    NotInSetup,
    NotConnected,
    /// The device is no LED start light of the track profile.
    Unsupported,
}

impl App {
    /// What the page for testing the track profile shows.
    pub fn diagnostics(&self) -> Diagnostics {
        let (snapshot, track, group, waits, relays) = {
            let session = self.session();
            // The devices of the lanes' relays.
            let relays: Vec<DeviceId> = session
                .track()
                .lanes
                .iter()
                .filter_map(|lane| lane.power.map(|pin| pin.device))
                .collect();
            (
                session.snapshot(),
                session.track().clone(),
                session.devices().clone(),
                session.waits_in_setup(),
                relays,
            )
        };
        let switchable = relays.iter().any(|device| self.connected(device));
        let lanes = snapshot.track.lanes.len();
        let power = self
            .power_switched
            .lock_or_recover()
            .clone()
            .filter(|power| power.len() == lanes)
            .unwrap_or_else(|| vec![snapshot.track_power; lanes]);
        // One lock for both: a second in the same expression would wait
        // for the first forever.
        let (latency, latency_on) = {
            let latency = self.latency.lock_or_recover();
            (latency.report(), latency.is_on())
        };
        let can_test_lamps = waits
            && self
                .links
                .all()
                .iter()
                .any(|(_, link)| link.leds().is_some());
        Diagnostics {
            can_test_lamps,
            track: ProfileRef {
                id: snapshot.track.id.clone(),
                name: snapshot.track.name.clone(),
            },
            devices: device_list(&track, &self.link_statuses(), &group)
                .into_iter()
                .map(|device| {
                    let controller = group
                        .controller(&device.id)
                        .filter(|_| device.state == DeviceState::Connected);
                    let leds = self.links.get(&device.id).and_then(|link| link.leds());
                    DeviceDiagnosticsDto {
                        test_lamp: leds
                            .and_then(|leds| leds.shown_lamp())
                            .and_then(LampDto::of),
                        clock_ms: controller
                            .filter(|_| device.clock != DeviceClock::None)
                            .map(|controller| controller.now().as_millis()),
                        info: controller.map(|controller| controller.info().into()),
                        io: controller
                            .and_then(|controller| controller.io())
                            .map(|io| IoDto {
                                inputs: io.inputs,
                                outputs: io.outputs,
                            }),
                        device,
                    }
                })
                .collect(),
            power,
            can_switch: switchable && waits,
            latency,
            latency_on,
        }
    }

    /// Switches measuring how long passes take to show on or off.
    pub fn set_latency(&self, on: bool) {
        self.latency.lock_or_recover().set_on(on);
        tracing::info!(
            "measuring how long passes take to show switched {}",
            if on { "on" } else { "off" }
        );
    }

    /// Forgets how long passes took to show, e.g. to start afresh.
    pub fn clear_latency(&self) {
        self.latency.lock_or_recover().clear();
    }

    /// A browser drew the snapshot of probe `id`: measures and logs how
    /// long its pass took to show there.
    pub(super) fn probe_ack(&self, id: u64, display: &str) {
        let Some(measured) = self
            .latency
            .lock_or_recover()
            .ack(id, display, Instant::now())
        else {
            return;
        };
        let Measurement {
            display,
            lane,
            controller_ms,
            service_ms,
            round_trip_ms,
            total_ms,
        } = measured;
        let text = format!(
            "{display}: pass of lane {} shown within {total_ms} ms \
             (controller {controller_ms}, service {service_ms}, browser round trip {round_trip_ms})",
            lane + 1
        );
        if Duration::from_millis(total_ms) > latency::LIMIT {
            tracing::warn!("{text}, over {} ms", latency::LIMIT.as_millis());
        } else {
            tracing::debug!("{text}");
        }
    }

    /// What the diagnostics package takes from the race and the database.
    /// Each is held only while it is read, never both at once.
    pub fn package_facts(&self) -> Result<Facts, DbError> {
        let (track, race, lanes) = {
            let session = self.session();
            (
                session.track().clone(),
                session.race_profile().clone(),
                session.everyone(),
            )
        };
        let json = |text: String| serde_json::from_str(&text).unwrap_or_default();
        let track_file: Value = json(track.to_json());
        let mut known = diagnostics_package::from_database(&self.roster.db(), &lanes)?;
        known
            .people
            .extend(diagnostics_package::of_hosts(&track_file));
        known.people.extend(diagnostics_package::of_this_computer());
        Ok(Facts {
            service: vec![
                ("track profile", format!("{} ({})", track.name, track.id)),
                ("race profile", format!("{} ({})", race.name, race.id)),
            ],
            track: track_file,
            race: json(race.to_json()),
            devices: self.diagnostics().devices,
            known,
            ..Facts::default()
        })
    }

    /// Switches the relay of `lane` (counting from 0) on or off, to test
    /// the wiring; only in setup. A relay several lanes share switches all
    /// of them, so they all say so. The race takes the power back when it
    /// leaves setup.
    pub fn set_lane_power(&self, lane: usize, on: bool) -> Result<(), PowerTestError> {
        self.track_is_tested();
        {
            let session = self.session();
            let relay = session.track().lanes.get(lane).map(|lane| lane.power);
            if !session.waits_in_setup() {
                return Err(PowerTestError::NotInSetup);
            }
            // The device that switches the lane's relay.
            let device = relay
                .flatten()
                .map_or(session.track().main_device().id, |pin| pin.device);
            if !self.connected(&device) {
                return Err(PowerTestError::NotConnected);
            }
            match relay {
                None => return Err(PowerTestError::UnknownLane),
                Some(None) => return Err(PowerTestError::NoRelay),
                Some(Some(_)) => {}
            }
            let lanes = session.track().lanes.len();
            let mut test = self.power_test.lock_or_recover();
            let current = test
                .clone()
                .or_else(|| self.power_switched.lock_or_recover().clone())
                .filter(|power| power.len() == lanes)
                .unwrap_or_else(|| vec![true; lanes]);
            let mut power = current;
            // A relay several lanes share switches all of them.
            for lane in session.track().relay_lanes(lane) {
                power[lane] = on;
            }
            *test = Some(power);
        }
        self.publish();
        Ok(())
    }

    /// Lights `lamp` of the LED start light `device` alone, to test which
    /// LEDs it has, or ends that (`None`: all dark); only in setup. Leaving
    /// setup ends it.
    pub fn test_lamp(&self, device: &DeviceId, lamp: Option<LampDto>) -> Result<(), LampTestError> {
        // Held until the lamp is lit: no start comes between.
        let session = self.session();
        if !session
            .track()
            .devices
            .iter()
            .any(|wanted| wanted.id == *device && wanted.connection.is_led_light())
        {
            return Err(LampTestError::Unsupported);
        }
        if !session.waits_in_setup() {
            return Err(LampTestError::NotInSetup);
        }
        let leds = self
            .links
            .get(device)
            .and_then(|link| link.leds())
            .ok_or(LampTestError::NotConnected)?;
        leds.show_lamp(lamp.map(Lamp::from));
        Ok(())
    }

    /// Ends the tests of every LED start light's lamps.
    pub(super) fn end_lamp_tests(&self) {
        for (_, link) in self.links.all() {
            if let Some(leds) = link.leds() {
                leds.show_lamp(None);
            }
        }
    }
}
