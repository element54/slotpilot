use std::fs;
use std::io::{Cursor, Read};

use axum::Router;
use axum::body::Body;
use axum::http::{Method, StatusCode, header};
use serde_json::{Value, json};
use slotpilot_store::Role;
use tempfile::TempDir;
use zip::ZipArchive;

use super::*;
use crate::app::tests::app_with_db_file;
use crate::auth::Auth;
use crate::extension_api::ExtensionState;
use crate::extension_api::tests::zip_of;
use crate::test_support::{Login, Reply, assert_problem, request, send};
use crate::views_api::ViewsState;

/// The example of the format, as `id`.
fn manifest(id: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/examples/extension.v1.plugin.json");
    let mut manifest: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    manifest["id"] = json!(id);
    manifest
}

/// The plugin of the example as `lap-board`.
const LAP: &str = "lap-board/plugin";

const BOARD: &[u8] = b"import { rows } from './rows.js';\nexport function mount() {}\n";

/// The files of a valid plugin `id` with the manifest `manifest`, the
/// manifest first.
fn files_with(manifest: &Value) -> Vec<(String, Vec<u8>)> {
    vec![
        (
            "extension.json".into(),
            serde_json::to_vec_pretty(manifest).unwrap(),
        ),
        ("web/board.js".into(), BOARD.to_vec()),
        ("web/rows.js".into(), b"export const rows = 8;\n".to_vec()),
        (
            "web/split.mjs".into(),
            b"export function mount() {}\n".to_vec(),
        ),
        (
            "web/laps-block.js".into(),
            b"export function mount() {}\n".to_vec(),
        ),
        ("web/board.css".into(), b".board { color: red; }\n".to_vec()),
        ("data/tracks.json".into(), b"{\"tracks\": []}".to_vec()),
        ("LICENSE".into(), b"MIT\n".to_vec()),
    ]
}

fn plugin_files(id: &str) -> Vec<(String, Vec<u8>)> {
    files_with(&manifest(id))
}

struct Fixture {
    service: Router,
    app: App,
    admin: String,
    race_control: String,
    _folder: TempDir,
}

/// The plugins, the views of displays and the extension packages, as the
/// service serves them.
fn fixture() -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let (app, db) = app_with_db_file(&folder);
    let auth = Auth::shared(db);
    let admin = auth.setup("Anna", "anna-password").unwrap().token;
    auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
        .unwrap();
    let race_control = auth
        .login("Bert", "bert-password", "127.0.0.1".parse().unwrap())
        .unwrap()
        .token;
    let routes = router(PluginState {
        auth: auth.clone(),
        app: app.clone(),
    })
    .merge(crate::views_api::router(ViewsState { app: app.clone() }))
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

    async fn admin(&self, method: Method, path: &str, body: Option<Value>) -> Reply {
        self.call(method, path, Login::Cookie(&self.admin), body)
            .await
    }

    /// The plugin `id` as administrators read it, checked against its
    /// schema.
    async fn plugin(&self, id: &str) -> Value {
        let reply = self
            .admin(Method::GET, &format!("/api/plugins/{id}"), None)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.json());
        let body = reply.json();
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Plugin"}), &body);
        body
    }

    /// What displays read, checked against its schema.
    async fn views(&self) -> Value {
        let reply = self
            .call(Method::GET, "/api/views", Login::None, None)
            .await;
        assert_eq!(reply.status, StatusCode::OK);
        let views = reply.json();
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/ViewPackages"}),
            &views,
        );
        views
    }

    async fn upload(&self, files: &[(String, Vec<u8>)], replace: bool) -> Reply {
        let sent = request(
            Method::POST,
            &format!("/api/extensions?replace={replace}"),
            Login::Cookie(&self.admin),
        )
        .body(Body::from(zip_of(files)))
        .unwrap();
        send(&self.service, sent).await
    }

    /// Approves the plugins of the package `id`, or takes that back.
    async fn approve(&self, id: &str, approved: bool) -> Reply {
        self.admin(
            Method::PUT,
            &format!("/api/extensions/{id}/approval"),
            Some(json!({"approved": approved})),
        )
        .await
    }

    /// Switches the plugin `id` (`<package>/<part>`).
    async fn switch(&self, id: &str, enabled: bool) -> Reply {
        let (package, part) = id.split_once('/').unwrap();
        self.admin(
            Method::PUT,
            &format!("/api/extensions/{package}/parts/{part}/enabled"),
            Some(json!({"enabled": enabled})),
        )
        .await
    }

    async fn settings(&self, id: &str, values: Value) -> Reply {
        self.admin(
            Method::PUT,
            &format!("/api/plugins/{id}/settings"),
            Some(values),
        )
        .await
    }

    /// The texts of the log of the plugin `id`.
    async fn log_texts(&self, id: &str) -> Vec<String> {
        let reply = self
            .admin(Method::GET, &format!("/api/plugins/{id}/log"), None)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.json());
        let body = reply.json();
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/PluginLog"}), &body);
        body["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["text"].as_str().unwrap().to_owned())
            .collect()
    }

    async fn public(&self, path: &str) -> Reply {
        self.call(Method::GET, path, Login::None, None).await
    }
}

#[tokio::test]
async fn only_administrators_manage_plugins() {
    let f = fixture();
    f.upload(&plugin_files("lap-board"), false).await;
    for (method, path, body) in [
        (Method::GET, "/api/plugins", None),
        (Method::GET, "/api/plugins/lap-board/plugin", None),
        (
            Method::PUT,
            "/api/plugins/lap-board/plugin/settings",
            Some(json!({})),
        ),
        (Method::GET, "/api/plugins/lap-board/plugin/log", None),
        (
            Method::POST,
            "/api/plugins/lap-board/plugin/log",
            Some(json!({"level": "error", "text": "x"})),
        ),
    ] {
        let reply = f
            .call(method.clone(), path, Login::None, body.clone())
            .await;
        assert_problem(&reply, ErrorCode::Unauthorized);
        let reply = f
            .call(
                method.clone(),
                path,
                Login::Cookie(&f.race_control),
                body.clone(),
            )
            .await;
        assert_problem(&reply, ErrorCode::Forbidden);
        // No change from a page of another site, with the cookie.
        if method == Method::GET {
            continue;
        }
        let mut sent = request(method.clone(), path, Login::Cookie(&f.admin))
            .header(header::ORIGIN, "http://evil.example");
        if body.is_some() {
            sent = sent.header("content-type", "application/json");
        }
        let sent = sent
            .body(body.map_or(Body::empty(), |body| Body::from(body.to_string())))
            .unwrap();
        assert_problem(&send(&f.service, sent).await, ErrorCode::Forbidden);
    }
    // Nothing was written by a page of another site.
    assert!(!f.log_texts(LAP).await.iter().any(|text| text == "x"));
}

#[tokio::test]
async fn a_plugin_is_listed_off_with_what_it_carries() {
    let f = fixture();
    let reply = f.upload(&plugin_files("lap-board"), false).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{:?}", reply.json());
    let body = f.plugin(LAP).await;
    let checksum = f
        .app
        .extensions()
        .plugin(LAP)
        .unwrap()
        .unwrap()
        .checksum()
        .unwrap()
        .to_owned();
    assert_eq!(body["id"], LAP);
    assert_eq!(body["package"], "lap-board");
    assert_eq!(body["name"], "Lap board");
    assert_eq!(body["version"], "1.0.0");
    // On, but not yet approved: it does not run.
    assert_eq!(body["enabled"], true);
    assert_eq!(body["approved"], false);
    assert_eq!(body["checksum"], checksum.as_str());
    assert_eq!(body["settings"], json!({}));
    assert_eq!(body.get("problem"), None);
    let plugin = &body["plugin"];
    assert_eq!(plugin["role"], "read");
    assert_eq!(plugin["features"], json!([]));
    assert_eq!(
        plugin["settings"],
        manifest("lap-board")["plugins"][0]["settings"]
    );
    assert_eq!(plugin["views"][0]["id"], LAP);
    assert_eq!(plugin["views"][0]["shape"], "wide");
    assert_eq!(plugin["views"][1]["id"], "lap-board/plugin.split");
    assert_eq!(plugin["views"][1]["name"], "split");
    assert_eq!(plugin["blocks"][0]["type"], "lap-board/plugin.laps");
    assert_eq!(
        plugin["blocks"][0]["size"],
        json!({"min": [2, 1], "preferred": [4, 3]})
    );

    // One with a problem, copied in by hand, is listed with it.
    let mut broken = manifest("broken");
    broken["plugins"][0]["service"] = json!("service.js");
    let root = f.app.extensions().folder().join("broken");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("extension.json"), broken.to_string()).unwrap();
    let reply = f.admin(Method::GET, "/api/plugins", None).await;
    let list = reply.json();
    crate::openapi::assert_matches(
        json!({"type": "array", "items": {"$ref": "#/components/schemas/Plugin"}}),
        &list,
    );
    let ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|plugin| plugin["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["broken/plugin", LAP]);
    assert_eq!(list[0]["problem"]["code"], "feature_missing");
    assert_eq!(list[0]["plugin"], Value::Null);
    assert_eq!(list[0]["checksum"], Value::Null);

    // Neither a package of another kind nor none is a plugin.
    let reply = f
        .admin(Method::GET, "/api/plugins/nothing/plugin", None)
        .await;
    assert_problem(&reply, ErrorCode::UnknownPlugin);
}

#[tokio::test]
async fn displays_get_only_the_plugins_that_run() {
    let f = fixture();
    f.upload(&plugin_files("lap-board"), false).await;
    assert_eq!(f.views().await["plugins"], json!([]));
    let revision = f.app.views_revision();
    let reply = f.approve("lap-board", true).await;
    assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.json());
    crate::openapi::assert_matches(
        json!({"$ref": "#/components/schemas/ExtensionApproval"}),
        &reply.json(),
    );
    assert_ne!(f.app.views_revision(), revision);
    assert_eq!(f.plugin(LAP).await["approved"], true);
    let views = f.views().await;
    let plugin = &views["plugins"][0];
    let checksum = f.plugin(LAP).await["checksum"].clone();
    let checksum = checksum.as_str().unwrap();
    assert_eq!(plugin["id"], LAP);
    assert_eq!(plugin["name"], "Lap board");
    assert_eq!(plugin["version"], "1.0.0");
    assert_eq!(plugin["api"], 1);
    assert_eq!(plugin["features"], json!([]));
    assert_eq!(plugin["checksum"], checksum);
    assert_eq!(
        plugin["base"],
        format!("/api/extensions/lap-board/v/{checksum}/")
    );
    assert_eq!(plugin["views"][1]["id"], "lap-board/plugin.split");
    assert_eq!(plugin["blocks"][0]["type"], "lap-board/plugin.laps");
    // The values in effect: the defaults until one is given.
    assert_eq!(plugin["settings"], json!({"units": "s"}));
    // Switched off on its own: not given, though approved.
    let reply = f.switch(LAP, false).await;
    assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.json());
    assert_eq!(f.plugin(LAP).await["enabled"], false);
    assert_eq!(f.views().await["plugins"], json!([]));
    f.switch(LAP, true).await;
    assert_eq!(f.views().await["plugins"][0]["id"], LAP);
    f.approve("lap-board", false).await;
    assert_eq!(f.views().await["plugins"], json!([]));
}

#[tokio::test]
async fn settings_are_checked_against_the_form_and_kept_apart_from_the_package() {
    let f = fixture();
    f.upload(&plugin_files("lap-board"), false).await;
    f.approve("lap-board", true).await;
    let revision = f.app.views_revision();
    let reply = f
        .settings(LAP, json!({"club": "Slot Racing Club", "units": "ms"}))
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.json());
    assert_ne!(f.app.views_revision(), revision);
    assert_eq!(
        reply.json()["settings"],
        json!({"club": "Slot Racing Club", "units": "ms"})
    );
    // Switched off and on, they stay; so does being on when they change.
    f.approve("lap-board", false).await;
    f.approve("lap-board", true).await;
    assert_eq!(f.plugin(LAP).await["settings"]["units"], "ms");
    assert_eq!(
        f.views().await["plugins"][0]["settings"],
        json!({"club": "Slot Racing Club", "units": "ms"})
    );
    // All at once: one left out has its default again.
    let reply = f.settings(LAP, json!({"club": "", "units": null})).await;
    assert_eq!(reply.json()["settings"], json!({}));
    assert_eq!(f.plugin(LAP).await["enabled"], true);
    assert_eq!(
        f.views().await["plugins"][0]["settings"],
        json!({"units": "s"})
    );

    for (values, key, reason) in [
        (json!({"club": "x".repeat(41)}), "club", "too_long"),
        (json!({"units": "h"}), "units", "unknown_choice"),
        (json!({"club": 5}), "club", "wrong_type"),
        (json!({"colour": "red"}), "colour", "unknown_key"),
    ] {
        let reply = f.settings(LAP, values).await;
        assert_problem(&reply, ErrorCode::PluginSettingsInvalid);
        assert_eq!(reply.json()["field"], key);
        assert_eq!(reply.json()["reason"], reason);
    }
    let reply = f.settings(LAP, json!(["club"])).await;
    assert_problem(&reply, ErrorCode::BadRequest);
    let reply = f.settings("nothing/plugin", json!({})).await;
    assert_problem(&reply, ErrorCode::UnknownPlugin);

    // The export carries the package only, none of the settings.
    f.settings(LAP, json!({"club": "Slot Racing Club"})).await;
    let reply = f
        .admin(Method::GET, "/api/extensions/lap-board/export.zip", None)
        .await;
    assert_eq!(reply.status, StatusCode::OK);
    let mut zip = ZipArchive::new(Cursor::new(reply.bytes.to_vec())).unwrap();
    for index in 0..zip.len() {
        let mut file = zip.by_index(index).unwrap();
        let mut text = Vec::new();
        file.read_to_end(&mut text).unwrap();
        assert!(
            !String::from_utf8_lossy(&text).contains("Slot Racing Club"),
            "{}",
            file.name().unwrap()
        );
    }
    assert_eq!(zip.len(), plugin_files("lap-board").len());

    // Replaced by a version whose form no longer takes a value: that one
    // is no longer given, the others stay.
    let mut newer = manifest("lap-board");
    newer["version"] = json!("1.1.0");
    newer["plugins"][0]["settings"][0]["max_length"] = json!(4);
    f.upload(&files_with(&newer), true).await;
    assert_eq!(f.plugin(LAP).await["settings"], json!({}));
    let mut wider = newer.clone();
    wider["plugins"][0]["settings"][0]["max_length"] = json!(40);
    f.upload(&files_with(&wider), true).await;
    assert_eq!(
        f.plugin(LAP).await["settings"],
        json!({"club": "Slot Racing Club"})
    );
}

#[tokio::test]
async fn a_plugin_with_a_problem_takes_no_settings() {
    let f = fixture();
    let mut broken = manifest("broken");
    broken["plugins"][0]["service"] = json!("service.js");
    let root = f.app.extensions().folder().join("broken");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("extension.json"), broken.to_string()).unwrap();
    let reply = f.settings("broken/plugin", json!({})).await;
    assert_problem(&reply, ErrorCode::PluginUnusable);
    assert_eq!(reply.json()["reason"], "feature_missing");
}

#[tokio::test]
async fn a_plugin_that_is_on_serves_its_files_by_its_checksum() {
    let f = fixture();
    f.upload(&plugin_files("lap-board"), false).await;
    let checksum = f.plugin(LAP).await["checksum"].as_str().unwrap().to_owned();
    let base = format!("/api/extensions/lap-board/v/{checksum}");
    // Not approved: nothing.
    let reply = f.public(&format!("{base}/web/board.js")).await;
    assert_problem(&reply, ErrorCode::NotFound);
    f.approve("lap-board", true).await;
    let reply = f.public(&format!("{base}/web/board.js")).await;
    assert_eq!(reply.status, StatusCode::OK, "{reply:?}");
    assert_eq!(reply.bytes, BOARD);
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        "text/javascript; charset=utf-8"
    );
    assert_eq!(
        reply.headers[header::CACHE_CONTROL],
        "public, max-age=31536000, immutable"
    );
    assert_eq!(reply.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    for (path, content_type) in [
        ("web/split.mjs", "text/javascript; charset=utf-8"),
        ("web/board.css", "text/css; charset=utf-8"),
        ("data/tracks.json", "application/json"),
    ] {
        let reply = f.public(&format!("{base}/{path}")).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}");
        assert_eq!(reply.headers[header::CONTENT_TYPE], content_type, "{path}");
    }
    // Neither its manifest nor its texts, nor at another checksum.
    for path in [
        "extension.json",
        "LICENSE",
        "web/none.js",
        "web/../extension.json",
    ] {
        let reply = f.public(&format!("{base}/{path}")).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
    }
    let reply = f
        .public(&format!(
            "/api/extensions/lap-board/v/{}/web/board.js",
            "0".repeat(64)
        ))
        .await;
    assert_problem(&reply, ErrorCode::NotFound);
    let reply = f
        .public(&format!(
            "/api/extensions/nothing/v/{checksum}/web/board.js"
        ))
        .await;
    assert_problem(&reply, ErrorCode::UnknownExtension);
    // Also for pages of other sites.
    let sent = request(Method::GET, &format!("{base}/web/board.js"), Login::None)
        .header(header::ORIGIN, "http://overlay.example")
        .body(Body::empty())
        .unwrap();
    let reply = send(&f.service, sent).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.headers[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");

    // A new version of its code: the old address names no file, the new
    // one is the plugin's; it stays on.
    let mut files = plugin_files("lap-board");
    files[1].1 = b"export function mount() { return 2; }\n".to_vec();
    f.upload(&files, true).await;
    let reply = f.public(&format!("{base}/web/board.js")).await;
    assert_problem(&reply, ErrorCode::NotFound);
    let newer = f.views().await["plugins"][0]["base"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(newer, format!("{base}/"));
    let reply = f.public(&format!("{newer}web/board.js")).await;
    assert_eq!(reply.status, StatusCode::OK);
}

#[tokio::test]
async fn the_log_holds_what_happened_and_what_browsers_report() {
    let f = fixture();
    f.upload(&plugin_files("lap-board"), false).await;
    f.approve("lap-board", true).await;
    f.settings(LAP, json!({"units": "ms"})).await;
    let reply = f
        .admin(
            Method::POST,
            "/api/plugins/lap-board/plugin/log",
            Some(
                json!({"level": "error", "text": "TypeError: x is undefined",
                        "file": "web/board.js", "line": 3, "column": 7}),
            ),
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{:?}", reply.json());
    f.approve("lap-board", false).await;
    f.switch(LAP, false).await;
    assert_eq!(
        f.log_texts(LAP).await,
        [
            "version 1.0.0 uploaded",
            "approved to run",
            "settings changed",
            "TypeError: x is undefined",
            "approval taken back",
            "switched off",
        ]
    );
    let reply = f
        .admin(
            Method::GET,
            "/api/plugins/lap-board/plugin/log?after=3",
            None,
        )
        .await;
    let entries = reply.json()["entries"].clone();
    assert_eq!(entries.as_array().unwrap().len(), 3);
    assert_eq!(entries[0]["n"], 4);
    assert_eq!(entries[0]["level"], "error");
    assert_eq!(entries[0]["file"], "web/board.js");
    assert_eq!(entries[0]["line"], 3);
    assert_eq!(entries[0]["column"], 7);

    let reply = f
        .admin(
            Method::GET,
            "/api/plugins/lap-board/plugin/log?after=x",
            None,
        )
        .await;
    assert_problem(&reply, ErrorCode::BadRequest);
    let reply = f
        .admin(
            Method::POST,
            "/api/plugins/lap-board/plugin/log",
            Some(json!({"level": "fatal", "text": "x"})),
        )
        .await;
    assert_problem(&reply, ErrorCode::BadRequest);
    for (method, body) in [
        (Method::GET, None),
        (Method::POST, Some(json!({"level": "info", "text": "x"}))),
    ] {
        let reply = f
            .admin(method, "/api/plugins/nothing/plugin/log", body)
            .await;
        assert_problem(&reply, ErrorCode::UnknownPlugin);
    }

    // Deleted, its log is forgotten; uploaded again, it starts anew.
    f.admin(Method::DELETE, "/api/extensions/lap-board", None)
        .await;
    f.upload(&plugin_files("lap-board"), false).await;
    assert_eq!(f.log_texts(LAP).await, ["version 1.0.0 uploaded"]);
}
