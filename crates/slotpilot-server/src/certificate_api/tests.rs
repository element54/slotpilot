use std::fs;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, StatusCode};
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
    let routes = router(CertificateState { app: app.clone() })
        .merge(crate::result_api::router(ResultState {
            auth: auth.clone(),
            db: db.clone(),
            run_under_way: Arc::new(|| None),
            replays: Arc::new(|_| Err(crate::protocol::ErrorCode::UnknownResult)),
            ghosts: GhostCache::default(),
            extensions: app.extensions().clone(),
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
        json!([{"id": "club-frame", "name": "Club frame", "version": "1.0.0", "page": "landscape"}])
    );
    f.public("/api/certificate-designs/club-frame").await;
}

#[tokio::test]
async fn a_design_gives_every_value_and_the_addresses_of_its_files() {
    let f = fixture();
    f.copy_in("club-frame", &design_files("club-frame"));
    let body = f.public("/api/certificate-designs/club-frame").await.json();
    crate::openapi::assert_matches(
        json!({"$ref": "#/components/schemas/CertificateDesignDetail"}),
        &body,
    );
    assert_eq!(body["id"], "club-frame");
    assert_eq!(body["name"], "Club frame");
    assert_eq!(body["version"], "1.0.0");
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
    assert_eq!(fields.len(), 15);
    // Every default filled in, as the manifest's form.
    assert_eq!(
        fields[0],
        json!({
            "kind": "text", "text": "Certificate", "x": 20, "y": 18, "width": 257, "height": 24,
            "font": {"family": "Club Serif", "weight": 700, "style": "normal"},
            "size": 44, "min_size": 28, "color": "#1f2937", "align": "center",
        })
    );
    assert_eq!(
        fields[2],
        json!({"kind": "driver_photo", "x": 20, "y": 52, "width": 30, "height": 30, "fit": "cover"})
    );
    assert_eq!(fields[3]["x"], 118.5);
    assert_eq!(fields[3]["min_size"], 30);
    assert_eq!(fields[9]["size"], 14.5);
    assert_eq!(
        fields[8],
        json!({
            "kind": "values", "x": 40, "y": 122, "width": 217, "height": 22,
            "font": {"family": "Inter", "weight": 400, "style": "normal"},
            "size": 16, "min_size": 8, "color": "#000000", "align": "center",
            "layout": "row", "label_size": 9, "label_color": "#6b7280",
        })
    );
    assert_eq!(fields[13]["kind"], "image");
    assert_eq!(fields[13]["file"], "images/sponsor.png");
    assert_eq!(fields[13]["fit"], "contain");
    assert_eq!(fields[14]["line_color"], "#1f2937");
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
    let body = f.public("/api/certificate-designs/club-frame").await.json();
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
    assert_eq!(list[0]["id"], "faulty");
    assert_eq!(list[0]["problem"]["code"], "forbidden_file");
    assert!(list[0].get("page").is_none(), "{list}");

    let reply = f
        .call(
            Method::GET,
            "/api/certificate-designs/faulty",
            Login::None,
            None,
        )
        .await;
    assert_problem(&reply, ErrorCode::CertificateDesignUnusable);
    assert_eq!(reply.json()["reason"], "forbidden_file");

    for unknown in ["missing", "classic"] {
        let path = format!("/api/certificate-designs/{unknown}");
        let reply = f.call(Method::GET, &path, Login::None, None).await;
        assert_problem(&reply, ErrorCode::UnknownCertificateDesign);
    }
    // A theme is no certificate design.
    let theme = json!({
        "format": "slotpilot.extension", "api": 1, "kind": "theme",
        "id": "club", "name": "Club", "version": "1.0.0",
        "theme": {"light": {"accent": "#0ea5e9"}},
    });
    f.copy_in(
        "club",
        &[("extension.json".into(), serde_json::to_vec(&theme).unwrap())],
    );
    let reply = f
        .call(
            Method::GET,
            "/api/certificate-designs/club",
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
    assert_eq!(ids, [json!("faulty")]);
}

#[tokio::test]
async fn a_design_of_ones_own_is_chosen_with_a_login_and_only_without_a_problem() {
    let f = fixture();
    f.copy_in("club-frame", &design_files("club-frame"));
    let mut faulty = design_files("faulty");
    faulty.push(("app.js".into(), b"alert(1)".to_vec()));
    f.copy_in("faulty", &faulty);
    let admin = Login::Cookie(&f.admin);

    let reply = f.choose(Login::None, "club-frame").await;
    assert_problem(&reply, ErrorCode::Unauthorized);
    assert_eq!(f.chosen().await, "classic");

    // Race control prints certificates and chooses.
    let reply = f.choose(Login::Cookie(&f.race_control), "club-frame").await;
    assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.json());
    assert_eq!(reply.json(), json!({"design": "club-frame"}));
    assert_eq!(f.chosen().await, "club-frame");
    assert_eq!(f.kept(), CertificateChoice::Own("club-frame".into()));

    let reply = f.choose(admin, "missing").await;
    assert_problem(&reply, ErrorCode::UnknownCertificateDesign);
    let reply = f.choose(admin, "faulty").await;
    assert_problem(&reply, ErrorCode::CertificateDesignUnusable);
    assert_eq!(reply.json()["reason"], "forbidden_file");
    let reply = f.choose(admin, "Club Frame").await;
    assert_problem(&reply, ErrorCode::BadRequest);
    assert_eq!(f.chosen().await, "club-frame");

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
    let reply = f.choose(Login::Cookie(&f.admin), "club-frame").await;
    assert_eq!(reply.status, StatusCode::OK);

    // Broken by hand.
    let folder = f.app.extensions().folder().join("club-frame");
    fs::write(folder.join("app.js"), b"alert(1)").unwrap();
    assert_eq!(f.chosen().await, "classic");
    fs::remove_file(folder.join("app.js")).unwrap();
    assert_eq!(f.chosen().await, "club-frame");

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
    assert_eq!(f.kept(), CertificateChoice::Own("club-frame".into()));

    // Back again, it applies again.
    f.copy_in("club-frame", &design_files("club-frame"));
    assert_eq!(f.chosen().await, "club-frame");
}

#[tokio::test]
async fn a_restored_backup_brings_its_designs_and_its_choice() {
    let f = fixture();
    let admin = Login::Cookie(&f.admin);
    f.copy_in("club-frame", &design_files("club-frame"));
    assert_eq!(f.choose(admin, "club-frame").await.status, StatusCode::OK);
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
    assert_eq!(f.chosen().await, "club-frame");
    f.public("/api/certificate-designs/club-frame").await;

    f.app
        .restore(stage(&f.folder, without_design), SystemTime::now())
        .unwrap();
    assert_eq!(f.chosen().await, "classic");
    assert_eq!(f.kept(), CertificateChoice::Own("club-frame".into()));
    assert_eq!(f.public("/api/certificate-designs").await.json(), json!([]));
}
