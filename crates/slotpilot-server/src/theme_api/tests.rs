use std::fs;
use std::io::{Cursor, Write};

use axum::Router;
use axum::body::Body;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use slotpilot_store::{Database, Extensions};
use tempfile::TempDir;
use zip::write::{SimpleFileOptions, ZipWriter};

use super::*;
use crate::app::tests::{app, status as live_status};
use crate::extension_api::ExtensionState;
use crate::test_support::{Login, Reply, assert_problem, request, send};

const BUILTIN: [&str; 3] = [
    "slotpilot-masters-of-the-circuit",
    "slotpilot-neon",
    "slotpilot-scanner",
];

const SVG_LOGO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#0ea5e9"/></svg>"##;

fn woff2() -> Vec<u8> {
    let mut bytes = b"wOF2".to_vec();
    bytes.extend_from_slice(&[0; 60]);
    bytes
}

fn manifest(id: &str) -> Value {
    json!({
        "format": "slotpilot.extension",
        "api": 1,
        "kind": "theme",
        "id": id,
        "name": "Club colours",
        "version": "2.1.0",
        "theme": {
            "light": {"accent": "#0ea5e9"},
            "dark": {"accent": "#38bdf8", "leader": "#facc15"},
            "fonts": {
                "text": {"family": "Club Sans", "files": [
                    {"file": "fonts/club-sans.woff2", "weight": "100 900", "style": "italic"},
                    {"file": "fonts/club-sans.woff2"}
                ]},
                "numbers": {"family": "JetBrains Mono"}
            },
            "logo": {"light": "images/logo.svg"},
            "background": {"dark": "images/logo.svg", "fit": "tile"}
        }
    })
}

/// The files of a valid theme `id`, the manifest first.
fn theme_files(id: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        (
            "extension.json".into(),
            serde_json::to_vec_pretty(&manifest(id)).unwrap(),
        ),
        ("fonts/club-sans.woff2".into(), woff2()),
        ("images/logo.svg".into(), SVG_LOGO.to_vec()),
    ]
}

fn zip_of(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        zip.start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

struct Fixture {
    service: Router,
    app: App,
    admin: String,
    race_control: String,
    _folder: TempDir,
}

/// The themes and the extension packages, as the service serves them.
fn fixture() -> Fixture {
    let (app, _events, folder) = app();
    let auth = Auth::new(Database::open_in_memory().unwrap());
    let admin = auth.setup("Anna", "anna-password").unwrap().token;
    auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
        .unwrap();
    let race_control = auth
        .login("Bert", "bert-password", "127.0.0.1".parse().unwrap())
        .unwrap()
        .token;
    let routes = router(ThemeState {
        auth: auth.clone(),
        app: app.clone(),
    })
    .merge(crate::extension_api::router(ExtensionState::new(
        auth.clone(),
        app.clone(),
    )));
    let service = crate::cors::cross_origins(routes.split_for_parts().0, auth);
    Fixture {
        service,
        app,
        admin,
        race_control,
        _folder: folder,
    }
}

impl Fixture {
    fn extensions(&self) -> &Extensions {
        self.app.extensions()
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        login: Login<'_>,
        body: Option<Value>,
    ) -> Reply {
        let mut sent = request(method, path, login);
        let body = match body {
            Some(body) => {
                sent = sent.header("content-type", "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        send(&self.service, sent.body(body).unwrap()).await
    }

    async fn public(&self, path: &str) -> Reply {
        let reply = self.call(Method::GET, path, Login::None, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}");
        reply
    }

    async fn appearance(&self) -> Value {
        let body = self.public("/api/appearance").await.json();
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Appearance"}), &body);
        body
    }

    async fn choose(&self, login: Login<'_>, display: Value, interface: Value) -> Reply {
        let body = json!({"display": display, "interface": interface});
        self.call(Method::PUT, "/api/settings/appearance", login, Some(body))
            .await
    }

    async fn choose_as_admin(&self, display: Value, interface: Value) -> Value {
        let reply = self
            .choose(Login::Cookie(&self.admin), display, interface)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.json());
        reply.json()
    }

    /// Puts the theme `id` into the data folder by hand.
    fn copy_in(&self, id: &str, files: &[(String, Vec<u8>)]) {
        let root = self.extensions().folder().join(id);
        for (name, content) in files {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
    }

    async fn upload(&self, files: &[(String, Vec<u8>)]) {
        let sent = request(Method::POST, "/api/extensions", Login::Cookie(&self.admin))
            .body(Body::from(zip_of(files)))
            .unwrap();
        let reply = send(&self.service, sent).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.json());
    }

    fn revision(&self) -> u64 {
        self.app.appearance().revision
    }
}

#[tokio::test]
async fn the_standard_applies_everywhere_until_a_theme_is_chosen() {
    let f = fixture();
    let body = f.appearance().await;
    assert_eq!(
        body,
        json!({
            "display": null,
            "interface": null,
            "chosen": {"display": null, "interface": null},
            "revision": f.revision(),
        })
    );
    // The revision starts at the start of the service, in ms.
    let now = first_revision_now();
    assert!(
        f.revision() > now - 60_000 && f.revision() <= now + 10,
        "{}",
        f.revision()
    );
}

fn first_revision_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

#[tokio::test]
async fn the_themes_are_read_without_a_login() {
    let f = fixture();
    for path in [
        "/api/appearance",
        "/api/themes",
        "/api/themes/standard",
        "/api/themes/slotpilot-neon",
    ] {
        f.public(path).await;
    }
}

#[tokio::test]
async fn the_list_has_the_standard_the_built_in_themes_and_the_own_with_problems() {
    let f = fixture();
    let body = f.public("/api/themes").await.json();
    crate::openapi::assert_matches(
        json!({"type": "array", "items": {"$ref": "#/components/schemas/ThemeSummary"}}),
        &body,
    );
    let ids: Vec<&str> = body
        .as_array()
        .unwrap()
        .iter()
        .map(|theme| theme["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["standard", BUILTIN[0], BUILTIN[1], BUILTIN[2]]);
    assert_eq!(
        body[0],
        json!({"id": "standard", "name": "Standard", "version": null, "builtin": true})
    );
    assert!(
        body.as_array()
            .unwrap()
            .iter()
            .all(|t| t["builtin"] == true)
    );
    assert_eq!(body[2]["name"], "Neon");

    f.copy_in("club", &theme_files("club"));
    let mut faulty = theme_files("faulty");
    faulty.push(("app.js".into(), b"alert(1)".to_vec()));
    f.copy_in("faulty", &faulty);
    let body = f.public("/api/themes").await.json();
    assert_eq!(
        body[4],
        json!({"id": "club", "name": "Club colours", "version": "2.1.0", "builtin": false})
    );
    assert_eq!(body[5]["id"], "faulty");
    assert_eq!(body[5]["builtin"], false);
    assert_eq!(body[5]["problem"]["code"], "forbidden_file");
    assert_eq!(body[5]["problem"]["file"], "app.js");
}

#[tokio::test]
async fn a_built_in_theme_gives_its_values_and_the_addresses_of_its_files() {
    let f = fixture();
    let body = f.public("/api/themes/slotpilot-neon").await.json();
    crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Theme"}), &body);
    assert_eq!(body["id"], "slotpilot-neon");
    assert_eq!(body["name"], "Neon");
    assert_eq!(body["version"], "1.0.0");
    assert_eq!(body["builtin"], true);
    let checked = f.extensions().read("slotpilot-neon").unwrap();
    let theme = checked.manifest.theme.as_ref().unwrap();
    assert_eq!(body["light"], json!(theme.light));
    assert_eq!(body["dark"], json!(theme.dark));
    assert_eq!(
        body["fonts"]["text"],
        json!({"family": "Jost", "files": []})
    );
    assert_eq!(body["background"]["fit"], "cover");
    let urls = [
        &body["logo"]["light"],
        &body["logo"]["dark"],
        &body["background"]["light"],
        &body["background"]["dark"],
    ];
    for url in urls {
        let url = url.as_str().unwrap();
        let (path, version) = url.split_once("?v=").unwrap();
        let file = path
            .strip_prefix("/api/extensions/slotpilot-neon/files/")
            .unwrap();
        assert_eq!(version, checked.files[file].hash, "{url}");
        assert_eq!(version.len(), 16);
        // The address serves the file.
        let served = f.call(Method::GET, url, Login::None, None).await;
        assert_eq!(served.status, StatusCode::OK, "{url}");
    }
    assert_eq!(
        body["logo"]["dark"].as_str().unwrap().split('?').next(),
        Some("/api/extensions/slotpilot-neon/files/images/logo-dark.svg")
    );
}

#[tokio::test]
async fn an_own_theme_gives_its_fonts_with_their_files() {
    let f = fixture();
    f.upload(&theme_files("club")).await;
    let body = f.public("/api/themes/club").await.json();
    crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Theme"}), &body);
    let checked = f.extensions().read("club").unwrap();
    let font = format!(
        "/api/extensions/club/files/fonts/club-sans.woff2?v={}",
        checked.files["fonts/club-sans.woff2"].hash
    );
    let logo = format!(
        "/api/extensions/club/files/images/logo.svg?v={}",
        checked.files["images/logo.svg"].hash
    );
    assert_eq!(
        body,
        json!({
            "id": "club",
            "name": "Club colours",
            "version": "2.1.0",
            "builtin": false,
            "light": {"accent": "#0ea5e9"},
            "dark": {"accent": "#38bdf8", "leader": "#facc15"},
            "fonts": {
                "text": {"family": "Club Sans", "files": [
                    {"url": font, "weight": "100 900", "style": "italic"},
                    {"url": font, "weight": null, "style": null},
                ]},
                "numbers": {"family": "JetBrains Mono", "files": []},
            },
            "logo": {"light": logo, "dark": null},
            "background": {"light": null, "dark": logo, "fit": "tile"},
        })
    );
}

#[tokio::test]
async fn the_standard_sets_nothing_and_an_unknown_or_faulty_theme_is_refused() {
    let f = fixture();
    let body = f.public("/api/themes/standard").await.json();
    assert_eq!(
        body,
        json!({
            "id": "standard", "name": "Standard", "version": null, "builtin": true,
            "light": {}, "dark": {}, "fonts": {},
            "logo": {"light": null, "dark": null},
            "background": {"light": null, "dark": null, "fit": "cover"},
        })
    );
    let reply = f
        .call(Method::GET, "/api/themes/missing", Login::None, None)
        .await;
    assert_problem(&reply, ErrorCode::UnknownTheme);
    let mut faulty = theme_files("faulty");
    faulty.push(("app.js".into(), b"alert(1)".to_vec()));
    f.copy_in("faulty", &faulty);
    let reply = f
        .call(Method::GET, "/api/themes/faulty", Login::None, None)
        .await;
    assert_problem(&reply, ErrorCode::ThemeUnusable);
    assert_eq!(reply.json()["reason"], "forbidden_file");
    // A package of another kind is no theme.
    let mut layout = manifest("board");
    layout["kind"] = json!("layout");
    layout.as_object_mut().unwrap().remove("theme");
    f.copy_in(
        "board",
        &[(
            "extension.json".into(),
            serde_json::to_vec(&layout).unwrap(),
        )],
    );
    let reply = f
        .call(Method::GET, "/api/themes/board", Login::None, None)
        .await;
    assert_problem(&reply, ErrorCode::UnknownTheme);
}

#[tokio::test]
async fn only_administrators_choose_and_only_themes_without_a_problem() {
    let f = fixture();
    let neon = json!("slotpilot-neon");
    let reply = f.choose(Login::None, neon.clone(), json!(null)).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let reply = f
        .choose(Login::Cookie(&f.race_control), neon.clone(), json!(null))
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);

    let reply = f
        .choose(Login::Cookie(&f.admin), json!(null), json!("missing"))
        .await;
    assert_problem(&reply, ErrorCode::UnknownTheme);
    assert_eq!(reply.json()["field"], "interface");

    let mut faulty = theme_files("faulty");
    faulty.push(("app.js".into(), b"alert(1)".to_vec()));
    f.copy_in("faulty", &faulty);
    let reply = f
        .choose(Login::Cookie(&f.admin), json!("faulty"), json!(null))
        .await;
    assert_problem(&reply, ErrorCode::ThemeUnusable);
    assert_eq!(reply.json()["field"], "display");
    assert_eq!(reply.json()["reason"], "forbidden_file");

    let reply = f
        .call(
            Method::PUT,
            "/api/settings/appearance",
            Login::Cookie(&f.admin),
            Some(json!({"display": 7})),
        )
        .await;
    assert_problem(&reply, ErrorCode::BadRequest);
    // Nothing refused changed anything.
    assert_eq!(f.app.appearance().display, None);
    assert_eq!(
        f.app.roster().db().appearance().unwrap(),
        Appearance::default()
    );

    // A built-in theme is chosen, and the standard by name.
    let before = f.revision();
    let body = f.choose_as_admin(neon.clone(), json!("standard")).await;
    crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Appearance"}), &body);
    assert_eq!(body["display"]["id"], "slotpilot-neon");
    assert_eq!(body["interface"], Value::Null);
    assert_eq!(
        body["chosen"],
        json!({"display": "slotpilot-neon", "interface": null})
    );
    assert_ne!(body["revision"], json!(before));
    assert_eq!(body, f.appearance().await);
    assert_eq!(
        f.app.roster().db().appearance().unwrap(),
        Appearance {
            display: Some("slotpilot-neon".into()),
            interface: None,
        }
    );
    let body = f.public("/api/themes/slotpilot-neon").await.json();
    assert_eq!(f.appearance().await["display"], body);
}

#[tokio::test]
async fn the_status_carries_the_choice_and_a_new_revision() {
    let f = fixture();
    let before = live_status(&f.app)["appearance"].clone();
    assert_eq!(before["display"], Value::Null);
    assert_eq!(before["interface"], Value::Null);
    let mut updates = f.app.subscribe();
    f.choose_as_admin(json!("slotpilot-scanner"), json!("slotpilot-neon"))
        .await;
    let sent: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
    assert_eq!(sent["type"], "status");
    assert_eq!(sent["appearance"]["display"], "slotpilot-scanner");
    assert_eq!(sent["appearance"]["interface"], "slotpilot-neon");
    assert_ne!(sent["appearance"]["revision"], before["revision"]);
    assert_eq!(sent["appearance"], live_status(&f.app)["appearance"]);
}

#[tokio::test]
async fn a_chosen_theme_gone_by_hand_gives_the_standard_but_stays_chosen() {
    let f = fixture();
    f.copy_in("club", &theme_files("club"));
    f.choose_as_admin(json!("club"), json!("club")).await;
    assert_eq!(f.appearance().await["display"]["id"], "club");
    fs::remove_dir_all(f.extensions().folder().join("club")).unwrap();
    let body = f.appearance().await;
    assert_eq!(body["display"], Value::Null);
    assert_eq!(body["interface"], Value::Null);
    assert_eq!(
        body["chosen"],
        json!({"display": "club", "interface": "club"})
    );
    // A problem gives the standard too.
    let mut faulty = theme_files("club");
    faulty.push(("app.js".into(), b"alert(1)".to_vec()));
    f.copy_in("club", &faulty);
    assert_eq!(f.appearance().await["display"], Value::Null);
}

#[tokio::test]
async fn deleting_a_chosen_theme_gives_its_areas_the_standard() {
    let f = fixture();
    f.upload(&theme_files("club")).await;
    f.upload(&theme_files("other")).await;
    f.choose_as_admin(json!("club"), json!("other")).await;
    let before = f.revision();
    let reply = f
        .call(
            Method::DELETE,
            "/api/extensions/club",
            Login::Cookie(&f.admin),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    let body = f.appearance().await;
    assert_eq!(body["display"], Value::Null);
    assert_eq!(body["interface"]["id"], "other");
    assert_eq!(
        body["chosen"],
        json!({"display": null, "interface": "other"})
    );
    assert_ne!(f.revision(), before);
    assert_eq!(
        f.app.roster().db().appearance().unwrap(),
        Appearance {
            display: None,
            interface: Some("other".into()),
        }
    );
    assert_eq!(live_status(&f.app)["appearance"]["display"], Value::Null);
}

#[tokio::test]
async fn uploading_and_deleting_a_package_change_the_revision() {
    let f = fixture();
    let before = f.revision();
    f.upload(&theme_files("club")).await;
    let uploaded = f.revision();
    assert_ne!(uploaded, before);
    let reply = f
        .call(
            Method::DELETE,
            "/api/extensions/club",
            Login::Cookie(&f.admin),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert_ne!(f.revision(), uploaded);
    // Refused, nothing changes.
    let reply = f
        .call(
            Method::DELETE,
            "/api/extensions/club",
            Login::Cookie(&f.admin),
            None,
        )
        .await;
    assert_problem(&reply, ErrorCode::UnknownExtension);
    let unchanged = f.revision();
    let reply = f
        .call(
            Method::DELETE,
            "/api/extensions/slotpilot-neon",
            Login::Cookie(&f.admin),
            None,
        )
        .await;
    assert_problem(&reply, ErrorCode::BuiltinTheme);
    assert_eq!(f.revision(), unchanged);
}
