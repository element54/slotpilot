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
