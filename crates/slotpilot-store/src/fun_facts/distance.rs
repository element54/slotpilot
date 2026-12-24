//! How far the cars drove, and what that is as far as.

use serde::Serialize;

use super::known::Known;
use super::{Facts, FunFact};
use crate::activity::{ActivityQuery, Distance};
use crate::calendar::Period;
use crate::statistics::StatisticsFilter;

/// The laps and metres it takes: of the track, and of a driver.
const TRACK: (u64, u64) = (1_000, 10_000);
const DRIVER: (u64, u64) = (500, 5_000);
/// At most so many laps in a hundred without any known length.
const WITHOUT_PERCENT: u64 = 10;
/// A way is compared with what fits into it so often at most.
const MOST_TIMES: f64 = 99.0;

/// Something as long as everybody knows, wherever they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ComparisonPlace {
    /// A lap of the Circuit de Monaco.
    Monaco,
    /// A lap of the Circuit de la Sarthe, of the 24 Hours of Le Mans.
    LeMans,
    /// A lap of the Nürburgring Nordschleife.
    Nordschleife,
    Marathon,
    ChannelTunnel,
    /// Route 66 from Chicago to Santa Monica.
    Route66,
    /// Around the Earth at the equator.
    Earth,
    /// From the Earth to the Moon.
    Moon,
}

impl ComparisonPlace {
    /// Each with its length in metres. Looked up on 2026-12-24.
    const LENGTHS: [(Self, f64); 8] = [
        // Formula 1's circuit guide, formula1.com: 3.337 km.
        (Self::Monaco, 3_337.0),
        // The layout since 2018: 13.626 km (en.wikipedia.org/wiki/Circuit_de_la_Sarthe;
        // ferrari.com says the same).
        (Self::LeMans, 13_626.0),
        // The Nürburgring's own page on record drives, nuerburgring.de:
        // 20.832 km.
        (Self::Nordschleife, 20_832.0),
        // World Athletics, worldathletics.org/disciplines/road-running/marathon:
        // 42.195 km.
        (Self::Marathon, 42_195.0),
        // Eurostar and the Institution of Civil Engineers: 50.45 km.
        (Self::ChannelTunnel, 50_450.0),
        // The original route: 2,448 miles, 3,940 km
        // (en.wikipedia.org/wiki/U.S._Route_66).
        (Self::Route66, 3_940_000.0),
        // From the radius at the equator, 6,378.1 km (NASA's planetary fact
        // sheets, nssdc.gsfc.nasa.gov): 40,075 km.
        (Self::Earth, 40_075_000.0),
        // The average distance, spaceplace.nasa.gov/moon-distance:
        // 384,400 km.
        (Self::Moon, 384_400_000.0),
    ];
}

/// How often something well known fits into a way.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = FactComparison))]
pub struct Comparison {
    pub place: ComparisonPlace,
    /// Rounded: to a tenth below ten, else whole.
    pub times: f64,
}

/// A way at the size of the original.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = FactScaledDistance))]
pub struct ScaledDistance {
    /// The denominator of 1:n.
    pub scale: u32,
    pub metres: u64,
    pub comparison: Comparison,
}

/// `metres` compared with one of what fits into it, by `chance`.
pub(super) fn compared(metres: u64, chance: u64) -> Option<Comparison> {
    let fitting: Vec<Comparison> = (ComparisonPlace::LENGTHS.iter())
        .map(|&(place, length)| (place, metres as f64 / length))
        .filter(|(_, times)| (1.0..=MOST_TIMES).contains(times))
        .map(|(place, times)| Comparison {
            place,
            times: if times < 9.95 {
                (times * 10.0).round() / 10.0
            } else {
                times.round()
            },
        })
        .collect();
    let count = fitting.len() as u64;
    let index = chance.checked_rem(count)?;
    fitting.get(index as usize).copied()
}

/// The way of all cars, ever and this year, and that of the ten drivers
/// with the most laps.
pub(super) fn distance(known: &Known) -> Facts {
    let year = known.today.civil().0;
    let (from, to) = Period::ThisYear.instants(known.source.now, known.time());
    let this_year = known.source.activity.activity(
        &ActivityQuery {
            filter: StatisticsFilter {
                from: Some(from),
                to,
                ..StatisticsFilter::default()
            },
            period: Some(Period::ThisYear),
            now: known.source.now,
        },
        known.source.lengths,
        known.time(),
    );
    let mut found = Vec::new();
    let mut add = |about: String, driver, year, laps: u64, way: Distance, least: (u64, u64)| {
        let Some(metres) = way.mm.map(|mm| mm / 1_000) else {
            return;
        };
        let without = way.laps_without * 100 > laps * WITHOUT_PERCENT;
        if laps < least.0 || metres < least.1 || without {
            return;
        }
        let chance = known.chance(&format!("comparison/{about}"));
        let Some(comparison) = compared(metres, chance) else {
            return;
        };
        let scaled = known.source.scale.and_then(|scale| {
            let metres = metres * u64::from(scale);
            Some(ScaledDistance {
                scale,
                metres,
                comparison: compared(metres, chance >> 8)?,
            })
        });
        found.push((
            about,
            FunFact::Distance {
                driver,
                year,
                metres,
                approximate: way.approximate || way.laps_without > 0,
                comparison,
                scaled,
            },
        ));
    };
    let all = &known.all.totals;
    add("all".into(), None, None, all.laps, all.distance, TRACK);
    let now = &this_year.totals;
    // Else it is the same as ever.
    if now.laps < all.laps {
        let about = "year".to_owned();
        add(about, None, Some(year), now.laps, now.distance, TRACK);
    }
    for row in &known.all.most_laps {
        let id = row.driver.id;
        if known.career(id).is_some() {
            let driver = Some(known.name(id).clone());
            add(id.to_string(), driver, None, row.laps, row.distance, DRIVER);
        }
    }
    found
}
