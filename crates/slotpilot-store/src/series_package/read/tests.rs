use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::sync::OnceLock;

use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::*;
use crate::drivers::DriverInput;
use crate::series_package::write::tests::{Club, Season, photo};
use crate::series_package::{MAX_PACKAGE_JSON_BYTES, sha256};
use crate::uuids::new_uuid;

pub(in crate::series_package) fn is_result(file: &Value) -> bool {
    static SCHEMA: OnceLock<jsonschema::Validator> = OnceLock::new();
    let schema = SCHEMA.get_or_init(|| {
        let schema = include_str!("../../../../../schemas/slotpilot.result.v1.schema.json");
        jsonschema::draft202012::new(&serde_json::from_str(schema).unwrap()).unwrap()
    });
    schema.is_valid(file)
}

type Files = BTreeMap<String, Vec<u8>>;

pub(in crate::series_package) fn zip_of(files: &Files) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, bytes) in files {
        zip.start_file(name, stored).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Reads `zip` as an upload.
fn open(zip: &[u8]) -> Result<ReadPackage, ReadPackageError> {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(zip).unwrap();
    ReadPackage::open(file.path(), &is_result)
}

fn says(files: &Files) -> Value {
    serde_json::from_slice(&files[PACKAGE_FILE]).unwrap()
}

/// `files` with another `package.json`.
fn with(files: &Files, package: &Value) -> Files {
    let mut files = files.clone();
    files.insert(PACKAGE_FILE.to_owned(), package.to_string().into_bytes());
    files
}

/// The fault of `files`, the file it is about and what is wrong in it.
fn fault(files: &Files) -> (PackageFault, Option<String>, Option<&'static str>) {
    match open(&zip_of(files)) {
        Err(ReadPackageError::Invalid { fault, file, what }) => (fault, file, what),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_package_written_here_is_read() {
    let season = Season::new();
    let files = season.write().files;
    let read = open(&zip_of(&files)).unwrap();
    assert_eq!(read.package.days.len(), 4);
    let runs = read.package.results.iter().zip(&read.heads);
    let heats: Vec<_> = runs
        .filter(|(item, _)| item.content.run == "race-run")
        .map(|(_, head)| (head.kind, head.heat, head.slot))
        .collect();
    assert_eq!(
        heats,
        [
            (ResultKind::Heat, Some(1), None),
            (ResultKind::Heat, Some(2), None),
            (ResultKind::Meeting, None, Some(RoundSlot::Race)),
        ]
    );
}

#[test]
fn a_photo_and_a_melody_are_handed_out_by_their_name_only() {
    let season = Season::new();
    let zip = zip_of(&season.write().files);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("package.zip");
    std::fs::write(&file, zip).unwrap();
    let read = ReadPackage::open(&file, &is_result).unwrap();
    let mut drivers = read.package.drivers.iter();
    let anna = drivers
        .find(|driver| driver.content.photo.is_some())
        .unwrap();
    let name = |file: &Option<String>| {
        file.as_deref()
            .unwrap()
            .split_once('/')
            .unwrap()
            .1
            .to_owned()
    };
    let face = read.photo(&name(&anna.content.photo)).unwrap().unwrap();
    assert_eq!(face.bytes, photo("face").bytes);
    let tune = read.melody(&name(&anna.content.melody)).unwrap().unwrap();
    assert_eq!(tune.bytes, b"ID3 tune");
    for other in ["", "x.png", "../package.json", "../melodies/x"] {
        assert!(read.photo(other).unwrap().is_none(), "{other}");
    }
}

#[test]
fn a_package_of_a_newer_version_says_so() {
    let newer = json!({"format": PACKAGE_FORMAT, "version": PACKAGE_VERSION + 1, "more": 1});
    let files = with(&Files::new(), &newer);
    let read = open(&zip_of(&files));
    assert!(matches!(read, Err(ReadPackageError::TooNew)), "{read:?}");
    let other = json!({"format": "slotpilot.result", "version": 1});
    assert_eq!(fault(&with(&files, &other)).0, PackageFault::NotAPackage);
    let none = Files::from([("notes.txt".to_owned(), Vec::new())]);
    assert_eq!(fault(&none).0, PackageFault::NotAPackage);
    let zip = open(b"PK, but no archive");
    let Err(ReadPackageError::Invalid { fault, .. }) = zip else {
        panic!("{zip:?}");
    };
    assert_eq!(fault, PackageFault::BadArchive);
}

#[test]
fn a_package_has_the_files_it_names_and_no_other() {
    let files = Season::new().write().files;
    let bad = |file: &str| (PackageFault::BadContent, Some(file.to_owned()));
    let of = |files: &Files| {
        let (fault, file, _) = fault(files);
        (fault, file)
    };
    for name in files.keys().filter(|name| *name != PACKAGE_FILE) {
        let mut less = files.clone();
        less.remove(name);
        assert_eq!(of(&less), bad(name), "missing");
        let mut other = files.clone();
        other.insert(name.clone(), b"something else".to_vec());
        assert_eq!(of(&other), bad(name), "another content");
    }
    let nobodys = format!("photos/{}.png", sha256(b"x"));
    for name in [
        "slotpilot.db",
        "../slotpilot.db",
        "/etc/passwd",
        "photos/",
        &nobodys,
    ] {
        let mut more = files.clone();
        more.insert(name.to_owned(), b"x".to_vec());
        assert_eq!(of(&more), bad(name));
    }
}

/// An archive with a link, or with two files of one name, is no matter of
/// what the files say.
#[test]
fn an_archive_with_tricks_is_refused() {
    let files = Season::new().write().files;
    let mut zip = ZipWriter::new_append(Cursor::new(zip_of(&files))).unwrap();
    let link = result_file(new_uuid());
    zip.add_symlink(&link, "/etc/passwd", SimpleFileOptions::default())
        .unwrap();
    assert!(open(&zip.finish().unwrap().into_inner()).is_err());

    // Twice the same name, as no writer here makes it: one byte of a second
    // name changed afterwards, in its header and in the list.
    let mut twice = files.clone();
    twice.insert("package.jsoo".to_owned(), files[PACKAGE_FILE].clone());
    let mut zip = zip_of(&twice);
    let mut at = 0;
    while let Some(next) = zip[at..]
        .windows(12)
        .position(|name| name == b"package.jsoo")
    {
        at += next + 11;
        zip[at] = b'n';
    }
    let read = open(&zip);
    let Err(ReadPackageError::Invalid { fault, .. }) = read else {
        panic!("{read:?}");
    };
    assert_eq!(fault, PackageFault::BadArchive);
}

#[test]
fn an_archive_that_unpacks_to_too_much_is_refused_unread() {
    let packed = |bytes: &mut dyn Read| {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(PACKAGE_FILE, options).unwrap();
        std::io::copy(bytes, &mut zip).unwrap();
        zip.finish().unwrap().into_inner()
    };
    let small = MAX_PHOTO_BYTES_AND_MORE;
    let mut zip = packed(&mut std::io::repeat(b' ').take(small));
    assert!(matches!(
        open(&zip),
        Err(ReadPackageError::Invalid {
            fault: PackageFault::NotAPackage,
            ..
        })
    ));
    // It says it is larger than any may be.
    let says = u32::try_from(small).unwrap().to_le_bytes();
    let much = u32::try_from(MAX_PACKAGE_JSON_BYTES + 1)
        .unwrap()
        .to_le_bytes();
    let mut found = 0;
    for at in 0..zip.len() - 4 {
        if zip[at..at + 4] == says {
            zip[at..at + 4].copy_from_slice(&much);
            found += 1;
        }
    }
    assert!(found > 0);
    assert!(open(&zip).is_err());
}

/// Some size, not one a photo may have.
const MAX_PHOTO_BYTES_AND_MORE: u64 = 1_234_567;

#[test]
fn everything_the_package_says_is_checked() {
    let files = Season::new().write().files;
    let package = says(&files);
    let result = |package: &Value, at: usize| package["results"][at]["uuid"].clone();
    let mut wrong = Vec::new();
    let mut check = |what: &str, change: &dyn Fn(&mut Value)| {
        let mut changed = package.clone();
        change(&mut changed);
        assert_ne!(changed, package, "{what}");
        match open(&zip_of(&with(&files, &changed))) {
            Err(ReadPackageError::Invalid {
                fault: PackageFault::BadContent,
                ..
            }) => {}
            _ => wrong.push(what.to_owned()),
        }
    };
    let long = "x".repeat(2_000);
    check("time", &|p| p["created_at"] = json!("yesterday"));
    check("unknown field", &|p| {
        p["days"][0]["content"]["pin"] = json!(1)
    });
    check("series without a name", &|p| {
        p["series"]["content"]["name"] = json!(" ");
    });
    check("no versions", &|p| p["series"]["versions"] = json!([]));
    check("a UUID twice", &|p| {
        p["drivers"][1]["uuid"] = p["drivers"][0]["uuid"].clone();
    });
    check("somebody else's UUID as a further one", &|p| {
        p["drivers"][1]["further_uuids"] = json!([p["drivers"][0]["uuid"]]);
    });
    check("birth date", &|p| {
        p["drivers"][0]["content"]["birth_date"] = json!("1990-02-31");
    });
    check("long name", &|p| {
        p["drivers"][0]["content"]["first_name"] = json!(long);
    });
    check("short name", &|p| {
        p["drivers"][0]["content"]["short_name"] = json!("ANNA");
    });
    check("scale", &|p| p["cars"][0]["content"]["scale"] = json!(0));
    check("somebody twice", &|p| {
        let first = p["series"]["content"]["entrants"][0].clone();
        p["series"]["content"]["entrants"][1] = first;
    });
    check("a team in a series of drivers", &|p| {
        p["series"]["content"]["entrants"][0]["team"] = json!(new_uuid().to_string());
    });
    check("date", &|p| {
        p["days"][0]["content"]["date"] = json!("2026-20-20")
    });
    check("name of a day", &|p| {
        p["days"][0]["content"]["name"] = json!(long)
    });
    check("a driven day without sections", &|p| {
        p["days"][0]["content"]["driven"]["sections"] = json!([]);
    });
    check("a qualifying as race", &|p| {
        p["days"][0]["content"]["race"] = p["days"][0]["content"]["qualifying"].clone();
    });
    check("a practice as race", &|p| {
        p["days"][0]["content"]["race"] = result(p, 0);
    });
    check("run", &|p| p["results"][0]["content"]["run"] = json!(""));
    check("name of a run", &|p| {
        p["results"][0]["content"]["name"] = json!(long);
    });
    check("colour of a lane", &|p| {
        let mut tracks = p["tracks"].as_array_mut().unwrap().iter_mut();
        let track = tracks.find(|track| track["lanes"] != json!([])).unwrap();
        track["lanes"][0]["color"] = json!("red\"");
    });
    check("name of a race profile", &|p| {
        p["race_profiles"][0]["name"] = json!("Another");
    });
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn a_result_is_checked_as_one_that_is_brought_in() {
    let files = Season::new().write().files;
    let package = says(&files);
    let index = (package["results"].as_array().unwrap().iter())
        .position(|result| result["content"]["run"] == "practice-run")
        .unwrap();
    let uuid = package["results"][index]["uuid"].as_str().unwrap();
    let name = format!("{RESULTS_FOLDER}/{uuid}.json");
    let document: Value = serde_json::from_slice(&files[&name]).unwrap();
    // `None` if it is taken.
    let what = |change: &dyn Fn(&mut Value)| {
        let mut document = document.clone();
        change(&mut document);
        let bytes = document.to_string().into_bytes();
        let mut package = package.clone();
        package["results"][index]["content"]["sha256"] = json!(sha256(&bytes));
        let mut files = with(&files, &package);
        files.insert(name.clone(), bytes);
        match open(&zip_of(&files)) {
            Ok(_) => None,
            Err(ReadPackageError::Invalid { what, .. }) => what,
            Err(error) => panic!("{error}"),
        }
    };
    assert_eq!(what(&|_| ()), None);
    let schema = Some("it is not as the schema says");
    assert_eq!(what(&|d| d["kind"] = json!("party")), schema);
    let position = &|d: &mut Value| d["entries"][0]["position"] = json!(5);
    assert_eq!(what(position), Some("its numbers cannot be"));
    let stranger = &|d: &mut Value| d["entries"][0]["driver"]["id"] = json!(9);
    let nobody = Some("it names somebody it does not list");
    assert_eq!(what(stranger), nobody);
    let named = Some("it has the name of its run");
    assert_eq!(what(&|d| d["name"] = json!("Final")), named);
    let elsewhere = Some("it names something of another installation");
    assert_eq!(what(&|d| d["track"]["id"] = json!("standard")), elsewhere);
}

/// Whatever is damaged: an answer, and never a panic.
#[test]
fn a_damaged_package_is_refused_or_read() {
    let files = Season::new().write().files;
    let zip = zip_of(&files);
    let mut refused = 0;
    let mut tried = 0;
    let mut open = |bytes: &[u8]| {
        tried += 1;
        refused += usize::from(super::tests::open(bytes).is_err());
    };
    // The archive: cut off, and with bytes that are others.
    for part in 0..40 {
        open(&zip[..zip.len() * part / 40]);
    }
    let list = zip.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    let in_list = (list..zip.len()).step_by((zip.len() - list) / 150 + 1);
    for at in (0..zip.len()).step_by(zip.len() / 60 + 1).chain(in_list) {
        for value in [0, 0xff] {
            let mut damaged = zip.clone();
            damaged[at] = value;
            open(&damaged);
        }
    }
    // What it says: every value once another, once missing. Without the
    // files, which are read once all of it is right.
    let package = says(&files);
    let mut paths = Vec::new();
    every_path(&package, String::new(), &mut paths);
    for path in &paths {
        for other in [
            json!(null),
            json!(-1),
            json!("\u{0}../é"),
            json!([]),
            json!({}),
        ] {
            let mut changed = package.clone();
            *changed.pointer_mut(path).unwrap() = other;
            let _ = package_in(changed.to_string().as_bytes());
        }
    }
    assert!(paths.len() > 200, "{} values", paths.len());
    assert!(refused > tried / 2, "{refused} of {tried}");
}

pub(in crate::series_package) fn every_path(value: &Value, at: String, paths: &mut Vec<String>) {
    match value {
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                every_path(item, format!("{at}/{index}"), paths);
            }
        }
        Value::Object(fields) => {
            for (name, item) in fields {
                every_path(item, format!("{at}/{name}"), paths);
            }
        }
        _ => {}
    }
    paths.push(at);
}

#[test]
fn the_content_says_who_is_not_known_here() {
    let season = Season::new();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("package.zip");
    std::fs::write(&file, zip_of(&season.write().files)).unwrap();
    let read = ReadPackage::open(&file, &is_result).unwrap();
    let at_home = season.club.db.package_content(&read).unwrap();
    assert_eq!(at_home.drivers, []);
    assert_eq!(at_home.series.here.unwrap().id, season.series.0);

    let other = Club::new();
    let anna = other.driver("Anna");
    let mut input = DriverInput::named("Bert", "BER");
    input.birth_date = Some(Some("1970-01-01".to_owned()));
    let content = other.db.package_content(&read).unwrap();
    assert_eq!((content.days, content.driven_days), (4, 1));
    assert_eq!(content.series.here, None);
    assert_eq!(content.cars.len(), 1);
    let who: BTreeMap<&str, Option<i64>> = (content.drivers.iter())
        .map(|driver| (driver.name.as_str(), driver.suggested))
        .collect();
    let expected = [("Anna", Some(anna.0)), ("Bert", None), ("Gustav", None)];
    assert_eq!(who, expected.into());
    let shown = format!("{content:?}");
    assert!(!shown.contains("1990-05-17"), "{shown}");
}
