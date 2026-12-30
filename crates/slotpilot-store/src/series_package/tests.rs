use serde_json::{Value, json};

use super::*;
use crate::identity::content_hash;
use crate::uuids::{new_uuid, parse_uuid};

const DRIVER: &str = "3f2b8c1e-5d4a-4f6b-9c7d-8e9f0a1b2c3d";

fn uuid(text: &str) -> Uuid {
    parse_uuid(text).unwrap()
}

/// What a package at least says, as a reader of version 1 has to take it.
fn least() -> Value {
    let item = |content: Value| json!({"uuid": DRIVER, "versions": [DRIVER], "content": content});
    json!({
        "format": PACKAGE_FORMAT, "version": 1, "app_version": "0.4.0",
        "created_at": "2026-12-30T10:00:00Z",
        "series": item(json!({
            "name": "Cup", "kind": "drivers", "scheme": {}, "drop_results": 0,
            "tie_break": "places", "closed": false, "entrants": [{"driver": DRIVER}], "plan": []
        })),
        "days": [item(json!({"name": ""}))],
        "drivers": [item(json!({"first_name": "Anna", "short_name": "ANN"}))],
        "cars": [item(json!({"name": "GT3"}))],
        "teams": [item(json!({"name": "Blue", "short_name": "BLU", "members": [DRIVER]}))],
        "results": [item(json!({
            "run": "r", "drivers": [null, DRIVER], "cars": [], "teams": [], "sha256": "00"
        }))],
        "tracks": [{"uuid": DRIVER, "name": "Club", "lanes": [{"color": "#ff0000"}]}],
        "race_profiles": [{"uuid": DRIVER, "name": "Ten laps"}]
    })
}

#[test]
fn a_package_leaves_out_what_is_as_it_mostly_is() {
    let package: SeriesPackage = serde_json::from_value(least()).unwrap();
    assert_eq!(package.drivers[0].uuid, uuid(DRIVER));
    assert_eq!(
        package.results[0].content.drivers,
        [None, Some(uuid(DRIVER))]
    );
    let mut written: Value = serde_json::from_str(&package.to_json()).unwrap();
    // The points of a series are its rules: all of them are said.
    written["series"]["content"]["scheme"] = json!({});
    assert_eq!(written, least());
}

#[test]
fn what_a_package_does_not_know_is_refused() {
    let read = |change: &dyn Fn(&mut Value)| {
        let mut package = least();
        change(&mut package);
        serde_json::from_value::<SeriesPackage>(package)
    };
    assert!(read(&|_| ()).is_ok());
    assert!(read(&|package| package["further"] = json!(1)).is_err());
    assert!(read(&|package| package["drivers"][0]["content"]["pin"] = json!(1)).is_err());
    assert!(read(&|package| package["drivers"][0]["uuid"] = json!("anna")).is_err());
    assert!(read(&|package| package["drivers"][0]["versions"] = json!(["1"])).is_err());
}

#[test]
fn the_birth_date_of_a_driver_is_in_no_log() {
    let mut package: SeriesPackage = serde_json::from_value(least()).unwrap();
    package.drivers[0].content.birth_date = Some("1990-05-17".to_owned());
    let shown = format!("{package:?}");
    assert!(shown.contains("Anna") && !shown.contains("1990"), "{shown}");
}

/// The hash is kept in databases and compared after an update: a field
/// added to a content must be left out while it has its default, or
/// everything counts as changed on every installation.
#[test]
fn the_hash_of_a_content_stays_what_it_was() {
    let package: SeriesPackage = serde_json::from_value(least()).unwrap();
    let hashes = [
        content_hash(&package.series.content),
        content_hash(&package.days[0].content),
        content_hash(&package.drivers[0].content),
        content_hash(&package.cars[0].content),
        content_hash(&package.teams[0].content),
        content_hash(&package.results[0].content),
    ];
    assert_eq!(
        hashes,
        [
            "98213b482eb40dff7f695386362c3494d8831a85396c48ab15b1df7ea9abf086",
            "1390696a77e5d6f4375e9b36450c26bb67e99662fcd31b71cecd8ceda332040e",
            "3b38a3de550e80ec504e7e8f500eb7bf94d5f1dca6996ce98715edb85d7c5d38",
            "f60fe1a3b00659c7f05cb9890b84666ff23e3d92200743fb8e18616ed8ef60a3",
            "c97cf5594c642242f224351fa1449c075a6630ba5119158f164796a0d0321d4a",
            "c3b53c6aedcd287d8fc4aeadcfcce268f9314782157d60e0134ab07c0fc78ef0"
        ]
    );
}

#[test]
fn every_file_has_its_place_and_a_limit() {
    let item = new_uuid();
    let hash = "0".repeat(64);
    for (file, most) in [
        (PACKAGE_FILE.to_owned(), MAX_PACKAGE_JSON_BYTES),
        (result_file(item), MAX_PACKAGE_RESULT_BYTES),
        (race_profile_file(item), MAX_PACKAGE_RACE_PROFILE_BYTES),
        (photo_file(&hash, ImageType::Png), MAX_PHOTO_BYTES as u64),
        (
            track_logo_file(item, ImageType::Png),
            MAX_PHOTO_BYTES as u64,
        ),
        (melody_file(&hash, AudioType::Mp3), MAX_MELODY_BYTES as u64),
    ] {
        assert_eq!(most_bytes(&file), Some(most), "{file}");
    }
    for file in [
        "slotpilot.db",
        "results/",
        "results/a/b.json",
        "../package.json",
        "photos",
        "notes/a.txt",
    ] {
        assert_eq!(most_bytes(file), None, "{file}");
    }
}
