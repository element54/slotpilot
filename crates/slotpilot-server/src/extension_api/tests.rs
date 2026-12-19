use std::fs;
use std::io::{Cursor, Read, Write};
use std::net::{IpAddr, Ipv4Addr};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{Method, StatusCode, header};
use serde_json::{Value, json};
use slotpilot_store::{Database, PackageTarget, Role};
use tempfile::TempDir;
use zip::ZipArchive;
use zip::write::{SimpleFileOptions, ZipWriter};

use super::*;
use crate::plugin_log::NewEntry;
use crate::test_support::{Login, Reply, assert_problem, request, send};

const SVG_LOGO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#0ea5e9"/></svg>"##;

const SVG_WITH_SCRIPT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><script>alert(1)</script><rect width="10" height="10"/></svg>"##;

fn woff2() -> Vec<u8> {
    let mut bytes = b"wOF2".to_vec();
    bytes.extend_from_slice(&[0; 60]);
    bytes
}

/// The manifest of a package `id` with one theme, `colours`.
fn manifest(id: &str) -> Value {
    json!({
        "format": "slotpilot.extension",
        "api": 1,
        "id": id,
        "name": "Club colours",
        "version": "1.0.0",
        "themes": [{
            "id": "colours",
            "name": "Club colours",
            "dark": {"accent": "#38bdf8"},
            "fonts": {"text": {"family": "Club Sans", "files": [
                {"file": "fonts/club-sans.woff2"}
            ]}},
            "logo": {"light": "images/logo.svg"}
        }]
    })
}

/// The files of a package `id` with a theme (`colours`), a layout (`tv`),
/// a certificate design (`frame`) and two plugins (`wind` and `rain`).
pub(crate) fn bundle_files(id: &str) -> Vec<(String, Vec<u8>)> {
    let mut manifest = manifest(id);
    manifest["name"] = json!("Club bundle");
    manifest["author"] = json!("The club");
    manifest["description"] = json!("All the club has");
    manifest["layouts"] = json!([{"id": "tv", "name": "Club TV",
        "variants": {"wide": {"columns": 1, "rows": 1, "blocks": []}}}]);
    manifest["certificates"] = json!([{"id": "frame", "name": "Club frame",
        "page": "portrait", "fields": []}]);
    manifest["plugins"] = json!([
        {"id": "wind", "name": "Wind",
         "blocks": [{"name": "gauge", "title": "Wind", "module": "web/wind.js"}]},
        {"id": "rain", "name": "Rain",
         "views": [{"title": "Rain", "module": "web/rain.js"}]}
    ]);
    let mut files = theme_files(id);
    files[0].1 = serde_json::to_vec_pretty(&manifest).unwrap();
    files.push(("web/wind.js".into(), b"export function mount() {}".to_vec()));
    files.push(("web/rain.js".into(), b"export function mount() {}".to_vec()));
    files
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

pub(crate) fn zip_of(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        zip.start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The names and contents of the files in `archive`.
fn unzip(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = ZipArchive::new(Cursor::new(archive)).unwrap();
    (0..zip.len())
        .map(|index| {
            let mut file = zip.by_index(index).unwrap();
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            (file.name().unwrap().into_owned(), bytes)
        })
        .collect()
}

struct Fixture {
    service: Router,
    app: App,
    extensions: Extensions,
    admin: String,
    race_control: String,
    _folder: TempDir,
}

fn fixture_with(max_upload_bytes: u64) -> Fixture {
    let (app, _events, folder) = crate::app::tests::app();
    let auth = Auth::new(Database::open_in_memory().unwrap());
    let admin = auth.setup("Anna", "anna-password").unwrap().token;
    auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
        .unwrap();
    let race_control = auth
        .login("Bert", "bert-password", IpAddr::V4(Ipv4Addr::LOCALHOST))
        .unwrap()
        .token;
    let extensions = app.extensions().clone();
    let service = crate::cors::cross_origins(
        router(ExtensionState {
            auth: auth.clone(),
            app: app.clone(),
            max_upload_bytes,
        })
        .split_for_parts()
        .0,
        auth,
    );
    Fixture {
        service,
        app,
        extensions,
        admin,
        race_control,
        _folder: folder,
    }
}

fn fixture() -> Fixture {
    fixture_with(MAX_ARCHIVE_BYTES)
}

impl Fixture {
    async fn call(&self, method: Method, path: &str, login: Login<'_>, body: Vec<u8>) -> Reply {
        let sent = request(method, path, login).body(Body::from(body)).unwrap();
        send(&self.service, sent).await
    }

    async fn upload(&self, path: &str, archive: Vec<u8>) -> Reply {
        self.call(Method::POST, path, Login::Cookie(&self.admin), archive)
            .await
    }

    async fn put_json(&self, path: &str, login: Login<'_>, body: Value) -> Reply {
        let sent = request(Method::PUT, path, login)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        send(&self.service, sent).await
    }

    async fn get(&self, path: &str) -> Reply {
        self.call(Method::GET, path, Login::Cookie(&self.admin), Vec::new())
            .await
    }

    async fn public(&self, path: &str) -> Reply {
        self.call(Method::GET, path, Login::None, Vec::new()).await
    }

    /// Writes a package by hand into `extensions/<folder>/`.
    fn copy_in(&self, folder: &str, files: &[(String, Vec<u8>)]) {
        let root = self.extensions.folder().join(folder);
        for (name, content) in files {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
    }
}

/// The schema of the answer `status` of `method` `path` in the
/// specification.
fn answer_schema(method: &str, path: &str, status: &str) -> Value {
    let spec = crate::openapi::specification();
    spec["paths"][path][method]["responses"][status]["content"]["application/json"]["schema"]
        .clone()
}

/// A body that fails when it is read.
fn unreadable_body() -> Body {
    Body::from_stream(futures_util::stream::once(async {
        Err::<Bytes, std::io::Error>(std::io::Error::other("not to be read"))
    }))
}

#[tokio::test]
async fn only_administrators_manage_extensions() {
    let f = fixture();
    f.copy_in("club", &theme_files("club"));
    let archive = zip_of(&theme_files("other"));
    for (method, path) in [
        (Method::GET, "/api/extensions"),
        (Method::POST, "/api/extensions"),
        (Method::GET, "/api/extensions/club/export.zip"),
        (Method::DELETE, "/api/extensions/club"),
    ] {
        let reply = f
            .call(method.clone(), path, Login::None, archive.clone())
            .await;
        assert_problem(&reply, ErrorCode::Unauthorized);
        let reply = f
            .call(
                method.clone(),
                path,
                Login::Cookie(&f.race_control),
                archive.clone(),
            )
            .await;
        assert_problem(&reply, ErrorCode::Forbidden);
    }
    // Not from a page of another site, with the cookie.
    let sent = request(Method::POST, "/api/extensions", Login::Cookie(&f.admin))
        .header(header::ORIGIN, "http://evil.example")
        .body(Body::from(archive))
        .unwrap();
    assert_problem(&send(&f.service, sent).await, ErrorCode::Forbidden);
    assert_eq!(f.extensions.list().unwrap().len(), 1);
}

#[tokio::test]
async fn an_upload_too_large_is_refused_before_it_is_read() {
    let f = fixture();
    // Announced as too large: not read at all (reading it would fail).
    let sent = request(Method::POST, "/api/extensions", Login::Cookie(&f.admin))
        .header(header::CONTENT_LENGTH, MAX_ARCHIVE_BYTES + 1)
        .body(unreadable_body())
        .unwrap();
    assert_problem(&send(&f.service, sent).await, ErrorCode::TooLarge);
    // Nor without a login.
    let sent = request(Method::POST, "/api/extensions", Login::None)
        .body(unreadable_body())
        .unwrap();
    assert_problem(&send(&f.service, sent).await, ErrorCode::Unauthorized);
    // A body that breaks off.
    let sent = request(Method::POST, "/api/extensions", Login::Cookie(&f.admin))
        .body(unreadable_body())
        .unwrap();
    assert_problem(&send(&f.service, sent).await, ErrorCode::BadRequest);

    // Sent without its length: counted while it comes.
    let f = fixture_with(100);
    let archive = zip_of(&theme_files("club"));
    assert!(archive.len() > 100);
    let chunks: Vec<Result<Bytes, std::io::Error>> = archive
        .chunks(40)
        .map(|chunk| Ok(Bytes::copy_from_slice(chunk)))
        .collect();
    let sent = request(Method::POST, "/api/extensions", Login::Cookie(&f.admin))
        .body(Body::from_stream(futures_util::stream::iter(chunks)))
        .unwrap();
    assert_problem(&send(&f.service, sent).await, ErrorCode::TooLarge);
    assert!(f.extensions.list().unwrap().is_empty());
}

#[tokio::test]
async fn an_upload_is_taken_and_replaces_only_when_asked() {
    let f = fixture();
    let reply = f
        .upload("/api/extensions", zip_of(&theme_files("club")))
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{reply:?}");
    let entry = reply.json();
    crate::openapi::assert_matches(answer_schema("post", "/api/extensions", "201"), &entry);
    assert_eq!(entry["id"], "club");
    assert_eq!(
        entry["parts"],
        json!([{"id": "club/colours", "kind": "theme", "name": "Club colours"}])
    );
    assert_eq!(entry["name"], "Club colours");
    assert_eq!(entry["api"], 1);
    assert_eq!(entry["own"], false);
    assert!(entry.get("problem").is_none());

    let mut renamed = manifest("club");
    renamed["name"] = json!("Club colours 2");
    let mut files = theme_files("club");
    files[0].1 = serde_json::to_vec(&renamed).unwrap();
    let reply = f.upload("/api/extensions", zip_of(&files)).await;
    assert_problem(&reply, ErrorCode::ExtensionExists);
    let reply = f
        .upload("/api/extensions?replace=false", zip_of(&files))
        .await;
    assert_problem(&reply, ErrorCode::ExtensionExists);
    let reply = f
        .upload("/api/extensions?replace=true", zip_of(&files))
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{reply:?}");
    assert_eq!(reply.json()["name"], "Club colours 2");
}

#[tokio::test]
async fn a_refused_upload_says_why_with_the_file_and_the_field() {
    let f = fixture();
    let mut files = theme_files("club");
    files.push(("scripts/app.js".into(), b"alert(1)".to_vec()));
    let reply = f.upload("/api/extensions", zip_of(&files)).await;
    assert_problem(&reply, ErrorCode::ExtensionInvalid);
    let problem = reply.json();
    assert_eq!(problem["reason"], "forbidden_file");
    assert_eq!(problem["file"], "scripts/app.js");
    assert!(problem["detail"].as_str().unwrap().contains("app.js"));

    let mut bad = manifest("club");
    bad["themes"][0]["dark"]["accent"] = json!("red");
    let mut files = theme_files("club");
    files[0].1 = serde_json::to_vec(&bad).unwrap();
    let problem = f.upload("/api/extensions", zip_of(&files)).await.json();
    assert_eq!(problem["reason"], "bad_color");
    assert_eq!(problem["field"], "themes[0].dark.accent");

    for id in ["standard", "slotpilot-neon", "tv"] {
        let reply = f.upload("/api/extensions", zip_of(&theme_files(id))).await;
        assert_problem(&reply, ErrorCode::ExtensionInvalid);
        assert_eq!(reply.json()["reason"], "reserved_id", "{id}");
    }
    let reply = f
        .upload(
            "/api/extensions?replace=true",
            zip_of(&theme_files("slotpilot-neon")),
        )
        .await;
    assert_eq!(reply.json()["reason"], "reserved_id");

    let reply = f.upload("/api/extensions", b"not a zip".to_vec()).await;
    assert_eq!(reply.json()["reason"], "not_a_zip");

    let mut badge = manifest("grid");
    badge["badges"] = json!([{"id": "gold", "name": "Gold"}]);
    let files = vec![(
        "extension.json".to_owned(),
        serde_json::to_vec(&badge).unwrap(),
    )];
    let reply = f.upload("/api/extensions", zip_of(&files)).await;
    assert_problem(&reply, ErrorCode::ExtensionKindUnsupported);

    // A plugin asking for what a later version runs.
    let plugin = json!({
        "format": "slotpilot.extension", "api": 1, "id": "grid",
        "name": "Grid", "version": "1.0.0",
        "plugins": [{"id": "grid", "name": "Grid", "service": "service.js",
                     "blocks": [{"name": "wind", "title": "Wind", "module": "wind.js"}]}],
    });
    let files = vec![
        (
            "extension.json".to_owned(),
            serde_json::to_vec(&plugin).unwrap(),
        ),
        ("wind.js".to_owned(), b"export function mount() {}".to_vec()),
        (
            "service.js".to_owned(),
            b"export function onEvent() {}".to_vec(),
        ),
    ];
    let reply = f.upload("/api/extensions", zip_of(&files)).await;
    assert_problem(&reply, ErrorCode::ExtensionInvalid);
    assert_eq!(reply.json()["reason"], "feature_missing");
    assert_eq!(reply.json()["field"], "plugins[0].service");
    assert!(f.extensions.list().unwrap().is_empty());
}

#[tokio::test]
async fn a_plugin_is_taken_and_listed() {
    let f = fixture();
    let plugin = json!({
        "format": "slotpilot.extension", "api": 1, "id": "wind",
        "name": "Wind", "version": "1.0.0",
        "plugins": [{"id": "wind", "name": "Wind",
                     "blocks": [{"name": "gauge", "title": "Wind", "module": "web/wind.js"}]}],
    });
    let files = vec![
        (
            "extension.json".to_owned(),
            serde_json::to_vec(&plugin).unwrap(),
        ),
        (
            "web/wind.js".to_owned(),
            b"export function mount() {}".to_vec(),
        ),
    ];
    let reply = f.upload("/api/extensions", zip_of(&files)).await;
    assert_eq!(reply.status, StatusCode::CREATED);
    assert_eq!(reply.json()["parts"][0]["kind"], "plugin");
    assert_eq!(reply.json()["counts"]["plugins"], 1);
    assert_eq!(reply.json()["plugins_approved"], false);
    assert!(reply.json().get("problem").is_none());
    // Its script is no file served to anyone (yet).
    let reply = f.public("/api/extensions/wind/files/web/wind.js").await;
    assert_problem(&reply, ErrorCode::NotFound);
}

#[tokio::test]
async fn the_list_has_the_data_folder_with_problems_only() {
    let f = fixture();
    let reply = f.get("/api/extensions").await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        reply.json(),
        json!({"api": slotpilot_store::EXTENSION_API, "extensions": []})
    );

    f.upload("/api/extensions", zip_of(&theme_files("club")))
        .await;
    let mut files = theme_files("hand");
    files.push(("app.js".into(), b"x".to_vec()));
    f.copy_in("hand", &files);
    f.copy_in(".incoming-x1", &theme_files("club"));
    fs::create_dir_all(f.extensions.folder().join("broken")).unwrap();
    let list = f.get("/api/extensions").await.json();
    crate::openapi::assert_matches(answer_schema("get", "/api/extensions", "200"), &list);
    let ids: Vec<&str> = list["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["broken", "club", "hand"]);
    let broken = &list["extensions"][0];
    assert_eq!(broken["parts"], json!([]));
    assert_eq!(broken["name"], Value::Null);
    assert_eq!(broken["problem"]["code"], "no_manifest");
    let hand = &list["extensions"][2];
    assert_eq!(hand["name"], "Club colours");
    // Its parts as far as its manifest can be read.
    assert_eq!(hand["parts"][0]["id"], "hand/colours");
    assert_eq!(hand["problem"]["code"], "forbidden_file");
    assert_eq!(hand["problem"]["file"], "app.js");
    assert!(hand["problem"]["detail"].is_string());
    assert!(list["extensions"][1].get("problem").is_none());
    assert!(list["extensions"][1]["size_bytes"].as_u64().unwrap() > 0);
}

#[tokio::test]
async fn a_package_exports_as_a_zip_always_the_same() {
    let f = fixture();
    f.upload("/api/extensions", zip_of(&theme_files("club")))
        .await;
    let reply = f.get("/api/extensions/club/export.zip").await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.headers[header::CONTENT_TYPE], "application/zip");
    assert_eq!(
        reply.headers[header::CONTENT_DISPOSITION],
        "attachment; filename=\"club.zip\""
    );
    let names: Vec<String> = unzip(&reply.bytes).into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        [
            "club/extension.json",
            "club/fonts/club-sans.woff2",
            "club/images/logo.svg"
        ]
    );
    let again = f.get("/api/extensions/club/export.zip").await;
    assert_eq!(again.bytes, reply.bytes);

    let reply = f.get("/api/extensions/nothing/export.zip").await;
    assert_problem(&reply, ErrorCode::UnknownExtension);
}

#[tokio::test]
async fn a_built_in_theme_exports_under_a_free_id() {
    let f = fixture();
    let reply = f.get("/api/extensions/slotpilot-neon/export.zip").await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        reply.headers[header::CONTENT_DISPOSITION],
        "attachment; filename=\"neon.zip\""
    );
    let files = unzip(&reply.bytes);
    assert!(files.iter().all(|(name, _)| name.starts_with("neon/")));
    let reply = f.upload("/api/extensions", reply.bytes.to_vec()).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{reply:?}");
    assert_eq!(reply.json()["id"], "neon");
    // Not listed itself.
    let list = f.get("/api/extensions").await.json();
    assert_eq!(list["extensions"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn the_standard_exports_as_a_full_template() {
    let f = fixture();
    let reply = f.get("/api/extensions/standard/export.zip").await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        reply.headers[header::CONTENT_DISPOSITION],
        "attachment; filename=\"my-theme.zip\""
    );
    let files = unzip(&reply.bytes);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].0, "my-theme/extension.json");
    let manifest: Value = serde_json::from_slice(&files[0].1).unwrap();
    let id = manifest["id"].as_str().unwrap();
    assert!(!slotpilot_store::is_reserved_id(id), "{id}");

    // Every public colour of the list, in both colour schemes, unless the
    // base has none (the views decide).
    let list: Value = serde_json::from_str(include_str!(
        "../../../../schemas/slotpilot.design-values.json"
    ))
    .unwrap();
    let mut missing = Vec::new();
    for value in list["values"].as_array().unwrap() {
        if value["public"] != true || value["kind"] != "color" || value["base"].is_null() {
            continue;
        }
        let name = value["name"].as_str().unwrap();
        for scheme in ["light", "dark"] {
            let color = &manifest["themes"][0][scheme][name];
            if !color.as_str().is_some_and(slotpilot_store::theme::is_color) {
                missing.push(format!("{scheme}.{name}: {color}"));
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
    assert_eq!(manifest["themes"][0]["light"]["accent"], "#2563eb");
    assert_eq!(manifest["themes"][0]["dark"]["backdrop"], "#00000099");
    assert_eq!(
        manifest["themes"][0]["fonts"]["numbers"]["family"],
        "JetBrains Mono"
    );

    let reply = f.upload("/api/extensions", reply.bytes.to_vec()).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{reply:?}");
    assert!(reply.json().get("problem").is_none());
}

#[tokio::test]
async fn packages_are_deleted_but_not_the_built_in_themes() {
    let f = fixture();
    f.upload("/api/extensions", zip_of(&theme_files("club")))
        .await;
    let mut files = theme_files("hand");
    files.push(("app.js".into(), b"x".to_vec()));
    f.copy_in("hand", &files);
    for id in ["club", "hand"] {
        let reply = f
            .call(
                Method::DELETE,
                &format!("/api/extensions/{id}"),
                Login::Cookie(&f.admin),
                Vec::new(),
            )
            .await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{id}");
    }
    assert!(f.extensions.list().unwrap().is_empty());
    let reply = f
        .call(
            Method::DELETE,
            "/api/extensions/club",
            Login::Cookie(&f.admin),
            Vec::new(),
        )
        .await;
    assert_problem(&reply, ErrorCode::UnknownExtension);
    for id in ["standard", "slotpilot-neon"] {
        let reply = f
            .call(
                Method::DELETE,
                &format!("/api/extensions/{id}"),
                Login::Cookie(&f.admin),
                Vec::new(),
            )
            .await;
        assert_problem(&reply, ErrorCode::BuiltinTheme);
    }
}

#[tokio::test]
async fn deleting_a_package_removes_what_is_kept_of_it_and_its_parts() {
    let f = fixture();
    f.copy_in("club", &bundle_files("club"));
    {
        let db = f.app.roster().db();
        f.extensions.set_enabled(&db, "club/tv", false).unwrap();
        f.extensions
            .set_plugins_approved(&db, "club", true)
            .unwrap();
    }
    // A theme of it chosen for an area, the other area another's.
    f.app
        .set_appearance(
            slotpilot_store::Appearance {
                display: Some("club/colours".into()),
                interface: Some("slotpilot-neon".into()),
            },
            |_| Ok::<(), slotpilot_store::DbError>(()),
        )
        .unwrap();
    f.app.plugin_logs().write(
        "club/wind",
        crate::plugin_log::Level::Info,
        NewEntry::text("x"),
    );
    let reply = f
        .call(
            Method::DELETE,
            "/api/extensions/club",
            Login::Cookie(&f.admin),
            Vec::new(),
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    let db = f.app.roster().db();
    assert_eq!(db.extension_state("club/tv").unwrap(), None);
    assert!(!db.package_state("club").unwrap().approved);
    assert_eq!(f.app.appearance().display, None);
    assert_eq!(
        f.app.appearance().interface.as_deref(),
        Some("slotpilot-neon")
    );
    assert!(f.app.plugin_logs().after("club/wind", 0).is_empty());
}

#[tokio::test]
async fn the_list_gives_the_parts_of_a_bundle_and_what_is_kept_of_it() {
    let f = fixture();
    let reply = f
        .upload("/api/extensions", zip_of(&bundle_files("club")))
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{reply:?}");
    let list = f.get("/api/extensions").await.json();
    crate::openapi::assert_matches(answer_schema("get", "/api/extensions", "200"), &list);
    let club = &list["extensions"][0];
    assert_eq!(club["name"], "Club bundle");
    assert_eq!(club["author"], "The club");
    assert_eq!(club["description"], "All the club has");
    assert_eq!(
        club["parts"],
        json!([
            {"id": "club/colours", "kind": "theme", "name": "Club colours"},
            {"id": "club/tv", "kind": "layout", "name": "Club TV"},
            {"id": "club/frame", "kind": "certificate", "name": "Club frame"},
            {"id": "club/wind", "kind": "plugin", "name": "Wind"},
            {"id": "club/rain", "kind": "plugin", "name": "Rain"}
        ])
    );
    assert_eq!(
        club["counts"],
        json!({"themes": 1, "layouts": 1, "certificates": 1, "plugins": 2})
    );
    assert_eq!(club["own"], false);
    assert_eq!(club["plugins_approved"], false);
    {
        let db = f.app.roster().db();
        f.extensions
            .set_plugins_approved(&db, "club", true)
            .unwrap();
        // A package made with an editor is its own.
        f.extensions
            .create_theme(&db, "Mine", None, &PackageTarget::default())
            .unwrap();
    }
    let list = f.get("/api/extensions").await.json();
    assert_eq!(list["extensions"][0]["plugins_approved"], true);
    let mine = &list["extensions"][1];
    assert_eq!(mine["id"], "mine");
    assert_eq!(mine["own"], true);
    assert_eq!(mine["plugins_approved"], false);
    assert_eq!(
        mine["parts"],
        json!([{"id": "mine/mine", "kind": "theme", "name": "Mine"}])
    );
    // Uploaded again, it is no longer its own; an approval stays for the
    // same plugins.
    let export = f.get("/api/extensions/mine/export.zip").await;
    let reply = f
        .upload("/api/extensions?replace=true", export.bytes.to_vec())
        .await;
    assert_eq!(reply.json()["own"], false);
    let reply = f
        .upload(
            "/api/extensions?replace=true",
            zip_of(&bundle_files("club")),
        )
        .await;
    assert_eq!(reply.json()["plugins_approved"], true);
}

#[tokio::test]
async fn a_layout_or_a_plugin_of_a_package_is_switched_by_its_part() {
    let f = fixture();
    f.copy_in("club", &bundle_files("club"));
    async fn put(f: &Fixture, path: &str, enabled: bool) -> Reply {
        f.put_json(path, Login::Cookie(&f.admin), json!({"enabled": enabled}))
            .await
    }
    let reply = put(&f, "/api/extensions/club/parts/tv/enabled", false).await;
    assert_eq!(reply.status, StatusCode::OK, "{reply:?}");
    assert_eq!(reply.json(), json!({"enabled": false}));
    assert!(
        !f.app
            .roster()
            .db()
            .extension_enabled("club/tv", slotpilot_store::ExtensionKind::Layout)
            .unwrap()
    );
    let reply = put(&f, "/api/extensions/club/parts/wind/enabled", false).await;
    assert_eq!(reply.status, StatusCode::OK);
    let log = f.app.plugin_logs().after("club/wind", 0);
    assert_eq!(log.last().unwrap().text, "switched off");
    for part in ["colours", "frame"] {
        let reply = put(
            &f,
            &format!("/api/extensions/club/parts/{part}/enabled"),
            false,
        )
        .await;
        assert_problem(&reply, ErrorCode::ExtensionNotSwitchable);
    }
    for path in [
        "/api/extensions/club/parts/nothing/enabled",
        "/api/extensions/nothing/parts/tv/enabled",
    ] {
        assert_problem(&put(&f, path, false).await, ErrorCode::UnknownExtension);
    }
    let reply = f
        .put_json(
            "/api/extensions/club/parts/tv/enabled",
            Login::Cookie(&f.race_control),
            json!({"enabled": true}),
        )
        .await;
    assert_problem(&reply, ErrorCode::Forbidden);
}

#[tokio::test]
async fn the_plugins_of_a_package_run_once_approved() {
    let f = fixture();
    f.copy_in("club", &bundle_files("club"));
    let checksum = f.extensions.read("club").unwrap().checksum;
    let file = format!("/api/extensions/club/v/{checksum}/web/wind.js");
    async fn approve(f: &Fixture, approved: bool) -> Reply {
        f.put_json(
            "/api/extensions/club/approval",
            Login::Cookie(&f.admin),
            json!({"approved": approved}),
        )
        .await
    }
    // Not approved: nothing served.
    assert_problem(&f.public(&file).await, ErrorCode::NotFound);
    let reply = approve(&f, true).await;
    assert_eq!(reply.status, StatusCode::OK, "{reply:?}");
    assert_eq!(reply.json(), json!({"approved": true}));
    assert!(f.app.roster().db().package_state("club").unwrap().approved);
    let reply = f.public(&file).await;
    assert_eq!(reply.status, StatusCode::OK, "{reply:?}");
    for plugin in ["club/wind", "club/rain"] {
        let log = f.app.plugin_logs().after(plugin, 0);
        assert_eq!(log.last().unwrap().text, "approved to run", "{plugin}");
    }
    // One switched off, the other still runs, so the files are served.
    f.extensions
        .set_enabled(&f.app.roster().db(), "club/wind", false)
        .unwrap();
    assert_eq!(f.public(&file).await.status, StatusCode::OK);
    f.extensions
        .set_enabled(&f.app.roster().db(), "club/rain", false)
        .unwrap();
    assert_problem(&f.public(&file).await, ErrorCode::NotFound);
    f.extensions
        .set_enabled(&f.app.roster().db(), "club/rain", true)
        .unwrap();
    // Taken back: nothing runs.
    let reply = approve(&f, false).await;
    assert_eq!(reply.json(), json!({"approved": false}));
    assert_problem(&f.public(&file).await, ErrorCode::NotFound);
    let log = f.app.plugin_logs().after("club/rain", 0);
    assert_eq!(log.last().unwrap().text, "approval taken back");
    // A package without plugins, none at all, and no administrator.
    f.copy_in("plain", &theme_files("plain"));
    let body = json!({"approved": true});
    let reply = f
        .put_json(
            "/api/extensions/plain/approval",
            Login::Cookie(&f.admin),
            body.clone(),
        )
        .await;
    assert_problem(&reply, ErrorCode::ExtensionNotSwitchable);
    let reply = f
        .put_json(
            "/api/extensions/nothing/approval",
            Login::Cookie(&f.admin),
            body.clone(),
        )
        .await;
    assert_problem(&reply, ErrorCode::UnknownExtension);
    let reply = f
        .put_json(
            "/api/extensions/club/approval",
            Login::Cookie(&f.race_control),
            body,
        )
        .await;
    assert_problem(&reply, ErrorCode::Forbidden);
}

#[tokio::test]
async fn a_replaced_package_whose_plugins_want_more_waits_for_approval() {
    let f = fixture();
    let reply = f
        .upload("/api/extensions", zip_of(&bundle_files("club")))
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{reply:?}");
    let reply = f
        .put_json(
            "/api/extensions/club/approval",
            Login::Cookie(&f.admin),
            json!({"approved": true}),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{reply:?}");

    // New code only: the approval stays, and the logs say so.
    let mut files = bundle_files("club");
    let wind = files
        .iter_mut()
        .find(|(path, _)| path == "web/wind.js")
        .unwrap();
    wind.1 = b"export function mount() { return 2; }".to_vec();
    let reply = f
        .upload("/api/extensions?replace=true", zip_of(&files))
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{reply:?}");
    let entry = reply.json();
    crate::openapi::assert_matches(answer_schema("post", "/api/extensions", "201"), &entry);
    assert_eq!(entry["plugins_approved"], true);
    assert!(entry.get("approval_withdrawn").is_none(), "{entry}");
    for plugin in ["club/wind", "club/rain"] {
        let log = f.app.plugin_logs().after(plugin, 0);
        assert_eq!(
            log.last().unwrap().text,
            "version 1.0.0 uploaded; still approved: no new plugin and no more rights",
            "{plugin}"
        );
    }
    let checksum = f.extensions.read("club").unwrap().checksum;
    let file = format!("/api/extensions/club/v/{checksum}/web/wind.js");
    assert_eq!(f.public(&file).await.status, StatusCode::OK);

    // A new plugin: the approval is withdrawn until given again.
    let mut manifest: Value = serde_json::from_slice(&files[0].1).unwrap();
    manifest["version"] = json!("2.0.0");
    manifest["plugins"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "sun", "name": "Sun",
            "blocks": [{"name": "rays", "title": "Sun", "module": "web/wind.js"}]}));
    files[0].1 = serde_json::to_vec(&manifest).unwrap();
    let reply = f
        .upload("/api/extensions?replace=true", zip_of(&files))
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{reply:?}");
    let entry = reply.json();
    crate::openapi::assert_matches(answer_schema("post", "/api/extensions", "201"), &entry);
    assert_eq!(entry["plugins_approved"], false);
    assert_eq!(
        entry["approval_withdrawn"],
        json!({"new_plugins": ["club/sun"], "more_rights": []})
    );
    for plugin in ["club/wind", "club/rain", "club/sun"] {
        let log = f.app.plugin_logs().after(plugin, 0);
        assert_eq!(
            log.last().unwrap().text,
            "version 2.0.0 uploaded; approval withdrawn (new plugin: club/sun): \
             its plugins run once the package is approved again",
            "{plugin}"
        );
    }
    let checksum = f.extensions.read("club").unwrap().checksum;
    let file = format!("/api/extensions/club/v/{checksum}/web/wind.js");
    assert_problem(&f.public(&file).await, ErrorCode::NotFound);
    let list = f.get("/api/extensions").await.json();
    assert_eq!(list["extensions"][0]["plugins_approved"], false);
    assert!(list["extensions"][0].get("approval_withdrawn").is_none());
}

#[test]
fn a_withdrawn_approval_says_why() {
    use slotpilot_store::plugin_file::{MoreRights, Role as PluginRole};
    let withdrawn = Withdrawn {
        new_plugins: vec!["club/sun".into(), "club/moon".into()],
        more_rights: vec![
            (
                "club/wind".into(),
                MoreRights {
                    role: Some(PluginRole::Admin),
                    http: vec!["https://a.example/".into(), "https://b.example/".into()],
                },
            ),
            (
                "club/rain".into(),
                MoreRights {
                    role: None,
                    http: vec!["https://c.example/".into()],
                },
            ),
        ],
    };
    assert_eq!(
        withdrawn_why(&withdrawn),
        "new plugins: club/sun, club/moon; more rights: club/wind (role admin, \
         HTTP https://a.example/, https://b.example/), club/rain (HTTP https://c.example/)"
    );
}

#[tokio::test]
async fn files_are_served_to_anyone_with_their_type_and_cacheable() {
    let f = fixture();
    f.upload("/api/extensions", zip_of(&theme_files("club")))
        .await;
    let reply = f
        .public("/api/extensions/club/files/fonts/club-sans.woff2?v=abc")
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{reply:?}");
    assert_eq!(reply.headers[header::CONTENT_TYPE], "font/woff2");
    assert_eq!(reply.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(
        reply.headers[header::CACHE_CONTROL],
        "public, max-age=86400"
    );
    assert_eq!(reply.bytes, woff2());
    assert!(reply.headers.get(header::CONTENT_SECURITY_POLICY).is_none());

    let reply = f.public("/api/extensions/club/files/images/logo.svg").await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.headers[header::CONTENT_TYPE], "image/svg+xml");
    assert_eq!(
        reply.headers[header::CONTENT_SECURITY_POLICY],
        crate::roster_api::SVG_POLICY
    );

    // Read from pages of other sites too, without cookies.
    let sent = request(
        Method::GET,
        "/api/extensions/club/files/images/logo.svg",
        Login::None,
    )
    .header(header::ORIGIN, "http://overlay.example:3000")
    .body(Body::empty())
    .unwrap();
    let reply = send(&f.service, sent).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.headers[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
}

#[tokio::test]
async fn an_svg_copied_in_by_hand_is_served_without_its_script() {
    let f = fixture();
    let mut files = theme_files("hand");
    files[2].1 = SVG_WITH_SCRIPT.to_vec();
    f.copy_in("hand", &files);
    let reply = f.public("/api/extensions/hand/files/images/logo.svg").await;
    assert_eq!(reply.status, StatusCode::OK, "{reply:?}");
    let text = String::from_utf8(reply.bytes.to_vec()).unwrap();
    assert!(text.contains("<rect"), "{text}");
    assert!(!text.contains("script"), "{text}");
    assert_eq!(
        reply.headers[header::CONTENT_SECURITY_POLICY],
        crate::roster_api::SVG_POLICY
    );
}

#[tokio::test]
async fn a_built_in_theme_serves_its_files() {
    let f = fixture();
    let theme = slotpilot_store::builtin_themes::builtin_theme("slotpilot-neon").unwrap();
    let checked = theme.checked.as_ref().unwrap();
    let mut served = 0;
    for path in checked.files.keys() {
        let reply = f
            .public(&format!("/api/extensions/slotpilot-neon/files/{path}"))
            .await;
        if path.ends_with(".webp") || path.ends_with(".svg") {
            assert_eq!(reply.status, StatusCode::OK, "{path}");
            served += 1;
        } else {
            assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
        }
        if path.ends_with(".webp") {
            assert_eq!(reply.headers[header::CONTENT_TYPE], "image/webp");
            assert_eq!(reply.bytes, theme.source.files[path]);
        }
    }
    assert!(served >= 4, "{served}");
}

#[tokio::test]
async fn nothing_else_is_served() {
    let f = fixture();
    f.upload("/api/extensions", zip_of(&theme_files("club")))
        .await;
    let mut files = theme_files("hand");
    files.push(("app.js".into(), b"x".to_vec()));
    f.copy_in("hand", &files);
    // The package with a problem serves none of its files.
    let reply = f.public("/api/extensions/hand/files/images/logo.svg").await;
    assert_problem(&reply, ErrorCode::NotFound);
    let reply = f
        .public("/api/extensions/nothing/files/images/logo.svg")
        .await;
    assert_problem(&reply, ErrorCode::UnknownExtension);
    for path in [
        "extension.json",
        "images/none.svg",
        "../club/extension.json",
        "images/../extension.json",
        "%2e%2e/club/images/logo.svg",
        "images/%2e%2e/images/logo.svg",
        "..%2fclub%2fimages%2flogo.svg",
        ".%2e/club/images/logo.svg",
        "images%2flogo.svg%00",
    ] {
        let reply = f
            .public(&format!("/api/extensions/club/files/{path}"))
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}: {reply:?}");
    }
    // A package folder that leaves the folder through `..` in its id.
    let reply = f
        .public("/api/extensions/%2e%2e/files/club/images/logo.svg")
        .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
}

#[cfg(unix)]
#[tokio::test]
async fn nothing_is_served_through_a_link() {
    let f = fixture();
    f.upload("/api/extensions", zip_of(&theme_files("club")))
        .await;
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.svg"), SVG_LOGO).unwrap();
    let club = f.extensions.folder().join("club");
    std::os::unix::fs::symlink(
        outside.path().join("secret.svg"),
        club.join("images/secret.svg"),
    )
    .unwrap();
    let reply = f
        .public("/api/extensions/club/files/images/secret.svg")
        .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    // A whole package as a link.
    std::os::unix::fs::symlink(&club, f.extensions.folder().join("linked")).unwrap();
    let reply = f
        .public("/api/extensions/linked/files/images/logo.svg")
        .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
}

/// The handbook's page of errors names every reason of
/// `extension_invalid`.
#[test]
fn the_handbook_names_every_reason() {
    let page = include_str!("../../../../docs/user/src/reference/errors.md");
    let (_, section) = page.split_once("### extension_invalid").unwrap();
    let (section, _) = section.split_once("\n### ").unwrap();
    for reason in ExtensionReason::ALL {
        assert!(
            section.contains(&format!("`{}`", reason.code())),
            "{}",
            reason.code()
        );
    }
}

#[tokio::test]
async fn a_part_of_a_package_of_ones_own_is_removed_the_last_only_with_it() {
    let f = fixture();
    let into_mine = PackageTarget::Existing("mine".to_owned());
    {
        let db = f.app.roster().db();
        f.extensions
            .create_theme(&db, "Mine", None, &PackageTarget::default())
            .unwrap();
        f.extensions
            .create_theme(&db, "Away", Some("mine/mine"), &into_mine)
            .unwrap();
        f.extensions
            .create_layout(
                &db,
                "Club TV",
                slotpilot_store::LayoutStart::Starter,
                &into_mine,
            )
            .unwrap();
        f.extensions
            .set_enabled(&db, "mine/club-tv", false)
            .unwrap();
    }
    // The theme removed was chosen for an area: it gets the standard.
    f.app
        .set_appearance(
            slotpilot_store::Appearance {
                display: Some("mine/away".into()),
                interface: Some("mine/mine".into()),
            },
            |_| Ok::<(), slotpilot_store::DbError>(()),
        )
        .unwrap();
    let remove = |path: &str, login| {
        let path = path.to_owned();
        let f = &f;
        async move { f.call(Method::DELETE, &path, login, Vec::new()).await }
    };
    for login in [Login::None, Login::Cookie(&f.race_control)] {
        let reply = remove("/api/extensions/mine/parts/away", login).await;
        assert!(reply.status.is_client_error());
    }
    let views = f.app.views_revision();
    let reply = remove("/api/extensions/mine/parts/away", Login::Cookie(&f.admin)).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.json(), json!({"package_deleted": false}));
    assert_eq!(f.app.appearance().display, None);
    assert_eq!(f.app.appearance().interface.as_deref(), Some("mine/mine"));
    assert!(f.app.views_revision() > views);
    let reply = remove(
        "/api/extensions/mine/parts/club-tv",
        Login::Cookie(&f.admin),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        f.app.roster().db().extension_state("mine/club-tv").unwrap(),
        None
    );
    let parts = &f.get("/api/extensions").await.json()["extensions"][0]["parts"];
    assert_eq!(
        parts,
        &json!([{"id": "mine/mine", "kind": "theme", "name": "Mine"}])
    );

    // No such part; the last one only with its package.
    for path in [
        "/api/extensions/mine/parts/away",
        "/api/extensions/nothing/parts/mine",
    ] {
        assert_problem(
            &remove(path, Login::Cookie(&f.admin)).await,
            ErrorCode::UnknownExtension,
        );
    }
    for path in [
        "/api/extensions/mine/parts/mine",
        "/api/extensions/mine/parts/mine?delete_package=false",
    ] {
        assert_problem(
            &remove(path, Login::Cookie(&f.admin)).await,
            ErrorCode::ExtensionLastPart,
        );
    }
    let reply = remove(
        "/api/extensions/mine/parts/mine?delete_package=true",
        Login::Cookie(&f.admin),
    )
    .await;
    assert_eq!(reply.json(), json!({"package_deleted": true}));
    assert!(f.extensions.list().unwrap().is_empty());
    assert_eq!(f.app.appearance().interface, None);

    // A part of an uploaded package stays.
    f.copy_in("club", &bundle_files("club"));
    assert_problem(
        &remove(
            "/api/extensions/club/parts/tv?delete_package=true",
            Login::Cookie(&f.admin),
        )
        .await,
        ErrorCode::ExtensionReadOnly,
    );
    assert_eq!(f.extensions.get("club").unwrap().parts.len(), 5);
}
