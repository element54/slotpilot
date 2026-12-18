use std::io::Write;
use std::sync::mpsc;
use std::thread;

use serde_json::json;
use tempfile::TempDir;

use super::*;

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
fn other_kinds_are_listed_as_unsupported_and_refused_on_import() {
    for kind in [Kind::Layout, Kind::Plugin, Kind::Certificate] {
        let manifest = json!({
            "format": "slotpilot.extension",
            "api": 1,
            "kind": kind.as_str(),
            "id": "club",
            "name": "Club",
            "version": "1.0.0",
            "something": {"of": "its own"}
        });
        let files = vec![
            (MANIFEST_FILE.to_owned(), json_bytes(&manifest)),
            ("main.js".to_owned(), b"export default {}".to_vec()),
        ];
        let (_dir, extensions) = data_folder();
        match extensions.import(&zip_of(&files), false) {
            Err(ExtensionError::KindUnsupported(named)) => assert_eq!(named, kind.as_str()),
            other => panic!("{kind:?}: {other:?}"),
        }
        assert_eq!(names_in(&extensions), Vec::<String>::new());
        copy_in(&extensions, "club", &files);
        let listed = &extensions.list().unwrap()[0];
        assert_eq!(listed.kind, Some(kind));
        assert_eq!(listed.name.as_deref(), Some("Club"));
        assert_eq!(
            listed.problem.as_ref().unwrap().reason,
            Reason::KindUnsupported
        );
        assert!(matches!(
            extensions.read("club"),
            Err(ExtensionError::KindUnsupported(named)) if named == kind.as_str()
        ));
    }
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
    extensions.delete("club").unwrap();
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
    extensions.delete("club").unwrap();
    assert_eq!(names_in(&extensions), Vec::<String>::new());
}

#[test]
fn unknown_packages_are_not_found() {
    let (_dir, extensions) = data_folder();
    for id in ["club", "..", ".incoming-x", "a/b", ""] {
        assert!(
            matches!(extensions.delete(id), Err(ExtensionError::Unknown(_))),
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
            matches!(extensions.delete(id), Err(ExtensionError::Builtin(ref named)) if named == id),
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
    extensions.delete("slotpilot-x").unwrap();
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
    extensions.delete("club").unwrap();
    assert!(extensions.list().unwrap().is_empty());
    assert!(matches!(
        extensions.get("club"),
        Err(ExtensionError::Unknown(_))
    ));
}
