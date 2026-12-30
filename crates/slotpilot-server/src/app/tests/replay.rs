//! Tests of the replay race control plays on every display.

use super::*;

/// The messages sent so far that are replays, as JSON.
fn replays(updates: &mut broadcast::Receiver<String>) -> Vec<Value> {
    std::iter::from_fn(|| updates.try_recv().ok())
        .map(|text| serde_json::from_str::<Value>(&text).unwrap())
        .filter(|message| message["type"] == "replay")
        .collect()
}

#[test]
fn race_control_replays_a_saved_run_on_every_display_until_a_run_starts() {
    let (app, _events, _folder) = app();
    app.handle(r#"{"type":"start","name":"Club race"}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
        .unwrap();
    // A replay waits until no run is under way.
    let id = {
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        app.roster().db().results().unwrap()[0].id.0
    };
    let start = json!({"type": "replay_start", "result": id}).to_string();
    assert_eq!(app.handle(&start, None), Err(ErrorCode::Unauthorized));
    assert_eq!(
        app.handle(r#"{"type":"replay_start","result":999}"#, STAFF),
        Err(ErrorCode::UnknownResult)
    );
    assert_eq!(
        app.handle(r#"{"type":"replay_control","speed":2}"#, STAFF),
        Err(ErrorCode::NotAllowed)
    );
    let mut updates = app.subscribe();
    app.handle(&start, STAFF).unwrap();
    let sent = replays(&mut updates);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["replay"]["result"], id);
    assert_eq!(sent[0]["replay"]["scope"], "all");
    assert_eq!(sent[0]["replay"]["name"], "Club race");
    assert_eq!(sent[0]["replay"]["snapshot"]["kind"], "race");
    // A display connecting now gets it too.
    assert_eq!(app.feed().pending.len(), 3);
    app.handle(r#"{"type":"replay_control","speed":3}"#, STAFF)
        .expect_err("1, 2, 4 or 8");
    app.handle(
        r#"{"type":"replay_control","speed":8,"paused":true}"#,
        STAFF,
    )
    .unwrap();
    let sent = replays(&mut updates);
    assert_eq!(sent[0]["replay"]["speed"], 8);
    assert_eq!(sent[0]["replay"]["paused"], true);
    // Back to setup keeps it; the start ends it at once.
    app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
    assert!(app.replay.lock_or_recover().is_some());
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    let sent = replays(&mut updates);
    assert_eq!(sent.last().unwrap()["replay"], Value::Null);
    assert!(app.replay.lock_or_recover().is_none());
    // Not while a run is under way.
    assert_eq!(app.handle(&start, STAFF), Err(ErrorCode::NotAllowed));
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    app.handle(&start, STAFF).unwrap();
    app.handle(r#"{"type":"replay_stop"}"#, STAFF).unwrap();
    assert_eq!(replays(&mut updates).last().unwrap()["replay"], Value::Null);
}

#[test]
fn a_replay_shows_the_lanes_of_the_result_else_those_of_its_track_here() {
    use slotpilot_store::{ResultLane, ResultTrack};
    let (app, _events, _folder) = app();
    // In colours of its own, not those shown for an unknown track.
    app.change_profiles(|dir, chosen| {
        let tracks = dir.load().tracks;
        let mut track = tracks.into_iter().find(|t| t.id == chosen.track).unwrap();
        for lane in &mut track.lanes {
            lane.color = "#abcdef".to_owned();
        }
        dir.update_track(&track)
    })
    .unwrap();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
        .unwrap();
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
    let here = app.roster().db().results().unwrap().remove(0).result.track;
    let mut saved: slotpilot_store::RaceResult =
        serde_json::from_str(include_str!("../../../assets/sample-result.json")).unwrap();
    let on_track = |lane: Option<usize>| lane.is_some_and(|lane| lane <= here.lanes.len());
    saved.entries.retain(|entry| on_track(entry.lane));
    assert!(here.uuid.is_some() && !here.lanes.is_empty());
    // The colours a replay shows for a result on `track`.
    let shown = |track: ResultTrack, imported: bool| -> Vec<String> {
        let result = slotpilot_store::RaceResult {
            track,
            ..saved.clone()
        };
        let id = {
            let db = app.roster().db();
            if imported {
                db.save_imported_result("theirs", &result)
            } else {
                db.save_result("ours", &result)
            }
            .unwrap()
        };
        let lanes = app.replay_of(id.0).unwrap().snapshot(0).track.lanes;
        lanes.into_iter().map(|lane| lane.color).collect()
    };
    let of_profile = vec!["#abcdef".to_owned(); here.lanes.len()];
    let repainted = ResultTrack {
        lanes: vec![
            ResultLane {
                name: None,
                color: "#123456".to_owned(),
                length_cm: None,
            };
            here.lanes.len()
        ],
        ..here.clone()
    };
    let as_driven = vec!["#123456".to_owned(); here.lanes.len()];
    assert_eq!(shown(repainted.clone(), false), as_driven);
    assert_eq!(shown(repainted, true), as_driven);
    // Saved before results kept their lanes.
    let named = ResultTrack::named(&here.id, &here.name);
    assert_eq!(shown(named.clone(), false), of_profile);
    // A track here by its UUID, whatever its id was there.
    let known = ResultTrack {
        uuid: here.uuid,
        ..ResultTrack::named("theirs", "Theirs")
    };
    assert_eq!(shown(known, true), of_profile);
    // Another track that only has the same id: the usual colours.
    let foreign = shown(named, true);
    assert_eq!(foreign, shown(ResultTrack::named("nowhere", "Away"), true));
    assert_ne!(foreign, of_profile);
}
