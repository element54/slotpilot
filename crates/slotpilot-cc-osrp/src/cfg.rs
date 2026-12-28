//! The configuration this host gives a device (section 4.3 of the
//! specification), worked out from the track's wiring, and its id.
//!
//! The host chooses the id. This connector takes `sp-` and the first 16
//! hex digits of the SHA-256 of the configuration's lines, so that the
//! same wiring always gives the same id: a SlotPilot that restarts finds
//! its configuration still in force and goes on without configuring the
//! device again, and an id without the prefix tells of another host's
//! configuration.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};
use slotpilot_cc::Lights;
use slotpilot_cc_wiring::{Input, Level, PinMode, PinSetup, WiringConfig};

use crate::message::{Command, InputSetup, OutputSetup, Pin, Pull};

/// What every id this connector chooses begins with.
pub const ID_PREFIX: &str = "sp-";
/// Debounce of sensors, in µs.
pub const SENSOR_DEBOUNCE_US: u32 = 500;
/// Debounce of chaos buttons and switches, in µs.
pub const BUTTON_DEBOUNCE_US: u32 = 20_000;

/// Why a pin of the wiring does not fit the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinProblem {
    /// The device has no such pin.
    NoSuchPin,
    /// The pin cannot be an input.
    NotInput,
    /// The pin cannot be an output.
    NotOutput,
    /// The wiring uses the pin as an input and an output.
    Twice,
    /// The pin cannot be pulled as asked.
    NoPull,
}

/// A configuration: its inputs and outputs by pin.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Setup {
    pub inputs: BTreeMap<u8, InputSetup>,
    pub outputs: BTreeMap<u8, OutputSetup>,
}

impl Setup {
    /// The lines between `CFG BEGIN` and `CFG END`: inputs, then outputs,
    /// each by ascending pin.
    pub fn lines(&self) -> Vec<Command> {
        let inputs = self.inputs.values().map(|input| Command::CfgIn(*input));
        let outputs = self.outputs.values().map(|output| Command::CfgOut(*output));
        inputs.chain(outputs).collect()
    }

    /// The id this connector gives the configuration.
    pub fn id(&self) -> String {
        let mut text = String::new();
        for line in self.lines() {
            text.push_str(&line.words()[1..].join(" "));
            text.push('\n');
        }
        let digest = Sha256::digest(text.as_bytes());
        let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
        format!("{ID_PREFIX}{hex}")
    }

    /// What each pin set up is.
    pub fn modes(&self) -> BTreeMap<u8, PinMode> {
        self.inputs
            .values()
            .map(|input| (input.pin, PinMode::Input(input.pull)))
            .chain(self.outputs.keys().map(|&pin| (pin, PinMode::Output)))
            .collect()
    }

    /// The chaos inputs: pin and the level at which each fires.
    pub fn chaos_inputs(&self) -> impl Iterator<Item = (u8, Level)> + '_ {
        self.inputs
            .values()
            .filter_map(|input| input.chaos.map(|level| (input.pin, level)))
    }
}

/// Whether `id` is one this connector chooses (it may be of another
/// wiring).
pub fn is_ours(id: &str) -> bool {
    id.starts_with(ID_PREFIX)
}

/// The level at which an output that switches its load on at `on` has it
/// off.
pub fn off_level(on: Level) -> Level {
    match on {
        Level::High => Level::Low,
        Level::Low => Level::High,
    }
}

/// The configuration `config` asks of a device with `pins`: every input
/// of the wiring pulled so that an open input reads inactive, chaos
/// buttons and switches as chaos inputs, start and ready buttons as plain
/// inputs, every output off at its inactive level (only the lanes' relays
/// switched off by chaos, never a lamp), and the extra pins
/// `config.pin_setup` asks for.
///
/// An input with several roles is a chaos input if one of them is chaos,
/// at the level of the first that is, and is debounced as a sensor if one
/// of them is a sensor, as a button's longer time would lose passes. It is
/// pulled for its first role, in the order sensors, chaos buttons, start
/// buttons, ready buttons.
pub fn plan(config: &WiringConfig, pins: &[Pin]) -> Result<Setup, (u8, PinProblem)> {
    let pin = |id: u8| {
        pins.iter()
            .find(|pin| pin.id == id)
            .ok_or((id, PinProblem::NoSuchPin))
    };
    let mut setup = Setup::default();
    let sensors = config.lanes.iter().flat_map(|lane| lane.inputs());
    let buttons = config.chaos_buttons.iter().map(|button| button.input);
    // A start or ready button is a plain input: the device must not cut
    // the power when it is pressed.
    let debounced = sensors
        .map(|input| (input, SENSOR_DEBOUNCE_US, false))
        .chain(buttons.map(|input| (input, BUTTON_DEBOUNCE_US, true)))
        .chain(
            config
                .start_buttons
                .iter()
                .copied()
                .chain(config.ready_buttons.iter().map(|button| button.input))
                .map(|input| (input, BUTTON_DEBOUNCE_US, false)),
        );
    for (Input { number, active }, debounce_us, chaos) in debounced {
        let found = pin(number)?;
        if !found.input {
            return Err((number, PinProblem::NotInput));
        }
        // An open input then reads as inactive.
        let pull = match active {
            Level::Low if found.pull_up => Pull::Up,
            Level::High if found.pull_down => Pull::Down,
            _ => Pull::None,
        };
        let input = setup.inputs.entry(number).or_insert(InputSetup {
            pin: number,
            pull,
            debounce_us,
            chaos: None,
        });
        input.debounce_us = input.debounce_us.min(debounce_us);
        input.chaos = input.chaos.or(chaos.then_some(active));
    }
    let relays: Vec<u8> = config
        .lanes
        .iter()
        .filter_map(|lane| lane.power.map(|power| power.number))
        .collect();
    let every_on = vec![true; config.lanes.len()];
    for (output, _) in config.switched_outputs(&every_on, Lights::default()) {
        let number = output.number;
        let found = pin(number)?;
        if !found.output {
            return Err((number, PinProblem::NotOutput));
        }
        if setup.inputs.contains_key(&number) {
            return Err((number, PinProblem::Twice));
        }
        setup.outputs.insert(
            number,
            OutputSetup {
                pin: number,
                off: off_level(output.on),
                chaos: relays.contains(&number),
            },
        );
    }
    let used = setup.modes();
    for (number, mode) in extra_pins(config, pins, &used)? {
        match mode {
            PinMode::Input(pull) => {
                setup.inputs.insert(
                    number,
                    InputSetup {
                        pin: number,
                        pull,
                        debounce_us: SENSOR_DEBOUNCE_US,
                        chaos: None,
                    },
                );
            }
            PinMode::Output => {
                setup.outputs.insert(
                    number,
                    OutputSetup {
                        pin: number,
                        off: Level::Low,
                        chaos: false,
                    },
                );
            }
            PinMode::Off => {}
        }
    }
    Ok(setup)
}

/// The pins set up beside the wiring, as it asks (`WiringConfig::pin_setup`),
/// leaving out those the wiring uses itself.
fn extra_pins(
    config: &WiringConfig,
    pins: &[Pin],
    used: &BTreeMap<u8, PinMode>,
) -> Result<BTreeMap<u8, PinMode>, (u8, PinProblem)> {
    let free = |pin: &u8| !used.contains_key(pin);
    match &config.pin_setup {
        PinSetup::Wiring => Ok(BTreeMap::new()),
        PinSetup::Every => Ok(pins
            .iter()
            .filter(|pin| free(&pin.id))
            .filter_map(|pin| {
                let mode = if pin.input {
                    PinMode::Input(if pin.pull_up { Pull::Up } else { Pull::None })
                } else if pin.output {
                    PinMode::Output
                } else {
                    return None;
                };
                Some((pin.id, mode))
            })
            .collect()),
        PinSetup::Chosen(chosen) => {
            let mut extra = BTreeMap::new();
            for (&number, &mode) in chosen.iter().filter(|(number, _)| free(number)) {
                let problem = |problem| Err((number, problem));
                let Some(pin) = pins.iter().find(|pin| pin.id == number) else {
                    return problem(PinProblem::NoSuchPin);
                };
                match mode {
                    PinMode::Off => continue,
                    PinMode::Input(_) if !pin.input => return problem(PinProblem::NotInput),
                    PinMode::Input(Pull::Up) if !pin.pull_up => return problem(PinProblem::NoPull),
                    PinMode::Input(Pull::Down) if !pin.pull_down => {
                        return problem(PinProblem::NoPull);
                    }
                    PinMode::Output if !pin.output => return problem(PinProblem::NotOutput),
                    PinMode::Input(_) | PinMode::Output => {}
                }
                extra.insert(number, mode);
            }
            Ok(extra)
        }
    }
}

#[cfg(test)]
mod tests {
    use slotpilot_cc_wiring::{ChaosButton, LaneConfig, Output, StartLightOutputs};

    use super::*;
    use crate::message::valid_token;

    fn pins() -> Vec<Pin> {
        (1..=8)
            .map(|id| Pin {
                id,
                label: format!("P{id}"),
                input: true,
                output: true,
                pull_up: true,
                pull_down: true,
            })
            .collect()
    }

    fn low(number: u8) -> Input {
        Input {
            number,
            active: Level::Low,
        }
    }

    /// Two lanes with sensors on 1 and 2, relays on 3 and 4 (on at high),
    /// a chaos button on 5 and a red lamp on 6.
    fn config() -> WiringConfig {
        let lane = |sensor, relay| {
            LaneConfig::new(
                low(sensor),
                Some(Output {
                    number: relay,
                    on: Level::High,
                }),
            )
        };
        let mut config = WiringConfig::new(vec![lane(1, 3), lane(2, 4)]);
        config.chaos_buttons = vec![ChaosButton {
            input: low(5),
            lane: None,
            switch: false,
        }];
        config.start_lights = vec![StartLightOutputs {
            red: vec![Output {
                number: 6,
                on: Level::Low,
            }],
            green: None,
            yellow: None,
            ..StartLightOutputs::default()
        }];
        config
    }

    fn texts(setup: &Setup) -> Vec<String> {
        setup
            .lines()
            .iter()
            .map(|line| line.words().join(" "))
            .collect()
    }

    #[test]
    fn the_wiring_becomes_a_configuration() {
        let setup = plan(&config(), &pins()).unwrap();
        assert_eq!(
            texts(&setup),
            [
                "CFG IN 1 pull=up debounce=500",
                "CFG IN 2 pull=up debounce=500",
                "CFG IN 5 pull=up debounce=20000 chaos=L",
                "CFG OUT 3 off=L",
                "CFG OUT 4 off=L",
                "CFG OUT 6 off=H chaos=0",
            ]
        );
        assert_eq!(setup.chaos_inputs().collect::<Vec<_>>(), [(5, Level::Low)]);
    }

    #[test]
    fn a_start_button_is_a_plain_input() {
        let mut config = config();
        config.start_buttons = vec![low(7)];
        let setup = plan(&config, &pins()).unwrap();
        assert!(
            texts(&setup).contains(&"CFG IN 7 pull=up debounce=20000".to_owned()),
            "{:?}",
            texts(&setup)
        );
        // The device cuts the power by itself only for the chaos button.
        assert_eq!(setup.chaos_inputs().collect::<Vec<_>>(), [(5, Level::Low)]);
        let id = plan(&self::config(), &pins()).unwrap().id();
        assert_ne!(setup.id(), id);
    }

    #[test]
    fn an_input_with_several_roles_keeps_what_each_needs() {
        let line = |config: &WiringConfig, pin: u8| {
            let setup = plan(config, &pins()).unwrap();
            texts(&setup)
                .into_iter()
                .find(|line| line.starts_with(&format!("CFG IN {pin} ")))
                .unwrap()
        };
        // The chaos button is also a start and a ready button.
        let mut buttons = config();
        buttons.start_buttons = vec![low(5)];
        buttons.ready_buttons = vec![slotpilot_cc_wiring::ReadyButton {
            input: low(5),
            lane: 0,
        }];
        assert_eq!(line(&buttons, 5), "CFG IN 5 pull=up debounce=20000 chaos=L");
        assert_eq!(
            plan(&buttons, &pins()).unwrap().id(),
            plan(&config(), &pins()).unwrap().id(),
            "nothing new for the device"
        );
        // A sensor that is a chaos and a start button too.
        let mut sensor = config();
        sensor.chaos_buttons[0].input = low(1);
        sensor.start_buttons = vec![low(1)];
        assert_eq!(line(&sensor, 1), "CFG IN 1 pull=up debounce=500 chaos=L");
        // Active at different levels: pulled for the first role.
        sensor.chaos_buttons[0].input.active = Level::High;
        assert_eq!(line(&sensor, 1), "CFG IN 1 pull=up debounce=500 chaos=H");
        // Start/finish is the exit of the refuel zone.
        let mut zone = config();
        zone.lanes[0].refuel = Some(slotpilot_cc_wiring::RefuelInputs::Zone {
            entry: low(7),
            exit: low(1),
        });
        assert_eq!(line(&zone, 1), "CFG IN 1 pull=up debounce=500");
    }

    #[test]
    fn a_ready_button_is_a_plain_input() {
        let mut config = config();
        config.ready_buttons = vec![slotpilot_cc_wiring::ReadyButton {
            input: low(7),
            lane: 0,
        }];
        let setup = plan(&config, &pins()).unwrap();
        assert!(
            texts(&setup).contains(&"CFG IN 7 pull=up debounce=20000".to_owned()),
            "{:?}",
            texts(&setup)
        );
        assert_eq!(setup.chaos_inputs().collect::<Vec<_>>(), [(5, Level::Low)]);
        assert_ne!(setup.id(), plan(&self::config(), &pins()).unwrap().id());
    }

    #[test]
    fn the_same_wiring_gives_the_same_id() {
        let setup = plan(&config(), &pins()).unwrap();
        let id = setup.id();
        assert!(is_ours(&id) && valid_token(&id), "{id}");
        assert_eq!(id, plan(&config(), &pins()).unwrap().id());
        let mut other = config();
        other.chaos_buttons.clear();
        assert_ne!(id, plan(&other, &pins()).unwrap().id());
        assert!(!is_ours("club2"));
    }

    #[test]
    fn pins_the_device_lacks_are_refused() {
        let few: Vec<Pin> = pins().into_iter().take(4).collect();
        assert_eq!(plan(&config(), &few), Err((5, PinProblem::NoSuchPin)));
        let mut inputs_only = pins();
        inputs_only[2].output = false;
        assert_eq!(
            plan(&config(), &inputs_only),
            Err((3, PinProblem::NotOutput))
        );
    }

    #[test]
    fn extra_pins_are_set_up_as_asked() {
        let mut config = WiringConfig::new(Vec::new());
        config.pin_setup = PinSetup::Chosen(
            [(2, PinMode::Output), (3, PinMode::Input(Pull::Down))]
                .into_iter()
                .collect(),
        );
        assert_eq!(
            texts(&plan(&config, &pins()).unwrap()),
            ["CFG IN 3 pull=down debounce=500", "CFG OUT 2 off=L chaos=0"]
        );
        config.pin_setup = PinSetup::Every;
        assert_eq!(plan(&config, &pins()).unwrap().inputs.len(), 8);
    }
}
