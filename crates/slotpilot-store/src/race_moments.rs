//! What a race driven with SlotPilot tells beyond places and lap times:
//! who led, who came from behind, how often it stood still, pit stops, the
//! fuel left, rain. Worked out from the events, lap ends and gauges of a
//! result, once, with the statistics' facts ([`crate::statistics::run_facts`]),
//! for the [fun facts](crate::fun_facts).
//!
//! Only results saved here tell it: those brought from another race program
//! have no events, so that nothing happened in them is not known, and
//! those of another installation were driven elsewhere.

use crate::results::{
    RaceResult, ResultEntry, ResultEventKind, ResultKind, ResultRanking, SavedResult,
};

/// How far apart two race clocks of the same moment may be: results keep
/// them to the millisecond.
const SAME_MOMENT_S: f64 = 0.002;

/// See the [module](self).
#[derive(Debug, Clone, PartialEq)]
pub struct RaceMoments {
    /// The race clock when the last counted lap of all ended.
    pub length_s: f64,
    /// How often it was paused and went on, and how often of that by a
    /// chaos button or switch at the track. Chaos called on a display is a
    /// pause as race control's: the events do not tell them apart.
    pub paused: usize,
    pub chaos: usize,
    /// Nothing stopped it: no pause, no chaos, no lost connection.
    pub undisturbed: bool,
    pub rain: bool,
    /// Who led; `None` where the laps as timed do not tell it: another way
    /// to rank than by distance, one that ends with the metre lap (in heats
    /// the cars begin anywhere), staggered starts, somebody disqualified,
    /// or laps corrected or taken off.
    pub lead: Option<Lead>,
    /// Of each entry of the result, in the same order.
    pub entries: Vec<EntryMoments>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lead {
    /// How often it went to another.
    pub changes: usize,
    /// The winner reached the end, and completed every lap before all
    /// others.
    pub start_to_finish: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EntryMoments {
    /// The place among those not disqualified.
    pub place: Option<usize>,
    /// The place when all had completed the first lap; only with
    /// [`RaceMoments::lead`].
    pub first_lap_place: Option<usize>,
    /// The lane went before the green, also in a countdown called off.
    pub false_start: bool,
    pub finished: bool,
    pub stops: Vec<Stop>,
    /// The fuel left at the end of the last lap, in percent: of an entry
    /// that reached the end, took fuel on the way and never ran dry.
    pub fuel_left: Option<f64>,
}

/// A pit stop that did something for the car.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    /// The race clock when it began.
    pub at_s: f64,
    pub stood_s: f64,
    /// The fuel taken in, in percent of a full tank.
    pub fuel: f64,
    pub tires: bool,
}

/// What `saved` tells; `None` if it is no race or heat, or not known.
pub(crate) fn race_moments(saved: &SavedResult) -> Option<RaceMoments> {
    let result = &saved.result;
    let raced = matches!(result.kind, ResultKind::Race | ResultKind::Heat);
    if !raced || saved.imported || saved.past.is_some() {
        return None;
    }
    // Every run writes its start. Without, the events are not all there.
    let count = |kind: ResultEventKind| {
        let events = result.events.iter();
        // Before the green (`at_s` below zero) nothing was under way.
        events
            .filter(|event| event.kind == kind && event.at_s >= 0.0)
            .count()
    };
    if count(ResultEventKind::Start) == 0 {
        return None;
    }
    // Without a length, the race did not go on, or stood still already.
    let went_on = |kind: ResultEventKind| {
        let events = result.events.iter().filter(|event| event.kind == kind);
        events
            .filter(|event| event.at_s >= 0.0 && event.duration_s.is_some())
            .count()
    };
    let chaos = went_on(ResultEventKind::Chaos);
    let stops = [
        ResultEventKind::Pause,
        ResultEventKind::Chaos,
        ResultEventKind::ConnectionLost,
    ];
    let mut entries: Vec<EntryMoments> = result
        .entries
        .iter()
        .map(|entry| entry_moments(result, entry))
        .collect();
    let lead = lead(result, &mut entries);
    let ends = result.entries.iter().flat_map(|entry| &entry.timed_laps);
    Some(RaceMoments {
        length_s: ends.map(|lap| lap.end_s).fold(0.0, f64::max),
        paused: chaos + went_on(ResultEventKind::Pause),
        chaos,
        undisturbed: stops.into_iter().all(|kind| count(kind) == 0),
        rain: !result.rain.is_empty(),
        lead,
        entries,
    })
}

fn entry_moments(result: &RaceResult, entry: &ResultEntry) -> EntryMoments {
    let of_lane = |kind: ResultEventKind| {
        let mut events = result.events.iter();
        entry.lane.is_some() && events.any(|event| event.kind == kind && event.lane == entry.lane)
    };
    let before = |other: &&ResultEntry| !other.disqualified && other.position < entry.position;
    EntryMoments {
        place: (!entry.disqualified).then(|| 1 + result.entries.iter().filter(before).count()),
        first_lap_place: None,
        false_start: of_lane(ResultEventKind::FalseStart),
        finished: entry.finished,
        stops: stops(entry),
        fuel_left: fuel_left(entry)
            .filter(|_| entry.finished && !of_lane(ResultEventKind::FuelEmpty)),
    }
}

/// The pit stops of `entry` with what the car got at each.
fn stops(entry: &ResultEntry) -> Vec<Stop> {
    let refuels = (entry.levels.as_ref()).map_or(&[][..], |levels| &levels.refuels);
    let changes = (entry.tires.as_ref()).map_or(&[][..], |tires| &tires.changes);
    let stops = entry.pit_stops.iter().map(|stop| {
        let during = |at_s: f64| {
            (stop.at_s - SAME_MOMENT_S..=stop.at_s + stop.stood_s + SAME_MOMENT_S).contains(&at_s)
        };
        let taken = refuels.iter().filter(|refuel| during(refuel.from_s));
        Stop {
            at_s: stop.at_s,
            stood_s: stop.stood_s,
            fuel: taken.map(|refuel| refuel.to - refuel.from).sum(),
            tires: changes.iter().any(|change| during(change.at_s)),
        }
    });
    stops.collect()
}

/// The fuel at the end of the last lap that counted, if `entry` took any
/// on the way.
fn fuel_left(entry: &ResultEntry) -> Option<f64> {
    let levels = entry.levels.as_ref()?;
    let end_s = entry.timed_laps.last()?.end_s;
    let taken = levels.refuels.iter().any(|refuel| refuel.from_s < end_s);
    let last = (levels.laps.iter())
        .rev()
        .find(|lap| (lap.at_s - end_s).abs() <= SAME_MOMENT_S)?;
    last.fuel.filter(|_| taken)
}

/// Who led, from the ends of the laps as timed; notes in `entries` the
/// place of each after the first lap.
fn lead(result: &RaceResult, entries: &mut [EntryMoments]) -> Option<Lead> {
    let rows = &result.entries;
    let told = result.ranking == ResultRanking::Distance
        && !result.ended_by_metre_lap()
        && result.corrections.is_empty()
        && rows.len() > 1
        && rows.iter().all(|entry| {
            !entry.disqualified
                && entry.laps_deducted == 0
                && entry.start_gap_s.is_none()
                // The laps timed are the laps counted.
                && entry.timed_laps.len() == entry.laps
        });
    if !told {
        return None;
    }
    let ends: Vec<f64> = (rows.iter())
        .map(|entry| {
            entry
                .timed_laps
                .first()
                .map_or(f64::INFINITY, |lap| lap.end_s)
        })
        .collect();
    for (entry, end_s) in entries.iter_mut().zip(&ends) {
        let before = ends.iter().filter(|&other| other < end_s).count();
        entry.first_lap_place = end_s.is_finite().then_some(before + 1);
    }
    let winner = entries.iter().position(|entry| entry.place == Some(1))?;
    let laps = &rows[winner].timed_laps;
    let ahead = |other: &ResultEntry| {
        (other.timed_laps.iter().enumerate())
            .all(|(lap, other)| laps.get(lap).is_some_and(|own| own.end_s < other.end_s))
    };
    let others = rows
        .iter()
        .enumerate()
        .filter(|&(index, _)| index != winner);
    let led = !laps.is_empty() && others.map(|(_, other)| other).all(ahead);
    let changes = (result.events.iter())
        .filter(|event| event.kind == ResultEventKind::LeadChange)
        .count();
    Some(Lead {
        changes,
        start_to_finish: led && changes == 0 && rows[winner].finished,
    })
}
