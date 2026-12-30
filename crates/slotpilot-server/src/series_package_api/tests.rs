use std::sync::Mutex;

use axum::Router;
use axum::http::Method;
use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::app::tests::app_on;
use crate::openapi::assert_matches;
use crate::test_support::{self, assert_problem};

struct Fixture {
    service: Router,
    race_control: String,
    _folder: TempDir,
}

fn fixture() -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let db = slotpilot_store::Database::open_in_memory().unwrap();
    let db = Arc::new(Mutex::new(db));
    let (app, _events) = app_on(&folder, db.clone());
    let auth = Auth::shared(db);
    let admin = auth.setup("Anna", "anna-password").unwrap().token;
    auth.create_user(Some(&admin), "Rita", "rita-password", Role::RaceControl)
        .unwrap();
    let ip = [127, 0, 0, 1].into();
    let race_control = auth.login("Rita", "rita-password", ip).unwrap().token;
    let service = router(SeriesPackageState {
        auth,
        app,
        uploads: PackageUploads::new(folder.path()),
    });
    Fixture {
        service: service.split_for_parts().0,
        race_control,
        _folder: folder,
    }
}

#[tokio::test]
async fn only_race_control_takes_packages_over() {
    let f = fixture();
    for (method, path) in [
        (Method::POST, "/api/series-packages"),
        (Method::GET, "/api/series-packages/x"),
        (Method::DELETE, "/api/series-packages/x"),
        (Method::GET, "/api/series-packages/x/photos/a.jpg"),
        (Method::GET, "/api/series-packages/x/melodies/a.mp3"),
        (Method::POST, "/api/series-packages/x/preview"),
        (Method::POST, "/api/series-packages/x/import"),
    ] {
        let order = match path.rsplit('/').next() {
            Some("preview") => Some(json!({})),
            Some("import") => Some(json!({"state": "x"})),
            _ => None,
        };
        let (status, _): (_, Value) =
            test_support::call(&f.service, method.clone(), path, None, order.clone()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
        let login = Some(f.race_control.as_str());
        let (status, _) =
            test_support::call(&f.service, method.clone(), path, login, order.clone()).await;
        let expected = match path {
            "/api/series-packages" => StatusCode::BAD_REQUEST,
            _ => StatusCode::NOT_FOUND,
        };
        assert_eq!(status, expected, "{method} {path}");
    }
}

/// The least a package has.
fn package_json() -> Value {
    json!({
        "format": "slotpilot.series-package",
        "version": 1,
        "app_version": "0.4.0",
        "created_at": "2026-12-30T18:00:00Z",
        "series": {
            "uuid": "6b1f7f0e-52c1-4b43-9d9b-2f8f3b1f0a01",
            "versions": ["6b1f7f0e-52c1-4b43-9d9b-2f8f3b1f0a02"],
            "content": {
                "name": "Winter cup",
                "kind": "drivers",
                "scheme": {"points": [10, 8, 6]},
                "drop_results": 1,
                "tie_break": "places",
                "closed": false,
                "entrants": [],
                "plan": [],
            },
        },
        "days": [], "drivers": [], "cars": [], "teams": [], "results": [],
        "tracks": [], "race_profiles": [],
    })
}

fn zip_of(package: &Value) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("package.json", options).unwrap();
    zip.write_all(package.to_string().as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

impl Fixture {
    async fn upload(&self, bytes: Vec<u8>) -> test_support::Reply {
        let login = Some(self.race_control.as_str());
        let request = test_support::request(Method::POST, "/api/series-packages", login);
        test_support::send(&self.service, request.body(Body::from(bytes)).unwrap()).await
    }

    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let path = format!("/api/series-packages{path}");
        let login = Some(self.race_control.as_str());
        test_support::call(&self.service, method, &path, login, body).await
    }
}

#[tokio::test]
async fn a_package_is_uploaded_read_and_deleted() {
    let f = fixture();
    let reply = f.upload(zip_of(&package_json())).await;
    assert_eq!(reply.status, StatusCode::CREATED);
    let upload = reply.json();
    assert_matches(
        json!({"$ref": "#/components/schemas/SeriesPackageUpload"}),
        &upload,
    );
    assert_eq!(upload["content"]["series"]["name"], "Winter cup");
    assert_eq!(upload["content"]["series"]["here"], Value::Null);
    let path = format!("/{}", upload["id"].as_str().unwrap());
    let (status, again) = f.call(Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["content"], upload["content"]);
    let (status, _) = f.call(Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, gone) = f.call(Method::GET, &path, None).await;
    assert_eq!(gone, test_support::problem(ErrorCode::UnknownUpload));
}

#[tokio::test]
async fn what_is_no_package_or_of_a_newer_version_is_refused() {
    let f = fixture();
    let reply = f.upload(b"no archive".to_vec()).await;
    assert_problem(&reply, ErrorCode::InvalidSeriesPackage);
    assert_eq!(reply.json()["reason"], "bad_archive");
    let mut package = package_json();
    package["format"] = json!("slotpilot.result");
    let reply = f.upload(zip_of(&package)).await;
    assert_problem(&reply, ErrorCode::InvalidSeriesPackage);
    assert_eq!(reply.json()["reason"], "not_a_package");
    // Whatever else a newer version has.
    let newer = json!({"format": "slotpilot.series-package", "version": 2, "more": {}});
    let reply = f.upload(zip_of(&newer)).await;
    assert_problem(&reply, ErrorCode::SeriesPackageTooNew);
}
