use super::*;
use serde_json::json;

const EXAMPLE: &str = include_str!("../../../../schemas/examples/extension.v1.plugin.json");
const MINIMAL: &str = include_str!("../../../../schemas/examples/extension.v1.plugin-minimal.json");

fn plugin_of(manifest: &str) -> Value {
    let manifest: Value = serde_json::from_str(manifest).unwrap();
    crate::extensions::first_part(&manifest, crate::extensions::Kind::Plugin).unwrap()
}

/// `base` with the value at the JSON pointer `path` set, or removed for
/// `None`.
fn with(base: &Value, path: &str, value: Option<Value>) -> Value {
    let mut result = base.clone();
    let (parent, key) = path.rsplit_once('/').unwrap();
    match (result.pointer_mut(parent).unwrap(), value) {
        (Value::Object(map), Some(value)) => {
            map.insert(key.to_owned(), value);
        }
        (Value::Object(map), None) => {
            map.remove(key);
        }
        (Value::Array(list), Some(value)) => list[key.parse::<usize>().unwrap()] = value,
        _ => panic!("{path} is in no object or array"),
    }
    result
}

fn refusal(plugin: &Value) -> (Reason, Option<String>) {
    let error = PluginFile::from_value(plugin).unwrap_err();
    (error.reason, error.field)
}

#[test]
fn the_example_is_read_with_its_views_blocks_and_settings() {
    let plugin = PluginFile::from_value(&plugin_of(EXAMPLE)).unwrap();
    assert_eq!(plugin.role, Role::Read);
    assert!(plugin.features.is_empty() && plugin.http.is_empty());
    let settings: Vec<&str> = plugin.settings.fields().map(|f| f.key.as_str()).collect();
    assert_eq!(settings, ["club", "units"]);
    let views: Vec<String> = plugin
        .views
        .iter()
        .map(|view| view.view_id("lap-board"))
        .collect();
    assert_eq!(views, ["lap-board", "lap-board.split"]);
    assert_eq!(plugin.views[1].shape, Shape::Tall);
    assert_eq!(plugin.views[1].settings.fields().count(), 3);
    assert_eq!(plugin.blocks[0].block_type("lap-board"), "lap-board.laps");
    assert_eq!(
        plugin.blocks[0].size,
        BlockSize {
            min: [2, 1],
            preferred: [4, 3]
        }
    );
    let files: Vec<(String, String)> = plugin
        .files()
        .into_iter()
        .map(|file| (file.field, file.path))
        .collect();
    assert_eq!(
        files,
        [
            ("plugin.views[0].module".into(), "web/board.js".into()),
            ("plugin.views[1].module".into(), "web/split.mjs".into()),
            ("plugin.blocks[0].module".into(), "web/laps-block.js".into()),
        ]
    );
}

#[test]
fn what_is_left_out_has_its_default() {
    let plugin = PluginFile::from_value(&plugin_of(MINIMAL)).unwrap();
    assert_eq!(plugin.role, Role::Read);
    assert!(plugin.settings.is_empty() && plugin.views.is_empty());
    let block = &plugin.blocks[0];
    assert_eq!(block.size, BlockSize::default());
    assert_eq!(block.size.min, [1, 1]);
    assert!(!block.lanes && block.settings.is_empty() && block.note.is_none());
    let view = json!({"title": "Board", "module": "a.js"});
    let plugin = PluginFile::from_value(&json!({"views": [view]})).unwrap();
    assert_eq!(plugin.views[0].shape, Shape::Wide);
    assert_eq!(plugin.views[0].view_id("club"), "club");
}

#[test]
fn a_written_plugin_is_read_back_the_same() {
    for example in [EXAMPLE, MINIMAL] {
        let plugin = PluginFile::from_value(&plugin_of(example)).unwrap();
        let written = serde_json::to_value(&plugin).unwrap();
        assert_eq!(PluginFile::from_value(&written).unwrap(), plugin);
    }
}

#[test]
fn every_role_is_known_but_only_read_is_granted() {
    let full = plugin_of(MINIMAL);
    let role = |role: &str| with(&full, "/role", Some(json!(role)));
    assert_eq!(
        PluginFile::from_value(&role("read")).unwrap().role,
        Role::Read
    );
    for (text, known) in [("race_control", Role::RaceControl), ("admin", Role::Admin)] {
        assert_eq!(Role::parse(text), Some(known));
        assert_eq!(
            refusal(&role(text)),
            (Reason::FeatureMissing, Some("plugin.role".into())),
            "{text}"
        );
    }
    assert_eq!(
        refusal(&role("owner")),
        (Reason::BadValue, Some("plugin.role".into()))
    );
}

#[test]
fn what_a_later_version_runs_is_refused_with_its_field() {
    let full = plugin_of(MINIMAL);
    let set = |path: &str, value: Value| with(&full, path, Some(value));
    let host = json!([{"type": "text", "key": "lamp_host", "label": "Lamp"}]);
    for (sample, field) in [
        (set("/service", json!("service.js")), "plugin.service"),
        (
            set("/format", json!({"title": {"en": "Points race"}})),
            "plugin.format",
        ),
        (
            set("/http", json!(["https://hooks.example.net/api/"])),
            "plugin.http[0]",
        ),
        (
            with(
                &set("/settings", host.clone()),
                "/http",
                Some(json!(["http://{lamp_host}/json/state"])),
            ),
            "plugin.http[0]",
        ),
        (
            set(
                "/settings",
                json!([{"type": "switch", "key": "on", "label": "On"},
                       {"type": "secret", "key": "token", "label": "Token"}]),
            ),
            "plugin.settings[1]",
        ),
        (
            set(
                "/settings",
                json!([{"type": "group", "key": "g", "label": "G", "fields": [
                    {"type": "secret", "key": "token", "label": "Token"}]}]),
            ),
            "plugin.settings[0].fields[0]",
        ),
        (set("/features", json!(["publish"])), "plugin.features[0]"),
        // Without views or blocks: what it asks for is told first.
        (
            with(&set("/service", json!("s.js")), "/blocks", Some(json!([]))),
            "plugin.service",
        ),
    ] {
        let (reason, at) = refusal(&sample);
        assert_eq!(
            (reason, at.as_deref()),
            (Reason::FeatureMissing, Some(field)),
            "{sample}"
        );
    }
    let error = PluginFile::from_value(&set("/service", json!("s.js"))).unwrap_err();
    assert!(error.detail.contains("cannot do this yet"), "{error}");
    assert!(FEATURES.is_empty());
}

#[test]
fn http_targets_are_checked_before_they_are_refused() {
    let full = plugin_of(MINIMAL);
    let host = json!([{"type": "text", "key": "lamp_host", "label": "Lamp"},
                      {"type": "number", "key": "port", "label": "Port"}]);
    let full = with(&full, "/settings", Some(host));
    let http = |target: &str| with(&full, "/http", Some(json!([target])));
    for target in [
        "https://user@hooks.example.net/",
        "https://hooks.example.net/a/../b",
        "https://hooks.example.net/%2e%2e/b",
        "https://hooks.example.net",
        "http://{lamp_host}.example.net/",
        "http://{port}/",
        "http://{missing}/",
        "ftp://hooks.example.net/",
    ] {
        assert_eq!(
            refusal(&http(target)),
            (Reason::BadValue, Some("plugin.http[0]".into())),
            "{target}"
        );
    }
    assert_eq!(
        refusal(&with(&full, "/http", Some(json!("https://a/")))),
        (Reason::BadValue, Some("plugin.http".into()))
    );
}

#[test]
fn each_rule_is_told_with_its_reason_and_field() {
    let full = plugin_of(EXAMPLE);
    let set = |path: &str, value: Value| with(&full, path, Some(value));
    let without = |path: &str| with(&full, path, None);
    let block = "/blocks/0";
    let at = "plugin.blocks[0]";
    let many = |count: usize, item: Value| Value::Array(vec![item; count]);
    for (sample, reason, field) in [
        (json!([]), Reason::BadManifest, "plugin".to_owned()),
        (
            set("/script", json!("a.js")),
            Reason::UnknownValue,
            "plugin.script".into(),
        ),
        (
            set("/features", json!(["Publish"])),
            Reason::BadValue,
            "plugin.features[0]".into(),
        ),
        (
            set("/features", many(MAX_FEATURES + 1, json!("a"))),
            Reason::BadValue,
            "plugin.features".into(),
        ),
        (
            set(
                "/settings",
                json!([{"type": "color", "key": "c", "label": "C"}]),
            ),
            Reason::BadValue,
            "plugin.settings[0].type".into(),
        ),
        (
            set("/views", json!({})),
            Reason::BadValue,
            "plugin.views".into(),
        ),
        (
            set("/views", many(MAX_VIEWS + 1, json!({}))),
            Reason::BadValue,
            "plugin.views".into(),
        ),
        (
            set("/views/1/name", json!("Split")),
            Reason::BadValue,
            "plugin.views[1].name".into(),
        ),
        (
            without("/views/1/name"),
            Reason::BadValue,
            "plugin.views[1].name".into(),
        ),
        (
            without("/views/0/title"),
            Reason::BadValue,
            "plugin.views[0].title".into(),
        ),
        (
            set("/views/0/title", json!("x".repeat(MAX_TITLE_CHARS + 1))),
            Reason::BadValue,
            "plugin.views[0].title".into(),
        ),
        (
            set("/views/0/note", json!({"en": ""})),
            Reason::BadValue,
            "plugin.views[0].note.en".into(),
        ),
        (
            set("/views/0/shape", json!("square")),
            Reason::BadValue,
            "plugin.views[0].shape".into(),
        ),
        (
            set("/views/0/lanes", json!("yes")),
            Reason::BadValue,
            "plugin.views[0].lanes".into(),
        ),
        (
            set(
                "/views/0/settings",
                json!([{"type": "secret", "key": "k", "label": "K"}]),
            ),
            Reason::BadValue,
            "plugin.views[0].settings[0].type".into(),
        ),
        (
            set(&format!("{block}/module"), json!("web/laps.ts")),
            Reason::WrongFileKind,
            format!("{at}.module"),
        ),
        (
            set(&format!("{block}/module"), json!("../laps.js")),
            Reason::UnsafePath,
            format!("{at}.module"),
        ),
        (
            set(&format!("{block}/module"), json!(3)),
            Reason::BadPath,
            format!("{at}.module"),
        ),
        (
            without(&format!("{block}/name")),
            Reason::BadValue,
            format!("{at}.name"),
        ),
        (
            set(
                "/blocks",
                json!([full["blocks"][0].clone(), full["blocks"][0].clone()]),
            ),
            Reason::BadValue,
            "plugin.blocks[1].name".into(),
        ),
        (
            set(&format!("{block}/icon"), json!("wind")),
            Reason::UnknownValue,
            format!("{at}.icon"),
        ),
        (
            set(&format!("{block}/size/min"), json!([0, 1])),
            Reason::BadValue,
            format!("{at}.size.min"),
        ),
        (
            set(&format!("{block}/size/min"), json!([2, 1, 1])),
            Reason::BadValue,
            format!("{at}.size.min"),
        ),
        (
            set(&format!("{block}/size/preferred"), json!([25, 1])),
            Reason::BadValue,
            format!("{at}.size.preferred"),
        ),
        (
            set(&format!("{block}/size/preferred"), json!([1, 3])),
            Reason::BadValue,
            format!("{at}.size.preferred"),
        ),
        (
            without(&format!("{block}/size/preferred")),
            Reason::BadValue,
            format!("{at}.size.preferred"),
        ),
        (
            set("/blocks", many(MAX_BLOCKS + 1, json!({}))),
            Reason::BadValue,
            "plugin.blocks".into(),
        ),
        (
            with(&set("/views", json!([])), "/blocks", Some(json!([]))),
            Reason::BadValue,
            "plugin".into(),
        ),
    ] {
        assert_eq!(refusal(&sample), (reason, Some(field)), "{sample}");
    }
}

#[test]
fn the_files_a_plugin_may_hold_are_told_by_their_extension() {
    for (path, kind) in [
        ("web/board.js", Some(FileKind::Script)),
        ("board.mjs", Some(FileKind::Script)),
        ("board.css", Some(FileKind::Style)),
        (
            "sounds/go.ogg",
            Some(FileKind::Sound(crate::melodies::AudioType::Ogg)),
        ),
        (
            "go.mp3",
            Some(FileKind::Sound(crate::melodies::AudioType::Mp3)),
        ),
        (
            "go.wav",
            Some(FileKind::Sound(crate::melodies::AudioType::Wav)),
        ),
        ("tracks.json", Some(FileKind::Data)),
        ("logo.png", file_kind_in(false, "logo.png")),
        ("board.ts", None),
        ("board.html", None),
        ("board.JS", None),
    ] {
        assert_eq!(file_kind_in(true, path), kind, "{path}");
    }
    // A package without a plugin holds none of them.
    for path in ["a.js", "a.mjs", "a.css", "a.ogg", "a.json"] {
        assert_eq!(file_kind_in(false, path), None, "{path}");
    }
}

#[test]
fn the_rights_a_plugin_asks_for_are_read_leniently() {
    assert_eq!(PluginRights::peek(&json!({})), PluginRights::default());
    assert_eq!(
        PluginRights::peek(&json!({
            "role": "race_control",
            "http": ["https://hooks.example.net/api/", "http://{lamp}/state"]
        })),
        PluginRights {
            role: Role::RaceControl,
            http: vec![
                "https://hooks.example.net/api/".into(),
                "http://{lamp}/state".into()
            ],
        }
    );
    // A role not known counts as the most; a target that is no text as
    // its JSON; anything else as none.
    for role in [json!("boss"), json!(3), json!(null)] {
        assert_eq!(PluginRights::peek(&json!({"role": role})).role, Role::Admin);
    }
    assert_eq!(
        PluginRights::peek(&json!({"http": [1, "https://a.example/"]})).http,
        ["1", "https://a.example/"]
    );
    assert_eq!(PluginRights::peek(&json!({"http": "x"})).http, ["x"]);
    assert_eq!(PluginRights::peek(&json!([1])), PluginRights::default());
}

#[test]
fn rights_beyond_those_approved_are_a_higher_role_and_new_targets() {
    let read = PluginRights::default();
    let rights = |role: Role, http: &[&str]| PluginRights {
        role,
        http: http.iter().map(|text| text.to_string()).collect(),
    };
    assert_eq!(read.beyond(&read), None);
    // Fewer or the same rights ask for nothing more.
    let approved = rights(
        Role::RaceControl,
        &["https://a.example/", "https://b.example/"],
    );
    assert_eq!(read.beyond(&approved), None);
    assert_eq!(
        rights(Role::Read, &["https://b.example/"]).beyond(&approved),
        None
    );
    assert_eq!(
        rights(Role::Admin, &["https://a.example/", "https://c.example/"]).beyond(&approved),
        Some(MoreRights {
            role: Some(Role::Admin),
            http: vec!["https://c.example/".into()],
        })
    );
    assert_eq!(
        rights(Role::RaceControl, &[]).beyond(&read),
        Some(MoreRights {
            role: Some(Role::RaceControl),
            http: vec![],
        })
    );
    // Roles go read, race control, admin.
    assert!(Role::Read < Role::RaceControl && Role::RaceControl < Role::Admin);
}
