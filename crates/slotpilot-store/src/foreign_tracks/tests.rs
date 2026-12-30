use serde_json::json;

use super::*;
use crate::evening::{Evening, EveningSection, SectionKind, SectionStatus};
use crate::evening_plan::{EveningInput, EveningStart, PlanError};
use crate::photos::{ImageType, Photo};
use crate::profile::TrackProfile;
use crate::results::tests::sample;
use crate::series::{PointsScheme, RoundId, RoundInput, SeriesId, SeriesInput};
use crate::uuids::new_uuid;
use crate::{DriverInput, TeamInput};

/// Long ago, so that a change since is told from it.
const BEFORE: &str = "2020-01-01T00:00:00Z";

fn png() -> Photo {
    Photo {
        bytes: b"\x89PNG".to_vec(),
        image_type: ImageType::Png,
    }
}

fn track(uuid: Uuid, name: &str, as_of: Option<&str>) -> ForeignTrack {
    ForeignTrack {
        uuid,
        name: name.to_owned(),
        lanes: vec![ResultLane {
            name: None,
            color: "#ff0000".to_owned(),
            length_cm: Some(1_240),
        }],
        as_of: as_of.map(str::to_owned),
    }
}

/// The profiles of an installation whose only track is `id` with `uuid`.
fn profiles(id: &str, uuid: Uuid) -> Profiles {
    let json = include_str!("../../../../schemas/examples/track.v2.minimal.json");
    let track = TrackProfile {
        uuid: Some(uuid),
        ..TrackProfile::from_json(id, json).unwrap()
    };
    Profiles {
        tracks: vec![track],
        races: Vec::new(),
        problems: Vec::new(),
    }
}

struct Club {
    db: Database,
    folder: tempfile::TempDir,
    series: SeriesId,
    /// The track of somebody else, known here.
    there: Uuid,
}

impl Club {
    fn new() -> Self {
        let db = Database::open_in_memory().unwrap();
        let there = new_uuid();
        db.keep_foreign_track(&track(there, "Over there", None))
            .unwrap();
        let series = SeriesInput {
            name: "Cup".to_owned(),
            scheme: PointsScheme::club(),
            ..SeriesInput::default()
        };
        let series = SeriesId(db.create_series(&series).unwrap().id);
        let folder = tempfile::tempdir().unwrap();
        Self {
            db,
            folder,
            series,
            there,
        }
    }

    fn logos(&self) -> ForeignTrackLogos {
        Photos::new(self.folder.path()).foreign_tracks()
    }

    fn away(&self, name: &str) -> EveningInput {
        EveningInput {
            name: name.to_owned(),
            foreign_track: Some(Some(self.there.to_string())),
            ..EveningInput::default()
        }
    }

    fn day(&self, series: Option<SeriesId>) -> EveningId {
        self.db
            .plan_evenings(series, &[self.away("Away")])
            .unwrap()
            .remove(0)
    }

    fn evening(&self, id: EveningId) -> Evening {
        self.db.evening(id).unwrap().unwrap()
    }

    /// The track here and the name of the foreign one `id` is on.
    fn on(&self, id: EveningId) -> (Option<String>, Option<String>) {
        let day = self.evening(id).day;
        (day.track, day.foreign_track.map(|track| track.name))
    }
}

fn away() -> (Option<String>, Option<String>) {
    (None, Some("Over there".to_owned()))
}

fn at(track: &str) -> (Option<String>, Option<String>) {
    (Some(track.to_owned()), None)
}

#[test]
fn of_two_states_of_a_track_the_later_one_is_kept() {
    let db = Database::open_in_memory().unwrap();
    let uuid = new_uuid();
    let states = [
        (track(uuid, "First", None), true),
        (track(uuid, "Again", None), false),
        (track(uuid, "Newer", Some("2026-12-02T00:00:00Z")), true),
        (track(uuid, "Older", Some("2026-12-01T00:00:00Z")), false),
        (track(uuid, "Unknown", None), false),
    ];
    for (state, kept) in &states {
        assert_eq!(db.keep_foreign_track(state).unwrap(), *kept, "{state:?}");
    }
    assert_eq!(db.foreign_tracks().unwrap(), [states[2].0.clone()]);
    assert_eq!(db.foreign_track(new_uuid()).unwrap(), None);
}

#[test]
fn a_race_day_is_on_a_track_here_or_on_a_foreign_one() {
    let club = Club::new();
    for series in [None, Some(club.series)] {
        let day = club.day(series);
        assert_eq!(club.on(day), away());
        let change = |input: EveningInput| {
            let input = EveningInput {
                name: "Away".to_owned(),
                ..input
            };
            club.db.update_day(day, &input).unwrap();
            club.on(day)
        };
        // A client that knows nothing of it leaves it.
        assert_eq!(change(EveningInput::default()), away());
        let home = || EveningInput {
            track: Some("home".to_owned()),
            ..EveningInput::default()
        };
        assert_eq!(change(home()), at("home"));
        assert_eq!(change(EveningInput::default()), (None, None));
        assert_eq!(change(club.away("Away")), away());
        let none = EveningInput {
            foreign_track: Some(None),
            ..EveningInput::default()
        };
        assert_eq!(change(none), (None, None));
    }
    for unknown in [new_uuid().to_string(), "standard".to_owned()] {
        let input = EveningInput {
            foreign_track: Some(Some(unknown)),
            ..club.away("Nowhere")
        };
        let refused = club.db.plan_evenings(None, &[input]);
        assert!(
            matches!(refused, Err(PlanError::UnknownTrack)),
            "{refused:?}"
        );
    }
}

#[test]
fn the_foreign_track_of_a_day_follows_it_into_a_series_and_out_of_it() {
    let club = Club::new();
    let day = club.day(None);
    club.db.put_in_series(day, club.series, None).unwrap();
    assert_eq!(club.on(day), away());
    let round = &club.db.series(club.series).unwrap().unwrap().rounds[0];
    assert_eq!(round.track, None);
    assert_eq!(round.foreign_track.as_ref().unwrap().uuid, club.there);

    let change = |track: Option<&str>| {
        let input = RoundInput {
            name: "Round".to_owned(),
            date: None,
            track: track.map(str::to_owned),
        };
        club.db.update_round(RoundId(round.id), &input).unwrap();
        club.on(day)
    };
    assert_eq!(change(None), away());
    club.db.take_out_of_series(day).unwrap();
    assert_eq!(club.on(day), away());

    let day = club.day(Some(club.series));
    let of_day = club.evening(day).day.round.unwrap().round;
    let input = RoundInput {
        track: Some("home".to_owned()),
        ..RoundInput::default()
    };
    club.db.update_round(RoundId(of_day), &input).unwrap();
    assert_eq!(club.on(day), at("home"));
}

#[test]
fn a_day_begun_here_is_on_the_track_it_is_driven_on() {
    let club = Club::new();
    for series in [None, Some(club.series)] {
        let mut evening = club.evening(club.day(series));
        let start = EveningStart {
            at: "2026-12-20T18:00:00Z".to_owned(),
            sections: vec![EveningSection {
                kind: SectionKind::Race,
                race_profile: "laps-10".to_owned(),
                profile_name: "10 laps".to_owned(),
                status: SectionStatus::Pending,
                run: None,
            }],
            track: Some("home".to_owned()),
            entrants: None,
        };
        club.db.begin_evening(&mut evening, start).unwrap();
        assert_eq!(club.on(EveningId(evening.id)), at("home"));
        evening.finish("2026-12-20T20:00:00Z".to_owned()).unwrap();
        club.db.save_evening(&evening).unwrap();
    }
}

#[test]
fn a_track_that_gets_a_profile_here_is_foreign_no_more() {
    let club = Club::new();
    let days = [club.day(None), club.day(Some(club.series))];
    club.logos()
        .put(ForeignTrackLogo(club.there), &png())
        .unwrap();
    for day in days {
        club.db.set_changed_at(day, Some(BEFORE)).unwrap();
    }
    let other = profiles("standard", new_uuid());
    club.db.note_profiles(&other, &club.logos()).unwrap();
    assert_eq!(club.on(days[0]), away(), "another track of any id");

    let own = profiles("theirs", club.there);
    club.db.note_profiles(&own, &club.logos()).unwrap();
    for day in days {
        assert_eq!(club.on(day), at("theirs"));
        assert_eq!(
            club.db.changed_at(day).unwrap().as_deref(),
            Some(BEFORE),
            "nobody changed the day"
        );
    }
    assert_eq!(club.db.foreign_tracks().unwrap(), []);
    assert!(
        club.logos()
            .find(ForeignTrackLogo(club.there))
            .unwrap()
            .is_none()
    );
    let known = club.db.known_profiles().unwrap();
    let known: Vec<_> = known.iter().map(|p| (p.id.as_str(), p.uuid)).collect();
    // Both, though "standard" is not among the profiles any more.
    let standard = other.tracks[0].uuid.unwrap();
    assert_eq!(known, [("standard", standard), ("theirs", club.there)]);
}

#[test]
fn a_foreign_track_goes_with_the_last_that_is_on_it() {
    let club = Club::new();
    let logos = club.logos();
    let day = club.day(None);
    let round = club.day(Some(club.series));
    let mut document = serde_json::to_value(sample()).unwrap();
    document["track"] = json!({
        "id": "", "name": "Over there", "uuid": club.there.to_string().to_uppercase(),
    });
    let result = club.db.save_result("run", &sample()).unwrap();
    club.db
        .conn()
        .execute(
            "UPDATE results SET document = ?2 WHERE id = ?1",
            params![result.0, document.to_string()],
        )
        .unwrap();
    logos.put(ForeignTrackLogo(club.there), &png()).unwrap();
    let forget = || club.db.forget_unused_foreign_tracks(&logos).unwrap();
    assert_eq!(forget(), 0);
    club.db.delete_day(day).unwrap();
    assert_eq!(forget(), 0);
    club.db.delete_day(round).unwrap();
    assert_eq!(forget(), 0, "a result is on it");
    club.db.delete_result(result).unwrap();
    assert!(logos.find(ForeignTrackLogo(club.there)).unwrap().is_some());
    assert_eq!(forget(), 1);
    assert_eq!(club.db.foreign_tracks().unwrap(), []);
    assert!(logos.find(ForeignTrackLogo(club.there)).unwrap().is_none());
}

#[test]
fn which_uuid_a_deleted_driver_had_stays_known() {
    let db = Database::open_in_memory().unwrap();
    let anna = DriverInput::named("Anna", "ANN");
    let anna = db.create_driver(&anna).unwrap().id;
    let team = TeamInput {
        name: "Red".to_owned(),
        short_name: "RED".to_owned(),
        spoken_name: None,
        members: vec![anna],
    };
    let team = db.create_team(&team).unwrap().id;
    let uuids = [
        db.uuid(anna).unwrap().unwrap(),
        db.uuid(team).unwrap().unwrap(),
    ];
    db.add_uuid(anna, new_uuid()).unwrap();
    db.delete_team(team).unwrap();
    let folder = tempfile::tempdir().unwrap();
    db.delete_driver(anna, &Photos::new(folder.path())).unwrap();
    let former = db.former_uuids().unwrap();
    assert_eq!(former[&("driver".to_owned(), anna.0)], uuids[0]);
    assert_eq!(former[&("team".to_owned(), team.0)], uuids[1]);
    assert_eq!(former.len(), 2);
}
