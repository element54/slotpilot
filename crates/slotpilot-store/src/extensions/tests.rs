use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Write};
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use super::check::hex;
use super::listing::plain_files;
use super::*;
use crate::backup::STALE_AFTER;
use crate::certificate_file::Page;
use crate::certificates::CertificateDesign;
use crate::db::Database;
use crate::extension_state::ApprovedPlugins;
use crate::melodies::AudioType;
use crate::photos::ImageType;
use crate::plugin_file::{MoreRights, PluginRights, Role};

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

/// The manifest of a package `id` with one theme, `colours`.
fn manifest_value(id: &str) -> Value {
    json!({
        "format": "slotpilot.extension",
        "api": 1,
        "id": id,
        "name": "Club colours",
        "version": "1.0.0",
        "author": "The club",
        "license": "CC-BY-4.0",
        "themes": [{
            "id": "colours",
            "name": "Club colours",
            "light": {"accent": "#0ea5e9"},
            "dark": {"bg": "#05070a", "accent": "#38bdf8", "leader": "#facc15"},
            "fonts": {
                "text": {"family": "Club Sans", "files": [
                    {"file": "fonts/club-sans.woff2", "weight": "100 900", "style": "normal"}
                ]},
                "numbers": {"family": "JetBrains Mono"},
                "headings": {"family": "Jost"}
            },
            "logo": {"light": "images/logo.svg"},
            "background": {"dark": "images/track.png", "fit": "cover"}
        }]
    })
}

fn json_bytes(value: &Value) -> Vec<u8> {
    serde_json::to_vec_pretty(value).unwrap()
}

/// The files of a valid theme `id`.
fn theme_files(id: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        (MANIFEST_FILE.into(), json_bytes(&manifest_value(id))),
        ("fonts/club-sans.woff2".into(), woff2()),
        ("images/logo.svg".into(), SVG_LOGO.to_vec()),
        ("images/track.png".into(), png(4, 3)),
        ("LICENSE".into(), b"Free to use.\n".to_vec()),
    ]
}

/// Those files with `manifest` changed.
fn with_manifest(id: &str, change: impl FnOnce(&mut Value)) -> Vec<(String, Vec<u8>)> {
    let mut manifest = manifest_value(id);
    change(&mut manifest);
    let mut files = theme_files(id);
    files[0].1 = json_bytes(&manifest);
    files
}

fn zip_of<S: AsRef<str>>(files: &[(S, Vec<u8>)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        zip.start_file(name.as_ref(), SimpleFileOptions::default())
            .unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn with_file(
    mut files: Vec<(String, Vec<u8>)>,
    name: &str,
    content: &[u8],
) -> Vec<(String, Vec<u8>)> {
    files.push((name.into(), content.to_vec()));
    files
}

fn data_folder() -> (TempDir, Extensions) {
    let dir = tempfile::tempdir().unwrap();
    let extensions = Extensions::new(dir.path());
    (dir, extensions)
}

/// A database of its own, for what is kept of the packages.
fn db() -> Database {
    Database::open_in_memory().unwrap()
}

/// Writes the files of a package by hand into `extensions/<folder>/`.
fn copy_in(extensions: &Extensions, folder: &str, files: &[(String, Vec<u8>)]) {
    let root = extensions.folder().join(folder);
    for (name, content) in files {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}

fn invalid(result: Result<Package, ExtensionError>) -> Invalid {
    match result {
        Err(ExtensionError::Invalid(invalid)) => invalid,
        other => panic!("not refused as invalid: {other:?}"),
    }
}

fn reason_of(files: &[(String, Vec<u8>)]) -> Reason {
    let (_dir, extensions) = data_folder();
    invalid(extensions.import(test_db(), &zip_of(files), false)).reason
}

/// What `extensions/` holds, hidden folders too.
fn names_in(extensions: &Extensions) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(extensions.folder())
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Every file below `folder` with its content.
fn contents(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    plain_files(folder, "", &mut files).unwrap();
    files
        .into_iter()
        .map(|(name, path)| (name, fs::read(path).unwrap()))
        .collect()
}

#[test]
fn a_valid_theme_is_imported_and_listed() {
    let (_dir, extensions) = data_folder();
    assert!(extensions.list().unwrap().is_empty());
    let package = extensions
        .import(test_db(), &zip_of(&theme_files("club-colours")), false)
        .unwrap();
    assert_eq!(package.id, "club-colours");
    assert_eq!(
        package.parts,
        [PartHeader {
            kind: Kind::Theme,
            id: "colours".into(),
            name: Some("Club colours".into())
        }]
    );
    assert_eq!(package.name.as_deref(), Some("Club colours"));
    assert_eq!(package.version.as_deref(), Some("1.0.0"));
    assert_eq!(package.author.as_deref(), Some("The club"));
    assert_eq!(package.api, Some(1));
    assert_eq!(package.problem, None);
    let checked = package.checked.as_ref().unwrap();
    let theme = &checked.manifest.theme("colours").unwrap().content;
    assert_eq!(theme.dark["leader"], "#facc15");
    assert_eq!(theme.fonts["headings"].family, "Jost");
    assert_eq!(checked.manifest.author.as_deref(), Some("The club"));
    assert_eq!(
        checked.files.keys().collect::<Vec<_>>(),
        [
            "LICENSE",
            "extension.json",
            "fonts/club-sans.woff2",
            "images/logo.svg",
            "images/track.png"
        ]
    );
    assert_eq!(
        checked.files["fonts/club-sans.woff2"].kind,
        FileKind::Font(FontType::Woff2)
    );
    assert!(package.size_bytes > 0);
    assert_eq!(extensions.list().unwrap(), vec![package]);
    assert_eq!(names_in(&extensions), ["club-colours"]);
}

#[test]
fn a_manifest_written_back_reads_the_same() {
    let manifest = Manifest::from_value(manifest_value("club")).unwrap();
    assert_eq!(Manifest::from_json(&manifest.to_json()).unwrap(), manifest);
    assert!(
        manifest
            .to_json()
            .starts_with("{\n  \"format\": \"slotpilot.extension\"")
    );
}

#[test]
fn a_zipped_folder_is_taken_off() {
    let (_dir, extensions) = data_folder();
    let files: Vec<(String, Vec<u8>)> = theme_files("club")
        .into_iter()
        .map(|(name, content)| (format!("my-theme/{name}"), content))
        .collect();
    extensions
        .import(test_db(), &zip_of(&files), false)
        .unwrap();
    assert!(extensions.folder().join("club/extension.json").is_file());
}

#[test]
fn paths_that_leave_the_package_are_refused() {
    for name in ["../evil.png", "images/../../evil.png", "a\\..\\evil.png"] {
        let files = with_file(theme_files("club"), name, &png(1, 1));
        assert_eq!(reason_of(&files), Reason::UnsafePath, "{name}");
    }
}

#[test]
fn absolute_paths_are_refused() {
    // The ZIP writer keeps the name as given.
    let files = with_file(theme_files("club"), "/etc/evil.png", &png(1, 1));
    let zip = zip_of(&files);
    assert!(
        ZipArchive::new(Cursor::new(&zip))
            .unwrap()
            .file_names()
            .any(|name| name.unwrap() == "/etc/evil.png")
    );
    let (_dir, extensions) = data_folder();
    assert_eq!(
        invalid(extensions.import(test_db(), &zip, false)).reason,
        Reason::UnsafePath
    );
}

#[test]
fn links_in_the_archive_are_refused() {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in theme_files("club") {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(&content).unwrap();
    }
    zip.add_symlink(
        "images/more.png",
        "/etc/passwd",
        SimpleFileOptions::default(),
    )
    .unwrap();
    let zip = zip.finish().unwrap().into_inner();
    let (_dir, extensions) = data_folder();
    let refused = invalid(extensions.import(test_db(), &zip, false));
    assert_eq!(refused.reason, Reason::UnsafePath);
    assert_eq!(refused.file.as_deref(), Some("images/more.png"));
}

#[test]
fn paths_equal_but_for_case_are_refused() {
    let files = with_file(theme_files("club"), "images/Logo.svg", SVG_LOGO);
    assert_eq!(reason_of(&files), Reason::DuplicatePath);
    let files = with_file(theme_files("club"), "Images/other.svg", SVG_LOGO);
    assert_eq!(reason_of(&files), Reason::DuplicatePath);
}

#[test]
fn paths_against_the_rules_are_refused() {
    for name in [
        "images/.hidden.png",
        ".images/a.png",
        "images/a b.png",
        "images/ä.png",
        "a/b/c/d/e.png",
        // Windows would open a device, not a file.
        "images/com3.png",
        "aux.svg",
        "images/NUL.txt",
        "lpt1/a.png",
        "con",
    ] {
        let files = with_file(theme_files("club"), name, &png(1, 1));
        assert_eq!(reason_of(&files), Reason::BadPath, "{name}");
    }
    // Names that only begin like a device are files.
    for name in ["images/com0.png", "images/com10.png", "images/console.png"] {
        let files = with_file(theme_files("club"), name, &png(1, 1));
        let (_dir, extensions) = data_folder();
        let imported = extensions.import(test_db(), &zip_of(&files), false);
        assert!(imported.is_ok(), "{name}: {imported:?}");
    }
    let long = format!("images/{}.png", "a".repeat(120));
    let files = with_file(theme_files("club"), &long, &png(1, 1));
    assert_eq!(reason_of(&files), Reason::BadPath);
}

#[test]
fn files_of_other_types_are_refused_by_name() {
    for name in [
        "app.js",
        "index.html",
        "style.css",
        "images/logo.PNG",
        "fonts/extension.json",
    ] {
        let files = with_file(theme_files("club"), name, b"x");
        let (_dir, extensions) = data_folder();
        let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
        assert_eq!(refused.reason, Reason::ForbiddenFile, "{name}");
        assert_eq!(refused.file.as_deref(), Some(name));
    }
}

#[test]
fn files_whose_content_does_not_fit_their_extension_are_refused() {
    for (name, content) in [
        (
            "fonts/club-sans.woff2",
            &b"<html><script>alert(1)</script></html>"[..],
        ),
        ("fonts/other.ttf", b"wOF2...."),
        ("images/track.png", b"\xff\xd8\xff\xe0 a jpeg"),
        ("images/logo.svg", b"<html></html>"),
        ("README.md", b"\xff\xfe not text"),
    ] {
        let mut files: Vec<(String, Vec<u8>)> = theme_files("club")
            .into_iter()
            .filter(|(path, _)| path != name)
            .collect();
        files.push((name.into(), content.to_vec()));
        let (_dir, extensions) = data_folder();
        let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
        assert_eq!(refused.reason, Reason::TypeMismatch, "{name}");
        assert_eq!(refused.file.as_deref(), Some(name));
    }
}

#[test]
fn fonts_of_each_type_are_taken() {
    let mut files = theme_files("club");
    for (name, content) in [
        ("fonts/a.woff", &b"wOFF...."[..]),
        ("fonts/b.ttf", b"\0\x01\0\0...."),
        ("fonts/c.otf", b"OTTO...."),
        ("fonts/d.ttf", b"true...."),
        ("notes.txt", b"hello"),
        ("LICENSE-OFL.md", b"OFL"),
    ] {
        files.push((name.into(), content.to_vec()));
    }
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&files), false)
        .unwrap();
}

#[test]
fn too_many_files_are_refused() {
    let mut files = theme_files("club");
    for n in 0..MAX_FILES {
        files.push((format!("notes/{n}.txt"), b"x".to_vec()));
    }
    assert_eq!(reason_of(&files), Reason::TooManyEntries);
}

#[test]
fn too_large_files_are_refused() {
    let big = vec![0u8; (MAX_FONT_BYTES + 1) as usize];
    let mut font = woff2();
    font.extend_from_slice(&big);
    let mut files = theme_files("club");
    files[1].1 = font;
    let (_dir, extensions) = data_folder();
    let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
    assert_eq!(refused.reason, Reason::FileTooLarge);
    assert_eq!(refused.file.as_deref(), Some("fonts/club-sans.woff2"));

    let mut files = theme_files("club");
    for n in 0..6 {
        files.push((format!("images/big-{n}.png"), vec![0; 9 * 1024 * 1024]));
    }
    assert_eq!(reason_of(&files), Reason::UnpackedTooLarge);
}

/// Makes every size in the archive's headers claim `size` bytes.
fn claim_sizes(zip: &mut [u8], size: u32) {
    let size = size.to_le_bytes();
    let mut at = 0;
    while at + 46 <= zip.len() {
        match &zip[at..at + 4] {
            b"PK\x03\x04" => zip[at + 22..at + 26].copy_from_slice(&size),
            b"PK\x01\x02" => zip[at + 24..at + 28].copy_from_slice(&size),
            _ => {}
        }
        at += 1;
    }
}

#[test]
fn a_file_larger_than_its_header_claims_is_refused_while_unpacking() {
    let mut font = woff2();
    font.extend_from_slice(&vec![0u8; 6 * 1024 * 1024]);
    let mut files = theme_files("club");
    files[1].1 = font;
    let mut zip = zip_of(&files);
    assert!(zip.len() < 1024 * 1024, "the zeros pack small");
    claim_sizes(&mut zip, 100);
    let (_dir, extensions) = data_folder();
    let refused = invalid(extensions.import(test_db(), &zip, false));
    assert!(
        matches!(
            refused.reason,
            Reason::NotAZip | Reason::FileTooLarge | Reason::UnpackedTooLarge
        ),
        "{refused:?}"
    );
    assert_eq!(names_in(&extensions), Vec::<String>::new());
}

#[test]
fn an_archive_larger_than_allowed_is_refused_unread() {
    let (_dir, extensions) = data_folder();
    let archive = vec![0u8; MAX_ARCHIVE_BYTES as usize + 1];
    assert!(matches!(
        extensions.import(test_db(), &archive, false),
        Err(ExtensionError::TooLarge)
    ));
}

#[test]
fn something_else_than_a_zip_is_refused() {
    let (_dir, extensions) = data_folder();
    assert_eq!(
        invalid(extensions.import(test_db(), b"not a zip", false)).reason,
        Reason::NotAZip
    );
}

#[test]
fn images_with_too_long_a_side_are_refused() {
    let mut files = theme_files("club");
    files[3].1 = png(MAX_IMAGE_EDGE + 1, 1);
    assert_eq!(reason_of(&files), Reason::ImageTooLarge);
}

#[test]
fn an_archive_without_a_manifest_is_refused() {
    let files: Vec<(String, Vec<u8>)> = theme_files("club").into_iter().skip(1).collect();
    assert_eq!(reason_of(&files), Reason::NoManifest);
}

#[test]
fn a_manifest_of_another_format_is_refused() {
    let files = with_manifest("club", |m| m["format"] = json!("slotpilot.track"));
    assert_eq!(reason_of(&files), Reason::WrongFormat);
    let mut files = theme_files("club");
    files[0].1 = b"{ not json".to_vec();
    assert_eq!(reason_of(&files), Reason::BadManifest);
}

#[test]
fn bad_values_of_a_theme_are_refused_with_their_field() {
    for (change, reason, field) in [
        (
            json!({"dark": {"nope": "#000000"}}),
            Reason::UnknownValue,
            "dark.nope",
        ),
        (
            json!({"dark": {"accent": "red;}"}}),
            Reason::BadColor,
            "dark.accent",
        ),
        (
            json!({"fonts": {"text": {"family": "Club\"Sans", "files": [{"file": "fonts/club-sans.woff2"}]}}}),
            Reason::BadFamily,
            "fonts.text.family",
        ),
        (
            json!({"fonts": {"text": {"family": "Comic Club"}}}),
            Reason::UnknownFamily,
            "fonts.text.family",
        ),
    ] {
        let files = with_manifest("club", |m| {
            let mut theme = change.clone();
            theme["id"] = json!("colours");
            theme["name"] = json!("Colours");
            m["themes"] = json!([theme]);
        });
        let (_dir, extensions) = data_folder();
        let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
        assert_eq!(
            (refused.reason, refused.field.as_deref()),
            (reason, Some(format!("themes[0].{field}").as_str())),
            "{change}"
        );
    }
}

#[test]
fn a_file_the_theme_names_must_be_there() {
    let files: Vec<(String, Vec<u8>)> = theme_files("club")
        .into_iter()
        .filter(|(name, _)| name != "images/logo.svg")
        .collect();
    let (_dir, extensions) = data_folder();
    let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
    assert_eq!(refused.reason, Reason::MissingFile);
    assert_eq!(refused.file.as_deref(), Some("images/logo.svg"));
    assert_eq!(refused.field.as_deref(), Some("themes[0].logo.light"));
}

#[test]
fn bad_ids_are_refused() {
    for id in ["Club", "-club", "club_colours", "", &"a".repeat(41)] {
        let files = with_manifest("club", |m| m["id"] = json!(id));
        assert_eq!(reason_of(&files), Reason::BadId, "{id:?}");
    }
    assert!(is_valid_id("a"));
    assert!(is_valid_id("9-club-2"));
    assert!(is_valid_id(&"a".repeat(40)));
}

#[test]
fn reserved_ids_and_the_builtin_prefix_are_refused() {
    for id in RESERVED_IDS
        .iter()
        .map(|id| id.to_string())
        .chain(["slotpilot-neon".to_owned(), "slotpilot-x".to_owned()])
    {
        for replace in [false, true] {
            let (_dir, extensions) = data_folder();
            let refused =
                invalid(extensions.import(test_db(), &zip_of(&theme_files(&id)), replace));
            assert_eq!(refused.reason, Reason::ReservedId, "{id}");
        }
    }
    assert!(!is_reserved_id("slotpilot"));
    assert!(!is_reserved_id("my-slotpilot-theme"));
}

#[test]
fn the_id_must_be_the_folders_name() {
    let (_dir, extensions) = data_folder();
    copy_in(&extensions, "other", &theme_files("club"));
    let listed = extensions.list().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, "other");
    assert_eq!(
        listed[0].problem.as_ref().unwrap().reason,
        Reason::IdMismatch
    );
    assert_eq!(listed[0].name.as_deref(), Some("Club colours"));
    assert!(listed[0].checked.is_none());
}

#[test]
fn leftovers_of_macos_are_passed_over() {
    let mut files = theme_files("club");
    files.push((
        "__MACOSX/._extension.json".into(),
        b"\0\x05\x16\x07".to_vec(),
    ));
    files.push((
        "__MACOSX/images/._logo.svg".into(),
        b"\0\x05\x16\x07".to_vec(),
    ));
    files.push((".DS_Store".into(), b"\0\0\0\x01Bud1".to_vec()));
    files.push(("images/.DS_Store".into(), b"\0\0\0\x01Bud1".to_vec()));
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&files), false)
        .unwrap();
    let stored: Vec<String> = contents(&extensions.folder().join("club"))
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert!(
        !stored
            .iter()
            .any(|name| name.contains("MACOSX") || name.contains("DS_Store"))
    );

    // Copied in by hand as well.
    copy_in(
        &extensions,
        "club",
        &[("images/.DS_Store".into(), b"x".to_vec())],
    );
    assert_eq!(extensions.list().unwrap()[0].problem, None);
}

#[test]
fn a_package_for_a_newer_api_has_a_problem() {
    let files = with_manifest("club", |m| {
        m["api"] = json!(EXTENSION_API + 1);
        m["themes"][0]["newer"] = json!({"what": "ever"});
    });
    let (_dir, extensions) = data_folder();
    assert_eq!(
        invalid(extensions.import(test_db(), &zip_of(&files), false)).reason,
        Reason::ApiTooNew
    );
    copy_in(&extensions, "club", &files);
    let listed = &extensions.list().unwrap()[0];
    assert_eq!(listed.problem.as_ref().unwrap().reason, Reason::ApiTooNew);
    assert_eq!(listed.api, Some(EXTENSION_API + 1));
}

#[test]
fn a_package_copied_in_by_hand_with_a_script_has_a_problem() {
    let (_dir, extensions) = data_folder();
    copy_in(
        &extensions,
        "club",
        &with_file(theme_files("club"), "app.js", b"alert(1)"),
    );
    let listed = &extensions.list().unwrap()[0];
    let problem = listed.problem.as_ref().unwrap();
    assert_eq!(problem.reason, Reason::ForbiddenFile);
    assert_eq!(problem.file.as_deref(), Some("app.js"));
    // Its parts are listed as far as its manifest can be read.
    assert_eq!(listed.parts.len(), 1);
    assert_eq!(listed.parts[0].kind, Kind::Theme);
}

#[cfg(unix)]
#[test]
fn a_package_copied_in_by_hand_with_a_link_has_a_problem() {
    let (_dir, extensions) = data_folder();
    copy_in(&extensions, "club", &theme_files("club"));
    std::os::unix::fs::symlink("/etc/passwd", extensions.folder().join("club/images/a.png"))
        .unwrap();
    let problem = extensions.list().unwrap()[0].problem.clone().unwrap();
    assert_eq!(problem.reason, Reason::UnsafePath);
    assert_eq!(problem.file.as_deref(), Some("images/a.png"));

    // A package's folder that is a link is listed with a problem too.
    let (_other, more) = data_folder();
    fs::create_dir_all(more.folder()).unwrap();
    std::os::unix::fs::symlink(extensions.folder().join("club"), more.folder().join("club"))
        .unwrap();
    assert_eq!(
        more.list().unwrap()[0].problem.as_ref().unwrap().reason,
        Reason::UnsafePath
    );
}

#[test]
fn an_svg_image_with_a_script_is_stored_without_it() {
    let mut files = theme_files("club");
    files[2].1 = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><script>alert(2)</script><rect width="1" height="1"/></svg>"#.to_vec();
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&files), false)
        .unwrap();
    let stored = fs::read_to_string(extensions.folder().join("club/images/logo.svg")).unwrap();
    assert!(stored.contains("<rect"), "{stored}");
    assert!(
        !stored.contains("script") && !stored.contains("onload"),
        "{stored}"
    );
}

/// The manifest of a package `id` with one plugin, `board`.
fn plugin_manifest(id: &str) -> Value {
    json!({
        "format": "slotpilot.extension",
        "api": 1,
        "id": id,
        "name": "Lap board",
        "version": "1.0.0",
        "plugins": [{
            "id": "board",
            "name": "Lap board",
            "views": [{"title": "Lap board", "module": "web/board.js", "lanes": true}],
            "blocks": [{"name": "laps", "title": "Laps", "module": "web/laps.mjs"}]
        }]
    })
}

const OGG: &[u8] = b"OggS\0\x02 a sound";

/// The files of a valid plugin `id`, with a file of every kind a plugin
/// may hold.
fn plugin_files(id: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        (MANIFEST_FILE.into(), json_bytes(&plugin_manifest(id))),
        (
            "web/board.js".into(),
            b"export function mount() {}\n".to_vec(),
        ),
        (
            "web/laps.mjs".into(),
            b"export function mount() {}\n".to_vec(),
        ),
        ("web/board.css".into(), b".board { color: red; }\n".to_vec()),
        ("sounds/go.ogg".into(), OGG.to_vec()),
        ("data/tracks.json".into(), b"{\"tracks\": []}".to_vec()),
        ("images/icon.png".into(), png(2, 2)),
        ("LICENSE".into(), b"MIT\n".to_vec()),
    ]
}

#[test]
fn a_plugin_is_imported_listed_and_read() {
    let (_dir, extensions) = data_folder();
    let package = extensions
        .import(test_db(), &zip_of(&plugin_files("lap-board")), false)
        .unwrap();
    assert!(package.has_plugins());
    assert_eq!(package.problem, None);
    let checked = extensions.read("lap-board").unwrap();
    let plugin = &checked.manifest.plugin("board").unwrap().content;
    assert_eq!(plugin.views[0].module, "web/board.js");
    assert_eq!(checked.files["web/board.js"].kind, FileKind::Script);
    assert_eq!(checked.files["web/board.css"].kind, FileKind::Style);
    assert_eq!(
        checked.files["sounds/go.ogg"].kind,
        FileKind::Sound(AudioType::Ogg)
    );
    assert_eq!(checked.files["data/tracks.json"].kind, FileKind::Data);
    let plugins = extensions.plugins().unwrap();
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0].name, "Lap board");
    assert_eq!(plugins[0].checksum(), Some(checked.checksum.as_str()));
    assert!(plugins[0].plugin().is_some());
    assert_eq!(plugins[0].id, "lap-board/board");
    assert_eq!(
        extensions.plugin("lap-board/board").unwrap(),
        Some(plugins[0].clone())
    );
    for other in ["lap-board", "lap-board/other", "other/board"] {
        assert_eq!(extensions.plugin(other).unwrap(), None, "{other}");
    }
    // Neither a layout nor a theme.
    assert!(extensions.layouts().unwrap().is_empty());
    assert!(extensions.layout("lap-board/board").unwrap().is_none());
    assert!(extensions.theme("lap-board/board").unwrap().is_none());
    // Its own files are not served yet, nor its scripts as files.
    assert!(matches!(
        extensions.package_file("lap-board", "web/board.js"),
        Err(ExtensionError::UnknownFile)
    ));
    assert!(
        extensions
            .package_file("lap-board", "images/icon.png")
            .is_ok()
    );
    // Written back, the manifest reads the same.
    let written = Manifest::from_json(&checked.manifest.to_json()).unwrap();
    assert_eq!(written, checked.manifest);
}

#[test]
fn a_plugin_copied_in_by_hand_is_listed_with_its_problem() {
    let (_dir, extensions) = data_folder();
    let mut manifest = plugin_manifest("club");
    manifest["plugins"][0]["service"] = json!("service.js");
    let mut files = plugin_files("club");
    files[0].1 = json_bytes(&manifest);
    files.push((
        "service.js".into(),
        b"export function onEvent() {}".to_vec(),
    ));
    assert_eq!(
        invalid(extensions.import(test_db(), &zip_of(&files), false)).reason,
        Reason::FeatureMissing
    );
    copy_in(&extensions, "club", &files);
    let listed = &extensions.plugins().unwrap()[0];
    let problem = listed.problem.as_ref().unwrap();
    assert_eq!(problem.reason, Reason::FeatureMissing);
    assert_eq!(problem.field.as_deref(), Some("plugins[0].service"));
    assert_eq!(listed.id, "club/board");
    assert_eq!(listed.plugin(), None);
    assert_eq!(listed.checksum(), None);
}

#[test]
fn a_plugin_loads_only_for_its_own_interface() {
    let (_dir, extensions) = data_folder();
    let mut manifest = plugin_manifest("club");
    manifest["api"] = json!(2);
    let mut files = plugin_files("club");
    files[0].1 = json_bytes(&manifest);
    let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
    assert_eq!(refused.reason, Reason::ApiMismatch);
    assert_eq!(refused.field.as_deref(), Some("api"));
    // A theme for a newer interface is told apart.
    let newer = with_manifest("club", |m| m["api"] = json!(2));
    assert_eq!(reason_of(&newer), Reason::ApiTooNew);
}

#[test]
fn only_a_plugin_holds_code_sounds_and_data() {
    for name in ["app.js", "app.mjs", "style.css", "go.ogg", "data.json"] {
        let files = with_file(theme_files("club"), name, b"x");
        let (_dir, extensions) = data_folder();
        let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
        assert_eq!(refused.reason, Reason::ForbiddenFile, "{name}");
        assert_eq!(refused.file.as_deref(), Some(name));
        copy_in(&extensions, "club", &files);
        let listed = &extensions.list().unwrap()[0];
        assert_eq!(
            listed.problem.as_ref().unwrap().reason,
            Reason::ForbiddenFile,
            "{name}"
        );
    }
    for name in ["index.html", "app.ts", "app.JS", "run.sh", "lib.wasm"] {
        let files = with_file(plugin_files("club"), name, b"x");
        let (_dir, extensions) = data_folder();
        let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
        assert_eq!(refused.reason, Reason::ForbiddenFile, "{name}");
    }
}

#[test]
fn a_plugins_files_must_fit_their_kind() {
    for (name, content) in [
        ("web/board.js", &b"\xff\xfe not text"[..]),
        ("web/board.css", b"\xc3\x28"),
        ("sounds/go.ogg", b"RIFF....WAVE"),
        ("sounds/go.mp3", b"not a sound"),
        ("data/tracks.json", b"{not json"),
    ] {
        let mut files: Vec<(String, Vec<u8>)> = plugin_files("club")
            .into_iter()
            .filter(|(path, _)| path != name)
            .collect();
        files.push((name.into(), content.to_vec()));
        let (_dir, extensions) = data_folder();
        let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
        assert_eq!(refused.reason, Reason::TypeMismatch, "{name}");
        assert_eq!(refused.file.as_deref(), Some(name));
    }
    let too_large = vec![b'a'; usize::try_from(MAX_CODE_BYTES).unwrap() + 1];
    let files = with_file(plugin_files("club"), "web/big.js", &too_large);
    let (_dir, extensions) = data_folder();
    assert_eq!(
        invalid(extensions.import(test_db(), &zip_of(&files), false)).reason,
        Reason::FileTooLarge
    );
}

#[test]
fn a_module_a_plugin_names_must_be_there() {
    let files: Vec<(String, Vec<u8>)> = plugin_files("club")
        .into_iter()
        .filter(|(path, _)| path != "web/laps.mjs")
        .collect();
    let (_dir, extensions) = data_folder();
    let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
    assert_eq!(refused.reason, Reason::MissingFile);
    assert_eq!(refused.file.as_deref(), Some("web/laps.mjs"));
    assert_eq!(
        refused.field.as_deref(),
        Some("plugins[0].blocks[0].module")
    );
}

#[test]
fn the_checksum_follows_the_files_and_their_paths() {
    let checksum = |files: &[(String, Vec<u8>)]| {
        check_package(
            &MemorySource {
                files: files.iter().cloned().collect(),
            },
            None,
            false,
        )
        .unwrap()
        .checksum
    };
    let files = plugin_files("club");
    let first = checksum(&files);
    assert_eq!(first.len(), 64);
    assert!(first.bytes().all(|b| b.is_ascii_hexdigit()));
    // The order the files come in does not matter.
    let mut reversed = files.clone();
    reversed.reverse();
    assert_eq!(checksum(&reversed), first);
    // Its rule, written out.
    let mut sums: BTreeMap<String, String> = BTreeMap::new();
    for (path, bytes) in &files {
        sums.insert(path.clone(), hex(&Sha256::digest(bytes)));
    }
    let mut expected = Sha256::new();
    for (path, sum) in &sums {
        expected.update(format!("{path}\0{sum}\n"));
    }
    assert_eq!(first, hex(&expected.finalize()));
    // A changed file, a renamed one and one more each change it.
    let mut changed = files.clone();
    changed[1].1.push(b' ');
    assert_ne!(checksum(&changed), first);
    let renamed: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|(path, bytes)| {
            let path = if path == "LICENSE" {
                "LICENSE.md"
            } else {
                path
            };
            (path.to_owned(), bytes.clone())
        })
        .collect();
    assert_ne!(checksum(&renamed), first);
    assert_ne!(
        checksum(&with_file(files.clone(), "notes.txt", b"x")),
        first
    );
    // Every package has one.
    assert_eq!(checksum(&theme_files("club")).len(), 64);
}

#[test]
fn a_package_there_is_replaced_only_when_asked() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    let newer = with_manifest("club", |m| m["version"] = json!("2.0.0"));
    assert!(matches!(
        extensions.import(test_db(), &zip_of(&newer), false),
        Err(ExtensionError::Exists(id)) if id == "club"
    ));
    assert_eq!(
        extensions.list().unwrap()[0].version.as_deref(),
        Some("1.0.0")
    );
    let replaced = extensions.import(test_db(), &zip_of(&newer), true).unwrap();
    assert_eq!(replaced.version.as_deref(), Some("2.0.0"));
    assert_eq!(names_in(&extensions), ["club"]);
}

#[test]
fn a_failed_replace_keeps_the_old_package() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    let before = contents(&extensions.folder().join("club"));

    // Refused by a rule.
    let broken = with_manifest("club", |m| m["themes"][0]["dark"]["accent"] = json!("red"));
    invalid(extensions.import(test_db(), &zip_of(&broken), true));
    assert_eq!(contents(&extensions.folder().join("club")), before);
    assert_eq!(names_in(&extensions), ["club"]);

    // Failing as the new one is moved in: the old one goes back.
    let newer = with_manifest("club", |m| m["version"] = json!("2.0.0"));
    let calls = std::cell::Cell::new(0);
    let result = extensions.import_with(test_db(), &zip_of(&newer), true, |from, to| {
        calls.set(calls.get() + 1);
        if calls.get() == 2 {
            Err(io::Error::other("disk full"))
        } else {
            fs::rename(from, to)
        }
    });
    assert!(matches!(result, Err(ExtensionError::Io(_))), "{result:?}");
    assert_eq!(calls.get(), 3);
    assert_eq!(contents(&extensions.folder().join("club")), before);
    assert_eq!(names_in(&extensions), ["club"]);
}

#[test]
fn a_replace_cut_off_before_the_old_package_is_back_puts_it_back_at_the_start() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    let before = contents(&extensions.folder().join("club"));
    // Moving in fails, and so does moving the old one back.
    let newer = with_manifest("club", |m| m["version"] = json!("2.0.0"));
    let calls = std::cell::Cell::new(0);
    let result = extensions.import_with(test_db(), &zip_of(&newer), true, |from, to| {
        calls.set(calls.get() + 1);
        if calls.get() == 1 {
            fs::rename(from, to)
        } else {
            Err(io::Error::other("disk full"))
        }
    });
    assert!(matches!(result, Err(ExtensionError::Io(_))), "{result:?}");
    assert!(!extensions.folder().join("club").exists());
    let left = extensions.remove_left_behind_with(STALE_AFTER);
    assert_eq!(left.restored, ["club"]);
    assert_eq!(contents(&extensions.folder().join("club")), before);
    assert_eq!(names_in(&extensions), ["club"]);
}

#[test]
fn a_package_deleted_does_not_come_back_from_an_old_folder_left_behind() {
    let (_dir, extensions) = data_folder();
    let db = db();
    extensions
        .import(&db, &zip_of(&theme_files("club")), false)
        .unwrap();
    // A replace done whose old package could not be removed in full.
    extensions
        .import(&db, &zip_of(&theme_files("club")), true)
        .unwrap();
    assert_eq!(names_in(&extensions), ["club"]);
    copy_in(&extensions, ".old-club-x1y2", &theme_files("club"));
    extensions.delete("club", &db).unwrap();
    let left = extensions.remove_left_behind_with(STALE_AFTER);
    assert!(left.restored.is_empty());
    assert_eq!(names_in(&extensions), [".old-club-x1y2"]);
}

#[test]
fn writes_wait_for_each_other() {
    let (_dir, extensions) = data_folder();
    let held = write_lock();
    let (done, finished) = mpsc::channel();
    let waiting = {
        let extensions = extensions.clone();
        thread::spawn(move || {
            let result = extensions.import(test_db(), &zip_of(&theme_files("club")), false);
            done.send(()).unwrap();
            result
        })
    };
    thread::sleep(Duration::from_millis(200));
    assert!(finished.try_recv().is_err(), "the import did not wait");
    assert_eq!(names_in(&extensions), Vec::<String>::new());
    drop(held);
    waiting.join().unwrap().unwrap();

    // Two replacing at once: one after the other, each whole.
    let threads: Vec<_> = ["2.0.0", "3.0.0"]
        .into_iter()
        .map(|version| {
            let extensions = extensions.clone();
            let files = with_manifest("club", |m| m["version"] = json!(version));
            thread::spawn(move || extensions.import(test_db(), &zip_of(&files), true))
        })
        .collect();
    for thread in threads {
        thread.join().unwrap().unwrap();
    }
    assert_eq!(names_in(&extensions), ["club"]);
    let listed = &extensions.list().unwrap()[0];
    assert!(listed.problem.is_none());
    assert!(matches!(listed.version.as_deref(), Some("2.0.0" | "3.0.0")));
}

#[test]
fn an_exported_package_imports_as_it_was() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    let before = contents(&extensions.folder().join("club"));
    let exported = extensions.export("club").unwrap();
    assert_eq!(
        extensions.export("club").unwrap(),
        exported,
        "always the same"
    );
    let names: Vec<String> = ZipArchive::new(Cursor::new(&exported))
        .unwrap()
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    assert_eq!(
        names,
        [
            "club/LICENSE",
            "club/extension.json",
            "club/fonts/club-sans.woff2",
            "club/images/logo.svg",
            "club/images/track.png"
        ]
    );
    extensions.delete("club", &db()).unwrap();
    assert!(extensions.list().unwrap().is_empty());
    extensions.import(test_db(), &exported, false).unwrap();
    assert_eq!(contents(&extensions.folder().join("club")), before);
}

#[test]
fn a_package_with_a_problem_is_exported_and_deleted_too() {
    let (_dir, extensions) = data_folder();
    copy_in(
        &extensions,
        "club",
        &with_file(theme_files("club"), "app.js", b"x"),
    );
    let exported = extensions.export("club").unwrap();
    assert_eq!(ZipArchive::new(Cursor::new(&exported)).unwrap().len(), 6);
    extensions.delete("club", &db()).unwrap();
    assert_eq!(names_in(&extensions), Vec::<String>::new());
}

#[test]
fn unknown_packages_are_not_found() {
    let (_dir, extensions) = data_folder();
    for id in ["club", "..", ".incoming-x", "a/b", ""] {
        assert!(
            matches!(
                extensions.delete(id, &db()),
                Err(ExtensionError::Unknown(_))
            ),
            "{id}"
        );
        assert!(
            matches!(extensions.export(id), Err(ExtensionError::Unknown(_))),
            "{id}"
        );
        assert!(
            matches!(extensions.get(id), Err(ExtensionError::Unknown(_))),
            "{id}"
        );
        assert!(
            matches!(extensions.read(id), Err(ExtensionError::Unknown(_))),
            "{id}"
        );
        assert!(matches!(
            extensions.package_file(id, "images/logo.svg"),
            Err(ExtensionError::Unknown(_))
        ));
    }
}

#[test]
fn hidden_folders_are_not_listed_and_left_behind_ones_go() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    for hidden in [".incoming-abc", ".old-club-x1y2", ".deleted-club-z9"] {
        copy_in(&extensions, hidden, &theme_files("club"));
    }
    // A replace cut off after the old package was moved aside: its marker
    // names the folder to put back.
    copy_in(&extensions, ".old-gone-q7", &theme_files("gone"));
    fs::write(extensions.folder().join(".replacing-gone"), ".old-gone-q7").unwrap();
    // A replace done whose old package could not be removed in full.
    copy_in(&extensions, ".old-lost-q8", &theme_files("lost"));
    fs::write(extensions.folder().join("notes.txt"), "a stray file").unwrap();
    let ids: Vec<String> = extensions
        .list()
        .unwrap()
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(ids, ["club"]);

    let left = extensions.remove_left_behind_with(STALE_AFTER);
    assert_eq!(left.restored, ["gone"]);
    assert!(left.removed.is_empty(), "too young");
    let left = extensions.remove_left_behind_with(Duration::ZERO);
    assert_eq!(
        left.removed,
        [
            ".deleted-club-z9",
            ".incoming-abc",
            ".old-club-x1y2",
            ".old-lost-q8"
        ]
    );
    assert_eq!(names_in(&extensions), ["club", "gone", "notes.txt"]);
    assert!(
        extensions
            .list()
            .unwrap()
            .iter()
            .all(|p| p.problem.is_none())
    );
}

#[test]
fn a_package_serves_its_fonts_and_images() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    let font = extensions
        .package_file("club", "fonts/club-sans.woff2")
        .unwrap();
    assert_eq!(font.kind.content_type(), Some("font/woff2"));
    assert_eq!(font.bytes, woff2());
    let image = extensions.package_file("club", "images/track.png").unwrap();
    assert_eq!(image.kind.content_type(), Some("image/png"));
}

#[test]
fn an_svg_copied_in_by_hand_is_served_without_its_script() {
    let (_dir, extensions) = data_folder();
    let mut files = theme_files("club");
    files[2].1 = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(2)</script><rect width="1" height="1"/></svg>"#.to_vec();
    copy_in(&extensions, "club", &files);
    let served = extensions.package_file("club", "images/logo.svg").unwrap();
    let text = String::from_utf8(served.bytes).unwrap();
    assert!(text.contains("<rect") && !text.contains("script"), "{text}");
}

#[test]
fn a_package_serves_nothing_else() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    for path in [
        "../club/images/logo.svg",
        "images/../images/logo.svg",
        "/images/logo.svg",
        "images//logo.svg",
        "extension.json",
        "LICENSE",
        "images/none.png",
        "images",
        "",
    ] {
        assert!(
            matches!(
                extensions.package_file("club", path),
                Err(ExtensionError::UnknownFile)
            ),
            "{path}"
        );
    }
    // Nor anything of a package with a problem.
    copy_in(&extensions, "club", &[("app.js".into(), b"x".to_vec())]);
    assert!(matches!(
        extensions.package_file("club", "images/logo.svg"),
        Err(ExtensionError::UnknownFile)
    ));
}

#[cfg(unix)]
#[test]
fn a_package_serves_nothing_through_a_link() {
    let (dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("logo.svg"), SVG_LOGO).unwrap();
    let images = extensions.folder().join("club/images");
    fs::rename(&images, dir.path().join("moved")).unwrap();
    std::os::unix::fs::symlink(&outside, &images).unwrap();
    assert!(matches!(
        extensions.package_file("club", "images/logo.svg"),
        Err(ExtensionError::UnknownFile)
    ));
}

#[test]
fn a_package_in_memory_is_checked_by_the_same_rules() {
    let mut source = MemorySource::default();
    for (name, content) in theme_files("slotpilot-club") {
        source.files.insert(name, content);
    }
    let checked = check_package(&source, None, true).unwrap();
    assert_eq!(checked.manifest.id, "slotpilot-club");
    assert_eq!(
        check_package(&source, None, false).unwrap_err().reason,
        Reason::ReservedId
    );
    source.files.insert("app.js".into(), b"x".to_vec());
    assert_eq!(
        check_package(&source, None, true).unwrap_err().reason,
        Reason::ForbiddenFile
    );
}

const BUILTIN: [&str; 3] = [
    "slotpilot-masters-of-the-circuit",
    "slotpilot-neon",
    "slotpilot-scanner",
];

#[test]
fn the_themes_are_the_standard_the_built_in_ones_and_the_own() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    // Not a theme, and one whose manifest cannot be read: not listed.
    copy_in(&extensions, "board", &layout_files("board"));
    copy_in(
        &extensions,
        "broken",
        &[(MANIFEST_FILE.into(), b"{".to_vec())],
    );
    // A theme with a problem is, with it.
    copy_in(
        &extensions,
        "faulty",
        &with_file(theme_files("faulty"), "app.js", b"x"),
    );
    // One copied in by hand under a built-in's id is not: it is no theme
    // but a package with a problem.
    copy_in(
        &extensions,
        "slotpilot-neon",
        &theme_files("slotpilot-neon"),
    );

    let themes = extensions.themes().unwrap();
    let ids: Vec<&str> = themes.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "standard",
            BUILTIN[0],
            BUILTIN[1],
            BUILTIN[2],
            "club/colours",
            "faulty/colours"
        ]
    );
    assert_eq!(
        (themes[4].package.as_str(), themes[4].part.as_str()),
        ("club", "colours")
    );
    assert_eq!(
        (themes[2].package.as_str(), themes[2].part.as_str()),
        ("slotpilot-neon", "theme")
    );
    let builtin: Vec<bool> = themes.iter().map(|t| t.builtin).collect();
    assert_eq!(builtin, [true, true, true, true, false, false]);
    assert_eq!(themes[0].name, "Standard");
    assert!(themes[0].checked.is_none() && themes[0].problem.is_none());
    assert_eq!(themes[2].name, "Neon");
    assert_eq!(themes[3].name, "Scanner");
    assert_eq!(themes[1].name, "Masters of the Circuit");
    for theme in &themes[1..4] {
        assert!(theme.problem.is_none(), "{}", theme.id);
        assert!(theme.checked.is_some(), "{}", theme.id);
        assert_eq!(theme.version.as_deref(), Some("1.0.0"));
    }
    assert_eq!(themes[4].name, "Club colours");
    assert!(themes[4].checked.is_some());
    assert!(themes[4].theme().is_some());
    assert!(themes[2].theme().is_some());
    assert!(themes[0].theme().is_none());
    assert!(themes[5].theme().is_none());
    assert_eq!(
        themes[5].problem.as_ref().map(|p| p.reason),
        Some(Reason::ForbiddenFile)
    );

    // The packages of the data folder are only those there.
    let listed: Vec<String> = extensions
        .list()
        .unwrap()
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(
        listed,
        ["board", "broken", "club", "faulty", "slotpilot-neon"]
    );
    assert_eq!(
        extensions
            .get("slotpilot-neon")
            .unwrap()
            .problem
            .unwrap()
            .reason,
        Reason::ReservedId
    );
}

#[test]
fn a_theme_is_found_by_its_id_as_the_list_has_it() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    copy_in(&extensions, "board", &layout_files("board"));
    copy_in(
        &extensions,
        "faulty",
        &with_file(theme_files("faulty"), "app.js", b"x"),
    );
    for theme in extensions.themes().unwrap() {
        assert_eq!(extensions.theme(&theme.id).unwrap(), Some(theme));
    }
    for id in [
        "board/layout",
        "club",
        "club/other",
        "missing",
        "../club",
        "club/colours/x",
        "slotpilot-neon/theme",
    ] {
        assert_eq!(extensions.theme(id).unwrap(), None, "{id}");
    }
    let standard = extensions.theme("standard").unwrap().unwrap();
    assert!(standard.builtin && standard.checked.is_none());
}

#[test]
fn each_file_of_a_package_carries_a_hash_of_its_content() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    let checked = extensions.read("club").unwrap();
    let logo = &checked.files["images/logo.svg"];
    assert_eq!(logo.hash.len(), 16);
    assert!(logo.hash.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_ne!(logo.hash, checked.files["fonts/club-sans.woff2"].hash);
    // The same content has the same hash; another content another one.
    let again = extensions.read("club").unwrap();
    assert_eq!(again.files["images/logo.svg"].hash, logo.hash);
    let other = String::from_utf8_lossy(SVG_LOGO).replace("#0ea5e9", "#000");
    fs::write(extensions.folder().join("club/images/logo.svg"), other).unwrap();
    let changed = extensions.read("club").unwrap();
    assert_ne!(changed.files["images/logo.svg"].hash, logo.hash);
    // Built-in themes have them too.
    for id in BUILTIN {
        let checked = extensions.read(id).unwrap();
        assert!(
            checked.files.values().all(|file| file.hash.len() == 16),
            "{id}"
        );
    }
}

#[test]
fn the_built_in_themes_are_there_without_a_data_folder() {
    let (_dir, extensions) = data_folder();
    let themes = extensions.themes().unwrap();
    assert_eq!(themes.len(), 1 + BUILTIN.len());
    assert!(extensions.list().unwrap().is_empty());
    for id in BUILTIN {
        assert!(matches!(
            extensions.get(id),
            Err(ExtensionError::Unknown(_))
        ));
        let checked = extensions.read(id).unwrap();
        assert_eq!(checked.manifest.id, id);
    }
    assert!(!extensions.folder().exists(), "nothing written");
}

#[test]
fn built_in_themes_are_neither_changed_nor_deleted() {
    let (_dir, extensions) = data_folder();
    for id in BUILTIN.iter().chain(&["standard"]) {
        assert!(
            matches!(extensions.delete(id, &db()), Err(ExtensionError::Builtin(ref named)) if named == id),
            "{id}"
        );
        assert!(
            matches!(
                Extensions::check_changeable(id),
                Err(ExtensionError::Builtin(_))
            ),
            "{id}"
        );
    }
    assert!(Extensions::check_changeable("club").is_ok());
    // An import under a built-in's id is refused, also to replace it.
    for id in BUILTIN {
        let theme = crate::builtin_themes::builtin_theme(id).unwrap();
        let files: Vec<(String, Vec<u8>)> = theme
            .source
            .files
            .iter()
            .map(|(path, bytes)| (path.clone(), bytes.clone()))
            .collect();
        for replace in [false, true] {
            let refused = invalid(extensions.import(test_db(), &zip_of(&files), replace));
            assert_eq!(refused.reason, Reason::ReservedId, "{id}");
            assert_eq!(refused.field.as_deref(), Some("id"));
        }
    }
    assert!(extensions.themes().unwrap().len() == 1 + BUILTIN.len());
    // A package copied in by hand under a built-in's id can still go.
    copy_in(&extensions, "slotpilot-x", &theme_files("slotpilot-x"));
    extensions.delete("slotpilot-x", &db()).unwrap();
}

#[test]
fn a_built_in_theme_exports_as_a_package_that_imports_under_a_free_id() {
    let (_dir, extensions) = data_folder();
    for id in BUILTIN {
        let exported = extensions.export(id).unwrap();
        assert_eq!(extensions.export(id).unwrap(), exported, "always the same");
        let free = id.strip_prefix(BUILTIN_PREFIX).unwrap();
        let mut zip = ZipArchive::new(Cursor::new(&exported)).unwrap();
        let names: Vec<String> = zip
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted, "in the order of their paths");
        assert!(
            names
                .iter()
                .all(|name| name.starts_with(&format!("{free}/")))
        );
        let mut manifest = String::new();
        zip.by_name(&format!("{free}/{MANIFEST_FILE}"))
            .unwrap()
            .read_to_string(&mut manifest)
            .unwrap();
        let manifest = Manifest::from_json(&manifest).unwrap();
        let builtin = extensions.read(id).unwrap();
        assert_eq!(manifest.id, free);
        assert_eq!(manifest.name, builtin.manifest.name);
        assert_eq!(manifest.themes, builtin.manifest.themes);

        let imported = extensions.import(test_db(), &exported, false).unwrap();
        assert_eq!(imported.id, free);
        assert!(imported.problem.is_none(), "{:?}", imported.problem);
        // The files but the manifest are as built in (SVG images are
        // stored sanitised, as on every import).
        let theme = crate::builtin_themes::builtin_theme(id).unwrap();
        for (path, bytes) in contents(&extensions.folder().join(free)) {
            if path.ends_with(".webp") || path == "LICENSE" {
                assert_eq!(bytes, theme.source.files[&path], "{path}");
            }
        }
    }
}

#[test]
fn a_built_in_theme_serves_its_files_by_the_same_rules() {
    let (_dir, extensions) = data_folder();
    for id in BUILTIN {
        let theme = crate::builtin_themes::builtin_theme(id).unwrap();
        let file = theme.checked.as_ref().unwrap().manifest.themes[0]
            .content
            .clone();
        for (path, content_type) in [
            (file.logo.light.unwrap(), "image/svg+xml"),
            (file.logo.dark.unwrap(), "image/svg+xml"),
            (file.background.images.light.unwrap(), "image/webp"),
            (file.background.images.dark.unwrap(), "image/webp"),
        ] {
            let served = extensions.package_file(id, &path).unwrap();
            assert_eq!(served.kind.content_type(), Some(content_type), "{path}");
            if content_type == "image/svg+xml" {
                assert_eq!(
                    served.bytes,
                    crate::svg::sanitize(&theme.source.files[&path]).unwrap()
                );
            } else {
                assert_eq!(served.bytes, theme.source.files[&path]);
            }
        }
        for path in [
            "extension.json",
            "LICENSE",
            "../slotpilot-neon/images/logo-dark.svg",
            "images/none.webp",
            "images",
            "",
        ] {
            assert!(
                matches!(
                    extensions.package_file(id, path),
                    Err(ExtensionError::UnknownFile)
                ),
                "{id} {path}"
            );
        }
    }
}

#[test]
fn every_reason_has_its_own_code() {
    let mut codes: Vec<&str> = Reason::ALL.iter().map(|reason| reason.code()).collect();
    for reason in Reason::ALL {
        assert_eq!(serde_json::to_value(reason).unwrap(), json!(reason.code()));
    }
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), Reason::ALL.len());
}

#[test]
fn the_standard_exports_as_a_template_that_imports_under_a_free_id() {
    let (_dir, extensions) = data_folder();
    let exported = extensions.export(STANDARD_THEME).unwrap();
    assert_eq!(
        extensions.export(STANDARD_THEME).unwrap(),
        exported,
        "always the same"
    );
    let mut zip = ZipArchive::new(Cursor::new(&exported)).unwrap();
    let names: Vec<String> = zip
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    assert_eq!(names, ["my-theme/extension.json"]);
    assert_eq!(Extensions::export_name(STANDARD_THEME), "my-theme");
    assert_eq!(Extensions::export_name("slotpilot-neon"), "neon");
    assert_eq!(Extensions::export_name("club"), "club");
    let mut text = String::new();
    zip.by_name("my-theme/extension.json")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    let manifest = Manifest::from_json(&text).unwrap();
    assert_eq!(manifest.id, "my-theme");
    assert_eq!(manifest.name, "My theme");
    assert_eq!(manifest.themes.len(), 1);
    assert_eq!(manifest.themes[0].content, crate::theme::standard_theme());
    assert_eq!(manifest.themes[0].name, "My theme");

    let imported = extensions.import(test_db(), &exported, false).unwrap();
    assert_eq!(imported.id, "my-theme");
    assert!(imported.problem.is_none(), "{:?}", imported.problem);
}

/// Sets the time `path` was last changed to `when`.
fn set_modified(path: &Path, when: std::time::SystemTime) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

#[test]
fn a_package_unchanged_on_disk_is_not_checked_again() {
    let (_dir, extensions) = data_folder();
    copy_in(&extensions, "club", &theme_files("club"));
    assert!(extensions.list().unwrap()[0].problem.is_none());
    // The image broken with its size and time kept: only a check of its
    // content would see it, and the package is not checked again.
    let image = extensions.folder().join("club/images/track.png");
    let modified = fs::metadata(&image).unwrap().modified().unwrap();
    let size = fs::metadata(&image).unwrap().len() as usize;
    fs::write(&image, vec![b'x'; size]).unwrap();
    set_modified(&image, modified);
    assert!(extensions.list().unwrap()[0].problem.is_none());
    assert!(extensions.read("club").is_ok());
    assert!(extensions.package_file("club", "images/logo.svg").is_ok());
    // A copy shares what was checked.
    assert!(extensions.clone().get("club").unwrap().problem.is_none());

    // Changed at another time: checked again everywhere.
    set_modified(&image, modified + Duration::from_secs(1));
    let problem = extensions.list().unwrap()[0].problem.clone().unwrap();
    assert_eq!(problem.reason, Reason::TypeMismatch);
    assert!(extensions.read("club").is_err());
    assert!(matches!(
        extensions.package_file("club", "images/logo.svg"),
        Err(ExtensionError::UnknownFile)
    ));
}

#[test]
fn every_change_to_a_package_is_seen_at_once() {
    let (_dir, extensions) = data_folder();
    copy_in(&extensions, "club", &theme_files("club"));
    let ok = |extensions: &Extensions| extensions.get("club").unwrap().problem.is_none();
    assert!(ok(&extensions));
    // A file added deep inside.
    copy_in(
        &extensions,
        "club",
        &[("images/more/app.js".into(), b"x".to_vec())],
    );
    assert!(!ok(&extensions));
    fs::remove_dir_all(extensions.folder().join("club/images/more")).unwrap();
    assert!(ok(&extensions));
    // A file the theme names taken away.
    let logo = extensions.folder().join("club/images/logo.svg");
    fs::remove_file(&logo).unwrap();
    assert_eq!(
        extensions.get("club").unwrap().problem.unwrap().reason,
        Reason::MissingFile
    );
    fs::write(&logo, SVG_LOGO).unwrap();
    assert!(ok(&extensions));
    // The manifest changed with the same size.
    let manifest = extensions.folder().join("club").join(MANIFEST_FILE);
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, text.replace("Club colours", "Club colourz")).unwrap();
    assert_eq!(
        extensions.list().unwrap()[0].name.as_deref(),
        Some("Club colourz")
    );
    // A package replaced and deleted.
    extensions
        .import(
            test_db(),
            &zip_of(&with_manifest("club", |m| m["name"] = json!("New"))),
            true,
        )
        .unwrap();
    assert_eq!(extensions.list().unwrap()[0].name.as_deref(), Some("New"));
    extensions.delete("club", &db()).unwrap();
    assert!(extensions.list().unwrap().is_empty());
    assert!(matches!(
        extensions.get("club"),
        Err(ExtensionError::Unknown(_))
    ));
}

/// The manifest of a valid certificate design `id`: a background, a logo,
/// a font of its own and an image field.
fn certificate_manifest(id: &str) -> Value {
    json!({
        "format": "slotpilot.extension",
        "api": 1,
        "id": id,
        "name": "Club frame",
        "version": "1.0.0",
        "certificates": [{
            "id": "frame",
            "name": "Club frame",
            "page": "landscape",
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
                 "width": 50, "height": 25}
            ]
        }]
    })
}

/// The files of a valid certificate design `id`.
fn certificate_files(id: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        (MANIFEST_FILE.into(), json_bytes(&certificate_manifest(id))),
        ("fonts/club-serif.woff2".into(), woff2()),
        ("images/frame.svg".into(), SVG_LOGO.to_vec()),
        ("images/club.png".into(), png(4, 3)),
        ("images/sponsor.png".into(), png(2, 2)),
    ]
}

/// Those files with the manifest changed.
fn with_certificate(id: &str, change: impl FnOnce(&mut Value)) -> Vec<(String, Vec<u8>)> {
    let mut manifest = certificate_manifest(id);
    change(&mut manifest);
    let mut files = certificate_files(id);
    files[0].1 = json_bytes(&manifest);
    files
}

fn manifest_error(manifest: &Value) -> (Reason, Option<String>) {
    let error = Manifest::from_value(manifest.clone()).unwrap_err();
    (error.reason, error.field)
}

#[test]
fn a_certificate_design_is_imported_listed_exported_and_imported_again() {
    let (_dir, extensions) = data_folder();
    let package = extensions
        .import(test_db(), &zip_of(&certificate_files("club-frame")), false)
        .unwrap();
    assert_eq!(package.parts[0].kind, Kind::Certificate);
    assert_eq!(package.problem, None);
    let manifest = &package.checked.as_ref().unwrap().manifest;
    assert!(manifest.themes.is_empty());
    let design = &manifest.certificate("frame").unwrap().content;
    assert_eq!(design.page, Page::Landscape);
    assert_eq!(design.fields.len(), 3);

    let designs = extensions.certificate_designs().unwrap();
    assert_eq!(designs.len(), 1);
    let entry = &designs[0];
    assert_eq!(entry.id, "club-frame/frame");
    assert_eq!(entry.name, "Club frame");
    assert_eq!(entry.version.as_deref(), Some("1.0.0"));
    assert_eq!(entry.problem, None);
    assert_eq!(entry.page(), Some(Page::Landscape));
    assert_eq!(entry.design(), Some(design));
    assert_eq!(
        extensions
            .certificate_design("club-frame/frame")
            .unwrap()
            .as_ref(),
        Some(entry)
    );

    let before = contents(&extensions.folder().join("club-frame"));
    let exported = extensions.export("club-frame").unwrap();
    extensions.delete("club-frame", &db()).unwrap();
    assert!(extensions.certificate_designs().unwrap().is_empty());
    extensions.import(test_db(), &exported, false).unwrap();
    assert_eq!(contents(&extensions.folder().join("club-frame")), before);
    assert!(extensions.read("club-frame").is_ok());
}

#[test]
fn a_certificate_design_written_back_reads_the_same() {
    let text = json_bytes(&certificate_manifest("club-frame"));
    let manifest = Manifest::from_json(std::str::from_utf8(&text).unwrap()).unwrap();
    assert_eq!(Manifest::from_json(&manifest.to_json()).unwrap(), manifest);
    let written: Value = serde_json::from_str(&manifest.to_json()).unwrap();
    assert_eq!(written["certificates"][0]["id"], "frame");
    assert!(written.get("kind").is_none());
    assert!(written.get("themes").is_none());
}

#[test]
fn a_part_is_refused_with_its_field_in_its_list() {
    let mut bad_field = certificate_manifest("club");
    bad_field["certificates"][0]["fields"][1]["x"] = json!(-1);
    assert_eq!(
        manifest_error(&bad_field),
        (Reason::BadValue, Some("certificates[0].fields[1].x".into()))
    );
    let mut not_an_object = certificate_manifest("club");
    not_an_object["certificates"] = json!(["frame"]);
    assert_eq!(
        manifest_error(&not_an_object),
        (Reason::BadManifest, Some("certificates[0]".into()))
    );
    let mut not_a_list = certificate_manifest("club");
    not_a_list["certificates"] = json!({});
    assert_eq!(
        manifest_error(&not_a_list),
        (Reason::BadManifest, Some("certificates".into()))
    );
    // A part's own values are refused in another's list.
    let mut design_as_theme = manifest_value("club");
    design_as_theme["themes"][0]["page"] = json!("landscape");
    assert_eq!(
        manifest_error(&design_as_theme),
        (Reason::UnknownValue, Some("themes[0].page".into()))
    );
}

#[test]
fn an_svg_background_is_stored_without_its_script() {
    let mut files = certificate_files("club-frame");
    files[2].1 = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><script>alert(2)</script><rect width="1" height="1"/></svg>"#.to_vec();
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&files), false)
        .unwrap();
    let stored =
        fs::read_to_string(extensions.folder().join("club-frame/images/frame.svg")).unwrap();
    assert!(stored.contains("<rect"), "{stored}");
    assert!(
        !stored.contains("script") && !stored.contains("onload"),
        "{stored}"
    );
}

#[test]
fn a_package_may_have_the_name_of_a_built_in_certificate_design() {
    // Its designs' ids have its id in front, so the choice is never
    // ambiguous.
    for name in CertificateDesign::NAMES {
        let (_dir, extensions) = data_folder();
        let package = extensions
            .import(test_db(), &zip_of(&certificate_files(name)), false)
            .unwrap();
        assert_eq!(package.problem, None, "{name}");
        assert_eq!(
            extensions.certificate_designs().unwrap()[0].id,
            format!("{name}/frame")
        );
    }
    // The ids reserved for every package hold for certificate designs too.
    for id in ["standard", "new", "copy", "slotpilot-frame"] {
        assert_eq!(
            reason_of(&certificate_files(id)),
            Reason::ReservedId,
            "{id}"
        );
    }
}

#[test]
fn a_file_the_certificate_design_names_must_be_there_and_fit() {
    let without_sponsor: Vec<(String, Vec<u8>)> = certificate_files("club")
        .into_iter()
        .filter(|(name, _)| name != "images/sponsor.png")
        .collect();
    let (_dir, extensions) = data_folder();
    let refused = invalid(extensions.import(test_db(), &zip_of(&without_sponsor), false));
    assert_eq!(refused.reason, Reason::MissingFile);
    assert_eq!(refused.file.as_deref(), Some("images/sponsor.png"));
    assert_eq!(
        refused.field.as_deref(),
        Some("certificates[0].fields[2].file")
    );

    // A font where an image belongs.
    let files = with_certificate("club", |m| {
        m["certificates"][0]["background"]["file"] = json!("fonts/club-serif.woff2");
    });
    let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
    assert_eq!(refused.reason, Reason::WrongFileKind);
    assert_eq!(
        refused.field.as_deref(),
        Some("certificates[0].background.file")
    );

    // An image that is none.
    let mut files = certificate_files("club");
    files[3].1 = b"not an image".to_vec();
    let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
    assert_eq!(refused.reason, Reason::TypeMismatch);
    assert_eq!(refused.file.as_deref(), Some("images/club.png"));
    assert!(extensions.list().unwrap().is_empty());
}

#[test]
fn a_certificate_design_copied_in_by_hand_with_a_problem_is_listed_with_it() {
    let (_dir, extensions) = data_folder();
    let files: Vec<(String, Vec<u8>)> = certificate_files("club")
        .into_iter()
        .filter(|(name, _)| name != "images/frame.svg")
        .collect();
    copy_in(&extensions, "club", &files);
    let designs = extensions.certificate_designs().unwrap();
    assert_eq!(designs.len(), 1);
    let entry = &designs[0];
    assert_eq!(entry.name, "Club frame");
    assert_eq!(entry.version.as_deref(), Some("1.0.0"));
    let problem = entry.problem.as_ref().unwrap();
    assert_eq!(problem.reason, Reason::MissingFile);
    assert_eq!(
        problem.field.as_deref(),
        Some("certificates[0].background.file")
    );
    assert_eq!(entry.id, "club/frame");
    assert_eq!(entry.design(), None);
    assert_eq!(entry.page(), None);
    assert!(matches!(
        extensions.read("club"),
        Err(ExtensionError::Invalid(invalid)) if invalid.reason == Reason::MissingFile
    ));
    assert!(matches!(
        extensions.package_file("club", "images/club.png"),
        Err(ExtensionError::UnknownFile)
    ));
}

#[test]
fn a_certificate_design_copied_in_by_hand_loads() {
    let (_dir, extensions) = data_folder();
    copy_in(&extensions, "club-frame", &certificate_files("club-frame"));
    let listed = &extensions.list().unwrap()[0];
    assert_eq!(listed.parts[0].kind, Kind::Certificate);
    assert_eq!(listed.problem, None);
    let entry = extensions
        .certificate_design("club-frame/frame")
        .unwrap()
        .unwrap();
    assert_eq!(entry.problem, None);
    assert_eq!(entry.page(), Some(Page::Landscape));
}

#[test]
fn themes_and_certificate_designs_are_listed_apart() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    extensions
        .import(test_db(), &zip_of(&certificate_files("club-frame")), false)
        .unwrap();
    extensions
        .import(test_db(), &zip_of(&certificate_files("a-frame")), false)
        .unwrap();
    let themes: Vec<String> = extensions
        .themes()
        .unwrap()
        .into_iter()
        .map(|theme| theme.id)
        .collect();
    assert!(themes.contains(&"club/colours".to_owned()));
    assert!(!themes.iter().any(|id| id.ends_with("frame")), "{themes:?}");
    assert_eq!(extensions.theme("club-frame/frame").unwrap(), None);

    let designs: Vec<String> = extensions
        .certificate_designs()
        .unwrap()
        .into_iter()
        .map(|design| design.id)
        .collect();
    assert_eq!(designs, ["a-frame/frame", "club-frame/frame"]);
    for id in [
        "club/colours",
        "club-frame",
        "unknown/frame",
        "../x",
        "slotpilot-neon",
        "slotpilot-neon/theme",
        "classic",
    ] {
        assert_eq!(extensions.certificate_design(id).unwrap(), None, "{id}");
    }
}

#[test]
fn a_certificate_design_serves_its_fonts_and_images() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&certificate_files("club-frame")), false)
        .unwrap();
    let font = extensions
        .package_file("club-frame", "fonts/club-serif.woff2")
        .unwrap();
    assert_eq!(font.kind.content_type(), Some("font/woff2"));
    assert_eq!(font.bytes, woff2());
    for (path, kind) in [
        ("images/frame.svg", "image/svg+xml"),
        ("images/club.png", "image/png"),
        ("images/sponsor.png", "image/png"),
    ] {
        let image = extensions.package_file("club-frame", path).unwrap();
        assert_eq!(image.kind.content_type(), Some(kind), "{path}");
    }
    assert!(matches!(
        extensions.package_file("club-frame", MANIFEST_FILE),
        Err(ExtensionError::UnknownFile)
    ));
}

/// The manifest of a valid layout `id`: two variants, an image of its own
/// on the logo, a block of a plugin and settings.
fn layout_manifest(id: &str) -> Value {
    json!({
        "format": "slotpilot.extension",
        "api": 1,
        "id": id,
        "name": "Club TV",
        "version": "1.0.0",
        "layouts": [{"id": "layout", "name": "Club TV", "variants": {
            "wide": {"columns": 12, "rows": 12, "fit_rows": [0], "padding": [32, 40], "gap": 24,
                "blocks": [
                    {"block": "header", "x": 0, "y": 0, "w": 9, "h": 1, "settings": {"weather": true}},
                    {"block": "logo", "x": 9, "y": 0, "w": 3, "h": 1, "image": "images/club.svg"},
                    {"block": "lane-cards", "x": 0, "y": 1, "w": 12, "h": 10},
                    {"block": "3d-board/board.wind", "x": 0, "y": 11, "w": 12, "h": 1}
                ]},
            "phone": {"columns": 1, "rows": 3,
                "blocks": [{"block": "clock", "x": 0, "y": 0, "w": 1, "h": 1},
                           {"block": "image", "x": 0, "y": 1, "w": 1, "h": 2, "image": "images/sponsor.png"}]}
        }}]
    })
}

/// The files of a valid layout `id`.
fn layout_files(id: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        (MANIFEST_FILE.into(), json_bytes(&layout_manifest(id))),
        ("images/club.svg".into(), SVG_LOGO.to_vec()),
        ("images/sponsor.png".into(), png(4, 3)),
    ]
}

#[test]
fn a_layout_is_imported_listed_exported_and_imported_again() {
    let (_dir, extensions) = data_folder();
    let package = extensions
        .import(test_db(), &zip_of(&layout_files("club-tv")), false)
        .unwrap();
    assert_eq!(package.parts[0].kind, Kind::Layout);
    assert_eq!(package.problem, None);
    let manifest = &package.checked.as_ref().unwrap().manifest;
    assert!(manifest.themes.is_empty() && manifest.certificates.is_empty());
    let layout = &manifest.layout("layout").unwrap().content;
    assert_eq!(layout.variants.wide.blocks.len(), 4);
    assert!(layout.variants.tall.is_none());
    assert_eq!(layout.variants.phone.as_ref().unwrap().rows, 3);

    let layouts = extensions.layouts().unwrap();
    assert_eq!(layouts.len(), 1);
    let entry = &layouts[0];
    assert_eq!(entry.id, "club-tv/layout");
    assert_eq!(entry.name, "Club TV");
    assert_eq!(entry.version.as_deref(), Some("1.0.0"));
    assert_eq!(entry.problem, None);
    assert_eq!(entry.layout(), Some(layout));
    assert_eq!(entry.design(), None);
    assert_eq!(
        extensions.layout("club-tv/layout").unwrap().as_ref(),
        Some(entry)
    );

    let before = contents(&extensions.folder().join("club-tv"));
    let exported = extensions.export("club-tv").unwrap();
    extensions.delete("club-tv", &db()).unwrap();
    assert!(extensions.layouts().unwrap().is_empty());
    extensions.import(test_db(), &exported, false).unwrap();
    assert_eq!(contents(&extensions.folder().join("club-tv")), before);
    assert!(extensions.read("club-tv").is_ok());
}

#[test]
fn a_layout_written_back_reads_the_same() {
    let text = json_bytes(&layout_manifest("club-tv"));
    let manifest = Manifest::from_json(std::str::from_utf8(&text).unwrap()).unwrap();
    assert_eq!(Manifest::from_json(&manifest.to_json()).unwrap(), manifest);
    let written: Value = serde_json::from_str(&manifest.to_json()).unwrap();
    assert_eq!(written["layouts"][0]["id"], "layout");
    assert!(written.get("themes").is_none() && written.get("certificates").is_none());
}

#[test]
fn a_layouts_values_are_refused_with_their_field_in_its_list() {
    let mut bad_block = layout_manifest("club");
    bad_block["layouts"][0]["variants"]["wide"]["blocks"][2]["w"] = json!(13);
    assert_eq!(
        manifest_error(&bad_block),
        (
            Reason::BadValue,
            Some("layouts[0].variants.wide.blocks[2].w".into())
        )
    );
}

#[test]
fn the_ids_reserved_for_every_package_hold_for_layouts() {
    for id in ["standard", "new", "copy", "tv", "tower", "slotpilot-tv"] {
        assert!(is_reserved_id(id), "{id}");
        assert_eq!(reason_of(&layout_files(id)), Reason::ReservedId, "{id}");
    }
    // The names of the certificate designs built in are free.
    assert!(!is_reserved_id("classic"));
    let (_dir, extensions) = data_folder();
    let package = extensions
        .import(test_db(), &zip_of(&layout_files("classic")), false)
        .unwrap();
    assert_eq!(package.problem, None);
}

#[test]
fn an_image_the_layout_names_must_be_there_and_be_an_image() {
    let without_sponsor: Vec<(String, Vec<u8>)> = layout_files("club")
        .into_iter()
        .filter(|(name, _)| name != "images/sponsor.png")
        .collect();
    let (_dir, extensions) = data_folder();
    let refused = invalid(extensions.import(test_db(), &zip_of(&without_sponsor), false));
    assert_eq!(refused.reason, Reason::MissingFile);
    assert_eq!(refused.file.as_deref(), Some("images/sponsor.png"));
    assert_eq!(
        refused.field.as_deref(),
        Some("layouts[0].variants.phone.blocks[1].image")
    );

    // A font where an image belongs.
    let mut manifest = layout_manifest("club");
    manifest["layouts"][0]["variants"]["wide"]["blocks"][1]["image"] = json!("fonts/club.woff2");
    let mut files = layout_files("club");
    files[0].1 = json_bytes(&manifest);
    files.push(("fonts/club.woff2".into(), woff2()));
    let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
    assert_eq!(refused.reason, Reason::WrongFileKind);
    assert_eq!(
        refused.field.as_deref(),
        Some("layouts[0].variants.wide.blocks[1].image")
    );

    // An image that is none.
    let mut files = layout_files("club");
    files[2].1 = b"not an image".to_vec();
    let refused = invalid(extensions.import(test_db(), &zip_of(&files), false));
    assert_eq!(refused.reason, Reason::TypeMismatch);
    assert_eq!(refused.file.as_deref(), Some("images/sponsor.png"));

    // Code is no file of a layout.
    let refused = invalid(extensions.import(
        test_db(),
        &zip_of(&with_file(layout_files("club"), "board.js", b"x")),
        false,
    ));
    assert_eq!(refused.reason, Reason::ForbiddenFile);
    assert!(extensions.list().unwrap().is_empty());
}

#[test]
fn a_layout_copied_in_by_hand_with_a_problem_is_listed_with_it() {
    let (_dir, extensions) = data_folder();
    let files: Vec<(String, Vec<u8>)> = layout_files("club")
        .into_iter()
        .filter(|(name, _)| name != "images/club.svg")
        .collect();
    copy_in(&extensions, "club", &files);
    let layouts = extensions.layouts().unwrap();
    assert_eq!(layouts.len(), 1);
    let entry = &layouts[0];
    assert_eq!(entry.name, "Club TV");
    let problem = entry.problem.as_ref().unwrap();
    assert_eq!(problem.reason, Reason::MissingFile);
    assert_eq!(
        problem.field.as_deref(),
        Some("layouts[0].variants.wide.blocks[1].image")
    );
    assert_eq!(entry.layout(), None);
    assert!(matches!(
        extensions.package_file("club", "images/sponsor.png"),
        Err(ExtensionError::UnknownFile)
    ));
}

#[test]
fn a_layout_copied_in_by_hand_loads() {
    let (_dir, extensions) = data_folder();
    copy_in(&extensions, "club-tv", &layout_files("club-tv"));
    let before = contents(&extensions.folder().join("club-tv"));
    let listed = &extensions.list().unwrap()[0];
    assert_eq!(listed.parts[0].kind, Kind::Layout);
    assert_eq!(listed.problem, None);
    let entry = extensions.layout("club-tv/layout").unwrap().unwrap();
    assert_eq!(entry.problem, None);
    assert!(entry.layout().is_some());
    assert_eq!(contents(&extensions.folder().join("club-tv")), before);
}

#[test]
fn themes_layouts_and_certificate_designs_are_listed_apart() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&theme_files("club")), false)
        .unwrap();
    extensions
        .import(test_db(), &zip_of(&certificate_files("club-frame")), false)
        .unwrap();
    for id in ["club-tv", "a-board"] {
        extensions
            .import(test_db(), &zip_of(&layout_files(id)), false)
            .unwrap();
    }
    let layouts: Vec<String> = extensions
        .layouts()
        .unwrap()
        .into_iter()
        .map(|layout| layout.id)
        .collect();
    assert_eq!(layouts, ["a-board/layout", "club-tv/layout"]);
    for id in [
        "club/colours",
        "club-frame/frame",
        "club-tv",
        "unknown/layout",
        "../x",
        "slotpilot-neon",
    ] {
        assert_eq!(extensions.layout(id).unwrap(), None, "{id}");
    }
    assert_eq!(extensions.theme("club-tv/layout").unwrap(), None);
    assert_eq!(
        extensions.certificate_design("club-tv/layout").unwrap(),
        None
    );
    assert!(
        !extensions
            .themes()
            .unwrap()
            .iter()
            .any(|theme| theme.package == "club-tv")
    );
}

#[test]
fn a_layout_serves_its_images() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(test_db(), &zip_of(&layout_files("club-tv")), false)
        .unwrap();
    for (path, kind) in [
        ("images/club.svg", "image/svg+xml"),
        ("images/sponsor.png", "image/png"),
    ] {
        let image = extensions.package_file("club-tv", path).unwrap();
        assert_eq!(image.kind.content_type(), Some(kind), "{path}");
    }
}

#[test]
fn the_starter_layout_makes_a_package_without_files() {
    let mut manifest = layout_manifest("starter");
    let mut layout = serde_json::to_value(crate::layout_file::starter_layout()).unwrap();
    layout["id"] = json!("layout");
    layout["name"] = json!("Starter");
    manifest["layouts"] = json!([layout]);
    let files = vec![(MANIFEST_FILE.to_owned(), json_bytes(&manifest))];
    let (_dir, extensions) = data_folder();
    let package = extensions
        .import(test_db(), &zip_of(&files), false)
        .unwrap();
    assert_eq!(package.problem, None);
}

#[test]
fn a_layout_is_switched_off_and_on() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "club-tv", &layout_files("club-tv"));
    assert!(
        db.extension_enabled("club-tv/layout", Kind::Layout)
            .unwrap()
    );
    assert_eq!(
        extensions
            .set_enabled(&db, "club-tv/layout", false)
            .unwrap(),
        Kind::Layout
    );
    assert!(
        !db.extension_enabled("club-tv/layout", Kind::Layout)
            .unwrap()
    );
    assert!(
        !db.extension_states()
            .unwrap()
            .is_enabled("club-tv/layout", Kind::Layout)
    );
    // Still listed, as it was.
    assert_eq!(extensions.layouts().unwrap().len(), 1);
    extensions.set_enabled(&db, "club-tv/layout", true).unwrap();
    assert!(
        db.extension_enabled("club-tv/layout", Kind::Layout)
            .unwrap()
    );
    // Also one of a package with a problem, as far as it can be read.
    copy_in(
        &extensions,
        "broken",
        &with_file(layout_files("broken"), "app.js", b"x"),
    );
    extensions.set_enabled(&db, "broken/layout", false).unwrap();
    assert!(!db.extension_enabled("broken/layout", Kind::Layout).unwrap());
}

#[test]
fn only_parts_of_a_kind_that_switches_are_switched() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "club", &theme_files("club"));
    copy_in(&extensions, "frame", &certificate_files("frame"));
    copy_in(
        &extensions,
        "unread",
        &[(MANIFEST_FILE.into(), b"{".to_vec())],
    );
    for id in ["club/colours", "frame/frame"] {
        assert!(
            matches!(
                extensions.set_enabled(&db, id, false),
                Err(ExtensionError::NotSwitchable(ref named)) if named == id
            ),
            "{id}"
        );
    }
    for id in [
        "club",
        "unread/layout",
        "nothing/layout",
        "standard",
        "slotpilot-scanner",
        "slotpilot-scanner/theme",
        "../club",
        "club/other",
        "",
    ] {
        assert!(
            matches!(
                extensions.set_enabled(&db, id, false),
                Err(ExtensionError::Unknown(_))
            ),
            "{id}"
        );
    }
    assert!(db.extension_states().unwrap().is_empty());
}

#[test]
fn a_plugin_runs_once_its_package_is_approved_and_while_it_is_on() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "lap-board", &plugin_files("lap-board"));
    assert!(
        db.extension_enabled("lap-board/board", Kind::Plugin)
            .unwrap()
    );
    assert!(!db.plugin_runs("lap-board/board").unwrap());
    assert_eq!(
        extensions
            .set_plugins_approved(&db, "lap-board", true)
            .unwrap(),
        ["lap-board/board"]
    );
    assert!(db.plugin_runs("lap-board/board").unwrap());
    // Replaced by an upload of the same plugins, it stays approved.
    let uploaded = extensions
        .upload(&db, &zip_of(&plugin_files("lap-board")), true)
        .unwrap();
    assert_eq!(uploaded.approval, Some(ApprovalOnReplace::Kept));
    assert!(db.plugin_runs("lap-board/board").unwrap());
    assert_eq!(
        extensions
            .set_enabled(&db, "lap-board/board", false)
            .unwrap(),
        Kind::Plugin
    );
    assert!(!db.plugin_runs("lap-board/board").unwrap());
    extensions
        .set_enabled(&db, "lap-board/board", true)
        .unwrap();
    extensions
        .set_plugins_approved(&db, "lap-board", false)
        .unwrap();
    assert!(!db.plugin_runs("lap-board/board").unwrap());
    // Only a package with a plugin has plugins to approve.
    copy_in(&extensions, "club", &theme_files("club"));
    assert!(matches!(
        extensions.set_plugins_approved(&db, "club", true),
        Err(ExtensionError::NotSwitchable(_))
    ));
    assert!(matches!(
        extensions.set_plugins_approved(&db, "nothing", true),
        Err(ExtensionError::Unknown(_))
    ));
    assert!(!db.package_state("club").unwrap().approved);
}

#[test]
fn a_plugin_serves_its_files_by_its_checksum() {
    let (_dir, extensions) = data_folder();
    let files = plugin_files("lap-board");
    copy_in(&extensions, "lap-board", &files);
    let checksum = extensions.read("lap-board").unwrap().checksum;
    for (path, kind) in [
        ("web/board.js", FileKind::Script),
        ("web/laps.mjs", FileKind::Script),
        ("web/board.css", FileKind::Style),
        ("sounds/go.ogg", FileKind::Sound(AudioType::Ogg)),
        ("data/tracks.json", FileKind::Data),
        ("images/icon.png", FileKind::Image(ImageType::Png)),
    ] {
        let file = extensions
            .plugin_file("lap-board", &checksum, path)
            .unwrap();
        assert_eq!(file.kind, kind, "{path}");
        let given = &files.iter().find(|(name, _)| name == path).unwrap().1;
        assert_eq!(&file.bytes, given, "{path}");
    }
    let refused = |id: &str, checksum: &str, path: &str| {
        matches!(
            extensions.plugin_file(id, checksum, path),
            Err(ExtensionError::UnknownFile)
        )
    };
    // Not its manifest and texts, nothing outside, nothing at another
    // checksum.
    for path in [
        MANIFEST_FILE,
        "LICENSE",
        "web/none.js",
        "../lap-board/web/board.js",
        "web/../web/board.js",
    ] {
        assert!(refused("lap-board", &checksum, path), "{path}");
    }
    assert!(refused("lap-board", &"0".repeat(64), "web/board.js"));
    assert!(matches!(
        extensions.plugin_file("nothing", &checksum, "web/board.js"),
        Err(ExtensionError::Unknown(_))
    ));
    // A file changed by hand: the plugin has another checksum, and the old
    // one names no file.
    fs::write(
        extensions.folder().join("lap-board/web/board.js"),
        b"export function mount() { return 1; }\n",
    )
    .unwrap();
    let changed = extensions.read("lap-board").unwrap().checksum;
    assert_ne!(changed, checksum);
    assert!(refused("lap-board", &checksum, "web/board.js"));
    assert!(
        extensions
            .plugin_file("lap-board", &changed, "web/board.js")
            .is_ok()
    );
    // A package without a plugin serves nothing this way, nor a plugin
    // with a problem.
    copy_in(&extensions, "club", &theme_files("club"));
    let theme = extensions.read("club").unwrap().checksum;
    assert!(refused("club", &theme, "images/logo.svg"));
    copy_in(
        &extensions,
        "broken",
        &with_file(plugin_files("broken"), "web/app.exe", b"x"),
    );
    assert!(refused("broken", &checksum, "web/board.js"));
}

#[cfg(unix)]
#[test]
fn a_plugin_serves_nothing_through_a_link() {
    let (_dir, extensions) = data_folder();
    copy_in(&extensions, "lap-board", &plugin_files("lap-board"));
    let checksum = extensions.read("lap-board").unwrap().checksum;
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("other.js"), b"export {}").unwrap();
    let file = extensions.folder().join("lap-board/web/board.js");
    fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink(outside.path().join("other.js"), &file).unwrap();
    assert!(matches!(
        extensions.plugin_file("lap-board", &checksum, "web/board.js"),
        Err(ExtensionError::UnknownFile)
    ));
}

#[test]
fn deleting_a_package_removes_what_is_kept_of_it_and_its_parts() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "club", &bundle_files("club"));
    copy_in(&extensions, "other", &layout_files("other"));
    extensions.set_enabled(&db, "club/tv", false).unwrap();
    extensions.set_enabled(&db, "club/board", false).unwrap();
    extensions.set_plugins_approved(&db, "club", true).unwrap();
    extensions.set_enabled(&db, "other/layout", false).unwrap();
    extensions.delete("club", &db).unwrap();
    assert_eq!(db.extension_state("club/tv").unwrap(), None);
    assert_eq!(db.extension_state("club/board").unwrap(), None);
    assert!(!db.package_state("club").unwrap().approved);
    assert!(db.extension_state("other/layout").unwrap().is_some());
    // Imported again, it is on and not approved, as a new package is.
    copy_in(&extensions, "club", &bundle_files("club"));
    assert!(db.extension_enabled("club/tv", Kind::Layout).unwrap());
    assert!(!db.plugin_runs("club/board").unwrap());
    // A package that is not there keeps its rows: deleting it is refused.
    fs::remove_dir_all(extensions.folder().join("other")).unwrap();
    assert!(matches!(
        extensions.delete("other", &db),
        Err(ExtensionError::Unknown(_))
    ));
    assert!(db.extension_state("other/layout").unwrap().is_some());
}

#[test]
fn a_row_without_its_part_stays_and_has_no_effect() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "club-tv", &layout_files("club-tv"));
    copy_in(&extensions, "news", &layout_files("news"));
    extensions
        .set_enabled(&db, "club-tv/layout", false)
        .unwrap();
    // Gone by hand (or unreadable for a moment).
    let aside = extensions.folder().join("..").join("aside");
    fs::rename(extensions.folder().join("club-tv"), &aside).unwrap();
    assert_eq!(extensions.layouts().unwrap().len(), 1);
    assert_eq!(extensions.remove_left_behind(), LeftBehind::default());
    // Nothing removed the row, and it touches no other package.
    let state = db.extension_state("club-tv/layout").unwrap().unwrap();
    assert_eq!((state.kind, state.enabled), (Kind::Layout, false));
    assert!(db.extension_enabled("news/layout", Kind::Layout).unwrap());
    assert!(matches!(
        extensions.set_enabled(&db, "club-tv/layout", true),
        Err(ExtensionError::Unknown(_))
    ));
    // Back again, it is off as it was.
    fs::rename(&aside, extensions.folder().join("club-tv")).unwrap();
    assert_eq!(extensions.layouts().unwrap().len(), 2);
    assert!(
        !db.extension_enabled("club-tv/layout", Kind::Layout)
            .unwrap()
    );
}

#[test]
fn a_package_replaced_keeps_whether_its_parts_are_on_but_is_no_editors_own() {
    let (_dir, extensions) = data_folder();
    let db = test_db();
    extensions
        .import(db, &zip_of(&layout_files("club-tv")), false)
        .unwrap();
    extensions.set_enabled(db, "club-tv/layout", false).unwrap();
    db.set_package_own("club-tv", true).unwrap();
    let newer = with_manifest_of(layout_manifest("club-tv"), |m| {
        m["version"] = json!("2.0.0")
    });
    let mut files = layout_files("club-tv");
    files[0].1 = json_bytes(&newer);
    let package = extensions.import(db, &zip_of(&files), true).unwrap();
    assert_eq!(package.version.as_deref(), Some("2.0.0"));
    assert!(
        !db.extension_enabled("club-tv/layout", Kind::Layout)
            .unwrap()
    );
    assert!(!db.package_state("club-tv").unwrap().own);
}

fn with_manifest_of(mut manifest: Value, change: impl FnOnce(&mut Value)) -> Value {
    change(&mut manifest);
    manifest
}

/// The manifest of a package `id` with a part of each kind: the theme
/// `colours`, the layouts `tv` and `tower-2`, the certificate design
/// `frame` and the plugin `board`.
fn bundle_manifest(id: &str) -> Value {
    let theme = manifest_value(id)["themes"][0].clone();
    let mut tv = layout_manifest(id)["layouts"][0].clone();
    tv["id"] = json!("tv");
    let mut tower = tv.clone();
    tower["id"] = json!("tower-2");
    tower["name"] = json!("Club tower");
    let frame = certificate_manifest(id)["certificates"][0].clone();
    let board = plugin_manifest(id)["plugins"][0].clone();
    json!({
        "format": "slotpilot.extension",
        "api": 1,
        "id": id,
        "name": "Club bundle",
        "version": "3.1.0",
        "author": "The club",
        "description": "Everything of the club",
        "themes": [theme],
        "layouts": [tv, tower],
        "certificates": [frame],
        "plugins": [board]
    })
}

/// The files of the package of [`bundle_manifest`].
fn bundle_files(id: &str) -> Vec<(String, Vec<u8>)> {
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (path, bytes) in theme_files(id)
        .into_iter()
        .chain(layout_files(id))
        .chain(certificate_files(id))
        .chain(plugin_files(id))
    {
        files.insert(path, bytes);
    }
    files.insert(MANIFEST_FILE.into(), json_bytes(&bundle_manifest(id)));
    files.into_iter().collect()
}

#[test]
fn a_package_holds_parts_of_every_kind() {
    let (_dir, extensions) = data_folder();
    let package = extensions
        .import(test_db(), &zip_of(&bundle_files("club")), false)
        .unwrap();
    assert_eq!(package.problem, None);
    let parts: Vec<(Kind, &str, Option<&str>)> = package
        .parts
        .iter()
        .map(|part| (part.kind, part.id.as_str(), part.name.as_deref()))
        .collect();
    assert_eq!(
        parts,
        [
            (Kind::Theme, "colours", Some("Club colours")),
            (Kind::Layout, "tv", Some("Club TV")),
            (Kind::Layout, "tower-2", Some("Club tower")),
            (Kind::Certificate, "frame", Some("Club frame")),
            (Kind::Plugin, "board", Some("Lap board")),
        ]
    );
    assert_eq!(package.author.as_deref(), Some("The club"));
    assert_eq!(
        package.description.as_deref(),
        Some("Everything of the club")
    );
    assert!(package.has_plugins());
    let ids = |entries: Vec<PartEntry>| -> Vec<String> {
        entries.into_iter().map(|entry| entry.id).collect()
    };
    assert_eq!(
        ids(extensions.layouts().unwrap()),
        ["club/tower-2", "club/tv"]
    );
    assert_eq!(
        ids(extensions.certificate_designs().unwrap()),
        ["club/frame"]
    );
    assert_eq!(ids(extensions.plugins().unwrap()), ["club/board"]);
    assert!(
        extensions
            .themes()
            .unwrap()
            .iter()
            .any(|theme| theme.id == "club/colours")
    );
    let tower = extensions.layout("club/tower-2").unwrap().unwrap();
    assert_eq!(
        (tower.package.as_str(), tower.part.as_str()),
        ("club", "tower-2")
    );
    assert_eq!(tower.name, "Club tower");
    assert_eq!(tower.version.as_deref(), Some("3.1.0"));
    assert!(tower.layout().is_some());
    assert!(tower.plugin().is_none());
    // A plugin's code may be anywhere in a package that holds one.
    assert!(
        extensions
            .plugin_file(
                "club",
                &extensions.read("club").unwrap().checksum,
                "web/board.js"
            )
            .is_ok()
    );
    // Written back, the manifest reads the same.
    let manifest = &package.checked.unwrap().manifest;
    assert_eq!(&Manifest::from_json(&manifest.to_json()).unwrap(), manifest);
}

#[test]
fn the_parts_of_a_package_with_a_problem_are_listed_with_it() {
    let (_dir, extensions) = data_folder();
    let mut manifest = bundle_manifest("club");
    manifest["layouts"][1]["variants"]["wide"]["columns"] = json!(99);
    manifest["certificates"][0]["id"] = json!("Not an id");
    let mut files = bundle_files("club");
    files.retain(|(path, _)| path != MANIFEST_FILE);
    files.push((MANIFEST_FILE.into(), json_bytes(&manifest)));
    copy_in(&extensions, "club", &files);
    let package = extensions.get("club").unwrap();
    let problem = package.problem.clone().unwrap();
    assert_eq!(problem.reason, Reason::BadValue);
    assert_eq!(
        problem.field.as_deref(),
        Some("layouts[1].variants.wide.columns")
    );
    // Those whose id can be read.
    let ids: Vec<&str> = package.parts.iter().map(|part| part.id.as_str()).collect();
    assert_eq!(ids, ["colours", "tv", "tower-2", "board"]);
    let layouts = extensions.layouts().unwrap();
    assert_eq!(layouts.len(), 2);
    assert!(
        layouts
            .iter()
            .all(|layout| layout.problem == Some(problem.clone()))
    );
    assert!(extensions.certificate_designs().unwrap().is_empty());
}

#[test]
fn a_package_lists_at_least_one_part_each_with_an_id_of_its_own() {
    let mut none = bundle_manifest("club");
    for list in ["themes", "layouts", "certificates", "plugins"] {
        none.as_object_mut().unwrap().remove(list);
    }
    assert_eq!(manifest_error(&none), (Reason::BadManifest, None));
    none["themes"] = json!([]);
    assert_eq!(manifest_error(&none), (Reason::BadManifest, None));

    let mut twice = bundle_manifest("club");
    twice["plugins"][0]["id"] = json!("tv");
    assert_eq!(
        manifest_error(&twice),
        (Reason::BadId, Some("plugins[0].id".into()))
    );
    for id in [json!("Club"), json!(""), json!(3), json!("a/b")] {
        let mut bad = bundle_manifest("club");
        bad["layouts"][1]["id"] = id.clone();
        assert_eq!(
            manifest_error(&bad),
            (Reason::BadId, Some("layouts[1].id".into())),
            "{id}"
        );
    }
    let mut no_id = bundle_manifest("club");
    no_id["themes"][0].as_object_mut().unwrap().remove("id");
    assert_eq!(
        manifest_error(&no_id),
        (Reason::BadId, Some("themes[0].id".into()))
    );
    for name in [json!(" "), json!("a".repeat(61)), json!(1)] {
        let mut bad = bundle_manifest("club");
        bad["certificates"][0]["name"] = name.clone();
        assert_eq!(
            manifest_error(&bad),
            (Reason::BadManifest, Some("certificates[0].name".into())),
            "{name}"
        );
    }
    let mut no_name = bundle_manifest("club");
    no_name["plugins"][0]
        .as_object_mut()
        .unwrap()
        .remove("name");
    assert_eq!(
        manifest_error(&no_name),
        (Reason::BadManifest, Some("plugins[0].name".into()))
    );
    let mut many = bundle_manifest("club");
    let layout = many["layouts"][0].clone();
    many["layouts"] = json!(
        (0..=MAX_PARTS)
            .map(|n| {
                let mut layout = layout.clone();
                layout["id"] = json!(format!("tv-{n}"));
                layout
            })
            .collect::<Vec<_>>()
    );
    assert_eq!(
        manifest_error(&many),
        (Reason::BadValue, Some("layouts".into()))
    );
}

#[test]
fn a_manifest_of_the_older_format_is_told_so() {
    let mut old = manifest_value("club");
    let theme = old["themes"][0].clone();
    let map = old.as_object_mut().unwrap();
    map.remove("themes");
    map.insert("kind".into(), json!("theme"));
    map.insert("theme".into(), theme);
    let (reason, field) = manifest_error(&old);
    assert_eq!(
        (reason, field.as_deref()),
        (Reason::BadManifest, Some("kind"))
    );
    assert!(
        Manifest::from_value(old)
            .unwrap_err()
            .detail
            .contains("older format")
    );
}

#[test]
fn parts_of_a_kind_not_known_are_told_apart_from_other_values() {
    let mut later = manifest_value("club");
    later["sounds"] = json!([{"id": "horn", "name": "Horn"}]);
    assert_eq!(
        manifest_error(&later),
        (Reason::KindUnsupported, Some("sounds".into()))
    );
    let (_dir, extensions) = data_folder();
    let mut files = theme_files("club");
    files[0].1 = json_bytes(&later);
    assert!(matches!(
        extensions.import(test_db(), &zip_of(&files), false),
        Err(ExtensionError::KindUnsupported(list)) if list == "sounds"
    ));
    let mut other = manifest_value("club");
    other["homepage"] = json!("https://example.org");
    assert_eq!(
        manifest_error(&other),
        (Reason::UnknownValue, Some("homepage".into()))
    );
}

#[test]
fn a_package_with_a_plugin_for_another_interface_is_refused_whole() {
    let mut manifest = bundle_manifest("club");
    manifest["api"] = json!(EXTENSION_API + 1);
    assert_eq!(
        manifest_error(&manifest),
        (Reason::ApiMismatch, Some("api".into()))
    );
    manifest["plugins"] = json!([]);
    assert_eq!(
        manifest_error(&manifest),
        (Reason::ApiTooNew, Some("api".into()))
    );
}

#[test]
fn part_ids_have_the_package_in_front() {
    assert_eq!(part_id("club", "tv"), "club/tv");
    assert_eq!(split_part_id("club/tv"), Some(("club", "tv")));
    for id in [
        "club",
        "club/",
        "/tv",
        "club/tv/x",
        "Club/tv",
        "club/t v",
        "",
    ] {
        assert_eq!(split_part_id(id), None, "{id}");
        assert!(!is_part_id(id), "{id}");
    }
    assert_eq!(
        manifest_field(Kind::Theme, 2, "dark.accent"),
        "themes[2].dark.accent"
    );
    assert_eq!(manifest_field(Kind::Theme, 0, "theme"), "themes[0]");
    assert_eq!(
        manifest_field(Kind::Layout, 1, "layout.variants.wide"),
        "layouts[1].variants.wide"
    );
    assert_eq!(manifest_field(Kind::Plugin, 0, "plugin"), "plugins[0]");
    assert_eq!(
        manifest_field(Kind::Certificate, 0, "certificate.fields[2].x"),
        "certificates[0].fields[2].x"
    );
    for (field, back) in [
        ("themes[0].dark.accent", "dark.accent"),
        ("themes[3]", "theme"),
        ("layouts[0].variants.wide", "layout.variants.wide"),
        ("certificates[1].fields[2].x", "certificate.fields[2].x"),
        ("plugins[0]", "plugin"),
        ("name", "name"),
        ("themes", "themes"),
    ] {
        assert_eq!(reader_field(field), back, "{field}");
    }
}

/// The files of the plugin package `id` with `change` done to its
/// manifest and the code of its views `code`.
fn plugin_files_with(
    id: &str,
    code: &str,
    change: impl FnOnce(&mut Value),
) -> Vec<(String, Vec<u8>)> {
    let mut manifest = plugin_manifest(id);
    change(&mut manifest);
    let mut files = plugin_files(id);
    files[0].1 = json_bytes(&manifest);
    files[1].1 = code.as_bytes().to_vec();
    files
}

/// Adds a second plugin, `clock`, to a manifest.
fn add_clock(manifest: &mut Value) {
    manifest["plugins"].as_array_mut().unwrap().push(json!({
        "id": "clock",
        "name": "Clock",
        "blocks": [{"name": "time", "title": "Time", "module": "web/laps.mjs"}]
    }));
}

fn read_only() -> ApprovedPlugins {
    ApprovedPlugins::from([("board".to_owned(), PluginRights::default())])
}

#[test]
fn approving_keeps_the_plugins_and_their_rights() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(
        &extensions,
        "lap-board",
        &plugin_files_with("lap-board", "export function mount() {}", add_clock),
    );
    extensions
        .set_plugins_approved(&db, "lap-board", true)
        .unwrap();
    assert_eq!(
        db.approved_plugins("lap-board").unwrap(),
        Some(ApprovedPlugins::from([
            ("board".to_owned(), PluginRights::default()),
            ("clock".to_owned(), PluginRights::default()),
        ]))
    );
    extensions
        .set_plugins_approved(&db, "lap-board", false)
        .unwrap();
    assert_eq!(db.approved_plugins("lap-board").unwrap(), None);
}

#[test]
fn a_replaced_package_keeps_its_approval_for_new_code_or_fewer_plugins() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(
        &extensions,
        "lap-board",
        &plugin_files_with("lap-board", "export function mount() {}", add_clock),
    );
    extensions
        .set_plugins_approved(&db, "lap-board", true)
        .unwrap();
    let approved = db.approved_plugins("lap-board").unwrap();
    // New code only.
    let uploaded = extensions
        .upload(
            &db,
            &zip_of(&plugin_files_with(
                "lap-board",
                "export function mount() { return 2; }",
                add_clock,
            )),
            true,
        )
        .unwrap();
    assert_eq!(uploaded.approval, Some(ApprovalOnReplace::Kept));
    assert_eq!(uploaded.package.version.as_deref(), Some("1.0.0"));
    assert!(db.plugin_runs("lap-board/clock").unwrap());
    // A plugin fewer; what was approved stays as it was.
    let uploaded = extensions
        .upload(&db, &zip_of(&plugin_files("lap-board")), true)
        .unwrap();
    assert_eq!(uploaded.approval, Some(ApprovalOnReplace::Kept));
    assert!(db.plugin_runs("lap-board/board").unwrap());
    assert_eq!(db.approved_plugins("lap-board").unwrap(), approved);
    // So the plugin that comes back is not new.
    let uploaded = extensions
        .upload(
            &db,
            &zip_of(&plugin_files_with(
                "lap-board",
                "export function mount() {}",
                add_clock,
            )),
            true,
        )
        .unwrap();
    assert_eq!(uploaded.approval, Some(ApprovalOnReplace::Kept));
}

#[test]
fn a_replaced_package_with_a_new_plugin_waits_for_a_new_approval() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "lap-board", &plugin_files("lap-board"));
    extensions
        .set_plugins_approved(&db, "lap-board", true)
        .unwrap();
    extensions
        .set_enabled(&db, "lap-board/board", false)
        .unwrap();
    let uploaded = extensions
        .upload(
            &db,
            &zip_of(&plugin_files_with(
                "lap-board",
                "export function mount() {}",
                add_clock,
            )),
            true,
        )
        .unwrap();
    assert_eq!(
        uploaded.approval,
        Some(ApprovalOnReplace::Withdrawn(Withdrawn {
            new_plugins: vec!["lap-board/clock".into()],
            more_rights: vec![],
        }))
    );
    assert!(!db.package_state("lap-board").unwrap().approved);
    assert_eq!(db.approved_plugins("lap-board").unwrap(), None);
    assert!(!db.plugin_runs("lap-board/clock").unwrap());
    // Whether each is on stays.
    assert!(
        !db.extension_enabled("lap-board/board", Kind::Plugin)
            .unwrap()
    );
    // Approved again, both are kept.
    extensions
        .set_plugins_approved(&db, "lap-board", true)
        .unwrap();
    assert!(db.plugin_runs("lap-board/clock").unwrap());
    assert_eq!(
        db.approved_plugins("lap-board")
            .unwrap()
            .map(|plugins| plugins.into_keys().collect::<Vec<_>>()),
        Some(vec!["board".to_owned(), "clock".to_owned()])
    );
}

#[test]
fn a_package_not_approved_has_no_approval_to_keep() {
    let (_dir, extensions) = data_folder();
    let db = db();
    let uploaded = extensions
        .upload(&db, &zip_of(&plugin_files("lap-board")), false)
        .unwrap();
    assert_eq!(uploaded.approval, None);
    let uploaded = extensions
        .upload(
            &db,
            &zip_of(&plugin_files_with(
                "lap-board",
                "export function mount() {}",
                add_clock,
            )),
            true,
        )
        .unwrap();
    assert_eq!(uploaded.approval, None);
    assert!(!db.package_state("lap-board").unwrap().approved);
}

#[test]
fn only_the_plugins_approved_run() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(
        &extensions,
        "lap-board",
        &plugin_files_with("lap-board", "export function mount() {}", add_clock),
    );
    let board = ApprovedPlugins::from([("board".to_owned(), PluginRights::default())]);
    db.set_plugins_approved("lap-board", Some(&board)).unwrap();
    let states = db.extension_states().unwrap();
    for (id, runs) in [("lap-board/board", true), ("lap-board/clock", false)] {
        assert_eq!(db.plugin_runs(id).unwrap(), runs, "{id}");
        assert_eq!(states.plugin_runs(id), runs, "{id}");
        assert_eq!(states.plugin_approved(id), runs, "{id}");
    }
    // An approval kept by an older version names no plugins: it holds
    // for every plugin of the package.
    db.conn()
        .execute(
            "UPDATE extension_state SET data = '{\"own\":false}' WHERE id = 'lap-board'",
            [],
        )
        .unwrap();
    let states = db.extension_states().unwrap();
    for id in ["lap-board/board", "lap-board/clock"] {
        assert!(db.plugin_runs(id).unwrap(), "{id}");
        assert!(states.plugin_runs(id), "{id}");
    }
}

#[test]
fn a_package_uploaded_anew_after_one_removed_by_hand_is_not_approved() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "lap-board", &plugin_files("lap-board"));
    extensions
        .set_plugins_approved(&db, "lap-board", true)
        .unwrap();
    fs::remove_dir_all(extensions.folder().join("lap-board")).unwrap();
    let uploaded = extensions
        .upload(
            &db,
            &zip_of(&plugin_files_with(
                "lap-board",
                "export function mount() {}",
                add_clock,
            )),
            false,
        )
        .unwrap();
    assert_eq!(uploaded.approval, None);
    assert!(!db.package_state("lap-board").unwrap().approved);
    assert_eq!(db.approved_plugins("lap-board").unwrap(), None);
    assert!(!db.plugin_runs("lap-board/board").unwrap());
    assert!(!db.plugin_runs("lap-board/clock").unwrap());
}

/// Makes every write of what is kept of the packages fail.
fn refuse_state_writes(db: &Database) {
    db.conn()
        .execute_batch(
            "CREATE TEMP TRIGGER refuse_insert BEFORE INSERT ON extension_state
                 BEGIN SELECT RAISE(ABORT, 'refused'); END;
             CREATE TEMP TRIGGER refuse_update BEFORE UPDATE ON extension_state
                 BEGIN SELECT RAISE(ABORT, 'refused'); END;",
        )
        .unwrap();
}

#[test]
fn an_upload_whose_approval_cannot_be_kept_changes_nothing() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "lap-board", &plugin_files("lap-board"));
    extensions
        .set_plugins_approved(&db, "lap-board", true)
        .unwrap();
    let before = contents(&extensions.folder().join("lap-board"));
    refuse_state_writes(&db);
    let newer = plugin_files_with("lap-board", "export function mount() {}", add_clock);
    let result = extensions.upload(&db, &zip_of(&newer), true);
    assert!(matches!(result, Err(ExtensionError::Db(_))), "{result:?}");
    assert_eq!(contents(&extensions.folder().join("lap-board")), before);
    assert_eq!(names_in(&extensions), ["lap-board"]);
    assert!(db.plugin_runs("lap-board/board").unwrap());
    // A package that was not there goes again.
    fs::remove_dir_all(extensions.folder().join("lap-board")).unwrap();
    let result = extensions.upload(&db, &zip_of(&newer), false);
    assert!(matches!(result, Err(ExtensionError::Db(_))), "{result:?}");
    assert!(
        names_in(&extensions).is_empty(),
        "{:?}",
        names_in(&extensions)
    );
}

#[test]
fn an_approval_kept_before_counts_for_the_package_as_it_is() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "lap-board", &plugin_files("lap-board"));
    // As an older version kept the approval: without its plugins.
    db.conn()
        .execute(
            "INSERT INTO extension_state (id, kind, enabled, data)
             VALUES ('lap-board', 'package', 1, '{\"own\":false}')",
            [],
        )
        .unwrap();
    assert_eq!(db.approved_plugins("lap-board").unwrap(), None);
    let uploaded = extensions
        .upload(
            &db,
            &zip_of(&plugin_files_with(
                "lap-board",
                "export function mount() { return 2; }",
                |_| {},
            )),
            true,
        )
        .unwrap();
    assert_eq!(uploaded.approval, Some(ApprovalOnReplace::Kept));
    assert_eq!(db.approved_plugins("lap-board").unwrap(), Some(read_only()));
    let uploaded = extensions
        .upload(
            &db,
            &zip_of(&plugin_files_with(
                "lap-board",
                "export function mount() {}",
                add_clock,
            )),
            true,
        )
        .unwrap();
    assert!(matches!(
        uploaded.approval,
        Some(ApprovalOnReplace::Withdrawn(_))
    ));
}

#[test]
fn what_a_replaced_package_asks_for_beyond_its_approval() {
    let approved = ApprovedPlugins::from([
        ("board".to_owned(), PluginRights::default()),
        (
            "lamp".to_owned(),
            PluginRights {
                role: Role::RaceControl,
                http: vec!["http://{lamp}/state".into()],
            },
        ),
    ]);
    assert!(Withdrawn::between("club", &approved, &approved).is_none());
    assert!(Withdrawn::between("club", &approved, &read_only()).is_none());
    let asked = ApprovedPlugins::from([
        (
            "board".to_owned(),
            PluginRights {
                role: Role::Admin,
                http: vec![],
            },
        ),
        (
            "lamp".to_owned(),
            PluginRights {
                role: Role::Read,
                http: vec!["http://{lamp}/state".into(), "https://a.example/".into()],
            },
        ),
        ("clock".to_owned(), PluginRights::default()),
    ]);
    assert_eq!(
        Withdrawn::between("club", &approved, &asked),
        Some(Withdrawn {
            new_plugins: vec!["club/clock".into()],
            more_rights: vec![
                (
                    "club/board".into(),
                    MoreRights {
                        role: Some(Role::Admin),
                        http: vec![],
                    }
                ),
                (
                    "club/lamp".into(),
                    MoreRights {
                        role: None,
                        http: vec!["https://a.example/".into()],
                    }
                ),
            ],
        })
    );
}

#[test]
fn the_rights_of_a_manifest_are_read_leniently() {
    let mut manifest = plugin_manifest("club");
    add_clock(&mut manifest);
    manifest["plugins"][1]["role"] = json!("admin");
    manifest["plugins"]
        .as_array_mut()
        .unwrap()
        .extend([json!({"id": "Bad"}), json!({"id": "clock", "role": "read"})]);
    assert_eq!(
        plugin_rights(&manifest),
        ApprovedPlugins::from([
            ("board".to_owned(), PluginRights::default()),
            (
                "clock".to_owned(),
                PluginRights {
                    role: Role::Admin,
                    http: vec![],
                }
            ),
        ])
    );
    assert!(plugin_rights(&json!({"plugins": 1})).is_empty());
}
