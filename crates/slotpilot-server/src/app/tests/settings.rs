//! Tests of the look and of the speech settings.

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
        json!({"output": "auto", "muted": [], "short": [], "prepare": true, "voices": {}})
    );
    let mut updates = app.subscribe();
    let settings = SpeechSettings {
        output: SpeechOutput::Server,
        muted: ["fastest_lap".to_owned()].into(),
        short: ["finished".to_owned()].into(),
        prepare: false,
        voices: [("de".to_owned(), "espeak-ng".to_owned())].into(),
        ..SpeechSettings::default()
    };
    app.set_speech_settings(settings.clone()).unwrap();
    assert_eq!(app.speech_settings(), settings);
    let sent: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
    assert_eq!(sent["type"], "status");
    assert_eq!(
        sent["speech"],
        json!({"output": "server", "muted": ["fastest_lap"], "short": ["finished"], "prepare": false,
               "voices": {"de": "espeak-ng"}})
    );
    drop(app);
    let (app, _events) = app_on(&folder, db);
    assert_eq!(app.speech_settings(), settings);
    assert_eq!(status(&app)["speech"]["output"], "server");
}
