use std::io::Cursor;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::http::Method;
use serde_json::{Value, json};
use slotpilot_import::{Limits, fake};
use slotpilot_store::{Database, db};
use tempfile::TempDir;

use super::*;
use crate::app::tests::app_on;
use crate::openapi::assert_matches;
use crate::test_support::{self, code_of};

struct Fixture {
    service: Router,
    app: App,
    db: Arc<Mutex<Database>>,
    admin: String,
    race_control: String,
    folder: TempDir,
}

fn fixture_with(limits: Limits, kept_for: Duration) -> Fixture {
    let folder = tempfile::tempdir().unwrap();
    let db = Database::open(&folder.path().join(db::FILE_NAME)).unwrap();
    let db = Arc::new(Mutex::new(db));
    let (app, _events) = app_on(&folder, db.clone());
    let auth = Auth::shared(db.clone());
    let admin = auth.setup("Anna", "anna-password").unwrap().token;
    auth.create_user(Some(&admin), "Rita", "rita-password", Role::RaceControl)
        .unwrap();
    let race_control = auth
        .login("Rita", "rita-password", [127, 0, 0, 1].into())
        .unwrap()
        .token;
    let service = router(DataImportState {
        auth,
        app: app.clone(),
        uploads: ImportUploads::with(folder.path(), limits, kept_for),
    });
    Fixture {
        service: service.split_for_parts().0,
        app,
        db,
        admin,
        race_control,
        folder,
    }
}

fn fixture() -> Fixture {
    fixture_with(Limits::default(), crate::uploads::KEPT_FOR)
}

const NEW: &str = "cxp-sqlite";
const OLD: &str = "cxp-paradox";

fn everything() -> Value {
    json!({"kinds": ["names", "cars", "tracks", "templates", "points_tables", "races", "laps"]})
}

impl Fixture {
    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let path = format!("/api/data-imports{path}");
        test_support::call(
            &self.service,
            method,
            &path,
            Some(self.admin.as_str()),
            body,
        )
        .await
    }

    async fn ok(&self, method: Method, path: &str, body: Option<Value>) -> Value {
        let (status, answer) = self.call(method, path, body).await;
        assert!(status.is_success(), "{path}: {status} {answer}");
        answer
    }

    async fn upload(&self) -> String {
        let upload = self.ok(Method::POST, "/uploads", None).await;
        upload["id"].as_str().unwrap().to_owned()
    }

    async fn send(&self, id: &str, name: &str, bytes: Vec<u8>) -> (StatusCode, Value) {
        let path = format!("/api/data-imports/uploads/{id}/files?name={name}");
        let request = test_support::request(Method::POST, &path, Some(self.admin.as_str()));
        let request = request.body(Body::from(bytes)).unwrap();
        let reply = test_support::send(&self.service, request).await;
        (reply.status, reply.json())
    }

    async fn upload_of(&self, files: Vec<(String, Vec<u8>)>) -> String {
        let id = self.upload().await;
        for (name, bytes) in files {
            let (status, answer) = self.send(&id, &name, bytes).await;
            assert_eq!(status, StatusCode::OK, "{name}: {answer}");
        }
        id
    }

    async fn import(&self, id: &str, format: &str) -> Value {
        let order = json!({"format": format, "choice": everything()});
        let path = format!("/uploads/{id}/import");
        self.ok(Method::POST, &path, Some(order)).await
    }

    fn names_in(&self, folder: &str) -> Vec<String> {
        let entries = std::fs::read_dir(self.folder.path().join(folder));
        let names = entries.into_iter().flatten().map(|entry| {
            let name = entry.unwrap().file_name();
            name.into_string().unwrap()
        });
        names.collect()
    }
}

fn zip_of(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in files {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(name.as_str(), options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[tokio::test]
async fn only_administrators_import() {
    let f = fixture();
    for (method, path) in [
        (Method::GET, "/api/data-imports"),
        (Method::GET, "/api/data-imports/formats"),
        (Method::POST, "/api/data-imports/uploads"),
        (Method::GET, "/api/data-imports/1/undo"),
        (Method::POST, "/api/data-imports/1/undo"),
    ] {
        for (login, expected) in [
            (None, StatusCode::UNAUTHORIZED),
            (Some(f.race_control.as_str()), StatusCode::FORBIDDEN),
        ] {
            let (status, _) =
                test_support::call(&f.service, method.clone(), path, login, None).await;
            assert_eq!(status, expected, "{method} {path}");
        }
    }
}

#[tokio::test]
async fn a_source_is_uploaded_looked_at_imported_and_taken_back() {
    let f = fixture();
    let schema = |name: &str| json!({"$ref": format!("#/components/schemas/{name}")});
    let list = |name: &str| json!({"type": "array", "items": schema(name)});
    let formats = f.ok(Method::GET, "/formats", None).await;
    assert_matches(list("ImportFormat"), &formats);

    let id = f.upload_of(fake::sqlite_files()).await;
    let path = format!("/uploads/{id}");
    let upload = f.ok(Method::GET, &path, None).await;
    assert_matches(schema("ImportUpload"), &upload);
    assert_eq!(upload["fits"], json!([{"format": NEW, "missing": []}]));

    let content = f
        .ok(Method::GET, &format!("{path}/formats/{NEW}"), None)
        .await;
    assert_matches(schema("ImportContent"), &content);
    let of = |name: &str| {
        let names = content["names"].as_array().unwrap();
        names
            .iter()
            .find(|own| own["name"] == name)
            .unwrap()
            .clone()
    };
    assert_eq!(of("Team Blitz")["proposal"], json!({"as": "team"}));
    assert_eq!(of("Training 1")["proposal"], json!({"as": "leave_out"}));
    assert_eq!(content["tracks"][0]["proposal"], json!({"as": "new"}));

    let mut choice = everything();
    let order = |choice: &Value| Some(json!({"format": NEW, "choice": choice}));
    let tried = f
        .ok(Method::POST, &format!("{path}/preview"), order(&choice))
        .await;
    assert_matches(schema("DataImportPreview"), &tried);
    let races = tried["races"].as_array().unwrap();
    assert!(races.iter().all(|race| race["status"] == "new"));
    // One taken out stays in the list, but not in the numbers.
    choice["without"] = json!([races[0]["key"]]);
    let fewer = f
        .ok(Method::POST, &format!("{path}/preview"), order(&choice))
        .await;
    assert_eq!(fewer["races"].as_array().unwrap().len(), races.len());
    assert_eq!(fewer["report"]["kinds"]["races"]["new"], races.len() - 1);
    assert!(f.db.lock().unwrap().results().unwrap().is_empty());

    let done = f.import(&id, NEW).await;
    assert_matches(schema("ImportDone"), &done);
    assert_eq!(done["report"], tried["report"]);
    let number = done["import"].as_i64().unwrap();
    let results = f.db.lock().unwrap().results().unwrap();
    assert!(!results.is_empty());
    assert!(
        results
            .iter()
            .all(|saved| saved.past.map(|past| past.import) == Some(number))
    );
    let progress = f.ok(Method::GET, "/progress", None).await;
    assert_eq!(progress, json!({"running": false, "done": 0, "total": 0}));

    let imports = f.ok(Method::GET, "", None).await;
    assert_matches(list("DataImport"), &imports);
    assert_eq!(imports[0]["made_by"], "Anna");
    let backup = imports[0]["backup"].as_str().unwrap().to_owned();
    assert!(f.names_in("backups").contains(&backup), "{backup}");

    let undo = format!("/{number}/undo");
    let tried = f.ok(Method::GET, &undo, None).await;
    assert_matches(schema("ImportReport"), &tried);
    assert!(!f.db.lock().unwrap().results().unwrap().is_empty());
    assert_eq!(f.ok(Method::POST, &undo, None).await, tried);
    assert!(f.db.lock().unwrap().results().unwrap().is_empty());
    let (status, answer) = f.call(Method::POST, &undo, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(code_of(&answer), "unknown_import");
}

#[tokio::test]
async fn new_tracks_and_race_profiles_can_be_chosen_at_once() {
    let f = fixture();
    let id = f.upload_of(fake::sqlite_files()).await;
    f.import(&id, NEW).await;
    let tracks = f.app.profile_dir().load().tracks;
    let made = tracks
        .iter()
        .find(|track| track.name == "Höhenring")
        .unwrap();
    let select = json!({"type": "select_track", "id": made.id}).to_string();
    f.app.handle(&select, Some(Role::RaceControl)).unwrap();
}

/// Teams come without drivers, and a name left out is nobody: everything
/// that shows results has to do without them.
#[tokio::test]
async fn results_without_known_drivers_are_shown_and_exported() {
    let f = fixture();
    let id = f.upload_of(fake::sqlite_files()).await;
    let content = f
        .ok(Method::GET, &format!("/uploads/{id}/formats/{NEW}"), None)
        .await;
    let names = content["names"].as_array().unwrap().iter();
    let targets: serde_json::Map<String, Value> = names
        .map(|name| {
            let target = if name["name"] == "Jürgen Öhm" {
                "team"
            } else {
                "leave_out"
            };
            let key = name["key"].as_str().unwrap().to_owned();
            (key, json!({"as": target}))
        })
        .collect();
    let mut choice = everything();
    choice["names"] = Value::Object(targets);
    let order = json!({"format": NEW, "choice": choice});
    f.ok(Method::POST, &format!("/uploads/{id}/import"), Some(order))
        .await;
    let results = crate::result_api::router(crate::result_api::ResultState {
        auth: Auth::shared(f.db.clone()),
        db: f.db.clone(),
        tracks: f.app.own_tracks().clone(),
        run_under_way: Arc::new(|| None),
        track_logo: {
            let app = f.app.clone();
            Arc::new(move |own, foreign| app.track_logo(own, foreign))
        },
        replays: {
            let app = f.app.clone();
            Arc::new(move |id| app.replay_of(id))
        },
        ghosts: Default::default(),
        extensions: f.app.extensions().clone(),
        race_catalog: Arc::new(|_| Vec::new()),
    });
    let results = results.split_for_parts().0;
    let get = async |path: String| {
        let request = test_support::request(Method::GET, &path, Some(f.admin.as_str()));
        let reply = test_support::send(&results, request.body(Body::empty()).unwrap()).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}");
        reply
    };
    let list = get("/api/results".to_owned()).await.json();
    let list = list.as_array().unwrap();
    assert!(list.iter().all(|result| result["winner"].is_null()));
    assert!(
        list.iter()
            .any(|result| result["winner_team"] == "Jürgen Öhm")
    );
    for result in list {
        let id = &result["id"];
        for path in [
            "",
            "/export.csv",
            "/export.json",
            "/events.csv",
            "/timing.csv",
            "/replay?at_ms=0",
            "/replay?at_ms=4000",
            "/replay?at_ms=99999999",
        ] {
            get(format!("/api/results/{id}{path}")).await;
        }
    }
}

#[tokio::test]
async fn an_archive_with_both_formats_is_two_imports() {
    let f = fixture();
    let id = f.upload().await;
    let both = [fake::sqlite_files(), fake::paradox_files()].concat();
    let (status, upload) = f.send(&id, "Export.ZIP", zip_of(&both)).await;
    assert_eq!(status, StatusCode::OK, "{upload}");
    let fits: Vec<_> = (upload["fits"].as_array().unwrap().iter())
        .map(|fit| fit["format"].as_str().unwrap())
        .collect();
    assert_eq!(fits, [NEW, OLD]);
    f.import(&id, NEW).await;
    let again = f.import(&id, OLD).await;
    let races = &again["report"]["kinds"]["races"];
    assert_eq!((&races["new"], &races["completed"]), (&json!(0), &json!(0)));
}

#[tokio::test]
async fn nothing_is_read_or_imported_while_a_run_is_under_way() {
    let f = fixture();
    let id = f.upload_of(fake::sqlite_files()).await;
    f.app
        .handle(r#"{"type":"start"}"#, Some(Role::RaceControl))
        .unwrap();
    let order = json!({"format": NEW, "choice": everything()});
    for (method, path, body) in [
        (Method::POST, "/uploads".to_owned(), None),
        (Method::GET, format!("/uploads/{id}/formats/{NEW}"), None),
        (
            Method::POST,
            format!("/uploads/{id}/preview"),
            Some(order.clone()),
        ),
        (Method::POST, format!("/uploads/{id}/import"), Some(order)),
        (Method::POST, "/1/undo".to_owned(), None),
    ] {
        let (status, answer) = f.call(method, &path, body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{path}");
        assert_eq!(code_of(&answer), "not_in_setup", "{path}");
    }
}

#[tokio::test]
async fn problems_say_what_is_wrong() {
    let f = fixture();
    let id = f.upload_of(fake::sqlite_files()).await;
    let order = |format: &str, choice: Value| Some(json!({"format": format, "choice": choice}));
    let preview = format!("/uploads/{id}/preview");
    let choice = json!({"kinds": ["races"], "from": "yesterday"});
    for (path, body, code, reason) in [
        (
            &preview,
            order(NEW, choice),
            "invalid_import_choice",
            Some("no_day"),
        ),
        (
            &preview,
            order(OLD, everything()),
            "invalid_import_source",
            Some("files_missing"),
        ),
        (
            &preview,
            order("other", everything()),
            "unknown_import_format",
            None,
        ),
        (&preview, Some(json!({"format": NEW})), "bad_request", None),
        (
            &"/uploads/0/preview".to_owned(),
            order(NEW, everything()),
            "unknown_upload",
            None,
        ),
    ] {
        let (_, answer) = f.call(Method::POST, path, body).await;
        assert_eq!(code_of(&answer), code);
        assert_eq!(
            answer.get("reason").and_then(Value::as_str),
            reason,
            "{code}"
        );
    }
    let (status, answer) = f.send(&id, "broken.zip", b"no archive".to_vec()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(answer["reason"], "bad_archive");
    let broken = f
        .upload_of(vec![("cpv2statistik".to_owned(), b"no database".to_vec())])
        .await;
    let path = format!("/uploads/{broken}/formats/{NEW}");
    let (_, answer) = f.call(Method::GET, &path, None).await;
    assert_eq!(code_of(&answer), "invalid_import_source");
}

#[tokio::test]
async fn uploads_are_bounded_and_go_away() {
    let limits = Limits {
        file_bytes: 1_000,
        total_bytes: 2_000,
        ..Limits::default()
    };
    let f = fixture_with(limits, crate::uploads::KEPT_FOR);
    let id = f.upload().await;
    for (name, bytes) in [("cpv2stamm", 1_001), ("all.zip", 2_001)] {
        let (status, answer) = f.send(&id, name, vec![0; bytes]).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(code_of(&answer), "import_too_large");
    }
    let path = format!("/uploads/{id}");
    assert_eq!(f.names_in("import-uploads").len(), 1);
    let (status, _) = f.call(Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(f.names_in("import-uploads").is_empty());
    let (status, _) = f.call(Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // The oldest goes for a fifth.
    let first = f.upload().await;
    for _ in 0..4 {
        f.upload().await;
    }
    assert_eq!(f.names_in("import-uploads").len(), 4);
    let (status, _) = f
        .call(Method::GET, &format!("/uploads/{first}"), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // What an earlier start left goes at the next.
    ImportUploads::new(f.folder.path());
    assert!(f.names_in("import-uploads").is_empty());
}

#[tokio::test]
async fn an_upload_not_used_goes_by_itself() {
    let f = fixture_with(Limits::default(), Duration::ZERO);
    let id = f.upload().await;
    let (status, answer) = f.call(Method::GET, &format!("/uploads/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(code_of(&answer), "unknown_upload");
    assert!(f.names_in("import-uploads").is_empty());
}

#[tokio::test]
async fn without_a_backup_nothing_is_imported() {
    let f = fixture();
    let id = f.upload_of(fake::sqlite_files()).await;
    // A file where the folder should be.
    std::fs::write(f.folder.path().join("backups"), "").unwrap();
    let order = json!({"format": NEW, "choice": everything()});
    let path = format!("/uploads/{id}/import");
    let (status, answer) = f.call(Method::POST, &path, Some(order)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(code_of(&answer), "backup_failed");
    assert!(f.db.lock().unwrap().results().unwrap().is_empty());
    // And a race can start again.
    f.app
        .handle(r#"{"type":"start"}"#, Some(Role::RaceControl))
        .unwrap();
}

#[tokio::test]
async fn a_damaged_earlier_import_stops_all_but_its_own_undo() {
    let f = fixture();
    let id = f.upload_of(fake::sqlite_files()).await;
    let first = f.import(&id, NEW).await["import"].clone();
    let second = f.import(&id, NEW).await["import"].clone();
    let tables = rusqlite::Connection::open(f.folder.path().join(db::FILE_NAME)).unwrap();
    let damage = "UPDATE import_records SET content = '{}' WHERE kind = 'result' AND import = ?1";
    assert!(tables.execute(damage, [first.as_i64()]).unwrap() > 0);
    let results = || f.db.lock().unwrap().results().unwrap();
    let before = results();
    let order = json!({"format": NEW, "choice": everything()});
    for (method, path, body) in [
        (
            Method::POST,
            format!("/uploads/{id}/preview"),
            Some(order.clone()),
        ),
        (Method::POST, format!("/uploads/{id}/import"), Some(order)),
        (Method::GET, format!("/{second}/undo"), None),
        (Method::POST, format!("/{second}/undo"), None),
    ] {
        let (status, answer) = f.call(method, &path, body).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{path}");
        assert_eq!(code_of(&answer), "import_records_damaged", "{path}");
    }
    assert_eq!(results(), before);
    f.ok(Method::POST, &format!("/{first}/undo"), None).await;
    f.ok(Method::POST, &format!("/{second}/undo"), None).await;
    assert!(results().is_empty());
}
