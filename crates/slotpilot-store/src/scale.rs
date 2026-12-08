//! The scale of model cars, kept as its denominator: 32 for 1:32. Cars and
//! race profiles both say it this way.

use std::ops::RangeInclusive;

/// The denominators a scale may have.
pub const SCALES: RangeInclusive<u32> = 1..=1000;

/// Whether `denominator` is a scale SlotPilot accepts.
pub fn valid_scale(denominator: u32) -> bool {
    SCALES.contains(&denominator)
}

/// Reads a scale written as text, as cars kept it before it became a
/// number and as older roster files carry it: `1:32`, `1/32` or `32`, with
/// any spaces. `None` for anything else.
pub fn parse_scale(text: &str) -> Option<u32> {
    let text = text.trim();
    let denominator = match text.split_once([':', '/']) {
        Some((one, denominator)) if one.trim() == "1" => denominator,
        Some(_) => return None,
        None => text,
    };
    denominator
        .trim()
        .parse()
        .ok()
        .filter(|&denominator| valid_scale(denominator))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_are_read_with_a_colon_a_slash_or_alone() {
        assert_eq!(parse_scale("1:32"), Some(32));
        assert_eq!(parse_scale(" 1 / 24 "), Some(24));
        assert_eq!(parse_scale("43"), Some(43));
    }

    #[test]
    fn anything_else_is_no_scale() {
        for text in ["", "GT3", "2:32", "1:", "1:0", "1:1001", "1:32 Slot", "-32"] {
            assert_eq!(parse_scale(text), None, "{text}");
        }
    }
}
