use std::fs;
use std::io::{self, Cursor};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::certificate_file::Page;
use crate::extensions::listing::plain_files;
use crate::extensions::test_db;
use crate::extensions::{MANIFEST_FILE, MAX_IMAGE_EDGE, Package};

const SVG_FRAME: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="#0ea5e9"/></svg>"##;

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

/// The design of the package `club-frame`: a background, a logo that is
/// also an image field, a font of its own and a sponsor's image.
fn club_design() -> Value {
    json!({
        "page": "landscape",
        "paper": "#fffdf5",
        "background": {"file": "images/frame.svg"},
        "logo": "images/club.png",
        "fonts": [{"family": "Club Serif", "files": [
            {"file": "fonts/club-serif.woff2", "weight": "400 700"}
        ]}],
        "fields": [
            {"kind": "text", "text": "Certificate", "x": 20, "y": 18, "width": 257,
             "height": 24, "font": {"family": "Club Serif", "weight": 700}, "size": 44},
            {"kind": "name", "x": 30, "y": 85, "width": 237, "height": 20, "size": 36},
            {"kind": "image", "file": "images/sponsor.png", "x": 120, "y": 170,
             "width": 50, "height": 25},
            {"kind": "image", "file": "images/club.png", "x": 20, "y": 170,
             "width": 30, "height": 25}
        ]
    })
}

/// The package of the part `id` (`club-frame` of
/// `club-frame/certificate`); a package's id as it is.
fn package(id: &str) -> &str {
    id.split('/').next().unwrap()
}

/// The certificate design `club-frame/certificate` copied in by hand, with
/// a licence, marked as one of the editors' own.
fn club_frame(extensions: &Extensions) {
    club_frame_as(extensions, true);
}

/// The design of [`club_frame`], one of the editors' own if `own`.
fn club_frame_as(extensions: &Extensions, own: bool) {
    let mut design = club_design();
    design["id"] = json!("certificate");
    design["name"] = json!("Club frame");
    let manifest = json!({
        "format": "slotpilot.extension",
        "api": 1,
        "id": "club-frame",
        "name": "Club frame",
        "version": "2.1.0",
        "author": "The club",
        "license": "CC-BY-4.0",
        "certificates": [design],
    });
    let root = extensions.folder().join("club-frame");
    for (path, bytes) in [
        (MANIFEST_FILE, serde_json::to_vec_pretty(&manifest).unwrap()),
        ("fonts/club-serif.woff2", woff2()),
        ("images/frame.svg", SVG_FRAME.to_vec()),
        ("images/club.png", png(4, 3)),
        ("images/sponsor.png", png(2, 2)),
        ("LICENSE", b"Free.\n".to_vec()),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    test_db().set_package_own("club-frame", own).unwrap();
}

/// The design of the package of `id` (a design's or its package's), its
/// first.
fn design_of(extensions: &Extensions, id: &str) -> CertificateFile {
    let manifest = manifest_of(extensions, id);
    let id = format!("{}/{}", package(id), manifest.certificates[0].id);
    let entry = extensions.certificate_design(&id).unwrap().unwrap();
    assert_eq!(entry.problem, None, "{id}");
    entry.design().unwrap().clone()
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

fn refused(result: Result<CertificateEntry, ExtensionError>) -> Invalid {
    match result {
        Err(ExtensionError::Invalid(invalid)) => invalid,
        other => panic!("not refused as invalid: {other:?}"),
    }
}

fn unknown(result: Result<CertificateEntry, ExtensionError>) {
    assert!(
        matches!(result, Err(ExtensionError::Unknown(_))),
        "not unknown: {result:?}"
    );
}

/// The design as a change carries it.
fn value_of(design: &CertificateFile) -> Value {
    serde_json::to_value(design).unwrap()
}

fn change(name: &str, design: Value) -> CertificateChange {
    CertificateChange {
        name: name.to_owned(),
        design,
    }
}

#[test]
fn a_new_design_is_the_starter_layout_under_an_id_of_its_name() {
    let (_dir, extensions) = data_folder();
    let entry = extensions
        .create_certificate_design(test_db(), "Club frame", None, &PackageTarget::default())
        .unwrap();
    assert_eq!(entry.id, "club-frame/club-frame");
    assert_eq!(entry.name, "Club frame");
    assert_eq!(entry.version.as_deref(), Some("1.0.0"));
    assert_eq!(entry.problem, None);
    assert_eq!(entry.design(), Some(&starter_design()));
    assert_eq!(entry.page(), Some(Page::Portrait));
    let manifest = manifest_of(&extensions, "club-frame");
    assert_eq!(manifest.parts().len(), 1);
    assert_eq!((manifest.author, manifest.license), (None, None));
    assert!(manifest.themes.is_empty());
    assert!(test_db().package_state("club-frame").unwrap().own);
    assert_eq!(files_of(&extensions, "club-frame"), [MANIFEST_FILE]);
    // Listed as a design, never as a theme.
    let designs = extensions.certificate_designs().unwrap();
    assert_eq!(designs.len(), 1);
    assert_eq!(extensions.theme("club-frame/club-frame").unwrap(), None);

    // A taken id is told apart.
    let again = extensions
        .create_certificate_design(test_db(), "Club Frame!", None, &PackageTarget::default())
        .unwrap();
    assert_eq!(again.id, "club-frame-2/club-frame");
    // Nothing is left in the staging folders.
    let hidden: Vec<_> = fs::read_dir(extensions.folder())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with('.'))
        .collect();
    assert!(hidden.is_empty(), "{hidden:?}");
}

#[test]
fn a_new_design_never_gets_a_reserved_id() {
    let (_dir, extensions) = data_folder();
    // The names of the designs built in are free: a design's id has its
    // package in front.
    for (name, id, part) in [
        ("Classic", "classic", "classic"),
        ("Kids", "kids", "kids"),
        ("SlotPilot Motorsport", "motorsport", "motorsport"),
        ("Standard", "standard-2", "standard"),
        ("New", "new-2", "new"),
        ("!!!", "certificate", "certificate"),
        ("Größe", "groesse", "groesse"),
    ] {
        let entry = extensions
            .create_certificate_design(test_db(), name, None, &PackageTarget::default())
            .unwrap();
        assert_eq!(entry.package, id, "{name}");
        assert_eq!(entry.id, format!("{id}/{part}"), "{name}");
        assert_eq!(entry.problem, None, "{name}");
    }
    // A package of another kind takes the id.
    assert_eq!(
        extensions
            .create_theme(test_db(), "Retro", None, &PackageTarget::default())
            .unwrap()
            .id,
        "retro/retro"
    );
    assert_eq!(
        extensions
            .create_certificate_design(test_db(), "Retro", None, &PackageTarget::default())
            .unwrap()
            .id,
        "retro-2/retro"
    );
}

#[test]
fn a_name_must_be_given() {
    let (_dir, extensions) = data_folder();
    for name in ["", "   ", "Tab\there", &"x".repeat(61)] {
        let invalid = refused(extensions.create_certificate_design(
            test_db(),
            name,
            None,
            &PackageTarget::default(),
        ));
        assert_eq!(invalid.reason, Reason::BadValue, "{name:?}");
        assert_eq!(invalid.field.as_deref(), Some("name"));
    }
    assert!(extensions.list().unwrap().is_empty());
}

#[test]
fn a_copy_has_the_design_and_its_files() {
    let (_dir, extensions) = data_folder();
    club_frame(&extensions);
    let entry = extensions
        .create_certificate_design(
            test_db(),
            "Club copy",
            Some("club-frame/certificate"),
            &PackageTarget::default(),
        )
        .unwrap();
    assert_eq!(entry.id, "club-copy/club-copy");
    assert_eq!(entry.name, "Club copy");
    assert_eq!(entry.version.as_deref(), Some("1.0.0"));
    assert_eq!(entry.problem, None);
    assert_eq!(
        design_of(&extensions, "club-copy"),
        design_of(&extensions, "club-frame")
    );
    let manifest = manifest_of(&extensions, "club-copy");
    assert_eq!(manifest.author.as_deref(), Some("The club"));
    assert_eq!(manifest.license.as_deref(), Some("CC-BY-4.0"));
    assert_eq!(
        files_of(&extensions, "club-copy"),
        files_of(&extensions, "club-frame")
    );
    for path in ["images/club.png", "fonts/club-serif.woff2", "LICENSE"] {
        assert_eq!(
            fs::read(extensions.folder().join("club-copy").join(path)).unwrap(),
            fs::read(extensions.folder().join("club-frame").join(path)).unwrap(),
            "{path}"
        );
    }
    // A copy of a copy changed is of the change.
    let mut design = club_design();
    design["paper"] = json!("#eeeeee");
    extensions
        .update_certificate_design(
            test_db(),
            "club-copy/club-copy",
            &change("Club copy", design),
        )
        .unwrap();
    let third = extensions
        .create_certificate_design(
            test_db(),
            "Third",
            Some("club-copy/club-copy"),
            &PackageTarget::default(),
        )
        .unwrap();
    assert_eq!(third.design().unwrap().paper, "#eeeeee");
}

#[test]
fn only_designs_of_the_data_folder_are_copied() {
    let (_dir, extensions) = data_folder();
    let theme = extensions
        .create_theme(test_db(), "Club", None, &PackageTarget::default())
        .unwrap()
        .id;
    for copy_of in [
        theme.as_str(),
        "classic",
        "kids",
        "slotpilot-scanner",
        "standard",
        "nothing",
        "nothing/certificate",
        "../club",
    ] {
        unknown(extensions.create_certificate_design(
            test_db(),
            "Copy",
            Some(copy_of),
            &PackageTarget::default(),
        ));
    }
    // One with a problem cannot be copied.
    club_frame(&extensions);
    fs::remove_file(extensions.folder().join("club-frame/images/sponsor.png")).unwrap();
    assert!(matches!(
        extensions.create_certificate_design(test_db(), "Copy", Some("club-frame/certificate"), &PackageTarget::default()),
        Err(ExtensionError::Unusable(invalid)) if invalid.reason == Reason::MissingFile
    ));
    // Nothing was made.
    assert_eq!(extensions.list().unwrap().len(), 2);
}

#[test]
fn the_design_is_changed_whole() {
    let (_dir, extensions) = data_folder();
    let id = extensions
        .create_certificate_design(test_db(), "Club", None, &PackageTarget::default())
        .unwrap()
        .id;
    let design = json!({
        "page": "landscape",
        "paper": "#fef3c7",
        "fields": [
            {"kind": "name", "x": 10, "y": 20.5, "width": 277, "height": 30, "size": 40,
             "font": {"family": "Noto Serif Display", "weight": 700}, "align": "left"},
            {"kind": "logo", "x": 240, "y": 160, "width": 40, "height": 40}
        ]
    });
    let entry = extensions
        .update_certificate_design(test_db(), &id, &change("Club landscape", design.clone()))
        .unwrap();
    assert_eq!(entry.name, "Club landscape");
    assert_eq!(entry.problem, None);
    assert_eq!(
        entry.design(),
        Some(&CertificateFile::from_value(&design).unwrap())
    );
    assert_eq!(entry.page(), Some(Page::Landscape));
    // The version stays; the design read is the design given.
    assert_eq!(entry.version.as_deref(), Some("1.0.0"));
    assert_eq!(design_of(&extensions, &id).fields.len(), 2);
    // What the design reads as can be given back as it is.
    let read = value_of(&design_of(&extensions, &id));
    extensions
        .update_certificate_design(test_db(), &id, &change("Club landscape", read))
        .unwrap();
    assert_eq!(
        design_of(&extensions, &id),
        CertificateFile::from_value(&design).unwrap()
    );
}

#[test]
fn a_design_against_the_rules_is_refused_with_its_field() {
    let (_dir, extensions) = data_folder();
    club_frame(&extensions);
    let before = manifest_of(&extensions, "club-frame");
    let with = |change: &dyn Fn(&mut Value)| {
        let mut design = club_design();
        change(&mut design);
        design
    };
    for (design, reason, field) in [
        (
            with(&|d| d["fields"][1]["x"] = json!(-1)),
            Reason::BadValue,
            "certificate.fields[1].x",
        ),
        (
            with(&|d| d["fields"][1]["x"] = json!(290)),
            Reason::BadValue,
            "certificate.fields[1].x",
        ),
        (
            with(&|d| d["paper"] = json!("white")),
            Reason::BadColor,
            "certificate.paper",
        ),
        (
            with(&|d| d["fields"][0]["font"]["family"] = json!("Nowhere Sans")),
            Reason::UnknownFamily,
            "certificate.fields[0].font.family",
        ),
        (
            with(&|d| d["fields"][1]["fit"] = json!("cover")),
            Reason::UnknownValue,
            "certificate.fields[1].fit",
        ),
        (
            with(&|d| d["page"] = json!("a5")),
            Reason::BadValue,
            "certificate.page",
        ),
        // A file the package does not have.
        (
            with(&|d| d["background"]["file"] = json!("images/gone.png")),
            Reason::MissingFile,
            "certificate.background.file",
        ),
        (
            with(&|d| d["fields"][2]["file"] = json!("../club.png")),
            Reason::UnsafePath,
            "certificate.fields[2].file",
        ),
        // A font where an image is wanted.
        (
            with(&|d| d["logo"] = json!("fonts/club-serif.woff2")),
            Reason::WrongFileKind,
            "certificate.logo",
        ),
        (json!([]), Reason::BadManifest, "certificate"),
    ] {
        let invalid = refused(extensions.update_certificate_design(
            test_db(),
            "club-frame/certificate",
            &change("Club frame", design),
        ));
        assert_eq!(
            (invalid.reason, invalid.field.as_deref()),
            (reason, Some(field))
        );
    }
    let invalid = refused(extensions.update_certificate_design(
        test_db(),
        "club-frame/certificate",
        &change(" ", club_design()),
    ));
    assert_eq!(invalid.field.as_deref(), Some("name"));
    // Nothing refused changed anything.
    assert_eq!(manifest_of(&extensions, "club-frame"), before);
    assert!(files_of(&extensions, "club-frame").contains(&"images/sponsor.png".to_owned()));
}

#[test]
fn only_designs_of_the_data_folder_are_changed() {
    let (_dir, extensions) = data_folder();
    let theme = extensions
        .create_theme(test_db(), "Club", None, &PackageTarget::default())
        .unwrap()
        .id;
    let design = value_of(&starter_design());
    for id in [
        theme.as_str(),
        "classic",
        "slotpilot-scanner",
        "nothing",
        "..",
    ] {
        unknown(extensions.update_certificate_design(test_db(), id, &change("X", design.clone())));
        unknown(extensions.put_certificate_file(test_db(), id, "images/a.png", &png(2, 2)));
        unknown(extensions.delete_certificate_file(test_db(), id, "images/a.png"));
    }
    // And the theme editor changes no design.
    let id = extensions
        .create_certificate_design(test_db(), "Frame", None, &PackageTarget::default())
        .unwrap()
        .id;
    assert!(matches!(
        extensions.update_theme(
            test_db(),
            &id,
            &crate::extensions::ThemeChange {
                name: "X".into(),
                ..Default::default()
            }
        ),
        Err(ExtensionError::Unknown(_))
    ));
    // One with a problem is not changed.
    club_frame(&extensions);
    fs::remove_file(extensions.folder().join("club-frame/images/frame.svg")).unwrap();
    assert!(matches!(
        extensions.update_certificate_design(
            test_db(),
            "club-frame/certificate",
            &change("X", club_design())
        ),
        Err(ExtensionError::Unusable(_))
    ));
    assert!(matches!(
        extensions.put_certificate_file(
            test_db(),
            "club-frame/certificate",
            "images/frame.svg",
            SVG_FRAME
        ),
        Err(ExtensionError::Unusable(_))
    ));
}

#[test]
fn files_no_longer_named_are_removed() {
    let (_dir, extensions) = data_folder();
    club_frame(&extensions);
    let mut design = club_design();
    // No background, no sponsor, the logo only as a field's image.
    design.as_object_mut().unwrap().remove("background");
    design.as_object_mut().unwrap().remove("logo");
    design["fields"].as_array_mut().unwrap().remove(2);
    extensions
        .update_certificate_design(
            test_db(),
            "club-frame/certificate",
            &change("Club frame", design),
        )
        .unwrap();
    assert_eq!(
        files_of(&extensions, "club-frame"),
        [
            "LICENSE",
            "extension.json",
            "fonts/club-serif.woff2",
            "images/club.png"
        ]
    );
    // The font left too: its folder goes with it.
    extensions
        .update_certificate_design(
            test_db(),
            "club-frame/certificate",
            &change(
                "Club frame",
                json!({"page": "portrait", "fields": [
                    {"kind": "image", "file": "images/club.png", "x": 0, "y": 0,
                     "width": 10, "height": 10}
                ]}),
            ),
        )
        .unwrap();
    assert_eq!(
        files_of(&extensions, "club-frame"),
        ["LICENSE", "extension.json", "images/club.png"]
    );
    assert!(!extensions.folder().join("club-frame/fonts").exists());
    // A file put and never named stays until it is deleted.
    extensions
        .put_certificate_file(
            test_db(),
            "club-frame/certificate",
            "images/spare.png",
            &png(2, 2),
        )
        .unwrap();
    extensions
        .update_certificate_design(
            test_db(),
            "club-frame/certificate",
            &change("Club frame", value_of(&starter_design())),
        )
        .unwrap();
    assert_eq!(
        files_of(&extensions, "club-frame"),
        ["LICENSE", "extension.json", "images/spare.png"]
    );
}

#[test]
fn files_are_put_by_their_path_and_named_after() {
    let (_dir, extensions) = data_folder();
    let id = extensions
        .create_certificate_design(test_db(), "Club", None, &PackageTarget::default())
        .unwrap()
        .id;
    let entry = extensions
        .put_certificate_file(test_db(), &id, "images/frame.png", &png(8, 6))
        .unwrap();
    assert_eq!(entry.problem, None);
    // Not named yet: the design is as it was.
    assert_eq!(entry.design(), Some(&starter_design()));
    let checked = entry.checked.unwrap();
    assert!(checked.files.contains_key("images/frame.png"));
    extensions
        .put_certificate_file(test_db(), &id, "fonts/club-serif.woff2", &woff2())
        .unwrap();
    let script = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script><rect width="1" height="1"/></svg>"#;
    extensions
        .put_certificate_file(test_db(), &id, "images/logo.svg", script)
        .unwrap();
    let stored = fs::read(
        extensions
            .folder()
            .join(package(&id))
            .join("images/logo.svg"),
    )
    .unwrap();
    assert!(!String::from_utf8_lossy(&stored).contains("script"));
    extensions
        .put_certificate_file(test_db(), &id, "images/photo.jpg", &{
            let mut out = Vec::new();
            image::RgbImage::new(3, 3)
                .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Jpeg)
                .unwrap();
            out
        })
        .unwrap();
    // Then the design names them.
    let design = json!({
        "page": "portrait",
        "background": {"file": "images/frame.png"},
        "logo": "images/logo.svg",
        "fonts": [{"family": "Club Serif", "files": [{"file": "fonts/club-serif.woff2"}]}],
        "fields": [
            {"kind": "name", "x": 10, "y": 10, "width": 190, "height": 20, "size": 30,
             "font": {"family": "Club Serif"}},
            {"kind": "image", "file": "images/photo.jpg", "x": 10, "y": 40, "width": 20,
             "height": 20, "fit": "cover"}
        ]
    });
    let entry = extensions
        .update_certificate_design(test_db(), &id, &change("Club", design))
        .unwrap();
    let hash = entry.checked.unwrap().files["images/frame.png"]
        .hash
        .clone();
    // A file named is replaced in place; its hash changes.
    let entry = extensions
        .put_certificate_file(test_db(), &id, "images/frame.png", &png(9, 6))
        .unwrap();
    assert_ne!(entry.checked.unwrap().files["images/frame.png"].hash, hash);
    assert_eq!(
        extensions
            .package_file(package(&id), "images/frame.png")
            .unwrap()
            .bytes,
        png(9, 6)
    );
    assert_eq!(
        design_of(&extensions, &id).background.unwrap().file,
        "images/frame.png"
    );
}

#[test]
fn a_file_of_the_wrong_content_or_path_is_refused() {
    let (_dir, extensions) = data_folder();
    club_frame(&extensions);
    let before = files_of(&extensions, "club-frame");
    for (path, bytes, reason) in [
        // Content and extension do not fit.
        ("images/a.png", woff2(), Reason::TypeMismatch),
        ("images/a.svg", png(2, 2), Reason::TypeMismatch),
        ("fonts/a.woff2", png(2, 2), Reason::TypeMismatch),
        ("fonts/a.ttf", woff2(), Reason::TypeMismatch),
        ("images/a.png", b"just text".to_vec(), Reason::TypeMismatch),
        (
            "images/a.png",
            b"\x89PNG\r\n\x1a\nbroken".to_vec(),
            Reason::TypeMismatch,
        ),
        (
            "images/a.png",
            png(MAX_IMAGE_EDGE + 1, 1),
            Reason::ImageTooLarge,
        ),
        // A path against the rules, or of no image nor font.
        ("../a.png", png(2, 2), Reason::UnsafePath),
        ("/a.png", png(2, 2), Reason::UnsafePath),
        ("images/.a.png", png(2, 2), Reason::BadPath),
        ("images/a b.png", png(2, 2), Reason::BadPath),
        ("a/b/c/d/e.png", png(2, 2), Reason::BadPath),
        ("images/a.PNG", png(2, 2), Reason::ForbiddenFile),
        ("images/a.gif", png(2, 2), Reason::ForbiddenFile),
        ("images", png(2, 2), Reason::ForbiddenFile),
        ("LICENSE", b"Mine.\n".to_vec(), Reason::ForbiddenFile),
        ("notes.txt", b"Mine.\n".to_vec(), Reason::ForbiddenFile),
        (MANIFEST_FILE, b"{}".to_vec(), Reason::ForbiddenFile),
    ] {
        let invalid = refused(extensions.put_certificate_file(
            test_db(),
            "club-frame/certificate",
            path,
            &bytes,
        ));
        assert_eq!(invalid.reason, reason, "{path}");
        assert_eq!(invalid.file.as_deref(), Some(path), "{path}");
    }
    // Two paths that differ only in case.
    let invalid = refused(extensions.put_certificate_file(
        test_db(),
        "club-frame/certificate",
        "images/Club.png",
        &png(2, 2),
    ));
    assert_eq!(invalid.reason, Reason::DuplicatePath);
    // Too large for its kind.
    let mut font = woff2();
    font.resize(crate::extensions::MAX_FONT_BYTES as usize + 1, 0);
    let invalid = refused(extensions.put_certificate_file(
        test_db(),
        "club-frame/certificate",
        "fonts/big.woff2",
        &font,
    ));
    assert_eq!(invalid.reason, Reason::FileTooLarge);
    // A font where the design wants an image.
    let invalid = refused(extensions.put_certificate_file(
        test_db(),
        "club-frame/certificate",
        "images/club.png",
        &woff2(),
    ));
    assert_eq!(invalid.reason, Reason::TypeMismatch);
    // Nothing refused changed anything.
    assert_eq!(files_of(&extensions, "club-frame"), before);
}

#[test]
fn a_file_is_deleted_only_when_nothing_names_it() {
    let (_dir, extensions) = data_folder();
    club_frame(&extensions);
    for (path, field) in [
        ("images/frame.svg", "certificate.background.file"),
        ("images/club.png", "certificate.logo"),
        (
            "fonts/club-serif.woff2",
            "certificate.fonts[0].files[0].file",
        ),
        ("images/sponsor.png", "certificate.fields[2].file"),
    ] {
        let invalid =
            refused(extensions.delete_certificate_file(test_db(), "club-frame/certificate", path));
        assert_eq!(
            (
                invalid.reason,
                invalid.field.as_deref(),
                invalid.file.as_deref()
            ),
            (Reason::MissingFile, Some(field), Some(path))
        );
    }
    // The logo is still an image field's once the design no longer has it
    // as its logo.
    let mut design = club_design();
    design.as_object_mut().unwrap().remove("logo");
    extensions
        .update_certificate_design(
            test_db(),
            "club-frame/certificate",
            &change("Club frame", design),
        )
        .unwrap();
    assert!(files_of(&extensions, "club-frame").contains(&"images/club.png".to_owned()));
    let invalid = refused(extensions.delete_certificate_file(
        test_db(),
        "club-frame/certificate",
        "images/club.png",
    ));
    assert_eq!(invalid.field.as_deref(), Some("certificate.fields[3].file"));

    // One nothing names goes, and its folder if it is left empty.
    extensions
        .put_certificate_file(
            test_db(),
            "club-frame/certificate",
            "extra/spare.png",
            &png(2, 2),
        )
        .unwrap();
    let entry = extensions
        .delete_certificate_file(test_db(), "club-frame/certificate", "extra/spare.png")
        .unwrap();
    assert_eq!(entry.problem, None);
    assert!(!extensions.folder().join("club-frame/extra").exists());
    // One that is not there changes nothing.
    let before = files_of(&extensions, "club-frame");
    extensions
        .delete_certificate_file(test_db(), "club-frame/certificate", "images/never.png")
        .unwrap();
    assert_eq!(files_of(&extensions, "club-frame"), before);
    // Neither the manifest nor a text, nor a path against the rules.
    for (path, reason) in [
        (MANIFEST_FILE, Reason::ForbiddenFile),
        ("LICENSE", Reason::ForbiddenFile),
        ("../club-frame/extension.json", Reason::UnsafePath),
    ] {
        assert_eq!(
            refused(extensions.delete_certificate_file(test_db(), "club-frame/certificate", path))
                .reason,
            reason,
            "{path}"
        );
    }
    assert_eq!(files_of(&extensions, "club-frame"), before);
}

#[test]
fn two_changes_at_once_lose_nothing_and_mix_nothing() {
    let (_dir, extensions) = data_folder();
    let id = extensions
        .create_certificate_design(test_db(), "Club", None, &PackageTarget::default())
        .unwrap()
        .id;
    let changes: Vec<CertificateChange> = (0..4)
        .map(|n| {
            let mut design = value_of(&starter_design());
            design["paper"] = json!(format!("#{n}{n}{n}{n}{n}{n}"));
            design["fields"][1]["text"] = json!(format!("Certificate {n}"));
            change(&format!("Club {n}"), design)
        })
        .collect();
    let mut threads = Vec::new();
    for change in changes.clone() {
        let extensions = extensions.clone();
        let id = id.clone();
        threads.push(thread::spawn(move || {
            // The database of this thread knows the package too.
            test_db().set_package_own(package(&id), true).unwrap();
            extensions
                .update_certificate_design(test_db(), &id, &change)
                .map(|_| ())
        }));
    }
    let paths: Vec<String> = (0..4).map(|n| format!("images/file-{n}.png")).collect();
    for path in paths.clone() {
        let extensions = extensions.clone();
        let id = id.clone();
        threads.push(thread::spawn(move || {
            // The database of this thread knows the package too.
            test_db().set_package_own(package(&id), true).unwrap();
            extensions
                .put_certificate_file(test_db(), &id, &path, &png(2, 2))
                .map(|_| ())
        }));
    }
    for thread in threads {
        thread.join().unwrap().unwrap();
    }
    // Every file is there.
    let files = files_of(&extensions, &id);
    for path in &paths {
        assert!(files.contains(path), "{path}");
    }
    // The design is one change's, whole.
    let manifest = manifest_of(&extensions, &id);
    let last = changes
        .iter()
        .find(|change| change.name == manifest.certificates[0].name)
        .unwrap();
    assert_eq!(
        manifest.certificates[0].content,
        CertificateFile::from_value(&last.design).unwrap()
    );
}

#[test]
fn a_listing_while_a_design_is_written_never_shows_a_problem() {
    let (_dir, extensions) = data_folder();
    club_frame(&extensions);
    let done = Arc::new(AtomicBool::new(false));
    let readers: Vec<_> = (0..3)
        .map(|_| {
            let extensions = extensions.clone();
            let done = done.clone();
            thread::spawn(move || {
                let mut looks = 0;
                while !done.load(Ordering::SeqCst) {
                    let listed: Vec<Package> = extensions.list().unwrap();
                    assert_eq!(listed.len(), 1);
                    assert_eq!(listed[0].problem, None);
                    let designs = extensions.certificate_designs().unwrap();
                    assert_eq!(designs[0].problem, None);
                    let entry = extensions
                        .certificate_design("club-frame/certificate")
                        .unwrap()
                        .unwrap();
                    assert_eq!(entry.problem, None);
                    let checked = entry.checked.as_ref().unwrap();
                    for used in entry.design().unwrap().files() {
                        assert!(checked.files.contains_key(&used.path), "{}", used.path);
                    }
                    looks += 1;
                }
                looks
            })
        })
        .collect();
    // Enough rounds that a reader meets a file removed while it checks
    // the package.
    const ROUNDS: usize = 300;
    for round in 0..ROUNDS {
        // A new background under a new name, named, the old one removed.
        let (path, bytes) = if round % 2 == 0 {
            ("images/frame-a.png", png(2, 2))
        } else {
            ("images/frame-b.svg", SVG_FRAME.to_vec())
        };
        extensions
            .put_certificate_file(test_db(), "club-frame/certificate", path, &bytes)
            .unwrap();
        let mut design = club_design();
        design["background"]["file"] = json!(path);
        design["paper"] = json!(format!("#{round:06x}"));
        extensions
            .update_certificate_design(
                test_db(),
                "club-frame/certificate",
                &change(&format!("Club {round}"), design),
            )
            .unwrap();
        // A file named, replaced in place; a spare one put and deleted.
        extensions
            .put_certificate_file(
                test_db(),
                "club-frame/certificate",
                "images/sponsor.png",
                &png(3, 3),
            )
            .unwrap();
        extensions
            .put_certificate_file(
                test_db(),
                "club-frame/certificate",
                "images/spare.png",
                &png(2, 2),
            )
            .unwrap();
        extensions
            .delete_certificate_file(test_db(), "club-frame/certificate", "images/spare.png")
            .unwrap();
    }
    done.store(true, Ordering::SeqCst);
    for reader in readers {
        assert!(reader.join().unwrap() > 0);
    }
    assert_eq!(
        design_of(&extensions, "club-frame").paper,
        format!("#{:06x}", ROUNDS - 1)
    );
}

#[test]
fn an_export_has_the_changes() {
    let (_dir, extensions) = data_folder();
    club_frame(&extensions);
    let id = extensions
        .create_certificate_design(
            test_db(),
            "Club look",
            Some("club-frame/certificate"),
            &PackageTarget::default(),
        )
        .unwrap()
        .id;
    extensions
        .put_certificate_file(test_db(), &id, "images/seal.png", &png(6, 6))
        .unwrap();
    let mut design = club_design();
    design["background"]["file"] = json!("images/seal.png");
    extensions
        .update_certificate_design(test_db(), &id, &change("Club look", design))
        .unwrap();
    let archive = extensions.export(package(&id)).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).unwrap();
    let mut manifest = String::new();
    let folder = package(&id);
    io::Read::read_to_string(
        &mut zip.by_name(&format!("{folder}/extension.json")).unwrap(),
        &mut manifest,
    )
    .unwrap();
    let manifest = Manifest::from_json(&manifest).unwrap();
    assert_eq!(manifest.name, "Club look");
    assert_eq!(manifest.certificates.len(), 1);
    let design = manifest.certificates[0].content.clone();
    assert_eq!(design.background.unwrap().file, "images/seal.png");
    let mut seal = Vec::new();
    io::Read::read_to_end(
        &mut zip.by_name(&format!("{folder}/images/seal.png")).unwrap(),
        &mut seal,
    )
    .unwrap();
    assert_eq!(seal, png(6, 6));
    assert!(zip.by_name(&format!("{folder}/images/frame.svg")).is_err());
    // And it imports again as it was.
    let (_other, again) = data_folder();
    let archive = extensions.export(package(&id)).unwrap();
    let package = again.import(test_db(), &archive, false).unwrap();
    assert_eq!(package.problem, None);
    assert_eq!(design_of(&again, &id), design_of(&extensions, &id));
}

#[test]
fn a_design_of_an_uploaded_package_is_copied_not_changed() {
    let (_dir, extensions) = data_folder();
    club_frame_as(&extensions, false);
    let before = files_of(&extensions, "club-frame");
    let id = "club-frame/certificate";
    let read_only = |result: Result<CertificateEntry, ExtensionError>| matches!(result, Err(ExtensionError::ReadOnly(named)) if named == id);
    assert!(read_only(extensions.update_certificate_design(
        test_db(),
        id,
        &change("Mine", club_design())
    )));
    assert!(read_only(extensions.put_certificate_file(
        test_db(),
        id,
        "images/a.png",
        &png(2, 2)
    )));
    assert!(read_only(extensions.delete_certificate_file(
        test_db(),
        id,
        "images/sponsor.png"
    )));
    assert_eq!(files_of(&extensions, "club-frame"), before);
    let copy = extensions
        .create_certificate_design(test_db(), "Mine", Some(id), &PackageTarget::default())
        .unwrap();
    assert_eq!(copy.id, "mine/mine");
    assert_eq!(
        design_of(&extensions, "mine"),
        design_of(&extensions, "club-frame")
    );
    extensions
        .update_certificate_design(test_db(), "mine/mine", &change("Mine", club_design()))
        .unwrap();
}
