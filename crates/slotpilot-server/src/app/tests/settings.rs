//! Tests of the look and of the speech settings.

use slotpilot_store::speech_entries::from_former;

use super::*;

#[test]
fn the_revision_starts_at_the_start_and_changes_with_each_change_of_the_look() {
    let start = SystemTime::UNIX_EPOCH + Duration::from_millis(1_766_000_000_123);
    assert_eq!(first_revision(start), 1_766_000_000_123);
    let (app, _events, _folder) = app();
    let first = app.appearance().revision;
    app.themes_changed();
    let second = app.appearance().revision;
    assert_ne!(second, first);
    choose(&app, Some("club/colours"), Some("club/night"));
    app.package_deleted("other").unwrap();
    app.package_deleted("clu").unwrap();
    assert_eq!(app.appearance().display.as_deref(), Some("club/colours"));
    let third = app.appearance().revision;
    app.package_deleted("club").unwrap();
    let notice = app.appearance();
    assert_eq!((notice.display, notice.interface), (None, None));
    assert_ne!(notice.revision, third);
    assert_eq!(
        app.roster().db().appearance().unwrap(),
        Appearance::default()
    );
}

#[test]
fn speech_settings_reach_every_browser_and_survive_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, _events) = app_on(&folder, db.clone());
    assert_eq!(
        status(&app)["speech"],
        json!({
            "speak": true,
            "entries": [
                {"id": "piper", "kind": "piper", "language": null, "speaks": []},
                {"id": "espeak-ng", "kind": "espeak-ng", "language": null, "speaks": []},
                {"id": "browser", "kind": "browser", "language": null, "speaks": null},
            ],
            "fallback_after_s": 3,
            "muted": [], "short": [], "prepare": true, "output": "auto", "voices": {},
        })
    );
    let mut updates = app.subscribe();
    let settings = SpeechSettings {
        entries: from_former(
            SpeechOutput::Server,
            &[("de".to_owned(), "espeak-ng".to_owned())].into(),
        )
        .1,
        fallback_after_s: 5,
        muted: ["fastest_lap".to_owned()].into(),
        short: ["finished".to_owned()].into(),
        prepare: false,
        ..SpeechSettings::default()
    };
    app.set_speech_settings(settings.clone()).unwrap();
    assert_eq!(app.speech_settings(), settings);
    let sent: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
    assert_eq!(sent["type"], "status");
    assert_eq!(
        sent["speech"],
        json!({
            "speak": true,
            "entries": [
                {"id": "espeak-ng-de", "kind": "espeak-ng", "language": "de", "speaks": []},
                {"id": "piper", "kind": "piper", "language": null, "speaks": []},
                {"id": "espeak-ng", "kind": "espeak-ng", "language": null, "speaks": []},
            ],
            "fallback_after_s": 5,
            "muted": ["fastest_lap"], "short": ["finished"], "prepare": false,
            "output": "server", "voices": {},
        })
    );
    drop(app);
    let (app, _events) = app_on(&folder, db);
    assert_eq!(app.speech_settings(), settings);
    assert_eq!(status(&app)["speech"]["output"], "server");
}

#[test]
fn the_displays_hear_which_entries_have_a_voice() {
    use crate::speech::tests::{add_voice, speech};

    let folder = tempfile::tempdir().unwrap();
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let (app, _events) = app_on(&folder, db);
    let (speech, _, voices) = speech(true, true);
    add_voice(voices.path(), "de", "de_DE-a");
    app.follow_voices({
        let speech = speech.clone();
        move || speech.voices()
    });
    speech.on_voices_changed({
        let app = app.clone();
        move || app.refresh_voices()
    });
    let speaks = |status: &Value| {
        let entries = status["speech"]["entries"].as_array().unwrap();
        let speaks: Vec<_> = entries
            .iter()
            .map(|entry| entry["speaks"].clone())
            .collect();
        json!(speaks)
    };
    assert_eq!(speaks(&status(&app)), json!([["de"], ["de", "en"], null]));

    // A voice installed or deleted: the service clears the cache.
    let mut updates = app.subscribe();
    let mut sent = || {
        let message: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(message["type"], "status");
        speaks(&message)
    };
    add_voice(voices.path(), "en", "en_GB-a");
    speech.forget_cache();
    assert_eq!(sent(), json!([["de", "en"], ["de", "en"], null]));
    // One put there by hand is found the next time it looks.
    add_voice(voices.path(), "fr", "fr_FR-a");
    app.refresh_voices();
    assert_eq!(
        sent(),
        json!([["de", "en", "fr"], ["de", "en", "fr"], null])
    );
    app.refresh_voices();
    speech.forget_cache();
    assert!(updates.try_recv().is_err(), "nothing changed");

    let settings = SpeechSettings {
        entries: from_former(
            SpeechOutput::Server,
            &[("de".to_owned(), "gone".to_owned())].into(),
        )
        .1,
        ..SpeechSettings::default()
    };
    app.set_speech_settings(settings).unwrap();
    assert_eq!(speaks(&status(&app))[0], json!([]), "the voice is missing");
}
