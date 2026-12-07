//! Which controller inputs and outputs belong to which lane.

use std::time::Duration;

use crate::protocol::Board;

/// Most lanes a track can have.
pub const MAX_LANES: usize = 8;

/// An electrical level on an input or output pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Pulled to ground; reads as 0.
    Low,
    /// Open or driven high; reads as 1.
    High,
}

/// A controller input and the level at which it counts as active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Input {
    /// Input number, counting from 1.
    pub number: u8,
    /// Level of an active input, e.g. [`Level::Low`] for a sensor that
    /// pulls the input to ground while a car is over it.
    pub active: Level,
}

impl Input {
    /// Whether this input is active in the input state `inputs`.
    pub fn is_active(self, inputs: u64) -> bool {
        let high = (inputs >> (self.number - 1)) & 1 == 1;
        high == (self.active == Level::High)
    }
}

/// A controller output and the level that switches its load on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Output {
    /// Output number, counting from 1.
    pub number: u8,
    /// Level that turns the load on, e.g. the track power through a relay.
    pub on: Level,
}

/// The inputs and outputs of one lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaneConfig {
    /// The start/finish sensor, which is also the refuel point unless
    /// `refuel` names one of its own.
    pub sensor: Input,
    /// The relay that switches the lane's track power, if wired.
    pub power: Option<Output>,
    /// The lane's refuel point apart from start/finish, if it has one.
    pub refuel: Option<RefuelInputs>,
}

/// The inputs of a refuel point apart from start/finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefuelInputs {
    /// A sensor the car stands over while it refuels.
    Sensor(Input),
    /// A refuel zone: the car is in it from passing the entry sensor
    /// until passing the exit sensor.
    Zone { entry: Input, exit: Input },
}

impl RefuelInputs {
    /// The inputs it uses.
    pub fn inputs(self) -> Vec<Input> {
        match self {
            RefuelInputs::Sensor(input) => vec![input],
            RefuelInputs::Zone { entry, exit } => vec![entry, exit],
        }
    }
}

/// A chaos button: its input and the lane whose driver presses it, or
/// `None` for one that belongs to no lane, e.g. a marshal's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChaosButton {
    pub input: Input,
    /// Counting from 0.
    pub lane: Option<usize>,
}

/// How the track is wired to the controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyConfig {
    /// One entry per lane, in lane order.
    pub lanes: Vec<LaneConfig>,
    /// The chaos buttons, numbered by their position in this list.
    pub chaos_buttons: Vec<ChaosButton>,
    /// Length of one controller clock tick.
    pub tick: Duration,
}

/// The nominal length of one controller clock tick.
pub const DEFAULT_TICK: Duration = Duration::from_millis(1);

impl LegacyConfig {
    /// A configuration with the given lanes, no chaos buttons and the
    /// nominal tick length.
    pub fn new(lanes: Vec<LaneConfig>) -> LegacyConfig {
        LegacyConfig {
            lanes,
            chaos_buttons: Vec::new(),
            tick: DEFAULT_TICK,
        }
    }

    /// Checks the configuration against the board the controller reports.
    pub fn validate(&self, board: Board) -> Result<(), ConfigError> {
        if self.lanes.len() > MAX_LANES {
            return Err(ConfigError::TooManyLanes);
        }
        if self.tick.is_zero() {
            return Err(ConfigError::ZeroTick);
        }
        let inputs = self
            .lanes
            .iter()
            .flat_map(|lane| {
                std::iter::once(lane.sensor).chain(lane.refuel.into_iter().flat_map(|r| r.inputs()))
            })
            .chain(self.chaos_buttons.iter().map(|button| button.input));
        for input in inputs {
            if input.number == 0 || input.number > board.inputs() {
                return Err(ConfigError::NoSuchInput(input.number));
            }
        }
        let lanes = self.lanes.len();
        if let Some(lane) = self
            .chaos_buttons
            .iter()
            .filter_map(|button| button.lane)
            .find(|&lane| lane >= lanes)
        {
            return Err(ConfigError::NoSuchLane(lane));
        }
        for output in self.lanes.iter().filter_map(|lane| lane.power) {
            if output.number == 0 || output.number > board.outputs() {
                return Err(ConfigError::NoSuchOutput(output.number));
            }
        }
        Ok(())
    }

    /// The output mask that switches each lane's power as in `power`
    /// (indexed by lane; missing entries mean off). Outputs not used for
    /// lane power stay low.
    pub fn output_mask(&self, power: &[bool]) -> u16 {
        let mut mask = 0;
        for (lane, config) in self.lanes.iter().enumerate() {
            let Some(output) = config.power else {
                continue;
            };
            let on = power.get(lane).copied().unwrap_or(false);
            if on == (output.on == Level::High) {
                mask |= 1 << (output.number - 1);
            }
        }
        mask
    }
}

/// Why a configuration does not fit the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    TooManyLanes,
    ZeroTick,
    /// The board has no input with this number.
    NoSuchInput(u8),
    /// The board has no output with this number.
    NoSuchOutput(u8),
    /// A chaos button belongs to a lane past the last (counting from 0).
    NoSuchLane(usize),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::TooManyLanes => write!(f, "more than {MAX_LANES} lanes"),
            ConfigError::ZeroTick => write!(f, "the clock tick must not be zero"),
            ConfigError::NoSuchInput(n) => write!(f, "the controller has no input {n}"),
            ConfigError::NoSuchOutput(n) => write!(f, "the controller has no output {n}"),
            ConfigError::NoSuchLane(n) => write!(
                f,
                "a chaos button belongs to lane {}, which does not exist",
                n + 1
            ),
        }
    }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn low(number: u8) -> Input {
        Input {
            number,
            active: Level::Low,
        }
    }

    fn lane(sensor: u8, relay: Option<(u8, Level)>) -> LaneConfig {
        LaneConfig {
            sensor: low(sensor),
            power: relay.map(|(number, on)| Output { number, on }),
            refuel: None,
        }
    }

    #[test]
    fn input_numbers_count_from_one() {
        assert!(low(1).is_active(!0b01));
        assert!(!low(1).is_active(0b01));
        assert!(low(2).is_active(0b01));
    }

    #[test]
    fn active_high_inputs_are_active_when_set() {
        let input = Input {
            number: 32,
            active: Level::High,
        };
        assert!(input.is_active(1 << 31));
        assert!(!input.is_active(0));
    }

    #[test]
    fn output_mask_follows_power_and_polarity() {
        let config = LegacyConfig::new(vec![
            lane(1, Some((3, Level::High))),
            lane(2, Some((4, Level::Low))),
        ]);
        assert_eq!(config.output_mask(&[true, true]), 0b0100);
        assert_eq!(config.output_mask(&[false, false]), 0b1000);
        assert_eq!(config.output_mask(&[true, false]), 0b1100);
        assert_eq!(config.output_mask(&[]), 0b1000);
    }

    #[test]
    fn lanes_without_relay_leave_the_mask_alone() {
        let config = LegacyConfig::new(vec![lane(1, None)]);
        assert_eq!(config.output_mask(&[true]), 0);
    }

    #[test]
    fn accepts_a_config_that_fits_the_board() {
        let mut config = LegacyConfig::new(vec![
            lane(1, Some((3, Level::High))),
            lane(32, Some((15, Level::High))),
        ]);
        config.chaos_buttons = vec![
            ChaosButton {
                input: low(5),
                lane: Some(1),
            },
            ChaosButton {
                input: low(6),
                lane: None,
            },
        ];
        assert_eq!(config.validate(Board::Inputs32Outputs15), Ok(()));
        config.chaos_buttons[0].lane = Some(2);
        assert_eq!(
            config.validate(Board::Inputs32Outputs15),
            Err(ConfigError::NoSuchLane(2))
        );
    }

    #[test]
    fn rejects_inputs_the_board_does_not_have() {
        let config = LegacyConfig::new(vec![lane(33, None)]);
        assert_eq!(
            config.validate(Board::Inputs32Outputs15),
            Err(ConfigError::NoSuchInput(33))
        );
        assert_eq!(config.validate(Board::Inputs47), Ok(()));
        let config = LegacyConfig::new(vec![lane(0, None)]);
        assert_eq!(
            config.validate(Board::Inputs47),
            Err(ConfigError::NoSuchInput(0))
        );
    }

    #[test]
    fn rejects_refuel_inputs_the_board_does_not_have() {
        let mut config = LegacyConfig::new(vec![lane(1, None)]);
        config.lanes[0].refuel = Some(RefuelInputs::Sensor(low(40)));
        assert_eq!(
            config.validate(Board::Inputs32Outputs15),
            Err(ConfigError::NoSuchInput(40))
        );
        config.lanes[0].refuel = Some(RefuelInputs::Zone {
            entry: low(2),
            exit: low(33),
        });
        assert_eq!(
            config.validate(Board::Inputs32Outputs15),
            Err(ConfigError::NoSuchInput(33))
        );
        assert_eq!(config.validate(Board::Inputs47), Ok(()));
    }

    #[test]
    fn rejects_chaos_buttons_the_board_does_not_have() {
        let mut config = LegacyConfig::new(vec![]);
        config.chaos_buttons = vec![ChaosButton {
            input: low(48),
            lane: None,
        }];
        assert_eq!(
            config.validate(Board::Inputs47),
            Err(ConfigError::NoSuchInput(48))
        );
    }

    #[test]
    fn rejects_outputs_the_board_does_not_have() {
        let config = LegacyConfig::new(vec![lane(1, Some((16, Level::High)))]);
        assert_eq!(
            config.validate(Board::Inputs32Outputs15),
            Err(ConfigError::NoSuchOutput(16))
        );
        let config = LegacyConfig::new(vec![lane(1, Some((1, Level::High)))]);
        assert_eq!(
            config.validate(Board::Inputs47),
            Err(ConfigError::NoSuchOutput(1))
        );
    }

    #[test]
    fn rejects_more_than_eight_lanes() {
        let config = LegacyConfig::new((1..=9).map(|n| lane(n, None)).collect());
        assert_eq!(
            config.validate(Board::Inputs32Outputs15),
            Err(ConfigError::TooManyLanes)
        );
    }

    #[test]
    fn rejects_a_zero_tick() {
        let mut config = LegacyConfig::new(vec![]);
        config.tick = Duration::ZERO;
        assert_eq!(
            config.validate(Board::Inputs32Outputs15),
            Err(ConfigError::ZeroTick)
        );
    }
}
