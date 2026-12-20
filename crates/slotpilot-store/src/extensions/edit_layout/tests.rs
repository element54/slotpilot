use std::fs;
use std::io::Cursor;

use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::db::Database;
use crate::extensions::listing::plain_files;
use crate::extensions::test_db;
use crate::extensions::{MANIFEST_FILE, Removed};

const SVG_LOGO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#0ea5e9"/></svg>"##;

fn woff2() -> Vec<u8> {
    let mut bytes = b"wOF2".to_vec();
    bytes.extend_from_slice(&[0; 60]);
    bytes
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbImage::new(width, height)
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

fn data_folder() -> (TempDir, Extensions) {
    let dir = tempfile::tempdir().unwrap();
    let extensions = Extensions::new(dir.path());
    (dir, extensions)
}

/// The layout of the package `club-tv`: a sponsor's image wide, the club's
/// logo tall.
fn club_layout() -> Value {
    json!({"variants": {
        "wide": {"columns": 12, "rows": 12, "fit_rows": [0], "padding": [32, 40], "gap": 24,
            "blocks": [
                {"block": "header", "x": 0, "y": 0, "w": 12, "h": 1},
                {"block": "lane-cards", "x": 0, "y": 1, "w": 12, "h": 10},
                {"block": "image", "x": 9, "y": 11, "w": 3, "h": 1,
                 "image": "images/sponsor.png", "settings": {"fit": "contain"}}
            ]},
        "tall": {"columns": 6, "rows": 16,
            "blocks": [
                {"block": "lane-cards", "x": 0, "y": 0, "w": 6, "h": 14},
                {"block": "logo", "x": 0, "y": 14, "w": 6, "h": 2, "image": "images/club.svg"}
            ]}
    }})
}

/// The package of the part `id` (`club-tv` of `club-tv/layout`); a
/// package's id as it is.
fn package(id: &str) -> &str {
    id.split('/').next().unwrap()
}

/// The layout `club-tv/layout` copied in by hand, with a licence, marked
/// as one of the editors' own.
fn club_tv(extensions: &Extensions) {
    club_tv_as(extensions, true);
}

/// The layout of [`club_tv`], one of the editors' own if `own`.
fn club_tv_as(extensions: &Extensions, own: bool) {
    let mut layout = club_layout();
    layout["id"] = json!("layout");
    layout["name"] = json!("Club TV");
    let manifest = json!({
        "format": "slotpilot.extension",
        "api": 1,
        "id": "club-tv",
        "name": "Club TV",
        "version": "2.1.0",
        "author": "The club",
        "license": "CC-BY-4.0",
        "layouts": [layout],
    });
    let root = extensions.folder().join("club-tv");
    for (path, bytes) in [
        (MANIFEST_FILE, serde_json::to_vec_pretty(&manifest).unwrap()),
        ("images/club.svg", SVG_LOGO.to_vec()),
        ("images/sponsor.png", png(4, 3)),
        ("LICENSE", b"Free.\n".to_vec()),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    test_db().set_package_own("club-tv", own).unwrap();
}

/// The layout of the package of `id` (a layout's or its package's), its
/// first.
fn layout_of(extensions: &Extensions, id: &str) -> LayoutFile {
    let manifest = manifest_of(extensions, id);
    let id = format!("{}/{}", package(id), manifest.layouts[0].id);
    let entry = extensions.layout(&id).unwrap().unwrap();
    assert_eq!(entry.problem, None, "{id}");
    entry.layout().unwrap().clone()
}

/// The manifest of the package of `id`.
fn manifest_of(extensions: &Extensions, id: &str) -> Manifest {
    extensions.read(package(id)).unwrap().manifest
}

/// The paths of the files in the package of `id`.
fn files_of(extensions: &Extensions, id: &str) -> Vec<String> {
    let mut found = Vec::new();
    plain_files(&extensions.folder().join(package(id)), "", &mut found).unwrap();
    found.into_iter().map(|(path, _)| path).collect()
}

fn refused(result: Result<LayoutEntry, ExtensionError>) -> Invalid {
    match result {
        Err(ExtensionError::Invalid(invalid)) => invalid,
        other => panic!("not refused as invalid: {other:?}"),
    }
}

fn unknown(result: Result<LayoutEntry, ExtensionError>) {
    assert!(
        matches!(result, Err(ExtensionError::Unknown(_))),
        "not unknown: {result:?}"
    );
}

/// The layout as a change carries it.
fn value_of(layout: &LayoutFile) -> Value {
    serde_json::to_value(layout).unwrap()
}

fn change(name: &str, layout: Value) -> LayoutChange {
    LayoutChange {
        name: name.to_owned(),
        layout,
    }
}

#[test]
fn a_new_layout_is_the_starter_layout_under_an_id_of_its_name() {
    let (_dir, extensions) = data_folder();
    let entry = extensions
        .create_layout(
            test_db(),
            "Club TV",
            LayoutStart::Starter,
            &PackageTarget::default(),
        )
        .unwrap();
    assert_eq!(entry.id, "club-tv/club-tv");
    assert_eq!(entry.name, "Club TV");
    assert_eq!(entry.version.as_deref(), Some("1.0.0"));
    assert_eq!(entry.problem, None);
    assert_eq!(entry.layout(), Some(&starter_layout()));
    assert_eq!(files_of(&extensions, "club-tv"), [MANIFEST_FILE]);
    assert!(test_db().package_state("club-tv").unwrap().own);
    let manifest = manifest_of(&extensions, "club-tv");
    assert_eq!(manifest.parts().len(), 1);
    assert_eq!(manifest.name, "Club TV");
    assert_eq!((manifest.author, manifest.license), (None, None));
    assert_eq!(extensions.layouts().unwrap(), [entry]);
    // A second of the same name gets an id of its own.
    let again = extensions
        .create_layout(
            test_db(),
            "Club TV",
            LayoutStart::Starter,
            &PackageTarget::default(),
        )
        .unwrap();
    assert_eq!(again.id, "club-tv-2/club-tv");
    // Nothing of the work is left behind.
    let hidden: Vec<_> = fs::read_dir(extensions.folder())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with('.'))
        .collect();
    assert!(hidden.is_empty(), "{hidden:?}");
}

#[test]
fn a_new_layout_never_gets_the_id_of_a_race_view_built_in() {
    let (_dir, extensions) = data_folder();
    for (name, id) in [
        ("TV", "tv-2"),
        ("Tower", "tower-2"),
        ("SlotPilot TV", "tv-3"),
        ("New", "new-2"),
        ("!!!", "layout"),
    ] {
        let entry = extensions
            .create_layout(
                test_db(),
                name,
                LayoutStart::Starter,
                &PackageTarget::default(),
            )
            .unwrap();
        assert_eq!(entry.package, id, "{name}");
        assert_eq!(entry.problem, None, "{name}");
    }
}

#[test]
fn a_name_must_be_given() {
    let (_dir, extensions) = data_folder();
    for name in ["", "   ", "Tab\there", &"x".repeat(61)] {
        let invalid = refused(extensions.create_layout(
            test_db(),
            name,
            LayoutStart::Starter,
            &PackageTarget::default(),
        ));
        assert_eq!(invalid.reason, Reason::BadValue, "{name:?}");
        assert_eq!(invalid.field.as_deref(), Some("name"));
    }
    assert!(extensions.list().unwrap().is_empty());
}

#[test]
fn a_copy_has_the_layout_and_its_files() {
    let (_dir, extensions) = data_folder();
    club_tv(&extensions);
    let entry = extensions
        .create_layout(
            test_db(),
            "Club copy",
            LayoutStart::CopyOf("club-tv/layout"),
            &PackageTarget::default(),
        )
        .unwrap();
    assert_eq!(entry.id, "club-copy/club-copy");
    assert_eq!(entry.name, "Club copy");
    assert_eq!(entry.version.as_deref(), Some("1.0.0"));
    assert_eq!(entry.problem, None);
    assert_eq!(
        layout_of(&extensions, "club-copy"),
        layout_of(&extensions, "club-tv")
    );
    let manifest = manifest_of(&extensions, "club-copy");
    assert_eq!(manifest.author.as_deref(), Some("The club"));
    assert_eq!(manifest.license.as_deref(), Some("CC-BY-4.0"));
    assert_eq!(
        files_of(&extensions, "club-copy"),
        files_of(&extensions, "club-tv")
    );
    for path in ["images/sponsor.png", "images/club.svg", "LICENSE"] {
        assert_eq!(
            fs::read(extensions.folder().join("club-copy").join(path)).unwrap(),
            fs::read(extensions.folder().join("club-tv").join(path)).unwrap(),
            "{path}"
        );
    }
    // The copy is a layout of its own: changing it leaves the original.
    let mut layout = club_layout();
    layout["variants"]["wide"]["gap"] = json!(8);
    extensions
        .update_layout(
            test_db(),
            "club-copy/club-copy",
            &change("Club copy", layout),
        )
        .unwrap();
    assert_eq!(layout_of(&extensions, "club-copy").variants.wide.gap, 8);
    assert_eq!(layout_of(&extensions, "club-tv").variants.wide.gap, 24);
}

#[test]
fn only_layouts_of_the_data_folder_are_copied() {
    let (_dir, extensions) = data_folder();
    let theme = extensions
        .create_theme(test_db(), "Club", None, &PackageTarget::default())
        .unwrap()
        .id;
    let design = extensions
        .create_certificate_design(test_db(), "Frame", None, &PackageTarget::default())
        .unwrap()
        .id;
    for copy_of in [
        theme.as_str(),
        design.as_str(),
        "tv",
        "slotpilot-tv",
        "nothing",
        "nothing/layout",
        "../club",
    ] {
        unknown(extensions.create_layout(
            test_db(),
            "Copy",
            LayoutStart::CopyOf(copy_of),
            &PackageTarget::default(),
        ));
    }
    // One with a problem cannot be copied.
    club_tv(&extensions);
    fs::remove_file(extensions.folder().join("club-tv/images/sponsor.png")).unwrap();
    assert!(matches!(
        extensions.create_layout(test_db(), "Copy", LayoutStart::CopyOf("club-tv/layout"), &PackageTarget::default()),
        Err(ExtensionError::Unusable(invalid)) if invalid.reason == Reason::MissingFile
    ));
    // Nothing was made.
    assert_eq!(extensions.list().unwrap().len(), 3);
}

#[test]
fn a_layout_given_is_taken_as_it_is() {
    let (_dir, extensions) = data_folder();
    let given = json!({"variants": {"wide": {"columns": 1, "rows": 3, "fit_rows": [0, 2],
    "padding": [32, 40], "gap": 24, "blocks": [
        {"block": "header", "x": 0, "y": 0, "w": 1, "h": 1},
        {"block": "lane-cards", "x": 0, "y": 1, "w": 1, "h": 1},
        {"block": "footer", "x": 0, "y": 2, "w": 1, "h": 1}
    ]}}});
    let entry = extensions
        .create_layout(
            test_db(),
            "My TV",
            LayoutStart::Given(&given),
            &PackageTarget::default(),
        )
        .unwrap();
    assert_eq!(entry.id, "my-tv/my-tv");
    assert_eq!(entry.problem, None);
    assert_eq!(
        entry.layout(),
        Some(&LayoutFile::from_value(&given).unwrap())
    );
    assert_eq!(files_of(&extensions, "my-tv"), [MANIFEST_FILE]);
}

#[test]
fn a_layout_given_against_the_rules_is_refused_with_its_field() {
    let (_dir, extensions) = data_folder();
    let past_the_edge = json!({"variants": {"wide": {"columns": 2, "rows": 2, "blocks": [
        {"block": "clock", "x": 1, "y": 0, "w": 2, "h": 1}
    ]}}});
    let invalid = refused(extensions.create_layout(
        test_db(),
        "X",
        LayoutStart::Given(&past_the_edge),
        &PackageTarget::default(),
    ));
    assert_eq!(invalid.reason, Reason::BadValue);
    assert_eq!(
        invalid.field.as_deref(),
        Some("layout.variants.wide.blocks[0].x")
    );
    // An image the new package does not have.
    let with_image = json!({"variants": {"wide": {"columns": 2, "rows": 2, "blocks": [
        {"block": "logo", "x": 0, "y": 0, "w": 1, "h": 1, "image": "images/club.svg"}
    ]}}});
    let invalid = refused(extensions.create_layout(
        test_db(),
        "X",
        LayoutStart::Given(&with_image),
        &PackageTarget::default(),
    ));
    assert_eq!(invalid.reason, Reason::MissingFile);
    assert_eq!(invalid.file.as_deref(), Some("images/club.svg"));
    assert!(extensions.list().unwrap().is_empty());
}

#[test]
fn the_layout_is_changed_whole() {
    let (_dir, extensions) = data_folder();
    let id = extensions
        .create_layout(
            test_db(),
            "Club",
            LayoutStart::Starter,
            &PackageTarget::default(),
        )
        .unwrap()
        .id;
    let layout = json!({"variants": {"wide": {"columns": 4, "rows": 2, "fit_columns": [3],
    "blocks": [
        {"block": "clock", "x": 0, "y": 0, "w": 3, "h": 2, "settings": {"big": true}},
        {"block": "3d-board/board.wind", "x": 3, "y": 0, "w": 1, "h": 2}
    ]}}});
    let entry = extensions
        .update_layout(test_db(), &id, &change("Club clock", layout.clone()))
        .unwrap();
    assert_eq!(entry.name, "Club clock");
    assert_eq!(entry.problem, None);
    assert_eq!(
        entry.layout(),
        Some(&LayoutFile::from_value(&layout).unwrap())
    );
    // The version stays; tall and phone are gone with the change.
    assert_eq!(entry.version.as_deref(), Some("1.0.0"));
    let read = layout_of(&extensions, &id);
    assert!(read.variants.tall.is_none() && read.variants.phone.is_none());
    // What the layout reads as can be given back as it is.
    extensions
        .update_layout(test_db(), &id, &change("Club clock", value_of(&read)))
        .unwrap();
    assert_eq!(layout_of(&extensions, &id), read);
}

#[test]
fn a_layout_against_the_rules_is_refused_with_its_field() {
    let (_dir, extensions) = data_folder();
    club_tv(&extensions);
    let before = manifest_of(&extensions, "club-tv");
    let with = |change: &dyn Fn(&mut Value)| {
        let mut layout = club_layout();
        change(&mut layout);
        layout
    };
    for (layout, reason, field) in [
        (
            with(&|l| l["variants"]["wide"]["columns"] = json!(25)),
            Reason::BadValue,
            "layout.variants.wide.columns",
        ),
        (
            with(&|l| l["variants"]["tall"]["blocks"][0]["block"] = json!("Clock")),
            Reason::BadValue,
            "layout.variants.tall.blocks[0].block",
        ),
        (
            with(&|l| l["variants"]["wide"]["lamp"] = json!(1)),
            Reason::UnknownValue,
            "layout.variants.wide.lamp",
        ),
        (
            with(&|l| {
                l["variants"]
                    .as_object_mut()
                    .unwrap()
                    .remove("wide")
                    .map(drop)
                    .unwrap()
            }),
            Reason::BadValue,
            "layout.variants.wide",
        ),
        (
            with(&|l| l["variants"]["wide"]["blocks"][2]["image"] = json!("images/never.png")),
            Reason::MissingFile,
            "layout.variants.wide.blocks[2].image",
        ),
        (
            with(&|l| l["variants"]["wide"]["blocks"][2]["image"] = json!("fonts/a.woff2")),
            Reason::WrongFileKind,
            "layout.variants.wide.blocks[2].image",
        ),
    ] {
        let invalid = refused(extensions.update_layout(
            test_db(),
            "club-tv/layout",
            &change("Club TV", layout),
        ));
        assert_eq!(
            (invalid.reason, invalid.field.as_deref()),
            (reason, Some(field)),
            "{field}"
        );
    }
    let invalid =
        refused(extensions.update_layout(test_db(), "club-tv/layout", &change(" ", club_layout())));
    assert_eq!(invalid.field.as_deref(), Some("name"));
    // Nothing refused changed anything.
    assert_eq!(manifest_of(&extensions, "club-tv"), before);
}

#[test]
fn only_layouts_of_the_data_folder_are_changed() {
    let (_dir, extensions) = data_folder();
    let theme = extensions
        .create_theme(test_db(), "Club", None, &PackageTarget::default())
        .unwrap()
        .id;
    for id in [
        theme.as_str(),
        "tv",
        "slotpilot-tv",
        "nothing",
        "nothing/layout",
        "club-tv",
        "../club",
    ] {
        unknown(extensions.update_layout(test_db(), id, &change("X", club_layout())));
        unknown(extensions.put_layout_file(test_db(), id, "images/a.png", &png(2, 2)));
        unknown(extensions.delete_layout_file(test_db(), id, "images/a.png"));
    }
    club_tv(&extensions);
    fs::remove_file(extensions.folder().join("club-tv/images/club.svg")).unwrap();
    assert!(matches!(
        extensions.update_layout(test_db(), "club-tv/layout", &change("X", club_layout())),
        Err(ExtensionError::Unusable(_))
    ));
}

#[test]
fn images_no_longer_named_are_removed() {
    let (_dir, extensions) = data_folder();
    club_tv(&extensions);
    let mut layout = club_layout();
    layout["variants"]["wide"]["blocks"]
        .as_array_mut()
        .unwrap()
        .remove(2);
    extensions
        .update_layout(test_db(), "club-tv/layout", &change("Club TV", layout))
        .unwrap();
    assert_eq!(
        files_of(&extensions, "club-tv"),
        ["LICENSE", "extension.json", "images/club.svg"]
    );
    // An image put and never named stays until it is deleted.
    extensions
        .put_layout_file(test_db(), "club-tv/layout", "images/spare.png", &png(2, 2))
        .unwrap();
    extensions
        .update_layout(
            test_db(),
            "club-tv/layout",
            &change("Club TV", value_of(&starter_layout())),
        )
        .unwrap();
    assert_eq!(
        files_of(&extensions, "club-tv"),
        ["LICENSE", "extension.json", "images/spare.png"]
    );
}

#[test]
fn images_are_put_by_their_path_and_named_after() {
    let (_dir, extensions) = data_folder();
    let id = extensions
        .create_layout(
            test_db(),
            "Club",
            LayoutStart::Starter,
            &PackageTarget::default(),
        )
        .unwrap()
        .id;
    let entry = extensions
        .put_layout_file(test_db(), &id, "images/sponsor.png", &png(8, 6))
        .unwrap();
    assert_eq!(entry.problem, None);
    // Not named yet: the layout is as it was.
    assert_eq!(entry.layout(), Some(&starter_layout()));
    assert!(
        entry
            .checked
            .unwrap()
            .files
            .contains_key("images/sponsor.png")
    );
    let script = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script><rect width="1" height="1"/></svg>"#;
    extensions
        .put_layout_file(test_db(), &id, "images/logo.svg", script)
        .unwrap();
    let stored = fs::read(
        extensions
            .folder()
            .join(package(&id))
            .join("images/logo.svg"),
    )
    .unwrap();
    assert!(!String::from_utf8_lossy(&stored).contains("script"));
    // Then the layout names them.
    let layout = json!({"variants": {"wide": {"columns": 2, "rows": 1, "blocks": [
        {"block": "logo", "x": 0, "y": 0, "w": 1, "h": 1, "image": "images/logo.svg"},
        {"block": "image", "x": 1, "y": 0, "w": 1, "h": 1, "image": "images/sponsor.png"}
    ]}}});
    let entry = extensions
        .update_layout(test_db(), &id, &change("Club", layout))
        .unwrap();
    let hash = entry.checked.unwrap().files["images/sponsor.png"]
        .hash
        .clone();
    // An image named is replaced in place; its hash changes.
    let entry = extensions
        .put_layout_file(test_db(), &id, "images/sponsor.png", &png(9, 6))
        .unwrap();
    assert_ne!(
        entry.checked.unwrap().files["images/sponsor.png"].hash,
        hash
    );
    assert_eq!(
        extensions
            .package_file(package(&id), "images/sponsor.png")
            .unwrap()
            .bytes,
        png(9, 6)
    );
}

#[test]
fn a_file_of_the_wrong_content_or_path_is_refused() {
    let (_dir, extensions) = data_folder();
    club_tv(&extensions);
    let before = files_of(&extensions, "club-tv");
    for (path, bytes, reason) in [
        ("images/a.png", woff2(), Reason::TypeMismatch),
        ("images/a.svg", png(2, 2), Reason::TypeMismatch),
        ("images/a.png", b"just text".to_vec(), Reason::TypeMismatch),
        ("../a.png", png(2, 2), Reason::UnsafePath),
        ("images/.a.png", png(2, 2), Reason::BadPath),
        ("images/a.gif", png(2, 2), Reason::ForbiddenFile),
        // A layout names images only.
        ("fonts/a.woff2", woff2(), Reason::ForbiddenFile),
        ("LICENSE", b"Mine.\n".to_vec(), Reason::ForbiddenFile),
        (MANIFEST_FILE, b"{}".to_vec(), Reason::ForbiddenFile),
    ] {
        let invalid =
            refused(extensions.put_layout_file(test_db(), "club-tv/layout", path, &bytes));
        assert_eq!(invalid.reason, reason, "{path}");
        assert_eq!(invalid.file.as_deref(), Some(path), "{path}");
    }
    let invalid = refused(extensions.put_layout_file(
        test_db(),
        "club-tv/layout",
        "images/Club.svg",
        SVG_LOGO,
    ));
    assert_eq!(invalid.reason, Reason::DuplicatePath);
    assert_eq!(files_of(&extensions, "club-tv"), before);
}

#[test]
fn an_image_is_deleted_only_when_nothing_names_it() {
    let (_dir, extensions) = data_folder();
    club_tv(&extensions);
    for (path, field) in [
        ("images/sponsor.png", "layout.variants.wide.blocks[2].image"),
        ("images/club.svg", "layout.variants.tall.blocks[1].image"),
    ] {
        let invalid = refused(extensions.delete_layout_file(test_db(), "club-tv/layout", path));
        assert_eq!(
            (
                invalid.reason,
                invalid.field.as_deref(),
                invalid.file.as_deref()
            ),
            (Reason::MissingFile, Some(field), Some(path))
        );
    }
    // One nothing names goes, and its folder if it is left empty.
    extensions
        .put_layout_file(test_db(), "club-tv/layout", "extra/spare.png", &png(2, 2))
        .unwrap();
    let entry = extensions
        .delete_layout_file(test_db(), "club-tv/layout", "extra/spare.png")
        .unwrap();
    assert_eq!(entry.problem, None);
    assert!(!extensions.folder().join("club-tv/extra").exists());
    // One that is not there changes nothing.
    let before = files_of(&extensions, "club-tv");
    extensions
        .delete_layout_file(test_db(), "club-tv/layout", "images/never.png")
        .unwrap();
    assert_eq!(files_of(&extensions, "club-tv"), before);
    for (path, reason) in [
        (MANIFEST_FILE, Reason::ForbiddenFile),
        ("LICENSE", Reason::ForbiddenFile),
        ("../club-tv/extension.json", Reason::UnsafePath),
    ] {
        assert_eq!(
            refused(extensions.delete_layout_file(test_db(), "club-tv/layout", path)).reason,
            reason,
            "{path}"
        );
    }
    assert_eq!(files_of(&extensions, "club-tv"), before);
}

#[test]
fn making_and_changing_a_layout_leaves_whether_it_is_on() {
    let (_dir, extensions) = data_folder();
    let db = Database::open_in_memory().unwrap();
    club_tv(&extensions);
    // A new layout, also a copy of one switched off, is on.
    extensions
        .set_enabled(&db, "club-tv/layout", false)
        .unwrap();
    let copy = extensions
        .create_layout(
            test_db(),
            "Copy",
            LayoutStart::CopyOf("club-tv/layout"),
            &PackageTarget::default(),
        )
        .unwrap();
    assert!(db.extension_enabled(&copy.id, Kind::Layout).unwrap());
    assert_eq!(copy.id, "copy-2/copy");
    // A layout changed stays off.
    extensions
        .update_layout(
            test_db(),
            "club-tv/layout",
            &change("Club TV 2", club_layout()),
        )
        .unwrap();
    extensions
        .put_layout_file(test_db(), "club-tv/layout", "images/spare.png", &png(2, 2))
        .unwrap();
    assert!(
        !db.extension_enabled("club-tv/layout", Kind::Layout)
            .unwrap()
    );
}

#[test]
fn an_export_has_the_changes_and_imports_as_it_was() {
    let (_dir, extensions) = data_folder();
    let db = Database::open_in_memory().unwrap();
    let id = extensions
        .create_layout(
            test_db(),
            "Club",
            LayoutStart::Starter,
            &PackageTarget::default(),
        )
        .unwrap()
        .id;
    extensions
        .put_layout_file(test_db(), &id, "images/logo.svg", SVG_LOGO)
        .unwrap();
    let layout = json!({"variants": {"wide": {"columns": 1, "rows": 1, "blocks": [
        {"block": "logo", "x": 0, "y": 0, "w": 1, "h": 1, "image": "images/logo.svg"}
    ]}}});
    extensions
        .update_layout(test_db(), &id, &change("Club", layout.clone()))
        .unwrap();
    let exported = extensions.export(package(&id)).unwrap();
    extensions.delete(package(&id), &db).unwrap();
    let package = extensions.import(test_db(), &exported, false).unwrap();
    assert_eq!(package.problem, None);
    assert_eq!(
        layout_of(&extensions, &id),
        LayoutFile::from_value(&layout).unwrap()
    );
}

#[test]
fn a_layout_of_an_uploaded_package_is_copied_not_changed() {
    let (_dir, extensions) = data_folder();
    club_tv_as(&extensions, false);
    let before = files_of(&extensions, "club-tv");
    let read_only = |result: Result<LayoutEntry, ExtensionError>| matches!(result, Err(ExtensionError::ReadOnly(id)) if id == "club-tv/layout");
    assert!(read_only(extensions.update_layout(
        test_db(),
        "club-tv/layout",
        &change("Mine", club_layout())
    )));
    assert!(read_only(extensions.put_layout_file(
        test_db(),
        "club-tv/layout",
        "images/a.png",
        &png(2, 2)
    )));
    assert!(read_only(extensions.delete_layout_file(
        test_db(),
        "club-tv/layout",
        "images/club.svg"
    )));
    assert_eq!(files_of(&extensions, "club-tv"), before);
    let copy = extensions
        .create_layout(
            test_db(),
            "Mine",
            LayoutStart::CopyOf("club-tv/layout"),
            &PackageTarget::default(),
        )
        .unwrap();
    assert_eq!(copy.id, "mine/mine");
    extensions
        .update_layout(test_db(), "mine/mine", &change("Mine", club_layout()))
        .unwrap();
}

#[test]
fn a_copy_of_a_layout_of_a_bundle_takes_only_its_own_images() {
    let (_dir, extensions) = data_folder();
    club_tv(&extensions);
    // The package gets a second layout that names an image of its own.
    let root = extensions.folder().join("club-tv");
    let mut manifest: Value =
        serde_json::from_slice(&fs::read(root.join(MANIFEST_FILE)).unwrap()).unwrap();
    let other = json!({"id": "other", "name": "Other", "variants": {"wide": {
        "columns": 1, "rows": 1,
        "blocks": [{"block": "logo", "x": 0, "y": 0, "w": 1, "h": 1, "image": "images/other.png"}]
    }}});
    manifest["layouts"].as_array_mut().unwrap().push(other);
    fs::write(
        root.join(MANIFEST_FILE),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    fs::write(root.join("images/other.png"), png(2, 2)).unwrap();
    let copy = extensions
        .create_layout(
            test_db(),
            "Other",
            LayoutStart::CopyOf("club-tv/other"),
            &PackageTarget::default(),
        )
        .unwrap();
    assert_eq!(copy.problem, None);
    assert_eq!(
        files_of(&extensions, &copy.id),
        ["LICENSE", "extension.json", "images/other.png"]
    );
}

/// The paths the layout `id` names, sorted.
fn named_by(extensions: &Extensions, id: &str) -> Vec<String> {
    let entry = extensions.layout(id).unwrap().unwrap();
    let mut paths: Vec<String> = entry
        .layout()
        .unwrap()
        .files()
        .into_iter()
        .map(|used| used.path)
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

#[test]
fn a_layout_goes_into_a_package_of_ones_own_beside_its_parts() {
    let (_dir, extensions) = data_folder();
    club_tv(&extensions);
    let into_club = PackageTarget::Existing("club-tv".to_owned());
    // A copy of the package's own layout: its id from its name, its files
    // under other names than the package's, the licence not twice.
    let copy = extensions
        .create_layout(
            test_db(),
            "Club TV",
            LayoutStart::CopyOf("club-tv/layout"),
            &into_club,
        )
        .unwrap();
    assert_eq!(copy.id, "club-tv/club-tv");
    assert_eq!(copy.problem, None);
    assert_eq!(
        named_by(&extensions, &copy.id),
        ["images/club-2.svg", "images/sponsor-2.png"]
    );
    assert_eq!(
        named_by(&extensions, "club-tv/layout"),
        ["images/club.svg", "images/sponsor.png"]
    );
    assert_eq!(
        files_of(&extensions, "club-tv"),
        [
            "LICENSE",
            MANIFEST_FILE,
            "images/club-2.svg",
            "images/club.svg",
            "images/sponsor-2.png",
            "images/sponsor.png",
        ]
    );
    // The package keeps what it says of itself.
    let manifest = manifest_of(&extensions, "club-tv");
    assert_eq!(
        (manifest.name.as_str(), manifest.version.as_str()),
        ("Club TV", "2.1.0")
    );
    assert_eq!(manifest.layouts.len(), 2);
    // The same name again, and the starter layout.
    let again = extensions
        .create_layout(
            test_db(),
            "Club TV",
            LayoutStart::CopyOf("club-tv/layout"),
            &into_club,
        )
        .unwrap();
    assert_eq!(again.id, "club-tv/club-tv-2");
    assert_eq!(
        named_by(&extensions, &again.id),
        ["images/club-3.svg", "images/sponsor-3.png"]
    );
    let starter = extensions
        .create_layout(test_db(), "Starter", LayoutStart::Starter, &into_club)
        .unwrap();
    assert_eq!(starter.id, "club-tv/starter");
    assert!(test_db().package_state("club-tv").unwrap().own);

    // Into a new package of another name.
    let named = extensions
        .create_layout(
            test_db(),
            "Club TV",
            LayoutStart::Starter,
            &PackageTarget::New(Some("Club pack".to_owned())),
        )
        .unwrap();
    assert_eq!(named.id, "club-pack/club-tv");
    assert_eq!(manifest_of(&extensions, "club-pack").name, "Club pack");
    let invalid = refused(extensions.create_layout(
        test_db(),
        "Club TV",
        LayoutStart::Starter,
        &PackageTarget::New(Some(" ".to_owned())),
    ));
    assert_eq!(invalid.field.as_deref(), Some("package.name"));
}

#[test]
fn a_layout_goes_only_into_a_package_of_ones_own_that_is_there() {
    let (_dir, extensions) = data_folder();
    club_tv_as(&extensions, false);
    let into = |id: &str| {
        extensions.create_layout(
            test_db(),
            "Mine",
            LayoutStart::Starter,
            &PackageTarget::Existing(id.to_owned()),
        )
    };
    for id in [
        "nothing",
        "slotpilot-neon",
        "standard",
        "../club-tv",
        "club-tv/layout",
    ] {
        assert!(
            matches!(into(id), Err(ExtensionError::UnknownPackage(named)) if named == id),
            "{id}"
        );
    }
    assert!(matches!(
        into("club-tv"),
        Err(ExtensionError::ReadOnly(named)) if named == "club-tv"
    ));
    test_db().set_package_own("club-tv", true).unwrap();
    fs::remove_file(extensions.folder().join("club-tv/images/club.svg")).unwrap();
    assert!(matches!(
        into("club-tv"),
        Err(ExtensionError::Unusable(invalid)) if invalid.reason == Reason::MissingFile
    ));
    assert_eq!(extensions.list().unwrap().len(), 1);
}

#[test]
fn a_part_changes_only_its_own_files_and_not_its_packages_name() {
    let (_dir, extensions) = data_folder();
    club_tv(&extensions);
    let id = extensions
        .create_layout(
            test_db(),
            "Second",
            LayoutStart::Starter,
            &PackageTarget::Existing("club-tv".to_owned()),
        )
        .unwrap()
        .id;
    // A file another part names is neither written over nor deleted.
    let invalid =
        refused(extensions.put_layout_file(test_db(), &id, "images/Sponsor.png", &png(2, 2)));
    assert_eq!(invalid.reason, Reason::DuplicatePath);
    assert_eq!(invalid.file.as_deref(), Some("images/Sponsor.png"));
    let invalid = refused(extensions.delete_layout_file(test_db(), &id, "images/sponsor.png"));
    assert_eq!(invalid.reason, Reason::DuplicatePath);
    assert_eq!(
        fs::read(extensions.folder().join("club-tv/images/sponsor.png")).unwrap(),
        png(4, 3)
    );
    // Naming it too, then no longer, leaves it to the other.
    let mut layout = club_layout();
    extensions
        .update_layout(test_db(), &id, &change("Renamed", layout.clone()))
        .unwrap();
    layout["variants"]["wide"]["blocks"][2]
        .as_object_mut()
        .unwrap()
        .remove("image");
    extensions
        .update_layout(test_db(), &id, &change("Renamed", layout))
        .unwrap();
    assert!(files_of(&extensions, "club-tv").contains(&"images/sponsor.png".to_owned()));
    // Renaming a part leaves its package's name.
    let manifest = manifest_of(&extensions, "club-tv");
    assert_eq!(manifest.name, "Club TV");
    assert_eq!(manifest.layouts[1].name, "Renamed");
}

#[test]
fn a_part_of_a_package_of_ones_own_is_removed_with_its_files() {
    let (_dir, extensions) = data_folder();
    club_tv(&extensions);
    let into_club = PackageTarget::Existing("club-tv".to_owned());
    let copy = extensions
        .create_layout(
            test_db(),
            "Copy",
            LayoutStart::CopyOf("club-tv/layout"),
            &into_club,
        )
        .unwrap()
        .id;
    let starter = extensions
        .create_layout(test_db(), "Starter", LayoutStart::Starter, &into_club)
        .unwrap()
        .id;
    extensions.set_enabled(test_db(), &copy, false).unwrap();
    assert!(test_db().extension_state(&copy).unwrap().is_some());

    assert_eq!(
        extensions.remove_part(test_db(), &copy, false).unwrap(),
        Removed::Part(Kind::Layout)
    );
    assert_eq!(
        files_of(&extensions, "club-tv"),
        [
            "LICENSE",
            MANIFEST_FILE,
            "images/club.svg",
            "images/sponsor.png"
        ]
    );
    assert_eq!(extensions.layout(&copy).unwrap(), None);
    assert_eq!(test_db().extension_state(&copy).unwrap(), None);
    assert!(
        extensions
            .layout("club-tv/layout")
            .unwrap()
            .unwrap()
            .problem
            .is_none()
    );

    // No such part, and the last one without its package.
    for id in [
        copy.as_str(),
        "club-tv/nothing",
        "nothing/layout",
        "club-tv",
        "standard/theme",
    ] {
        assert!(
            matches!(
                extensions.remove_part(test_db(), id, true),
                Err(ExtensionError::Unknown(_) | ExtensionError::Builtin(_))
            ),
            "{id}"
        );
    }
    extensions.remove_part(test_db(), &starter, false).unwrap();
    assert!(matches!(
        extensions.remove_part(test_db(), "club-tv/layout", false),
        Err(ExtensionError::LastPart(id)) if id == "club-tv/layout"
    ));
    assert!(extensions.folder().join("club-tv").exists());
    assert_eq!(
        extensions
            .remove_part(test_db(), "club-tv/layout", true)
            .unwrap(),
        Removed::Package(Kind::Layout)
    );
    assert!(extensions.list().unwrap().is_empty());
    assert!(!test_db().package_state("club-tv").unwrap().own);

    // A part of an uploaded package stays.
    club_tv_as(&extensions, false);
    let before = files_of(&extensions, "club-tv");
    assert!(matches!(
        extensions.remove_part(test_db(), "club-tv/layout", true),
        Err(ExtensionError::ReadOnly(_))
    ));
    assert_eq!(files_of(&extensions, "club-tv"), before);
}
