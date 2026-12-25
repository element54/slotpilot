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

    /// Whether it has a green that `lights` wants on.
    fn green(self, lights: Lights) -> bool {
        let has_green = matches!(self, StartLight::FourRedsGreen | StartLight::RedGreen);
        has_green && self.light_type().is_some_and(|kind| lights.of(kind).green)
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
    /// What was sent since the last request and between the two before it,
    /// since a refusal may come after the next request went out.
    sent: Kinds,
    sent_before: Kinds,
    /// What the box may have refused, to be sent again.
    refused: Kinds,
    /// Whether the green of the start light was to be on.
    green: bool,
    /// Whether the light is the next to be sent again, not the relays.
    light_next: bool,
    /// The relays that are on are switched on again.
    on_again: bool,
}

/// Kinds of commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Kinds {
    light: bool,
    relays_off: bool,
    relays_on: bool,
}

impl Kinds {
    fn relays(self) -> bool {
        self.relays_off || self.relays_on
    }

    fn any(self) -> bool {
        self.light || self.relays()
    }

    fn of(commands: &[Command]) -> Kinds {
        let mut kinds = Kinds::default();
        for command in commands {
            match command {
                Command::Info => {}
                Command::Light(_) => kinds.light = true,
                Command::AllOff | Command::Relay { on: false, .. } => kinds.relays_off = true,
                Command::RelayOn(_) | Command::Relay { on: true, .. } => kinds.relays_on = true,
            }
        }
        kinds
    }

    fn and(self, other: Kinds) -> Kinds {
        Kinds {
            light: self.light || other.light,
            relays_off: self.relays_off || other.relays_off,
            relays_on: self.relays_on || other.relays_on,
        }
    }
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
            sent: Kinds::default(),
            sent_before: Kinds::default(),
            refused: Kinds::default(),
            green: false,
            light_next: false,
            on_again: false,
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

    /// The box refused a command. It does not say which, so all of the kinds
    /// sent last are sent again, from the next [`Outputs::next_round`] on.
    pub fn refused(&mut self) {
        let last = if self.sent.any() {
            self.sent
        } else {
            self.sent_before
        };
        self.refused = self.refused.and(last);
    }

    /// The box is asked again: what it refused is sent with that. The relays
    /// and the light take turns, so that it shows which of them it refuses:
    /// a light refused for good must not cut the power each time, as sending
    /// the relays may.
    pub fn next_round(&mut self) {
        self.sent_before = std::mem::take(&mut self.sent);
        if self.refused.light && (self.light_next || !self.refused.relays()) {
            self.refused.light = false;
            self.light_next = false;
            self.lit = None;
        } else if self.refused.relays() {
            self.light_next = true;
            if self.refused.relays_off || self.variant == RelayVariant::Standard {
                self.told = None;
            } else {
                self.on_again = true;
            }
            self.refused.relays_off = false;
            self.refused.relays_on = false;
        }
    }

    /// The commands that make the outputs as `wanted`, for one write; none
    /// if they are. The start light goes first, as it is what drivers
    /// start by and takes a single command.
    pub fn update(&mut self, wanted: Wanted) -> Vec<Command> {
        let mut commands = Vec::new();
        let lit = wanted
            .lights
            .and_then(|lights| self.start_light.lit(lights));
        // The box switches a green itself when the reds go out. A start
        // without reds before it says so again, as it may show it then.
        let green = wanted
            .lights
            .is_some_and(|lights| self.start_light.green(lights));
        let green_on = !std::mem::replace(&mut self.green, green) && green;
        if let Some(lit) = lit
            && (self.lit != Some(lit) || green_on)
        {
            commands.push(Command::Light(lit));
            self.lit = Some(lit);
        }
        let there = ((1u32 << self.relays) - 1) as u16;
        let on = wanted.relays & there;
        if self.told != Some(on) || self.on_again {
            self.switch(on, there, &mut commands);
            self.told = Some(on);
            self.on_again = false;
        }
        self.sent = self.sent.and(Kinds::of(&commands));
        commands
    }

    /// Switches the relays of `there` to `on`: first off, then on.
    fn switch(&self, on: u16, there: u16, commands: &mut Vec<Command>) {
        let off = self.told.unwrap_or(there) & !on;
        let up = match self.told {
            Some(told) if !self.on_again => on & !told,
            _ => on,
        };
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

    /// What goes out once the box refused something and is told again.
    fn again(outputs: &mut Outputs, wanted: Wanted) -> String {
        outputs.refused();
        outputs.next_round();
        sent(outputs, wanted)
    }

    #[test]
    fn what_a_box_refused_is_sent_again() {
        let mut standard = Outputs::new(RelayVariant::Standard, StartLight::None, 3);
        standard.update(relays(0b011));
        assert_eq!(sent(&mut standard, relays(0b001)), "B20;");
        assert_eq!(again(&mut standard, relays(0b001)), "B20;B30;B11;");
        // It took it now.
        standard.next_round();
        assert_eq!(sent(&mut standard, relays(0b001)), "");
        // With what is wanted by then.
        assert_eq!(sent(&mut standard, relays(0)), "B10;");
        assert_eq!(again(&mut standard, relays(0b100)), "B10;B20;B31;");
    }

    #[test]
    fn classic_does_not_cut_the_power_for_what_was_only_switched_on() {
        let mut outputs = Outputs::new(RelayVariant::Classic, StartLight::None, 3);
        outputs.update(relays(0));
        outputs.next_round();
        outputs.next_round();
        assert_eq!(sent(&mut outputs, relays(0b011)), "B1;B2;");
        assert_eq!(again(&mut outputs, relays(0b011)), "B1;B2;");
        assert_eq!(again(&mut outputs, relays(0b001)), "B0;B1;");
        assert_eq!(again(&mut outputs, relays(0b001)), "B0;B1;");
    }

    #[test]
    fn a_light_the_box_refuses_for_good_leaves_the_relays_alone() {
        let mut outputs = Outputs::new(RelayVariant::Classic, StartLight::FiveReds, 2);
        let mut wanted = relays(0b01);
        wanted.lights = Some(Lights::f1(2, false, false));
        assert_eq!(sent(&mut outputs, wanted), "A2;B0;B1;");
        // Either may have been refused: one after the other.
        assert_eq!(again(&mut outputs, wanted), "B0;B1;");
        outputs.next_round();
        assert_eq!(sent(&mut outputs, wanted), "A2;");
        for _ in 0..3 {
            assert_eq!(again(&mut outputs, wanted), "A2;");
        }
        // Refused both for good, both have their turn.
        outputs.forget();
        outputs.update(wanted);
        assert_eq!(again(&mut outputs, wanted), "B0;B1;");
        assert_eq!(again(&mut outputs, wanted), "A2;");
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
    fn a_green_without_reds_before_it_says_again_that_no_red_is_lit() {
        let mut four = Outputs::new(RelayVariant::Standard, StartLight::FourRedsGreen, 0);
        assert_eq!(lit(&mut four, Lights::default()), "A0;");
        assert_eq!(lit(&mut four, Lights::f1(0, true, false)), "A0;");
        assert_eq!(lit(&mut four, Lights::f1(0, true, false)), "");
        assert_eq!(lit(&mut four, Lights::default()), "");
        assert_eq!(lit(&mut four, Lights::f1(0, true, false)), "A0;");
        // One without a green is told of none.
        let mut five = Outputs::new(RelayVariant::Standard, StartLight::FiveReds, 0);
        assert_eq!(lit(&mut five, Lights::default()), "A0;");
        assert_eq!(lit(&mut five, Lights::f1(0, true, false)), "");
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
