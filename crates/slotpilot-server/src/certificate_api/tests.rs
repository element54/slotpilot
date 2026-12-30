use std::fs;
use std::io::Cursor;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, StatusCode, header};
use serde_json::{Value, json};
use slotpilot_store::certificates::CertificateChoice;
use slotpilot_store::{Database, Role};
use tempfile::TempDir;

use super::*;
use crate::app::tests::{app_with_db_file, backup, stage};
use crate::auth::Auth;
use crate::extension_api::ExtensionState;
use crate::result_api::{GhostCache, ResultState};
use crate::test_support::{Login, Reply, assert_problem, request, send};

const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#0ea5e9"/></svg>"##;

fn woff2() -> Vec<u8> {
    let mut bytes = b"wOF2".to_vec();
    bytes.extend_from_slice(&[0; 60]);
    bytes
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

/// The example of the format with every kind of field, as `id`.
fn manifest(id: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../schemas/examples/extension.v1.certificate.json");
    let mut manifest: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    manifest["id"] = json!(id);
    manifest
}

/// The files of a valid design `id`, the manifest first.
fn design_files(id: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        (
            "extension.json".into(),
            serde_json::to_vec_pretty(&manifest(id)).unwrap(),
        ),
        ("images/frame.svg".into(), SVG.to_vec()),
        ("images/club.svg".into(), SVG.to_vec()),
        ("images/sponsor.png".into(), png(40, 20)),
        ("images/bolt.svg".into(), SVG.to_vec()),
        ("fonts/club-serif.woff2".into(), woff2()),
    ]
}

struct Fixture {
    service: Router,
    app: App,
    db: Arc<Mutex<Database>>,
    admin: String,
    race_control: String,
    folder: TempDir,
}

/// The certificate designs, their choice and the extension packages, as
/// the service serves them, on a database file (so that a backup can be
/// restored).
fn fixture() -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let (app, db) = app_with_db_file(&folder);
    let auth = Auth::shared(db.clone());
    let admin = auth.setup("Anna", "anna-password").unwrap().token;
    auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
        .unwrap();
    let race_control = auth
        .login("Bert", "bert-password", "127.0.0.1".parse().unwrap())
        .unwrap()
        .token;
    let routes = router(CertificateState {
        auth: auth.clone(),
        app: app.clone(),
    })
    .merge(crate::result_api::router(ResultState {
        auth: auth.clone(),
        db: db.clone(),
        tracks: app.own_tracks().clone(),
        run_under_way: Arc::new(|| None),
        track_logo: Arc::new(|_, _| None),
        replays: Arc::new(|_| Err(crate::protocol::ErrorCode::UnknownResult)),
        ghosts: GhostCache::default(),
        extensions: app.extensions().clone(),
        race_catalog: Arc::new(|_| Vec::new()),
    }))
    .merge(crate::extension_api::router(ExtensionState::new(
        auth.clone(),
        app.clone(),
    )));
    let service = crate::cors::cross_origins(routes.split_for_parts().0, auth);
    Fixture {
        service,
        app,
        db,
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

    /// Puts the package `id` into the data folder by hand.
    fn copy_in(&self, id: &str, files: &[(String, Vec<u8>)]) {
        let root = self.app.extensions().folder().join(id);
        for (name, content) in files {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
    }

    async fn choose(&self, login: Login<'_>, design: &str) -> Reply {
        let body = json!({"design": design});
        self.call(Method::PUT, "/api/settings/certificates", login, Some(body))
            .await
    }

    async fn chosen(&self) -> Value {
        let body = self.public("/api/settings/certificates").await.json();
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/CertificateSettings"}),
            &body,
        );
        body["design"].clone()
    }

    fn kept(&self) -> CertificateChoice {
        self.db.lock().unwrap().certificate_choice().unwrap()
    }
}

#[tokio::test]
async fn a_file_is_refused_before_its_body_is_read() {
    let f = fixture();
    let path = "/api/certificate-designs/p/c/files/logo.png";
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
async fn the_designs_are_read_without_a_login() {
    let f = fixture();
    assert_eq!(f.public("/api/certificate-designs").await.json(), json!([]));
    f.copy_in("club-frame", &design_files("club-frame"));
    let list = f.public("/api/certificate-designs").await.json();
    crate::openapi::assert_matches(
        json!({"type": "array", "items": {"$ref": "#/components/schemas/CertificateDesignSummary"}}),
        &list,
    );
    assert_eq!(
        list,
        json!([{"id": "club-frame/certificate", "name": "Club frame", "version": "1.0.0",
                "own": false, "page": "landscape"}])
    );
    f.public("/api/certificate-designs/club-frame/certificate")
        .await;
}

#[tokio::test]
async fn a_design_gives_every_value_and_the_addresses_of_its_files() {
    let f = fixture();
    f.copy_in("club-frame", &design_files("club-frame"));
    let body = f
        .public("/api/certificate-designs/club-frame/certificate")
        .await
        .json();
    crate::openapi::assert_matches(
        json!({"$ref": "#/components/schemas/CertificateDesignDetail"}),
        &body,
    );
    assert_eq!(body["id"], "club-frame/certificate");
    assert_eq!(body["name"], "Club frame");
    assert_eq!(body["version"], "1.0.0");
    assert_eq!(body["own"], false);
    let design = &body["design"];
    assert_eq!(design["page"], "landscape");
    assert_eq!(design["paper"], "#fffdf5");
    assert_eq!(design["background"], json!({"file": "images/frame.svg"}));
    assert_eq!(design["logo"], "images/club.svg");
    assert_eq!(
        design["fonts"],
        json!([{"family": "Club Serif", "files": [
            {"file": "fonts/club-serif.woff2", "weight": "400 700", "style": "normal"}
        ]}])
    );
    let fields = design["fields"].as_array().unwrap();
    assert_eq!(fields.len(), 19);
    // Every default filled in, as the manifest's form.
    assert_eq!(
        fields[0],
        json!({
            "kind": "text", "text": "Certificate", "x": 20, "y": 18, "width": 257, "height": 24,
            "font": {"family": "Club Serif", "weight": 700, "style": "normal"},
            "size": 44, "min_size": 28, "wrap_size": 28, "color": "#1f2937", "align": "center",
            "valign": "middle", "line_height": 1.15, "letter_spacing": 0, "balance_spacing": true, "uppercase": false,
            "rotate": 0, "shadow": {"x": 0.6, "y": 0.6, "color": "#e3d3a5"},
        })
    );
    assert_eq!(
        fields[2],
        json!({
            "kind": "driver_photo", "x": 20, "y": 52, "width": 30, "height": 30, "rotate": 0,
            "fit": "cover", "align": "center", "valign": "middle",
            "box": {
                "border_color": "#1f2937", "border_width": 0.5, "border_style": "solid",
                "radius": 0, "skew": 5, "padding_x": 0, "padding_y": 0,
            },
        })
    );
    assert_eq!(fields[3]["x"], 118.5);
    assert_eq!(fields[3]["min_size"], 30);
    assert_eq!(fields[9]["size"], 14.5);
    assert_eq!(
        fields[8],
        json!({
            "kind": "values", "x": 40, "y": 122, "width": 217, "height": 22,
            "font": {"family": "Inter", "weight": 400, "style": "normal"},
            "size": 16, "min_size": 8, "wrap_size": 8, "color": "#000000", "align": "center",
            "valign": "middle", "line_height": 1.15, "letter_spacing": 0, "balance_spacing": true, "uppercase": false,
            "layout": "row", "label_size": 9, "label_color": "#6b7280",
            "label_font": {"family": "Inter", "weight": 400, "style": "normal"},
            "label_letter_spacing": 0, "label_uppercase": false, "label_gap": 0.5,
            "rule_color": "#6b7280", "rule_width": 0, "divider_width": 0, "padding": 0,
            "rotate": 0, "label_above": true,
            "cell": {
                "fill": "#ffffff", "border_color": "#c9a961", "border_width": 0.4,
                "border_style": "solid", "radius": 3, "skew": 0, "padding_x": 2, "padding_y": 1.5,
            },
            "cell_gap": 3, "icon_size": 6,
            "per_value": {"best": {
                "fill": "#fff4e0", "border_color": "#f39c12", "weight": 1.4, "icon": "images/bolt.svg",
            }},
        })
    );
    assert_eq!(fields[13]["kind"], "image");
    assert_eq!(fields[13]["file"], "images/sponsor.png");
    assert_eq!(fields[13]["fit"], "contain");
    assert_eq!(fields[14]["line_color"], "#1f2937");
    assert_eq!(fields[14]["text"], "{signature}");
    assert_eq!(
        fields[15],
        json!({
            "kind": "line", "x": 197, "y": 194, "width": 80, "height": 1, "rotate": 0,
            "color": "#c9a961", "thickness": 0.35,
        })
    );
    assert_eq!(fields[17]["id"], "crew");
    assert_eq!(fields[18]["follows"], json!({"field": "crew", "gap": 0.5}));
    assert_eq!(fields[18].get("y"), None);
    // What the design is: the manifest's form, so the store reads it back
    // as it is.
    let read = slotpilot_store::certificate_file::CertificateFile::from_value(design).unwrap();
    assert_eq!(serde_json::to_value(&read).unwrap(), *design);

    let files = body["files"].as_object().unwrap();
    let paths: Vec<&String> = files.keys().collect();
    assert_eq!(
        paths,
        [
            "fonts/club-serif.woff2",
            "images/bolt.svg",
            "images/club.svg",
            "images/frame.svg",
            "images/sponsor.png"
        ]
    );
    for (path, url) in files {
        let url = url.as_str().unwrap();
        let prefix = format!("/api/extensions/club-frame/files/{path}?v=");
        let hash = url.strip_prefix(&prefix).unwrap_or_else(|| panic!("{url}"));
        assert_eq!(hash.len(), 16, "{url}");
    }
}

#[tokio::test]
async fn the_addresses_of_the_files_serve_them() {
    let f = fixture();
    let files = design_files("club-frame");
    f.copy_in("club-frame", &files);
    let body = f
        .public("/api/certificate-designs/club-frame/certificate")
        .await
        .json();
    for (path, url) in body["files"].as_object().unwrap() {
        let reply = f.public(url.as_str().unwrap()).await;
        let (_, content) = files.iter().find(|(name, _)| name == path).unwrap();
        if path.ends_with(".svg") {
            // Sanitised on the way out.
            assert!(String::from_utf8_lossy(&reply.bytes).contains("<svg"));
        } else {
            assert_eq!(&reply.bytes[..], &content[..], "{path}");
        }
    }
}

#[tokio::test]
async fn a_design_with_a_problem_is_listed_with_it_and_not_given() {
    let f = fixture();
    let mut faulty = design_files("faulty");
    faulty.push(("app.js".into(), b"alert(1)".to_vec()));
    f.copy_in("faulty", &faulty);
    let list = f.public("/api/certificate-designs").await.json();
    crate::openapi::assert_matches(
        json!({"type": "array", "items": {"$ref": "#/components/schemas/CertificateDesignSummary"}}),
        &list,
    );
    assert_eq!(list[0]["id"], "faulty/certificate");
    assert_eq!(list[0]["problem"]["code"], "forbidden_file");
    assert!(list[0].get("page").is_none(), "{list}");

    let reply = f
        .call(
            Method::GET,
            "/api/certificate-designs/faulty/certificate",
            Login::None,
            None,
        )
        .await;
    assert_problem(&reply, ErrorCode::CertificateDesignUnusable);
    assert_eq!(reply.json()["reason"], "forbidden_file");

    for unknown in ["missing/certificate", "classic/certificate", "faulty/other"] {
        let path = format!("/api/certificate-designs/{unknown}");
        let reply = f.call(Method::GET, &path, Login::None, None).await;
        assert_problem(&reply, ErrorCode::UnknownCertificateDesign);
    }
    // A theme is no certificate design.
    let theme = json!({
        "format": "slotpilot.extension", "api": 1,
        "id": "club", "name": "Club", "version": "1.0.0",
        "themes": [{"id": "colours", "name": "Club", "light": {"accent": "#0ea5e9"}}],
    });
    f.copy_in(
        "club",
        &[("extension.json".into(), serde_json::to_vec(&theme).unwrap())],
    );
    let reply = f
        .call(
            Method::GET,
            "/api/certificate-designs/club/colours",
            Login::None,
            None,
        )
        .await;
    assert_problem(&reply, ErrorCode::UnknownCertificateDesign);
    let ids: Vec<Value> = f
        .public("/api/certificate-designs")
        .await
        .json()
        .as_array()
        .unwrap()
        .iter()
        .map(|design| design["id"].clone())
        .collect();
    assert_eq!(ids, [json!("faulty/certificate")]);
}

#[tokio::test]
async fn a_design_of_ones_own_is_chosen_with_a_login_and_only_without_a_problem() {
    let f = fixture();
    f.copy_in("club-frame", &design_files("club-frame"));
    let mut faulty = design_files("faulty");
    faulty.push(("app.js".into(), b"alert(1)".to_vec()));
    f.copy_in("faulty", &faulty);
    let admin = Login::Cookie(&f.admin);

    let id = "club-frame/certificate";
    let reply = f.choose(Login::None, id).await;
    assert_problem(&reply, ErrorCode::Unauthorized);
    assert_eq!(f.chosen().await, "classic");

    // Race control prints certificates and chooses.
    let reply = f.choose(Login::Cookie(&f.race_control), id).await;
    assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.json());
    assert_eq!(reply.json(), json!({"design": id}));
    assert_eq!(f.chosen().await, id);
    assert_eq!(f.kept(), CertificateChoice::Own(id.into()));

    let reply = f.choose(admin, "missing/certificate").await;
    assert_problem(&reply, ErrorCode::UnknownCertificateDesign);
    let reply = f.choose(admin, "faulty/certificate").await;
    assert_problem(&reply, ErrorCode::CertificateDesignUnusable);
    assert_eq!(reply.json()["reason"], "forbidden_file");
    // Neither a name nor a package's id alone names a design.
    for value in ["Club Frame", "club-frame"] {
        let reply = f.choose(admin, value).await;
        assert_problem(&reply, ErrorCode::BadRequest);
    }
    assert_eq!(f.chosen().await, id);

    // The names of the designs built in, as older clients send them.
    for name in ["classic", "motorsport", "minimal", "retro", "kids"] {
        let reply = f.choose(admin, name).await;
        assert_eq!(reply.status, StatusCode::OK, "{name}");
        assert_eq!(reply.json(), json!({"design": name}));
        assert_eq!(f.chosen().await, name);
    }
}

#[tokio::test]
async fn a_chosen_design_that_is_gone_or_broken_gives_the_classic_one_but_stays_kept() {
    let f = fixture();
    f.copy_in("club-frame", &design_files("club-frame"));
    let id = "club-frame/certificate";
    let reply = f.choose(Login::Cookie(&f.admin), id).await;
    assert_eq!(reply.status, StatusCode::OK);

    // Broken by hand.
    let folder = f.app.extensions().folder().join("club-frame");
    fs::write(folder.join("app.js"), b"alert(1)").unwrap();
    assert_eq!(f.chosen().await, "classic");
    fs::remove_file(folder.join("app.js")).unwrap();
    assert_eq!(f.chosen().await, id);

    // Deleted.
    let reply = f
        .call(
            Method::DELETE,
            "/api/extensions/club-frame",
            Login::Cookie(&f.admin),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert_eq!(f.chosen().await, "classic");
    assert_eq!(f.kept(), CertificateChoice::Own(id.into()));

    // Back again, it applies again.
    f.copy_in("club-frame", &design_files("club-frame"));
    assert_eq!(f.chosen().await, id);
}

#[tokio::test]
async fn a_restored_backup_brings_its_designs_and_its_choice() {
    let f = fixture();
    let admin = Login::Cookie(&f.admin);
    f.copy_in("club-frame", &design_files("club-frame"));
    let id = "club-frame/certificate";
    assert_eq!(f.choose(admin, id).await.status, StatusCode::OK);
    let with_design = backup(&f.app);

    // The package deleted, the choice kept: a backup without the package.
    let reply = f
        .call(Method::DELETE, "/api/extensions/club-frame", admin, None)
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    let without_design = backup(&f.app);

    f.app
        .restore(stage(&f.folder, with_design), SystemTime::now())
        .unwrap();
    assert_eq!(f.chosen().await, id);
    f.public("/api/certificate-designs/club-frame/certificate")
        .await;

    f.app
        .restore(stage(&f.folder, without_design), SystemTime::now())
        .unwrap();
    assert_eq!(f.chosen().await, "classic");
    assert_eq!(f.kept(), CertificateChoice::Own(id.into()));
    assert_eq!(f.public("/api/certificate-designs").await.json(), json!([]));
}

impl Fixture {
    async fn create(&self, body: Value) -> Reply {
        self.call(
            Method::POST,
            "/api/certificate-designs",
            Login::Cookie(&self.admin),
            Some(body),
        )
        .await
    }

    /// The design made from `body`, checked against its schema.
    async fn created(&self, body: Value) -> Value {
        let reply = self.create(body).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.json());
        detail(&reply)
    }

    async fn update(&self, id: &str, body: Value) -> Reply {
        self.call(
            Method::PUT,
            &format!("/api/certificate-designs/{id}"),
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

    /// Whether the package of the design `id` (or the package `id`) has
    /// the file `path`.
    fn has_file(&self, id: &str, path: &str) -> bool {
        let package = id.split('/').next().unwrap();
        self.app
            .extensions()
            .folder()
            .join(package)
            .join(path)
            .exists()
    }
}

/// The design `reply` gives, checked against its schema.
fn detail(reply: &Reply) -> Value {
    assert!(reply.status.is_success(), "{}", reply.json());
    let body = reply.json();
    crate::openapi::assert_matches(
        json!({"$ref": "#/components/schemas/CertificateDesignDetail"}),
        &body,
    );
    body
}

/// The hash of the address of the file `path` in the design `body`.
fn hash_of<'a>(body: &'a Value, path: &str) -> &'a str {
    let url = body["files"][path]
        .as_str()
        .unwrap_or_else(|| panic!("{path} in {body}"));
    url.split("?v=").nth(1).unwrap()
}

#[tokio::test]
async fn only_administrators_on_the_same_site_make_and_change_designs() {
    let f = fixture();
    f.copy_in("club-frame", &design_files("club-frame"));
    let design = f
        .public("/api/certificate-designs/club-frame/certificate")
        .await
        .json();
    let file = "/api/certificate-designs/club-frame/certificate/files/images/extra.svg";
    for login in [Login::None, Login::Cookie(&f.race_control)] {
        let expected = if matches!(login, Login::None) {
            ErrorCode::Unauthorized
        } else {
            ErrorCode::Forbidden
        };
        let reply = f
            .call(
                Method::POST,
                "/api/certificate-designs",
                login,
                Some(json!({"name": "Mine"})),
            )
            .await;
        assert_problem(&reply, expected);
        let reply = f
            .call(
                Method::PUT,
                "/api/certificate-designs/club-frame/certificate",
                login,
                Some(json!({"name": "Mine", "design": design["design"]})),
            )
            .await;
        assert_problem(&reply, expected);
        let reply = f.put_file(file, login, SVG.to_vec()).await;
        assert_problem(&reply, expected);
        let reply = f
            .call(
                Method::DELETE,
                "/api/certificate-designs/club-frame/certificate/files/images/frame.svg",
                login,
                None,
            )
            .await;
        assert_problem(&reply, expected);
    }
    // Not from a page of another site, with the cookie.
    let sent = request(
        Method::POST,
        "/api/certificate-designs",
        Login::Cookie(&f.admin),
    )
    .header(header::ORIGIN, "http://evil.example")
    .header("content-type", "application/json")
    .body(Body::from(json!({"name": "Mine"}).to_string()))
    .unwrap();
    assert_problem(&send(&f.service, sent).await, ErrorCode::Forbidden);
    let sent = request(Method::PUT, file, Login::Cookie(&f.admin))
        .header(header::ORIGIN, "http://evil.example")
        .body(Body::from(SVG.to_vec()))
        .unwrap();
    assert_problem(&send(&f.service, sent).await, ErrorCode::Forbidden);

    // Nothing changed.
    let ids: Vec<Value> = f
        .public("/api/certificate-designs")
        .await
        .json()
        .as_array()
        .unwrap()
        .iter()
        .map(|design| design["id"].clone())
        .collect();
    assert_eq!(ids, [json!("club-frame/certificate")]);
    assert_eq!(
        f.public("/api/certificate-designs/club-frame/certificate")
            .await
            .json(),
        design
    );
    assert!(!f.has_file("club-frame", "images/extra.svg"));
}

#[tokio::test]
async fn a_new_design_has_the_starter_layout_and_a_copy_has_the_files() {
    let f = fixture();
    let made = f.created(json!({"name": "Club frame"})).await;
    assert_eq!(made["id"], "club-frame/club-frame");
    assert_eq!(made["name"], "Club frame");
    assert_eq!(made["version"], "1.0.0");
    assert_eq!(made["own"], true);
    let mut starter =
        serde_json::to_value(slotpilot_store::certificate_file::starter_design()).unwrap();
    // The answer lists the fonts also when there are none.
    starter["fonts"] = json!([]);
    assert_eq!(made["design"], starter);
    assert_eq!(made["design"]["page"], "portrait");
    assert_eq!(made["files"], json!({}));
    assert_eq!(
        f.public("/api/certificate-designs/club-frame/club-frame")
            .await
            .json(),
        made
    );

    // Ids told apart; the names of the designs built in are free, as a
    // design's id has its package in front.
    assert_eq!(
        f.created(json!({"name": "Club frame"})).await["id"],
        "club-frame-2/club-frame"
    );
    assert_eq!(
        f.created(json!({"name": "Classic"})).await["id"],
        "classic/classic"
    );

    // A copy, with its design and files, also of an uploaded package.
    f.copy_in("gala", &design_files("gala"));
    let original = f
        .public("/api/certificate-designs/gala/certificate")
        .await
        .json();
    let copy = f
        .created(json!({"name": "Gala copy", "copy_of": "gala/certificate"}))
        .await;
    assert_eq!(copy["id"], "gala-copy/gala-copy");
    assert_eq!(copy["name"], "Gala copy");
    assert_eq!(copy["design"], original["design"]);
    let paths = |body: &Value| -> Vec<String> {
        body["files"].as_object().unwrap().keys().cloned().collect()
    };
    assert_eq!(paths(&copy), paths(&original));
    for path in paths(&copy) {
        let theirs = f.public(original["files"][&path].as_str().unwrap()).await;
        let ours = f.public(copy["files"][&path].as_str().unwrap()).await;
        assert_eq!(ours.bytes, theirs.bytes, "{path}");
        assert!(
            copy["files"][&path]
                .as_str()
                .unwrap()
                .starts_with("/api/extensions/gala-copy/files/"),
        );
    }

    // Nothing to copy: unknown, a built-in design, a theme; or a problem.
    for unknown in ["missing/certificate", "classic", "gala"] {
        let reply = f.create(json!({"name": "Copy", "copy_of": unknown})).await;
        assert_problem(&reply, ErrorCode::UnknownCertificateDesign);
    }
    let mut faulty = design_files("faulty");
    faulty.push(("app.js".into(), b"alert(1)".to_vec()));
    f.copy_in("faulty", &faulty);
    let reply = f
        .create(json!({"name": "Copy", "copy_of": "faulty/certificate"}))
        .await;
    assert_problem(&reply, ErrorCode::CertificateDesignUnusable);
    assert_eq!(reply.json()["reason"], "forbidden_file");

    // A name that is blank or too long; not the expected JSON.
    for name in ["", "  ", &"x".repeat(61)] {
        let reply = f.create(json!({"name": name})).await;
        assert_problem(&reply, ErrorCode::CertificateDesignInvalid);
        assert_eq!(reply.json()["field"], "name");
        assert_eq!(reply.json()["reason"], "bad_value");
    }
    let reply = f.create(json!({"title": "x"})).await;
    assert_problem(&reply, ErrorCode::BadRequest);
}

#[tokio::test]
async fn a_design_is_changed_whole_and_refused_with_its_field() {
    let f = fixture();
    let id = f.created(json!({"name": "Club"})).await["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // The design read, sent back changed: what else it has is ignored.
    let mut body = f
        .public(&format!("/api/certificate-designs/{id}"))
        .await
        .json();
    body["name"] = json!("Club certificate");
    body["design"]["page"] = json!("landscape");
    body["design"]["paper"] = json!("#fffdf5");
    body["design"]["fields"] = json!([
        {"kind": "name", "x": 30, "y": 80.5, "width": 237, "height": 20, "size": 36},
        {"kind": "logo", "x": 20, "y": 160, "width": 40, "height": 30},
    ]);
    let reply = f.update(&id, body).await;
    let changed = detail(&reply);
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(changed["id"], id.as_str());
    assert_eq!(changed["name"], "Club certificate");
    assert_eq!(changed["version"], "1.0.0");
    assert_eq!(changed["design"]["page"], "landscape");
    assert_eq!(changed["design"]["paper"], "#fffdf5");
    let fields = changed["design"]["fields"].as_array().unwrap();
    assert_eq!(fields.len(), 2);
    // With every default filled in.
    assert_eq!(fields[0]["y"], 80.5);
    assert_eq!(fields[0]["min_size"], 18);
    assert_eq!(fields[0]["align"], "center");
    assert_eq!(fields[1]["fit"], "contain");
    assert_eq!(
        f.public(&format!("/api/certificate-designs/{id}"))
            .await
            .json(),
        changed
    );

    // Refused, each with its reason and its field in the body.
    let design = changed["design"].clone();
    let with = |path: &[&str], value: Value| {
        let mut design = design.clone();
        let mut at = &mut design;
        for key in path {
            at = match key.parse::<usize>() {
                Ok(index) => &mut at[index],
                Err(_) => &mut at[*key],
            };
        }
        *at = value;
        design
    };
    for (design, reason, field) in [
        (
            with(&["fields", "1", "x"], json!(-1)),
            "bad_value",
            "design.fields[1].x",
        ),
        (
            with(&["paper"], json!("white")),
            "bad_color",
            "design.paper",
        ),
        (with(&["page"], json!("a5")), "bad_value", "design.page"),
        (
            with(&["fields", "0", "font", "family"], json!("Club Serif")),
            "unknown_family",
            "design.fields[0].font.family",
        ),
        (
            with(&["fields", "1", "shadow"], json!(true)),
            "unknown_value",
            "design.fields[1].shadow",
        ),
        (
            with(&["background"], json!({"file": "images/frame.svg"})),
            "missing_file",
            "design.background.file",
        ),
        (json!([]), "bad_manifest", "design"),
    ] {
        let reply = f
            .update(&id, json!({"name": "Club", "design": design}))
            .await;
        assert_problem(&reply, ErrorCode::CertificateDesignInvalid);
        let problem = reply.json();
        assert_eq!(
            (problem["reason"].as_str(), problem["field"].as_str()),
            (Some(reason), Some(field)),
            "{problem}"
        );
    }
    let reply = f
        .update(&id, json!({"name": " ", "design": design.clone()}))
        .await;
    assert_problem(&reply, ErrorCode::CertificateDesignInvalid);
    assert_eq!(reply.json()["field"], "name");
    let reply = f.update(&id, json!({"name": "Club"})).await;
    assert_problem(&reply, ErrorCode::BadRequest);
    assert_eq!(
        f.public(&format!("/api/certificate-designs/{id}"))
            .await
            .json(),
        changed
    );

    // No design with that id.
    for unknown in ["missing/certificate", "classic/certificate"] {
        let reply = f
            .update(unknown, json!({"name": "Club", "design": design.clone()}))
            .await;
        assert_problem(&reply, ErrorCode::UnknownCertificateDesign);
    }
}

#[tokio::test]
async fn files_are_put_and_taken_out_by_their_path() {
    let f = fixture();
    let id = f.created(json!({"name": "Club"})).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let admin = Login::Cookie(&f.admin);
    let file = |path: &str| format!("/api/certificate-designs/{id}/files/{path}");

    // Put first: there, not yet named.
    let reply = f
        .put_file(&file("images/frame.svg"), admin, SVG.to_vec())
        .await;
    assert_eq!(detail(&reply)["files"], json!({}));
    assert!(f.has_file(&id, "images/frame.svg"));
    let reply = f
        .put_file(&file("fonts/club-serif.woff2"), admin, woff2())
        .await;
    detail(&reply);

    // Then named by the design: the answer has their addresses.
    let mut body = f
        .public(&format!("/api/certificate-designs/{id}"))
        .await
        .json();
    body["design"]["background"] = json!({"file": "images/frame.svg"});
    body["design"]["fonts"] = json!([
        {"family": "Club Serif", "files": [{"file": "fonts/club-serif.woff2", "weight": 700}]}
    ]);
    let named = detail(&f.update(&id, body.clone()).await);
    assert_eq!(named["design"]["fonts"][0]["files"][0]["weight"], "700");
    let first = hash_of(&named, "images/frame.svg").to_owned();
    hash_of(&named, "fonts/club-serif.woff2");

    // Replaced: a new address, the new content.
    let other = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle r="4" fill="#f00"/></svg>"##;
    let replaced = detail(
        &f.put_file(&file("images/frame.svg"), admin, other.to_vec())
            .await,
    );
    assert_ne!(hash_of(&replaced, "images/frame.svg"), first);
    let served = f
        .public(replaced["files"]["images/frame.svg"].as_str().unwrap())
        .await;
    assert!(String::from_utf8_lossy(&served.bytes).contains("<circle"));

    // Refused: content that does not fit, a path against the rules, too
    // large.
    for (path, bytes, reason) in [
        ("images/a.svg", png(2, 2), "type_mismatch"),
        ("images/a.png", b"just text".to_vec(), "type_mismatch"),
        ("fonts/a.woff2", png(2, 2), "type_mismatch"),
        ("app.js", b"alert(1)".to_vec(), "forbidden_file"),
        ("LICENSE.txt", b"MIT".to_vec(), "forbidden_file"),
        ("images/.a.png", png(2, 2), "bad_path"),
        ("images/a.png", png(9000, 2), "image_too_large"),
    ] {
        let reply = f.put_file(&file(path), admin, bytes).await;
        assert_problem(&reply, ErrorCode::CertificateDesignInvalid);
        let problem = reply.json();
        assert_eq!(problem["reason"], reason, "{path}: {problem}");
        assert_eq!(problem["file"], path, "{path}: {problem}");
    }
    let mut large = png(2, 2);
    large.resize(10 * 1024 * 1024 + 1, 0);
    let reply = f.put_file(&file("images/large.png"), admin, large).await;
    assert_problem(&reply, ErrorCode::TooLarge);
    let mut large = woff2();
    large.resize(5 * 1024 * 1024 + 1, 0);
    let reply = f.put_file(&file("fonts/large.woff2"), admin, large).await;
    assert_problem(&reply, ErrorCode::TooLarge);
    for unknown in ["missing/certificate", "classic/certificate"] {
        let path = format!("/api/certificate-designs/{unknown}/files/images/a.svg");
        let reply = f.put_file(&path, admin, SVG.to_vec()).await;
        assert_problem(&reply, ErrorCode::UnknownCertificateDesign);
        let reply = f.delete_file(&path).await;
        assert_problem(&reply, ErrorCode::UnknownCertificateDesign);
    }

    // Taken out: not while named; one no longer named goes with the change.
    let reply = f.delete_file(&file("images/frame.svg")).await;
    assert_problem(&reply, ErrorCode::CertificateDesignInvalid);
    let problem = reply.json();
    assert_eq!(problem["reason"], "missing_file");
    assert_eq!(problem["field"], "design.background.file");
    assert_eq!(problem["file"], "images/frame.svg");
    assert!(f.has_file(&id, "images/frame.svg"));
    body["design"].as_object_mut().unwrap().remove("background");
    let unnamed = detail(&f.update(&id, body).await);
    assert!(unnamed["files"].get("images/frame.svg").is_none());
    assert!(!f.has_file(&id, "images/frame.svg"));

    // One put and never named; one not there.
    detail(
        &f.put_file(&file("images/sponsor.png"), admin, png(4, 2))
            .await,
    );
    assert!(f.has_file(&id, "images/sponsor.png"));
    let reply = f.delete_file(&file("images/sponsor.png")).await;
    assert_eq!(detail(&reply), unnamed);
    assert!(!f.has_file(&id, "images/sponsor.png"));
    let reply = f.delete_file(&file("images/sponsor.png")).await;
    assert_eq!(detail(&reply), unnamed);
}

#[tokio::test]
async fn an_export_has_the_changes() {
    let f = fixture();
    let id = f.created(json!({"name": "Club"})).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let admin = Login::Cookie(&f.admin);
    let reply = f
        .put_file(
            &format!("/api/certificate-designs/{id}/files/images/sponsor.png"),
            admin,
            png(6, 6),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK);
    let mut body = f
        .public(&format!("/api/certificate-designs/{id}"))
        .await
        .json();
    body["name"] = json!("Club certificate");
    body["design"]["fields"] = json!([
        {"kind": "image", "file": "images/sponsor.png", "x": 10, "y": 10, "width": 50, "height": 25},
    ]);
    assert_eq!(f.update(&id, body).await.status, StatusCode::OK);

    let reply = f
        .call(
            Method::GET,
            &format!(
                "/api/extensions/{}/export.zip",
                id.split('/').next().unwrap()
            ),
            admin,
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK);
    let mut zip = zip::ZipArchive::new(Cursor::new(reply.bytes.to_vec())).unwrap();
    let folder = id.split('/').next().unwrap();
    let manifest: Value =
        serde_json::from_reader(zip.by_name(&format!("{folder}/extension.json")).unwrap()).unwrap();
    // The package keeps its name.
    assert_eq!(manifest["name"], "Club");
    assert_eq!(manifest["certificates"][0]["name"], "Club certificate");
    assert_eq!(
        manifest["certificates"][0]["fields"][0]["file"],
        "images/sponsor.png"
    );
    let mut image = Vec::new();
    std::io::Read::read_to_end(
        &mut zip
            .by_name(&format!("{folder}/images/sponsor.png"))
            .unwrap(),
        &mut image,
    )
    .unwrap();
    assert_eq!(image, png(6, 6));
}

#[tokio::test]
async fn a_design_of_an_uploaded_package_is_copied_not_changed() {
    let f = fixture();
    let admin = Login::Cookie(&f.admin);
    let sent = request(Method::POST, "/api/extensions", admin)
        .header("content-type", "application/zip")
        .body(Body::from(crate::extension_api::tests::zip_of(
            &design_files("club-frame"),
        )))
        .unwrap();
    assert_eq!(send(&f.service, sent).await.status, StatusCode::CREATED);
    let id = "club-frame/certificate";
    let read = f
        .public(&format!("/api/certificate-designs/{id}"))
        .await
        .json();
    assert_eq!(read["own"], false);
    let reply = f.update(id, read.clone()).await;
    assert_problem(&reply, ErrorCode::ExtensionReadOnly);
    let file = format!("/api/certificate-designs/{id}/files/images/extra.svg");
    assert_problem(
        &f.put_file(&file, admin, SVG.to_vec()).await,
        ErrorCode::ExtensionReadOnly,
    );
    let file = format!("/api/certificate-designs/{id}/files/images/frame.svg");
    assert_problem(&f.delete_file(&file).await, ErrorCode::ExtensionReadOnly);
    assert!(f.has_file(id, "images/frame.svg"));
    let copy = f.created(json!({"name": "Mine", "copy_of": id})).await;
    assert_eq!(copy["own"], true);
    detail(&f.update("mine/mine", read).await);
}
