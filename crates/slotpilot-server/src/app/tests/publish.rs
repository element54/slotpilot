//! Tests of what the browsers get: the status, the snapshot and the race
//! events, in order and as the specification describes them.

use super::*;

#[test]
fn race_events_follow_the_snapshot_to_every_browser() {
    let (app, _events, _folder) = app();
    let mut updates = app.subscribe();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    let first: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
    assert_eq!(first["type"], "snapshot");
    let second: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
    assert_eq!(
        second,
        json!({"type": "announcements", "events": [{"kind": "race_started"}]})
    );
    // Nothing new happened: only the snapshot.
    app.tick();
    let third: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
    assert_eq!(third["type"], "snapshot");
    assert!(updates.try_recv().is_err());
}

#[test]
fn the_messages_match_the_specification() {
    let (app, events, _folder) = app();
    let mut updates = app.subscribe();
    let anna = add_driver(&app, "Anna");
    let assign = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
    app.handle(&assign.to_string(), STAFF).unwrap();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    for lane in [0, 1, 0, 1] {
        let pass = json!({"type": "sim_pass", "lane": lane});
        app.handle(&pass.to_string(), STAFF).unwrap();
        app.main_event(events.try_recv().unwrap());
    }
    let penalty = json!({"type": "give_penalty", "lane": 0, "name": "Pushing",
                         "penalty": {"kind": "time", "time_ms": 5000}});
    app.handle(&penalty.to_string(), STAFF).unwrap();
    let correction = json!({"type": "correct", "lane": 1,
                            "correction": {"kind": "adjust_laps", "laps": 1}});
    app.handle(&correction.to_string(), STAFF).unwrap();
    app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"end"}"#, STAFF).unwrap();

    let mut messages: Vec<Value> = std::iter::from_fn(|| updates.try_recv().ok())
        .map(|text| serde_json::from_str(&text).unwrap())
        .collect();
    messages.push(snapshot(&app));
    messages.push(status(&app));
    messages.push(serde_json::from_str(&error_json(ErrorCode::NotAllowed)).unwrap());
    let last = messages
        .iter()
        .rev()
        .find(|m| m["type"] == "snapshot")
        .unwrap();
    assert_eq!(last["state"], "over");
    assert!(last["podium"].is_object(), "{last}");
    assert!(messages.iter().any(|m| m["type"] == "announcements"));
    let schema = json!({"$ref": "#/components/schemas/ServerMessage"});
    for message in &messages {
        crate::openapi::assert_matches(schema.clone(), message);
    }
}

async fn next(feed: &mut Feed) -> Value {
    serde_json::from_str(&feed.next().await.unwrap()).unwrap()
}

#[tokio::test]
async fn a_browser_gets_the_status_and_then_the_snapshot() {
    let (app, _events, _folder) = app();
    let mut feed = app.feed();
    let status = next(&mut feed).await;
    assert_eq!(status["type"], "status");
    assert_eq!(status["devices"][0]["kind"], "simulator");
    assert_eq!(status["speech"]["output"], "auto");
    assert_eq!(status["recovery"], Value::Null);
    assert_eq!(status["mini"]["length"]["kind"], "laps");
    assert!(status["penalty_rules"]["catalog"].is_array());
    assert_eq!(status["profiles"]["tracks"][0]["id"], "standard");
    let snapshot = next(&mut feed).await;
    assert_eq!(snapshot["type"], "snapshot");
    // What the status carries is no part of the snapshot.
    for field in [
        "speech",
        "controller",
        "recovery",
        "mini",
        "penalty_rules",
        "profiles",
    ] {
        assert!(snapshot.get(field).is_none(), "{field} in {snapshot}");
    }
    assert!(feed.updates.try_recv().is_err());
}

#[test]
fn the_status_is_sent_again_only_when_it_changes() {
    let (app, _events, folder) = app();
    let mut updates = app.subscribe();
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    assert_eq!(sent(&mut updates), ["snapshot", "announcements"]);
    app.tick();
    app.tick();
    assert_eq!(sent(&mut updates), ["snapshot", "snapshot"]);

    // The controller's connection.
    app.link().suspend(true);
    app.tick();
    assert_eq!(sent(&mut updates), ["status", "snapshot"]);
    assert_eq!(status(&app)["devices"][0]["state"], "testing");
    app.link().suspend(false);
    app.tick();
    assert_eq!(sent(&mut updates), ["status", "snapshot"]);
    app.tick();
    assert_eq!(sent(&mut updates), ["snapshot"]);

    // The speech settings.
    let settings = SpeechSettings {
        output: SpeechOutput::Browser,
        ..app.speech_settings()
    };
    app.set_speech_settings(settings.clone()).unwrap();
    assert_eq!(sent(&mut updates), ["status", "snapshot"]);
    app.set_speech_settings(settings).unwrap();
    assert_eq!(sent(&mut updates), ["snapshot"]);

    // The profile lists, back in setup.
    app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
    app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
    sent(&mut updates);
    fs::copy(
        folder.path().join("races/laps-10.json"),
        folder.path().join("races/copy.json"),
    )
    .unwrap();
    app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
    assert_eq!(sent(&mut updates), ["status", "snapshot"]);
    let races = &status(&app)["profiles"]["races"];
    assert!(races.as_array().unwrap().iter().any(|r| r["id"] == "copy"));

    // The mini race's settings.
    let mini = json!({"type": "set_mini", "mini": {"length": {"kind": "laps", "laps": 3}}});
    app.handle(&mini.to_string(), STAFF).unwrap();
    assert_eq!(sent(&mut updates), ["status", "snapshot"]);
    assert_eq!(status(&app)["mini"]["length"]["laps"], 3);
}

#[tokio::test]
async fn a_browser_that_missed_messages_gets_the_status_again() {
    let (app, _events, _folder) = app();
    let mut feed = app.feed();
    assert_eq!(next(&mut feed).await["type"], "status");
    assert_eq!(next(&mut feed).await["type"], "snapshot");
    app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
    // More than the channel holds for a browser that does not read.
    for _ in 0..100 {
        app.tick();
    }
    let status = next(&mut feed).await;
    assert_eq!(status["type"], "status");
    assert!(feed.missed() > 30, "{}", feed.missed());
    let snapshot = next(&mut feed).await;
    assert_eq!(snapshot["type"], "snapshot");
    assert_eq!(snapshot["state"], "running");
    // And whether a replay plays on every display, which ended meanwhile.
    let replay = next(&mut feed).await;
    assert_eq!(replay["type"], "replay");
    assert_eq!(replay["replay"], Value::Null);
    // Then what is sent from now on, not the messages still queued.
    assert!(feed.updates.try_recv().is_err());
    app.tick();
    assert_eq!(next(&mut feed).await["type"], "snapshot");
    assert!(feed.updates.try_recv().is_err());
}
