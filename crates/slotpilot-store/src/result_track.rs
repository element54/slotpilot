//! The track of a saved result: what the result says of it
//! ([`ResultTrack`]), so that it can be shown where the track profile is
//! not known, and which track profile here it is ([`OwnTracks`]).
//!
//! A result driven here belongs to the profile with the UUID it names, or
//! where it names none (saved before profiles had one) or one that no
//! profile here has any more (the profile was replaced by a file), to the
//! one with its track id. A result of another installation belongs to a
//! track here by the UUID only: its id says nothing here.
//!
//! The race profile of a result that came with a package is known by its
//! UUID too, which stands where one driven here has the id.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::profile::{RaceProfile, TrackProfile};
use crate::results::{ResultProfile, SavedResult, results_touched};
use crate::uuids::{self, Uuid, parse_uuid};

/// The longest name of a lane a result keeps, in characters; a longer one
/// is cut, and a file with one is refused.
pub const MAX_RESULT_LANE_NAME_CHARS: usize = 60;

/// The track profile as it was when the run was driven.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultTrack {
    pub id: String,
    pub name: String,
    /// Which profile it is, on every installation. Missing in results
    /// saved before and of another race program.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "uuids::as_text"
    )]
    pub uuid: Option<Uuid>,
    /// Its lanes in order, the first is lane 1. Missing as `uuid`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<ResultLane>,
}

/// A lane of the track as it was when the run was driven.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultLane {
    /// Missing: the lane is shown by its number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// `#rrggbb`.
    pub color: String,
    /// The length of one lap on it in centimetres, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_cm: Option<u32>,
}

impl ResultTrack {
    /// A track of which only the id and the name are known.
    pub fn named(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            uuid: None,
            lanes: Vec::new(),
        }
    }

    /// What a result keeps of `profile`.
    pub fn of(profile: &TrackProfile) -> Self {
        let cut = |name: &String| name.chars().take(MAX_RESULT_LANE_NAME_CHARS).collect();
        let lanes = profile.lanes.iter().map(|lane| ResultLane {
            name: lane.name.as_ref().map(cut),
            color: lane.color.clone(),
            length_cm: lane.length_cm,
        });
        Self {
            uuid: profile.uuid,
            lanes: lanes.collect(),
            ..Self::named(&profile.id, &profile.name)
        }
    }
}

impl From<ResultTrack> for ResultProfile {
    fn from(track: ResultTrack) -> Self {
        Self {
            id: track.id,
            name: track.name,
        }
    }
}

/// What the id of a track of another installation begins with in the
/// statistics, which that of no track profile here can.
pub const FOREIGN_TRACK: &str = "foreign:";

/// The track profiles here, to find the one a saved result belongs to, and
/// the race profiles.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnTracks {
    tracks: Vec<(String, Option<Uuid>)>,
    races: Vec<(String, Option<Uuid>)>,
    /// By the UUID of another installation that of the race profile here.
    aliases: HashMap<Uuid, Uuid>,
}

impl OwnTracks {
    pub fn of(tracks: &[TrackProfile]) -> Self {
        let tracks = tracks.iter();
        Self {
            tracks: tracks.map(|track| (track.id.clone(), track.uuid)).collect(),
            ..Self::default()
        }
    }

    /// These with the race profiles `races`, which other installations also
    /// know by `aliases` ([`Database::profile_aliases`]).
    ///
    /// [`Database::profile_aliases`]: crate::Database::profile_aliases
    pub fn with_races(mut self, races: &[RaceProfile], aliases: HashMap<Uuid, Uuid>) -> Self {
        let races = races.iter();
        self.races = races.map(|race| (race.id.clone(), race.uuid)).collect();
        self.aliases = aliases;
        self
    }

    pub fn aliases(&self) -> &HashMap<Uuid, Uuid> {
        &self.aliases
    }

    /// The id here of the race profile a result names by `id`, which is its
    /// UUID if it came with a package; `None` if it is not here.
    pub fn race_of(&self, id: &str) -> Option<&str> {
        let uuid = parse_uuid(id)?;
        let uuid = self.aliases.get(&uuid).copied().unwrap_or(uuid);
        let mut races = self.races.iter();
        let known = races.find(|(_, known)| *known == Some(uuid));
        known.map(|(id, _)| id.as_str())
    }

    /// The id of the track profile here that `saved` was driven on, also if
    /// that is deleted since; `None` for a track of another installation.
    pub fn track_of<'a>(&'a self, saved: &'a SavedResult) -> Option<&'a str> {
        let track = &saved.result.track;
        let known = self.tracks.iter().find(|(_, uuid)| {
            let wanted = track.uuid;
            wanted.is_some() && *uuid == wanted
        });
        match known {
            Some((id, _)) => Some(id),
            None => (!saved.imported).then_some(track.id.as_str()),
        }
    }

    /// Gives the track of `saved` the id and the UUID it has here now, and
    /// the race profile of one brought in its id here, if they are of here;
    /// those of another installation stay as they are. For
    /// everything that is worked out from saved results or hands them out:
    /// what is stored is never written again for it.
    pub fn place(&self, saved: &mut SavedResult) {
        let race = &mut saved.result.race_profile.id;
        if saved.imported
            && let Some(id) = self.race_of(race)
        {
            id.clone_into(race);
        }
        let Some(id) = self.track_of(saved).map(str::to_owned) else {
            return;
        };
        let here = self.tracks.iter().find(|(known, _)| *known == id);
        if let Some(uuid) = here.and_then(|(_, uuid)| *uuid) {
            saved.result.track.uuid = Some(uuid);
        }
        saved.result.track.id = id;
    }

    /// `results`, each [placed](Self::place).
    pub fn placed(&self, mut results: Vec<SavedResult>) -> Vec<SavedResult> {
        for saved in &mut results {
            self.place(saved);
        }
        results
    }

    /// The track the statistics count `saved` on, by the name the result
    /// gives it: the one here, or for one of another installation an id of
    /// [`FOREIGN_TRACK`] and its UUID, without one its name.
    pub fn counted_on(&self, saved: &SavedResult) -> ResultProfile {
        let track = &saved.result.track;
        let id = match (self.track_of(saved), track.uuid) {
            (Some(id), _) => id.to_owned(),
            (None, Some(uuid)) => format!("{FOREIGN_TRACK}{uuid}"),
            (None, None) => format!("{FOREIGN_TRACK}{}", track.name),
        };
        ResultProfile {
            id,
            name: track.name.clone(),
        }
    }
}

/// The [`OwnTracks`] of the profiles as they are now, shared by everything
/// that reads saved results.
#[derive(Debug, Clone, Default)]
pub struct SharedTracks(Arc<RwLock<Arc<OwnTracks>>>);

impl SharedTracks {
    pub fn now(&self) -> Arc<OwnTracks> {
        let held = self.0.read();
        held.unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Takes the profiles as they are now. If a result may belong to
    /// another one since, what was worked out from the saved results is out
    /// of date ([`Database::results_stamp`](crate::Database::results_stamp)).
    pub fn set(&self, tracks: OwnTracks) {
        if *self.now() == tracks {
            return;
        }
        let held = self.0.write();
        *held.unwrap_or_else(|poisoned| poisoned.into_inner()) = Arc::new(tracks);
        results_touched();
    }
}

#[cfg(test)]
mod tests {
    use slotpilot_core::MAX_LANES;

    use super::*;
    use crate::foreign_result_fits;
    use crate::results::tests::sample;
    use crate::results::{RaceResult, ResultId};
    use crate::uuids::new_uuid;

    fn saved(track: ResultTrack, imported: bool) -> SavedResult {
        SavedResult {
            id: ResultId(1),
            run: "run".to_owned(),
            result: RaceResult { track, ..sample() },
            certificate: None,
            imported,
            past: None,
            name: None,
        }
    }

    fn track(id: &str, uuid: Option<Uuid>) -> ResultTrack {
        ResultTrack {
            uuid,
            ..ResultTrack::named(id, "Club")
        }
    }

    fn profile(id: &str, uuid: Uuid) -> TrackProfile {
        let json = include_str!("../../../schemas/examples/track.v2.minimal.json");
        TrackProfile {
            uuid: Some(uuid),
            ..TrackProfile::from_json(id, json).unwrap()
        }
    }

    #[test]
    fn a_result_keeps_what_shows_its_track_without_the_profile() {
        let mut profile = profile("club", new_uuid());
        profile.lanes[0].name = Some("x".repeat(MAX_RESULT_LANE_NAME_CHARS + 1));
        profile.lanes[0].length_cm = Some(1_240);
        let kept = ResultTrack::of(&profile);
        assert_eq!((kept.id.as_str(), &kept.name), ("club", &profile.name));
        assert_eq!(kept.uuid, profile.uuid);
        assert_eq!(kept.lanes.len(), profile.lanes.len());
        let lane = &kept.lanes[0];
        assert_eq!(lane.color, profile.lanes[0].color);
        assert_eq!(lane.length_cm, Some(1_240));
        assert_eq!(
            lane.name.as_ref().map(String::len),
            Some(MAX_RESULT_LANE_NAME_CHARS)
        );
        let json = serde_json::to_string(&kept).unwrap();
        assert_eq!(serde_json::from_str::<ResultTrack>(&json).unwrap(), kept);
    }

    #[test]
    fn a_track_of_before_reads_and_is_written_as_it_was() {
        let before = r#"{"id":"home","name":"Home"}"#;
        let read: ResultTrack = serde_json::from_str(before).unwrap();
        assert_eq!(read, ResultTrack::named("home", "Home"));
        assert_eq!(serde_json::to_string(&read).unwrap(), before);
        let odd = r#"{"id":"home","name":"Home","uuid":"mine"}"#;
        assert!(serde_json::from_str::<ResultTrack>(odd).is_err());
    }

    #[test]
    fn an_own_result_belongs_to_the_profile_with_its_uuid_else_with_its_id() {
        let (club, other) = (new_uuid(), new_uuid());
        let own = OwnTracks::of(&[profile("club-2", club), profile("old", other)]);
        let of = |result: ResultTrack| {
            let mut saved = saved(result, false);
            let track = own.track_of(&saved).map(str::to_owned);
            own.place(&mut saved);
            assert_eq!(track.as_deref(), Some(saved.result.track.id.as_str()));
            (saved.result.track.id, saved.result.track.uuid)
        };
        // Its profile has another id now.
        assert_eq!(of(track("old", Some(club))), ("club-2".into(), Some(club)));
        // Saved before profiles had one.
        assert_eq!(of(track("old", None)), ("old".into(), Some(other)));
        // Replaced by a file with another one.
        let gone = Some(new_uuid());
        assert_eq!(of(track("old", gone)), ("old".into(), Some(other)));
        // The profile is deleted: the result stays on its own.
        assert_eq!(of(track("gone", gone)), ("gone".into(), gone));
        assert_eq!(of(track("gone", None)), ("gone".into(), None));
    }

    #[test]
    fn a_result_from_elsewhere_belongs_to_a_track_here_by_its_uuid_only() {
        let (club, away) = (new_uuid(), new_uuid());
        let own = OwnTracks::of(&[profile("club", club)]);
        let of = |result: ResultTrack| {
            let mut saved = saved(result, true);
            let before = saved.clone();
            own.place(&mut saved);
            if own.track_of(&saved).is_none() {
                assert_eq!(saved, before);
            }
            own.counted_on(&saved)
        };
        let id = |result| of(result).id;
        assert_eq!(id(track("theirs", Some(club))), "club");
        assert_eq!(id(track("club", Some(away))), format!("foreign:{away}"));
        assert_eq!(id(track("club", None)), "foreign:Club");
        assert_eq!(of(track("club", Some(away))).name, "Club");
    }

    #[test]
    fn a_race_profile_of_elsewhere_is_the_one_here_with_its_uuid() {
        let folder = tempfile::tempdir().unwrap();
        let files = crate::ProfileDir::new(folder.path());
        files.create_defaults().unwrap();
        let (known, theirs, gone) = (new_uuid(), new_uuid(), new_uuid());
        let race = RaceProfile {
            id: "laps-2".to_owned(),
            uuid: Some(known),
            ..files.load().races.remove(0)
        };
        let aliases = HashMap::from([(theirs, known), (gone, new_uuid())]);
        let own = OwnTracks::of(&[]).with_races(&[race], aliases);
        let of = |id: &str, imported: bool| {
            let mut saved = saved(track("away", None), imported);
            saved.result.race_profile.id = id.to_owned();
            own.place(&mut saved);
            saved.result.race_profile.id
        };
        assert_eq!(of(&known.to_string(), true), "laps-2");
        // Two of the same content that became one.
        assert_eq!(of(&theirs.to_string(), true), "laps-2");
        // Deleted, never taken over, or of another race program.
        for id in [gone.to_string(), new_uuid().to_string(), "laps".to_owned()] {
            assert_eq!(of(&id, true), id);
        }
        assert_eq!(of(&known.to_string(), false), known.to_string());
    }

    #[test]
    fn what_is_worked_out_is_out_of_date_once_another_profile_has_the_uuid() {
        let db = crate::Database::open_in_memory().unwrap();
        let shared = SharedTracks::default();
        let tracks = OwnTracks::of(&[profile("club", new_uuid())]);
        let before = db.results_stamp();
        shared.set(tracks.clone());
        assert_ne!(db.results_stamp(), before);
        assert_eq!(*shared.now(), tracks);
    }

    #[test]
    fn the_lanes_a_file_gives_must_be_possible() {
        let lane = |color: &str| ResultLane {
            name: None,
            color: color.to_owned(),
            length_cm: None,
        };
        let fits = |lanes: Vec<ResultLane>| {
            let mut result = sample();
            result.track.lanes = lanes;
            foreign_result_fits(&result)
        };
        let red = || lane("#EF4444");
        // The entries of the sample are on lanes 1 and 2.
        assert!(fits(Vec::new()));
        assert!(fits(vec![red(), red()]));
        assert!(fits(vec![red(); MAX_LANES]));
        assert!(!fits(vec![red(); MAX_LANES + 1]));
        assert!(!fits(vec![red()]), "lane 2 is driven on");
        for odd in ["red", "#ef444", "#ef44445", "#ggg000", "url(x)", ""] {
            assert!(!fits(vec![red(), lane(odd)]), "{odd:?}");
        }
        let named = |chars| ResultLane {
            name: Some("ü".repeat(chars)),
            ..red()
        };
        assert!(fits(vec![red(), named(MAX_RESULT_LANE_NAME_CHARS)]));
        assert!(!fits(vec![red(), named(MAX_RESULT_LANE_NAME_CHARS + 1)]));
        let long = |length_cm| ResultLane {
            length_cm: Some(length_cm),
            ..red()
        };
        assert!(fits(vec![red(), long(1)]));
        assert!(!fits(vec![red(), long(0)]));
    }
}
