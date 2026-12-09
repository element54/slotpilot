//! The scale of model cars, kept as its denominator: 32 for 1:32. Cars and
//! race profiles both say it this way.

use std::ops::RangeInclusive;

/// The denominators a scale may have.
pub const SCALES: RangeInclusive<u32> = 1..=1000;

/// Whether `denominator` is a scale SlotPilot accepts.
pub fn valid_scale(denominator: u32) -> bool {
    SCALES.contains(&denominator)
}
