//! What every format's reader delivers. Preview, choice and applying know
//! only this.
//!
//! Objects refer to drivers, cars and tracks by name: that is how other
//! programs keep them, and a name may be known from results only. Everything
//! that is unknown is `None`, never a guess.

use std::collections::HashSet;

use crate::key::Key;
use crate::suggest::Suggestion;
use crate::time::{LocalDate, LocalDateTime};

/// The data of one source.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Model {
    /// Drivers and teams, by name; the source does not tell them apart.
    pub names: Vec<Name>,
    pub cars: Vec<Car>,
    pub tracks: Vec<Track>,
    pub templates: Vec<Template>,
    pub points_tables: Vec<PointsTable>,
    /// Runs with a result, oldest first. A race in heats is several of them,
    /// put together by a [`Day`].
    pub races: Vec<Race>,
    /// Laps that belong to no result, oldest first: practice, aborted heats
    /// and what cannot be matched for certain.
    pub sessions: Vec<Session>,
    pub groups: Vec<Group>,
    /// What the format has but the import does not take.
    pub not_taken: Vec<NotTaken>,
    pub warnings: Vec<Warning>,
}

/// A name that drove: a driver or a team.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub key: Key,
    pub name: String,
    pub full_name: Option<String>,
    pub short_name: Option<String>,
    /// How the other program says the name.
    pub spoken_name: Option<String>,
    /// Whether the other program had it among its drivers; otherwise only
    /// results or laps name it.
    pub listed: bool,
    /// Races it started in.
    pub starts: u32,
    /// Single laps known.
    pub laps: u32,
    /// The first and the last day it drove.
    pub days: Option<(LocalDate, LocalDate)>,
    pub suggestion: Suggestion,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Car {
    pub key: Key,
    pub name: String,
    pub listed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    pub key: Key,
    pub name: String,
    /// Whether the other program had it among its tracks; otherwise only
    /// results or laps name it and nothing more is known.
    pub listed: bool,
    pub kind: Option<TrackKind>,
    /// Lanes, or cars at once on a digital track.
    pub lanes: Option<u32>,
    pub lap_length_mm: Option<u32>,
    pub min_lap_ms: Option<u32>,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    /// Races and single laps on it, so tracks never used can be told.
    pub races: u32,
    pub laps: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ImportTrackKind))]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    /// A lane for each car.
    Analog,
    /// Cars are told apart by their number.
    Digital,
}

/// An input of the track's controller, by the other program's numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub number: u32,
    pub lane: Option<u32>,
    pub inverted: bool,
    pub use_: InputUse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputUse {
    StartFinish,
    PitEntry,
    PitExit,
    /// Several of these, or something the export does not explain.
    Other,
}

/// A switched output. What `code` means the export does not say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub number: u32,
    pub lane: Option<u32>,
    pub inverted: bool,
    pub code: u32,
}

/// Settings a race can be started with.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub key: Key,
    /// Changes when the settings do, while `key` stays.
    pub content: Key,
    /// Empty for one never named.
    pub name: String,
    pub track: Option<String>,
    pub lanes: Vec<u32>,
    pub end: HeatEnd,
    /// Whether the part of the last lap driven counts.
    pub part_laps: bool,
    pub qualifying: Option<Qualifying>,
    pub points: Option<Points>,
    pub drivers: Vec<String>,
}

/// When a heat ends; both if whichever comes first ends it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HeatEnd {
    pub laps: Option<u32>,
    pub time_ms: Option<u32>,
}

/// One driver after the other over a number of laps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Qualifying {
    pub laps: u32,
    /// The one lane everybody qualifies on.
    pub lane: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PointsTable {
    pub key: Key,
    pub name: String,
    pub points: Points,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Points {
    /// For the first place, the second …
    pub places: Vec<i32>,
    pub fastest_lap: i32,
    pub pole: i32,
}

/// A run with a result.
#[derive(Debug, Clone, PartialEq)]
pub struct Race {
    pub key: Key,
    pub track: Option<String>,
    /// When it began; `start_is` says how that is known.
    pub started_at: LocalDateTime,
    pub start_is: StartIs,
    /// When its result was stored, right after its end.
    pub ended_at: LocalDateTime,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartIs {
    /// From the clock kept with its laps.
    Measured,
    /// The end less the longest time driven: some seconds to minutes late.
    Estimated,
}

/// What was driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ImportRunKind))]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
    Practice,
    Qualifying,
    Race,
}

/// One line of a result.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub key: Key,
    /// A result can hold the practice and qualifying before the race too.
    pub kind: RunKind,
    pub name: Option<String>,
    pub car: Option<String>,
    pub lane: Option<u32>,
    pub place: Option<u32>,
    pub laps: u32,
    /// The laps the race day counts, if race control corrected them there.
    pub corrected_laps: Option<u32>,
    pub total_ms: Option<u32>,
    pub best_ms: Option<u32>,
    /// The laps one by one, if the source still has them.
    pub stint: Option<Stint>,
}

/// Laps driven without a result, from one press of start to the next.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub key: Key,
    pub kind: Option<RunKind>,
    pub track: Option<String>,
    /// When it began, unknown if the source lost it. A session of a race
    /// can hold several heats; only the first began then.
    pub started_at: Option<LocalDateTime>,
    pub stints: Vec<Stint>,
}

/// Laps of one driver in a row on one lane, counted through.
#[derive(Debug, Clone, PartialEq)]
pub struct Stint {
    pub key: Key,
    /// The same for this stint read from a source that lost the session it
    /// belongs to, or its later laps; see [`Stint::is_same_as`]. Two stints
    /// may share it.
    pub beginning: Key,
    pub name: Option<String>,
    pub car: Option<String>,
    pub slot: Slot,
    /// When the car first crossed the line, if that did not count as a lap:
    /// time since the start.
    pub crossed_start_ms: Option<u32>,
    /// By number, each once. Numbers may be missing: a first lap too short
    /// to be stored, for example.
    pub laps: Vec<Lap>,
}

/// Where a car drove, by the number the source gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    Lane(u32),
    /// The number of a digital car.
    Car(u32),
    /// Whether the track was digital is not known.
    Unclear(u32),
    Unknown,
}

impl Slot {
    pub fn lane(self) -> Option<u32> {
        match self {
            Self::Lane(lane) => Some(lane),
            _ => None,
        }
    }

    pub(crate) fn number(self) -> Option<u32> {
        match self {
            Self::Lane(n) | Self::Car(n) | Self::Unclear(n) => Some(n),
            Self::Unknown => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lap {
    /// As counted, from 1.
    pub number: u32,
    pub time_ms: u32,
    /// Time driven when it ended.
    pub total_ms: Option<u32>,
    /// When it ended, if the source kept the clock.
    pub ended_at: Option<LocalDateTime>,
    pub place: Option<u8>,
}

impl Stint {
    /// Whether `other`, read from another state of the source, is the same
    /// stint: it began the same and all laps both have are the same. One of
    /// them may have more laps.
    pub fn is_same_as(&self, other: &Self) -> bool {
        self.beginning == other.beginning
            && self.laps.iter().zip(&other.laps).all(|(a, b)| {
                (a.number, a.time_ms, a.total_ms) == (b.number, b.time_ms, b.total_ms)
            })
    }
}

/// A race series, or whatever holds race days together.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub key: Key,
    pub name: String,
    pub days: Vec<Day>,
}

/// A race in heats on one day: who drove when on which lane, and the
/// standings made of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub key: Key,
    pub date: LocalDate,
    pub heats: Vec<Heat>,
    pub standings: Vec<Standing>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Heat {
    /// Of drivers who raced among themselves, 0 if there was only one.
    pub group: u32,
    pub number: u32,
    /// The race that is its result, if there is one for certain.
    pub race: Option<Key>,
    pub entries: Vec<HeatEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeatEntry {
    pub name: Option<String>,
    pub car: Option<String>,
    pub lane: Option<u32>,
    /// Nothing for a heat planned but not driven.
    pub result: Option<HeatResult>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeatResult {
    /// Whether the other program took the heat as driven to its end.
    pub finished: bool,
    pub place: Option<u32>,
    pub laps: u32,
    pub total_ms: Option<u32>,
    pub best_ms: Option<u32>,
}

/// A line of a day's standings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub name: String,
    pub place: Option<u32>,
    pub laps: u32,
    pub total_ms: Option<u32>,
    pub points: i32,
}

/// Something the source has but the import does not take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotTaken {
    pub what: NotTakenKind,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ImportNotTakenKind))]
#[serde(rename_all = "snake_case")]
pub enum NotTakenKind {
    FuelProfiles,
    Penalties,
    /// Best laps by day, driver and lane, kept beside the results.
    BestLapsOfDays,
    /// Distance and time driven in all, by driver, car and track.
    DistanceCounters,
    Settings,
    Skins,
}

/// Something about the source to know before importing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub what: WarningKind,
    /// The table, file or track it is about; never a person.
    pub place: Option<String>,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = ImportWarningKind))]
#[serde(rename_all = "snake_case")]
pub enum WarningKind {
    /// A file is not there; what it holds is missing.
    FileMissing,
    /// A table is not there.
    TableMissing,
    /// Rows left out because something needed in them cannot be read.
    RowsUnreadable,
    /// Parts of rows that cannot be read; the rest was taken.
    DetailsUnreadable,
    /// Rows left out because they are there twice.
    RowsTwice,
    /// Laps without a driver: in the middle of a stint they count to it,
    /// others stay without one.
    LapsWithoutName,
    /// Laps whose session is lost: neither day nor track is known.
    LapsWithoutSession,
    /// Laps of races and qualifyings that belong to no result.
    LapsWithoutResult,
    /// Stints that fit several results, or results several stints fit.
    LapsAmbiguous,
    /// Laps within 1 % of the shortest time the track allowed: often no
    /// real laps.
    LapsAtMinimum,
    /// Races without any result.
    RacesEmpty,
    /// Heats driven that no race is the result of for certain.
    HeatsWithoutRace,
    /// Entries whose laps race control corrected on the race day.
    LapsCorrected,
    /// Entries whose laps were driven on another lane than the race day
    /// says; the lane of the laps was taken.
    LanesDiffer,
    /// Names that only results or laps know.
    NamesNotListed,
    /// Drivers that share their short name with another.
    ShortNamesShared,
}

impl Model {
    pub fn name(&self, name: &str) -> Option<&Name> {
        self.names.iter().find(|n| n.name == name)
    }

    /// Every key of the model, with what it is of.
    pub fn keys(&self) -> impl Iterator<Item = (&'static str, &Key)> {
        let races = self.races.iter().flat_map(|race| {
            let entries = race.entries.iter().flat_map(|entry| {
                [("entry", &entry.key)]
                    .into_iter()
                    .chain(entry.stint.iter().map(|s| ("stint", &s.key)))
            });
            [("race", &race.key)].into_iter().chain(entries)
        });
        let sessions = self.sessions.iter().flat_map(|session| {
            [("session", &session.key)]
                .into_iter()
                .chain(session.stints.iter().map(|s| ("stint", &s.key)))
        });
        let groups = self.groups.iter().flat_map(|group| {
            [("group", &group.key)]
                .into_iter()
                .chain(group.days.iter().map(|d| ("day", &d.key)))
        });
        (self.names.iter().map(|x| ("name", &x.key)))
            .chain(self.cars.iter().map(|x| ("car", &x.key)))
            .chain(self.tracks.iter().map(|x| ("track", &x.key)))
            .chain(self.templates.iter().map(|x| ("template", &x.key)))
            .chain(self.points_tables.iter().map(|x| ("points table", &x.key)))
            .chain(races)
            .chain(sessions)
            .chain(groups)
    }

    /// Keys two objects share; there must be none.
    pub fn shared_keys(&self) -> usize {
        let mut seen = HashSet::new();
        self.keys().filter(|(_, key)| !seen.insert(*key)).count()
    }

    /// Every stint, of results and without.
    pub fn stints(&self) -> impl Iterator<Item = &Stint> {
        let of_races = self.races.iter().flat_map(|r| &r.entries);
        of_races
            .filter_map(|e| e.stint.as_ref())
            .chain(self.sessions.iter().flat_map(|s| &s.stints))
    }

    pub(crate) fn warn(&mut self, what: WarningKind, place: Option<&str>, count: usize) {
        if count == 0 {
            return;
        }
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        let same = |w: &&mut Warning| w.what == what && w.place.as_deref() == place;
        match self.warnings.iter_mut().find(same) {
            Some(warning) => warning.count = warning.count.saturating_add(count),
            None => self.warnings.push(Warning {
                what,
                place: place.map(str::to_owned),
                count,
            }),
        }
    }
}
