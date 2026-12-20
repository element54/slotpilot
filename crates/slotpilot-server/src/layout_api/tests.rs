use std::fs;
use std::time::SystemTime;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, StatusCode, header};
use serde_json::{Value, json};
use slotpilot_store::Role;
use tempfile::TempDir;

use super::*;
use crate::app::tests::{app_with_db_file, backup, stage, status};
use crate::auth::Auth;
use crate::extension_api::ExtensionState;
use crate::extension_api::tests::zip_of;
use crate::test_support::{Login, Reply, assert_problem, request, send};
use crate::views_api::ViewsState;

const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#0ea5e9"/></svg>"##;

/// The example of the format, as `id`, its images SVG.
fn manifest(id: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/examples/extension.v1.layout.json");
    let text = fs::read_to_string(path)
        .unwrap()
        .replace("images/sponsor.png", "images/sponsor.svg");
    let mut manifest: Value = serde_json::from_str(&text).unwrap();
    manifest["id"] = json!(id);
    manifest
}

/// The files of a valid layout `id`, the manifest first.
fn layout_files(id: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        (
            "extension.json".into(),
            serde_json::to_vec_pretty(&manifest(id)).unwrap(),
        ),
        ("images/sponsor.svg".into(), SVG.to_vec()),
        ("images/club.svg".into(), SVG.to_vec()),
    ]
}

/// A package `id` with a theme `colours`, which is no layout.
fn theme_files(id: &str) -> Vec<(String, Vec<u8>)> {
    let manifest = json!({
        "format": "slotpilot.extension", "api": 1, "id": id,
        "name": "Club colours", "version": "1.0.0",
        "themes": [{"id": "colours", "name": "Club colours", "light": {"accent": "#0ea5e9"}}],
    });
    vec![("extension.json".into(), manifest.to_string().into_bytes())]
}

struct Fixture {
    service: Router,
    app: App,
    admin: String,
    race_control: String,
    folder: TempDir,
}

/// The layouts, the views of displays and the extension packages, as the
/// service serves them, on a database file (so that a backup can be
/// restored).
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
    let routes = router(LayoutState {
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
        folder,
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

    async fn public(&self, path: &str) -> Reply {
        let reply = self.call(Method::GET, path, Login::None, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}: {:?}", reply.json());
        reply
    }

    /// The layouts, checked against their schema.
    async fn list(&self) -> Value {
        let list = self.public("/api/layouts").await.json();
        crate::openapi::assert_matches(
            json!({"type": "array", "items": {"$ref": "#/components/schemas/LayoutSummary"}}),
            &list,
        );
        list
    }

    /// What displays read, checked against its schema.
    async fn views(&self) -> Value {
        let views = self.public("/api/views").await.json();
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/ViewPackages"}),
            &views,
        );
        views
    }

    /// The ids of the layouts displays are given.
    async fn shown(&self) -> Vec<Value> {
        self.views().await["layouts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|layout| layout["id"].clone())
            .collect()
    }

    fn revision(&self) -> u64 {
        self.app.views_revision()
    }

    /// Puts the package `id` into the data folder by hand.
    fn copy_in(&self, id: &str, files: &[(String, Vec<u8>)]) {
        let root = self.app.extensions().folder().join(id);
        for (name, content) in files {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
    }

    /// Switches the layout `id` (`<package>/<part>`).
    async fn switch(&self, id: &str, login: Login<'_>, enabled: bool) -> Reply {
        let (package, part) = id.split_once('/').unwrap();
        self.call(
            Method::PUT,
            &format!("/api/extensions/{package}/parts/{part}/enabled"),
            login,
            Some(json!({"enabled": enabled})),
        )
        .await
    }

    /// The layout `club-tv/club-tv` of one's own, made by the editor as a
    /// copy of one copied in by hand (which then goes): with the example's
    /// variants and images.
    async fn own_club_tv(&self) -> Value {
        self.copy_in("source", &layout_files("source"));
        let made = self
            .created(json!({"name": "Club TV", "copy_of": "source/layout"}))
            .await;
        assert_eq!(made["id"], "club-tv/club-tv");
        let reply = self
            .call(
                Method::DELETE,
                "/api/extensions/source",
                Login::Cookie(&self.admin),
                None,
            )
            .await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        made
    }

    async fn create(&self, body: Value) -> Reply {
        self.call(
            Method::POST,
            "/api/layouts",
            Login::Cookie(&self.admin),
            Some(body),
        )
        .await
    }

    /// The layout made from `body`, checked against its schema.
    async fn created(&self, body: Value) -> Value {
        let reply = self.create(body).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.json());
        detail(&reply)
    }

    async fn update(&self, id: &str, body: Value) -> Reply {
        self.call(
            Method::PUT,
            &format!("/api/layouts/{id}"),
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

    async fn delete(&self, path: &str) -> Reply {
        self.call(Method::DELETE, path, Login::Cookie(&self.admin), None)
            .await
    }

    fn has_file(&self, id: &str, path: &str) -> bool {
        self.app.extensions().folder().join(id).join(path).exists()
    }
}

/// The layout `reply` gives, checked against its schema.
fn detail(reply: &Reply) -> Value {
    assert!(reply.status.is_success(), "{}", reply.json());
    let body = reply.json();
    crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/LayoutDetail"}), &body);
    body
}

#[tokio::test]
async fn a_file_is_refused_before_its_body_is_read() {
    let f = fixture();
    let path = "/api/layouts/p/l/files/logo.png";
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
async fn the_layouts_are_read_without_a_login() {
    let f = fixture();
    assert_eq!(f.list().await, json!([]));
    f.copy_in("club-tv", &layout_files("club-tv"));
    assert_eq!(
        f.list().await,
        json!([{"id": "club-tv/layout", "name": "Club TV", "version": "1.0.0",
                "enabled": true, "own": false, "variants": ["wide", "tall", "phone"]}])
    );
    f.public("/api/layouts/club-tv/layout").await;
    // Also for pages of other sites.
    for path in ["/api/layouts", "/api/layouts/club-tv/layout", "/api/views"] {
        let sent = request(Method::GET, path, Login::None)
            .header(header::ORIGIN, "http://overlay.example")
            .body(Body::empty())
            .unwrap();
        let reply = send(&f.service, sent).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(
            reply.headers[header::ACCESS_CONTROL_ALLOW_ORIGIN],
            "*",
            "{path}"
        );
    }
}

#[tokio::test]
async fn a_layout_gives_every_value_and_the_addresses_of_its_images() {
    let f = fixture();
    f.copy_in("club-tv", &layout_files("club-tv"));
    let body = detail(&f.public("/api/layouts/club-tv/layout").await);
    assert_eq!(body["id"], "club-tv/layout");
    assert_eq!(body["name"], "Club TV");
    assert_eq!(body["version"], "1.0.0");
    assert_eq!(body["enabled"], true);
    assert_eq!(body["own"], false);
    let layout = &body["layout"];
    // Every default filled in.
    assert_eq!(
        layout["variants"]["phone"],
        json!({"columns": 1, "rows": 4, "fit_rows": [], "fit_columns": [0], "padding": [0, 0],
        "gap": 0, "blocks": [
            {"block": "clock", "x": 0, "y": 0, "w": 1, "h": 1},
            {"block": "standings", "x": 0, "y": 1, "w": 1, "h": 3},
        ]})
    );
    assert_eq!(
        layout["variants"]["wide"]["blocks"][3],
        json!({"block": "3d-board/board.wind", "x": 0, "y": 11, "w": 9, "h": 1,
               "settings": {"gusts": 2.5, "unit": "km/h"}})
    );
    assert_eq!(
        layout["variants"]["wide"]["blocks"][0]["settings"],
        json!({"weather": true})
    );
    // The manifest's form, so the store reads it back as it is.
    let read = LayoutFile::from_value(layout).unwrap();
    assert_eq!(serde_json::to_value(&read).unwrap(), *layout);

    let files = body["files"].as_object().unwrap();
    let paths: Vec<&String> = files.keys().collect();
    assert_eq!(paths, ["images/club.svg", "images/sponsor.svg"]);
    for (path, url) in files {
        let url = url.as_str().unwrap();
        let prefix = format!("/api/extensions/club-tv/files/{path}?v=");
        let hash = url.strip_prefix(&prefix).unwrap_or_else(|| panic!("{url}"));
        assert_eq!(hash.len(), 16, "{url}");
        let served = f.public(url).await;
        assert_eq!(served.headers[header::CONTENT_TYPE], "image/svg+xml");
    }
}

#[tokio::test]
async fn a_layout_with_a_problem_is_listed_with_it_and_not_given() {
    let f = fixture();
    let mut files = layout_files("broken");
    files.remove(1); // without images/sponsor.svg
    f.copy_in("broken", &files);
    f.copy_in("club", &theme_files("club"));
    let list = f.list().await;
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list[0]["id"], "broken/layout");
    assert_eq!(list[0]["variants"], json!([]));
    assert_eq!(list[0]["problem"]["code"], "missing_file");
    let reply = f
        .call(Method::GET, "/api/layouts/broken/layout", Login::None, None)
        .await;
    assert_problem(&reply, ErrorCode::LayoutUnusable);
    assert_eq!(reply.json()["reason"], "missing_file");
    // A theme, a package's id, a built-in view and nothing are no layouts.
    for id in [
        "club/colours",
        "broken/other",
        "tv/layout",
        "nothing/layout",
    ] {
        let reply = f
            .call(
                Method::GET,
                &format!("/api/layouts/{id}"),
                Login::None,
                None,
            )
            .await;
        assert_problem(&reply, ErrorCode::UnknownLayout);
    }
    assert_eq!(f.shown().await, Vec::<Value>::new());
}

#[tokio::test]
async fn displays_are_given_the_layouts_that_are_on_and_usable() {
    let f = fixture();
    f.copy_in("club-tv", &layout_files("club-tv"));
    f.copy_in("second", &layout_files("second"));
    let mut broken = layout_files("broken");
    broken.remove(1);
    f.copy_in("broken", &broken);
    let views = f.views().await;
    assert_eq!(views["revision"], json!(f.revision()));
    assert_eq!(
        views["layouts"][0],
        f.public("/api/layouts/club-tv/layout").await.json()
    );
    assert_eq!(
        f.shown().await,
        [json!("club-tv/layout"), json!("second/layout")]
    );

    let admin = Login::Cookie(&f.admin);
    let reply = f.switch("club-tv/layout", admin, false).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.json(), json!({"enabled": false}));
    crate::openapi::assert_matches(
        json!({"$ref": "#/components/schemas/ExtensionEnabled"}),
        &reply.json(),
    );
    assert_eq!(f.shown().await, [json!("second/layout")]);
    // Listed and given as off, also the one with a problem when switched.
    assert_eq!(f.list().await[1]["enabled"], false);
    let off = detail(&f.public("/api/layouts/club-tv/layout").await);
    assert_eq!(off["enabled"], false);
    assert_eq!(
        f.switch("broken/layout", admin, false).await.status,
        StatusCode::OK
    );
    assert_eq!(f.list().await[0]["enabled"], false);

    assert_eq!(
        f.switch("club-tv/layout", admin, true).await.status,
        StatusCode::OK
    );
    assert_eq!(
        f.shown().await,
        [json!("club-tv/layout"), json!("second/layout")]
    );
}

#[tokio::test]
async fn only_layouts_are_switched_and_only_by_administrators() {
    let f = fixture();
    f.copy_in("club-tv", &layout_files("club-tv"));
    f.copy_in("club", &theme_files("club"));
    f.copy_in("unreadable", &[("extension.json".into(), b"{".to_vec())]);
    for (login, expected) in [
        (Login::None, ErrorCode::Unauthorized),
        (Login::Cookie(&f.race_control), ErrorCode::Forbidden),
    ] {
        assert_problem(&f.switch("club-tv/layout", login, false).await, expected);
    }
    // Not from a page of another site, with the cookie.
    let sent = request(
        Method::PUT,
        "/api/extensions/club-tv/parts/layout/enabled",
        Login::Cookie(&f.admin),
    )
    .header(header::ORIGIN, "http://evil.example")
    .header("content-type", "application/json")
    .body(Body::from(json!({"enabled": false}).to_string()))
    .unwrap();
    assert_problem(&send(&f.service, sent).await, ErrorCode::Forbidden);
    assert_eq!(f.list().await[0]["enabled"], true);

    let admin = Login::Cookie(&f.admin);
    assert_problem(
        &f.switch("club/colours", admin, false).await,
        ErrorCode::ExtensionNotSwitchable,
    );
    for id in ["nothing/layout", "unreadable/layout", "club-tv/other"] {
        assert_problem(
            &f.switch(id, admin, false).await,
            ErrorCode::UnknownExtension,
        );
    }
    let reply = f
        .call(
            Method::PUT,
            "/api/extensions/club-tv/parts/layout/enabled",
            admin,
            Some(json!({"enabled": "no"})),
        )
        .await;
    assert_problem(&reply, ErrorCode::BadRequest);
}

#[tokio::test]
async fn only_administrators_on_the_same_site_make_and_change_layouts() {
    let f = fixture();
    f.copy_in("club-tv", &layout_files("club-tv"));
    let layout = f.public("/api/layouts/club-tv/layout").await.json();
    let file = "/api/layouts/club-tv/layout/files/images/extra.svg";
    let before = f.revision();
    for (login, expected) in [
        (Login::None, ErrorCode::Unauthorized),
        (Login::Cookie(&f.race_control), ErrorCode::Forbidden),
    ] {
        let reply = f
            .call(
                Method::POST,
                "/api/layouts",
                login,
                Some(json!({"name": "Mine"})),
            )
            .await;
        assert_problem(&reply, expected);
        let reply = f
            .call(
                Method::PUT,
                "/api/layouts/club-tv/layout",
                login,
                Some(json!({"name": "Mine", "layout": layout["layout"]})),
            )
            .await;
        assert_problem(&reply, expected);
        assert_problem(&f.put_file(file, login, SVG.to_vec()).await, expected);
        let reply = f
            .call(
                Method::DELETE,
                "/api/layouts/club-tv/layout/files/images/club.svg",
                login,
                None,
            )
            .await;
        assert_problem(&reply, expected);
    }
    let sent = request(Method::POST, "/api/layouts", Login::Cookie(&f.admin))
        .header(header::ORIGIN, "http://evil.example")
        .header("content-type", "application/json")
        .body(Body::from(json!({"name": "Mine"}).to_string()))
        .unwrap();
    assert_problem(&send(&f.service, sent).await, ErrorCode::Forbidden);

    // Nothing changed.
    assert_eq!(f.list().await.as_array().unwrap().len(), 1);
    assert_eq!(f.public("/api/layouts/club-tv/layout").await.json(), layout);
    assert!(!f.has_file("club-tv", "images/extra.svg"));
    assert_eq!(f.revision(), before);
}

#[tokio::test]
async fn a_new_layout_is_the_starter_a_copy_or_the_layout_given() {
    let f = fixture();
    let made = f.created(json!({"name": "TV"})).await;
    assert_eq!(made["id"], "tv-2/tv");
    assert_eq!(made["name"], "TV");
    assert_eq!(made["version"], "1.0.0");
    assert_eq!(made["enabled"], true);
    assert_eq!(made["own"], true);
    assert_eq!(
        made["layout"],
        serde_json::to_value(slotpilot_store::layout_file::starter_layout()).unwrap()
    );
    assert_eq!(made["files"], json!({}));

    f.copy_in("club-tv", &layout_files("club-tv"));
    assert_eq!(
        f.switch("club-tv/layout", Login::Cookie(&f.admin), false)
            .await
            .status,
        StatusCode::OK
    );
    let copy = f
        .created(json!({"name": "Club TV", "copy_of": "club-tv/layout"}))
        .await;
    assert_eq!(copy["id"], "club-tv-2/club-tv");
    assert_eq!(copy["enabled"], true);
    assert_eq!(copy["own"], true);
    let original = f.public("/api/layouts/club-tv/layout").await.json();
    assert_eq!(copy["layout"], original["layout"]);
    assert_eq!(
        copy["files"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["images/club.svg", "images/sponsor.svg"]
    );

    let given = json!({"variants": {"wide": {"columns": 2, "rows": 1, "blocks": [
        {"block": "clock", "x": 0, "y": 0, "w": 1, "h": 1},
        {"block": "standings", "x": 1, "y": 0, "w": 1, "h": 1},
    ]}}});
    let made = f.created(json!({"name": "Two", "layout": given})).await;
    assert_eq!(made["id"], "two/two");
    assert_eq!(made["layout"]["variants"]["wide"]["columns"], 2);
    assert_eq!(made["layout"]["variants"]["wide"]["padding"], json!([0, 0]));
    assert!(made["layout"]["variants"].get("tall").is_none());

    let ids: Vec<Value> = f
        .list()
        .await
        .as_array()
        .unwrap()
        .iter()
        .map(|layout| layout["id"].clone())
        .collect();
    assert_eq!(
        ids,
        ["club-tv-2/club-tv", "club-tv/layout", "tv-2/tv", "two/two"]
    );
}

#[tokio::test]
async fn a_new_layout_is_refused_with_its_code() {
    let f = fixture();
    f.copy_in("club", &theme_files("club"));
    let mut broken = layout_files("broken");
    broken.remove(1);
    f.copy_in("broken", &broken);
    let given = json!({"variants": {"wide": {"columns": 2, "rows": 1, "blocks": []}}});

    let reply = f
        .create(json!({"name": "Both", "copy_of": "broken/layout", "layout": given}))
        .await;
    assert_problem(&reply, ErrorCode::BadRequest);
    assert_problem(
        &f.create(json!({"title": "No name"})).await,
        ErrorCode::BadRequest,
    );
    let reply = f.create(json!({"name": "  "})).await;
    assert_problem(&reply, ErrorCode::LayoutInvalid);
    assert_eq!(reply.json()["field"], "name");
    for id in ["club/colours", "club", "tv", "nothing/layout"] {
        let reply = f.create(json!({"name": "Copy", "copy_of": id})).await;
        assert_problem(&reply, ErrorCode::UnknownLayout);
    }
    let reply = f
        .create(json!({"name": "Copy", "copy_of": "broken/layout"}))
        .await;
    assert_problem(&reply, ErrorCode::LayoutUnusable);
    assert_eq!(reply.json()["reason"], "missing_file");
    let bad = json!({"variants": {"wide": {"columns": 2, "rows": 1, "blocks": [
        {"block": "logo", "x": 0, "y": 0, "w": 1, "h": 1, "image": "images/club.svg"},
    ]}}});
    let reply = f.create(json!({"name": "Bad", "layout": bad})).await;
    assert_problem(&reply, ErrorCode::LayoutInvalid);
    let body = reply.json();
    assert_eq!(body["reason"], "missing_file");
    assert_eq!(body["file"], "images/club.svg");
    assert_eq!(body["field"], "layout.variants.wide.blocks[0].image");
    assert_eq!(f.list().await.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_layout_is_changed_whole_and_refused_with_its_field() {
    let f = fixture();
    f.own_club_tv().await;
    assert_eq!(
        f.switch("club-tv/club-tv", Login::Cookie(&f.admin), false)
            .await
            .status,
        StatusCode::OK
    );
    let mut read = f.public("/api/layouts/club-tv/club-tv").await.json();
    // What was read, sent back changed.
    read["name"] = json!("Club big screen");
    read["layout"]["variants"]
        .as_object_mut()
        .unwrap()
        .remove("tall");
    read["layout"]["variants"]["wide"]["gap"] = json!(12);
    let changed = detail(&f.update("club-tv/club-tv", read.clone()).await);
    assert_eq!(changed["id"], "club-tv/club-tv");
    assert_eq!(changed["name"], "Club big screen");
    assert_eq!(changed["enabled"], false, "stays off");
    assert_eq!(changed["layout"]["variants"]["wide"]["gap"], 12);
    assert!(changed["layout"]["variants"].get("tall").is_none());
    // The logo of `tall` was the only use of images/club.svg.
    assert_eq!(
        changed["files"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["images/sponsor.svg"]
    );
    assert!(!f.has_file("club-tv", "images/club.svg"));
    assert_eq!(
        f.public("/api/layouts/club-tv/club-tv").await.json(),
        changed
    );

    let mut bad = changed.clone();
    bad["layout"]["variants"]["wide"]["blocks"][1]["x"] = json!(12);
    let reply = f.update("club-tv/club-tv", bad).await;
    assert_problem(&reply, ErrorCode::LayoutInvalid);
    assert_eq!(reply.json()["field"], "layout.variants.wide.blocks[1].x");
    assert!(reply.json()["reason"].is_string());
    let reply = f
        .update(
            "club-tv/club-tv",
            json!({"name": "", "layout": changed["layout"]}),
        )
        .await;
    assert_problem(&reply, ErrorCode::LayoutInvalid);
    assert_eq!(reply.json()["field"], "name");
    let reply = f
        .update("club-tv/club-tv", json!({"name": "No layout"}))
        .await;
    assert_problem(&reply, ErrorCode::BadRequest);
    let reply = f
        .update(
            "nothing/layout",
            json!({"name": "X", "layout": changed["layout"]}),
        )
        .await;
    assert_problem(&reply, ErrorCode::UnknownLayout);
    assert_eq!(
        f.public("/api/layouts/club-tv/club-tv").await.json(),
        changed
    );
}

#[tokio::test]
async fn images_are_put_and_taken_out_by_their_path() {
    let f = fixture();
    f.own_club_tv().await;
    let path = "/api/layouts/club-tv/club-tv/files/images/extra.svg";
    let admin = Login::Cookie(&f.admin);
    let put = detail(&f.put_file(path, admin, SVG.to_vec()).await);
    assert!(f.has_file("club-tv", "images/extra.svg"));
    // Not named yet.
    assert!(put["files"].get("images/extra.svg").is_none());

    let mut named = put.clone();
    named["layout"]["variants"]["wide"]["blocks"][2]["image"] = json!("images/extra.svg");
    let named = detail(&f.update("club-tv/club-tv", named).await);
    assert!(named["files"]["images/extra.svg"].is_string());
    assert!(!f.has_file("club-tv", "images/sponsor.svg"));

    // One still named is refused.
    let reply = f.delete(path).await;
    assert_problem(&reply, ErrorCode::LayoutInvalid);
    let body = reply.json();
    assert_eq!(body["reason"], "missing_file");
    assert_eq!(body["file"], "images/extra.svg");
    assert_eq!(body["field"], "layout.variants.wide.blocks[2].image");

    // No image, or content that does not fit.
    let reply = f
        .put_file(
            "/api/layouts/club-tv/club-tv/files/fonts/a.woff2",
            admin,
            b"wOF2".to_vec(),
        )
        .await;
    assert_problem(&reply, ErrorCode::LayoutInvalid);
    assert_eq!(reply.json()["reason"], "forbidden_file");
    let reply = f
        .put_file(
            "/api/layouts/club-tv/club-tv/files/images/a.png",
            admin,
            SVG.to_vec(),
        )
        .await;
    assert_problem(&reply, ErrorCode::LayoutInvalid);
    assert_eq!(reply.json()["reason"], "type_mismatch");
    assert_eq!(reply.json()["file"], "images/a.png");
    let reply = f
        .put_file(
            "/api/layouts/nothing/layout/files/images/a.svg",
            admin,
            SVG.to_vec(),
        )
        .await;
    assert_problem(&reply, ErrorCode::UnknownLayout);
    let large = vec![b' '; usize::try_from(MAX_IMAGE_BYTES).unwrap() + 1];
    let reply = f
        .put_file(
            "/api/layouts/club-tv/club-tv/files/images/a.svg",
            admin,
            large,
        )
        .await;
    assert_problem(&reply, ErrorCode::TooLarge);

    // Taken out once no longer named; one not there changes nothing.
    let mut unnamed = named.clone();
    unnamed["layout"]["variants"]["wide"]["blocks"]
        .as_array_mut()
        .unwrap()
        .remove(2);
    detail(&f.update("club-tv/club-tv", unnamed).await);
    assert!(!f.has_file("club-tv", "images/extra.svg"));
    f.put_file(path, admin, SVG.to_vec()).await;
    detail(&f.delete(path).await);
    assert!(!f.has_file("club-tv", "images/extra.svg"));
    detail(&f.delete(path).await);
}

#[tokio::test]
async fn every_change_of_the_views_changes_the_revision_in_the_status() {
    let f = fixture();
    let admin = Login::Cookie(&f.admin);
    let mut seen = vec![f.revision()];
    let changed = |reply: Reply, seen: &mut Vec<u64>| {
        assert!(reply.status.is_success(), "{}", reply.json());
        let now = f.revision();
        assert!(!seen.contains(&now), "{now} in {seen:?}");
        assert_eq!(status(&f.app)["views_revision"], json!(now));
        seen.push(now);
    };
    changed(f.create(json!({"name": "Club TV"})).await, &mut seen);
    let read = f.public("/api/layouts/club-tv/club-tv").await.json();
    changed(f.update("club-tv/club-tv", read).await, &mut seen);
    let file = "/api/layouts/club-tv/club-tv/files/images/extra.svg";
    changed(f.put_file(file, admin, SVG.to_vec()).await, &mut seen);
    changed(f.delete(file).await, &mut seen);
    changed(f.switch("club-tv/club-tv", admin, false).await, &mut seen);
    changed(f.switch("club-tv/club-tv", admin, true).await, &mut seen);
    let sent = request(Method::POST, "/api/extensions", admin)
        .header("content-type", "application/zip")
        .body(Body::from(zip_of(&layout_files("second"))))
        .unwrap();
    changed(send(&f.service, sent).await, &mut seen);
    changed(
        f.call(Method::DELETE, "/api/extensions/second", admin, None)
            .await,
        &mut seen,
    );
    assert_eq!(f.views().await["revision"], json!(f.revision()));

    // Refused, read or copied in by hand: no change.
    let before = f.revision();
    f.update("club-tv/club-tv", json!({"name": "", "layout": {}}))
        .await;
    f.switch("nothing/layout", admin, false).await;
    f.list().await;
    f.views().await;
    f.copy_in("by-hand", &layout_files("by-hand"));
    assert_eq!(f.revision(), before);
}

#[tokio::test]
async fn a_restored_backup_brings_its_layouts_whether_each_is_on_and_a_new_revision() {
    let f = fixture();
    let admin = Login::Cookie(&f.admin);
    f.copy_in("club-tv", &layout_files("club-tv"));
    f.copy_in("second", &layout_files("second"));
    assert_eq!(
        f.switch("second/layout", admin, false).await.status,
        StatusCode::OK
    );
    let saved = backup(&f.app);

    let reply = f
        .call(Method::DELETE, "/api/extensions/club-tv", admin, None)
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert_eq!(
        f.switch("second/layout", admin, true).await.status,
        StatusCode::OK
    );
    assert_eq!(f.shown().await, [json!("second/layout")]);

    let before = f.revision();
    f.app
        .restore(stage(&f.folder, saved), SystemTime::now())
        .unwrap();
    assert_ne!(f.revision(), before);
    assert_eq!(status(&f.app)["views_revision"], json!(f.revision()));
    assert_eq!(f.shown().await, [json!("club-tv/layout")]);
    assert_eq!(f.list().await[1]["enabled"], false);
}

#[tokio::test]
async fn a_layout_of_an_uploaded_package_is_copied_not_changed() {
    let f = fixture();
    let admin = Login::Cookie(&f.admin);
    let sent = request(Method::POST, "/api/extensions", admin)
        .header("content-type", "application/zip")
        .body(Body::from(zip_of(&layout_files("club-tv"))))
        .unwrap();
    assert_eq!(send(&f.service, sent).await.status, StatusCode::CREATED);
    let read = f.public("/api/layouts/club-tv/layout").await.json();
    assert_eq!(read["own"], false);
    let before = f.revision();
    let reply = f.update("club-tv/layout", read.clone()).await;
    assert_problem(&reply, ErrorCode::ExtensionReadOnly);
    let file = "/api/layouts/club-tv/layout/files/images/extra.svg";
    assert_problem(
        &f.put_file(file, admin, SVG.to_vec()).await,
        ErrorCode::ExtensionReadOnly,
    );
    assert_problem(
        &f.delete("/api/layouts/club-tv/layout/files/images/club.svg")
            .await,
        ErrorCode::ExtensionReadOnly,
    );
    assert_eq!(f.revision(), before);
    assert!(f.has_file("club-tv", "images/club.svg"));
    let copy = f
        .created(json!({"name": "Mine", "copy_of": "club-tv/layout"}))
        .await;
    assert_eq!(copy["own"], true);
    detail(&f.update("mine/mine", read).await);
}

#[tokio::test]
async fn a_layout_goes_into_the_package_chosen() {
    let f = fixture();
    let mine = f.own_club_tv().await;
    assert_eq!(mine["other_files"], json!([]));
    // A copy into the same package: its images under names of their own.
    let copy = f
        .created(json!({"name": "Club TV", "copy_of": "club-tv/club-tv",
                        "package": {"id": "club-tv"}}))
        .await;
    assert_eq!(copy["id"], "club-tv/club-tv-2");
    assert_eq!(
        copy["files"]
            .as_object()
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        ["images/club-2.svg", "images/sponsor-2.svg"]
    );
    assert_eq!(
        copy["other_files"],
        json!(["images/club.svg", "images/sponsor.svg"])
    );
    // A file another part names is not put.
    let reply = f
        .put_file(
            "/api/layouts/club-tv/club-tv-2/files/images/club.svg",
            Login::Cookie(&f.admin),
            SVG.to_vec(),
        )
        .await;
    assert_problem(&reply, ErrorCode::LayoutInvalid);
    assert_eq!(reply.json()["reason"], "duplicate_path");
    // A new package of its own name.
    let named = f
        .created(json!({"name": "Club TV", "package": {"name": "Club pack"}}))
        .await;
    assert_eq!(named["id"], "club-pack/club-tv");

    // Neither both, nor a package not there or uploaded.
    let reply = f
        .create(json!({"name": "X", "package": {"id": "club-tv", "name": "X"}}))
        .await;
    assert_problem(&reply, ErrorCode::BadRequest);
    let reply = f
        .create(json!({"name": "X", "package": {"id": "nothing"}}))
        .await;
    assert_problem(&reply, ErrorCode::UnknownExtension);
    f.copy_in("uploaded", &layout_files("uploaded"));
    let reply = f
        .create(json!({"name": "X", "package": {"id": "uploaded"}}))
        .await;
    assert_problem(&reply, ErrorCode::ExtensionReadOnly);
    let reply = f
        .create(json!({"name": "X", "package": {"name": " "}}))
        .await;
    assert_problem(&reply, ErrorCode::LayoutInvalid);
    assert_eq!(reply.json()["field"], "package.name");
}
