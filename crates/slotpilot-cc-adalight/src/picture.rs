//! What the LEDs show for the start lights, and the Adalight frame that
//! says so: `Ada`, the number of LEDs less one as high and low byte, a
//! check byte (high ^ low ^ 0x55), then red, green and blue of every LED.

use slotpilot_cc::{Lamps, Lights};
use slotpilot_cc_wiring::{LedLamps, LedLight};

/// The bytes of a frame before its LEDs' colours.
pub const HEADER_LEN: usize = 6;

/// The most LEDs the number in a frame's header can say.
pub const MAX_FRAME_LEDS: usize = 1 << 16;

type Color = [u8; 3];

const DARK: Color = [0, 0, 0];
const RED: Color = [255, 0, 0];
const GREEN: Color = [0, 255, 0];
/// With less green than a screen's yellow, which looks green on LEDs;
/// also the colour of a drag tree's ambers.
const YELLOW: Color = [255, 160, 0];

/// A lamp of the start light, to light it alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lamp {
    /// Counting from 1 in the order they come on.
    Red(u8),
    Green,
    Yellow,
    /// A drag tree's amber, counting from 1 top down.
    Amber(u8),
}

/// What the LEDs show. `Default` is dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Picture {
    pub(crate) lights: Lights,
    /// This lamp alone instead of `lights`.
    pub(crate) lamp: Option<Lamp>,
}

impl Picture {
    /// The colour at full brightness of an LED that belongs to `lamps`,
    /// lit by `lit`, the lamps of its light's type: of the first of its
    /// lamps that is lit, red before yellow or amber before green.
    fn color(self, lamps: &LedLamps, lit: Lamps) -> Color {
        let alone = |lamp: Lamp, on: bool| self.lamp.map_or(on, |shown| shown == lamp);
        let red = (0u8..)
            .zip(lamps.red)
            .any(|(index, member)| member && alone(Lamp::Red(index + 1), lit.red_on(index)));
        let amber = (0u8..).zip(lamps.ambers).any(|(index, member)| {
            member && alone(Lamp::Amber(index + 1), lit.ambers & (1 << index) != 0)
        });
        if red {
            RED
        } else if (lamps.yellow && alone(Lamp::Yellow, lit.yellow)) || amber {
            YELLOW
        } else if lamps.green && alone(Lamp::Green, lit.green) {
            GREEN
        } else {
            DARK
        }
    }

    /// The frame that shows it on `light`.
    pub(crate) fn frame(self, light: &LedLight) -> Vec<u8> {
        let mut frame = Vec::with_capacity(HEADER_LEN + 3 * light.leds.len());
        let [hi, lo] = u16::try_from(light.leds.len().saturating_sub(1))
            .unwrap_or(u16::MAX)
            .to_be_bytes();
        frame.extend([b'A', b'd', b'a', hi, lo, hi ^ lo ^ 0x55]);
        let lit = self.lights.of(light.light_type);
        for lamps in light.leds.iter().take(MAX_FRAME_LEDS) {
            frame.extend(
                self.color(lamps, lit)
                    .map(|value| dimmed(value, light.brightness)),
            );
        }
        frame
    }
}

/// `value` at `percent` of its brightness; a colour lit stays lit.
fn dimmed(value: u8, percent: u8) -> u8 {
    if value == 0 {
        return 0;
    }
    let scaled = (u16::from(value) * u16::from(percent.min(100)) + 50) / 100;
    u8::try_from(scaled).unwrap_or(u8::MAX).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use slotpilot_cc::LightType;

    fn red(numbers: &[usize]) -> LedLamps {
        let mut lamps = LedLamps::default();
        for number in numbers {
            lamps.red[number - 1] = true;
        }
        lamps
    }

    fn light(leds: Vec<LedLamps>) -> LedLight {
        LedLight {
            light_type: LightType::F1,
            leds,
            brightness: 100,
            baud: 115_200,
            switch_wled: false,
        }
    }

    fn colors(picture: Picture, light: &LedLight) -> Vec<Color> {
        picture.frame(light)[HEADER_LEN..]
            .chunks(3)
            .map(|led| [led[0], led[1], led[2]])
            .collect()
    }

    fn lights(red: u8, green: bool, yellow: bool) -> Picture {
        Picture {
            lights: Lights::f1(red, green, yellow),
            lamp: None,
        }
    }

    #[test]
    fn a_frame_begins_with_the_magic_word_the_count_and_its_check() {
        let frame = Picture::default().frame(&light(vec![LedLamps::default(); 300]));
        // 299 = 0x012B.
        assert_eq!(
            frame[..HEADER_LEN],
            [b'A', b'd', b'a', 0x01, 0x2B, 0x01 ^ 0x2B ^ 0x55]
        );
        assert_eq!(frame.len(), HEADER_LEN + 900);
        assert!(frame[HEADER_LEN..].iter().all(|byte| *byte == 0));
        let one = Picture::default().frame(&light(vec![LedLamps::default()]));
        assert_eq!(one, [b'A', b'd', b'a', 0, 0, 0x55, 0, 0, 0]);
    }

    #[test]
    fn the_reds_come_on_one_after_the_other() {
        let light = light(vec![
            red(&[1]),
            red(&[2]),
            red(&[3, 5]),
            LedLamps::default(),
        ]);
        assert_eq!(colors(lights(0, false, false), &light), [DARK; 4]);
        assert_eq!(
            colors(lights(2, false, false), &light),
            [RED, RED, DARK, DARK]
        );
        assert_eq!(
            colors(lights(3, false, false), &light),
            [RED, RED, RED, DARK]
        );
        assert_eq!(
            colors(lights(5, false, false), &light),
            [RED, RED, RED, DARK]
        );
    }

    #[test]
    fn an_led_may_belong_to_several_lamps() {
        let every = LedLamps {
            red: [true, false, false, false, false],
            green: true,
            yellow: true,
            ..LedLamps::default()
        };
        let light = light(vec![every, red(&[2])]);
        assert_eq!(colors(lights(1, false, false), &light), [RED, DARK]);
        assert_eq!(colors(lights(0, true, false), &light), [GREEN, DARK]);
        assert_eq!(colors(lights(0, false, true), &light), [YELLOW, DARK]);
    }

    #[test]
    fn a_lamp_may_be_lit_alone() {
        let light = light(vec![red(&[1]), red(&[2]), red(&[3])]);
        let alone = |lamp| Picture {
            lights: Lights::f1(5, true, false),
            lamp: Some(lamp),
        };
        assert_eq!(colors(alone(Lamp::Red(2)), &light), [DARK, RED, DARK]);
        assert_eq!(colors(alone(Lamp::Green), &light), [DARK; 3]);
        let tree = drag_tree();
        assert_eq!(
            colors(alone(Lamp::Amber(2)), &tree),
            [DARK, DARK, YELLOW, DARK, DARK]
        );
    }

    fn amber(number: usize) -> LedLamps {
        let mut lamps = LedLamps::default();
        lamps.ambers[number - 1] = true;
        lamps
    }

    /// A drag tree: red, the three ambers top down, green.
    fn drag_tree() -> LedLight {
        let mut tree = light(vec![
            red(&[1]),
            amber(1),
            amber(2),
            amber(3),
            LedLamps {
                green: true,
                ..LedLamps::default()
            },
        ]);
        tree.light_type = LightType::DragTree;
        tree
    }

    #[test]
    fn a_drag_tree_shows_its_own_lamps_with_amber_ambers() {
        let tree = drag_tree();
        let shown = |lamps| Picture {
            lights: Lights {
                drag_tree: lamps,
                ..Lights::default()
            },
            lamp: None,
        };
        // The five-light start lights leave it dark.
        assert_eq!(colors(lights(5, true, true), &tree), [DARK; 5]);
        let ambers = |ambers| Lamps {
            ambers,
            ..Lamps::default()
        };
        assert_eq!(
            colors(shown(ambers(0b010)), &tree),
            [DARK, DARK, YELLOW, DARK, DARK]
        );
        assert_eq!(
            colors(shown(ambers(0b111)), &tree),
            [DARK, YELLOW, YELLOW, YELLOW, DARK]
        );
        let red_and_green = Lamps {
            red: 1,
            green: true,
            ..Lamps::default()
        };
        assert_eq!(
            colors(shown(red_and_green), &tree),
            [RED, DARK, DARK, DARK, GREEN]
        );
    }

    #[test]
    fn a_traffic_light_shows_its_own_lamps() {
        let mut light = light(vec![
            red(&[1]),
            LedLamps {
                yellow: true,
                ..LedLamps::default()
            },
        ]);
        light.light_type = LightType::TrafficLight;
        let lights = Lights {
            traffic_light: Lamps {
                red: 1,
                yellow: true,
                ..Lamps::default()
            },
            ..Lights::default()
        };
        let picture = Picture { lights, lamp: None };
        assert_eq!(colors(picture, &light), [RED, YELLOW]);
    }

    #[test]
    fn the_brightness_dims_but_never_darkens() {
        let mut light = light(vec![red(&[1])]);
        light.leds[0].yellow = true;
        light.brightness = 50;
        assert_eq!(colors(lights(1, false, false), &light), [[128, 0, 0]]);
        light.brightness = 1;
        assert_eq!(colors(lights(0, false, true), &light), [[3, 2, 0]]);
        assert_eq!(dimmed(1, 1), 1);
    }
}
