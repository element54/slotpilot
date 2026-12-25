//! What to send so that the box's relays and start light are as wanted.

use slotpilot_cc::{LightType, Lights};

use crate::codec::{Command, MAX_LIGHT};

/// How the box takes the switching of its relays. It does not say which;
/// with the wrong one the relays do not switch as wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RelayVariant {
    /// Every relay is switched on and off by itself.
    #[default]
    Standard,
    /// A relay is switched on by itself, but off only together with all
    /// others: those that stay on are switched on again at once, and are
    /// off for a moment.
    Classic,
}

/// The start light wired to the box's own connectors for one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StartLight {
    /// None: the box is never told about one.
    #[default]
    None,
    /// Five reds.
    FiveReds,
    /// Four reds and a green.
    FourRedsGreen,
    /// One red and one green.
    RedGreen,
}

impl StartLight {
    /// The type of start light whose lamps it shows.
    pub fn light_type(self) -> Option<LightType> {
        match self {
            StartLight::None => None,
            StartLight::FiveReds | StartLight::FourRedsGreen => Some(LightType::F1),
            StartLight::RedGreen => Some(LightType::TrafficLight),
        }
    }

    /// How many reds it has.
    pub fn reds(self) -> u8 {
        match self {
            StartLight::None => 0,
            StartLight::FiveReds => MAX_LIGHT,
            StartLight::FourRedsGreen => 4,
            StartLight::RedGreen => 1,
        }
    }

    /// How many of its reds are lit for `lights`: with fewer than wanted,
    /// the last stays on until all go out. The box is only told the reds;
    /// it has no yellow and switches a green itself.
    fn lit(self, lights: Lights) -> Option<u8> {
        let red = lights.of(self.light_type()?).red;
        Some((red.count_ones() as u8).min(self.reds()))
    }
}

/// What the outputs should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wanted {
    /// The relays on: relay `n` is bit `n - 1`.
    pub relays: u16,
    /// The start lights, once the service said what they show.
    pub lights: Option<Lights>,
}

/// What the box was told, to send only what changes.
#[derive(Debug, Clone)]
pub struct Outputs {
    variant: RelayVariant,
    start_light: StartLight,
    /// How many relays the box has.
    relays: u8,
    /// The relays on as told; `None` while not known.
    told: Option<u16>,
    /// The reds lit as told; `None` while not known.
    lit: Option<u8>,
}

impl Outputs {
    /// The outputs of a box with `relays` relays, nothing known of them.
    pub fn new(variant: RelayVariant, start_light: StartLight, relays: u8) -> Outputs {
        Outputs {
            variant,
            start_light,
            relays,
            told: None,
            lit: None,
        }
    }

    /// The relays on as the box was told; none while not known.
    pub fn relays_on(&self) -> u16 {
        self.told.unwrap_or(0)
    }

    /// The box may have lost what it was told: everything is sent again.
    pub fn forget(&mut self) {
        self.told = None;
        self.lit = None;
    }

    /// The commands that make the outputs as `wanted`, for one write; none
    /// if they are. The start light goes first, as it is what drivers
    /// start by and takes a single command.
    pub fn update(&mut self, wanted: Wanted) -> Vec<Command> {
        let mut commands = Vec::new();
        let lit = wanted
            .lights
            .and_then(|lights| self.start_light.lit(lights));
        if let Some(lit) = lit
            && self.lit != Some(lit)
        {
            commands.push(Command::Light(lit));
            self.lit = Some(lit);
        }
        let there = ((1u32 << self.relays) - 1) as u16;
        let on = wanted.relays & there;
        if self.told != Some(on) {
            self.switch(on, there, &mut commands);
            self.told = Some(on);
        }
        commands
    }

    /// Switches the relays of `there` to `on`: first off, then on.
    fn switch(&self, on: u16, there: u16, commands: &mut Vec<Command>) {
        let off = self.told.unwrap_or(there) & !on;
        let up = on & !self.told.unwrap_or(0);
        match self.variant {
            RelayVariant::Standard => {
                for (relays, on) in [(off, false), (up, true)] {
                    commands.extend(numbers(relays).map(|number| Command::Relay { number, on }));
                }
            }
            RelayVariant::Classic if off != 0 => {
                commands.push(Command::AllOff);
                commands.extend(numbers(on).map(Command::RelayOn));
            }
            RelayVariant::Classic => commands.extend(numbers(up).map(Command::RelayOn)),
        }
    }
}

/// The numbers (from 1) of the relays in `mask`.
fn numbers(mask: u16) -> impl Iterator<Item = u8> {
    (0..16u8)
        .filter(move |bit| mask >> bit & 1 == 1)
        .map(|bit| bit + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::encode;
    use slotpilot_cc::Lamps;

    fn relays(relays: u16) -> Wanted {
        Wanted {
            relays,
            lights: None,
        }
    }

    fn sent(outputs: &mut Outputs, wanted: Wanted) -> String {
        String::from_utf8(encode(&outputs.update(wanted))).unwrap()
    }

    #[test]
    fn standard_switches_each_relay_by_itself() {
        let mut outputs = Outputs::new(RelayVariant::Standard, StartLight::None, 4);
        // Nothing is known at first: everything is switched off.
        assert_eq!(sent(&mut outputs, relays(0)), "B10;B20;B30;B40;");
        assert_eq!(sent(&mut outputs, relays(0)), "");
        assert_eq!(sent(&mut outputs, relays(0b0111)), "B11;B21;B31;");
        assert_eq!(outputs.relays_on(), 0b0111);
        // Off goes before on.
        assert_eq!(sent(&mut outputs, relays(0b1101)), "B20;B41;");
        assert_eq!(sent(&mut outputs, relays(0)), "B10;B30;B40;");
    }

    #[test]
    fn classic_switches_all_off_and_the_others_on_again() {
        let mut outputs = Outputs::new(RelayVariant::Classic, StartLight::None, 4);
        assert_eq!(sent(&mut outputs, relays(0)), "B0;");
        assert_eq!(sent(&mut outputs, relays(0b0011)), "B1;B2;");
        // Switching on touches no other relay.
        assert_eq!(sent(&mut outputs, relays(0b1111)), "B3;B4;");
        assert_eq!(sent(&mut outputs, relays(0b1101)), "B0;B1;B3;B4;");
        assert_eq!(sent(&mut outputs, relays(0b0111)), "B0;B1;B2;B3;");
        assert_eq!(sent(&mut outputs, relays(0)), "B0;");
        assert_eq!(sent(&mut outputs, relays(0)), "");
    }

    #[test]
    fn a_box_that_may_have_restarted_is_told_everything_again() {
        let mut lights = relays(0b01);
        lights.lights = Some(Lights::f1(2, false, false));
        for (variant, again) in [
            (RelayVariant::Standard, "A2;B20;B11;"),
            (RelayVariant::Classic, "A2;B0;B1;"),
        ] {
            let mut outputs = Outputs::new(variant, StartLight::FiveReds, 2);
            outputs.update(lights);
            assert_eq!(sent(&mut outputs, lights), "");
            outputs.forget();
            assert_eq!(sent(&mut outputs, lights), again);
        }
    }

    #[test]
    fn only_relays_the_box_has_are_switched() {
        let mut outputs = Outputs::new(RelayVariant::Standard, StartLight::None, 2);
        assert_eq!(sent(&mut outputs, relays(0xFFFF)), "B11;B21;");
        assert_eq!(outputs.relays_on(), 0b11);
        let mut none = Outputs::new(RelayVariant::Classic, StartLight::None, 0);
        assert_eq!(sent(&mut none, relays(0xFF)), "");
    }

    fn lit(outputs: &mut Outputs, lights: Lights) -> String {
        sent(
            outputs,
            Wanted {
                relays: 0,
                lights: Some(lights),
            },
        )
    }

    #[test]
    fn the_reds_are_counted_up_to_what_the_light_has() {
        let mut five = Outputs::new(RelayVariant::Standard, StartLight::FiveReds, 0);
        // Not told before the service said what it shows.
        assert_eq!(sent(&mut five, relays(0)), "");
        assert_eq!(lit(&mut five, Lights::default()), "A0;");
        for red in 1..=5 {
            assert_eq!(
                lit(&mut five, Lights::f1(red, false, false)),
                format!("A{red};")
            );
        }
        assert_eq!(lit(&mut five, Lights::f1(0, true, false)), "A0;");
        // Neither the green nor the yellow is the box's to be told.
        assert_eq!(lit(&mut five, Lights::f1(0, false, true)), "");

        let mut four = Outputs::new(RelayVariant::Standard, StartLight::FourRedsGreen, 0);
        assert_eq!(lit(&mut four, Lights::f1(4, false, false)), "A4;");
        assert_eq!(lit(&mut four, Lights::f1(5, false, false)), "");
        assert_eq!(lit(&mut four, Lights::f1(0, true, false)), "A0;");
    }

    #[test]
    fn one_red_and_green_is_a_traffic_light() {
        let mut outputs = Outputs::new(RelayVariant::Standard, StartLight::RedGreen, 0);
        let red = Lights {
            traffic_light: Lamps {
                red: 1,
                yellow: true,
                ..Lamps::default()
            },
            ..Lights::default()
        };
        assert_eq!(lit(&mut outputs, red), "A1;");
        assert_eq!(lit(&mut outputs, Lights::default()), "A0;");
        assert_eq!(lit(&mut outputs, Lights::f1(3, false, false)), "");
    }

    #[test]
    fn without_a_start_light_the_box_is_told_of_none() {
        let mut outputs = Outputs::new(RelayVariant::Standard, StartLight::None, 0);
        assert_eq!(lit(&mut outputs, Lights::f1(3, false, false)), "");
    }
}
