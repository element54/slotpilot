//! Which controller inputs and outputs belong to which lane.

use std::collections::BTreeMap;
use std::time::Duration;

use slotpilot_cc::{Features, LightType, Lights};

pub use slotpilot_core::MAX_LANES;
use slotpilot_core::start_lights::{DRAG_AMBERS, RED_LIGHTS};

/// An electrical level on an input or output pin.
///
/// The runtime pin types (`Level`, [`Input`], [`Output`]) are kept apart
/// from the file format's in `slotpilot-store` on purpose: these have no
/// serde and no file format to follow; the server maps one to the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Pulled to ground; reads as 0.
    Low,
    /// Open or driven high; reads as 1.
    High,
}

/// The levels of a controller's inputs, input `n` as bit `n - 1`, set for
/// high: room for inputs 1 to 128.
pub type Inputs = u128;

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
    pub fn is_active(self, inputs: Inputs) -> bool {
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

/// The inputs and outputs of one lane on one controller. `Default` has
/// none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LaneConfig {
    /// The start/finish sensor, which is also the refuel point unless
    /// `refuel` names one of its own. `None` for a lane whose sensor is not
    /// on this controller, e.g. one whose relay is all it has here: such a
    /// lane makes no passes.
    pub sensor: Option<Input>,
    /// The relay that switches the lane's track power, if wired.
    pub power: Option<Output>,
    /// The lane's refuel point apart from start/finish, if it has one.
    pub refuel: Option<RefuelInputs>,
    /// The timing points between start/finish and start/finish, in the
    /// direction of travel: entry `n - 1` is timing point `n`, `None` for
    /// one that is not on this controller (the track has it on another
    /// device), so the others keep their numbers.
    pub timing_points: Vec<Option<Input>>,
    /// The lane's speed trap, if it has one of its own.
    pub speed_trap: Option<SpeedTrapInputs>,
}

impl LaneConfig {
    /// A lane with only a start/finish sensor and maybe a relay.
    pub fn new(sensor: Input, power: Option<Output>) -> LaneConfig {
        LaneConfig {
            sensor: Some(sensor),
            power,
            refuel: None,
            timing_points: Vec::new(),
            speed_trap: None,
        }
    }

    /// Every input the lane uses.
    pub fn inputs(&self) -> impl Iterator<Item = Input> + '_ {
        self.sensor
            .into_iter()
            .chain(self.refuel.into_iter().flat_map(|r| r.inputs()))
            .chain(self.timing_points.iter().flatten().copied())
            .chain(self.speed_trap.into_iter().flat_map(|t| [t.entry, t.exit]))
    }
}

/// The two sensors of a speed trap, in the direction of travel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeedTrapInputs {
    pub entry: Input,
    pub exit: Input,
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

/// A chaos button or switch: its input and the lane whose driver presses
/// it, or `None` for one that belongs to no lane, e.g. a marshal's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChaosButton {
    pub input: Input,
    /// Counting from 0.
    pub lane: Option<usize>,
    /// A switch that stays on until switched off, rather than a button:
    /// reported on and off, and at the first sample if it is on.
    pub switch: bool,
}

/// A lane's ready button: its input and the lane (counting from 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadyButton {
    pub input: Input,
    pub lane: usize,
}

/// The outputs of one start light wired to the controller; each lamp is
/// optional. It shows the [`Lamps`](slotpilot_cc::Lamps) of its type.
/// `Default` is a five-light start light without lamps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartLightOutputs {
    pub light_type: LightType,
    /// The reds, red `n` lit by bit `n` of the lamps' reds. A five-light
    /// start light's come on in this order: with fewer than five, red `n`
    /// comes on with the `n`-th red of the countdown and the last stays on
    /// until the start.
    pub red: Vec<Output>,
    pub yellow: Option<Output>,
    /// A drag tree's ambers, amber `n` lit by bit `n` of the lamps' ambers.
    pub ambers: Vec<Output>,
    pub green: Option<Output>,
}

impl Default for StartLightOutputs {
    fn default() -> Self {
        StartLightOutputs {
            light_type: LightType::F1,
            red: Vec::new(),
            yellow: None,
            ambers: Vec::new(),
            green: None,
        }
    }
}

/// Whether bit `index` of `mask` is set; none past the eighth.
fn bit(mask: u8, index: usize) -> bool {
    index < 8 && mask & (1 << index) != 0
}

impl StartLightOutputs {
    /// Each output with whether it is on for `lights`.
    fn switched(&self, lights: Lights) -> impl Iterator<Item = (Output, bool)> + '_ {
        let lamps = lights.of(self.light_type);
        let red = self
            .red
            .iter()
            .enumerate()
            .map(move |(index, output)| (*output, bit(lamps.red, index)));
        let ambers = self
            .ambers
            .iter()
            .enumerate()
            .map(move |(index, output)| (*output, bit(lamps.ambers, index)));
        red.chain(self.green.map(|output| (output, lamps.green)))
            .chain(self.yellow.map(|output| (output, lamps.yellow)))
            .chain(ambers)
    }

    /// Whether it has any lamp.
    fn has_lamps(&self) -> bool {
        !self.red.is_empty()
            || self.green.is_some()
            || self.yellow.is_some()
            || !self.ambers.is_empty()
    }
}

/// A start light of addressable LEDs, on a device of its own that has
/// nothing else (Adalight): which lamps each LED belongs to, how bright
/// they shine and how fast the device is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedLight {
    /// It shows the lamps of this type.
    pub light_type: LightType,
    /// The lamps of every LED, in the order the LEDs are wired.
    pub leds: Vec<LedLamps>,
    /// In percent of full brightness, 1 to 100.
    pub brightness: u8,
    /// The serial port's speed, in baud.
    pub baud: u32,
    /// The device runs WLED and is moved to `baud` when connecting.
    pub switch_wled: bool,
}

/// The lamps an LED belongs to: it shines while any of them is lit.
/// `Default` is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LedLamps {
    /// The reds, a five-light start light's in the order they come on.
    pub red: [bool; RED_LIGHTS as usize],
    pub green: bool,
    pub yellow: bool,
    /// A drag tree's ambers, top down.
    pub ambers: [bool; DRAG_AMBERS as usize],
}

/// How the track is wired to the controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WiringConfig {
    /// One entry per lane, in lane order.
    pub lanes: Vec<LaneConfig>,
    /// The chaos buttons, numbered by their position in this list.
    pub chaos_buttons: Vec<ChaosButton>,
    /// The start buttons, numbered by their position in this list: plain
    /// inputs, never chaos inputs of the device.
    pub start_buttons: Vec<Input>,
    /// How long a start button must be held before it fires.
    pub start_hold: Duration,
    /// The lanes' ready buttons, numbered by their position in this list:
    /// plain inputs, never chaos inputs of the device.
    pub ready_buttons: Vec<ReadyButton>,
    /// The start lights wired to the controller, each showing the lamps
    /// of its type; empty without any.
    pub start_lights: Vec<StartLightOutputs>,
    /// Length of one controller clock tick. Only the Arduino Due's clock is
    /// set by it; the USB box's clock runs at a rate of its own.
    pub tick: Duration,
    /// The pins set up beside the lanes, for a controller whose pins are
    /// configured (OSRP), as a connector test asks; the Cockpit-XP
    /// controllers' pins are what they are.
    pub pin_setup: PinSetup,
    /// The device is an LED start light; it then has no pins, lanes or
    /// lamps on outputs.
    pub led_light: Option<LedLight>,
}

/// A pull resistor on an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pull {
    None,
    Up,
    Down,
}

/// What a pin is set up as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinMode {
    /// Not set up: left as the controller leaves it.
    Off,
    Input(Pull),
    /// An output, low unless set directly.
    Output,
}

/// The pins a controller sets up beside the lanes' wiring.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PinSetup {
    /// Only what the wiring uses: a race.
    #[default]
    Wiring,
    /// Every pin as what it can be: an input if it can be one, pulled up
    /// if it can be, else an output. An input drives nothing, so whatever
    /// is wired to a pin comes to no harm.
    Every,
    /// Each pin as given; one not given is off.
    Chosen(BTreeMap<u8, PinMode>),
}

/// The nominal length of one controller clock tick.
pub const DEFAULT_TICK: Duration = Duration::from_millis(1);

/// How long a start button is held before it fires, unless the wiring
/// says otherwise.
pub const DEFAULT_START_HOLD: Duration = Duration::from_secs(1);

impl WiringConfig {
    /// What the controller can do with this wiring: relays, start light
    /// lamps, refuel points, timing points, speed traps and chaos inputs as
    /// wired.
    pub fn features(&self) -> Features {
        Features {
            lane_power: self.lanes.iter().any(|lane| lane.power.is_some()),
            halts: false,
            start_lights: self.led_light.is_some()
                || self.start_lights.iter().any(StartLightOutputs::has_lamps),
            own_start_lights: false,
            sectors: self
                .lanes
                .iter()
                .any(|lane| lane.timing_points.iter().any(Option::is_some)),
            speed_trap: self.lanes.iter().any(|lane| lane.speed_trap.is_some()),
            refuel_points: self.lanes.iter().any(|lane| lane.refuel.is_some()),
            chaos: !self.chaos_buttons.is_empty(),
        }
    }

    /// A configuration with the given lanes, no chaos, start or ready
    /// buttons and
    /// the nominal tick length.
    pub fn new(lanes: Vec<LaneConfig>) -> WiringConfig {
        WiringConfig {
            lanes,
            chaos_buttons: Vec::new(),
            start_buttons: Vec::new(),
            start_hold: DEFAULT_START_HOLD,
            ready_buttons: Vec::new(),
            start_lights: Vec::new(),
            tick: DEFAULT_TICK,
            pin_setup: PinSetup::Wiring,
            led_light: None,
        }
    }

    /// Checks the configuration against a controller with `input_count`
    /// inputs and `output_count` outputs.
    pub fn validate(&self, input_count: u8, output_count: u8) -> Result<(), ConfigError> {
        if self.lanes.len() > MAX_LANES {
            return Err(ConfigError::TooManyLanes);
        }
        if self.tick.is_zero() {
            return Err(ConfigError::ZeroTick);
        }
        for input in self.inputs() {
            if input.number == 0 || input.number > input_count {
                return Err(ConfigError::NoSuchInput(input.number));
            }
        }
        let lanes = self.lanes.len();
        if let Some(lane) = self
            .chaos_buttons
            .iter()
            .filter_map(|button| button.lane)
            .chain(self.ready_buttons.iter().map(|button| button.lane))
            .find(|&lane| lane >= lanes)
        {
            return Err(ConfigError::NoSuchLane(lane));
        }
        for (output, _) in self.switched_outputs(&[], Lights::default()) {
            if output.number == 0 || output.number > output_count {
                return Err(ConfigError::NoSuchOutput(output.number));
            }
        }
        // Lanes may share a relay, switched on at one level; a lamp has an
        // output of its own.
        let relays: Vec<Output> = self.lanes.iter().filter_map(|lane| lane.power).collect();
        for (index, relay) in relays.iter().enumerate() {
            if relays[..index]
                .iter()
                .any(|other| other.number == relay.number && other.on != relay.on)
            {
                return Err(ConfigError::RelayLevels(relay.number));
            }
        }
        let mut used: std::collections::BTreeSet<u8> = self
            .lanes
            .iter()
            .filter_map(|lane| lane.power.map(|output| output.number))
            .collect();
        let lamps = self
            .start_lights
            .iter()
            .flat_map(|light| light.switched(Lights::default()));
        for (output, _) in lamps {
            if !used.insert(output.number) {
                return Err(ConfigError::OutputTwice(output.number));
            }
        }
        Ok(())
    }

    /// Every wired input: the lanes', then the chaos buttons', the start
    /// buttons' and the ready buttons'.
    pub fn inputs(&self) -> impl Iterator<Item = Input> + '_ {
        self.lanes
            .iter()
            .flat_map(LaneConfig::inputs)
            .chain(self.chaos_buttons.iter().map(|button| button.input))
            .chain(self.start_buttons.iter().copied())
            .chain(self.ready_buttons.iter().map(|button| button.input))
    }

    /// Every wired output with whether its load is on, to switch each
    /// lane's power as in `power` (indexed by lane; missing entries mean
    /// off) and show `lights` on every start light.
    pub fn switched_outputs(&self, power: &[bool], lights: Lights) -> Vec<(Output, bool)> {
        let relays = self.lanes.iter().enumerate().filter_map(|(lane, config)| {
            let on = power.get(lane).copied().unwrap_or(false);
            config.power.map(|output| (output, on))
        });
        let lamps = self
            .start_lights
            .iter()
            .flat_map(move |light| light.switched(lights));
        relays.chain(lamps).collect()
    }

    /// The output mask that switches each lane's power as in `power`
    /// (indexed by lane; missing entries mean off) and shows `lights` on
    /// the start lights. Outputs used for neither stay low.
    pub fn output_mask(&self, power: &[bool], lights: Lights) -> u16 {
        self.switched_outputs(power, lights)
            .into_iter()
            .filter(|(output, on)| *on == (output.on == Level::High))
            .fold(0, |mask, (output, _)| mask | 1 << (output.number - 1))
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
    /// A start light lamp is wired to this output, and another lamp or a
    /// relay too.
    OutputTwice(u8),
    /// Lanes share the relay on this output but switch it on at different
    /// levels.
    RelayLevels(u8),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::TooManyLanes => write!(f, "more than {MAX_LANES} lanes"),
            ConfigError::ZeroTick => write!(f, "the clock tick must not be zero"),
            ConfigError::NoSuchInput(n) => write!(f, "the controller has no input {n}"),
            ConfigError::NoSuchOutput(n) => write!(f, "the controller has no output {n}"),
            ConfigError::OutputTwice(n) => {
                write!(f, "output {n} is wired to a lamp and another load")
            }
            ConfigError::RelayLevels(n) => {
                write!(f, "lanes share the relay on output {n} at different levels")
            }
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
    use slotpilot_cc::Lamps;

    fn low(number: u8) -> Input {
        Input {
            number,
            active: Level::Low,
        }
    }

    fn lane(sensor: u8, relay: Option<(u8, Level)>) -> LaneConfig {
        LaneConfig::new(low(sensor), relay.map(|(number, on)| Output { number, on }))
    }

    #[test]
    fn the_wiring_gives_the_features() {
        let bare = WiringConfig::new(vec![lane(1, None), lane(2, None)]);
        assert_eq!(bare.features(), Features::default());
        let mut wired = WiringConfig::new(vec![
            lane(1, Some((3, Level::High))),
            LaneConfig {
                refuel: Some(RefuelInputs::Sensor(low(5))),
                ..lane(2, None)
            },
        ]);
        wired.chaos_buttons = vec![ChaosButton {
            input: low(6),
            lane: None,
            switch: true,
        }];
        wired.start_lights = vec![StartLightOutputs {
            green: Some(Output {
                number: 4,
                on: Level::High,
            }),
            ..StartLightOutputs::default()
        }];
        assert_eq!(
            wired.features(),
            Features {
                lane_power: true,
                halts: false,
                start_lights: true,
                own_start_lights: false,
                sectors: false,
                speed_trap: false,
                refuel_points: true,
                chaos: true,
            }
        );
        let elsewhere = WiringConfig::new(vec![LaneConfig {
            timing_points: vec![None],
            ..lane(1, None)
        }]);
        assert!(!elsewhere.features().sectors, "no timing point here");
        assert_eq!(elsewhere.lanes[0].inputs().count(), 1);
        let timed = WiringConfig::new(vec![LaneConfig {
            timing_points: vec![None, Some(low(7))],
            speed_trap: Some(SpeedTrapInputs {
                entry: low(8),
                exit: low(9),
            }),
            ..lane(1, None)
        }]);
        assert!(timed.features().sectors);
        assert!(timed.features().speed_trap);
    }

    #[test]
    fn rejects_timing_points_and_traps_the_board_does_not_have() {
        let mut config = WiringConfig::new(vec![lane(1, None)]);
        config.lanes[0].timing_points = vec![Some(low(2)), None, Some(low(17))];
        assert_eq!(config.validate(16, 0), Err(ConfigError::NoSuchInput(17)));
        config.lanes[0].timing_points = vec![Some(low(2)), None];
        config.lanes[0].speed_trap = Some(SpeedTrapInputs {
            entry: low(3),
            exit: low(20),
        });
        assert_eq!(config.validate(16, 0), Err(ConfigError::NoSuchInput(20)));
        assert_eq!(config.validate(32, 0), Ok(()));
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
        let config = WiringConfig::new(vec![
            lane(1, Some((3, Level::High))),
            lane(2, Some((4, Level::Low))),
        ]);
        assert_eq!(config.output_mask(&[true, true], Lights::default()), 0b0100);
        assert_eq!(
            config.output_mask(&[false, false], Lights::default()),
            0b1000
        );
        assert_eq!(
            config.output_mask(&[true, false], Lights::default()),
            0b1100
        );
        assert_eq!(config.output_mask(&[], Lights::default()), 0b1000);
    }

    fn high(number: u8) -> Output {
        Output {
            number,
            on: Level::High,
        }
    }

    fn lights(red: u8, green: bool, yellow: bool) -> Lights {
        Lights::f1(red, green, yellow)
    }

    #[test]
    fn output_mask_shows_the_start_lights() {
        let mut config = WiringConfig::new(vec![lane(1, Some((1, Level::High)))]);
        config.start_lights = vec![StartLightOutputs {
            red: vec![high(2), high(3), high(4), high(5), high(6)],
            green: Some(high(7)),
            yellow: Some(Output {
                number: 8,
                on: Level::Low,
            }),
            ..StartLightOutputs::default()
        }];
        // Yellow is on when its output is low.
        let off = 0b1000_0000;
        assert_eq!(config.output_mask(&[false], lights(0, false, false)), off);
        assert_eq!(
            config.output_mask(&[false], lights(1, false, false)),
            off | 0b10
        );
        assert_eq!(
            config.output_mask(&[true], lights(5, false, false)),
            off | 0b11_1111
        );
        assert_eq!(
            config.output_mask(&[true], lights(0, true, false)),
            off | 0b100_0001
        );
        assert_eq!(config.output_mask(&[false], lights(0, false, true)), 0);
    }

    #[test]
    fn fewer_red_lights_come_on_in_turn_and_stay_until_the_start() {
        let mut config = WiringConfig::new(vec![]);
        config.start_lights = vec![StartLightOutputs {
            red: vec![high(1), high(2)],
            ..StartLightOutputs::default()
        }];
        let mask = |red| config.output_mask(&[], lights(red, false, false));
        assert_eq!(mask(0), 0b00);
        assert_eq!(mask(1), 0b01);
        assert_eq!(mask(2), 0b11);
        assert_eq!(mask(5), 0b11);
    }

    #[test]
    fn rejects_start_lights_the_board_does_not_have() {
        let mut config = WiringConfig::new(vec![]);
        config.start_lights = vec![StartLightOutputs {
            green: Some(high(9)),
            ..StartLightOutputs::default()
        }];
        assert_eq!(config.validate(16, 8), Err(ConfigError::NoSuchOutput(9)));
        assert_eq!(config.validate(16, 16), Ok(()));
        config.start_lights[0].red = vec![high(0)];
        assert_eq!(config.validate(16, 16), Err(ConfigError::NoSuchOutput(0)));
    }

    #[test]
    fn switched_outputs_name_each_load_on_or_off() {
        let mut config = WiringConfig::new(vec![
            lane(1, Some((20, Level::High))),
            lane(2, None),
            lane(3, Some((21, Level::Low))),
        ]);
        config.start_lights = vec![StartLightOutputs {
            green: Some(high(40)),
            ..StartLightOutputs::default()
        }];
        let relay = |number, on| Output { number, on };
        assert_eq!(
            config.switched_outputs(&[true, true], lights(0, true, false)),
            vec![
                (relay(20, Level::High), true),
                (relay(21, Level::Low), false),
                (high(40), true),
            ]
        );
    }

    fn green_on(number: u8) -> StartLightOutputs {
        StartLightOutputs {
            red: vec![high(number)],
            green: Some(high(number + 1)),
            ..StartLightOutputs::default()
        }
    }

    #[test]
    fn each_type_switches_its_lamps_from_its_own() {
        let mut config = WiringConfig::new(vec![]);
        config.start_lights = vec![
            StartLightOutputs {
                red: vec![high(1)],
                ..StartLightOutputs::default()
            },
            StartLightOutputs {
                light_type: LightType::TrafficLight,
                red: vec![high(2)],
                yellow: Some(high(3)),
                green: Some(high(4)),
                ..StartLightOutputs::default()
            },
            StartLightOutputs {
                light_type: LightType::DragTree,
                red: vec![high(5)],
                ambers: vec![high(6), high(7), high(8)],
                green: Some(high(9)),
                ..StartLightOutputs::default()
            },
        ];
        assert_eq!(config.validate(0, 9), Ok(()));
        let shown = |lights| config.output_mask(&[], lights);
        assert_eq!(shown(Lights::f1(5, true, true)), 0b1);
        let traffic_light = Lights {
            traffic_light: Lamps {
                red: 1,
                yellow: true,
                ..Lamps::default()
            },
            ..Lights::default()
        };
        assert_eq!(shown(traffic_light), 0b110);
        let drag_tree = |lamps| Lights {
            drag_tree: lamps,
            ..Lights::default()
        };
        // Amber bit n is amber output n.
        let amber = |ambers| Lamps {
            ambers,
            ..Lamps::default()
        };
        assert_eq!(shown(drag_tree(amber(0b001))), 0b0_0010_0000);
        assert_eq!(shown(drag_tree(amber(0b010))), 0b0_0100_0000);
        assert_eq!(shown(drag_tree(amber(0b111))), 0b0_1110_0000);
        let red_and_green = Lamps {
            red: 1,
            green: true,
            ..Lamps::default()
        };
        assert_eq!(shown(drag_tree(red_and_green)), 0b1_0001_0000);
    }

    #[test]
    fn red_bit_n_is_red_output_n() {
        let mut config = WiringConfig::new(vec![]);
        config.start_lights = vec![StartLightOutputs {
            red: vec![high(1), high(2), high(3)],
            ..StartLightOutputs::default()
        }];
        let red = |red| Lights {
            f1: Lamps {
                red,
                ..Lamps::default()
            },
            ..Lights::default()
        };
        assert_eq!(config.output_mask(&[], red(0b101)), 0b101);
        assert_eq!(config.output_mask(&[], red(0b1000)), 0);
    }

    #[test]
    fn ambers_are_lamps() {
        let mut config = WiringConfig::new(vec![lane(1, Some((1, Level::High)))]);
        config.start_lights = vec![StartLightOutputs {
            light_type: LightType::DragTree,
            ambers: vec![high(2)],
            ..StartLightOutputs::default()
        }];
        assert!(config.features().start_lights);
        assert_eq!(config.validate(1, 2), Ok(()));
        assert_eq!(config.validate(1, 1), Err(ConfigError::NoSuchOutput(2)));
        config.start_lights[0].ambers.push(high(1));
        assert_eq!(config.validate(1, 2), Err(ConfigError::OutputTwice(1)));
    }

    #[test]
    fn several_start_lights_show_the_same_lights() {
        let mut config = WiringConfig::new(vec![]);
        config.start_lights = vec![green_on(1), green_on(3)];
        assert!(config.features().start_lights);
        assert_eq!(config.validate(0, 4), Ok(()));
        assert_eq!(
            config.switched_outputs(&[], lights(1, false, false)),
            vec![
                (high(1), true),
                (high(2), false),
                (high(3), true),
                (high(4), false),
            ]
        );
        assert_eq!(config.output_mask(&[], lights(0, true, false)), 0b1010);
    }

    #[test]
    fn start_lights_without_lamps_are_no_feature() {
        let mut config = WiringConfig::new(vec![]);
        config.start_lights = vec![StartLightOutputs::default()];
        assert!(!config.features().start_lights);
    }

    #[test]
    fn rejects_a_lamp_output_wired_to_another_load() {
        let mut config = WiringConfig::new(vec![]);
        config.start_lights = vec![green_on(1), green_on(2)];
        assert_eq!(config.validate(0, 8), Err(ConfigError::OutputTwice(2)));
        config.start_lights = vec![green_on(1), green_on(3)];
        config.lanes = vec![lane(1, Some((4, Level::Low)))];
        assert_eq!(config.validate(1, 8), Err(ConfigError::OutputTwice(4)));
        // Lanes may share a relay, but no lamp's output.
        config.lanes = vec![
            lane(1, Some((5, Level::High))),
            lane(2, Some((5, Level::High))),
        ];
        assert_eq!(config.validate(2, 8), Ok(()));
        config.lanes[1] = lane(2, Some((3, Level::High)));
        assert_eq!(config.validate(2, 8), Err(ConfigError::OutputTwice(3)));
    }

    #[test]
    fn lanes_sharing_a_relay_switch_it_on_at_one_level() {
        let mut config = WiringConfig::new(vec![
            lane(1, Some((2, Level::High))),
            lane(2, Some((2, Level::Low))),
        ]);
        assert_eq!(config.validate(2, 2), Err(ConfigError::RelayLevels(2)));
        config.lanes[1] = lane(2, Some((2, Level::High)));
        assert_eq!(config.validate(2, 2), Ok(()));
        assert_eq!(config.output_mask(&[true, true], Lights::default()), 0b10);
    }

    #[test]
    fn a_lane_may_have_no_sensor() {
        let relay_only = LaneConfig {
            power: Some(high(3)),
            ..LaneConfig::default()
        };
        assert_eq!(relay_only.inputs().count(), 0);
        let config = WiringConfig::new(vec![lane(1, None), relay_only]);
        assert_eq!(config.validate(1, 3), Ok(()));
        assert!(config.features().lane_power);
        assert_eq!(config.output_mask(&[false, true], Lights::default()), 0b100);
    }

    #[test]
    fn lanes_without_relay_leave_the_mask_alone() {
        let config = WiringConfig::new(vec![lane(1, None)]);
        assert_eq!(config.output_mask(&[true], Lights::default()), 0);
    }

    #[test]
    fn accepts_a_config_that_fits_the_board() {
        let mut config = WiringConfig::new(vec![
            lane(1, Some((3, Level::High))),
            lane(32, Some((15, Level::High))),
        ]);
        config.chaos_buttons = vec![
            ChaosButton {
                input: low(5),
                lane: Some(1),
                switch: false,
            },
            ChaosButton {
                input: low(6),
                lane: None,
                switch: false,
            },
        ];
        assert_eq!(config.validate(32, 15), Ok(()));
        config.chaos_buttons[0].lane = Some(2);
        assert_eq!(config.validate(32, 15), Err(ConfigError::NoSuchLane(2)));
    }

    #[test]
    fn rejects_inputs_the_board_does_not_have() {
        let config = WiringConfig::new(vec![lane(33, None)]);
        assert_eq!(config.validate(32, 15), Err(ConfigError::NoSuchInput(33)));
        assert_eq!(config.validate(47, 0), Ok(()));
        let config = WiringConfig::new(vec![lane(0, None)]);
        assert_eq!(config.validate(47, 0), Err(ConfigError::NoSuchInput(0)));
    }

    #[test]
    fn rejects_refuel_inputs_the_board_does_not_have() {
        let mut config = WiringConfig::new(vec![lane(1, None)]);
        config.lanes[0].refuel = Some(RefuelInputs::Sensor(low(40)));
        assert_eq!(config.validate(32, 15), Err(ConfigError::NoSuchInput(40)));
        config.lanes[0].refuel = Some(RefuelInputs::Zone {
            entry: low(2),
            exit: low(33),
        });
        assert_eq!(config.validate(32, 15), Err(ConfigError::NoSuchInput(33)));
        assert_eq!(config.validate(47, 0), Ok(()));
    }

    #[test]
    fn rejects_chaos_buttons_the_board_does_not_have() {
        let mut config = WiringConfig::new(vec![]);
        config.chaos_buttons = vec![ChaosButton {
            input: low(48),
            lane: None,
            switch: false,
        }];
        assert_eq!(config.validate(47, 0), Err(ConfigError::NoSuchInput(48)));
    }

    #[test]
    fn rejects_start_buttons_the_board_does_not_have() {
        let mut config = WiringConfig::new(vec![lane(1, None)]);
        config.start_buttons = vec![low(47)];
        assert_eq!(config.validate(47, 0), Ok(()));
        assert_eq!(config.inputs().last(), Some(low(47)));
        config.start_buttons.push(low(48));
        assert_eq!(config.validate(47, 0), Err(ConfigError::NoSuchInput(48)));
    }

    #[test]
    fn rejects_ready_buttons_the_board_or_the_track_does_not_have() {
        let mut config = WiringConfig::new(vec![lane(1, None)]);
        config.ready_buttons = vec![ReadyButton {
            input: low(47),
            lane: 0,
        }];
        assert_eq!(config.validate(47, 0), Ok(()));
        assert_eq!(config.inputs().last(), Some(low(47)));
        config.ready_buttons[0].input = low(48);
        assert_eq!(config.validate(47, 0), Err(ConfigError::NoSuchInput(48)));
        config.ready_buttons[0] = ReadyButton {
            input: low(9),
            lane: 1,
        };
        assert_eq!(config.validate(47, 0), Err(ConfigError::NoSuchLane(1)));
    }

    #[test]
    fn rejects_outputs_the_board_does_not_have() {
        let config = WiringConfig::new(vec![lane(1, Some((16, Level::High)))]);
        assert_eq!(config.validate(32, 15), Err(ConfigError::NoSuchOutput(16)));
        let config = WiringConfig::new(vec![lane(1, Some((1, Level::High)))]);
        assert_eq!(config.validate(47, 0), Err(ConfigError::NoSuchOutput(1)));
    }

    #[test]
    fn rejects_more_than_max_lanes_lanes() {
        let lanes = |count: u8| WiringConfig::new((1..=count).map(|n| lane(n, None)).collect());
        let most = MAX_LANES as u8;
        assert_eq!(lanes(most).validate(32, 15), Ok(()));
        assert_eq!(
            lanes(most + 1).validate(32, 15),
            Err(ConfigError::TooManyLanes)
        );
    }

    #[test]
    fn rejects_a_zero_tick() {
        let mut config = WiringConfig::new(vec![]);
        config.tick = Duration::ZERO;
        assert_eq!(config.validate(32, 15), Err(ConfigError::ZeroTick));
    }
}
