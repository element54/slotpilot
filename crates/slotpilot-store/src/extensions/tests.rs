use std::io::Write;
use std::sync::mpsc;
use std::thread;

use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::certificate_file::Page;
use crate::certificates::CertificateDesign;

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

fn manifest_value(id: &str) -> Value {
    json!({
        "format": "slotpilot.extension",
        "api": 1,
        "kind": "theme",
        "id": id,
        "name": "Club colours",
        "version": "1.0.0",
        "author": "The club",
        "license": "CC-BY-4.0",
        "theme": {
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
        }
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
    invalid(extensions.import(&zip_of(files), false)).reason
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
        .import(&zip_of(&theme_files("club-colours")), false)
        .unwrap();
    assert_eq!(package.id, "club-colours");
    assert_eq!(package.kind, Some(Kind::Theme));
    assert_eq!(package.name.as_deref(), Some("Club colours"));
    assert_eq!(package.version.as_deref(), Some("1.0.0"));
    assert_eq!(package.api, Some(1));
    assert_eq!(package.problem, None);
    let checked = package.checked.as_ref().unwrap();
    let theme = checked.manifest.theme.as_ref().unwrap();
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
    extensions.import(&zip_of(&files), false).unwrap();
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
        invalid(extensions.import(&zip, false)).reason,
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
    let refused = invalid(extensions.import(&zip, false));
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
    ] {
        let files = with_file(theme_files("club"), name, &png(1, 1));
        assert_eq!(reason_of(&files), Reason::BadPath, "{name}");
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
        let refused = invalid(extensions.import(&zip_of(&files), false));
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
        let refused = invalid(extensions.import(&zip_of(&files), false));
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
    extensions.import(&zip_of(&files), false).unwrap();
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
    let refused = invalid(extensions.import(&zip_of(&files), false));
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
    let refused = invalid(extensions.import(&zip, false));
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
        extensions.import(&archive, false),
        Err(ExtensionError::TooLarge)
    ));
}

#[test]
fn something_else_than_a_zip_is_refused() {
    let (_dir, extensions) = data_folder();
    assert_eq!(
        invalid(extensions.import(b"not a zip", false)).reason,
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
        let files = with_manifest("club", |m| m["theme"] = change.clone());
        let (_dir, extensions) = data_folder();
        let refused = invalid(extensions.import(&zip_of(&files), false));
        assert_eq!(
            (refused.reason, refused.field.as_deref()),
            (reason, Some(field)),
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
    let refused = invalid(extensions.import(&zip_of(&files), false));
    assert_eq!(refused.reason, Reason::MissingFile);
    assert_eq!(refused.file.as_deref(), Some("images/logo.svg"));
    assert_eq!(refused.field.as_deref(), Some("logo.light"));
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
            let refused = invalid(extensions.import(&zip_of(&theme_files(&id)), replace));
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
    extensions.import(&zip_of(&files), false).unwrap();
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
        m["theme"]["newer"] = json!({"what": "ever"});
    });
    let (_dir, extensions) = data_folder();
    assert_eq!(
        invalid(extensions.import(&zip_of(&files), false)).reason,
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
    assert_eq!(listed.kind, Some(Kind::Theme));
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
    extensions.import(&zip_of(&files), false).unwrap();
    let stored = fs::read_to_string(extensions.folder().join("club/images/logo.svg")).unwrap();
    assert!(stored.contains("<rect"), "{stored}");
    assert!(
        !stored.contains("script") && !stored.contains("onload"),
        "{stored}"
    );
}

#[test]
fn every_kind_is_loaded() {
    assert!(Kind::ALL.into_iter().all(Kind::is_supported));
}

fn plugin_manifest(id: &str) -> Value {
    json!({
        "format": "slotpilot.extension",
        "api": 1,
        "kind": "plugin",
        "id": id,
        "name": "Lap board",
        "version": "1.0.0",
        "plugin": {
            "views": [{"title": "Lap board", "module": "web/board.js", "lanes": true}],
            "blocks": [{"name": "laps", "title": "Laps", "module": "web/laps.mjs"}]
        }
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
        .import(&zip_of(&plugin_files("lap-board")), false)
        .unwrap();
    assert_eq!(package.kind, Some(Kind::Plugin));
    assert_eq!(package.problem, None);
    let checked = extensions.read("lap-board").unwrap();
    let plugin = checked.manifest.plugin.as_ref().unwrap();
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
    assert_eq!(
        extensions.plugin("lap-board").unwrap(),
        Some(plugins[0].clone())
    );
    assert_eq!(extensions.plugin("other").unwrap(), None);
    // Neither a layout nor a theme.
    assert!(extensions.layouts().unwrap().is_empty());
    assert!(extensions.theme("lap-board").unwrap().is_none());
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
    manifest["plugin"]["service"] = json!("service.js");
    let mut files = plugin_files("club");
    files[0].1 = json_bytes(&manifest);
    files.push((
        "service.js".into(),
        b"export function onEvent() {}".to_vec(),
    ));
    assert_eq!(
        invalid(extensions.import(&zip_of(&files), false)).reason,
        Reason::FeatureMissing
    );
    copy_in(&extensions, "club", &files);
    let listed = &extensions.plugins().unwrap()[0];
    let problem = listed.problem.as_ref().unwrap();
    assert_eq!(problem.reason, Reason::FeatureMissing);
    assert_eq!(problem.field.as_deref(), Some("plugin.service"));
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
    let refused = invalid(extensions.import(&zip_of(&files), false));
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
        let refused = invalid(extensions.import(&zip_of(&files), false));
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
        let refused = invalid(extensions.import(&zip_of(&files), false));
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
        let refused = invalid(extensions.import(&zip_of(&files), false));
        assert_eq!(refused.reason, Reason::TypeMismatch, "{name}");
        assert_eq!(refused.file.as_deref(), Some(name));
    }
    let too_large = vec![b'a'; usize::try_from(MAX_CODE_BYTES).unwrap() + 1];
    let files = with_file(plugin_files("club"), "web/big.js", &too_large);
    let (_dir, extensions) = data_folder();
    assert_eq!(
        invalid(extensions.import(&zip_of(&files), false)).reason,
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
    let refused = invalid(extensions.import(&zip_of(&files), false));
    assert_eq!(refused.reason, Reason::MissingFile);
    assert_eq!(refused.file.as_deref(), Some("web/laps.mjs"));
    assert_eq!(refused.field.as_deref(), Some("plugin.blocks[0].module"));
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
        .import(&zip_of(&theme_files("club")), false)
        .unwrap();
    let newer = with_manifest("club", |m| m["version"] = json!("2.0.0"));
    assert!(matches!(
        extensions.import(&zip_of(&newer), false),
        Err(ExtensionError::Exists(id)) if id == "club"
    ));
    assert_eq!(
        extensions.list().unwrap()[0].version.as_deref(),
        Some("1.0.0")
    );
    let replaced = extensions.import(&zip_of(&newer), true).unwrap();
    assert_eq!(replaced.version.as_deref(), Some("2.0.0"));
    assert_eq!(names_in(&extensions), ["club"]);
}

#[test]
fn a_failed_replace_keeps_the_old_package() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(&zip_of(&theme_files("club")), false)
        .unwrap();
    let before = contents(&extensions.folder().join("club"));

    // Refused by a rule.
    let broken = with_manifest("club", |m| m["theme"]["dark"]["accent"] = json!("red"));
    invalid(extensions.import(&zip_of(&broken), true));
    assert_eq!(contents(&extensions.folder().join("club")), before);
    assert_eq!(names_in(&extensions), ["club"]);

    // Failing as the new one is moved in: the old one goes back.
    let newer = with_manifest("club", |m| m["version"] = json!("2.0.0"));
    let calls = std::cell::Cell::new(0);
    let result = extensions.import_with(&zip_of(&newer), true, |from, to| {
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
fn writes_wait_for_each_other() {
    let (_dir, extensions) = data_folder();
    let held = write_lock();
    let (done, finished) = mpsc::channel();
    let waiting = {
        let extensions = extensions.clone();
        thread::spawn(move || {
            let result = extensions.import(&zip_of(&theme_files("club")), false);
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
            thread::spawn(move || extensions.import(&zip_of(&files), true))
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
        .import(&zip_of(&theme_files("club")), false)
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
    extensions.import(&exported, false).unwrap();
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
        .import(&zip_of(&theme_files("club")), false)
        .unwrap();
    for hidden in [".incoming-abc", ".old-club-x1y2", ".deleted-club-z9"] {
        copy_in(&extensions, hidden, &theme_files("club"));
    }
    // A replace cut off after the old package was moved aside.
    copy_in(&extensions, ".old-gone-q7", &theme_files("gone"));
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
        [".deleted-club-z9", ".incoming-abc", ".old-club-x1y2"]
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
        .import(&zip_of(&theme_files("club")), false)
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
        .import(&zip_of(&theme_files("club")), false)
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
        .import(&zip_of(&theme_files("club")), false)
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
        .import(&zip_of(&theme_files("club")), false)
        .unwrap();
    // Not a theme, and one whose manifest cannot be read: not listed.
    copy_in(
        &extensions,
        "board",
        &with_manifest("board", |m| m["kind"] = json!("layout")),
    );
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
            "standard", BUILTIN[0], BUILTIN[1], BUILTIN[2], "club", "faulty"
        ]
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
        .import(&zip_of(&theme_files("club")), false)
        .unwrap();
    copy_in(
        &extensions,
        "board",
        &with_manifest("board", |m| m["kind"] = json!("layout")),
    );
    copy_in(
        &extensions,
        "faulty",
        &with_file(theme_files("faulty"), "app.js", b"x"),
    );
    for theme in extensions.themes().unwrap() {
        assert_eq!(extensions.theme(&theme.id).unwrap(), Some(theme));
    }
    assert_eq!(extensions.theme("board").unwrap(), None);
    assert_eq!(extensions.theme("missing").unwrap(), None);
    assert_eq!(extensions.theme("../club").unwrap(), None);
    let standard = extensions.theme("standard").unwrap().unwrap();
    assert!(standard.builtin && standard.checked.is_none());
}

#[test]
fn each_file_of_a_package_carries_a_hash_of_its_content() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(&zip_of(&theme_files("club")), false)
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
            let refused = invalid(extensions.import(&zip_of(&files), replace));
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
        assert_eq!(manifest.theme, builtin.manifest.theme);

        let imported = extensions.import(&exported, false).unwrap();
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
        let file = theme
            .checked
            .as_ref()
            .unwrap()
            .manifest
            .theme
            .clone()
            .unwrap();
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
    assert_eq!(manifest.theme, Some(crate::theme::standard_theme()));

    let imported = extensions.import(&exported, false).unwrap();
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
        "kind": "certificate",
        "id": id,
        "name": "Club frame",
        "version": "1.0.0",
        "certificate": {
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
        }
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
        .import(&zip_of(&certificate_files("club-frame")), false)
        .unwrap();
    assert_eq!(package.kind, Some(Kind::Certificate));
    assert_eq!(package.problem, None);
    let manifest = &package.checked.as_ref().unwrap().manifest;
    assert_eq!(manifest.theme, None);
    let design = manifest.certificate.as_ref().unwrap();
    assert_eq!(design.page, Page::Landscape);
    assert_eq!(design.fields.len(), 3);

    let designs = extensions.certificate_designs().unwrap();
    assert_eq!(designs.len(), 1);
    let entry = &designs[0];
    assert_eq!(entry.id, "club-frame");
    assert_eq!(entry.name, "Club frame");
    assert_eq!(entry.version.as_deref(), Some("1.0.0"));
    assert_eq!(entry.problem, None);
    assert_eq!(entry.page(), Some(Page::Landscape));
    assert_eq!(entry.design(), Some(design));
    assert_eq!(
        extensions
            .certificate_design("club-frame")
            .unwrap()
            .as_ref(),
        Some(entry)
    );

    let before = contents(&extensions.folder().join("club-frame"));
    let exported = extensions.export("club-frame").unwrap();
    extensions.delete("club-frame", &db()).unwrap();
    assert!(extensions.certificate_designs().unwrap().is_empty());
    extensions.import(&exported, false).unwrap();
    assert_eq!(contents(&extensions.folder().join("club-frame")), before);
    assert!(extensions.read("club-frame").is_ok());
}

#[test]
fn a_certificate_design_written_back_reads_the_same() {
    let text = json_bytes(&certificate_manifest("club-frame"));
    let manifest = Manifest::from_json(std::str::from_utf8(&text).unwrap()).unwrap();
    assert_eq!(Manifest::from_json(&manifest.to_json()).unwrap(), manifest);
    let written: Value = serde_json::from_str(&manifest.to_json()).unwrap();
    assert_eq!(written["kind"], "certificate");
    assert!(written.get("theme").is_none());
}

#[test]
fn each_kind_takes_only_its_own_part() {
    let mut no_design = certificate_manifest("club");
    no_design.as_object_mut().unwrap().remove("certificate");
    assert_eq!(
        manifest_error(&no_design),
        (Reason::BadManifest, Some("certificate".into()))
    );
    let mut with_theme = certificate_manifest("club");
    with_theme["theme"] = json!({});
    assert_eq!(
        manifest_error(&with_theme),
        (Reason::UnknownValue, Some("theme".into()))
    );
    let mut theme_with_design = manifest_value("club");
    theme_with_design["certificate"] = certificate_manifest("club")["certificate"].clone();
    assert_eq!(
        manifest_error(&theme_with_design),
        (Reason::UnknownValue, Some("certificate".into()))
    );
    let mut bad_field = certificate_manifest("club");
    bad_field["certificate"]["fields"][1]["x"] = json!(-1);
    assert_eq!(
        manifest_error(&bad_field),
        (Reason::BadValue, Some("certificate.fields[1].x".into()))
    );
}

#[test]
fn an_svg_background_is_stored_without_its_script() {
    let mut files = certificate_files("club-frame");
    files[2].1 = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><script>alert(2)</script><rect width="1" height="1"/></svg>"#.to_vec();
    let (_dir, extensions) = data_folder();
    extensions.import(&zip_of(&files), false).unwrap();
    let stored =
        fs::read_to_string(extensions.folder().join("club-frame/images/frame.svg")).unwrap();
    assert!(stored.contains("<rect"), "{stored}");
    assert!(
        !stored.contains("script") && !stored.contains("onload"),
        "{stored}"
    );
}

#[test]
fn the_names_of_the_built_in_certificate_designs_are_reserved_for_certificate_designs() {
    for name in CertificateDesign::NAMES {
        let (_dir, extensions) = data_folder();
        let refused = invalid(extensions.import(&zip_of(&certificate_files(name)), false));
        assert_eq!(refused.reason, Reason::ReservedId, "{name}");
        assert_eq!(refused.field.as_deref(), Some("id"));
        assert!(is_reserved_for(Kind::Certificate, name));
        // A theme may have the name.
        assert!(!is_reserved_for(Kind::Theme, name));
        assert!(!is_reserved_id(name));
        let theme = extensions
            .import(&zip_of(&theme_files(name)), false)
            .unwrap();
        assert_eq!(theme.problem, None, "{name}");
    }
    // The ids reserved for every package hold for certificate designs too.
    for id in ["standard", "new", "copy", "slotpilot-frame"] {
        assert!(is_reserved_for(Kind::Certificate, id), "{id}");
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
    let refused = invalid(extensions.import(&zip_of(&without_sponsor), false));
    assert_eq!(refused.reason, Reason::MissingFile);
    assert_eq!(refused.file.as_deref(), Some("images/sponsor.png"));
    assert_eq!(refused.field.as_deref(), Some("certificate.fields[2].file"));

    // A font where an image belongs.
    let files = with_certificate("club", |m| {
        m["certificate"]["background"]["file"] = json!("fonts/club-serif.woff2");
    });
    let refused = invalid(extensions.import(&zip_of(&files), false));
    assert_eq!(refused.reason, Reason::WrongFileKind);
    assert_eq!(
        refused.field.as_deref(),
        Some("certificate.background.file")
    );

    // An image that is none.
    let mut files = certificate_files("club");
    files[3].1 = b"not an image".to_vec();
    let refused = invalid(extensions.import(&zip_of(&files), false));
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
        Some("certificate.background.file")
    );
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
fn a_certificate_design_copied_in_by_hand_before_loads_now() {
    // An older version listed it as a kind not supported; nothing on disk
    // changes, it is read as a design.
    let (_dir, extensions) = data_folder();
    copy_in(&extensions, "club-frame", &certificate_files("club-frame"));
    let listed = &extensions.list().unwrap()[0];
    assert_eq!(listed.kind, Some(Kind::Certificate));
    assert_eq!(listed.problem, None);
    let entry = extensions
        .certificate_design("club-frame")
        .unwrap()
        .unwrap();
    assert_eq!(entry.problem, None);
    assert_eq!(entry.page(), Some(Page::Landscape));
}

#[test]
fn themes_and_certificate_designs_are_listed_apart() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(&zip_of(&theme_files("club")), false)
        .unwrap();
    extensions
        .import(&zip_of(&certificate_files("club-frame")), false)
        .unwrap();
    extensions
        .import(&zip_of(&certificate_files("a-frame")), false)
        .unwrap();
    let themes: Vec<String> = extensions
        .themes()
        .unwrap()
        .into_iter()
        .map(|theme| theme.id)
        .collect();
    assert!(themes.contains(&"club".to_owned()));
    assert!(!themes.iter().any(|id| id.ends_with("frame")), "{themes:?}");
    assert_eq!(extensions.theme("club-frame").unwrap(), None);

    let designs: Vec<String> = extensions
        .certificate_designs()
        .unwrap()
        .into_iter()
        .map(|design| design.id)
        .collect();
    assert_eq!(designs, ["a-frame", "club-frame"]);
    assert_eq!(extensions.certificate_design("club").unwrap(), None);
    assert_eq!(extensions.certificate_design("unknown").unwrap(), None);
    assert_eq!(extensions.certificate_design("../x").unwrap(), None);
    assert_eq!(
        extensions.certificate_design("slotpilot-neon").unwrap(),
        None
    );
}

#[test]
fn a_certificate_design_serves_its_fonts_and_images() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(&zip_of(&certificate_files("club-frame")), false)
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
        "kind": "layout",
        "id": id,
        "name": "Club TV",
        "version": "1.0.0",
        "layout": {"variants": {
            "wide": {"columns": 12, "rows": 12, "fit_rows": [0], "padding": [32, 40], "gap": 24,
                "blocks": [
                    {"block": "header", "x": 0, "y": 0, "w": 9, "h": 1, "settings": {"weather": true}},
                    {"block": "logo", "x": 9, "y": 0, "w": 3, "h": 1, "image": "images/club.svg"},
                    {"block": "lane-cards", "x": 0, "y": 1, "w": 12, "h": 10},
                    {"block": "3d-board.wind", "x": 0, "y": 11, "w": 12, "h": 1}
                ]},
            "phone": {"columns": 1, "rows": 3,
                "blocks": [{"block": "clock", "x": 0, "y": 0, "w": 1, "h": 1},
                           {"block": "image", "x": 0, "y": 1, "w": 1, "h": 2, "image": "images/sponsor.png"}]}
        }}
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
        .import(&zip_of(&layout_files("club-tv")), false)
        .unwrap();
    assert_eq!(package.kind, Some(Kind::Layout));
    assert_eq!(package.problem, None);
    let manifest = &package.checked.as_ref().unwrap().manifest;
    assert_eq!((&manifest.theme, &manifest.certificate), (&None, &None));
    let layout = manifest.layout.as_ref().unwrap();
    assert_eq!(layout.variants.wide.blocks.len(), 4);
    assert!(layout.variants.tall.is_none());
    assert_eq!(layout.variants.phone.as_ref().unwrap().rows, 3);

    let layouts = extensions.layouts().unwrap();
    assert_eq!(layouts.len(), 1);
    let entry = &layouts[0];
    assert_eq!(entry.id, "club-tv");
    assert_eq!(entry.name, "Club TV");
    assert_eq!(entry.version.as_deref(), Some("1.0.0"));
    assert_eq!(entry.problem, None);
    assert_eq!(entry.layout(), Some(layout));
    assert_eq!(extensions.layout("club-tv").unwrap().as_ref(), Some(entry));

    let before = contents(&extensions.folder().join("club-tv"));
    let exported = extensions.export("club-tv").unwrap();
    extensions.delete("club-tv", &db()).unwrap();
    assert!(extensions.layouts().unwrap().is_empty());
    extensions.import(&exported, false).unwrap();
    assert_eq!(contents(&extensions.folder().join("club-tv")), before);
    assert!(extensions.read("club-tv").is_ok());
}

#[test]
fn a_layout_written_back_reads_the_same() {
    let text = json_bytes(&layout_manifest("club-tv"));
    let manifest = Manifest::from_json(std::str::from_utf8(&text).unwrap()).unwrap();
    assert_eq!(Manifest::from_json(&manifest.to_json()).unwrap(), manifest);
    let written: Value = serde_json::from_str(&manifest.to_json()).unwrap();
    assert_eq!(written["kind"], "layout");
    assert!(written.get("theme").is_none() && written.get("certificate").is_none());
}

#[test]
fn a_layout_takes_only_its_own_part() {
    let mut no_layout = layout_manifest("club");
    no_layout.as_object_mut().unwrap().remove("layout");
    assert_eq!(
        manifest_error(&no_layout),
        (Reason::BadManifest, Some("layout".into()))
    );
    let mut with_theme = layout_manifest("club");
    with_theme["theme"] = json!({});
    assert_eq!(
        manifest_error(&with_theme),
        (Reason::UnknownValue, Some("theme".into()))
    );
    let mut theme_with_layout = manifest_value("club");
    theme_with_layout["layout"] = layout_manifest("club")["layout"].clone();
    assert_eq!(
        manifest_error(&theme_with_layout),
        (Reason::UnknownValue, Some("layout".into()))
    );
    let mut bad_block = layout_manifest("club");
    bad_block["layout"]["variants"]["wide"]["blocks"][2]["w"] = json!(13);
    assert_eq!(
        manifest_error(&bad_block),
        (
            Reason::BadValue,
            Some("layout.variants.wide.blocks[2].w".into())
        )
    );
}

#[test]
fn the_ids_reserved_for_every_package_hold_for_layouts() {
    for id in ["standard", "new", "copy", "tv", "tower", "slotpilot-tv"] {
        assert!(is_reserved_for(Kind::Layout, id), "{id}");
        assert_eq!(reason_of(&layout_files(id)), Reason::ReservedId, "{id}");
    }
    // The names of the certificate designs built in are free for layouts.
    assert!(!is_reserved_for(Kind::Layout, "classic"));
    let (_dir, extensions) = data_folder();
    let package = extensions
        .import(&zip_of(&layout_files("classic")), false)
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
    let refused = invalid(extensions.import(&zip_of(&without_sponsor), false));
    assert_eq!(refused.reason, Reason::MissingFile);
    assert_eq!(refused.file.as_deref(), Some("images/sponsor.png"));
    assert_eq!(
        refused.field.as_deref(),
        Some("layout.variants.phone.blocks[1].image")
    );

    // A font where an image belongs.
    let mut manifest = layout_manifest("club");
    manifest["layout"]["variants"]["wide"]["blocks"][1]["image"] = json!("fonts/club.woff2");
    let mut files = layout_files("club");
    files[0].1 = json_bytes(&manifest);
    files.push(("fonts/club.woff2".into(), woff2()));
    let refused = invalid(extensions.import(&zip_of(&files), false));
    assert_eq!(refused.reason, Reason::WrongFileKind);
    assert_eq!(
        refused.field.as_deref(),
        Some("layout.variants.wide.blocks[1].image")
    );

    // An image that is none.
    let mut files = layout_files("club");
    files[2].1 = b"not an image".to_vec();
    let refused = invalid(extensions.import(&zip_of(&files), false));
    assert_eq!(refused.reason, Reason::TypeMismatch);
    assert_eq!(refused.file.as_deref(), Some("images/sponsor.png"));

    // Code is no file of a layout.
    let refused = invalid(extensions.import(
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
        Some("layout.variants.wide.blocks[1].image")
    );
    assert_eq!(entry.layout(), None);
    assert!(matches!(
        extensions.package_file("club", "images/sponsor.png"),
        Err(ExtensionError::UnknownFile)
    ));
}

#[test]
fn a_layout_copied_in_by_hand_before_loads_now() {
    // An older version listed it as a kind not supported; nothing on disk
    // changes, it is read as a layout.
    let (_dir, extensions) = data_folder();
    copy_in(&extensions, "club-tv", &layout_files("club-tv"));
    let before = contents(&extensions.folder().join("club-tv"));
    let listed = &extensions.list().unwrap()[0];
    assert_eq!(listed.kind, Some(Kind::Layout));
    assert_eq!(listed.problem, None);
    let entry = extensions.layout("club-tv").unwrap().unwrap();
    assert_eq!(entry.problem, None);
    assert!(entry.layout().is_some());
    assert_eq!(contents(&extensions.folder().join("club-tv")), before);
}

#[test]
fn themes_layouts_and_certificate_designs_are_listed_apart() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(&zip_of(&theme_files("club")), false)
        .unwrap();
    extensions
        .import(&zip_of(&certificate_files("club-frame")), false)
        .unwrap();
    for id in ["club-tv", "a-board"] {
        extensions
            .import(&zip_of(&layout_files(id)), false)
            .unwrap();
    }
    let layouts: Vec<String> = extensions
        .layouts()
        .unwrap()
        .into_iter()
        .map(|layout| layout.id)
        .collect();
    assert_eq!(layouts, ["a-board", "club-tv"]);
    for id in ["club", "club-frame", "unknown", "../x", "slotpilot-neon"] {
        assert_eq!(extensions.layout(id).unwrap(), None, "{id}");
    }
    assert_eq!(extensions.theme("club-tv").unwrap(), None);
    assert_eq!(extensions.certificate_design("club-tv").unwrap(), None);
    assert!(
        !extensions
            .themes()
            .unwrap()
            .iter()
            .any(|theme| theme.id == "club-tv")
    );
}

#[test]
fn a_layout_serves_its_images() {
    let (_dir, extensions) = data_folder();
    extensions
        .import(&zip_of(&layout_files("club-tv")), false)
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
    manifest["layout"] = serde_json::to_value(crate::layout_file::starter_layout()).unwrap();
    let files = vec![(MANIFEST_FILE.to_owned(), json_bytes(&manifest))];
    let (_dir, extensions) = data_folder();
    let package = extensions.import(&zip_of(&files), false).unwrap();
    assert_eq!(package.problem, None);
}

#[test]
fn a_layout_is_switched_off_and_on() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "club-tv", &layout_files("club-tv"));
    assert!(db.extension_enabled("club-tv", Kind::Layout).unwrap());
    assert_eq!(
        extensions.set_enabled(&db, "club-tv", false).unwrap(),
        Kind::Layout
    );
    assert!(!db.extension_enabled("club-tv", Kind::Layout).unwrap());
    assert!(
        !db.extension_states()
            .unwrap()
            .is_enabled("club-tv", Kind::Layout)
    );
    // Still listed, as it was.
    assert_eq!(extensions.layouts().unwrap().len(), 1);
    extensions.set_enabled(&db, "club-tv", true).unwrap();
    assert!(db.extension_enabled("club-tv", Kind::Layout).unwrap());
    // Also one with a problem.
    copy_in(
        &extensions,
        "broken",
        &with_file(layout_files("broken"), "app.js", b"x"),
    );
    extensions.set_enabled(&db, "broken", false).unwrap();
    assert!(!db.extension_enabled("broken", Kind::Layout).unwrap());
}

#[test]
fn only_packages_of_a_kind_that_switches_are_switched() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "club", &theme_files("club"));
    copy_in(
        &extensions,
        "unread",
        &[(MANIFEST_FILE.into(), b"{".to_vec())],
    );
    for id in ["club", "unread"] {
        assert!(
            matches!(
                extensions.set_enabled(&db, id, false),
                Err(ExtensionError::NotSwitchable(ref named)) if named == id
            ),
            "{id}"
        );
    }
    for id in ["nothing", "standard", "slotpilot-scanner", "../club", ""] {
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
fn a_plugin_is_off_until_switched_on() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "lap-board", &plugin_files("lap-board"));
    assert!(!db.extension_enabled("lap-board", Kind::Plugin).unwrap());
    assert_eq!(
        extensions.set_enabled(&db, "lap-board", true).unwrap(),
        Kind::Plugin
    );
    assert!(db.extension_enabled("lap-board", Kind::Plugin).unwrap());
    // Replaced by an upload, it stays on.
    extensions
        .import(&zip_of(&plugin_files("lap-board")), true)
        .unwrap();
    assert!(db.extension_enabled("lap-board", Kind::Plugin).unwrap());
    extensions.set_enabled(&db, "lap-board", false).unwrap();
    assert!(!db.extension_enabled("lap-board", Kind::Plugin).unwrap());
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
    // A theme serves nothing this way, nor a plugin with a problem.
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
fn deleting_a_package_removes_what_is_kept_of_it() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "club-tv", &layout_files("club-tv"));
    copy_in(&extensions, "other", &layout_files("other"));
    extensions.set_enabled(&db, "club-tv", false).unwrap();
    extensions.set_enabled(&db, "other", false).unwrap();
    extensions.delete("club-tv", &db).unwrap();
    assert_eq!(db.extension_state("club-tv").unwrap(), None);
    assert!(db.extension_state("other").unwrap().is_some());
    // Imported again, it is on, as a new layout is.
    copy_in(&extensions, "club-tv", &layout_files("club-tv"));
    assert!(db.extension_enabled("club-tv", Kind::Layout).unwrap());
    // A package that is not there keeps its row: deleting it is refused.
    fs::remove_dir_all(extensions.folder().join("other")).unwrap();
    assert!(matches!(
        extensions.delete("other", &db),
        Err(ExtensionError::Unknown(_))
    ));
    assert!(db.extension_state("other").unwrap().is_some());
}

#[test]
fn a_row_without_its_package_stays_and_has_no_effect() {
    let (_dir, extensions) = data_folder();
    let db = db();
    copy_in(&extensions, "club-tv", &layout_files("club-tv"));
    copy_in(&extensions, "news", &layout_files("news"));
    extensions.set_enabled(&db, "club-tv", false).unwrap();
    // Gone by hand (or unreadable for a moment).
    let aside = extensions.folder().join("..").join("aside");
    fs::rename(extensions.folder().join("club-tv"), &aside).unwrap();
    assert_eq!(extensions.layouts().unwrap().len(), 1);
    assert_eq!(extensions.remove_left_behind(), LeftBehind::default());
    // Nothing removed the row, and it touches no other package.
    let state = db.extension_state("club-tv").unwrap().unwrap();
    assert_eq!((state.kind, state.enabled), (Kind::Layout, false));
    assert!(db.extension_enabled("news", Kind::Layout).unwrap());
    assert!(matches!(
        extensions.set_enabled(&db, "club-tv", true),
        Err(ExtensionError::Unknown(_))
    ));
    // Back again, it is off as it was.
    fs::rename(&aside, extensions.folder().join("club-tv")).unwrap();
    assert_eq!(extensions.layouts().unwrap().len(), 2);
    assert!(!db.extension_enabled("club-tv", Kind::Layout).unwrap());
}

#[test]
fn a_package_replaced_keeps_whether_it_is_on() {
    let (_dir, extensions) = data_folder();
    let db = db();
    extensions
        .import(&zip_of(&layout_files("club-tv")), false)
        .unwrap();
    extensions.set_enabled(&db, "club-tv", false).unwrap();
    let newer = with_manifest_of(layout_manifest("club-tv"), |m| {
        m["version"] = json!("2.0.0")
    });
    let mut files = layout_files("club-tv");
    files[0].1 = json_bytes(&newer);
    let package = extensions.import(&zip_of(&files), true).unwrap();
    assert_eq!(package.version.as_deref(), Some("2.0.0"));
    assert!(!db.extension_enabled("club-tv", Kind::Layout).unwrap());
}

fn with_manifest_of(mut manifest: Value, change: impl FnOnce(&mut Value)) -> Value {
    change(&mut manifest);
    manifest
}
