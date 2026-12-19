use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use tempfile::TempDir;

use super::*;
use crate::extensions::test_db;
use crate::extensions::{ExtensionError, Package, Reason, is_reserved_id};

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

/// The package of the part `id` (`club` of `club/theme`); a package's id
/// as it is.
fn package(id: &str) -> &str {
    id.split('/').next().unwrap()
}

/// A theme `club/theme` copied in by hand, marked as one of the editors'
/// own: a font of its own, a logo that is also the dark background, a
/// light background.
fn club(extensions: &Extensions) {
    club_as(extensions, true);
}

/// The theme of [`club`], one of the editors' own if `own`.
fn club_as(extensions: &Extensions, own: bool) {
    let manifest = json!({
        "format": "slotpilot.extension",
        "api": 1,
        "id": "club",
        "name": "Club colours",
        "version": "2.0.0",
        "license": "CC-BY-4.0",
        "themes": [{
            "id": "theme",
            "name": "Club colours",
            "light": {"accent": "#0ea5e9"},
            "dark": {"accent": "#38bdf8"},
            "fonts": {
                "text": {"family": "Club Sans", "files": [
                    {"file": "fonts/club-sans.woff2", "weight": "100 900", "style": "normal"},
                    {"file": "fonts/club-sans-italic.woff2", "style": "italic"}
                ]},
                "numbers": {"family": "JetBrains Mono"}
            },
            "logo": {"light": "images/logo.svg"},
            "background": {"light": "images/track.png", "dark": "images/logo.svg", "fit": "tile"}
        }]
    });
    let root = extensions.folder().join("club");
    for (path, bytes) in [
        (
            "extension.json",
            serde_json::to_vec_pretty(&manifest).unwrap(),
        ),
        ("fonts/club-sans.woff2", woff2()),
        ("fonts/club-sans-italic.woff2", woff2()),
        ("images/logo.svg", SVG_LOGO.to_vec()),
        ("images/track.png", png(4, 3)),
        ("LICENSE", b"Free.\n".to_vec()),
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    test_db().set_package_own("club", own).unwrap();
}

/// The theme of the package of `id` (a theme's or its package's), which
/// holds one.
fn theme_of(extensions: &Extensions, id: &str) -> ThemeFile {
    let package = extensions.get(package(id)).unwrap();
    assert_eq!(package.problem, None, "{id}");
    let manifest = package.checked.unwrap().manifest;
    assert_eq!(manifest.themes.len(), 1);
    manifest.themes[0].content.clone()
}

/// The paths of the files in the package of `id`.
fn files_of(extensions: &Extensions, id: &str) -> Vec<String> {
    let mut found = Vec::new();
    plain_files(&extensions.folder().join(package(id)), "", &mut found).unwrap();
    found.into_iter().map(|(path, _)| path).collect()
}

fn refused(result: Result<ThemeEntry, ExtensionError>) -> Invalid {
    match result {
        Err(ExtensionError::Invalid(invalid)) => invalid,
        other => panic!("not refused as invalid: {other:?}"),
    }
}

fn change_of(theme: &ThemeFile, name: &str) -> ThemeChange {
    ThemeChange {
        name: name.to_owned(),
        light: theme.light.clone(),
        dark: theme.dark.clone(),
        fonts: theme
            .fonts
            .iter()
            .map(|(slot, font)| {
                (
                    slot.clone(),
                    FontChange {
                        family: font.family.clone(),
                        files: None,
                    },
                )
            })
            .collect(),
        fit: theme.background.fit,
    }
}

#[test]
fn ids_come_from_names() {
    for (name, id) in [
        ("Club colours", "club-colours"),
        (
            "  Vereinsfarben Größe Über!  ",
            "vereinsfarben-groesse-ueber",
        ),
        ("Crème brûlée 2", "creme-brulee-2"),
        ("SlotPilot Neon", "neon"),
        ("slotpilot-slotpilot-x", "x"),
        ("SlotPilot-", "slotpilot"),
        ("!!!", "theme"),
        ("東京", "theme"),
        ("", "theme"),
    ] {
        assert_eq!(id_from_name(name), id, "{name}");
    }
    let long = id_from_name(&"Abc ".repeat(20));
    assert!(long.len() <= MAX_ID_CHARS && is_valid_id(&long), "{long}");
    assert!(!long.ends_with('-'));
}

#[test]
fn a_new_theme_is_empty_under_an_id_of_its_name() {
    let (_dir, extensions) = data_folder();
    let made = extensions
        .create_theme(test_db(), "Club colours", None, &PackageTarget::default())
        .unwrap();
    assert_eq!(made.id, "club-colours/club-colours");
    assert_eq!(
        (made.package.as_str(), made.part.as_str()),
        ("club-colours", "club-colours")
    );
    assert_eq!(made.name, "Club colours");
    assert!(test_db().package_state("club-colours").unwrap().own);
    let package = extensions.get("club-colours").unwrap();
    assert_eq!(package.name.as_deref(), Some("Club colours"));
    assert_eq!(package.parts.len(), 1);
    assert_eq!(made.version.as_deref(), Some("1.0.0"));
    assert!(!made.builtin);
    assert_eq!(made.problem, None);
    assert_eq!(theme_of(&extensions, "club-colours"), ThemeFile::default());
    assert_eq!(files_of(&extensions, "club-colours"), [MANIFEST_FILE]);
    // Nothing hidden is left behind.
    let names: Vec<String> = fs::read_dir(extensions.folder())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["club-colours"]);

    // The same name again, and names whose ids are reserved.
    for (name, id) in [
        ("Club colours", "club-colours-2"),
        ("Club colours", "club-colours-3"),
        ("Standard", "standard-2"),
        ("Dark", "dark-2"),
        ("TV", "tv-2"),
        ("SlotPilot Neon", "neon"),
        ("slotpilot-neon", "neon-2"),
    ] {
        let made = extensions
            .create_theme(test_db(), name, None, &PackageTarget::default())
            .unwrap();
        assert_eq!(made.package, id, "{name}");
        assert!(!is_reserved_id(&made.package));
        assert_eq!(made.name, name);
    }
    // A long name keeps its id within the limit, taken or not.
    let long = "A very long name for a theme of the club!";
    let first = extensions
        .create_theme(test_db(), long, None, &PackageTarget::default())
        .unwrap()
        .package;
    let second = extensions
        .create_theme(test_db(), long, None, &PackageTarget::default())
        .unwrap()
        .package;
    assert!(first.len() <= MAX_ID_CHARS && second.len() <= MAX_ID_CHARS);
    assert!(second.ends_with("-2"), "{second}");
    assert_ne!(first, second);
    // A package of another kind takes its id too.
    fs::create_dir_all(extensions.folder().join("board")).unwrap();
    assert_eq!(
        extensions
            .create_theme(test_db(), "Board", None, &PackageTarget::default())
            .unwrap()
            .id,
        "board-2/board"
    );
}

#[test]
fn a_name_must_be_given() {
    let (_dir, extensions) = data_folder();
    for name in ["", "   ", "a\nb", &"x".repeat(61)] {
        let invalid =
            refused(extensions.create_theme(test_db(), name, None, &PackageTarget::default()));
        assert_eq!(invalid.reason, Reason::BadValue);
        assert_eq!(invalid.field.as_deref(), Some("name"));
    }
    assert!(!extensions.folder().join("x").exists());
    extensions
        .create_theme(test_db(), &"x".repeat(60), None, &PackageTarget::default())
        .unwrap();
}

#[test]
fn a_copy_of_the_standard_is_empty() {
    let (_dir, extensions) = data_folder();
    let made = extensions
        .create_theme(
            test_db(),
            "Mine",
            Some(STANDARD_THEME),
            &PackageTarget::default(),
        )
        .unwrap();
    assert_eq!(theme_of(&extensions, &made.id), ThemeFile::default());
}

#[test]
fn a_copy_of_a_built_in_theme_has_its_values_and_files() {
    let (_dir, extensions) = data_folder();
    let made = extensions
        .create_theme(
            test_db(),
            "My neon",
            Some("slotpilot-neon"),
            &PackageTarget::default(),
        )
        .unwrap();
    assert_eq!(made.id, "my-neon/my-neon");
    let builtin = builtin_themes::builtin_theme("slotpilot-neon").unwrap();
    let original = builtin.checked.as_ref().unwrap();
    let copy = extensions.read("my-neon").unwrap();
    assert_eq!(
        copy.manifest.themes[0].content,
        original.manifest.themes[0].content
    );
    assert_eq!(copy.manifest.themes[0].name, "My neon");
    assert_eq!(copy.manifest.name, "My neon");
    assert_eq!(copy.manifest.id, "my-neon");
    assert_eq!(copy.manifest.license, original.manifest.license);
    assert_eq!(copy.manifest.author, original.manifest.author);
    assert_eq!(
        copy.files.keys().collect::<Vec<_>>(),
        original.files.keys().collect::<Vec<_>>()
    );
    for (path, bytes) in &builtin.source.files {
        if path != MANIFEST_FILE {
            assert_eq!(
                &fs::read(extensions.folder().join("my-neon").join(path)).unwrap(),
                bytes,
                "{path}"
            );
        }
    }
    // Its files are served from the copy.
    extensions
        .package_file("my-neon", "images/logo-dark.svg")
        .unwrap();
}

#[test]
fn a_copy_of_an_own_theme_has_its_values_and_files() {
    let (_dir, extensions) = data_folder();
    club(&extensions);
    let made = extensions
        .create_theme(
            test_db(),
            "Club copy",
            Some("club/theme"),
            &PackageTarget::default(),
        )
        .unwrap();
    assert_eq!(
        theme_of(&extensions, &made.id),
        theme_of(&extensions, "club")
    );
    assert_eq!(
        files_of(&extensions, &made.id),
        files_of(&extensions, "club")
    );

    // One not there, of another kind, or with a problem is refused.
    assert!(matches!(
        extensions.create_theme(test_db(), "X", Some("missing"), &PackageTarget::default()),
        Err(ExtensionError::Unknown(_))
    ));
    let board = extensions.folder().join("board");
    fs::create_dir_all(&board).unwrap();
    fs::write(
        board.join(MANIFEST_FILE),
        json!({"format": "slotpilot.extension", "api": 1, "id": "board",
               "name": "Board", "version": "1", "layouts": [{"id": "theme", "name": "Board"}]})
        .to_string(),
    )
    .unwrap();
    for id in ["board/theme", "club", "club/other"] {
        assert!(
            matches!(
                extensions.create_theme(test_db(), "X", Some(id), &PackageTarget::default()),
                Err(ExtensionError::Unknown(_))
            ),
            "{id}"
        );
    }
    fs::write(extensions.folder().join("club/app.js"), b"alert(1)").unwrap();
    match extensions.create_theme(
        test_db(),
        "X",
        Some("club/theme"),
        &PackageTarget::default(),
    ) {
        Err(ExtensionError::Unusable(problem)) => assert_eq!(problem.reason, Reason::ForbiddenFile),
        other => panic!("{other:?}"),
    }
    assert!(!extensions.folder().join("x").exists());
}

#[test]
fn values_are_changed_and_checked_with_their_field() {
    let (_dir, extensions) = data_folder();
    club(&extensions);
    let before = theme_of(&extensions, "club");
    let mut change = change_of(&before, "Club colours 2");
    change.light.insert("bg".into(), "#ffffff".into());
    change.dark.remove("accent");
    change.dark.insert("leader".into(), "#facc15cc".into());
    change.fonts.insert(
        "headings".into(),
        FontChange {
            family: "Jost".into(),
            files: None,
        },
    );
    change.fonts.get_mut("text").unwrap().family = "Club Sans Pro".into();
    change.fit = Some(Fit::Contain);
    let changed = extensions
        .update_theme(test_db(), "club/theme", &change)
        .unwrap();
    assert_eq!(changed.name, "Club colours 2");
    assert_eq!(changed.version.as_deref(), Some("2.0.0"));
    let theme = theme_of(&extensions, "club");
    assert_eq!(theme.light["bg"], "#ffffff");
    assert_eq!(theme.dark.get("accent"), None);
    assert_eq!(theme.dark["leader"], "#facc15cc");
    assert_eq!(theme.fonts["headings"].family, "Jost");
    assert_eq!(theme.fonts["text"].family, "Club Sans Pro");
    // The files stay as they were.
    assert_eq!(theme.fonts["text"].files, before.fonts["text"].files);
    assert_eq!(theme.logo, before.logo);
    assert_eq!(theme.background.images, before.background.images);
    assert_eq!(theme.background.fit, Some(Fit::Contain));

    // Refused, with the field; nothing changes.
    let manifest = fs::read(extensions.folder().join("club").join(MANIFEST_FILE)).unwrap();
    let mut bad = change.clone();
    bad.dark.insert("accent".into(), "red;}".into());
    let invalid = refused(extensions.update_theme(test_db(), "club/theme", &bad));
    assert_eq!(invalid.reason, Reason::BadColor);
    assert_eq!(invalid.field.as_deref(), Some("dark.accent"));
    let mut bad = change.clone();
    bad.light.insert("lamp-red".into(), "#ff0000".into());
    let invalid = refused(extensions.update_theme(test_db(), "club/theme", &bad));
    assert_eq!(invalid.reason, Reason::UnknownValue);
    assert_eq!(invalid.field.as_deref(), Some("light.lamp-red"));
    let mut bad = change.clone();
    bad.fonts.insert(
        "numbers".into(),
        FontChange {
            family: "Comic Club".into(),
            files: None,
        },
    );
    let invalid = refused(extensions.update_theme(test_db(), "club/theme", &bad));
    assert_eq!(invalid.reason, Reason::UnknownFamily);
    assert_eq!(invalid.field.as_deref(), Some("fonts.numbers.family"));
    let mut bad = change.clone();
    bad.fonts.get_mut("text").unwrap().files = Some(vec![FontFileChange {
        weight: Some("bold".into()),
        style: None,
    }]);
    let invalid = refused(extensions.update_theme(test_db(), "club/theme", &bad));
    assert_eq!(invalid.field.as_deref(), Some("fonts.text.files[0].weight"));
    let invalid =
        refused(extensions.update_theme(test_db(), "club/theme", &ThemeChange::default()));
    assert_eq!(invalid.field.as_deref(), Some("name"));
    assert_eq!(
        fs::read(extensions.folder().join("club").join(MANIFEST_FILE)).unwrap(),
        manifest
    );
    for id in ["missing/theme", "club", "club/other"] {
        assert!(
            matches!(
                extensions.update_theme(test_db(), id, &change),
                Err(ExtensionError::Unknown(_))
            ),
            "{id}"
        );
    }
}

#[test]
fn a_theme_of_an_uploaded_package_is_copied_not_changed() {
    let (_dir, extensions) = data_folder();
    club_as(&extensions, false);
    let before = fs::read(extensions.folder().join("club").join(MANIFEST_FILE)).unwrap();
    let change = change_of(&theme_of(&extensions, "club"), "Mine");
    let read_only = |result: Result<ThemeEntry, ExtensionError>| matches!(result, Err(ExtensionError::ReadOnly(id)) if id == "club/theme");
    assert!(read_only(extensions.update_theme(
        test_db(),
        "club/theme",
        &change
    )));
    assert!(read_only(extensions.put_theme_file(
        test_db(),
        "club/theme",
        &slot("logo-dark"),
        &png(2, 2),
        &FontUpload::default()
    )));
    assert!(read_only(extensions.delete_theme_file(
        test_db(),
        "club/theme",
        &slot("logo-light")
    )));
    assert_eq!(
        fs::read(extensions.folder().join("club").join(MANIFEST_FILE)).unwrap(),
        before
    );
    // A copy is one of the editors' own, with the theme and the files it
    // names.
    let copy = extensions
        .create_theme(
            test_db(),
            "Mine",
            Some("club/theme"),
            &PackageTarget::default(),
        )
        .unwrap();
    assert_eq!(copy.id, "mine/mine");
    assert_eq!(theme_of(&extensions, "mine"), theme_of(&extensions, "club"));
    extensions
        .update_theme(test_db(), "mine/mine", &change)
        .unwrap();
}

#[test]
fn a_change_of_the_same_size_is_seen_at_once() {
    let (_dir, extensions) = data_folder();
    let id = extensions
        .create_theme(test_db(), "Club", None, &PackageTarget::default())
        .unwrap()
        .id;
    for color in ["#111111", "#222222", "#333333"] {
        let mut change = ThemeChange {
            name: "Club".into(),
            ..ThemeChange::default()
        };
        change.light.insert("accent".into(), color.into());
        extensions.update_theme(test_db(), &id, &change).unwrap();
        assert_eq!(theme_of(&extensions, &id).light["accent"], color);
        assert_eq!(
            extensions
                .theme(&id)
                .unwrap()
                .unwrap()
                .theme()
                .unwrap()
                .light["accent"],
            color
        );
    }
}

#[test]
fn fonts_keep_their_files_unless_described_and_lose_them_when_dropped() {
    let (_dir, extensions) = data_folder();
    club(&extensions);
    let before = theme_of(&extensions, "club");
    let mut change = change_of(&before, "Club");
    // Weights and styles given anew; the second file dropped.
    change.fonts.get_mut("text").unwrap().files = Some(vec![FontFileChange {
        weight: Some("400".into()),
        style: Some(FontStyle::Italic),
    }]);
    extensions
        .update_theme(test_db(), "club/theme", &change)
        .unwrap();
    let theme = theme_of(&extensions, "club");
    let files = &theme.fonts["text"].files;
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].file, "fonts/club-sans.woff2");
    assert_eq!(files[0].weight, Some(theme::Weight::One(400)));
    assert_eq!(files[0].style, Some(FontStyle::Italic));
    assert!(!files_of(&extensions, "club").contains(&"fonts/club-sans-italic.woff2".to_owned()));

    // More files described than there are.
    change.fonts.get_mut("text").unwrap().files = Some(vec![FontFileChange::default(); 2]);
    let invalid = refused(extensions.update_theme(test_db(), "club/theme", &change));
    assert_eq!(invalid.reason, Reason::MissingFile);
    assert_eq!(invalid.field.as_deref(), Some("fonts.text.files[1]"));

    // A family of its own without files is refused; the slot left out
    // goes back to the base, with its files.
    change.fonts.get_mut("text").unwrap().files = Some(Vec::new());
    let invalid = refused(extensions.update_theme(test_db(), "club/theme", &change));
    assert_eq!(invalid.reason, Reason::UnknownFamily);
    change.fonts.remove("text");
    extensions
        .update_theme(test_db(), "club/theme", &change)
        .unwrap();
    assert!(!theme_of(&extensions, "club").fonts.contains_key("text"));
    assert!(
        !files_of(&extensions, "club")
            .iter()
            .any(|path| path.starts_with("fonts/"))
    );
    // Other files stay.
    assert!(files_of(&extensions, "club").contains(&"LICENSE".to_owned()));
}

#[test]
fn slots_are_named() {
    for name in [
        "logo-light",
        "logo-dark",
        "background-light",
        "background-dark",
        "font-text-0",
        "font-numbers-3",
        "font-headings-15",
    ] {
        assert_eq!(ThemeSlot::parse(name).unwrap().name(), name);
    }
    for name in [
        "logo",
        "logo-print",
        "font-text",
        "font-text-",
        "font-text-01",
        "font-text-16",
        "font-mono-0",
        "font-text-x",
        "font-text--1",
    ] {
        assert_eq!(ThemeSlot::parse(name), None, "{name}");
    }
    assert_eq!(
        ThemeSlot::parse("font-text-2").unwrap().field(),
        "fonts.text.files[2].file"
    );
    assert_eq!(ThemeSlot::parse("logo-dark").unwrap().field(), "logo.dark");
}

fn slot(name: &str) -> ThemeSlot {
    ThemeSlot::parse(name).unwrap()
}

#[test]
fn images_are_put_into_their_slots_by_their_type() {
    let (_dir, extensions) = data_folder();
    let id = extensions
        .create_theme(test_db(), "Club", None, &PackageTarget::default())
        .unwrap()
        .id;
    let none = FontUpload::default();
    extensions
        .put_theme_file(test_db(), &id, &slot("logo-light"), &png(8, 8), &none)
        .unwrap();
    let theme = theme_of(&extensions, &id);
    assert_eq!(theme.logo.light.as_deref(), Some("images/logo-light.png"));
    assert_eq!(
        extensions
            .package_file(package(&id), "images/logo-light.png")
            .unwrap()
            .bytes,
        png(8, 8)
    );
    // Replaced, in place and by another type.
    extensions
        .put_theme_file(test_db(), &id, &slot("logo-light"), &png(9, 9), &none)
        .unwrap();
    assert_eq!(
        extensions
            .package_file(package(&id), "images/logo-light.png")
            .unwrap()
            .bytes,
        png(9, 9)
    );
    let script = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script><rect width="1" height="1"/></svg>"#;
    extensions
        .put_theme_file(test_db(), &id, &slot("logo-light"), script, &none)
        .unwrap();
    assert_eq!(
        theme_of(&extensions, &id).logo.light.as_deref(),
        Some("images/logo-light.svg")
    );
    let stored = fs::read(
        extensions
            .folder()
            .join(package(&id))
            .join("images/logo-light.svg"),
    )
    .unwrap();
    assert!(!String::from_utf8_lossy(&stored).contains("script"));
    assert_eq!(
        files_of(&extensions, &id),
        ["extension.json", "images/logo-light.svg"]
    );
    for (name, path) in [
        ("logo-dark", "images/logo-dark.png"),
        ("background-light", "images/background-light.png"),
        ("background-dark", "images/background-dark.png"),
    ] {
        extensions
            .put_theme_file(test_db(), &id, &slot(name), &png(2, 2), &none)
            .unwrap();
        assert!(
            files_of(&extensions, &id).contains(&path.to_owned()),
            "{name}"
        );
    }
    let theme = theme_of(&extensions, &id);
    assert_eq!(
        theme.background.images.dark.as_deref(),
        Some("images/background-dark.png")
    );

    // Of the wrong type, broken or too large: refused with the field.
    for (bytes, reason, field) in [
        (woff2(), Reason::TypeMismatch, "logo.dark"),
        (b"just text".to_vec(), Reason::TypeMismatch, "logo.dark"),
        (
            b"\x89PNG\r\n\x1a\nbroken".to_vec(),
            Reason::TypeMismatch,
            "logo.dark",
        ),
        (
            png(MAX_IMAGE_EDGE_FOR_TEST + 1, 1),
            Reason::ImageTooLarge,
            "logo.dark",
        ),
    ] {
        let invalid =
            refused(extensions.put_theme_file(test_db(), &id, &slot("logo-dark"), &bytes, &none));
        assert_eq!(
            (invalid.reason, invalid.field.as_deref()),
            (reason, Some(field))
        );
        assert_eq!(invalid.file, None);
    }
    let invalid =
        refused(extensions.put_theme_file(test_db(), &id, &slot("font-text-0"), &png(2, 2), &none));
    assert_eq!(invalid.reason, Reason::TypeMismatch);
    assert_eq!(invalid.field.as_deref(), Some("fonts.text.files[0].file"));
    // Nothing refused changed anything.
    assert_eq!(theme_of(&extensions, &id), theme);
}

const MAX_IMAGE_EDGE_FOR_TEST: u32 = crate::extensions::MAX_IMAGE_EDGE;

#[test]
fn a_file_two_places_share_stays_for_the_other() {
    let (_dir, extensions) = data_folder();
    club(&extensions);
    let none = FontUpload::default();
    extensions
        .put_theme_file(
            test_db(),
            "club/theme",
            &slot("logo-light"),
            &png(3, 3),
            &none,
        )
        .unwrap();
    let theme = theme_of(&extensions, "club");
    assert_eq!(theme.logo.light.as_deref(), Some("images/logo-light.png"));
    assert_eq!(
        theme.background.images.dark.as_deref(),
        Some("images/logo.svg")
    );
    assert!(files_of(&extensions, "club").contains(&"images/logo.svg".to_owned()));
    // Now named once: replaced, it goes.
    extensions
        .put_theme_file(
            test_db(),
            "club/theme",
            &slot("background-dark"),
            &png(3, 3),
            &none,
        )
        .unwrap();
    assert!(!files_of(&extensions, "club").contains(&"images/logo.svg".to_owned()));
    // A name a file has already is not taken over.
    fs::write(
        extensions.folder().join("club/images/logo-dark.png"),
        png(1, 1),
    )
    .unwrap();
    extensions
        .put_theme_file(
            test_db(),
            "club/theme",
            &slot("logo-dark"),
            &png(5, 5),
            &none,
        )
        .unwrap();
    assert_eq!(
        theme_of(&extensions, "club").logo.dark.as_deref(),
        Some("images/logo-dark-2.png")
    );
    assert_eq!(
        fs::read(extensions.folder().join("club/images/logo-dark.png")).unwrap(),
        png(1, 1)
    );
}

#[test]
fn font_files_are_put_into_their_slots() {
    let (_dir, extensions) = data_folder();
    let id = extensions
        .create_theme(test_db(), "Club", None, &PackageTarget::default())
        .unwrap()
        .id;
    // A font needs its family first.
    let invalid = refused(extensions.put_theme_file(
        test_db(),
        &id,
        &slot("font-text-0"),
        &woff2(),
        &FontUpload::default(),
    ));
    assert_eq!(invalid.reason, Reason::BadFamily);
    assert_eq!(invalid.field.as_deref(), Some("fonts.text.family"));
    let upload = FontUpload {
        family: Some("Club Sans".into()),
        file: FontFileChange {
            weight: Some("100 900".into()),
            style: Some(FontStyle::Normal),
        },
    };
    extensions
        .put_theme_file(test_db(), &id, &slot("font-text-0"), &woff2(), &upload)
        .unwrap();
    let mut ttf = b"\0\x01\0\0".to_vec();
    ttf.extend_from_slice(&[0; 40]);
    extensions
        .put_theme_file(
            test_db(),
            &id,
            &slot("font-text-1"),
            &ttf,
            &FontUpload::default(),
        )
        .unwrap();
    let theme = theme_of(&extensions, &id);
    let font = &theme.fonts["text"];
    assert_eq!(font.family, "Club Sans");
    assert_eq!(font.files[0].file, "fonts/text-0.woff2");
    assert_eq!(font.files[0].weight, Some(theme::Weight::Range(100, 900)));
    assert_eq!(font.files[0].style, Some(FontStyle::Normal));
    assert_eq!(font.files[1].file, "fonts/text-1.ttf");
    assert_eq!(font.files[1].weight, None);
    // Replaced: weight and style stay unless given.
    let mut otf = b"OTTO".to_vec();
    otf.extend_from_slice(&[0; 40]);
    extensions
        .put_theme_file(
            test_db(),
            &id,
            &slot("font-text-0"),
            &otf,
            &FontUpload::default(),
        )
        .unwrap();
    let font = theme_of(&extensions, &id).fonts["text"].clone();
    assert_eq!(font.files[0].file, "fonts/text-0.otf");
    assert_eq!(font.files[0].weight, Some(theme::Weight::Range(100, 900)));
    assert!(!files_of(&extensions, &id).contains(&"fonts/text-0.woff2".to_owned()));
    // Not one past the end.
    let invalid = refused(extensions.put_theme_file(
        test_db(),
        &id,
        &slot("font-text-3"),
        &woff2(),
        &FontUpload::default(),
    ));
    assert_eq!(invalid.reason, Reason::BadValue);
    assert_eq!(invalid.field.as_deref(), Some("fonts.text.files[3]"));
    // A bundled family turns into one with files of its own.
    extensions
        .update_theme(
            test_db(),
            &id,
            &ThemeChange {
                name: "Club".into(),
                fonts: BTreeMap::from([
                    (
                        "text".into(),
                        FontChange {
                            family: "Club Sans".into(),
                            files: None,
                        },
                    ),
                    (
                        "headings".into(),
                        FontChange {
                            family: "Jost".into(),
                            files: None,
                        },
                    ),
                ]),
                ..ThemeChange::default()
            },
        )
        .unwrap();
    extensions
        .put_theme_file(
            test_db(),
            &id,
            &slot("font-headings-0"),
            &woff2(),
            &FontUpload::default(),
        )
        .unwrap();
    let theme = theme_of(&extensions, &id);
    assert_eq!(theme.fonts["headings"].family, "Jost");
    assert_eq!(
        theme.fonts["headings"].files[0].file,
        "fonts/headings-0.woff2"
    );
}

#[test]
fn files_are_taken_out_of_their_slots() {
    let (_dir, extensions) = data_folder();
    club(&extensions);
    extensions
        .delete_theme_file(test_db(), "club/theme", &slot("logo-light"))
        .unwrap();
    let theme = theme_of(&extensions, "club");
    assert_eq!(theme.logo.light, None);
    // The dark background still names it.
    assert!(files_of(&extensions, "club").contains(&"images/logo.svg".to_owned()));
    extensions
        .delete_theme_file(test_db(), "club/theme", &slot("background-dark"))
        .unwrap();
    assert!(!files_of(&extensions, "club").contains(&"images/logo.svg".to_owned()));
    // Nothing there: nothing changes.
    let manifest = fs::read(extensions.folder().join("club").join(MANIFEST_FILE)).unwrap();
    extensions
        .delete_theme_file(test_db(), "club/theme", &slot("logo-dark"))
        .unwrap();
    extensions
        .delete_theme_file(test_db(), "club/theme", &slot("font-text-5"))
        .unwrap();
    extensions
        .delete_theme_file(test_db(), "club/theme", &slot("font-headings-0"))
        .unwrap();
    assert_eq!(
        fs::read(extensions.folder().join("club").join(MANIFEST_FILE)).unwrap(),
        manifest
    );
    // A font's later files move up; without files and a family of its
    // own, the font is the base's again.
    extensions
        .delete_theme_file(test_db(), "club/theme", &slot("font-text-0"))
        .unwrap();
    let font = theme_of(&extensions, "club").fonts["text"].clone();
    assert_eq!(font.files.len(), 1);
    assert_eq!(font.files[0].file, "fonts/club-sans-italic.woff2");
    extensions
        .delete_theme_file(test_db(), "club/theme", &slot("font-text-0"))
        .unwrap();
    assert!(!theme_of(&extensions, "club").fonts.contains_key("text"));
    assert!(
        !files_of(&extensions, "club")
            .iter()
            .any(|path| path.starts_with("fonts"))
    );
    assert!(!extensions.folder().join("club/fonts").exists());
}

#[test]
fn the_standard_and_built_in_themes_are_not_changed() {
    let (_dir, extensions) = data_folder();
    let change = ThemeChange {
        name: "Mine".into(),
        ..ThemeChange::default()
    };
    for id in [STANDARD_THEME, "slotpilot-neon", "slotpilot-scanner"] {
        let builtin = |result: Result<ThemeEntry, ExtensionError>| {
            assert!(matches!(result, Err(ExtensionError::Builtin(_))), "{id}");
        };
        builtin(extensions.update_theme(test_db(), id, &change));
        builtin(extensions.update_theme(test_db(), id, &ThemeChange::default()));
        builtin(extensions.put_theme_file(
            test_db(),
            id,
            &slot("logo-light"),
            &png(2, 2),
            &FontUpload::default(),
        ));
        builtin(extensions.delete_theme_file(test_db(), id, &slot("logo-light")));
    }
}

#[test]
fn two_changes_at_once_lose_nothing_and_mix_nothing() {
    let (_dir, extensions) = data_folder();
    let id = extensions
        .create_theme(test_db(), "Club", None, &PackageTarget::default())
        .unwrap()
        .id;
    let changes: Vec<ThemeChange> = (0..4)
        .map(|n| {
            let color = format!("#{n}{n}{n}{n}{n}{n}");
            ThemeChange {
                name: format!("Club {n}"),
                light: BTreeMap::from([
                    ("accent".into(), color.clone()),
                    ("bg".into(), color.clone()),
                ]),
                dark: BTreeMap::from([("fg".into(), color.clone())]),
                ..ThemeChange::default()
            }
        })
        .collect();
    let mut threads = Vec::new();
    for change in changes.clone() {
        let extensions = extensions.clone();
        let id = id.clone();
        threads.push(thread::spawn(move || {
            // The database of this thread knows the package too.
            test_db().set_package_own(package(&id), true).unwrap();
            extensions.update_theme(test_db(), &id, &change).map(|_| ())
        }));
    }
    for name in [
        "logo-light",
        "logo-dark",
        "background-light",
        "background-dark",
    ] {
        let extensions = extensions.clone();
        let id = id.clone();
        threads.push(thread::spawn(move || {
            // The database of this thread knows the package too.
            test_db().set_package_own(package(&id), true).unwrap();
            extensions
                .put_theme_file(
                    test_db(),
                    &id,
                    &slot(name),
                    &png(2, 2),
                    &FontUpload::default(),
                )
                .map(|_| ())
        }));
    }
    for thread in threads {
        thread.join().unwrap().unwrap();
    }
    let package = extensions.get(package(&id)).unwrap();
    let manifest = package.checked.unwrap().manifest;
    let theme = manifest.themes[0].content.clone();
    // Every file is there.
    assert_eq!(theme.logo.light.as_deref(), Some("images/logo-light.png"));
    assert_eq!(theme.logo.dark.as_deref(), Some("images/logo-dark.png"));
    assert_eq!(
        theme.background.images.light.as_deref(),
        Some("images/background-light.png")
    );
    assert_eq!(
        theme.background.images.dark.as_deref(),
        Some("images/background-dark.png")
    );
    // The values are one change's, whole.
    let last = changes
        .iter()
        .find(|change| change.name == manifest.themes[0].name)
        .unwrap();
    assert_eq!(theme.light, last.light);
    assert_eq!(theme.dark, last.dark);
}

#[test]
fn a_listing_while_a_theme_is_written_never_shows_a_problem() {
    let (_dir, extensions) = data_folder();
    club(&extensions);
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
                    let theme = extensions.theme("club/theme").unwrap().unwrap();
                    assert_eq!(theme.problem, None);
                    let checked = theme.checked.clone().unwrap();
                    for path in theme.theme().unwrap().files().iter().map(|f| &f.path) {
                        assert!(checked.files.contains_key(path), "{path}");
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
    let base = theme_of(&extensions, "club");
    for round in 0..ROUNDS {
        let image = if round % 2 == 0 {
            png(2, 2)
        } else {
            SVG_LOGO.to_vec()
        };
        extensions
            .put_theme_file(
                test_db(),
                "club/theme",
                &slot("logo-light"),
                &image,
                &FontUpload::default(),
            )
            .unwrap();
        extensions
            .put_theme_file(
                test_db(),
                "club/theme",
                &slot("font-text-1"),
                &woff2(),
                &FontUpload::default(),
            )
            .unwrap();
        let mut change = change_of(&base, &format!("Club {round}"));
        change.light.insert("bg".into(), format!("#{:06x}", round));
        extensions
            .update_theme(test_db(), "club/theme", &change)
            .unwrap();
        extensions
            .delete_theme_file(test_db(), "club/theme", &slot("background-light"))
            .unwrap();
        extensions
            .put_theme_file(
                test_db(),
                "club/theme",
                &slot("background-light"),
                &png(3, 3),
                &FontUpload::default(),
            )
            .unwrap();
    }
    done.store(true, Ordering::SeqCst);
    for reader in readers {
        assert!(reader.join().unwrap() > 0);
    }
    assert_eq!(
        theme_of(&extensions, "club").light["bg"],
        format!("#{:06x}", ROUNDS - 1)
    );
}

#[test]
fn an_export_has_the_changes() {
    let (_dir, extensions) = data_folder();
    let id = extensions
        .create_theme(
            test_db(),
            "Club",
            Some("slotpilot-scanner"),
            &PackageTarget::default(),
        )
        .unwrap()
        .id;
    let mut change = change_of(&theme_of(&extensions, &id), "Club look");
    change.dark.insert("accent".into(), "#123456".into());
    extensions.update_theme(test_db(), &id, &change).unwrap();
    extensions
        .put_theme_file(
            test_db(),
            &id,
            &slot("logo-dark"),
            &png(6, 6),
            &FontUpload::default(),
        )
        .unwrap();
    let archive = extensions.export(package(&id)).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).unwrap();
    let mut manifest = String::new();
    io::Read::read_to_string(
        &mut zip
            .by_name(&format!("{}/extension.json", package(&id)))
            .unwrap(),
        &mut manifest,
    )
    .unwrap();
    let manifest = Manifest::from_json(&manifest).unwrap();
    // The package keeps its name.
    assert_eq!(manifest.name, "Club");
    assert_eq!(manifest.themes[0].name, "Club look");
    let theme = manifest.themes[0].content.clone();
    assert_eq!(theme.dark["accent"], "#123456");
    assert_eq!(theme.logo.dark.as_deref(), Some("images/logo-dark.png"));
    let mut logo = Vec::new();
    io::Read::read_to_end(
        &mut zip
            .by_name(&format!("{}/images/logo-dark.png", package(&id)))
            .unwrap(),
        &mut logo,
    )
    .unwrap();
    assert_eq!(logo, png(6, 6));
    assert!(
        zip.by_name(&format!("{}/images/logo-dark.svg", package(&id)))
            .is_err()
    );
}

#[test]
fn a_theme_copied_into_its_own_package_gets_files_of_its_own() {
    let (_dir, extensions) = data_folder();
    club(&extensions);
    let into_club = PackageTarget::Existing("club".to_owned());
    let copy = extensions
        .create_theme(test_db(), "Club colours", Some("club/theme"), &into_club)
        .unwrap();
    assert_eq!(copy.id, "club/club-colours");
    assert_eq!(copy.problem, None);
    let manifest = extensions.read("club").unwrap().manifest;
    assert_eq!(manifest.name, "Club colours");
    assert_eq!(manifest.version, "2.0.0");
    let theme = &manifest.themes[1].content;
    assert_eq!(theme.logo.light.as_deref(), Some("images/logo-2.svg"));
    assert_eq!(
        theme.background.images.dark.as_deref(),
        Some("images/logo-2.svg")
    );
    assert_eq!(theme.fonts["text"].files[0].file, "fonts/club-sans-2.woff2");
    // Its values are the original's.
    assert_eq!(theme.light, manifest.themes[0].content.light);
    // A new one beside them, and its name changed: the package's stays.
    let empty = extensions
        .create_theme(test_db(), "Club colours", None, &into_club)
        .unwrap();
    assert_eq!(empty.id, "club/club-colours-2");
    let change = change_of(&ThemeFile::default(), "Away colours");
    extensions
        .update_theme(test_db(), &empty.id, &change)
        .unwrap();
    assert_eq!(
        extensions.get("club").unwrap().name.as_deref(),
        Some("Club colours")
    );
    // Putting a logo into the copy leaves the original's.
    extensions
        .put_theme_file(
            test_db(),
            &copy.id,
            &slot("logo-light"),
            &png(2, 2),
            &FontUpload::default(),
        )
        .unwrap();
    assert_eq!(
        fs::read(extensions.folder().join("club/images/logo.svg")).unwrap(),
        SVG_LOGO
    );
    // Removing the copy takes only its files.
    extensions.remove_part(test_db(), &copy.id, false).unwrap();
    let files = files_of(&extensions, "club");
    assert!(files.iter().all(|path| !path.contains("-2")), "{files:?}");
    assert!(files.contains(&"images/logo.svg".to_owned()));
    assert_eq!(extensions.read("club").unwrap().manifest.themes.len(), 2);
}
