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

/// The manifest of a package `id` with one theme, `theme`.
fn manifest(id: &str) -> Value {
    json!({
        "format": "slotpilot.extension",
        "api": 1,
        "id": id,
        "name": "Club colours",
        "version": "2.1.0",
        "themes": [{
            "id": "theme",
            "name": "Club colours",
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
        }]
    })
}

/// The package of the theme `id` (`club` of `club/theme`).
fn package(id: &str) -> &str {
    id.split('/').next().unwrap()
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
async fn a_file_is_refused_before_its_body_is_read() {
    let f = fixture();
    let path = "/api/themes/p/t/files/logo";
    for (login, code) in [
        (Login::None, ErrorCode::Unauthorized),
        (Login::Cookie(&f.race_control), ErrorCode::Forbidden),
    ] {
        crate::test_support::assert_refused_unread(
            &f.service,
            Method::PUT,
            path,
            login,
            "image/png",
            code,
        )
        .await;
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
        json!({"id": "standard", "name": "Standard", "version": null, "builtin": true,
               "own": false})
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
        json!({"id": "club/theme", "name": "Club colours", "version": "2.1.0",
               "builtin": false, "own": false})
    );
    assert_eq!(body[5]["id"], "faulty/theme");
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
    let theme = &checked.manifest.themes[0].content;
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
    let body = f.public("/api/themes/club/theme").await.json();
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
            "id": "club/theme",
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
    f.copy_in("club", &theme_files("club"));
    for path in [
        "/api/themes/missing",
        "/api/themes/missing/theme",
        "/api/themes/club/other",
        // A package of the data folder is no theme; its theme is.
        "/api/themes/club",
    ] {
        let reply = f.call(Method::GET, path, Login::None, None).await;
        assert_problem(&reply, ErrorCode::UnknownTheme);
    }
    let mut faulty = theme_files("faulty");
    faulty.push(("app.js".into(), b"alert(1)".to_vec()));
    f.copy_in("faulty", &faulty);
    let reply = f
        .call(Method::GET, "/api/themes/faulty/theme", Login::None, None)
        .await;
    assert_problem(&reply, ErrorCode::ThemeUnusable);
    assert_eq!(reply.json()["reason"], "forbidden_file");
    // A part of another kind is no theme.
    let mut layout = manifest("board");
    layout.as_object_mut().unwrap().remove("themes");
    layout["layouts"] = json!([{"id": "tv", "name": "TV",
        "variants": {"wide": {"columns": 1, "rows": 1, "blocks": []}}}]);
    f.copy_in(
        "board",
        &[(
            "extension.json".into(),
            serde_json::to_vec(&layout).unwrap(),
        )],
    );
    let reply = f
        .call(Method::GET, "/api/themes/board/tv", Login::None, None)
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
        .choose(Login::Cookie(&f.admin), json!("faulty/theme"), json!(null))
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
    f.choose_as_admin(json!("club/theme"), json!("club/theme"))
        .await;
    assert_eq!(f.appearance().await["display"]["id"], "club/theme");
    fs::remove_dir_all(f.extensions().folder().join("club")).unwrap();
    let body = f.appearance().await;
    assert_eq!(body["display"], Value::Null);
    assert_eq!(body["interface"], Value::Null);
    assert_eq!(
        body["chosen"],
        json!({"display": "club/theme", "interface": "club/theme"})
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
    f.choose_as_admin(json!("club/theme"), json!("other/theme"))
        .await;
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
    assert_eq!(body["interface"]["id"], "other/theme");
    assert_eq!(
        body["chosen"],
        json!({"display": null, "interface": "other/theme"})
    );
    assert_ne!(f.revision(), before);
    assert_eq!(
        f.app.roster().db().appearance().unwrap(),
        Appearance {
            display: None,
            interface: Some("other/theme".into()),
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

/// A PNG image that says it has `width` × `height` pixels: a check reads
/// only its head.
fn png(width: u32, height: u32) -> Vec<u8> {
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in [
        (
            &b"IHDR"[..],
            [
                &width.to_be_bytes()[..],
                &height.to_be_bytes(),
                &[8, 2, 0, 0, 0],
            ]
            .concat(),
        ),
        (
            b"IDAT",
            b"\x78\x9c\x63\xf8\xcf\xc0\0\0\x03\x01\x01\0".to_vec(),
        ),
        (b"IEND", Vec::new()),
    ] {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let chunk = [kind, &data].concat();
        out.extend_from_slice(&chunk);
        out.extend_from_slice(&crc32(&chunk).to_be_bytes());
    }
    out
}

impl Fixture {
    async fn create(&self, body: Value) -> Reply {
        self.call(
            Method::POST,
            "/api/themes",
            Login::Cookie(&self.admin),
            Some(body),
        )
        .await
    }

    async fn created(&self, body: Value) -> Value {
        let reply = self.create(body).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.json());
        let body = reply.json();
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Theme"}), &body);
        body
    }

    async fn update(&self, id: &str, body: Value) -> Reply {
        self.call(
            Method::PUT,
            &format!("/api/themes/{id}"),
            Login::Cookie(&self.admin),
            Some(body),
        )
        .await
    }

    async fn put_file(&self, path: &str, login: Login<'_>, bytes: Vec<u8>) -> Reply {
        let sent = request(Method::PUT, path, login)
            .header("content-type", "application/octet-stream")
            .body(Body::from(bytes))
            .unwrap();
        send(&self.service, sent).await
    }

    async fn delete_file(&self, path: &str) -> Reply {
        self.call(Method::DELETE, path, Login::Cookie(&self.admin), None)
            .await
    }
}

/// The path of the address `url` (without `?v=`).
fn path_of(url: &Value) -> &str {
    url.as_str().unwrap().split('?').next().unwrap()
}

#[tokio::test]
async fn administrators_make_a_theme_from_a_name() {
    let f = fixture();
    let body = json!({"name": "Club colours"});
    let reply = f
        .call(Method::POST, "/api/themes", Login::None, Some(body.clone()))
        .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let reply = f
        .call(
            Method::POST,
            "/api/themes",
            Login::Cookie(&f.race_control),
            Some(body.clone()),
        )
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);

    let before = f.revision();
    let made = f.created(body.clone()).await;
    assert_eq!(
        made,
        json!({
            "id": "club-colours/club-colours", "name": "Club colours", "version": "1.0.0",
            "builtin": false,
            "light": {}, "dark": {}, "fonts": {},
            "logo": {"light": null, "dark": null},
            "background": {"light": null, "dark": null, "fit": "cover"},
        })
    );
    assert_ne!(f.revision(), before);
    assert_eq!(
        f.public("/api/themes/club-colours/club-colours")
            .await
            .json(),
        made
    );
    let listed = f.public("/api/themes").await.json();
    let mine = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "club-colours/club-colours")
        .unwrap();
    // Made with the editor: its own.
    assert_eq!(mine["own"], true);

    // The same name again, and names whose ids are reserved.
    assert_eq!(f.created(body).await["id"], "club-colours-2/club-colours");
    assert_eq!(
        f.created(json!({"name": "Standard"})).await["id"],
        "standard-2/standard"
    );
    assert_eq!(
        f.created(json!({"name": "SlotPilot Neon"})).await["id"],
        "neon/neon"
    );
    assert_eq!(
        f.created(json!({"name": "slotpilot-neon"})).await["id"],
        "neon-2/neon"
    );

    // A name that is blank or too long; not JSON.
    for name in ["", "  ", &"x".repeat(61)] {
        let reply = f.create(json!({"name": name})).await;
        assert_problem(&reply, ErrorCode::ThemeInvalid);
        assert_eq!(reply.json()["field"], "name");
    }
    let reply = f.create(json!({"title": "x"})).await;
    assert_problem(&reply, ErrorCode::BadRequest);
}

#[tokio::test]
async fn a_copy_of_the_standard_is_empty_and_of_another_theme_has_its_values_and_files() {
    let f = fixture();
    let empty = f
        .created(json!({"name": "Mine", "copy_of": "standard"}))
        .await;
    assert_eq!(empty["light"], json!({}));
    assert_eq!(empty["fonts"], json!({}));

    let neon = f.public("/api/themes/slotpilot-neon").await.json();
    let copy = f
        .created(json!({"name": "My neon", "copy_of": "slotpilot-neon"}))
        .await;
    assert_eq!(copy["id"], "my-neon/my-neon");
    assert_eq!(copy["builtin"], false);
    for key in ["light", "dark", "fonts"] {
        assert_eq!(copy[key], neon[key], "{key}");
    }
    assert_eq!(copy["background"]["fit"], neon["background"]["fit"]);
    for (mine, theirs) in [
        (&copy["logo"]["light"], &neon["logo"]["light"]),
        (&copy["logo"]["dark"], &neon["logo"]["dark"]),
        (&copy["background"]["light"], &neon["background"]["light"]),
        (&copy["background"]["dark"], &neon["background"]["dark"]),
    ] {
        assert_eq!(
            path_of(mine).replace("/my-neon/", "/slotpilot-neon/"),
            path_of(theirs)
        );
        let served = f.public(mine.as_str().unwrap()).await;
        let original = f.public(theirs.as_str().unwrap()).await;
        assert_eq!(served.bytes, original.bytes);
    }
    // A copy of a copy.
    let again = f
        .created(json!({"name": "Again", "copy_of": "my-neon/my-neon"}))
        .await;
    assert_eq!(again["dark"], neon["dark"]);

    let reply = f.create(json!({"name": "X", "copy_of": "missing"})).await;
    assert_problem(&reply, ErrorCode::UnknownTheme);
    let mut faulty = theme_files("faulty");
    faulty.push(("app.js".into(), b"alert(1)".to_vec()));
    f.copy_in("faulty", &faulty);
    let reply = f
        .create(json!({"name": "X", "copy_of": "faulty/theme"}))
        .await;
    assert_problem(&reply, ErrorCode::ThemeUnusable);
    assert_eq!(reply.json()["reason"], "forbidden_file");
}

#[tokio::test]
async fn values_are_changed_and_refused_with_their_field() {
    let f = fixture();
    f.upload(&theme_files("club")).await;
    // An uploaded theme is copied to be changed.
    let copy = f
        .created(json!({"name": "Mine", "copy_of": "club/theme"}))
        .await;
    assert_eq!(copy["id"], "mine/mine");
    let before = f.revision();
    let change = json!({
        "name": "Club look",
        "light": {"accent": "#112233", "bg": "#ffffff"},
        "dark": {"leader": "#facc15cc"},
        "fonts": {
            "text": {"family": "Club Sans Pro", "files": [
                {"weight": 400, "style": "normal"},
                {"weight": "100 900", "style": null}
            ]},
            "headings": {"family": "Jost"}
        },
        "background": {"fit": "contain"}
    });
    let reply = f.update("mine/mine", change.clone()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json());
    let body = reply.json();
    crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Theme"}), &body);
    assert_eq!(body["name"], "Club look");
    assert_eq!(body["light"], change["light"]);
    assert_eq!(body["dark"], change["dark"]);
    assert_eq!(body["fonts"]["text"]["family"], "Club Sans Pro");
    let files = &body["fonts"]["text"]["files"];
    assert_eq!(files[0]["weight"], "400");
    assert_eq!(files[0]["style"], "normal");
    assert_eq!(files[1]["weight"], "100 900");
    assert_eq!(files[1]["style"], Value::Null);
    assert_eq!(
        body["fonts"]["headings"],
        json!({"family": "Jost", "files": []})
    );
    // The numbers font was left out: the standard's again.
    assert_eq!(body["fonts"].get("numbers"), None);
    // The images stay.
    assert!(path_of(&body["logo"]["light"]).ends_with("/images/logo.svg"));
    assert_eq!(body["background"]["fit"], "contain");
    assert_ne!(f.revision(), before);
    assert_eq!(f.public("/api/themes/mine/mine").await.json(), body);

    // What a theme read gives back is taken as it is.
    let mut again = body.clone();
    again["name"] = json!("Club look 2");
    let reply = f.update("mine/mine", again).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json());
    let mut expected = body.clone();
    expected["name"] = json!("Club look 2");
    assert_eq!(reply.json(), expected);

    // Refused with the field; nothing changes.
    let unchanged = f.revision();
    for (change, reason, field) in [
        (
            json!({"name": "C", "dark": {"accent": "red;}"}}),
            "bad_color",
            "dark.accent",
        ),
        (
            json!({"name": "C", "light": {"lamp-red": "#f00"}}),
            "unknown_value",
            "light.lamp-red",
        ),
        (
            json!({"name": "C", "fonts": {"text": {"family": "Comic Club", "files": []}}}),
            "unknown_family",
            "fonts.text.family",
        ),
        (
            json!({"name": "C", "fonts": {"text": {"family": "Club", "files": [{}, {}, {}]}}}),
            "missing_file",
            "fonts.text.files[2]",
        ),
        (
            json!({"name": "C", "fonts": {"text": {"family": "Club", "files": [{"weight": "bold"}]}}}),
            "bad_value",
            "fonts.text.files[0].weight",
        ),
        (json!({"name": ""}), "bad_value", "name"),
    ] {
        let reply = f.update("mine/mine", change).await;
        assert_problem(&reply, ErrorCode::ThemeInvalid);
        assert_eq!(reply.json()["reason"], reason, "{field}");
        assert_eq!(reply.json()["field"], field);
    }
    let reply = f
        .update(
            "mine/mine",
            json!({"name": "C", "background": {"fit": "stretch"}}),
        )
        .await;
    assert_problem(&reply, ErrorCode::BadRequest);
    assert_eq!(f.revision(), unchanged);
    assert_eq!(f.public("/api/themes/mine/mine").await.json(), expected);

    let reply = f.update("missing/theme", json!({"name": "C"})).await;
    assert_problem(&reply, ErrorCode::UnknownTheme);
    let reply = f
        .call(
            Method::PUT,
            "/api/themes/mine/mine",
            Login::Cookie(&f.race_control),
            Some(json!({"name": "C"})),
        )
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_theme_of_an_uploaded_package_is_copied_not_changed() {
    let f = fixture();
    f.upload(&theme_files("club")).await;
    let before = f.revision();
    let reply = f.update("club/theme", json!({"name": "Mine"})).await;
    assert_problem(&reply, ErrorCode::ExtensionReadOnly);
    let path = "/api/themes/club/theme/files/logo-dark";
    let reply = f.put_file(path, Login::Cookie(&f.admin), png(2, 2)).await;
    assert_problem(&reply, ErrorCode::ExtensionReadOnly);
    let reply = f
        .delete_file("/api/themes/club/theme/files/logo-light")
        .await;
    assert_problem(&reply, ErrorCode::ExtensionReadOnly);
    assert_eq!(f.revision(), before);
    let listed = f.public("/api/themes").await.json();
    assert_eq!(listed[4]["own"], false);
    let copy = f
        .created(json!({"name": "Mine", "copy_of": "club/theme"}))
        .await;
    let reply = f.update(copy["id"].as_str().unwrap(), copy.clone()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json());
}

#[tokio::test]
async fn a_file_is_put_into_each_slot_with_its_type_checked() {
    let f = fixture();
    let id = f.created(json!({"name": "Club"})).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let admin = Login::Cookie(&f.admin);
    let path = |slot: &str| format!("/api/themes/{id}/files/{slot}");

    let reply = f
        .put_file(&path("logo-light"), Login::None, png(4, 4))
        .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let reply = f
        .put_file(
            &path("logo-light"),
            Login::Cookie(&f.race_control),
            png(4, 4),
        )
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);

    let before = f.revision();
    let reply = f.put_file(&path("logo-light"), admin, png(4, 4)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json());
    let body = reply.json();
    crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Theme"}), &body);
    assert_eq!(
        path_of(&body["logo"]["light"]),
        format!(
            "/api/extensions/{}/files/images/logo-light.png",
            package(&id)
        )
    );
    assert_eq!(
        f.public(body["logo"]["light"].as_str().unwrap())
            .await
            .bytes,
        png(4, 4)
    );
    assert_ne!(f.revision(), before);
    // Replaced by another type: a new address.
    let svg = SVG_LOGO.to_vec();
    let body = f.put_file(&path("logo-light"), admin, svg).await.json();
    assert_eq!(
        path_of(&body["logo"]["light"]),
        format!(
            "/api/extensions/{}/files/images/logo-light.svg",
            package(&id)
        )
    );
    let body = f
        .put_file(&path("background-dark"), admin, png(16, 9))
        .await
        .json();
    assert!(path_of(&body["background"]["dark"]).ends_with("/images/background-dark.png"));

    // A font file, with its family, weight and style.
    let font = format!(
        "{}?family=Club%20Sans&weight=100%20900&style=italic",
        path("font-text-0")
    );
    let reply = f.put_file(&font, admin, woff2()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json());
    let body = reply.json();
    assert_eq!(body["fonts"]["text"]["family"], "Club Sans");
    let file = &body["fonts"]["text"]["files"][0];
    assert_eq!(file["weight"], "100 900");
    assert_eq!(file["style"], "italic");
    assert!(path_of(&file["url"]).ends_with("/fonts/text-0.woff2"));

    // Refused: the wrong type, no family, too far, no such slot, too large.
    let reply = f.put_file(&path("logo-dark"), admin, woff2()).await;
    assert_problem(&reply, ErrorCode::ThemeInvalid);
    assert_eq!(reply.json()["reason"], "type_mismatch");
    assert_eq!(reply.json()["field"], "logo.dark");
    let reply = f.put_file(&path("font-numbers-0"), admin, png(2, 2)).await;
    assert_problem(&reply, ErrorCode::ThemeInvalid);
    assert_eq!(reply.json()["field"], "fonts.numbers.files[0].file");
    let reply = f.put_file(&path("font-numbers-0"), admin, woff2()).await;
    assert_problem(&reply, ErrorCode::ThemeInvalid);
    assert_eq!(reply.json()["field"], "fonts.numbers.family");
    let reply = f.put_file(&path("font-text-5"), admin, woff2()).await;
    assert_problem(&reply, ErrorCode::ThemeInvalid);
    assert_eq!(reply.json()["field"], "fonts.text.files[5]");
    let reply = f.put_file(&path("logo-print"), admin, png(2, 2)).await;
    assert_problem(&reply, ErrorCode::NotFound);
    let mut large = woff2();
    large.resize(5 * 1024 * 1024 + 1, 0);
    let reply = f.put_file(&path("font-text-1"), admin, large).await;
    assert_problem(&reply, ErrorCode::TooLarge);
    let reply = f
        .put_file(
            "/api/themes/missing/theme/files/logo-light",
            admin,
            png(2, 2),
        )
        .await;
    assert_problem(&reply, ErrorCode::UnknownTheme);

    // Taken out again.
    let reply = f.delete_file(&path("logo-light")).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json());
    assert_eq!(reply.json()["logo"]["light"], Value::Null);
    let body = f.delete_file(&path("font-text-0")).await.json();
    assert_eq!(body["fonts"].get("text"), None);
    let reply = f.delete_file(&path("logo-print")).await;
    assert_problem(&reply, ErrorCode::NotFound);
    assert_eq!(f.public(&format!("/api/themes/{id}")).await.json(), body);
}

#[tokio::test]
async fn the_standard_and_built_in_themes_are_not_changed() {
    let f = fixture();
    let before = f.revision();
    for id in [
        "standard",
        "slotpilot-neon",
        "slotpilot-masters-of-the-circuit",
    ] {
        // Their address is only read.
        let reply = f.update(id, json!({"name": "Mine"})).await;
        assert_eq!(reply.status, StatusCode::METHOD_NOT_ALLOWED, "{id}");
        // No theme of a package has their id.
        let reply = f
            .update(&format!("{id}/theme"), json!({"name": "Mine"}))
            .await;
        assert_problem(&reply, ErrorCode::UnknownTheme);
        let reply = f
            .put_file(
                &format!("/api/themes/{id}/theme/files/logo-light"),
                Login::Cookie(&f.admin),
                png(2, 2),
            )
            .await;
        assert_problem(&reply, ErrorCode::UnknownTheme);
        let reply = f
            .delete_file(&format!("/api/themes/{id}/theme/files/logo-light"))
            .await;
        assert_problem(&reply, ErrorCode::UnknownTheme);
    }
    assert_eq!(f.revision(), before);
}

#[tokio::test]
async fn two_changes_at_once_lose_nothing_and_mix_nothing() {
    let f = fixture();
    let id = f.created(json!({"name": "Club"})).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let first = json!({"name": "First", "light": {"accent": "#111111", "bg": "#111111"}});
    let second = json!({"name": "Second", "light": {"accent": "#222222", "bg": "#222222"}});
    let logo = format!("/api/themes/{id}/files/logo-dark");
    let background = format!("/api/themes/{id}/files/background-light");
    let (a, b, c, d) = tokio::join!(
        f.update(&id, first.clone()),
        f.update(&id, second.clone()),
        f.put_file(&logo, Login::Cookie(&f.admin), png(2, 2)),
        f.put_file(&background, Login::Cookie(&f.admin), png(3, 3)),
    );
    for reply in [a, b, c, d] {
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.json());
    }
    let body = f.public(&format!("/api/themes/{id}")).await.json();
    assert!(body["logo"]["dark"].is_string());
    assert!(body["background"]["light"].is_string());
    let won = if body["name"] == "First" {
        &first
    } else {
        &second
    };
    assert_eq!(body["name"], won["name"]);
    assert_eq!(body["light"], won["light"]);
}

#[tokio::test]
async fn an_export_has_the_changes() {
    let f = fixture();
    let id = f
        .created(json!({"name": "Club", "copy_of": "slotpilot-scanner"}))
        .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut theme = f.public(&format!("/api/themes/{id}")).await.json();
    theme["name"] = json!("Club look");
    theme["dark"]["accent"] = json!("#123456");
    assert_eq!(f.update(&id, theme).await.status, StatusCode::OK);
    let reply = f
        .put_file(
            &format!("/api/themes/{id}/files/logo-dark"),
            Login::Cookie(&f.admin),
            png(6, 6),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK);
    let reply = f
        .call(
            Method::GET,
            &format!("/api/extensions/{}/export.zip", package(&id)),
            Login::Cookie(&f.admin),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK);
    let mut zip = zip::ZipArchive::new(Cursor::new(reply.bytes.to_vec())).unwrap();
    let folder = package(&id);
    let manifest: Value =
        serde_json::from_reader(zip.by_name(&format!("{folder}/extension.json")).unwrap()).unwrap();
    // The package keeps its name.
    assert_eq!(manifest["name"], "Club");
    assert_eq!(manifest["themes"][0]["name"], "Club look");
    assert_eq!(manifest["themes"][0]["dark"]["accent"], "#123456");
    assert_eq!(
        manifest["themes"][0]["logo"]["dark"],
        "images/logo-dark.png"
    );
    let mut logo = Vec::new();
    std::io::Read::read_to_end(
        &mut zip
            .by_name(&format!("{folder}/images/logo-dark.png"))
            .unwrap(),
        &mut logo,
    )
    .unwrap();
    assert_eq!(logo, png(6, 6));
}
