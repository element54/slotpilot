use std::sync::Mutex;

use axum::Router;
use axum::http::Method;
use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::app::tests::app_on;
use crate::openapi::assert_matches;
use crate::test_support::{self, assert_problem, code_of};

struct Fixture {
    service: Router,
    race_control: String,
    app: App,
    folder: TempDir,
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
        app: app.clone(),
        uploads: PackageUploads::new(folder.path()),
    });
    Fixture {
        service: service.split_for_parts().0,
        race_control,
        app,
        folder,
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
    zip_with(package, &[])
}

fn zip_with(package: &Value, files: &[(String, String)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("package.json", options).unwrap();
    zip.write_all(package.to_string().as_bytes()).unwrap();
    for (name, content) in files {
        zip.start_file(name.as_str(), options).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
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

/// A package with a driver who may be two here.
fn package_of_anna() -> Value {
    let mut package = package_json();
    let anna = "6b1f7f0e-52c1-4b43-9d9b-2f8f3b1f0a03";
    package["drivers"] = json!([{
        "uuid": anna,
        "versions": ["6b1f7f0e-52c1-4b43-9d9b-2f8f3b1f0a04"],
        "content": {"first_name": "Anna", "short_name": "ANN"},
    }]);
    package["series"]["content"]["entrants"] = json!([{"driver": anna}]);
    package
}

#[tokio::test]
async fn a_package_is_tried_out_and_imported_after_a_backup() {
    let f = fixture();
    let driver = |short: &str| {
        let input = slotpilot_store::DriverInput::named("Anna", short);
        let db = f.app.roster().db();
        db.create_driver(&input).unwrap().id.0
    };
    let (first, second) = (driver("ANN"), driver("AN2"));
    let upload = f.upload(zip_of(&package_of_anna())).await.json();
    let anna = &upload["content"]["drivers"][0];
    assert_eq!(anna["open"], true);
    assert_eq!(anna["candidates"].as_array().unwrap().len(), 2);
    let uuid = anna["uuid"].as_str().unwrap();
    let path = format!("/{}", upload["id"].as_str().unwrap());
    let preview = format!("{path}/preview");
    let import = format!("{path}/import");

    let (status, answer) = f.call(Method::POST, &preview, Some(json!({}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code_of(&answer), "invalid_series_package_choice");
    assert_eq!(answer["reason"], "open");
    assert_eq!(answer["field"], uuid);

    let choices = json!({"drivers": {uuid: second}});
    let (status, shown) = f.call(Method::POST, &preview, Some(choices.clone())).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_matches(
        json!({"$ref": "#/components/schemas/SeriesPackagePreview"}),
        &shown,
    );
    assert_eq!(shown["series"]["status"], "new");
    assert_eq!(shown["drivers"][0]["id"], second);
    assert_eq!(shown["drivers"][0]["status"], "conflict", "short names");

    let order = json!({"state": "of before", "choices": choices});
    let (_, answer) = f.call(Method::POST, &import, Some(order)).await;
    assert_eq!(
        answer,
        test_support::problem(ErrorCode::SeriesPackageOutdated)
    );
    let order = json!({"state": shown["state"], "choices": choices});
    let (status, done) = f.call(Method::POST, &import, Some(order)).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_matches(
        json!({"$ref": "#/components/schemas/SeriesPackageImported"}),
        &done,
    );
    assert_eq!(done["series"]["name"], "Winter cup");
    assert_eq!(done["counts"]["series"]["new"], 1);
    let backup = done["backup"].as_str().unwrap();
    assert!(f.folder.path().join("backups").join(backup).exists());
    let db = f.app.roster().db();
    let series = &db.series_list().unwrap()[0];
    assert_eq!(series.entrants[0].driver, second);
    assert_ne!(series.entrants[0].driver, first);
}

/// Results that name it by the UUID there find it at once.
#[tokio::test]
async fn a_race_profile_of_the_same_content_is_found_by_the_uuid_there() {
    let f = fixture();
    let here = f.app.profile_dir().load().races.remove(0);
    let theirs = slotpilot_store::new_uuid();
    let mut there = here.clone();
    there.uuid = Some(theirs);
    let mut package = package_json();
    package["series"]["content"]["plan"] =
        json!([{"kind": "race", "race_profile": theirs.to_string()}]);
    package["race_profiles"] = json!([{"uuid": theirs.to_string(), "name": here.name}]);
    let file = (format!("race-profiles/{theirs}.json"), there.to_json());
    let reply = f.upload(zip_with(&package, &[file])).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.json());
    let path = format!("/{}", reply.json()["id"].as_str().unwrap());
    let theirs = theirs.to_string();
    assert_eq!(f.app.own_tracks().now().race_of(&theirs), None);

    let preview = format!("{path}/preview");
    let (_, shown) = f.call(Method::POST, &preview, Some(json!({}))).await;
    let order = json!({"state": shown["state"]});
    let import = format!("{path}/import");
    let (status, done) = f.call(Method::POST, &import, Some(order)).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    let own = f.app.own_tracks().now();
    assert_eq!(own.race_of(&theirs), Some(here.id.as_str()));
}

#[tokio::test]
async fn nothing_of_a_package_happens_while_a_run_is_under_way() {
    let f = fixture();
    let upload = f.upload(zip_of(&package_json())).await.json();
    let path = format!("/{}", upload["id"].as_str().unwrap());
    f.app
        .handle(r#"{"type":"start"}"#, Some(Role::RaceControl))
        .unwrap();
    let reply = f.upload(zip_of(&package_json())).await;
    assert_problem(&reply, ErrorCode::NotInSetup);
    for (what, body) in [("preview", json!({})), ("import", json!({"state": ""}))] {
        let path = format!("{path}/{what}");
        let (_, answer) = f.call(Method::POST, &path, Some(body)).await;
        assert_eq!(answer, test_support::problem(ErrorCode::NotInSetup));
    }
}
